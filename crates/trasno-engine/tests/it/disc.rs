//! CD de audio: unha imaxe BIN/CUE de verdade (sectores de 2352 bytes) pasa polo mesmo camiño ca un disco, sen unidade.

use std::path::{Path, PathBuf};
use trasno_engine::disc::audio::{self, RipOptions, TrackMeta};
use trasno_engine::disc::{self, Kind};
use trasno_engine::{ffmpeg, music_tags};

/// Son en bruto (estéreo, 44,1 kHz, 16 bits) de `sectors` sectores exactos.
fn pcm(freq: u32, sectors: usize) -> Vec<u8> {
    let secs = sectors as f64 / 75.0 + 1.0;
    let src = format!("sine=f={freq}:r=44100:d={secs}");
    let o = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap())
        .args(["-v", "error", "-f", "lavfi", "-i", &src, "-ac", "2", "-ar", "44100", "-f", "s16le", "-"])
        .output()
        .unwrap();
    assert!(o.status.success());
    o.stdout[..sectors * 2352].to_vec()
}

/// Unha imaxe de tres pistas (2 s, 3 s e 1,5 s) e o seu CUE.
fn image(dir: &Path) -> (PathBuf, Vec<Vec<u8>>) {
    let tracks = vec![pcm(440, 150), pcm(660, 225), pcm(880, 112)];
    let bin: Vec<u8> = tracks.concat();
    std::fs::write(dir.join("disco.bin"), bin).unwrap();
    let cue = dir.join("disco.cue");
    std::fs::write(
        &cue,
        "PERFORMER \"Grupo de proba\"\r\nTITLE \"Disco de proba\"\r\nFILE \"disco.bin\" BINARY\r\n  TRACK 01 AUDIO\r\n    TITLE \"Un\"\r\n    INDEX 01 00:00:00\r\n  TRACK 02 AUDIO\r\n    TITLE \"Dous\"\r\n    INDEX 01 00:02:00\r\n  TRACK 03 AUDIO\r\n    TITLE \"Tres\"\r\n    INDEX 01 00:05:00\r\n",
    )
    .unwrap();
    (cue, tracks)
}

fn opts(format: &str) -> RipOptions {
    RipOptions {
        format: format.into(),
        tracks: vec![1, 2, 3],
        meta: vec![TrackMeta { number: 2, title: "Segunda: «a boa»?".into(), artist: "Convidada".into() }],
        album: "Disco de proba".into(),
        artist: "Grupo de proba".into(),
        year: Some(1999),
        secure: true,
        ..Default::default()
    }
}

fn dur(p: &Path) -> f64 {
    ffmpeg::probe(p).unwrap()["format"]["duration"].as_str().unwrap().parse().unwrap()
}

#[test]
fn le_a_imaxe_e_di_as_pistas() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (cue, _) = image(d.path());
    let info = disc::open(cue.to_str().unwrap()).unwrap();
    assert_eq!(info.kind, Kind::Audio);
    let a = info.audio.unwrap();
    assert_eq!(a.tracks.len(), 3);
    assert_eq!(a.album, "Disco de proba");
    assert_eq!(a.tracks[0].sectors, 150);
    assert_eq!(a.tracks[1].sectors, 225);
    assert_eq!(a.tracks[2].sectors, 112);
    assert_eq!(a.tracks[1].title, "Dous");
    assert!((a.tracks[2].seconds - 1.4933).abs() < 0.01);
}

#[test]
fn unha_pista_en_flac_con_etiquetas() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (cue, _) = image(d.path());
    let out = d.path().join("saida");
    let r = audio::rip(cue.to_str().unwrap(), &out, &opts("flac")).unwrap();
    assert_eq!(r.outputs.len(), 3);
    assert!(r.folder.ends_with("Grupo de proba - Disco de proba"));
    assert_eq!(r.stats.lost, 0);
    // Os nomes: número e título, sen os signos que Windows non admite.
    let names: Vec<String> = r.outputs.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names[0], "01 - Un.flac");
    assert_eq!(names[1], "02 - Segunda «a boa».flac");
    let tags = music_tags::read_tags(&r.outputs[1]).unwrap().tags;
    assert_eq!(tags.title, "Segunda: «a boa»?");
    assert_eq!(tags.artist, "Convidada");
    assert_eq!(tags.album, "Disco de proba");
    assert_eq!(tags.album_artist, "Grupo de proba");
    assert_eq!(tags.track, Some(2));
    assert_eq!(tags.track_total, Some(3));
    assert_eq!(tags.year, Some(1999));
    assert!((dur(&r.outputs[1]) - 3.0).abs() < 0.05);
    // O FLAC descodifícase ao número de mostras que ten a pista.
    let o = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap()).args(["-v", "error", "-i", r.outputs[0].to_str().unwrap(), "-f", "s16le", "-"]).output().unwrap();
    assert_eq!(o.stdout.len(), 150 * 2352);
}

