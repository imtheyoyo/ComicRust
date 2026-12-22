//! Application Tauri : fenêtre et commandes IPC. Les commandes sont **fines** : elles
//! appellent `comicrust-core` (ou les modules portables de ce crate) et renvoient du JSON ;
//! aucune règle métier côté front.

use crate::biblio::{self, Biblio};
use crate::cmd_fenetre::{self, EtatFenetre};
use crate::edition::Edition;
use crate::lecteur::{self, Lecteur, ReponsePage};
use crate::maj::{self, EtatMaj, Maj};
use crate::manquants::Manquants;
use crate::scripts::{self, ConfigScripts, Scripts};
use crate::scripts_maj::MajScripts;
use crate::surveillance::{self, Surveillance};
use crate::transfert::Transfert;
use crate::{couvertures, fenetre, plantage, portable, themes};
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

/// Dossier `data\` portable, résolu une fois au démarrage et gardé dans l'état Tauri (défini dans
/// la couche neutre `commandes::services`).
pub(crate) use crate::commandes::services::DossierData;

// Familles `application`, `bibliotheque` et `scan` : voir `commandes/` (registre neutre).

// Listes ComicRack, historique, critères et .cbl : portés dans `commandes/listes.rs` (contrat :
// docs/tauri/ipc-listes.md ; événement `historique-change` : voir `historique.rs`).

// Transfert ComicRack → ComicRust : porté dans `commandes/transfert.rs` (contrat : docs/tauri/ipc-transfert.md).

// ───────────────────────────── Mise à jour ─────────────────────────────
// Contrat : docs/tauri/ipc-maj.md (module `maj`). Vérification et installation dans des fils à
// part ; résultat et progression par les événements `maj://statut` et `maj://progression`.
// Commandes qui lisent ou écrivent `data\comicrust-tauri.json` ou lancent un programme : `async`
// (jamais sur le fil de la fenêtre).

/// Relance le même exe avec les mêmes arguments puis ferme l'application (la lecture des livres
/// ouverts est enregistrée par `RunEvent::Exit`). Refusé pendant l'installation.
#[tauri::command(async)]
fn maj_redemarrer(app: tauri::AppHandle, maj: tauri::State<'_, Maj>) -> Result<(), String> {
    maj.redemarrer()?;
    app.exit(0);
    Ok(())
}

/// Enregistre `verifierAuDemarrage` et/ou `versionIgnoree` (champ absent = inchangé, `null` efface
/// la version ignorée) : arguments lus dans le JSON brut de l'appel pour distinguer absent et `null`.
#[tauri::command(async)]
fn maj_regler(maj: tauri::State<'_, Maj>, request: tauri::ipc::Request<'_>) -> Result<EtatMaj, String> {
    let demande = match request.body() {
        tauri::ipc::InvokeBody::Json(v) => maj::analyser_demande_reglage(v)?,
        tauri::ipc::InvokeBody::Raw(_) => return Err("maj_regler : arguments JSON attendus".into()),
    };
    maj.regler(demande)
}

// Scripts Python et mise à jour des scripts : portés dans `commandes/scripts.rs` et `commandes/maj.rs`
// (contrats : docs/tauri/ipc-scripts.md et docs/tauri/ipc-scripts-maj.md).

/// Réponse HTTP du protocole `cr-page`.
/// `origine` : valeur de `Access-Control-Allow-Origin` ([`lecteur::origine_cors`]) ; `None` : aucun
/// en-tête CORS (seule la page de l'application peut lire les octets).
fn reponse_page(p: ReponsePage, origine: Option<&'static str>) -> tauri::http::Response<Vec<u8>> {
    // Une URL de page ne vaut que pour une séance (jeton) : gardée par la WebView tant que
    // la séance dure ; les erreurs (404, 504…) ne sont jamais gardées.
    let cache = if p.statut == 200 { "private, max-age=3600" } else { "no-store" };
    let mut r = tauri::http::Response::builder()
        .status(p.statut)
        .header("Cache-Control", cache)
        .header("Content-Type", p.mime)
        .header("Vary", "Origin");
    if let Some(o) = origine {
        r = r.header("Access-Control-Allow-Origin", o);
    }
    r.body(p.octets).unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// En-tête `Origin` d'une requête des protocoles de ressources.
fn origine_de(requete: &tauri::http::Request<Vec<u8>>) -> Option<&'static str> {
    lecteur::origine_cors(requete.headers().get("origin").and_then(|v| v.to_str().ok()))
}

