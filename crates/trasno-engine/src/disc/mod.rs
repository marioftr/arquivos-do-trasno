//! Discos ópticos: CD de audio, DVD-Video e discos de datos, dunha unidade ou dunha imaxe.
//!
//! - `toc`: índice do CD, CD-Text e identificador de MusicBrainz.
//! - `cue`: follas CUE (imaxes BIN/CUE).
//! - `drive`: unidades e lectura en bruto (só Windows).
//! - `audio`: CD de audio a FLAC, MP3, M4A, Opus, OGG e WAV.
//! - `dvd`: DVD-Video a MKV ou MP4 co demuxer `dvdvideo` de FFmpeg.
//! - `vob`: o interior dun DVD (IFO, cifrado, lectura directa das celas).
//! - `iso`: copia dun disco de datos a ISO.
//! - `files`: copia dos ficheiros dun disco de datos a un cartafol.
//! - `brainz`: nomes das pistas en MusicBrainz (só se se pide).

pub mod audio;
pub mod brainz;
pub mod cue;
pub mod drive;
pub mod dvd;
pub mod files;
pub mod iso;
pub mod toc;
pub mod vob;

use crate::error::{EngineError, Result};
use serde::Serialize;
use std::io::Read;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Audio,
    Dvd,
    Data,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiscInfo {
    pub source: String,
    pub kind: Kind,
    /// Nome do disco ou da imaxe.
    pub label: String,
    pub audio: Option<audio::AudioDisc>,
    pub dvd: Option<dvd::DvdInfo>,
    /// Unha unidade real (non unha imaxe): pódese copiar tal cal a un ISO.
    pub can_copy_iso: bool,
    /// Tamaño do disco en bytes, se se sabe.
    pub bytes: Option<u64>,
    /// Para ler este DVD falta o FFmpeg completo.
    pub needs_ffmpeg: bool,
    /// Se o DVD non se puido ler, o porqué (erro en forma de mensaxe da interface).
    pub problem: Option<String>,
    /// O DVD ten protección (CSS) e non hai biblioteca para lelo.
    pub css: bool,
}

/// Un ficheiro que leva un disco de datos.
#[derive(Debug, Clone, Serialize)]
pub struct DiscFile {
    /// Camiño completo (na unidade).
    pub path: String,
    /// Camiño dentro do disco, con `/`.
    pub name: String,
    pub size: u64,
}

/// Todos os ficheiros dun disco montado (unha unidade ou un cartafol), en orde e con cartafoles dentro de cartafoles (ata 5000 e 12 niveis).
/// Co `video_ts`, non conta o que é do DVD-Video (`VIDEO_TS` e `AUDIO_TS`): eses vanse polos títulos.
pub fn list_files(root: &str, skip_video: bool) -> Vec<DiscFile> {
    const MAX: usize = 5000;
    fn walk(base: &Path, dir: &Path, depth: u32, skip_video: bool, out: &mut Vec<DiscFile>) {
        let Ok(rd) = std::fs::read_dir(dir) else { return };
        let mut entries: Vec<_> = rd.flatten().collect();
        // Como o Explorador: primeiro os cartafoles e despois os ficheiros, cada grupo en orde natural («IMG_2» antes ca «IMG_10»).
        entries.sort_by(|a, b| {
            let dir = |e: &std::fs::DirEntry| e.file_type().map(|t| t.is_dir()).unwrap_or(false);
            dir(b).cmp(&dir(a)).then_with(|| crate::comic::natural(&a.file_name().to_string_lossy(), &b.file_name().to_string_lossy()))
        });
        for e in entries {
            if out.len() >= MAX {
                return;
            }
            let name = e.file_name().to_string_lossy().into_owned();
            let Ok(t) = e.file_type() else { continue };
            let p = e.path();
            if t.is_dir() {
                let sys = name.eq_ignore_ascii_case("System Volume Information") || name.starts_with('$');
                let video = depth == 0 && skip_video && (name.eq_ignore_ascii_case("VIDEO_TS") || name.eq_ignore_ascii_case("AUDIO_TS"));
                if depth < 12 && !sys && !video {
                    walk(base, &p, depth + 1, skip_video, out);
                }
            } else if t.is_file() {
                let rel = p.strip_prefix(base).unwrap_or(&p).to_string_lossy().replace('\\', "/");
                out.push(DiscFile { path: p.to_string_lossy().into_owned(), name: rel, size: e.metadata().map(|m| m.len()).unwrap_or(0) });
            }
        }
    }
    let base = dvd::normalize(root);
    let base = Path::new(&base);
    let mut out = Vec::new();
    walk(base, base, 0, skip_video, &mut out);
    out
}

