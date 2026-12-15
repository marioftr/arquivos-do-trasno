//! Editar o texto dun PDF de verdade: o texto novo escríbese **dentro do fluxo de contido da páxina**, no lugar exacto do
//! antigo (mesmo bloque de texto, mesma letra, tamaño, cor e espazado), non por riba. Se a letra do PDF non ten algunha das
//! letras novas (as tipografías incrustadas só levan os glifos que se usaron) úsase a de reserva. O proceso, os límites e as
//! probas están en `docs/edicion-pdf.md`; a parte de letras e colocación, en `pdf_inplace`.
//!
//! Só nas zonas sen texto (unha dixitalización) non hai nada que cambiar no sitio: alí o texto novo vai por riba, sobre o
//! fondo elixido. E se unha páxina leva algo que non se sabe tratar con certeza (unha tipografía sen anchos coñecidos, un
//! formulario con contido debaixo…) o texto antigo non se pode quitar: cúbrese co fondo elixido e o informe di que o de
//! debaixo segue no ficheiro. Sen fondo non hai con que cubrir: erro.

use crate::error::{EngineError, Result};
use crate::pdf::{flatten_inherited_page_attributes, load, save_atomically};
use crate::pdf_inplace::{Align, Plan, ZoneReport};
use crate::pdf_redact::{clean_page, view_point, view_rect_pct, view_size, zone_rects, CleanOpts, Fill, Mode, Zone};
use crate::pdf_tools::{overlay_latin1, parse_color, Ctx};
use lopdf::{Document, ObjectId};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

fn pdf_err(msg: &str) -> EngineError {
    EngineError::Pdf(msg.to_string())
}

/// Unha edición: a zona do texto antigo e o texto novo.
#[derive(Debug, Clone, Default, Deserialize)]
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
    /// Onde se escribe se non hai texto antigo no sitio (unha dixitalización): X e liña base, en % da páxina vista (a liña base
    /// conta desde arriba). X é onde empeza cada liña, o seu centro ou onde acaba, segundo `align`. Co texto antigo non se usan:
    /// o novo vai onde estaba aquel.
    pub text_x: f32,
    pub baseline: f32,
    /// Tamaño da letra, en puntos.
    pub size: f32,
    /// Distancia entre liñas base, en puntos (0 = 1,2 veces o tamaño).
    #[serde(default)]
    pub leading: f32,
    /// Cor do texto, «#rrggbb».
    pub color: String,
    /// Cor co que se enche a zona, «#rrggbb», ou nada para deixar o fondo como está. Só serve onde non hai texto no sitio (unha
    /// dixitalización) ou se a páxina non deixa quitar o antigo: o texto que se cambia no sitio non leva fondo.
    #[serde(default)]
    pub bg: Option<String>,
    /// Letra: unha das doce estándar do PDF ou «file:<ruta>» dunha do sistema (que se incrusta).
    #[serde(default)]
    pub font: Option<String>,
    /// «left» (por defecto), «center» ou «right».
    #[serde(default)]
    pub align: String,
    /// Se o usuario escolleu a letra, o tamaño ou a cor: daquela valen eles. Se non, o texto novo leva os do texto antigo
    /// (e `font` só serve de reserva se a letra do PDF non ten algunha das letras novas).
    #[serde(default)]
    pub custom_font: bool,
    #[serde(default)]
    pub custom_size: bool,
    #[serde(default)]
    pub custom_color: bool,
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
    /// Das quitadas, as que cambiaron o texto dentro do fluxo da páxina (as demais escribíronse por riba, onde non había texto).
    pub inplace: u32,
}

pub(crate) const CP1252_HIGH: [u32; 32] = [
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
    Ok(())
}

/// O resultado de aplicar unha edición.
#[derive(Default, Clone)]
struct Outcome {
    /// A páxina non deixou quitar o texto antigo: só se cubriu.
    covered: bool,
    why: String,
    /// Letras quitadas, en % da páxina vista.
    glyphs: Vec<[f32; 4]>,
    image: bool,
    report: ZoneReport,
}

fn align_of(s: &str) -> Align {
    match s {
        "center" => Align::Center,
        "right" => Align::Right,
        _ => Align::Left,
    }
}

fn plan_of(e: &TextEdit) -> crate::pdf_inplace::ZonePlan {
    crate::pdf_inplace::ZonePlan {
        lines: e.text.lines().map(|l| l.to_string()).collect(),
        align: align_of(&e.align),
        size_pt: if e.custom_size { Some(e.size) } else { None },
        color: if e.custom_color { hex_rgb(&e.color).map(|c| [c[0] / 255.0, c[1] / 255.0, c[2] / 255.0]) } else { None },
        custom: if e.custom_font { e.font.clone() } else { None },
        fallback: e.font.clone(),
        leading: e.leading,
    }
}

