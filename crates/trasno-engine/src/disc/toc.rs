//! Índice (TOC) dun CD, CD-Text e identificador de MusicBrainz. Todo aquí é puro: lé bytes e fai contas, sen tocar unha unidade.

use serde::Serialize;
use sha1::{Digest, Sha1};
use std::collections::BTreeMap;

/// Bytes dun sector de audio dun CD (588 mostras estéreo de 16 bits).
pub const SECTOR: usize = 2352;
/// Sectores por segundo.
pub const FRAMES: u32 = 75;
/// Un CD mixto ou «melloradado» deixa este oco entre a última pista de audio e a primeira de datos da seguinte sesión.
const SESSION_GAP: u32 = 11_400;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TocTrack {
    pub number: u32,
    /// Sector lóxico onde empeza (sen os 150 sectores de silencio inicial).
    pub lba: u32,
    pub audio: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Toc {
    pub tracks: Vec<TocTrack>,
    /// Sector lóxico onde remata o disco.
    pub leadout: u32,
}

impl Toc {
    /// Sector onde remata a pista que ocupa a posición `i` de `tracks`.
    pub fn end_of(&self, i: usize) -> u32 {
        let t = &self.tracks[i];
        match self.tracks.get(i + 1) {
            // Despois de audio vén datos doutra sesión: o audio remata antes do oco entre sesións.
            Some(next) if t.audio && !next.audio => next.lba.saturating_sub(SESSION_GAP).max(t.lba),
            Some(next) => next.lba,
            None => self.leadout,
        }
    }

    pub fn sectors_of(&self, i: usize) -> u32 {
        self.end_of(i).saturating_sub(self.tracks[i].lba)
    }

    pub fn audio_tracks(&self) -> Vec<&TocTrack> {
        self.tracks.iter().filter(|t| t.audio).collect()
    }

    /// Onde remata o audio do disco: antes do oco de sesión se despois hai datos.
    fn audio_leadout(&self) -> u32 {
        let last_audio = self.tracks.iter().rposition(|t| t.audio);
        match last_audio {
            Some(i) => self.end_of(i),
            None => self.leadout,
        }
    }

    /// Identificador do disco en MusicBrainz (só conta a parte de audio).
    pub fn musicbrainz_id(&self) -> Option<String> {
        let audio: Vec<&TocTrack> = self.tracks.iter().take_while(|t| t.audio).collect();
        let first = audio.first()?.number;
        let last = audio.last()?.number;
        let mut text = format!("{first:02X}{last:02X}");
        let mut offsets = [0u32; 100];
        offsets[0] = self.audio_leadout() + 150;
        for t in &audio {
            if (1..100).contains(&t.number) {
                offsets[t.number as usize] = t.lba + 150;
            }
        }
        for o in offsets {
            text.push_str(&format!("{o:08X}"));
        }
        let digest = Sha1::digest(text.as_bytes());
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD.encode(digest);
        Some(b64.replace('+', ".").replace('/', "_").replace('=', "-"))
    }

    /// O TOC como o pide MusicBrainz para unha busca aproximada: «primeira última leadout offsets…».
    pub fn musicbrainz_toc(&self) -> Option<String> {
        let audio: Vec<&TocTrack> = self.tracks.iter().take_while(|t| t.audio).collect();
        let first = audio.first()?.number;
        let last = audio.last()?.number;
        let mut parts = vec![first.to_string(), last.to_string(), (self.audio_leadout() + 150).to_string()];
        parts.extend(audio.iter().map(|t| (t.lba + 150).to_string()));
        Some(parts.join("+"))
    }
}

/// Le a resposta de `IOCTL_CDROM_READ_TOC` (`CDROM_TOC`): cabeceira de 4 bytes e entradas de 8.
pub fn parse_toc(buf: &[u8]) -> Option<Toc> {
    if buf.len() < 4 {
        return None;
    }
    let len = u16::from_be_bytes([buf[0], buf[1]]) as usize;
    let entries = (len.saturating_sub(2)) / 8;
    let mut tracks = Vec::new();
    let mut leadout = None;
    for i in 0..entries {
        let at = 4 + i * 8;
        let e = buf.get(at..at + 8)?;
        let control = e[1] & 0x0F;
        let number = e[2];
        let lba = ((e[5] as u32 * 60 + e[6] as u32) * FRAMES + e[7] as u32).saturating_sub(150);
        if number == 0xAA {
            leadout = Some(lba);
        } else if (1..=99).contains(&number) {
            tracks.push(TocTrack { number: number as u32, lba, audio: control & 0x04 == 0 });
        }
    }
    if tracks.is_empty() {
        return None;
    }
    Some(Toc { tracks, leadout: leadout? })
}

/// Texto do CD (CD-Text): título e artista do disco (pista 0) e de cada pista.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CdText {
    pub titles: BTreeMap<u32, String>,
    pub artists: BTreeMap<u32, String>,
}

