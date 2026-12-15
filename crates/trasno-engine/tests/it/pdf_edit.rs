//! Editar o texto dun PDF de verdade: o texto novo escríbese dentro do fluxo de contido, no lugar do antigo e coa letra do PDF;
//! o resto da páxina non se move; e o que non se pode garantir dise.

use lopdf::content::Content;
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
/// Courier sen codificación (a de por defecto do PDF: só ASCII).
fn courier() -> lopdf::Dictionary {
    dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier" }
}
/// Courier con WinAnsi: escribe acentos e signos de Windows.
fn courier_win() -> lopdf::Dictionary {
    dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Courier", "Encoding" => "WinAnsiEncoding" }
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
        color: "#000000".into(),
        bg: Some("#ffffff".into()),
        ..Default::default()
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
fn text_of(path: &Path) -> String {
    Document::load(path).unwrap().extract_text(&[1]).unwrap()
}

// ---- un intérprete mínimo do contido: onde cae cada letra (letras de 0,6 em, como Courier) -----------------------------

type M = [f32; 6];
fn mul(p: &M, q: &M) -> M {
    [p[0] * q[0] + p[1] * q[2], p[0] * q[1] + p[1] * q[3], p[2] * q[0] + p[3] * q[2], p[2] * q[1] + p[3] * q[3], p[4] * q[0] + p[5] * q[2] + q[4], p[4] * q[1] + p[5] * q[3] + q[5]]
}
fn nums(o: &[Object]) -> Vec<f32> {
    o.iter().map(|x| match x { Object::Integer(i) => *i as f32, Object::Real(r) => *r, _ => 0.0 }).collect()
}
/// Cada letra mostrada co seu (x, y) na páxina e a letra de recurso. Os bytes son códigos de Courier/WinAnsi (un byte por letra).
fn glyphs(content: &[u8]) -> Vec<(char, f32, f32, Vec<u8>)> {
    let ops = Content::decode(content).unwrap().operations;
    let mut out = Vec::new();
    let (mut ctm, mut tm, mut tlm): (M, M, M) = ([1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0], [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
    let mut stack: Vec<M> = Vec::new();
    let (mut fs, mut font, mut tl, mut tc, mut tw, mut th) = (0.0f32, Vec::new(), 0.0f32, 0.0f32, 0.0f32, 1.0f32);
    for op in ops {
        let v = nums(&op.operands);
        match op.operator.as_str() {
            "q" => stack.push(ctm),
            "Q" => ctm = stack.pop().unwrap_or(ctm),
            "cm" => ctm = mul(&[v[0], v[1], v[2], v[3], v[4], v[5]], &ctm),
            "BT" => {
                tm = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];
                tlm = tm;
            }
            "Tf" => {
                if let Some(Object::Name(n)) = op.operands.first() {
                    font = n.clone();
                }
                fs = v[1];
            }
            "TL" => tl = v[0],
            "Tc" => tc = v[0],
            "Tw" => tw = v[0],
            "Tz" => th = v[0] / 100.0,
            "Td" | "TD" => {
                tlm = mul(&[1.0, 0.0, 0.0, 1.0, v[0], v[1]], &tlm);
                tm = tlm;
            }
            "Tm" => {
                tlm = [v[0], v[1], v[2], v[3], v[4], v[5]];
                tm = tlm;
            }
            "T*" => {
                tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -tl], &tlm);
                tm = tlm;
            }
            "Tj" | "TJ" | "'" => {
                if op.operator == "'" {
                    tlm = mul(&[1.0, 0.0, 0.0, 1.0, 0.0, -tl], &tlm);
                    tm = tlm;
                }
                let items: Vec<Object> = match op.operands.last() {
                    Some(Object::Array(a)) => a.clone(),
                    Some(o) => vec![o.clone()],
                    None => vec![],
                };
                for it in items {
                    match it {
                        Object::String(b, _) => {
                            for ch in b {
                                let p = mul(&tm, &ctm);
                                out.push((ch as char, p[4], p[5], font.clone()));
                                let adv = (0.6 * fs + tc + if ch == b' ' { tw } else { 0.0 }) * th;
                                tm = mul(&[1.0, 0.0, 0.0, 1.0, adv, 0.0], &tm);
                            }
                        }
                        n => {
                            let x = nums(&[n])[0];
                            tm = mul(&[1.0, 0.0, 0.0, 1.0, -x / 1000.0 * fs * th, 0.0], &tm);
                        }
                    }
                }
            }
            _ => {}
        }
    }
    out
}
/// As letras da primeira páxina dun ficheiro.
fn gl(path: &Path) -> Vec<(char, f32, f32, Vec<u8>)> {
    let d = Document::load(path).unwrap();
    glyphs(&d.get_page_content(*d.get_pages().get(&1).unwrap()).unwrap())
}
fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 0.02
}
fn word_x(g: &[(char, f32, f32, Vec<u8>)], word: &str) -> Option<f32> {
    let s: String = g.iter().map(|x| x.0).collect();
    s.find(word).map(|i| g[s[..i].chars().count()].1)
}
fn run(src: &Path, e: TextEdit, dir: &Path, name: &str) -> (PathBuf, EditReport) {
    let out = dir.join(name);
    let r = edit_text(src, &out, false, &[e]).unwrap();
    (out, r)
}

