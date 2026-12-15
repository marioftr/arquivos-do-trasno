//! Audiolibros con capítulos (M4B, M4A, MP3…): listar os capítulos, sacar os que se elixan en ficheiros aparte e xuntar varios
//! ficheiros nun M4B cun capítulo por ficheiro. Todo vai por FFmpeg.

use crate::error::{EngineError, Result};
use crate::ffmpeg::{self, convert_media_inputs, convert_media_seek};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct AudioChapter {
    pub index: usize,
    /// Baleiro se o capítulo non ten nome.
    pub title: String,
    pub start: f64,
    pub end: f64,
}

fn secs(v: &serde_json::Value) -> Option<f64> {
    v.as_str().and_then(|s| s.parse::<f64>().ok()).or_else(|| v.as_f64()).filter(|x| x.is_finite())
}

fn bad<T>(m: &str) -> Result<T> {
    Err(EngineError::IntegrityCheck(m.to_string()))
}

fn duration_of(info: &serde_json::Value) -> f64 {
    secs(&info["format"]["duration"]).unwrap_or(0.0)
}

/// Os capítulos do ficheiro, en orde. Baleiro se non ten.
pub fn chapters(path: &Path) -> Result<Vec<AudioChapter>> {
    let info = ffmpeg::probe(path)?;
    let total = duration_of(&info);
    let mut out = Vec::new();
    for c in info["chapters"].as_array().cloned().unwrap_or_default() {
        let Some(start) = secs(&c["start_time"]) else { continue };
        let end = secs(&c["end_time"]).filter(|e| *e > start).unwrap_or(total);
        if end <= start {
            continue;
        }
        let title = c["tags"]["title"].as_str().or_else(|| c["tags"]["TITLE"].as_str()).unwrap_or("").trim().to_string();
        out.push(AudioChapter { index: out.len(), title, start, end });
    }
    Ok(out)
}

/// Un nome de ficheiro seguro a partir do título dun capítulo.
fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if c.is_control() || "\\/:*?\"<>|".contains(c) { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    let t: String = t.chars().take(80).collect();
    t.trim_matches(|c: char| c == '.' || c.is_whitespace()).to_string()
}

fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let first = dir.join(format!("{stem}.{ext}"));
    if !first.exists() {
        return first;
    }
    (2..).map(|n| dir.join(format!("{stem} ({n}).{ext}"))).find(|p| !p.exists()).unwrap()
}

/// Saca os capítulos `picks` (posicións) en ficheiros aparte dentro de `dir`, co nome «NN - Título». `format`: «same» copia o son
/// tal cal (sen perdas e case ao instante) ou «mp3» recodifícao. Devolve os ficheiros feitos.
pub fn split_chapters(input: &Path, dir: &Path, picks: &[usize], format: &str) -> Result<Vec<PathBuf>> {
    let all = chapters(input)?;
    if all.is_empty() {
        return bad("Este ficheiro non ten capítulos.");
    }
    let mut picks: Vec<usize> = picks.to_vec();
    picks.sort_unstable();
    picks.dedup();
    if picks.is_empty() {
        return bad("Non hai ningún capítulo que sacar.");
    }
    if picks.iter().any(|p| *p >= all.len()) {
        return bad("Ese capítulo non existe.");
    }
    let src_ext = crate::formats::extension_of(input).unwrap_or_default();
    let (ext, codec): (&str, Vec<&str>) = match format {
        "mp3" => ("mp3", vec!["-c:a", "libmp3lame", "-q:a", "4"]),
        // Un M4B copiado sen capítulos é un M4A: así o reproductor non o toma por un audiolibro.
        _ => (if src_ext == "m4b" { "m4a" } else { src_ext.as_str() }, vec!["-c:a", "copy"]),
    };
    std::fs::create_dir_all(dir)?;
    let digits = all.len().to_string().len().max(2);
    let mut done = Vec::new();
    let n = picks.len() as f64;
    for (k, p) in picks.iter().enumerate() {
        if ffmpeg::is_cancelled() {
            return Err(EngineError::Cancelled);
        }
        let c = &all[*p];
        let title = safe_name(&c.title);
        let stem = if title.is_empty() { format!("{:0digits$}", p + 1) } else { format!("{:0digits$} - {title}", p + 1) };
        let out = free_path(dir, &stem, ext);
        let mut args: Vec<String> = vec!["-t".into(), format!("{:.3}", c.end - c.start), "-vn".into(), "-map".into(), "0:a:0".into(), "-map_chapters".into(), "-1".into()];
        args.extend(codec.iter().map(|s| s.to_string()));
        args.extend(["-avoid_negative_ts".into(), "make_zero".into(), "-metadata".into(), format!("track={}/{}", p + 1, all.len())]);
        if !c.title.is_empty() {
            args.extend(["-metadata".into(), format!("title={}", c.title)]);
        }
        ffmpeg::set_progress_phase(k as f64 / n, 1.0 / n);
        ffmpeg::set_expected_duration(Some(c.end - c.start));
        let r = convert_media_seek(input, &out, false, &["-ss".to_string(), format!("{:.3}", c.start)], &args);
        ffmpeg::set_progress_phase(0.0, 1.0);
        ffmpeg::set_expected_duration(None);
        done.push(r?);
    }
    Ok(done)
}

