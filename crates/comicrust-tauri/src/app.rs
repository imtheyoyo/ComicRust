//! Application Tauri : fenêtre et commandes IPC. Les commandes sont **fines** : elles
//! appellent `comicrust-core` (ou les modules portables de ce crate) et renvoient du JSON ;
//! aucune règle métier côté front.

use crate::biblio::{
    self, Biblio, ChoixPremierDemarrage, EtatBiblio, LivreDetail, PageLivres, PagePiles, RequeteLivres,
};
use crate::cmd_fenetre::{self, EtatFenetre};
use crate::edition::{
    self, BilanOperation, ChampFiche, ChampModifie, DemandeModification, DemandeRenommage, Edition, ErreurChamp,
    EtatOperation, EvenementEdition, FicheEdition, LancementOperation, ModeleNom, Proposition, ResultatRenommage,
};
use crate::lecteur::{self, Lecteur, LivreOuvert, ReponsePage};
use crate::listes::{
    ArbreListes, Combinaison, DemandeCreation, Destination, EtatListes, GroupeVue, InfosConversion, InfosSuppression,
    PlaceDepot, ResultatListes,
};
use crate::listes_cbl::{ExportCbl, ImportCbl, RapportCbl};
use crate::listes_criteres::{self, Apercu, CatalogueCriteres, Critere, CriteresListe, EditeurListe};
use crate::maj::{self, EtatMaj, Maj};
use crate::manquants::Manquants;
use crate::pages_livre::{OperationPages, PageLivre, PagesLivre};
use crate::reglages::{self, PreferencesVue, ReglagesEdition, ReglagesEditionComplets};
use crate::scripts::apercu::{Apercu as ApercuScript, Bilan as BilanScript};
use crate::scripts::{self, ConfigScripts, EtatScripts, Scripts};
use crate::scripts_maj::{BilanScripts, MajScripts, VerifScripts};
use crate::surveillance::{self, EtatBase, Surveillance};
use crate::transfert::{ApercuTransfert, DemandeTransfert, ResumeTransfert, Transfert};
use crate::{couvertures, fenetre, infos_application, plantage, portable, themes, InfosApplication};
use comicrust_core::scripting::Hook;
use serde_json::{Map, Value};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Emitter, Manager};

/// Dossier `data\` portable, résolu une fois au démarrage et gardé dans l'état Tauri.
pub(crate) struct DossierData(pub(crate) PathBuf);

/// Version, dossier `data\` portable et dossiers dérivés.
#[tauri::command]
fn infos(data: tauri::State<'_, DossierData>) -> InfosApplication {
    infos_application(&data.0)
}

/// Thèmes disponibles dans `data\themes` (les thèmes livrés manquants sont recopiés d'abord,
/// pour qu'un fichier supprimé par erreur revienne).
#[tauri::command(async)]
fn lister_themes(data: tauri::State<'_, DossierData>) -> Result<Vec<themes::ThemeInfo>, String> {
    let dossier = portable::dossier_themes(&data.0);
    themes::installer_themes_livres(&dossier).map_err(|e| e.to_string())?;
    themes::lister_themes(&dossier).map_err(|e| e.to_string())
}

/// CSS assaini d'un thème et ses avertissements (le front injecte le CSS dans la page).
#[tauri::command(async)]
fn charger_theme(data: tauri::State<'_, DossierData>, id: String) -> Result<themes::ThemeCharge, String> {
    themes::charger_theme(&portable::dossier_themes(&data.0), &id).map_err(|e| e.to_string())
}

/// Importe un thème (CSS validé et assaini) sous un identifiant libre ; n'écrase jamais un fichier.
#[tauri::command(async)]
fn importer_theme(data: tauri::State<'_, DossierData>, nom: String, css: String) -> Result<themes::ThemeInfo, String> {
    themes::importer_theme(&portable::dossier_themes(&data.0), &nom, &css).map_err(|e| e.to_string())
}

/// CSS assaini d'un thème, avec un en-tête de commentaire, pour l'exporter.
#[tauri::command(async)]
fn exporter_theme(data: tauri::State<'_, DossierData>, id: String) -> Result<String, String> {
    themes::exporter_theme(&portable::dossier_themes(&data.0), &id).map_err(|e| e.to_string())
}

/// Supprime un thème (refusé pour un thème livré).
#[tauri::command(async)]
fn supprimer_theme(data: tauri::State<'_, DossierData>, id: String) -> Result<(), String> {
    themes::supprimer_theme(&portable::dossier_themes(&data.0), &id).map_err(|e| e.to_string())
}

/// Recopie les thèmes livrés ; un fichier différent est conservé en `<id>.css.avant`.
#[tauri::command(async)]
fn reinitialiser_themes_livres(data: tauri::State<'_, DossierData>) -> Result<Vec<String>, String> {
    themes::reinitialiser_themes_livres(&portable::dossier_themes(&data.0)).map_err(|e| e.to_string())
}

/// Ouvre `data\themes` dans l'explorateur de fichiers.
#[tauri::command(async)]
fn reveler_dossier_themes(data: tauri::State<'_, DossierData>) -> Result<(), String> {
    themes::reveler_dossier(&portable::dossier_themes(&data.0))
}

/// Préférences d'affichage mémorisées dans `data\comicrust-tauri.json` (section `vue`).
#[tauri::command(async)]
fn lire_preferences_vue(data: tauri::State<'_, DossierData>) -> Result<PreferencesVue, String> {
    reglages::lire_preferences_vue(&data.0)
}

