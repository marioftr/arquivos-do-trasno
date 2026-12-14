//! Información lexible dun ficheiro (imaxe, PDF, modelo 3D...) para a pestana Información.
//! Cada ficheiro dá un «resumo» (o que lle interesa a calquera) e unha vista «avanzada» (o resto, xa traducido a palabras).
//! As datas van como `@date:<segundos>` para que a interface as escriba co formato do idioma.

use crate::error::{EngineError, Result};
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Serialize, Default, Clone)]
pub struct Group {
    pub title: String,
    pub rows: Vec<[String; 2]>,
}

#[derive(Debug, Serialize, Default)]
pub struct Info {
    pub summary: Vec<Group>,
    pub advanced: Vec<Group>,
}

fn row(l: &str, v: impl Into<String>) -> [String; 2] {
    [l.to_string(), v.into()]
}
/// Fila que só se amosa na vista avanzada (o resumo leva só as demais).
fn x(l: &str, v: impl Into<String>) -> [String; 2] {
    [format!("+{l}"), v.into()]
}

/// O resumo é un só grupo «Información» coas poucas filas de sempre (tamaño, dimensións, páxinas); a avanzada leva
/// todas as filas, agrupadas (co «+» quitado), e mais os grupos extra.
fn finish(groups: Vec<Group>, extra: Vec<Group>) -> Info {
    let strip = |g: &Group| Group { title: g.title.clone(), rows: g.rows.iter().map(|r| [r[0].trim_start_matches('+').to_string(), r[1].clone()]).collect() };
    let order = ["Tipo", "Tamaño", "Dimensións", "Páxinas"];
    let mut core: Vec<[String; 2]> = groups.iter().flat_map(|g| g.rows.iter()).filter(|r| !r[0].starts_with('+')).cloned().collect();
    core.sort_by_key(|r| order.iter().position(|o| *o == r[0]).unwrap_or(order.len()));
    let summary = if core.is_empty() { vec![] } else { vec![Group { title: "Información".to_string(), rows: core }] };
    let mut advanced: Vec<Group> = groups.iter().map(strip).filter(|g| !g.rows.is_empty()).collect();
    advanced.extend(extra);
    Info { summary, advanced }
}

fn group(title: &str, rows: Vec<[String; 2]>) -> Group {
    Group { title: title.to_string(), rows }
}

/// Tamaño con unidades e, entre parénteses, os bytes exactos.
pub fn human_size(bytes: u64) -> String {
    const U: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0;
    while v >= 1024.0 && i < U.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {} ({} bytes)", U[i], group_digits(bytes))
    }
}
fn group_digits(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().rev().enumerate() {
        if i > 0 && i % 3 == 0 {
            out.push('\u{a0}');
        }
        out.push(c);
    }
    out.chars().rev().collect()
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 { a } else { gcd(b, a % b) }
}
/// «4:3», «16:9»... se a proporción é unha das habituais; senón, a fracción simplificada.
fn ratio_text(w: u64, h: u64) -> String {
    if w == 0 || h == 0 {
        return String::new();
    }
    let r = w as f64 / h as f64;
    for (a, b) in [(1u64, 1u64), (4, 3), (3, 2), (16, 9), (21, 9), (5, 4), (16, 10), (3, 4), (2, 3), (9, 16), (4, 5)] {
        if ((a as f64 / b as f64) - r).abs() < 0.015 {
            return format!("{a}:{b}");
        }
    }
    let g = gcd(w, h);
    if w / g > 50 { format!("{r:.2}:1") } else { format!("{}:{}", w / g, h / g) }
}
fn orientation_text(w: u64, h: u64) -> &'static str {
    if w == h { "Cadrada" } else if w > h { "Horizontal" } else { "Vertical" }
}