/// Escribe por riba da páxina (onde non hai texto que cambiar no sitio): o fondo de cubrir e o texto novo, unha letra de cada vez.
fn overlay(doc: &mut Document, id: ObjectId, list: &[&TextEdit], mut cover: String, ctxs: &mut HashMap<String, Ctx>) -> Result<()> {
    let mut by_font: Vec<(String, Vec<&TextEdit>)> = Vec::new();
    for e in list {
        if e.text.trim().is_empty() {
            continue;
        }
        let key = e.font.clone().unwrap_or_else(|| "Helvetica".to_string());
        match by_font.iter_mut().find(|(k, _)| *k == key) {
            Some((_, v)) => v.push(e),
            None => by_font.push((key, vec![e])),
        }
    }
    if by_font.is_empty() {
        if !cover.is_empty() {
            // Só cubrir: sen letra non hai Ctx, así que se usa a Helvetica de sempre.
            if !ctxs.contains_key("Helvetica") {
                let c = Ctx::named(doc, &None, format!("FTrasno{}", ctxs.len()))?;
                ctxs.insert("Helvetica".to_string(), c);
            }
            overlay_latin1(doc, &ctxs["Helvetica"], id, cover, None, None)?;
        }
        return Ok(());
    }
    for (key, list) in by_font {
        if !ctxs.contains_key(&key) {
            let c = Ctx::named(doc, &Some(key.clone()), format!("FTrasno{}", ctxs.len()))?;
            ctxs.insert(key.clone(), c);
        }
        let ctx = &ctxs[&key];
        let mut content = std::mem::take(&mut cover);
        let (vw, vh) = view_size(doc, id);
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
                let (x, y, rot) = view_point(doc, id, e.text_x + shift / vw * 100.0, by);
                let (s, c) = rot.to_radians().sin_cos();
                content.push_str(&format!("BT /{} {} Tf {} {} {} rg {} {} {} {} {} {} Tm ({}) Tj ET ", ctx.name, e.size, cr, cg, cb, c, s, -s, c, x, y, literal(line)));
            }
        }
        if !content.is_empty() {
            overlay_latin1(doc, ctx, id, content, None, None)?;
        }
    }
    Ok(())
}

fn cover_rects(rects: &[[f32; 4]], fills: &[Fill]) -> String {
    let mut cover = String::new();
    for (r, f) in rects.iter().zip(fills) {
        if let Some(c) = f {
            cover.push_str(&format!("{} {} {} rg {} {} {} {} re f ", c[0] / 255.0, c[1] / 255.0, c[2] / 255.0, r[0], r[1], r[2] - r[0], r[3] - r[1]));
        }
    }
    cover
}

