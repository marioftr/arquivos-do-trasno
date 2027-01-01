//! Copia dos ficheiros dun disco de datos (fotos, documentos…) a un cartafol, ficheiro a ficheiro e coa mesma estrutura.
//! Le polo sistema de ficheiros, así que a unidade reintenta e corrixe erros como faría o Explorador; o que aínda así non se le
//! queda a cero e dise exactamente cal ficheiro e cantos sectores (un ficheiro estragado nunca pasa por bo).

use super::audio::{free_path, safe_name};
use super::dvd::normalize;
use crate::error::{EngineError, Result};
use crate::ffmpeg;
use serde::Serialize;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

const SECTOR: u64 = 2048;
const CHUNK: usize = 1024 * 1024;

/// Un ficheiro que non se copiou enteiro.
#[derive(Debug, Clone, Serialize)]
pub struct FileProblem {
    /// Camiño dentro do disco, con `/`.
    pub name: String,
    /// Sectores (2048 bytes) que non se puideron ler e quedaron a cero.
    pub lost: u32,
    /// Non se puido abrir: non está na copia.
    pub missing: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct FilesReport {
    pub folder: PathBuf,
    /// Os ficheiros que entraron na copia (tamén os que levan sectores perdidos).
    pub outputs: Vec<PathBuf>,
    pub bytes_written: u64,
    pub problems: Vec<FileProblem>,
}

fn read_retry<R: Read + Seek>(r: &mut R, at: u64, buf: &mut [u8], tries: u32) -> bool {
    for t in 0..tries {
        if r.seek(SeekFrom::Start(at)).is_ok() && r.read_exact(buf).is_ok() {
            return true;
        }
        if t + 1 < tries {
            std::thread::sleep(std::time::Duration::from_millis(40));
        }
    }
    false
}

/// Copia `len` bytes de `r` a `w`. Un anaco que non se le volve probarse e, se segue sen dar, vai sector a sector:
/// só os sectores malos quedan a cero. Devolve cantos sectores se perderon. `on_bytes` dá conta do avance.
pub(crate) fn copy_stream<R: Read + Seek, W: Write>(r: &mut R, w: &mut W, len: u64, on_bytes: &mut dyn FnMut(u64) -> Result<()>) -> Result<u32> {
    let mut buf = vec![0u8; CHUNK];
    let (mut at, mut lost) = (0u64, 0u32);
    while at < len {
        let n = (len - at).min(CHUNK as u64) as usize;
        if !read_retry(r, at, &mut buf[..n], 3) {
            let mut bad: Vec<(usize, usize)> = Vec::new();
            let mut s = 0usize;
            while s < n {
                let m = (n - s).min(SECTOR as usize);
                if !read_retry(r, at + s as u64, &mut buf[s..s + m], 3) {
                    bad.push((s, m));
                }
                s += m;
            }
            // Segunda volta só aos sectores malos, con máis paciencia (un disco cansado ás veces dá o sector cando a unidade descansa).
            // Se a zona enteira está morta (moitos seguidos) non se insiste: tardaría horas.
            let patient = bad.len() <= 64;
            for (s, m) in bad {
                if patient && read_retry(r, at + s as u64, &mut buf[s..s + m], 8) {
                    continue;
                }
                buf[s..s + m].fill(0);
                lost += 1;
            }
        }
        w.write_all(&buf[..n])?;
        at += n as u64;
        on_bytes(n as u64)?;
    }
    Ok(lost)
}

/// Copia `files` (camiños completos na unidade `root`) a un cartafol novo `name` dentro de `dir`.
pub fn copy(root: &str, dir: &Path, name: &str, files: &[String]) -> Result<FilesReport> {
    let base = PathBuf::from(normalize(root));
    let list: Vec<(PathBuf, String, u64)> = files
        .iter()
        .filter_map(|f| {
            let p = PathBuf::from(f);
            let rel = p.strip_prefix(&base).ok()?.to_string_lossy().replace('\\', "/");
            let len = std::fs::metadata(&p).ok().filter(|m| m.is_file())?.len();
            (!rel.is_empty() && !rel.split('/').any(|c| c == "..")).then_some((p, rel, len))
        })
        .collect();
    if list.is_empty() {
        return Err(EngineError::Disc { code: "no-files", detail: String::new() });
    }
    std::fs::create_dir_all(dir)?;
    let folder = free_path(dir, &safe_name(if name.trim().is_empty() { "disco" } else { name }), "");
    std::fs::create_dir_all(&folder)?;
    let total: u64 = list.iter().map(|x| x.2).sum::<u64>().max(1);
    let mut done = 0u64;
    let mut out = FilesReport { folder: folder.clone(), outputs: Vec::new(), bytes_written: 0, problems: Vec::new() };
    let result = (|| -> Result<()> {
        for (src, rel, len) in &list {
            while ffmpeg::is_paused() && !ffmpeg::cancelled_here() {
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let dst = folder.join(rel);
            if let Some(parent) = dst.parent() {
                std::fs::create_dir_all(parent)?;
            }
            let Ok(mut f) = std::fs::File::open(src) else {
                out.problems.push(FileProblem { name: rel.clone(), lost: 0, missing: true });
                done += len;
                continue;
            };
            let part = dst.with_file_name(format!(".trasno-{}.part", uuid::Uuid::new_v4()));
            let mut w = std::fs::File::create(&part)?;
            let lost = copy_stream(&mut f, &mut w, *len, &mut |n| {
                if ffmpeg::cancelled_here() {
                    return Err(EngineError::Cancelled);
                }
                done += n;
                ffmpeg::report_progress(done as f64 / total as f64);
                Ok(())
            })?;
            w.flush()?;
            drop(w);
            let got = std::fs::metadata(&part).map(|m| m.len()).unwrap_or(0);
            if got != *len {
                let _ = std::fs::remove_file(&part);
                out.problems.push(FileProblem { name: rel.clone(), lost: 0, missing: true });
                continue;
            }
            std::fs::rename(&part, &dst)?;
            if lost > 0 {
                out.problems.push(FileProblem { name: rel.clone(), lost, missing: false });
            }
            out.bytes_written += got;
            out.outputs.push(dst);
        }
        // Rescate: os ficheiros con sectores sen ler reléense con máis calma e a unidade lenta; queda a mellor copia de cada un.
        let letter = super::drive::drive_letter(root);
        if let (Some(letter), true) = (letter.as_deref(), out.problems.iter().any(|p| p.lost > 0)) {
            super::drive::set_read_speed(letter, super::drive::SLOW_KBPS);
            for round in 0..2u64 {
                for p in out.problems.iter_mut().filter(|p| p.lost > 0) {
                    if ffmpeg::cancelled_here() {
                        super::drive::set_read_speed(letter, super::drive::MAX_KBPS);
                        return Err(EngineError::Cancelled);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(300 * (round + 1)));
                    let src = base.join(&p.name);
                    let dst = folder.join(&p.name);
                    let part = dst.with_file_name(format!(".trasno-{}.part", uuid::Uuid::new_v4()));
                    let tried = (|| -> Result<u32> {
                        let mut f = std::fs::File::open(&src)?;
                        let len = f.metadata()?.len();
                        let mut w = std::fs::File::create(&part)?;
                        let lost = copy_stream(&mut f, &mut w, len, &mut |_| if ffmpeg::cancelled_here() { Err(EngineError::Cancelled) } else { Ok(()) })?;
                        w.flush()?;
                        Ok(lost)
                    })();
                    match tried {
                        Ok(lost) if lost < p.lost => {
                            let _ = std::fs::remove_file(&dst);
                            std::fs::rename(&part, &dst)?;
                            p.lost = lost;
                        }
                        Err(EngineError::Cancelled) => {
                            let _ = std::fs::remove_file(&part);
                            super::drive::set_read_speed(letter, super::drive::MAX_KBPS);
                            return Err(EngineError::Cancelled);
                        }
                        _ => {
                            let _ = std::fs::remove_file(&part);
                        }
                    }
                }
                out.problems.retain(|p| p.missing || p.lost > 0);
                if !out.problems.iter().any(|p| p.lost > 0) {
                    break;
                }
            }
            super::drive::set_read_speed(letter, super::drive::MAX_KBPS);
        }
        Ok(())
    })();
    match result {
        Ok(()) => Ok(out),
        Err(e) => {
            let _ = std::fs::remove_dir_all(&folder);
            Err(e)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Cursor;

    /// Un lector ao que lle fallan os sectores `bad` (0, 1, 2…).
    struct Faulty {
        inner: Cursor<Vec<u8>>,
        bad: std::ops::Range<u64>,
    }
    impl Read for Faulty {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let at = self.inner.position();
            let (a, b) = (at / SECTOR, (at + out.len() as u64).saturating_sub(1) / SECTOR);
            if (a..=b).any(|s| self.bad.contains(&s)) {
                return Err(std::io::Error::other("sector malo"));
            }
            self.inner.read(out)
        }
    }
    impl Seek for Faulty {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(p)
        }
    }

    #[test]
    fn so_se_perden_os_sectores_malos() {
        let data: Vec<u8> = (0..(2 * CHUNK as u64 + 5000)).map(|i| (i % 251) as u8 + 1).collect();
        let mut r = Faulty { inner: Cursor::new(data.clone()), bad: 600..603 };
        let mut w = Vec::new();
        let mut seen = 0;
        let lost = copy_stream(&mut r, &mut w, data.len() as u64, &mut |n| {
            seen += n;
            Ok(())
        })
        .unwrap();
        assert_eq!(lost, 3);
        assert_eq!(seen, data.len() as u64);
        assert_eq!(w.len(), data.len());
        let (a, b) = (600 * SECTOR as usize, 603 * SECTOR as usize);
        assert!(w[a..b].iter().all(|x| *x == 0), "os sectores malos quedan a cero");
        assert_eq!(&w[..a], &data[..a], "o que vai antes sae igual");
        assert_eq!(&w[b..], &data[b..], "o que vai despois sae igual, ata o último byte");
    }

    /// Un lector cuxos sectores 5 e 6 fallan as catro primeiras lecturas e logo dan ben.
    struct Tired {
        inner: Cursor<Vec<u8>>,
        fails: std::collections::HashMap<u64, u32>,
    }
    impl Read for Tired {
        fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
            let at = self.inner.position();
            for s in at / SECTOR..=(at + out.len() as u64).saturating_sub(1) / SECTOR {
                if let Some(left) = self.fails.get_mut(&s) {
                    if *left > 0 {
                        *left -= 1;
                        return Err(std::io::Error::other("cansado"));
                    }
                }
            }
            self.inner.read(out)
        }
    }
    impl Seek for Tired {
        fn seek(&mut self, p: SeekFrom) -> std::io::Result<u64> {
            self.inner.seek(p)
        }
    }

    #[test]
    fn un_sector_cansado_recupérase_na_segunda_volta() {
        let data: Vec<u8> = (0..20 * SECTOR).map(|i| (i % 250) as u8 + 1).collect();
        let mut r = Tired { inner: Cursor::new(data.clone()), fails: [(5, 6), (6, 6)].into_iter().collect() };
        let mut w = Vec::new();
        let lost = copy_stream(&mut r, &mut w, data.len() as u64, &mut |_| Ok(())).unwrap();
        assert_eq!(lost, 0, "con paciencia os dous sectores saen");
        assert_eq!(w, data);
    }

    #[test]
    fn copia_a_estrutura_e_avisa_do_que_falta() {
        let d = tempfile::tempdir().unwrap();
        let disco = d.path().join("disco");
        for (f, body) in [("Fotos/2020/a.jpg", "aaa"), ("notas.txt", "hola")] {
            let p = disco.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        let sel: Vec<String> = ["Fotos/2020/a.jpg", "notas.txt", "non-existe.txt"].iter().map(|f| disco.join(f).to_string_lossy().into_owned()).collect();
        let r = copy(disco.to_str().unwrap(), &d.path().join("s"), "Vacacións", &sel).unwrap();
        assert_eq!(r.folder.file_name().unwrap(), "Vacacións");
        assert_eq!(std::fs::read(r.folder.join("Fotos/2020/a.jpg")).unwrap(), b"aaa");
        assert_eq!(std::fs::read(r.folder.join("notas.txt")).unwrap(), b"hola");
        assert_eq!(r.outputs.len(), 2);
        assert_eq!(r.bytes_written, 7);
        assert!(r.problems.is_empty(), "un ficheiro que non existe nin se tenta");
        // Fóra do disco non se copia nada.
        let fora = d.path().join("fora.txt");
        std::fs::write(&fora, "x").unwrap();
        assert!(copy(disco.to_str().unwrap(), &d.path().join("t"), "x", &[fora.to_string_lossy().into_owned()]).is_err());
        assert!(!r.folder.read_dir().unwrap().flatten().any(|e| e.file_name().to_string_lossy().contains(".part")));
    }
}
