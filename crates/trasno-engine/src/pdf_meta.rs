//! Metadatos dun PDF: o diccionario `Info` (formato clásico), o paquete XMP (`/Metadata`, o que escriben Canva, Acrobat ou Word)
//! e o idioma do catálogo (`/Lang`). Cada sitio garda o seu propio valor e os lectores non sempre miran o mesmo.
//! Sempre se escribe un ficheiro novo, de forma atómica, e nunca se toca o orixinal.

use crate::error::{EngineError, Result};
use crate::integrity::ensure_distinct;
use crate::pdf::{load, save_atomically};
use lopdf::{dictionary, Dictionary, Document, Object, Stream, StringFormat};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

fn lerr(e: lopdf::Error) -> EngineError {
    EngineError::Pdf(e.to_string())
}

/// Datos editables dun PDF. Os baleiros quitan o dato.
#[derive(Debug, Clone, Default, PartialEq, Deserialize, Serialize)]
pub struct PdfMeta {
    // diccionario Info
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    pub creator: String,
    pub producer: String,
    // catálogo
    pub language: String,
    // XMP
    pub xmp_title: String,
    pub xmp_author: String,
    pub xmp_description: String,
    pub xmp_language: String,
    pub xmp_keywords: String,
    /// Só lectura: datas do documento («2026-07-18 21:33»).
    #[serde(default)]
    pub created: String,
    #[serde(default)]
    pub modified: String,
    /// Só lectura: o PDF leva paquete XMP.
    #[serde(default)]
    pub has_xmp: bool,
}

// ---------------------------------------------------------------- texto PDF

fn text_of(o: &Object) -> Option<String> {
    match o {
        Object::String(b, _) => {
            if b.starts_with(&[0xFE, 0xFF]) {
                let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                Some(String::from_utf16_lossy(&u))
            } else if b.starts_with(&[0xEF, 0xBB, 0xBF]) {
                Some(String::from_utf8_lossy(&b[3..]).to_string())
            } else {
                Some(b.iter().map(|c| *c as char).collect())
            }
        }
        Object::Name(n) => Some(String::from_utf8_lossy(n).to_string()),
        _ => None,
    }
}

/// ASCII tal cal; con calquera outro carácter, UTF-16BE con marca de orde.
fn pdf_string(s: &str) -> Object {
    if s.is_ascii() {
        Object::String(s.as_bytes().to_vec(), StringFormat::Literal)
    } else {
        let mut b = vec![0xFE, 0xFF];
        for u in s.encode_utf16() {
            b.extend_from_slice(&u.to_be_bytes());
        }
        Object::String(b, StringFormat::Hexadecimal)
    }
}

/// `D:20260718213334Z` → `2026-07-18 21:33`.
fn date_text(raw: &str) -> String {
    let d = raw.trim().trim_start_matches("D:");
    let p = |a: usize, b: usize| d.get(a..b).filter(|x| x.chars().all(|c| c.is_ascii_digit()));
    match (p(0, 4), p(4, 6), p(6, 8)) {
        (Some(y), Some(m), Some(day)) => match (p(8, 10), p(10, 12)) {
            (Some(h), Some(mi)) => format!("{y}-{m}-{day} {h}:{mi}"),
            _ => format!("{y}-{m}-{day}"),
        },
        (Some(y), _, _) => y.to_string(),
        _ => raw.to_string(),
    }
}

// ----------------------------------------------------------------- XML (XMP)

