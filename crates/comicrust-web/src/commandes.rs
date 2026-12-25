//! Politique et exécution des commandes, communes à `POST /api/cmd/<nom>` et à MCP.
//!
//! La politique est **fermée par défaut** : seule une commande de [`AUTORISEES`] est exécutée. Une
//! commande ajoutée au registre répond 501 tant qu'elle n'est pas classée ici (un test l'exige).
//! Les arguments sont vérifiés puis réécrits avant l'appel : chemins canoniques du bac à sable,
//! objets obligatoires (serde accepterait sinon un tableau à la place d'une structure).

use crate::analyses;
use crate::bac::{Bac, Mode};
use crate::base_commune::{self, BaseCommune, Source};
use crate::comptes::{Magasin, Utilisateur};
use crate::http::Serveur;
use crate::profils::Profil;
use crate::scripts::{self, ServiceScripts};
use crate::Erreur;
use comicrust_core::chemins::EtatChemin;
use comicrust_core::db::LECTURE_SEULE;
use comicrust_tauri::biblio::EtatBiblio;
use comicrust_tauri::commandes::occupation;
use comicrust_tauri::commandes::registre::{self, Descripteur, ModeChemin};
use comicrust_tauri::commune::{CHARGEMENTS_EN_COURS, INJOIGNABLE};
use comicrust_tauri::connexion::SourceBase;
use comicrust_tauri::extraction;
use comicrust_tauri::reglages;
use serde::Deserialize;
use serde_json::{json, Map, Value};
use std::path::{Path, PathBuf};

/// Liste de référence des commandes de l'application.
const COMMANDES_TXT: &str = include_str!("../../comicrust-tauri/commandes.txt");

/// Commandes exécutées par le serveur.
pub const AUTORISEES: &[&str] = &[
    "infos",
    "lister_themes",
    "charger_theme",
    "importer_theme",
    "exporter_theme",
    "supprimer_theme",
    "reinitialiser_themes_livres",
    "lire_preferences_vue",
    "enregistrer_preferences_vue",
    "ouvrir_bibliotheque",
    "configurer_premier_demarrage",
    "etat_base",
    "reessayer_base",
    "lister_livres",
    "lister_piles",
    "detail_livre",
    "lister_dossiers",
    "ajouter_dossier",
    "retirer_dossier",
    "lancer_scan",
    "arreter_scan",
    "lancer_scan_auto",
    "lire_reglages_analyse",
    "enregistrer_reglages_analyse",
    "ouvrir_livre",
    "ouvrir_fichier",
    "url_page_base",
    "enregistrer_avancement",
    "fermer_livre",
    "marquer_lecture",
    "lire_recents",
    "ajouter_recent",
    "retirer_recent",
    "vider_recents",
    "extraire_pages",
    "lire_reglages_edition",
    "enregistrer_reglages_edition",
    "lire_fiches",
    "proposer_valeurs",
    "verifier_champs",
    "ajouter_valeur_perso",
    "appliquer_modifications",
    "etat_operation",
    "modeles_de_nom",
    "annuler_operation",
    "lire_pages",
    "fermer_pages",
    "transformer_pages",
    "etat_historique",
    "annuler_derniere_action",
    "etat_listes",
    "arbre_listes",
    "bilan_listes",
    "creer_liste",
    "renommer_liste",
    "modifier_liste",
    "dupliquer_liste",
    "infos_suppression",
    "supprimer_liste",
    "destinations_liste",
    "deplacer_liste",
    "decaler_liste",
    "place_depot_liste",
    "deposer_liste",
    "infos_conversion",
    "convertir_en_lecture",
    "ajouter_livres_liste",
    "depot_livres_possible",
    "retirer_livres_liste",
    "decaler_livres_liste",
    "deplacer_livres_liste",
    "deplacer_groupes_liste",
    "decaler_groupe_liste",
    "deplacer_piles_liste",
    "decaler_pile_liste",
    "groupes_vue",
    "catalogue_criteres",
    "nouveau_critere",
    "lire_criteres",
    "apercu_criteres",
    "enregistrer_criteres",
    "analyser_cbl",
    "importer_cbl",
    "exporter_cbl",
    "jauges_listes",
    "rangs_vue",
    "etat_manquants",
    "verifier_manquants",
    "arreter_manquants",
    "sonder_livre",
    "proposer_fichier",
    "chercher_manquants",
    "appliquer_relocalisations",
    "preparer_retrait",
    "retirer_livres",
    "infos_diagnostic",
    "texte_diagnostic",
    "configuration_biblio",
    "relire_bibliotheque",
    "rapport_livres",
    "diagnostic_memoire",
    "lire_plantage",
    "acquitter_plantage",
    "noter_erreur_js",
];

