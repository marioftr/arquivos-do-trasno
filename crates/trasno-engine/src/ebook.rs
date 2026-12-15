//! Libros electrónicos: EPUB e FB2.
//!
//! Le a estrutura (metadatos, capítulos, portada), pasa o contido a texto, Markdown ou EPUB e edita os metadatos dun EPUB.
//! Sempre se traballa sobre unha copia: o orixinal non se toca. A app non rexeita ningún libro; se algún capítulo está cifrado, ese capítulo non se pode ler como texto e iso é todo (non se intenta saltar ningunha protección).
//!
//! O contido pásase a un modelo sinxelo (`Book`): capítulos con parágrafos, títulos, listas e citas, co énfase en cursiva e negra.
//! Non leva imaxes nin estilos: o que sae é o texto, ben ordenado.

use crate::error::{EngineError, Result};
use crate::integrity::{ensure_distinct, AtomicOutput};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub const BOOK_EXTS: &[&str] = &["epub", "fb2"];

fn bad<T>(m: &str) -> Result<T> {
    Err(EngineError::Book(m.to_string()))
}

// ------------------------------------------------------------------ XML / HTML mínimo

#[derive(Debug, Clone)]
pub enum Tok {
    Open { name: String, attrs: Vec<(String, String)>, empty: bool },
    Close(String),
    Text(String),
}

fn local(n: &str) -> String {
    n.rsplit(':').next().unwrap_or(n).to_ascii_lowercase()
}

/// Valor dun atributo, polo nome con ou sen prefixo (`epub:type` e `type` son o mesmo).
pub fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs.iter().find(|(k, _)| k == key || k.rsplit(':').next() == Some(key)).map(|(_, v)| v.as_str())
}

fn named_entity(n: &str) -> Option<&'static str> {
    Some(match n {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => "\u{a0}",
        "mdash" => "—",
        "ndash" => "–",
        "hellip" => "…",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "laquo" => "«",
        "raquo" => "»",
        "copy" => "©",
        "reg" => "®",
        "trade" => "™",
        "euro" => "€",
        "bull" => "•",
        "middot" => "·",
        "deg" => "°",
        "times" => "×",
        "shy" => "\u{ad}",
        "iexcl" => "¡",
        "iquest" => "¿",
        _ => return None,
    })
}

pub fn unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        let end = after.find(';').filter(|e| *e <= 10);
        let decoded = end.and_then(|e| {
            let name = &after[..e];
            if let Some(num) = name.strip_prefix('#') {
                let code = if let Some(h) = num.strip_prefix(['x', 'X']) { u32::from_str_radix(h, 16).ok() } else { num.parse::<u32>().ok() };
                code.and_then(char::from_u32).map(|c| c.to_string())
            } else {
                named_entity(name).map(|s| s.to_string())
            }
        });
        match (decoded, end) {
            (Some(d), Some(e)) => {
                out.push_str(&d);
                rest = &after[e + 1..];
            }
            _ => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c if (c as u32) < 0x20 && c != '\n' && c != '\t' => {}
            c => out.push(c),
        }
    }
    out
}

pub fn tokenize(src: &str) -> Vec<Tok> {
    let b = src.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        if b[i] != b'<' {
            let end = src[i..].find('<').map(|p| i + p).unwrap_or(b.len());
            out.push(Tok::Text(src[i..end].to_string()));
            i = end;
            continue;
        }
        let rest = &src[i..];
        if rest.starts_with("<!--") {
            i = rest.find("-->").map(|p| i + p + 3).unwrap_or(b.len());
            continue;
        }
        if let Some(r) = rest.strip_prefix("<![CDATA[") {
            let end = r.find("]]>").unwrap_or(r.len());
            out.push(Tok::Text(escape(&r[..end])));
            i += 9 + end + 3;
            continue;
        }
        if rest.starts_with("<?") || rest.starts_with("<!") {
            i = rest.find('>').map(|p| i + p + 1).unwrap_or(b.len());
            continue;
        }
        // Etiqueta: busca o «>» que non vai entre aspas.
        let mut j = i + 1;
        let mut quote = 0u8;
        while j < b.len() {
            let c = b[j];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                break;
            }
            j += 1;
        }
        let inner = &src[i + 1..j.min(b.len())];
        i = (j + 1).min(b.len());
        if let Some(name) = inner.strip_prefix('/') {
            out.push(Tok::Close(local(name.trim())));
            continue;
        }
        let empty = inner.trim_end().ends_with('/');
        let inner = inner.trim_end().trim_end_matches('/');
        let name_end = inner.find(|c: char| c.is_whitespace()).unwrap_or(inner.len());
        let name = local(&inner[..name_end]);
        if name.is_empty() {
            out.push(Tok::Text("<".to_string()));
            continue;
        }
        out.push(Tok::Open { name, attrs: parse_attrs(&inner[name_end..]), empty });
    }
    out
}

fn parse_attrs(s: &str) -> Vec<(String, String)> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        while i < b.len() && (b[i] as char).is_whitespace() {
            i += 1;
        }
        let start = i;
        while i < b.len() && b[i] != b'=' && !(b[i] as char).is_whitespace() {
            i += 1;
        }
        if start == i {
            break;
        }
        let key = s[start..i].to_ascii_lowercase();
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
                let vs = i + 1;
                let mut e = vs;
                while e < b.len() && b[e] != q {
                    e += 1;
                }
                out.push((key, unescape(&s[vs..e])));
                i = (e + 1).min(b.len());
            } else {
                let vs = i;
                while i < b.len() && !(b[i] as char).is_whitespace() {
                    i += 1;
                }
                out.push((key, unescape(&s[vs..i])));
            }
        } else {
            out.push((key, String::new()));
        }
    }
    out
}

/// Elemento co seu texto (o de todos os descendentes xuntos, xa sen entidades).
#[derive(Debug, Clone)]
pub struct Elem {
    pub attrs: Vec<(String, String)>,
    pub text: String,
}

pub fn elements(toks: &[Tok], name: &str) -> Vec<Elem> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < toks.len() {
        if let Tok::Open { name: n, attrs, empty } = &toks[i] {
            if n == name {
                let mut text = String::new();
                if !*empty {
                    let mut depth = 1;
                    let mut j = i + 1;
                    while j < toks.len() {
                        match &toks[j] {
                            Tok::Open { name: n2, empty: e2, .. } if n2 == name && !*e2 => depth += 1,
                            Tok::Close(n2) if n2 == name => {
                                depth -= 1;
                                if depth == 0 {
                                    break;
                                }
                            }
                            Tok::Text(t) => text.push_str(&unescape(t)),
                            _ => {}
                        }
                        j += 1;
                    }
                }
                out.push(Elem { attrs: attrs.clone(), text });
            }
        }
        i += 1;
    }
    out
}

fn first_text(toks: &[Tok], name: &str) -> String {
    elements(toks, name).first().map(|e| clean(&e.text)).unwrap_or_default()
}

fn clean(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Texto sen as etiquetas HTML (as descricións levan, ás veces, HTML escapado).
fn strip_html(s: &str) -> String {
    let toks = tokenize(s);
    let mut out = String::new();
    for t in &toks {
        match t {
            Tok::Text(x) => out.push_str(&unescape(x)),
            Tok::Open { name, .. } | Tok::Close(name) if matches!(name.as_str(), "p" | "br" | "div" | "li") => out.push(' '),
            _ => {}
        }
    }
    clean(&out)
}

// ------------------------------------------------------------------ paquete ZIP

pub(crate) type Zip = zip::ZipArchive<std::fs::File>;

/// O máis que se le dunha entrada dun paquete (un capítulo ou unha imaxe de 512 MB xa non é un libro normal).
pub const MAX_ENTRY: u64 = 512 << 20;

pub(crate) fn open_zip(path: &Path) -> Result<Zip> {
    if !path.is_file() {
        return Err(EngineError::InputNotFound(path.to_path_buf()));
    }
    zip::ZipArchive::new(std::fs::File::open(path)?).map_err(|_| EngineError::Book("O ficheiro non é un paquete válido: está estragado ou non é do formato que di a extensión.".into()))
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Some(v) = s.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(h, 16).ok()) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Ruta dentro do paquete dun enlace relativo ao cartafol `dir` (sen fragmento nin parámetros).
pub fn resolve(dir: &str, href: &str) -> String {
    let href = href.split(['#', '?']).next().unwrap_or("");
    let href = percent_decode(href);
    let mut parts: Vec<&str> = if href.starts_with('/') { Vec::new() } else { dir.split('/').filter(|p| !p.is_empty()).collect() };
    for p in href.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/")
}

fn dir_of(path: &str) -> String {
    path.rsplit_once('/').map(|(d, _)| d.to_string()).unwrap_or_default()
}

pub(crate) fn read_entry(z: &mut Zip, name: &str) -> Option<Vec<u8>> {
    let real = if z.by_name(name).is_ok() {
        name.to_string()
    } else {
        let low = name.to_lowercase();
        z.file_names().find(|n| n.to_lowercase() == low)?.to_string()
    };
    let f = z.by_name(&real).ok()?;
    // O tamaño que di o paquete non se fía (podería pedir moita memoria): límite á lectura.
    let mut buf = Vec::with_capacity((f.size() as usize).min(64 << 20));
    f.take(MAX_ENTRY).read_to_end(&mut buf).ok()?;
    Some(buf)
}

pub(crate) fn read_text(z: &mut Zip, name: &str) -> Option<String> {
    let b = read_entry(z, name)?;
    Some(decode_xml(&b))
}

/// XML en UTF-8 ou noutra codificación declarada na cabeceira (FB2 antigos van en windows-1251).
pub fn decode_xml(bytes: &[u8]) -> String {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        let enc = if bytes[0] == 0xFF { encoding_rs::UTF_16LE } else { encoding_rs::UTF_16BE };
        return enc.decode(bytes).0.into_owned();
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(200)]).to_lowercase();
    let declared = head.find("encoding=").and_then(|p| {
        let r = &head[p + 9..];
        let q = r.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let r = &r[1..];
        r.find(q).map(|e| r[..e].to_string())
    });
    match declared.as_deref().and_then(|l| encoding_rs::Encoding::for_label(l.as_bytes())) {
        Some(enc) if enc != encoding_rs::UTF_8 => enc.decode(bytes).0.into_owned(),
        _ => String::from_utf8_lossy(bytes).into_owned(),
    }
}

// ------------------------------------------------------------------ metadatos

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct BookMeta {
    pub title: String,
    pub author: String,
    pub language: String,
    pub publisher: String,
    pub date: String,
    pub description: String,
    pub keywords: String,
    pub series: String,
    pub series_index: String,
}

#[derive(Debug, Clone)]
struct Item {
    id: String,
    href: String,
    media: String,
    props: String,
}

/// O que se le do ficheiro OPF dun EPUB.
#[derive(Debug, Clone)]
struct Opf {
    path: String,
    dir: String,
    version: String,
    meta: BookMeta,
    identifier: String,
    items: Vec<Item>,
    spine: Vec<String>,
    toc_id: Option<String>,
    cover_id: Option<String>,
    raw: String,
}