fn file_group(path: &Path) -> Group {
    let mut rows = Vec::new();
    if let Ok(m) = std::fs::metadata(path) {
        rows.push(row("Tamaño", human_size(m.len())));
        for (label, t) in [("Creado", m.created()), ("Modificado", m.modified())] {
            if let Ok(t) = t {
                if let Ok(d) = t.duration_since(std::time::UNIX_EPOCH) {
                    rows.push(x(label, format!("@date:{}", d.as_secs())));
                }
            }
        }
    }
    if let Some(e) = path.extension().and_then(|e| e.to_str()) {
        rows.insert(0, row("Tipo", e.to_uppercase()));
    }
    group("Ficheiro", rows)
}

// ------------------------------------------------------------------ imaxes

fn color_text(c: image::ColorType) -> (&'static str, &'static str) {
    use image::ColorType::*;
    match c {
        L8 => ("Escala de grises", "8 bits"),
        La8 => ("Escala de grises con transparencia", "8 bits"),
        Rgb8 => ("Cor (RGB)", "8 bits por canle"),
        Rgba8 => ("Cor (RGB) con transparencia", "8 bits por canle"),
        L16 => ("Escala de grises", "16 bits"),
        La16 => ("Escala de grises con transparencia", "16 bits"),
        Rgb16 => ("Cor (RGB)", "16 bits por canle"),
        Rgba16 => ("Cor (RGB) con transparencia", "16 bits por canle"),
        Rgb32F => ("Cor (RGB)", "32 bits en coma flotante"),
        Rgba32F => ("Cor (RGB) con transparencia", "32 bits en coma flotante"),
        _ => ("Outro", ""),
    }
}

pub fn describe_image(path: &Path) -> Result<Info> {
    use image::ImageDecoder;
    let readable = crate::image_ffmpeg::readable(path)?;
    let ext_label = crate::formats::extension_of(path).filter(|e| crate::image_ffmpeg::is_decode_ext(e)).map(|e| e.to_uppercase());
    let reader = image::ImageReader::open(&readable)?.with_guessed_format()?;
    let format = reader.format();
    let mut dec = reader.into_decoder()?;
    let (w, h) = dec.dimensions();
    let (mode, depth) = color_text(dec.color_type());
    let has_alpha = dec.color_type().has_alpha();
    let exif_raw = dec.exif_metadata().ok().flatten();
    let mut summary = Vec::new();
    let mut size_rows = vec![
        row("Dimensións", format!("{w} × {h} px")),
        x("Megapíxeles", format!("{:.1} MP", (w as f64 * h as f64) / 1_000_000.0)),
        x("Forma", format!("{} · {}", orientation_text(w as u64, h as u64), ratio_text(w as u64, h as u64))),
    ];
    size_rows.push(x("Cor", if depth.is_empty() { mode.to_string() } else { format!("{mode} · {depth}") }));
    size_rows.push(x("Transparencia", if has_alpha { "Si" } else { "Non" }));
    size_rows.push(x("Píxeles en total", group_digits(w as u64 * h as u64)));
    if let Some(label) = ext_label {
        size_rows.insert(0, x("Formato", label));
    } else if let Some(f) = format {
        size_rows.insert(0, x("Formato", format!("{f:?}").to_uppercase()));
    }
    summary.push(group("Imaxe", size_rows));

    let mut advanced = Vec::new();
    // EXIF (cámara, data da toma, exposición...) se o ficheiro o ten.
    let exif = exif_raw
        .as_deref()
        .and_then(|raw| exif::Reader::new().read_raw(raw.to_vec()).ok())
        .or_else(|| std::fs::File::open(path).ok().and_then(|f| exif::Reader::new().read_from_container(&mut std::io::BufReader::new(f)).ok()));
    if let Some(ex) = exif {
        let get = |tag: exif::Tag| ex.get_field(tag, exif::In::PRIMARY).map(|f| f.display_value().with_unit(&ex).to_string().trim_matches('"').to_string());
        let mut cam = Vec::new();
        let make = get(exif::Tag::Make);
        let model = get(exif::Tag::Model);
        match (make, model) {
            (Some(a), Some(b)) => cam.push(x("Cámara", if b.starts_with(&a) { b } else { format!("{a} {b}") })),
            (None, Some(b)) | (Some(b), None) => cam.push(x("Cámara", b)),
            _ => {}
        }
        for (label, tag, core) in [
            ("Data da toma", exif::Tag::DateTimeOriginal, false),
            ("Exposición", exif::Tag::ExposureTime, false),
            ("Apertura", exif::Tag::FNumber, false),
            ("ISO", exif::Tag::PhotographicSensitivity, false),
            ("Distancia focal", exif::Tag::FocalLength, false),
            ("Obxectivo", exif::Tag::LensModel, false),
            ("Programa", exif::Tag::Software, false),
        ] {
            if let Some(v) = get(tag) {
                cam.push(if core { row(label, v) } else { x(label, v) });
            }
        }
        if ex.get_field(exif::Tag::GPSLatitude, exif::In::PRIMARY).is_some() {
            cam.push(x("Localización GPS", "Si (a foto garda onde se tomou)"));
        }
        if !cam.is_empty() {
            summary.push(group("Cámara", cam));
        }
        let all: Vec<[String; 2]> = ex.fields().map(|f| [format!("{}", f.tag), f.display_value().with_unit(&ex).to_string().trim_matches('"').to_string()]).collect();
        if !all.is_empty() {
            advanced.push(group("Datos EXIF", all));
        }
    }
    summary.push(file_group(path));
    Ok(finish(summary, advanced))
}