/// Commandes qui écrivent dans les fichiers de la bibliothèque : 403.
pub const ECRITURE_BIBLIOTHEQUE: &[&str] =
    &["ecrire_infos_fichiers", "lancer_ecriture_infos", "convertir_cbr_cbz", "renommer_deplacer"];

/// Commandes qui écrivent dans la bibliothèque, ou qui ne servent qu'à cela (section 11.5). Refusées quand la
/// base commune est en lecture seule pour le compte.
pub const REFUSEES_COMMUNE: &[&str] = &[
    "configurer_premier_demarrage",
    "ajouter_dossier",
    "retirer_dossier",
    "lancer_scan",
    "proposer_fichier",
    "chercher_manquants",
    "appliquer_relocalisations",
    "preparer_retrait",
    "retirer_livres",
    "appliquer_modifications",
    "creer_liste",
    "renommer_liste",
    "modifier_liste",
    "dupliquer_liste",
    "supprimer_liste",
    "deplacer_liste",
    "decaler_liste",
    "deposer_liste",
    "convertir_en_lecture",
    "ajouter_livres_liste",
    "retirer_livres_liste",
    "decaler_livres_liste",
    "deplacer_livres_liste",
    "deplacer_groupes_liste",
    "decaler_groupe_liste",
    "deplacer_piles_liste",
    "decaler_pile_liste",
    "importer_cbl",
    "enregistrer_criteres",
    "lire_criteres",
    "apercu_criteres",
];

/// Base commune : commandes qui écrivent (`ecrit: true`), mais seulement dans le profil du compte ou dans son
/// dossier d'extraction. Une commande qui écrit et n'est pas ici est refusée (un test exige qu'elle soit classée).
pub const ECRIVENT_DANS_LE_COMPTE: &[&str] = &[
    "lister_themes",
    "importer_theme",
    "supprimer_theme",
    "reinitialiser_themes_livres",
    "enregistrer_preferences_vue",
    "enregistrer_reglages_analyse",
    "enregistrer_reglages_edition",
    "ouvrir_bibliotheque",
    "lancer_scan_auto",
    "enregistrer_avancement",
    "fermer_livre",
    "marquer_lecture",
    "annuler_derniere_action",
    "ajouter_recent",
    "retirer_recent",
    "vider_recents",
    "extraire_pages",
    "exporter_cbl",
    "sonder_livre",
    "acquitter_plantage",
    "noter_erreur_js",
];

/// Pendant la copie de la base personnelle, ces commandes attendent aussi : elles y écrivent.
const ECRIVENT_DANS_LA_BASE: &[&str] = &["annuler_derniere_action", "marquer_lecture", "verifier_manquants"];

/// Base commune : relit les dossiers, sans rien enregistrer ; administrateurs seulement.
const VERIFICATION_COMMUNE: &str = "verifier_manquants";

/// Commandes utilisables sans bibliothèque ouverte (base commune arrêtée, retirée ou fermée au compte).
const SANS_BIBLIOTHEQUE: &[&str] = &[
    "infos",
    "lister_themes",
    "charger_theme",
    "importer_theme",
    "exporter_theme",
    "supprimer_theme",
    "reinitialiser_themes_livres",
    "lire_preferences_vue",
    "enregistrer_preferences_vue",
    "lire_reglages_analyse",
    "enregistrer_reglages_analyse",
    "lire_reglages_edition",
    "enregistrer_reglages_edition",
    "etat_base",
    "reessayer_base",
    "etat_operation",
    "annuler_operation",
    "etat_historique",
    "arreter_scan",
    "arreter_manquants",
    "infos_diagnostic",
    "texte_diagnostic",
    "configuration_biblio",
    "lire_plantage",
    "acquitter_plantage",
    "noter_erreur_js",
];