/// Le a resposta de `IOCTL_CDROM_READ_TOC_EX` en formato CD-Text: cabeceira de 4 bytes e paquetes de 18.
pub fn parse_cdtext(buf: &[u8]) -> CdText {
    let mut out = CdText::default();
    if buf.len() < 4 {
        return out;
    }
    let len = (u16::from_be_bytes([buf[0], buf[1]]) as usize + 2).min(buf.len());
    let packs: Vec<&[u8]> = buf[4..len.max(4)].chunks_exact(18).collect();
    for (kind, target) in [(0x80u8, &mut out.titles), (0x81u8, &mut out.artists)] {
        let mut track: Option<u32> = None;
        let mut cur: Vec<u8> = Vec::new();
        for p in packs.iter().filter(|p| p[0] == kind) {
            let block = (p[3] >> 4) & 0x07;
            if block != 0 || p[3] & 0x80 != 0 {
                continue; // só o primeiro idioma e texto de un byte
            }
            if track.is_none() {
                track = Some((p[1] & 0x7F) as u32);
            }
            for &b in &p[4..16] {
                if b == 0 {
                    if let Some(t) = track {
                        let s = decode(&cur);
                        if !s.is_empty() {
                            target.insert(t, s);
                        }
                        track = Some(t + 1);
                    }
                    cur.clear();
                } else {
                    cur.push(b);
                }
            }
        }
    }
    // Un «\t» quere dicir «igual ca a pista anterior».
    for map in [&mut out.titles, &mut out.artists] {
        let keys: Vec<u32> = map.keys().copied().collect();
        for k in keys {
            if map.get(&k).map(|v| v == "\t").unwrap_or(false) {
                let prev = map.get(&k.saturating_sub(1)).cloned().unwrap_or_default();
                map.insert(k, prev);
            }
        }
    }
    out
}

/// O texto do CD-Text é ISO 8859-1 (ou UTF-8 se encaixa).
fn decode(b: &[u8]) -> String {
    match std::str::from_utf8(b) {
        Ok(s) => s.trim().to_string(),
        Err(_) => b.iter().map(|&c| c as char).collect::<String>().trim().to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toc_bytes(entries: &[(u8, u8, u32)]) -> Vec<u8> {
        // (control, número, lba absoluto con 150 de máis)
        let mut b = vec![0, 0, 1, entries.len() as u8 - 1];
        for &(control, number, frames) in entries {
            let (m, s, f) = (frames / (60 * 75), (frames / 75) % 60, frames % 75);
            b.extend_from_slice(&[0, control, number, 0, 0, m as u8, s as u8, f as u8]);
        }
        let len = (b.len() - 2) as u16;
        b[0..2].copy_from_slice(&len.to_be_bytes());
        b
    }

    /// Un índice real de 11 pistas.
    fn example() -> Toc {
        let offsets = [150u32, 44942, 61305, 72755, 96360, 130485, 147315, 164275, 190702, 205412, 220437];
        let mut e: Vec<(u8, u8, u32)> = offsets.iter().enumerate().map(|(i, o)| (0x00, i as u8 + 1, *o)).collect();
        e.push((0x00, 0xAA, 242457));
        parse_toc(&toc_bytes(&e)).unwrap()
    }

    #[test]
    fn le_o_toc_e_calcula_as_duracions() {
        let t = example();
        assert_eq!(t.tracks.len(), 11);
        assert_eq!(t.tracks[0].lba, 0);
        assert_eq!(t.leadout, 242457 - 150);
        assert_eq!(t.sectors_of(0), 44942 - 150);
        assert_eq!(t.sectors_of(10), 242457 - 220437);
    }

    #[test]
    fn identificador_de_musicbrainz() {
        // Comprobado contra MusicBrainz: este índice (11 pistas, 242457 sectores) existe con este identificador.
        assert_eq!(example().musicbrainz_id().as_deref(), Some("lSOVc5h6IXSuzcamJS1Gp4_tRuA-"));
        assert_eq!(example().musicbrainz_toc().as_deref(), Some("1+11+242457+150+44942+61305+72755+96360+130485+147315+164275+190702+205412+220437"));
    }

    #[test]
    fn datos_despois_do_audio_non_contan() {
        let e = [(0x00u8, 1u8, 150u32), (0x00, 2, 20000), (0x04, 3, 20000 + 11400 + 5000), (0x00, 0xAA, 60000)];
        let t = parse_toc(&toc_bytes(&e)).unwrap();
        assert!(!t.tracks[2].audio);
        assert_eq!(t.audio_leadout(), 20000 + 5000 - 150);
        assert_eq!(t.sectors_of(1), 5000);
        assert_eq!(t.audio_tracks().len(), 2);
    }

    #[test]
    fn toc_roto_non_se_le() {
        assert!(parse_toc(&[0, 2, 1, 1]).is_none());
        assert!(parse_toc(&[]).is_none());
    }

    #[test]
    fn cd_text() {
        // Títulos: disco «Alfa», pista 1 «Beta». Un paquete leva 12 bytes de texto.
        let pack = |kind: u8, track: u8, seq: u8, text: &[u8]| {
            let mut p = vec![kind, track, seq, 0];
            let mut t = text.to_vec();
            t.resize(12, 0);
            p.extend(t);
            p.extend([0, 0]);
            p
        };
        let mut data = vec![0u8, 0, 0, 0];
        data.extend(pack(0x80, 0, 0, b"Alfa\0Beta\0Ga"));
        data.extend(pack(0x80, 2, 1, b"ma\0"));
        data.extend(pack(0x81, 0, 2, b"Eu\0Tu\0"));
        let len = (data.len() - 2) as u16;
        data[0..2].copy_from_slice(&len.to_be_bytes());
        let t = parse_cdtext(&data);
        assert_eq!(t.titles.get(&0).map(String::as_str), Some("Alfa"));
        assert_eq!(t.titles.get(&1).map(String::as_str), Some("Beta"));
        assert_eq!(t.titles.get(&2).map(String::as_str), Some("Gama"));
        assert_eq!(t.artists.get(&0).map(String::as_str), Some("Eu"));
        assert_eq!(t.artists.get(&1).map(String::as_str), Some("Tu"));
    }
}