// ------------------------------------------------------------------------------------------------------------------

#[test]
fn cambia_unha_palabra_no_mesmo_fluxo_e_con_a_mesma_letra() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // «BBBB» vai de x = 86 a 114,8 (Courier, 7,2 por letra).
    let (out, r) = run(&src, edit("XXXXXXX", 86.0, 700.0, 28.8), dir.path(), "b.pdf");
    assert_eq!((r.edits, r.removed, r.covered, r.inplace), (1, 1, 0, 1));
    let t = text_of(&out);
    assert!(t.contains("AAAA") && t.contains("CCCC") && t.contains("XXXXXXX"), "{t:?}");
    assert!(!t.contains("BBBB"), "{t:?}");
    assert!(!raw_has(&out, b"BBBB") && !raw_has(&out, b"42424242"), "o texto antigo segue no ficheiro");
    assert!(raw_has(&src, b"BBBB"), "o orixinal non se toca");
    // Dentro do mesmo bloque e coa mesma letra: sen sobreposición, sen letra nova, un só BT.
    let c = content_of(&out);
    assert_eq!(c.matches("BT").count(), 1, "{c}");
    assert!(!c.contains("FTrasno") && !c.contains(" re f") && !c.contains("rg"), "{c}");
    let d = Document::load(&out).unwrap();
    assert_eq!(d.get_page_fonts(*d.get_pages().get(&1).unwrap()).unwrap().len(), 1, "a páxina segue cunha soa letra");
    // «AAAA » queda onde estaba e o resto da liña vai detrás do texto novo («XXXXXXX» ten 3 letras máis).
    let g = glyphs(&d.get_page_content(*d.get_pages().get(&1).unwrap()).unwrap());
    assert!(near(word_x(&g, "AAAA").unwrap(), 50.0) && near(word_x(&g, "XXXXXXX").unwrap(), 86.0), "{g:?}");
    assert!(near(word_x(&g, "CCCC").unwrap(), 86.0 + 7.0 * 7.2 + 7.2), "{g:?}");
}

#[test]
fn o_que_vai_despois_no_mesmo_bloque_non_se_move() {
    let dir = tempfile::tempdir().unwrap();
    // Dous Tj seguidos: o segundo empeza onde remata o primeiro, sen Td. Cambiar o primeiro non o pode mover.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB) Tj (CCCC) Tj 0 -20 Td (DDDD) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let before = gl(&src);
    for (text, w) in [("X", 1), ("XXXXXXXXXXXXXXXXXXXX", 20), ("", 0)] {
        let (out, _) = run(&src, edit(text, 86.0, 700.0, 28.8), dir.path(), &format!("b{w}.pdf"));
        let d = Document::load(&out).unwrap();
        let g = glyphs(&d.get_page_content(*d.get_pages().get(&1).unwrap()).unwrap());
        assert!(near(word_x(&g, "CCCC").unwrap(), word_x(&before, "CCCC").unwrap()), "{text:?}: CCCC moveuse: {g:?}");
        assert!(near(word_x(&g, "DDDD").unwrap(), 50.0), "{text:?}: DDDD moveuse: {g:?}");
        assert!(near(word_x(&g, "AAAA").unwrap(), 50.0));
    }
}

#[test]
fn borrar_quita_o_texto_de_verdade_e_a_liña_pecha_o_oco() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let (out, r) = run(&src, edit("", 86.0, 700.0, 28.8), dir.path(), "b.pdf");
    assert_eq!((r.removed, r.inplace), (1, 1));
    let t = text_of(&out);
    assert!(t.contains("AAAA") && t.contains("CCCC") && !t.contains("BBBB"), "{t:?}");
    assert!(!content_of(&out).contains(" re f"), "sen fondo nin tapa: o texto quitouse de verdade");
    // Dentro da mesma liña o resto pecha o oco (como ao borrar nun editor); «AAAA» non se move.
    let g = gl(&out);
    assert!(near(word_x(&g, "AAAA").unwrap(), 50.0) && near(word_x(&g, "CCCC").unwrap(), 50.0 + 12.0 * 7.2 - 6.0 * 7.2), "{g:?}");
}