/// Commandes de comptes et de jetons (session web seulement).
pub const COMMANDES_COMPTES: &[&str] = &[
    "comptes_lister",
    "compte_creer",
    "compte_supprimer",
    "compte_changer_mot_de_passe",
    "compte_definir_dossiers",
    "jetons_lister",
    "jeton_creer",
    "jeton_supprimer",
];

/// Noms de `commandes.txt`.
pub fn noms_application() -> impl Iterator<Item = &'static str> {
    COMMANDES_TXT.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#'))
}

/// Descripteur d'une commande que le serveur accepte d'exécuter.
pub fn autorisee(nom: &str) -> Option<&'static Descripteur> {
    registre::chercher(nom).filter(|d| AUTORISEES.contains(&d.nom) && !d.local)
}

/// Réponse de `capacites`.
pub fn capacites(profil: &Profil, utilisateur: &Utilisateur, base: &BaseCommune, service: &ServiceScripts) -> Value {
    let (scripts_actifs, scripts) = scripts::capacites(service, utilisateur, profil);
    let bac = &profil.bac;
    let mut familles: Vec<&str> = AUTORISEES.iter().filter_map(|n| autorisee(n)).map(|d| d.famille).collect();
    familles.sort_unstable();
    familles.dedup();
    let ouverte = |n: &str| autorisee(n).is_some() || (scripts_actifs && scripts::COMMANDES.contains(&n));
    let indisponibles: Vec<&str> = noms_application().filter(|n| !ouverte(n)).collect();
    json!({
        "cible": "docker",
        "version": env!("CARGO_PKG_VERSION"),
        "utilisateur": utilisateur,
        "ecritureBibliotheque": false,
        "scriptsActifs": scripts_actifs,
        "scripts": scripts,
        "racines": bac.racines(),
        "familles": familles,
        "indisponibles": indisponibles,
        "base": base.capacites(profil),
    })
}

/// `lister_repertoire` : contenu d'un dossier des racines ; sans chemin, les racines.
pub fn lister_repertoire(bac: &Bac, args: &Value) -> Result<Value, Erreur> {
    let racines = bac.racines();
    let saisie = match args.get("chemin") {
        None | Some(Value::Null) => None,
        Some(Value::String(s)) if s.trim().is_empty() => None,
        Some(Value::String(s)) => Some(s),
        Some(_) => return Err(Erreur::invalide("arguments invalides : « chemin » (texte) attendu")),
    };
    let Some(saisie) = saisie else {
        return Ok(json!({ "chemin": null, "parent": null, "racines": racines, "entrees": [] }));
    };
    let dossier = bac.verifier(saisie, Mode::Lecture)?;
    let lecture = std::fs::read_dir(&dossier).map_err(|e| Erreur::invalide(format!("dossier illisible : {e}")))?;
    let mut entrees = Vec::new();
    for e in lecture.flatten() {
        let Ok(nom) = e.file_name().into_string() else { continue };
        if nom.starts_with('.') {
            continue;
        }
        let chemin = e.path();
        // Un lien qui sort des racines n'est pas montré.
        if e.file_type().is_ok_and(|t| t.is_symlink())
            && chemin.to_str().is_none_or(|c| bac.verifier(c, Mode::Lecture).is_err())
        {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&chemin) else { continue };
        let taille = meta.is_file().then_some(meta.len());
        let cle = nom.to_lowercase();
        entrees.push((meta.is_dir(), cle, json!({ "nom": nom, "dossier": meta.is_dir(), "taille": taille })));
    }
    // Dossiers d'abord, puis par nom.
    entrees.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    let parent = dossier.parent().and_then(|p| p.to_str()).filter(|p| bac.verifier(p, Mode::Lecture).is_ok());
    Ok(json!({
        "chemin": dossier.to_str(),
        "parent": parent,
        "racines": racines,
        "entrees": entrees.into_iter().map(|e| e.2).collect::<Vec<_>>(),
    }))
}