fn xml_unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|e| *e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ => ent
                .strip_prefix("#x")
                .and_then(|h| u32::from_str_radix(h, 16).ok())
                .or_else(|| ent.strip_prefix('#').and_then(|d| d.parse().ok()))
                .and_then(char::from_u32),
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// Atributos `nome="valor"` dunha etiqueta de apertura (sen o `<` nin o `>`).
fn attrs_of(tag: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let b = tag.as_bytes();
    let mut i = tag.find(char::is_whitespace).unwrap_or(tag.len());
    while i < b.len() {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        let s = i;
        while i < b.len() && b[i] != b'=' && !(b[i] as char).is_whitespace() && b[i] != b'/' {
            i += 1;
        }
        let name = &tag[s..i];
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        if i < b.len() && b[i] == b'=' {
            i += 1;
            while i < b.len() && (b[i] as char).is_whitespace() {
                i += 1;
            }
            if i < b.len() && (b[i] == b'"' || b[i] == b'\'') {
                let q = b[i];
                i += 1;
                let vs = i;
                while i < b.len() && b[i] != q {
                    i += 1;
                }
                if !name.is_empty() {
                    out.push((name.to_string(), xml_unescape(&tag[vs..i.min(b.len())])));
                }
                i += 1;
            }
        } else if i == s {
            i += 1;
        }
    }
    out
}

/// Apertura de `<rdf:Description ...>`: (inicio do `<`, fin do `>` + 1, etiqueta sen `<` nin `>`).
fn description_open(xmp: &str) -> Option<(usize, usize, String)> {
    let s = xmp.find("<rdf:Description")?;
    let e = s + xmp[s..].find('>')?;
    Some((s, e + 1, xmp[s + 1..e].trim_end_matches('/').to_string()))
}

/// Contido dun elemento `<nome>…</nome>` (primeira aparición): (inicio do elemento, fin, contido).
fn element(xmp: &str, name: &str) -> Option<(usize, usize, String)> {
    let open = format!("<{name}");
    let mut from = 0;
    while let Some(rel) = xmp[from..].find(&open) {
        let s = from + rel;
        let after = xmp[s + open.len()..].chars().next()?;
        if after == '>' || after == ' ' || after == '/' || after.is_whitespace() {
            let gt = s + xmp[s..].find('>')?;
            if xmp[..gt].ends_with('/') {
                return Some((s, gt + 1, String::new()));
            }
            let close = format!("</{name}>");
            let ce = gt + 1 + xmp[gt + 1..].find(&close)?;
            return Some((s, ce + close.len(), xmp[gt + 1..ce].to_string()));
        }
        from = s + open.len();
    }
    None
}

/// Textos dos `<rdf:li>` dun contido (o de `x-default` primeiro, se hai varios idiomas).
fn list_items(inner: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut rest = inner;
    while let Some(i) = rest.find("<rdf:li") {
        let Some(gt) = rest[i..].find('>') else { break };
        let tag = &rest[i + 1..i + gt];
        let lang = attrs_of(tag).into_iter().find(|(k, _)| k == "xml:lang").map(|(_, v)| v).unwrap_or_default();
        if tag.ends_with('/') {
            rest = &rest[i + gt + 1..];
            continue;
        }
        let from = i + gt + 1;
        let Some(end) = rest[from..].find("</rdf:li>") else { break };
        out.push((lang, xml_unescape(rest[from..from + end].trim())));
        rest = &rest[from + end + 9..];
    }
    out
}

/// Valor dunha propiedade, como atributo da descrición ou como elemento fillo (con `rdf:li` ou texto).
fn xmp_value(xmp: &str, prop: &str) -> String {
    if let Some((_, _, tag)) = description_open(xmp) {
        if let Some((_, v)) = attrs_of(&tag).into_iter().find(|(k, _)| k == prop) {
            return v;
        }
    }
    let Some((_, _, inner)) = element(xmp, prop) else { return String::new() };
    let items = list_items(&inner);
    if items.is_empty() {
        return xml_unescape(inner.trim());
    }
    if items.len() > 1 && inner.contains("<rdf:Alt") {
        if let Some((_, v)) = items.iter().find(|(l, _)| l == "x-default") {
            return v.clone();
        }
    }
    if inner.contains("<rdf:Alt") {
        return items[0].1.clone();
    }
    items.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(", ")
}