// --------------------------------------------------------------------- PDF

fn paper_name(w_mm: f64, h_mm: f64) -> Option<&'static str> {
    let (a, b) = if w_mm < h_mm { (w_mm, h_mm) } else { (h_mm, w_mm) };
    for (n, pw, ph) in [("A3", 297.0, 420.0), ("A4", 210.0, 297.0), ("A5", 148.0, 210.0), ("Carta (Letter)", 215.9, 279.4), ("Legal", 215.9, 355.6)] {
        if (a - pw).abs() < 3.0 && (b - ph).abs() < 3.0 {
            return Some(n);
        }
    }
    None
}

fn pdf_text(o: &lopdf::Object) -> Option<String> {
    match o {
        lopdf::Object::String(b, _) => {
            if b.starts_with(&[0xFE, 0xFF]) {
                let u: Vec<u16> = b[2..].chunks(2).filter(|c| c.len() == 2).map(|c| u16::from_be_bytes([c[0], c[1]])).collect();
                Some(String::from_utf16_lossy(&u))
            } else {
                Some(b.iter().map(|c| *c as char).collect())
            }
        }
        lopdf::Object::Name(n) => Some(String::from_utf8_lossy(n).to_string()),
        _ => None,
    }
}

/// `D:20240131120000+01'00'` → segundos desde 1970 (aprox., sen zona horaria).
fn pdf_date(s: &str) -> Option<String> {
    let d = s.trim_start_matches("D:");
    let n = |a: usize, b: usize| d.get(a..b).and_then(|x| x.parse::<i64>().ok());
    let (y, m, day) = (n(0, 4)?, n(4, 6).unwrap_or(1), n(6, 8).unwrap_or(1));
    let (hh, mm, ss) = (n(8, 10).unwrap_or(0), n(10, 12).unwrap_or(0), n(12, 14).unwrap_or(0));
    // días desde 1970 (algoritmo de Howard Hinnant)
    let y2 = if m <= 2 { y - 1 } else { y };
    let era = y2.div_euclid(400);
    let yoe = y2 - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146097 + doe - 719468;
    Some(format!("@date:{}", days * 86400 + hh * 3600 + mm * 60 + ss))
}

