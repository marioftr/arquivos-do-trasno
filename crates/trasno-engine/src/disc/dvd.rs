//! DVD-Video (dunha unidade, un ISO ou un cartafol `VIDEO_TS`): lista os títulos e pasa os elixidos a MKV (sen recodificar) ou MP4.
//! A lectura faina o demuxer `dvdvideo` de FFmpeg (libdvdread e libdvdnav), que só traen as compilacións completas. Un DVD comercial
//! cifrado (CSS) le se hai unha `libdvdcss-2.dll` á man: a app non a leva, a persoa pona onde se lle di.
//!
//! `dvdvideo` segue a navegación do disco e corta o título onde esta o manda (unha cela con pausa, un salto, un menú): nun disco
//! gravado a man isto deixa a copia a medias. Por iso, se o disco non está cifrado, a copia comproba cuánto dura o resultado e, se
//! falta, ou se o disco ten pausas ou `dvdvideo` non o le, le as celas do título directamente (`vob`).

use super::audio::{free_path, safe_name};
use super::vob::{self, Layout, Root, Scramble, VobSet};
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
    /// Identificador do fluxo no disco (o que mostra ffprobe: 0x80 para o primeiro AC-3, 0x20 para o primeiro subtítulo).
    pub id: u32,
}

#[derive(Debug, Clone, Serialize)]
pub struct DvdTitle {
    pub number: u32,
    /// Conxunto de títulos (VTS) e número dentro del, se se leu o índice do disco.
    #[serde(skip)]
    pub vts: u32,
    #[serde(skip)]
    pub ttn: u32,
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
    /// Se o título principal se pode ler de verdade (con `dvdvideo` ou directamente).
    pub readable: bool,
    /// O vídeo do disco está cifrado (CSS): marcado nos sectores, non adiviñado polos erros.
    pub scrambled: bool,
    /// Pódense ler as celas directamente (disco sen cifrar con índice lexible).
    pub direct: bool,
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
    // VLC instalado só para o usuario.
    if let Some(p) = std::env::var_os("LOCALAPPDATA") {
        v.push(PathBuf::from(p).join("Programs").join("VideoLAN").join("VLC"));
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
                id: s["id"].as_str().and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok()).unwrap_or(0),
            })
            .collect()
    };
    let fps = video["avg_frame_rate"].as_str().map(ratio).filter(|f| *f > 0.0).or_else(|| video["r_frame_rate"].as_str().map(ratio)).unwrap_or(0.0);
    Some(DvdTitle {
        number,
        vts: 0,
        ttn: 0,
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

/// Un disco roto pode deixar a `dvdvideo` dando voltas sen fin: toda lectura de proba ten un límite de tempo.
fn probe_title(bin: &Path, source: &str, number: u32) -> Option<DvdTitle> {
    let mut cmd = tool(&sibling(bin, "ffprobe"));
    cmd.args(["-v", "error", "-f", "dvdvideo", "-title", &number.to_string(), "-show_format", "-show_streams", "-show_chapters", "-print_format", "json", source]);
    let out = ffmpeg::run_external(cmd, std::time::Duration::from_secs(40)).ok()?;
    if out.code != Some(0) {
        return None;
    }
    let j: Value = serde_json::from_str(&out.stdout).ok()?;
    parse_title(number, &j)
}

/// Os títulos tal e como os di o índice do disco (IFO), sen pasar por `dvdvideo`: serve cando este non le o disco.
pub fn ifo_titles(layout: &Layout) -> Vec<DvdTitle> {
    (1..=layout.titles.len() as u32)
        .filter_map(|n| {
            let (t, v, pgc) = layout.title(n)?;
            let streams = |ids: Vec<(Option<u32>, &'static str, String, u32)>| -> Vec<DvdStream> {
                ids.into_iter()
                    .filter_map(|(id, codec, lang, channels)| id.map(|id| (id, codec, lang, channels)))
                    .enumerate()
                    .map(|(i, (id, codec, lang, channels))| DvdStream { index: i as u32, codec: codec.to_string(), lang, channels, id })
                    .collect()
            };
            let audio = streams(v.audio.iter().enumerate().map(|(i, a)| (v.audio_id(pgc, i), a.codec(), a.lang.clone(), a.channels)).collect());
            let subs = streams(v.subs.iter().enumerate().map(|(i, l)| (v.sub_id(pgc, i), "dvd_subtitle", l.clone(), 0)).collect());
            let seconds = if pgc.cells_seconds() > 0.0 { pgc.cells_seconds() } else { pgc.seconds };
            Some(DvdTitle {
                number: n,
                vts: t.vts,
                ttn: t.ttn,
                seconds,
                chapters: t.chapters,
                width: v.width,
                height: v.height,
                fps: if v.pal { 25.0 } else { 30000.0 / 1001.0 },
                interlaced: true,
                audio,
                subs,
            })
        })
        .collect()
}

/// Os títulos do DVD. Co índice do disco proba cada un (en serie nunha unidade, que non gusta de lecturas á vez; en paralelo se non) e
/// o que falla non corta a lista; sen índice, proba o 1, o 2… ata que non hai máis.
fn list_titles(bin: &Path, source: &str, layout: Option<&Layout>, serial: bool) -> Vec<DvdTitle> {
    let probe = |nums: Vec<u32>| -> Vec<(u32, Option<DvdTitle>)> {
        if serial {
            nums.into_iter().map(|n| (n, probe_title(bin, source, n))).collect()
        } else {
            std::thread::scope(|sc| {
                let hs: Vec<_> = nums.into_iter().map(|n| (n, sc.spawn(move || probe_title(bin, source, n)))).collect();
                hs.into_iter().map(|(n, h)| (n, h.join().ok().flatten())).collect()
            })
        }
    };
    let mut all = Vec::new();
    if let Some(l) = layout {
        let nums: Vec<u32> = (1..=l.titles.len() as u32).collect();
        for chunk in nums.chunks(if serial { 1 } else { 4 }) {
            for (n, t) in probe(chunk.to_vec()) {
                if let Some(mut t) = t {
                    if let Some((r, _, _)) = l.title(n) {
                        t.vts = r.vts;
                        t.ttn = r.ttn;
                    }
                    all.push(t);
                }
            }
        }
        return all;
    }
    let (mut next, mut misses) = (1u32, 0u32);
    while next < 100 && misses < 4 {
        let batch = probe((next..next + 4).collect());
        for (_, t) in batch {
            match t {
                Some(t) => {
                    misses = 0;
                    all.push(t);
                }
                None => misses += 1,
            }
        }
        if all.is_empty() {
            break;
        }
        next += 4;
    }
    all
}

/// Proba a ler uns segundos do título: así se sabe de antemán se `dvdvideo` o le.
fn readable(bin: &Path, source: &str, title: u32) -> bool {
    let mut cmd = tool(bin);
    cmd.args(["-hide_banner", "-v", "error", "-f", "dvdvideo", "-title", &title.to_string(), "-i", source, "-map", "0:v:0", "-t", "2", "-f", "null", "-"]);
    ffmpeg::run_external(cmd, std::time::Duration::from_secs(90)).map(|o| o.code == Some(0)).unwrap_or(false)
}

/// Mira un DVD sen copiar nada.
pub fn open(source: &str) -> Result<DvdInfo> {
    let bin = dvd_ffmpeg()?;
    let src = normalize(source);
    let root = Root::open(&src);
    let layout = root.as_ref().and_then(Layout::read);
    let scramble = root.as_ref().map(vob::scramble_state).unwrap_or(Scramble::Unreadable);
    let mut titles = list_titles(&bin, &src, layout.as_ref(), super::drive::drive_letter(source).is_some());
    if titles.is_empty() {
        titles = layout.as_ref().map(ifo_titles).unwrap_or_default();
    }
    if titles.is_empty() {
        return Err(fail(if has_video_ts(source) { "unreadable-video" } else { "no-dvd-titles" }, ""));
    }
    let main = titles.iter().max_by(|a, b| a.seconds.total_cmp(&b.seconds)).map(|t| t.number).unwrap_or(1);
    let direct = match (&root, &layout) {
        (Some(r), Some(l)) if scramble == Scramble::Clear => l.title(main).map(|(t, _, _)| VobSet::open(r, t.vts).is_some()).unwrap_or(false),
        _ => false,
    };
    let readable = direct || readable(&bin, &src, main);
    Ok(DvdInfo {
        titles,
        readable,
        scrambled: scramble == Scramble::Scrambled,
        direct,
        css_library: css_library().map(|p| p.to_string_lossy().into_owned()),
        css_folder: css_folder().to_string_lossy().into_owned(),
    })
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
    /// Nome do disco, para nomear os ficheiros (e o cartafol, se saen varios títulos).
    pub name: String,
    /// Nome propio de cada título (polo seu número): se falta ou está baleiro, vale o do disco.
    pub title_names: std::collections::HashMap<u32, String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DvdReport {
    pub outputs: Vec<PathBuf>,
    pub folder: PathBuf,
    pub bytes_written: u64,
    /// Títulos que se copiaron lendo as celas directamente (FFmpeg cortáballos ou non lía o disco).
    pub direct: Vec<u32>,
    /// Títulos que quedaron máis curtos do que di o disco.
    pub short: Vec<ShortTitle>,
    /// O disco ía cifrado e non había libdvdcss: a copia intentouse igual, pero pode ter saído estragada.
    pub locked: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ShortTitle {
    pub number: u32,
    pub expected: f64,
    pub got: f64,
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

/// Canto se agarda sen sinal de vida da lectura antes de cortala (as probas encurtan isto con `TRASNO_DVD_STALL_SECS`).
fn stall_limit() -> std::time::Duration {
    let secs = std::env::var("TRASNO_DVD_STALL_SECS").ok().and_then(|v| v.parse().ok()).unwrap_or(180);
    std::time::Duration::from_secs(secs)
}

/// De onde le FFmpeg o título.
enum Input<'a> {
    /// `dvdvideo`: segue a navegación do disco.
    Nav(&'a str),
    /// As celas que lle mandamos por `stdin` e, se hai, un ficheiro cos capítulos.
    Direct { chapters: Option<&'a Path> },
}

fn chosen<'a>(streams: &'a [DvdStream], wanted: &[String], all: bool) -> Vec<&'a DvdStream> {
    pick(streams, wanted, all).into_iter().filter_map(|i| streams.iter().find(|s| s.index == i)).collect()
}

/// Como se nomea un fluxo: pola súa posición (`dvdvideo`) ou polo seu identificador no disco (lectura directa).
fn spec(input: &Input, kind: char, s: &DvdStream) -> String {
    match input {
        Input::Direct { .. } if s.id != 0 => format!("0:#0x{:x}?", s.id),
        _ => format!("0:{kind}:{}", s.index),
    }
}

fn build_args(input: &Input, t: &DvdTitle, o: &DvdOptions, with_subs: bool) -> Vec<OsString> {
    let s = |x: &str| OsString::from(x);
    let mut a: Vec<OsString> = match input {
        Input::Nav(src) => vec![s("-f"), s("dvdvideo"), s("-title"), t.number.to_string().into(), s("-i"), (*src).into()],
        Input::Direct { chapters } => {
            let mut v = vec![s("-probesize"), s("100M"), s("-analyzeduration"), s("60M"), s("-fflags"), s("+genpts"), s("-f"), s("mpeg"), s("-i"), s("pipe:0")];
            if let Some(c) = chapters {
                v.extend([s("-f"), s("ffmetadata"), s("-i"), c.as_os_str().to_os_string()]);
            }
            v
        }
    };
    let mut audio = chosen(&t.audio, &o.audio_langs, true);
    if audio.is_empty() {
        audio = t.audio.first().into_iter().collect();
    }
    let chapters: [&str; 2] = match input {
        Input::Nav(_) => ["-map_chapters", "0"],
        Input::Direct { chapters: Some(_) } => ["-map_chapters", "1"],
        Input::Direct { chapters: None } => ["-map_chapters", "-1"],
    };
    if o.format == "mp4" {
        audio.truncate(1);
        let burn = (!o.burn_lang.is_empty()).then(|| chosen(&t.subs, std::slice::from_ref(&o.burn_lang), false).first().copied()).flatten();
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
            let label = match input {
                Input::Direct { .. } if k.id != 0 => format!("0:i:0x{:x}", k.id),
                _ => format!("0:s:{}", k.index),
            };
            chain.push_str(&format!("[a][{label}]overlay=eof_action=pass[b];[b]{square}[v]"));
            a.extend([s("-filter_complex"), chain.into(), s("-map"), s("[v]")]);
            a.extend(video_encode::args(&Params { codec, hw: Hw::parse(&o.hw), speed, compat: true, crf: Some(crf), kbps: None, vf: &none }).into_iter().map(OsString::from));
        } else {
            let mut vf = pre;
            vf.push(square);
            let vf = Some(vf.join(","));
            a.extend([s("-map"), s("0:v:0")]);
            a.extend(video_encode::args(&Params { codec, hw: Hw::parse(&o.hw), speed, compat: true, crf: Some(crf), kbps: None, vf: &vf }).into_iter().map(OsString::from));
        }
        for st in &audio {
            a.extend([s("-map"), spec(input, 'a', st).into()]);
        }
        let kbps = if o.audio_kbps == 0 { 192 } else { o.audio_kbps };
        a.extend([s("-c:a"), s("aac"), s("-b:a"), format!("{kbps}k").into(), s("-ac"), s("2"), s(chapters[0]), s(chapters[1]), s("-movflags"), s("+faststart")]);
    } else {
        a.extend([s("-map"), s("0:v:0")]);
        for st in &audio {
            a.extend([s("-map"), spec(input, 'a', st).into()]);
        }
        let subs = if with_subs { chosen(&t.subs, &o.sub_langs, false) } else { Vec::new() };
        for st in &subs {
            a.extend([s("-map"), spec(input, 's', st).into()]);
        }
        a.extend([s("-c"), s("copy")]);
        // O son LPCM do DVD non cabe en Matroska tal cal: vai sen perdas a FLAC.
        for (j, st) in audio.iter().enumerate() {
            if st.codec == "pcm_dvd" {
                a.extend([s(&format!("-c:a:{j}")), s("flac")]);
            }
        }
        a.extend([s(chapters[0]), s(chapters[1])]);
        if matches!(input, Input::Direct { .. }) {
            for (j, st) in subs.iter().enumerate() {
                if !st.lang.is_empty() {
                    a.extend([s(&format!("-metadata:s:s:{j}")), format!("language={}", iso3(&st.lang)).into()]);
                }
            }
        }
    }
    if matches!(input, Input::Direct { .. }) {
        // Sen `dvdvideo` o idioma non vén no fluxo: póñeselle a man.
        for (j, st) in audio.iter().enumerate() {
            if !st.lang.is_empty() {
                a.extend([s(&format!("-metadata:s:a:{j}")), format!("language={}", iso3(&st.lang)).into()]);
            }
        }
    }
    a
}

/// Os argumentos de FFmpeg para un título lido con `dvdvideo` (sen o ficheiro de saída). Función pura, para poder probala.
pub fn title_args(source: &str, t: &DvdTitle, o: &DvdOptions) -> Vec<OsString> {
    build_args(&Input::Nav(source), t, o, true)
}

/// Os argumentos para un título lido directamente (as celas entran por `stdin`).
pub fn direct_args(t: &DvdTitle, o: &DvdOptions, chapters: Option<&Path>, with_subs: bool) -> Vec<OsString> {
    build_args(&Input::Direct { chapters }, t, o, with_subs)
}

/// Un ficheiro de capítulos para FFmpeg.
pub fn chapters_meta(starts: &[f64], total: f64) -> String {
    let ms = |s: f64| (s * 1000.0).round() as i64;
    let mut out = String::from(";FFMETADATA1\n");
    for (i, st) in starts.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(total).max(*st + 0.001);
        out.push_str(&format!("[CHAPTER]\nTIMEBASE=1/1000\nSTART={}\nEND={}\ntitle=Capítulo {}\n", ms(*st), ms(end), i + 1));
    }
    out
}

/// Se o resultado dura moito menos do que di o disco.
pub fn is_short(expected: f64, got: f64) -> bool {
    expected > 20.0 && got < expected * 0.9 && expected - got > 15.0
}

fn media_seconds(bin: &Path, file: &Path) -> Option<f64> {
    let out = tool(&sibling(bin, "ffprobe")).args(["-v", "error", "-show_entries", "format=duration", "-of", "csv=p=0"]).arg(file).stdout(Stdio::piped()).stderr(Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&out.stdout).trim().parse::<f64>().ok().filter(|d| d.is_finite() && *d >= 0.0)
}

/// O que se precisa para ler un título directamente.
struct Plan {
    set: VobSet,
    cells: Vec<vob::Cell>,
    expected: f64,
    stills: bool,
    chapters: Vec<f64>,
}

struct Ctx<'a> {
    bin: &'a Path,
    src: &'a str,
    root: Option<&'a Root>,
    layout: Option<&'a Layout>,
    prefix: Option<&'a Path>,
    scramble: Scramble,
}

impl Ctx<'_> {
    fn plan(&self, t: &DvdTitle) -> Option<Plan> {
        if self.scramble != Scramble::Clear {
            return None;
        }
        let (r, l) = (self.root?, self.layout?);
        let (tr, _, pgc) = l.title(t.number)?;
        let cells: Vec<vob::Cell> = pgc.played_cells().into_iter().cloned().collect();
        if cells.is_empty() {
            return None;
        }
        Some(Plan { set: VobSet::open(r, tr.vts)?, expected: pgc.cells_seconds(), stills: pgc.has_stills(), chapters: pgc.chapter_starts(), cells })
    }

    /// Copia o título con `dvdvideo`.
    fn nav(&self, t: &DvdTitle, o: &DvdOptions, part: &Path) -> Result<()> {
        let mut args = build_args(&Input::Nav(self.src), t, o, true);
        args.push(part.into());
        // Un disco roto pode deixar a lectura parada para sempre: sen sinal de vida en tres minutos, córtase.
        let r = ffmpeg::run_ffmpeg_stall(self.bin, &args, self.prefix, stall_limit())?;
        ffmpeg::check_success(&r)
    }

    /// Copia o título lendo as súas celas.
    fn direct(&self, plan: &Plan, t: &DvdTitle, o: &DvdOptions, part: &Path) -> Result<()> {
        let root = self.root.ok_or_else(|| fail("unreadable", ""))?;
        let meta = part.with_extension("meta");
        std::fs::write(&meta, chapters_meta(&plan.chapters, plan.expected)).map_err(EngineError::Io)?;
        let wants_subs = o.format != "mp4" && !o.sub_langs.is_empty();
        let mut result = Err(fail("unreadable", ""));
        // Os subtítulos sen paleta dan problemas nalgúns discos: se fallan, volve tentalo sen eles.
        for with_subs in if wants_subs { vec![true, false] } else { vec![false] } {
            let mut args = build_args(&Input::Direct { chapters: Some(&meta) }, t, o, with_subs);
            args.push(part.into());
            let cells: Vec<&vob::Cell> = plan.cells.iter().collect();
            result = ffmpeg::run_fed(self.bin, &args, self.prefix, |stdin| vob::feed(root, &plan.set, &cells, stdin, &mut ffmpeg::report_progress).map(|_| ())).and_then(|r| ffmpeg::check_success(&r));
            match &result {
                Ok(()) | Err(EngineError::Cancelled) => break,
                Err(_) => {
                    let _ = std::fs::remove_file(part);
                }
            }
        }
        let _ = std::fs::remove_file(&meta);
        result
    }

    /// O erro que se lle di á persoa cando `dvdvideo` falla e non hai outro xeito.
    fn read_failure(&self, e: EngineError) -> EngineError {
        match (self.scramble, css_library().is_some()) {
            (Scramble::Scrambled, false) => fail("css", ""),
            (Scramble::Scrambled, true) => fail("css-lib", ""),
            _ => e,
        }
    }
}

