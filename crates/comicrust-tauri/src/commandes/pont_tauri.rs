//! Pont Tauri (fonction `app` seulement) : l'émetteur neutre branché sur `AppHandle::emit`.

use super::emetteur::Emetteur;
use tauri::Emitter;

/// Émetteur qui envoie les événements à toutes les fenêtres de l'application. À gérer comme état
/// Tauri (`app.manage(...)`) pour que les commandes générées reçoivent `&Emetteur`.
pub fn emetteur_tauri(app: &tauri::AppHandle) -> Emetteur {
    let app = app.clone();
    Emetteur::nouveau(move |nom, charge| {
        let _ = app.emit(nom, charge);
    })
}