/// Fusionne les champs fournis dans la section `vue` (écriture atomique) ; renvoie l'ensemble à
/// jour. Les valeurs inconnues sont ignorées.
#[tauri::command(async)]
fn enregistrer_preferences_vue(
    data: tauri::State<'_, DossierData>,
    preferences: PreferencesVue,
) -> Result<PreferencesVue, String> {
    reglages::enregistrer_preferences_vue(&data.0, preferences)
}

// ───────────────────────────── Bibliothèque ─────────────────────────────
// Contrat : docs/tauri/ipc-bibliotheque.md. Les commandes `async` s'exécutent hors du fil
// principal (ouverture MySQL, lecture de fichiers : ne jamais figer la fenêtre).

/// Ouvre la bibliothèque choisie (ou signale le premier démarrage).
#[tauri::command(async)]
fn ouvrir_bibliotheque(
    biblio: tauri::State<'_, Biblio>,
    scripts: tauri::State<'_, Scripts>,
) -> Result<EtatBiblio, String> {
    let etat = biblio.reprendre()?;
    if !etat.premier_demarrage {
        // Automatismes `Startup` des scripts (une fois par session, s'ils sont activés).
        scripts.bibliotheque_ouverte();
    }
    Ok(etat)
}

/// Enregistre le choix du premier démarrage (autonome ou lié à ComicRack) et ouvre la base.
#[tauri::command(async)]
fn configurer_premier_demarrage(
    biblio: tauri::State<'_, Biblio>,
    scripts: tauri::State<'_, Scripts>,
    choix: ChoixPremierDemarrage,
) -> Result<EtatBiblio, String> {
    let etat = biblio.configurer(&choix)?;
    scripts.bibliotheque_ouverte();
    Ok(etat)
}

/// Teste une connexion MySQL saisie (mot de passe jamais renvoyé ni inclus dans les erreurs).
#[tauri::command(async)]
fn test_connexion_mysql(
    data: tauri::State<'_, DossierData>,
    cible: crate::connexion::CibleTest,
    parametres: crate::connexion::ParametresMysql,
) -> Result<crate::connexion::ResultatTest, String> {
    crate::connexion::tester(&data.0, cible, &parametres)
}

/// Connexions MySQL enregistrées, sans mot de passe (« défini oui / non » seulement).
#[tauri::command(async)]
fn lire_connexions_mysql(data: tauri::State<'_, DossierData>) -> Result<crate::connexion::ConnexionsMysql, String> {
    crate::connexion::lire_connexions(&data.0)
}

/// Premier démarrage avec MySQL : base de ComicRust (SQLite ou MySQL) ou base ComicRack saisie.
#[tauri::command(async)]
fn configurer_mysql(
    biblio: tauri::State<'_, Biblio>,
    scripts: tauri::State<'_, Scripts>,
    choix: crate::connexion::ChoixMysql,
) -> Result<EtatBiblio, String> {
    let etat = biblio.configurer_mysql(&choix)?;
    scripts.bibliotheque_ouverte();
    Ok(etat)
}

/// Une fenêtre de la liste (recherche, tri et regroupement faits ici).
#[tauri::command(async)]
fn lister_livres(biblio: tauri::State<'_, Biblio>, requete: RequeteLivres) -> Result<PageLivres, String> {
    biblio.lister(&requete)
}

/// Piles de la vue empilée par série (même requête que `lister_livres`).
#[tauri::command(async)]
fn lister_piles(biblio: tauri::State<'_, Biblio>, requete: RequeteLivres) -> Result<PagePiles, String> {
    biblio.lister_piles(&requete)
}

/// Fiche complète d'un livre.
#[tauri::command(async)]
fn detail_livre(
    biblio: tauri::State<'_, Biblio>,
    lecteur: tauri::State<'_, Lecteur>,
    id: String,
) -> Result<LivreDetail, String> {
    let mut d = biblio.detail(&id)?;
    // La lecture faite dans ComicRust prime quand elle est plus avancée (parité avec egui).
    lecteur.completer_detail(&mut d);
    Ok(d)
}

/// Dossiers de BD surveillés.
#[tauri::command(async)]
fn lister_dossiers(biblio: tauri::State<'_, Biblio>) -> Result<Vec<String>, String> {
    biblio.dossiers()
}

/// Ajoute un dossier surveillé ; renvoie la liste à jour.
#[tauri::command(async)]
fn ajouter_dossier(biblio: tauri::State<'_, Biblio>, chemin: String) -> Result<Vec<String>, String> {
    biblio.ajouter_dossier(&chemin)
}

/// Retire un dossier surveillé ; renvoie la liste à jour.
#[tauri::command(async)]
fn retirer_dossier(biblio: tauri::State<'_, Biblio>, chemin: String) -> Result<Vec<String>, String> {
    biblio.retirer_dossier(&chemin)
}

/// Lance l'analyse des dossiers et rend la main ; la suite arrive par les événements
/// `scan-progression`, `scan-termine` et `scan-erreur`.
#[tauri::command(async)]
fn lancer_scan(
    app: tauri::AppHandle,
    biblio: tauri::State<'_, Biblio>,
    scripts: tauri::State<'_, Scripts>,
) -> Result<(), String> {
    let (bib, sc) = (biblio.inner().clone(), scripts.inner().clone());
    biblio.lancer_scan(Arc::new(move |evenement| {
        let (nom, charge) = evenement.pour_le_front();
        let _ = app.emit(nom, charge);
        // Analyse qui a ajouté des livres : automatismes `NewBooks` des scripts.
        if let biblio::EvenementScan::Termine { ajoutes, .. } = &evenement {
            let ids = bib.prendre_ajoutes();
            if *ajoutes > 0 && !ids.is_empty() {
                sc.declencher(Hook::NewBooks, ids);
            }
        }
    }))
}