fn load_opf(z: &mut Zip) -> Result<Opf> {
    let path = read_text(z, "META-INF/container.xml")
        .and_then(|c| elements(&tokenize(&c), "rootfile").first().and_then(|r| attr(&r.attrs, "full-path").map(|s| s.to_string())))
        .or_else(|| z.file_names().find(|n| n.to_lowercase().ends_with(".opf")).map(|s| s.to_string()));
    let Some(path) = path else {
        return bad("Non parece un EPUB: falta a descrición do libro (o ficheiro OPF).");
    };
    let Some(raw) = read_text(z, &path) else {
        return bad("Non parece un EPUB: falta a descrición do libro (o ficheiro OPF).");
    };
    let dir = dir_of(&path);
    let toks = tokenize(&raw);
    let version = toks
        .iter()
        .find_map(|t| match t {
            Tok::Open { name, attrs, .. } if name == "package" => attr(attrs, "version").map(|s| s.to_string()),
            _ => None,
        })
        .unwrap_or_default();

    let items: Vec<Item> = elements(&toks, "item")
        .into_iter()
        .map(|e| Item {
            id: attr(&e.attrs, "id").unwrap_or("").to_string(),
            href: resolve(&dir, attr(&e.attrs, "href").unwrap_or("")),
            media: attr(&e.attrs, "media-type").unwrap_or("").to_string(),
            props: attr(&e.attrs, "properties").unwrap_or("").to_string(),
        })
        .collect();
    let spine: Vec<String> = elements(&toks, "itemref")
        .into_iter()
        .filter_map(|e| attr(&e.attrs, "idref").map(|s| s.to_string()))
        .collect();
    let toc_id = toks.iter().find_map(|t| match t {
        Tok::Open { name, attrs, .. } if name == "spine" => attr(attrs, "toc").map(|s| s.to_string()),
        _ => None,
    });

    let metas = elements(&toks, "meta");
    let named = |n: &str| metas.iter().find(|m| attr(&m.attrs, "name") == Some(n)).and_then(|m| attr(&m.attrs, "content")).map(|s| s.to_string());
    let prop = |n: &str| metas.iter().find(|m| attr(&m.attrs, "property") == Some(n)).map(|m| clean(&m.text));

    let join = |name: &str| elements(&toks, name).iter().map(|e| clean(&e.text)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", ");
    let identifiers = elements(&toks, "identifier");
    let identifier = identifiers
        .iter()
        .find(|e| {
            let t = e.text.to_lowercase();
            attr(&e.attrs, "scheme").map(|s| s.eq_ignore_ascii_case("isbn")).unwrap_or(false) || t.contains("isbn")
        })
        .or(identifiers.first())
        .map(|e| clean(&e.text))
        .unwrap_or_default();
    let meta = BookMeta {
        title: first_text(&toks, "title"),
        author: join("creator"),
        language: first_text(&toks, "language"),
        publisher: first_text(&toks, "publisher"),
        date: first_text(&toks, "date"),
        description: elements(&toks, "description").first().map(|e| strip_html(&e.text)).unwrap_or_default(),
        keywords: join("subject"),
        series: named("calibre:series").or_else(|| prop("belongs-to-collection")).unwrap_or_default(),
        series_index: named("calibre:series_index").or_else(|| prop("group-position")).unwrap_or_default(),
    };
    let cover_id = named("cover").or_else(|| items.iter().find(|i| i.props.split_whitespace().any(|p| p == "cover-image")).map(|i| i.id.clone()));
    Ok(Opf { path, dir, version, meta, identifier, items, spine, toc_id, cover_id, raw })
}

fn cover_item(opf: &Opf) -> Option<&Item> {
    let by_id = opf.cover_id.as_ref().and_then(|id| opf.items.iter().find(|i| &i.id == id && i.media.starts_with("image/")));
    by_id
        .or_else(|| opf.items.iter().find(|i| i.props.split_whitespace().any(|p| p == "cover-image")))
        .or_else(|| opf.items.iter().find(|i| i.media.starts_with("image/") && (i.id.to_lowercase().contains("cover") || i.href.to_lowercase().contains("cover"))))
}

/// Recursos cifrados de verdade (non as fontes ofuscadas, que é normal): o seu contido non se pode ler como texto.
/// Non se rexeita o libro: só se saltan eses capítulos, e os datos, a portada e o resto seguen funcionando.
fn encrypted_paths(z: &mut Zip) -> std::collections::HashSet<String> {
    let mut out = std::collections::HashSet::new();
    let Some(enc) = read_text(z, "META-INF/encryption.xml") else { return out };
    let toks = tokenize(&enc);
    let mut font = false;
    for t in &toks {
        match t {
            Tok::Open { name, attrs, .. } if name == "encryptionmethod" => {
                let a = attr(attrs, "algorithm").unwrap_or("");
                font = a == "http://www.idpf.org/2008/embedding" || a == "http://ns.adobe.com/pdf/enc#RC";
            }
            Tok::Open { name, attrs, .. } if name == "cipherreference" && !font => {
                if let Some(u) = attr(attrs, "uri") {
                    out.insert(resolve("", u));
                }
            }
            _ => {}
        }
    }
    out
}

// ------------------------------------------------------------------ modelo do libro

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Heading,
    Para,
    Item,
    Quote,
    Rule,
}

#[derive(Debug, Clone, Serialize)]
pub struct Block {
    pub kind: Kind,
    /// Nivel do título (1–6); 0 nos demais.
    pub level: u8,
    pub plain: String,
    /// O mesmo texto con `*cursiva*` e `**negra**` (os asteriscos do texto van como `\*`).
    pub md: String,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Chapter {
    pub title: String,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, Default)]
pub struct Book {
    pub meta: BookMeta,
    pub chapters: Vec<Chapter>,
    pub cover: Option<(String, Vec<u8>)>,
}

#[derive(Debug, Clone)]
struct Seg {
    text: String,
    em: bool,
    strong: bool,
}

/// Acumula o texto dun bloque con cursiva e negra.
#[derive(Default)]
pub(crate) struct Acc {
    segs: Vec<Seg>,
}

