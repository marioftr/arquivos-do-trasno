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

#[cfg(windows)]
pub fn copy(source: &str, dir: &Path, name: &str) -> Result<IsoReport> {
    use std::io::Write;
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
        let (mut at, mut lost) = (0u64, 0u32);
        while at < total {
            // Pausa e cancelar: o traballo non é de FFmpeg, así que se atenden aquí.
            while ffmpeg::is_paused() && !ffmpeg::cancelled_here() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            if ffmpeg::cancelled_here() {
                return Err(EngineError::Cancelled);
            }
            let n = (total - at).min(CHUNK * SECTOR) as usize;
            let mut ok = false;
            for attempt in 0..3 {
                if matches!(dev.read_at(at, &mut buf[..n]), Ok(g) if g == n) {
                    ok = true;
                    break;
                }
                if attempt < 2 {
                    std::thread::sleep(std::time::Duration::from_millis(40));
                }
            }
            if !ok {
                for s in 0..(n as u64 / SECTOR) {
                    let slice = &mut buf[(s * SECTOR) as usize..((s + 1) * SECTOR) as usize];
                    // Un sector malo ás veces sae á segunda ou á terceira: non se dá por perdido á primeira.
                    let mut got = false;
                    for attempt in 0..4 {
                        if matches!(dev.read_at(at + s * SECTOR, slice), Ok(g) if g as u64 == SECTOR) {
                            got = true;
                            break;
                        }
                        if attempt < 3 {
                            std::thread::sleep(std::time::Duration::from_millis(30));
                        }
                    }
                    if !got {
                        slice.fill(0);
                        lost += 1;
                    }
                }
                // Un disco con protección contra copia dá erros por zonas enteiras: non vale a pena seguir.
                if lost > 256 && u64::from(lost) * SECTOR * 20 > at + n as u64 {
                    return Err(EngineError::Disc { code: "protected-copy", detail: String::new() });
                }
            }
            file.write_all(&buf[..n])?;
            at += n as u64;
            ffmpeg::report_progress(at as f64 / total as f64);
        }
        file.flush()?;
        Ok(lost)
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
