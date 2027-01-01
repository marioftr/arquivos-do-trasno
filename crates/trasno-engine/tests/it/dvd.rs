//! DVD-Video: un disco de mostra de verdade (IFO, BUP e VOB) feito con `scripts/e2e/dvd.mjs` e FFmpeg, sen unidade nin disco.
//! Cada proba cobre unha cousa que dá problemas en discos reais: negros con pausa, discos caseiros sen navegación, cifrado, son LPCM.

use std::path::{Path, PathBuf};
use trasno_engine::disc::dvd::{self, DvdOptions};
use trasno_engine::disc::{self, Kind};
use trasno_engine::ffmpeg;

/// Fai un DVD de mostra en `dir` (o cartafol que o contén, co `VIDEO_TS` dentro). `None` se falta node ou un FFmpeg que lea DVD.
fn make(dir: &Path, opts: &str) -> Option<PathBuf> {
    // Un disco roto pode deixar a lectura parada: nas probas córtase en 20 s en vez de tres minutos.
    std::env::set_var("TRASNO_DVD_STALL_SECS", "20");
    if !ffmpeg::is_available() || !dvd::dvd_available() {
        return None;
    }
    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/e2e/dvd.mjs");
    let r = std::process::Command::new("node").arg(&script).arg(ffmpeg::ffmpeg_path().ok()?).arg(dir).arg(opts).output().ok()?;
    if !r.status.success() {
        eprintln!("non puiden facer o DVD de mostra: {}", String::from_utf8_lossy(&r.stderr));
        return None;
    }
    Some(dir.to_path_buf())
}

fn seconds(p: &Path) -> f64 {
    ffmpeg::probe(p).unwrap()["format"]["duration"].as_str().unwrap().parse().unwrap()
}

fn codecs(p: &Path, kind: &str) -> Vec<String> {
    ffmpeg::probe(p).unwrap()["streams"].as_array().unwrap().iter().filter(|s| s["codec_type"] == kind).map(|s| s["codec_name"].as_str().unwrap_or("").to_string()).collect()
}

fn mkv() -> DvdOptions {
    DvdOptions { format: "mkv".into(), ..Default::default() }
}

/// Un DVD de 13 s: 4 de imaxe, 5 de negro e 4 de imaxe. Cada segmento nunha cela (como o grava un aparello).
const NEGRO: &str = r#"{"cells":true,"segments":[{"seconds":4},{"seconds":5,"black":true},{"seconds":4}]}"#;
/// O mesmo, co negro con pausa (unha cela de imaxe fixa): FFmpeg corta aí o título.
const NEGRO_CON_PAUSA: &str = r#"{"cells":true,"segments":[{"seconds":4},{"seconds":5,"black":true,"still":255},{"seconds":4}]}"#;

#[test]
fn le_o_disco_e_non_o_toma_por_protexido() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO) else { return };
    let info = disc::open(dir.to_str().unwrap()).unwrap();
    assert_eq!(info.kind, Kind::Dvd);
    assert!(!info.css, "un disco sen cifrar non pode saír coma protexido");
    let v = info.dvd.unwrap();
    assert!(!v.scrambled && v.readable && v.direct);
    assert_eq!(v.titles.len(), 1);
    let t = &v.titles[0];
    assert!((t.seconds - 13.0).abs() < 0.6, "{}", t.seconds);
    assert_eq!((t.width, t.height), (720, 576));
    assert_eq!(t.audio.len(), 1);
    assert_eq!(t.audio[0].id, 0x80);
    assert_eq!(t.audio[0].lang, "spa");
}

#[test]
fn un_negro_non_corta_a_copia() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO) else { return };
    let out = d.path().join("saida");
    let r = dvd::rip(dir.to_str().unwrap(), &out, &[1], &mkv()).unwrap();
    assert_eq!(r.outputs.len(), 1);
    let got = seconds(&r.outputs[0]);
    assert!(got > 12.0, "o MKV dura {got} s e o disco 13");
    assert!(r.short.is_empty(), "{:?}", r.short);
}

#[test]
fn un_negro_con_pausa_non_deixa_a_copia_a_medias() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO_CON_PAUSA) else { return };
    let out = d.path().join("saida");
    let r = dvd::rip(dir.to_str().unwrap(), &out, &[1], &mkv()).unwrap();
    let got = seconds(&r.outputs[0]);
    assert!(got > 12.0, "o MKV dura {got} s e o disco 13: cortouse no negro");
    assert_eq!(r.direct, vec![1], "este disco ten que copiarse lendo as celas");
    assert!(r.short.is_empty());
    // As tres partes están: imaxe, negro e imaxe. O reloxo é continuo (sen saltos nin buracos).
    let p = ffmpeg::probe(&r.outputs[0]).unwrap();
    let v = p["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == "video").unwrap();
    assert_eq!(v["codec_name"], "mpeg2video");
    assert_eq!(p["chapters"].as_array().map(|c| c.len()).unwrap_or(0), 3, "un capítulo por cela");
    assert_eq!(codecs(&r.outputs[0], "audio"), vec!["ac3"]);
}