pub fn describe_pdf(path: &Path) -> Result<Info> {
    let mut summary = Vec::new();
    let mut advanced = Vec::new();
    match lopdf::Document::load(path) {
        Ok(doc) => {
            let pages = doc.get_pages();
            let m = crate::pdf_meta::meta_of(&doc);
            let mut page_rows = vec![row("Páxinas", pages.len().to_string()), x("Versión do PDF", doc.version.clone())];
            // O título e o idioma tamén van no resumo: os lectores amosan un ou outro segundo de onde o lean (Info, XMP ou catálogo).
            let title = if m.title.trim().is_empty() { m.xmp_title.clone() } else { m.title.clone() };
            if !title.trim().is_empty() {
                page_rows.push(row("Título", title));
            }
            let lang = if m.language.trim().is_empty() { m.xmp_language.clone() } else { m.language.clone() };
            if !lang.trim().is_empty() {
                page_rows.push(row("Idioma", lang));
            }
            // tamaño da primeira páxina
            if let Some((_, id)) = pages.iter().next() {
                if let Ok(d) = doc.get_dictionary(*id) {
                    if let Ok(mb) = d.get(b"MediaBox").and_then(|o| o.as_array()) {
                        let v: Vec<f64> = mb.iter().filter_map(|o| o.as_float().map(|f| f as f64).ok().or_else(|| o.as_i64().ok().map(|i| i as f64))).collect();
                        if v.len() == 4 {
                            let (w, h) = ((v[2] - v[0]).abs() * 25.4 / 72.0, (v[3] - v[1]).abs() * 25.4 / 72.0);
                            let name = paper_name(w, h).map(|n| format!(" · {n}")).unwrap_or_default();
                            page_rows.push(x("Tamaño da páxina", format!("{w:.0} × {h:.0} mm{name}")));
                        }
                    }
                }
            }
            page_rows.push(x("Protexido con contrasinal", if doc.is_encrypted() { "Si" } else { "Non" }));
            summary.push(group("Documento", page_rows));

            let mut meta = Vec::new();
            let mut raw = Vec::new();
            if let Ok(info) = doc.trailer.get(b"Info").and_then(|o| doc.dereference(o)).and_then(|(_, o)| o.as_dict().cloned()) {
                for (k, label) in [("Title", "Título"), ("Author", "Autoría"), ("Subject", "Asunto"), ("Keywords", "Palabras clave"), ("Creator", "Creado con"), ("Producer", "Convertido con"), ("CreationDate", "Data de creación"), ("ModDate", "Última modificación")] {
                    if let Some(v) = info.get(k.as_bytes()).ok().and_then(|o| doc.dereference(o).ok().map(|x| x.1)).and_then(pdf_text) {
                        let v = if k.ends_with("Date") { pdf_date(&v).unwrap_or(v) } else { v };
                        if !v.trim().is_empty() {
                            meta.push(x(label, v));
                        }
                    }
                }
                for (k, v) in info.iter() {
                    if let Some(t) = pdf_text(v) {
                        raw.push([String::from_utf8_lossy(k).to_string(), t]);
                    }
                }
            }
            if !meta.is_empty() {
                summary.push(group("Datos do documento", meta));
            }
            // Idioma do catálogo e paquete XMP: son sitios distintos do `Info` e cada lector mira o seu.
            let mut xmp_rows = Vec::new();
            for (label, v) in [
                ("Idioma (catálogo)", &m.language),
                ("Título (XMP)", &m.xmp_title),
                ("Autoría (XMP)", &m.xmp_author),
                ("Descrición (XMP)", &m.xmp_description),
                ("Idioma (XMP)", &m.xmp_language),
                ("Palabras clave (XMP)", &m.xmp_keywords),
            ] {
                if !v.trim().is_empty() {
                    xmp_rows.push(x(label, v.clone()));
                }
            }
            if !xmp_rows.is_empty() {
                summary.push(group("Idioma e XMP", xmp_rows));
            }
            if let Some(xmp) = crate::pdf_meta::read_xmp(path) {
                let props = crate::pdf_meta::xmp_properties(&xmp);
                if !props.is_empty() {
                    advanced.push(group("XMP completo", props));
                }
            }
            let images = doc.objects.values().filter(|o| matches!(o, lopdf::Object::Stream(s) if s.dict.get(b"Subtype").ok().and_then(|x| x.as_name().ok()) == Some(b"Image"))).count();
            let has = |k: &[u8]| doc.catalog().ok().is_some_and(|c| c.has(k));
            advanced.push(group(
                "Estrutura",
                vec![
                    row("Imaxes dentro do PDF", images.to_string()),
                    row("Formularios", if has(b"AcroForm") { "Si" } else { "Non" }),
                    row("Marcadores (índice)", if has(b"Outlines") { "Si" } else { "Non" }),
                    row("Obxectos internos", doc.objects.len().to_string()),
                ],
            ));
            if !raw.is_empty() {
                advanced.push(group("Metadatos completos", raw));
            }
        }
        Err(e) => {
            // Moitas veces: PDF con contrasinal.
            summary.push(group("Documento", vec![row("Estado", format!("Non puiden lelo por dentro ({e}); pode estar protexido"))]));
        }
    }
    summary.push(file_group(path));
    Ok(finish(summary, advanced))
}