impl Acc {
    pub(crate) fn push(&mut self, t: &str, em: bool, strong: bool, pre: bool) {
        if t.is_empty() {
            return;
        }
        let mut text = if pre { t.replace('\r', "") } else { collapse_ws(t) };
        if !pre {
            let prev_space = self.segs.last().map(|s| s.text.ends_with([' ', '\n'])).unwrap_or(true);
            if prev_space && text.starts_with(' ') {
                text.remove(0);
            }
        }
        if text.is_empty() {
            return;
        }
        match self.segs.last_mut() {
            Some(l) if l.em == em && l.strong == strong => l.text.push_str(&text),
            _ => self.segs.push(Seg { text, em, strong }),
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.segs.iter().all(|s| s.text.trim().is_empty())
    }
    pub(crate) fn take(&mut self, kind: Kind, level: u8) -> Option<Block> {
        let segs = std::mem::take(&mut self.segs);
        if segs.iter().all(|s| s.text.trim().is_empty()) {
            return None;
        }
        let mut plain = String::new();
        let mut md = String::new();
        let n = segs.len();
        for (i, s) in segs.iter().enumerate() {
            let mut text = s.text.clone();
            if i == 0 {
                text = text.trim_start().to_string();
            }
            if i == n - 1 {
                text = text.trim_end().to_string();
            }
            plain.push_str(&text);
            let esc = text.replace('\\', "\\\\").replace('*', "\\*");
            let marks = if s.strong { "**" } else if s.em { "*" } else { "" };
            let marks = if s.strong && s.em { "***" } else { marks };
            if marks.is_empty() || esc.trim().is_empty() {
                md.push_str(&esc);
            } else {
                let lead = &esc[..esc.len() - esc.trim_start().len()];
                let trail = &esc[esc.trim_end().len()..];
                md.push_str(&format!("{lead}{marks}{}{marks}{trail}", esc.trim()));
            }
        }
        let plain = plain.lines().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
        let md = md.lines().map(|l| l.trim()).collect::<Vec<_>>().join("\n");
        Some(Block { kind, level, plain, md })
    }
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut sp = false;
    for c in s.chars() {
        if c.is_whitespace() && c != '\u{a0}' {
            if !sp {
                out.push(' ');
            }
            sp = true;
        } else {
            out.push(if c == '\u{a0}' { ' ' } else { c });
            sp = false;
        }
    }
    out
}

const BLOCK_TAGS: &[&str] = &[
    "p", "div", "h1", "h2", "h3", "h4", "h5", "h6", "li", "blockquote", "pre", "tr", "ul", "ol", "table", "section", "article", "header", "footer", "figure", "figcaption", "dt", "dd", "aside", "hr", "body", "nav", "dl",
];

/// Un documento XHTML do libro, a bloques.
pub fn html_to_blocks(toks: &[Tok]) -> Vec<Block> {
    let mut out = Vec::new();
    let mut acc = Acc::default();
    let (mut em, mut strong, mut quote, mut pre, mut item) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let mut skip: Option<String> = None;
    let mut kind = Kind::Para;
    let mut level = 0u8;
    let flush = |acc: &mut Acc, out: &mut Vec<Block>, kind: Kind, level: u8, quote: u32| {
        let k = if kind == Kind::Para && quote > 0 { Kind::Quote } else { kind };
        if let Some(b) = acc.take(k, level) {
            out.push(b);
        }
    };
    for t in toks {
        if let Some(s) = &skip {
            if matches!(t, Tok::Close(n) if n == s) {
                skip = None;
            }
            continue;
        }
        match t {
            Tok::Open { name, empty, .. } => {
                let n = name.as_str();
                if matches!(n, "script" | "style" | "head" | "svg" | "math") && !*empty {
                    skip = Some(name.clone());
                    continue;
                }
                if n == "br" {
                    acc.push("\n", em > 0, strong > 0, true);
                    continue;
                }
                if BLOCK_TAGS.contains(&n) {
                    flush(&mut acc, &mut out, kind, level, quote);
                    // Un parágrafo dentro dun elemento de lista segue sendo o elemento da lista.
                    kind = if item > 0 && matches!(n, "p" | "div") { Kind::Item } else { Kind::Para };
                    level = 0;
                    match n {
                        "h1" | "h2" | "h3" | "h4" | "h5" | "h6" => {
                            kind = Kind::Heading;
                            level = n.as_bytes()[1] - b'0';
                        }
                        "li" => {
                            kind = Kind::Item;
                            item += 1;
                        }
                        "dt" | "dd" => kind = Kind::Item,
                        "blockquote" => quote += 1,
                        "pre" => pre += 1,
                        "hr" => out.push(Block { kind: Kind::Rule, level: 0, plain: String::new(), md: String::new() }),
                        _ => {}
                    }
                    if *empty && n == "blockquote" {
                        quote = quote.saturating_sub(1);
                    }
                } else if matches!(n, "em" | "i" | "cite" | "dfn") {
                    em += 1;
                } else if matches!(n, "strong" | "b") {
                    strong += 1;
                } else if matches!(n, "td" | "th") && !acc.is_empty() {
                    acc.push(" ", em > 0, strong > 0, false);
                }
            }
            Tok::Close(name) => {
                let n = name.as_str();
                if BLOCK_TAGS.contains(&n) {
                    flush(&mut acc, &mut out, kind, level, quote);
                    level = 0;
                    match n {
                        "blockquote" => quote = quote.saturating_sub(1),
                        "pre" => pre = pre.saturating_sub(1),
                        "li" => item = item.saturating_sub(1),
                        _ => {}
                    }
                    kind = if item > 0 && matches!(n, "p" | "div") { Kind::Item } else { Kind::Para };
                } else if matches!(n, "em" | "i" | "cite" | "dfn") {
                    em = em.saturating_sub(1);
                } else if matches!(n, "strong" | "b") {
                    strong = strong.saturating_sub(1);
                }
            }
            Tok::Text(s) => acc.push(&unescape(s), em > 0, strong > 0, pre > 0),
        }
    }
    flush(&mut acc, &mut out, kind, level, quote);
    out
}

/// Títulos do índice (nav ou NCX): ruta do documento → texto.
fn toc_titles(z: &mut Zip, opf: &Opf) -> HashMap<String, String> {
    let mut map = HashMap::new();
    let nav = opf.items.iter().find(|i| i.props.split_whitespace().any(|p| p == "nav"));
    if let Some(nav) = nav {
        if let Some(src) = read_text(z, &nav.href) {
            let toks = tokenize(&src);
            let dir = dir_of(&nav.href);
            let mut in_toc = false;
            let mut i = 0;
            while i < toks.len() {
                match &toks[i] {
                    Tok::Open { name, attrs, .. } if name == "nav" => {
                        let ty = attr(attrs, "type").unwrap_or("");
                        in_toc = ty.split_whitespace().any(|t| t == "toc") || (ty.is_empty() && !in_toc);
                    }
                    Tok::Close(n) if n == "nav" => in_toc = false,
                    Tok::Open { name, attrs, empty: false } if name == "a" && in_toc => {
                        let href = attr(attrs, "href").unwrap_or("").to_string();
                        let mut text = String::new();
                        let mut j = i + 1;
                        while j < toks.len() && !matches!(&toks[j], Tok::Close(n) if n == "a") {
                            if let Tok::Text(t) = &toks[j] {
                                text.push_str(&unescape(t));
                            }
                            j += 1;
                        }
                        let key = resolve(&dir, &href);
                        let label = clean(&text);
                        if !label.is_empty() && !key.is_empty() {
                            map.entry(key).or_insert(label);
                        }
                    }
                    _ => {}
                }
                i += 1;
            }
        }
    }
    if map.is_empty() {
        let ncx = opf
            .toc_id
            .as_ref()
            .and_then(|id| opf.items.iter().find(|i| &i.id == id))
            .or_else(|| opf.items.iter().find(|i| i.media == "application/x-dtbncx+xml"));
        if let Some(ncx) = ncx {
            if let Some(src) = read_text(z, &ncx.href) {
                let toks = tokenize(&src);
                let dir = dir_of(&ncx.href);
                let mut label = String::new();
                let mut i = 0;
                while i < toks.len() {
                    match &toks[i] {
                        Tok::Open { name, .. } if name == "navpoint" => label.clear(),
                        Tok::Open { name, empty: false, .. } if name == "text" => {
                            if label.is_empty() {
                                if let Some(Tok::Text(t)) = toks.get(i + 1) {
                                    label = clean(&unescape(t));
                                }
                            }
                        }
                        Tok::Open { name, attrs, .. } if name == "content" => {
                            if let Some(src) = attr(attrs, "src") {
                                let key = resolve(&dir, src);
                                if !label.is_empty() && !key.is_empty() {
                                    map.entry(key).or_insert(label.clone());
                                }
                            }
                        }
                        _ => {}
                    }
                    i += 1;
                }
            }
        }
    }
    map
}

fn is_doc(media: &str) -> bool {
    matches!(media, "application/xhtml+xml" | "text/html" | "application/x-dtbook+xml")
}

/// Capítulos dun EPUB, na orde de lectura. Os documentos sen texto (portada, páxinas de imaxe) quedan fóra.
fn epub_chapters(z: &mut Zip, opf: &Opf, only: Option<usize>) -> Vec<Chapter> {
    let titles = toc_titles(z, opf);
    let locked = encrypted_paths(z);
    let mut out = Vec::new();
    let mut n = 0usize;
    for id in &opf.spine {
        let Some(item) = opf.items.iter().find(|i| &i.id == id) else { continue };
        if !is_doc(&item.media) || item.props.split_whitespace().any(|p| p == "nav") || locked.contains(&item.href) {
            continue;
        }
        let Some(src) = read_text(z, &item.href) else { continue };
        let blocks = html_to_blocks(&tokenize(&src));
        // Os documentos sen texto (portada, páxinas de imaxe) non contan: o índice é o dos capítulos con texto.
        if blocks.is_empty() {
            continue;
        }
        n += 1;
        if let Some(only) = only {
            if n - 1 != only {
                continue;
            }
        }
        let title = titles
            .get(&item.href)
            .cloned()
            .or_else(|| blocks.iter().find(|b| b.kind == Kind::Heading).map(|b| clean(&b.plain)))
            .unwrap_or_default();
        out.push(Chapter { title, blocks });
        if only.is_some() {
            break;
        }
    }
    out
}

fn read_epub(path: &Path, with_cover: bool) -> Result<Book> {
    let mut z = open_zip(path)?;
    let opf = load_opf(&mut z)?;
    let chapters = epub_chapters(&mut z, &opf, None);
    let cover = if with_cover {
        cover_item(&opf).and_then(|c| read_entry(&mut z, &c.href).map(|b| (c.media.clone(), b)))
    } else {
        None
    };
    Ok(Book { meta: opf.meta, chapters, cover })
}

// ------------------------------------------------------------------ FB2

fn read_fb2(path: &Path, with_cover: bool) -> Result<Book> {
    if !path.is_file() {
        return Err(EngineError::InputNotFound(path.to_path_buf()));
    }
    let src = decode_xml(&std::fs::read(path)?);
    if !src.contains("<FictionBook") && !src.contains("<fictionbook") {
        return bad("O ficheiro non é un FB2 válido.");
    }
    let toks = tokenize(&src);

    // Datos da descrición.
    let ti_start = toks.iter().position(|t| matches!(t, Tok::Open { name, .. } if name == "title-info"));
    let ti_end = ti_start.and_then(|s| toks[s..].iter().position(|t| matches!(t, Tok::Close(n) if n == "title-info")).map(|e| s + e));
    let ti: &[Tok] = match (ti_start, ti_end) {
        (Some(s), Some(e)) => &toks[s..e],
        _ => &[],
    };
    let authors: Vec<String> = {
        let mut v = Vec::new();
        let mut i = 0;
        while i < ti.len() {
            if matches!(&ti[i], Tok::Open { name, .. } if name == "author") {
                let end = ti[i..].iter().position(|t| matches!(t, Tok::Close(n) if n == "author")).map(|e| i + e).unwrap_or(ti.len());
                let part = &ti[i..end];
                let name = ["first-name", "middle-name", "last-name"].iter().map(|n| first_text(part, n)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
                if !name.is_empty() {
                    v.push(name);
                }
                i = end;
            }
            i += 1;
        }
        v
    };
    let seq = ti.iter().find_map(|t| match t {
        Tok::Open { name, attrs, .. } if name == "sequence" => Some((attr(attrs, "name").unwrap_or("").to_string(), attr(attrs, "number").unwrap_or("").to_string())),
        _ => None,
    });
    let annotation = {
        let s = ti.iter().position(|t| matches!(t, Tok::Open { name, .. } if name == "annotation"));
        let e = ti.iter().position(|t| matches!(t, Tok::Close(n) if n == "annotation"));
        match (s, e) {
            (Some(s), Some(e)) if e > s => {
                let blocks = html_to_blocks(&ti[s..e]);
                blocks.iter().map(|b| b.plain.clone()).collect::<Vec<_>>().join(" ")
            }
            _ => String::new(),
        }
    };
    let publish = toks.iter().position(|t| matches!(t, Tok::Open { name, .. } if name == "publish-info")).map(|s| &toks[s..]).unwrap_or(&[]);
    let meta = BookMeta {
        title: first_text(ti, "book-title"),
        author: authors.join(", "),
        language: first_text(ti, "lang"),
        publisher: first_text(publish, "publisher"),
        date: first_text(ti, "date"),
        description: annotation,
        keywords: elements(ti, "genre").iter().map(|e| clean(&e.text)).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(", "),
        series: seq.as_ref().map(|s| s.0.clone()).unwrap_or_default(),
        series_index: seq.map(|s| s.1).unwrap_or_default(),
    };

    // Portada: <coverpage><image l:href="#id"/> e <binary id=...>base64</binary>.
    let cover = if with_cover {
        use base64::Engine;
        let id = ti.iter().find_map(|t| match t {
            Tok::Open { name, attrs, .. } if name == "image" => attr(attrs, "href").map(|h| h.trim_start_matches('#').to_string()),
            _ => None,
        });
        id.and_then(|id| {
            let i = toks.iter().position(|t| matches!(t, Tok::Open { name, attrs, .. } if name == "binary" && attr(attrs, "id") == Some(id.as_str())))?;
            let mime = match &toks[i] {
                Tok::Open { attrs, .. } => attr(attrs, "content-type").unwrap_or("image/jpeg").to_string(),
                _ => "image/jpeg".to_string(),
            };
            let data: String = match toks.get(i + 1) {
                Some(Tok::Text(t)) => t.chars().filter(|c| !c.is_whitespace()).collect(),
                _ => return None,
            };
            base64::engine::general_purpose::STANDARD.decode(data).ok().map(|b| (mime, b))
        })
    } else {
        None
    };

    // Corpo: as seccións, unha a unha.
    let body_start = toks.iter().position(|t| matches!(t, Tok::Open { name, attrs, .. } if name == "body" && attr(attrs, "name").is_none()));
    let mut chapters: Vec<Chapter> = Vec::new();
    if let Some(bs) = body_start {
        let mut cur = Chapter::default();
        let mut acc = Acc::default();
        let (mut em, mut strong, mut in_title, mut quote) = (0u32, 0u32, 0u32, 0u32);
        let mut kind = Kind::Para;
        let mut skip_bin = false;
        let flush = |acc: &mut Acc, cur: &mut Chapter, kind: Kind, quote: u32, in_title: u32| {
            let (k, l) = if in_title > 0 { (Kind::Heading, 2) } else if quote > 0 { (Kind::Quote, 0) } else { (kind, if kind == Kind::Heading { 3 } else { 0 }) };
            if let Some(b) = acc.take(k, l) {
                if in_title > 0 && cur.title.is_empty() {
                    cur.title = b.plain.clone();
                }
                cur.blocks.push(b);
            }
        };
        for t in &toks[bs + 1..] {
            match t {
                Tok::Open { name, .. } => match name.as_str() {
                    "binary" => skip_bin = true,
                    "section" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        if !cur.blocks.is_empty() {
                            chapters.push(std::mem::take(&mut cur));
                        }
                    }
                    "title" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        in_title += 1;
                    }
                    "p" | "v" | "subtitle" | "text-author" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        kind = if name == "subtitle" { Kind::Heading } else { Kind::Para };
                    }
                    "epigraph" | "cite" | "poem" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        quote += 1;
                    }
                    "emphasis" => em += 1,
                    "strong" => strong += 1,
                    "empty-line" => flush(&mut acc, &mut cur, kind, quote, in_title),
                    _ => {}
                },
                Tok::Close(name) => match name.as_str() {
                    "binary" => skip_bin = false,
                    "p" | "v" | "subtitle" | "text-author" | "stanza" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        kind = Kind::Para;
                    }
                    "title" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        in_title = in_title.saturating_sub(1);
                    }
                    "epigraph" | "cite" | "poem" => {
                        flush(&mut acc, &mut cur, kind, quote, in_title);
                        quote = quote.saturating_sub(1);
                    }
                    "emphasis" => em = em.saturating_sub(1),
                    "strong" => strong = strong.saturating_sub(1),
                    "body" => break,
                    _ => {}
                },
                Tok::Text(s) if !skip_bin => acc.push(&unescape(s), em > 0, strong > 0, false),
                Tok::Text(_) => {}
            }
        }
        flush(&mut acc, &mut cur, kind, quote, in_title);
        if !cur.blocks.is_empty() {
            chapters.push(cur);
        }
    }
    Ok(Book { meta, chapters, cover })
}

/// Le un libro (EPUB ou FB2) a un modelo con capítulos.
pub fn read_book(path: &Path) -> Result<Book> {
    match crate::formats::extension_of(path).as_deref() {
        Some("epub") => read_epub(path, true),
        Some("fb2") => read_fb2(path, true),
        Some(e) if crate::office_text::is_text_ext(e) => crate::office_text::read(path),
        _ => Err(EngineError::UnknownSourceFormat(path.to_path_buf())),
    }
}

// ------------------------------------------------------------------ información

#[derive(Debug, Clone, Serialize)]
pub struct BookInfo {
    pub format: String,
    pub version: String,
    pub meta: BookMeta,
    pub identifier: String,
    pub chapters: usize,
    pub words: usize,
    pub images: usize,
    pub files: usize,
    pub has_cover: bool,
}

pub fn info(path: &Path) -> Result<BookInfo> {
    let ext = crate::formats::extension_of(path).unwrap_or_default();
    if ext == "fb2" {
        let b = read_fb2(path, true)?;
        let words = count_words(&b);
        let images = std::fs::read(path).map(|b| b.windows(7).filter(|w| w.eq_ignore_ascii_case(b"<binary")).count()).unwrap_or(0);
        return Ok(BookInfo { format: "FB2".into(), version: String::new(), identifier: String::new(), chapters: b.chapters.len(), words, images, files: 1, has_cover: b.cover.is_some(), meta: b.meta });
    }
    let mut z = open_zip(path)?;
    let opf = load_opf(&mut z)?;
    let chapters = epub_chapters(&mut z, &opf, None);
    let words = chapters.iter().flat_map(|c| &c.blocks).map(|b| b.plain.split_whitespace().count()).sum();
    let images = opf.items.iter().filter(|i| i.media.starts_with("image/")).count();
    let has_cover = cover_item(&opf).is_some();
    let files = z.len();
    Ok(BookInfo { format: "EPUB".into(), version: opf.version.clone(), identifier: opf.identifier.clone(), chapters: chapters.len(), words, images, files, has_cover, meta: opf.meta })
}

fn count_words(b: &Book) -> usize {
    b.chapters.iter().flat_map(|c| &c.blocks).map(|x| x.plain.split_whitespace().count()).sum()
}

// ------------------------------------------------------------------ visor

#[derive(Debug, Clone, Serialize)]
pub struct Outline {
    pub meta: BookMeta,
    pub titles: Vec<String>,
    pub has_cover: bool,
}

/// Índice de capítulos para o visor.
pub fn outline(path: &Path) -> Result<Outline> {
    let b = match crate::formats::extension_of(path).as_deref() {
        Some("epub") => read_epub(path, false)?,
        Some("fb2") => read_fb2(path, false)?,
        Some(e) if crate::office_text::is_text_ext(e) => crate::office_text::read(path)?,
        _ => return Err(EngineError::UnknownSourceFormat(path.to_path_buf())),
    };
    let has_cover = match crate::formats::extension_of(path).as_deref() {
        Some("epub") => open_zip(path).and_then(|mut z| load_opf(&mut z)).map(|o| cover_item(&o).is_some()).unwrap_or(false),
        Some("fb2") => read_fb2(path, true).map(|b| b.cover.is_some()).unwrap_or(false),
        _ => false,
    };
    let titles = b.chapters.iter().enumerate().map(|(i, c)| if c.title.is_empty() { format!("{}", i + 1) } else { c.title.clone() }).collect();
    Ok(Outline { meta: b.meta, titles, has_cover })
}

