//! DVD-Video por dentro: os ficheiros de `VIDEO_TS` (dun cartafol, dunha unidade ou dun ISO), o índice (IFO), se o vídeo está cifrado
//! (CSS) de verdade e a lectura directa das celas dun título, sen pasar polo menú nin polos saltos do disco.
//!
//! Isto non descifra nada: só mira os bits que marcan un sector como cifrado e le o que está sen cifrar. Para o que ten CSS fai falta
//! a biblioteca, que non leva a app.

use crate::error::{EngineError, Result};
use crate::ffmpeg;
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

pub const SECTOR: usize = 2048;

fn be16(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 2).map(|x| u32::from(u16::from_be_bytes([x[0], x[1]]))).unwrap_or(0)
}
fn be32(b: &[u8], o: usize) -> u32 {
    b.get(o..o + 4).map(|x| u32::from_be_bytes([x[0], x[1], x[2], x[3]])).unwrap_or(0)
}
fn le32(b: &[u8], o: usize) -> u64 {
    b.get(o..o + 4).map(|x| u64::from(u32::from_le_bytes([x[0], x[1], x[2], x[3]]))).unwrap_or(0)
}

// ---- onde están os ficheiros

/// A carpeta `VIDEO_TS` dun disco: nun cartafol (ou unidade) ou dentro dun ISO.
pub enum Root {
    Dir(PathBuf),
    /// Cada ficheiro, cos seus anacos no ISO: (byte onde empeza, bytes).
    Iso { path: PathBuf, files: HashMap<String, Vec<(u64, u64)>> },
}

struct Entry {
    name: String,
    dir: bool,
    lba: u64,
    size: u64,
}

fn read_dir_records(f: &mut File, lba: u64, size: u64) -> Option<Vec<Entry>> {
    if size == 0 || size > 8 * 1024 * 1024 {
        return None;
    }
    let mut data = vec![0u8; size as usize];
    f.seek(SeekFrom::Start(lba * SECTOR as u64)).ok()?;
    f.read_exact(&mut data).ok()?;
    let mut out = Vec::new();
    let mut pos = 0usize;
    while pos < data.len() {
        let len = data[pos] as usize;
        if len == 0 {
            pos = (pos / SECTOR + 1) * SECTOR;
            continue;
        }
        if len < 34 || pos + len > data.len() {
            break;
        }
        let r = &data[pos..pos + len];
        let nl = r[32] as usize;
        if 33 + nl <= len && nl > 0 && !(nl == 1 && r[33] <= 1) {
            let raw = String::from_utf8_lossy(&r[33..33 + nl]).into_owned();
            let name = raw.split(';').next().unwrap_or("").trim_end_matches('.').to_string();
            out.push(Entry { name, dir: r[25] & 2 != 0, lba: le32(r, 2), size: le32(r, 10) });
        }
        pos += len;
    }
    Some(out)
}

/// Os ficheiros de `VIDEO_TS` dun ISO (pola súa táboa ISO 9660, que os DVD levan xunto á UDF).
fn iso_files(path: &Path) -> Option<HashMap<String, Vec<(u64, u64)>>> {
    let mut f = File::open(path).ok()?;
    let mut pvd = [0u8; SECTOR];
    f.seek(SeekFrom::Start(16 * SECTOR as u64)).ok()?;
    f.read_exact(&mut pvd).ok()?;
    if pvd[0] != 1 || &pvd[1..6] != b"CD001" {
        return None;
    }
    let root = read_dir_records(&mut f, le32(&pvd, 158), le32(&pvd, 166))?;
    let vts = root.iter().find(|e| e.dir && e.name.eq_ignore_ascii_case("VIDEO_TS"))?;
    let entries = read_dir_records(&mut f, vts.lba, vts.size)?;
    let mut files: HashMap<String, Vec<(u64, u64)>> = HashMap::new();
    for e in entries.into_iter().filter(|e| !e.dir) {
        files.entry(e.name.to_ascii_uppercase()).or_default().push((e.lba * SECTOR as u64, e.size));
    }
    (!files.is_empty()).then_some(files)
}

impl Root {
    /// `source` ya normalizado: unha unidade («D:\»), un cartafol con `VIDEO_TS` dentro (ou o propio `VIDEO_TS`) ou un ISO.
    pub fn open(source: &str) -> Option<Root> {
        let p = Path::new(source);
        if p.is_dir() {
            let inner = p.join("VIDEO_TS");
            if inner.is_dir() {
                return Some(Root::Dir(inner));
            }
            let is_ts = p.file_name().map(|n| n.eq_ignore_ascii_case("VIDEO_TS")).unwrap_or(false);
            return is_ts.then(|| Root::Dir(p.to_path_buf()));
        }
        if p.is_file() {
            return iso_files(p).map(|files| Root::Iso { path: p.to_path_buf(), files });
        }
        None
    }