#[test]
fn escribe_acentos_e_signos_de_windows_ansi_coa_letra_do_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola mundo) Tj ET", courier_win(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // ñ á ç € “ ” – — … ( ) \
    let t = "Año á ç € “q” – — … (x) a\\b";
    let (out, r) = run(&src, edit(t, 50.0, 700.0, 80.0), dir.path(), "b.pdf");
    assert_eq!(r.inplace, 1);
    let d = Document::load(&out).unwrap();
    let id = *d.get_pages().get(&1).unwrap();
    let raw = d.get_page_content(id).unwrap();
    // A letra do PDF ten WinAnsi: os bytes van sen letra nova (en hexadecimal, sen escapar nada).
    let want = "41 F1 6F 20 E1 20 E7 20 80 20 93 71 94 20 96 20 97 20 85 20 28 78 29 20 61 5C 62".replace(' ', "");
    let hex: String = raw.iter().map(|b| format!("{b:02X}")).collect();
    let text: String = String::from_utf8_lossy(&raw).to_string();
    assert!(text.to_uppercase().contains(&want), "{text}\n{hex}");
    assert!(!text.contains("FTrasno"));
}

#[test]
fn se_a_letra_do_pdf_non_pode_escribir_unha_letra_usase_a_de_reserva_e_dise() {
    let dir = tempfile::tempdir().unwrap();
    // Courier sen codificación: só ASCII. A «ñ» non vai nela.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola mundo) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("Año nuevo", 50.0, 700.0, 80.0);
    e.font = Some("Times-Roman".into());
    let p = probe(&src, &[e.clone()]).unwrap();
    assert!(p[0].inplace && !p[0].kept_font && p[0].bad.is_empty() && p[0].font == "Courier", "{:?}", p[0]);
    let (out, r) = run(&src, e, dir.path(), "b.pdf");
    assert_eq!(r.inplace, 1);
    let c = content_of(&out);
    // Mesmo bloque, cambio de letra e volta á orixinal, e a «ñ» en WinAnsi (F1).
    assert!(c.contains("/FTrasno0 12 Tf") && c.contains("/F1 12 Tf"), "{c}");
    assert!(c.contains("<41F16F206E7565766F>") || c.to_uppercase().contains("41F16F20"), "{c}");
    assert_eq!(c.matches("BT").count(), 1, "{c}");
    // Co mesmo texto en ASCII, a de reserva non entra.
    let mut e = edit("Hola", 50.0, 700.0, 80.0);
    e.font = Some("Times-Roman".into());
    let p = probe(&src, &[e]).unwrap();
    assert!(p[0].kept_font);
}

#[test]
fn letras_que_ningunha_letra_ten_non_se_escriben() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola) Tj ET", courier_win(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    assert_eq!(unsupported("Ola ñ € “ ” Привет 你好 ✓"), vec!['П', 'р', 'и', 'в', 'е', 'т', '你', '好', '✓'].into_iter().collect::<std::collections::BTreeSet<_>>().into_iter().collect::<Vec<_>>());
    let e = edit("Привет ✓", 50.0, 700.0, 30.0);
    let p = probe(&src, &[e.clone()]).unwrap();
    assert!(p[0].bad.contains('П') && p[0].bad.contains('✓') && !p[0].bad.contains(' '), "{:?}", p[0].bad);
    let out = dir.path().join("b.pdf");
    assert!(edit_text(&src, &out, false, &[e]).is_err());
    assert!(!out.exists(), "sen ficheiro a medias");
}

#[test]
fn helvetica_sen_anchos_con_winansi_tamén_se_cambia() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Hola mundo) Tj ET", helvetica_sen_anchos(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // «mundo» en Helvetica 12: «Hola » = 8,016+6,672+2,664+6,672+3,336 = 27,36 → empeza en 77,36; «mundo» = 10+6,672+6,672+6,672+6,672 = 36,7.
    let (out, r) = run(&src, edit("Pablo", 77.36, 700.0, 36.7), dir.path(), "b.pdf");
    assert_eq!((r.removed, r.covered, r.inplace), (1, 0, 1), "as medidas AFM bastan para saber onde cae cada letra");
    assert!(!raw_has(&out, b"mundo"));
    let t = text_of(&out);
    assert!(t.contains("Hola") && t.contains("Pablo") && !t.contains("mundo"), "{t:?}");
}