/// Un capítulo (contando os que teñen texto) para o visor.
pub fn chapter(path: &Path, index: usize) -> Result<Chapter> {
    match crate::formats::extension_of(path).as_deref() {
        Some("epub") => {
            let mut z = open_zip(path)?;
            let opf = load_opf(&mut z)?;
            epub_chapters(&mut z, &opf, Some(index)).into_iter().next().ok_or_else(|| EngineError::Book("Ese capítulo non existe.".into()))
        }
        Some("fb2") => read_fb2(path, false)?.chapters.into_iter().nth(index).ok_or_else(|| EngineError::Book("Ese capítulo non existe.".into())),
        Some(e) if crate::office_text::is_text_ext(e) => crate::office_text::read(path)?.chapters.into_iter().nth(index).ok_or_else(|| EngineError::Book("Ese capítulo non existe.".into())),
        _ => Err(EngineError::UnknownSourceFormat(path.to_path_buf())),
    }
}

/// A portada, se o libro ten unha: tipo e bytes.
pub fn cover(path: &Path) -> Result<Option<(String, Vec<u8>)>> {
    match crate::formats::extension_of(path).as_deref() {
        Some("epub") => {
            let mut z = open_zip(path)?;
            let opf = load_opf(&mut z)?;
            Ok(cover_item(&opf).and_then(|c| read_entry(&mut z, &c.href).map(|b| (c.media.clone(), b))))
        }
        Some("fb2") => Ok(read_fb2(path, true)?.cover),
        _ => Err(EngineError::UnknownSourceFormat(path.to_path_buf())),
    }
}

// ------------------------------------------------------------------ texto e Markdown

fn heading_hashes(level: u8, offset: u8) -> String {
    "#".repeat((level.max(1) + offset).min(6) as usize)
}

pub fn to_text(b: &Book) -> String {
    let mut out = String::new();
    if !b.meta.title.is_empty() {
        out.push_str(&b.meta.title);
        out.push('\n');
    }
    if !b.meta.author.is_empty() {
        out.push_str(&b.meta.author);
        out.push('\n');
    }
    if !out.is_empty() {
        out.push('\n');
    }
    for c in &b.chapters {
        let first_is_title = c.blocks.first().map(|x| x.kind == Kind::Heading && x.plain == c.title).unwrap_or(false);
        if !c.title.is_empty() && !first_is_title {
            out.push_str(&format!("\n{}\n\n", c.title));
        }
        let mut prev_item = false;
        for blk in &c.blocks {
            let is_item = blk.kind == Kind::Item;
            if prev_item && !is_item {
                out.push('\n');
            }
            match blk.kind {
                Kind::Heading => out.push_str(&format!("\n{}\n\n", blk.plain)),
                Kind::Para => out.push_str(&format!("{}\n\n", blk.plain)),
                Kind::Item => out.push_str(&format!("- {}\n", blk.plain)),
                Kind::Quote => out.push_str(&format!("{}\n\n", blk.plain.lines().map(|l| format!("    {l}")).collect::<Vec<_>>().join("\n"))),
                Kind::Rule => out.push_str("* * *\n\n"),
            }
            prev_item = is_item;
        }
        if prev_item {
            out.push('\n');
        }
    }
    let mut s = out.trim().to_string();
    while s.contains("\n\n\n") {
        s = s.replace("\n\n\n", "\n\n");
    }
    s.push('\n');
    s
}

/// Un parágrafo que empeza por «- », «#», «1.», «>»… sairía como lista ou título en Markdown: escápase a primeira marca.
fn lead_escape(md: &str) -> String {
    let t = md.trim_start();
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    let numbered = digits > 0 && matches!(t[digits..].chars().next(), Some('.') | Some(')'));
    if t.starts_with(['#', '>', '-', '+', '|']) || numbered {
        let at = md.len() - t.len() + if numbered { digits } else { 0 };
        return format!("{}\\{}", &md[..at], &md[at..]);
    }
    md.to_string()
}

pub fn to_markdown(b: &Book) -> String {
    let mut out = String::new();
    if !b.meta.title.is_empty() {
        out.push_str(&format!("# {}\n\n", b.meta.title.replace('*', "\\*")));
    }
    if !b.meta.author.is_empty() {
        out.push_str(&format!("*{}*\n\n", b.meta.author.replace('*', "\\*")));
    }
    for c in &b.chapters {
        let first_is_title = c.blocks.first().map(|x| x.kind == Kind::Heading && x.plain == c.title).unwrap_or(false);
        if !c.title.is_empty() && !first_is_title {
            out.push_str(&format!("## {}\n\n", c.title.replace('*', "\\*")));
        }
        let mut prev_item = false;
        for blk in &c.blocks {
            let is_item = blk.kind == Kind::Item;
            if prev_item && !is_item {
                out.push('\n');
            }
            let md = lead_escape(&blk.md).replace('\n', "  \n");
            match blk.kind {
                Kind::Heading => out.push_str(&format!("{} {}\n\n", heading_hashes(blk.level, 1), blk.md.replace('\n', " "))),
                Kind::Para => out.push_str(&format!("{md}\n\n")),
                Kind::Item => out.push_str(&format!("- {}\n", blk.md.replace('\n', " "))),
                Kind::Quote => out.push_str(&format!("{}\n\n", md.lines().map(|l| format!("> {l}")).collect::<Vec<_>>().join("\n"))),
                Kind::Rule => out.push_str("---\n\n"),
            }
            prev_item = is_item;
        }
        if prev_item {
            out.push('\n');
        }
    }
    let mut s = out.trim().to_string();
    s.push('\n');
    s
}

// ------------------------------------------------------------------ texto / Markdown → modelo

fn strip_md(s: &str) -> String {
    // Ligazóns [texto](url) → texto; imaxes ![alt](url) fóra; marcas de énfase fóra.
    let mut out = String::new();
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\\' && i + 1 < cs.len() {
            out.push(cs[i + 1]);
            i += 2;
            continue;
        }
        if c == '!' && cs.get(i + 1) == Some(&'[') {
            if let Some(end) = link_end(&cs, i + 1) {
                i = end;
                continue;
            }
        }
        if c == '[' {
            if let Some(end) = link_end(&cs, i) {
                let close = cs[i..].iter().position(|x| *x == ']').map(|p| i + p).unwrap_or(i);
                out.push_str(&cs[i + 1..close].iter().collect::<String>());
                i = end;
                continue;
            }
        }
        if c == '*' {
            i += 1;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Se en `i` empeza «[texto](url)», devolve a posición despois do «)».
fn link_end(cs: &[char], i: usize) -> Option<usize> {
    let close = cs[i..].iter().position(|x| *x == ']').map(|p| i + p)?;
    if cs.get(close + 1) != Some(&'(') {
        return None;
    }
    cs[close + 2..].iter().position(|x| *x == ')').map(|p| close + 2 + p + 1)
}

/// «[texto](url)» → «texto» e as imaxes fóra, deixando o resto do Markdown (énfase, escapes) como está.
fn no_links(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\\' && i + 1 < cs.len() {
            out.push(cs[i]);
            out.push(cs[i + 1]);
            i += 2;
        } else if cs[i] == '!' && cs.get(i + 1) == Some(&'[') && link_end(&cs, i + 1).is_some() {
            i = link_end(&cs, i + 1).unwrap();
        } else if cs[i] == '[' && link_end(&cs, i).is_some() {
            let close = cs[i..].iter().position(|x| *x == ']').map(|p| i + p).unwrap_or(i);
            out.extend(&cs[i + 1..close]);
            i = link_end(&cs, i).unwrap();
        } else {
            out.push(cs[i]);
            i += 1;
        }
    }
    out
}

fn chapter_line(l: &str) -> bool {
    let t = l.trim().to_lowercase();
    if t.is_empty() || t.chars().count() > 60 {
        return false;
    }
    // «Capítulo 3», «Chapter IV», «Parte dous»…: tras a palabra vai un número (ou romano); así non se tomam por títulos as frases que empezan por «Parte de…».
    let numbered = |rest: &str| {
        let w = rest.split_whitespace().next().unwrap_or("").trim_matches(|c: char| !c.is_alphanumeric());
        !w.is_empty() && (w.chars().all(|c| c.is_ascii_digit()) || w.chars().all(|c| "ivxlcdm".contains(c)))
    };
    if ["prólogo", "prologo", "epílogo", "epilogo", "prologue", "epilogue"].iter().any(|p| t.starts_with(p)) {
        return true;
    }
    ["capítulo ", "capitulo ", "chapter "].iter().any(|p| t.starts_with(p) && t.len() > p.len())
        || ["parte ", "part ", "libro ", "book "].iter().any(|p| t.strip_prefix(p).map(numbered).unwrap_or(false))
}

/// Texto plano → libro. Os parágrafos van separados por liñas en branco; se non hai ningunha, cada liña é un parágrafo.
pub fn book_from_text(text: &str, title: &str) -> Book {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_start_matches('\u{feff}');
    let has_blank = text.contains("\n\n");
    let mut chapters: Vec<Chapter> = vec![Chapter::default()];
    let mut para: Vec<&str> = Vec::new();
    let mut prev_blank = true;
    let flush = |para: &mut Vec<&str>, chapters: &mut Vec<Chapter>| {
        if para.is_empty() {
            return;
        }
        let s = para.iter().map(|l| l.trim()).collect::<Vec<_>>().join(" ");
        para.clear();
        let esc = s.replace('\\', "\\\\").replace('*', "\\*");
        chapters.last_mut().unwrap().blocks.push(Block { kind: Kind::Para, level: 0, plain: s, md: esc });
    };
    for line in text.lines() {
        if line.trim().is_empty() {
            flush(&mut para, &mut chapters);
            prev_blank = true;
            continue;
        }
        if prev_blank && chapter_line(line) {
            flush(&mut para, &mut chapters);
            if !chapters.last().unwrap().blocks.is_empty() || !chapters.last().unwrap().title.is_empty() {
                chapters.push(Chapter::default());
            }
            let t = line.trim().to_string();
            let c = chapters.last_mut().unwrap();
            c.title = t.clone();
            c.blocks.push(Block { kind: Kind::Heading, level: 2, md: t.replace('*', "\\*"), plain: t });
        } else if has_blank {
            para.push(line);
            prev_blank = false;
            continue;
        } else {
            para.push(line);
            flush(&mut para, &mut chapters);
        }
        prev_blank = false;
    }
    flush(&mut para, &mut chapters);
    chapters.retain(|c| !c.blocks.is_empty());
    Book { meta: BookMeta { title: title.to_string(), ..Default::default() }, chapters, cover: None }
}

/// Markdown → libro: os títulos de nivel 1 e 2 abren capítulo (se hai un único «#» ao principio, é o título do libro).
pub fn book_from_markdown(text: &str, title: &str) -> Book {
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim_start_matches('\u{feff}');
    let mut blocks: Vec<Block> = Vec::new();
    let mut para: Vec<String> = Vec::new();
    let mut in_code = false;
    let flush = |para: &mut Vec<String>, blocks: &mut Vec<Block>| {
        if para.is_empty() {
            return;
        }
        let md = no_links(&para.join(" "));
        para.clear();
        blocks.push(Block { kind: Kind::Para, level: 0, plain: strip_md(&md), md });
    };
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            flush(&mut para, &mut blocks);
            in_code = !in_code;
            continue;
        }
        if in_code {
            if !t.is_empty() {
                blocks.push(Block { kind: Kind::Para, level: 0, plain: t.to_string(), md: t.replace('\\', "\\\\").replace('*', "\\*") });
            }
            continue;
        }
        if t.is_empty() {
            flush(&mut para, &mut blocks);
        } else if let Some(h) = t.strip_prefix('#').map(|_| t.trim_start_matches('#')).filter(|r| r.starts_with(' ') && t.len() - r.len() <= 6) {
            flush(&mut para, &mut blocks);
            let level = (t.len() - h.len()) as u8;
            let md = h.trim().trim_end_matches('#').trim().to_string();
            blocks.push(Block { kind: Kind::Heading, level, plain: strip_md(&md), md });
        } else if matches!(t, "---" | "***" | "___") || (t.len() >= 3 && t.chars().all(|c| c == '-' || c == ' ') && t.contains("---")) {
            flush(&mut para, &mut blocks);
            blocks.push(Block { kind: Kind::Rule, level: 0, plain: String::new(), md: String::new() });
        } else if let Some(r) = t.strip_prefix("> ").or_else(|| t.strip_prefix('>')) {
            flush(&mut para, &mut blocks);
            let md = r.trim().to_string();
            blocks.push(Block { kind: Kind::Quote, level: 0, plain: strip_md(&md), md });
        } else if let Some(r) = list_item(t) {
            flush(&mut para, &mut blocks);
            blocks.push(Block { kind: Kind::Item, level: 0, plain: strip_md(r), md: r.to_string() });
        } else {
            para.push(t.to_string());
        }
    }
    flush(&mut para, &mut blocks);

    let h1 = blocks.iter().filter(|b| b.kind == Kind::Heading && b.level == 1).count();
    let mut book_title = title.to_string();
    if h1 == 1 && blocks.first().map(|b| b.kind == Kind::Heading && b.level == 1).unwrap_or(false) {
        book_title = blocks.remove(0).plain;
    }
    // Se quedan títulos de nivel 1, abren capítulo eses; se non, os de nivel 2.
    let split_level = if blocks.iter().any(|b| b.kind == Kind::Heading && b.level == 1) { 1 } else { 2 };
    let mut chapters: Vec<Chapter> = vec![Chapter::default()];
    for b in blocks {
        if b.kind == Kind::Heading && b.level <= split_level {
            if !chapters.last().unwrap().blocks.is_empty() {
                chapters.push(Chapter::default());
            }
            chapters.last_mut().unwrap().title = b.plain.clone();
        }
        chapters.last_mut().unwrap().blocks.push(b);
    }
    chapters.retain(|c| !c.blocks.is_empty());
    Book { meta: BookMeta { title: book_title, ..Default::default() }, chapters, cover: None }
}