/// Aplica as edicións ao documento. `strict` = ao gardar: un texto que non se pode escribir é un erro. Se non (a proba), só se
/// di no resultado de cada edición.
fn apply(doc: &mut Document, edits: &[TextEdit], strict: bool) -> Result<Vec<Outcome>> {
    flatten_inherited_page_attributes(doc);
    let ids = doc.get_pages();
    let total = ids.len() as u32;
    let mut outs: Vec<Outcome> = vec![Outcome::default(); edits.len()];
    let mut pages: Vec<u32> = edits.iter().map(|e| e.page).collect();
    pages.sort_unstable();
    pages.dedup();
    let mut ctxs: HashMap<String, Ctx> = HashMap::new();
    let mut out_fonts: HashMap<String, crate::pdf_inplace::OutFont> = HashMap::new();
    for page in pages {
        let id: ObjectId = *ids.get(&page).ok_or(EngineError::PageMissing { page, total })?;
        let at: Vec<usize> = (0..edits.len()).filter(|i| edits[*i].page == page).collect();
        let here: Vec<&TextEdit> = at.iter().map(|i| &edits[*i]).collect();
        let zones: Vec<Zone> = here.iter().map(|e| Zone { page, x: e.x, y: e.y, w: e.w, h: e.h }).collect();
        let zrefs: Vec<&Zone> = zones.iter().collect();
        let rects = zone_rects(doc, id, &zrefs);
        let given: Vec<Fill> = here.iter().map(|e| e.bg.as_deref().and_then(hex_rgb)).collect();

        // 1. Ensaio: que liñas de texto hai en cada zona (e que letras usa a páxina). Non cambia nada.
        let mut dry = CleanOpts { keep_annots: true, mode: Mode::Dry, ..Default::default() };
        let mut failed = clean_page(doc, id, &rects, &given, &mut dry).err();

        // 2. Cambiar o texto no sitio e limpar o resto.
        let mut done: Option<(CleanOpts, Plan)> = None;
        let mut fills = given.clone();
        if failed.is_none() {
            let zplans: Vec<Option<crate::pdf_inplace::ZonePlan>> = here.iter().enumerate().map(|(z, e)| if dry.seen_groups.get(z).map(|g| !g.is_empty()).unwrap_or(false) { Some(plan_of(e)) } else { None }).collect();
            for (z, p) in zplans.iter().enumerate() {
                if p.is_some() {
                    fills[z] = None;
                }
            }
            let plan = Plan::new(zplans, dry.seen_groups.clone(), dry.seen_used.clone(), std::mem::take(&mut out_fonts));
            let mut opts = CleanOpts { keep_annots: true, mode: Mode::Edit, plan: Some(plan), ..Default::default() };
            match clean_page(doc, id, &rects, &fills, &mut opts) {
                Ok(_) => {
                    let mut plan = opts.plan.take().unwrap();
                    out_fonts = std::mem::take(&mut plan.fonts);
                    done = Some((opts, plan));
                }
                Err(why) => {
                    failed = Some(why);
                    if let Some(mut p) = opts.plan.take() {
                        out_fonts = std::mem::take(&mut p.fonts);
                    }
                }
            }
        }

        match done {
            Some((opts, plan)) => {
                let mut plain: Vec<&TextEdit> = Vec::new();
                for (z, e) in here.iter().enumerate() {
                    let o = &mut outs[at[z]];
                    o.report = plan.reports[z].clone();
                    if plan.zones[z].is_none() {
                        plain.push(e);
                        o.report.bad = unsupported(&e.text);
                    }
                    if strict && !o.report.bad.is_empty() {
                        return Err(pdf_err("O texto leva letras que o PDF non pode escribir con ningunha letra dispoñible."));
                    }
                }
                for (zi, r) in &opts.glyphs {
                    outs[at[*zi]].glyphs.push(view_rect_pct(doc, id, *r));
                }
                for zi in &opts.images {
                    outs[at[*zi]].image = true;
                }
                // Onde non había texto (unha dixitalización) o texto novo vai por riba, sobre o fondo que pintou `clean_page`.
                overlay(doc, id, &plain, String::new(), &mut ctxs)?;
            }
            None => {
                let why = failed.unwrap_or_default();
                for z in 0..here.len() {
                    outs[at[z]].covered = true;
                    outs[at[z]].why = why.clone();
                    outs[at[z]].report.bad = unsupported(&here[z].text);
                    if strict && !outs[at[z]].report.bad.is_empty() {
                        return Err(pdf_err("O texto leva letras que o PDF non pode escribir con ningunha letra dispoñible."));
                    }
                }
                if strict {
                    if given.iter().any(|f| f.is_none()) {
                        return Err(pdf_err("Non podo quitar o texto antigo desta páxina sen cubrilo: elixe un fondo."));
                    }
                    overlay(doc, id, &here, cover_rects(&rects, &given), &mut ctxs)?;
                }
            }
        }
    }
    Ok(outs)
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
    let outs = apply(&mut doc, edits, true)?;
    // O contido antigo, xa sen uso, non se garda.
    doc.prune_objects();
    let path = save_atomically(&mut doc, output, overwrite)?;
    let covered = outs.iter().filter(|o| o.covered).count() as u32;
    let inplace = outs.iter().filter(|o| o.report.inplace).count() as u32;
    Ok(EditReport { output_path: path, edits: edits.len() as u32, removed: edits.len() as u32 - covered, covered, inplace })
}

/// Que pasaría cunha edición: o que se quitaría de verdade, con que letra se escribiría e se a páxina o permite.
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
    /// Se hai texto na zona que se cambiaría dentro do fluxo da páxina.
    pub inplace: bool,
    /// A letra do texto antigo («Calibri») e o seu tamaño en puntos; a cor («#rrggbb») se se sabe.
    pub font: String,
    pub size: f32,
    pub color: Option<String>,
    /// Se o texto novo se escribiría coa letra do propio PDF (se non, coa de reserva ou a elixida).
    pub kept_font: bool,
    /// Letras do texto novo que ningunha letra dispoñible pode escribir, xuntas.
    pub bad: String,
}

/// Mira, sen cambiar nada, que faría cada edición. Serve para amosar no visor o que vai desaparecer de verdade, a letra do texto
/// e se o texto novo cabe nela.
pub fn probe(input: &Path, edits: &[TextEdit]) -> Result<Vec<Probe>> {
    for e in edits {
        check(e)?;
    }
    let mut doc: Document = load(input)?;
    if doc.is_encrypted() {
        return Err(pdf_err("O PDF está protexido con contrasinal: quítalle a protección antes."));
    }
    let outs = apply(&mut doc, edits, false)?;
    Ok(outs
        .into_iter()
        .map(|o| Probe {
            cleanable: !o.covered,
            why: o.why,
            removed: o.glyphs,
            image: o.image,
            inplace: o.report.inplace,
            font: o.report.font,
            size: o.report.size,
            color: o.report.color,
            kept_font: o.report.kept_font,
            bad: o.report.bad.iter().collect(),
        })
        .collect())
}