fn objet<'a>(v: &'a mut Value, nom: &str) -> Result<&'a mut Map<String, Value>, Erreur> {
    v.as_object_mut().ok_or_else(|| Erreur::invalide(format!("arguments invalides : « {nom} » doit être un objet")))
}

fn champ<'a>(m: &'a mut Map<String, Value>, nom: &str) -> Result<&'a mut Value, Erreur> {
    m.get_mut(nom).ok_or_else(|| Erreur::invalide(format!("arguments invalides : « {nom} » manquant")))
}

fn texte(m: &Map<String, Value>, nom: &str) -> Result<String, Erreur> {
    m.get(nom)
        .and_then(Value::as_str)
        .map(str::to_string)
        .ok_or_else(|| Erreur::invalide(format!("arguments invalides : « {nom} » (texte) manquant")))
}

/// Remplace le chemin `m[nom]` par sa forme canonique vérifiée.
fn verifier_chemin(bac: &Bac, m: &mut Map<String, Value>, nom: &str, mode: Mode) -> Result<(), Erreur> {
    let saisie = texte(m, nom)?;
    let sur = bac.verifier_texte(&saisie, mode)?;
    m.insert(nom.to_string(), Value::String(sur));
    Ok(())
}

fn livre_refuse() -> Erreur {
    Erreur::refus("Livre refusé : il n'est pas dans un dossier autorisé.")
}

/// Le livre `id` ne doit pas être masqué ; son fichier (s'il est connu et en a un) doit être dans les
/// dossiers du compte.
pub fn verifier_livre(profil: &Profil, id: &str) -> Result<(), Erreur> {
    let bac = &profil.bac;
    if profil.services.biblio.est_masque(id) {
        return Err(livre_refuse());
    }
    // Base commune : fichier cherché sur le disque d'après la table de correspondance.
    match profil.services.biblio.etat_fichier(id) {
        None | Some(EtatChemin::Present) => {}
        Some(EtatChemin::Absent) => {
            return Err(Erreur::nouvelle(404, "Le fichier de ce livre est introuvable sur le serveur."));
        }
        Some(EtatChemin::Inconnu) => {
            return Err(base_commune::injoignable("Le disque de ce livre ne répond pas."));
        }
        Some(EtatChemin::SansCorrespondance) => return Err(livre_refuse()),
    }
    match profil.services.biblio.livre(id).and_then(|l| l.file) {
        Some(f) if !f.trim().is_empty() => bac.verifier_livre(&f).map(drop),
        _ => Ok(()),
    }
}

/// Comme [`verifier_livre`], pour une couverture : un livre visible de la base commune dont le fichier ne
/// peut pas être lu n'a pas de couverture (404).
pub fn verifier_couverture(profil: &Profil, id: &str) -> Result<(), Erreur> {
    let biblio = &profil.services.biblio;
    verifier_livre(profil, id).map_err(|e| {
        if biblio.commune().is_some() && !biblio.est_masque(id) {
            Erreur::nouvelle(404, "Aucune couverture.")
        } else {
            e
        }
    })
}

/// Refuse, où qu'il soit dans les arguments, l'identifiant d'un livre masqué. Les commandes partent
/// déjà d'une vue sans ces livres ; ce contrôle vaut pour toutes, sans rien savoir d'elles.
pub(crate) fn refuser_masques(profil: &Profil, v: &Value) -> Result<(), Erreur> {
    match v {
        Value::String(s) if profil.services.biblio.est_masque(s) => Err(livre_refuse()),
        Value::Array(l) => l.iter().try_for_each(|x| refuser_masques(profil, x)),
        Value::Object(m) => m.values().try_for_each(|x| refuser_masques(profil, x)),
        _ => Ok(()),
    }
}

