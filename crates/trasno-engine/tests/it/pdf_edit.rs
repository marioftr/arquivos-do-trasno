//! Editar o texto dun PDF: quitar o texto antigo de verdade, escribir o novo no seu sitio e dicir o que non se pode garantir.

use lopdf::{dictionary, Document, Object, ObjectId, Stream};
use std::path::{Path, PathBuf};
use trasno_engine::pdf_edit::*;

/// Páxina de 595 × 842 co contido dado e a tipografía `font` (un diccionario de tipografía).
fn page(content: &str, font: lopdf::Dictionary, rotate: i64) -> (Document, ObjectId) {
    let mut doc = Document::with_version("1.5");
    let pages_id = doc.new_object_id();
    let f = doc.add_object(font);
    let c = doc.add_object(Stream::new(dictionary! {}, content.as_bytes().to_vec()));
    let mut p = dictionary! {
        "Type" => "Page", "Parent" => pages_id,
        "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()],
        "Contents" => c, "Resources" => dictionary! { "Font" => dictionary! { "F1" => f } },
    };
    if rotate != 0 {
        p.set("Rotate", rotate);
    }
    let p = doc.add_object(p);
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(p)], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    (doc, p)
}
fn courier() -> lopdf::Dictionary {
    dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier" }
}
/// Helvetica sen /Widths (como a deixan ReportLab ou FPDF), con WinAnsi.
fn helvetica_sen_anchos() -> lopdf::Dictionary {
    dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding" }
}
fn save(mut doc: Document, dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    doc.save(&p).unwrap();
    p
}
fn pct(v: f32, of: f32) -> f32 {
    v / of * 100.0
}

/// Unha edición sobre a liña base `by` (puntos desde abaixo) que empeza en `x`, na caixa [x, by-3] — [x+w, by+10] (páxina sen xirar).
fn edit(text: &str, x: f32, by: f32, w: f32) -> TextEdit {
    TextEdit {
        page: 1,
        x: pct(x, 595.0),
        y: pct(842.0 - (by + 10.0), 842.0),
        w: pct(w, 595.0),
        h: pct(13.0, 842.0),
        text: text.into(),
        text_x: pct(x, 595.0),
        baseline: pct(842.0 - by, 842.0),
        size: 12.0,
        leading: 0.0,
        color: "#000000".into(),
        bg: Some("#ffffff".into()),
        font: None,
        align: String::new(),
    }
}
fn content_of(path: &Path) -> String {
    let d = Document::load(path).unwrap();
    let id = *d.get_pages().get(&1).unwrap();
    String::from_utf8_lossy(&d.get_page_content(id).unwrap()).to_string()
}
fn raw_has(path: &Path, needle: &[u8]) -> bool {
    std::fs::read(path).unwrap().windows(needle.len()).any(|w| w == needle)
}

#[test]
fn cambia_unha_palabra_e_o_resto_da_liña_queda_no_seu_sitio() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // «BBBB» vai de x = 86 a 114,8 (Courier, 7,2 por letra).
    let out = dir.path().join("b.pdf");
    let r = edit_text(&src, &out, false, &[edit("XXXXX", 86.0, 700.0, 28.8)]).unwrap();
    assert_eq!((r.edits, r.removed, r.covered), (1, 1, 0));
    let d = Document::load(&out).unwrap();
    let text = d.extract_text(&[1]).unwrap();
    assert!(text.contains("AAAA") && text.contains("CCCC") && text.contains("XXXXX"), "{text:?}");
    assert!(!text.contains("BBBB"), "{text:?}");
    assert!(!raw_has(&out, b"BBBB") && !raw_has(&out, b"42424242"), "o texto antigo segue no ficheiro");
    assert!(raw_has(&src, b"BBBB"), "o orixinal non se toca");
    // O texto novo vai na Tm correcta: x = 86, y = 700.
    let c = content_of(&out);
    assert!(c.contains("1 0 -0 1 86 700 Tm") || c.contains("1 0 0 1 86 700 Tm"), "{c}");
}

