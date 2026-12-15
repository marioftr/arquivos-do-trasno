//! Libros e cómics con ficheiros estragados ou raros: dan un erro claro e nunca fan caer o programa.

use std::io::Write;
use trasno_engine::{comic, ebook};

fn zip_with(path: &std::path::Path, entries: &[(&str, &[u8])]) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
    let o = zip::write::SimpleFileOptions::default();
    for (n, b) in entries {
        w.start_file(*n, o).unwrap();
        w.write_all(b).unwrap();
    }
    w.finish().unwrap();
}

#[test]
fn ficheiros_estragados_dan_erro_sen_caer() {
    let d = tempfile::tempdir().unwrap();
    let basura: Vec<u8> = (0..4096u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    // Bytes ao chou, un ZIP cortado a medias e un ZIP sen o que fai falta.
    let ok = d.path().join("ok.cbz");
    zip_with(&ok, &[("a.png", &basura), ("b.png", &basura)]);
    let cortado = std::fs::read(&ok).unwrap();
    for (nome, bytes) in [("a", basura.clone()), ("b", cortado[..cortado.len() / 2].to_vec()), ("c", Vec::new())] {
        for ext in ["epub", "fb2", "cbz"] {
            let p = d.path().join(format!("{nome}.{ext}"));
            std::fs::write(&p, &bytes).unwrap();
            let _ = ebook::info(&p);
            let _ = ebook::outline(&p);
            let _ = ebook::chapter(&p, 0);
            let _ = ebook::cover(&p);
            let _ = ebook::read_meta(&p);
            let _ = comic::info(&p);
            let _ = comic::pages(&p);
            let _ = comic::page_bytes(&p, 0);
            let _ = ebook::convert(&p, &d.path().join(format!("{nome}-{ext}.txt")), false);
        }
    }
    let sen_opf = d.path().join("sen-opf.epub");
    zip_with(&sen_opf, &[("mimetype", b"application/epub+zip")]);
    assert!(ebook::info(&sen_opf).is_err());
}

#[test]
fn fb2_con_cabeceira_rara_e_sen_corpo() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("x.fb2");
    std::fs::write(&p, "<?xml version=\"1.0\" encoding=é?><FictionBook><description><title-info><book-title>Sen corpo</book-title></title-info></description></FictionBook>").unwrap();
    let i = ebook::info(&p).unwrap();
    assert_eq!(i.meta.title, "Sen corpo");
    assert_eq!(i.chapters, 0);
    assert!(ebook::convert(&p, &d.path().join("x.txt"), false).is_err());
}

#[test]
fn epub_con_capitulo_cifrado_e_outro_normal_le_o_normal() {
    let d = tempfile::tempdir().unwrap();
    let p = d.path().join("m.epub");
    zip_with(
        &p,
        &[
            ("mimetype", b"application/epub+zip"),
            ("META-INF/container.xml", b"<container><rootfiles><rootfile full-path=\"c.opf\"/></rootfiles></container>"),
            ("META-INF/encryption.xml", b"<encryption><EncryptedData><EncryptionMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#aes128-cbc\"/><CipherData><CipherReference URI=\"a.xhtml\"/></CipherData></EncryptedData></encryption>"),
            ("c.opf", b"<package version=\"3.0\"><metadata xmlns:dc=\"x\"><dc:title>M</dc:title></metadata><manifest><item id=\"a\" href=\"a.xhtml\" media-type=\"application/xhtml+xml\"/><item id=\"b\" href=\"b.xhtml\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"a\"/><itemref idref=\"b\"/></spine></package>"),
            ("a.xhtml", &[0x8f, 0x12, 0xe3, 0x00]),
            ("b.xhtml", b"<html><body><h1>Aberto</h1><p>Texto legible.</p></body></html>"),
        ],
    );
    let i = ebook::info(&p).unwrap();
    assert_eq!(i.chapters, 1);
    let out = d.path().join("m.txt");
    ebook::convert(&p, &out, false).unwrap();
    assert!(std::fs::read_to_string(out).unwrap().contains("Texto legible."));
}