fn list_item(t: &str) -> Option<&str> {
    if let Some(r) = t.strip_prefix("- ").or_else(|| t.strip_prefix("* ")).or_else(|| t.strip_prefix("+ ")) {
        return Some(r.trim());
    }
    let digits = t.chars().take_while(|c| c.is_ascii_digit()).count();
    if digits > 0 && digits <= 3 {
        if let Some(r) = t[digits..].strip_prefix(". ").or_else(|| t[digits..].strip_prefix(") ")) {
            return Some(r.trim());
        }
    }
    None
}

// ------------------------------------------------------------------ escribir un EPUB

fn inline_html(md: &str) -> String {
    // `***negra e cursiva***`, `**negra**`, `*cursiva*`; `\*` e `\\` son os literais.
    let cs: Vec<char> = md.chars().collect();
    let mut out = String::new();
    let (mut em, mut strong) = (false, false);
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '\\' && i + 1 < cs.len() && cs[i + 1].is_ascii_punctuation() {
            out.push(cs[i + 1]);
            i += 2;
            continue;
        }
        if c == '*' {
            let run = cs[i..].iter().take_while(|x| **x == '*').count();
            let mut n = run;
            if n >= 2 {
                out.push_str(if strong { "</strong>" } else { "<strong>" });
                strong = !strong;
                n -= 2;
            }
            if n >= 1 {
                out.push_str(if em { "</em>" } else { "<em>" });
                em = !em;
            }
            i += run;
            continue;
        }
        out.push_str(&escape(&c.to_string()));
        i += 1;
    }
    if em {
        out.push_str("</em>");
    }
    if strong {
        out.push_str("</strong>");
    }
    out.replace('\n', "<br/>")
}

fn chapter_xhtml(book_title: &str, lang: &str, c: &Chapter) -> String {
    let mut body = String::new();
    let first_is_title = c.blocks.first().map(|x| x.kind == Kind::Heading && x.plain == c.title).unwrap_or(false);
    if !c.title.is_empty() && !first_is_title {
        body.push_str(&format!("<h2>{}</h2>\n", escape(&c.title)));
    }
    let mut in_list = false;
    for b in &c.blocks {
        if b.kind != Kind::Item && in_list {
            body.push_str("</ul>\n");
            in_list = false;
        }
        match b.kind {
            Kind::Heading => {
                let l = b.level.clamp(1, 6);
                body.push_str(&format!("<h{l}>{}</h{l}>\n", inline_html(&b.md)));
            }
            Kind::Para => body.push_str(&format!("<p>{}</p>\n", inline_html(&b.md))),
            Kind::Quote => body.push_str(&format!("<blockquote><p>{}</p></blockquote>\n", inline_html(&b.md))),
            Kind::Item => {
                if !in_list {
                    body.push_str("<ul>\n");
                    in_list = true;
                }
                body.push_str(&format!("<li>{}</li>\n", inline_html(&b.md)));
            }
            Kind::Rule => body.push_str("<hr/>\n"),
        }
    }
    if in_list {
        body.push_str("</ul>\n");
    }
    let title = if c.title.is_empty() { book_title } else { &c.title };
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\"/>\n<title>{}</title>\n<link rel=\"stylesheet\" type=\"text/css\" href=\"style.css\"/>\n</head>\n<body>\n{body}</body>\n</html>\n",
        escape(title)
    )
}

const STYLE: &str = "body { font-family: serif; line-height: 1.5; margin: 5%; }\nh1, h2, h3 { text-align: left; line-height: 1.25; }\np { margin: 0 0 0.8em; text-align: left; }\nblockquote { margin: 1em 2em; font-style: italic; }\nhr { margin: 1.5em 25%; }\n";

/// «2024-05-01T10:20:30Z» a partir da hora do sistema.
fn utc_stamp() -> String {
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    // Data civil a partir dos días desde 1970 (algoritmo de Howard Hinnant).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, (rem % 3600) / 60, rem % 60)
}

fn ext_of_mime(mime: &str) -> &'static str {
    match mime {
        "image/png" => "png",
        "image/gif" => "gif",
        "image/webp" => "webp",
        _ => "jpg",
    }
}

/// Garda o libro como EPUB 3 (con índice tamén para lectores antigos).
pub fn write_epub(book: &Book, output: &Path, overwrite: bool) -> Result<PathBuf> {
    if book.chapters.is_empty() {
        return bad("O libro non ten texto: non hai nada que gardar.");
    }
    let meta = &book.meta;
    let lang = if meta.language.trim().is_empty() { "und".to_string() } else { escape(meta.language.trim()) };
    let title = if meta.title.trim().is_empty() { "Sen título".to_string() } else { meta.title.trim().to_string() };
    let uid = format!("urn:uuid:{}", uuid::Uuid::new_v4());

    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    let mut manifest = String::new();
    let mut spine = String::new();
    let mut nav_items = String::new();
    let mut ncx_points = String::new();
    for (i, c) in book.chapters.iter().enumerate() {
        let name = format!("cap{:04}.xhtml", i + 1);
        files.push((format!("OEBPS/{name}"), chapter_xhtml(&title, &lang, c).into_bytes()));
        manifest.push_str(&format!("    <item id=\"cap{0}\" href=\"{name}\" media-type=\"application/xhtml+xml\"/>\n", i + 1));
        spine.push_str(&format!("    <itemref idref=\"cap{}\"/>\n", i + 1));
        let label = if c.title.is_empty() { format!("{}", i + 1) } else { c.title.clone() };
        nav_items.push_str(&format!("      <li><a href=\"{name}\">{}</a></li>\n", escape(&label)));
        ncx_points.push_str(&format!(
            "    <navPoint id=\"np{0}\" playOrder=\"{0}\"><navLabel><text>{1}</text></navLabel><content src=\"{name}\"/></navPoint>\n",
            i + 1,
            escape(&label)
        ));
    }
    let nav = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\" lang=\"{lang}\" xml:lang=\"{lang}\">\n<head><meta charset=\"utf-8\"/><title>{}</title></head>\n<body>\n  <nav epub:type=\"toc\" id=\"toc\">\n    <ol>\n{nav_items}    </ol>\n  </nav>\n</body>\n</html>\n",
        escape(&title)
    );
    let ncx = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<ncx xmlns=\"http://www.daisy.org/z3986/2005/ncx/\" version=\"2005-1\">\n  <head><meta name=\"dtb:uid\" content=\"{uid}\"/></head>\n  <docTitle><text>{}</text></docTitle>\n  <navMap>\n{ncx_points}  </navMap>\n</ncx>\n",
        escape(&title)
    );
    files.push(("OEBPS/nav.xhtml".into(), nav.into_bytes()));
    files.push(("OEBPS/toc.ncx".into(), ncx.into_bytes()));
    files.push(("OEBPS/style.css".into(), STYLE.as_bytes().to_vec()));

    let mut cover_manifest = String::new();
    let mut cover_meta = String::new();
    if let Some((mime, bytes)) = &book.cover {
        let name = format!("portada.{}", ext_of_mime(mime));
        files.push((format!("OEBPS/{name}"), bytes.clone()));
        cover_manifest = format!("    <item id=\"portada\" href=\"{name}\" media-type=\"{}\" properties=\"cover-image\"/>\n", escape(mime));
        cover_meta = "    <meta name=\"cover\" content=\"portada\"/>\n".into();
    }

    let mut md = String::new();
    md.push_str(&format!("    <dc:identifier id=\"bookid\">{uid}</dc:identifier>\n    <dc:title>{}</dc:title>\n    <dc:language>{}</dc:language>\n", escape(&title), lang));
    for a in meta.author.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        md.push_str(&format!("    <dc:creator>{}</dc:creator>\n", escape(a)));
    }
    for (tag, v) in [("publisher", &meta.publisher), ("date", &meta.date), ("description", &meta.description)] {
        if !v.trim().is_empty() {
            md.push_str(&format!("    <dc:{tag}>{}</dc:{tag}>\n", escape(v.trim())));
        }
    }
    for k in meta.keywords.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        md.push_str(&format!("    <dc:subject>{}</dc:subject>\n", escape(k)));
    }
    if !meta.series.trim().is_empty() {
        md.push_str(&format!("    <meta name=\"calibre:series\" content=\"{}\"/>\n", escape(meta.series.trim())));
        if !meta.series_index.trim().is_empty() {
            md.push_str(&format!("    <meta name=\"calibre:series_index\" content=\"{}\"/>\n", escape(meta.series_index.trim())));
        }
    }
    md.push_str(&cover_meta);
    md.push_str(&format!("    <meta property=\"dcterms:modified\">{}</meta>\n", utc_stamp()));

    let opf = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"bookid\" xml:lang=\"{lang}\">\n  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n{md}  </metadata>\n  <manifest>\n    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n    <item id=\"ncx\" href=\"toc.ncx\" media-type=\"application/x-dtbncx+xml\"/>\n    <item id=\"css\" href=\"style.css\" media-type=\"text/css\"/>\n{cover_manifest}{manifest}  </manifest>\n  <spine toc=\"ncx\">\n{spine}  </spine>\n</package>\n"
    );
    files.push(("OEBPS/content.opf".into(), opf.into_bytes()));
    files.push((
        "META-INF/container.xml".into(),
        b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n  <rootfiles>\n    <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n  </rootfiles>\n</container>\n".to_vec(),
    ));

    let mut out = AtomicOutput::new(output, overwrite)?;
    {
        let mut w = zip::ZipWriter::new(out.as_file_mut());
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let zerr = |e: zip::result::ZipError| EngineError::Book(format!("{e}"));
        w.start_file("mimetype", stored).map_err(zerr)?;
        w.write_all(b"application/epub+zip")?;
        for (name, bytes) in &files {
            w.start_file(name.as_str(), deflated).map_err(zerr)?;
            w.write_all(bytes)?;
        }
        w.finish().map_err(zerr)?;
    }
    let done = out.commit()?;
    // Comprobación: o que se escribiu ten que abrirse como libro.
    let check = read_epub(&done, false).map_err(|_| EngineError::EmptyOrCorruptOutput);
    if check.is_err() {
        let _ = std::fs::remove_file(&done);
        return Err(EngineError::EmptyOrCorruptOutput);
    }
    Ok(done)
}

// ------------------------------------------------------------------ conversións

/// Convirte entre libros e texto: EPUB/FB2 → TXT, Markdown, PDF (e FB2 → EPUB); TXT, Markdown e PDF → EPUB.
pub fn convert(input: &Path, output: &Path, overwrite: bool) -> Result<PathBuf> {
    ensure_distinct(&[input], output)?;
    let from = crate::formats::extension_of(input).unwrap_or_default();
    let to = crate::formats::extension_of(output).unwrap_or_default();
    let stem = input.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    match (from.as_str(), to.as_str()) {
        ("epub" | "fb2", "txt") => write_string(output, overwrite, &to_text(&readable(input)?)),
        ("epub" | "fb2", "md") => write_string(output, overwrite, &to_markdown(&readable(input)?)),
        ("epub" | "fb2", "pdf") => {
            let dir = tempfile::tempdir()?;
            let txt = dir.path().join("libro.txt");
            std::fs::write(&txt, to_text(&readable(input)?))?;
            crate::pdf::text_to_pdf(&txt, output, overwrite)
        }
        ("fb2", "epub") => write_epub(&readable(input)?, output, overwrite),
        ("txt", "epub") => write_epub(&book_from_text(&decode_text(&std::fs::read(input)?), &stem), output, overwrite),
        ("md", "epub") => write_epub(&book_from_markdown(&decode_text(&std::fs::read(input)?), &stem), output, overwrite),
        ("pdf", "epub") => {
            let dir = tempfile::tempdir()?;
            let txt = dir.path().join("pdf.txt");
            crate::pdf::pdf_to_text(input, &txt, true)?;
            let mut book = book_from_text(&decode_text(&std::fs::read(&txt)?), &stem);
            if let Ok(m) = crate::pdf_meta::read_meta(input) {
                if !m.title.trim().is_empty() {
                    book.meta.title = m.title.trim().to_string();
                }
                book.meta.author = m.author.trim().to_string();
                book.meta.language = if m.language.is_empty() { m.xmp_language } else { m.language };
            }
            write_epub(&book, output, overwrite)
        }
        _ => Err(EngineError::UnsupportedConversion { from, to }),
    }
}