    pub fn names(&self) -> Vec<String> {
        match self {
            Root::Dir(d) => std::fs::read_dir(d).map(|r| r.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().to_ascii_uppercase()).collect()).unwrap_or_default(),
            Root::Iso { files, .. } => files.keys().cloned().collect(),
        }
    }

    pub fn len(&self, name: &str) -> Option<u64> {
        match self {
            Root::Dir(d) => std::fs::metadata(d.join(name)).ok().filter(|m| m.is_file()).map(|m| m.len()),
            Root::Iso { files, .. } => files.get(&name.to_ascii_uppercase()).map(|v| v.iter().map(|x| x.1).sum()),
        }
    }

    /// Le ata `buf.len()` bytes de `name` dende `offset`. Dá cantos puido ler (menos se o ficheiro acaba).
    pub fn read_at(&self, name: &str, offset: u64, buf: &mut [u8]) -> std::io::Result<usize> {
        match self {
            Root::Dir(d) => {
                let mut f = File::open(d.join(name))?;
                f.seek(SeekFrom::Start(offset))?;
                read_full(&mut f, buf)
            }
            Root::Iso { path, files } => {
                let ext = files.get(&name.to_ascii_uppercase()).ok_or_else(|| std::io::Error::from(std::io::ErrorKind::NotFound))?;
                let mut f = File::open(path)?;
                let (mut got, mut skip) = (0usize, offset);
                for (start, len) in ext {
                    if got == buf.len() {
                        break;
                    }
                    if skip >= *len {
                        skip -= len;
                        continue;
                    }
                    let take = ((len - skip) as usize).min(buf.len() - got);
                    f.seek(SeekFrom::Start(start + skip))?;
                    let n = read_full(&mut f, &mut buf[got..got + take])?;
                    got += n;
                    skip = 0;
                    if n < take {
                        break;
                    }
                }
                Ok(got)
            }
        }
    }

    /// Un ficheiro pequeno enteiro (os IFO).
    pub fn read_all(&self, name: &str) -> Option<Vec<u8>> {
        let len = self.len(name)?;
        if len == 0 || len > 16 * 1024 * 1024 {
            return None;
        }
        let mut v = vec![0u8; len as usize];
        let n = self.read_at(name, 0, &mut v).ok()?;
        (n == v.len()).then_some(v)
    }
}

fn read_full(f: &mut impl Read, buf: &mut [u8]) -> std::io::Result<usize> {
    let mut got = 0;
    while got < buf.len() {
        match f.read(&mut buf[got..])? {
            0 => break,
            n => got += n,
        }
    }
    Ok(got)
}

// ---- cifrado

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scramble {
    /// Léuse vídeo e non hai ningún sector cifrado: non ten protección.
    Clear,
    /// Hai sectores marcados como cifrados (CSS).
    Scrambled,
    /// Non se puido ler o vídeo para mirar (disco sucio, protexido contra lectura directa, sen vídeo).
    Unreadable,
}

/// Se un sector dun VOB vai cifrado: cabeceira de pack e o control de «scrambling» do primeiro paquete PES. Os paquetes de navegación
/// nunca van cifrados.
pub fn is_scrambled_sector(s: &[u8]) -> bool {
    if s.len() < 0x15 || s[..4] != [0, 0, 1, 0xBA] {
        return false;
    }
    // O primeiro paquete vén despois da cabeceira (14 bytes máis os de recheo). Só os de vídeo, son e fluxo privado levan o campo de
    // cifrado: o recheo (0xBE) e a navegación (0xBF) non, e neles ese byte pode valer calquera cousa.
    let at = 14 + usize::from(s[13] & 7);
    if s.len() < at + 7 || s[at..at + 3] != [0, 0, 1] || !matches!(s[at + 3], 0xBD | 0xC0..=0xEF) {
        return false;
    }
    s[at + 6] & 0xC0 == 0x80 && s[at + 6] & 0x30 != 0
}

/// Os VOB de vídeo (non os do menú): `VTS_01_1.VOB`, `VTS_01_2.VOB`…
fn title_vobs(names: &[String]) -> Vec<(u32, u32, String)> {
    let mut v: Vec<(u32, u32, String)> = names
        .iter()
        .filter_map(|n| {
            let b = n.as_bytes();
            let ok = b.len() == 12 && n.starts_with("VTS_") && b[6] == b'_' && n.ends_with(".VOB") && b[7].is_ascii_digit() && b[7] != b'0';
            let vts: u32 = n.get(4..6)?.parse().ok()?;
            ok.then(|| (vts, u32::from(b[7] - b'0'), n.clone()))
        })
        .collect();
    v.sort();
    v
}

