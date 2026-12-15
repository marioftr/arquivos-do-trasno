//! Editar texto no sitio: o texto novo escríbese dentro do propio fluxo de contido da páxina, no lugar do antigo, coa letra
//! orixinal do PDF cando esta pode escribilo. Este módulo sabe tres cousas:
//!
//! 1. **Codificar.** Que código leva cada letra na tipografía do PDF (a súa `Encoding`, as `Differences` e o `ToUnicode`) e se
//!    esa letra ten de verdade o glifo (unha tipografía incrustada «subconxuntada» só leva os glifos que se usaron).
//! 2. **Escoller.** A letra orixinal se serve; se non, a de reserva (unha estándar ou unha do sistema incrustada); se o usuario
//!    escolleu outra, esa.
//! 3. **Colocar.** As operacións que van no fluxo no lugar do texto antigo (mantendo tamaño, cor e espazado), o aliñado e as
//!    liñas que sobran, que van ao final da páxina coa mesma letra.
//!
//! O proceso completo está en `docs/edicion-pdf.md`.

use crate::pdf_edit::{winansi, CP1252_HIGH};
use crate::pdf_more::{deref, dict_at, num};
use crate::pdf_redact::{mul, FontInfo, M};
use crate::pdf_tools::Ctx;
use lopdf::content::Operation;
use lopdf::{Dictionary, Document, Object, ObjectId, StringFormat};
use std::collections::{HashMap, HashSet};

// ------------------------------------------------------------------ nomes de glifos e codificacións

/// Nome AGL do glifo de cada código WinAnsi 32..=255.
const WIN_NAMES: [&str; 224] = [
    "space", "exclam", "quotedbl", "numbersign", "dollar", "percent", "ampersand", "quotesingle", "parenleft", "parenright", "asterisk", "plus", "comma", "hyphen", "period", "slash",
    "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "colon", "semicolon", "less", "equal", "greater", "question",
    "at", "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O",
    "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "bracketleft", "backslash", "bracketright", "asciicircum", "underscore",
    "grave", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "n", "o",
    "p", "q", "r", "s", "t", "u", "v", "w", "x", "y", "z", "braceleft", "bar", "braceright", "asciitilde", "bullet",
    "Euro", "bullet", "quotesinglbase", "florin", "quotedblbase", "ellipsis", "dagger", "daggerdbl", "circumflex", "perthousand", "Scaron", "guilsinglleft", "OE", "bullet", "Zcaron", "bullet",
    "bullet", "quoteleft", "quoteright", "quotedblleft", "quotedblright", "bullet", "endash", "emdash", "tilde", "trademark", "scaron", "guilsinglright", "oe", "bullet", "zcaron", "Ydieresis",
    "space", "exclamdown", "cent", "sterling", "currency", "yen", "brokenbar", "section", "dieresis", "copyright", "ordfeminine", "guillemotleft", "logicalnot", "hyphen", "registered", "macron",
    "degree", "plusminus", "twosuperior", "threesuperior", "acute", "mu", "paragraph", "periodcentered", "cedilla", "onesuperior", "ordmasculine", "guillemotright", "onequarter", "onehalf", "threequarters", "questiondown",
    "Agrave", "Aacute", "Acircumflex", "Atilde", "Adieresis", "Aring", "AE", "Ccedilla", "Egrave", "Eacute", "Ecircumflex", "Edieresis", "Igrave", "Iacute", "Icircumflex", "Idieresis",
    "Eth", "Ntilde", "Ograve", "Oacute", "Ocircumflex", "Otilde", "Odieresis", "multiply", "Oslash", "Ugrave", "Uacute", "Ucircumflex", "Udieresis", "Yacute", "Thorn", "germandbls",
    "agrave", "aacute", "acircumflex", "atilde", "adieresis", "aring", "ae", "ccedilla", "egrave", "eacute", "ecircumflex", "edieresis", "igrave", "iacute", "icircumflex", "idieresis",
    "eth", "ntilde", "ograve", "oacute", "ocircumflex", "otilde", "odieresis", "divide", "oslash", "ugrave", "uacute", "ucircumflex", "udieresis", "yacute", "thorn", "ydieresis",
];

/// MacRomanEncoding, códigos 0x80..=0xFF.
const MAC_HIGH: &str = "ÄÅÇÉÑÖÜáàâäãåçéè\
                        êëíìîïñóòôöõúùûü\
                        †°¢£§•¶ß®©™´¨≠ÆØ\
                        ∞±≤≥¥µ∂∑∏π∫ªºΩæø\
                        ¿¡¬√ƒ≈∆«»…\u{A0}ÀÃÕŒœ\
                        –—“”‘’÷◊ÿŸ⁄¤‹›ﬁﬂ\
                        ‡·‚„‰ÂÊÁËÈÍÎÏÌÓÔ\
                        \u{FFFD}ÒÚÛÙıˆ˜¯˘˙˚¸˝˛ˇ";