// ───────────────────────────── Surveillance de la base ─────────────────────────────
// Contrat : docs/tauri/ipc-surveillance.md. Le fil de sondage est démarré dans `setup`.

/// État de la connexion à la base (en ligne / hors ligne), pour l'affichage initial.
#[tauri::command(async)]
fn etat_base(biblio: tauri::State<'_, Biblio>) -> EtatBase {
    biblio.etat_base()
}

/// Bouton « Réessayer » : sondage immédiat de la base ; renvoie l'état à jour.
#[tauri::command(async)]
fn reessayer_base(surveillance: tauri::State<'_, Surveillance>) -> EtatBase {
    surveillance.reessayer()
}

// ───────────────────────────── Listes ComicRack ─────────────────────────────
// Contrat : docs/tauri/ipc-listes.md. Une commande = un appel à `listes.rs` (logique dupliquée
// de la version egui) ; les modifications passent par `comicrust_core::lists_edit`.

// ───────────────────────────── Historique (« Annuler la dernière action ») ─────────────────────────────
// Module `historique.rs` : pile en mémoire des actions annulables ; l'événement `historique-change`
// (charge `{ taille }`) est émis à chaque empilement, annulation ou vidage.

/// État de l'historique : annulation possible, libellé de la dernière action, taille de la pile.
#[tauri::command(async)]
fn etat_historique(biblio: tauri::State<'_, Biblio>) -> crate::historique::EtatHistorique {
    biblio.etat_historique()
}

/// Annule la dernière action de l'historique (`ok = false` et un message si elle est impossible).
/// Les livres dont la fiche a changé sont annoncés par `bibliotheque-modifiee` (origine `historique`),
/// comme après l'action d'origine : les vues se rechargent.
#[tauri::command(async)]
fn annuler_derniere_action(
    app: tauri::AppHandle,
    biblio: tauri::State<'_, Biblio>,
) -> Result<crate::historique::ResultatAnnulation, String> {
    let r = biblio.annuler_derniere_action()?;
    if !r.livres.is_empty() {
        let _ = app.emit("bibliotheque-modifiee", serde_json::json!({ "ids": r.livres, "origine": "historique" }));
    }
    Ok(r)
}

/// État des listes (source, lecture seule, ComicRack lancé, version).
#[tauri::command(async)]
fn etat_listes(biblio: tauri::State<'_, Biblio>) -> EtatListes {
    biblio.etat_listes()
}

/// Arbre des listes avec leurs comptes.
#[tauri::command(async)]
fn arbre_listes(biblio: tauri::State<'_, Biblio>) -> Result<ArbreListes, String> {
    biblio.arbre_listes()
}

/// Bilan texte ComicRust / ComicRack de chaque liste.
#[tauri::command(async)]
fn bilan_listes(biblio: tauri::State<'_, Biblio>) -> Result<String, String> {
    biblio.bilan_listes()
}

#[tauri::command(async)]
fn creer_liste(biblio: tauri::State<'_, Biblio>, demande: DemandeCreation) -> Result<ResultatListes, String> {
    biblio.creer_liste(&demande)
}

#[tauri::command(async)]
fn renommer_liste(biblio: tauri::State<'_, Biblio>, id: String, nom: String) -> Result<ResultatListes, String> {
    biblio.renommer_liste(&id, &nom)
}

#[tauri::command(async)]
fn modifier_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    nom: Option<String>,
    description: Option<String>,
    combinaison: Option<Combinaison>,
) -> Result<ResultatListes, String> {
    biblio.modifier_liste(&id, nom, description, combinaison)
}

#[tauri::command(async)]
fn dupliquer_liste(biblio: tauri::State<'_, Biblio>, id: String) -> Result<ResultatListes, String> {
    biblio.dupliquer_liste(&id)
}

#[tauri::command(async)]
fn infos_suppression(biblio: tauri::State<'_, Biblio>, id: String) -> Result<InfosSuppression, String> {
    biblio.infos_suppression(&id)
}

#[tauri::command(async)]
fn supprimer_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    liste_affichee: Option<String>,
) -> Result<ResultatListes, String> {
    biblio.supprimer_liste(&id, liste_affichee.as_deref())
}

#[tauri::command(async)]
fn destinations_liste(biblio: tauri::State<'_, Biblio>, id: String) -> Result<Vec<Destination>, String> {
    biblio.destinations_liste(&id)
}

#[tauri::command(async)]
fn deplacer_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    parent: Option<String>,
    position: Option<usize>,
) -> Result<ResultatListes, String> {
    biblio.deplacer_liste(&id, parent, position)
}

#[tauri::command(async)]
fn decaler_liste(biblio: tauri::State<'_, Biblio>, id: String, haut: bool) -> Result<ResultatListes, String> {
    biblio.decaler_liste(&id, haut)
}

#[tauri::command(async)]
fn place_depot_liste(biblio: tauri::State<'_, Biblio>, glissee: String, cible: String, place: PlaceDepot) -> bool {
    biblio.place_depot_liste(&glissee, &cible, place)
}

#[tauri::command(async)]
fn deposer_liste(
    biblio: tauri::State<'_, Biblio>,
    glissee: String,
    cible: String,
    place: PlaceDepot,
) -> Result<ResultatListes, String> {
    biblio.deposer_liste(&glissee, &cible, place)
}

#[tauri::command(async)]
fn infos_conversion(biblio: tauri::State<'_, Biblio>, id: String) -> Result<InfosConversion, String> {
    biblio.infos_conversion(&id)
}