/// Todas as propiedades sinxelas do paquete (para a vista completa): `[nome, valor]`.
pub fn xmp_properties(xmp: &str) -> Vec<[String; 2]> {
    let mut out = Vec::new();
    let Some((_, end, tag)) = description_open(xmp) else { return out };
    for (k, v) in attrs_of(&tag) {
        if k.starts_with("xmlns") || k == "rdf:about" {
            continue;
        }
        out.push([k, v]);
    }
    let close = xmp[end..].find("</rdf:Description>").map(|i| end + i).unwrap_or(xmp.len());
    let body = &xmp[end..close];
    let mut i = 0;
    while let Some(rel) = body[i..].find('<') {
        let s = i + rel;
        if body[s..].starts_with("</") || body[s..].starts_with("<?") || body[s..].starts_with("<!") {
            i = s + 1;
            continue;
        }
        let Some(gt) = body[s..].find('>') else { break };
        let tag = body[s + 1..s + gt].trim_end_matches('/').to_string();
        let name = tag.split_whitespace().next().unwrap_or("").to_string();
        if name.is_empty() || name.starts_with("rdf:") {
            i = s + gt + 1;
            continue;
        }
        let self_closing = body[s..s + gt].ends_with('/');
        if self_closing {
            i = s + gt + 1;
            continue;
        }
        let close_tag = format!("</{name}>");
        let Some(ce) = body[s + gt + 1..].find(&close_tag) else {
            i = s + gt + 1;
            continue;
        };
        let inner = &body[s + gt + 1..s + gt + 1 + ce];
        let items = list_items(inner);
        let value = if items.is_empty() {
            xml_unescape(inner.trim())
        } else if inner.contains("<rdf:Alt") {
            items.iter().map(|(l, v)| if l.is_empty() || l == "x-default" { v.clone() } else { format!("{v} [{l}]") }).collect::<Vec<_>>().join(" · ")
        } else {
            items.iter().map(|(_, v)| v.as_str()).collect::<Vec<_>>().join(", ")
        };
        if !value.trim().is_empty() {
            out.push([name, value]);
        }
        i = s + gt + 1 + ce + close_tag.len();
    }
    out
}

const NS_DC: &str = "http://purl.org/dc/elements/1.1/";
const NS_PDF: &str = "http://ns.adobe.com/pdf/1.3/";

/// Quita a propiedade (atributo ou elemento).
fn xmp_remove(xmp: &mut String, prop: &str) {
    if let Some((s, e, tag)) = description_open(xmp) {
        if let Some((_, _)) = attrs_of(&tag).into_iter().find(|(k, _)| k == prop) {
            // quita ` prop="…"` da apertura
            let open = &xmp[s..e];
            if let Some(a) = open.find(&format!("{prop}=")) {
                let q = open.as_bytes()[a + prop.len() + 1] as char;
                if let Some(z) = open[a + prop.len() + 2..].find(q) {
                    let mut from = a;
                    while from > 0 && open.as_bytes()[from - 1].is_ascii_whitespace() {
                        from -= 1;
                    }
                    let to = a + prop.len() + 2 + z + 1;
                    xmp.replace_range(s + from..s + to, "");
                }
            }
        }
    }
    while let Some((s, e, _)) = element(xmp, prop) {
        xmp.replace_range(s..e, "");
    }
}

fn ensure_ns(xmp: &mut String, prefix: &str, uri: &str) {
    if xmp.contains(&format!("xmlns:{prefix}=")) {
        return;
    }
    if let Some((s, _, tag)) = description_open(xmp) {
        let at = s + 1 + tag.find(char::is_whitespace).unwrap_or(tag.len());
        xmp.insert_str(at, &format!(" xmlns:{prefix}=\"{uri}\""));
    }
}

/// Escribe a propiedade como elemento novo antes de pechar a descrición (despois de quitar a vella).
fn xmp_put(xmp: &mut String, prop: &str, xml: &str) {
    xmp_remove(xmp, prop);
    // Se a descrición se abre e se pecha na mesma etiqueta (`<rdf:Description …/>`), ábrese.
    if let Some((s, e, _)) = description_open(xmp) {
        if xmp[s..e].ends_with("/>") {
            xmp.replace_range(e - 2..e, ">");
            xmp.insert_str(e - 1, "</rdf:Description>");
        }
    }
    let at = xmp.find("</rdf:Description>").unwrap_or(xmp.len());
    xmp.insert_str(at, &format!("{xml}\n"));
}

