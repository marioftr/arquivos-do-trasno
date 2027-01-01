//! Unidades de CD e DVD: listalas, ler o seu índice e os seus sectores. Só en Windows (con `DeviceIoControl`); noutros sistemas
//! só valen as imaxes.

use super::toc::{self, CdText, Toc, SECTOR};
use crate::error::{EngineError, Result};
use serde::Serialize;

/// O que ten unha unidade.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Media {
    /// Sen disco (ou sen ler aínda).
    Empty,
    /// CD de audio (pode levar tamén datos).
    Audio,
    /// DVD de vídeo (leva `VIDEO_TS`).
    Dvd,
    /// Calquera outro disco con datos.
    Data,
}

#[derive(Debug, Clone, Serialize)]
pub struct DriveInfo {
    /// «D:».
    pub letter: String,
    pub label: Option<String>,
    pub media: Media,
    /// Pistas de audio, se é un CD de audio.
    pub tracks: u32,
}

/// «D:» ou «D:\» → «D:».
pub fn drive_letter(spec: &str) -> Option<String> {
    let s = spec.trim().trim_end_matches(['\\', '/']);
    let b = s.as_bytes();
    (b.len() == 2 && b[0].is_ascii_alphabetic() && b[1] == b':').then(|| s.to_ascii_uppercase())
}