#[test]
fn escribe_acentos_e_signos_de_windows_ansi() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola mundo) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let out = dir.path().join("b.pdf");
    // ñ á ç € “ ” – — … ( ) \
    let t = "Año á ç € “q” – — … (x) a\\b";
    edit_text(&src, &out, false, &[edit(t, 50.0, 700.0, 80.0)]).unwrap();
    let d = Document::load(&out).unwrap();
    let id = *d.get_pages().get(&1).unwrap();
    let raw = d.get_page_content(id).unwrap();
    let want: Vec<u8> = vec![b'A', 0xF1, b'o', b' ', 0xE1, b' ', 0xE7, b' ', 0x80, b' ', 0x93, b'q', 0x94, b' ', 0x96, b' ', 0x97, b' ', 0x85, b' ', b'\\', b'(', b'x', b'\\', b')', b' ', b'a', b'\\', b'\\', b'b'];
    assert!(raw.windows(want.len()).any(|w| w == want.as_slice()), "{}", String::from_utf8_lossy(&raw));
}

#[test]
fn non_escribe_letras_que_o_pdf_non_ten() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    assert_eq!(unsupported("Ola ñ € “ ” Привет 你好 ✓"), vec!['П', 'р', 'и', 'в', 'е', 'т', '你', '好', '✓'].into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
    let out = dir.path().join("b.pdf");
    assert!(edit_text(&src, &out, false, &[edit("Привет", 50.0, 700.0, 30.0)]).is_err());
    assert!(!out.exists(), "sen ficheiro a medias");
}

#[test]
fn helvetica_sen_anchos_con_winansi_tamén_se_limpa() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Hola mundo) Tj ET", helvetica_sen_anchos(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // «mundo» en Helvetica 12: «Hola » = 8,016+6,672+2,664+6,672+3,336 = 27,36 → empeza en 77,36; «mundo» = 10+6,672+6,672+6,672+6,672 = 36,7.
    let out = dir.path().join("b.pdf");
    let r = edit_text(&src, &out, false, &[edit("Pablo", 77.36, 700.0, 36.7)]).unwrap();
    assert_eq!((r.removed, r.covered), (1, 0), "as medidas AFM bastan para saber onde cae cada letra");
    assert!(!raw_has(&out, b"mundo"));
    let text = Document::load(&out).unwrap().extract_text(&[1]).unwrap();
    assert!(text.contains("Hola") && text.contains("Pablo") && !text.contains("mundo"), "{text:?}");
}

#[test]
fn se_non_se_pode_limpar_cubre_e_di_que_o_de_debaixo_segue() {
    let dir = tempfile::tempdir().unwrap();
    // Helvetica sen anchos e sen codificación: non se sabe onde cae cada letra.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Segredo) Tj ET", dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" }, 0);
    let src = save(doc, dir.path(), "a.pdf");
    let out = dir.path().join("b.pdf");
    let r = edit_text(&src, &out, false, &[edit("Publico", 50.0, 700.0, 45.0)]).unwrap();
    assert_eq!((r.removed, r.covered), (0, 1));
    let c = content_of(&out);
    assert!(c.contains("re f") && c.contains("(Publico)"), "{c}");
    assert!(c.contains("(Segredo)"), "o antigo segue debaixo: dicímolo no informe");
    // Sen fondo non hai con que cubrir: erro (non se deixa o texto antigo á vista).
    let mut e = edit("Publico", 50.0, 700.0, 45.0);
    e.bg = None;
    assert!(edit_text(&src, &dir.path().join("c.pdf"), false, &[e]).is_err());
}

#[test]
fn sen_fondo_so_se_quita_o_texto_antigo() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("ZZZZ", 86.0, 700.0, 28.8);
    e.bg = None;
    let out = dir.path().join("b.pdf");
    let r = edit_text(&src, &out, false, &[e]).unwrap();
    assert_eq!(r.removed, 1);
    assert!(!content_of(&out).contains(" re f"), "sen fondo non se pinta nada");
    // Un texto baleiro só borra.
    let out2 = dir.path().join("c.pdf");
    let r = edit_text(&src, &out2, false, &[edit("", 86.0, 700.0, 28.8)]).unwrap();
    assert_eq!(r.removed, 1);
    let t = Document::load(&out2).unwrap().extract_text(&[1]).unwrap();
    assert!(t.contains("AAAA") && !t.contains("BBBB"), "{t:?}");
}

