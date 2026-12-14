//! Códecs e codificadores de vídeo (H.264, H.265, AV1; procesador e GPU). Cada proba usa só o que o equipo
//! sabe facer: se non hai ffmpeg, ou non hai a GPU, ese caso non se proba.

use trasno_engine::compress::{self, VideoCompress};
use trasno_engine::ffmpeg;
use trasno_engine::video_encode;

fn source(dir: &std::path::Path) -> Option<std::path::PathBuf> {
    let bin = ffmpeg::ffmpeg_path().ok()?;
    let src = dir.join("src.mp4");
    let st = std::process::Command::new(bin)
        .args(["-v", "error", "-f", "lavfi", "-i", "testsrc2=size=640x360:rate=25:duration=4"])
        .args(["-f", "lavfi", "-i", "sine=frequency=300:duration=4", "-shortest", "-c:v", "libx264", "-b:v", "3000k", "-pix_fmt", "yuv420p"])
        .arg(&src)
        .status()
        .ok()?;
    st.success().then_some(src)
}

fn codec_of(p: &std::path::Path) -> String {
    ffmpeg::probe(p).unwrap()["streams"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["codec_type"] == "video")
        .map(|s| s["codec_name"].as_str().unwrap_or("").to_string())
        .unwrap_or_default()
}

fn stream_name(codec: &str) -> &'static str {
    match codec {
        "h265" => "hevc",
        "av1" => "av1",
        _ => "h264",
    }
}

#[test]
fn cada_codificador_dispoñible_comprime_e_garda_o_seu_codec() {
    let dir = tempfile::tempdir().unwrap();
    let Some(src) = source(dir.path()) else { return };
    let src_size = std::fs::metadata(&src).unwrap().len();
    let list = video_encode::available();
    eprintln!("codificadores: {}", list.iter().map(|e| format!("{}/{}", e.codec, e.encoder)).collect::<Vec<_>>().join(" "));
    // O procesador sempre ten H.264 (a build mínima de ffmpeg tamén).
    assert!(list.iter().any(|e| e.codec == "h264" && e.encoder == "cpu"), "{list:?}");
    for e in &list {
        let out = dir.path().join(format!("{}-{}.mp4", e.codec, e.encoder));
        let o = VideoCompress { crf: 30, audio_kbps: 64, codec: e.codec.clone(), encoder: e.encoder.clone(), preset: "fast".into(), ..Default::default() };
        compress::compress_video(&src, &out, false, &o).unwrap_or_else(|er| panic!("{}/{}: {er}", e.codec, e.encoder));
        assert_eq!(codec_of(&out), stream_name(&e.codec), "{}/{}", e.codec, e.encoder);
        let size = std::fs::metadata(&out).unwrap().len();
        assert!(size > 1000 && size < src_size, "{}/{}: {size} fronte a {src_size}", e.codec, e.encoder);
    }
}

#[test]
fn bitrate_en_dous_pasos_e_tamano_maximo_con_h265_e_gpu() {
    let dir = tempfile::tempdir().unwrap();
    let Some(src) = source(dir.path()) else { return };
    let list = video_encode::available();
    let has = |c: &str, e: &str| list.iter().any(|x| x.codec == c && x.encoder == e);

    if has("h265", "cpu") {
        let out = dir.path().join("dous.mp4");
        let o = VideoCompress { crf: 28, audio_kbps: 64, video_kbps: Some(400), two_pass: true, codec: "h265".into(), ..Default::default() };
        compress::compress_video(&src, &out, false, &o).unwrap();
        assert_eq!(codec_of(&out), "hevc");
        let bytes = std::fs::metadata(&out).unwrap().len() as f64;
        // 400 kbps durante 4 s = ~200 KB, máis o son.
        assert!(bytes > 60_000.0 && bytes < 400_000.0, "{bytes}");
        // Non deixa restos temporais.
        let rest: Vec<_> = std::fs::read_dir(dir.path()).unwrap().flatten().filter(|e| e.file_name().to_string_lossy().starts_with(".trasno")).collect();
        assert!(rest.is_empty(), "{rest:?}");
    }

    // Tamaño máximo con codificadores sen dúas pasadas (AV1 e GPU): unha pasada, con reintento.
    for (c, e) in [("av1", "cpu"), ("h264", "nvenc"), ("h265", "nvenc")] {
        if !has(c, e) {
            continue;
        }
        let out = dir.path().join(format!("max-{c}-{e}.mp4"));
        let target = 300_000u64;
        let o = VideoCompress { crf: 28, audio_kbps: 64, target_bytes: Some(target), codec: c.into(), encoder: e.into(), preset: "fast".into(), ..Default::default() };
        match compress::compress_video(&src, &out, false, &o) {
            Ok(_) => assert!(std::fs::metadata(&out).unwrap().len() <= target, "{c}/{e}"),
            // Un codificador sen precisión pode non acertar: erro claro e sen ficheiro, nunca un resultado grande.
            Err(_) => assert!(!out.exists(), "{c}/{e}"),
        }
    }
}

#[test]
fn estimar_usa_o_codec_elixido() {
    let dir = tempfile::tempdir().unwrap();
    let Some(src) = source(dir.path()) else { return };
    let list = video_encode::available();
    if !list.iter().any(|x| x.codec == "h265" && x.encoder == "cpu") {
        return;
    }
    let a = compress::estimate_video_bytes(&src, &VideoCompress { crf: 30, audio_kbps: 64, ..Default::default() }).unwrap();
    let b = compress::estimate_video_bytes(&src, &VideoCompress { crf: 30, audio_kbps: 64, codec: "h265".into(), ..Default::default() }).unwrap();
    assert!(a > 0 && b > 0 && a != b);
}