#[test]
fn se_non_se_pode_limpar_cubre_e_di_que_o_de_debaixo_segue() {
    let dir = tempfile::tempdir().unwrap();
    // Helvetica sen anchos e sen codificación: non se sabe onde cae cada letra.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Segredo) Tj ET", dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" }, 0);
    let src = save(doc, dir.path(), "a.pdf");
    let (out, r) = run(&src, edit("Publico", 50.0, 700.0, 45.0), dir.path(), "b.pdf");
    assert_eq!((r.removed, r.covered, r.inplace), (0, 1, 0));
    let c = content_of(&out);
    assert!(c.contains("re f") && c.contains("(Publico)"), "{c}");
    assert!(c.contains("(Segredo)"), "o antigo segue debaixo: dicímolo no informe");
    let p = probe(&src, &[edit("Publico", 50.0, 700.0, 45.0)]).unwrap();
    assert!(!p[0].cleanable && !p[0].why.is_empty() && !p[0].inplace);
    // Sen fondo non hai con que cubrir: erro (non se deixa o texto antigo á vista).
    let mut e = edit("Publico", 50.0, 700.0, 45.0);
    e.bg = None;
    assert!(edit_text(&src, &dir.path().join("c.pdf"), false, &[e]).is_err());
}

#[test]
fn varias_liñas_con_t_estrela_e_liñas_que_sobran() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 14 TL 50 700 Td (Linea un) Tj T* (Linea dous) Tj T* (Linea tres) Tj ET", courier_win(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let mk = |text: &str| {
        let mut e = edit(text, 50.0, 700.0, 70.0);
        e.leading = 14.0;
        e.h = pct(13.0 + 14.0, 842.0);
        e.y = pct(842.0 - 710.0, 842.0);
        e
    };
    // Dúas liñas novas por dúas antigas: cada unha no seu sitio, e a terceira non se toca.
    let (out, _) = run(&src, mk("Primeira\nSegunda"), dir.path(), "b.pdf");
    let g = gl(&out);
    let y = |w: &str| g.iter().find(|x| x.0 == w.chars().next().unwrap()).map(|x| x.2);
    assert_eq!(word_x(&g, "Primeira").map(|x| x.round()), Some(50.0), "{g:?}");
    assert_eq!(word_x(&g, "Segunda").map(|x| x.round()), Some(50.0), "{g:?}");
    assert!(near(g.iter().find(|x| x.0 == 'P').unwrap().2, 700.0) && near(g.iter().find(|x| x.0 == 'S' && x.2 < 699.0).unwrap().2, 686.0), "{g:?}");
    assert!(near(g.iter().rev().find(|x| x.0 == 't').unwrap().2, 672.0), "a terceira liña non se move: {g:?}");
    assert!(y("L").is_some());
    let t = text_of(&out);
    assert!(t.contains("Primeira") && t.contains("Segunda") && t.contains("Linea tres") && !t.contains("Linea un") && !t.contains("Linea dous"), "{t:?}");
    assert_eq!(content_of(&out).matches("BT").count(), 1, "sen bloques novos");

    // Tres liñas novas por unha soa antiga: as que sobran van debaixo coa mesma letra, ao final da páxina.
    let mut e = edit("Un\nDous\nTres", 50.0, 700.0, 70.0);
    e.leading = 14.0;
    e.h = pct(13.0, 842.0);
    let (out, _) = run(&src, e, dir.path(), "c.pdf");
    let c = content_of(&out);
    assert_eq!(c.matches("BT").count(), 3, "o orixinal e as dúas liñas que sobran: {c}");
    let g = gl(&out);
    assert!(near(g.iter().find(|x| x.0 == 'D').unwrap().2, 686.0), "{g:?}");
    assert!(near(g.iter().find(|x| x.0 == 'T').unwrap().2, 672.0), "{g:?}");
    // Menos liñas que antes: as que sobran quítanse.
    let mut e = edit("Só unha", 50.0, 700.0, 70.0);
    e.leading = 14.0;
    e.h = pct(13.0 + 28.0, 842.0);
    e.y = pct(842.0 - 710.0, 842.0);
    let (out, _) = run(&src, e, dir.path(), "d.pdf");
    let t = text_of(&out);
    assert!(t.contains("Só unha") && !t.contains("Linea"), "{t:?}");
}

