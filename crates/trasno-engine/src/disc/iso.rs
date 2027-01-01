//! Copia dun disco de datos (CD, DVD) a un ficheiro ISO, sector a sector.

use super::audio::{free_path, safe_name};
use super::drive;
use crate::error::{EngineError, Result};
use crate::ffmpeg;
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize)]
pub struct IsoReport {
    pub output: PathBuf,
    pub bytes_written: u64,
    /// Sectores que o lector non deu lido (quedaron a cero).
    pub lost: u32,
}

/// Le un anaco de sectores (`buf`, múltiplo de 2048) con `read(desde_o_principio_do_anaco, saída)`. O que non se pode ler queda a cero e cóntase.
/// Nunca falla: un disco con zonas que a unidade non deixa ler (riscos, protección) cópiase igual, coas zonas a cero, e dáse o número de sectores perdidos.
/// `bad_run` leva a conta de sectores perdidos seguidos: dentro dunha zona mala non se insiste (senón un disco con miles de sectores malos tardaría horas).
fn read_chunk(read: &mut dyn FnMut(u64, &mut [u8]) -> bool, buf: &mut [u8], bad_run: &mut u32) -> Vec<usize> {
    const SECTOR: usize = 2048;
    let deep = *bad_run < 64;
    for attempt in 0..if deep { 3 } else { 1 } {
        if read(0, buf) {
            *bad_run = 0;
            return Vec::new();
        }
        if deep && attempt < 2 {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }
    let mut lost: Vec<usize> = Vec::new();
    let mut bad: Vec<usize> = Vec::new();
    for s in 0..buf.len() / SECTOR {
        let slice = &mut buf[s * SECTOR..(s + 1) * SECTOR];
        // Un sector malo ás veces sae á segunda ou á terceira: non se dá por perdido á primeira (fóra das zonas malas).
        let tries = if *bad_run < 64 { 4 } else { 1 };
        let mut got = false;
        for attempt in 0..tries {
            if read((s * SECTOR) as u64, slice) {
                got = true;
                break;
            }
            if attempt + 1 < tries {
                std::thread::sleep(std::time::Duration::from_millis(30));
            }
        }
        if got {
            *bad_run = 0;
        } else {
            slice.fill(0);
            bad.push(s);
            *bad_run += 1;
        }
    }
    // Segunda volta, con paciencia, aos sectores malos (un disco cansado ás veces o dá cando a unidade descansa). Se a zona está morta, non se insiste.
    let patient = bad.len() <= 64;
    for s in bad {
        let slice = &mut buf[s * SECTOR..(s + 1) * SECTOR];
        let mut got = false;
        for attempt in 0..if patient { 8 } else { 0 } {
            if read((s * SECTOR) as u64, slice) {
                got = true;
                break;
            }
            if attempt < 7 {
                std::thread::sleep(std::time::Duration::from_millis(40));
            }
        }
        if got {
            *bad_run = 0;
        } else {
            lost.push(s);
        }
    }
    lost
}

#[cfg(windows)]
pub fn copy(source: &str, dir: &Path, name: &str) -> Result<IsoReport> {
    use std::io::{Seek, SeekFrom, Write};
    const SECTOR: u64 = drive::DATA_SECTOR;
    const CHUNK: u64 = 128;
    let letter = drive::drive_letter(source).ok_or_else(|| EngineError::Disc { code: "data-image", detail: String::new() })?;
    let dev = drive::Device::open(&letter)?;
    let total = dev.length().map_err(|e| EngineError::Disc { code: "unreadable", detail: e.to_string() })?;
    if total < SECTOR {
        return Err(EngineError::Disc { code: "no-media", detail: String::new() });
    }
    std::fs::create_dir_all(dir)?;
    let out = free_path(dir, &safe_name(if name.trim().is_empty() { "disco" } else { name }), "iso");
    let part = dir.join(format!(".trasno-{}.part.iso", uuid::Uuid::new_v4()));
    let result = (|| -> Result<u32> {
        let mut file = std::fs::File::create(&part)?;
        let mut buf = vec![0u8; (CHUNK * SECTOR) as usize];
        let (mut at, mut bad_run) = (0u64, 0u32);
        let mut lost_at: Vec<u64> = Vec::new();
        while at < total {
            // Pausa e cancelar: o traballo non é de FFmpeg, así que se atenden aquí.
            while ffmpeg::is_paused() && !ffmpeg::cancelled_here() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if ffmpeg::cancelled_here() {
                return Err(EngineError::Cancelled);
            }
            let n = (total - at).min(CHUNK * SECTOR) as usize;
            for s in read_chunk(&mut |off, out| matches!(dev.read_at(at + off, out), Ok(g) if g == out.len()), &mut buf[..n], &mut bad_run) {
                lost_at.push(at + s as u64 * SECTOR);
            }
            file.write_all(&buf[..n])?;
            at += n as u64;
            ffmpeg::report_progress(at as f64 / total as f64);
        }
        // Rescate: o que non se leu á primeira reléese con máis calma e a unidade lenta, e cada sector que sae vai ao seu sitio.
        if !lost_at.is_empty() {
            drive::set_read_speed(&letter, drive::SLOW_KBPS);
            let mut sector = vec![0u8; SECTOR as usize];
            for round in 0..2u64 {
                std::thread::sleep(std::time::Duration::from_millis(300 * (round + 1)));
                let mut left = Vec::new();
                for (i, off) in lost_at.iter().enumerate() {
                    if ffmpeg::cancelled_here() {
                        drive::set_read_speed(&letter, drive::MAX_KBPS);
                        return Err(EngineError::Cancelled);
                    }
                    // Unha zona morta (moitos sectores) non se insiste: tardaría horas.
                    let got = i < 2048 && (0..6).any(|t| {
                        if t > 0 {
                            std::thread::sleep(std::time::Duration::from_millis(60));
                        }
                        matches!(dev.read_at(*off, &mut sector), Ok(g) if g as u64 == SECTOR)
                    });
                    if got {
                        file.seek(SeekFrom::Start(*off))?;
                        file.write_all(&sector)?;
                    } else {
                        left.push(*off);
                    }
                }
                lost_at = left;
                if lost_at.is_empty() {
                    break;
                }
            }
            drive::set_read_speed(&letter, drive::MAX_KBPS);
            file.seek(SeekFrom::End(0))?;
        }
        file.flush()?;
        Ok(lost_at.len() as u32)
    })();
    match result {
        Ok(lost) => {
            std::fs::rename(&part, &out).map_err(EngineError::Io)?;
            let bytes_written = std::fs::metadata(&out).map(|m| m.len()).unwrap_or(0);
            Ok(IsoReport { output: out, bytes_written, lost })
        }
        Err(e) => {
            let _ = std::fs::remove_file(&part);
            Err(e)
        }
    }
}

#[cfg(not(windows))]
pub fn copy(_source: &str, _dir: &Path, _name: &str) -> Result<IsoReport> {
    Err(EngineError::Disc { code: "windows-only", detail: String::new() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unha_zona_que_non_se_le_non_aborta_a_copia() {
        // 8 sectores de 2048: os sectores 2 a 5 dan erro sempre; os demais len ben.
        let mut buf = vec![7u8; 8 * 2048];
        let mut run = 0;
        let mut calls = 0;
        let lost = read_chunk(
            &mut |off, out| {
                calls += 1;
                let first = (off / 2048) as usize;
                let sectors = out.len() / 2048;
                if (first..first + sectors).any(|s| (2..6).contains(&s)) {
                    return false;
                }
                out.fill(1);
                true
            },
            &mut buf,
            &mut run,
        );
        assert_eq!(lost.len(), 4);
        assert!(buf[..2 * 2048].iter().all(|b| *b == 1), "os sectores bos quedan lidos");
        assert!(buf[2 * 2048..6 * 2048].iter().all(|b| *b == 0), "os malos quedan a cero");
        assert!(buf[6 * 2048..].iter().all(|b| *b == 1));
        assert_eq!(run, 0, "ao ler ben outra vez remata a zona mala");
        assert!(calls > 0);
    }

    #[test]
    fn dentro_dunha_zona_mala_non_insiste() {
        // Un anaco enteiro perdido con `bad_run` alto: unha lectura do anaco e unha por sector, sen repetir.
        let mut buf = vec![7u8; 128 * 2048];
        let mut run = 1000;
        let mut calls = 0u32;
        let lost = read_chunk(
            &mut |_, _| {
                calls += 1;
                false
            },
            &mut buf,
            &mut run,
        );
        assert_eq!(lost.len(), 128);
        assert_eq!(calls, 1 + 128);
        assert_eq!(run, 1128);
        assert!(buf.iter().all(|b| *b == 0));
    }
}
