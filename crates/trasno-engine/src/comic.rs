//! Cómics en CBZ (un ZIP de imaxes) e compresión das imaxes dun CBZ ou dun EPUB.
//!
//! Sempre se traballa sobre unha copia. As páxinas ordénanse polo nome, co número como número («2» antes de «10»).

use crate::ebook::{elements, tokenize, unique_in, Tok};
use crate::error::{EngineError, Result};
use crate::integrity::{ensure_distinct, AtomicOutput};
use serde::Serialize;
use std::cmp::Ordering;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

fn bad<T>(m: &str) -> Result<T> {
    Err(EngineError::Book(m.to_string()))
}

fn zerr(e: zip::result::ZipError) -> EngineError {
    EngineError::Book(format!("{e}"))
}

type Zip = zip::ZipArchive<std::fs::File>;

fn open(path: &Path) -> Result<Zip> {
    if !path.is_file() {
        return Err(EngineError::InputNotFound(path.to_path_buf()));
    }
    zip::ZipArchive::new(std::fs::File::open(path)?).map_err(|_| EngineError::Book("O ficheiro non é un paquete válido: está estragado ou non é do formato que di a extensión.".into()))
}

pub fn is_image_name(name: &str) -> bool {
    matches!(name.rsplit('.').next().unwrap_or("").to_lowercase().as_str(), "jpg" | "jpeg" | "png" | "gif" | "webp" | "bmp" | "tif" | "tiff" | "avif")
}

/// Orde «natural»: «pax2» vai antes ca «pax10».
pub fn natural(a: &str, b: &str) -> Ordering {
    let chunks = |s: &str| -> Vec<(bool, u64, String)> {
        let mut out = Vec::new();
        let mut cur = String::new();
        let mut num = false;
        for c in s.to_lowercase().chars() {
            if c.is_ascii_digit() != num && !cur.is_empty() {
                out.push((num, cur.parse().unwrap_or(0), std::mem::take(&mut cur)));
            }
            num = c.is_ascii_digit();
            cur.push(c);
        }
        if !cur.is_empty() {
            out.push((num, cur.parse().unwrap_or(0), cur));
        }
        out
    };
    let (x, y) = (chunks(a), chunks(b));
    for (p, q) in x.iter().zip(&y) {
        let o = if p.0 && q.0 { p.1.cmp(&q.1) } else { p.2.cmp(&q.2) };
        if o != Ordering::Equal {
            return o;
        }
    }
    x.len().cmp(&y.len())
}

/// Nomes das páxinas (imaxes) do CBZ, en orde de lectura.
pub fn pages(path: &Path) -> Result<Vec<String>> {
    let z = open(path)?;
    let mut v: Vec<String> = z
        .file_names()
        .filter(|n| !n.ends_with('/') && is_image_name(n) && !n.starts_with("__MACOSX") && !n.rsplit('/').next().unwrap_or("").starts_with('.'))
        .map(|s| s.to_string())
        .collect();
    v.sort_by(|a, b| natural(a, b));
    if v.is_empty() {
        return bad("Este cómic non ten páxinas: non hai ningunha imaxe dentro.");
    }
    Ok(v)
}

/// Os bytes dunha entrada do paquete, con límite (o tamaño que declara o ficheiro non se fía).
fn read_named(z: &mut Zip, name: &str) -> Result<Vec<u8>> {
    let f = z.by_name(name).map_err(zerr)?;
    let mut buf = Vec::with_capacity((f.size() as usize).min(64 << 20));
    f.take(crate::ebook::MAX_ENTRY).read_to_end(&mut buf)?;
    Ok(buf)
}

pub fn page_bytes(path: &Path, index: usize) -> Result<(String, Vec<u8>)> {
    let names = pages(path)?;
    let name = names.get(index).ok_or_else(|| EngineError::Book("Esa páxina non existe.".into()))?.clone();
    let bytes = read_named(&mut open(path)?, &name)?;
    Ok((name, bytes))
}