struct Done {
    direct: bool,
    expected: f64,
    got: Option<f64>,
}

/// Copia un título a `part`: con `dvdvideo`, ou directamente se o disco ten pausas, `dvdvideo` falla ou o resultado queda curto.
fn rip_title(c: &Ctx, t: &DvdTitle, o: &DvdOptions, part: &Path) -> Result<Done> {
    let plan = c.plan(t);
    let expected = plan.as_ref().map(|p| p.expected).filter(|e| *e > 0.0).unwrap_or(t.seconds);
    ffmpeg::set_expected_duration(Some(expected));
    let finish = |direct: bool| Done { direct, expected, got: media_seconds(c.bin, part) };
    // Se se pode ler directamente, só se usa `dvdvideo` cando é de fiar: ten pausas ou non le o disco (ou dá voltas sen fin) → directo.
    let nav_ok = plan.is_none() || readable(c.bin, c.src, t.number);
    if let Some(p) = plan.as_ref().filter(|p| p.stills || !nav_ok) {
        match c.direct(p, t, o, part) {
            Ok(()) => return Ok(finish(true)),
            Err(EngineError::Cancelled) => return Err(EngineError::Cancelled),
            Err(_) => {}
        }
    }
    match c.nav(t, o, part) {
        Ok(()) => {
            let got = media_seconds(c.bin, part);
            if let (Some(p), Some(g)) = (plan.as_ref(), got) {
                if is_short(expected, g) {
                    let alt = part.with_extension(format!("2.{}", part.extension().and_then(|e| e.to_str()).unwrap_or("mkv")));
                    match c.direct(p, t, o, &alt) {
                        Ok(()) if media_seconds(c.bin, &alt).unwrap_or(0.0) > g => {
                            std::fs::rename(&alt, part).map_err(EngineError::Io)?;
                            return Ok(finish(true));
                        }
                        Err(EngineError::Cancelled) => {
                            let _ = std::fs::remove_file(&alt);
                            return Err(EngineError::Cancelled);
                        }
                        _ => {
                            let _ = std::fs::remove_file(&alt);
                        }
                    }
                }
            }
            Ok(finish(false))
        }
        Err(EngineError::Cancelled) => Err(EngineError::Cancelled),
        Err(e) => {
            let _ = std::fs::remove_file(part);
            match plan.as_ref() {
                Some(p) => c.direct(p, t, o, part).map(|_| finish(true)).map_err(|e2| if matches!(e2, EngineError::Cancelled) { e2 } else { c.read_failure(e) }),
                None => Err(c.read_failure(e)),
            }
        }
    }
}

