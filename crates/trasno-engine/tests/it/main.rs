//! Todas as probas de integración do motor nun único binario (un só enlazado en vez de 25: o enlazado de cada un
//! arrastra tract, librqbit e tokio e ocupaba centos de MB en `target/`).
//! A cancelación é global ao proceso: as probas que cancelan viven en `tests/serie`, noutro binario.
//! Un módulo por ficheiro: `cargo test -p trasno-engine --test it -- matriz::` corre só o de `matriz`.

mod audio_quality;
mod audiolibros;
mod battery;
mod battery2;
mod codificadores;
mod disc;
mod dvd;
mod edit_plan;
mod extras;
mod icons;
mod libros;
mod matriz;
mod metadata;
mod music_tags;
mod office;
mod office_real;
mod pdf_edit;
mod pdf_edit_real;
mod pdf_more;
mod pdf_ocr;
mod resize;
mod restore;
mod silence;
mod slice;
mod stitch;
mod subtitle_video;
mod subtitles;
mod torrent;
mod ts;
mod unir_recodificando;