/// Mira unhas mostras do vídeo para saber se está cifrado de verdade.
pub fn scramble_state(root: &Root) -> Scramble {
    let names = root.names();
    let mut vobs: Vec<(u64, String)> = title_vobs(&names).into_iter().filter_map(|(_, _, n)| root.len(&n).map(|l| (l, n))).collect();
    vobs.sort_by(|a, b| b.0.cmp(&a.0));
    vobs.truncate(3);
    let mut read_any = false;
    for (len, name) in &vobs {
        let sectors = len / SECTOR as u64;
        if sectors == 0 {
            continue;
        }
        let at = [0, sectors / 4, sectors / 2, sectors * 3 / 4, sectors.saturating_sub(40)];
        for s in at {
            let mut buf = vec![0u8; 32 * SECTOR];
            let want = ((sectors - s).min(32) as usize) * SECTOR;
            let Ok(n) = root.read_at(name, s * SECTOR as u64, &mut buf[..want]) else { continue };
            if n < SECTOR {
                continue;
            }
            read_any = true;
            if buf[..n].chunks_exact(SECTOR).any(is_scrambled_sector) {
                return Scramble::Scrambled;
            }
        }
    }
    if read_any { Scramble::Clear } else { Scramble::Unreadable }
}

// ---- IFO

/// Un título do disco (`VIDEO_TS.IFO`): en que conxunto de títulos está e cal é dentro del.
#[derive(Debug, Clone, PartialEq)]
pub struct TitleRef {
    pub vts: u32,
    pub ttn: u32,
    pub chapters: u32,
    pub angles: u32,
}

pub fn parse_titles(vmg: &[u8]) -> Vec<TitleRef> {
    let sector = be32(vmg, 0xC4) as usize;
    if sector == 0 || !vmg.starts_with(b"DVDVIDEO-VMG") {
        return Vec::new();
    }
    let t = sector * SECTOR;
    let n = (be16(vmg, t) as usize).min(99);
    (0..n)
        .filter_map(|i| {
            let o = t + 8 + 12 * i;
            (o + 12 <= vmg.len() && vmg[o + 6] > 0).then(|| TitleRef { angles: u32::from(vmg[o + 1]), chapters: be16(vmg, o + 2), vts: u32::from(vmg[o + 6]), ttn: u32::from(vmg[o + 7]) })
        })
        .collect()
}

/// «hh:mm:ss:ff» en BCD (os dous bits altos dos fotogramas dan a taxa) → segundos.
pub fn dvd_time(b: &[u8]) -> f64 {
    if b.len() < 4 {
        return 0.0;
    }
    let bcd = |x: u8| f64::from((x >> 4) * 10 + (x & 15));
    let fps = match b[3] >> 6 {
        1 => 25.0,
        3 => 30000.0 / 1001.0,
        _ => 25.0,
    };
    bcd(b[0]) * 3600.0 + bcd(b[1]) * 60.0 + bcd(b[2]) + bcd(b[3] & 0x3F) / fps
}

#[derive(Debug, Clone)]
pub struct Cell {
    pub first: u32,
    pub last: u32,
    pub last_vobu: u32,
    pub seconds: f64,
    /// Segundos de pausa (255: ata que se pulse). FFmpeg corta o título nunha cela con pausa.
    pub still: u8,
    pub block_mode: u8,
    pub block_type: u8,
}

#[derive(Debug, Clone)]
pub struct Pgc {
    pub seconds: f64,
    pub cells: Vec<Cell>,
    /// Cela onde empeza cada capítulo (1 en diante).
    pub programs: Vec<u8>,
    pub audio_control: [u16; 8],
    pub subp_control: [u32; 32],
    pub still: u8,
}

#[derive(Debug, Clone)]
pub struct AudioAttr {
    pub format: u8,
    pub channels: u32,
    pub lang: String,
}

