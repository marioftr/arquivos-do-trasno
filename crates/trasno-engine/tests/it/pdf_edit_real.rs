//! Editar texto en PDF de verdade: Word (Calibri, Times, Arial, Courier New incrustadas e subconxuntadas), Edge/Skia e pdf-lib
//! (Helvetica sen anchos). As posicións son as que le pdf.js (liña base desde arriba, en puntos); en `tests/fixtures/pdf`.

use lopdf::Document;
use std::path::PathBuf;
use trasno_engine::pdf_edit::{edit_text, probe, TextEdit};

fn f(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pdf").join(name)
}

/// A edición dunha liña como a calcula a app: da liña base (desde arriba) a 0,78 do tamaño por riba e 0,22 por debaixo.
fn line(page: u32, pw: f32, ph: f32, x: f32, base: f32, w: f32, size: f32, text: &str) -> TextEdit {
    let (zx, zy, zw, zh) = (x / pw * 100.0, (base - 0.78 * size) / ph * 100.0, w / pw * 100.0, size / ph * 100.0);
    TextEdit {
        page,
        x: zx,
        y: zy,
        w: zw,
        h: zh,
        text: text.into(),
        text_x: x / pw * 100.0,
        baseline: base / ph * 100.0,
        size,
        color: "#000000".into(),
        bg: Some("#ffffff".into()),
        font: Some("Helvetica".into()),
        ..Default::default()
    }
}

/// (ficheiro, páxina, ancho, alto, x, liña base, ancho do texto, tamaño, letras esperadas, texto con letras que a liña xa ten, letra do PDF)
const CASES: &[(&str, u32, f32, f32, f32, f32, f32, f32, usize, &str, &str)] = &[
    ("word.pdf", 1, 595.32, 841.92, 85.1, 89.9, 168.6, 20.0, 20, "Contrato de servizos", "Calibri-Bold"),
    ("word.pdf", 1, 595.32, 841.92, 85.1, 117.6, 280.0, 11.0, 63, "O prezo e de 12 € e a data de entrega", "Calibri"),
    ("word.pdf", 1, 595.32, 841.92, 85.1, 141.9, 262.9, 12.0, 51, "Clausula segunda: a Compañía pagará", "TimesNewRomanPS-ItalicMT"),
    ("word.pdf", 1, 595.32, 841.92, 301.4, 227.3, 42.0, 10.0, 7, "Servizo", "CourierNewPSMT"),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 79.5, 224.9, 24.0, 19, "Factura nº 2024", "Arial-BoldMT"),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 111.7, 244.6, 12.0, 44, "Total: 420,50 € María Núñez", "ArialMT"),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 137.2, 240.2, 11.2, 49, "Texto con serifa: “pagamento recibido”", "Georgia"),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 162.7, 105.6, 12.0, 16, "Código: AB-12345", "Consolas"),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 62.0, 204.0, 24.0, 17, "Informe trimestral", "Helvetica-Bold"),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 102.0, 294.8, 12.0, 52, "Responsable: Antonio Vazquez", "Helvetica"),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 152.0, 213.4, 14.0, 39, "Nota en serifa: revisar antes", "Times-Roman"),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 257.0, 151.4, 12.0, 28, "Texto sobre fondo azul claro", "Helvetica"),
    ("pdflib.pdf", 2, 420.0, 595.0, 40.0, 75.0, 182.9, 14.0, 27, "Liña dous da segunda", "Helvetica"),
];

#[test]
fn as_liñas_dos_pdf_reais_cambianse_no_sitio_e_cada_unha_con_so_as_suas_letras() {
    let dir = tempfile::tempdir().unwrap();
    for (n, (file, page, pw, ph, x, base, w, size, chars, _, font)) in CASES.iter().enumerate() {
        let e = line(*page, *pw, *ph, *x, *base, *w, *size, "Texto novo ñ €");
        let p = probe(&f(file), &[e.clone()]).unwrap();
        assert!(p[0].cleanable && p[0].inplace, "{file} liña {n}: {}", p[0].why);
        assert_eq!(p[0].font, *font, "{file} liña {n}: a letra do texto antigo");
        assert!((p[0].size - size).abs() < 0.1, "{file} liña {n}: tamaño {}", p[0].size);
        // Letras quitadas = as da liña (os espazos poden ir ou non como letra, e o kerning partir o texto en pezas).
        let got = p[0].removed.len();
        assert!(got + 3 >= *chars && got <= chars + 2, "{file} liña {n}: esperaba ~{chars} letras e quitaría {got}");
        let out = dir.path().join(format!("{n}.pdf"));
        let r = edit_text(&f(file), &out, false, &[e]).unwrap();
        assert_eq!((r.removed, r.covered, r.inplace), (1, 0, 1), "{file} liña {n}");
        let d = Document::load(&out).unwrap();
        let src = Document::load(f(file)).unwrap();
        assert_eq!(d.get_pages().len(), src.get_pages().len(), "as páxinas seguen sendo as mesmas");
        let t = d.extract_text(&[*page]).unwrap();
        assert!(t.contains("Texto novo ñ €") || t.contains("Texto novo"), "{file} liña {n}: {t:?}");
        // Só cambia esa liña: o resto do texto da páxina segue.
        let before = src.extract_text(&[*page]).unwrap();
        let kept = before.lines().filter(|l| l.trim().len() > 12).count();
        let still = before.lines().filter(|l| l.trim().len() > 12 && t.contains(l.trim())).count();
        assert!(still + 1 >= kept, "{file} liña {n}: perdéronse liñas: {t:?}");
    }
}