fn unknown(source: &str) -> EngineError {
    EngineError::Disc { code: "unknown-source", detail: source.into() }
}

/// Mira se un ISO ten `VIDEO_TS` (nos primeiros megas están os directorios).
fn iso_has_video_ts(path: &Path) -> bool {
    let Ok(f) = std::fs::File::open(path) else { return false };
    let mut buf = Vec::new();
    if f.take(24 * 1024 * 1024).read_to_end(&mut buf).is_err() {
        return false;
    }
    buf.windows(8).any(|w| w.eq_ignore_ascii_case(b"VIDEO_TS"))
}

fn label_of_path(p: &Path) -> String {
    p.file_stem().and_then(|s| s.to_str()).unwrap_or("Disco").to_string()
}

fn dvd_info(source: &str, label: String, can_copy_iso: bool, bytes: Option<u64>) -> DiscInfo {
    let mut info = DiscInfo { source: source.into(), kind: Kind::Dvd, label, audio: None, dvd: None, can_copy_iso, bytes, needs_ffmpeg: false, problem: None, css: false };
    match dvd::open(source) {
        Ok(d) => {
            // «Protegido» só se os sectores do vídeo van cifrados de verdade (non se adiviña polos erros de lectura).
            info.css = d.scrambled && d.css_library.is_none();
            if d.scrambled && d.css_library.is_some() && !d.readable {
                info.problem = Some(EngineError::Disc { code: "css-lib", detail: String::new() }.wire());
            } else if !d.readable && !d.scrambled && d.css_library.is_none() && drive::drive_letter(source).is_some() {
                // Unha unidade que non deixa ler o vídeo: pode ser un disco sucio ou unha protección que Windows non deixa mirar.
                info.problem = Some(EngineError::Disc { code: "unreadable-video", detail: String::new() }.wire());
            }
            info.dvd = Some(d);
        }
        Err(EngineError::ExtensionMissing(_)) => info.needs_ffmpeg = true,
        Err(e) => info.problem = Some(e.wire()),
    }
    info
}

/// Mira un disco: unha unidade («D:»), unha imaxe (`.iso`, `.cue`) ou un cartafol cun `VIDEO_TS`.
pub fn open(source: &str) -> Result<DiscInfo> {
    if let Some(letter) = drive::drive_letter(source) {
        let d = drive::describe(&letter)?;
        let label = d.label.clone().unwrap_or_else(|| letter.clone());
        #[cfg(windows)]
        let bytes = drive::Device::open(&letter).ok().and_then(|dev| dev.length().ok());
        #[cfg(not(windows))]
        let bytes = None;
        return match d.media {
            drive::Media::Empty => Err(EngineError::Disc { code: "no-media", detail: String::new() }),
            drive::Media::Audio => Ok(DiscInfo {
                source: letter,
                kind: Kind::Audio,
                label,
                audio: Some(audio::open(&d.letter)?),
                dvd: None,
                can_copy_iso: false,
                bytes,
                needs_ffmpeg: false,
                problem: None,
                css: false,
            }),
            drive::Media::Dvd => Ok(dvd_info(&letter, label, true, bytes)),
            drive::Media::Data => Ok(DiscInfo { source: letter, kind: Kind::Data, label, audio: None, dvd: None, can_copy_iso: true, bytes, needs_ffmpeg: false, problem: None, css: false }),
        };
    }
    let p = Path::new(source);
    let ext = p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).unwrap_or_default();
    if p.is_dir() {
        return if dvd::has_video_ts(source) { Ok(dvd_info(source, label_of_path(Path::new(&dvd::normalize(source))), false, None)) } else { Err(unknown(source)) };
    }
    if !p.is_file() {
        return Err(unknown(source));
    }
    let bytes = std::fs::metadata(p).ok().map(|m| m.len());
    match ext.as_str() {
        "cue" | "bin" => {
            let cue = if ext == "bin" { p.with_extension("cue") } else { p.to_path_buf() };
            if !cue.is_file() {
                return Err(unknown(source));
            }
            let cue_s = cue.to_string_lossy().into_owned();
            let a = audio::open(&cue_s)?;
            Ok(DiscInfo { source: cue_s, kind: Kind::Audio, label: label_of_path(&cue), audio: Some(a), dvd: None, can_copy_iso: false, bytes, needs_ffmpeg: false, problem: None, css: false })
        }
        "iso" | "img" | "udf" => {
            if iso_has_video_ts(p) {
                Ok(dvd_info(source, label_of_path(p), false, bytes))
            } else {
                Ok(DiscInfo { source: source.into(), kind: Kind::Data, label: label_of_path(p), audio: None, dvd: None, can_copy_iso: false, bytes, needs_ffmpeg: false, problem: None, css: false })
            }
        }
        _ => Err(unknown(source)),
    }
}