impl AudioAttr {
    pub fn codec(&self) -> &'static str {
        match self.format {
            0 => "ac3",
            2 | 3 => "mp2",
            4 => "pcm_dvd",
            6 => "dts",
            _ => "",
        }
    }
    /// O comezo dos identificadores de fluxo deste códec (despois suma o número de son).
    fn id_base(&self) -> u32 {
        match self.format {
            0 => 0x80,
            6 => 0x88,
            4 => 0xA0,
            _ => 0x1C0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct Vts {
    pub width: u32,
    pub height: u32,
    pub pal: bool,
    pub wide: bool,
    pub audio: Vec<AudioAttr>,
    pub subs: Vec<String>,
    pub entries: Vec<(u8, Pgc)>,
}

fn lang_of(b: &[u8]) -> String {
    let s: String = b.iter().filter(|c| c.is_ascii_alphabetic()).map(|c| char::from(*c).to_ascii_lowercase()).collect();
    if s.len() == 2 { s } else { String::new() }
}

fn parse_pgc(ifo: &[u8], at: usize) -> Option<Pgc> {
    let p = ifo.get(at..at + 0xEC)?;
    let nprog = p[2] as usize;
    let ncell = p[3] as usize;
    let mut audio_control = [0u16; 8];
    for (i, a) in audio_control.iter_mut().enumerate() {
        *a = be16(p, 0x0C + 2 * i) as u16;
    }
    let mut subp_control = [0u32; 32];
    for (i, s) in subp_control.iter_mut().enumerate() {
        *s = be32(p, 0x1C + 4 * i);
    }
    let prog_at = at + be16(p, 0xE6) as usize;
    let cell_at = at + be16(p, 0xE8) as usize;
    let programs = if nprog > 0 && be16(p, 0xE6) != 0 { ifo.get(prog_at..prog_at + nprog).map(|x| x.to_vec()).unwrap_or_default() } else { Vec::new() };
    let mut cells = Vec::new();
    if ncell > 0 && be16(p, 0xE8) != 0 {
        for i in 0..ncell {
            let Some(c) = ifo.get(cell_at + 24 * i..cell_at + 24 * i + 24) else { break };
            cells.push(Cell { first: be32(c, 8), last: be32(c, 20), last_vobu: be32(c, 16), seconds: dvd_time(&c[4..8]), still: c[2], block_mode: c[0] >> 6, block_type: (c[0] >> 4) & 3 });
        }
    }
    Some(Pgc { seconds: dvd_time(&p[4..8]), cells, programs, audio_control, subp_control, still: p[0xA3] })
}

/// `VTS_nn_0.IFO`: atributos dos fluxos e os PGC (as «listas de reprodución»).
pub fn parse_vts(ifo: &[u8]) -> Option<Vts> {
    if !ifo.starts_with(b"DVDVIDEO-VTS") || ifo.len() < 0x400 {
        return None;
    }
    let v0 = ifo[0x200];
    let v1 = ifo[0x201];
    let pal = (v0 >> 4) & 3 == 1;
    let size = (v1 >> 2) & 3;
    let width = [720, 704, 352, 352][size as usize];
    let full = if pal { 576 } else { 480 };
    let height = if size == 3 { full / 2 } else { full };
    let n_audio = (ifo[0x203] as usize).min(8);
    let audio = (0..n_audio)
        .map(|i| {
            let a = &ifo[0x204 + 8 * i..0x204 + 8 * i + 8];
            AudioAttr { format: a[0] >> 5, channels: u32::from(a[1] & 7) + 1, lang: if (a[0] >> 2) & 3 == 1 { lang_of(&a[2..4]) } else { String::new() } }
        })
        .collect();
    let n_subs = (ifo[0x255] as usize).min(32);
    let subs = (0..n_subs)
        .map(|i| {
            let a = &ifo[0x256 + 6 * i..0x256 + 6 * i + 6];
            if a[0] & 3 == 1 { lang_of(&a[2..4]) } else { String::new() }
        })
        .collect();
    let mut entries = Vec::new();
    let pgcit = be32(ifo, 0xCC) as usize * SECTOR;
    if pgcit != 0 {
        let n = (be16(ifo, pgcit) as usize).min(999);
        for i in 0..n {
            let o = pgcit + 8 + 8 * i;
            if o + 8 > ifo.len() {
                break;
            }
            if let Some(p) = parse_pgc(ifo, pgcit + be32(ifo, o + 4) as usize) {
                entries.push((ifo[o], p));
            }
        }
    }
    Some(Vts { width, height, pal, wide: (v0 >> 2) & 3 == 3, audio, subs, entries })
}

impl Vts {
    /// O PGC do título `ttn` dentro deste conxunto de títulos.
    pub fn title_pgc(&self, ttn: u32) -> Option<&Pgc> {
        self.entries.iter().find(|(id, _)| id & 0x80 != 0 && u32::from(id & 0x7F) == ttn).map(|(_, p)| p)
    }

    /// Identificador de fluxo (o que mostra ffprobe) do son lóxico `i` dun PGC.
    pub fn audio_id(&self, pgc: &Pgc, i: usize) -> Option<u32> {
        let a = self.audio.get(i)?;
        let c = pgc.audio_control[i];
        if c & 0x8000 == 0 {
            return None;
        }
        Some(a.id_base() + u32::from((c >> 8) & 7))
    }

    /// Identificador de fluxo do subtítulo lóxico `i` dun PGC.
    pub fn sub_id(&self, pgc: &Pgc, i: usize) -> Option<u32> {
        let c = *pgc.subp_control.get(i)?;
        if c & 0x8000_0000 == 0 || i >= self.subs.len() {
            return None;
        }
        let shift = if self.wide { 16 } else { 24 };
        Some(0x20 + ((c >> shift) & 0x1F))
    }
}

impl Pgc {
    /// As celas que se reproducen: dun bloque de ángulos só o primeiro.
    pub fn played_cells(&self) -> Vec<&Cell> {
        self.cells.iter().filter(|c| !(c.block_type == 1 && c.block_mode >= 2)).collect()
    }

    /// Duración que dá a suma das celas (máis fiable que a que di o PGC en discos estraños).
    pub fn cells_seconds(&self) -> f64 {
        self.played_cells().iter().map(|c| c.seconds).sum()
    }

    /// Segundos onde empeza cada capítulo.
    pub fn chapter_starts(&self) -> Vec<f64> {
        let cells = self.played_cells();
        let mut at = Vec::new();
        let mut t = 0.0;
        let all: Vec<f64> = cells.iter().map(|c| c.seconds).collect();
        for n in 0..all.len() {
            if self.programs.iter().any(|p| usize::from(*p) == n + 1) {
                at.push(t);
            }
            t += all[n];
        }
        if at.is_empty() {
            at.push(0.0);
        }
        at
    }

    /// Algunha cela con pausa ou o propio PGC con pausa: o que fai que FFmpeg corte o título.
    pub fn has_stills(&self) -> bool {
        self.still != 0 || self.cells.iter().any(|c| c.still != 0)
    }
}

/// Os conxuntos de títulos do disco, lidos unha vez.
pub struct Layout {
    pub titles: Vec<TitleRef>,
    vts: HashMap<u32, Vts>,
}

impl Layout {
    pub fn read(root: &Root) -> Option<Layout> {
        let vmg = root.read_all("VIDEO_TS.IFO").or_else(|| root.read_all("VIDEO_TS.BUP"))?;
        let titles = parse_titles(&vmg);
        if titles.is_empty() {
            return None;
        }
        let mut vts = HashMap::new();
        for t in &titles {
            if vts.contains_key(&t.vts) {
                continue;
            }
            let ifo = root.read_all(&format!("VTS_{:02}_0.IFO", t.vts)).or_else(|| root.read_all(&format!("VTS_{:02}_0.BUP", t.vts)));
            if let Some(v) = ifo.and_then(|b| parse_vts(&b)) {
                vts.insert(t.vts, v);
            }
        }
        Some(Layout { titles, vts })
    }

    /// O título número `n` (1 en diante), co seu conxunto e o seu PGC.
    pub fn title(&self, n: u32) -> Option<(&TitleRef, &Vts, &Pgc)> {
        let t = self.titles.get(n.checked_sub(1)? as usize)?;
        let v = self.vts.get(&t.vts)?;
        Some((t, v, v.title_pgc(t.ttn)?))
    }
}

// ---- lectura directa das celas

/// Os VOB dun conxunto de títulos, un detrás doutro: os sectores das celas contan sobre o conxunto enteiro.
pub struct VobSet {
    files: Vec<(String, u64)>,
    pub total: u64,
}

impl VobSet {
    pub fn open(root: &Root, vts: u32) -> Option<VobSet> {
        let names = root.names();
        let mut files = Vec::new();
        let mut total = 0;
        for (_, _, n) in title_vobs(&names).into_iter().filter(|(v, _, _)| *v == vts) {
            let sectors = root.len(&n)? / SECTOR as u64;
            files.push((n, sectors));
            total += sectors;
        }
        (!files.is_empty()).then_some(VobSet { files, total })
    }

    /// Le `buf.len() / 2048` sectores a partir do sector `start` do conxunto.
    pub fn read(&self, root: &Root, start: u64, buf: &mut [u8]) -> std::io::Result<()> {
        let (mut left, mut at, mut done) = (buf.len() / SECTOR, start, 0usize);
        let mut base = 0u64;
        for (name, sectors) in &self.files {
            if left == 0 {
                break;
            }
            if at >= base + sectors {
                base += sectors;
                continue;
            }
            let here = ((base + sectors - at) as usize).min(left);
            let want = here * SECTOR;
            let n = root.read_at(name, (at - base) * SECTOR as u64, &mut buf[done..done + want])?;
            if n < want {
                return Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof));
            }
            done += want;
            at += here as u64;
            left -= here;
            base += sectors;
        }
        if left > 0 { Err(std::io::Error::from(std::io::ErrorKind::UnexpectedEof)) } else { Ok(()) }
    }
}