/// A letra que representa un código WinAnsi (Windows-1252).
pub(crate) fn cp1252_char(code: u32) -> char {
    let u = match code {
        0x7F => 0x2022,
        0x80..=0x9F => match CP1252_HIGH[(code - 0x80) as usize] {
            0 => 0x2022,
            h => h,
        },
        c => c,
    };
    char::from_u32(u).unwrap_or('\u{FFFD}')
}

fn glyph_unicode(name: &str) -> Option<char> {
    if let Some(i) = WIN_NAMES.iter().position(|n| *n == name) {
        return Some(cp1252_char(0x20 + i as u32));
    }
    let hex = name.strip_prefix("uni").filter(|h| h.len() == 4).or_else(|| name.strip_prefix('u').filter(|h| (4..=6).contains(&h.len())));
    let h = hex?;
    if !h.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(h, 16).ok().and_then(char::from_u32)
}

fn fill_base(map: &mut HashMap<u32, char>, name: &[u8]) -> bool {
    match name {
        b"WinAnsiEncoding" => {
            for code in 32..=255u32 {
                map.insert(code, cp1252_char(code));
            }
            map.remove(&0xA0);
            map.insert(0xA0, ' ');
            true
        }
        b"MacRomanEncoding" => {
            for code in 32..0x7Fu32 {
                map.insert(code, code as u8 as char);
            }
            for (i, c) in MAC_HIGH.chars().enumerate() {
                if c != '\u{FFFD}' {
                    map.insert(0x80 + i as u32, c);
                }
            }
            true
        }
        b"StandardEncoding" => {
            for code in 32..0x7Fu32 {
                map.insert(code, code as u8 as char);
            }
            map.insert(0x27, '\u{2019}');
            map.insert(0x60, '\u{2018}');
            true
        }
        _ => false,
    }
}

// ------------------------------------------------------------------ ToUnicode

enum Tok {
    Hex(Vec<u8>),
    Open,
    Close,
    Word(String),
}

fn tokens(data: &[u8]) -> Vec<Tok> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let b = data[i];
        match b {
            b'<' if data.get(i + 1) != Some(&b'<') => {
                let mut j = i + 1;
                let mut digits = Vec::new();
                while j < data.len() && data[j] != b'>' {
                    if data[j].is_ascii_hexdigit() {
                        digits.push(data[j]);
                    }
                    j += 1;
                }
                if digits.len() % 2 == 1 {
                    digits.push(b'0');
                }
                let bytes = digits.chunks(2).map(|p| u8::from_str_radix(std::str::from_utf8(p).unwrap_or("0"), 16).unwrap_or(0)).collect();
                out.push(Tok::Hex(bytes));
                i = j + 1;
            }
            b'[' => {
                out.push(Tok::Open);
                i += 1;
            }
            b']' => {
                out.push(Tok::Close);
                i += 1;
            }
            b'%' => {
                while i < data.len() && data[i] != b'\n' && data[i] != b'\r' {
                    i += 1;
                }
            }
            c if c.is_ascii_alphabetic() => {
                let mut j = i;
                while j < data.len() && (data[j].is_ascii_alphanumeric() || data[j] == b'_') {
                    j += 1;
                }
                out.push(Tok::Word(String::from_utf8_lossy(&data[i..j]).to_string()));
                i = j;
            }
            _ => i += 1,
        }
    }
    out
}

fn be_u32(b: &[u8]) -> Option<u32> {
    if b.is_empty() || b.len() > 4 {
        return None;
    }
    Some(b.iter().fold(0u32, |a, x| (a << 8) | *x as u32))
}

/// A única letra que dá un destino UTF-16BE (as ligaduras de varias letras non valen para escribir).
fn utf16_char(b: &[u8]) -> Option<char> {
    let units: Vec<u16> = match b.len() {
        1 => vec![b[0] as u16],
        n if n % 2 == 0 => b.chunks(2).map(|p| u16::from_be_bytes([p[0], p[1]])).collect(),
        _ => return None,
    };
    let s = String::from_utf16(&units).ok()?;
    let mut it = s.chars();
    let c = it.next()?;
    if it.next().is_some() {
        return None;
    }
    Some(c)
}