#[derive(Clone, Copy)]
enum Kind {
    Alt,
    Seq,
    Bag,
    Text,
}

fn xmp_set(xmp: &mut String, prop: &str, value: &str, kind: Kind) {
    let value = value.trim();
    if xmp_value(xmp, prop) == value {
        return;
    }
    if value.is_empty() {
        xmp_remove(xmp, prop);
        return;
    }
    let (prefix, uri) = if prop.starts_with("dc:") { ("dc", NS_DC) } else { ("pdf", NS_PDF) };
    ensure_ns(xmp, prefix, uri);
    let xml = match kind {
        Kind::Alt => format!("<{prop}><rdf:Alt><rdf:li xml:lang=\"x-default\">{}</rdf:li></rdf:Alt></{prop}>", xml_escape(value)),
        Kind::Seq | Kind::Bag => {
            let tag = if matches!(kind, Kind::Seq) { "Seq" } else { "Bag" };
            let items: String = value.split([';', ',']).map(str::trim).filter(|x| !x.is_empty()).map(|x| format!("<rdf:li>{}</rdf:li>", xml_escape(x))).collect();
            format!("<{prop}><rdf:{tag}>{items}</rdf:{tag}></{prop}>")
        }
        Kind::Text => format!("<{prop}>{}</{prop}>", xml_escape(value)),
    };
    xmp_put(xmp, prop, &xml);
}

fn new_xmp() -> String {
    "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\"></rdf:Description></rdf:RDF></x:xmpmeta>\n<?xpacket end=\"w\"?>".to_string()
}

// ---------------------------------------------------------------- documento

fn info_dict(doc: &Document) -> Option<Dictionary> {
    let o = doc.trailer.get(b"Info").ok()?;
    match o {
        Object::Reference(id) => doc.get_dictionary(*id).ok().cloned(),
        Object::Dictionary(d) => Some(d.clone()),
        _ => None,
    }
}

fn xmp_text(doc: &Document) -> Option<String> {
    let c = doc.catalog().ok()?;
    let id = c.get(b"Metadata").ok()?.as_reference().ok()?;
    let Object::Stream(s) = doc.get_object(id).ok()? else { return None };
    let bytes = s.decompressed_content().unwrap_or_else(|_| s.content.clone());
    Some(String::from_utf8_lossy(&bytes).to_string())
}

fn catalog_lang(doc: &Document) -> String {
    doc.catalog().ok().and_then(|c| c.get(b"Lang").ok()).and_then(text_of).unwrap_or_default()
}

/// Texto completo do paquete XMP (para a vista de información), se o PDF ten.
pub fn read_xmp(path: &Path) -> Option<String> {
    let doc = load(path).ok()?;
    xmp_text(&doc)
}

pub fn read_meta(path: &Path) -> Result<PdfMeta> {
    let doc = load(path)?;
    if doc.is_encrypted() {
        return Err(EngineError::Pdf("O PDF está protexido con contrasinal: quítalle a protección antes.".into()));
    }
    Ok(meta_of(&doc))
}