#[tauri::command(async)]
fn convertir_en_lecture(biblio: tauri::State<'_, Biblio>, id: String) -> Result<ResultatListes, String> {
    biblio.convertir_en_lecture(&id)
}

#[tauri::command(async)]
fn ajouter_livres_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    livres: Vec<String>,
    position: Option<usize>,
) -> Result<ResultatListes, String> {
    biblio.ajouter_livres_liste(&id, livres, position)
}

#[tauri::command(async)]
fn depot_livres_possible(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    liste_affichee: Option<String>,
) -> Result<Option<String>, String> {
    biblio.depot_livres_possible(&id, liste_affichee.as_deref())
}

#[tauri::command(async)]
fn retirer_livres_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    livres: Vec<String>,
) -> Result<ResultatListes, String> {
    biblio.retirer_livres_liste(&id, livres)
}

#[tauri::command(async)]
fn decaler_livres_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    livres: Vec<String>,
    haut: bool,
) -> Result<ResultatListes, String> {
    biblio.decaler_livres_liste(&id, livres, haut)
}

#[tauri::command(async)]
fn deplacer_livres_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    livres: Vec<String>,
    requete: RequeteLivres,
    insertion: usize,
) -> Result<ResultatListes, String> {
    biblio.deplacer_livres_liste(&id, livres, &requete, insertion)
}

#[tauri::command(async)]
fn deplacer_groupes_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    requete: RequeteLivres,
    groupes: Vec<String>,
    insertion: usize,
) -> Result<ResultatListes, String> {
    biblio.deplacer_groupes_liste(&id, &requete, &groupes, insertion)
}

#[tauri::command(async)]
fn decaler_groupe_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    requete: RequeteLivres,
    groupe: String,
    haut: bool,
) -> Result<ResultatListes, String> {
    biblio.decaler_groupe_liste(&id, &requete, &groupe, haut)
}

#[tauri::command(async)]
fn deplacer_piles_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    requete: RequeteLivres,
    series: Vec<String>,
    insertion: usize,
) -> Result<ResultatListes, String> {
    biblio.deplacer_piles_liste(&id, &requete, &series, insertion)
}

#[tauri::command(async)]
fn decaler_pile_liste(
    biblio: tauri::State<'_, Biblio>,
    id: String,
    requete: RequeteLivres,
    serie: String,
    haut: bool,
) -> Result<ResultatListes, String> {
    biblio.decaler_pile_liste(&id, &requete, &serie, haut)
}

#[tauri::command(async)]
fn groupes_vue(biblio: tauri::State<'_, Biblio>, requete: RequeteLivres) -> Result<Vec<GroupeVue>, String> {
    biblio.groupes_vue(&requete)
}

#[tauri::command(async)]
fn catalogue_criteres() -> CatalogueCriteres {
    listes_criteres::catalogue_criteres()
}

#[tauri::command(async)]
fn nouveau_critere(type_critere: String, ancien: Option<Critere>) -> Result<Critere, String> {
    listes_criteres::nouveau_critere(&type_critere, ancien)
}

#[tauri::command(async)]
fn lire_criteres(biblio: tauri::State<'_, Biblio>, id: Option<String>) -> Result<EditeurListe, String> {
    biblio.lire_criteres(id.as_deref())
}

#[tauri::command(async)]
fn apercu_criteres(
    biblio: tauri::State<'_, Biblio>,
    id: Option<String>,
    criteres: CriteresListe,
) -> Result<Apercu, String> {
    biblio.apercu_criteres(id.as_deref(), &criteres)
}

#[tauri::command(async)]
fn enregistrer_criteres(
    biblio: tauri::State<'_, Biblio>,
    id: Option<String>,
    criteres: CriteresListe,
    parent: Option<String>,
    position: Option<usize>,
    apres_liste: Option<String>,
) -> Result<ResultatListes, String> {
    biblio.enregistrer_criteres(id.as_deref(), &criteres, parent, position, apres_liste.as_deref())
}

#[tauri::command(async)]
fn analyser_cbl(biblio: tauri::State<'_, Biblio>, chemin: String) -> Result<RapportCbl, String> {
    biblio.analyser_cbl(&chemin)
}

#[tauri::command(async)]
fn importer_cbl(
    biblio: tauri::State<'_, Biblio>,
    chemin: String,
    nom: Option<String>,
    parent: Option<String>,
    position: Option<usize>,
    apres_liste: Option<String>,
) -> Result<ImportCbl, String> {
    biblio.importer_cbl(&chemin, nom, parent, position, apres_liste.as_deref())
}

#[tauri::command(async)]
fn exporter_cbl(biblio: tauri::State<'_, Biblio>, id: String, chemin: String) -> Result<ExportCbl, String> {
    biblio.exporter_cbl(&id, &chemin)
}

// ───────────────────────────── Lecteur ─────────────────────────────
// Contrat : docs/tauri/ipc-lecteur.md. Pages servies par le protocole `cr-page`.

/// Ouvre un livre de la bibliothèque (ordre des pages de sa fiche, page de reprise).
#[tauri::command(async)]
fn ouvrir_livre(
    lecteur: tauri::State<'_, Lecteur>,
    scripts: tauri::State<'_, Scripts>,
    id: String,
) -> Result<LivreOuvert, String> {
    let l = lecteur.ouvrir_livre(&id)?;
    if let Some(id) = &l.id {
        scripts.declencher(Hook::BookOpened, vec![id.clone()]);
    }
    Ok(l)
}

