//! Documentos de Office (DOCX, ODT, PPTX, ODP, XLSX, ODS) lidos como texto, sen precisar Microsoft Office nin LibreOffice.
//!
//! Só se le o texto e a súa orde: títulos, parágrafos, listas, táboas (cada fila nunha liña), diapositivas con notas e follas de
//! cálculo. Non leva maquetación, imaxes nin estilos. Para ver o documento tal cal hai que usar `office` (Office ou LibreOffice).
//! Os documentos con contrasinal ou nos formatos antigos (DOC, XLS, PPT, RTF) non se len.

use crate::ebook::{open_zip, read_text, tokenize, unescape, write_epub, write_string, Acc, Block, Book, BookMeta, Chapter, Kind, Tok, Zip};
use crate::error::{EngineError, Result};
use crate::integrity::ensure_distinct;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

pub const TEXT_EXTS: &[&str] = &["docx", "docm", "odt", "pptx", "pptm", "ppsx", "odp", "xlsx", "xlsm", "ods"];
pub const SHEET_EXTS: &[&str] = &["xlsx", "xlsm", "ods"];

pub fn is_text_ext(ext: &str) -> bool {
    TEXT_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

fn bad<T>(m: &str) -> Result<T> {
    Err(EngineError::Book(m.to_string()))
}

/// Unha folla de cálculo: o nome e as filas (sen celas baleiras ao final de cada fila).
#[derive(Debug, Clone, Default)]
pub struct Sheet {
    pub name: String,
    pub rows: Vec<Vec<String>>,
}

fn open(path: &Path) -> Result<Zip> {
    if path.is_file() {
        let mut head = [0u8; 8];
        if let Ok(mut f) = std::fs::File::open(path) {
            use std::io::Read;
            let _ = f.read(&mut head);
        }
        if head == [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1] {
            return bad("Este documento ten contrasinal ou está nun formato antigo (DOC, XLS, PPT): só se len os DOCX, XLSX, PPTX e OpenDocument sen contrasinal.");
        }
    }
    open_zip(path)
}

/// Valor dun atributo polo nome sen prefixo (o tokenizador pasa os nomes a minúsculas e os valores xa vén sen entidades).
fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let key = key.to_ascii_lowercase();
    attrs.iter().find(|(k, _)| *k == key || k.rsplit(':').next() == Some(key.as_str())).map(|(_, v)| v.as_str())
}

/// O mesmo, co nome completo (con prefixo).
fn attr_exact<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    let key = key.to_ascii_lowercase();
    attrs.iter().find(|(k, _)| *k == key).map(|(_, v)| v.as_str())
}

fn truthy(v: Option<&str>) -> bool {
    !matches!(v, Some("0") | Some("false") | Some("off") | Some("none"))
}

// ------------------------------------------------------------------ pezas comúns

/// Capítulos a partir dos bloques: abre un capítulo cada título do nivel máis alto que haxa.
fn chapters_from_blocks(blocks: Vec<Block>) -> Vec<Chapter> {
    let Some(min) = blocks.iter().filter(|b| b.kind == Kind::Heading).map(|b| b.level).min() else {
        return if blocks.is_empty() { vec![] } else { vec![Chapter { title: String::new(), blocks }] };
    };
    let mut out: Vec<Chapter> = Vec::new();
    let mut cur = Chapter::default();
    for b in blocks {
        if b.kind == Kind::Heading && b.level == min {
            if !cur.blocks.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            cur = Chapter { title: b.plain.clone(), blocks: vec![b] };
        } else {
            cur.blocks.push(b);
        }
    }
    if !cur.blocks.is_empty() {
        out.push(cur);
    }
    out
}

/// Se o documento empeza co seu propio título, non se repite: vai nos datos do libro.
fn drop_title_echo(book: &mut Book) {
    let t = book.meta.title.trim().to_lowercase();
    if t.is_empty() {
        return;
    }
    if let Some(c) = book.chapters.first_mut() {
        if c.blocks.first().map(|b| b.kind == Kind::Heading && b.plain.trim().to_lowercase() == t).unwrap_or(false) {
            c.blocks.remove(0);
            c.title.clear();
        }
        if c.blocks.is_empty() {
            book.chapters.remove(0);
        }
    }
}

fn row_block(cells: &[(String, String)]) -> Option<Block> {
    if cells.iter().all(|c| c.0.trim().is_empty()) {
        return None;
    }
    Some(Block { kind: Kind::Para, level: 0, plain: cells.iter().map(|c| c.0.as_str()).collect::<Vec<_>>().join(" | "), md: cells.iter().map(|c| c.1.as_str()).collect::<Vec<_>>().join(" | ") })
}

fn cell_of(blocks: &mut Vec<Block>) -> (String, String) {
    let b = std::mem::take(blocks);
    (b.iter().map(|x| x.plain.replace('\n', " ")).collect::<Vec<_>>().join(" "), b.iter().map(|x| x.md.replace('\n', " ")).collect::<Vec<_>>().join(" "))
}

