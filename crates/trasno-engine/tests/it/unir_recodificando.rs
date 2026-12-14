//! Xuntar vídeos recodificando: formatos, tamaños e cadencias distintos, e un vídeo sen son.

use std::path::Path;
use trasno_engine::ffmpeg;

fn clip(path: &Path, size: &str, rate: u32, secs: u32, audio: bool, codec: &str) {
    let mut args: Vec<String> = ["-v", "error", "-y", "-f", "lavfi", "-i"].iter().map(|s| s.to_string()).collect();
    args.push(format!("testsrc=s={size}:r={rate}:d={secs}"));
    if audio {
        args.extend(["-f", "lavfi", "-i"].iter().map(|s| s.to_string()));
        args.push(format!("sine=f=440:r=44100:d={secs}"));
    }
    args.extend(["-c:v", codec, "-pix_fmt", "yuv420p"].iter().map(|s| s.to_string()));
    if audio {
        args.extend(["-c:a", "aac"].iter().map(|s| s.to_string()));
    }
    args.push(path.to_string_lossy().to_string());
    let st = std::process::Command::new(ffmpeg::ffmpeg_path().unwrap()).args(&args).status().unwrap();
    assert!(st.success());
}

fn dims_and_duration(p: &Path) -> (i64, i64, f64, bool) {
    let info = ffmpeg::probe(p).unwrap();
    let streams = info["streams"].as_array().unwrap();
    let v = streams.iter().find(|s| s["codec_type"] == "video").unwrap();
    (
        v["width"].as_i64().unwrap(),
        v["height"].as_i64().unwrap(),
        info["format"]["duration"].as_str().unwrap().parse().unwrap(),
        streams.iter().any(|s| s["codec_type"] == "audio"),
    )
}

#[test]
fn xunta_formatos_tamanos_e_sons_distintos() {
    if !ffmpeg::is_available() {
        return;
    }
    let d = tempfile::tempdir().unwrap();
    let a = d.path().join("a.mp4");
    let b = d.path().join("b.mkv");
    clip(&a, "320x240", 25, 2, true, "libx264");
    clip(&b, "160x120", 15, 2, false, "mpeg4");
    let out = d.path().join("junto.mp4");
    ffmpeg::concat_reencode(&[a.clone(), b.clone()], &out, false).unwrap();
    let (w, h, dur, audio) = dims_and_duration(&out);
    assert_eq!((w, h), (320, 240), "leva o tamaño do primeiro");
    assert!((dur - 4.0).abs() < 0.3, "dura a suma: {dur}");
    assert!(audio, "o son do primeiro mantense e énchese de silencio o do segundo");
    // Os orixinais non cambian.
    assert!(a.is_file() && b.is_file());
}
