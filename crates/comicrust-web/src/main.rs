//! Binaire `comicrust-web` : lit l'environnement, verrouille le dossier de données et sert.

#[cfg(unix)]
fn main() -> std::process::ExitCode {
    unix::principal()
}

#[cfg(not(unix))]
fn main() {
    eprintln!("comicrust-web est prévu pour Linux (image Docker).");
    std::process::exit(1);
}

#[cfg(unix)]
mod unix {
    use comicrust_web::config::Config;
    use comicrust_web::http::{self, Serveur};
    use std::process::ExitCode;

    pub fn principal() -> ExitCode {
        match demarrer() {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("comicrust-web : {e}");
                ExitCode::FAILURE
            }
        }
    }

    fn demarrer() -> Result<(), String> {
        let config = Config::depuis_environnement();
        for (nom, raison) in [
            ("COMICRUST_ECRITURE_BIBLIOTHEQUE", "l'écriture dans la bibliothèque"),
            ("COMICRUST_SCRIPTS_ACTIFS", "les scripts"),
        ] {
            if std::env::var(nom).is_ok_and(|v| v.trim() == "1") {
                eprintln!("{nom} ignorée : {raison} n'est pas géré dans cette version.");
            }
        }
        if std::env::var_os("COMICRUST_MYSQL_MOT_DE_PASSE").is_some() {
            eprintln!(
                "COMICRUST_MYSQL_MOT_DE_PASSE ignorée : un mot de passe en clair dans l'environnement n'est pas lu, \
                 utiliser COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER."
            );
        }
        std::fs::create_dir_all(&config.data).map_err(|e| format!("{} : {e}", config.data.display()))?;
        // Deux serveurs sur les mêmes données les corrompraient.
        let verrou = std::fs::File::create(config.data.join(".verrou")).map_err(|e| format!("verrou : {e}"))?;
        verrou.try_lock().map_err(|_| format!("un autre serveur utilise déjà {}", config.data.display()))?;

        let ecoute = config.ecoute.clone();
        let delais = config.delais;
        let serveur = Serveur::nouveau(config)?;
        let execution = tokio::runtime::Builder::new_multi_thread().enable_all().build().map_err(|e| e.to_string())?;
        execution.block_on(async {
            let prise = tokio::net::TcpListener::bind(&ecoute).await.map_err(|e| format!("{ecoute} : {e}"))?;
            if let Some(code) = serveur.code_installation() {
                println!("Aucun compte. Code d'installation, à saisir pour créer le premier compte : {code}");
            }
            println!("comicrust-web {} à l'écoute sur {ecoute}", env!("CARGO_PKG_VERSION"));
            http::servir(prise, http::routeur(serveur.clone()), delais, arret()).await;
            Ok::<(), String>(())
        })?;
        serveur.fermer();
        // Les travaux bloquants encore en cours ne retardent pas l'arrêt du conteneur.
        execution.shutdown_timeout(std::time::Duration::from_secs(5));
        drop(verrou);
        Ok(())
    }

    /// SIGTERM (`docker stop`) ou Ctrl+C.
    async fn arret() {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut term) => {
                tokio::select! {
                    _ = term.recv() => {}
                    _ = tokio::signal::ctrl_c() => {}
                }
            }
            Err(_) => {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
    }
}
