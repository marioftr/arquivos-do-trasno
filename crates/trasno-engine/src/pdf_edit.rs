//! Editar o texto dun PDF directamente: quítase de verdade o texto antigo da zona (como en «Tapar») e escríbese o novo
//! no mesmo sitio, cunha letra estándar do PDF ou unha do sistema. O proceso está en `docs/edicion-pdf.md`.
//!
//! Como en tapar, só se garante o que se pode garantir: se unha páxina leva algo que non se sabe tratar con certeza
//! (unha tipografía sen anchos coñecidos, un formulario con contido debaixo…) o texto antigo non se pode quitar. Daquela
//! cúbrese co fondo elixido e o informe di que o de debaixo segue no ficheiro. Sen fondo non hai con que cubrir: erro.

use crate::error::{EngineError, Result};
use crate::pdf::{flatten_inherited_page_attributes, load, save_atomically};
use crate::pdf_redact::{clean_page, view_point, view_rect_pct, view_size, zone_rects, CleanOpts, Fill, Zone};
use crate::pdf_tools::{overlay_latin1, parse_color, Ctx};
use lopdf::{Document, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn pdf_err(msg: &str) -> EngineError {
    EngineError::Pdf(msg.to_string())
}

/// Unha edición: a zona do texto antigo e o texto novo.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TextEdit {
    pub page: u32,
    /// A zona a limpar, en % da páxina tal como se ve (desde arriba á esquerda).
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// O texto novo (as liñas van separadas por salto de liña). Baleiro = só se quita o antigo.
    pub text: String,
    /// Onde está o texto: X e liña base, en % da páxina vista (a liña base conta desde arriba). X é onde empeza cada liña,
    /// o seu centro ou onde acaba, segundo `align`.
    pub text_x: f32,
    pub baseline: f32,
    /// Tamaño da letra, en puntos.
    pub size: f32,
    /// Distancia entre liñas base, en puntos (0 = 1,2 veces o tamaño).
    #[serde(default)]
    pub leading: f32,
    /// Cor do texto, «#rrggbb».
    pub color: String,
    /// Cor co que se enche a zona, «#rrggbb», ou nada para deixar o fondo como está (só se quita o texto antigo).
    #[serde(default)]
    pub bg: Option<String>,
    /// Letra: unha das doce estándar do PDF ou «file:<ruta>» dunha do sistema (que se incrusta).
    #[serde(default)]
    pub font: Option<String>,
    /// «left» (por defecto), «center» ou «right».
    #[serde(default)]
    pub align: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct EditReport {
    pub output_path: PathBuf,
    /// Edicións feitas.
    pub edits: u32,
    /// Das que, o texto antigo xa non está no ficheiro…
    pub removed: u32,
    /// …e as que só o cubren (o texto antigo segue debaixo: non se puido quitar con certeza).
    pub covered: u32,
}

const CP1252_HIGH: [u32; 32] = [
    0x20AC, 0, 0x201A, 0x0192, 0x201E, 0x2026, 0x2020, 0x2021, 0x02C6, 0x2030, 0x0160, 0x2039, 0x0152, 0, 0x017D, 0, 0, 0x2018, 0x2019, 0x201C, 0x201D, 0x2022, 0x2013, 0x2014, 0x02DC, 0x2122, 0x0161, 0x203A, 0x0153, 0, 0x017E, 0x0178,
];

/// O código WinAnsi (Windows-1252) dunha letra, se o ten.
pub fn winansi(c: char) -> Option<u8> {
    let u = c as u32;
    if (0x20..=0x7E).contains(&u) || (0xA0..=0xFF).contains(&u) {
        return Some(u as u8);
    }
    CP1252_HIGH.iter().position(|&h| h != 0 && h == u).map(|i| 0x80 + i as u8)
}

/// Letras do texto que unha letra do PDF non pode escribir (Latin-1 e a puntuación de Windows-1252: € “ ” – — …).
pub fn unsupported(text: &str) -> Vec<char> {
    let mut v: Vec<char> = text.chars().filter(|c| *c != '\n' && *c != '\r' && *c != '\t' && winansi(*c).is_none()).collect();
    v.sort_unstable();
    v.dedup();
    v
}

fn hex_rgb(h: &str) -> Option<[f32; 3]> {
    let s = h.strip_prefix('#')?;
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let v = u32::from_str_radix(s, 16).ok()?;
    Some([((v >> 16) & 255) as f32, ((v >> 8) & 255) as f32, (v & 255) as f32])
}

/// Bytes WinAnsi do texto, escapados para unha cadea literal do PDF, como «chars» de 0..=255 (ver `overlay_latin1`).
fn literal(line: &str) -> String {
    let mut out = String::with_capacity(line.len() + 2);
    for c in line.chars() {
        let b = if c == '\t' { b' ' } else { winansi(c).unwrap_or(b'?') };
        if matches!(b, b'(' | b')' | b'\\') {
            out.push('\\');
        }
        out.push(b as char);
    }
    out
}

/// Ancho dunha liña en puntos: as medidas das letras estándar ou as da letra incrustada.
fn line_width(ctx: &Ctx, font: &str, line: &str, size: f32) -> f32 {
    let code = |c: char| if c == '\t' { Some(b' ') } else { winansi(c) };
    let units: f32 = match &ctx.embedded {
        Some(emb) => line.chars().filter_map(code).map(|b| emb.widths.get(b as usize - 32).copied().unwrap_or(0.0)).sum(),
        None => {
            let t = crate::standard_widths::STANDARD_WIDTHS.iter().find(|(n, _)| *n == font).map(|(_, t)| t);
            match t {
                Some(t) => line.chars().filter_map(code).map(|b| t[b as usize - 32] as f32).sum(),
                None => line.chars().count() as f32 * 500.0,
            }
        }
    };
    units * size / 1000.0
}

fn check(e: &TextEdit) -> Result<()> {
    if e.page == 0 {
        return Err(pdf_err("Páxina non válida."));
    }
    let ok = |v: f32| v.is_finite();
    if ![e.x, e.y, e.w, e.h, e.text_x, e.baseline, e.size, e.leading].iter().all(|v| ok(*v)) {
        return Err(pdf_err("Hai números que non valen nunha edición."));
    }
    if e.w <= 0.0 || e.h <= 0.0 || e.x < -0.5 || e.y < -0.5 || e.x + e.w > 100.5 || e.y + e.h > 100.5 {
        return Err(pdf_err("Hai unha zona fóra da páxina."));
    }
    if !(1.0..=500.0).contains(&e.size) || e.leading < 0.0 || e.leading > 1000.0 {
        return Err(pdf_err("O tamaño da letra non vale."));
    }
    if hex_rgb(&e.color).is_none() || e.bg.as_deref().map(|b| hex_rgb(b).is_none()).unwrap_or(false) {
        return Err(pdf_err("Unha cor non é hexadecimal (#rrggbb)."));
    }
    if !matches!(e.align.as_str(), "" | "left" | "center" | "right") {
        return Err(pdf_err("O aliñado non vale."));
    }
    if !unsupported(&e.text).is_empty() {
        return Err(pdf_err("O texto leva letras que o PDF non pode escribir con esta letra."));
    }
    Ok(())
}

pub fn edit_text(input: &Path, output: &Path, overwrite: bool, edits: &[TextEdit]) -> Result<EditReport> {
    crate::integrity::ensure_distinct(&[input], output)?;
    if edits.is_empty() {
        return Err(pdf_err("Non hai ningunha edición que gardar."));
    }
    for e in edits {
        check(e)?;
    }
    let mut doc: Document = load(input)?;
    if doc.is_encrypted() {
        return Err(pdf_err("O PDF está protexido con contrasinal: quítalle a protección antes."));
    }
    flatten_inherited_page_attributes(&mut doc);
    let ids = doc.get_pages();
    let total = ids.len() as u32;

    let mut pages: Vec<u32> = edits.iter().map(|e| e.page).collect();
    pages.sort_unstable();
    pages.dedup();
    let (mut removed, mut covered) = (0u32, 0u32);
    let mut ctxs: HashMap<String, Ctx> = HashMap::new();
    for page in pages {
        let id: ObjectId = *ids.get(&page).ok_or(EngineError::PageMissing { page, total })?;
        let here: Vec<&TextEdit> = edits.iter().filter(|e| e.page == page).collect();
        let zones: Vec<Zone> = here.iter().map(|e| Zone { page, x: e.x, y: e.y, w: e.w, h: e.h }).collect();
        let zrefs: Vec<&Zone> = zones.iter().collect();
        let rects = zone_rects(&doc, id, &zrefs);
        let fills: Vec<Fill> = here.iter().map(|e| e.bg.as_deref().and_then(hex_rgb)).collect();

        // 1. Quitar o texto antigo do contido (e pintar o fondo). Se a páxina non o permite, cubrilo.
        let mut cover = String::new();
        match clean_page(&mut doc, id, &rects, &fills, &mut CleanOpts { keep_annots: true, ..Default::default() }) {
            Ok(_) => removed += here.len() as u32,
            Err(_) => {
                if fills.iter().any(|f| f.is_none()) {
                    return Err(pdf_err("Non podo quitar o texto antigo desta páxina sen cubrilo: elixe un fondo."));
                }
                for (r, f) in rects.iter().zip(&fills) {
                    let c = f.unwrap();
                    cover.push_str(&format!("{} {} {} rg {} {} {} {} re f ", c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, r[0], r[1], r[2] - r[0], r[3] - r[1]));
                }
                covered += here.len() as u32;
            }
        }

        // 2. Escribir o texto novo, unha letra de cada vez (o fondo de cubrir vai co primeiro grupo).
        let mut by_font: Vec<(String, Vec<&TextEdit>)> = Vec::new();
        for e in &here {
            let key = e.font.clone().unwrap_or_else(|| "Helvetica".to_string());
            match by_font.iter_mut().find(|(k, _)| *k == key) {
                Some((_, v)) => v.push(e),
                None => by_font.push((key, vec![e])),
            }
        }
        if by_font.iter().all(|(_, v)| v.iter().all(|e| e.text.trim().is_empty())) {
            if !cover.is_empty() {
                // Só cubrir: sen letra non hai Ctx, así que se usa a Helvetica de sempre.
                let font = None;
                if !ctxs.contains_key("Helvetica") {
                    let c = Ctx::named(&mut doc, &font, "FTrasno0".to_string())?;
                    ctxs.insert("Helvetica".to_string(), c);
                }
                overlay_latin1(&mut doc, &ctxs["Helvetica"], id, cover, None, None)?;
            }
            continue;
        }
        let mut first = true;
        for (key, list) in by_font {
            if !ctxs.contains_key(&key) {
                let c = Ctx::named(&mut doc, &Some(key.clone()), format!("FTrasno{}", ctxs.len()))?;
                ctxs.insert(key.clone(), c);
            }
            let ctx = &ctxs[&key];
            let mut content = if first { std::mem::take(&mut cover) } else { String::new() };
            first = false;
            let (vw, vh) = view_size(&doc, id);
            let font_name = if key.starts_with("file:") { String::new() } else { key.clone() };
            for e in list {
                let (cr, cg, cb) = parse_color(&e.color);
                let leading = if e.leading > 0.0 { e.leading } else { e.size * 1.2 };
                for (i, line) in e.text.lines().enumerate() {
                    if line.is_empty() {
                        continue;
                    }
                    if let Some(emb) = &ctx.embedded {
                        // Unha letra do sistema sen algunha das letras do texto: mellor un erro que un oco no texto.
                        for c in line.chars() {
                            let w = winansi(c).map(|b| emb.widths.get(b as usize - 32).copied().unwrap_or(0.0)).unwrap_or(0.0);
                            if w <= 0.0 && c != '\t' {
                                return Err(pdf_err("A letra elixida non ten algunhas das letras do texto."));
                            }
                        }
                    }
                    let by = e.baseline + (i as f32 * leading) / vh * 100.0;
                    let shift = match e.align.as_str() {
                        "center" => -line_width(ctx, &font_name, line, e.size) / 2.0,
                        "right" => -line_width(ctx, &font_name, line, e.size),
                        _ => 0.0,
                    };
                    let (x, y, rot) = view_point(&doc, id, e.text_x + shift / vw * 100.0, by);
                    let (s, c) = rot.to_radians().sin_cos();
                    content.push_str(&format!("BT /{} {} Tf {} {} {} rg {} {} {} {} {} {} Tm ({}) Tj ET ", ctx.name, e.size, cr, cg, cb, c, s, -s, c, x, y, literal(line)));
                }
            }
            if !content.is_empty() {
                overlay_latin1(&mut doc, ctx, id, content, None, None)?;
            }
        }
    }
    // O contido antigo, xa sen uso, non se garda.
    doc.prune_objects();
    let path = save_atomically(&mut doc, output, overwrite)?;
    Ok(EditReport { output_path: path, edits: edits.len() as u32, removed, covered })
}

/// Que pasaría cunha zona: o que se quitaría de verdade e se a páxina o permite.
#[derive(Debug, Clone, Serialize)]
pub struct Probe {
    /// Se o texto antigo se pode quitar do ficheiro (se non, só se cubriría).
    pub cleanable: bool,
    /// Por que non (unha chave de tradución), se non se pode.
    pub why: String,
    /// As letras que se quitarían, en % da páxina vista (x, y, ancho, alto desde arriba á esquerda), unidas por liñas.
    pub removed: Vec<[f32; 4]>,
    /// Se a zona toca unha imaxe (dixitalización, foto): o fondo elixido pintaríase sobre ela.
    pub image: bool,
}

/// Mira, sen cambiar nada, que quitaría cada zona. Serve para amosar no visor o que vai desaparecer de verdade.
pub fn probe(input: &Path, zones: &[Zone]) -> Result<Vec<Probe>> {
    let mut doc: Document = load(input)?;
    if doc.is_encrypted() {
        return Err(pdf_err("O PDF está protexido con contrasinal: quítalle a protección antes."));
    }
    flatten_inherited_page_attributes(&mut doc);
    let ids = doc.get_pages();
    let total = ids.len() as u32;
    let mut out: Vec<Probe> = zones.iter().map(|_| Probe { cleanable: true, why: String::new(), removed: Vec::new(), image: false }).collect();
    let mut pages: Vec<u32> = zones.iter().map(|z| z.page).collect();
    pages.sort_unstable();
    pages.dedup();
    // Unha copia de traballo: limpar unha páxina cambia os seus obxectos e as demais non dependen delas.
    let mut scratch = doc.clone();
    for page in pages {
        let id: ObjectId = *ids.get(&page).ok_or(EngineError::PageMissing { page, total })?;
        let at: Vec<usize> = (0..zones.len()).filter(|i| zones[*i].page == page).collect();
        let zrefs: Vec<&Zone> = at.iter().map(|i| &zones[*i]).collect();
        let rects = zone_rects(&doc, id, &zrefs);
        // Co fondo branco en todas: así unha imaxe debaixo non fai fallar a proba.
        let fills: Vec<Fill> = vec![Some([255.0, 255.0, 255.0]); rects.len()];
        let mut opts = CleanOpts { keep_annots: true, ..Default::default() };
        match clean_page(&mut scratch, id, &rects, &fills, &mut opts) {
            Ok(_) => {
                for (zi, r) in &opts.glyphs {
                    out[at[*zi]].removed.push(view_rect_pct(&doc, id, *r));
                }
                for zi in &opts.images {
                    out[at[*zi]].image = true;
                }
            }
            Err(why) => {
                for i in &at {
                    out[*i].cleanable = false;
                    out[*i].why = why.clone();
                }
            }
        }
    }
    Ok(out)
}
