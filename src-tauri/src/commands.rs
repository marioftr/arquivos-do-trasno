//! Comandos de Tauri: a fronteira fina entre a UI (TypeScript/Svelte) e o
//! motor de conversión (`trasno-engine`). Non hai lóxica de conversión
//! aquí, só validación de entrada e tradución de erros a texto para a UI.

use serde::Serialize;
use std::path::PathBuf;
use trasno_engine::{Category, ConvertOptions};

fn to_err(e: trasno_engine::EngineError) -> String {
    e.wire()
}

/// Mensaxe propia da aplicación nunha forma que a interface pode traducir.
fn msg(template: &str, params: serde_json::Value) -> String {
    format!("@@{}", serde_json::json!({ "k": template, "p": params }))
}

/// Executa traballo pesado fóra do fío da interface, para que a xanela non
/// se conxele mentres o trasno converte.
async fn blocking<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    tauri::async_runtime::spawn_blocking(job)
        .await
        .map_err(|e| e.to_string())?
}

/// Como `blocking`, para traballos de fondo (vistas previas): non os afectan as cancelacións dos traballos do usuario.
async fn blocking_bg<T, F>(job: F) -> Result<T, String>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, String> + Send + 'static,
{
    blocking(move || trasno_engine::ffmpeg::background(job)).await
}

#[derive(Serialize)]
pub struct ConvertResult {
    pub output_path: String,
    pub bytes_written: u64,
    pub category: Category,
}

#[tauri::command]
pub fn detect_category(path: String) -> Category {
    trasno_engine::formats::category_of_path(&PathBuf::from(path))
}

#[tauri::command]
pub fn begin_job() {
    trasno_engine::ffmpeg::begin_job();
}

/// Cancela o traballo en marcha. Devolve `true` se había un ffmpeg a correr.
#[tauri::command]
pub fn cancel_job() -> bool {
    trasno_engine::ffmpeg::cancel_current()
}

/// `true` se o usuario cancelou o traballo en marcha. Os traballos que fai a interface (como o OCR, páxina a páxina) miran isto entre paso e paso.
#[tauri::command]
pub fn job_cancelled() -> bool {
    trasno_engine::ffmpeg::is_cancelled()
}

/// Pon en pausa (ou retoma) o traballo en marcha. Devolve `true` se había un ffmpeg ao que facerllo.
#[tauri::command]
pub fn pause_job(paused: bool) -> bool {
    trasno_engine::ffmpeg::set_paused(paused)
}

/// Borra un ficheiro que acaba de crear o propio traballo cancelado. Por seguridade só vale para ficheiros
/// creados desde que arrancou esta aplicación (nunca un orixinal) e que non sexan cartafoles.
#[tauri::command]
pub fn discard_output(path: String) -> bool {
    use std::sync::OnceLock;
    static STARTED: OnceLock<std::time::SystemTime> = OnceLock::new();
    let started = *STARTED.get_or_init(std::time::SystemTime::now);
    let p = PathBuf::from(&path);
    let Ok(meta) = std::fs::metadata(&p) else { return false };
    let created = meta.created().or_else(|_| meta.modified()).unwrap_or(std::time::UNIX_EPOCH);
    // Dá un pouco de marxe: STARTED fíxase na primeira chamada, non ao arrancar.
    let limit = started.checked_sub(std::time::Duration::from_secs(3600)).unwrap_or(started);
    if !meta.is_file() || created < limit {
        return false;
    }
    std::fs::remove_file(&p).is_ok()
}

/// Activa os avisos de progreso do ffmpeg: a interface recibe `trasno://progress` (0 a 1).
#[tauri::command]
pub fn enable_progress(app: tauri::AppHandle) {
    use tauri::Emitter;
    let last = std::sync::Mutex::new(-1.0f64);
    trasno_engine::ffmpeg::set_progress_sink(Some(std::sync::Arc::new(move |f: f64| {
        let mut l = last.lock().unwrap_or_else(|e| e.into_inner());
        // Sen inundar a interface: só cando cambia ao menos un 0,5 %.
        if (f - *l).abs() >= 0.005 || f >= 1.0 {
            *l = f;
            let _ = app.emit("trasno://progress", f);
        }
    })));
}

#[tauri::command]
pub fn ffmpeg_available() -> bool {
    trasno_engine::ffmpeg::is_available()
}

/// Idioma que se escolleu no instalador («gl», «es» ou «en»), se o hai: a app ábrese nel a primeira vez.
#[tauri::command]
pub fn installer_lang() -> Option<String> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        let out = std::process::Command::new("reg")
            .creation_flags(0x0800_0000)
            .args(["query", r"HKCU\Software\gal.trasno.estudio", "/v", "Language"])
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let value = text.lines().find(|l| l.trim_start().starts_with("Language"))?.split("REG_SZ").nth(1)?.trim().to_string();
        return ["gl", "es", "en"].contains(&value.as_str()).then_some(value);
    }
    #[cfg(not(windows))]
    None
}

#[tauri::command]
pub fn file_size(path: String) -> Result<u64, String> {
    std::fs::metadata(&path)
        .map(|m| m.len())
        .map_err(|e| e.to_string())
}

/// Permite ao visor da UI ler *este* ficheiro (e só este) a través do
/// protocolo `asset:`. O ámbito do protocolo empeza baleiro: cada ficheiro
/// que o usuario abre engádese aquí, nunca un cartafol ou unha unidade enteira.
#[tauri::command]
pub fn allow_view(app: tauri::AppHandle, path: String) -> Result<(), String> {
    use tauri::Manager;
    app.asset_protocol_scope()
        .allow_file(&path)
        .map_err(|e| e.to_string())
}

/// Ficheiros pasados na liña de ordes (p. ex. "Abrir con" dende o explorador).
#[tauri::command]
pub fn startup_files() -> Vec<String> {
    // Un traballo do menú de clic dereito (--convert / --compress) non abre os ficheiros na lista.
    if matches!(std::env::args().nth(1).as_deref(), Some("--convert") | Some("--compress")) {
        return Vec::new();
    }
    std::env::args()
        .skip(1)
        .filter(|a| !a.starts_with('-') && PathBuf::from(a).is_file())
        .collect()
}

#[tauri::command]
pub fn image_dimensions(path: String) -> Result<(u32, u32), String> {
    trasno_engine::image_convert::image_dimensions(&PathBuf::from(path)).map_err(to_err)
}