/// Le un CMap `ToUnicode`: código → letra (só as entradas dunha soa letra).
pub(crate) fn parse_to_unicode(data: &[u8]) -> HashMap<u32, char> {
    let toks = tokens(data);
    let mut map = HashMap::new();
    let mut i = 0;
    while i < toks.len() {
        match &toks[i] {
            Tok::Word(w) if w == "beginbfchar" => {
                i += 1;
                while i + 1 < toks.len() {
                    match (&toks[i], &toks[i + 1]) {
                        (Tok::Hex(s), Tok::Hex(d)) => {
                            if let (Some(code), Some(c)) = (be_u32(s), utf16_char(d)) {
                                map.insert(code, c);
                            }
                            i += 2;
                        }
                        _ => break,
                    }
                }
            }
            Tok::Word(w) if w == "beginbfrange" => {
                i += 1;
                while i + 2 < toks.len() {
                    let (Tok::Hex(lo), Tok::Hex(hi)) = (&toks[i], &toks[i + 1]) else { break };
                    let (Some(lo), Some(hi)) = (be_u32(lo), be_u32(hi)) else { break };
                    match &toks[i + 2] {
                        Tok::Hex(d) => {
                            if hi >= lo && hi - lo < 70000 {
                                if let Some(base) = utf16_char(d) {
                                    for k in 0..=(hi - lo) {
                                        if let Some(c) = char::from_u32(base as u32 + k) {
                                            map.insert(lo + k, c);
                                        }
                                    }
                                }
                            }
                            i += 3;
                        }
                        Tok::Open => {
                            let mut k = i + 3;
                            let mut code = lo;
                            while k < toks.len() {
                                match &toks[k] {
                                    Tok::Hex(d) => {
                                        if let Some(c) = utf16_char(d) {
                                            map.insert(code, c);
                                        }
                                        code += 1;
                                        k += 1;
                                    }
                                    Tok::Close => {
                                        k += 1;
                                        break;
                                    }
                                    _ => break,
                                }
                            }
                            i = k;
                        }
                        _ => break,
                    }
                }
            }
            _ => i += 1,
        }
    }
    map
}

// ------------------------------------------------------------------ codec

/// Como se escribe unha letra na tipografía dun PDF.
pub(crate) struct Codec {
    pub to_code: HashMap<char, u32>,
    /// Códigos que se sabe que levan glifo na tipografía incrustada subconxuntada. `None`: todos os que se poden codificar
    /// (tipografía estándar sen incrustar ou incrustada enteira).
    pub present: Option<HashSet<u32>>,
}

/// «ABCDEF+Nome»: o prefixo de 6 maiúsculas que levan as tipografías subconxuntadas.
pub(crate) fn is_subset_name(name: &str) -> bool {
    let b = name.as_bytes();
    b.len() > 7 && b[6] == b'+' && b[..6].iter().all(|c| c.is_ascii_uppercase())
}

fn name_string(doc: &Document, d: &Dictionary, key: &[u8]) -> String {
    match d.get(key).ok().map(|o| deref(doc, o)) {
        Some(Object::Name(n)) => String::from_utf8_lossy(n).to_string(),
        _ => String::new(),
    }
}

fn is_embedded(doc: &Document, font: &Dictionary) -> bool {
    font.get(b"FontDescriptor").ok().and_then(|o| dict_at(doc, o)).map(|fd| fd.has(b"FontFile") || fd.has(b"FontFile2") || fd.has(b"FontFile3")).unwrap_or(false)
}

fn to_unicode_of(doc: &Document, d: &Dictionary) -> Option<HashMap<u32, char>> {
    let st = match d.get(b"ToUnicode").ok().map(|o| deref(doc, o)) {
        Some(Object::Stream(s)) => s,
        _ => return None,
    };
    let data = match st.filters() {
        Ok(f) if !f.is_empty() => st.decompressed_content().ok()?,
        _ => st.content.clone(),
    };
    let m = parse_to_unicode(&data);
    if m.is_empty() { None } else { Some(m) }
}

/// O nome da tipografía sen o prefixo de subconxunto («ABCDEF+Calibri» → «Calibri»).
pub(crate) fn base_name(doc: &Document, d: &Dictionary) -> String {
    let n = name_string(doc, d, b"BaseFont");
    if is_subset_name(&n) { n[7..].to_string() } else { n }
}