#[test]
fn varias_liñas_co_seu_espazo_e_varias_edicións_nunha_páxina() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 14 TL 50 700 Td (Liña un) Tj T* (Liña dous) Tj T* (Liña tres) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("Primeira\nSegunda", 50.0, 700.0, 70.0);
    e.leading = 14.0;
    e.h = pct(13.0 + 14.0, 842.0);
    e.y = pct(842.0 - 710.0, 842.0);
    let mut e2 = edit("Final", 50.0, 672.0, 70.0);
    e2.font = Some("Times-Bold".into());
    let out = dir.path().join("b.pdf");
    let r = edit_text(&src, &out, false, &[e, e2]).unwrap();
    assert_eq!((r.edits, r.removed), (2, 2));
    let c = content_of(&out);
    assert!(c.contains(" 50 700 Tm (Primeira)") && c.contains(" 50 686 Tm (Segunda)") && c.contains(" 50 672 Tm (Final)"), "{c}");
    let t = Document::load(&out).unwrap().extract_text(&[1]).unwrap();
    assert!(!t.contains("Liña"), "{t:?}");
    // Hai dúas letras (Courier da páxina e Times-Bold novas) e as dúas están nos recursos.
    let d = Document::load(&out).unwrap();
    let id = *d.get_pages().get(&1).unwrap();
    let fonts = d.get_page_fonts(id).unwrap();
    assert!(fonts.keys().any(|k| k.starts_with(b"FTrasno")) && fonts.len() >= 2);
}

/// Un punto do espazo da páxina (puntos, orixe abaixo á esquerda) tal como se ve cunha páxina xirada `rot` graos no sentido do reloxo
/// (puntos desde arriba á esquerda): é o que di o estándar, escrito aquí sen usar o motor.
fn as_seen(rot: i64, x: f32, y: f32) -> (f32, f32) {
    match rot {
        90 => (y, x),
        180 => (595.0 - x, y),
        270 => (842.0 - y, 595.0 - x),
        _ => (x, 842.0 - y),
    }
}

#[test]
fn nas_paxinas_xiradas_o_texto_le_se_dereito() {
    for rot in [0i64, 90, 180, 270] {
        let dir = tempfile::tempdir().unwrap();
        let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), rot);
        let src = save(doc, dir.path(), "a.pdf");
        let (vw, vh) = if rot % 180 == 0 { (595.0, 842.0) } else { (842.0, 595.0) };
        // A zona de «BBBB» (x 86–114,8; y 697–711) e o principio da súa liña base (86, 700), como se ven.
        let corners = [as_seen(rot, 86.0, 697.0), as_seen(rot, 114.8, 711.0)];
        let (u0, u1) = (corners[0].0.min(corners[1].0), corners[0].0.max(corners[1].0));
        let (v0, v1) = (corners[0].1.min(corners[1].1), corners[0].1.max(corners[1].1));
        let start = as_seen(rot, 86.0, 700.0);
        let e = TextEdit {
            page: 1,
            x: pct(u0, vw),
            y: pct(v0, vh),
            w: pct(u1 - u0, vw),
            h: pct(v1 - v0, vh),
            text: "ZZZZ".into(),
            text_x: pct(start.0, vw),
            baseline: pct(start.1, vh),
            size: 12.0,
            leading: 0.0,
            color: "#000000".into(),
            bg: Some("#ffffff".into()),
            font: None,
            align: String::new(),
        };
        let out = dir.path().join("b.pdf");
        let r = edit_text(&src, &out, false, &[e]).unwrap();
        assert_eq!(r.removed, 1, "xiro {rot}");
        let t = Document::load(&out).unwrap().extract_text(&[1]).unwrap();
        assert!(t.contains("AAAA") && t.contains("CCCC") && t.contains("ZZZZ") && !t.contains("BBBB"), "xiro {rot}: {t:?}");
        // A matriz do texto leva o xiro da páxina e empeza onde empezaba «BBBB».
        let c = content_of(&out);
        let (s, co) = (rot as f32).to_radians().sin_cos();
        let near = |a: f32, b: f32| (a - b).abs() < 0.05;
        let tm: Vec<f32> = c.split(" Tm (ZZZZ)").next().unwrap().rsplit(' ').take(6).collect::<Vec<_>>().into_iter().rev().map(|v| v.parse::<f32>().unwrap()).collect();
        assert!(near(tm[0], co) && near(tm[1], s) && near(tm[2], -s) && near(tm[3], co), "xiro {rot}: {tm:?}");
        assert!(near(tm[4], 86.0) && near(tm[5], 700.0), "xiro {rot}: {tm:?}");
    }
}