#[tauri::command]
pub async fn convert_file(
    input: String,
    output: String,
    overwrite: bool,
    quality: Option<u8>,
    resize: Option<(u32, u32)>,
    bitrate_kbps: Option<u32>,
    lossless: Option<bool>,
    background: Option<[u8; 3]>,
    fps: Option<u32>,
    max_width: Option<u32>,
    metadata: Option<trasno_engine::image_meta::Metadata>,
) -> Result<ConvertResult, String> {
    let options = ConvertOptions {
        overwrite,
        quality,
        resize,
        bitrate_kbps,
        lossless: lossless.unwrap_or(false),
        background,
        fps,
        max_width,
        metadata: metadata.unwrap_or_default(),
    };
    blocking(move || {
        trasno_engine::convert_file(&PathBuf::from(input), &PathBuf::from(output), &options)
            .map(|r| ConvertResult {
                output_path: r.output_path.to_string_lossy().to_string(),
                bytes_written: r.bytes_written,
                category: r.category,
            })
            .map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn trim_media(
    input: String,
    output: String,
    overwrite: bool,
    start_seconds: f64,
    end_seconds: Option<f64>,
) -> Result<String, String> {
    blocking(move || {
        trasno_engine::ffmpeg::trim_media(
            &PathBuf::from(input),
            &PathBuf::from(output),
            overwrite,
            start_seconds,
            end_seconds,
        )
        .map(|p| p.to_string_lossy().to_string())
        .map_err(to_err)
    })
    .await
}

/// Capítulos dun audiolibro (baleiro se o ficheiro non ten).
#[tauri::command]
pub async fn audio_chapters(path: String) -> Result<Vec<trasno_engine::audiobook::AudioChapter>, String> {
    blocking(move || trasno_engine::audiobook::chapters(&PathBuf::from(path)).map_err(to_err)).await
}

/// Saca os capítulos elixidos (posicións) en ficheiros aparte dentro de `dir`.
#[tauri::command]
pub async fn audio_split_chapters(input: String, dir: String, picks: Vec<usize>, format: String) -> Result<Vec<String>, String> {
    blocking(move || {
        trasno_engine::ffmpeg::begin_job();
        trasno_engine::audiobook::split_chapters(&PathBuf::from(input), &PathBuf::from(dir), &picks, &format)
            .map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
            .map_err(to_err)
    })
    .await
}

/// Xunta os ficheiros nun M4B cun capítulo por ficheiro.
#[tauri::command]
pub async fn join_audiobook(inputs: Vec<String>, output: String, overwrite: bool, title: String, author: String, kbps: u32) -> Result<String, String> {
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
    blocking(move || {
        trasno_engine::ffmpeg::begin_job();
        trasno_engine::audiobook::join_audiobook(&inputs, &PathBuf::from(output), overwrite, &title, &author, kbps).map(|p| p.to_string_lossy().to_string()).map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn concat_media(inputs: Vec<String>, output: String, overwrite: bool) -> Result<String, String> {
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
    blocking(move || {
        trasno_engine::ffmpeg::concat_media(&inputs, &PathBuf::from(output), overwrite)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

/// Xunta vídeos recodificándoos (vale con formatos ou tamaños distintos).
#[tauri::command]
pub async fn concat_media_reencode(inputs: Vec<String>, output: String, overwrite: bool) -> Result<String, String> {
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
    blocking(move || {
        trasno_engine::ffmpeg::concat_reencode(&inputs, &PathBuf::from(output), overwrite)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn pdf_merge(inputs: Vec<String>, output: String, overwrite: bool) -> Result<String, String> {
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
    blocking(move || {
        trasno_engine::pdf::merge_pdfs(&inputs, &PathBuf::from(output), overwrite)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

#[tauri::command]
pub fn pdf_extract_pages(
    input: String,
    pages: Vec<u32>,
    output: String,
    overwrite: bool,
) -> Result<String, String> {
    trasno_engine::pdf::extract_pages(&PathBuf::from(input), &pages, &PathBuf::from(output), overwrite)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(to_err)
}

#[tauri::command]
pub fn pdf_rotate(
    input: String,
    page: Option<u32>,
    degrees: i64,
    output: String,
    overwrite: bool,
) -> Result<String, String> {
    trasno_engine::pdf::rotate_pages(&PathBuf::from(input), page, degrees, &PathBuf::from(output), overwrite)
        .map(|p| p.to_string_lossy().to_string())
        .map_err(to_err)
}

#[tauri::command]
pub fn pdf_page_count(input: String) -> Result<u32, String> {
    trasno_engine::pdf::page_count(&PathBuf::from(input)).map_err(to_err)
}

#[derive(serde::Deserialize, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct ImageEditsDto {
    pub rotate: u16,
    pub flip_h: bool,
    pub flip_v: bool,
    pub grayscale: bool,
    pub invert: bool,
    pub brightness: i32,
    pub contrast: f32,
    pub blur: f32,
    pub crop: Option<(u32, u32, u32, u32)>,
    pub quality: Option<u8>,
    pub resize: Option<(u32, u32)>,
    pub background: Option<[u8; 3]>,
}

#[tauri::command]
pub async fn edit_image(
    input: String,
    output: String,
    overwrite: bool,
    edits: ImageEditsDto,
) -> Result<String, String> {
    blocking(move || {
        let e = trasno_engine::image_convert::ImageEdits {
            rotate: edits.rotate,
            flip_h: edits.flip_h,
            flip_v: edits.flip_v,
            grayscale: edits.grayscale,
            invert: edits.invert,
            brightness: edits.brightness,
            contrast: edits.contrast,
            blur: edits.blur,
            crop: edits.crop,
            quality: edits.quality,
            resize: edits.resize,
            background: edits.background,
        };
        trasno_engine::image_convert::edit_image(&PathBuf::from(input), &PathBuf::from(output), overwrite, &e)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

/// Ten a imaxe algún píxel transparente? (Para ofrecer a elección de fondo ao pasar a JPG e similares.)
#[tauri::command]
pub async fn image_has_transparency(path: String) -> Result<bool, String> {
    blocking_bg(move || trasno_engine::image_convert::has_transparency(&PathBuf::from(path)).map_err(to_err)).await
}

#[tauri::command]
pub async fn images_to_pdf(inputs: Vec<String>, output: String, overwrite: bool) -> Result<String, String> {
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
    blocking(move || {
        trasno_engine::pdf::images_to_pdf(&inputs, &PathBuf::from(output), overwrite)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

/// `op`: "frame", "speed", "mute", "volume" ou "scale".
#[tauri::command]
pub async fn media_edit(
    input: String,
    output: String,
    overwrite: bool,
    op: String,
    value: f64,
    has_video: bool,
) -> Result<String, String> {
    use trasno_engine::ffmpeg::MediaOp;
    let op = match op.as_str() {
        "frame" => MediaOp::Frame(value),
        "speed" => MediaOp::Speed(value),
        "mute" => MediaOp::Mute,
        "volume" => MediaOp::Volume(value),
        "scale" => MediaOp::ScaleHeight(value.max(0.0) as u32),
        "normalize" => MediaOp::Normalize,
        "reverse" => MediaOp::Reverse,
        "fadein" => MediaOp::FadeIn(value),
        "fadeout" => MediaOp::FadeOut(value),
        "echo" => MediaOp::Echo(value),
        "bass" => MediaOp::Bass(value),
        "treble" => MediaOp::Treble(value),
        "denoise" => MediaOp::Denoise,
        other => return Err(msg("Non coñezo a operación «{op}».", serde_json::json!({ "op": other }))),
    };
    blocking(move || {
        trasno_engine::ffmpeg::media_edit(&PathBuf::from(input), &PathBuf::from(output), overwrite, op, has_video)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

/// Aplica de vez todos os axustes (corte, velocidade, volume, efectos de son…) e garda un ficheiro novo.
#[tauri::command]
pub async fn edit_apply(input: String, output: String, overwrite: bool, plan: trasno_engine::edit_plan::EditPlan) -> Result<trasno_engine::edit_plan::EditReport, String> {
    blocking(move || trasno_engine::edit_plan::apply_plan(&PathBuf::from(input), &PathBuf::from(output), overwrite, &plan).map_err(to_err)).await
}

/// O son do tramo con ruído quitado e/ou ao revés, no seu sitio da liña de tempo, para que o visor o escoite en directo.
/// Devolve a ruta do ficheiro temporal (só se garda o último).
#[tauri::command]
pub async fn edit_audio_preview(input: String, start: f64, end: Option<f64>, denoise: bool, reverse: bool) -> Result<String, String> {
    blocking_bg(move || {
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("edicion-son-") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let out = dir.join(format!("edicion-son-{stamp}.m4a"));
        trasno_engine::edit_plan::preview_audio(&PathBuf::from(input), &out, start, end, denoise, reverse).map_err(to_err)?;
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

#[derive(serde::Serialize)]
pub struct NormalizeResult {
    output_path: String,
    /// Volume do orixinal (LUFS), pico (dBTP) e rango (LU).
    before_lufs: f64,
    before_peak: f64,
    before_range: f64,
    /// `false` se houbo que comprimir a dinámica para chegar ao obxectivo.
    linear: bool,
}

/// Iguala o volume percibido en dúas pasadas (EBU R128) cara ao obxectivo indicado.
#[tauri::command]
pub async fn normalize_audio(input: String, output: String, overwrite: bool, lufs: f64, peak: f64, range: f64, has_video: bool) -> Result<NormalizeResult, String> {
    use trasno_engine::ffmpeg::{normalize_loudness, Loudness};
    blocking(move || {
        normalize_loudness(&PathBuf::from(input), &PathBuf::from(output), overwrite, Loudness { lufs, peak, range }, has_video)
            .map(|r| NormalizeResult {
                output_path: r.output.to_string_lossy().to_string(),
                before_lufs: r.before.lufs,
                before_peak: r.before.peak,
                before_range: r.before.range,
                linear: r.linear,
            })
            .map_err(to_err)
    })
    .await
}

/// Datos duns subtítulos: formato, falas, primeiro e último tempo e codificación.
#[tauri::command]
pub async fn subtitle_info(path: String) -> Result<trasno_engine::subtitles::SubtitleInfo, String> {
    blocking_bg(move || trasno_engine::subtitles::subtitle_info(&PathBuf::from(path)).map_err(to_err)).await
}

/// Os textos das falas de uns subtítulos, un por fala (para traducilos).
#[tauri::command]
pub async fn subtitle_texts(path: String) -> Result<Vec<String>, String> {
    blocking(move || trasno_engine::subtitles::cue_texts(&PathBuf::from(path)).map_err(to_err)).await
}

/// Garda uns subtítulos cos mesmos tempos e outros textos (a tradución), un por fala.
#[tauri::command]
pub async fn subtitle_replace_texts(input: String, output: String, overwrite: bool, texts: Vec<String>) -> Result<String, String> {
    blocking(move || trasno_engine::subtitles::replace_texts(&PathBuf::from(input), &PathBuf::from(output), overwrite, &texts).map(|p| p.to_string_lossy().into_owned()).map_err(to_err)).await
}

/// Pistas de subtítulos dun vídeo.
#[tauri::command]
pub async fn subtitle_tracks(path: String) -> Result<Vec<trasno_engine::subtitle_video::SubtitleTrack>, String> {
    blocking_bg(move || trasno_engine::subtitle_video::list_tracks(&PathBuf::from(path)).map_err(to_err)).await
}

/// Mete uns subtítulos no vídeo como pista.
#[tauri::command]
pub async fn subtitle_embed(video: String, subs: String, output: String, overwrite: bool, language: String) -> Result<trasno_engine::subtitle_video::SubtitleVideoReport, String> {
    blocking(move || trasno_engine::subtitle_video::embed(&PathBuf::from(video), &PathBuf::from(subs), &PathBuf::from(output), overwrite, &language).map_err(to_err)).await
}

/// Queima uns subtítulos na imaxe do vídeo.
#[tauri::command]
pub async fn subtitle_burn(video: String, subs: String, output: String, overwrite: bool) -> Result<trasno_engine::subtitle_video::SubtitleVideoReport, String> {
    blocking(move || trasno_engine::subtitle_video::burn(&PathBuf::from(video), &PathBuf::from(subs), &PathBuf::from(output), overwrite).map_err(to_err)).await
}

/// Saca unha pista de subtítulos dun vídeo a ficheiro.
#[tauri::command]
pub async fn subtitle_extract(video: String, position: usize, output: String, overwrite: bool) -> Result<trasno_engine::subtitle_video::SubtitleVideoReport, String> {
    blocking(move || trasno_engine::subtitle_video::extract_track(&PathBuf::from(video), position, &PathBuf::from(output), overwrite).map_err(to_err)).await
}

/// Restaura o vídeo (estabilizar, ruído, nitidez, cor…) nun ficheiro novo.
#[tauri::command]
pub async fn restore_apply(input: String, output: String, overwrite: bool, plan: trasno_engine::restore::RestorePlan) -> Result<trasno_engine::restore::RestoreReport, String> {
    blocking(move || trasno_engine::restore::restore_video(&PathBuf::from(input), &PathBuf::from(output), overwrite, &plan).map_err(to_err)).await
}

/// O fotograma de `time` co que quedaría o vídeo (sen estabilizar), para compararlo no visor. Devolve a ruta do JPG temporal.
#[tauri::command]
pub async fn restore_frame(input: String, time: f64, plan: trasno_engine::restore::RestorePlan) -> Result<String, String> {
    blocking_bg(move || {
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with("restaurar-") {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        let out = dir.join(format!("restaurar-{stamp}.jpg"));
        trasno_engine::restore::preview_frame(&PathBuf::from(input), &out, time, &plan).map_err(to_err)?;
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Le as etiquetas dun ficheiro de música (título, artista, portada…).
#[tauri::command]
pub async fn tags_read(path: String) -> Result<trasno_engine::music_tags::TagInfo, String> {
    blocking(move || trasno_engine::music_tags::read_tags(&PathBuf::from(path)).map_err(to_err)).await
}

/// Garda a portada dun ficheiro de música nun ficheiro temporal para amosala; devolve a ruta.
#[tauri::command]
pub async fn tags_cover(path: String) -> Result<String, String> {
    blocking(move || {
        use std::hash::{Hash, Hasher};
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        let stamp = std::fs::metadata(&path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
        let out = dir.join(format!("{:x}.portada-{stamp}.jpg", h.finish()));
        if !out.exists() {
            trasno_engine::music_tags::extract_cover(&PathBuf::from(&path), &out).map_err(to_err)?;
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Garda unha copia do ficheiro de música coas etiquetas (e a portada) novas.
#[tauri::command]
pub async fn tags_write(input: String, output: String, overwrite: bool, tags: trasno_engine::music_tags::Tags, cover: trasno_engine::music_tags::CoverAction) -> Result<trasno_engine::music_tags::TagReport, String> {
    blocking(move || trasno_engine::music_tags::write_tags(&PathBuf::from(input), &PathBuf::from(output), overwrite, &tags, &cover).map_err(to_err)).await
}

/// Metadatos dun PDF: diccionario Info, XMP e idioma do catálogo.
#[tauri::command]
pub async fn pdf_meta_read(path: String) -> Result<trasno_engine::pdf_meta::PdfMeta, String> {
    blocking(move || trasno_engine::pdf_meta::read_meta(&PathBuf::from(path)).map_err(to_err)).await
}

/// Garda unha copia do PDF cos metadatos novos.
#[tauri::command]
pub async fn pdf_meta_write(input: String, output: String, overwrite: bool, meta: trasno_engine::pdf_meta::PdfMeta) -> Result<String, String> {
    blocking(move || trasno_engine::pdf_meta::write_meta(&PathBuf::from(input), &PathBuf::from(output), overwrite, &meta).map(|p| p.to_string_lossy().to_string()).map_err(to_err)).await
}

/// Ficheiro temporal estable para amosar unha imaxe sacada dun libro ou dun cómic (portada, páxina).
fn book_preview_path(path: &str, tag: &str, ext: &str) -> Result<PathBuf, String> {
    use std::hash::{Hash, Hasher};
    let dir = preview_dir();
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    path.hash(&mut h);
    let stamp = std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_millis()).unwrap_or(0);
    Ok(dir.join(format!("{:x}.{tag}-{stamp}.{ext}", h.finish())))
}

/// Datos dun EPUB para editalos.
#[tauri::command]
pub async fn book_meta_read(path: String) -> Result<trasno_engine::ebook::BookMeta, String> {
    blocking(move || trasno_engine::ebook::read_meta(&PathBuf::from(path)).map_err(to_err)).await
}

/// Garda unha copia do EPUB cos datos novos (e a portada nova, se se pide).
#[tauri::command]
pub async fn book_meta_write(input: String, output: String, overwrite: bool, meta: trasno_engine::ebook::BookMeta, cover: trasno_engine::ebook::CoverChange) -> Result<String, String> {
    blocking(move || trasno_engine::ebook::write_meta(&PathBuf::from(input), &PathBuf::from(output), overwrite, &meta, &cover).map(|p| p.to_string_lossy().to_string()).map_err(to_err)).await
}

/// A portada dun libro nun ficheiro temporal (ou nada, se non ten).
#[tauri::command]
pub async fn book_cover(path: String) -> Result<Option<String>, String> {
    blocking(move || {
        let Some((mime, bytes)) = trasno_engine::ebook::cover(&PathBuf::from(&path)).map_err(to_err)? else { return Ok(None) };
        let ext = match mime.as_str() {
            "image/png" => "png",
            "image/gif" => "gif",
            "image/webp" => "webp",
            _ => "jpg",
        };
        let out = book_preview_path(&path, "portada", ext)?;
        if !out.exists() {
            std::fs::write(&out, bytes).map_err(|e| e.to_string())?;
        }
        Ok(Some(out.to_string_lossy().to_string()))
    })
    .await
}

/// Índice de capítulos dun libro para o visor.
#[tauri::command]
pub async fn book_outline(path: String) -> Result<trasno_engine::ebook::Outline, String> {
    blocking(move || trasno_engine::ebook::outline(&PathBuf::from(path)).map_err(to_err)).await
}

/// Un capítulo dun libro (parágrafos, títulos, listas e citas) para o visor.
#[tauri::command]
pub async fn book_chapter(path: String, index: usize) -> Result<trasno_engine::ebook::Chapter, String> {
    blocking(move || trasno_engine::ebook::chapter(&PathBuf::from(path), index).map_err(to_err)).await
}

/// Garda as imaxes dun libro (ou só a portada) nun cartafol; devolve as rutas.
#[tauri::command]
pub async fn book_extract_images(input: String, dir: String, only_cover: bool) -> Result<Vec<String>, String> {
    blocking(move || {
        trasno_engine::ebook::extract_images(&PathBuf::from(input), &PathBuf::from(dir), only_cover)
            .map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
            .map_err(to_err)
    })
    .await
}

/// Lista as imaxes dun EPUB (a portada primeiro), co seu tamaño.
#[tauri::command]
pub async fn book_images(path: String) -> Result<Vec<trasno_engine::ebook::BookImage>, String> {
    blocking(move || trasno_engine::ebook::images(&PathBuf::from(path)).map_err(to_err)).await
}

/// Miniatura dunha imaxe dun libro ou dunha páxina de cómic nun ficheiro temporal (a imaxe tal cal se non se pode reducir).
fn thumb_file(path: &str, tag: &str, bytes: Vec<u8>, fallback_ext: &str) -> Result<String, String> {
    let (ext, data) = match trasno_engine::comic::thumbnail(&bytes, 240) {
        Some((e, d)) => (e.to_string(), d),
        None => (fallback_ext.to_string(), bytes),
    };
    let out = book_preview_path(path, &format!("{tag}-mini"), &ext)?;
    if !out.exists() {
        std::fs::write(&out, data).map_err(|e| e.to_string())?;
    }
    Ok(out.to_string_lossy().to_string())
}

/// Miniatura dunha imaxe dun EPUB.
#[tauri::command]
pub async fn book_image_thumb(path: String, name: String) -> Result<String, String> {
    blocking(move || {
        use std::hash::{Hash, Hasher};
        let (media, bytes) = trasno_engine::ebook::image_bytes(&PathBuf::from(&path), &name).map_err(to_err)?;
        let mut h = std::collections::hash_map::DefaultHasher::new();
        name.hash(&mut h);
        let ext = match media.as_str() {
            "image/png" => "png",
            "image/gif" => "gif",
            "image/webp" => "webp",
            "image/svg+xml" => "svg",
            _ => "jpg",
        };
        thumb_file(&path, &format!("im{:x}", h.finish()), bytes, ext)
    })
    .await
}

/// Garda só as imaxes elixidas dun EPUB nun cartafol.
#[tauri::command]
pub async fn book_extract_selected(input: String, dir: String, names: Vec<String>) -> Result<Vec<String>, String> {
    blocking(move || {
        trasno_engine::ebook::extract_selected(&PathBuf::from(input), &PathBuf::from(dir), &names)
            .map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect())
            .map_err(to_err)
    })
    .await
}

/// Miniatura dunha páxina dun cómic.
#[tauri::command]
pub async fn comic_thumb(path: String, index: usize) -> Result<String, String> {
    blocking(move || {
        let (name, bytes) = trasno_engine::comic::page_bytes(&PathBuf::from(&path), index).map_err(to_err)?;
        let ext = name.rsplit('.').next().map(|e| e.to_lowercase()).unwrap_or_else(|| "jpg".into());
        thumb_file(&path, &format!("pax{index}"), bytes, &ext)
    })
    .await
}

/// Garda só as páxinas elixidas dun cómic (a partir do 0) nun cartafol.
#[tauri::command]
pub async fn comic_extract_selected(input: String, dir: String, pages: Vec<usize>) -> Result<Vec<String>, String> {
    blocking(move || trasno_engine::comic::extract_some(&PathBuf::from(input), &PathBuf::from(dir), &pages).map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect()).map_err(to_err)).await
}

/// Nomes das páxinas dun cómic CBZ, en orde de lectura.
#[tauri::command]
pub async fn comic_pages(path: String) -> Result<Vec<String>, String> {
    blocking(move || trasno_engine::comic::pages(&PathBuf::from(path)).map_err(to_err)).await
}

/// Unha páxina dun cómic nun ficheiro temporal para amosala.
#[tauri::command]
pub async fn comic_page(path: String, index: usize) -> Result<String, String> {
    blocking(move || {
        let ext = trasno_engine::comic::pages(&PathBuf::from(&path)).map_err(to_err)?.get(index).and_then(|n| n.rsplit('.').next().map(|e| e.to_lowercase())).unwrap_or_else(|| "jpg".into());
        let out = book_preview_path(&path, &format!("pax{index}"), &ext)?;
        if !out.exists() {
            trasno_engine::comic::write_page(&PathBuf::from(&path), index, &out).map_err(to_err)?;
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Garda todas as páxinas dun cómic como imaxes nun cartafol.
#[tauri::command]
pub async fn comic_extract(input: String, dir: String) -> Result<Vec<String>, String> {
    blocking(move || trasno_engine::comic::extract(&PathBuf::from(input), &PathBuf::from(dir)).map(|v| v.into_iter().map(|p| p.to_string_lossy().to_string()).collect()).map_err(to_err)).await
}

/// Comprime as imaxes dun CBZ ou dun EPUB nunha copia.
#[tauri::command]
pub async fn images_recompress(input: String, output: String, overwrite: bool, quality: u8, max_side: Option<u32>) -> Result<trasno_engine::comic::RecompressReport, String> {
    blocking(move || trasno_engine::comic::recompress(&PathBuf::from(input), &PathBuf::from(output), overwrite, quality, max_side).map_err(to_err)).await
}

/// Resincroniza uns subtítulos (desprazamento, cadencia ou dous puntos) nun ficheiro novo.
#[tauri::command]
pub async fn retime_subtitle(input: String, output: String, overwrite: bool, shift_ms: i64, factor: f64) -> Result<trasno_engine::subtitles::RetimeReport, String> {
    blocking(move || trasno_engine::subtitles::retime_subtitle(&PathBuf::from(input), &PathBuf::from(output), overwrite, &trasno_engine::subtitles::Retime { shift_ms, factor }).map_err(to_err)).await
}

/// Calcula o cambio de tempo que fai que a primeira fala quede en `want_first` e a última en `want_last` (milisegundos).
#[tauri::command]
pub fn subtitle_two_points(first: i64, last: i64, want_first: i64, want_last: i64) -> Result<trasno_engine::subtitles::Retime, String> {
    trasno_engine::subtitles::Retime::from_two_points(first, last, want_first, want_last).map_err(to_err)
}

/// Cambio de tempo para pasar uns subtítulos feitos para `from_fps` a un vídeo de `to_fps`.
#[tauri::command]
pub fn subtitle_fps_change(from_fps: f64, to_fps: f64) -> Result<trasno_engine::subtitles::Retime, String> {
    trasno_engine::subtitles::Retime::from_fps(from_fps, to_fps).map_err(to_err)
}

/// Busca os silencios dun audio ou vídeo e di cantos se cortarían e canto duraría o resultado (non escribe nada).
#[tauri::command]
pub async fn analyze_silence(input: String, threshold_db: f64, min_silence: f64, padding: f64) -> Result<trasno_engine::silence::SilenceAnalysis, String> {
    use trasno_engine::silence::{analyze_silence, SilenceOptions};
    blocking_bg(move || analyze_silence(&PathBuf::from(input), &SilenceOptions { threshold_db, min_silence, padding }).map_err(to_err)).await
}

/// Corta os silencios dun audio ou vídeo nun ficheiro novo.
#[tauri::command]
pub async fn cut_silence(input: String, output: String, overwrite: bool, threshold_db: f64, min_silence: f64, padding: f64) -> Result<trasno_engine::silence::SilenceReport, String> {
    use trasno_engine::silence::{cut_silence, SilenceOptions};
    blocking(move || cut_silence(&PathBuf::from(input), &PathBuf::from(output), overwrite, &SilenceOptions { threshold_db, min_silence, padding }).map_err(to_err)).await
}

/// Ficheiros directos dun cartafol (sen entrar nos subcartafoles nin nos agochados), co seu peso: o que usa «Cartafol vixiado».
#[derive(serde::Serialize)]
pub struct FolderFile {
    path: String,
    name: String,
    size: u64,
}
/// Crea o cartafol (e os que falten) se non existe.
#[tauri::command]
pub fn ensure_dir(dir: String) -> Result<(), String> {
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())
}
#[tauri::command]
pub async fn list_folder(dir: String) -> Result<Vec<FolderFile>, String> {
    blocking(move || {
        let rd = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
        let mut out: Vec<FolderFile> = rd
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let m = e.metadata().ok()?;
                (m.is_file() && !name.starts_with('.')).then(|| FolderFile { path: e.path().to_string_lossy().to_string(), name, size: m.len() })
            })
            .collect();
        out.sort_by(|a, b| a.name.cmp(&b.name));
        Ok::<_, String>(out)
    })
    .await
}

/// Troca os cartafoles por os ficheiros que levan dentro (ata 6 niveis e 3000 ficheiros); os ficheiros pasan tal cal.
#[tauri::command]
pub async fn expand_paths(paths: Vec<String>) -> Vec<String> {
    blocking(move || {
        fn walk(dir: &std::path::Path, depth: u32, out: &mut Vec<String>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            let mut entries: Vec<_> = rd.flatten().map(|e| e.path()).collect();
            // Cartafoles primeiro e orde natural («IMG_2» antes ca «IMG_10»), como o Explorador: as fotos entran na orde do disco.
            entries.sort_by(|a, b| {
                let name = |p: &std::path::Path| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                b.is_dir().cmp(&a.is_dir()).then_with(|| trasno_engine::comic::natural(&name(a), &name(b)))
            });
            for p in entries {
                if out.len() >= 3000 {
                    return;
                }
                let hidden = p.file_name().and_then(|n| n.to_str()).is_some_and(|n| n.starts_with('.'));
                if hidden {
                    continue;
                }
                if p.is_dir() {
                    if depth < 6 {
                        walk(&p, depth + 1, out);
                    }
                } else if p.is_file() {
                    out.push(p.to_string_lossy().to_string());
                }
            }
        }
        let mut out = Vec::new();
        for p in paths {
            let path = PathBuf::from(&p);
            if path.is_dir() {
                walk(&path, 0, &mut out);
            } else {
                out.push(p);
            }
        }
        Ok::<_, String>(out)
    })
    .await
    .unwrap_or_default()
}

#[tauri::command]
pub async fn probe_media(path: String) -> Result<serde_json::Value, String> {
    blocking(move || trasno_engine::ffmpeg::probe(&PathBuf::from(path)).map_err(to_err)).await
}

/// Información lexible do ficheiro (imaxe, PDF, 3D...): resumo e vista avanzada.
#[tauri::command]
pub async fn file_info(path: String) -> Result<serde_json::Value, String> {
    blocking(move || {
        let info = trasno_engine::fileinfo::describe(&PathBuf::from(path)).map_err(to_err)?;
        serde_json::to_value(info).map_err(|e| e.to_string())
    })
    .await
}

#[tauri::command]
pub async fn sha256(path: String) -> Result<String, String> {
    blocking(move || trasno_engine::integrity::sha256_file(&PathBuf::from(path)).map_err(to_err)).await
}

/// Mostra o ficheiro no explorador do sistema.
#[tauri::command]
pub fn reveal_in_folder(path: String) -> Result<(), String> {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return Err(msg("O ficheiro xa non existe.", serde_json::json!({})));
    }
    #[cfg(windows)]
    {
        // Explorador non entende o argumento ao que Rust pon comiñas por fóra (rutas con espazos abrían «Documentos»):
        // pásase en bruto, co formato exacto «/select,"ruta"» e con barras de Windows.
        use std::os::windows::process::CommandExt;
        let win = p.display().to_string().replace('/', "\\");
        std::process::Command::new("explorer")
            .raw_arg(format!("/select,\"{win}\""))
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open").arg("-R").arg(&p).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let dir = p.parent().unwrap_or(&p);
        std::process::Command::new("xdg-open").arg(dir).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Como `allow_view`, pero para o cartafol dun modelo 3D: as texturas e os
/// materiais viven ao seu carón. Só lectura; non se amplía a ningún outro sitio.
#[tauri::command]
pub fn allow_view_dir(app: tauri::AppHandle, path: String) -> Result<(), String> {
    use tauri::Manager;
    let p = PathBuf::from(&path);
    let dir = p.parent().ok_or_else(|| msg("A ruta non ten cartafol.", serde_json::json!({})))?;
    app.asset_protocol_scope()
        .allow_directory(dir, true)
        .map_err(|e| e.to_string())?;
    app.asset_protocol_scope()
        .allow_file(&p)
        .map_err(|e| e.to_string())
}

fn preview_dir() -> PathBuf {
    std::env::temp_dir().join("arquivos-do-trasno-previsualizacions")
}

/// Borra as vistas previas (imaxe, remux e tramos) que se fixeron dun ficheiro, para volver a xeralas desde cero.
#[tauri::command]
pub async fn forget_previews(path: String) -> Result<(), String> {
    blocking(move || {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        let stem = format!("{:x}", h.finish());
        if let Ok(rd) = std::fs::read_dir(preview_dir()) {
            for e in rd.flatten() {
                if e.file_name().to_string_lossy().starts_with(&stem) {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(())
    })
    .await
}

/// Solta un ficheiro que se quitou da lista: para o que estea lendo en segundo plano (a vista previa) e borra as súas vistas previas, para
/// que o disco ou o USB onde estaba se poida expulsar. Devolve cantos procesos parou.
#[tauri::command]
pub async fn release_file(path: String) -> Result<usize, String> {
    blocking(move || Ok(trasno_engine::ffmpeg::release_path(std::path::Path::new(&path)))).await
}

/// Borra as vistas previas de execucións anteriores.
pub fn clean_previews() {
    let _ = std::fs::remove_dir_all(preview_dir());
    let _ = std::fs::remove_dir_all(trasno_engine::image_ffmpeg::cache_dir());
    // Restos de colas do menú do clic dereito (se unha apertura morreu a medias).
    for name in ["trasno-jobs", "trasno-open"] {
        let dir = std::env::temp_dir().join(name);
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let old = e.metadata().and_then(|m| m.modified()).ok().and_then(|m| m.elapsed().ok()).is_some_and(|a| a.as_secs() > 3600);
                let p = e.path();
                if old && p.extension().and_then(|x| x.to_str()) != Some("lock") {
                    let _ = std::fs::remove_file(p);
                }
            }
        }
    }
}

/// Xera unha copia lixeira que o visor si sabe amosar (PNG para imaxes que o
/// navegador non le; MP4 pequeno ou MP3 para audio e vídeo). O orixinal non
/// se toca.
#[tauri::command]
pub async fn make_preview(path: String, video: Option<u32>, audio: Option<u32>) -> Result<String, String> {
    blocking_bg(move || {
        let input = PathBuf::from(&path);
        let category = trasno_engine::formats::category_of_path(&input);
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = format!("{:x}", {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            path.hash(&mut h);
            h.finish()
        });
        let tag = track_tag(video, audio);
        let maps = track_maps(video, audio);
        let out = match category {
            Category::Imaxe => {
                let out = dir.join(format!("{stem}.png"));
                if !out.exists() {
                    trasno_engine::convert_file(&input, &out, &ConvertOptions { overwrite: true, ..Default::default() })
                        .map_err(to_err)?;
                }
                out
            }
            Category::Video => {
                // Os contedores que o visor non entende (AVI, MKV...) a miúdo levan códecs que si entende: nese caso
                // só se cambia a caixa (en segundos e sen perder calidade). Se non, transcódase a 720p como moito.
                let codecs = trasno_engine::ffmpeg::probe(&input).ok().map(|info| {
                    let name = |kind: &str, n: u32| {
                        info["streams"].as_array().and_then(|l| l.iter().filter(|s| s["codec_type"] == kind).nth(n as usize)).and_then(|s| s["codec_name"].as_str()).map(|s| s.to_string())
                    };
                    (name("video", video.unwrap_or(0)), name("audio", audio.unwrap_or(0)))
                });
                let copyable = matches!(&codecs, Some((Some(v), a)) if v == "h264" && a.as_deref().map_or(true, |a| matches!(a, "aac" | "mp3")));
                let webm_copyable = matches!(&codecs, Some((Some(v), a)) if matches!(v.as_str(), "vp8" | "vp9" | "av1") && a.as_deref().map_or(true, |a| matches!(a, "opus" | "vorbis")));
                if webm_copyable {
                    let out = dir.join(format!("{stem}{tag}.remux.webm"));
                    if !out.exists() {
                        let mut args: Vec<String> = maps.clone();
                        args.extend(["-c", "copy"].iter().map(|s| s.to_string()));
                        trasno_engine::ffmpeg::convert_media(&input, &out, true, &args).map_err(to_err)?;
                    }
                    out
                } else if copyable {
                    let out = dir.join(format!("{stem}{tag}.remux.mp4"));
                    if !out.exists() {
                        let mut args: Vec<String> = maps.clone();
                        args.extend(["-c", "copy", "-movflags", "+faststart"].iter().map(|s| s.to_string()));
                        trasno_engine::ffmpeg::convert_media(&input, &out, true, &args).map_err(to_err)?;
                    }
                    out
                } else {
                    // O navegador non le este vídeo: o visor pídeo despois por tramos (`make_preview_chunk`).
                    return Ok("chunks".to_string());
                }
            }
            Category::Audio => {
                let out = dir.join(format!("{stem}{tag}.flac"));
                if !out.exists() {
                    let mut args: Vec<String> = vec!["-vn".to_string()];
                    if let Some(a) = audio {
                        args.extend(["-map".to_string(), format!("0:a:{a}?")]);
                    }
                    args.extend(["-c:a", "flac"].iter().map(|s| s.to_string()));
                    trasno_engine::ffmpeg::convert_media(&input, &out, true, &args).map_err(to_err)?;
                }
                out
            }
            Category::Documento if trasno_engine::office::is_office_ext(&trasno_engine::formats::extension_of(&input).unwrap_or_default()) => {
                // Un documento de Office vese como PDF: cada cambio no ficheiro (tamaño ou data) dá unha copia nova.
                let meta = std::fs::metadata(&input).map_err(|e| e.to_string())?;
                let stamp = meta.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()).unwrap_or(0);
                let out = dir.join(format!("{stem}-{}-{stamp}.pdf", meta.len()));
                if !out.exists() {
                    trasno_engine::office::convert(&input, &out, true).map_err(to_err)?;
                }
                out
            }
            _ => return Err(msg("Para este tipo de ficheiro non hai vista previa alternativa.", serde_json::json!({}))),
        };
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Marca no nome do ficheiro temporal segundo as pistas elixidas (nada se se usan as de por defecto).
fn track_tag(video: Option<u32>, audio: Option<u32>) -> String {
    if video.is_none() && audio.is_none() {
        String::new()
    } else {
        format!(".t{}_{}", video.unwrap_or(0), audio.unwrap_or(0))
    }
}

/// `-map` das pistas elixidas (índices dentro do seu tipo); sen elección, ffmpeg escolle as de por defecto.
fn track_maps(video: Option<u32>, audio: Option<u32>) -> Vec<String> {
    if video.is_none() && audio.is_none() {
        Vec::new()
    } else {
        vec!["-map".to_string(), format!("0:v:{}?", video.unwrap_or(0)), "-map".to_string(), format!("0:a:{}?", audio.unwrap_or(0))]
    }
}

/// Subtítulos dun ficheiro de vídeo en WebVTT (só se son de texto), para amosalos por riba do vídeo.
#[tauri::command]
pub async fn make_subtitles(path: String, index: u32) -> Result<String, String> {
    blocking_bg(move || {
        let input = PathBuf::from(&path);
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = format!("{:x}", {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            path.hash(&mut h);
            h.finish()
        });
        let out = dir.join(format!("{stem}.sub{index}.vtt"));
        if !out.exists() {
            let args: Vec<String> = ["-map".to_string(), format!("0:s:{index}"), "-c:s".to_string(), "webvtt".to_string()].to_vec();
            trasno_engine::ffmpeg::convert_media(&input, &out, true, &args).map_err(to_err)?;
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Un tramo de vídeo (`start`..`start+len` segundos) recodificado só para velo: mesma resolución, calidade moi alta.
/// O visor pide o tramo que precisa (ao saltar) e o seguinte (ao reproducir), así que se pode ir a calquera punto sen esperar.
#[tauri::command]
pub async fn make_preview_chunk(path: String, start: f64, len: f64, video: Option<u32>, audio: Option<u32>) -> Result<String, String> {
    blocking_bg(move || {
        if !(start >= 0.0 && start.is_finite() && len > 0.0 && len <= 300.0) {
            return Err(msg("Tramo non válido.", serde_json::json!({})));
        }
        let input = PathBuf::from(&path);
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = format!("{:x}", {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            path.hash(&mut h);
            h.finish()
        });
        let out = dir.join(format!("{stem}{}.s{}.mp4", track_tag(video, audio), (start * 1000.0) as u64));
        if !out.exists() {
            let pre = vec!["-ss".to_string(), format!("{start:.3}")];
            let mut args: Vec<String> = track_maps(video, audio);
            args.extend(
                ["-t", &format!("{len:.3}"), "-vf", "yadif=0:-1:1", "-c:v", "libx264", "-preset", "ultrafast", "-crf", "17", "-c:a", "aac", "-b:a", "256k", "-pix_fmt", "yuv420p", "-movflags", "+faststart"]
                    .iter()
                    .map(|s| s.to_string()),
            );
            trasno_engine::ffmpeg::convert_media_seek(&input, &out, true, &pre, &args).map_err(to_err)?;
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Garda os bytes que chegan no corpo (a interface xa renderizou a imaxe) no ficheiro da cabeceira `x-path`.
/// Escríbese nun temporal ao carón e renómease, así nunca queda un ficheiro a medias.
#[tauri::command]
pub async fn save_bytes(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err(msg("Non chegaron datos para gardar.", serde_json::json!({})));
    };
    let data = data.clone();
    let path = request
        .headers()
        .get("x-path")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .ok_or_else(|| msg("Falta a ruta de destino.", serde_json::json!({})))?;
    blocking(move || {
        let out = PathBuf::from(&path);
        if data.is_empty() {
            return Err(msg("Non hai nada que gardar.", serde_json::json!({})));
        }
        let dir = out.parent().ok_or_else(|| msg("A ruta non ten cartafol.", serde_json::json!({})))?;
        let tmp = dir.join(format!(".{}.part", out.file_name().and_then(|n| n.to_str()).unwrap_or("saida")));
        if let Err(e) = std::fs::write(&tmp, &data) {
            let _ = std::fs::remove_file(&tmp);
            return Err(e.to_string());
        }
        std::fs::rename(&tmp, &out).map_err(|e| {
            let _ = std::fs::remove_file(&tmp);
            e.to_string()
        })?;
        Ok(path)
    })
    .await
}

/// Garda unha imaxe que chega como PNG (o debuxo do navegador) no formato da extensión de destino, calquera que sexa
/// (BMP, TIFF, GIF, AVIF, JPEG XL…): o navegador só sabe escribir PNG, JPG e WebP.
#[tauri::command]
pub async fn save_image_bytes(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err(msg("Non chegaron datos para gardar.", serde_json::json!({})));
    };
    let data = data.clone();
    let path = request
        .headers()
        .get("x-path")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .ok_or_else(|| msg("Falta a ruta de destino.", serde_json::json!({})))?;
    blocking(move || {
        if data.is_empty() {
            return Err(msg("Non hai nada que gardar.", serde_json::json!({})));
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("arquivos-do-trasno-{}-{stamp}.png", std::process::id()));
        std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
        let e = trasno_engine::image_convert::ImageEdits { quality: Some(92), ..Default::default() };
        let r = trasno_engine::image_convert::edit_image(&tmp, &PathBuf::from(&path), true, &e);
        let _ = std::fs::remove_file(&tmp);
        r.map(|p| p.to_string_lossy().to_string()).map_err(to_err)
    })
    .await
}

/// A imaxe é animada (GIF, WebP ou PNG con varios fotogramas)? As ferramentas que pasan por un só fotograma bloquéanse con aviso.
#[tauri::command]
pub async fn image_is_animated(path: String) -> Result<bool, String> {
    blocking_bg(move || Ok(trasno_engine::animated::is_animated(&PathBuf::from(path)))).await
}

/// Anota un GIF animado: o corpo é unha capa PNG transparente (só o debuxado, co tamaño do GIF) que se superpón en todos os
/// fotogramas. Cabeceiras: `x-input` (o GIF) e `x-path` (o resultado).
#[tauri::command]
pub async fn annotate_animated(request: tauri::ipc::Request<'_>) -> Result<String, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err(msg("Non chegaron datos para gardar.", serde_json::json!({})));
    };
    let data = data.clone();
    let header = |k: &str| request.headers().get(k).and_then(|v| v.to_str().ok()).map(percent_decode);
    let (Some(input), Some(path)) = (header("x-input"), header("x-path")) else {
        return Err(msg("Falta a ruta de destino.", serde_json::json!({})));
    };
    blocking(move || {
        if data.is_empty() {
            return Err(msg("Non hai nada que gardar.", serde_json::json!({})));
        }
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
        let tmp = std::env::temp_dir().join(format!("arquivos-do-trasno-capa-{}-{stamp}.png", std::process::id()));
        std::fs::write(&tmp, &data).map_err(|e| e.to_string())?;
        let r = trasno_engine::animated::annotate_gif(&PathBuf::from(&input), &tmp, &PathBuf::from(&path), true);
        let _ = std::fs::remove_file(&tmp);
        r.map(|p| p.to_string_lossy().to_string()).map_err(to_err)
    })
    .await
}

/// Un fotograma dun vídeo (en calquera formato que lea ffmpeg) como JPG pequeno, para a vista previa de «Extraer fotogramas».
#[tauri::command]
pub async fn make_frame_preview(path: String, time: f64) -> Result<String, String> {
    blocking_bg(move || {
        if !(time >= 0.0 && time.is_finite()) {
            return Err(msg("Instante non válido.", serde_json::json!({})));
        }
        let input = PathBuf::from(&path);
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let stem = format!("{:x}", {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            path.hash(&mut h);
            h.finish()
        });
        let out = dir.join(format!("{stem}.f{}.jpg", (time * 1000.0) as u64));
        if !out.exists() {
            let pre = vec!["-ss".to_string(), format!("{time:.3}")];
            let args: Vec<String> = ["-an", "-frames:v", "1", "-vf", "yadif=0:-1:0,scale=trunc(iw*sar/2)*2:ih,setsar=1,scale=640:-2", "-q:v", "3"].iter().map(|s| s.to_string()).collect();
            trasno_engine::ffmpeg::convert_media_seek(&input, &out, true, &pre, &args).map_err(to_err)?;
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(&s[i + 1..i + 3], 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

/// Garda bytes xerados na interface (p. ex. un modelo 3D exportado) de forma
/// atómica: temporal, validación e `rename`. Nunca pisa o ficheiro de orixe.
#[tauri::command]
pub fn write_bytes(request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let header = |name: &str| -> Result<String, String> {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .map(percent_decode)
            .ok_or_else(|| format!("falta a cabeceira {name}"))
    };
    let path = PathBuf::from(header("x-path")?);
    let source = PathBuf::from(header("x-source")?);
    let overwrite = header("x-overwrite").map(|v| v == "1").unwrap_or(false);
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(msg("A petición chegou sen datos.", serde_json::json!({})));
    };
    trasno_engine::integrity::ensure_distinct(&[source.as_path()], &path).map_err(to_err)?;
    let mut out = trasno_engine::integrity::AtomicOutput::new(&path, overwrite).map_err(to_err)?;
    out.write_all(bytes).map_err(to_err)?;
    out.commit().map_err(to_err)?;
    Ok(())
}

#[tauri::command]
pub async fn compress_image(
    input: String,
    output: String,
    overwrite: bool,
    quality: Option<u8>,
    target_bytes: Option<u64>,
    max_side: Option<u32>,
    background: Option<[u8; 3]>,
    metadata: Option<trasno_engine::image_meta::Metadata>,
) -> Result<trasno_engine::compress::ImageCompressReport, String> {
    blocking(move || {
        let o = trasno_engine::compress::ImageCompress { quality, target_bytes, max_side, background, metadata: metadata.unwrap_or_default() };
        trasno_engine::compress::compress_image(&PathBuf::from(input), &PathBuf::from(output), overwrite, &o)
            .map_err(to_err)
    })
    .await
}

/// Vista previa da compresión de unha imaxe: o resultado co formato do orixinal nunha copia temporal (`seq` fai o nome distinto
/// para que o visor non a garde en caché). Devolve o camiño e o peso.
#[tauri::command]
pub async fn compress_image_preview(path: String, seq: u32, quality: Option<u8>, max_side: Option<u32>) -> Result<(String, u64), String> {
    blocking_bg(move || {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        let stem = format!("{:x}", h.finish());
        let ext = std::path::Path::new(&path).extension().and_then(|e| e.to_str()).map(trasno_engine::compress::output_ext_for).unwrap_or_else(|| "jpg".into());
        let dir = preview_dir();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let out = dir.join(format!("{stem}-comprimido-{seq}.{ext}"));
        let o = trasno_engine::compress::ImageCompress { quality, max_side, ..Default::default() };
        let r = trasno_engine::compress::compress_image(&PathBuf::from(&path), &out, true, &o).map_err(to_err)?;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&format!("{stem}-comprimido-")) && e.path() != out {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok((out.to_string_lossy().to_string(), r.bytes_written))
    })
    .await
}

#[tauri::command]
pub async fn resize_image(
    input: String,
    output: String,
    overwrite: bool,
    fit: trasno_engine::resize::Fit,
    quality: Option<u8>,
    background: Option<[u8; 3]>,
    metadata: Option<trasno_engine::image_meta::Metadata>,
) -> Result<trasno_engine::resize::ResizeReport, String> {
    blocking(move || {
        trasno_engine::resize::resize_image(&PathBuf::from(input), &PathBuf::from(output), overwrite, &fit, quality, background, metadata.unwrap_or_default())
            .map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn stitch_images(inputs: Vec<String>, output: String, overwrite: bool, options: trasno_engine::stitch::StitchOptions) -> Result<trasno_engine::stitch::StitchReport, String> {
    let inputs: Vec<PathBuf> = inputs.into_iter().map(PathBuf::from).collect();
    blocking(move || trasno_engine::stitch::stitch_images(&inputs, &PathBuf::from(output), overwrite, &options).map_err(to_err)).await
}

/// Crea un cartafol de iconas (Windows, macOS, web e PNG) a partir dunha imaxe.
#[tauri::command]
pub async fn make_icon_pack(input: String, dir: String, stem: String, options: trasno_engine::icons::IconOptions) -> Result<trasno_engine::icons::IconReport, String> {
    blocking(move || trasno_engine::icons::make_icon_pack(&PathBuf::from(input), &PathBuf::from(dir), &stem, &options).map_err(to_err)).await
}

/// Corta unha imaxe en partes iguais dentro dunha zona e garda cada parte nun ficheiro novo.
#[tauri::command]
pub async fn slice_image(input: String, dir: String, stem: String, ext: String, options: trasno_engine::slice::SliceOptions) -> Result<trasno_engine::slice::SliceReport, String> {
    blocking(move || trasno_engine::slice::slice_image(&PathBuf::from(input), &PathBuf::from(dir), &stem, &ext, &options).map_err(to_err)).await
}

/// Tamaño actual (como se ve, coa orientación aplicada) e tamaño que sairía con ese axuste, sen tocar nada.
#[tauri::command]
pub async fn resize_preview(input: String, fit: trasno_engine::resize::Fit) -> Result<((u32, u32), (u32, u32)), String> {
    blocking(move || {
        let from = trasno_engine::resize::oriented_dimensions(&PathBuf::from(input)).map_err(to_err)?;
        let to = trasno_engine::resize::target_size(from, &fit).map_err(to_err)?;
        Ok((from, to))
    })
    .await
}

#[tauri::command]
pub async fn estimate_image(input: String, ext: Option<String>, quality: u8, max_side: Option<u32>, background: Option<[u8; 3]>) -> Result<u64, String> {
    blocking(move || {
        trasno_engine::compress::estimate_image_bytes(&PathBuf::from(input), ext.as_deref().unwrap_or("jpg"), quality, max_side, background).map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn compress_video(
    input: String,
    output: String,
    overwrite: bool,
    crf: u8,
    target_bytes: Option<u64>,
    max_height: Option<u32>,
    audio_kbps: u32,
    video_kbps: Option<u32>,
    deinterlace: Option<u8>,
    compat: Option<bool>,
    dar: Option<String>,
    codec: Option<String>,
    preset: Option<String>,
    encoder: Option<String>,
    two_pass: Option<bool>,
) -> Result<String, String> {
    blocking(move || {
        let o = trasno_engine::compress::VideoCompress {
            crf,
            target_bytes,
            max_height,
            audio_kbps,
            video_kbps,
            deinterlace: deinterlace.unwrap_or(0),
            compat: compat.unwrap_or(false),
            dar,
            codec: codec.unwrap_or_default(),
            preset: preset.unwrap_or_default(),
            encoder: encoder.unwrap_or_default(),
            two_pass: two_pass.unwrap_or(false),
        };
        trasno_engine::compress::compress_video(&PathBuf::from(input), &PathBuf::from(output), overwrite, &o)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn estimate_video(
    input: String,
    crf: u8,
    max_height: Option<u32>,
    audio_kbps: u32,
    deinterlace: Option<u8>,
    compat: Option<bool>,
    dar: Option<String>,
    codec: Option<String>,
    preset: Option<String>,
    encoder: Option<String>,
) -> Result<u64, String> {
    blocking(move || {
        let o = trasno_engine::compress::VideoCompress {
            crf,
            max_height,
            audio_kbps,
            deinterlace: deinterlace.unwrap_or(0),
            compat: compat.unwrap_or(false),
            dar,
            codec: codec.unwrap_or_default(),
            preset: preset.unwrap_or_default(),
            encoder: encoder.unwrap_or_default(),
            ..Default::default()
        };
        trasno_engine::compress::estimate_video_bytes(&PathBuf::from(input), &o).map_err(to_err)
    })
    .await
}

/// Os códecs e codificadores (procesador e GPU) que funcionan neste equipo.
#[tauri::command]
pub async fn video_encoders() -> Result<Vec<trasno_engine::video_encode::EncoderInfo>, String> {
    blocking(|| Ok(trasno_engine::video_encode::available())).await
}

// ------------------------------------------------------------ ferramentas PDF

fn paths(input: String, output: String) -> (PathBuf, PathBuf) {
    (PathBuf::from(input), PathBuf::from(output))
}

fn done(r: trasno_engine::Result<PathBuf>) -> Result<String, String> {
    r.map(|p| p.to_string_lossy().to_string()).map_err(to_err)
}

#[tauri::command]
pub async fn pdf_watermark_text(
    input: String, output: String, overwrite: bool,
    text: String, size: f32, opacity: f32, angle: f32, color: String, font: Option<String>, pages: Option<Vec<u32>>,
) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        let w = trasno_engine::pdf_tools::WatermarkText { text, size, opacity, angle, color, font };
        done(trasno_engine::pdf_tools::watermark_text(&i, &o, overwrite, &w, &pages))
    })
    .await
}

#[tauri::command]
pub async fn pdf_page_numbers(
    input: String, output: String, overwrite: bool,
    position: String, format: String, start: i64, size: f32, margin: f32, color: String, font: Option<String>, pages: Option<Vec<u32>>,
) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        let n = trasno_engine::pdf_tools::PageNumbers { position, format, start, size, margin, color, font };
        done(trasno_engine::pdf_tools::page_numbers(&i, &o, overwrite, &n, &pages))
    })
    .await
}

#[tauri::command]
pub async fn pdf_add_texts(input: String, output: String, overwrite: bool, items: Vec<trasno_engine::pdf_tools::TextItem>) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::add_texts(&i, &o, overwrite, &items))
    })
    .await
}

/// Engade a un PDF dixitalizado a capa de texto invisible lida por OCR (ver `pdf_tools::add_text_layer`).
#[tauri::command]
pub async fn pdf_add_text_layer(
    input: String,
    output: String,
    overwrite: bool,
    pages: Vec<trasno_engine::pdf_tools::OcrPage>,
) -> Result<trasno_engine::pdf_tools::TextLayerReport, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        trasno_engine::pdf_tools::add_text_layer(&i, &o, overwrite, &pages).map_err(to_err)
    })
    .await
}

/// Limpa un PDF (metadatos, scripts, anexos, ligazóns, comentarios) e di canto quitou de cada tipo.
#[tauri::command]
pub async fn pdf_sanitize(input: String, output: String, overwrite: bool, options: trasno_engine::pdf_more::Sanitize) -> Result<trasno_engine::pdf_more::SanitizeReport, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        trasno_engine::pdf_more::sanitize_pdf(&i, &o, overwrite, &options).map_err(to_err)
    })
    .await
}

/// Pon (ou quita, se a lista vai baleira) o índice dun PDF.
#[tauri::command]
pub async fn pdf_set_outline(input: String, output: String, overwrite: bool, entries: Vec<trasno_engine::pdf_more::OutlineEntry>) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_more::set_outline(&i, &o, overwrite, &entries))
    })
    .await
}

#[derive(serde::Deserialize)]
struct RedactMeta {
    input: String,
    output: String,
    overwrite: bool,
    /// Zonas a tapar (en % da páxina vista).
    zones: Vec<trasno_engine::pdf_redact::Zone>,
    /// Páxinas que hai que facer imaxe: o número e cantos bytes ocupa o seu JPEG dentro do corpo, en orde.
    pages: Vec<(u32, usize)>,
}

/// Que páxinas con zonas non se poden tapar con certeza sen facelas imaxe (co motivo de cada unha).
#[tauri::command]
pub async fn pdf_redact_plan(input: String, zones: Vec<trasno_engine::pdf_redact::Zone>) -> Result<Vec<(u32, String)>, String> {
    blocking(move || trasno_engine::pdf_more::redact_plan(&PathBuf::from(input), &zones).map_err(to_err)).await
}

/// Tapa as zonas. As páxinas que non se poden tratar con certeza chegan xa debuxadas (JPEG, co negro por riba) no corpo e pasan
/// a ser unha soa imaxe; as demais conservan o seu contido e só perden o que hai baixo cada zona.
#[tauri::command]
pub async fn pdf_redact(request: tauri::ipc::Request<'_>) -> Result<trasno_engine::pdf_more::RedactReport, String> {
    let tauri::ipc::InvokeBody::Raw(data) = request.body() else {
        return Err(msg("Non chegaron datos para gardar.", serde_json::json!({})));
    };
    let data = data.clone();
    let meta: RedactMeta = request
        .headers()
        .get("x-meta")
        .and_then(|v| v.to_str().ok())
        .map(percent_decode)
        .and_then(|j| serde_json::from_str(&j).ok())
        .ok_or_else(|| msg("Falta a ruta de destino.", serde_json::json!({})))?;
    blocking(move || {
        let mut at = 0usize;
        let mut pages = Vec::new();
        for (page, len) in &meta.pages {
            let end = at.checked_add(*len).filter(|e| *e <= data.len()).ok_or_else(|| msg("Non chegaron datos para gardar.", serde_json::json!({})))?;
            pages.push(trasno_engine::pdf_more::RedactPage { page: *page, jpeg: data[at..end].to_vec() });
            at = end;
        }
        let (i, o) = paths(meta.input, meta.output);
        trasno_engine::pdf_more::redact_zones(&i, &o, meta.overwrite, &meta.zones, &pages).map_err(to_err)
    })
    .await
}

/// Que faría cada edición (que letras quitaría, con que letra escribiría e se a páxina o permite). Non cambia nada.
#[tauri::command]
pub async fn pdf_edit_probe(input: String, edits: Vec<trasno_engine::pdf_edit::TextEdit>) -> Result<Vec<trasno_engine::pdf_edit::Probe>, String> {
    blocking(move || trasno_engine::pdf_edit::probe(&PathBuf::from(input), &edits).map_err(to_err)).await
}

/// Cambia texto dun PDF dentro do propio fluxo da páxina, coa letra orixinal.
#[tauri::command]
pub async fn pdf_edit_text(input: String, output: String, overwrite: bool, edits: Vec<trasno_engine::pdf_edit::TextEdit>) -> Result<trasno_engine::pdf_edit::EditReport, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        trasno_engine::pdf_edit::edit_text(&i, &o, overwrite, &edits).map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn pdf_list_attachments(input: String) -> Result<Vec<trasno_engine::pdf_more::Attachment>, String> {
    blocking(move || trasno_engine::pdf_more::list_attachments(&PathBuf::from(input)).map_err(to_err)).await
}

/// Engade ficheiros como anexos dun PDF e/ou quita os que teñen eses nomes.
#[tauri::command]
pub async fn pdf_edit_attachments(input: String, output: String, overwrite: bool, add: Vec<String>, remove: Vec<String>) -> Result<trasno_engine::pdf_more::AttachReport, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        let add: Vec<PathBuf> = add.into_iter().map(PathBuf::from).collect();
        trasno_engine::pdf_more::edit_attachments(&i, &o, overwrite, &add, &remove).map_err(to_err)
    })
    .await
}

#[tauri::command]
pub async fn pdf_form_fields(input: String) -> Result<Vec<trasno_engine::pdf_more::FormField>, String> {
    blocking(move || trasno_engine::pdf_more::form_fields(&PathBuf::from(input)).map_err(to_err)).await
}

#[tauri::command]
pub async fn pdf_fill_form(
    input: String,
    output: String,
    overwrite: bool,
    values: Vec<trasno_engine::pdf_more::FieldValue>,
    flatten: bool,
) -> Result<trasno_engine::pdf_more::FillReport, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        trasno_engine::pdf_more::fill_form(&i, &o, overwrite, &values, flatten).map_err(to_err)
    })
    .await
}

/// Captura da zona útil da xanela principal (o que se ve agora, menús incluídos) para o coagotas de cor.
/// Devolve 8 bytes (ancho e alto, u32 little-endian) seguidos dos píxeles RGBA.
#[tauri::command]
pub fn capture_window(app: tauri::AppHandle) -> Result<tauri::ipc::Response, String> {
    use tauri::Manager;
    let w = app.get_webview_window("main").ok_or_else(|| msg("Non atopo a xanela.", serde_json::json!({})))?;
    let pos = w.inner_position().map_err(|e| e.to_string())?;
    let size = w.inner_size().map_err(|e| e.to_string())?;
    #[cfg(windows)]
    {
        use windows_sys::Win32::Graphics::Gdi::*;
        let (width, height) = (size.width as i32, size.height as i32);
        if width <= 0 || height <= 0 {
            return Err(msg("A xanela non ten tamaño.", serde_json::json!({})));
        }
        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let ok = unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let mem = CreateCompatibleDC(screen);
            let bmp = CreateCompatibleBitmap(screen, width, height);
            let old = SelectObject(mem, bmp as _);
            let copied = BitBlt(mem, 0, 0, width, height, screen, pos.x, pos.y, SRCCOPY | CAPTUREBLT);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
            bi.bmiHeader.biWidth = width;
            bi.bmiHeader.biHeight = -height; // de arriba abaixo
            bi.bmiHeader.biPlanes = 1;
            bi.bmiHeader.biBitCount = 32;
            bi.bmiHeader.biCompression = BI_RGB;
            let lines = GetDIBits(mem, bmp, 0, height as u32, pixels.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
            SelectObject(mem, old);
            DeleteObject(bmp as _);
            DeleteDC(mem);
            ReleaseDC(std::ptr::null_mut(), screen);
            copied != 0 && lines != 0
        };
        if !ok {
            return Err(msg("Non puiden capturar a pantalla.", serde_json::json!({})));
        }
        // BGRA -> RGBA e opaco
        for px in pixels.chunks_exact_mut(4) {
            px.swap(0, 2);
            px[3] = 255;
        }
        let mut out = Vec::with_capacity(8 + pixels.len());
        out.extend_from_slice(&(width as u32).to_le_bytes());
        out.extend_from_slice(&(height as u32).to_le_bytes());
        out.extend_from_slice(&pixels);
        Ok(tauri::ipc::Response::new(out))
    }
    #[cfg(not(windows))]
    {
        let _ = (pos, size);
        Err(msg("O coagotas só está dispoñible en Windows.", serde_json::json!({})))
    }
}

/// Letras instaladas no sistema que se poden incrustar nun PDF.
#[tauri::command]
pub async fn list_fonts() -> Result<serde_json::Value, String> {
    blocking(|| serde_json::to_value(trasno_engine::fonts::list()).map_err(|e| e.to_string())).await
}

#[tauri::command]
pub async fn pdf_stamp_image(
    input: String, output: String, overwrite: bool,
    image: String, x_pct: f32, y_pct: f32, width_pct: f32, opacity: f32, pages: Option<Vec<u32>>,
) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        let st = trasno_engine::pdf_tools::StampImage { image: PathBuf::from(image), x_pct, y_pct, width_pct, opacity };
        done(trasno_engine::pdf_tools::stamp_image(&i, &o, overwrite, &st, &pages))
    })
    .await
}

#[tauri::command]
pub async fn pdf_crop(
    input: String, output: String, overwrite: bool,
    left: f32, bottom: f32, right: f32, top: f32, pages: Option<Vec<u32>>,
) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::crop_pages(&i, &o, overwrite, left, bottom, right, top, &pages))
    })
    .await
}

#[tauri::command]
pub async fn pdf_transform(
    input: String, output: String, overwrite: bool,
    degrees: i64, rotate_page: Option<u32>,
    left: f32, bottom: f32, right: f32, top: f32, pages: Option<Vec<u32>>,
) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        let crop = left > 0.0 || bottom > 0.0 || right > 0.0 || top > 0.0;
        let turn = degrees.rem_euclid(360) != 0;
        match (crop, turn) {
            (false, false) => Err("Non hai nada que transformar.".to_string()),
            (true, false) => done(trasno_engine::pdf_tools::crop_pages(&i, &o, overwrite, left, bottom, right, top, &pages)),
            (false, true) => done(trasno_engine::pdf::rotate_pages(&i, rotate_page, degrees, &o, overwrite)),
            // As dúas cousas: recorta nun ficheiro temporal ao carón do resultado e xira desde el.
            (true, true) => {
                let tmp = o.with_extension("trasno-tmp.pdf");
                let r = trasno_engine::pdf_tools::crop_pages(&i, &tmp, true, left, bottom, right, top, &pages)
                    .and_then(|t| trasno_engine::pdf::rotate_pages(&t, rotate_page, degrees, &o, overwrite));
                let _ = std::fs::remove_file(&tmp);
                done(r)
            }
        }
    })
    .await
}

#[tauri::command]
pub async fn pdf_compress(input: String, output: String, overwrite: bool, quality: u8, scale_percent: u32) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::compress_pdf(&i, &o, overwrite, &trasno_engine::pdf_tools::PdfCompress { quality, scale_percent }))
    })
    .await
}

#[tauri::command]
pub async fn pdf_protect(
    input: String, output: String, overwrite: bool,
    user_password: String, owner_password: String, allow_print: bool, allow_copy: bool,
) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::protect_pdf(&i, &o, overwrite, &user_password, &owner_password, allow_print, allow_copy))
    })
    .await
}

#[tauri::command]
pub async fn pdf_unprotect(input: String, output: String, overwrite: bool, password: String) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::unprotect_pdf(&i, &o, overwrite, &password))
    })
    .await
}

#[tauri::command]
pub async fn pdf_is_encrypted(input: String) -> Result<bool, String> {
    blocking(move || trasno_engine::pdf_tools::is_encrypted(&PathBuf::from(input)).map_err(to_err)).await
}

#[tauri::command]
pub async fn pdf_arrange(input: String, output: String, overwrite: bool, order: Vec<(u32, i64)>) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::arrange_pages(&i, &o, overwrite, &order))
    })
    .await
}

#[tauri::command]
pub async fn pdf_repair(input: String, output: String, overwrite: bool) -> Result<String, String> {
    blocking(move || {
        let (i, o) = paths(input, output);
        done(trasno_engine::pdf_tools::repair_pdf(&i, &o, overwrite))
    })
    .await
}

/// Un programa instalado mentres a app está aberta non aparece no PATH que ela herdou ao arrancar: volve lelo do rexistro.
fn refresh_path() {
    trasno_engine::syspath::refresh();
}

/// Programas externos que a app aproveita se están instalados.
#[tauri::command]
pub async fn tools_status() -> serde_json::Value {
    blocking(|| {
        refresh_path();
        Ok::<_, String>(tools_now())
    })
    .await
    .unwrap_or_default()
}

/// Idiomas do OCR xa descargados.
#[tauri::command]
pub async fn ocr_languages() -> Result<serde_json::Value, String> {
    blocking(|| {
        Ok(serde_json::json!({
            "installed": trasno_engine::tools_install::ocr_installed(),
            "dir": trasno_engine::tools_install::tessdata_dir().map(|d| d.to_string_lossy().to_string()),
        }))
    })
    .await
}

/// Descarga un paquete de idioma do OCR. A interface recibe `trasno://ocr-download` con `{ lang, progress }`.
#[tauri::command]
pub async fn install_ocr_language(app: tauri::AppHandle, lang: String) -> Result<serde_json::Value, String> {
    use tauri::Emitter;
    TOOL_CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    blocking(move || {
        let l = lang.clone();
        let sink = |f: f64| {
            let _ = app.emit("trasno://ocr-download", serde_json::json!({ "lang": l, "progress": f }));
        };
        trasno_engine::tools_install::install_ocr_language(&lang, &sink, &|| TOOL_CANCEL.load(std::sync::atomic::Ordering::SeqCst)).map_err(to_err)?;
        Ok(serde_json::json!({ "installed": trasno_engine::tools_install::ocr_installed() }))
    })
    .await
}

/// Pide cancelar a descarga de programas que está en marcha.
static TOOL_CANCEL: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[tauri::command]
pub fn cancel_tool_install() {
    TOOL_CANCEL.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// Descarga e instala FFmpeg ou MKVToolNix desde a súa web oficial. A interface recibe
/// `trasno://tool-install` con `{ tool, phase, progress }` (phase: download | verify | extract).
#[tauri::command]
pub async fn install_tool(app: tauri::AppHandle, tool: String) -> Result<serde_json::Value, String> {
    use tauri::Emitter;
    use trasno_engine::tools_install::{self, Phase, Tool};
    let t = Tool::parse(&tool).ok_or_else(|| "Programa descoñecido.".to_string())?;
    TOOL_CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    blocking(move || {
        let name = tool.clone();
        let sink = |p: Phase, f: f64| {
            let phase = match p {
                Phase::Download => "download",
                Phase::Verify => "verify",
                Phase::Extract => "extract",
            };
            let _ = app.emit("trasno://tool-install", serde_json::json!({ "tool": name, "phase": phase, "progress": f }));
        };
        tools_install::install(t, &sink, &|| TOOL_CANCEL.load(std::sync::atomic::Ordering::SeqCst)).map_err(to_err)?;
        Ok(tools_now())
    })
    .await
}

/// Quita un programa que descargou a propia app (non toca os instalados polo usuario).
#[tauri::command]
pub async fn remove_tool(tool: String) -> Result<serde_json::Value, String> {
    let t = trasno_engine::tools_install::Tool::parse(&tool).ok_or_else(|| "Programa descoñecido.".to_string())?;
    blocking(move || {
        trasno_engine::tools_install::remove(t).map_err(to_err)?;
        Ok(tools_now())
    })
    .await
}

fn tools_now() -> serde_json::Value {
    use trasno_engine::tools_install::{installed, Tool};
    let own = |t: Tool, f: &str| installed(t, f).is_some();
    serde_json::json!({
        "ffmpeg_own": own(Tool::Ffmpeg, "ffmpeg.exe"),
        "ffmpegfull_own": own(Tool::FfmpegFull, "ffmpeg.exe"),
        "ffmpegfull": trasno_engine::disc::dvd::dvd_available(),
        "mkvmerge_own": own(Tool::MkvToolNix, "mkvmerge.exe"),
        "ffmpeg": trasno_engine::ffmpeg::ffmpeg_path().is_ok(),
        "ffprobe": trasno_engine::ffmpeg::ffprobe_path().is_ok(),
        "mkvmerge": trasno_engine::mkv::is_available(),
        "whisper_own": own(Tool::Whisper, Tool::Whisper.exe()),
        "whisper": trasno_engine::transcribe::is_available(),
        "ytdlp_own": own(Tool::YtDlp, Tool::YtDlp.exe()),
        "ytdlp": trasno_engine::ytdlp::is_available(),
        "models": trasno_engine::tools_install::models_installed(),
    })
}

/// Descarga un modelo (transcrición ou quitar fondos). A interface recibe `trasno://model-download` con `{ id, progress }`.
#[tauri::command]
pub async fn install_model(app: tauri::AppHandle, id: String) -> Result<serde_json::Value, String> {
    use tauri::Emitter;
    TOOL_CANCEL.store(false, std::sync::atomic::Ordering::SeqCst);
    blocking(move || {
        let name = id.clone();
        let sink = |f: f64| {
            let _ = app.emit("trasno://model-download", serde_json::json!({ "id": name, "progress": f }));
        };
        trasno_engine::tools_install::install_model(&id, &sink, &|| TOOL_CANCEL.load(std::sync::atomic::Ordering::SeqCst)).map_err(to_err)?;
        Ok(tools_now())
    })
    .await
}

/// Quita un modelo descargado.
#[tauri::command]
pub async fn remove_model(id: String) -> Result<serde_json::Value, String> {
    blocking(move || {
        trasno_engine::tools_install::remove_model(&id).map_err(to_err)?;
        Ok(tools_now())
    })
    .await
}

/// Transcribe un audio ou vídeo (whisper.cpp) a subtítulos ou texto.
#[tauri::command]
pub async fn transcribe_media(input: String, output: String, overwrite: bool, options: trasno_engine::transcribe::TranscribeOptions) -> Result<trasno_engine::transcribe::TranscribeReport, String> {
    blocking(move || trasno_engine::transcribe::transcribe(&PathBuf::from(input), &PathBuf::from(output), overwrite, &options).map_err(to_err)).await
}

/// Quita o fondo dunha imaxe.
#[tauri::command]
pub async fn remove_background(input: String, output: String, overwrite: bool, options: trasno_engine::cutout::CutoutOptions) -> Result<trasno_engine::cutout::CutoutReport, String> {
    blocking(move || trasno_engine::cutout::remove_background(&PathBuf::from(input), &PathBuf::from(output), overwrite, &options).map_err(to_err)).await
}

/// Analiza unha imaxe co modelo de quitar fondos (tarda a primeira vez) e deixa a máscara en memoria.
#[tauri::command]
pub async fn cutout_analyze(path: String) -> Result<(u32, u32), String> {
    blocking_bg(move || trasno_engine::cutout::analyze(&PathBuf::from(path)).map_err(to_err)).await
}

/// Vista previa do recorte (PNG pequeno e transparente) cos axustes dados; `seq` fai o nome distinto para que o visor non a garde en caché.
#[tauri::command]
pub async fn cutout_preview(path: String, seq: u32, options: trasno_engine::cutout::CutoutOptions) -> Result<String, String> {
    blocking_bg(move || {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        let stem = format!("{:x}", h.finish());
        let dir = preview_dir();
        let out = dir.join(format!("{stem}-recorte-{seq}.png"));
        trasno_engine::cutout::preview(&PathBuf::from(&path), &out, &options).map_err(to_err)?;
        // Só interesa a última: as anteriores bórranse.
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&format!("{stem}-recorte-")) && e.path() != out {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Restaura unha imaxe (luz, cor, ruído, nitidez) e gárdaa nun ficheiro novo.
#[tauri::command]
pub async fn restore_image(
    input: String,
    output: String,
    overwrite: bool,
    options: trasno_engine::image_restore::RestoreOptions,
    quality: Option<u8>,
    background: Option<[u8; 3]>,
    metadata: Option<trasno_engine::image_meta::Metadata>,
) -> Result<trasno_engine::image_restore::RestoreReport, String> {
    blocking(move || {
        trasno_engine::image_restore::restore_image(&PathBuf::from(input), &PathBuf::from(output), overwrite, &options, quality, background, metadata.unwrap_or_default()).map_err(to_err)
    })
    .await
}

/// Vista previa da restauración (PNG pequeno); `seq` fai o nome distinto para que o visor non a garde en caché.
#[tauri::command]
pub async fn restore_image_preview(path: String, seq: u32, options: trasno_engine::image_restore::RestoreOptions) -> Result<String, String> {
    blocking_bg(move || {
        use std::hash::{Hash, Hasher};
        let mut h = std::collections::hash_map::DefaultHasher::new();
        path.hash(&mut h);
        let stem = format!("{:x}", h.finish());
        let dir = preview_dir();
        let out = dir.join(format!("{stem}-restauro-{seq}.png"));
        trasno_engine::image_restore::preview(&PathBuf::from(&path), &out, &options).map_err(to_err)?;
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for e in rd.flatten() {
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with(&format!("{stem}-restauro-")) && e.path() != out {
                    let _ = std::fs::remove_file(e.path());
                }
            }
        }
        Ok(out.to_string_lossy().to_string())
    })
    .await
}

/// Esquece a máscara en memoria (ao pechar a ferramenta).
#[tauri::command]
pub fn cutout_forget() {
    trasno_engine::cutout::forget();
}

/// Mira unha ligazón (título, duración, calidades) sen descargar nada.
#[tauri::command]
pub async fn ytdlp_info(url: String) -> Result<trasno_engine::ytdlp::MediaInfo, String> {
    blocking_bg(move || trasno_engine::ytdlp::info(&url).map_err(to_err)).await
}

/// Imaxe do portapapeis, gardada como PNG en «Imaxes/Arquivos do Trasno» (devolve a ruta; `None` se non hai imaxe).
#[tauri::command]
pub fn clipboard_image(app: tauri::AppHandle) -> Result<Option<String>, String> {
    use tauri::Manager;
    let img = match arboard::Clipboard::new().and_then(|mut c| c.get_image()) {
        Ok(i) => i,
        Err(arboard::Error::ContentNotAvailable) => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    let dir = app.path().picture_dir().map_err(|e| e.to_string())?.join("Arquivos do Trasno");
    let path = trasno_engine::clipboard::save_rgba_png(img.width, img.height, &img.bytes, &dir).map_err(to_err)?;
    Ok(Some(path.to_string_lossy().into_owned()))
}

/// Baixa a miniatura dun vídeo e deixa que o visor a lea; devolve a ruta.
#[tauri::command]
pub async fn ytdlp_thumbnail(app: tauri::AppHandle, url: String) -> Result<String, String> {
    let dir = std::env::temp_dir().join("arquivos-do-trasno-miniaturas");
    let path = blocking_bg(move || trasno_engine::ytdlp::fetch_thumbnail(&url, &dir).map_err(to_err)).await?;
    use tauri::Manager;
    app.asset_protocol_scope().allow_file(&path).map_err(|e| e.to_string())?;
    Ok(path.to_string_lossy().into_owned())
}

/// Descarga o vídeo ou audio dunha ligazón a un cartafol.
#[tauri::command]
pub async fn ytdlp_download(urls: Vec<String>, dir: String, options: trasno_engine::ytdlp::DownloadOptions) -> Result<trasno_engine::ytdlp::BatchReport, String> {
    blocking(move || trasno_engine::ytdlp::download_many(&urls, &PathBuf::from(dir), &options).map_err(to_err)).await
}

/// Mira un torrent (nome e ficheiros) sen descargar nada.
#[tauri::command]
pub async fn torrent_info(source: String) -> Result<trasno_engine::torrent::TorrentInfo, String> {
    blocking_bg(move || trasno_engine::torrent::inspect(&source).map_err(to_err)).await
}

/// Descarga un torrent (ou só algúns dos seus ficheiros) a un cartafol.
#[tauri::command]
pub async fn torrent_download(source: String, dir: String, files: Option<Vec<usize>>) -> Result<trasno_engine::torrent::TorrentReport, String> {
    blocking(move || trasno_engine::torrent::download(&source, &PathBuf::from(dir), files).map_err(to_err)).await
}

// ---- discos (CD, DVD)

/// As unidades de CD e DVD do equipo e o que levan dentro.
#[tauri::command]
pub async fn disc_drives() -> Result<Vec<trasno_engine::disc::drive::DriveInfo>, String> {
    blocking_bg(|| Ok(trasno_engine::disc::drive::list())).await
}

/// Mira un disco (unidade, ISO, CUE ou cartafol `VIDEO_TS`): as súas pistas ou títulos.
#[tauri::command]
pub async fn disc_open(source: String) -> Result<trasno_engine::disc::DiscInfo, String> {
    blocking_bg(move || trasno_engine::disc::open(&source).map_err(to_err)).await
}

/// Os ficheiros dun disco de datos (ou o que sobra ao carón do vídeo dun DVD).
#[tauri::command]
pub async fn disc_list_files(source: String, skip_video: bool) -> Result<Vec<trasno_engine::disc::DiscFile>, String> {
    blocking_bg(move || Ok(trasno_engine::disc::list_files(&source, skip_video))).await
}

/// Copia os ficheiros elixidos dun disco de datos a un cartafol novo.
#[tauri::command]
pub async fn disc_copy_files(source: String, dir: String, name: String, files: Vec<String>) -> Result<trasno_engine::disc::files::FilesReport, String> {
    blocking(move || trasno_engine::disc::files::copy(&source, std::path::Path::new(&dir), &name, &files).map_err(to_err)).await
}

/// Se un camiño é un disco (unha unidade, un ISO, un CUE ou un cartafol `VIDEO_TS`).
#[tauri::command]
pub async fn disc_is_disc(path: String) -> Result<bool, String> {
    blocking_bg(move || Ok(trasno_engine::disc::is_disc_path(&path))).await
}

/// Que hai para ler DVD: un FFmpeg completo e a biblioteca de CSS.
#[tauri::command]
pub async fn disc_status() -> Result<trasno_engine::disc::Status, String> {
    blocking_bg(|| Ok(trasno_engine::disc::status())).await
}

/// Busca en MusicBrainz os nomes das pistas dun CD.
#[tauri::command]
pub async fn disc_lookup(disc_id: String, toc: String) -> Result<Vec<trasno_engine::disc::brainz::Release>, String> {
    blocking_bg(move || trasno_engine::disc::brainz::lookup(&disc_id, &toc).map_err(to_err)).await
}

/// Descarga a portada dunha edición de MusicBrainz a un ficheiro temporal.
#[tauri::command]
pub async fn disc_cover(release_id: String) -> Result<String, String> {
    blocking_bg(move || trasno_engine::disc::brainz::cover(&release_id).map(|p| p.to_string_lossy().to_string()).map_err(to_err)).await
}

/// Copia as pistas elixidas dun CD de audio a ficheiros.
#[tauri::command]
pub async fn disc_rip_audio(source: String, dir: String, options: trasno_engine::disc::audio::RipOptions) -> Result<trasno_engine::disc::audio::RipReport, String> {
    blocking(move || trasno_engine::disc::audio::rip(&source, &PathBuf::from(dir), &options).map_err(to_err)).await
}

/// Pasa os títulos elixidos dun DVD a MKV ou MP4.
#[tauri::command]
pub async fn disc_rip_dvd(source: String, dir: String, titles: Vec<u32>, options: trasno_engine::disc::dvd::DvdOptions) -> Result<trasno_engine::disc::dvd::DvdReport, String> {
    blocking(move || trasno_engine::disc::dvd::rip(&source, &PathBuf::from(dir), &titles, &options).map_err(to_err)).await
}

/// Copia un disco de datos tal cal a un ISO.
#[tauri::command]
pub async fn disc_copy_iso(source: String, dir: String, name: String) -> Result<trasno_engine::disc::iso::IsoReport, String> {
    blocking(move || trasno_engine::disc::iso::copy(&source, &PathBuf::from(dir), &name).map_err(to_err)).await
}

/// Abre (creándoo se fai falta) o cartafol onde se pon `libdvdcss-2.dll`.
#[tauri::command]
pub async fn disc_open_css_folder() -> Result<String, String> {
    blocking_bg(|| {
        let dir = trasno_engine::disc::dvd::css_folder();
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            std::process::Command::new("explorer").raw_arg(format!("\"{}\"", dir.display().to_string().replace('/', "\\"))).spawn().map_err(|e| e.to_string())?;
        }
        Ok(dir.to_string_lossy().to_string())
    })
    .await
}

#[tauri::command]
pub async fn mkv_tracks(path: String) -> Result<serde_json::Value, String> {
    blocking(move || trasno_engine::mkv::tracks(&PathBuf::from(path)).map_err(to_err)).await
}

#[tauri::command]
pub async fn mkv_mux(
    inputs: Vec<trasno_engine::mkv::MuxInput>,
    order: Vec<trasno_engine::mkv::TrackRef>,
    output: String,
    overwrite: bool,
) -> Result<String, String> {
    blocking(move || {
        trasno_engine::mkv::mux(&inputs, &order, &PathBuf::from(output), overwrite)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

/// Se o camiño xa existe, devolve outro libre co mesmo nome e un « (2)», « (3)»...
#[tauri::command]
pub fn unique_path(path: String) -> String {
    let p = PathBuf::from(&path);
    if !p.exists() {
        return path;
    }
    let stem = p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let dir = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
    for n in 2..10_000 {
        let cand = dir.join(format!("{stem} ({n}){ext}"));
        if !cand.exists() {
            return cand.to_string_lossy().to_string();
        }
    }
    path
}

/// Abre unha páxina web fixa (nunca un enderezo que veña da interface).
/// Abre unha ligazón http(s) no navegador. Só ese tipo de enderezos: nada de ficheiros nin programas.
#[tauri::command]
pub fn open_url(url: String) -> Result<(), String> {
    let ok = (url.starts_with("https://") || url.starts_with("http://")) && url.len() < 2000 && !url.chars().any(|c| c.is_whitespace() || c == '"' || c == '<' || c == '>' || c == '^' || c == '&' || c == '|');
    if !ok {
        return Err(msg("Esa ligazón non é segura para abrila.", serde_json::json!({})));
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", &url]).creation_flags(0x0800_0000).spawn().map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(&url).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Que hai instalado para converter documentos de Office (Microsoft Office e/ou LibreOffice).
#[tauri::command]
pub async fn office_status() -> Result<trasno_engine::office::OfficeStatus, String> {
    blocking_bg(|| Ok(trasno_engine::office::status())).await
}

/// Formatos de saída posibles para un documento de Office (ou un PDF), do máis común ao menos, segundo o que haxa instalado.
#[tauri::command]
pub async fn office_targets(ext: String) -> Result<Vec<String>, String> {
    blocking_bg(move || Ok(trasno_engine::office::targets_for(&ext).into_iter().map(String::from).collect())).await
}

/// Converte un documento de Office (ou un PDF a documento) co programa que haxa instalado.
#[tauri::command]
pub async fn convert_office(input: String, output: String, overwrite: bool) -> Result<String, String> {
    blocking(move || {
        trasno_engine::ffmpeg::begin_job();
        trasno_engine::office::convert(&PathBuf::from(input), &PathBuf::from(output), overwrite)
            .map(|p| p.to_string_lossy().to_string())
            .map_err(to_err)
    })
    .await
}

/// Converte un documento de Office só a partir do seu texto (TXT, Markdown, EPUB; CSV nas follas de cálculo), sen Office.
#[tauri::command]
pub async fn convert_office_text(input: String, output: String, overwrite: bool) -> Result<String, String> {
    blocking(move || trasno_engine::office_text::convert(&PathBuf::from(input), &PathBuf::from(output), overwrite).map(|p| p.to_string_lossy().to_string()).map_err(to_err)).await
}

#[tauri::command]
pub fn open_link(id: String) -> Result<(), String> {
    let url = match id.as_str() {
        "ffmpeg" => "https://ffmpeg.org/download.html",
        "ffmpeg-license" => "https://ffmpeg.org/legal.html",
        "mkvtoolnix" => "https://mkvtoolnix.download/downloads.html",
        "mkvtoolnix-license" => "https://mkvtoolnix.download/doc/COPYING",
        "iso639-2" => "https://www.loc.gov/standards/iso639-2/php/code_list.php",
        "mkvmerge-doc" => "https://mkvtoolnix.download/doc/mkvmerge.html",
        "libreoffice" => "https://www.libreoffice.org/download/download-libreoffice/",
        "libreoffice-license" => "https://www.libreoffice.org/about-us/licenses/",
        "whispercpp" => "https://github.com/ggml-org/whisper.cpp",
        "whispercpp-license" => "https://github.com/ggml-org/whisper.cpp/blob/master/LICENSE",
        "ytdlp" => "https://github.com/yt-dlp/yt-dlp",
        "ytdlp-license" => "https://github.com/yt-dlp/yt-dlp/blob/master/LICENSE",
        "ffmpeg-project" => "https://github.com/FFmpeg/FFmpeg",
        "mkvtoolnix-project" => "https://gitlab.com/mbunkus/mkvtoolnix",
        "whisper-openai" => "https://github.com/openai/whisper",
        "dis" => "https://github.com/xuebinqin/DIS",
        _ => return Err(msg("Non coñezo esa ligazón.", serde_json::json!({}))),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", url])
            .creation_flags(0x0800_0000)
            .spawn()
            .map_err(|e| e.to_string())?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map_err(|e| e.to_string())?;
    }
    Ok(())
}

/// Texto do portapapeis do sistema (baleiro se hai outra cousa, como unha imaxe). Lese aquí e non no webview, que pediría permiso cada vez.
#[tauri::command]
pub fn clipboard_text() -> Result<String, String> {
    match arboard::Clipboard::new().and_then(|mut c| c.get_text()) {
        Ok(t) => Ok(t),
        Err(arboard::Error::ContentNotAvailable) => Ok(String::new()),
        Err(e) => Err(e.to_string()),
    }
}