/// Réponse HTTP du protocole `cr-couv`.
fn reponse_couverture(statut: u16, jpeg: Vec<u8>, origine: Option<&'static str>) -> tauri::http::Response<Vec<u8>> {
    // 200 : couverture gardée par la WebView une heure ; 404 : jamais gardée.
    let cache = if statut == 200 { "private, max-age=3600" } else { "no-store" };
    let mut r = tauri::http::Response::builder()
        .status(statut)
        .header("Cache-Control", cache)
        .header("Content-Type", "image/jpeg")
        .header("Vary", "Origin");
    if let Some(o) = origine {
        r = r.header("Access-Control-Allow-Origin", o);
    }
    r.body(jpeg).unwrap_or_else(|_| tauri::http::Response::new(Vec::new()))
}

/// Instance unique (`portable::ecouter`) : un autre lancement a eu lieu sur le même dossier `data\`.
/// La fenêtre passe au premier plan ; le fichier, dossier ou `.cbl` passé en argument (relatif
/// au dossier courant de l'autre lancement) est transmis au front comme un dépôt de fichier
/// (`cmd_fenetre::recevoir_transmis` : gardé tant que le front n'écoute pas) : même traitement
/// qu'un glisser-déposer (`DepotFichiers.svelte` : livre ouvert dans le lecteur, `.cbl` importé,
/// dossier proposé).
fn deuxieme_lancement(app: &tauri::AppHandle, args: Vec<String>, dossier_courant: String) {
    if let Some(f) = app.get_webview_window("main") {
        let _ = f.unminimize();
        let _ = f.show();
        let _ = f.set_focus();
    }
    if let Some(chemin) = fenetre::chemin_transmis(args, &dossier_courant) {
        cmd_fenetre::recevoir_transmis(app, chemin);
    }
}

/// Fermeture demandée (fenêtre principale ou application) : pendant l'installation d'une mise à
/// jour, elle est empêchée (vrai) ; le front affiche « Installation en cours : ComicRust se
/// fermera à la fin » (`maj://fermeture-differee`) et, à la première demande, un fil attend la fin
/// de l'installation (réussie ou non) puis ferme l'application. Jamais de processus sans fenêtre
/// qui garderait le mutex d'instance unique.
fn differer_fermeture(app: &tauri::AppHandle) -> bool {
    differer_fermeture_edition(app) || differer_fermeture_maj(app)
}

/// Fermeture demandée pendant une écriture des fichiers en arrière-plan : le lot est arrêté entre
/// deux fichiers (le fichier en cours est fini : jamais d'archive tronquée, l'écriture passe par
/// un temporaire puis un remplacement), la fenêtre reste ouverte (`edition-fermeture-differee`
/// prévient le front), puis un fil attend la fin et ferme l'application.
fn differer_fermeture_edition(app: &tauri::AppHandle) -> bool {
    let Some(e) = app.try_state::<Edition>() else { return false };
    if !e.arreter_fond() {
        return false;
    }
    let premiere = !FERMETURE_EDITION_DEMANDEE.swap(true, std::sync::atomic::Ordering::SeqCst);
    if premiere {
        let (e, app) = (e.inner().clone(), app.clone());
        let _ = app.emit("edition-fermeture-differee", ());
        std::thread::spawn(move || {
            e.attendre_fin(Duration::from_secs(3600));
            app.exit(0);
        });
    }
    true
}