#[test]
fn cambiar_a_cor_ou_o_tamaño_volve_ao_estado_de_antes() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 0 0 1 rg 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // Sen tocar a cor nin o tamaño, o texto novo hereda os do antigo: azul, 12.
    let (out, _) = run(&src, edit("XXXX", 86.0, 700.0, 28.8), dir.path(), "b.pdf");
    let c = content_of(&out);
    assert_eq!(c.matches("rg").count(), 1, "{c}");
    let p = probe(&src, &[edit("XXXX", 86.0, 700.0, 28.8)]).unwrap();
    assert_eq!((p[0].color.clone(), p[0].size), (Some("#0000ff".to_string()), 12.0));
    // Con cor e tamaño elixidos: cambian só para o texto novo e despois todo volve á cor azul e ao tamaño 12.
    let mut e = edit("XXXX", 86.0, 700.0, 28.8);
    e.custom_size = true;
    e.size = 20.0;
    e.custom_color = true;
    e.color = "#ff0000".into();
    let (out, _) = run(&src, e, dir.path(), "c.pdf");
    let c = content_of(&out);
    let red = c.find("1 0 0 rg").expect(&c);
    let big = c.find("/F1 20 Tf").expect(&c);
    let small = big + c[big..].find("/F1 12 Tf").expect(&c);
    let blue = red + c[red..].find("0 0 1 rg").expect(&c);
    assert!(red < big && big < small && small < blue, "cor e tamaño novos só para o texto novo, e despois como estaban: {c}");
    let tail = c.find("<20434343 43>".replace(' ', "").as_str()).or_else(|| c.to_lowercase().find("43434343")).expect(&c);
    assert!(tail > blue, "«CCCC» vai despois, co tamaño e a cor de sempre: {c}");
    let d = Document::load(&out).unwrap();
    let g = glyphs(&d.get_page_content(*d.get_pages().get(&1).unwrap()).unwrap());
    // O texto novo a 20 pt (letras de 12) e o resto da liña detrás dela, a 12 pt (7,2 por letra).
    assert!(near(word_x(&g, "CCCC").unwrap(), 50.0 + 5.0 * 7.2 + 4.0 * 12.0 + 7.2), "{g:?}");
}

#[test]
fn aliña_ao_centro_e_a_dereita_manteñendo_o_extremo_do_texto_antigo() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 200 700 Td (Total 100) Tj ET", courier_win(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    // «Total 100» = 9 letras · 7,2 = 64,8 → de x = 200 a 264,8. Novo: «ABCDE» = 36.
    for (align, want) in [("left", 200.0), ("", 200.0), ("center", 200.0 + (64.8 - 36.0) / 2.0), ("right", 264.8 - 36.0)] {
        let mut e = edit("ABCDE", 200.0, 700.0, 64.8);
        e.align = align.into();
        let (out, _) = run(&src, e, dir.path(), &format!("{}.pdf", if align.is_empty() { "def" } else { align }));
        let d = Document::load(&out).unwrap();
        let g = glyphs(&d.get_page_content(*d.get_pages().get(&1).unwrap()).unwrap());
        let x = word_x(&g, "ABCDE").unwrap();
        assert!(near(x, want), "{align}: {x} ≠ {want}");
    }
    let mut bad = edit("x", 10.0, 700.0, 10.0);
    bad.align = "arriba".into();
    assert!(edit_text(&src, &dir.path().join("z.pdf"), false, &[bad]).is_err());
}

fn as_seen(rot: i64, x: f32, y: f32) -> (f32, f32) {
    match rot {
        90 => (y, x),
        180 => (595.0 - x, y),
        270 => (842.0 - y, 595.0 - x),
        _ => (x, 842.0 - y),
    }
}