#[cfg(not(windows))]
fn no_support() -> EngineError {
    EngineError::Disc { code: "windows-only", detail: String::new() }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{CreateFileW, GetDriveTypeW, GetLogicalDrives, GetVolumeInformationW, ReadFile, SetFilePointerEx, FILE_BEGIN, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING};
    use windows_sys::Win32::System::IO::DeviceIoControl;

    const IOCTL_CDROM_READ_TOC: u32 = 0x0002_4000;
    const IOCTL_CDROM_RAW_READ: u32 = 0x0002_403E;
    const IOCTL_CDROM_READ_TOC_EX: u32 = 0x0002_4054;
    const IOCTL_CDROM_SET_SPEED: u32 = 0x0002_4060;
    const IOCTL_DISK_GET_LENGTH_INFO: u32 = 0x0007_405C;
    const DRIVE_CDROM: u32 = 5;
    /// Sector dun disco de datos.
    pub const DATA_SECTOR: u64 = 2048;

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub struct Device {
        handle: HANDLE,
    }
    // SAFETY: o identificador só se usa desde un fío á vez (cada traballo ten o seu).
    unsafe impl Send for Device {}

    impl Drop for Device {
        fn drop(&mut self) {
            // SAFETY: o identificador é noso e válido.
            unsafe { CloseHandle(self.handle) };
        }
    }

    impl Device {
        pub fn open(letter: &str) -> Result<Device> {
            let path = wide(&format!(r"\\.\{letter}"));
            // SAFETY: `path` remata en cero e vive durante a chamada.
            let handle = unsafe { CreateFileW(path.as_ptr(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE, null(), OPEN_EXISTING, 0, null_mut()) };
            if handle == INVALID_HANDLE_VALUE {
                let e = std::io::Error::last_os_error();
                return Err(match e.raw_os_error() {
                    Some(21) | Some(1112) | Some(1117) => EngineError::Disc { code: "no-media", detail: String::new() },
                    _ => EngineError::Disc { code: "unreadable", detail: format!("{letter}: {e}") },
                });
            }
            Ok(Device { handle })
        }

        fn ioctl(&self, code: u32, input: &[u8], output: &mut [u8]) -> std::io::Result<usize> {
            let mut returned = 0u32;
            // SAFETY: os búferes son válidos para as lonxitudes que se indican.
            let ok = unsafe {
                DeviceIoControl(
                    self.handle,
                    code,
                    if input.is_empty() { null() } else { input.as_ptr() as *const c_void },
                    input.len() as u32,
                    if output.is_empty() { null_mut() } else { output.as_mut_ptr() as *mut c_void },
                    output.len() as u32,
                    &mut returned,
                    null_mut(),
                )
            };
            if ok == 0 {
                Err(std::io::Error::last_os_error())
            } else {
                Ok(returned as usize)
            }
        }

        pub fn toc(&self) -> Result<Toc> {
            let mut buf = vec![0u8; 1024];
            let n = self.ioctl(IOCTL_CDROM_READ_TOC, &[], &mut buf).map_err(|e| match e.raw_os_error() {
                Some(21) | Some(1112) => EngineError::Disc { code: "no-media", detail: String::new() },
                _ => EngineError::Disc { code: "bad-toc", detail: e.to_string() },
            })?;
            toc::parse_toc(&buf[..n]).ok_or(EngineError::Disc { code: "bad-toc", detail: String::new() })
        }

        pub fn cd_text(&self) -> CdText {
            let mut buf = vec![0u8; 16 * 1024];
            // Formato 5 = CD-Text; sen MSF, sen pista de sesión.
            match self.ioctl(IOCTL_CDROM_READ_TOC_EX, &[0x05, 0, 0, 0], &mut buf) {
                Ok(n) => toc::parse_cdtext(&buf[..n]),
                Err(_) => CdText::default(),
            }
        }

        /// Le `count` sectores de audio dende `lba` (2352 bytes cada un).
        pub fn read_audio(&self, lba: u32, count: u32, out: &mut [u8]) -> std::io::Result<()> {
            let want = count as usize * SECTOR;
            let mut info = [0u8; 16];
            info[0..8].copy_from_slice(&((lba as i64) * DATA_SECTOR as i64).to_le_bytes());
            info[8..12].copy_from_slice(&count.to_le_bytes());
            info[12..16].copy_from_slice(&2u32.to_le_bytes()); // CDDA
            let n = self.ioctl(IOCTL_CDROM_RAW_READ, &info, &mut out[..want])?;
            if n < want {
                return Err(std::io::Error::new(std::io::ErrorKind::UnexpectedEof, "lectura curta"));
            }
            Ok(())
        }

        /// Pide á unidade que lea a `kbps` KB/s (0xFFFF: o máximo). Unha unidade lenta le mellor un disco cansado. É só un desexo: se non o acepta, non pasa nada.
        pub fn set_read_speed(&self, kbps: u16) -> bool {
            // CDROM_SET_SPEED: tipo de petición (0 = CdromSetSpeed), velocidade de lectura, de gravación e rotación (0 = a de sempre).
            let mut req = [0u8; 12];
            req[4..6].copy_from_slice(&kbps.to_le_bytes());
            req[6..8].copy_from_slice(&0xFFFFu16.to_le_bytes());
            self.ioctl(IOCTL_CDROM_SET_SPEED, &req, &mut []).is_ok()
        }

        /// Tamaño do disco en bytes (para copialo tal cal).
        pub fn length(&self) -> std::io::Result<u64> {
            let mut b = [0u8; 8];
            self.ioctl(IOCTL_DISK_GET_LENGTH_INFO, &[], &mut b)?;
            Ok(u64::from_le_bytes(b))
        }

        /// Le bytes a partir dun desprazamento que sexa múltiplo de 2048 (e un número de bytes tamén).
        pub fn read_at(&self, offset: u64, out: &mut [u8]) -> std::io::Result<usize> {
            // SAFETY: o búfer é válido e o identificador tamén.
            unsafe {
                if SetFilePointerEx(self.handle, offset as i64, null_mut(), FILE_BEGIN) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                let mut got = 0u32;
                if ReadFile(self.handle, out.as_mut_ptr(), out.len() as u32, &mut got, null_mut()) == 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(got as usize)
            }
        }
    }

    fn label_of(letter: &str) -> Option<String> {
        let root = wide(&format!(r"{letter}\"));
        let mut name = [0u16; 261];
        // SAFETY: búferes válidos para os tamaños indicados.
        let ok = unsafe { GetVolumeInformationW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32, null_mut(), null_mut(), null_mut(), null_mut(), 0) };
        if ok == 0 {
            return None;
        }
        let len = name.iter().position(|&c| c == 0).unwrap_or(0);
        Some(String::from_utf16_lossy(&name[..len])).filter(|s| !s.is_empty())
    }

    pub fn list() -> Vec<DriveInfo> {
        // SAFETY: chamada sen argumentos.
        let mask = unsafe { GetLogicalDrives() };
        let mut out = Vec::new();
        for i in 0..26u32 {
            if mask & (1 << i) == 0 {
                continue;
            }
            let letter = format!("{}:", (b'A' + i as u8) as char);
            let root = wide(&format!(r"{letter}\"));
            // SAFETY: `root` remata en cero.
            if unsafe { GetDriveTypeW(root.as_ptr()) } != DRIVE_CDROM {
                continue;
            }
            out.push(describe(&letter));
        }
        out
    }

    pub fn describe(letter: &str) -> DriveInfo {
        let empty = DriveInfo { letter: letter.to_string(), label: None, media: Media::Empty, tracks: 0 };
        let Ok(dev) = Device::open(letter) else { return empty };
        let Ok(toc) = dev.toc() else { return empty };
        let audio = toc.audio_tracks().len() as u32;
        let label = label_of(letter);
        let media = if audio > 0 && toc.tracks.first().map(|t| t.audio).unwrap_or(false) {
            Media::Audio
        } else if std::path::Path::new(&format!(r"{letter}\VIDEO_TS")).exists() {
            Media::Dvd
        } else {
            Media::Data
        };
        DriveInfo { letter: letter.to_string(), label, media, tracks: audio }
    }
}

#[cfg(windows)]
pub use imp::{Device, DATA_SECTOR};

/// Velocidade lenta para reler o que non se leu á primeira (KB/s: uns 8x nun CD, 1x nun DVD) e o máximo para deixar a unidade como estaba.
pub const SLOW_KBPS: u16 = 1400;
pub const MAX_KBPS: u16 = 0xFFFF;

/// Pide á unidade `letter` («D:») unha velocidade de lectura. Sen unidade ou noutros sistemas, non fai nada. Devolve se a unidade a aceptou.
pub fn set_read_speed(letter: &str, kbps: u16) -> bool {
    #[cfg(windows)]
    {
        Device::open(letter).map(|d| d.set_read_speed(kbps)).unwrap_or(false)
    }
    #[cfg(not(windows))]
    {
        let _ = (letter, kbps);
        false
    }
}

/// As unidades de disco que hai no equipo, co que levan dentro.
pub fn list() -> Vec<DriveInfo> {
    #[cfg(windows)]
    {
        imp::list()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

/// Describe unha unidade (disco dentro ou non).
pub fn describe(letter: &str) -> Result<DriveInfo> {
    #[cfg(windows)]
    {
        Ok(imp::describe(letter))
    }
    #[cfg(not(windows))]
    {
        let _ = letter;
        Err(no_support())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letras_de_unidade() {
        assert_eq!(drive_letter("d:").as_deref(), Some("D:"));
        assert_eq!(drive_letter("E:\\").as_deref(), Some("E:"));
        assert_eq!(drive_letter("C:\\Users"), None);
        assert_eq!(drive_letter("disco.iso"), None);
    }

    #[test]
    fn listar_unidades_non_rebenta() {
        // Nun equipo sen lector sae unha lista baleira; con lector, cada unha ten letra.
        for d in list() {
            assert!(drive_letter(&d.letter).is_some());
        }
    }
}
