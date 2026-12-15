//! Office de verdade: ficheiros feitos con Word, Excel e PowerPoint (e gardados tamén como OpenDocument), en `tests/fixtures/office`.
//! Os de proba á man (en `office_text.rs`) cobren os casos raros; estes comproban que o que escribe Office de verdade se le ben.
use trasno_engine::ebook::{to_markdown, to_text};
use trasno_engine::office_text::{convert, read, read_sheets, sheets_to_markdown, to_csv};

fn f(name: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/office").join(name)
}

#[test]
fn word_e_odt_len_titulos_enfase_listas_e_taboas() {
    for n in ["real.docx", "real.odt"] {
        let b = read(&f(n)).unwrap();
        assert_eq!(b.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["A noite", "O día"], "{n}");
        let md = to_markdown(&b);
        assert!(md.contains("Era unha *moi* **escura** noite, con acentos: ñ á ç."), "{n}\n{md}");
        assert!(md.contains("### Un subtítulo") && md.contains("- Primeiro\n- Segundo\n"), "{n}\n{md}");
        assert!(md.contains("Nome | Idade") && md.contains("Ana | 31"), "{n}\n{md}");
        let t = to_text(&b);
        assert!(t.contains("Chegou o sol."), "{n}\n{t}");
    }
}

#[test]
fn powerpoint_e_odp_len_diapositivas_e_notas() {
    for n in ["real.pptx", "real.odp"] {
        let b = read(&f(n)).unwrap();
        assert_eq!(b.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["Benvida", "Peche"], "{n}");
        let md = to_markdown(&b);
        assert!(md.contains("Primeiro punto") && md.contains("Segundo punto") && md.contains("> Nota do orador") && md.contains("Grazas"), "{n}\n{md}");
        assert!(!md.contains("\n1\n") && !md.contains("\n2\n"), "{n}: sen o número de diapositiva\n{md}");
    }
}

#[test]
fn excel_e_ods_len_celas_datas_e_follas() {
    let x = read_sheets(&f("real.xlsx")).unwrap();
    assert_eq!(x.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Datos", "Outra"]);
    assert_eq!(x[0].rows[0], vec!["Nome", "Cidade", "Data", "Total"]);
    assert_eq!(x[0].rows[1], vec!["Ana, a de Lugo", "Ourense", "2024-01-01", "0.3"], "data de Excel e cifra sen ruído binario");
    assert!(x[0].rows[2].is_empty());
    assert_eq!(x[0].rows[3], vec!["Fin", "", "2024-01-01 12:00", "TRUE"]);
    assert_eq!(x[1].rows[0], vec!["Texto con \"comiñas\""]);
    assert_eq!(x[1].rows[1], vec!["", "1234.5"]);
    let csv = to_csv(&x);
    assert_eq!(csv, "Nome,Cidade,Data,Total\r\n\"Ana, a de Lugo\",Ourense,2024-01-01,0.3\r\n\r\nFin,,2024-01-01 12:00,TRUE\r\n");
    assert!(sheets_to_markdown(&x).contains("## Outra"));
    let o = read_sheets(&f("real.ods")).unwrap();
    assert_eq!(o.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Datos", "Outra"]);
    assert_eq!(o[0].rows[0], vec!["Nome", "Cidade", "Data", "Total"]);
    assert_eq!(o[0].rows[1][0], "Ana, a de Lugo");
    assert_eq!(o[1].rows[0], vec!["Texto con \"comiñas\""]);
}

#[test]
fn os_ficheiros_reais_saen_a_epub_txt_e_md() {
    let d = tempfile::tempdir().unwrap();
    for (n, ext) in [("real.docx", "epub"), ("real.pptx", "epub"), ("real.odt", "md"), ("real.xlsx", "csv"), ("real.ods", "md")] {
        let out = convert(&f(n), &d.path().join(format!("{n}.{ext}")), false).unwrap();
        assert!(std::fs::metadata(&out).unwrap().len() > 50, "{n}");
    }
    let e = trasno_engine::ebook::info(&d.path().join("real.docx.epub")).unwrap();
    assert_eq!(e.chapters, 2);
}