/// Ouvre un fichier ou un dossier d'images hors bibliothèque.
#[tauri::command(async)]
fn ouvrir_fichier(
    lecteur: tauri::State<'_, Lecteur>,
    scripts: tauri::State<'_, Scripts>,
    chemin: String,
) -> Result<LivreOuvert, String> {
    let l = lecteur.ouvrir_fichier(&chemin)?;
    // Automatisme `BookOpened` : livres de la bibliothèque seulement (comme la version egui).
    if let Some(id) = &l.id {
        scripts.declencher(Hook::BookOpened, vec![id.clone()]);
    }
    Ok(l)
}

/// Préfixe des URL de pages d'un livre ouvert (`urlBase` de `LivreOuvert`).
#[tauri::command]
fn url_page_base(lecteur: tauri::State<'_, Lecteur>, jeton: String) -> Result<String, String> {
    lecteur.url_page_base(&jeton)
}

/// Note la page courante ; `termine` : livre lu jusqu'au bout.
#[tauri::command(async)]
fn enregistrer_avancement(
    lecteur: tauri::State<'_, Lecteur>,
    jeton: String,
    page: usize,
    termine: bool,
) -> Result<(), String> {
    lecteur.enregistrer_avancement(&jeton, page, termine)
}

/// Ferme un livre (lecture écrite dans la base en mode autonome).
#[tauri::command(async)]
fn fermer_livre(
    lecteur: tauri::State<'_, Lecteur>,
    scripts: tauri::State<'_, Scripts>,
    jeton: String,
) -> Result<(), String> {
    let id = lecteur.livre_de_seance(&jeton);
    let r = lecteur.fermer_livre(&jeton);
    if let Some(id) = id {
        scripts.declencher(Hook::BookClosed, vec![id]);
    }
    r
}

// ───────────────────────────── Édition ─────────────────────────────
// Contrat : docs/tauri/ipc-edition.md. Les lots s'exécutent hors du fil principal (commandes
// `async`) ; la progression et les changements arrivent par événements.

/// Sortie des événements de l'édition vers le front.
fn sortie_edition(app: tauri::AppHandle) -> impl Fn(EvenementEdition) + Send + Sync {
    move |e| {
        let (nom, charge) = e.pour_le_front();
        let _ = app.emit(nom, charge);
    }
}

/// Réglages de l'édition (section `edition` de `data\comicrust-tauri.json`).
#[tauri::command(async)]
fn lire_reglages_edition(data: tauri::State<'_, DossierData>) -> Result<ReglagesEditionComplets, String> {
    reglages::lire_reglages_edition(&data.0)
}

/// Fusionne les champs fournis dans les réglages de l'édition.
#[tauri::command(async)]
fn enregistrer_reglages_edition(
    data: tauri::State<'_, DossierData>,
    reglages: ReglagesEdition,
) -> Result<ReglagesEditionComplets, String> {
    reglages::enregistrer_reglages_edition(&data.0, reglages)
}

/// Fiche(s) à modifier (valeurs communes / multiples, onglets, lecture seule).
#[tauri::command(async)]
fn lire_fiches(edition: tauri::State<'_, Edition>, ids: Vec<String>) -> Result<FicheEdition, String> {
    edition.lire_fiches(&ids)
}

/// Valeurs de la bibliothèque proposées pendant la saisie.
#[tauri::command(async)]
fn proposer_valeurs(
    edition: tauri::State<'_, Edition>,
    champ: String,
    texte: String,
    tout: Option<bool>,
    max: Option<usize>,
) -> Result<Vec<Proposition>, String> {
    edition.proposer_valeurs(&champ, &texte, tout.unwrap_or(false), max)
}

/// Erreurs des valeurs saisies (vide : tout est accepté).
#[tauri::command]
fn verifier_champs(champs: Vec<ChampModifie>) -> Vec<ErreurChamp> {
    edition::verifier_champs(&champs)
}

/// Nouvelle valeur personnalisée (vide).
#[tauri::command]
fn ajouter_valeur_perso(cle: String, existantes: Vec<String>) -> Result<ChampFiche, String> {
    edition::nouvelle_valeur_perso(&cle, &existantes)
}

/// Enregistre les champs modifiés (et les infos dans les fichiers si demandé).
#[tauri::command(async)]
fn appliquer_modifications(
    app: tauri::AppHandle,
    edition: tauri::State<'_, Edition>,
    demande: DemandeModification,
) -> Result<BilanOperation, String> {
    edition.appliquer_modifications(&demande, &sortie_edition(app))
}

/// Onglet « Pages » : pages du livre et séance de vignettes (`docs/tauri/ipc-pages.md`).
#[tauri::command(async)]
fn lire_pages(edition: tauri::State<'_, Edition>, id: String, remplace: Option<String>) -> Result<PagesLivre, String> {
    edition.lire_pages(&id, remplace.as_deref())
}

/// Ferme une séance de vignettes de l'onglet « Pages ».
#[tauri::command(async)]
fn fermer_pages(edition: tauri::State<'_, Edition>, jeton: String) {
    edition.fermer_pages(&jeton)
}

/// Opération de l'onglet « Pages » (rien n'est enregistré) : nouvelle liste.
#[tauri::command(async)]
fn transformer_pages(pages: Vec<PageLivre>, operation: OperationPages) -> Result<Vec<PageLivre>, String> {
    crate::pages_livre::transformer(&pages, &operation)
}

/// Écrit les infos dans le ComicInfo.xml des CBZ.
#[tauri::command(async)]
fn ecrire_infos_fichiers(
    app: tauri::AppHandle,
    edition: tauri::State<'_, Edition>,
    ids: Vec<String>,
    confirme: Option<bool>,
) -> Result<BilanOperation, String> {
    edition.ecrire_infos_fichiers(&ids, confirme.unwrap_or(false), &sortie_edition(app))
}

