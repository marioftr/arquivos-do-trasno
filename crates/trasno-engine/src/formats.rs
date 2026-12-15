//! Rexistro de formatos coñecidos polo motor, agrupados por categoría.
//! O frontend traduce estes identificadores a nomes en galego; aquí só se
//! traballa con códigos estables (extensións en minúscula, sen o punto).

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Imaxe,
    Audio,
    Video,
    Documento,
    Modelo3d,
    Descoñecido,
}

/// Formatos de imaxe que sabemos decodificar coa crate `image`. HEIC e AVIF
/// requiren códecs adicionais e quedan para máis adiante.
pub const IMAGE_DECODE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "ico", "tiff", "tif", "webp", "pnm", "pbm", "pgm", "ppm",
    "tga", "qoi",
];

pub const IMAGE_ENCODE: &[&str] = &[
    "png", "jpg", "jpeg", "gif", "bmp", "ico", "tiff", "tif", "webp", "pnm", "pbm", "pgm", "ppm",
    "tga", "qoi",
];

pub const AUDIO_EXTS: &[&str] = &[
    "mp3", "wav", "flac", "ogg", "opus", "m4a", "m4b", "aac", "wma", "aiff",
];

pub const VIDEO_EXTS: &[&str] = &[
    "mp4", "mkv", "mov", "avi", "webm", "flv", "wmv", "mpg", "mpeg", "gif",
    // Transmisión MPEG-TS: o que gardan os reproductores de emisións en directo (Ace Stream, IPTV) e as gravadoras de TDT.
    // Só como orixe: non se ofrece como destino (FFmpeg escollería MPEG-2 por defecto).
    "ts",
];

/// Contedores que se len pero non se ofrecen como saída.
pub const VIDEO_INPUT_ONLY: &[&str] = &["ts"];

/// Extensións recoñecidas como categoría "documento". As saídas posibles
/// dependen da orixe (ver `trasno_engine::suggested_targets`): un .pdf
/// convértese a .txt (extracto de texto) e un .txt a .pdf (maquetación
/// sinxela). Formatos ricos (DOCX/ODT) quedan para unha fase posterior.
pub const DOCUMENT_EXTS: &[&str] = &[
    "pdf", "txt", "md", "csv", "json", "xml", "log", "html", "htm", "svg",
    // Documentos de Office: o motor non os le, convérteos Microsoft Office ou LibreOffice (ver `office`).
    "docx", "doc", "docm", "odt", "rtf", "xlsx", "xls", "xlsm", "ods", "pptx", "ppt", "pptm", "ppsx", "pps", "odp",
    // Subtítulos (ver `subtitles`): vense como texto, convértense entre eles e resincronízanse.
    "srt", "vtt", "ass", "ssa",
    // Libros (EPUB, FB2) e cómics (CBZ): ver `ebook` e `comic`.
    "epub", "fb2", "cbz",
];

/// Documentos de texto plano que se poden maquetar nun PDF.
pub const PLAIN_TEXT_EXTS: &[&str] = &["txt", "md", "csv", "json", "xml", "log"];

pub const MODEL3D_EXTS: &[&str] = &["obj", "stl", "ply", "gltf", "glb", "fbx"];

/// Subconxunto de `MODEL3D_EXTS` que o motor sabe realmente converter hoxe
/// (malla de triángulos: vértices + caras). glTF/GLB/FBX recoñécense para
/// detectar a categoría do ficheiro pero a conversión queda para máis
/// adiante (formatos binarios/JSON máis complexos, con materiais e escenas).
pub const MODEL3D_ENGINE_SUPPORTED: &[&str] = &["obj", "stl", "ply"];

pub fn extension_of(path: &std::path::Path) -> Option<String> {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
}

pub fn category_of_extension(ext: &str) -> Category {
    let ext = ext.to_ascii_lowercase();
    if IMAGE_DECODE.contains(&ext.as_str()) || crate::image_ffmpeg::is_decode_ext(&ext) {
        Category::Imaxe
    } else if AUDIO_EXTS.contains(&ext.as_str()) {
        Category::Audio
    } else if VIDEO_EXTS.contains(&ext.as_str()) {
        Category::Video
    } else if DOCUMENT_EXTS.contains(&ext.as_str()) {
        Category::Documento
    } else if MODEL3D_EXTS.contains(&ext.as_str()) {
        Category::Modelo3d
    } else {
        Category::Descoñecido
    }
}

pub fn category_of_path(path: &std::path::Path) -> Category {
    match extension_of(path) {
        Some(ext) => category_of_extension(&ext),
        None => Category::Descoñecido,
    }
}