#[test]
fn en_mp4_tamen_sae_enteiro() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO_CON_PAUSA) else { return };
    let o = DvdOptions { format: "mp4".into(), codec: "h264".into(), hw: "cpu".into(), speed: "ultrafast".into(), crf: 30, ..Default::default() };
    let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("s"), &[1], &o).unwrap();
    assert!(seconds(&r.outputs[0]) > 12.0);
    assert_eq!(codecs(&r.outputs[0], "video"), vec!["h264"]);
    assert_eq!(codecs(&r.outputs[0], "audio"), vec!["aac"]);
}

#[test]
fn son_lpcm_en_mkv() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), r#"{"audio":"lpcm","segments":[{"seconds":4}]}"#) else { return };
    let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("s"), &[1], &mkv()).unwrap();
    assert_eq!(codecs(&r.outputs[0], "audio"), vec!["flac"], "o LPCM non cabe en Matroska: vai a FLAC sen perdas");
    assert!(seconds(&r.outputs[0]) > 3.0);
}

/// O MP4 co que sae a app por defecto (H.264, CRF 23, desentrelazado): xa listo, sen ter que convertelo outra vez.
#[test]
fn o_mp4_sae_listo_para_ver() {
    for spec in [NEGRO, NEGRO_CON_PAUSA] {
        let d = tempfile::tempdir().unwrap();
        let Some(dir) = make(d.path(), spec) else { return };
        let o = DvdOptions { format: "mp4".into(), codec: "h264".into(), hw: "cpu".into(), speed: "ultrafast".into(), crf: 23, audio_kbps: 192, deinterlace: true, name: "Disco de proba".into(), ..Default::default() };
        let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("s"), &[1], &o).unwrap();
        let f = &r.outputs[0];
        assert_eq!(f.extension().unwrap(), "mp4");
        assert!(seconds(f) > 12.0, "o MP4 dura {} e o disco 13", seconds(f));
        let p = ffmpeg::probe(f).unwrap();
        let st = |k: &str| p["streams"].as_array().unwrap().iter().find(|s| s["codec_type"] == k).unwrap().clone();
        let (v, a) = (st("video"), st("audio"));
        assert_eq!(v["codec_name"], "h264");
        assert_eq!(v["pix_fmt"], "yuv420p", "formato que abre en calquera reprodutor");
        assert!(v["sample_aspect_ratio"].as_str().map(|x| x == "1:1").unwrap_or(true), "píxeles cadrados: {v}");
        assert!(v["width"].as_u64().unwrap() >= 720, "{v}");
        assert_eq!((a["codec_name"].as_str(), a["channels"].as_u64()), (Some("aac"), Some(2)));
        // `faststart`: o índice (moov) vai antes dos datos (mdat), para que arranque ao instante en calquera sitio.
        let bytes = std::fs::read(f).unwrap();
        let find = |tag: &[u8]| bytes.windows(4).position(|w| w == tag).unwrap();
        assert!(find(b"moov") < find(b"mdat"), "o MP4 non está preparado para verse en liña");
        // Os tres anacos (imaxe, negro, imaxe) están: un fotograma do negro é negro e os outros non.
        let luma = |t: f64| -> f64 {
            let o = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap())
                .args(["-v", "error", "-ss", &t.to_string(), "-i", f.to_str().unwrap(), "-frames:v", "1", "-vf", "scale=16:16,format=gray", "-f", "rawvideo", "-"])
                .output()
                .unwrap();
            o.stdout.iter().map(|b| f64::from(*b)).sum::<f64>() / o.stdout.len().max(1) as f64
        };
        assert!(luma(1.5) > 40.0 && luma(6.5) < 25.0 && luma(11.5) > 40.0, "imaxe/negro/imaxe: {} {} {}", luma(1.5), luma(6.5), luma(11.5));
    }
}

#[test]
fn disco_cifrado_tentase_igual_e_avisa() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), r#"{"scrambled":true,"segments":[{"seconds":4}]}"#) else { return };
    let info = disc::open(dir.to_str().unwrap()).unwrap();
    let v = info.dvd.unwrap();
    assert!(v.scrambled, "os sectores van marcados coma cifrados");
    assert!(!v.direct, "un disco cifrado non se le directamente");
    if dvd::css_library().is_none() {
        assert!(info.css);
        // Non se rexeita de antemán: téntase (aquí os datos non están cifrados de verdade, así que sae) e dise que se mire o resultado.
        let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("s"), &[1], &mkv()).unwrap();
        assert!(r.locked, "avisa de que ía cifrado e non había libdvdcss");
        assert!(seconds(&r.outputs[0]) > 3.0);
    }
}