#[test]
fn nas_paxinas_xiradas_o_texto_cambia_no_sitio_e_le_se_dereito() {
    for rot in [0i64, 90, 180, 270] {
        let dir = tempfile::tempdir().unwrap();
        let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), rot);
        let src = save(doc, dir.path(), "a.pdf");
        let (vw, vh) = if rot % 180 == 0 { (595.0, 842.0) } else { (842.0, 595.0) };
        // A zona de «BBBB» (x 86–114,8; y 697–711), como se ve.
        let corners = [as_seen(rot, 86.0, 697.0), as_seen(rot, 114.8, 711.0)];
        let (u0, u1) = (corners[0].0.min(corners[1].0), corners[0].0.max(corners[1].0));
        let (v0, v1) = (corners[0].1.min(corners[1].1), corners[0].1.max(corners[1].1));
        let e = TextEdit { page: 1, x: pct(u0, vw), y: pct(v0, vh), w: pct(u1 - u0, vw), h: pct(v1 - v0, vh), text: "ZZZZ".into(), size: 12.0, color: "#000000".into(), bg: Some("#ffffff".into()), ..Default::default() };
        let (out, r) = run(&src, e, dir.path(), "b.pdf");
        assert_eq!((r.removed, r.inplace), (1, 1), "xiro {rot}");
        let t = text_of(&out);
        assert!(t.contains("AAAA") && t.contains("CCCC") && t.contains("ZZZZ") && !t.contains("BBBB"), "xiro {rot}: {t:?}");
        // O texto non se tocou nin se girou: sen matriz nova e sen letra nova (a páxina xa leva o xiro).
        let c = content_of(&out);
        assert!(!c.contains("Tm") && !c.contains("FTrasno") && c.matches("BT").count() == 1, "xiro {rot}: {c}");
        let g = gl(&out);
        assert!(near(word_x(&g, "ZZZZ").unwrap(), 86.0) && near(word_x(&g, "CCCC").unwrap(), 86.0 + 28.8 + 7.2), "xiro {rot}: {g:?}");
    }
}

#[test]
fn unha_imaxe_sen_texto_pintase_do_fondo_e_o_texto_novo_vai_por_riba() {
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
    let (out, r) = run(&src, e.clone(), dir.path(), "b.pdf");
    assert_eq!((r.removed, r.inplace), (1, 0), "non hai texto no sitio: vai por riba");
    let d = Document::load(&out).unwrap();
    let pid = *d.get_pages().get(&1).unwrap();
    let ops = d.get_and_decode_page_content(pid).unwrap().operations;
    let name = ops.iter().find(|o| o.operator == "Do").and_then(|o| o.operands[0].as_name().ok()).map(|n| n.to_vec()).unwrap();
    let res = d.get_dictionary(pid).unwrap().get(b"Resources").unwrap().as_dict().unwrap();
    let id = res.get(b"XObject").unwrap().as_dict().unwrap().get(&name).unwrap().as_reference().unwrap();
    let st = d.get_object(id).unwrap().as_stream().unwrap();
    let data = if st.filters().map(|f| f.is_empty()).unwrap_or(true) { st.content.clone() } else { st.decompressed_content().unwrap() };
    assert_eq!(&data[0..3], &[200, 200, 200], "o fondo substitúe os píxeles");
    assert!(text_of(&out).contains("Novo"));
    assert!(probe(&src, &[e.clone()]).unwrap()[0].image);
    e.bg = None;
    assert!(edit_text(&src, &dir.path().join("c.pdf"), false, &[e]).is_err(), "sen fondo non se pode tocar unha imaxe");
}

#[test]
fn texto_sobre_unha_imaxe_cambia_sen_tocar_a_imaxe() {
    let dir = tempfile::tempdir().unwrap();
    let mut px = Vec::new();
    for _ in 0..64 {
        px.extend([10u8, 20, 30]);
    }
    let (mut doc, p) = page("q 200 0 0 100 40 650 cm /Im1 Do Q BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier(), 0);
    let im = doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 }, px.clone()));
    let fo = doc_font(&mut doc);
    doc.get_dictionary_mut(p).unwrap().set("Resources", dictionary! { "XObject" => dictionary! { "Im1" => Object::Reference(im) }, "Font" => dictionary! { "F1" => fo } });
    let src = save(doc, dir.path(), "a.pdf");
    let (out, r) = run(&src, edit("XXXX", 86.0, 700.0, 28.8), dir.path(), "b.pdf");
    assert_eq!((r.inplace, r.covered), (1, 0));
    let d = Document::load(&out).unwrap();
    let pid = *d.get_pages().get(&1).unwrap();
    let ops = d.get_and_decode_page_content(pid).unwrap().operations;
    let name = ops.iter().find(|o| o.operator == "Do").and_then(|o| o.operands[0].as_name().ok()).map(|n| n.to_vec()).unwrap();
    let res = d.get_dictionary(pid).unwrap().get(b"Resources").unwrap().as_dict().unwrap();
    let id = res.get(b"XObject").unwrap().as_dict().unwrap().get(&name).unwrap().as_reference().unwrap();
    let st = d.get_object(id).unwrap().as_stream().unwrap();
    assert_eq!(st.content, px, "a imaxe non se repinta: o texto cambiouse por encima dela");
    assert!(text_of(&out).contains("XXXX"));
}