// ---------------------------------------------------------------------- 3D

pub fn describe_model(path: &Path) -> Result<Info> {
    let mesh = crate::model3d::read_mesh_public(path)?;
    let mut lo = [f32::MAX; 3];
    let mut hi = [f32::MIN; 3];
    for v in &mesh.vertices {
        for i in 0..3 {
            lo[i] = lo[i].min(v[i]);
            hi[i] = hi[i].max(v[i]);
        }
    }
    if mesh.vertices.is_empty() {
        lo = [0.0; 3];
        hi = [0.0; 3];
    }
    let d = [hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2]];
    let fmt = |x: f32| format!("{x:.3}");
    let summary = vec![
        group(
            "Modelo",
            vec![
                x("Vértices", group_digits(mesh.vertices.len() as u64)),
                x("Triángulos", group_digits(mesh.faces.len() as u64)),
                x("Tamaño (ancho × alto × fondo)", format!("{} × {} × {}", fmt(d[0]), fmt(d[1]), fmt(d[2]))),
            ],
        ),
        file_group(path),
    ];
    let advanced = vec![group(
        "Caixa que o contén",
        vec![
            row("Mínimo (x, y, z)", format!("{}, {}, {}", fmt(lo[0]), fmt(lo[1]), fmt(lo[2]))),
            row("Máximo (x, y, z)", format!("{}, {}, {}", fmt(hi[0]), fmt(hi[1]), fmt(hi[2]))),
            row("Centro", format!("{}, {}, {}", fmt((lo[0] + hi[0]) / 2.0), fmt((lo[1] + hi[1]) / 2.0), fmt((lo[2] + hi[2]) / 2.0))),
        ],
    )];
    Ok(finish(summary, advanced))
}

// ------------------------------------------------------------------ libros e cómics

pub fn describe_book(path: &Path) -> Result<Info> {
    let i = crate::ebook::info(path)?;
    let m = &i.meta;
    let opt = |l: &str, v: &str, summary: bool| -> Option<[String; 2]> {
        if v.trim().is_empty() {
            None
        } else if summary {
            Some(row(l, v))
        } else {
            Some(x(l, v))
        }
    };
    let mut book: Vec<[String; 2]> = Vec::new();
    book.extend(opt("Título", &m.title, true));
    book.extend(opt("Autoría", &m.author, true));
    book.extend(opt("Idioma", &m.language, true));
    book.push(row("Capítulos", i.chapters.to_string()));
    book.push(row("Palabras", group_digits(i.words as u64)));
    book.extend(opt("Editorial", &m.publisher, false));
    book.extend(opt("Data", &m.date, false));
    book.extend(opt("Serie", &m.series, false));
    book.extend(opt("Número da serie", &m.series_index, false));
    book.extend(opt("Palabras clave", &m.keywords, false));
    book.extend(opt("Descrición", &m.description, false));
    book.extend(opt("Identificador", &i.identifier, false));
    book.push(x("Formato", if i.version.is_empty() { i.format.clone() } else { format!("{} {}", i.format, i.version) }));
    book.push(x("Imaxes", i.images.to_string()));
    book.push(x("Portada", if i.has_cover { "Si" } else { "Non" }));
    if i.format == "EPUB" {
        book.push(x("Ficheiros dentro do paquete", i.files.to_string()));
    }
    Ok(finish(vec![group("Libro", book), file_group(path)], vec![]))
}