const TS_MASK: u64 = (1 << 33) - 1;

fn read_ts(b: &[u8], o: usize) -> u64 {
    (u64::from(b[o] & 0x0E) << 29) | (u64::from(b[o + 1]) << 22) | (u64::from(b[o + 2] & 0xFE) << 14) | (u64::from(b[o + 3]) << 7) | u64::from(b[o + 4] >> 1)
}

fn write_ts(b: &mut [u8], o: usize, v: u64) {
    let v = v & TS_MASK;
    b[o] = (b[o] & 0xF0) | (((v >> 30) & 7) as u8) << 1 | 1;
    b[o + 1] = (v >> 22) as u8;
    b[o + 2] = (((v >> 15) & 0x7F) as u8) << 1 | 1;
    b[o + 3] = (v >> 7) as u8;
    b[o + 4] = ((v & 0x7F) as u8) << 1 | 1;
}

/// Os paquetes PES dun sector: (identificador, posición, lonxitude).
fn packets(s: &[u8]) -> Vec<(u8, usize, usize)> {
    let mut out = Vec::new();
    if s.len() < 14 || s[..4] != [0, 0, 1, 0xBA] {
        return out;
    }
    let mut pos = 14 + usize::from(s[13] & 7);
    while pos + 6 <= s.len() && s[pos..pos + 3] == [0, 0, 1] {
        let len = be16(s, pos + 4) as usize;
        out.push((s[pos + 3], pos, len));
        pos += 6 + len;
    }
    out
}

