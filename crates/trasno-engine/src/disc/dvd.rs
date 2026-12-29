//! DVD-Video (dunha unidade, un ISO ou un cartafol `VIDEO_TS`): lista os títulos e pasa os elixidos a MKV (sen recodificar) ou MP4.
//! A lectura faina o demuxer `dvdvideo` de FFmpeg (libdvdread e libdvdnav), que só traen as compilacións completas. Un DVD comercial
//! cifrado (CSS) le se hai unha `libdvdcss-2.dll` á man: a app non a leva, a persoa pona onde se lle di.

use super::audio::{free_path, safe_name};
use crate::error::{EngineError, Result};
use crate::ffmpeg;
use crate::tools_install::{self, Tool};
use crate::video_encode::{self, Codec, Hw, Params, Speed};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize)]
pub struct DvdStream {
    /// Posición dentro do seu tipo (o `0:a:N` ou `0:s:N` de FFmpeg).
    pub index: u32,
    pub codec: String,
    /// Código de idioma de 2 ou 3 letras («es», «eng»), ou baleiro.
    pub lang: String,
    pub channels: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DvdTitle {
    pub number: u32,
    pub seconds: f64,
    pub chapters: u32,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub interlaced: bool,
    pub audio: Vec<DvdStream>,
    pub subs: Vec<DvdStream>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DvdInfo {
    pub titles: Vec<DvdTitle>,
    /// Se o título principal se pode ler de verdade (non está cifrado sen a biblioteca).
    pub readable: bool,
    /// Onde está `libdvdcss-2.dll`, se se atopou.
    pub css_library: Option<String>,
    /// Onde se pon `libdvdcss-2.dll`.
    pub css_folder: String,
}

// ---- que ffmpeg e que biblioteca

const CSS_DLL: &str = "libdvdcss-2.dll";

/// Cartafol da app onde se pon `libdvdcss-2.dll`.
pub fn css_folder() -> PathBuf {
    tools_install::tools_dir().unwrap_or_else(|| PathBuf::from(".")).join("libdvdcss")
}

fn css_candidates() -> Vec<PathBuf> {
    let mut v = vec![css_folder()];
    if let Ok(b) = ffmpeg::ffmpeg_path() {
        v.extend(b.parent().map(Path::to_path_buf));
    }
    for var in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(p) = std::env::var_os(var) {
            v.push(PathBuf::from(p).join("VideoLAN").join("VLC"));
        }
    }
    if let Some(p) = std::env::var_os("PATH") {
        v.extend(std::env::split_paths(&p));
    }
    v
}

/// A `libdvdcss-2.dll` que se pode usar, se hai.
pub fn css_library() -> Option<PathBuf> {
    css_candidates().into_iter().map(|d| d.join(CSS_DLL)).find(|p| p.is_file())
}

/// O cartafol que hai que pór diante no PATH para que FFmpeg atope a biblioteca.
fn css_dir() -> Option<PathBuf> {
    css_library().and_then(|p| p.parent().map(Path::to_path_buf))
}

static CAN: Mutex<Option<HashMap<PathBuf, bool>>> = Mutex::new(None);

/// Se este ffmpeg le DVD (ten o demuxer `dvdvideo`).
fn reads_dvd(bin: &Path) -> bool {
    if let Some(v) = CAN.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|m| m.get(bin)) {
        return *v;
    }
    let mut cmd = Command::new(bin);
    ffmpeg::hide_console(&mut cmd);
    let ok = cmd
        .args(["-hide_banner", "-demuxers"])
        .stdin(Stdio::null())
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).contains(" dvdvideo "))
        .unwrap_or(false);
    CAN.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(bin.to_path_buf(), ok);
    ok
}