/// Lance l'écriture des infos dans les CBZ **en arrière-plan** : la commande revient tout de suite
/// (`demarre`), la progression arrive par `edition-progression` et le bilan par `edition-terminee`.
/// Confirmation demandée ou rien à faire : `bilan` tout de suite, rien n'est lancé.
#[tauri::command(async)]
fn lancer_ecriture_infos(
    app: tauri::AppHandle,
    edition: tauri::State<'_, Edition>,
    ids: Vec<String>,
    confirme: Option<bool>,
) -> Result<LancementOperation, String> {
    edition.lancer_ecriture_infos(&ids, confirme.unwrap_or(false), std::sync::Arc::new(sortie_edition(app)))
}

/// État de l'opération en arrière-plan (en cours, progression, dernier bilan) : lecture seule.
#[tauri::command]
fn etat_operation(edition: tauri::State<'_, Edition>) -> EtatOperation {
    edition.etat_operation()
}

/// Convertit les CBR / CB7 / CBT en CBZ.
#[tauri::command(async)]
fn convertir_cbr_cbz(
    app: tauri::AppHandle,
    edition: tauri::State<'_, Edition>,
    ids: Vec<String>,
    ranger_original: Option<bool>,
    confirme: Option<bool>,
) -> Result<BilanOperation, String> {
    edition.convertir_cbr_cbz(&ids, ranger_original, confirme.unwrap_or(false), &sortie_edition(app))
}

/// Modèles de nom proposés.
#[tauri::command]
fn modeles_de_nom() -> Vec<ModeleNom> {
    edition::modeles_de_nom()
}

/// Renomme / déplace d'après un modèle (aperçu d'abord).
#[tauri::command(async)]
fn renommer_deplacer(
    app: tauri::AppHandle,
    edition: tauri::State<'_, Edition>,
    demande: DemandeRenommage,
) -> Result<ResultatRenommage, String> {
    edition.renommer_deplacer(&demande, &sortie_edition(app))
}

/// Montre le fichier du livre dans son dossier (Explorateur de Windows, fichier sélectionné).
#[tauri::command(async)]
fn ouvrir_dossier_fichier(edition: tauri::State<'_, Edition>, id: String) -> Result<(), String> {
    edition.ouvrir_dossier_fichier(&id)
}

/// Demande l'arrêt du lot en cours (entre deux livres).
#[tauri::command]
fn annuler_operation(edition: tauri::State<'_, Edition>) {
    edition.annuler();
}

// ───────────────────────────── Transfert ComicRack → ComicRust ─────────────────────────────
// Contrat : docs/tauri/ipc-transfert.md (module `transfert`). Le mot de passe MySQL ne passe jamais ici.

/// Ce que le transfert propose (source MySQL sans mot de passe, ComicDb.xml, destination).
#[tauri::command(async)]
fn apercu_transfert(transfert: tauri::State<'_, Transfert>) -> ApercuTransfert {
    transfert.apercu()
}

/// Lance le transfert et rend le bilan à la fin ; progression par l'événement
/// `transfert-progression`.
#[tauri::command(async)]
fn lancer_transfert(
    app: tauri::AppHandle,
    transfert: tauri::State<'_, Transfert>,
    demande: DemandeTransfert,
) -> Result<ResumeTransfert, String> {
    transfert.lancer(&demande, &move |e| {
        let (nom, charge) = e.pour_le_front();
        let _ = app.emit(nom, charge);
    })
}

/// Arrête le transfert en cours (entre deux lots de livres).
#[tauri::command]
fn annuler_transfert(transfert: tauri::State<'_, Transfert>) {
    transfert.annuler();
}

// ───────────────────────────── Mise à jour ─────────────────────────────
// Contrat : docs/tauri/ipc-maj.md (module `maj`). Vérification et installation dans des fils à
// part ; résultat et progression par les événements `maj://statut` et `maj://progression`.
// Commandes qui lisent ou écrivent `data\comicrust-tauri.json` ou lancent un programme : `async`
// (jamais sur le fil de la fenêtre).

/// Version, réglages, statut courant, installation possible ou non.
#[tauri::command(async)]
fn maj_etat(maj: tauri::State<'_, Maj>) -> EtatMaj {
    maj.etat()
}

/// Lance la vérification en arrière-plan (`manuel` : afficher aussi « à jour » et les erreurs).
#[tauri::command]
fn maj_verifier(maj: tauri::State<'_, Maj>, manuel: Option<bool>) {
    maj.verifier(manuel.unwrap_or(true));
}

/// Télécharge, vérifie (SHA-256) et installe la release `tag` de la dernière vérification.
#[tauri::command]
fn maj_installer(maj: tauri::State<'_, Maj>, tag: String) -> Result<(), String> {
    maj.installer(&tag)
}

/// Relance le même exe avec les mêmes arguments puis ferme l'application (la lecture des livres
/// ouverts est enregistrée par `RunEvent::Exit`). Refusé pendant l'installation.
#[tauri::command(async)]
fn maj_redemarrer(app: tauri::AppHandle, maj: tauri::State<'_, Maj>) -> Result<(), String> {
    maj.redemarrer()?;
    app.exit(0);
    Ok(())
}