/// O libro lido, con polo menos un capítulo con texto.
fn readable(input: &Path) -> Result<Book> {
    let b = read_book(input)?;
    if b.chapters.is_empty() {
        return bad("Non puiden ler texto neste libro: os capítulos están cifrados ou non teñen texto.");
    }
    Ok(b)
}

fn decode_text(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) || bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_xml(bytes);
    }
    match std::str::from_utf8(bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes)) {
        Ok(s) => s.to_string(),
        Err(_) => encoding_rs::WINDOWS_1252.decode(bytes).0.into_owned(),
    }
}

pub(crate) fn write_string(output: &Path, overwrite: bool, s: &str) -> Result<PathBuf> {
    if s.trim().is_empty() {
        return bad("O libro non ten texto: non hai nada que gardar.");
    }
    let mut out = AtomicOutput::new(output, overwrite)?;
    out.write_all(s.as_bytes())?;
    out.commit()
}

// ------------------------------------------------------------------ editar metadatos dun EPUB

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(tag = "kind", content = "path", rename_all = "lowercase")]
pub enum CoverChange {
    #[default]
    Keep,
    Replace(String),
}

pub fn read_meta(path: &Path) -> Result<BookMeta> {
    match crate::formats::extension_of(path).as_deref() {
        Some("epub") => {
            let mut z = open_zip(path)?;
            Ok(load_opf(&mut z)?.meta)
        }
        _ => bad("Só se poden editar os datos dun EPUB."),
    }
}

/// Posición dun elemento no texto: (inicio, fin, etiqueta de apertura, prefixo).
struct Found {
    start: usize,
    end: usize,
    open: String,
    prefix: String,
}

fn find_elem(src: &str, name: &str, from: usize) -> Option<Found> {
    let b = src.as_bytes();
    let mut i = from;
    while let Some(p) = src[i..].find('<') {
        let s = i + p;
        let rest = &src[s + 1..];
        let qend = rest.find(|c: char| c.is_whitespace() || c == '>' || c == '/').unwrap_or(rest.len());
        let q = &rest[..qend];
        i = s + 1;
        if q.starts_with(['/', '!', '?']) || local(q) != name {
            continue;
        }
        // Fin da etiqueta de apertura.
        let mut j = s + 1;
        let mut quote = 0u8;
        while j < b.len() {
            let c = b[j];
            if quote != 0 {
                if c == quote {
                    quote = 0;
                }
            } else if c == b'"' || c == b'\'' {
                quote = c;
            } else if c == b'>' {
                break;
            }
            j += 1;
        }
        if j >= b.len() {
            return None;
        }
        let open = src[s..=j].to_string();
        let prefix = q.rsplit_once(':').map(|(p, _)| format!("{p}:")).unwrap_or_default();
        if open.ends_with("/>") {
            return Some(Found { start: s, end: j + 1, open, prefix });
        }
        let close = format!("</{q}>");
        let end = src[j..].find(&close).map(|e| j + e + close.len())?;
        return Some(Found { start: s, end, open, prefix });
    }
    None
}

/// Cambia (ou crea, ou quita) os elementos `<dc:nome>` do OPF. O primeiro conserva os seus atributos.
fn set_dc(opf: &mut String, name: &str, values: &[String]) {
    let first = find_elem(opf, name, 0);
    let (prefix, open0) = match &first {
        Some(f) => (f.prefix.clone(), Some(f.open.clone())),
        None => ("dc:".to_string(), None),
    };
    // Quita todos.
    let mut removed_first: Option<usize> = None;
    while let Some(f) = find_elem(opf, name, 0) {
        if removed_first.is_none() {
            removed_first = Some(f.start);
        }
        opf.replace_range(f.start..f.end, "");
    }
    if values.is_empty() {
        return;
    }
    let mk = |i: usize, v: &str| {
        let open = match (&open0, i) {
            (Some(o), 0) if !o.ends_with("/>") => o.clone(),
            _ => format!("<{prefix}{name}>"),
        };
        let qname = format!("{prefix}{name}");
        format!("{open}{}</{qname}>", escape(v))
    };
    let xml: String = values.iter().enumerate().map(|(i, v)| mk(i, v)).collect::<Vec<_>>().join("\n    ");
    let at = removed_first.or_else(|| opf.rfind("</metadata>").or_else(|| find_close(opf, "metadata")));
    if let Some(at) = at {
        let pad = if removed_first.is_some() { "" } else { "    " };
        let tail = if removed_first.is_some() { "" } else { "\n  " };
        opf.insert_str(at, &format!("{pad}{xml}{tail}"));
    }
}

fn find_close(src: &str, name: &str) -> Option<usize> {
    let mut from = 0;
    while let Some(p) = src[from..].find("</") {
        let s = from + p;
        let rest = &src[s + 2..];
        let e = rest.find('>')?;
        if local(rest[..e].trim()) == name {
            return Some(s);
        }
        from = s + 2;
    }
    None
}

/// Cambia o `content` dun `<meta name="…">`; baleiro, quítao.
fn set_meta_name(opf: &mut String, name: &str, value: &str) {
    let mut from = 0;
    while let Some(f) = find_elem(opf, "meta", from) {
        let attrs = match tokenize(&f.open).first() {
            Some(Tok::Open { attrs, .. }) => attrs.clone(),
            _ => Vec::new(),
        };
        if attr(&attrs, "name") == Some(name) {
            let new = if value.is_empty() { String::new() } else { format!("<meta name=\"{}\" content=\"{}\"/>", escape(name), escape(value)) };
            opf.replace_range(f.start..f.end, &new);
            return;
        }
        from = f.end;
    }
    if !value.is_empty() {
        if let Some(at) = find_close(opf, "metadata") {
            opf.insert_str(at, &format!("  <meta name=\"{}\" content=\"{}\"/>\n  ", escape(name), escape(value)));
        }
    }
}

fn read_image(path: &Path) -> Result<(Vec<u8>, &'static str)> {
    let bytes = std::fs::read(path)?;
    let img = image::load_from_memory(&bytes).map_err(|_| EngineError::Book("A imaxe da portada non se pode ler.".into()))?;
    let _ = img;
    let mime = match bytes.get(..4) {
        Some([0x89, 0x50, 0x4E, 0x47]) => "image/png",
        Some([0xFF, 0xD8, ..]) => "image/jpeg",
        _ => "",
    };
    if mime.is_empty() {
        // Calquera outro formato pasa a JPEG.
        let rgb = image::load_from_memory(&bytes).map_err(|_| EngineError::Book("A imaxe da portada non se pode ler.".into()))?.to_rgb8();
        let mut buf = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 92).encode_image(&rgb).map_err(EngineError::Image)?;
        return Ok((buf, "image/jpeg"));
    }
    Ok((bytes, mime))
}

/// Garda unha copia do EPUB cos metadatos novos (e a portada nova, se se pide). Só se tocan os campos que cambian.
pub fn write_meta(input: &Path, output: &Path, overwrite: bool, new: &BookMeta, cover_change: &CoverChange) -> Result<PathBuf> {
    ensure_distinct(&[input], output)?;
    if crate::formats::extension_of(input).as_deref() != Some("epub") {
        return bad("Só se poden editar os datos dun EPUB.");
    }
    let mut z = open_zip(input)?;
    let opf = load_opf(&mut z)?;
    let old = opf.meta.clone();
    let mut text = opf.raw.clone();
    let list = |s: &str| -> Vec<String> { s.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect() };
    let one = |s: &str| -> Vec<String> { if s.trim().is_empty() { vec![] } else { vec![s.trim().to_string()] } };
    if old.title.trim() != new.title.trim() {
        set_dc(&mut text, "title", &one(&new.title));
    }
    if old.author.trim() != new.author.trim() {
        set_dc(&mut text, "creator", &list(&new.author));
    }
    if old.language.trim() != new.language.trim() {
        set_dc(&mut text, "language", &one(&new.language));
    }
    if old.publisher.trim() != new.publisher.trim() {
        set_dc(&mut text, "publisher", &one(&new.publisher));
    }
    if old.date.trim() != new.date.trim() {
        set_dc(&mut text, "date", &one(&new.date));
    }
    if old.description.trim() != new.description.trim() {
        set_dc(&mut text, "description", &one(&new.description));
    }
    if old.keywords.trim() != new.keywords.trim() {
        set_dc(&mut text, "subject", &list(&new.keywords));
    }
    if old.series.trim() != new.series.trim() {
        set_meta_name(&mut text, "calibre:series", new.series.trim());
        if new.series.trim().is_empty() {
            set_meta_name(&mut text, "calibre:series_index", "");
        }
    }
    if old.series_index.trim() != new.series_index.trim() && !new.series.trim().is_empty() {
        set_meta_name(&mut text, "calibre:series_index", new.series_index.trim());
    }

    // Portada.
    let mut replaced: HashMap<String, Vec<u8>> = HashMap::new();
    let mut added: Vec<(String, Vec<u8>)> = Vec::new();
    if let CoverChange::Replace(p) = cover_change {
        let (bytes, mime) = read_image(Path::new(p))?;
        let current = cover_item(&opf).cloned();
        let same_kind = current.as_ref().filter(|c| c.media == mime || (matches!(c.media.as_str(), "image/jpeg" | "image/png") && matches!(mime, "image/jpeg" | "image/png")));
        match same_kind {
            Some(c) => {
                // Mesmo sitio e nome: a páxina de portada do libro tamén o amosa.
                let data = if c.media == mime {
                    bytes
                } else {
                    let img = image::load_from_memory(&bytes).map_err(EngineError::Image)?;
                    let mut buf = Vec::new();
                    if c.media == "image/png" {
                        img.write_to(&mut std::io::Cursor::new(&mut buf), image::ImageFormat::Png).map_err(EngineError::Image)?;
                    } else {
                        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 92).encode_image(&img.to_rgb8()).map_err(EngineError::Image)?;
                    }
                    buf
                };
                replaced.insert(c.href.clone(), data);
            }
            None => {
                let ext = ext_of_mime(mime);
                let name = format!("portada-trasno.{ext}");
                let href = if opf.dir.is_empty() { name.clone() } else { format!("{}/{name}", opf.dir) };
                added.push((href, bytes));
                // Quita a marca de portada dos elementos antigos e engade o novo.
                let mut from = 0;
                while let Some(f) = find_elem(&text, "item", from) {
                    let toks = tokenize(&f.open);
                    let props = match toks.first() {
                        Some(Tok::Open { attrs, .. }) => attr(attrs, "properties").map(|s| s.to_string()),
                        _ => None,
                    };
                    if let Some(props) = props.filter(|p| p.split_whitespace().any(|x| x == "cover-image")) {
                        let rest = props.split_whitespace().filter(|x| *x != "cover-image").collect::<Vec<_>>().join(" ");
                        let tag = if rest.is_empty() {
                            f.open.replacen(&format!("properties=\"{props}\""), "", 1).replacen(&format!("properties='{props}'"), "", 1)
                        } else {
                            f.open.replacen(&props, &rest, 1)
                        };
                        text.replace_range(f.start..f.start + f.open.len(), &tag);
                        from = f.start + tag.len();
                    } else {
                        from = f.end;
                    }
                }
                if let Some(at) = find_close(&text, "manifest") {
                    text.insert_str(at, &format!("  <item id=\"portada-trasno\" href=\"{name}\" media-type=\"{mime}\" properties=\"cover-image\"/>\n  "));
                }
                set_meta_name(&mut text, "cover", "portada-trasno");
            }
        }
    }
    if text != opf.raw {
        replaced.insert(opf.path.clone(), text.into_bytes());
    }

    // Copia o paquete: «mimetype» primeiro e sen comprimir; o resto tal cal (sen recomprimir) salvo o que cambia.
    let mut out = AtomicOutput::new(output, overwrite)?;
    {
        let zerr = |e: zip::result::ZipError| EngineError::Book(format!("{e}"));
        let mut w = zip::ZipWriter::new(out.as_file_mut());
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        w.start_file("mimetype", stored).map_err(zerr)?;
        w.write_all(b"application/epub+zip")?;
        for i in 0..z.len() {
            let name = z.by_index_raw(i).map_err(zerr)?.name().to_string();
            if name == "mimetype" {
                continue;
            }
            if let Some(data) = replaced.get(&name) {
                w.start_file(name.as_str(), deflated).map_err(zerr)?;
                w.write_all(data)?;
            } else {
                let f = z.by_index_raw(i).map_err(zerr)?;
                w.raw_copy_file(f).map_err(zerr)?;
            }
        }
        for (name, data) in &added {
            w.start_file(name.as_str(), deflated).map_err(zerr)?;
            w.write_all(data)?;
        }
        w.finish().map_err(zerr)?;
    }
    let done = out.commit()?;
    // Comprobación: abre de novo e ten os datos pedidos.
    let ok = open_zip(&done).and_then(|mut z| load_opf(&mut z)).map(|o| {
        o.meta.title == new.title.trim() || old.title.trim() == new.title.trim() || clean(&new.title) == o.meta.title
    });
    if !matches!(ok, Ok(true)) {
        let _ = std::fs::remove_file(&done);
        return Err(EngineError::EmptyOrCorruptOutput);
    }
    Ok(done)
}