fn doc_font(doc: &mut Document) -> Object {
    Object::Reference(doc.add_object(courier()))
}

#[test]
fn texto_invisible_dunha_dixitalizacion_con_ocr_non_conta_como_texto_no_sitio() {
    let dir = tempfile::tempdir().unwrap();
    // Imaxe + capa de texto invisible (modo 3): o que se ve é a imaxe.
    let mut px = Vec::new();
    for _ in 0..64 {
        px.extend([255u8, 255, 255]);
    }
    let (mut doc, p) = page("q 300 0 0 100 40 650 cm /Im1 Do Q BT 3 Tr /F1 12 Tf 50 700 Td (Recibo antigo) Tj ET", courier(), 0);
    let im = doc.add_object(Stream::new(dictionary! { "Type" => "XObject", "Subtype" => "Image", "Width" => 8, "Height" => 8, "ColorSpace" => "DeviceRGB", "BitsPerComponent" => 8 }, px));
    let fo = doc_font(&mut doc);
    doc.get_dictionary_mut(p).unwrap().set("Resources", dictionary! { "XObject" => dictionary! { "Im1" => Object::Reference(im) }, "Font" => dictionary! { "F1" => fo } });
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("Recibo novo", 50.0, 700.0, 90.0);
    e.bg = Some("#ffffff".into());
    let (out, r) = run(&src, e, dir.path(), "b.pdf");
    assert_eq!(r.inplace, 0, "o texto invisible non se edita no sitio: escribirase visible por riba");
    let c = content_of(&out);
    assert!(!c.contains("antigo") && !raw_has(&out, b"Recibo antigo"), "o OCR antigo quitouse");
    assert!(c.contains("Recibo novo") || text_of(&out).contains("Recibo novo"));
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
    e.custom_font = true;
    let (out, _) = run(&src, e, dir.path(), "b.pdf");
    assert!(std::fs::metadata(&out).unwrap().len() > 5000, "a letra vai incrustada");
    assert!(raw_has(&out, b"FontFile2"));
    let c = content_of(&out);
    assert!(c.contains("/FTrasno0 12 Tf") && c.contains("/F1 12 Tf"), "{c}");
    assert_eq!(c.matches("BT").count(), 1);
}

#[test]
fn escoller_unha_letra_vale_sempre_aínda_que_a_do_pdf_poida() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Ola mundo) Tj ET", courier_win(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let mut e = edit("Hola", 50.0, 700.0, 60.0);
    e.font = Some("Times-Bold".into());
    let (out, _) = run(&src, e.clone(), dir.path(), "a2.pdf");
    assert!(!content_of(&out).contains("FTrasno"), "sen elixir, usa a do PDF");
    e.custom_font = true;
    let (out, _) = run(&src, e, dir.path(), "b.pdf");
    let c = content_of(&out);
    assert!(c.contains("/FTrasno0 12 Tf") && c.contains("/F1 12 Tf"), "{c}");
}