#[test]
fn flac_e_exactamente_o_que_hai_no_disco() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (cue, tracks) = image(d.path());
    let mut o = opts("flac");
    o.tracks = vec![3];
    let r = audio::rip(cue.to_str().unwrap(), &d.path().join("s"), &o).unwrap();
    let back = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap()).args(["-v", "error", "-i", r.outputs[0].to_str().unwrap(), "-f", "s16le", "-"]).output().unwrap();
    assert!(back.stdout == tracks[2], "o FLAC non é igual que o son do disco");
}

#[test]
fn unha_so_ficheiro_cun_cue() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (cue, _) = image(d.path());
    let mut o = opts("flac");
    o.single = true;
    let r = audio::rip(cue.to_str().unwrap(), &d.path().join("s"), &o).unwrap();
    assert_eq!(r.outputs.len(), 2);
    assert!((dur(&r.outputs[0]) - (150.0 + 225.0 + 112.0) / 75.0).abs() < 0.05);
    let sheet = std::fs::read_to_string(&r.outputs[1]).unwrap();
    assert!(sheet.contains("INDEX 01 00:00:00") && sheet.contains("INDEX 01 00:02:00") && sheet.contains("INDEX 01 00:05:00"), "{sheet}");
    assert!(sheet.contains("TITLE \"Segunda «a boa»?\"") || sheet.contains("TITLE \"Segunda: «a boa»?\""), "{sheet}");
}

#[test]
fn outros_formatos() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (cue, _) = image(d.path());
    for (fmt, ext) in [("mp3", "mp3"), ("m4a", "m4a"), ("opus", "opus"), ("ogg", "ogg"), ("wav", "wav")] {
        let mut o = opts(fmt);
        o.tracks = vec![1];
        let r = audio::rip(cue.to_str().unwrap(), &d.path().join(fmt), &o).unwrap();
        assert_eq!(r.outputs.len(), 1, "{fmt}");
        assert!(r.outputs[0].extension().unwrap() == ext);
        assert!((dur(&r.outputs[0]) - 2.0).abs() < 0.2, "{fmt}: {}", dur(&r.outputs[0]));
    }
}

#[test]
fn non_pisa_o_que_xa_hai_e_valida_o_pedido() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let (cue, _) = image(d.path());
    let out = d.path().join("s");
    let a = audio::rip(cue.to_str().unwrap(), &out, &opts("wav")).unwrap();
    let b = audio::rip(cue.to_str().unwrap(), &out, &opts("wav")).unwrap();
    assert_ne!(a.folder, b.folder, "o segundo disco vai a un cartafol novo");
    assert!(b.folder.to_string_lossy().ends_with("(2)"));
    let mut none = opts("wav");
    none.tracks = vec![];
    assert!(audio::rip(cue.to_str().unwrap(), &out, &none).is_err());
    let mut bad = opts("xyz");
    bad.tracks = vec![1];
    assert!(audio::rip(cue.to_str().unwrap(), &out, &bad).is_err());
    // Un erro non deixa cartafoles baleiros nin ficheiros a medias.
    let leftovers: Vec<_> = std::fs::read_dir(&out).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    assert_eq!(leftovers.len(), 2, "{leftovers:?}");
}

#[test]
fn cue_cun_bin_que_falta_di_o_motivo() {
    let d = tempfile::tempdir().unwrap();
    let cue = d.path().join("x.cue");
    std::fs::write(&cue, "FILE \"nada.bin\" BINARY\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n").unwrap();
    let e = disc::open(cue.to_str().unwrap()).unwrap_err().to_string();
    assert!(e.contains("nada.bin"), "{e}");
}