/// Ouvre une page de `https://github.com/imtheyoyo/ComicRust/` dans le navigateur par défaut
/// (page de la release, liens des notes de version) ; toute autre adresse est refusée.
#[tauri::command(async)]
fn maj_ouvrir_page(url: String) -> Result<(), String> {
    maj::ouvrir_page(&url)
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

// ───────────────────────────── Scripts Python ─────────────────────────────
// Contrat : docs/tauri/ipc-scripts.md (module `scripts`). Toutes les commandes sont `async` :
// une question du script bloque le fil du script, jamais l'IPC.

/// État des scripts (Python, scripts découverts, automatismes, écriture autorisée).
#[tauri::command(async)]
fn scripts_lister(scripts: tauri::State<'_, Scripts>) -> EtatScripts {
    scripts.lister()
}

/// Relit le dossier des scripts.
#[tauri::command(async)]
fn scripts_recharger(scripts: tauri::State<'_, Scripts>) -> EtatScripts {
    scripts.recharger()
}

/// Active ou désactive un script.
#[tauri::command(async)]
fn scripts_activer(scripts: tauri::State<'_, Scripts>, id: String, actif: bool) -> Result<EtatScripts, String> {
    scripts.activer(&id, actif)
}

/// Active ou coupe les automatismes (désactivés par défaut).
#[tauri::command(async)]
fn scripts_auto(scripts: tauri::State<'_, Scripts>, actif: bool) -> Result<EtatScripts, String> {
    scripts.regler_auto(actif)
}

/// Lance un script depuis un menu ; rend l'identifiant de l'exécution.
#[tauri::command(async)]
fn script_lancer(
    scripts: tauri::State<'_, Scripts>,
    id: String,
    hook: String,
    ids: Option<Vec<String>>,
) -> Result<String, String> {
    scripts.lancer(&id, &hook, ids.unwrap_or_default())
}

/// Réponse à une question, un message, un formulaire ou une liste de choix.
#[tauri::command(async)]
fn script_repondre(
    scripts: tauri::State<'_, Scripts>,
    run_id: String,
    req_id: u64,
    valeur: Option<Value>,
) -> Result<(), String> {
    scripts.repondre(&run_id, req_id, valeur.unwrap_or(Value::Null))
}

/// Vignettes attendues d'une liste de choix (lignes survolées ou choisies).
#[tauri::command(async)]
fn script_vignettes_voulues(
    scripts: tauri::State<'_, Scripts>,
    run_id: String,
    req_id: u64,
    rangs: Vec<usize>,
) -> Result<(), String> {
    scripts.vignettes_voulues(&run_id, req_id, &rangs)
}

/// Arrêt poli, puis forcé après 3 s.
#[tauri::command(async)]
fn script_arreter(scripts: tauri::State<'_, Scripts>, run_id: String) -> Result<(), String> {
    scripts.arreter(&run_id)
}

/// Aperçu des modifications d'une exécution terminée.
#[tauri::command(async)]
fn script_apercu(scripts: tauri::State<'_, Scripts>, run_id: String) -> Result<ApercuScript, String> {
    scripts.apercu(&run_id)
}

/// Applique les lignes choisies de l'aperçu (refusé en lecture seule).
#[tauri::command(async)]
fn script_appliquer(
    scripts: tauri::State<'_, Scripts>,
    run_id: String,
    cles: Vec<String>,
) -> Result<BilanScript, String> {
    scripts.appliquer(&run_id, &cles)
}

/// Réponse à la proposition de supprimer les dossiers laissés vides (après `script_appliquer`) :
/// `confirmer = false` conserve tout ; sinon `rmdir` seulement, jamais de fichier supprimé.
#[tauri::command(async)]
fn script_dossiers_vides(
    scripts: tauri::State<'_, Scripts>,
    run_id: String,
    confirmer: bool,
) -> Result<crate::scripts::apercu::ResultatDossiersVides, String> {
    scripts.dossiers_vides(&run_id, confirmer)
}

/// Hook Editor de la fenêtre Infos : champs proposés dans `script:fin.champs`.
#[tauri::command(async)]
fn script_hook_editeur(
    scripts: tauri::State<'_, Scripts>,
    id: String,
    livre_id: String,
    champs: Option<Map<String, Value>>,
) -> Result<String, String> {
    scripts.hook_editeur(&id, &livre_id, &champs.unwrap_or_default())
}

/// Réglages d'un script (valeurs secrètes masquées).
#[tauri::command(async)]
fn script_reglages_lire(scripts: tauri::State<'_, Scripts>, id: String) -> Result<Map<String, Value>, String> {
    scripts.reglages_lire(&id)
}

/// Fusionne des réglages d'un script (une valeur secrète laissée masquée reste inchangée).
#[tauri::command(async)]
fn script_reglages_ecrire(
    scripts: tauri::State<'_, Scripts>,
    id: String,
    valeurs: Map<String, Value>,
) -> Result<Map<String, Value>, String> {
    scripts.reglages_ecrire(&id, &valeurs)
}

// ───────────────────────────── Mise à jour des scripts ─────────────────────────────
// Contrat : docs/tauri/ipc-scripts-maj.md (module `scripts_maj`). Commandes `async` : les
// téléchargements ne bloquent jamais le fil principal.

/// Compare les scripts installés au lot publié sur GitHub (lecture seule).
#[tauri::command(async)]
fn scripts_maj_verifier(maj_scripts: tauri::State<'_, MajScripts>) -> Result<VerifScripts, String> {
    maj_scripts.verifier()
}

/// Résultat de `scripts_maj_installer` : bilan et état des scripts relus.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct ResultatMajScripts {
    bilan: BilanScripts,
    etat: EtatScripts,
}

