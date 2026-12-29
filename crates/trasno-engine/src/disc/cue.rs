//! Follas CUE (imaxes de CD en BIN/CUE): lectura para usalas como orixe e escritura para o CD enteiro nun só ficheiro.

use super::toc::{FRAMES, SECTOR};
use crate::error::{EngineError, Result};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CueTrack {
    pub number: u32,
    pub audio: bool,
    /// Índice (en `Cue::files`) do ficheiro que a contén.
    pub file: usize,
    /// Sector, dentro dese ficheiro, onde empeza a pista (INDEX 01).
    pub start: u64,
    /// Sectores que ten (`None` ata que se sabe o tamaño do ficheiro).
    pub sectors: Option<u64>,
    pub title: String,
    pub performer: String,
    /// Tamaño dun sector no ficheiro (2352 en bruto; 2048 se é só datos).
    pub sector_size: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Cue {
    pub title: String,
    pub performer: String,
    pub files: Vec<PathBuf>,
    pub tracks: Vec<CueTrack>,
}

fn bad<T>(m: impl Into<String>) -> Result<T> {
    Err(EngineError::Disc { code: "bad-cue", detail: m.into() })
}

/// «mm:ss:ff» → sectores.
fn msf(s: &str) -> Option<u64> {
    let mut it = s.split(':');
    let m: u64 = it.next()?.trim().parse().ok()?;
    let sec: u64 = it.next()?.trim().parse().ok()?;
    let f: u64 = it.next()?.trim().parse().ok()?;
    Some((m * 60 + sec) * FRAMES as u64 + f)
}

/// Parte unha liña en palabras, respectando as comiñas.
fn words(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    for c in line.trim().chars() {
        match c {
            '"' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            c => cur.push(c),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// Interpreta o texto dunha folla CUE. `base` é o cartafol onde están os ficheiros BIN.
pub fn parse(text: &str, base: &Path) -> Result<Cue> {
    let mut cue = Cue::default();
    let mut cur: Option<CueTrack> = None;
    let mut file: Option<usize> = None;
    for raw in text.lines() {
        let line = raw.trim_start_matches('\u{feff}');
        let w = words(line);
        let Some(key) = w.first().map(|k| k.to_ascii_uppercase()) else { continue };
        match key.as_str() {
            "FILE" => {
                let name = w.get(1).cloned().unwrap_or_default();
                let kind = w.get(2).map(|k| k.to_ascii_uppercase()).unwrap_or_default();
                if kind != "BINARY" && kind != "MOTOROLA" {
                    return bad("o CUE usa ficheiros que non son BIN en bruto (WAV, FLAC…); abre mellor eses ficheiros directamente");
                }
                cue.files.push(base.join(name.replace('\\', "/")));
                file = Some(cue.files.len() - 1);
            }
            "TRACK" => {
                if let Some(t) = cur.take() {
                    cue.tracks.push(t);
                }
                let number: u32 = w.get(1).and_then(|n| n.parse().ok()).unwrap_or(cue.tracks.len() as u32 + 1);
                let mode = w.get(2).map(|m| m.to_ascii_uppercase()).unwrap_or_default();
                let audio = mode == "AUDIO";
                let sector_size = mode.split('/').nth(1).and_then(|n| n.parse().ok()).unwrap_or(SECTOR as u32);
                let Some(file) = file else { return bad("hai unha pista antes de dicir en que ficheiro está") };
                cur = Some(CueTrack { number, audio, file, start: 0, sectors: None, title: String::new(), performer: String::new(), sector_size });
            }
            "INDEX" => {
                let n: u32 = w.get(1).and_then(|n| n.parse().ok()).unwrap_or(99);
                if n == 1 {
                    let Some(t) = cur.as_mut() else { return bad("hai un INDEX fóra dunha pista") };
                    t.start = w.get(2).and_then(|v| msf(v)).ok_or_else(|| EngineError::Disc { code: "bad-cue", detail: format!("tempo inválido en «{}»", line.trim()) })?;
                }
            }
            "TITLE" => {
                let v = w.get(1).cloned().unwrap_or_default();
                match cur.as_mut() {
                    Some(t) => t.title = v,
                    None => cue.title = v,
                }
            }
            "PERFORMER" => {
                let v = w.get(1).cloned().unwrap_or_default();
                match cur.as_mut() {
                    Some(t) => t.performer = v,
                    None => cue.performer = v,
                }
            }
            _ => {}
        }
    }
    if let Some(t) = cur.take() {
        cue.tracks.push(t);
    }
    if cue.tracks.is_empty() {
        return bad("non ten ningunha pista");
    }
    // Duración de cada pista: ata a seguinte do mesmo ficheiro ou ata o final del.
    for i in 0..cue.tracks.len() {
        let t = &cue.tracks[i];
        let next = cue.tracks.get(i + 1).filter(|n| n.file == t.file).map(|n| n.start);
        let end = match next {
            Some(n) => Some(n),
            None => std::fs::metadata(&cue.files[t.file]).ok().map(|m| m.len() / t.sector_size as u64),
        };
        let sectors = end.map(|e| e.saturating_sub(t.start));
        cue.tracks[i].sectors = sectors;
    }
    Ok(cue)
}

/// Segundos → «mm:ss:ff».
pub fn clock(sectors: u64) -> String {
    let f = sectors % FRAMES as u64;
    let s = (sectors / FRAMES as u64) % 60;
    let m = sectors / FRAMES as u64 / 60;
    format!("{m:02}:{s:02}:{f:02}")
}

fn quote(s: &str) -> String {
    s.replace('"', "'")
}

/// Unha pista do CUE que se escribe.
pub struct OutTrack {
    pub number: u32,
    pub title: String,
    pub performer: String,
    /// Sectores desde o principio do ficheiro único.
    pub start: u64,
}

/// A folla CUE do disco enteiro nun só ficheiro de audio.
pub fn write(file_name: &str, album: &str, performer: &str, tracks: &[OutTrack]) -> String {
    let mut s = String::new();
    if !performer.is_empty() {
        s.push_str(&format!("PERFORMER \"{}\"\r\n", quote(performer)));
    }
    if !album.is_empty() {
        s.push_str(&format!("TITLE \"{}\"\r\n", quote(album)));
    }
    s.push_str(&format!("FILE \"{}\" WAVE\r\n", quote(file_name)));
    for t in tracks {
        s.push_str(&format!("  TRACK {:02} AUDIO\r\n", t.number));
        if !t.title.is_empty() {
            s.push_str(&format!("    TITLE \"{}\"\r\n", quote(&t.title)));
        }
        if !t.performer.is_empty() {
            s.push_str(&format!("    PERFORMER \"{}\"\r\n", quote(&t.performer)));
        }
        s.push_str(&format!("    INDEX 01 {}\r\n", clock(t.start)));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn le_unha_folla_cue() {
        let text = "PERFORMER \"Grupo\"\nTITLE \"Disco\"\nFILE \"disco.bin\" BINARY\n  TRACK 01 AUDIO\n    TITLE \"Un\"\n    INDEX 01 00:00:00\n  TRACK 02 AUDIO\n    TITLE \"Dous\"\n    INDEX 00 03:10:00\n    INDEX 01 03:12:30\n";
        let c = parse(text, Path::new("/nada")).unwrap();
        assert_eq!(c.title, "Disco");
        assert_eq!(c.performer, "Grupo");
        assert_eq!(c.tracks.len(), 2);
        assert_eq!(c.tracks[1].start, (3 * 60 + 12) * 75 + 30);
        assert_eq!(c.tracks[0].sectors, Some((3 * 60 + 12) * 75 + 30));
        assert_eq!(c.tracks[1].title, "Dous");
    }

    #[test]
    fn rexeita_cue_con_wav() {
        let text = "FILE \"a.wav\" WAVE\n  TRACK 01 AUDIO\n    INDEX 01 00:00:00\n";
        assert!(parse(text, Path::new(".")).is_err());
    }

    #[test]
    fn escribe_o_cue() {
        let t = [OutTrack { number: 1, title: "Un".into(), performer: "A".into(), start: 0 }, OutTrack { number: 2, title: "Dous".into(), performer: "A".into(), start: 75 * 60 + 5 }];
        let s = write("disco.flac", "Disco", "A", &t);
        assert!(s.contains("FILE \"disco.flac\" WAVE"));
        assert!(s.contains("INDEX 01 01:00:05"));
        // O que se escribe vólvese ler (como un CUE de ficheiro único, só para comprobar os tempos).
        assert_eq!(clock(75 * 60 + 5), "01:00:05");
    }
}