#[test]
fn disco_gravado_sen_navegacion_cópiase_igual() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), r#"{"no_nav":true,"segments":[{"seconds":4},{"seconds":4,"black":true}]}"#) else { return };
    let info = disc::open(dir.to_str().unwrap()).unwrap();
    assert!(!info.css);
    let v = info.dvd.unwrap();
    assert_eq!(v.titles.len(), 1);
    assert!(v.readable, "se dvdvideo non o le, léese pola súa conta");
    let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("s"), &[1], &mkv()).unwrap();
    let got = seconds(&r.outputs[0]);
    assert!(got > 6.5, "dura {got} e o disco 8");
}

/// Un ISO 9660 co cartafol `VIDEO_TS`: os ficheiros un detrás doutro, cada un nun sector.
fn make_iso(ts: &Path, iso: &Path) {
    const S: usize = 2048;
    let mut files: Vec<(String, Vec<u8>)> = std::fs::read_dir(ts).unwrap().flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), std::fs::read(e.path()).unwrap())).collect();
    files.sort();
    let rec = |name: &str, dir: bool, lba: u32, size: u32| -> Vec<u8> {
        let mut r = vec![0u8; 33 + name.len() + (1 - name.len() % 2)];
        r[0] = r.len() as u8;
        r[2..6].copy_from_slice(&lba.to_le_bytes());
        r[10..14].copy_from_slice(&size.to_le_bytes());
        r[25] = if dir { 2 } else { 0 };
        r[32] = name.len() as u8;
        r[33..33 + name.len()].copy_from_slice(name.as_bytes());
        r
    };
    let mut dir = Vec::new();
    let mut at = 22u32;
    for (n, b) in &files {
        dir.extend(rec(&format!("{n};1"), false, at, b.len() as u32));
        at += b.len().div_ceil(S) as u32;
    }
    let mut img = vec![0u8; 22 * S];
    let pvd = 16 * S;
    img[pvd] = 1;
    img[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
    let root = rec("\0", true, 20, S as u32);
    img[pvd + 156..pvd + 156 + root.len()].copy_from_slice(&root);
    let r1 = rec("VIDEO_TS", true, 21, S as u32);
    img[20 * S..20 * S + r1.len()].copy_from_slice(&r1);
    img[21 * S..21 * S + dir.len()].copy_from_slice(&dir);
    for (_, b) in &files {
        img.extend_from_slice(b);
        img.resize(img.len().div_ceil(S) * S, 0);
    }
    std::fs::write(iso, img).unwrap();
}

#[test]
fn imaxe_iso_cun_negro_con_pausa() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO_CON_PAUSA) else { return };
    let iso = d.path().join("disco.iso");
    make_iso(&dir.join("VIDEO_TS"), &iso);
    let info = disc::open(iso.to_str().unwrap()).unwrap();
    assert_eq!(info.kind, Kind::Dvd);
    let v = info.dvd.unwrap();
    assert!(!info.css && !v.scrambled && v.readable, "un ISO sen cifrar tampouco é protexido");
    assert_eq!(v.titles.len(), 1);
    let r = dvd::rip(iso.to_str().unwrap(), &d.path().join("s"), &[1], &mkv()).unwrap();
    assert!(seconds(&r.outputs[0]) > 12.0);
}

/// Un ISO copiado dun DVD pódese pasar despois a MP4 (soltándoo na app): sae enteiro e xa convertido.
#[test]
fn un_iso_pasase_a_mp4() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO_CON_PAUSA) else { return };
    let iso = d.path().join("disco.iso");
    make_iso(&dir.join("VIDEO_TS"), &iso);
    let o = DvdOptions { format: "mp4".into(), codec: "h264".into(), hw: "cpu".into(), speed: "ultrafast".into(), crf: 30, ..Default::default() };
    let r = dvd::rip(iso.to_str().unwrap(), &d.path().join("s"), &[1], &o).unwrap();
    assert!(seconds(&r.outputs[0]) > 12.0);
    assert_eq!(codecs(&r.outputs[0], "video"), vec!["h264"]);
    assert_eq!(codecs(&r.outputs[0], "audio"), vec!["aac"]);
}

/// Cada título pode levar o seu nome e o disco dá nome ao cartafol; o que non se nomea sae co nome do disco.
#[test]
fn nomes_propios_dos_titulos() {
    let d = tempfile::tempdir().unwrap();
    let Some(dir) = make(d.path(), NEGRO) else { return };
    let mut o = mkv();
    o.name = "Vacacións".into();
    o.title_names.insert(1, "Boda de Ana".into());
    let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("s"), &[1], &o).unwrap();
    assert_eq!(r.outputs[0].file_name().unwrap(), "Boda de Ana.mkv");
    let r = dvd::rip(dir.to_str().unwrap(), &d.path().join("t"), &[1], &DvdOptions { name: "Vacacións".into(), ..mkv() }).unwrap();
    assert_eq!(r.outputs[0].file_name().unwrap(), "Vacacións.mkv");
}
