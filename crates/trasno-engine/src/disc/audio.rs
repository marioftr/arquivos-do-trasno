//! CD de audio (dunha unidade ou dunha imaxe BIN/CUE) a ficheiros: le os sectores en bruto, comproba a lectura e pasa o son a
//! FFmpeg para gardalo en FLAC, MP3, M4A, Opus, OGG ou WAV, con etiquetas e portada.

use super::cue::{self, OutTrack};
use super::drive;
use super::toc::{Toc, SECTOR};
use crate::error::{EngineError, Result};
use crate::ffmpeg;
use crate::music_tags::{self, CoverAction, Tags};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// Sectores que se len de cada vez.
const CHUNK: u32 = 16;
/// Veces máximas que se volve ler un anaco que non sae igual dúas veces seguidas.
const RETRIES: u32 = 8;

#[derive(Debug, Clone, Serialize)]
pub struct AudioTrackInfo {
    pub number: u32,
    pub sectors: u64,
    pub seconds: f64,
    /// Título e artista que ten o propio disco (CD-Text ou CUE), se os ten.
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct AudioDisc {
    pub tracks: Vec<AudioTrackInfo>,
    pub album: String,
    pub artist: String,
    /// Identificador de MusicBrainz e TOC para a busca aproximada (só discos reais).
    pub disc_id: Option<String>,
    pub toc: Option<String>,
    /// Se ademais de audio ten pistas de datos (CD mixto).
    pub has_data: bool,
}

/// Onde está o son dunha pista.
#[derive(Debug, Clone)]
enum Loc {
    Lba(u32),
    File { path: PathBuf, start: u64 },
}

struct RipTrack {
    number: u32,
    sectors: u64,
    loc: Loc,
}

fn seconds(sectors: u64) -> f64 {
    sectors as f64 / 75.0
}

/// Mira un disco de audio. `source`: unha unidade («D:») ou un ficheiro `.cue`.
fn layout(source: &str) -> Result<(AudioDisc, Vec<RipTrack>)> {
    if let Some(letter) = drive::drive_letter(source) {
        #[cfg(windows)]
        {
            let dev = drive::Device::open(&letter)?;
            let toc: Toc = dev.toc()?;
            let text = dev.cd_text();
            let mut tracks = Vec::new();
            let mut rt = Vec::new();
            for (i, t) in toc.tracks.iter().enumerate().filter(|(_, t)| t.audio) {
                let sectors = toc.sectors_of(i) as u64;
                tracks.push(AudioTrackInfo {
                    number: t.number,
                    sectors,
                    seconds: seconds(sectors),
                    title: text.titles.get(&t.number).cloned().unwrap_or_default(),
                    artist: text.artists.get(&t.number).cloned().unwrap_or_default(),
                });
                rt.push(RipTrack { number: t.number, sectors, loc: Loc::Lba(t.lba) });
            }
            if tracks.is_empty() {
                return Err(EngineError::Disc { code: "bad-toc", detail: "Este disco non ten pistas de audio.".into() });
            }
            let disc = AudioDisc {
                tracks,
                album: text.titles.get(&0).cloned().unwrap_or_default(),
                artist: text.artists.get(&0).cloned().unwrap_or_default(),
                disc_id: toc.musicbrainz_id(),
                toc: toc.musicbrainz_toc(),
                has_data: toc.tracks.iter().any(|t| !t.audio),
            };
            return Ok((disc, rt));
        }
        #[cfg(not(windows))]
        {
            let _ = letter;
            return Err(EngineError::Disc { code: "windows-only", detail: String::new() });
        }
    }
    let path = Path::new(source);
    let text = std::fs::read(path).map_err(|_| EngineError::Disc { code: "unknown-source", detail: source.into() })?;
    let text = String::from_utf8(text.clone()).unwrap_or_else(|_| text.iter().map(|&b| b as char).collect());
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let sheet = cue::parse(&text, base)?;
    let mut tracks = Vec::new();
    let mut rt = Vec::new();
    for t in sheet.tracks.iter().filter(|t| t.audio) {
        let Some(sectors) = t.sectors else {
            return Err(EngineError::Disc { code: "bad-cue", detail: format!("non atopo o ficheiro «{}»", sheet.files[t.file].display()) });
        };
        if !sheet.files[t.file].is_file() {
            return Err(EngineError::Disc { code: "bad-cue", detail: format!("non atopo o ficheiro «{}»", sheet.files[t.file].display()) });
        }
        tracks.push(AudioTrackInfo { number: t.number, sectors, seconds: seconds(sectors), title: t.title.clone(), artist: t.performer.clone() });
        rt.push(RipTrack { number: t.number, sectors, loc: Loc::File { path: sheet.files[t.file].clone(), start: t.start } });
    }
    if tracks.is_empty() {
        return Err(EngineError::Disc { code: "bad-cue", detail: "non ten pistas de audio".into() });
    }
    let disc = AudioDisc { tracks, album: sheet.title.clone(), artist: sheet.performer.clone(), disc_id: None, toc: None, has_data: sheet.tracks.iter().any(|t| !t.audio) };
    Ok((disc, rt))
}

/// Mira un disco de audio sen copiar nada.
pub fn open(source: &str) -> Result<AudioDisc> {
    layout(source).map(|(d, _)| d)
}

/// Quen le os sectores.
struct Reader {
    #[cfg(windows)]
    dev: Option<drive::Device>,
    file: Option<(PathBuf, File)>,
}

impl Reader {
    fn new(source: &str) -> Result<Reader> {
        #[cfg(windows)]
        {
            let dev = match drive::drive_letter(source) {
                Some(l) => Some(drive::Device::open(&l)?),
                None => None,
            };
            Ok(Reader { dev, file: None })
        }
        #[cfg(not(windows))]
        {
            let _ = source;
            Ok(Reader { file: None })
        }
    }