pub(crate) fn build_codec(doc: &Document, d: &Dictionary) -> Option<Codec> {
    let sub = name_string(doc, d, b"Subtype");
    let subset = is_subset_name(&name_string(doc, d, b"BaseFont"));
    let tu = to_unicode_of(doc, d);
    if sub == "Type0" {
        // Sen ToUnicode non hai xeito de saber que código leva cada letra.
        let tu = tu?;
        let desc = d.get(b"DescendantFonts").ok().map(|o| deref(doc, o)).and_then(|o| o.as_array().ok()).and_then(|a| a.first()).and_then(|o| dict_at(doc, o))?;
        let mut sorted: Vec<(u32, char)> = tu.iter().map(|(k, v)| (*k, *v)).collect();
        sorted.sort_unstable();
        let mut to_code = HashMap::new();
        for (code, c) in sorted {
            to_code.entry(c).or_insert(code);
        }
        let present = if is_embedded(doc, &desc) { Some(tu.keys().copied().collect()) } else { None };
        return Some(Codec { to_code, present });
    }
    if sub == "Type3" {
        return None;
    }
    let embedded = is_embedded(doc, d);
    let mut map: HashMap<u32, char> = HashMap::new();
    match d.get(b"Encoding").ok().map(|o| deref(doc, o)) {
        Some(Object::Name(n)) => {
            fill_base(&mut map, n);
        }
        Some(Object::Dictionary(e)) => {
            let base = match e.get(b"BaseEncoding").ok().map(|o| deref(doc, o)) {
                Some(Object::Name(n)) => fill_base(&mut map, n),
                _ => false,
            };
            if !base && !embedded {
                fill_base(&mut map, b"StandardEncoding");
            }
            if let Some(diffs) = e.get(b"Differences").ok().map(|o| deref(doc, o)).and_then(|o| o.as_array().ok()) {
                let mut code = 0i64;
                for item in diffs {
                    match deref(doc, item) {
                        Object::Integer(i) => code = *i,
                        Object::Real(r) => code = *r as i64,
                        Object::Name(n) => {
                            match glyph_unicode(&String::from_utf8_lossy(n)) {
                                Some(c) => map.insert(code as u32, c),
                                None => map.remove(&(code as u32)),
                            };
                            code += 1;
                        }
                        _ => {}
                    }
                }
            }
        }
        _ => {
            if !embedded {
                fill_base(&mut map, b"StandardEncoding");
            }
        }
    }
    if let Some(tu) = &tu {
        for (code, c) in tu {
            if *code < 256 {
                map.insert(*code, *c);
            }
        }
    }
    if map.is_empty() {
        return None;
    }
    let mut sorted: Vec<(u32, char)> = map.iter().map(|(k, v)| (*k, *v)).collect();
    sorted.sort_unstable();
    let mut to_code = HashMap::new();
    for (code, c) in sorted {
        to_code.entry(c).or_insert(code);
    }
    let present = if embedded && subset { Some(tu.map(|t| t.keys().copied().collect()).unwrap_or_default()) } else { None };
    Some(Codec { to_code, present })
}

/// Un código e o seu ancho (en «em»).
type Coded = Vec<(u32, f32)>;

/// Códigos da tipografía orixinal para un texto, ou as letras que non pode escribir.
pub(crate) fn encode_orig(font: &FontInfo, text: &str, used: Option<&HashSet<u32>>) -> Result<Coded, Vec<char>> {
    let Some(codec) = &font.codec else { return Err(text.chars().filter(|c| !c.is_whitespace()).collect()) };
    let mut out = Vec::new();
    let mut bad: Vec<char> = Vec::new();
    for c in text.chars() {
        let c = if c == '\t' { ' ' } else { c };
        let code = match codec.to_code.get(&c) {
            Some(code) if font.two_byte || *code < 256 => *code,
            _ => {
                bad.push(c);
                continue;
            }
        };
        let w = font.width(code);
        let present = c == ' ' || codec.present.as_ref().is_none_or(|p| p.contains(&code)) || used.is_some_and(|u| u.contains(&code));
        if !present || (w <= 0.0 && c != ' ') {
            bad.push(c);
            continue;
        }
        out.push((code, w));
    }
    if bad.is_empty() { Ok(out) } else { Err(bad) }
}

/// Códigos WinAnsi dunha letra de reserva (estándar ou do sistema incrustada).
pub(crate) fn encode_out(widths: &[f32], text: &str) -> Result<Coded, Vec<char>> {
    let mut out = Vec::new();
    let mut bad: Vec<char> = Vec::new();
    for c in text.chars() {
        let c = if c == '\t' { ' ' } else { c };
        match winansi(c) {
            Some(b) => {
                let w = widths.get(b as usize - 32).copied().unwrap_or(0.0);
                if w <= 0.0 && c != ' ' {
                    bad.push(c);
                } else {
                    out.push((b as u32, w / 1000.0));
                }
            }
            None => bad.push(c),
        }
    }
    if bad.is_empty() { Ok(out) } else { Err(bad) }
}

// ------------------------------------------------------------------ plano da edición

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// O que se quere escribir nunha zona.
#[derive(Clone, Debug, Default)]
pub(crate) struct ZonePlan {
    pub lines: Vec<String>,
    pub align: Align,
    /// Tamaño novo en puntos da páxina vista; `None` = o do texto orixinal.
    pub size_pt: Option<f32>,
    /// Cor nova (0..=1 por canal); `None` = a do texto orixinal.
    pub color: Option<[f32; 3]>,
    /// Letra que o usuario escolleu (estándar ou «file:ruta»): se está, vale sempre ela.
    pub custom: Option<String>,
    /// Letra de reserva se a orixinal non pode escribir o texto.
    pub fallback: Option<String>,
    /// Distancia entre liñas base en puntos (0 = 1,2 veces o tamaño).
    pub leading: f32,
}

