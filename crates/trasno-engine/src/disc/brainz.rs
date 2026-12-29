//! Nomes das pistas dun CD en MusicBrainz. Só se chama cando a persoa o pide, e só sae o identificador do disco (un resumo do seu
//! índice): nada do equipo nin dos ficheiros.

use crate::error::{EngineError, Result};
use serde::Serialize;
use serde_json::Value;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Serialize)]
pub struct BrainzTrack {
    pub number: u32,
    pub title: String,
    pub artist: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Release {
    pub id: String,
    pub album: String,
    pub artist: String,
    pub year: Option<u32>,
    pub tracks: Vec<BrainzTrack>,
    /// Se a base de datos de portadas ten unha para esta edición.
    pub has_cover: bool,
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .user_agent(concat!("ArquivosDoTrasno/", env!("CARGO_PKG_VERSION")))
        .timeout_connect(Duration::from_secs(12))
        .timeout_read(Duration::from_secs(25))
        .redirects(5)
        .build()
}

fn credit(v: &Value) -> String {
    v.as_array()
        .map(|a| a.iter().map(|c| format!("{}{}", c["name"].as_str().unwrap_or(""), c["joinphrase"].as_str().unwrap_or(""))).collect::<String>())
        .unwrap_or_default()
}

/// Le a resposta de MusicBrainz: as edicións e, de cada unha, o medio que coincide co disco.
pub fn parse(json: &Value, disc_id: &str) -> Vec<Release> {
    let mut out = Vec::new();
    for r in json["releases"].as_array().into_iter().flatten() {
        let media = r["media"].as_array().cloned().unwrap_or_default();
        let medium = media
            .iter()
            .find(|m| m["discs"].as_array().map(|d| d.iter().any(|x| x["id"].as_str() == Some(disc_id))).unwrap_or(false))
            .or_else(|| media.first());
        let Some(medium) = medium else { continue };
        let tracks: Vec<BrainzTrack> = medium["tracks"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|t| BrainzTrack {
                number: t["position"].as_u64().unwrap_or(0) as u32,
                title: t["title"].as_str().unwrap_or("").to_string(),
                artist: credit(&t["artist-credit"]),
            })
            .collect();
        if tracks.is_empty() {
            continue;
        }
        out.push(Release {
            id: r["id"].as_str().unwrap_or("").to_string(),
            album: r["title"].as_str().unwrap_or("").to_string(),
            artist: credit(&r["artist-credit"]),
            year: r["date"].as_str().and_then(|d| d.get(..4)).and_then(|y| y.parse().ok()),
            tracks,
            has_cover: r["cover-art-archive"]["front"].as_bool().unwrap_or(false),
        });
    }
    out
}

fn get_json(a: &ureq::Agent, url: &str) -> Result<Option<Value>> {
    match a.get(url).call() {
        Ok(r) => Ok(Some(r.into_json().map_err(EngineError::Io)?)),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(EngineError::Disc { code: "unreadable", detail: format!("sen conexión con MusicBrainz ({e})") }),
    }
}

/// Busca o disco por identificador e, se non o coñecen, polo seu índice (coincidencia aproximada).
pub fn lookup(disc_id: &str, toc: &str) -> Result<Vec<Release>> {
    if disc_id.is_empty() || !disc_id.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
        return Ok(Vec::new());
    }
    let a = agent();
    let url = format!("https://musicbrainz.org/ws/2/discid/{disc_id}?fmt=json&inc=artist-credits+recordings");
    if let Some(j) = get_json(&a, &url)? {
        let found = parse(&j, disc_id);
        if !found.is_empty() {
            return Ok(found);
        }
    }
    if toc.chars().all(|c| c.is_ascii_digit() || c == '+') && !toc.is_empty() {
        let url = format!("https://musicbrainz.org/ws/2/discid/-?toc={toc}&cdstubs=no&fmt=json&inc=artist-credits+recordings");
        if let Some(j) = get_json(&a, &url)? {
            return Ok(parse(&j, disc_id));
        }
    }
    Ok(Vec::new())
}

/// Descarga a portada dunha edición a un ficheiro temporal.
pub fn cover(release_id: &str) -> Result<PathBuf> {
    if release_id.is_empty() || !release_id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') {
        return Err(EngineError::Disc { code: "unreadable", detail: "identificador de edición inválido".into() });
    }
    let url = format!("https://coverartarchive.org/release/{release_id}/front-500");
    let r = agent().get(&url).call().map_err(|e| EngineError::Disc { code: "unreadable", detail: format!("sen portada ({e})") })?;
    let mut bytes = Vec::new();
    std::io::Read::read_to_end(&mut std::io::Read::take(r.into_reader(), 8 * 1024 * 1024), &mut bytes).map_err(EngineError::Io)?;
    if bytes.len() < 100 {
        return Err(EngineError::Disc { code: "unreadable", detail: "portada baleira".into() });
    }
    let path = std::env::temp_dir().join(format!("arquivos-do-trasno-portada-{release_id}.jpg"));
    std::fs::write(&path, bytes).map_err(EngineError::Io)?;
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn le_a_resposta() {
        let j = json!({"releases": [{
            "id": "abc", "title": "Disco", "date": "1999-05-01",
            "artist-credit": [{"name": "Grupo", "joinphrase": ""}],
            "cover-art-archive": {"front": true},
            "media": [
                {"discs": [{"id": "outro"}], "tracks": [{"position": 1, "title": "No", "artist-credit": []}]},
                {"discs": [{"id": "meu"}], "tracks": [
                    {"position": 1, "title": "Un", "artist-credit": [{"name": "Eu", "joinphrase": " & "}, {"name": "Ti", "joinphrase": ""}]},
                    {"position": 2, "title": "Dous", "artist-credit": []}
                ]}
            ]
        }]});
        let r = parse(&j, "meu");
        assert_eq!(r.len(), 1);
        assert_eq!(r[0].album, "Disco");
        assert_eq!(r[0].year, Some(1999));
        assert_eq!(r[0].tracks.len(), 2);
        assert_eq!(r[0].tracks[0].artist, "Eu & Ti");
        assert!(r[0].has_cover);
    }

    #[test]
    fn identificadores_estraños_non_saen() {
        assert!(lookup("../x", "1+2").unwrap().is_empty());
        assert!(cover("../x").is_err());
    }
}