/// Se un camiño que se lle dá á app (soltado ou elixido) é un disco: unha unidade óptica, un `.iso`, un `.cue` ou un cartafol `VIDEO_TS`.
pub fn is_disc_path(path: &str) -> bool {
    if let Some(l) = drive::drive_letter(path) {
        return drive::list().iter().any(|d| d.letter == l);
    }
    let p = Path::new(path);
    if p.is_dir() {
        return dvd::has_video_ts(path);
    }
    matches!(p.extension().and_then(|e| e.to_str()).map(|e| e.to_ascii_lowercase()).as_deref(), Some("iso" | "cue"))
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    /// Hai un FFmpeg que le DVD.
    pub dvd: bool,
    /// Onde está `libdvdcss-2.dll`, se se atopou.
    pub css_library: Option<String>,
    pub css_folder: String,
}

pub fn status() -> Status {
    Status { dvd: dvd::dvd_available(), css_library: dvd::css_library().map(|p| p.to_string_lossy().into_owned()), css_folder: dvd::css_folder().to_string_lossy().into_owned() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn as_fotos_van_en_orde_natural_e_cada_cartafol_xunto() {
        let d = tempfile::tempdir().unwrap();
        for f in ["DCIM/100/IMG_10.jpg", "DCIM/100/IMG_2.jpg", "DCIM/100/IMG_1.jpg", "DCIM/101/IMG_1.jpg", "DCIM/IMG_3.jpg", "a.jpg"] {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"x").unwrap();
        }
        let n: Vec<String> = list_files(d.path().to_str().unwrap(), false).into_iter().map(|f| f.name).collect();
        assert_eq!(n, vec!["DCIM/100/IMG_1.jpg", "DCIM/100/IMG_2.jpg", "DCIM/100/IMG_10.jpg", "DCIM/101/IMG_1.jpg", "DCIM/IMG_3.jpg", "a.jpg"]);
    }

    #[test]
    fn lista_os_ficheiros_do_disco_e_deixa_o_video_aparte() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        for f in ["notas.txt", "Fotos/2020/a.jpg", "Fotos/b.jpg", "VIDEO_TS/VTS_01_1.VOB", "System Volume Information/x.dat", "$RECYCLE.BIN/y"] {
            let p = r.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, b"12345").unwrap();
        }
        let names = |skip| list_files(r.to_str().unwrap(), skip).into_iter().map(|f| f.name).collect::<Vec<_>>();
        assert_eq!(names(false), vec!["Fotos/2020/a.jpg", "Fotos/b.jpg", "VIDEO_TS/VTS_01_1.VOB", "notas.txt"]);
        assert_eq!(names(true), vec!["Fotos/2020/a.jpg", "Fotos/b.jpg", "notas.txt"]);
        assert!(list_files(r.to_str().unwrap(), true).iter().all(|f| f.size == 5 && Path::new(&f.path).is_file()));
        assert!(list_files("Z:\\non-existe", false).is_empty());
    }

    #[test]
    fn detecta_video_ts_nun_iso() {
        let d = tempfile::tempdir().unwrap();
        let yes = d.path().join("a.iso");
        let mut bytes = vec![0u8; 40_000];
        bytes.extend_from_slice(b"\x08VIDEO_TS;1");
        std::fs::write(&yes, bytes).unwrap();
        let no = d.path().join("b.iso");
        std::fs::write(&no, vec![0u8; 40_000]).unwrap();
        assert!(iso_has_video_ts(&yes));
        assert!(!iso_has_video_ts(&no));
        assert_eq!(open(no.to_str().unwrap()).unwrap().kind, Kind::Data);
    }

    #[test]
    fn camiños_que_non_son_discos() {
        assert!(open("nada.txt").is_err());
        assert!(!is_disc_path("foto.png"));
    }
}