// ------------------------------------------------------------------ extraer imaxes

fn safe_name(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let s: String = base.chars().map(|c| if matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*') || (c as u32) < 32 { '_' } else { c }).collect();
    if s.trim_matches('.').is_empty() { "imaxe".into() } else { s }
}

/// Unha imaxe do libro, para listala antes de sacala.
#[derive(Debug, Clone, Serialize)]
pub struct BookImage {
    /// Ruta dentro do paquete: é como se pide despois.
    pub name: String,
    pub media: String,
    pub bytes: u64,
    pub cover: bool,
}

const FB2_IMAGES: &str = "Os FB2 levan as imaxes dentro do texto: só se pode sacar a portada con «Portada».";

/// As imaxes dun EPUB (a portada primeiro), co seu tamaño.
pub fn images(input: &Path) -> Result<Vec<BookImage>> {
    if crate::formats::extension_of(input).as_deref() == Some("fb2") {
        return bad(FB2_IMAGES);
    }
    let mut z = open_zip(input)?;
    let opf = load_opf(&mut z)?;
    let cover = cover_item(&opf).map(|c| c.href.clone());
    let mut out: Vec<BookImage> = Vec::new();
    for item in opf.items.iter().filter(|i| i.media.starts_with("image/")) {
        if out.iter().any(|o| o.name == item.href) {
            continue;
        }
        let Ok(f) = z.by_name(&item.href) else { continue };
        out.push(BookImage { name: item.href.clone(), media: item.media.clone(), bytes: f.size(), cover: cover.as_deref() == Some(item.href.as_str()) });
    }
    if out.is_empty() {
        return bad("Este libro non ten imaxes.");
    }
    out.sort_by_key(|i| !i.cover);
    Ok(out)
}

/// Os bytes dunha imaxe do libro (só as que o propio libro declara) e o seu tipo.
pub fn image_bytes(input: &Path, name: &str) -> Result<(String, Vec<u8>)> {
    let mut z = open_zip(input)?;
    let opf = load_opf(&mut z)?;
    let item = opf.items.iter().find(|i| i.media.starts_with("image/") && i.href == name).ok_or_else(|| EngineError::Book("Esa imaxe non está no libro.".into()))?;
    let bytes = read_entry(&mut z, &item.href).ok_or_else(|| EngineError::Book("Non puiden ler esa imaxe.".into()))?;
    Ok((item.media.clone(), bytes))
}

fn write_images(dir: &Path, list: Vec<(String, Vec<u8>)>) -> Result<Vec<PathBuf>> {
    std::fs::create_dir_all(dir)?;
    let mut out = Vec::new();
    for (name, bytes) in list {
        let target = unique_in(dir, &name);
        std::fs::write(&target, bytes)?;
        out.push(target);
    }
    Ok(out)
}

/// Garda no cartafol `dir` as imaxes do libro (ou só a portada). Non pisa nada: se o nome existe, engade un número.
pub fn extract_images(input: &Path, dir: &Path, only_cover: bool) -> Result<Vec<PathBuf>> {
    if only_cover {
        if crate::formats::extension_of(input).as_deref() == Some("fb2") {
            return bad(FB2_IMAGES);
        }
        let mut z = open_zip(input)?;
        let opf = load_opf(&mut z)?;
        let Some(c) = cover_item(&opf) else { return bad("Este libro non ten portada.") };
        let bytes = read_entry(&mut z, &c.href).ok_or_else(|| EngineError::Book("Este libro non ten portada.".into()))?;
        return write_images(dir, vec![(format!("portada.{}", ext_of_mime(&c.media)), bytes)]);
    }
    let all: Vec<String> = images(input)?.into_iter().map(|i| i.name).collect();
    extract_selected(input, dir, &all)
}

/// Garda só as imaxes pedidas (as rutas de `images`), sen repetir e na orde pedida.
pub fn extract_selected(input: &Path, dir: &Path, names: &[String]) -> Result<Vec<PathBuf>> {
    if crate::formats::extension_of(input).as_deref() == Some("fb2") {
        return bad(FB2_IMAGES);
    }
    let mut z = open_zip(input)?;
    let opf = load_opf(&mut z)?;
    let mut seen = std::collections::HashSet::new();
    let mut list: Vec<(String, Vec<u8>)> = Vec::new();
    for n in names.iter().filter(|n| seen.insert(n.as_str())) {
        let item = opf.items.iter().find(|i| i.media.starts_with("image/") && &i.href == n).ok_or_else(|| EngineError::Book("Esa imaxe non está no libro.".into()))?;
        if let Some(b) = read_entry(&mut z, &item.href) {
            list.push((safe_name(&item.href), b));
        }
    }
    if list.is_empty() {
        return bad("Non hai ningunha imaxe que sacar.");
    }
    write_images(dir, list)
}

/// Ruta libre dentro de `dir` co nome pedido (ou co nome e un número).
pub fn unique_in(dir: &Path, name: &str) -> PathBuf {
    let p = dir.join(name);
    if !p.exists() {
        return p;
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) => (s.to_string(), format!(".{e}")),
        None => (name.to_string(), String::new()),
    };
    (2..)
        .map(|n| dir.join(format!("{stem}-{n}{ext}")))
        .find(|c| !c.exists())
        .unwrap()
}