    fn read(&mut self, loc: &Loc, sector: u64, count: u32, out: &mut [u8]) -> std::io::Result<()> {
        let want = count as usize * SECTOR;
        match loc {
            #[cfg(windows)]
            Loc::Lba(lba) => match &self.dev {
                Some(d) => d.read_audio(*lba + sector as u32, count, out),
                None => Err(std::io::Error::other("sen unidade")),
            },
            #[cfg(not(windows))]
            Loc::Lba(_) => Err(std::io::Error::other("sen unidade")),
            Loc::File { path, start } => {
                if self.file.as_ref().map(|(p, _)| p != path).unwrap_or(true) {
                    self.file = Some((path.clone(), File::open(path)?));
                }
                let f = &mut self.file.as_mut().expect("aberto").1;
                f.seek(SeekFrom::Start((start + sector) * SECTOR as u64))?;
                f.read_exact(&mut out[..want])
            }
        }
    }
}

#[derive(Debug, Clone, Copy, Default, Serialize)]
pub struct ReadStats {
    /// Anacos que tiveron que lerse máis de unha vez porque non saían igual.
    pub rereads: u32,
    /// Anacos que nunca saíron igual dúas veces seguidas (quedaron coa última lectura).
    pub unstable: u32,
    /// Sectores que o lector non deu lido (quedaron en silencio).
    pub lost: u32,
}

fn wait_if_paused() -> Result<()> {
    while ffmpeg::is_paused() {
        if ffmpeg::cancelled_here() {
            return Err(EngineError::Cancelled);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if ffmpeg::cancelled_here() {
        return Err(EngineError::Cancelled);
    }
    Ok(())
}

/// Le un anaco de sectores. Se `secure`, volve lelo ata que dúas lecturas seguidas coinciden.
fn read_chunk(rd: &mut Reader, loc: &Loc, sector: u64, count: u32, secure: bool, stats: &mut ReadStats) -> Vec<u8> {
    let want = count as usize * SECTOR;
    let mut a = vec![0u8; want];
    let mut ok = false;
    for attempt in 0..4 {
        if rd.read(loc, sector, count, &mut a).is_ok() {
            ok = true;
            break;
        }
        if attempt < 3 {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }
    if !ok {
        // Un sector malo non debe botar a perder o anaco: lense un a un e o que non sae queda en silencio.
        let mut out = vec![0u8; want];
        for i in 0..count as usize {
            let slice = &mut out[i * SECTOR..(i + 1) * SECTOR];
            let mut got = false;
            for _ in 0..3 {
                if rd.read(loc, sector + i as u64, 1, slice).is_ok() {
                    got = true;
                    break;
                }
            }
            if !got {
                slice.fill(0);
                stats.lost += 1;
            }
        }
        return out;
    }
    if !secure || matches!(loc, Loc::File { .. }) {
        return a;
    }
    let mut b = vec![0u8; want];
    let mut tries = 0;
    loop {
        if rd.read(loc, sector, count, &mut b).is_ok() && a == b {
            if tries > 0 {
                stats.rereads += 1;
            }
            return a;
        }
        tries += 1;
        if tries > RETRIES {
            stats.rereads += 1;
            stats.unstable += 1;
            return b;
        }
        std::mem::swap(&mut a, &mut b);
    }
}

/// Manda o son dunha pista a `sink`, anaco a anaco, avisando do avance.
fn pump(rd: &mut Reader, t: &RipTrack, secure: bool, sink: &mut dyn Write, stats: &mut ReadStats, mut progress: impl FnMut(u64)) -> Result<()> {
    let mut done = 0u64;
    while done < t.sectors {
        wait_if_paused()?;
        let n = ((t.sectors - done).min(CHUNK as u64)) as u32;
        let data = read_chunk(rd, &t.loc, done, n, secure, stats);
        sink.write_all(&data).map_err(EngineError::Io)?;
        done += n as u64;
        progress(n as u64);
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct TrackMeta {
    pub number: u32,
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct RipOptions {
    /// flac, mp3, m4a, opus, ogg ou wav.
    pub format: String,
    /// Bitrate dos formatos con perdas (0: o habitual de cada un).
    pub kbps: u32,
    /// Pistas que se copian (números do disco).
    pub tracks: Vec<u32>,
    pub meta: Vec<TrackMeta>,
    pub album: String,
    pub artist: String,
    pub year: Option<u32>,
    pub genre: String,
    /// Ler cada anaco ata que dúas lecturas coinciden.
    pub secure: bool,
    /// O disco enteiro nun só ficheiro cunha folla CUE.
    pub single: bool,
    /// Imaxe de portada (JPG ou PNG).
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct RipReport {
    pub outputs: Vec<PathBuf>,
    pub folder: PathBuf,
    pub bytes_written: u64,
    pub stats: ReadStats,
}

/// Quita o que Windows non deixa nun nome de ficheiro.
pub(crate) fn safe_name(s: &str) -> String {
    let t: String = s.chars().map(|c| if r#"<>:"/\|?*"#.contains(c) || c.is_control() { ' ' } else { c }).collect();
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    t.trim_matches(|c| c == '.' || c == ' ').chars().take(120).collect()
}

/// `nome.ext`, ou `nome (2).ext`, `nome (3).ext`… se xa existe.
pub(crate) fn free_path(dir: &Path, stem: &str, ext: &str) -> PathBuf {
    let make = |n: u32| {
        let name = if n == 1 { stem.to_string() } else { format!("{stem} ({n})") };
        if ext.is_empty() { dir.join(name) } else { dir.join(format!("{name}.{ext}")) }
    };
    (1..).map(make).find(|p| !p.exists()).expect("sempre hai un nome libre")
}

fn codec_args(format: &str, kbps: u32) -> Result<(&'static str, Vec<OsString>)> {
    let k = |d: u32| if kbps == 0 { d } else { kbps };
    let v: Vec<&str> = match format {
        "flac" => vec!["-c:a", "flac", "-compression_level", "8"],
        "wav" => vec!["-c:a", "pcm_s16le"],
        "mp3" => return Ok(("mp3", ["-c:a".into(), "libmp3lame".into(), "-b:a".into(), format!("{}k", k(320)).into()].to_vec())),
        "m4a" => return Ok(("m4a", ["-c:a".into(), "aac".into(), "-b:a".into(), format!("{}k", k(256)).into()].to_vec())),
        "opus" => return Ok(("opus", ["-c:a".into(), "libopus".into(), "-b:a".into(), format!("{}k", k(160)).into()].to_vec())),
        "ogg" => return Ok(("ogg", ["-c:a".into(), "libvorbis".into(), "-b:a".into(), format!("{}k", k(192)).into()].to_vec())),
        other => return Err(EngineError::UnsupportedConversion { from: "cd".into(), to: other.into() }),
    };
    let ext = if format == "flac" { "flac" } else { "wav" };
    Ok((ext, v.into_iter().map(OsString::from).collect()))
}

/// Codifica o son que `feed` vai dando, nun ficheiro de saída, con etiquetas e portada.
fn encode(out: &Path, format: &str, kbps: u32, tags: Option<(&Tags, Option<&Path>)>, feed: impl FnOnce(&mut std::process::ChildStdin) -> Result<()>) -> Result<()> {
    let bin = ffmpeg::ffmpeg_path()?;
    let (ext, codec) = codec_args(format, kbps)?;
    let dir = out.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or_else(|| Path::new("."));
    let part = dir.join(format!(".trasno-{}.part.{ext}", uuid::Uuid::new_v4()));
    let mut args: Vec<OsString> = ["-f", "s16le", "-ar", "44100", "-ac", "2", "-i", "pipe:0", "-vn"].iter().map(OsString::from).collect();
    args.extend(codec);
    args.push(part.clone().into());
    let result = (|| -> Result<()> {
        let o = ffmpeg::run_fed(&bin, &args, None, feed)?;
        ffmpeg::check_success(&o)?;
        crate::integrity::assert_non_empty_file(&part)?;
        match tags {
            Some((t, cover)) if format != "wav" => {
                let cover = cover.map(|p| CoverAction::Replace(p.to_string_lossy().into_owned())).unwrap_or(CoverAction::Keep);
                music_tags::write_tags(&part, out, false, t, &cover)?;
                let _ = std::fs::remove_file(&part);
            }
            _ => std::fs::rename(&part, out).map_err(EngineError::Io)?,
        }
        Ok(())
    })();
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

fn title_of(opts: &RipOptions, number: u32, disc: &AudioDisc) -> (String, String) {
    let m = opts.meta.iter().find(|m| m.number == number);
    let d = disc.tracks.iter().find(|t| t.number == number);
    let title = m.map(|m| m.title.trim().to_string()).filter(|s| !s.is_empty()).or_else(|| d.map(|d| d.title.clone()).filter(|s| !s.is_empty())).unwrap_or_default();
    let artist = m.map(|m| m.artist.trim().to_string()).filter(|s| !s.is_empty()).or_else(|| d.map(|d| d.artist.clone()).filter(|s| !s.is_empty())).unwrap_or_default();
    (title, artist)
}

/// Copia as pistas elixidas dun CD de audio a `dir` (nun cartafol novo co nome do disco).
pub fn rip(source: &str, dir: &Path, opts: &RipOptions) -> Result<RipReport> {
    let (disc, all) = layout(source)?;
    let chosen: Vec<&RipTrack> = all.iter().filter(|t| opts.tracks.contains(&t.number)).collect();
    if chosen.is_empty() {
        return Err(EngineError::Disc { code: "no-tracks", detail: String::new() });
    }
    codec_args(&opts.format, opts.kbps)?; // falla cedo se o formato non vale
    let album = if opts.album.trim().is_empty() { disc.album.clone() } else { opts.album.trim().to_string() };
    let artist = if opts.artist.trim().is_empty() { disc.artist.clone() } else { opts.artist.trim().to_string() };
    let base = match (artist.is_empty(), album.is_empty()) {
        (false, false) => format!("{artist} - {album}"),
        (true, false) => album.clone(),
        (false, true) => artist.clone(),
        _ => "CD".to_string(),
    };
    std::fs::create_dir_all(dir)?;
    let folder = free_path(dir, &safe_name(&base), "");
    std::fs::create_dir_all(&folder)?;

    let total: u64 = chosen.iter().map(|t| t.sectors).sum::<u64>().max(1);
    let mut finished = 0u64;
    let mut rd = Reader::new(source)?;
    let mut stats = ReadStats::default();
    let mut outputs: Vec<PathBuf> = Vec::new();
    let cover = opts.cover.as_deref().map(Path::new).filter(|p| p.is_file());
    let n_tracks = disc.tracks.len() as u32;
    let result = (|| -> Result<()> {
        if opts.single {
            let stem = safe_name(&base);
            let (ext, _) = codec_args(&opts.format, opts.kbps)?;
            let out = free_path(&folder, &stem, ext);
            let tags = Tags { album: album.clone(), artist: artist.clone(), album_artist: artist.clone(), genre: opts.genre.clone(), year: opts.year, ..Default::default() };
            let mut cue_tracks = Vec::new();
            let mut at = 0u64;
            for t in &chosen {
                let (title, tartist) = title_of(opts, t.number, &disc);
                cue_tracks.push(OutTrack { number: t.number, title, performer: if tartist.is_empty() { artist.clone() } else { tartist }, start: at });
                at += t.sectors;
            }
            encode(&out, &opts.format, opts.kbps, Some((&tags, cover)), |stdin| {
                for t in &chosen {
                    pump(&mut rd, t, opts.secure, stdin, &mut stats, |n| {
                        finished += n;
                        ffmpeg::report_progress(finished as f64 / total as f64);
                    })?;
                }
                Ok(())
            })?;
            outputs.push(out.clone());
            let name = out.file_name().and_then(|n| n.to_str()).unwrap_or("disco").to_string();
            let sheet = cue::write(&name, &album, &artist, &cue_tracks);
            let cue_path = out.with_extension("cue");
            std::fs::write(&cue_path, sheet).map_err(EngineError::Io)?;
            outputs.push(cue_path);
            return Ok(());
        }
        for t in &chosen {
            let (title, tartist) = title_of(opts, t.number, &disc);
            let stem = if title.is_empty() { format!("Pista {:02}", t.number) } else { format!("{:02} - {}", t.number, safe_name(&title)) };
            let (ext, _) = codec_args(&opts.format, opts.kbps)?;
            let out = free_path(&folder, &stem, ext);
            let tags = Tags {
                title: title.clone(),
                artist: if tartist.is_empty() { artist.clone() } else { tartist },
                album: album.clone(),
                album_artist: artist.clone(),
                genre: opts.genre.clone(),
                year: opts.year,
                track: Some(t.number),
                track_total: Some(n_tracks),
                ..Default::default()
            };
            encode(&out, &opts.format, opts.kbps, Some((&tags, cover)), |stdin| {
                pump(&mut rd, t, opts.secure, stdin, &mut stats, |n| {
                    finished += n;
                    ffmpeg::report_progress(finished as f64 / total as f64);
                })
            })?;
            outputs.push(out);
        }
        Ok(())
    })();
    if let Err(e) = result {
        // Cancelado ou roto: nada a medias.
        for o in &outputs {
            let _ = std::fs::remove_file(o);
        }
        let _ = std::fs::remove_dir(&folder);
        return Err(e);
    }
    let bytes_written = outputs.iter().filter_map(|o| std::fs::metadata(o).ok()).map(|m| m.len()).sum();
    Ok(RipReport { outputs, folder, bytes_written, stats })
}