#[test]
fn a_proba_di_letras_que_se_quitan_letra_cor_e_se_vale_sen_cambiar_nada() {
    let dir = tempfile::tempdir().unwrap();
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (AAAA BBBB CCCC) Tj ET", courier_win(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let before = std::fs::read(&src).unwrap();
    // Unha zona que cobre os dous «B» do medio (x 93,2–107,6) e roza os veciños.
    let mut e = edit("Ñ", 93.2, 700.0, 14.4);
    e.text = "Ñ".into();
    let p = probe(&src, &[e]).unwrap();
    assert!(p[0].cleanable && !p[0].image && p[0].inplace && p[0].kept_font);
    assert_eq!((p[0].font.as_str(), p[0].size, p[0].color.as_deref()), ("Courier", 12.0, Some("#000000")));
    assert_eq!(p[0].removed.len(), 2, "{:?}", p[0].removed);
    assert!((p[0].removed[0][0] - 93.2 / 595.0 * 100.0).abs() < 0.05 && (p[0].removed[1][0] - 100.4 / 595.0 * 100.0).abs() < 0.05, "{:?}", p[0].removed);
    assert_eq!(std::fs::read(&src).unwrap(), before, "a proba non toca o ficheiro");
    // Unha páxina que non se pode limpar di por que.
    let (doc, _) = page("BT /F1 12 Tf 50 700 Td (Segredo) Tj ET", dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" }, 0);
    let src2 = save(doc, dir.path(), "b.pdf");
    let z = TextEdit { page: 1, x: 5.0, y: 5.0, w: 20.0, h: 20.0, size: 12.0, color: "#000000".into(), ..Default::default() };
    let p = probe(&src2, &[z.clone()]).unwrap();
    assert!(!p[0].cleanable && !p[0].why.is_empty());
    assert!(probe(&src2, &[TextEdit { page: 9, ..z }]).is_err());
}

#[test]
fn a_zona_dunha_liña_non_leva_as_liñas_veciñas_nin_os_espazos_do_lado() {
    let dir = tempfile::tempdir().unwrap();
    // Liñas a 12 pt con só 10 pt entre elas (as caixas das letras chegan ás veciñas).
    let (doc, _) = page("BT /F1 12 Tf 10 TL 50 700 Td (AAAA BBBB CCCC) Tj T* (DDDD EEEE FFFF) Tj T* (GGGG HHHH IIII) Tj ET", courier(), 0);
    let src = save(doc, dir.path(), "a.pdf");
    let (out, r) = run(&src, edit("XX", 86.0, 690.0, 28.8), dir.path(), "b.pdf");
    assert_eq!(r.inplace, 1);
    let t = text_of(&out);
    assert!(t.contains("AAAA BBBB CCCC") && t.contains("DDDD XX FFFF") && t.contains("GGGG HHHH IIII"), "{t:?}");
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
fn tipografia_type0_con_tounicode_so_escribe_os_glifos_que_ten() {
    let dir = tempfile::tempdir().unwrap();
    // Type0 Identity-H subconxuntada: o ToUnicode só ten A, B e espazo (códigos 1, 2 e 3). Cada letra mide 600.
    let mut doc = Document::with_version("1.5");
    let ff = doc.add_object(Stream::new(dictionary! {}, vec![0u8; 8]));
    let fd = doc.add_object(dictionary! { "Type" => "FontDescriptor", "FontName" => "ABCDEF+Fonte", "Flags" => 32, "FontFile2" => ff });
    let cid = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "CIDFontType2", "BaseFont" => "ABCDEF+Fonte", "DW" => 600, "FontDescriptor" => fd,
        "CIDSystemInfo" => dictionary! { "Registry" => Object::string_literal("Adobe"), "Ordering" => Object::string_literal("Identity"), "Supplement" => 0 } });
    let tu = doc.add_object(Stream::new(dictionary! {}, b"2 beginbfchar <0001> <0041> <0002> <0042> endbfchar 1 beginbfchar <0003> <0020> endbfchar".to_vec()));
    let font = doc.add_object(dictionary! { "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+Fonte", "Encoding" => "Identity-H", "DescendantFonts" => vec![Object::Reference(cid)], "ToUnicode" => tu });
    let c = doc.add_object(Stream::new(dictionary! {}, b"BT /F1 12 Tf 50 700 Td <0001000200030001> Tj ET".to_vec()));
    let pages_id = doc.new_object_id();
    let p = doc.add_object(dictionary! { "Type" => "Page", "Parent" => pages_id, "MediaBox" => vec![0.into(), 0.into(), 595.into(), 842.into()], "Contents" => c, "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } } });
    doc.objects.insert(pages_id, Object::Dictionary(dictionary! { "Type" => "Pages", "Kids" => vec![Object::Reference(p)], "Count" => 1 }));
    let cat = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", cat);
    let src = save(doc, dir.path(), "a.pdf");
    // «AB A» (4 glifos de 7,2): a zona cobre «B A» (x 57,2–79,2).
    let ab = probe(&src, &[edit("BA AB", 57.2, 700.0, 21.6)]).unwrap();
    assert!(ab[0].inplace && ab[0].kept_font, "só A, B e espazo: vale a letra do PDF: {:?}", ab[0]);
    let (out, _) = run(&src, edit("BA AB", 57.2, 700.0, 21.6), dir.path(), "b.pdf");
    let c = content_of(&out);
    assert!(c.contains("<0002000100030001000200") || c.to_uppercase().contains("0002000100030001"), "{c}");
    assert!(!c.contains("FTrasno"));
    // Unha «C» non está no subconxunto: úsase a de reserva (Helvetica) e dise.
    let mut e = edit("ABC", 57.2, 700.0, 21.6);
    e.font = Some("Helvetica".into());
    let p = probe(&src, &[e.clone()]).unwrap();
    assert!(p[0].inplace && !p[0].kept_font && p[0].bad.is_empty(), "{:?}", p[0]);
    let (out, _) = run(&src, e, dir.path(), "c.pdf");
    assert!(content_of(&out).contains("/FTrasno0"));
}