/// Installe les fichiers choisis du lot publié (tout ou rien), puis relit le dossier des scripts.
#[tauri::command(async)]
fn scripts_maj_installer(
    maj_scripts: tauri::State<'_, MajScripts>,
    maj: tauri::State<'_, Maj>,
    scripts: tauri::State<'_, Scripts>,
    chemins: Vec<String>,
) -> Result<ResultatMajScripts, String> {
    if maj.installation_en_cours() {
        return Err("une mise à jour de ComicRust est en cours : attendre sa fin".into());
    }
    if scripts.occupe() {
        return Err(
            "un script est en cours (ou un automatisme) : attendre sa fin avant de mettre les scripts à jour".into()
        );
    }
    let bilan = maj_scripts.installer(&chemins)?;
    Ok(ResultatMajScripts { bilan, etat: scripts.recharger() })
}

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
            infos,
            lister_themes,
            charger_theme,
            importer_theme,
            exporter_theme,
            supprimer_theme,
            reinitialiser_themes_livres,
            reveler_dossier_themes,
            lire_preferences_vue,
            enregistrer_preferences_vue,
            ouvrir_bibliotheque,
            configurer_premier_demarrage,
            etat_base,
            reessayer_base,
            test_connexion_mysql,
            lire_connexions_mysql,
            configurer_mysql,
            lister_livres,
            lister_piles,
            detail_livre,
            lister_dossiers,
            ajouter_dossier,
            retirer_dossier,
            lancer_scan,
            crate::cmd_scan::arreter_scan,
            crate::cmd_scan::lancer_scan_auto,
            crate::cmd_scan::lire_reglages_analyse,
            crate::cmd_scan::enregistrer_reglages_analyse,
            crate::cmd_traduction::lire_reglages_traduction,
            crate::cmd_traduction::enregistrer_reglages_traduction,
            crate::cmd_traduction::tester_traduction,
            ouvrir_livre,
            ouvrir_fichier,
            url_page_base,
            enregistrer_avancement,
            fermer_livre,
            lire_reglages_edition,
            enregistrer_reglages_edition,
            lire_fiches,
            proposer_valeurs,
            verifier_champs,
            ajouter_valeur_perso,
            appliquer_modifications,
            lire_pages,
            fermer_pages,
            transformer_pages,
            ecrire_infos_fichiers,
            lancer_ecriture_infos,
            etat_operation,
            convertir_cbr_cbz,
            modeles_de_nom,
            renommer_deplacer,
            annuler_operation,
            ouvrir_dossier_fichier,
            etat_listes,
            arbre_listes,
            bilan_listes,
            creer_liste,
            renommer_liste,
            etat_historique,
            annuler_derniere_action,
            modifier_liste,
            dupliquer_liste,
            infos_suppression,
            supprimer_liste,
            destinations_liste,
            deplacer_liste,
            decaler_liste,
            place_depot_liste,
            deposer_liste,
            infos_conversion,
            convertir_en_lecture,
            ajouter_livres_liste,
            depot_livres_possible,
            retirer_livres_liste,
            decaler_livres_liste,
            deplacer_livres_liste,
            deplacer_groupes_liste,
            decaler_groupe_liste,
            deplacer_piles_liste,
            decaler_pile_liste,
            groupes_vue,
            catalogue_criteres,
            nouveau_critere,
            lire_criteres,
            apercu_criteres,
            enregistrer_criteres,
            analyser_cbl,
            importer_cbl,
            exporter_cbl,
            apercu_transfert,
            lancer_transfert,
            annuler_transfert,
            maj_etat,
            maj_verifier,
            maj_installer,
            maj_redemarrer,
            maj_regler,
            maj_ouvrir_page,
            scripts_lister,
            scripts_recharger,
            scripts_activer,
            scripts_auto,
            script_lancer,
            script_repondre,
            script_vignettes_voulues,
            script_arreter,
            script_apercu,
            script_appliquer,
            script_dossiers_vides,
            script_hook_editeur,
            script_reglages_lire,
            script_reglages_ecrire,
            scripts_maj_verifier,
            scripts_maj_installer,
            crate::cmd_diagnostic::infos_diagnostic,
            crate::cmd_diagnostic::texte_diagnostic,
            crate::cmd_diagnostic::configuration_biblio,
            crate::cmd_diagnostic::relire_bibliotheque,
            crate::cmd_diagnostic::rapport_livres,
            cmd_fenetre::definir_titre_fenetre,
            cmd_fenetre::lancement_initial,
            cmd_fenetre::fichiers_transmis,
            cmd_fenetre::classer_chemin,
            cmd_fenetre::lire_plantage,
            cmd_fenetre::acquitter_plantage,
            cmd_fenetre::noter_erreur_js,
            cmd_fenetre::ouvrir_rapport_plantage,
            crate::cmd_diagnostic::diagnostic_memoire,
            crate::cmd_lecture_etat::marquer_lecture,
            crate::cmd_jauges::jauges_listes,
            crate::cmd_vue::rangs_vue,
            crate::cmd_manquants::etat_manquants,
            crate::cmd_manquants::verifier_manquants,
            crate::cmd_manquants::arreter_manquants,
            crate::cmd_manquants::sonder_livre,
            crate::cmd_manquants::proposer_fichier,
            crate::cmd_manquants::chercher_manquants,
            crate::cmd_manquants::appliquer_relocalisations,
            crate::cmd_manquants::preparer_retrait,
            crate::cmd_manquants::retirer_livres,
            crate::cmd_lecteur::lire_recents,
            crate::cmd_lecteur::ajouter_recent,
            crate::cmd_lecteur::retirer_recent,
            crate::cmd_lecteur::vider_recents,
            crate::cmd_lecteur::extraire_pages
        ])
        .setup(move |app| {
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
