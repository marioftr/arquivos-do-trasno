//! Editar texto en PDF de verdade: Word (Calibri, Times, Arial, Courier New incrustadas e subconxuntadas), Edge/Skia e pdf-lib
//! (Helvetica sen anchos). As posicións son as que le pdf.js (liña base desde arriba, en puntos); en `tests/fixtures/pdf`.

use lopdf::Document;
use std::path::PathBuf;
use trasno_engine::pdf_edit::{edit_text, probe, TextEdit};
use trasno_engine::pdf_redact::Zone;

fn f(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/pdf").join(name)
}

/// A zona dunha liña como a calcula a app: da liña base (desde arriba) a 0,78 do tamaño por riba e 0,22 por debaixo.
fn line(page: u32, pw: f32, ph: f32, x: f32, base: f32, w: f32, size: f32) -> (Zone, TextEdit) {
    let (zx, zy, zw, zh) = (x / pw * 100.0, (base - 0.78 * size) / ph * 100.0, w / pw * 100.0, size / ph * 100.0);
    (
        Zone { page, x: zx, y: zy, w: zw, h: zh },
        TextEdit { page, x: zx, y: zy, w: zw, h: zh, text: "Texto novo ñ €".into(), text_x: x / pw * 100.0, baseline: base / ph * 100.0, size, leading: 0.0, color: "#000000".into(), bg: Some("#ffffff".into()), font: None, align: String::new() },
    )
}

/// (ficheiro, páxina, ancho, alto, x, liña base, ancho do texto, tamaño, letras esperadas)
const CASES: &[(&str, u32, f32, f32, f32, f32, f32, f32, usize)] = &[
    ("word.pdf", 1, 595.32, 841.92, 85.1, 89.9, 168.6, 20.0, 20),
    ("word.pdf", 1, 595.32, 841.92, 85.1, 117.6, 280.0, 11.0, 63),
    ("word.pdf", 1, 595.32, 841.92, 85.1, 141.9, 262.9, 12.0, 51),
    ("word.pdf", 1, 595.32, 841.92, 301.4, 227.3, 42.0, 10.0, 7),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 79.5, 224.9, 24.0, 19),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 111.7, 244.6, 12.0, 44),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 137.2, 240.2, 11.2, 49),
    ("edge.pdf", 1, 612.0, 792.0, 57.7, 162.7, 105.6, 12.0, 16),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 62.0, 204.0, 24.0, 17),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 102.0, 294.8, 12.0, 52),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 152.0, 213.4, 14.0, 39),
    ("pdflib.pdf", 1, 595.0, 842.0, 50.0, 257.0, 151.4, 12.0, 28),
    ("pdflib.pdf", 2, 420.0, 595.0, 40.0, 75.0, 182.9, 14.0, 27),
];

#[test]
fn as_liñas_dos_pdf_reais_quitanse_de_verdade_e_cada_unha_con_so_as_suas_letras() {
    let dir = tempfile::tempdir().unwrap();
    for (n, (file, page, pw, ph, x, base, w, size, chars)) in CASES.iter().enumerate() {
        let (z, e) = line(*page, *pw, *ph, *x, *base, *w, *size);
        let p = probe(&f(file), &[z]).unwrap();
        assert!(p[0].cleanable, "{file} liña {n}: {}", p[0].why);
        // Letras quitadas = as da liña (os espazos poden ir ou non como letra, e o kerning partir o texto en pezas).
        let got = p[0].removed.len();
        assert!(got + 3 >= *chars && got <= chars + 2, "{file} liña {n}: esperaba ~{chars} letras e quitaría {got}");
        let out = dir.path().join(format!("{n}.pdf"));
        let r = edit_text(&f(file), &out, false, &[e]).unwrap();
        assert_eq!((r.removed, r.covered), (1, 0), "{file} liña {n}");
        let d = Document::load(&out).unwrap();
        assert_eq!(d.get_pages().len(), Document::load(f(file)).unwrap().get_pages().len(), "as páxinas seguen sendo as mesmas");
    }
}

#[test]
fn unha_zona_nunha_liña_non_quita_as_liñas_veciñas() {
    // «Primeira liña do bloque» (base 164,1) e «Segunda liña do bloque» (185,4) do Word, a 10 pt con 21,3 pt entre elas.
    let (z, _) = line(1, 595.32, 841.92, 85.1, 164.1, 108.9, 10.0);
    let p = probe(&f("word.pdf"), &[z]).unwrap();
    let y0 = (164.1 - 7.8) / 841.92 * 100.0;
    let y1 = (164.1 + 2.2) / 841.92 * 100.0;
    // Todas as letras quitadas caen na liña (a caixa da letra pode asomar un chisco da zona).
    for r in &p[0].removed {
        assert!(r[1] + r[3] > y0 - 0.5 && r[1] < y1 + 0.5, "unha letra de fóra da liña: {r:?} (liña {y0}–{y1})");
    }
    assert!(!p[0].removed.is_empty());
}