/// O que se sabe dunha zona despois de escribir nela.
#[derive(Clone, Debug, Default)]
pub struct ZoneReport {
    /// Se houbo texto no sitio que cambiar.
    pub inplace: bool,
    /// Letra do texto orixinal e tamaño (puntos).
    pub font: String,
    pub size: f32,
    /// Cor do texto orixinal («#rrggbb») se se sabe.
    pub color: Option<String>,
    /// Se se escribiu coa letra do propio PDF.
    pub kept_font: bool,
    /// Letras que ningunha letra puido escribir.
    pub bad: Vec<char>,
}

/// Letra de reserva ou escollida, rexistrada no documento.
pub(crate) struct OutFont {
    pub name: Vec<u8>,
    pub id: ObjectId,
    pub widths: Vec<f32>,
}

#[derive(Default)]
pub(crate) struct Plan {
    /// Unha entrada por zona; `None` = a zona só se limpa (non hai texto que cambiar no sitio).
    pub zones: Vec<Option<ZonePlan>>,
    /// Ancho do texto que quitou cada grupo de cada zona, medido na ensaio (en unidades do espazo do texto).
    pub groups: Vec<Vec<f32>>,
    /// Códigos usados na páxina por cada tipografía (ensaio).
    pub used: HashMap<Vec<u8>, HashSet<u32>>,
    pub fonts: HashMap<String, OutFont>,
    /// Letras novas que a páxina actual necesita nos seus recursos.
    pub page_fonts: Vec<(Vec<u8>, ObjectId)>,
    /// Liñas extra, ao final da páxina.
    pub pending: Vec<Vec<Operation>>,
    pub reports: Vec<ZoneReport>,
}

impl Plan {
    pub fn new(zones: Vec<Option<ZonePlan>>, groups: Vec<Vec<f32>>, used: HashMap<Vec<u8>, HashSet<u32>>, fonts: HashMap<String, OutFont>) -> Self {
        let n = zones.len();
        Plan { zones, groups, used, fonts, page_fonts: Vec::new(), pending: Vec::new(), reports: vec![ZoneReport::default(); n] }
    }

    fn out_font(&mut self, doc: &mut Document, key: &str) -> Option<(Vec<u8>, Vec<f32>)> {
        if !self.fonts.contains_key(key) {
            let name = format!("FTrasno{}", self.fonts.len());
            let spec = Some(key.to_string());
            let ctx = Ctx::named(doc, &spec, name.clone()).ok()?;
            let widths: Vec<f32> = match &ctx.embedded {
                Some(e) => e.widths.clone(),
                None => match crate::standard_widths::STANDARD_WIDTHS.iter().find(|(n, _)| *n == key) {
                    Some((_, t)) => t.iter().map(|w| *w as f32).collect(),
                    None => vec![500.0; 224],
                },
            };
            self.fonts.insert(key.to_string(), OutFont { name: name.into_bytes(), id: ctx.font, widths });
        }
        let f = &self.fonts[key];
        if !self.page_fonts.iter().any(|(n, _)| *n == f.name) {
            self.page_fonts.push((f.name.clone(), f.id));
        }
        Some((f.name.clone(), f.widths.clone()))
    }
}

/// Estado do texto onde empeza un grupo (unha liña do texto antigo que se quita).
pub(crate) struct GroupCtx<'a> {
    pub zi: usize,
    pub g: usize,
    pub total: usize,
    pub font_res: &'a [u8],
    pub font: &'a FontInfo,
    pub fs: f32,
    pub tc: f32,
    pub tw: f32,
    pub th: f32,
    pub rise: f32,
    pub fill: &'a [Operation],
    /// Matriz do texto (texto → páxina) no primeiro glifo.
    pub m: M,
}

pub(crate) enum Run {
    /// Nada que escribir (liña baleira ou non se pode escribir).
    None,
    /// Bytes na mesma letra, tamaño e cor: van no mesmo TJ.
    Inline(Vec<u8>),
    /// Cambia a letra, o tamaño ou a cor: operacións que van entre medias.
    Switched(Vec<Operation>),
}

pub(crate) struct GroupOut {
    pub run: Run,
    /// Cantas unidades do espazo do texto avanza o texto novo (sen contar o desprazamento do aliñado).
    pub adv: f32,
    /// Desprazamento previo do aliñado, en unidades do espazo do texto (positivo = á dereita).
    pub shift: f32,
}

fn hexs(b: &[u8]) -> Object {
    Object::String(b.to_vec(), StringFormat::Hexadecimal)
}

fn bytes_of(codes: &Coded, two_byte: bool) -> Vec<u8> {
    let mut v = Vec::with_capacity(codes.len() * 2);
    for (c, _) in codes {
        if two_byte {
            v.extend_from_slice(&(*c as u16).to_be_bytes());
        } else {
            v.push(*c as u8);
        }
    }
    v
}