/// Os selos de tempo (PTS) do vídeo dun sector.
fn video_pts(s: &[u8]) -> Vec<u64> {
    packets(s)
        .into_iter()
        .filter(|(id, pos, _)| (0xE0..=0xEF).contains(id) && pos + 14 <= s.len() && s[pos + 7] & 0x80 != 0)
        .map(|(_, pos, _)| read_ts(s, pos + 9))
        .collect()
}

/// Suma `delta` (90 kHz) ao reloxo do sector: o do pack e os PTS e DTS dos paquetes.
pub fn shift_sector(s: &mut [u8], delta: u64) {
    if s.len() < SECTOR || s[..4] != [0, 0, 1, 0xBA] || s[4] & 0xC0 != 0x40 {
        return;
    }
    let base = (u64::from(s[4] & 0x38) << 27) | (u64::from(s[4] & 3) << 28) | (u64::from(s[5]) << 20) | (u64::from(s[6] & 0xF8) << 12) | (u64::from(s[6] & 3) << 13) | (u64::from(s[7]) << 5) | u64::from(s[8] >> 3);
    let nb = base.wrapping_add(delta) & TS_MASK;
    s[4] = 0x40 | (((nb >> 30) & 7) as u8) << 3 | 0x04 | ((nb >> 28) & 3) as u8;
    s[5] = (nb >> 20) as u8;
    s[6] = (((nb >> 15) & 0x1F) as u8) << 3 | 0x04 | ((nb >> 13) & 3) as u8;
    s[7] = (nb >> 5) as u8;
    s[8] = (s[8] & 0x07) | ((nb & 0x1F) as u8) << 3;
    for (id, pos, _) in packets(s) {
        let pes = matches!(id, 0xE0..=0xEF | 0xC0..=0xDF | 0xBD);
        if !pes || pos + 19 > s.len() || s[pos + 6] & 0xC0 != 0x80 {
            continue;
        }
        let flags = s[pos + 7];
        if flags & 0x80 != 0 {
            let t = read_ts(s, pos + 9);
            write_ts(s, pos + 9, t.wrapping_add(delta));
        }
        if flags & 0x40 != 0 {
            let t = read_ts(s, pos + 14);
            write_ts(s, pos + 14, t.wrapping_add(delta));
        }
    }
}

/// O PTM dun paquete de navegación: onde empeza (`end` = false) ou acaba o seu VOBU. Cero se o sector non é de navegación.
fn nav_ptm(s: &[u8], end: bool) -> u64 {
    if s.len() < SECTOR || s[14..18] != [0, 0, 1, 0xBB] || s[38..42] != [0, 0, 1, 0xBF] {
        return 0;
    }
    u64::from(be32(s, if end { 61 } else { 57 }))
}

/// Onde empeza e acaba (90 kHz) o reloxo dunha cela, polos paquetes de navegación e, se non valen, polos tempos do vídeo.
fn cell_clock(root: &Root, set: &VobSet, c: &Cell) -> Option<(u64, u64)> {
    let mut buf = vec![0u8; SECTOR];
    let last = u64::from(c.last).min(set.total.checked_sub(1)?);
    set.read(root, u64::from(c.first), &mut buf).ok()?;
    let mut start = nav_ptm(&buf, false);
    set.read(root, u64::from(c.last_vobu).min(last), &mut buf).ok()?;
    let mut end = nav_ptm(&buf, true);
    if start == 0 {
        let n = (last + 1 - u64::from(c.first)).min(64) as usize;
        let mut b = vec![0u8; n * SECTOR];
        set.read(root, u64::from(c.first), &mut b).ok()?;
        start = b.chunks_exact(SECTOR).flat_map(video_pts).min().unwrap_or(0);
    }
    if end == 0 || end < start {
        let n = (last + 1 - u64::from(c.first)).min(64) as usize;
        let mut b = vec![0u8; n * SECTOR];
        set.read(root, last + 1 - n as u64, &mut b).ok()?;
        end = b.chunks_exact(SECTOR).flat_map(video_pts).max().map(|t| t + 3600).unwrap_or(start);
    }
    Some((start, end))
}