fn meta_escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('=', "\\=").replace(';', "\\;").replace('#', "\\#").replace(['\n', '\r'], " ")
}

/// Xunta os ficheiros, na orde dada, nun M4B (AAC) cun capítulo por ficheiro (co nome de cada un). `title` e `author` van nos
/// datos do audiolibro. `kbps` é o bitrate do AAC (64 chega para voz).
pub fn join_audiobook(inputs: &[PathBuf], output: &Path, overwrite: bool, title: &str, author: &str, kbps: u32) -> Result<PathBuf> {
    if inputs.is_empty() {
        return bad("Falta indicar que ficheiros hai que xuntar.");
    }
    let kbps = kbps.clamp(24, 320);
    let mut chapters = Vec::new();
    let mut at = 0.0f64;
    let (mut rate, mut channels) = (44100i64, 1i64);
    let mut cover: Option<usize> = None;
    for (i, p) in inputs.iter().enumerate() {
        if !p.is_file() {
            return Err(EngineError::InputNotFound(p.clone()));
        }
        let info = ffmpeg::probe(p)?;
        let streams = info["streams"].as_array().cloned().unwrap_or_default();
        let Some(a) = streams.iter().find(|s| s["codec_type"] == "audio") else { return bad("Un dos ficheiros non ten son: non se pode xuntar nun audiolibro.") };
        let d = duration_of(&info);
        if d <= 0.0 {
            return bad("Non sei canto dura un dos ficheiros: non se pode xuntar nun audiolibro.");
        }
        if i == 0 {
            rate = a["sample_rate"].as_str().and_then(|r| r.parse().ok()).unwrap_or(44100).clamp(8000, 48000);
            channels = a["channels"].as_i64().unwrap_or(1).clamp(1, 2);
            cover = streams.iter().filter(|s| s["codec_type"] == "video").position(|s| s["disposition"]["attached_pic"] == 1).map(|_| streams.iter().position(|s| s["codec_type"] == "video" && s["disposition"]["attached_pic"] == 1).unwrap());
        }
        let name = info["format"]["tags"]["title"].as_str().or_else(|| info["format"]["tags"]["TITLE"].as_str()).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).unwrap_or_else(|| p.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string());
        chapters.push((at, at + d, name));
        at += d;
    }
    let mut meta = String::from(";FFMETADATA1\n");
    if !title.trim().is_empty() {
        meta.push_str(&format!("title={}\nalbum={}\n", meta_escape(title.trim()), meta_escape(title.trim())));
    }
    if !author.trim().is_empty() {
        meta.push_str(&format!("artist={}\n", meta_escape(author.trim())));
    }
    meta.push_str("genre=Audiobook\n");
    for (s, e, name) in &chapters {
        meta.push_str(&format!("[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle={}\n", (s * 1000.0).round() as i64, ((e * 1000.0).round() as i64).max((s * 1000.0).round() as i64 + 1), meta_escape(name)));
    }
    let layout = if channels == 1 { "mono" } else { "stereo" };
    let n = inputs.len();
    let mut graph = String::new();
    for i in 0..n {
        graph.push_str(&format!("[{i}:a:0]aresample={rate},aformat=sample_fmts=fltp:channel_layouts={layout}[a{i}];"));
    }
    graph.push_str(&(0..n).map(|i| format!("[a{i}]")).collect::<String>());
    graph.push_str(&format!("concat=n={n}:v=0:a=1[out]"));

    let dir = output.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(dir)?;
    let meta_path = dir.join(format!(".trasno-{}.ffmeta", uuid::Uuid::new_v4()));
    std::fs::write(&meta_path, meta)?;
    let mut args: Vec<String> = vec!["-filter_complex".into(), graph, "-map".into(), "[out]".into()];
    if let Some(v) = cover {
        args.extend(["-map".into(), format!("0:{v}"), "-c:v".into(), "copy".into(), "-disposition:v:0".into(), "attached_pic".into()]);
    }
    args.extend(["-map_metadata".into(), n.to_string(), "-map_chapters".into(), n.to_string(), "-c:a".into(), "aac".into(), "-b:a".into(), format!("{kbps}k"), "-f".into(), "ipod".into()]);
    let mut refs: Vec<&Path> = inputs.iter().map(|p| p.as_path()).collect();
    refs.push(&meta_path);
    ffmpeg::set_expected_duration(Some(at));
    let r = convert_media_inputs(&refs, output, overwrite, &[], &args);
    ffmpeg::set_expected_duration(None);
    let _ = std::fs::remove_file(&meta_path);
    r
}