pub(crate) fn meta_of(doc: &Document) -> PdfMeta {
    let mut m = PdfMeta::default();
    if let Some(info) = info_dict(doc) {
        let get = |k: &[u8]| info.get(k).ok().and_then(|o| match o {
            Object::Reference(id) => doc.get_object(*id).ok().and_then(text_of),
            _ => text_of(o),
        });
        m.title = get(b"Title").unwrap_or_default();
        m.author = get(b"Author").unwrap_or_default();
        m.subject = get(b"Subject").unwrap_or_default();
        m.keywords = get(b"Keywords").unwrap_or_default();
        m.creator = get(b"Creator").unwrap_or_default();
        m.producer = get(b"Producer").unwrap_or_default();
        m.created = get(b"CreationDate").map(|d| date_text(&d)).unwrap_or_default();
        m.modified = get(b"ModDate").map(|d| date_text(&d)).unwrap_or_default();
    }
    m.language = catalog_lang(doc);
    if let Some(x) = xmp_text(doc) {
        m.has_xmp = true;
        m.xmp_title = xmp_value(&x, "dc:title");
        m.xmp_author = xmp_value(&x, "dc:creator");
        m.xmp_description = xmp_value(&x, "dc:description");
        m.xmp_language = xmp_value(&x, "dc:language");
        m.xmp_keywords = xmp_value(&x, "pdf:Keywords");
        if m.created.is_empty() {
            m.created = xmp_value(&x, "xmp:CreateDate").replace('T', " ").chars().take(16).collect();
        }
        if m.modified.is_empty() {
            m.modified = xmp_value(&x, "xmp:ModifyDate").replace('T', " ").chars().take(16).collect();
        }
    }
    m
}

