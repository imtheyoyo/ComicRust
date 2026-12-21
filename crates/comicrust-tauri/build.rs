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
        // Commandes de l'application (AppManifest) : liste unique `commandes.txt`, génère les
        // permissions `allow-<commande>` / `deny-<commande>` ; la fenêtre `main` ne reçoit que celles
        // de capabilities/default.json. Une commande absente de la liste est refusée à l'exécution.
        println!("cargo:rerun-if-changed=commandes.txt");
        let texte = std::fs::read_to_string("commandes.txt").expect("commandes.txt illisible");
        let commandes: Vec<&'static str> = texte
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty() && !l.starts_with('#'))
            .map(|l| &*Box::leak(l.to_string().into_boxed_str()))
            .collect();
        let commandes: &'static [&'static str] = Box::leak(commandes.into_boxed_slice());
        let attributs =
            tauri_build::Attributes::new().app_manifest(tauri_build::AppManifest::new().commands(commandes));
        tauri_build::try_build(attributs).expect("échec de tauri-build");
    }
}