/// Vérifie et réécrit les arguments avant l'appel.
fn preparer(profil: &Profil, d: &Descripteur, args: Value) -> Result<Value, Erreur> {
    let bac = &profil.bac;
    let mut args = registre::normaliser_arguments(args);
    refuser_masques(profil, &args)?;
    let m = objet(&mut args, "arguments")?;

    // `exporter_cbl` ajoute l'extension lui-même : elle est ajoutée ici pour vérifier le vrai nom.
    if d.nom == "exporter_cbl" {
        let mut c = crate::bac::nettoyer(&texte(m, "chemin")?).to_string();
        if !std::path::Path::new(&c).extension().is_some_and(|e| e.eq_ignore_ascii_case("cbl")) {
            c.push_str(".cbl");
        }
        // Fichier temporaire de l'écriture atomique, à côté : pas un lien vers l'extérieur.
        if let Some((dossier, nom)) = c.rsplit_once('/') {
            bac.verifier(&format!("{dossier}/.{nom}.comicrust-tmp"), Mode::Ecriture)?;
        }
        m.insert("chemin".into(), Value::String(c));
    }

    for a in d.chemins {
        let mode = match a.mode {
            ModeChemin::Lecture => Mode::Lecture,
            ModeChemin::Ecriture => Mode::Ecriture,
        };
        verifier_chemin(bac, m, a.nom, mode)?;
    }

    // Chemins que le registre ne déclare pas (dans des structures) et contrôles propres au serveur.
    match d.nom {
        "ouvrir_fichier" | "extraire_pages" => {
            let nom = if d.nom == "ouvrir_fichier" { "chemin" } else { "fichier" };
            let chemin = std::path::PathBuf::from(texte(m, nom)?);
            let image = chemin.extension().is_some_and(|e| {
                ["jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "avif", "jxl", "heic", "heif", "jp2"]
                    .iter()
                    .any(|x| e.eq_ignore_ascii_case(x))
            });
            if chemin.is_dir() {
                bac.verifier_contenu(&chemin)?;
            } else if let Some(parent) = chemin.parent().filter(|_| image) {
                // Une image seule ouvre son dossier.
                bac.verifier_contenu(parent)?;
            }
        }
        "ajouter_recent" => verifier_chemin(bac, m, "chemin", Mode::Lecture)?,
        "ajouter_dossier" if !bac.perimetre().est_partage(std::path::Path::new(&texte(m, "chemin")?)) => {
            return Err(Erreur::refus("Dossier refusé : il n'est pas partagé avec ce compte."));
        }
        "ouvrir_livre" | "lire_pages" => verifier_livre(profil, &texte(m, "id")?)?,
        // Dit si le fichier existe : contrôlé pour un compte limité à certains dossiers.
        // Base commune : la commande donne elle-même l'état du fichier.
        "sonder_livre" if profil.services.biblio.commune().is_some() => {
            if profil.services.biblio.etat_fichier(&texte(m, "id")?) == Some(EtatChemin::SansCorrespondance) {
                return Err(livre_refuse());
            }
        }
        "sonder_livre" if bac.perimetre().est_restreint() => verifier_livre(profil, &texte(m, "id")?)?,
        "configurer_premier_demarrage" => {
            let choix = objet(champ(m, "choix")?, "choix")?;
            let autonome = choix.get("mode").and_then(Value::as_str) == Some("autonome");
            if !autonome || !choix.get("cheminIni").is_none_or(Value::is_null) {
                // Liaison à ComicRack : absente de la version Docker.
                return Err(Erreur::indisponible());
            }
            m.insert("choix".into(), json!({ "mode": "autonome" }));
        }
        "appliquer_modifications" => {
            let demande = objet(champ(m, "demande")?, "demande")?;
            if !matches!(demande.get("ecrireDansFichier"), None | Some(Value::Bool(false))) {
                return Err(Erreur::refus(
                    "La bibliothèque est en lecture seule : écriture dans les fichiers refusée.",
                ));
            }
            if demande.get("pages").is_some_and(|p| !p.is_null()) {
                // Les pages ne se modifient que pour un livre : son fichier est lu.
                let ids = demande.get("ids").and_then(Value::as_array).into_iter().flatten();
                for id in ids.filter_map(Value::as_str).take(2) {
                    verifier_livre(profil, id)?;
                }
            }
        }
        "appliquer_relocalisations" => {
            let demandes = champ(m, "demandes")?
                .as_array_mut()
                .ok_or_else(|| Erreur::invalide("arguments invalides : « demandes » doit être une liste"))?;
            for x in demandes {
                verifier_chemin(bac, objet(x, "demandes")?, "nouveau", Mode::Lecture)?;
            }
        }
        "enregistrer_reglages_edition" => {
            // Réglages sans objet ici (ComicRack, renommage, écriture) : jamais enregistrés.
            let r = objet(champ(m, "reglages")?, "reglages")?;
            r.remove("ecritureComicrack");
            r.remove("dossierCible");
            r.remove("ecrireDansFichier");
        }
        _ => {}
    }
    Ok(args)
}

/// `exporter_cbl` remplace un fichier existant : le nom est réservé d'abord, sans jamais écraser
/// (un administrateur voit l'extraction de tous). La réservation est retirée si la commande échoue.
fn exporter_sans_ecraser(chemin: &str, exporter: impl FnOnce() -> Result<Value, Erreur>) -> Result<Value, Erreur> {
    match std::fs::OpenOptions::new().write(true).create_new(true).open(chemin) {
        Ok(_) => exporter().inspect_err(|_| {
            let _ = std::fs::remove_file(chemin);
        }),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            Err(Erreur::nouvelle(409, "Ce fichier existe déjà : choisissez un autre nom."))
        }
        Err(e) => Err(Erreur::interne(format!("fichier impossible à créer : {e}"))),
    }
}

