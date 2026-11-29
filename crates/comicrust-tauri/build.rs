//! Script de build : identifiant de la compilation (commit court, rapport de plantage) ; avec la
//! fonction `app` seulement, contexte Tauri (icône, manifeste Windows), pour ne rien exiger de
//! Tauri dans le build par défaut du workspace.
fn main() {
    // Commit court dans `COMICRUST_COMMIT` (`plantage_pile::identifiant_build`) : `GITHUB_SHA`
    // en CI, sinon `git rev-parse` ; absent (hors dépôt, sans git) : la version seule est écrite.
    println!("cargo:rerun-if-env-changed=GITHUB_SHA");
    let commit = std::env::var("GITHUB_SHA").ok().filter(|s| s.len() >= 7).map(|s| s[..7].to_string()).or_else(|| {
        std::process::Command::new("git")
            .args(["rev-parse", "--short=7", "HEAD"])
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_hexdigit()))
    });
    if let Some(c) = commit {
        println!("cargo:rustc-env=COMICRUST_COMMIT={c}");
    }
    #[cfg(feature = "app")]
    {
        // Pile du fil principal : 8 Mio sous Windows (MSVC), comme la version egui.
        if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
            println!("cargo:rustc-link-arg-bins=/STACK:8388608");
        }
        tauri_build::build();
    }
}