/// Garda a páxina `index` nun ficheiro (para amosala).
pub fn write_page(path: &Path, index: usize, output: &Path) -> Result<()> {
    let (_, bytes) = page_bytes(path, index)?;
    std::fs::write(output, bytes)?;
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ComicMeta {
    pub title: String,
    pub series: String,
    pub number: String,
    pub writer: String,
    pub publisher: String,
    pub year: String,
    pub summary: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ComicInfo {
    pub pages: usize,
    pub width: u32,
    pub height: u32,
    pub image_bytes: u64,
    pub meta: ComicMeta,
}

fn txt(toks: &[Tok], name: &str) -> String {
    elements(toks, name).first().map(|e| e.text.split_whitespace().collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

pub fn info(path: &Path) -> Result<ComicInfo> {
    let names = pages(path)?;
    let mut z = open(path)?;
    let mut image_bytes = 0u64;
    for n in &names {
        if let Ok(f) = z.by_name(n) {
            image_bytes += f.size();
        }
    }
    let (width, height) = page_bytes(path, 0)
        .ok()
        .and_then(|(_, b)| image::ImageReader::new(Cursor::new(b)).with_guessed_format().ok()?.into_dimensions().ok())
        .unwrap_or((0, 0));
    let mut meta = ComicMeta::default();
    let xml_name = z.file_names().find(|n| n.eq_ignore_ascii_case("ComicInfo.xml")).map(|s| s.to_string());
    if let Some(n) = xml_name {
        if let Ok(mut f) = z.by_name(&n) {
            let mut b = Vec::new();
            if f.read_to_end(&mut b).is_ok() {
                let toks = tokenize(&crate::ebook::decode_xml(&b));
                meta = ComicMeta { title: txt(&toks, "title"), series: txt(&toks, "series"), number: txt(&toks, "number"), writer: txt(&toks, "writer"), publisher: txt(&toks, "publisher"), year: txt(&toks, "year"), summary: txt(&toks, "summary") };
            }
        }
    }
    Ok(ComicInfo { pages: names.len(), width, height, image_bytes, meta })
}

/// Garda todas as páxinas no cartafol `dir` co seu nome (sen pisar nada: se existe, engade un número).
pub fn extract(input: &Path, dir: &Path) -> Result<Vec<PathBuf>> {
    let all: Vec<usize> = (0..pages(input)?.len()).collect();
    extract_some(input, dir, &all)
}

/// Garda só as páxinas pedidas (a partir do 0, sen repetir), co número que teñen no cómic.
pub fn extract_some(input: &Path, dir: &Path, which: &[usize]) -> Result<Vec<PathBuf>> {
    let names = pages(input)?;
    let mut z = open(input)?;
    let mut seen = std::collections::HashSet::new();
    let which: Vec<usize> = which.iter().copied().filter(|i| seen.insert(*i)).collect();
    if which.is_empty() {
        return bad("Non hai ningunha páxina que sacar.");
    }
    if which.iter().any(|i| *i >= names.len()) {
        return bad("Esa páxina non existe.");
    }
    std::fs::create_dir_all(dir)?;
    let mut out = Vec::new();
    for i in which {
        let name = &names[i];
        let bytes = read_named(&mut z, name)?;
        let ext = name.rsplit('.').next().unwrap_or("jpg").to_lowercase();
        let target = unique_in(dir, &format!("{:04}.{ext}", i + 1));
        std::fs::write(&target, bytes)?;
        out.push(target);
    }
    Ok(out)
}

/// Miniatura dunha imaxe (JPG, ou PNG se ten transparencia). Se non se pode ler, `None`.
pub fn thumbnail(bytes: &[u8], max: u32) -> Option<(&'static str, Vec<u8>)> {
    let img = image::ImageReader::new(Cursor::new(bytes)).with_guessed_format().ok()?.decode().ok()?;
    let small = img.thumbnail(max, max);
    let mut out = Vec::new();
    if small.color().has_alpha() {
        small.write_to(&mut Cursor::new(&mut out), image::ImageFormat::Png).ok()?;
        Some(("png", out))
    } else {
        image::DynamicImage::ImageRgb8(small.to_rgb8()).write_to(&mut Cursor::new(&mut out), image::ImageFormat::Jpeg).ok()?;
        Some(("jpg", out))
    }
}

/// CBZ → PDF: unha páxina por imaxe, co tamaño da imaxe.
pub fn to_pdf(input: &Path, output: &Path, overwrite: bool) -> Result<PathBuf> {
    ensure_distinct(&[input], output)?;
    let dir = tempfile::tempdir()?;
    let files = extract(input, dir.path())?;
    crate::pdf::images_to_pdf(&files, output, overwrite)
}

// ------------------------------------------------------------------ comprimir imaxes

#[derive(Debug, Clone, Serialize)]
pub struct RecompressReport {
    pub output_path: PathBuf,
    pub images: usize,
    pub changed: usize,
    pub before: u64,
    pub after: u64,
}

fn encode_jpeg(img: &image::DynamicImage, quality: u8) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality.clamp(1, 100));
    if img.color().has_color() {
        enc.encode_image(&img.to_rgb8()).map_err(EngineError::Image)?;
    } else {
        enc.encode_image(&img.to_luma8()).map_err(EngineError::Image)?;
    }
    Ok(buf)
}

fn encode_png(img: &image::DynamicImage) -> Result<Vec<u8>> {
    let mut buf = Vec::new();
    let enc = image::codecs::png::PngEncoder::new_with_quality(&mut buf, image::codecs::png::CompressionType::Best, image::codecs::png::FilterType::Adaptive);
    img.write_with_encoder(enc).map_err(EngineError::Image)?;
    Ok(buf)
}

/// Imaxe nova se compensa: máis pequena ca a orixinal. Só JPEG e PNG (os demais pasan tal cal).
fn recompress_image(name: &str, bytes: &[u8], quality: u8, max_side: Option<u32>) -> Option<Vec<u8>> {
    let ext = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if !matches!(ext.as_str(), "jpg" | "jpeg" | "png") {
        return None;
    }
    let mut img = image::load_from_memory(bytes).ok()?;
    if let Some(m) = max_side.filter(|m| *m > 0) {
        if img.width().max(img.height()) > m {
            img = img.resize(m, m, image::imageops::FilterType::Lanczos3);
        }
    }
    let new = if ext == "png" { encode_png(&img).ok()? } else { encode_jpeg(&img, quality).ok()? };
    (new.len() < bytes.len()).then_some(new)
}

/// Recomprime as imaxes JPEG e PNG dun CBZ ou dun EPUB (calidade dos JPEG e lado máximo opcional) nunha copia.
/// Só se garda unha imaxe nova se pesa menos; o resto do paquete (texto, estilos, orde) queda igual.
pub fn recompress(input: &Path, output: &Path, overwrite: bool, quality: u8, max_side: Option<u32>) -> Result<RecompressReport> {
    ensure_distinct(&[input], output)?;
    let mut z = open(input)?;
    let before = std::fs::metadata(input)?.len();
    let mut out = AtomicOutput::new(output, overwrite)?;
    let (mut images, mut changed) = (0usize, 0usize);
    {
        let mut w = zip::ZipWriter::new(out.as_file_mut());
        let deflated = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        let stored = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        let has_mime = z.by_name("mimetype").is_ok();
        if has_mime {
            let mut b = Vec::new();
            z.by_name("mimetype").map_err(zerr)?.read_to_end(&mut b)?;
            w.start_file("mimetype", stored).map_err(zerr)?;
            w.write_all(&b)?;
        }
        for i in 0..z.len() {
            let (name, is_dir) = {
                let f = z.by_index_raw(i).map_err(zerr)?;
                (f.name().to_string(), f.is_dir())
            };
            if has_mime && name == "mimetype" {
                continue;
            }
            if !is_dir && is_image_name(&name) {
                images += 1;
                let mut bytes = Vec::new();
                z.by_index(i).map_err(zerr)?.take(crate::ebook::MAX_ENTRY).read_to_end(&mut bytes)?;
                if let Some(new) = recompress_image(&name, &bytes, quality, max_side) {
                    w.start_file(name.as_str(), deflated).map_err(zerr)?;
                    w.write_all(&new)?;
                    changed += 1;
                    continue;
                }
            }
            let f = z.by_index_raw(i).map_err(zerr)?;
            w.raw_copy_file(f).map_err(zerr)?;
        }
        w.finish().map_err(zerr)?;
    }
    if images == 0 {
        return bad("Non hai imaxes que comprimir dentro deste ficheiro.");
    }
    let done = out.commit()?;
    let after = std::fs::metadata(&done)?.len();
    if open(&done).map(|z| z.len()).unwrap_or(0) == 0 {
        let _ = std::fs::remove_file(&done);
        return Err(EngineError::EmptyOrCorruptOutput);
    }
    Ok(RecompressReport { output_path: done, images, changed, before, after })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_cbz(path: &Path, n: usize) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(path).unwrap());
        let o = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for i in [10usize, 2, 1].iter().take(n.min(3)) {
            let mut img = image::RgbImage::new(120, 160);
            for (x, y, p) in img.enumerate_pixels_mut() {
                *p = image::Rgb([(x * 2) as u8, (y + *i as u32) as u8, ((x * y) % 255) as u8]);
            }
            let mut buf = Vec::new();
            image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, 98).encode_image(&img).unwrap();
            w.start_file(format!("pax{i}.jpg"), o).unwrap();
            w.write_all(&buf).unwrap();
        }
        w.start_file("ComicInfo.xml", o).unwrap();
        w.write_all(b"<ComicInfo><Title>Un tebeo</Title><Series>Serie</Series><Number>3</Number><Writer>Ana</Writer><Year>2020</Year></ComicInfo>").unwrap();
        w.finish().unwrap();
    }

    #[test]
    fn cbz_paxinas_info_pdf_e_compresion() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("c.cbz");
        make_cbz(&p, 3);
        assert_eq!(pages(&p).unwrap(), vec!["pax1.jpg", "pax2.jpg", "pax10.jpg"]);
        let i = info(&p).unwrap();
        assert_eq!((i.pages, i.width, i.height), (3, 120, 160));
        assert_eq!(i.meta.title, "Un tebeo");
        assert_eq!(i.meta.number, "3");
        let pdf = dir.path().join("c.pdf");
        to_pdf(&p, &pdf, false).unwrap();
        assert_eq!(crate::pdf::page_count(&pdf).unwrap(), 3);
        let out = dir.path().join("c-lixeiro.cbz");
        let r = recompress(&p, &out, false, 40, Some(60)).unwrap();
        assert_eq!(r.images, 3);
        assert_eq!(r.changed, 3);
        assert!(r.after < r.before, "{} < {}", r.after, r.before);
        assert_eq!(pages(&out).unwrap().len(), 3);
        let (_, b) = page_bytes(&out, 0).unwrap();
        let d = image::load_from_memory(&b).unwrap();
        assert_eq!(d.width().max(d.height()), 60);
        let imgs = extract(&p, &dir.path().join("imx")).unwrap();
        assert_eq!(imgs.len(), 3);
    }

    #[test]
    fn saca_so_as_paxinas_elixidas_e_fai_miniaturas() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("c.cbz");
        make_cbz(&p, 3);
        let out = dir.path().join("sel");
        let got = extract_some(&p, &out, &[2, 0, 2]).unwrap();
        assert_eq!(got.len(), 2, "sen repetir");
        let names: Vec<String> = got.iter().map(|g| g.file_name().unwrap().to_string_lossy().to_string()).collect();
        assert_eq!(names, vec!["0003.jpg", "0001.jpg"], "co número da páxina no cómic");
        assert!(extract_some(&p, &out, &[3]).is_err(), "páxina inexistente");
        assert!(extract_some(&p, &out, &[]).is_err());
        let (_, bytes) = page_bytes(&p, 0).unwrap();
        let (ext, small) = thumbnail(&bytes, 40).unwrap();
        assert_eq!(ext, "jpg");
        let d = image::load_from_memory(&small).unwrap();
        assert_eq!(d.width().max(d.height()), 40);
        assert!(thumbnail(b"non e unha imaxe", 40).is_none());
    }
}
