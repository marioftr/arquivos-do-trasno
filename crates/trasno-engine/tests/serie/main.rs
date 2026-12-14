//! Probas que tocan o estado global do proceso (a cancelación de ffmpeg e de torrents vale para todo o proceso) e non poden
//! compartir binario con `tests/it`: un cancelar a medias estragaría os traballos doutras probas.
//! Entre elas tampouco corren á vez: cada proba que cancela colle `SERIE`.

use std::sync::{Mutex, MutexGuard};

static SERIE: Mutex<()> = Mutex::new(());

/// Péchase mentres dura unha proba que cancela.
pub fn serie() -> MutexGuard<'static, ()> {
    SERIE.lock().unwrap_or_else(|e| e.into_inner())
}

mod cancel;
mod extensiones;
mod torrent_cancel;