#[test]
fn con_letras_que_a_liña_ten_escribese_coa_letra_do_propio_pdf() {
    let dir = tempfile::tempdir().unwrap();
    for (n, (file, page, pw, ph, x, base, w, size, _, same, font)) in CASES.iter().enumerate() {
        let e = line(*page, *pw, *ph, *x, *base, *w, *size, same);
        let p = probe(&f(file), &[e.clone()]).unwrap();
        assert!(p[0].inplace && p[0].kept_font && p[0].bad.is_empty(), "{file} liña {n} ({font}): {:?}", p[0]);
        let out = dir.path().join(format!("k{n}.pdf"));
        edit_text(&f(file), &out, false, &[e]).unwrap();
        let d = Document::load(&out).unwrap();
        let id = *d.get_pages().get(page).unwrap();
        let fonts = d.get_page_fonts(id).unwrap();
        assert!(!fonts.keys().any(|k| k.starts_with(b"FTrasno")), "{file} liña {n}: non debe haber letras novas");
        let t = d.extract_text(&[*page]).unwrap();
        assert!(t.contains(same), "{file} liña {n}: {t:?} non leva {same:?}");
    }
}

#[test]
fn unha_zona_nunha_liña_non_quita_as_liñas_veciñas() {
    // «Primeira liña do bloque» (base 164,1) e «Segunda liña do bloque» (185,4) do Word, a 10 pt con 21,3 pt entre elas.
    let e = line(1, 595.32, 841.92, 85.1, 164.1, 108.9, 10.0, "x");
    let p = probe(&f("word.pdf"), &[e]).unwrap();
    let y0 = (164.1 - 7.8) / 841.92 * 100.0;
    let y1 = (164.1 + 2.2) / 841.92 * 100.0;
    // Todas as letras quitadas caen na liña (a caixa da letra pode asomar un chisco da zona).
    for r in &p[0].removed {
        assert!(r[1] + r[3] > y0 - 0.5 && r[1] < y1 + 0.5, "unha letra de fóra da liña: {r:?} (liña {y0}–{y1})");
    }
    assert!(!p[0].removed.is_empty());
}

#[test]
fn varias_edicions_na_mesma_paxina_e_en_paxinas_distintas() {
    let dir = tempfile::tempdir().unwrap();
    let a = line(1, 595.0, 842.0, 50.0, 62.0, 204.0, 24.0, "Primeira");
    let b = line(1, 595.0, 842.0, 50.0, 102.0, 294.8, 12.0, "Segunda");
    let c = line(2, 420.0, 595.0, 40.0, 75.0, 182.9, 14.0, "Terceira");
    let out = dir.path().join("m.pdf");
    let r = edit_text(&f("pdflib.pdf"), &out, false, &[a, b, c]).unwrap();
    assert_eq!((r.edits, r.removed, r.inplace), (3, 3, 3));
    let d = Document::load(&out).unwrap();
    let t1 = d.extract_text(&[1]).unwrap();
    let t2 = d.extract_text(&[2]).unwrap();
    assert!(t1.contains("Primeira") && t1.contains("Segunda") && t2.contains("Terceira"), "{t1:?} {t2:?}");
    assert!(!t1.contains("Informe") && !t1.contains("Responsable") && !t2.contains("Liña dous"), "{t1:?} {t2:?}");
}

/// Zonas e textos ao chou sobre os PDF reais: pode dar erro, pero nunca romper nin deixar un ficheiro ilexible.
#[test]
fn zonas_e_textos_ao_chou_non_rompen_o_pdf() {
    let dir = tempfile::tempdir().unwrap();
    let mut s: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut rnd = move || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        (s % 10_000) as f32 / 10_000.0
    };
    let textos = ["", " ", "\t", "a\r\nb", "x\n\n\ny", "Texto ñ € “a”", "日本語", "Привет", "😀", "((\\))", &"largo ".repeat(300)];
    let mut feitos = 0;
    for file in ["word.pdf", "edge.pdf", "pdflib.pdf", "scan.pdf"] {
        let pages = Document::load(f(file)).unwrap().get_pages().len() as u32;
        for k in 0..40 {
            let (x, y) = (rnd() * 90.0, rnd() * 90.0);
            let e = TextEdit {
                page: 1 + (k as u32 % pages),
                x,
                y,
                w: 1.0 + rnd() * (100.0 - x).min(60.0),
                h: 0.5 + rnd() * (100.0 - y).min(30.0),
                text: textos[(rnd() * textos.len() as f32) as usize % textos.len()].into(),
                text_x: x,
                baseline: y + 2.0,
                size: 4.0 + rnd() * 40.0,
                color: "#102030".into(),
                bg: if k % 3 == 0 { None } else { Some("#ffffff".into()) },
                font: Some("Helvetica".into()),
                align: match k % 3 { 0 => "left", 1 => "center", _ => "right" }.into(),
                ..Default::default()
            };
            let _ = probe(&f(file), &[e.clone()]);
            let out = dir.path().join(format!("{file}-{k}.pdf"));
            if edit_text(&f(file), &out, false, &[e]).is_ok() {
                let d = Document::load(&out).unwrap_or_else(|err| panic!("{file} {k}: ilexible: {err}"));
                let _ = d.extract_text(&[1]);
                feitos += 1;
            }
        }
    }
    assert!(feitos > 80, "demasiados erros: só {feitos} de 160 gardaron");
}