/// Cor en «#rrggbb» dun estado de cor de enchido sinxelo (g, rg ou k).
pub(crate) fn color_hex(fill: &[Operation]) -> Option<String> {
    let [op] = fill else { return None };
    let v: Vec<f32> = op.operands.iter().map(num).collect();
    let (r, g, b) = match (op.operator.as_str(), v.as_slice()) {
        ("g", [x]) => (*x, *x, *x),
        ("rg", [r, g, b]) => (*r, *g, *b),
        ("k", [c, m, y, k]) => ((1.0 - c) * (1.0 - k), (1.0 - m) * (1.0 - k), (1.0 - y) * (1.0 - k)),
        _ => return None,
    };
    let h = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Some(format!("#{:02x}{:02x}{:02x}", h(r), h(g), h(b)))
}

impl Plan {
    /// Decide como se escribe a liña do grupo (e as que sobran) e devolve o que vai no sitio do texto antigo.
    pub fn start_group(&mut self, doc: &mut Document, c: &GroupCtx) -> GroupOut {
        let nothing = GroupOut { run: Run::None, adv: 0.0, shift: 0.0 };
        let Some(zp) = self.zones.get(c.zi).and_then(|z| z.clone()) else { return nothing };
        let n = zp.lines.len();
        let own: Vec<&str> = if c.g + 1 < c.total {
            zp.lines.get(c.g).map(|l| vec![l.as_str()]).unwrap_or_default()
        } else if c.g < n {
            zp.lines[c.g..].iter().map(|l| l.as_str()).collect()
        } else {
            Vec::new()
        };
        let yscale = (c.m[2] * c.m[2] + c.m[3] * c.m[3]).sqrt().max(1e-6);
        let rep = &mut self.reports[c.zi];
        if c.g == 0 {
            rep.inplace = true;
            rep.font = c.font.base.clone();
            rep.size = c.fs * yscale;
            rep.color = if c.fill.is_empty() { Some("#000000".to_string()) } else { color_hex(c.fill) };
        }
        if own.iter().all(|l| l.trim().is_empty()) {
            return nothing;
        }
        let used = self.used.get(c.font_res).cloned();

        // Candidatas: a elixida polo usuario; ou a do PDF e despois a de reserva.
        enum Cand {
            Orig,
            Out(String),
        }
        let mut cands: Vec<Cand> = Vec::new();
        match &zp.custom {
            Some(k) => cands.push(Cand::Out(k.clone())),
            None => {
                cands.push(Cand::Orig);
                cands.push(Cand::Out(zp.fallback.clone().unwrap_or_else(|| "Helvetica".to_string())));
            }
        }
        let mut chosen: Option<(Cand, Vec<Coded>, Vec<u8> /*nome*/)> = None;
        let mut bad: Vec<char> = Vec::new();
        for cand in cands {
            let mut all: Vec<Coded> = Vec::new();
            let mut ok = true;
            let mut name = Vec::new();
            let mut widths = Vec::new();
            if let Cand::Out(k) = &cand {
                match self.out_font(doc, k) {
                    Some((n, w)) => {
                        name = n;
                        widths = w;
                    }
                    None => {
                        bad.extend(own.iter().flat_map(|l| l.chars()).filter(|ch| !ch.is_whitespace()));
                        continue;
                    }
                }
            }
            for l in &own {
                let r = match &cand {
                    Cand::Orig => encode_orig(c.font, l, used.as_ref()),
                    Cand::Out(_) => encode_out(&widths, l),
                };
                match r {
                    Ok(v) => all.push(v),
                    Err(b) => {
                        bad = b;
                        ok = false;
                        break;
                    }
                }
            }
            if ok {
                bad.clear();
                chosen = Some((cand, all, name));
                break;
            }
        }
        let Some((cand, coded, out_name)) = chosen else {
            let rep = &mut self.reports[c.zi];
            for b in bad {
                if !rep.bad.contains(&b) {
                    rep.bad.push(b);
                }
            }
            return nothing;
        };
        let orig = matches!(cand, Cand::Orig);
        if c.g == 0 {
            self.reports[c.zi].kept_font = orig;
        }
        let two_byte = orig && c.font.two_byte;
        let fs_e = zp.size_pt.map(|s| s / yscale).unwrap_or(c.fs).max(0.01);
        let width_of = |line: &Coded| -> f32 { line.iter().map(|(code, w)| (w * fs_e + c.tc + if !two_byte && *code == 32 { c.tw } else { 0.0 }) * c.th).sum() };
        let first = &coded[0];
        let w1 = width_of(first);
        let a_old = self.groups.get(c.zi).and_then(|g| g.get(c.g)).copied().unwrap_or(w1);
        let shift = match zp.align {
            Align::Left => 0.0,
            Align::Center => (a_old - w1) / 2.0,
            Align::Right => a_old - w1,
        };
        let font_name: Vec<u8> = if orig { c.font_res.to_vec() } else { out_name };
        let tf = |name: &[u8], size: f32| Operation::new("Tf", vec![Object::Name(name.to_vec()), Object::Real(size)]);
        let restore_fill = |ops: &mut Vec<Operation>| {
            if c.fill.is_empty() {
                ops.push(Operation::new("g", vec![Object::Real(0.0)]));
            } else {
                ops.extend(c.fill.iter().cloned());
            }
        };
        let color_op = zp.color.map(|k| Operation::new("rg", vec![Object::Real(k[0]), Object::Real(k[1]), Object::Real(k[2])]));
        let switched = !orig || zp.size_pt.is_some() || color_op.is_some();
        let run = if !switched {
            Run::Inline(bytes_of(first, two_byte))
        } else {
            let mut ops = Vec::new();
            if let Some(co) = &color_op {
                ops.push(co.clone());
            }
            ops.push(tf(&font_name, fs_e));
            ops.push(Operation::new("TJ", vec![Object::Array(vec![hexs(&bytes_of(first, two_byte))])]));
            ops.push(tf(c.font_res, c.fs));
            if color_op.is_some() {
                restore_fill(&mut ops);
            }
            Run::Switched(ops)
        };

        // Liñas que sobran: ao final da páxina, debaixo da primeira, coa mesma letra, tamaño e cor.
        let lead_pt = if zp.leading > 0.0 { zp.leading } else { 1.2 * fs_e * yscale };
        let lead_text = lead_pt / yscale;
        for (j, line) in coded.iter().enumerate().skip(1) {
            if own[j].trim().is_empty() {
                continue;
            }
            let mut ops = vec![Operation::new("q", vec![]), Operation::new("BT", vec![]), tf(&font_name, fs_e)];
            if c.tc != 0.0 {
                ops.push(Operation::new("Tc", vec![Object::Real(c.tc)]));
            }
            if c.tw != 0.0 {
                ops.push(Operation::new("Tw", vec![Object::Real(c.tw)]));
            }
            if (c.th - 1.0).abs() > 1e-6 {
                ops.push(Operation::new("Tz", vec![Object::Real(c.th * 100.0)]));
            }
            if c.rise != 0.0 {
                ops.push(Operation::new("Ts", vec![Object::Real(c.rise)]));
            }
            match &color_op {
                Some(co) => ops.push(co.clone()),
                None => ops.extend(c.fill.iter().cloned()),
            }
            let wl = width_of(line);
            let sh = match zp.align {
                Align::Left => 0.0,
                Align::Center => (a_old - wl) / 2.0,
                Align::Right => a_old - wl,
            };
            let m = mul(&[1.0, 0.0, 0.0, 1.0, sh, -(j as f32) * lead_text], &c.m);
            ops.push(Operation::new("Tm", m.iter().map(|v| Object::Real(*v)).collect()));
            ops.push(Operation::new("TJ", vec![Object::Array(vec![hexs(&bytes_of(line, two_byte))])]));
            ops.push(Operation::new("ET", vec![]));
            ops.push(Operation::new("Q", vec![]));
            self.pending.push(ops);
        }
        GroupOut { run, adv: w1, shift }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use lopdf::{dictionary, Stream};

    #[test]
    fn le_o_tounicode_con_bfchar_bfrange_e_listas() {
        let cmap = br#"/CIDInit /ProcSet findresource begin 12 dict begin begincmap
            1 begincodespacerange <0000> <FFFF> endcodespacerange
            2 beginbfchar <0003> <0020> <0004> <00C1> endbfchar
            3 beginbfrange <0010> <0012> <0041> <0020> <0021> [<0061> <0062>] <0030> <0030> <00660069> endbfrange
            endcmap"#;
        let m = parse_to_unicode(cmap);
        assert_eq!(m.get(&3), Some(&' '));
        assert_eq!(m.get(&4), Some(&'Á'));
        assert_eq!((m.get(&0x10), m.get(&0x11), m.get(&0x12)), (Some(&'A'), Some(&'B'), Some(&'C')), "intervalo con destino que sobe");
        assert_eq!((m.get(&0x20), m.get(&0x21)), (Some(&'a'), Some(&'b')), "intervalo con lista");
        assert_eq!(m.get(&0x30), None, "unha ligadura de varias letras non vale para escribir");
        // Destino fóra do plano básico (un par substituto).
        let m = parse_to_unicode(b"1 beginbfchar <0001> <D83DDE00> endbfchar");
        assert_eq!(m.get(&1), Some(&'😀'));
        assert!(parse_to_unicode(b"nada de nada").is_empty());
    }

    #[test]
    fn nomes_de_glifos_e_codificacions() {
        assert_eq!(glyph_unicode("eacute"), Some('é'));
        assert_eq!(glyph_unicode("Euro"), Some('€'));
        assert_eq!(glyph_unicode("quotedblleft"), Some('“'));
        assert_eq!(glyph_unicode("uni20AC"), Some('€'));
        assert_eq!(glyph_unicode("u1F600"), Some('😀'));
        assert_eq!(glyph_unicode("space"), Some(' '));
        assert_eq!(glyph_unicode("hyphen"), Some('-'));
        assert_eq!(glyph_unicode("fi"), None);
        assert_eq!(glyph_unicode("uacute"), Some('ú'));
        // Os nomes dos 224 códigos WinAnsi dan a letra do propio código.
        for code in 0x20u32..=0xFF {
            let name = WIN_NAMES[(code - 0x20) as usize];
            let c = glyph_unicode(name).unwrap();
            if name != "space" && name != "hyphen" && name != "bullet" {
                assert_eq!(c, cp1252_char(code), "{name} ({code:#x})");
            }
        }
        let mut m = HashMap::new();
        assert!(fill_base(&mut m, b"MacRomanEncoding"));
        assert_eq!((m.get(&0x8E), m.get(&0x96), m.get(&0xA5)), (Some(&'é'), Some(&'ñ'), Some(&'•')));
        let mut m = HashMap::new();
        assert!(fill_base(&mut m, b"WinAnsiEncoding"));
        assert_eq!((m.get(&0xF1), m.get(&0x80), m.get(&0x93)), (Some(&'ñ'), Some(&'€'), Some(&'“')));
        assert!(!fill_base(&mut HashMap::new(), b"MacExpertEncoding"));
    }

    #[test]
    fn subconxuntos_e_anchos_deciden_que_letras_hai() {
        let mut doc = Document::with_version("1.5");
        let ff = doc.add_object(Stream::new(dictionary! {}, vec![0u8; 4]));
        let fd = doc.add_object(dictionary! { "Type" => "FontDescriptor", "FontFile2" => ff });
        let tu = doc.add_object(Stream::new(dictionary! {}, b"1 beginbfrange <41> <43> <0041> endbfrange".to_vec()));
        let sub = dictionary! { "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Arial", "Encoding" => "WinAnsiEncoding", "FontDescriptor" => fd, "ToUnicode" => tu };
        let c = build_codec(&doc, &sub).unwrap();
        assert_eq!(c.present.as_ref().map(|p| p.len()), Some(3), "un subconxunto só leva os glifos do ToUnicode");
        assert_eq!(c.to_code.get(&'A'), Some(&0x41));
        // Sen ToUnicode: só valen os códigos que a páxina xa usa.
        let sub2 = dictionary! { "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "ABCDEF+Arial", "Encoding" => "WinAnsiEncoding", "FontDescriptor" => fd };
        assert_eq!(build_codec(&doc, &sub2).unwrap().present.map(|p| p.len()), Some(0));
        // Incrustada enteira (sen prefixo): vale calquera que se poida codificar.
        let full = dictionary! { "Type" => "Font", "Subtype" => "TrueType", "BaseFont" => "Arial", "Encoding" => "WinAnsiEncoding", "FontDescriptor" => fd };
        assert!(build_codec(&doc, &full).unwrap().present.is_none());
        // Type1 estándar sen codificación: StandardEncoding (só ASCII, aspas tipográficas nos códigos 39 e 96).
        let std = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Helvetica" };
        let c = build_codec(&doc, &std).unwrap();
        assert_eq!((c.to_code.get(&'A'), c.to_code.get(&'ñ'), c.to_code.get(&'\u{2019}')), (Some(&65), None, Some(&0x27)));
        // Type0 sen ToUnicode: non se sabe escribir.
        let t0 = dictionary! { "Type" => "Font", "Subtype" => "Type0", "BaseFont" => "ABCDEF+X", "Encoding" => "Identity-H" };
        assert!(build_codec(&doc, &t0).is_none());
        assert!(is_subset_name("ABCDEF+Calibri") && !is_subset_name("Calibri") && !is_subset_name("abcdef+Calibri"));
    }

    #[test]
    fn diferencias_na_codificacion() {
        let doc = Document::with_version("1.5");
        let f = dictionary! { "Type" => "Font", "Subtype" => "Type1", "BaseFont" => "Times-Roman",
            "Encoding" => dictionary! { "Type" => "Encoding", "BaseEncoding" => "WinAnsiEncoding", "Differences" => vec![200.into(), "eacute".into(), "uni0416".into(), "fi".into()] } };
        let c = build_codec(&doc, &f).unwrap();
        assert_eq!((c.to_code.get(&'é'), c.to_code.get(&'Ж')), (Some(&200), Some(&201)), "a letra que ten dous códigos usa o máis baixo");
        assert!(!c.to_code.values().any(|v| *v == 202), "un glifo sen letra coñecida non se escribe");
    }
}
