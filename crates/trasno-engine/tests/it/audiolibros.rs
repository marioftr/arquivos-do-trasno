//! Audiolibros: capítulos dun M4B, sacar os elixidos e xuntar ficheiros nun M4B con capítulos.

use std::path::{Path, PathBuf};
use trasno_engine::audiobook::{chapters, join_audiobook, split_chapters};
use trasno_engine::ffmpeg;

fn ff(args: &[&str]) {
    let o = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap()).args(["-v", "error", "-y"]).args(args).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
}

fn tone(dir: &Path, name: &str, freq: u32, secs: u32, title: Option<&str>) -> PathBuf {
    let p = dir.join(name);
    let src = format!("sine=f={freq}:r=22050:d={secs}");
    let mut a = vec!["-f", "lavfi", "-i", &src, "-ac", "1"];
    let t = title.map(|t| format!("title={t}"));
    if let Some(t) = &t {
        a.extend(["-metadata", t.as_str()]);
    }
    a.push(p.to_str().unwrap());
    ff(&a);
    p
}

/// Un M4B de 9 s con tres capítulos de 3 s.
fn m4b(dir: &Path) -> PathBuf {
    let meta = dir.join("meta.txt");
    std::fs::write(&meta, ";FFMETADATA1\ntitle=Libro de proba\nartist=Ana Pena\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=0\nEND=3000\ntitle=Un: comezo?\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=3000\nEND=6000\ntitle=O medio\n[CHAPTER]\nTIMEBASE=1/1000\nSTART=6000\nEND=9000\ntitle=O final\n").unwrap();
    let out = dir.join("libro.m4b");
    ff(&["-f", "lavfi", "-i", "sine=f=330:r=22050:d=9", "-i", meta.to_str().unwrap(), "-map", "0:a", "-map_metadata", "1", "-map_chapters", "1", "-c:a", "aac", "-b:a", "48k", "-f", "ipod", out.to_str().unwrap()]);
    out
}

fn dur(p: &Path) -> f64 {
    ffmpeg::probe(p).unwrap()["format"]["duration"].as_str().unwrap().parse().unwrap()
}

#[test]
fn le_os_capitulos_dun_m4b() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let c = chapters(&m4b(d.path())).unwrap();
    assert_eq!(c.len(), 3);
    assert_eq!(c.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), vec!["Un: comezo?", "O medio", "O final"]);
    assert!((c[1].start - 3.0).abs() < 0.05 && (c[1].end - 6.0).abs() < 0.05, "{:?}", c[1]);
    assert!(chapters(&tone(d.path(), "s.mp3", 440, 2, None)).unwrap().is_empty(), "sen capítulos");
}

#[test]
fn saca_so_os_capitulos_elixidos_copiando_ou_en_mp3() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let src = m4b(d.path());
    let out = d.path().join("partes");
    let files = split_chapters(&src, &out, &[2, 0, 0], "same").unwrap();
    let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().to_string()).collect();
    assert_eq!(names, vec!["01 - Un comezo.m4a", "03 - O final.m4a"], "ordenados, sen repetir e con nomes seguros");
    for f in &files {
        assert!((dur(f) - 3.0).abs() < 0.2, "{f:?} {}", dur(f));
        assert!(chapters(f).unwrap().is_empty(), "o ficheiro novo non arrastra os capítulos");
    }
    let t = ffmpeg::probe(&files[1]).unwrap();
    assert_eq!(t["format"]["tags"]["title"], "O final");
    let mp3 = split_chapters(&src, &d.path().join("mp3"), &[1], "mp3").unwrap();
    assert_eq!(mp3[0].file_name().unwrap().to_string_lossy(), "02 - O medio.mp3");
    assert!((dur(&mp3[0]) - 3.0).abs() < 0.3);
    // Volver a sacar nunca pisa o que xa hai.
    let again = split_chapters(&src, &out, &[0], "same").unwrap();
    assert_eq!(again[0].file_name().unwrap().to_string_lossy(), "01 - Un comezo (2).m4a");
    assert!(split_chapters(&src, &out, &[7], "same").is_err());
    assert!(split_chapters(&src, &out, &[], "same").is_err());
    assert!(split_chapters(&tone(d.path(), "s.mp3", 440, 2, None), &out, &[0], "same").is_err(), "sen capítulos");
}

#[test]
fn xunta_ficheiros_nun_m4b_con_un_capitulo_por_ficheiro() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let a = tone(d.path(), "cap1.mp3", 440, 2, Some("Primeiro"));
    let b = tone(d.path(), "cap2.wav", 550, 3, None);
    let c = tone(d.path(), "cap3.mp3", 660, 1, Some("Último = e; #"));
    let out = d.path().join("todo.m4b");
    join_audiobook(&[a.clone(), b, c], &out, false, "O meu libro", "Ana Pena", 64).unwrap();
    let ch = chapters(&out).unwrap();
    assert_eq!(ch.iter().map(|x| x.title.as_str()).collect::<Vec<_>>(), vec!["Primeiro", "cap2", "Último = e; #"]);
    assert!((ch[1].start - 2.0).abs() < 0.1 && (ch[2].start - 5.0).abs() < 0.1, "{ch:?}");
    assert!((dur(&out) - 6.0).abs() < 0.3, "{}", dur(&out));
    let info = ffmpeg::probe(&out).unwrap();
    assert_eq!(info["format"]["tags"]["title"], "O meu libro");
    assert_eq!(info["format"]["tags"]["artist"], "Ana Pena");
    assert!(join_audiobook(&[a.clone()], &out, false, "", "", 64).is_err(), "non pisa un ficheiro que xa existe");
    assert!(join_audiobook(&[], &out, true, "", "", 64).is_err());
    assert!(!std::fs::read_dir(d.path()).unwrap().any(|e| e.unwrap().file_name().to_string_lossy().starts_with(".trasno-")), "sen restos");
}