fn wait_if_paused() -> Result<()> {
    while ffmpeg::is_paused() {
        if ffmpeg::cancelled_here() {
            return Err(EngineError::Cancelled);
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if ffmpeg::cancelled_here() { Err(EngineError::Cancelled) } else { Ok(()) }
}

/// Manda a `out` as celas dun título, unha detrás doutra, como un único fluxo MPEG-PS co reloxo continuo (as celas gravadas por
/// aparellos comezan o seu reloxo de novo e FFmpeg non sabe seguilas). Dá os sectores escritos.
pub fn feed(root: &Root, set: &VobSet, cells: &[&Cell], out: &mut dyn Write, progress: &mut dyn FnMut(f64)) -> Result<u64> {
    const CHUNK: usize = 128;
    let total: u64 = cells.iter().map(|c| u64::from(c.last.saturating_sub(c.first)) + 1).sum::<u64>().max(1);
    let (mut written, mut running): (u64, Option<u64>) = (0, None);
    for c in cells {
        if u64::from(c.first) >= set.total {
            continue;
        }
        let last = u64::from(c.last).min(set.total - 1);
        let clock = cell_clock(root, set, c);
        let mut delta = 0u64;
        if let (Some((start, end)), Some(run)) = (clock, running) {
            // Diferenza con signo (en módulo 2^33): se o reloxo salta máis de 20 ms, mover a cela para que continúe onde acabou a anterior.
            let d = (run.wrapping_sub(start)) & TS_MASK;
            let signed = if d >= 1 << 32 { d as i64 - (1i64 << 33) } else { d as i64 };
            if signed.abs() > 1800 {
                delta = d;
            }
            running = Some((end + delta) & TS_MASK);
        } else if let Some((_, end)) = clock {
            running = Some(end);
        }
        let mut at = u64::from(c.first);
        let mut buf = vec![0u8; CHUNK * SECTOR];
        while at <= last {
            wait_if_paused()?;
            let n = ((last + 1 - at) as usize).min(CHUNK);
            let b = &mut buf[..n * SECTOR];
            if set.read(root, at, b).is_err() {
                // Un anaco malo non debe cortar a copia: lense sector a sector e o que non sae queda en cero (a cabeceira de pack baleira non fai dano).
                for i in 0..n {
                    let s = &mut b[i * SECTOR..(i + 1) * SECTOR];
                    if set.read(root, at + i as u64, s).is_err() {
                        s.fill(0);
                    }
                }
            }
            if delta != 0 {
                for s in b.chunks_exact_mut(SECTOR) {
                    shift_sector(s, delta);
                }
            }
            out.write_all(b).map_err(EngineError::Io)?;
            at += n as u64;
            written += n as u64;
            progress(written as f64 / total as f64);
        }
    }
    Ok(written)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(scr: u64) -> Vec<u8> {
        let mut s = vec![0u8; SECTOR];
        s[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
        s[4] = 0x44;
        s[6] = 0x04;
        s[8] = 0x04;
        s[9] = 0x01;
        // un paquete de vídeo con PTS e DTS
        s[13] = 0xF8;
        let p = 14;
        s[p..p + 4].copy_from_slice(&[0, 0, 1, 0xE0]);
        s[p + 4..p + 6].copy_from_slice(&[0x07, 0xE0]);
        s[p + 6] = 0x81;
        s[p + 7] = 0xC0;
        s[p + 8] = 10;
        s[p + 9] = 0x30;
        write_ts(&mut s, p + 9, 90_000);
        s[p + 14] = 0x10;
        write_ts(&mut s, p + 14, 86_400);
        let base = scr;
        s[4] = 0x40 | (((base >> 30) & 7) as u8) << 3 | 0x04 | ((base >> 28) & 3) as u8;
        s[5] = (base >> 20) as u8;
        s[6] = (((base >> 15) & 0x1F) as u8) << 3 | 0x04 | ((base >> 13) & 3) as u8;
        s[7] = (base >> 5) as u8;
        s[8] = ((base & 0x1F) as u8) << 3 | 0x04;
        s
    }

    #[test]
    fn mover_o_reloxo_dun_sector() {
        let mut s = pack(1000);
        assert_eq!(video_pts(&s), vec![90_000]);
        shift_sector(&mut s, 45_000);
        assert_eq!(video_pts(&s), vec![135_000]);
        assert_eq!(read_ts(&s, 14 + 14), 86_400 + 45_000);
        assert_eq!(s[14 + 9] >> 4, 3, "o PTS segue marcado coma PTS con DTS");
        assert_eq!(s[14 + 14] >> 4, 1);
        // O reloxo do pack: 1000 + 45000.
        let base = (u64::from(s[4] & 0x38) << 27) | (u64::from(s[4] & 3) << 28) | (u64::from(s[5]) << 20) | (u64::from(s[6] & 0xF8) << 12) | (u64::from(s[6] & 3) << 13) | (u64::from(s[7]) << 5) | u64::from(s[8] >> 3);
        assert_eq!(base, 46_000);
        // Dar a volta ao contador de 33 bits non rompe nada.
        shift_sector(&mut s, TS_MASK);
        assert_eq!(video_pts(&s), vec![135_000 - 1]);
    }

    #[test]
    fn sectores_cifrados() {
        let mut t = vec![0u8; SECTOR];
        t[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
        t[14..18].copy_from_slice(&[0, 0, 1, 0xE0]); // un paquete de vídeo
        t[0x14] = 0x80;
        assert!(!is_scrambled_sector(&t));
        t[0x14] = 0x90;
        assert!(is_scrambled_sector(&t));
        // Un paquete de recheo leva «lixo» nese byte e non é un sector cifrado.
        t[14..18].copy_from_slice(&[0, 0, 1, 0xBE]);
        t[0x14] = 0xFF;
        assert!(!is_scrambled_sector(&t));
        // Un paquete de navegación nunca conta.
        t[14..18].copy_from_slice(&[0, 0, 1, 0xBB]);
        assert!(!is_scrambled_sector(&t));
        // Con bytes de recheo na cabeceira o paquete vén máis adiante.
        let mut u = vec![0u8; SECTOR];
        u[..4].copy_from_slice(&[0, 0, 1, 0xBA]);
        u[13] = 0xF8 | 2;
        u[16..20].copy_from_slice(&[0, 0, 1, 0xC0]);
        u[22] = 0x90;
        assert!(is_scrambled_sector(&u));
        // O que non empeza por unha cabeceira de pack (baleiro, rubidos) tampouco.
        assert!(!is_scrambled_sector(&vec![0xFFu8; SECTOR]));
    }

    #[test]
    fn tempos_dvd() {
        assert!((dvd_time(&[0x01, 0x30, 0x15, 0x40 | 0x12]) - (3600.0 + 1800.0 + 15.0 + 12.0 / 25.0)).abs() < 1e-9);
        assert!((dvd_time(&[0, 0, 0x01, 0xC0 | 0x15]) - (1.0 + 15.0 / (30000.0 / 1001.0))).abs() < 1e-9);
        assert_eq!(dvd_time(&[1, 2]), 0.0);
    }

    #[test]
    fn un_iso_con_video_ts() {
        // Un ISO 9660 mínimo: descritor en 16, raíz en 20, VIDEO_TS en 21 e un ficheiro en 22.
        let mut iso = vec![0u8; 24 * SECTOR];
        let rec = |name: &str, dir: bool, lba: u32, size: u32| -> Vec<u8> {
            let mut r = vec![0u8; 33 + name.len() + (1 - name.len() % 2)];
            r[0] = r.len() as u8;
            r[2..6].copy_from_slice(&lba.to_le_bytes());
            r[10..14].copy_from_slice(&size.to_le_bytes());
            r[25] = if dir { 2 } else { 0 };
            r[32] = name.len() as u8;
            r[33..33 + name.len()].copy_from_slice(name.as_bytes());
            r
        };
        let pvd = 16 * SECTOR;
        iso[pvd] = 1;
        iso[pvd + 1..pvd + 6].copy_from_slice(b"CD001");
        let root = rec("\0", true, 20, SECTOR as u32);
        iso[pvd + 156..pvd + 156 + root.len()].copy_from_slice(&root);
        let r1 = rec("VIDEO_TS", true, 21, SECTOR as u32);
        iso[20 * SECTOR..20 * SECTOR + r1.len()].copy_from_slice(&r1);
        let r2 = rec("VTS_01_1.VOB;1", false, 22, 3000);
        iso[21 * SECTOR..21 * SECTOR + r2.len()].copy_from_slice(&r2);
        iso[22 * SECTOR..22 * SECTOR + 4].copy_from_slice(b"ola!");
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.iso");
        std::fs::write(&p, &iso).unwrap();
        let r = Root::open(p.to_str().unwrap()).expect("o ISO ten VIDEO_TS");
        assert_eq!(r.len("VTS_01_1.VOB"), Some(3000));
        let mut b = [0u8; 4];
        assert_eq!(r.read_at("vts_01_1.vob", 0, &mut b).unwrap(), 4);
        assert_eq!(&b, b"ola!");
        let nothing = d.path().join("n.iso");
        std::fs::write(&nothing, vec![0u8; 20 * SECTOR]).unwrap();
        assert!(Root::open(nothing.to_str().unwrap()).is_none());
    }

    #[test]
    fn varios_vob_cuentan_como_un() {
        let d = tempfile::tempdir().unwrap();
        let ts = d.path().join("VIDEO_TS");
        std::fs::create_dir(&ts).unwrap();
        std::fs::write(ts.join("VTS_01_1.VOB"), vec![1u8; 2 * SECTOR]).unwrap();
        std::fs::write(ts.join("VTS_01_2.VOB"), vec![2u8; 3 * SECTOR]).unwrap();
        std::fs::write(ts.join("VTS_01_0.VOB"), vec![9u8; SECTOR]).unwrap();
        std::fs::write(ts.join("VTS_02_1.VOB"), vec![3u8; SECTOR]).unwrap();
        let root = Root::open(d.path().to_str().unwrap()).unwrap();
        let set = VobSet::open(&root, 1).unwrap();
        assert_eq!(set.total, 5);
        let mut b = vec![0u8; 3 * SECTOR];
        set.read(&root, 1, &mut b).unwrap();
        assert_eq!((b[0], b[SECTOR], b[2 * SECTOR]), (1, 2, 2), "o sector 1 é do primeiro VOB e o 2 e 3 do segundo");
        assert!(set.read(&root, 4, &mut vec![0u8; 2 * SECTOR]).is_err());
    }
}