/// Arguments de `extraire_pages`, comme dans le registre.
#[derive(Deserialize)]
struct Extraction {
    fichier: String,
    images: Vec<usize>,
    dossier: String,
}

/// `extraire_pages` : ici, les pages vont dans un sous-dossier au nom du livre.
fn extraire_par_livre(profil: &Profil, magasin: &Magasin, args: Value) -> Result<Value, Erreur> {
    let a: Extraction = serde_json::from_value(args)
        .map_err(|e| Erreur::invalide(format!("arguments invalides pour extraire_pages : {e}")))?;
    // Ni la racine d'extraction ni l'espace d'un compte ne sont le dossier d'un livre du même nom.
    let mut reserves = Vec::new();
    for r in profil.bac.racines().into_iter().filter(|r| r.ecriture) {
        let racine = PathBuf::from(r.chemin);
        // Un administrateur voit toute la racine, donc les espaces des comptes ; un autre n'a que le sien.
        if !profil.bac.perimetre().est_restreint() {
            reserves.extend(magasin.sous_dossiers_extraction().iter().map(|n| racine.join(n)));
        }
        reserves.push(racine);
    }
    let perimetre = profil.services.biblio.perimetre();
    let rapport = extraction::extraire_par_livre(perimetre, &a.fichier, &a.images, Path::new(&a.dossier), &reserves)
        .map_err(erreur_de_commande)?;
    serde_json::to_value(rapport).map_err(|e| Erreur::interne(e.to_string()))
}