/// O que sae ten que abrirse de verdade: un vídeo con duración. Un ficheiro que non se le non se entrega coma se estivese ben.
fn check_output(p: &Path) -> Result<()> {
    let v = ffmpeg::probe(p).map_err(|_| EngineError::EmptyOrCorruptOutput)?;
    let has_video = v["streams"].as_array().is_some_and(|s| s.iter().any(|x| x["codec_type"] == "video"));
    let secs = v["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
    if has_video && secs > 0.0 { Ok(()) } else { Err(EngineError::EmptyOrCorruptOutput) }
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
    let root = Root::open(&src);
    let layout = root.as_ref().and_then(Layout::read);
    let scramble = root.as_ref().map(vob::scramble_state).unwrap_or(Scramble::Unreadable);
    // Sempre se tenta: con libdvdcss (a da app, a de VLC…) FFmpeg descífrao soo. Se está cifrado e non hai biblioteca, intentase igual
    // (o aviso do cifrado nunca é unha razón para non probar) e, se sae, dícese para que se mire o resultado.
    let locked = scramble == Scramble::Scrambled && css_library().is_none();
    let ctx = Ctx { bin: &bin, src: &src, root: root.as_ref(), layout: layout.as_ref(), prefix: prefix.as_deref(), scramble };
    let mut outputs: Vec<PathBuf> = Vec::new();
    let mut direct: Vec<u32> = Vec::new();
    let mut short: Vec<ShortTitle> = Vec::new();
    let result = (|| -> Result<()> {
        for (i, n) in titles.iter().enumerate() {
            let t = probe_title(&bin, &src, *n)
                .map(|mut t| {
                    if let Some((r, _, _)) = layout.as_ref().and_then(|l| l.title(*n)) {
                        t.vts = r.vts;
                        t.ttn = r.ttn;
                    }
                    t
                })
                .or_else(|| layout.as_ref().and_then(|l| ifo_titles(l).into_iter().find(|t| t.number == *n)))
                .ok_or_else(|| fail("unreadable", format!("título {n}")))?;
            let stem = match o.title_names.get(n).map(|s| s.trim()).filter(|s| !s.is_empty()) {
                Some(own) => safe_name(own),
                None if made_folder => format!("{base} - Título {n:02}"),
                None => base.clone(),
            };
            let out = free_path(&folder, &stem, ext);
            let part = folder.join(format!(".trasno-{}.part.{ext}", uuid::Uuid::new_v4()));
            ffmpeg::set_progress_phase(i as f64 / titles.len() as f64, 1.0 / titles.len() as f64);
            match rip_title(&ctx, &t, o, &part) {
                Ok(d) => {
                    crate::integrity::assert_non_empty_file(&part).and_then(|_| check_output(&part)).inspect_err(|_| {
                        let _ = std::fs::remove_file(&part);
                    })?;
                    std::fs::rename(&part, &out).map_err(EngineError::Io)?;
                    outputs.push(out);
                    if d.direct {
                        direct.push(*n);
                    }
                    if let Some(g) = d.got.filter(|g| is_short(d.expected, *g)) {
                        short.push(ShortTitle { number: *n, expected: d.expected, got: g });
                    }
                }
                Err(e) => {
                    let _ = std::fs::remove_file(&part);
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
    Ok(DvdReport { outputs, folder, bytes_written, direct, short, locked })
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