fn core_meta(z: &mut Zip, stem: &str) -> BookMeta {
    let mut m = BookMeta::default();
    if let Some(x) = read_text(z, "docProps/core.xml") {
        let toks = tokenize(&x);
        for (name, slot) in [("title", &mut m.title), ("creator", &mut m.author), ("language", &mut m.language), ("subject", &mut m.description), ("keywords", &mut m.keywords)] {
            if let Some(e) = crate::ebook::elements(&toks, name).first() {
                *slot = e.text.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
    }
    if m.title.is_empty() {
        m.title = stem.to_string();
    }
    m
}

fn odf_meta(z: &mut Zip, stem: &str) -> BookMeta {
    let mut m = BookMeta::default();
    if let Some(x) = read_text(z, "meta.xml") {
        let toks = tokenize(&x);
        for (name, slot) in [("title", &mut m.title), ("creator", &mut m.author), ("language", &mut m.language), ("subject", &mut m.description)] {
            if let Some(e) = crate::ebook::elements(&toks, name).first() {
                *slot = e.text.split_whitespace().collect::<Vec<_>>().join(" ");
            }
        }
    }
    if m.title.is_empty() {
        m.title = stem.to_string();
    }
    m
}

// ------------------------------------------------------------------ DOCX

/// Estilo → (tipo de bloque, nivel), polo nome do estilo (en inglés en `styles.xml`) e os estilos en que se basea.
fn docx_styles(z: &mut Zip) -> HashMap<String, (String, Option<String>)> {
    let mut out = HashMap::new();
    let Some(x) = read_text(z, "word/styles.xml") else { return out };
    let mut cur: Option<String> = None;
    let mut name = String::new();
    let mut based: Option<String> = None;
    for t in tokenize(&x) {
        match t {
            Tok::Open { name: n, attrs, .. } if n == "style" => {
                cur = attr(&attrs, "styleId").map(|s| s.to_string());
                name.clear();
                based = None;
            }
            Tok::Open { name: n, attrs, .. } if n == "name" && cur.is_some() => name = attr(&attrs, "val").unwrap_or("").to_lowercase(),
            Tok::Open { name: n, attrs, .. } if n == "basedon" && cur.is_some() => based = attr(&attrs, "val").map(|s| s.to_string()),
            Tok::Close(n) if n == "style" => {
                if let Some(id) = cur.take() {
                    out.insert(id, (name.clone(), based.take()));
                }
            }
            _ => {}
        }
    }
    out
}

fn style_kind(id: &str, styles: &HashMap<String, (String, Option<String>)>) -> (Kind, u8) {
    let mut cur = id.to_string();
    for _ in 0..6 {
        let (name, based) = match styles.get(&cur) {
            Some((n, b)) => (n.clone(), b.clone()),
            None => (cur.to_lowercase(), None),
        };
        let name = name.replace(['_', '-'], " ");
        if let Some(n) = name.strip_prefix("heading").map(|r| r.trim()).and_then(|r| r.parse::<u8>().ok()) {
            return (Kind::Heading, n.clamp(1, 6));
        }
        if name == "title" {
            return (Kind::Heading, 1);
        }
        if name == "quote" || name == "intense quote" || name == "block text" {
            return (Kind::Quote, 0);
        }
        if name.starts_with("list paragraph") || name.starts_with("list bullet") || name.starts_with("list number") {
            return (Kind::Item, 0);
        }
        match based {
            Some(b) => cur = b,
            None => break,
        }
    }
    (Kind::Para, 0)
}

fn docx_blocks(toks: &[Tok], styles: &HashMap<String, (String, Option<String>)>) -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    let mut acc = Acc::default();
    let (mut in_p, mut in_ppr, mut in_rpr, mut in_t) = (false, false, false, false);
    let (mut em, mut strong) = (false, false);
    let (mut kind, mut level, mut numbered) = (Kind::Para, 0u8, false);
    let mut tbl = 0u32;
    let mut in_cell = false;
    let mut cell: Vec<Block> = Vec::new();
    let mut row: Vec<(String, String)> = Vec::new();
    for t in toks {
        match t {
            Tok::Open { name, attrs, empty } => match name.as_str() {
                "p" => {
                    in_p = !*empty;
                    acc = Acc::default();
                    kind = Kind::Para;
                    level = 0;
                    numbered = false;
                    if *empty {
                        // párrafo baleiro
                    }
                }
                "ppr" if !*empty => in_ppr = true,
                "rpr" if !*empty => in_rpr = true,
                "pstyle" if in_ppr => {
                    if let Some(id) = attr(attrs, "val") {
                        (kind, level) = style_kind(id, styles);
                    }
                }
                "outlinelvl" if in_ppr && kind == Kind::Para => {
                    if let Some(n) = attr(attrs, "val").and_then(|v| v.parse::<u8>().ok()).filter(|n| *n < 9) {
                        (kind, level) = (Kind::Heading, (n + 1).min(6));
                    }
                }
                "numid" if in_ppr => numbered = attr(attrs, "val") != Some("0"),
                "b" | "bcs" if in_rpr && !in_ppr => strong = truthy(attr(attrs, "val")),
                "i" | "ics" if in_rpr && !in_ppr => em = truthy(attr(attrs, "val")),
                "r" => (em, strong) = (false, false),
                "t" if in_p && !*empty => in_t = true,
                "tab" if in_p && !in_ppr && !in_rpr => acc.push(" ", em, strong, false),
                "br" | "cr" if in_p && attr_exact(attrs, "w:type") != Some("page") => acc.push("\n", em, strong, true),
                "tbl" => tbl += 1,
                "tr" if tbl == 1 => row.clear(),
                "tc" if tbl == 1 => {
                    in_cell = true;
                    cell.clear();
                }
                _ => {}
            },
            Tok::Text(s) if in_t && in_p => acc.push(&unescape(s), em, strong, false),
            Tok::Close(name) => match name.as_str() {
                "t" => in_t = false,
                "rpr" => in_rpr = false,
                "ppr" => in_ppr = false,
                "p" => {
                    in_p = false;
                    let k = if numbered && kind == Kind::Para { Kind::Item } else { kind };
                    if let Some(b) = acc.take(k, level) {
                        if in_cell {
                            cell.push(b);
                        } else {
                            out.push(b);
                        }
                    }
                }
                "tc" if tbl == 1 => {
                    in_cell = false;
                    row.push(cell_of(&mut cell));
                }
                "tr" if tbl == 1 => {
                    if let Some(b) = row_block(&row) {
                        out.push(b);
                    }
                    row.clear();
                }
                "tbl" => tbl = tbl.saturating_sub(1),
                _ => {}
            },
            _ => {}
        }
    }
    out
}

fn read_docx(z: &mut Zip, stem: &str) -> Result<Book> {
    let Some(doc) = read_text(z, "word/document.xml") else { return bad("Este DOCX non ten texto que ler.") };
    let styles = docx_styles(z);
    let blocks = docx_blocks(&tokenize(&doc), &styles);
    let mut book = Book { meta: core_meta(z, stem), chapters: chapters_from_blocks(blocks), cover: None };
    drop_title_echo(&mut book);
    Ok(book)
}

// ------------------------------------------------------------------ ODF (ODT e ODP)

/// Nome de estilo de texto → (cursiva, negra), polos estilos automáticos do documento.
fn odf_styles(toks: &[Tok]) -> HashMap<String, (bool, bool)> {
    let mut out = HashMap::new();
    let mut cur: Option<String> = None;
    for t in toks {
        match t {
            Tok::Open { name, attrs, .. } if name == "style" => cur = attr(attrs, "name").map(|s| s.to_string()),
            Tok::Open { name, attrs, .. } if name == "text-properties" => {
                if let Some(n) = &cur {
                    let strong = attr(attrs, "font-weight").map(|v| v == "bold" || v.parse::<u32>().map(|w| w >= 600).unwrap_or(false)).unwrap_or(false);
                    let em = attr(attrs, "font-style").map(|v| v == "italic" || v == "oblique").unwrap_or(false);
                    if em || strong {
                        out.insert(n.clone(), (em, strong));
                    }
                }
            }
            Tok::Close(n) if n == "style" => cur = None,
            _ => {}
        }
    }
    out
}

#[derive(Debug, Clone, Default)]
struct OdfBlock {
    block: Option<Block>,
    page: usize,
    title: bool,
    notes: bool,
}

/// Recorre un `content.xml` de OpenDocument (texto ou presentación) e devolve os bloques co seu contexto.
fn odf_walk(toks: &[Tok]) -> Vec<OdfBlock> {
    let styles = odf_styles(toks);
    let mut out: Vec<OdfBlock> = Vec::new();
    let mut acc = Acc::default();
    let mut spans: Vec<(bool, bool)> = Vec::new();
    let (mut kind, mut level) = (Kind::Para, 0u8);
    let mut in_p = false;
    let mut skip = 0u32; // notas ao pé, comentarios e cambios borrados
    let mut list = 0u32;
    let mut tbl = 0u32;
    let mut in_cell = false;
    let mut cell: Vec<Block> = Vec::new();
    let mut row: Vec<(String, String)> = Vec::new();
    let mut page = 0usize;
    let mut frames: Vec<String> = Vec::new();
    let mut notes = 0u32;
    let cur = |spans: &Vec<(bool, bool)>| spans.last().copied().unwrap_or((false, false));
    for t in toks {
        match t {
            Tok::Open { name, attrs, empty } => match name.as_str() {
                "note" | "annotation" | "tracked-changes" if !*empty => skip += 1,
                "page" if skip == 0 => page += 1,
                "notes" if !*empty => notes += 1,
                "frame" if !*empty => frames.push(attr(attrs, "class").unwrap_or("").to_string()),
                "list" if !*empty => list += 1,
                "table" if !*empty => tbl += 1,
                "table-row" if tbl == 1 => row.clear(),
                "table-cell" | "covered-table-cell" if tbl == 1 => {
                    if *empty {
                        row.push((String::new(), String::new()));
                    } else {
                        in_cell = true;
                        cell.clear();
                    }
                }
                "h" | "p" if skip == 0 && !*empty => {
                    in_p = true;
                    acc = Acc::default();
                    spans.clear();
                    if name == "h" {
                        kind = Kind::Heading;
                        level = attr(attrs, "outline-level").and_then(|v| v.parse::<u8>().ok()).unwrap_or(1).clamp(1, 6);
                    } else {
                        let st = attr(attrs, "style-name").unwrap_or("").to_lowercase();
                        kind = if st.contains("quotation") || st.starts_with("quote") { Kind::Quote } else { Kind::Para };
                        level = 0;
                    }
                }
                "span" if in_p && !*empty => {
                    let s = attr(attrs, "style-name").and_then(|n| styles.get(n)).copied().unwrap_or((false, false));
                    let p = cur(&spans);
                    spans.push((p.0 || s.0, p.1 || s.1));
                }
                "s" if in_p => {
                    let n = attr(attrs, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(200);
                    let (e, b) = cur(&spans);
                    acc.push(&" ".repeat(n), e, b, false);
                }
                "tab" if in_p => acc.push(" ", cur(&spans).0, cur(&spans).1, false),
                "line-break" if in_p => acc.push("\n", cur(&spans).0, cur(&spans).1, true),
                _ => {}
            },
            Tok::Text(s) if in_p && skip == 0 => {
                let (e, b) = cur(&spans);
                acc.push(&unescape(s), e, b, false);
            }
            Tok::Close(name) => match name.as_str() {
                "note" | "annotation" | "tracked-changes" => skip = skip.saturating_sub(1),
                "notes" => notes = notes.saturating_sub(1),
                "frame" => {
                    frames.pop();
                }
                "list" => list = list.saturating_sub(1),
                "span" => {
                    spans.pop();
                }
                "h" | "p" if in_p => {
                    in_p = false;
                    let hide = frames.iter().any(|c| matches!(c.as_str(), "page-number" | "footer" | "date-time" | "header"));
                    let k = if list > 0 && kind == Kind::Para { Kind::Item } else if notes > 0 && kind == Kind::Para { Kind::Quote } else { kind };
                    if let Some(b) = acc.take(k, level) {
                        if in_cell {
                            cell.push(b);
                        } else if !hide {
                            let title = frames.iter().any(|c| c == "title");
                            out.push(OdfBlock { block: Some(b), page, title, notes: notes > 0 });
                        }
                    }
                }
                "table-cell" | "covered-table-cell" if tbl == 1 && in_cell => {
                    in_cell = false;
                    row.push(cell_of(&mut cell));
                }
                "table-row" if tbl == 1 => {
                    if let Some(b) = row_block(&row) {
                        out.push(OdfBlock { block: Some(b), page, title: false, notes: false });
                    }
                    row.clear();
                }
                "table" => tbl = tbl.saturating_sub(1),
                _ => {}
            },
            _ => {}
        }
    }
    out
}

fn read_odt(z: &mut Zip, stem: &str) -> Result<Book> {
    let Some(x) = read_text(z, "content.xml") else { return bad("Este ODT non ten texto que ler.") };
    let blocks: Vec<Block> = odf_walk(&tokenize(&x)).into_iter().filter_map(|b| b.block).collect();
    let mut book = Book { meta: odf_meta(z, stem), chapters: chapters_from_blocks(blocks), cover: None };
    drop_title_echo(&mut book);
    Ok(book)
}

/// Unha diapositiva: o título (se o ten) vai de título do capítulo; o resto, o corpo; as notas, citas.
fn slide_chapter(n: usize, title: Vec<String>, body: Vec<Block>) -> Option<Chapter> {
    if body.is_empty() && title.is_empty() {
        return None;
    }
    let title = title.join(" ").split_whitespace().collect::<Vec<_>>().join(" ");
    let mut blocks = Vec::new();
    let shown = if title.is_empty() { n.to_string() } else { title.clone() };
    if !title.is_empty() {
        blocks.push(Block { kind: Kind::Heading, level: 1, plain: title.clone(), md: title.replace('\\', "\\\\").replace('*', "\\*") });
    }
    blocks.extend(body);
    Some(Chapter { title: shown, blocks })
}

fn read_odp(z: &mut Zip, stem: &str) -> Result<Book> {
    let Some(x) = read_text(z, "content.xml") else { return bad("Este ODP non ten texto que ler.") };
    let all = odf_walk(&tokenize(&x));
    let pages = all.iter().map(|b| b.page).max().unwrap_or(0);
    let mut chapters = Vec::new();
    for p in 1..=pages {
        let mut title = Vec::new();
        let mut body = Vec::new();
        for b in all.iter().filter(|b| b.page == p) {
            let Some(blk) = &b.block else { continue };
            if b.title && !b.notes {
                title.push(blk.plain.replace('\n', " "));
            } else {
                body.push(blk.clone());
            }
        }
        if let Some(c) = slide_chapter(p, title, body) {
            chapters.push(c);
        }
    }
    Ok(Book { meta: odf_meta(z, stem), chapters, cover: None })
}

// ------------------------------------------------------------------ PPTX

fn rels(z: &mut Zip, path: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    let Some(x) = read_text(z, path) else { return out };
    let dir = path.rsplit_once("_rels/").map(|(d, _)| d.to_string()).unwrap_or_default();
    for t in tokenize(&x) {
        if let Tok::Open { name, attrs, .. } = t {
            if name == "relationship" {
                if let (Some(id), Some(target)) = (attr_exact(&attrs, "Id"), attr_exact(&attrs, "Target")) {
                    out.insert(id.to_string(), crate::ebook::resolve(&dir, target));
                }
            }
        }
    }
    out
}

fn slide_paths(z: &mut Zip) -> Vec<String> {
    let map = rels(z, "ppt/_rels/presentation.xml.rels");
    let mut out = Vec::new();
    if let Some(x) = read_text(z, "ppt/presentation.xml") {
        for t in tokenize(&x) {
            if let Tok::Open { name, attrs, .. } = t {
                if name == "sldid" {
                    if let Some(p) = attr_exact(&attrs, "r:id").and_then(|id| map.get(id)) {
                        out.push(p.clone());
                    }
                }
            }
        }
    }
    if out.is_empty() {
        let mut v: Vec<(u32, String)> = z
            .file_names()
            .filter_map(|n| {
                let k = n.strip_prefix("ppt/slides/slide")?.strip_suffix(".xml")?;
                Some((k.parse().ok()?, n.to_string()))
            })
            .collect();
        v.sort();
        out = v.into_iter().map(|x| x.1).collect();
    }
    out
}

/// O texto dunha diapositiva ou das súas notas: (títulos, corpo).
fn pptx_shapes(toks: &[Tok], notes_page: bool) -> (Vec<String>, Vec<Block>) {
    let mut title = Vec::new();
    let mut body: Vec<Block> = Vec::new();
    let mut acc = Acc::default();
    let (mut em, mut strong) = (false, false);
    let mut shapes: Vec<String> = Vec::new(); // tipo de cada forma aberta
    let (mut in_p, mut in_t, mut in_fld) = (false, false, false);
    let mut item = false;
    let mut tbl = 0u32;
    let mut in_cell = false;
    let mut cell: Vec<Block> = Vec::new();
    let mut row: Vec<(String, String)> = Vec::new();
    let shape_kind = |shapes: &Vec<String>| shapes.iter().rev().find(|k| !k.is_empty()).cloned().unwrap_or_default();
    for t in toks {
        match t {
            Tok::Open { name, attrs, empty } => match name.as_str() {
                "sp" if !*empty => shapes.push(String::new()),
                "ph" => {
                    let ty = attr(attrs, "type").unwrap_or("body").to_string();
                    if let Some(last) = shapes.last_mut() {
                        *last = ty;
                    }
                }
                "p" if !*empty => {
                    in_p = true;
                    acc = Acc::default();
                    item = false;
                }
                "ppr" => item = attr(attrs, "lvl").and_then(|v| v.parse::<u8>().ok()).unwrap_or(0) > 0,
                "buchar" | "buautonum" => item = true,
                "bunone" => item = false,
                "r" => (em, strong) = (false, false),
                "rpr" => {
                    strong = attr(attrs, "b") == Some("1");
                    em = attr(attrs, "i") == Some("1");
                }
                "fld" if !*empty => in_fld = true,
                "t" if in_p && !*empty => in_t = true,
                "br" if in_p => acc.push("\n", em, strong, true),
                "tbl" => tbl += 1,
                "tr" if tbl == 1 => row.clear(),
                "tc" if tbl == 1 => {
                    in_cell = true;
                    cell.clear();
                }
                _ => {}
            },
            Tok::Text(s) if in_t && in_p && !in_fld => acc.push(&unescape(s), em, strong, false),
            Tok::Close(name) => match name.as_str() {
                "t" => in_t = false,
                "fld" => in_fld = false,
                "sp" => {
                    shapes.pop();
                }
                "p" if in_p => {
                    in_p = false;
                    let kind = shape_kind(&shapes);
                    let hide = matches!(kind.as_str(), "sldNum" | "ftr" | "dt" | "hdr" | "sldImg");
                    let is_title = kind == "title" || kind == "ctrTitle";
                    let want = if notes_page { kind == "body" } else { !hide };
                    if let Some(b) = acc.take(if item { Kind::Item } else { Kind::Para }, 0) {
                        if in_cell {
                            cell.push(b);
                        } else if want {
                            if is_title && !notes_page {
                                title.push(b.plain.replace('\n', " "));
                            } else {
                                body.push(b);
                            }
                        }
                    }
                }
                "tc" if tbl == 1 => {
                    in_cell = false;
                    row.push(cell_of(&mut cell));
                }
                "tr" if tbl == 1 => {
                    if let Some(b) = row_block(&row) {
                        body.push(b);
                    }
                    row.clear();
                }
                "tbl" => tbl = tbl.saturating_sub(1),
                _ => {}
            },
            _ => {}
        }
    }
    (title, body)
}

fn read_pptx(z: &mut Zip, stem: &str) -> Result<Book> {
    let slides = slide_paths(z);
    if slides.is_empty() {
        return bad("Esta presentación non ten diapositivas que ler.");
    }
    let mut chapters = Vec::new();
    for (i, path) in slides.iter().enumerate() {
        let Some(x) = read_text(z, path) else { continue };
        let (title, mut body) = pptx_shapes(&tokenize(&x), false);
        // Notas do orador: a diapositiva apunta a elas polas súas relacións.
        let (dir, file) = path.rsplit_once('/').unwrap_or(("", path));
        let relp = format!("{dir}/_rels/{file}.rels");
        if let Some(note) = rels(z, &relp).values().find(|t| t.contains("notesSlides/")).cloned() {
            if let Some(nx) = read_text(z, &note) {
                for mut b in pptx_shapes(&tokenize(&nx), true).1 {
                    b.kind = Kind::Quote;
                    body.push(b);
                }
            }
        }
        if let Some(c) = slide_chapter(i + 1, title, body) {
            chapters.push(c);
        }
    }
    Ok(Book { meta: core_meta(z, stem), chapters, cover: None })
}

// ------------------------------------------------------------------ follas de cálculo

fn col_index(r: &str) -> Option<usize> {
    let letters: String = r.chars().take_while(|c| c.is_ascii_alphabetic()).collect();
    if letters.is_empty() {
        return None;
    }
    Some(letters.to_ascii_uppercase().bytes().fold(0usize, |a, b| a * 26 + (b - b'A' + 1) as usize) - 1)
}

/// Días desde 1970-01-01 → (ano, mes, día) (calendario gregoriano).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z.rem_euclid(146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let mp = if m > 2 { m - 3 } else { m + 9 } as i64;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// Data (e hora, se a hai) dun número de serie de Excel.
fn excel_date(serial: f64, date1904: bool) -> String {
    let days = serial.floor();
    let secs = ((serial - days) * 86400.0).round() as i64;
    let (days, secs) = if secs >= 86400 { (days as i64 + 1, 0) } else { (days as i64, secs) };
    let time = if secs > 0 { if secs % 60 == 0 { format!("{:02}:{:02}", secs / 3600, secs % 3600 / 60) } else { format!("{:02}:{:02}:{:02}", secs / 3600, secs % 3600 / 60, secs % 60) } } else { String::new() };
    if days == 0 && !time.is_empty() {
        return time;
    }
    let base = if date1904 { days_from_civil(1904, 1, 1) } else { days_from_civil(1899, 12, 30) };
    let (y, m, d) = civil_from_days(base + days);
    let date = format!("{y:04}-{m:02}-{d:02}");
    if time.is_empty() { date } else { format!("{date} {time}") }
}

fn is_date_format(id: u32, custom: &HashMap<u32, String>) -> bool {
    if matches!(id, 14..=22 | 27..=36 | 45..=47 | 50..=58) {
        return true;
    }
    let Some(code) = custom.get(&id) else { return false };
    let mut plain = String::new();
    let (mut quote, mut bracket, mut esc) = (false, false, false);
    for c in code.chars() {
        if esc {
            esc = false;
        } else if c == '\\' {
            esc = true;
        } else if c == '"' {
            quote = !quote;
        } else if c == '[' {
            bracket = true;
        } else if c == ']' {
            bracket = false;
        } else if !quote && !bracket {
            plain.push(c.to_ascii_lowercase());
        }
    }
    !plain.contains(['0', '#']) && plain.contains(['y', 'd', 'h', 's'])
}

/// Un número como o amosa Excel (15 cifras significativas, sen o ruído dos decimais binarios).
fn tidy_number(raw: &str) -> String {
    let Ok(x) = raw.trim().parse::<f64>() else { return raw.trim().to_string() };
    if x == 0.0 || !x.is_finite() || x.abs() < 1e-5 || x.abs() >= 1e15 {
        return raw.trim().to_string();
    }
    let digits = 14 - x.abs().log10().floor() as i32;
    let f = 10f64.powi(digits);
    let r = (x * f).round() / f;
    if r == r.trunc() && r.abs() < 1e15 { format!("{}", r as i64) } else { format!("{r}") }
}

fn xlsx_sheets(z: &mut Zip) -> Result<Vec<Sheet>> {
    let Some(wb) = read_text(z, "xl/workbook.xml") else { return bad("Este XLSX non ten folla de cálculo que ler.") };
    let map = rels(z, "xl/_rels/workbook.xml.rels");
    let wbt = tokenize(&wb);
    let date1904 = wbt.iter().any(|t| matches!(t, Tok::Open { name, attrs, .. } if name == "workbookpr" && matches!(attr(attrs, "date1904"), Some("1") | Some("true"))));
    let mut list: Vec<(String, String)> = Vec::new();
    for t in &wbt {
        if let Tok::Open { name, attrs, .. } = t {
            if name == "sheet" {
                let n = attr(attrs, "name").unwrap_or("").to_string();
                if let Some(p) = attr_exact(attrs, "r:id").and_then(|id| map.get(id)) {
                    list.push((n, p.clone()));
                }
            }
        }
    }
    // Textos compartidos.
    let mut shared: Vec<String> = Vec::new();
    if let Some(x) = read_text(z, "xl/sharedStrings.xml") {
        let (mut in_si, mut in_t, mut skip) = (false, false, 0u32);
        let mut cur = String::new();
        for t in tokenize(&x) {
            match t {
                Tok::Open { name, empty, .. } => match name.as_str() {
                    "si" if !empty => (in_si, cur) = (true, String::new()),
                    "rph" | "phoneticpr" if !empty => skip += 1,
                    "t" if in_si && skip == 0 && !empty => in_t = true,
                    _ => {}
                },
                Tok::Text(s) if in_t => cur.push_str(&unescape(&s)),
                Tok::Close(name) => match name.as_str() {
                    "t" => in_t = false,
                    "rph" => skip = skip.saturating_sub(1),
                    "si" => {
                        shared.push(std::mem::take(&mut cur));
                        in_si = false;
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }
    // Estilos: que celas son datas.
    let mut custom: HashMap<u32, String> = HashMap::new();
    let mut xf_fmt: Vec<u32> = Vec::new();
    if let Some(x) = read_text(z, "xl/styles.xml") {
        let mut in_xfs = false;
        for t in tokenize(&x) {
            match t {
                Tok::Open { name, attrs, .. } => match name.as_str() {
                    "numfmt" => {
                        if let (Some(id), Some(code)) = (attr_exact(&attrs, "numFmtId").and_then(|v| v.parse().ok()), attr_exact(&attrs, "formatCode")) {
                            custom.insert(id, code.to_string());
                        }
                    }
                    "cellxfs" => in_xfs = true,
                    "xf" if in_xfs => xf_fmt.push(attr_exact(&attrs, "numFmtId").and_then(|v| v.parse().ok()).unwrap_or(0)),
                    _ => {}
                },
                Tok::Close(n) if n == "cellxfs" => in_xfs = false,
                _ => {}
            }
        }
    }
    let is_date_style = |s: usize| xf_fmt.get(s).map(|id| is_date_format(*id, &custom)).unwrap_or(false);
    let mut out = Vec::new();
    for (name, path) in list {
        let Some(x) = read_text(z, &path) else { continue };
        let mut rows: Vec<Vec<String>> = Vec::new();
        let mut row: Vec<String> = Vec::new();
        let (mut col, mut ty, mut style) = (0usize, String::new(), 0usize);
        let (mut in_v, mut in_t, mut in_c) = (false, false, false);
        let (mut v, mut inline) = (String::new(), String::new());
        let mut row_no = 0usize;
        for t in tokenize(&x) {
            match t {
                Tok::Open { name, attrs, empty } => match name.as_str() {
                    "row" => {
                        if let Some(r) = attr_exact(&attrs, "r").and_then(|v| v.parse::<usize>().ok()) {
                            while rows.len() + 1 < r.min(1_048_576) {
                                rows.push(Vec::new());
                            }
                        }
                        row = Vec::new();
                        row_no += 1;
                        if empty {
                            rows.push(Vec::new());
                        }
                    }
                    "c" => {
                        in_c = !empty;
                        if let Some(c) = attr_exact(&attrs, "r").and_then(col_index) {
                            col = c;
                        } else {
                            col = row.len();
                        }
                        ty = attr_exact(&attrs, "t").unwrap_or("n").to_string();
                        style = attr_exact(&attrs, "s").and_then(|s| s.parse().ok()).unwrap_or(0);
                        v.clear();
                        inline.clear();
                    }
                    "v" if in_c && !empty => in_v = true,
                    "t" if in_c && !empty => in_t = true,
                    _ => {}
                },
                Tok::Text(s) => {
                    if in_v {
                        v.push_str(&unescape(&s));
                    } else if in_t {
                        inline.push_str(&unescape(&s));
                    }
                }
                Tok::Close(name) => match name.as_str() {
                    "v" => in_v = false,
                    "t" => in_t = false,
                    "c" => {
                        in_c = false;
                        let text = match ty.as_str() {
                            "s" => v.trim().parse::<usize>().ok().and_then(|i| shared.get(i).cloned()).unwrap_or_default(),
                            "inlineStr" => inline.clone(),
                            "b" => (if v.trim() == "1" { "TRUE" } else { "FALSE" }).to_string(),
                            "str" | "e" => v.clone(),
                            _ if v.trim().is_empty() => String::new(),
                            _ => match v.trim().parse::<f64>() {
                                Ok(n) if is_date_style(style) => excel_date(n, date1904),
                                _ => tidy_number(&v),
                            },
                        };
                        if col < 16384 {
                            while row.len() < col {
                                row.push(String::new());
                            }
                            if row.len() == col {
                                row.push(text);
                            } else {
                                row[col] = text;
                            }
                        }
                    }
                    "row" => {
                        while row.last().map(|c| c.is_empty()).unwrap_or(false) {
                            row.pop();
                        }
                        rows.push(std::mem::take(&mut row));
                    }
                    _ => {}
                },
            }
        }
        let _ = row_no;
        while rows.last().map(|r| r.is_empty()).unwrap_or(false) {
            rows.pop();
        }
        out.push(Sheet { name, rows });
    }
    Ok(out)
}

fn ods_sheets(z: &mut Zip) -> Result<Vec<Sheet>> {
    let Some(x) = read_text(z, "content.xml") else { return bad("Este ODS non ten folla de cálculo que ler.") };
    let mut out: Vec<Sheet> = Vec::new();
    let mut cur: Option<Sheet> = None;
    let mut row: Vec<String> = Vec::new();
    let mut row_rep = 1usize;
    let (mut in_cell, mut in_p) = (false, false);
    let mut cell_rep = 1usize;
    let (mut text, mut fallback) = (String::new(), String::new());
    let mut paras = 0usize;
    let mut tbl = 0u32;
    for t in tokenize(&x) {
        match t {
            Tok::Open { name, attrs, empty } => match name.as_str() {
                "table" if !empty => {
                    tbl += 1;
                    if tbl == 1 {
                        cur = Some(Sheet { name: attr(&attrs, "name").unwrap_or("").to_string(), rows: Vec::new() });
                    }
                }
                "table-row" if tbl == 1 => {
                    row.clear();
                    row_rep = attr(&attrs, "number-rows-repeated").and_then(|v| v.parse().ok()).unwrap_or(1);
                    if empty {
                        if let Some(s) = cur.as_mut() {
                            for _ in 0..row_rep.min(50) {
                                s.rows.push(Vec::new());
                            }
                        }
                    }
                }
                "table-cell" | "covered-table-cell" if tbl == 1 => {
                    cell_rep = attr(&attrs, "number-columns-repeated").and_then(|v| v.parse().ok()).unwrap_or(1);
                    fallback = attr(&attrs, "date-value").or_else(|| attr(&attrs, "string-value")).or_else(|| attr(&attrs, "value")).or_else(|| attr(&attrs, "boolean-value")).map(|v| v.to_string()).unwrap_or_default();
                    if attr(&attrs, "value-type") == Some("boolean") {
                        fallback = fallback.to_uppercase();
                    }
                    text.clear();
                    paras = 0;
                    if empty {
                        let cell = fallback.clone();
                        push_cells(&mut row, cell, cell_rep);
                    } else {
                        in_cell = true;
                    }
                }
                "p" if in_cell && !empty => {
                    in_p = true;
                    if paras > 0 {
                        text.push('\n');
                    }
                    paras += 1;
                }
                "s" if in_p => text.push_str(&" ".repeat(attr(&attrs, "c").and_then(|v| v.parse::<usize>().ok()).unwrap_or(1).min(200))),
                "tab" if in_p => text.push(' '),
                _ => {}
            },
            Tok::Text(s) if in_p => text.push_str(&unescape(&s)),
            Tok::Close(name) => match name.as_str() {
                "p" => in_p = false,
                "table-cell" | "covered-table-cell" if in_cell => {
                    in_cell = false;
                    let cell = if text.trim().is_empty() { fallback.clone() } else { text.clone() };
                    push_cells(&mut row, cell, cell_rep);
                }
                "table-row" if tbl == 1 => {
                    while row.last().map(|c| c.is_empty()).unwrap_or(false) {
                        row.pop();
                    }
                    if let Some(s) = cur.as_mut() {
                        let n = if row.is_empty() { row_rep.min(50) } else { row_rep.min(1000) };
                        for _ in 0..n {
                            s.rows.push(row.clone());
                        }
                    }
                    row.clear();
                }
                "table" => {
                    tbl = tbl.saturating_sub(1);
                    if tbl == 0 {
                        if let Some(mut s) = cur.take() {
                            while s.rows.last().map(|r| r.is_empty()).unwrap_or(false) {
                                s.rows.pop();
                            }
                            out.push(s);
                        }
                    }
                }
                _ => {}
            },
            _ => {}
        }
    }
    Ok(out)
}

fn push_cells(row: &mut Vec<String>, cell: String, rep: usize) {
    let n = if cell.is_empty() { rep.min(50) } else { rep.min(1000) };
    for _ in 0..n {
        row.push(cell.clone());
    }
}

pub fn read_sheets(path: &Path) -> Result<Vec<Sheet>> {
    let ext = crate::formats::extension_of(path).unwrap_or_default();
    let mut z = open(path)?;
    let sheets = match ext.as_str() {
        "xlsx" | "xlsm" => xlsx_sheets(&mut z)?,
        "ods" => ods_sheets(&mut z)?,
        _ => return Err(EngineError::UnknownSourceFormat(path.to_path_buf())),
    };
    if sheets.iter().all(|s| s.rows.iter().all(|r| r.iter().all(|c| c.trim().is_empty()))) {
        return bad("Este libro de cálculo non ten datos que ler.");
    }
    Ok(sheets)
}

/// Tantas filas como máximo por folla cando a folla se pasa a texto en capítulos (visor e EPUB).
const BOOK_ROWS: usize = 3000;

fn sheets_book(path: &Path, stem: &str) -> Result<Book> {
    let sheets = read_sheets(path)?;
    let mut chapters = Vec::new();
    for s in sheets.into_iter().filter(|s| !s.rows.is_empty()) {
        let esc = |t: &str| t.replace('\\', "\\\\").replace('*', "\\*");
        let name = if s.name.trim().is_empty() { (chapters.len() + 1).to_string() } else { s.name.clone() };
        let mut blocks = vec![Block { kind: Kind::Heading, level: 1, plain: name.clone(), md: esc(&name) }];
        for r in s.rows.iter().take(BOOK_ROWS) {
            let cells: Vec<(String, String)> = r.iter().map(|c| (c.replace('\n', " "), esc(&c.replace('\n', " ")))).collect();
            if let Some(b) = row_block(&cells) {
                blocks.push(b);
            }
        }
        chapters.push(Chapter { title: name, blocks });
    }
    let mut z = open(path)?;
    let meta = if path.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("ods")).unwrap_or(false) { odf_meta(&mut z, stem) } else { core_meta(&mut z, stem) };
    Ok(Book { meta, chapters, cover: None })
}

// ------------------------------------------------------------------ API

/// Le o documento como un libro: capítulos con títulos, parágrafos, listas e táboas (unha fila por liña).
pub fn read(path: &Path) -> Result<Book> {
    let ext = crate::formats::extension_of(path).unwrap_or_default();
    let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("").to_string();
    let book = match ext.as_str() {
        "docx" | "docm" => read_docx(&mut open(path)?, &stem)?,
        "odt" => read_odt(&mut open(path)?, &stem)?,
        "pptx" | "pptm" | "ppsx" => read_pptx(&mut open(path)?, &stem)?,
        "odp" => read_odp(&mut open(path)?, &stem)?,
        "xlsx" | "xlsm" | "ods" => sheets_book(path, &stem)?,
        _ => return Err(EngineError::UnknownSourceFormat(path.to_path_buf())),
    };
    if book.chapters.is_empty() {
        return bad("Non hai texto que ler neste documento.");
    }
    Ok(book)
}

fn csv_cell(c: &str) -> String {
    if c.contains([',', '"', '\n', '\r']) { format!("\"{}\"", c.replace('"', "\"\"")) } else { c.to_string() }
}

fn used(sheets: &[Sheet]) -> Vec<&Sheet> {
    sheets.iter().filter(|s| s.rows.iter().any(|r| r.iter().any(|c| !c.trim().is_empty()))).collect()
}

/// CSV da primeira folla con datos (RFC 4180: comas, comiñas dobres e UTF-8).
pub fn to_csv(sheets: &[Sheet]) -> String {
    let Some(s) = used(sheets).into_iter().next() else { return String::new() };
    let mut out = String::new();
    for r in &s.rows {
        out.push_str(&r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

/// Markdown: unha táboa por folla (co nome da folla de título se hai varias).
pub fn sheets_to_markdown(sheets: &[Sheet]) -> String {
    let list = used(sheets);
    let mut out = String::new();
    for s in &list {
        let cols = s.rows.iter().map(|r| r.len()).max().unwrap_or(0).max(1);
        if list.len() > 1 {
            out.push_str(&format!("## {}\n\n", s.name.replace('*', "\\*")));
        }
        let cell = |c: &str| c.replace('\\', "\\\\").replace('|', "\\|").replace('\n', "<br>");
        for (i, r) in s.rows.iter().enumerate() {
            let cells: Vec<String> = (0..cols).map(|j| cell(r.get(j).map(|x| x.as_str()).unwrap_or(""))).collect();
            out.push_str(&format!("| {} |\n", cells.join(" | ")));
            if i == 0 {
                out.push_str(&format!("|{}\n", " --- |".repeat(cols)));
            }
        }
        out.push('\n');
    }
    out.trim_end().to_string() + "\n"
}

/// Texto: filas separadas por tabuladores (co nome da folla enriba se hai varias).
pub fn sheets_to_text(sheets: &[Sheet]) -> String {
    let list = used(sheets);
    let mut out = String::new();
    for s in &list {
        if list.len() > 1 {
            out.push_str(&format!("{}\n", s.name));
        }
        for r in &s.rows {
            out.push_str(&r.iter().map(|c| c.replace(['\t', '\n', '\r'], " ")).collect::<Vec<_>>().join("\t"));
            out.push('\n');
        }
        out.push('\n');
    }
    out.trim_end().to_string() + "\n"
}

/// Converte un documento de Office a texto, Markdown, EPUB (e CSV as follas de cálculo) sen usar Office.
pub fn convert(input: &Path, output: &Path, overwrite: bool) -> Result<PathBuf> {
    ensure_distinct(&[input], output)?;
    let from = crate::formats::extension_of(input).unwrap_or_default();
    let to = crate::formats::extension_of(output).unwrap_or_default();
    if !is_text_ext(&from) {
        return Err(EngineError::UnknownSourceFormat(input.to_path_buf()));
    }
    let sheet = SHEET_EXTS.contains(&from.as_str());
    match (sheet, to.as_str()) {
        (true, "csv") => write_string(output, overwrite, &to_csv(&read_sheets(input)?)),
        (true, "md") => write_string(output, overwrite, &sheets_to_markdown(&read_sheets(input)?)),
        (true, "txt") => write_string(output, overwrite, &sheets_to_text(&read_sheets(input)?)),
        (_, "epub") => write_epub(&read(input)?, output, overwrite),
        (false, "txt") => write_string(output, overwrite, &crate::ebook::to_text(&read(input)?)),
        (false, "md") => write_string(output, overwrite, &crate::ebook::to_markdown(&read(input)?)),
        _ => Err(EngineError::UnsupportedConversion { from, to }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn pack(path: &Path, files: &[(&str, &str)]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default();
        for (n, c) in files {
            w.start_file(*n, o).unwrap();
            w.write_all(c.as_bytes()).unwrap();
        }
        w.finish().unwrap();
    }

    const W: &str = r#"xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main""#;

    fn docx(path: &Path) {
        let styles = format!(
            r#"<w:styles {W}><w:style w:type="paragraph" w:styleId="Ttulo1"><w:name w:val="heading 1"/></w:style><w:style w:type="paragraph" w:styleId="Ttulo2"><w:name w:val="heading 2"/></w:style><w:style w:type="paragraph" w:styleId="Mio"><w:name w:val="Mi titulo"/><w:basedOn w:val="Ttulo2"/></w:style><w:style w:type="paragraph" w:styleId="Lista"><w:name w:val="List Paragraph"/></w:style></w:styles>"#
        );
        let body = r#"<w:document xmlns:w="http://schemas.openxmlformats.org/wordprocessingml/2006/main"><w:body>
<w:p><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr><w:r><w:t>A noite</w:t></w:r></w:p>
<w:p><w:r><w:t xml:space="preserve">Era unha </w:t></w:r><w:r><w:rPr><w:i/></w:rPr><w:t>moi</w:t></w:r><w:r><w:t xml:space="preserve"> </w:t></w:r><w:r><w:rPr><w:b/></w:rPr><w:t>escura</w:t></w:r><w:r><w:t>.</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Mio"/></w:pPr><w:r><w:t>Subtítulo</w:t></w:r></w:p>
<w:p><w:pPr><w:pStyle w:val="Lista"/></w:pPr><w:r><w:t>Primeiro</w:t></w:r></w:p>
<w:p><w:pPr><w:numPr><w:ilvl w:val="0"/><w:numId w:val="3"/></w:numPr></w:pPr><w:r><w:t>Segundo</w:t></w:r></w:p>
<w:p><w:r><w:t>Liña</w:t></w:r><w:r><w:br/></w:r><w:r><w:t>dúas</w:t></w:r></w:p>
<w:tbl><w:tr><w:tc><w:p><w:r><w:t>Nome</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>Idade</w:t></w:r></w:p></w:tc></w:tr><w:tr><w:tc><w:p><w:r><w:t>Ana</w:t></w:r></w:p></w:tc><w:tc><w:p><w:r><w:t>31</w:t></w:r></w:p></w:tc></w:tr></w:tbl>
<w:p><w:pPr><w:pStyle w:val="Ttulo1"/></w:pPr><w:r><w:t>O día</w:t></w:r></w:p>
<w:p><w:r><w:t>Chegou o sol.</w:t></w:r><w:r><w:instrText>PAGE</w:instrText></w:r></w:p>
</w:body></w:document>"#;
        pack(
            path,
            &[
                ("word/document.xml", body),
                ("word/styles.xml", &styles),
                ("docProps/core.xml", r#"<cp:coreProperties xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:cp="x"><dc:title>Un documento</dc:title><dc:creator>Ana Pena</dc:creator></cp:coreProperties>"#),
            ],
        );
    }

    #[test]
    fn docx_le_titulos_enfase_listas_e_taboas() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.docx");
        docx(&p);
        let b = read(&p).unwrap();
        assert_eq!(b.meta.title, "Un documento");
        assert_eq!(b.meta.author, "Ana Pena");
        assert_eq!(b.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["A noite", "O día"]);
        let c = &b.chapters[0];
        assert_eq!(c.blocks[1].plain, "Era unha moi escura.");
        assert_eq!(c.blocks[1].md, "Era unha *moi* **escura**.");
        assert!(c.blocks.iter().any(|x| x.kind == Kind::Heading && x.plain == "Subtítulo" && x.level == 2), "estilo herdado de «heading 2»");
        assert_eq!(c.blocks.iter().filter(|x| x.kind == Kind::Item).map(|x| x.plain.as_str()).collect::<Vec<_>>(), vec!["Primeiro", "Segundo"]);
        assert!(c.blocks.iter().any(|x| x.plain == "Liña\ndúas"));
        assert!(c.blocks.iter().any(|x| x.plain == "Nome | Idade") && c.blocks.iter().any(|x| x.plain == "Ana | 31"));
        assert_eq!(b.chapters[1].blocks[1].plain, "Chegou o sol.", "o texto dos campos non conta");
    }

    #[test]
    fn docx_a_txt_markdown_e_epub() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.docx");
        docx(&p);
        let txt = convert(&p, &d.path().join("d.txt"), false).unwrap();
        let t = std::fs::read_to_string(txt).unwrap();
        assert!(t.contains("Era unha moi escura.") && t.contains("- Primeiro") && t.contains("Ana | 31"), "{t}");
        let md = std::fs::read_to_string(convert(&p, &d.path().join("d.md"), false).unwrap()).unwrap();
        assert!(md.starts_with("# Un documento"), "{md}");
        assert!(md.contains("## A noite") && md.contains("*moi* **escura**"), "{md}");
        let epub = convert(&p, &d.path().join("d.epub"), false).unwrap();
        assert_eq!(crate::ebook::info(&epub).unwrap().chapters, 2);
        assert!(convert(&p, &d.path().join("d.csv"), false).is_err(), "un documento non vai a CSV");
        assert!(convert(&p, &p, true).is_err(), "nunca sobre o orixinal");
    }

    #[test]
    fn odt_le_titulos_estilos_listas_e_notas_ao_pe() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.odt");
        let content = r#"<office:document-content xmlns:office="o" xmlns:text="t" xmlns:style="s" xmlns:fo="f" xmlns:table="tb"><office:automatic-styles><style:style style:name="T1" style:family="text"><style:text-properties fo:font-style="italic"/></style:style><style:style style:name="T2" style:family="text"><style:text-properties fo:font-weight="bold"/></style:style></office:automatic-styles><office:body><office:text>
<text:h text:outline-level="1">A noite</text:h>
<text:p>Era unha <text:span text:style-name="T1">moi</text:span><text:s text:c="1"/><text:span text:style-name="T2">escura</text:span>.<text:note><text:note-body><text:p>Nota ao pé</text:p></text:note-body></text:note></text:p>
<text:list><text:list-item><text:p>Primeiro</text:p></text:list-item><text:list-item><text:p>Segundo</text:p></text:list-item></text:list>
<table:table><table:table-row><table:table-cell><text:p>Nome</text:p></table:table-cell><table:table-cell><text:p>Idade</text:p></table:table-cell></table:table-row></table:table>
<text:h text:outline-level="1">O día</text:h><text:p>Chegou&amp;o sol.</text:p>
</office:text></office:body></office:document-content>"#;
        pack(&p, &[("content.xml", content), ("meta.xml", r#"<office:document-meta xmlns:office="o" xmlns:dc="d"><office:meta><dc:title>Un ODT</dc:title><dc:creator>Ana</dc:creator></office:meta></office:document-meta>"#)]);
        let b = read(&p).unwrap();
        assert_eq!(b.meta.title, "Un ODT");
        assert_eq!(b.chapters.len(), 2);
        let c = &b.chapters[0];
        assert_eq!(c.blocks[1].md, "Era unha *moi* **escura**.", "a nota ao pé non se mestura");
        assert_eq!(c.blocks.iter().filter(|x| x.kind == Kind::Item).count(), 2);
        assert!(c.blocks.iter().any(|x| x.plain == "Nome | Idade"));
        assert_eq!(b.chapters[1].blocks[1].plain, "Chegou&o sol.");
    }

    #[test]
    fn pptx_le_diapositivas_na_orde_do_ficheiro_con_titulos_e_notas() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.pptx");
        let slide = |title: &str, body: &str| {
            format!(
                r#"<p:sld xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="title"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>{title}</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:pPr lvl="1"/><a:r><a:rPr b="1"/><a:t>{body}</a:t></a:r></a:p></p:txBody></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="sldNum"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:fld><a:t>7</a:t></a:fld></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:sld>"#
            )
        };
        let notes = r#"<p:notes xmlns:p="p" xmlns:a="a"><p:cSld><p:spTree><p:sp><p:nvSpPr><p:nvPr><p:ph type="sldImg"/></p:nvPr></p:nvSpPr></p:sp><p:sp><p:nvSpPr><p:nvPr><p:ph type="body"/></p:nvPr></p:nvSpPr><p:txBody><a:p><a:r><a:t>Dicir isto en voz alta</a:t></a:r></a:p></p:txBody></p:sp></p:spTree></p:cSld></p:notes>"#;
        let (s1, s2) = (slide("Primeira", "Un punto"), slide("Segunda", "Outro punto"));
        pack(
            &p,
            &[
                ("ppt/presentation.xml", r#"<p:presentation xmlns:p="p" xmlns:r="r"><p:sldIdLst><p:sldId id="256" r:id="rId9"/><p:sldId id="257" r:id="rId8"/></p:sldIdLst></p:presentation>"#),
                ("ppt/_rels/presentation.xml.rels", r#"<Relationships><Relationship Id="rId8" Target="slides/slide1.xml"/><Relationship Id="rId9" Target="slides/slide2.xml"/></Relationships>"#),
                ("ppt/slides/slide1.xml", &s1),
                ("ppt/slides/slide2.xml", &s2),
                ("ppt/slides/_rels/slide2.xml.rels", r#"<Relationships><Relationship Id="rId1" Target="../notesSlides/notesSlide2.xml"/></Relationships>"#),
                ("ppt/notesSlides/notesSlide2.xml", notes),
            ],
        );
        let b = read(&p).unwrap();
        assert_eq!(b.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["Segunda", "Primeira"], "a orde é a da presentación, non a dos ficheiros");
        let c = &b.chapters[0];
        assert_eq!(c.blocks[1].md, "**Outro punto**");
        assert_eq!(c.blocks[1].kind, Kind::Item);
        assert!(c.blocks.iter().any(|x| x.kind == Kind::Quote && x.plain == "Dicir isto en voz alta"), "as notas entran como cita");
        assert!(!b.chapters.iter().flat_map(|c| &c.blocks).any(|x| x.plain == "7"), "o número de diapositiva non");
        let md = std::fs::read_to_string(convert(&p, &d.path().join("d.md"), false).unwrap()).unwrap();
        assert!(md.contains("> Dicir isto en voz alta"), "{md}");
    }

    #[test]
    fn odp_le_diapositivas() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.odp");
        let content = r#"<office:document-content xmlns:office="o" xmlns:text="t" xmlns:draw="d" xmlns:presentation="pr"><office:body><office:presentation>
<draw:page><draw:frame presentation:class="title"><draw:text-box><text:p>Titulo un</text:p></draw:text-box></draw:frame><draw:frame presentation:class="outline"><draw:text-box><text:list><text:list-item><text:p>Punto</text:p></text:list-item></text:list></draw:text-box></draw:frame><draw:frame presentation:class="page-number"><draw:text-box><text:p>1</text:p></draw:text-box></draw:frame><presentation:notes><draw:frame><draw:text-box><text:p>Nota un</text:p></draw:text-box></draw:frame></presentation:notes></draw:page>
<draw:page><draw:frame presentation:class="title"><draw:text-box><text:p>Titulo dous</text:p></draw:text-box></draw:frame></draw:page>
</office:presentation></office:body></office:document-content>"#;
        pack(&p, &[("content.xml", content)]);
        let b = read(&p).unwrap();
        assert_eq!(b.chapters.iter().map(|c| c.title.as_str()).collect::<Vec<_>>(), vec!["Titulo un", "Titulo dous"]);
        let c = &b.chapters[0];
        assert!(c.blocks.iter().any(|x| x.kind == Kind::Item && x.plain == "Punto"));
        assert!(c.blocks.iter().any(|x| x.kind == Kind::Quote && x.plain == "Nota un"));
        assert!(!c.blocks.iter().any(|x| x.plain == "1"), "o número de páxina non");
    }

    fn xlsx(path: &Path) {
        let wb = r#"<workbook xmlns:r="r"><workbookPr/><sheets><sheet name="Datos &amp; máis" sheetId="1" r:id="rId1"/><sheet name="Baleira" sheetId="2" r:id="rId2"/></sheets></workbook>"#;
        let rels = r#"<Relationships><Relationship Id="rId1" Target="worksheets/sheet1.xml"/><Relationship Id="rId2" Target="worksheets/sheet2.xml"/></Relationships>"#;
        let shared = r#"<sst><si><t>Nome</t></si><si><t>Idade</t></si><si><r><t>Ana, </t></r><r><t>"a"</t></r></si><si><t>Data</t></si></sst>"#;
        let styles = r#"<styleSheet><numFmts count="1"><numFmt numFmtId="164" formatCode="dd/mm/yyyy"/></numFmts><cellXfs count="3"><xf numFmtId="0"/><xf numFmtId="14"/><xf numFmtId="164"/></cellXfs></styleSheet>"#;
        let sheet = r#"<worksheet><sheetData>
<row r="1"><c r="A1" t="s"><v>0</v></c><c r="B1" t="s"><v>1</v></c><c r="D1" t="s"><v>3</v></c></row>
<row r="2"><c r="A2" t="s"><v>2</v></c><c r="B2"><v>31</v></c><c r="D2" s="1"><v>45292</v></c></row>
<row r="4"><c r="A4" t="inlineStr"><is><t>Fin</t></is></c><c r="B4"><f>0.1+0.2</f><v>0.30000000000000004</v></c><c r="C4" t="b"><v>1</v></c><c r="D4" s="2"><v>45292.5</v></c></row>
</sheetData></worksheet>"#;
        pack(path, &[("xl/workbook.xml", wb), ("xl/_rels/workbook.xml.rels", rels), ("xl/sharedStrings.xml", shared), ("xl/styles.xml", styles), ("xl/worksheets/sheet1.xml", sheet), ("xl/worksheets/sheet2.xml", "<worksheet><sheetData/></worksheet>")]);
    }

    #[test]
    fn xlsx_le_celas_datas_e_sae_a_csv_markdown_e_texto() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.xlsx");
        xlsx(&p);
        let sheets = read_sheets(&p).unwrap();
        assert_eq!(sheets[0].name, "Datos & máis");
        assert_eq!(sheets[0].rows[0], vec!["Nome", "Idade", "", "Data"]);
        assert_eq!(sheets[0].rows[1], vec!["Ana, \"a\"", "31", "", "2024-01-01"], "a data xuliana de Excel pasa a data");
        assert_eq!(sheets[0].rows[2], Vec::<String>::new(), "a fila 3 está baleira");
        assert_eq!(sheets[0].rows[3], vec!["Fin", "0.3", "TRUE", "2024-01-01 12:00"], "sen ruído decimal, booleano e data con hora");
        let csv = std::fs::read_to_string(convert(&p, &d.path().join("d.csv"), false).unwrap()).unwrap();
        assert!(csv.starts_with("Nome,Idade,,Data\r\n\"Ana, \"\"a\"\"\",31,,2024-01-01\r\n"), "{csv:?}");
        let md = std::fs::read_to_string(convert(&p, &d.path().join("d.md"), false).unwrap()).unwrap();
        assert!(md.starts_with("| Nome | Idade |  | Data |\n| --- | --- | --- | --- |\n"), "{md}");
        assert!(!md.contains("Baleira"), "as follas baleiras non saen");
        let txt = std::fs::read_to_string(convert(&p, &d.path().join("d.txt"), false).unwrap()).unwrap();
        assert!(txt.starts_with("Nome\tIdade\t\tData\n"), "{txt:?}");
        let b = read(&p).unwrap();
        assert_eq!(b.chapters.len(), 1, "o visor non amosa a folla baleira");
        assert_eq!(b.chapters[0].blocks[1].plain, "Nome | Idade |  | Data");
    }

    #[test]
    fn ods_le_celas_repetidas_e_valores() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("d.ods");
        let content = r#"<office:document-content xmlns:office="o" xmlns:text="t" xmlns:table="tb"><office:body><office:spreadsheet>
<table:table table:name="Folla1"><table:table-row><table:table-cell office:value-type="string"><text:p>Nome</text:p></table:table-cell><table:table-cell office:value-type="float" office:value="3"><text:p>3,00</text:p></table:table-cell></table:table-row>
<table:table-row><table:table-cell office:value-type="date" office:date-value="2024-05-01"/><table:table-cell table:number-columns-repeated="1000"/></table:table-row>
<table:table-row table:number-rows-repeated="1048000"><table:table-cell table:number-columns-repeated="1024"/></table:table-row></table:table></office:spreadsheet></office:body></office:document-content>"#;
        pack(&p, &[("content.xml", content)]);
        let s = read_sheets(&p).unwrap();
        assert_eq!(s[0].name, "Folla1");
        assert_eq!(s[0].rows, vec![vec!["Nome".to_string(), "3,00".to_string()], vec!["2024-05-01".to_string()]], "o texto da cela é o que se ve; as repeticións baleiras recórtanse");
    }

    #[test]
    fn documentos_estragados_ou_con_contrasinal_dan_erro_claro() {
        let d = tempfile::tempdir().unwrap();
        for (n, bytes) in [("a.docx", b"non e un zip".to_vec()), ("b.xlsx", vec![]), ("c.pptx", [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1, 0, 0, 0].to_vec())] {
            let p = d.path().join(n);
            std::fs::write(&p, bytes).unwrap();
            assert!(read(&p).is_err(), "{n}");
        }
        let p = d.path().join("v.docx");
        pack(&p, &[("word/document.xml", "<w:document xmlns:w=\"w\"><w:body></w:body></w:document>")]);
        assert!(read(&p).is_err(), "sen texto");
        let p = d.path().join("m.docx");
        pack(&p, &[("word/document.xml", "<w:document xmlns:w=\"w\"><w:body><w:p><w:r><w:t>unha</w:t></w:r>")]);
        assert_eq!(read(&p).map(|b| b.chapters.len()).unwrap_or(0), 0, "XML cortado: sen pánico");
    }

    #[test]
    fn datas_de_excel() {
        assert_eq!(excel_date(1.0, false), "1899-12-31");
        assert_eq!(excel_date(61.0, false), "1900-03-01");
        assert_eq!(excel_date(45292.0, false), "2024-01-01");
        assert_eq!(excel_date(0.75, false), "18:00");
        assert_eq!(excel_date(0.0, true), "1904-01-01");
        assert_eq!(excel_date(45292.999999999, false), "2024-01-02");
    }
}