/// Ce qu'une commande peut faire selon la bibliothèque du compte. `Ok(Some(_))` : réponse toute faite.
fn selon_la_bibliotheque(profil: &Profil, serveur: &Serveur, d: &Descripteur) -> Result<Option<Value>, Erreur> {
    let ouvre = ["ouvrir_bibliotheque", "relire_bibliotheque"].contains(&d.nom);
    let independante = SANS_BIBLIOTHEQUE.contains(&d.nom);
    match &*profil.source() {
        Source::Personnelle => {
            let ecrit = REFUSEES_COMMUNE.contains(&d.nom) || ECRIVENT_DANS_LA_BASE.contains(&d.nom);
            if ecrit && serveur.base.copie_personnelle(profil.dossier()) {
                return Err(Erreur::nouvelle(
                    409,
                    "Migration en cours : la bibliothèque personnelle ne se modifie pas pendant la copie.",
                ));
            }
            Ok(None)
        }
        Source::AChoisir if ouvre => {
            let e = EtatBiblio {
                mode: reglages::Mode::Autonome,
                nb_livres: 0,
                premier_demarrage: true,
                source: SourceBase::Sqlite,
                base_absente: None,
            };
            serde_json::to_value(e).map(Some).map_err(|e| Erreur::interne(e.to_string()))
        }
        Source::AChoisir => Ok(None),
        Source::Fermee(_) if independante => Ok(None),
        Source::Fermee(motif) => Err(Erreur::refus(motif.clone())),
        Source::Commune { source, .. } => {
            let biblio = &profil.services.biblio;
            let admin = !profil.bac.perimetre().est_restreint();
            let modifiable = source.modifiable(admin);
            // Base de ComicRack en écriture : les fiches, et rien d'autre.
            let fiches = d.nom == "appliquer_modifications" && source.fiches_modifiables(admin);
            let modifie = REFUSEES_COMMUNE.contains(&d.nom);
            let permise = if d.nom == "configurer_premier_demarrage" {
                false
            } else if modifiable || fiches {
                true
            } else if d.nom == VERIFICATION_COMMUNE {
                admin
            } else {
                !modifie && (!d.ecrit || ECRIVENT_DANS_LE_COMPTE.contains(&d.nom))
            };
            if !permise {
                return Err(Erreur::refus(base_commune::refus_commune(source, admin).unwrap_or(LECTURE_SEULE)));
            }
            // Un essai récent a échoué : ni attente, ni nouvel essai ici.
            if (d.nom == "relire_bibliotheque" || modifie) && biblio.motif_hors_ligne().is_some() {
                return Err(base_commune::injoignable(motif_hors_ligne(profil)));
            }
            if ouvre && !biblio.est_chargee() {
                return match biblio.reprendre() {
                    Ok(_) => Ok(None),
                    Err(m) if source.etat().echec.is_some() || m == CHARGEMENTS_EN_COURS => {
                        Err(base_commune::injoignable(m))
                    }
                    Err(m) => Err(Erreur::interne(m)),
                };
            }
            if !independante && !biblio.est_chargee() {
                return Err(base_commune::injoignable(motif_hors_ligne(profil)));
            }
            Ok(None)
        }
    }
}

/// Pourquoi la base commune ne répond pas (détail pour un administrateur seulement).
fn motif_hors_ligne(profil: &Profil) -> String {
    profil.services.biblio.etat_base().message.unwrap_or_else(|| INJOIGNABLE.into())
}

/// Exécute une commande de l'application (bloquant).
pub fn executer(profil: &Profil, serveur: &Serveur, nom: &str, args: Value) -> Result<Value, Erreur> {
    if ECRITURE_BIBLIOTHEQUE.contains(&nom) {
        return Err(Erreur::refus("La bibliothèque est en lecture seule : cette action modifie ses fichiers."));
    }
    let Some(d) = autorisee(nom) else {
        return Err(if noms_application().any(|n| n == nom) {
            Erreur::indisponible()
        } else {
            Erreur::nouvelle(404, format!("Commande inconnue : {nom}"))
        });
    };
    if let Some(reponse) = selon_la_bibliotheque(profil, serveur, d)? {
        return Ok(reponse);
    }
    let args = preparer(profil, d, args)?;
    if d.nom == "lancer_scan_auto" && analyses::deja_en_cours(&serveur.profils, profil) {
        return Ok(Value::Bool(false));
    }
    // L'analyse automatique cède la place ; elle ne reprend pas tant que la commande n'est pas finie.
    let _analyse = analyses::ceder(&serveur.profils, profil, d.nom)?;
    if d.nom == "exporter_cbl" {
        let chemin = args.get("chemin").and_then(Value::as_str).unwrap_or_default().to_string();
        return exporter_sans_ecraser(&chemin, || appeler(d, profil, args));
    }
    if d.nom == "extraire_pages" {
        return extraire_par_livre(profil, &serveur.magasin, args);
    }
    if d.nom == "configurer_premier_demarrage" && !matches!(*profil.source(), Source::Personnelle) {
        // La base commune qu'utilisait ce compte a été retirée : il choisit sa bibliothèque personnelle.
        let r = appeler(d, profil, args)?;
        serveur.base.noter_personnelle(profil.dossier())?;
        profil.devenir_personnelle();
        return Ok(r);
    }
    let r = appeler(d, profil, args);
    if let Source::Commune { source, .. } = &*profil.source() {
        if REFUSEES_COMMUNE.contains(&d.nom) || d.nom == "annuler_derniere_action" {
            // Listes, dossiers, retraits : les autres comptes interrogent la base sans attendre.
            source.noter_ecriture();
        }
    }
    r
}