/// Une fermeture est déjà en attente de la fin de l'écriture des fichiers.
static FERMETURE_EDITION_DEMANDEE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn differer_fermeture_maj(app: &tauri::AppHandle) -> bool {
    let Some(m) = app.try_state::<Maj>() else { return false };
    match m.demander_fermeture() {
        maj::DemandeFermeture::Libre => false,
        maj::DemandeFermeture::Differee { premiere } => {
            if premiere {
                let (maj, app) = (m.inner().clone(), app.clone());
                std::thread::spawn(move || {
                    maj.attendre_fin_installation();
                    app.exit(0);
                });
            }
            if let Some(f) = app.get_webview_window("main") {
                let _ = f.unminimize();
                let _ = f.show();
                let _ = f.set_focus();
            }
            true
        }
    }
}

/// Lancement sur un dossier `data\` déjà ouvert par une autre instance : le message de
/// l'exe `--mcp` (sortie d'erreur et `data\mcp-journal.txt`), le serveur MCP n'étant pas démarré.
#[cfg(feature = "mcp")]
fn signaler_mcp_deja_ouvert(data: &std::path::Path) {
    if !crate::mcp::actif() {
        return;
    }
    let message = "ComicRust est déjà ouvert sur ce dossier : serveur MCP non démarré \
                   (fermer l'autre instance, ou lancer une copie de ComicRust dans un autre dossier).";
    eprintln!("{message}");
    let ligne = format!("{} {message}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"));
    use std::io::Write;
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data.join("mcp-journal.txt")) {
        let _ = f.write_all(ligne.as_bytes());
    }
}