/// Garda os datos nun ficheiro novo. Só se tocan os que cambiaron: o resto do PDF e do XMP queda como estaba.
pub fn write_meta(input: &Path, output: &Path, overwrite: bool, new: &PdfMeta) -> Result<PathBuf> {
    ensure_distinct(&[input], output)?;
    let mut doc = load(input)?;
    if doc.is_encrypted() {
        return Err(EngineError::Pdf("O PDF está protexido con contrasinal: quítalle a protección antes.".into()));
    }
    let old = meta_of(&doc);

    // Info
    let fields: [(&[u8], &String, &String); 6] = [
        (b"Title", &old.title, &new.title),
        (b"Author", &old.author, &new.author),
        (b"Subject", &old.subject, &new.subject),
        (b"Keywords", &old.keywords, &new.keywords),
        (b"Creator", &old.creator, &new.creator),
        (b"Producer", &old.producer, &new.producer),
    ];
    if fields.iter().any(|(_, o, n)| o.trim() != n.trim()) {
        let id = match doc.trailer.get(b"Info").ok() {
            Some(Object::Reference(id)) => Some(*id),
            _ => None,
        };
        let mut dict = info_dict(&doc).unwrap_or_default();
        for (k, o, n) in fields {
            if o.trim() == n.trim() {
                continue;
            }
            if n.trim().is_empty() {
                dict.remove(k);
            } else {
                dict.set(k.to_vec(), pdf_string(n.trim()));
            }
        }
        match id {
            Some(id) => {
                doc.objects.insert(id, Object::Dictionary(dict));
            }
            None => {
                let nid = doc.add_object(dict);
                doc.trailer.set("Info", Object::Reference(nid));
            }
        }
    }

    // Idioma do catálogo
    if old.language.trim() != new.language.trim() {
        let c = doc.catalog_mut().map_err(lerr)?;
        if new.language.trim().is_empty() {
            c.remove(b"Lang");
        } else {
            c.set("Lang", Object::String(new.language.trim().as_bytes().to_vec(), StringFormat::Literal));
        }
    }

    // XMP
    let xmp_changed = old.xmp_title.trim() != new.xmp_title.trim()
        || old.xmp_author.trim() != new.xmp_author.trim()
        || old.xmp_description.trim() != new.xmp_description.trim()
        || old.xmp_language.trim() != new.xmp_language.trim()
        || old.xmp_keywords.trim() != new.xmp_keywords.trim();
    if xmp_changed {
        let existing = xmp_text(&doc);
        let mut x = existing.clone().unwrap_or_else(new_xmp);
        xmp_set(&mut x, "dc:title", &new.xmp_title, Kind::Alt);
        xmp_set(&mut x, "dc:description", &new.xmp_description, Kind::Alt);
        xmp_set(&mut x, "dc:creator", &new.xmp_author, Kind::Seq);
        xmp_set(&mut x, "dc:language", &new.xmp_language, Kind::Bag);
        xmp_set(&mut x, "pdf:Keywords", &new.xmp_keywords, Kind::Text);
        let dict = dictionary! { "Type" => "Metadata", "Subtype" => "XML" };
        let stream = Stream::new(dict, x.into_bytes());
        let meta_id = doc.catalog().ok().and_then(|c| c.get(b"Metadata").ok()).and_then(|o| o.as_reference().ok());
        match meta_id {
            Some(id) => {
                doc.objects.insert(id, Object::Stream(stream));
            }
            None => {
                let nid = doc.add_object(stream);
                doc.catalog_mut().map_err(lerr)?.set("Metadata", Object::Reference(nid));
            }
        }
    }

    save_atomically(&mut doc, output, overwrite)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CANVA: &str = "<?xpacket begin=\"\u{feff}\" id=\"W5M0MpCehiHzreSzNTczkc9d\"?>\n<rdf:RDF xmlns:rdf=\"http://www.w3.org/1999/02/22-rdf-syntax-ns#\"><rdf:Description rdf:about=\"\" xmlns:dc=\"http://purl.org/dc/elements/1.1/\" xmlns:pdf=\"http://ns.adobe.com/pdf/1.3/\" xmlns:xmp=\"http://ns.adobe.com/xap/1.0/\" dc:language=\"es-ES\" dc:format=\"application/pdf\" pdf:Producer=\"Canva\" pdf:Keywords=\"DAG0092fnb4,BAE_YA5AiEI\" xmp:CreatorTool=\"Canva\" xmp:CreateDate=\"2026-07-18T21:33:34.582Z\"><dc:title><rdf:Alt><rdf:li xml:lang=\"x-default\">CV (en) - jul26</rdf:li><rdf:li xml:lang=\"es-ES\">CV (en) - jul26</rdf:li></rdf:Alt></dc:title><dc:creator><rdf:Seq><rdf:li>Mario Villanueva Torres</rdf:li></rdf:Seq></dc:creator></rdf:Description></rdf:RDF>\n<?xpacket end=\"w\"?>";

    #[test]
    fn le_o_xmp_de_canva() {
        assert_eq!(xmp_value(CANVA, "dc:title"), "CV (en) - jul26");
        assert_eq!(xmp_value(CANVA, "dc:language"), "es-ES");
        assert_eq!(xmp_value(CANVA, "dc:creator"), "Mario Villanueva Torres");
        assert_eq!(xmp_value(CANVA, "pdf:Keywords"), "DAG0092fnb4,BAE_YA5AiEI");
        assert_eq!(xmp_value(CANVA, "dc:description"), "");
        let all = xmp_properties(CANVA);
        let names: Vec<_> = all.iter().map(|p| p[0].as_str()).collect();
        assert!(names.contains(&"dc:language") && names.contains(&"xmp:CreatorTool") && names.contains(&"dc:title") && names.contains(&"dc:creator"), "{names:?}");
        assert!(!names.iter().any(|n| n.starts_with("xmlns")));
    }

    #[test]
    fn cambia_o_idioma_atributo_e_o_titulo_sen_perder_o_resto() {
        let mut x = CANVA.to_string();
        xmp_set(&mut x, "dc:language", "en-GB", Kind::Bag);
        xmp_set(&mut x, "dc:title", "CV (en) - xul26 & máis", Kind::Alt);
        assert_eq!(xmp_value(&x, "dc:language"), "en-GB");
        assert_eq!(xmp_value(&x, "dc:title"), "CV (en) - xul26 & máis");
        assert!(x.contains("pdf:Producer=\"Canva\"") && x.contains("xmp:CreatorTool=\"Canva\"") && x.contains("Mario Villanueva Torres"));
        assert!(!x.contains("es-ES"), "{x}");
        assert!(x.contains("&amp;"));
    }

    #[test]
    fn quita_e_engade_propiedades() {
        let mut x = CANVA.to_string();
        xmp_set(&mut x, "dc:language", "", Kind::Bag);
        xmp_set(&mut x, "pdf:Keywords", "", Kind::Text);
        assert_eq!(xmp_value(&x, "dc:language"), "");
        assert_eq!(xmp_value(&x, "pdf:Keywords"), "");
        xmp_set(&mut x, "dc:description", "Currículo en inglés", Kind::Alt);
        assert_eq!(xmp_value(&x, "dc:description"), "Currículo en inglés");
        xmp_set(&mut x, "dc:creator", "Ana; Luís", Kind::Seq);
        assert_eq!(xmp_value(&x, "dc:creator"), "Ana, Luís");
        // xmp ben formado: abrir e pechar a descrición unha soa vez
        assert_eq!(x.matches("</rdf:Description>").count(), 1);
    }

    #[test]
    fn crea_xmp_novo_e_descricion_pechada() {
        let mut x = new_xmp();
        xmp_set(&mut x, "dc:language", "gl-ES", Kind::Bag);
        xmp_set(&mut x, "dc:title", "Proba", Kind::Alt);
        assert_eq!(xmp_value(&x, "dc:language"), "gl-ES");
        assert_eq!(xmp_value(&x, "dc:title"), "Proba");
        assert!(x.contains("xmlns:dc="));
        let mut y = "<x:xmpmeta xmlns:x=\"adobe:ns:meta/\"><rdf:RDF xmlns:rdf=\"r\"><rdf:Description rdf:about=\"\"/></rdf:RDF></x:xmpmeta>".to_string();
        xmp_set(&mut y, "dc:title", "Z", Kind::Alt);
        assert_eq!(xmp_value(&y, "dc:title"), "Z");
        assert!(y.contains("</rdf:Description>"));
    }

    #[test]
    fn datas_e_texto() {
        assert_eq!(date_text("D:20260718213334Z"), "2026-07-18 21:33");
        assert_eq!(date_text("D:2026"), "2026");
        assert_eq!(xml_unescape("a &amp; b &lt;c&gt; &#233; &#xE9;"), "a & b <c> é é");
        let o = pdf_string("Currículo");
        assert_eq!(text_of(&o).unwrap(), "Currículo");
        assert_eq!(text_of(&pdf_string("ASCII")).unwrap(), "ASCII");
    }

    #[test]
    fn escribe_e_le_un_pdf_de_verdade() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("a.txt");
        std::fs::write(&txt, "ola").unwrap();
        let pdf = dir.path().join("a.pdf");
        crate::pdf::text_to_pdf(&txt, &pdf, false).unwrap();
        let before = read_meta(&pdf).unwrap();
        let mut m = before.clone();
        m.title = "Título do currículo".into();
        m.author = "Mario".into();
        m.language = "en-GB".into();
        m.xmp_title = "CV (en) - xul26".into();
        m.xmp_language = "en-GB".into();
        let out = dir.path().join("b.pdf");
        write_meta(&pdf, &out, false, &m).unwrap();
        let r = read_meta(&out).unwrap();
        assert_eq!(r.title, "Título do currículo");
        assert_eq!(r.author, "Mario");
        assert_eq!(r.language, "en-GB");
        assert_eq!(r.xmp_title, "CV (en) - xul26");
        assert_eq!(r.xmp_language, "en-GB");
        assert!(r.has_xmp);
        // outro cambio sobre o resultado: só cambia o que se toca
        let mut m2 = r.clone();
        m2.xmp_language = String::new();
        m2.title = String::new();
        let out2 = dir.path().join("c.pdf");
        write_meta(&out, &out2, false, &m2).unwrap();
        let r2 = read_meta(&out2).unwrap();
        assert_eq!(r2.title, "");
        assert_eq!(r2.xmp_language, "");
        assert_eq!(r2.xmp_title, "CV (en) - xul26");
        assert_eq!(r2.author, "Mario");
        // o orixinal non se toca e nunca se pisa
        assert_eq!(read_meta(&pdf).unwrap().title, before.title);
        assert!(write_meta(&pdf, &out, false, &m).is_err());
        assert!(write_meta(&pdf, &pdf, true, &m).is_err());
    }
}