/// O ffmpeg que sabe ler DVD: o do equipo se vale, se non o completo que descarga a app.
pub fn dvd_ffmpeg() -> Result<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    found.extend(ffmpeg::ffmpeg_path().ok());
    found.extend(tools_install::installed(Tool::FfmpegFull, "ffmpeg.exe"));
    found.into_iter().find(|b| reads_dvd(b)).ok_or(EngineError::ExtensionMissing("ffmpeg-dvd"))
}

/// Se hai un ffmpeg que le DVD.
pub fn dvd_available() -> bool {
    dvd_ffmpeg().is_ok()
}

fn sibling(ffmpeg: &Path, name: &str) -> PathBuf {
    ffmpeg.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX))
}

// ---- orixe

/// «D:» → «D:\»; «…\VIDEO_TS» → o cartafol de arriba. FFmpeg entende unidades, ISO e cartafoles co `VIDEO_TS` dentro.
pub fn normalize(source: &str) -> String {
    if let Some(l) = super::drive::drive_letter(source) {
        return format!("{l}\\");
    }
    let p = Path::new(source);
    if p.is_dir() && p.file_name().map(|n| n.eq_ignore_ascii_case("VIDEO_TS")).unwrap_or(false) {
        if let Some(parent) = p.parent() {
            return parent.to_string_lossy().into_owned();
        }
    }
    source.to_string()
}

/// Se o cartafol ou a unidade ten un DVD-Video dentro.
pub fn has_video_ts(source: &str) -> bool {
    let p = normalize(source);
    let root = Path::new(&p);
    root.is_dir() && root.join("VIDEO_TS").is_dir()
}

fn fail(code: &'static str, detail: impl Into<String>) -> EngineError {
    EngineError::Disc { code, detail: detail.into() }
}

fn tool(bin: &Path) -> Command {
    let mut c = Command::new(bin);
    ffmpeg::hide_console(&mut c);
    if let Some(d) = css_dir() {
        c.env("PATH", ffmpeg::prepend_path(&d));
    }
    c.stdin(Stdio::null());
    c
}

fn ratio(s: &str) -> f64 {
    let mut it = s.split('/');
    let a: f64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let b: f64 = it.next().and_then(|v| v.parse().ok()).unwrap_or(1.0);
    if b == 0.0 { 0.0 } else { a / b }
}