/// Lance l'application.
pub fn run() {
    // Relance après une mise à jour (`--attendre-pid <pid>`) : attendre (60 s au plus) que
    // l'ancienne instance ait libéré le profil WebView2 et le port MCP. Tout au début. `false` :
    // elle tourne encore (fermeture très lente) ; cette instance ne se renvoie alors pas vers elle.
    let ancienne_terminee = maj::traiter_attendre_pid();
    // `--mcp-stdio` : passerelle pour les clients MCP qui lancent un programme (Claude Desktop).
    #[cfg(feature = "mcp")]
    if crate::mcp::passerelle_stdio() {
        return;
    }
    // Portable : `data\` à côté de l'exécutable. Sans dossier inscriptible, on s'arrête avec
    // un message (aucun repli sur AppData, comme la version egui).
    let data = match portable::data_dir() {
        Ok(d) => d,
        Err(e) => {
            eprintln!("Le dossier de ComicRust n'est pas modifiable ({e}). ComicRust est portable : déplacez-le dans un dossier accessible en écriture.");
            std::process::exit(1);
        }
    };
    // Rapport de plantage (`data\plantage.txt`, montré au lancement suivant) et ligne de commande
    // (`ComicRust.exe [fichier | dossier | liste.cbl]`, docs/tauri/ipc-fenetre.md).
    plantage::installer(data.clone());
    // Recette : vérifier le rapport de plantage (même variable que la version egui).
    if std::env::var_os("COMICRUST_SIMULER_PLANTAGE").is_some() {
        panic!("plantage simulé (COMICRUST_SIMULER_PLANTAGE)");
    }
    let initial = fenetre::analyser_arguments(std::env::args_os().skip(1)).chemin.map(|p| fenetre::rendre_absolu(&p));
    // Instance unique par dossier `data\` (exe normal et exe `-mcp` compris) : deux instances
    // sur les mêmes fichiers perdaient des écritures (avancement, réglages). La clé propre au
    // dossier ne sert qu'au mutex et au canal nommés (`portable`) : l'identifiant de
    // `tauri.conf.json` n'est jamais modifié (aucun chemin dérivé de lui ne doit changer).
    let contexte = tauri::generate_context!();
    let cle_instance = portable::cle_instance(&contexte.config().identifier, &data);
    let (premiere, _garde_instance) = portable::premiere_instance(&cle_instance);
    if !premiere && ancienne_terminee {
        // Deuxième lancement (« Ouvrir avec », double-clic sur un .cbz…) : ses arguments vont à
        // l'instance ouverte, qui ouvre le fichier et passe au premier plan ; ce processus s'arrête
        // sans rien toucher dans `data\`.
        #[cfg(feature = "mcp")]
        signaler_mcp_deja_ouvert(&data);
        let dossier = std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default();
        let args: Vec<String> = std::env::args_os().map(|a| a.to_string_lossy().into_owned()).collect();
        if let Err(e) = portable::transmettre(&cle_instance, &portable::encoder_transmission(&dossier, &args)) {
            eprintln!("ComicRust est déjà ouvert sur ce dossier, mais ne répond pas ({e}).");
        }
        std::process::exit(0);
    }
    let dossier_app = portable::exe_dir();
    if premiere {
        // Ordre des pages changé (v1.0.2) : cache des couvertures et vignettes vidé une fois.
        if let Err(e) = couvertures::migrer_cache(&couvertures::dossier(&data)) {
            eprintln!("ComicRust : cache des couvertures non vidé ({e}) ; nouvel essai au prochain lancement");
        }
        // Mise à jour précédente : suppression des `.old` notés dans `data\maj\anciens.txt` et des
        // téléchargements, avant la création de la fenêtre. Jamais depuis une deuxième instance
        // (elle supprimerait le téléchargement en cours de la première).
        maj::cleanup(&dossier_app);
        // Premier lancement : relevé des scripts livrés présents (`data\scripts-livres.txt`), pour
        // que la mise à jour distingue les scripts modifiés par l'utilisateur.
        maj::assurer_manifeste_scripts(&dossier_app);
    }
    // Profil WebView2 dans `data\webview2` : à positionner AVANT la création de la fenêtre,
    // sinon WebView2 écrit dans %LOCALAPPDATA%. Sans effet hors Windows.
    let webview = portable::dossier_webview(&data);
    let _ = std::fs::create_dir_all(&webview);
    std::env::set_var("WEBVIEW2_USER_DATA_FOLDER", &webview);

    let bibliotheque = Biblio::nouvelle(data.clone());
    let lecteur = Lecteur::nouveau(data.clone(), bibliotheque.clone());
    // Annulation : avancement local et libération des fichiers passent par le lecteur.
    bibliotheque.brancher_lecteur(lecteur.clone());
    tauri::Builder::default()
        // Dialogues natifs de fichiers (Ouvrir, dossier, Enregistrer sous) : docs/tauri/ipc-dialogue.md.
        .plugin(tauri_plugin_dialog::init())
        .manage(Edition::nouvelle(bibliotheque.clone(), lecteur.clone()))
        .manage(Transfert::nouveau(bibliotheque.clone()))
        .manage(lecteur)
        .manage(bibliotheque.historique())
        .manage(bibliotheque)
        .manage(EtatFenetre::nouveau(data.clone(), initial))
        .manage(DossierData(data))
        // Géométrie de la fenêtre mémorisée (redimensionnement, déplacement, fermeture). Fermeture
        // de la fenêtre principale pendant l'installation d'une mise à jour : empêchée, ComicRust
        // se fermera à la fin de l'installation (`differer_fermeture`).
        .on_window_event(|fen, evenement| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = evenement {
                if fen.label() == "main" && differer_fermeture(fen.app_handle()) {
                    api.prevent_close();
                    return;
                }
            }
            cmd_fenetre::evenement_fenetre(fen, evenement)
        })
        // Couvertures : `cr-couv://localhost/<id>` (Windows : `http://cr-couv.localhost/<id>`), servies
        // depuis le cache `data\couvertures` par les fils de `Biblio::pool` (jamais le fil principal :
        // la première lecture d'une archive sur le NAS peut durer). 404 si illisible.
        .register_asynchronous_uri_scheme_protocol(biblio::PROTOCOLE_COUVERTURES, |ctx, requete, reponse| {
            let bib = ctx.app_handle().state::<Biblio>().inner().clone();
            let id = biblio::id_depuis_uri(requete.uri().path(), requete.uri().host());
            let origine = origine_de(&requete);
            // Aucune lecture de disque ici (fil de la WebView) : tout passe par le pool.
            bib.servir(&id, move |jpeg| {
                reponse.respond(match jpeg {
                    Some(jpeg) => reponse_couverture(200, jpeg, origine),
                    None => reponse_couverture(404, Vec::new(), origine),
                });
            });
        })
        // Pages du lecteur : `cr-page://localhost/<jeton>/<index>?l=<largeur>` (Windows :
        // `http://cr-page.localhost/...`), produites par le fil du livre (jamais le fil
        // principal) ; 404 si jeton ou page inconnus, 504 après le délai (NAS muet).
        .register_asynchronous_uri_scheme_protocol(lecteur::PROTOCOLE_PAGES, |ctx, requete, reponse| {
            let lect = ctx.app_handle().state::<Lecteur>().inner().clone();
            let uri = requete.uri();
            let origine = origine_de(&requete);
            match lecteur::analyser_uri(uri.path(), uri.query()) {
                Some((jeton, index, largeur)) => {
                    lect.servir(&jeton, index, largeur, move |p| reponse.respond(reponse_page(p, origine)))
                }
                None => reponse.respond(reponse_page(
                    ReponsePage {
                        statut: 404,
                        mime: "text/plain; charset=utf-8",
                        octets: b"adresse de page invalide".to_vec(),
                    },
                    origine,
                )),
            }
        })
        .invoke_handler(tauri::generate_handler![
            crate::commandes::application::infos,
            crate::commandes::themes::lister_themes,
            crate::commandes::themes::charger_theme,
            crate::commandes::themes::importer_theme,
            crate::commandes::themes::exporter_theme,
            crate::commandes::themes::supprimer_theme,
            crate::commandes::themes::reinitialiser_themes_livres,
            crate::commandes::themes::reveler_dossier_themes,
            crate::commandes::application::lire_preferences_vue,
            crate::commandes::application::enregistrer_preferences_vue,
            crate::commandes::bibliotheque::ouvrir_bibliotheque,
            crate::commandes::bibliotheque::configurer_premier_demarrage,
            crate::commandes::bibliotheque::etat_base,
            crate::commandes::bibliotheque::reessayer_base,
            crate::commandes::bibliotheque::test_connexion_mysql,
            crate::commandes::bibliotheque::lire_connexions_mysql,
            crate::commandes::bibliotheque::configurer_mysql,
            crate::commandes::bibliotheque::lister_livres,
            crate::commandes::bibliotheque::lister_piles,
            crate::commandes::bibliotheque::detail_livre,
            crate::commandes::bibliotheque::lister_dossiers,
            crate::commandes::bibliotheque::ajouter_dossier,
            crate::commandes::bibliotheque::retirer_dossier,
            crate::commandes::scan::lancer_scan,
            crate::commandes::scan::arreter_scan,
            crate::commandes::scan::lancer_scan_auto,
            crate::commandes::scan::lire_reglages_analyse,
            crate::commandes::scan::enregistrer_reglages_analyse,
            crate::commandes::traduction::lire_reglages_traduction,
            crate::commandes::traduction::enregistrer_reglages_traduction,
            crate::commandes::traduction::tester_traduction,
            crate::commandes::lecteur::ouvrir_livre,
            crate::commandes::lecteur::ouvrir_fichier,
            crate::commandes::lecteur::url_page_base,
            crate::commandes::lecteur::enregistrer_avancement,
            crate::commandes::lecteur::fermer_livre,
            crate::commandes::edition::lire_reglages_edition,
            crate::commandes::edition::enregistrer_reglages_edition,
            crate::commandes::edition::lire_fiches,
            crate::commandes::edition::proposer_valeurs,
            crate::commandes::edition::verifier_champs,
            crate::commandes::edition::ajouter_valeur_perso,
            crate::commandes::edition::appliquer_modifications,
            crate::commandes::pages::lire_pages,
            crate::commandes::pages::fermer_pages,
            crate::commandes::pages::transformer_pages,
            crate::commandes::edition::ecrire_infos_fichiers,
            crate::commandes::edition::lancer_ecriture_infos,
            crate::commandes::edition::etat_operation,
            crate::commandes::edition::convertir_cbr_cbz,
            crate::commandes::edition::modeles_de_nom,
            crate::commandes::edition::renommer_deplacer,
            crate::commandes::edition::annuler_operation,
            crate::commandes::edition::ouvrir_dossier_fichier,
            crate::commandes::listes::etat_listes,
            crate::commandes::listes::arbre_listes,
            crate::commandes::listes::bilan_listes,
            crate::commandes::listes::creer_liste,
            crate::commandes::listes::renommer_liste,
            crate::commandes::listes::etat_historique,
            crate::commandes::listes::annuler_derniere_action,
            crate::commandes::listes::modifier_liste,
            crate::commandes::listes::dupliquer_liste,
            crate::commandes::listes::infos_suppression,
            crate::commandes::listes::supprimer_liste,
            crate::commandes::listes::destinations_liste,
            crate::commandes::listes::deplacer_liste,
            crate::commandes::listes::decaler_liste,
            crate::commandes::listes::place_depot_liste,
            crate::commandes::listes::deposer_liste,
            crate::commandes::listes::infos_conversion,
            crate::commandes::listes::convertir_en_lecture,
            crate::commandes::listes::ajouter_livres_liste,
            crate::commandes::listes::depot_livres_possible,
            crate::commandes::listes::retirer_livres_liste,
            crate::commandes::listes::decaler_livres_liste,
            crate::commandes::listes::deplacer_livres_liste,
            crate::commandes::listes::deplacer_groupes_liste,
            crate::commandes::listes::decaler_groupe_liste,
            crate::commandes::listes::deplacer_piles_liste,
            crate::commandes::listes::decaler_pile_liste,
            crate::commandes::listes::groupes_vue,
            crate::commandes::listes::catalogue_criteres,
            crate::commandes::listes::nouveau_critere,
            crate::commandes::listes::lire_criteres,
            crate::commandes::listes::apercu_criteres,
            crate::commandes::listes::enregistrer_criteres,
            crate::commandes::listes::analyser_cbl,
            crate::commandes::listes::importer_cbl,
            crate::commandes::listes::exporter_cbl,
            crate::commandes::transfert::apercu_transfert,
            crate::commandes::transfert::lancer_transfert,
            crate::commandes::transfert::annuler_transfert,
            crate::commandes::maj::maj_etat,
            crate::commandes::maj::maj_verifier,
            crate::commandes::maj::maj_installer,
            maj_redemarrer,
            maj_regler,
            crate::commandes::maj::maj_ouvrir_page,
            crate::commandes::scripts::scripts_lister,
            crate::commandes::scripts::scripts_recharger,
            crate::commandes::scripts::scripts_activer,
            crate::commandes::scripts::scripts_auto,
            crate::commandes::scripts::script_lancer,
            crate::commandes::scripts::script_repondre,
            crate::commandes::scripts::script_vignettes_voulues,
            crate::commandes::scripts::script_arreter,
            crate::commandes::scripts::script_apercu,
            crate::commandes::scripts::script_appliquer,
            crate::commandes::scripts::script_dossiers_vides,
            crate::commandes::scripts::script_hook_editeur,
            crate::commandes::scripts::script_reglages_lire,
            crate::commandes::scripts::script_reglages_ecrire,
            crate::commandes::maj::scripts_maj_verifier,
            crate::commandes::maj::scripts_maj_installer,
            crate::commandes::diagnostic::infos_diagnostic,
            crate::commandes::diagnostic::texte_diagnostic,
            crate::commandes::diagnostic::configuration_biblio,
            crate::commandes::diagnostic::relire_bibliotheque,
            crate::commandes::diagnostic::rapport_livres,
            cmd_fenetre::definir_titre_fenetre,
            cmd_fenetre::lancement_initial,
            cmd_fenetre::fichiers_transmis,
            crate::commandes::fenetre::classer_chemin,
            crate::commandes::fenetre::lire_plantage,
            crate::commandes::fenetre::acquitter_plantage,
            crate::commandes::fenetre::noter_erreur_js,
            crate::commandes::fenetre::ouvrir_rapport_plantage,
            crate::commandes::diagnostic::diagnostic_memoire,
            crate::commandes::lecteur::marquer_lecture,
            crate::commandes::jauges_vue::jauges_listes,
            crate::commandes::jauges_vue::rangs_vue,
            crate::commandes::manquants::etat_manquants,
            crate::commandes::manquants::verifier_manquants,
            crate::commandes::manquants::arreter_manquants,
            crate::commandes::manquants::sonder_livre,
            crate::commandes::manquants::proposer_fichier,
            crate::commandes::manquants::chercher_manquants,
            crate::commandes::manquants::appliquer_relocalisations,
            crate::commandes::manquants::preparer_retrait,
            crate::commandes::manquants::retirer_livres,
            crate::commandes::lecteur::lire_recents,
            crate::commandes::lecteur::ajouter_recent,
            crate::commandes::lecteur::retirer_recent,
            crate::commandes::lecteur::vider_recents,
            crate::commandes::lecteur::extraire_pages
        ])
        .setup(move |app| {
            // Émetteur neutre (commandes de la couche `commandes` qui émettent un événement).
            app.manage(crate::commandes::pont_tauri::emetteur_tauri(app.handle()));
            // Thèmes livrés disponibles dès le premier lancement.
            let data = app.state::<DossierData>();
            let _ = themes::installer_themes_livres(&portable::dossier_themes(&data.0));
            // Mise à jour : état géré avant la fenêtre (les commandes `maj_*` le trouvent dès le
            // chargement de la page) ; événements `maj://statut` et `maj://progression`.
            let emetteur_maj = app.handle().clone();
            // Mise à jour des scripts seuls (lot publié sur la branche `main`).
            app.manage(MajScripts::nouveau(dossier_app.clone()));
            app.manage(Maj::nouveau(
                data.0.clone(),
                dossier_app,
                maj::installable(),
                Arc::new(move |evenement| {
                    let (nom, charge) = evenement.pour_le_front();
                    let _ = emetteur_maj.emit(nom, charge);
                }),
            ));
            // Scripts Python : état géré avant la fenêtre (commandes `script*` et déclencheurs des
            // automatismes) ; événements `script:*`, `scripts:auto` et `bibliotheque-modifiee`.
            let emetteur_scripts = app.handle().clone();
            app.manage(Scripts::nouveau(
                ConfigScripts::portable(data.0.clone()),
                app.state::<Biblio>().inner().clone(),
                app.state::<Edition>().inner().clone(),
                app.state::<Lecteur>().inner().clone(),
                Arc::new(move |evenement| {
                    let (nom, charge) = evenement.pour_le_front();
                    let _ = emetteur_scripts.emit(nom, charge);
                }),
            ));
            // Livres manquants : état géré avant la fenêtre (commandes `*_manquants`, `sonder_livre`…) ;
            // événement `bibliotheque-modifiee` (origine `manquants`) pour rafraîchir les vues.
            let emetteur_manquants = app.handle().clone();
            app.manage(Manquants::nouveau(
                app.state::<Biblio>().inner().clone(),
                Arc::new(move |evenement| {
                    let (nom, charge) = evenement.pour_le_front();
                    let _ = emetteur_manquants.emit(nom, charge);
                }),
            ));
            // Fenêtre créée ici (et non dans tauri.conf.json) pour fixer le profil WebView2
            // dans `data\webview2` (chemin absolu) : cache, cookies et stockage local restent
            // dans le dossier portable. Titre et tailles : celles de l'ancienne configuration.
            let profil = portable::dossier_webview(&data.0);
            let fenetre = tauri::WebviewWindowBuilder::new(&*app, "main", tauri::WebviewUrl::default())
                .title(fenetre::nom_et_version())
                .inner_size(1280.0, 800.0)
                .min_inner_size(800.0, 500.0)
                .data_directory(profil)
                // Montrée par `restaurer_et_afficher` une fois repositionnée (taille mémorisée).
                .visible(false);
            // Pilotage MCP : script de la page (journal de la console dès le chargement).
            #[cfg(feature = "mcp")]
            let fenetre = if crate::mcp::actif() { fenetre.initialization_script(crate::mcp::SCRIPT) } else { fenetre };
            let principale = fenetre.build()?;
            // Instance unique : les lancements suivants sur ce dossier transmettent leurs arguments
            // (une instance relancée après une mise à jour attend que l'ancienne libère le canal).
            let recepteur = app.handle().clone();
            portable::ecouter(
                &cle_instance,
                Box::new(move |octets| {
                    if let Some((dossier, args)) = portable::decoder_transmission(&octets) {
                        deuxieme_lancement(&recepteur, args, dossier);
                    }
                }),
            );
            cmd_fenetre::restaurer_et_afficher(&principale, &app.state::<EtatFenetre>());
            // Historique des actions annulables : `historique-change` à chaque changement de la pile.
            let emetteur_historique = app.handle().clone();
            app.state::<crate::historique::Historique>().definir_notification(move |taille| {
                let _ = emetteur_historique.emit("historique-change", serde_json::json!({ "taille": taille }));
            });
            // Surveillance de la base : modifications extérieures et état en ligne / hors ligne.
            let emetteur = app.handle().clone();
            app.manage(Surveillance::demarrer(
                app.state::<Biblio>().inner().clone(),
                surveillance::PERIODE_SONDAGE,
                Arc::new(move |evenement| {
                    let (nom, charge) = evenement.pour_le_front();
                    let _ = emetteur.emit(nom, charge);
                }),
            ));
            #[cfg(feature = "mcp")]
            crate::mcp::demarrer(app.handle());
            // Vérification automatique au démarrage (réglage `verifierAuDemarrage`, vrai par
            // défaut), dans un fil à part : ne bloque jamais l'ouverture.
            app.state::<Maj>().verifier_au_demarrage();
            Ok(())
        })
        .build(contexte)
        .expect("erreur au lancement de ComicRust-Tauri")
        .run(|app, evenement| match evenement {
            // Fermeture demandée : scripts et automatismes annulés, attente de 8 s au plus (une
            // application en cours finit le livre en cours : jamais de fichier sans sa fiche).
            tauri::RunEvent::ExitRequested { api, .. } => {
                // Filet de sécurité (la fermeture de la fenêtre est déjà retenue plus haut) :
                // installation d'une mise à jour en cours, la sortie attend sa fin (une copie
                // interrompue laisserait une installation incomplète), puis l'application se
                // ferme d'elle-même (`differer_fermeture` : fil d'attente puis `app.exit(0)`).
                if differer_fermeture(app) {
                    api.prevent_exit();
                    return;
                }
                if let Some(s) = app.try_state::<Scripts>() {
                    s.fermer(scripts::ATTENTE_FERMETURE);
                }
            }
            // Fermeture de l'application : la lecture des livres ouverts est enregistrée
            // (comme la version egui à la fermeture de la fenêtre).
            tauri::RunEvent::Exit => {
                if let Some(s) = app.try_state::<Scripts>() {
                    s.fermer(scripts::ATTENTE_FERMETURE);
                }
                app.state::<Lecteur>().fermer_tout();
                // Connexion SQLite du surveillant de la base fermée : plus de `-wal` ni de `-shm`.
                if let Some(s) = app.try_state::<Surveillance>() {
                    s.arreter();
                }
            }
            _ => {}
        });
}