pub(crate) fn appeler(d: &Descripteur, profil: &Profil, args: Value) -> Result<Value, Erreur> {
    d.appeler(&profil.services, &profil.emetteur, args).map_err(erreur_de_commande)
}

fn erreur_de_commande(message: String) -> Erreur {
    let statut = if message.starts_with("arguments invalides") {
        400
    } else if occupation::est_occupation(&message) {
        409
    } else {
        500
    };
    Erreur::nouvelle(statut, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Commandes volontairement absentes du serveur.
    const ABSENTES: &[&str] = &[
        "reveler_dossier_themes",
        "ouvrir_dossier_fichier",
        "classer_chemin",
        "ouvrir_rapport_plantage",
        "test_connexion_mysql",
        "lire_connexions_mysql",
        "configurer_mysql",
    ];

    #[test]
    fn chaque_commande_du_registre_est_classee() {
        for d in registre::registre() {
            let classes = [
                AUTORISEES.contains(&d.nom),
                ECRITURE_BIBLIOTHEQUE.contains(&d.nom),
                ABSENTES.contains(&d.nom) || ["maj", "scripts", "traduction", "transfert"].contains(&d.famille),
            ];
            assert_eq!(classes.iter().filter(|c| **c).count(), 1, "commande à classer : {}", d.nom);
        }
        for nom in AUTORISEES {
            assert!(autorisee(nom).is_some(), "{nom} : inconnue ou locale");
            assert!(noms_application().any(|n| n == *nom), "{nom} absente de commandes.txt");
        }
    }

    /// Une commande qui écrit est classée « base » (refusée sur la base commune) ou « compte ».
    #[test]
    fn chaque_ecriture_est_classee_pour_la_base_commune() {
        for d in AUTORISEES.iter().filter_map(|n| autorisee(n)).filter(|d| d.ecrit) {
            let classes = [
                REFUSEES_COMMUNE.contains(&d.nom),
                ECRIVENT_DANS_LE_COMPTE.contains(&d.nom),
                d.nom == VERIFICATION_COMMUNE,
            ];
            assert_eq!(classes.iter().filter(|c| **c).count(), 1, "commande à classer : {}", d.nom);
        }
        for n in REFUSEES_COMMUNE.iter().chain(ECRIVENT_DANS_LE_COMPTE).chain(SANS_BIBLIOTHEQUE) {
            assert!(autorisee(n).is_some(), "{n} : inconnue");
        }
    }

    #[test]
    fn un_argument_qui_ressemble_a_un_chemin_est_declare_ou_traite() {
        // Traités par `preparer`, ou simple comparaison de texte (aucun accès au disque).
        let traites = [("ajouter_recent", "chemin"), ("retirer_recent", "chemin"), ("retirer_dossier", "chemin")];
        for nom in AUTORISEES {
            let d = autorisee(nom).unwrap();
            for a in d.arguments {
                if ["chemin", "dossier", "fichier"].iter().any(|m| a.contains(m)) {
                    let declare = d.chemins.iter().any(|c| c.nom == *a);
                    assert!(declare || traites.contains(&(*nom, *a)), "{nom}.{a} : chemin non vérifié");
                }
            }
        }
    }
}