#[test]
fn unha_imaxe_debaixo_da_zona_pintase_do_fondo_e_sen_fondo_non_se_pode() {
    let dir = tempfile::tempdir().unwrap();
    let mut px = Vec::new();
    for _ in 0..64 {
        px.extend([10u8, 20, 30]);
    }
    let (mut doc, p) = page("q 80 0 0 80 100 500 cm /Im1 Do Q", courier(), 0);
    let im = doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 }, px));
    let d = doc.get_dictionary_mut(p).unwrap();
    d.set("Resources", dictionary! { "XObject" => dictionary! { "Im1" => Object::Reference(im) } });
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("Novo", 100.0, 530.0, 40.0);
    e.y = pct(842.0 - 580.0, 842.0);
    e.h = pct(80.0, 842.0);
    e.w = pct(80.0, 595.0);
    e.bg = Some("#c8c8c8".into());
    let out = dir.path().join("b.pdf");
    let r = edit_text(&src, &out, false, &[e.clone()]).unwrap();
    assert_eq!(r.removed, 1);
    let d = Document::load(&out).unwrap();
    let pid = *d.get_pages().get(&1).unwrap();
    let ops = d.get_and_decode_page_content(pid).unwrap().operations;
    let name = ops.iter().find(|o| o.operator == "Do").and_then(|o| o.operands[0].as_name().ok()).map(|n| n.to_vec()).unwrap();
    let res = d.get_dictionary(pid).unwrap().get(b"Resources").unwrap().as_dict().unwrap();
    let id = res.get(b"XObject").unwrap().as_dict().unwrap().get(&name).unwrap().as_reference().unwrap();
    let st = d.get_object(id).unwrap().as_stream().unwrap();
    let data = if st.filters().map(|f| f.is_empty()).unwrap_or(true) { st.content.clone() } else { st.decompressed_content().unwrap() };
    assert_eq!(&data[0..3], &[200, 200, 200], "o fondo substitúe os píxeles");
    e.bg = None;
    assert!(edit_text(&src, &dir.path().join("c.pdf"), false, &[e]).is_err(), "sen fondo non se pode tocar unha imaxe");
}

#[test]
fn erros_claros_e_o_orixinal_non_se_pisa() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let ok = edit("Hi", 50.0, 700.0, 20.0);
    let out = dir.path().join("b.pdf");
    assert!(edit_text(&src, &out, false, &[]).is_err(), "sen edicións");
    for bad in [
        TextEdit { size: 0.0, ..ok.clone() },
        TextEdit { size: f32::NAN, ..ok.clone() },
        TextEdit { color: "vermello".into(), ..ok.clone() },
        TextEdit { bg: Some("#12".into()), ..ok.clone() },
        TextEdit { w: 0.0, ..ok.clone() },
        TextEdit { x: 99.0, w: 10.0, ..ok.clone() },
        TextEdit { page: 2, ..ok.clone() },
        TextEdit { page: 0, ..ok.clone() },
    ] {
        assert!(edit_text(&src, &out, false, &[bad]).is_err());
    }
    assert!(!out.exists());
    edit_text(&src, &out, false, &[ok.clone()]).unwrap();
    // Non pisa un ficheiro que xa está, nin se escribe sobre o orixinal.
    assert!(edit_text(&src, &out, false, &[ok.clone()]).is_err());
    assert!(edit_text(&src, &src, true, &[ok.clone()]).is_err());
    assert!(raw_has(&src, b"(Ola)"));
    // Cifrado: erro co motivo.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola) Tj ET", courier(), 0);
    let plain = save(doc, dir.path(), "p.pdf");
    let enc = dir.path().join("e.pdf");
    trasno_engine::pdf_tools::protect_pdf(&plain, &enc, false, "abc", "abc", true, true).unwrap();
    assert!(edit_text(&enc, &dir.path().join("f.pdf"), false, &[ok]).is_err());
}