pub fn describe_comic(path: &Path) -> Result<Info> {
    let i = crate::comic::info(path)?;
    let m = &i.meta;
    let mut rows: Vec<[String; 2]> = vec![row("Páxinas", i.pages.to_string())];
    if i.width > 0 {
        rows.push(row("Dimensións", format!("{} × {} px (primeira páxina)", i.width, i.height)));
    }
    for (l, v) in [("Título", &m.title), ("Serie", &m.series), ("Número", &m.number), ("Autoría", &m.writer), ("Editorial", &m.publisher), ("Ano", &m.year), ("Resumo", &m.summary)] {
        if !v.is_empty() {
            rows.push(x(l, v.clone()));
        }
    }
    rows.push(x("Peso das imaxes", human_size(i.image_bytes)));
    Ok(finish(vec![group("Cómic", rows), file_group(path)], vec![]))
}

/// Información segundo o tipo de ficheiro; para audio e vídeo ocúpase a interface (ffprobe).
pub fn describe(path: &Path) -> Result<Info> {
    if !path.is_file() {
        return Err(EngineError::InputNotFound(path.to_path_buf()));
    }
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase();
    match ext.as_str() {
        "pdf" => describe_pdf(path),
        "epub" | "fb2" => describe_book(path),
        "cbz" => describe_comic(path),
        "obj" | "stl" | "ply" => describe_model(path),
        _ => match describe_image(path) {
            Ok(i) => Ok(i),
            Err(_) => Ok(finish(vec![file_group(path)], vec![])),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn has(i: &Info, label: &str, value: &str) -> bool {
        i.summary.iter().flat_map(|g| &g.rows).any(|r| r[0] == label && r[1].contains(value))
    }

    #[test]
    fn describe_dun_png_e_dun_pdf() {
        let dir = tempfile::tempdir().unwrap();
        let png = dir.path().join("a.png");
        image::RgbaImage::from_pixel(160, 90, image::Rgba([10, 20, 30, 255])).save(&png).unwrap();
        let i = describe(&png).unwrap();
        assert!(has(&i, "Dimensións", "160 × 90"));
        assert!(!has(&i, "Formato", "PNG"), "o resumo leva só o de sempre");
        // «Forma» só sae na vista avanzada, que leva todo o do resumo e máis.
        assert!(!has(&i, "Forma", "16:9"));
        assert!(i.advanced.iter().flat_map(|g| &g.rows).any(|r| r[0] == "Forma" && r[1].contains("16:9")));
        assert!(i.advanced.iter().flat_map(|g| &g.rows).any(|r| r[0] == "Dimensións"));

        let txt = dir.path().join("a.txt");
        std::fs::write(&txt, "ola").unwrap();
        let pdf = dir.path().join("a.pdf");
        crate::pdf::text_to_pdf(&txt, &pdf, false).unwrap();
        let p = describe(&pdf).unwrap();
        assert!(has(&p, "Páxinas", "1"));
        assert!(p.advanced.iter().flat_map(|g| &g.rows).any(|r| r[0] == "Tamaño da páxina" && r[1].contains("A4")));
    }

    #[test]
    fn proporcions_habituais() {
        assert_eq!(ratio_text(1920, 1080), "16:9");
        assert_eq!(ratio_text(720, 576), "5:4");
        assert_eq!(ratio_text(1000, 1000), "1:1");
    }
}