/// Le o que dá `ffprobe` dun título.
pub fn parse_title(number: u32, j: &Value) -> Option<DvdTitle> {
    let streams = j["streams"].as_array()?;
    let seconds = j["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
    let video = streams.iter().find(|s| s["codec_type"] == "video")?;
    let pick = |kind: &str| -> Vec<DvdStream> {
        streams
            .iter()
            .filter(|s| s["codec_type"] == kind)
            .enumerate()
            .map(|(i, s)| DvdStream {
                index: i as u32,
                codec: s["codec_name"].as_str().unwrap_or("").to_string(),
                lang: s["tags"]["language"].as_str().unwrap_or("").to_string(),
                channels: s["channels"].as_u64().unwrap_or(0) as u32,
            })
            .collect()
    };
    let fps = video["avg_frame_rate"].as_str().map(ratio).filter(|f| *f > 0.0).or_else(|| video["r_frame_rate"].as_str().map(ratio)).unwrap_or(0.0);
    Some(DvdTitle {
        number,
        seconds,
        chapters: j["chapters"].as_array().map(|c| c.len() as u32).unwrap_or(0),
        width: video["width"].as_u64().unwrap_or(0) as u32,
        height: video["height"].as_u64().unwrap_or(0) as u32,
        fps,
        interlaced: matches!(video["field_order"].as_str(), Some("tt" | "bb" | "tb" | "bt")),
        audio: pick("audio"),
        subs: pick("subtitle"),
    })
}

fn probe_title(bin: &Path, source: &str, number: u32) -> Option<DvdTitle> {
    let out = tool(&sibling(bin, "ffprobe"))
        .args(["-v", "error", "-f", "dvdvideo", "-title", &number.to_string(), "-show_format", "-show_streams", "-show_chapters", "-print_format", "json", source])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let j: Value = serde_json::from_slice(&out.stdout).ok()?;
    parse_title(number, &j)
}

/// Os títulos do DVD: proba o 1, o 2… ata que un non existe (de catro en catro, para non tardar).
fn list_titles(bin: &Path, source: &str) -> Vec<DvdTitle> {
    let mut all = Vec::new();
    let mut next = 1u32;
    while next < 100 {
        let batch: Vec<Option<DvdTitle>> = std::thread::scope(|sc| {
            let hs: Vec<_> = (next..next + 4).map(|n| sc.spawn(move || probe_title(bin, source, n))).collect();
            hs.into_iter().map(|h| h.join().ok().flatten()).collect()
        });
        let mut done = false;
        for t in batch {
            match t {
                Some(t) => all.push(t),
                None => {
                    done = true;
                    break;
                }
            }
        }
        if done {
            break;
        }
        next += 4;
    }
    all
}

/// Proba a ler uns segundos do título: así se sabe de antemán se o disco está cifrado e falta a biblioteca.
fn readable(bin: &Path, source: &str, title: u32) -> bool {
    tool(bin)
        .args(["-hide_banner", "-v", "error", "-f", "dvdvideo", "-title", &title.to_string(), "-i", source, "-map", "0:v:0", "-t", "2", "-f", "null", "-"])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

/// Mira un DVD sen copiar nada.
pub fn open(source: &str) -> Result<DvdInfo> {
    let bin = dvd_ffmpeg()?;
    let src = normalize(source);
    let titles = list_titles(&bin, &src);
    if titles.is_empty() {
        // Se hai `VIDEO_TS` pero non se le nada, case seguro que é a protección sen a biblioteca.
        return Err(if css_library().is_none() && has_video_ts(source) { fail("css", "") } else { fail("no-dvd-titles", "") });
    }
    let main = titles.iter().max_by(|a, b| a.seconds.total_cmp(&b.seconds)).map(|t| t.number).unwrap_or(1);
    let readable = readable(&bin, &src, main);
    Ok(DvdInfo { titles, readable, css_library: css_library().map(|p| p.to_string_lossy().into_owned()), css_folder: css_folder().to_string_lossy().into_owned() })
}

// ---- copiar

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct DvdOptions {
    /// «mkv» (copia o vídeo e o son tal cal) ou «mp4» (recodifica).
    pub format: String,
    /// «h264» ou «h265» (só en MP4).
    pub codec: String,
    pub hw: String,
    pub speed: String,
    /// Calidade na escala de CRF de x264 (só en MP4).
    pub crf: u8,
    pub audio_kbps: u32,
    /// Idiomas de son que se levan (baleiro: todos). En MP4 só o primeiro que coincida.
    pub audio_langs: Vec<String>,
    /// Idiomas de subtítulos que se levan en MKV (baleiro: ningún).
    pub sub_langs: Vec<String>,
    /// En MP4, o idioma do subtítulo que se queima na imaxe (baleiro: ningún).
    pub burn_lang: String,
    pub deinterlace: bool,
    /// Nome do disco, para nomear os ficheiros.
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct DvdReport {
    pub outputs: Vec<PathBuf>,
    pub folder: PathBuf,
    pub bytes_written: u64,
}

/// Un idioma en código de tres letras: os DVD dan «es» e «spa» segundo o disco, e a interface pode pedir calquera.
fn iso3(code: &str) -> String {
    const TABLE: &[(&str, &str)] = &[
        ("es", "spa"), ("en", "eng"), ("gl", "glg"), ("ca", "cat"), ("eu", "eus"), ("fr", "fra"), ("de", "deu"), ("it", "ita"), ("pt", "por"),
        ("ja", "jpn"), ("zh", "zho"), ("ru", "rus"), ("ko", "kor"), ("nl", "nld"), ("sv", "swe"), ("no", "nor"), ("da", "dan"), ("fi", "fin"),
        ("pl", "pol"), ("tr", "tur"), ("ar", "ara"), ("he", "heb"), ("el", "ell"), ("cs", "ces"), ("hu", "hun"), ("ro", "ron"), ("uk", "ukr"),
        ("hi", "hin"), ("th", "tha"),
    ];
    let c = code.trim().to_ascii_lowercase();
    // Os códigos «bibliográficos» (fre, ger, chi…) son os outros tres de sempre.
    let c = match c.as_str() {
        "fre" => "fra", "ger" => "deu", "chi" => "zho", "dut" => "nld", "gre" => "ell", "cze" => "ces", "rum" => "ron", "baq" => "eus", other => other,
    }
    .to_string();
    TABLE.iter().find(|(a, _)| *a == c).map(|(_, b)| b.to_string()).unwrap_or(c)
}

fn lang_match(l: &str, wanted: &[String]) -> bool {
    !l.is_empty() && wanted.iter().any(|w| iso3(w) == iso3(l))
}

/// Posicións das pistas do tipo dado que valen para os idiomas pedidos (`all` se non hai ningún pedido).
fn pick(streams: &[DvdStream], wanted: &[String], all: bool) -> Vec<u32> {
    if wanted.is_empty() {
        return if all { streams.iter().map(|s| s.index).collect() } else { Vec::new() };
    }
    streams.iter().filter(|s| lang_match(&s.lang, wanted)).map(|s| s.index).collect()
}

/// Os argumentos de FFmpeg para un título (sen o ficheiro de saída). Función pura, para poder probala.
pub fn title_args(source: &str, t: &DvdTitle, o: &DvdOptions) -> Vec<OsString> {
    let s = |x: &str| OsString::from(x);
    let mut a: Vec<OsString> = vec![s("-f"), s("dvdvideo"), s("-title"), t.number.to_string().into(), s("-i"), source.into()];
    let mut audio = pick(&t.audio, &o.audio_langs, true);
    if audio.is_empty() {
        audio = t.audio.first().map(|x| vec![x.index]).unwrap_or_default();
    }
    if o.format == "mp4" {
        audio.truncate(1);
        let burn = (!o.burn_lang.is_empty()).then(|| pick(&t.subs, std::slice::from_ref(&o.burn_lang), false).first().copied()).flatten();
        let mut pre: Vec<String> = Vec::new();
        if o.deinterlace {
            pre.push("yadif=deint=interlaced".into());
        }
        // Píxeles cadrados: un DVD 16:9 garda 720×576 estirados; así sae coa forma que se ve.
        let square = "scale='trunc(iw*sar/2)*2':ih,setsar=1".to_string();
        let codec = Codec::parse(&o.codec);
        let speed = Speed::of(&o.speed, false);
        let crf = if o.crf == 0 { 21 } else { o.crf };
        let none = None;
        if let Some(k) = burn {
            let mut chain = String::from("[0:v:0]");
            if pre.is_empty() {
                chain.push_str("null[a];");
            } else {
                chain.push_str(&format!("{}[a];", pre.join(",")));
            }
            chain.push_str(&format!("[a][0:s:{k}]overlay=eof_action=pass[b];[b]{square}[v]"));
            a.extend([s("-filter_complex"), chain.into(), s("-map"), s("[v]")]);
            a.extend(video_encode::args(&Params { codec, hw: Hw::parse(&o.hw), speed, compat: true, crf: Some(crf), kbps: None, vf: &none }).into_iter().map(OsString::from));
        } else {
            let mut vf = pre;
            vf.push(square);
            let vf = Some(vf.join(","));
            a.extend([s("-map"), s("0:v:0")]);
            a.extend(video_encode::args(&Params { codec, hw: Hw::parse(&o.hw), speed, compat: true, crf: Some(crf), kbps: None, vf: &vf }).into_iter().map(OsString::from));
        }
        for k in &audio {
            a.extend([s("-map"), format!("0:a:{k}").into()]);
        }
        let kbps = if o.audio_kbps == 0 { 192 } else { o.audio_kbps };
        a.extend([s("-c:a"), s("aac"), s("-b:a"), format!("{kbps}k").into(), s("-ac"), s("2"), s("-map_chapters"), s("0"), s("-movflags"), s("+faststart")]);
    } else {
        a.extend([s("-map"), s("0:v:0")]);
        for k in &audio {
            a.extend([s("-map"), format!("0:a:{k}").into()]);
        }
        for k in pick(&t.subs, &o.sub_langs, false) {
            a.extend([s("-map"), format!("0:s:{k}").into()]);
        }
        a.extend([s("-c"), s("copy"), s("-map_chapters"), s("0")]);
    }
    a
}

/// Copia os títulos elixidos a `dir`. Con varios, van a un cartafol novo co nome do disco.
pub fn rip(source: &str, dir: &Path, titles: &[u32], o: &DvdOptions) -> Result<DvdReport> {
    if titles.is_empty() {
        return Err(fail("no-tracks", ""));
    }
    let bin = dvd_ffmpeg()?;
    let src = normalize(source);
    let ext = if o.format == "mp4" { "mp4" } else { "mkv" };
    let base = if o.name.trim().is_empty() { "DVD".to_string() } else { safe_name(&o.name) };
    std::fs::create_dir_all(dir)?;
    let folder = if titles.len() > 1 { free_path(dir, &base, "") } else { dir.to_path_buf() };
    let made_folder = titles.len() > 1;
    if made_folder {
        std::fs::create_dir_all(&folder)?;
    }
    let prefix = css_dir();
    let mut outputs: Vec<PathBuf> = Vec::new();
    let result = (|| -> Result<()> {
        for (i, n) in titles.iter().enumerate() {
            let t = probe_title(&bin, &src, *n).ok_or_else(|| fail("unreadable", format!("título {n}")))?;
            let stem = if made_folder { format!("{base} - Título {n:02}") } else { base.clone() };
            let out = free_path(&folder, &stem, ext);
            let part = folder.join(format!(".trasno-{}.part.{ext}", uuid::Uuid::new_v4()));
            let mut args = title_args(&src, &t, o);
            args.push(part.clone().into());
            ffmpeg::set_progress_phase(i as f64 / titles.len() as f64, 1.0 / titles.len() as f64);
            ffmpeg::set_expected_duration(Some(t.seconds));
            let r = ffmpeg::run_ffmpeg_with(&bin, &args, prefix.as_deref()).and_then(|r| ffmpeg::check_success(&r).map(|_| r));
            match r {
                Ok(_) => {
                    crate::integrity::assert_non_empty_file(&part).inspect_err(|_| {
                        let _ = std::fs::remove_file(&part);
                    })?;
                    std::fs::rename(&part, &out).map_err(EngineError::Io)?;
                    outputs.push(out);
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
                    // Un erro de lectura sen a biblioteca é case seguro a protección.
                    if let (EngineError::FfmpegFailed { .. }, None) = (&e, css_library()) {
                        return Err(fail("css", ""));
                    }
                    return Err(e);
                }
            }
        }
        Ok(())
    })();
    ffmpeg::set_progress_phase(0.0, 1.0);
    ffmpeg::set_expected_duration(None);
    if let Err(e) = result {
        for o in &outputs {
            let _ = std::fs::remove_file(o);
        }
        if made_folder {
            let _ = std::fs::remove_dir(&folder);
        }
        return Err(e);
    }
    let bytes_written = outputs.iter().filter_map(|p| std::fs::metadata(p).ok()).map(|m| m.len()).sum();
    Ok(DvdReport { outputs, folder, bytes_written })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn title() -> DvdTitle {
        let j = json!({
            "format": {"duration": "5400.5"},
            "chapters": [{}, {}, {}],
            "streams": [
                {"codec_type": "video", "width": 720, "height": 576, "avg_frame_rate": "25/1", "field_order": "tt"},
                {"codec_type": "audio", "codec_name": "ac3", "channels": 6, "tags": {"language": "spa"}},
                {"codec_type": "audio", "codec_name": "ac3", "channels": 2, "tags": {"language": "eng"}},
                {"codec_type": "subtitle", "codec_name": "dvd_subtitle", "tags": {"language": "spa"}},
                {"codec_type": "subtitle", "codec_name": "dvd_subtitle", "tags": {"language": "eng"}}
            ]
        });
        parse_title(1, &j).unwrap()
    }

    fn text(a: &[OsString]) -> String {
        a.iter().map(|x| x.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn le_un_titulo() {
        let t = title();
        assert_eq!((t.width, t.height, t.chapters), (720, 576, 3));
        assert!(t.interlaced);
        assert_eq!(t.fps, 25.0);
        assert_eq!(t.audio.len(), 2);
        assert_eq!(t.subs[1].lang, "eng");
        assert_eq!(t.audio[0].channels, 6);
    }

    #[test]
    fn mkv_copia_todo_o_pedido() {
        let t = title();
        let all = text(&title_args("D:\\", &t, &DvdOptions { format: "mkv".into(), ..Default::default() }));
        assert!(all.contains("-f dvdvideo -title 1 -i D:\\"));
        assert!(all.contains("-map 0:a:0") && all.contains("-map 0:a:1"));
        assert!(!all.contains("0:s:"), "sen idiomas de subtítulos non se leva ningún");
        assert!(all.contains("-c copy") && all.contains("-map_chapters 0"));
        let some = text(&title_args("D:\\", &t, &DvdOptions { format: "mkv".into(), audio_langs: vec!["eng".into()], sub_langs: vec!["es".into()], ..Default::default() }));
        assert!(some.contains("-map 0:a:1") && !some.contains("-map 0:a:0"));
        assert!(some.contains("-map 0:s:0") && !some.contains("-map 0:s:1"));
    }

    #[test]
    fn mp4_recodifica_cun_so_son_e_pixeles_cadrados() {
        let t = title();
        let a = text(&title_args("x.iso", &t, &DvdOptions { format: "mp4".into(), crf: 20, deinterlace: true, ..Default::default() }));
        assert!(a.contains("libx264") && a.contains("-crf 20"));
        assert!(a.contains("yadif=deint=interlaced") && a.contains("setsar=1"));
        assert_eq!(a.matches("-map 0:a:").count(), 1);
        assert!(!a.contains("-c copy"));
        let burn = text(&title_args("x.iso", &t, &DvdOptions { format: "mp4".into(), burn_lang: "en".into(), ..Default::default() }));
        assert!(burn.contains("-filter_complex") && burn.contains("[0:s:1]overlay"));
    }

    #[test]
    fn idiomas_que_non_hai_caen_ao_primeiro_son() {
        let t = title();
        let a = text(&title_args("x", &t, &DvdOptions { format: "mkv".into(), audio_langs: vec!["fra".into()], ..Default::default() }));
        assert!(a.contains("-map 0:a:0") && !a.contains("-map 0:a:1"));
    }

    #[test]
    fn idiomas_de_dous_e_tres_letras_son_o_mesmo() {
        assert!(lang_match("spa", &["es".into()]));
        assert!(lang_match("en", &["eng".into()]));
        assert!(lang_match("fre", &["fr".into()]));
        assert!(!lang_match("spa", &["en".into()]));
        assert!(!lang_match("", &["en".into()]));
    }

    #[test]
    fn normaliza_as_orixes() {
        assert_eq!(normalize("e:"), "E:\\");
        assert_eq!(normalize("disco.iso"), "disco.iso");
    }
}