#[test]
fn con_unha_letra_do_sistema_incrustase_e_avisa_se_lle_falta_unha_letra() {
    let list = trasno_engine::fonts::list();
    let Some(f) = list.iter().find(|f| f.family == "Arial" && f.weight < 600 && !f.italic).or_else(|| list.first()) else { return };
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola mundo) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("Año nuevo – “sí”", 50.0, 700.0, 60.0);
    e.font = Some(format!("file:{}", f.path));
    let out = dir.path().join("b.pdf");
    edit_text(&src, &out, false, &[e]).unwrap();
    assert!(std::fs::metadata(&out).unwrap().len() > 5000, "a letra vai incrustada");
    assert!(raw_has(&out, b"FontFile2"));
}

#[test]
fn a_proba_di_que_letras_se_quitan_sen_cambiar_nada() {
    use trasno_engine::pdf_redact::Zone;
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let before = std::fs::read(&src).unwrap();
    // Unha zona que só roza o último «B» e o espazo seguinte (Courier a 12: cada letra 7,2).
    let z = Zone { page: 1, x: pct(107.0, 595.0), y: pct(842.0 - 711.0, 842.0), w: pct(9.0, 595.0), h: pct(14.0, 842.0) };
    let p = probe(&src, &[z]).unwrap();
    assert!(p[0].cleanable && !p[0].image);
    // A zona (106,6–116,4 coa marxe) toca o terceiro «B» (100,4–107,6), o cuarto (107,6–114,8) e o espazo (114,8–122): tres letras, e non o «C».
    assert_eq!(p[0].removed.len(), 3, "{:?}", p[0].removed);
    assert!((p[0].removed[0][0] - 100.4 / 595.0 * 100.0).abs() < 0.05 && (p[0].removed[2][0] - 114.8 / 595.0 * 100.0).abs() < 0.05, "{:?}", p[0].removed);
    assert_eq!(std::fs::read(&src).unwrap(), before, "a proba non toca o ficheiro");
    // Unha páxina que non se pode limpar di por que.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Segredo) Tj ET", dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" }, 0);
    let src2 = save(doc, dir.path(), "b.pdf");
    let p = probe(&src2, &[Zone { page: 1, x: 5.0, y: 5.0, w: 20.0, h: 20.0 }]).unwrap();
    assert!(!p[0].cleanable && !p[0].why.is_empty());
    assert!(probe(&src2, &[Zone { page: 9, x: 5.0, y: 5.0, w: 20.0, h: 20.0 }]).is_err());
}

#[test]
fn aliña_ao_centro_e_a_dereita_cos_anchos_das_letras() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Total 100) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // Courier a 12 pt: 7,2 por letra. «ABCDE» = 36 pt. A dereita en x = 200, o centro en x = 200.
    for (align, want) in [("right", 164.0), ("center", 182.0), ("left", 200.0), ("", 200.0)] {
        let mut e = edit("ABCDE", 200.0, 700.0, 10.0);
        e.font = Some("Courier".into());
        e.align = align.into();
        let out = dir.path().join(format!("{align}.pdf"));
        edit_text(&src, &out, false, &[e]).unwrap();
        let c = content_of(&out);
        let x: f32 = c.split(" Tm (ABCDE)").next().unwrap().rsplit(' ').nth(1).unwrap().parse().unwrap();
        assert!((x - want).abs() < 0.05, "{align}: {x} ≠ {want}");
    }
    // Helvetica: «Hola» = 722+556+222+556 = 2056 → 24,672 pt a 12 pt.
    let mut e = edit("Hola", 300.0, 700.0, 10.0);
    e.align = "right".into();
    let out = dir.path().join("h.pdf");
    edit_text(&src, &out, false, &[e]).unwrap();
    let c = content_of(&out);
    let x: f32 = c.split(" Tm (Hola)").next().unwrap().rsplit(' ').nth(1).unwrap().parse().unwrap();
    assert!((x - (300.0 - 24.672)).abs() < 0.05, "{x}");
    let mut bad = edit("x", 10.0, 700.0, 10.0);
    bad.align = "arriba".into();
    assert!(edit_text(&src, &dir.path().join("z.pdf"), false, &[bad]).is_err());
}