/// Escribe a portada nun ficheiro (para amosala).
pub fn write_cover(input: &Path, output: &Path) -> Result<()> {
    let Some((_, bytes)) = cover(input)? else { return bad("Este libro non ten portada.") };
    std::fs::write(output, bytes)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_book() -> Book {
        let mut b = Book::default();
        b.meta = BookMeta { title: "O trasno & o libro".into(), author: "Ana Pena, Brais Rey".into(), language: "gl".into(), publisher: "Editorial Trasno".into(), date: "2024-05-01".into(), description: "Un libro de proba.".into(), keywords: "ficción, proba".into(), series: "Serie A".into(), series_index: "2".into() };
        b.chapters = vec![
            Chapter { title: "Capítulo 1".into(), blocks: vec![
                Block { kind: Kind::Heading, level: 2, plain: "Capítulo 1".into(), md: "Capítulo 1".into() },
                Block { kind: Kind::Para, level: 0, plain: "Era unha noite escura.".into(), md: "Era unha *noite* escura.".into() },
                Block { kind: Kind::Item, level: 0, plain: "un".into(), md: "un".into() },
                Block { kind: Kind::Item, level: 0, plain: "dous".into(), md: "dous".into() },
                Block { kind: Kind::Quote, level: 0, plain: "Dixo: «ola».".into(), md: "Dixo: «ola».".into() },
            ] },
            Chapter { title: "Capítulo 2".into(), blocks: vec![
                Block { kind: Kind::Para, level: 0, plain: "Outro día.".into(), md: "Outro **día**.".into() },
            ] },
        ];
        b
    }

    #[test]
    fn epub_ida_e_volta() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("libro.epub");
        let book = sample_book();
        write_epub(&book, &out, false).unwrap();
        // O primeiro ficheiro do paquete é «mimetype», sen comprimir.
        let mut z = open_zip(&out).unwrap();
        assert_eq!(z.by_index(0).unwrap().name(), "mimetype");
        let info = info(&out).unwrap();
        assert_eq!(info.format, "EPUB");
        assert_eq!(info.version, "3.0");
        assert_eq!(info.chapters, 2);
        assert_eq!(info.meta.title, "O trasno & o libro");
        assert_eq!(info.meta.author, "Ana Pena, Brais Rey");
        assert_eq!(info.meta.keywords, "ficción, proba");
        assert_eq!(info.meta.series, "Serie A");
        let back = read_book(&out).unwrap();
        assert_eq!(back.chapters.len(), 2);
        assert_eq!(back.chapters[0].title, "Capítulo 1");
        assert!(back.chapters[0].blocks.iter().any(|b| b.md == "Era unha *noite* escura."));
        assert!(back.chapters[1].blocks.iter().any(|b| b.md == "Outro **día**."));
        let txt = to_text(&back);
        assert!(txt.contains("Era unha noite escura."));
        assert!(txt.contains("- un\n- dous"));
        let md = to_markdown(&back);
        assert!(md.contains("# O trasno & o libro"));
        assert!(md.contains("## Capítulo 2"));
        assert!(md.contains("Outro **día**."));
    }

    #[test]
    fn convertir_texto_markdown_e_epub() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("novela.txt");
        std::fs::write(&txt, "Capítulo 1\n\nPrimeira liña\nsegunda liña.\n\nCapítulo 2\n\nOutro parágrafo.\n").unwrap();
        let epub = dir.path().join("novela.epub");
        convert(&txt, &epub, false).unwrap();
        let b = read_book(&epub).unwrap();
        assert_eq!(b.meta.title, "novela");
        assert_eq!(b.chapters.len(), 2);
        assert!(b.chapters[0].blocks.iter().any(|x| x.plain == "Primeira liña segunda liña."));
        let md = dir.path().join("guia.md");
        std::fs::write(&md, "# Guía\n\n## Un\n\nTexto con *cursiva*.\n\n- a\n- b\n\n## Dous\n\n> cita\n").unwrap();
        let epub2 = dir.path().join("guia.epub");
        convert(&md, &epub2, false).unwrap();
        let b2 = read_book(&epub2).unwrap();
        assert_eq!(b2.meta.title, "Guía");
        assert_eq!(b2.chapters.len(), 2);
        assert_eq!(b2.chapters[0].title, "Un");
        assert!(b2.chapters[1].blocks.iter().any(|x| x.kind == Kind::Quote));
    }

    #[test]
    fn editar_metadatos_e_portada() {
        let dir = tempfile::tempdir().unwrap();
        let src = dir.path().join("a.epub");
        write_epub(&sample_book(), &src, false).unwrap();
        let mut new = read_meta(&src).unwrap();
        new.title = "Título novo".into();
        new.author = "Carme Sar".into();
        new.language = "es".into();
        new.series = String::new();
        new.publisher = String::new();
        new.keywords = "a, b, c".into();
        let img = dir.path().join("c.png");
        image::DynamicImage::ImageRgb8(image::RgbImage::new(40, 60)).save(&img).unwrap();
        let out = dir.path().join("a-etiquetado.epub");
        write_meta(&src, &out, false, &new, &CoverChange::Replace(img.to_string_lossy().into())).unwrap();
        let got = read_meta(&out).unwrap();
        assert_eq!(got.title, "Título novo");
        assert_eq!(got.author, "Carme Sar");
        assert_eq!(got.language, "es");
        assert_eq!(got.publisher, "");
        assert_eq!(got.series, "");
        assert_eq!(got.keywords, "a, b, c");
        assert_eq!(got.date, "2024-05-01");
        let c = cover(&out).unwrap().unwrap();
        assert_eq!(c.0, "image/png");
        // O orixinal non cambia e o libro segue lendo.
        assert_eq!(read_meta(&src).unwrap().title, "O trasno & o libro");
        assert_eq!(read_book(&out).unwrap().chapters.len(), 2);
        // Un EPUB con portada nova de outro formato leva a imaxe como elemento novo.
        let jpg = dir.path().join("c.jpg");
        image::DynamicImage::ImageRgb8(image::RgbImage::new(30, 30)).save(&jpg).unwrap();
        let out2 = dir.path().join("b.epub");
        write_meta(&src, &out2, false, &read_meta(&src).unwrap(), &CoverChange::Replace(jpg.to_string_lossy().into())).unwrap();
        assert_eq!(cover(&out2).unwrap().unwrap().0, "image/jpeg");
        let imgs = extract_images(&out2, &dir.path().join("imx"), true).unwrap();
        assert_eq!(imgs.len(), 1);
    }

    #[test]
    fn html_a_bloques() {
        let h = "<html><head><title>x</title><style>p{}</style></head><body><h1>Título</h1><p>Un <em>teu</em> e <b>forte</b> &amp; máis&nbsp;texto.<br/>Outra liña</p><ul><li>a</li><li>b</li></ul><blockquote><p>cita</p></blockquote><hr/></body></html>";
        let b = html_to_blocks(&tokenize(h));
        assert_eq!(b[0].kind, Kind::Heading);
        assert_eq!(b[0].plain, "Título");
        assert_eq!(b[1].md, "Un *teu* e **forte** & máis texto.\nOutra liña");
        assert_eq!(b[2].kind, Kind::Item);
        assert_eq!(b[4].kind, Kind::Quote);
        assert_eq!(b[5].kind, Kind::Rule);
    }

    #[test]
    fn fb2_basico() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.fb2");
        std::fs::write(&p, "<?xml version=\"1.0\" encoding=\"utf-8\"?><FictionBook xmlns=\"http://www.gribuser.ru/xml/fictionbook/2.0\" xmlns:l=\"http://www.w3.org/1999/xlink\"><description><title-info><genre>prose</genre><author><first-name>Ana</first-name><last-name>Pena</last-name></author><book-title>Un FB2</book-title><lang>gl</lang><sequence name=\"Serie\" number=\"3\"/></title-info></description><body><section><title><p>Un</p></title><p>Ola <emphasis>mundo</emphasis>.</p><empty-line/><p>Adeus.</p></section><section><title><p>Dous</p></title><p>Fin.</p></section></body></FictionBook>").unwrap();
        let i = info(&p).unwrap();
        assert_eq!(i.format, "FB2");
        assert_eq!(i.meta.title, "Un FB2");
        assert_eq!(i.meta.author, "Ana Pena");
        assert_eq!(i.meta.series, "Serie");
        assert_eq!(i.chapters, 2);
        let out = dir.path().join("l.md");
        convert(&p, &out, false).unwrap();
        let md = std::fs::read_to_string(&out).unwrap();
        assert!(md.contains("Ola *mundo*."));
        let epub = dir.path().join("l.epub");
        convert(&p, &epub, false).unwrap();
        assert_eq!(read_book(&epub).unwrap().chapters.len(), 2);
    }

    #[test]
    fn libro_cifrado_abre_pero_sen_texto() {
        // Non se rexeita: os datos e a portada len, só os capítulos cifrados non se poden ler como texto.
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("d.epub");
        {
            let mut w = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
            let o = zip::write::SimpleFileOptions::default();
            w.start_file("mimetype", o).unwrap();
            w.write_all(b"application/epub+zip").unwrap();
            w.start_file("META-INF/container.xml", o).unwrap();
            w.write_all(b"<container><rootfiles><rootfile full-path=\"OEBPS/c.opf\"/></rootfiles></container>").unwrap();
            w.start_file("OEBPS/c.opf", o).unwrap();
            w.write_all(b"<package version=\"3.0\"><metadata xmlns:dc=\"x\"><dc:title>Cifrado</dc:title><dc:creator>Ana</dc:creator></metadata><manifest><item id=\"a\" href=\"a.xhtml\" media-type=\"application/xhtml+xml\"/></manifest><spine><itemref idref=\"a\"/></spine></package>").unwrap();
            w.start_file("OEBPS/a.xhtml", o).unwrap();
            w.write_all(&[0x8f, 0x12, 0xe3, 0x00, 0x91, 0xaa]).unwrap();
            w.start_file("META-INF/encryption.xml", o).unwrap();
            w.write_all(b"<encryption><EncryptedData><EncryptionMethod Algorithm=\"http://www.w3.org/2001/04/xmlenc#aes128-cbc\"/><CipherData><CipherReference URI=\"OEBPS/a.xhtml\"/></CipherData></EncryptedData></encryption>").unwrap();
            w.finish().unwrap();
        }
        let i = info(&p).unwrap();
        assert_eq!(i.meta.title, "Cifrado");
        assert_eq!(i.chapters, 0);
        let e = convert(&p, &dir.path().join("d.txt"), false).unwrap_err().to_string();
        assert!(e.contains("cifrados"), "{e}");
        // Os datos pódense editar igual.
        let mut m = read_meta(&p).unwrap();
        m.title = "Outro".into();
        write_meta(&p, &dir.path().join("e.epub"), false, &m, &CoverChange::Keep).unwrap();
        assert_eq!(read_meta(&dir.path().join("e.epub")).unwrap().title, "Outro");
    }

    /// EPUB mínimo: documentos (nome, contido XHTML do corpo) na orde do spine.
    fn mini_epub(path: &Path, docs: &[(&str, &str)]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        w.start_file("mimetype", o).unwrap();
        w.write_all(b"application/epub+zip").unwrap();
        w.start_file("META-INF/container.xml", o).unwrap();
        w.write_all(b"<container><rootfiles><rootfile full-path=\"c.opf\"/></rootfiles></container>").unwrap();
        let items: String = docs.iter().map(|(n, _)| format!("<item id=\"{n}\" href=\"{n}.xhtml\" media-type=\"application/xhtml+xml\"/>")).collect();
        let spine: String = docs.iter().map(|(n, _)| format!("<itemref idref=\"{n}\"/>")).collect();
        w.start_file("c.opf", o).unwrap();
        w.write_all(format!("<package version=\"3.0\"><metadata xmlns:dc=\"x\"><dc:title>T</dc:title></metadata><manifest>{items}</manifest><spine>{spine}</spine></package>").as_bytes()).unwrap();
        for (n, body) in docs {
            w.start_file(format!("{n}.xhtml"), o).unwrap();
            w.write_all(format!("<html><body>{body}</body></html>").as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn capitulos_do_visor_coinciden_co_indice_aínda_con_portada_sen_texto() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.epub");
        // A portada (só unha imaxe) e unha páxina en branco non son capítulos.
        mini_epub(&p, &[("portada", "<img src=\"c.jpg\"/>"), ("a", "<h1>Un</h1><p>Primeiro.</p>"), ("branco", "<p> </p>"), ("b", "<h1>Dous</h1><p>Segundo.</p>"), ("c", "<h1>Tres</h1><p>Terceiro.</p>")]);
        let o = outline(&p).unwrap();
        assert_eq!(o.titles, vec!["Un", "Dous", "Tres"]);
        for (i, (t, txt)) in [("Un", "Primeiro."), ("Dous", "Segundo."), ("Tres", "Terceiro.")].iter().enumerate() {
            let c = chapter(&p, i).unwrap();
            assert_eq!(&c.title, t, "capítulo {i}");
            assert!(c.blocks.iter().any(|b| b.plain == *txt), "capítulo {i}: {:?}", c.blocks);
        }
        assert!(chapter(&p, 3).is_err());
    }

    #[test]
    fn paragrafo_dentro_de_item_segue_sendo_item() {
        let b = html_to_blocks(&tokenize("<ul><li><p>a</p></li><li><p>b</p></li></ul><p>fin</p>"));
        let k: Vec<_> = b.iter().map(|x| (x.kind, x.plain.as_str())).collect();
        assert_eq!(k, vec![(Kind::Item, "a"), (Kind::Item, "b"), (Kind::Para, "fin")]);
    }

    #[test]
    fn titulos_de_capitulo_en_texto_plano_sen_falsos_positivos() {
        for ok in ["Capítulo 3", "CHAPTER IV", "Parte 2", "Part II", "Prólogo"] {
            assert!(chapter_line(ok), "{ok}");
        }
        for no in ["Parte de la gente no lo sabe", "Book clubs are fun", "Part of me wonders", "Capítulo "] {
            assert!(!chapter_line(no), "{no}");
        }
    }

    #[test]
    fn markdown_non_confunde_un_paragrafo_cunha_lista_ou_un_titulo() {
        let mut b = Book::default();
        b.chapters = vec![Chapter { title: String::new(), blocks: vec![
            Block { kind: Kind::Para, level: 0, plain: "- Ola, dixo.".into(), md: "- Ola, dixo.".into() },
            Block { kind: Kind::Para, level: 0, plain: "# 1".into(), md: "# 1".into() },
            Block { kind: Kind::Para, level: 0, plain: "2. Algo".into(), md: "2. Algo".into() },
            Block { kind: Kind::Para, level: 0, plain: "Normal - con guión".into(), md: "Normal - con guión".into() },
        ] }];
        let md = to_markdown(&b);
        assert!(md.contains("\\- Ola, dixo."), "{md}");
        assert!(md.contains("\\# 1"), "{md}");
        assert!(md.contains("2\\. Algo"), "{md}");
        assert!(md.contains("Normal - con guión"), "{md}");
        // E ao volver ler o Markdown, o texto é o mesmo e non hai listas nin títulos.
        let back = book_from_markdown(&md, "x");
        assert!(back.chapters.iter().flat_map(|c| &c.blocks).all(|x| x.kind == Kind::Para), "{:?}", back.chapters);
    }

    #[test]
    fn markdown_a_epub_quita_as_ligazons_e_respeita_os_escapes() {
        let b = book_from_markdown("Mira [esta web](http://x.y) e ![foto](a.png) ou \\# isto.", "t");
        assert_eq!(b.chapters[0].blocks[0].plain, "Mira esta web e  ou # isto.");
        let html = inline_html(&b.chapters[0].blocks[0].md);
        assert!(html.contains("esta web") && !html.contains("http") && html.contains("# isto") && !html.contains('\\'), "{html}");
    }

    #[test]
    fn cabeceira_xml_mal_formada_non_rompe() {
        // Unha comilla non ASCII tras «encoding=» non pode facer que o programa caia.
        let s = decode_xml("<?xml version=\"1.0\" encoding=é?><a>ola</a>".as_bytes());
        assert!(s.contains("ola"));
    }

    #[test]
    fn idioma_con_comillas_non_rompe_o_xml_do_epub() {
        let dir = tempfile::tempdir().unwrap();
        let out = dir.path().join("x.epub");
        let mut b = book_from_text("Ola\n\nMundo", "T");
        b.meta.language = "g\"l<&".into();
        write_epub(&b, &out, false).unwrap();
        assert_eq!(info(&out).unwrap().chapters, 1);
    }

    #[test]
    fn lista_e_saca_so_as_imaxes_elixidas() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("l.epub");
        let o = zip::write::SimpleFileOptions::default();
        let mut w = zip::ZipWriter::new(std::fs::File::create(&p).unwrap());
        w.start_file("mimetype", o).unwrap();
        w.write_all(b"application/epub+zip").unwrap();
        w.start_file("META-INF/container.xml", o).unwrap();
        w.write_all(b"<container><rootfiles><rootfile full-path=\"c.opf\"/></rootfiles></container>").unwrap();
        w.start_file("c.opf", o).unwrap();
        w.write_all(b"<package version=\"3.0\"><metadata xmlns:dc=\"x\"><dc:title>T</dc:title></metadata><manifest>\
            <item id=\"d\" href=\"d.xhtml\" media-type=\"application/xhtml+xml\"/>\
            <item id=\"a\" href=\"img/a.png\" media-type=\"image/png\"/>\
            <item id=\"b\" href=\"img/b.jpg\" media-type=\"image/jpeg\"/>\
            <item id=\"c\" href=\"img/c.jpg\" media-type=\"image/jpeg\" properties=\"cover-image\"/></manifest><spine><itemref idref=\"d\"/></spine></package>").unwrap();
        w.start_file("d.xhtml", o).unwrap();
        w.write_all(b"<html><body><p>Texto</p></body></html>").unwrap();
        for (n, len) in [("img/a.png", 3usize), ("img/b.jpg", 5), ("img/c.jpg", 7)] {
            w.start_file(n, o).unwrap();
            w.write_all(&vec![1u8; len]).unwrap();
        }
        w.finish().unwrap();

        let list = images(&p).unwrap();
        assert_eq!(list.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), vec!["img/c.jpg", "img/a.png", "img/b.jpg"], "a portada vai primeiro");
        assert!(list[0].cover && !list[1].cover);
        assert_eq!(list[1].bytes, 3);

        let out = dir.path().join("sacadas");
        let got = extract_selected(&p, &out, &["img/b.jpg".into(), "img/b.jpg".into(), "img/a.png".into()]).unwrap();
        assert_eq!(got.len(), 2, "sen repetir");
        assert_eq!(std::fs::read(&got[0]).unwrap().len(), 5);
        assert_eq!(std::fs::read_dir(&out).unwrap().count(), 2, "só as elixidas");
        // Unha imaxe que o libro non declara non se saca (nin se sae do paquete).
        assert!(extract_selected(&p, &out, &["d.xhtml".into()]).is_err());
        assert!(extract_selected(&p, &out, &["../x.png".into()]).is_err());
        assert!(extract_selected(&p, &out, &[]).is_err());
        assert_eq!(image_bytes(&p, "img/c.jpg").unwrap().1.len(), 7);
        assert!(image_bytes(&p, "c.opf").is_err());
    }
}
