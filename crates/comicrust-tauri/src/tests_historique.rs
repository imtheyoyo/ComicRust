//! Tests de l'historique « Annuler la dernière action » (`historique.rs`) pour les opérations sur
//! les listes : base SQLite temporaire (mode autonome) et `ComicDb.xml` copié (mode lié).

use crate::biblio::Biblio;
use crate::historique::{DeltaListes, Historique, Inverse, TAILLE_MAX};
use crate::listes::*;
use crate::reglages::{self, PreferencesVue};
use crate::tests_listes::{biblio_autonome, biblio_comicdb, ecriture, id_livre};
use comicrust_core::lists_edit::ListRow;
use comicrust_core::store::{Store, StoreConfig};

fn cfg(b: &Biblio) -> StoreConfig {
    StoreConfig::Sqlite(b.data().join("comicrust.db"))
}

/// Lignes des listes de la base, triées par identifiant.
fn lignes(b: &Biblio) -> Vec<ListRow> {
    let mut v = Store::open_existing(&cfg(b)).unwrap().list_rows().unwrap().rows;
    v.sort_by(|a, b| a.id.cmp(&b.id));
    v
}

fn creer(b: &Biblio, type_liste: TypeNouvelle, nom: &str, parent: Option<&str>, livres: Option<Vec<String>>) -> String {
    b.creer_liste(&DemandeCreation {
        type_liste,
        nom: Some(nom.into()),
        parent: parent.map(str::to_string),
        position: None,
        livres,
        apres_liste: None,
    })
    .unwrap()
    .creee
    .unwrap()
}

fn annuler(b: &Biblio) -> crate::historique::ResultatAnnulation {
    b.annuler_derniere_action().unwrap()
}

fn nom_de(b: &Biblio, id: &str) -> String {
    let r = b.arbre_listes().unwrap();
    fn cherche(l: &[NoeudListe], id: &str) -> Option<String> {
        for x in l {
            if x.id == id {
                return Some(x.nom.clone());
            }
            if let Some(n) = x.enfants.as_deref().and_then(|e| cherche(e, id)) {
                return Some(n);
            }
        }
        None
    }
    cherche(&r.listes, id).unwrap_or_default()
}

#[test]
fn rien_a_annuler_au_depart() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let e = b.etat_historique();
    assert!(!e.peut_annuler && e.libelle.is_none() && e.taille == 0 && e.raison_refus.is_none());
    let r = annuler(&b);
    assert!(!r.ok && r.message.as_deref() == Some("Rien à annuler."));
}

#[test]
fn annuler_une_creation() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let avant = lignes(&b);
    let id = creer(&b, TypeNouvelle::Lecture, "Lecture", None, Some(vec![id_livre(0, 1)]));
    let e = b.etat_historique();
    assert!(e.peut_annuler);
    assert_eq!((e.libelle.as_deref(), e.taille), (Some("Créer la liste"), 1));
    let r = annuler(&b);
    assert!(r.ok && r.libelle == "Créer la liste" && r.message.is_none(), "{r:?}");
    assert_eq!(lignes(&b), avant);
    assert_eq!(nom_de(&b, &id), "", "la liste a disparu de l'arbre");
    assert_eq!(b.etat_historique().taille, 0, "annuler n'empile rien");
}

#[test]
fn annuler_un_renommage() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let id = creer(&b, TypeNouvelle::Lecture, "Avant", None, None);
    let avant = lignes(&b);
    b.renommer_liste(&id, "Après").unwrap();
    assert_eq!(nom_de(&b, &id), "Après");
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Renommer la liste"));
    assert!(annuler(&b).ok);
    assert_eq!(nom_de(&b, &id), "Avant");
    assert_eq!(lignes(&b), avant);
}

#[test]
fn annuler_la_suppression_d_un_sous_arbre_et_ses_vues() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let autre = creer(&b, TypeNouvelle::Lecture, "Autre", None, None);
    let dossier = creer(&b, TypeNouvelle::Dossier, "Dossier", None, None);
    let sous = creer(&b, TypeNouvelle::Dossier, "Sous-dossier", Some(&dossier), None);
    let l1 = creer(&b, TypeNouvelle::Lecture, "L1", Some(&dossier), Some(vec![id_livre(0, 1), id_livre(0, 2)]));
    let l2 = creer(&b, TypeNouvelle::Lecture, "L2", Some(&sous), Some(vec![id_livre(1, 1)]));
    let apres_ajout = creer(&b, TypeNouvelle::Lecture, "Après", None, None);
    let avant = lignes(&b);
    assert!(avant.len() == 6 && avant.iter().any(|r| r.id == autre) && avant.iter().any(|r| r.id == apres_ajout));
    // Vues mémorisées de deux listes du sous-arbre et d'une liste qui reste.
    let patch = serde_json::json!({ "listes": {
        l1.clone(): { "tri": "titre" }, l2.clone(): { "groupe": "serie" }, autre.clone(): { "tri": "serie" }
    }});
    reglages::enregistrer_preferences_vue(b.data(), PreferencesVue::depuis_json(&patch)).unwrap();
    let vues_avant = reglages::lire_preferences_vue(b.data()).unwrap().listes.unwrap();

    b.supprimer_liste(&dossier, None).unwrap();
    assert_eq!(lignes(&b).len(), 2);
    assert_eq!(reglages::lire_preferences_vue(b.data()).unwrap().listes.unwrap().len(), 1);
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Supprimer la liste"));

    let r = annuler(&b);
    assert!(r.ok, "{r:?}");
    // Mêmes lignes : identifiants, parents, positions, XML.
    assert_eq!(lignes(&b), avant);
    assert_eq!(reglages::lire_preferences_vue(b.data()).unwrap().listes.unwrap(), vues_avant);
    assert_eq!(nom_de(&b, &l2), "L2");
}

#[test]
fn annuler_un_deplacement() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let a = creer(&b, TypeNouvelle::Lecture, "A", None, None);
    let _c = creer(&b, TypeNouvelle::Lecture, "C", None, None);
    let dossier = creer(&b, TypeNouvelle::Dossier, "D", None, None);
    let avant = lignes(&b);
    b.deplacer_liste(&a, Some(dossier.clone()), None).unwrap();
    assert_ne!(lignes(&b), avant);
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Déplacer la liste"));
    assert!(annuler(&b).ok);
    assert_eq!(lignes(&b), avant);
    // Décalage d'un cran : aussi annulable.
    b.decaler_liste(&a, false).unwrap();
    assert_ne!(lignes(&b), avant);
    assert!(annuler(&b).ok);
    assert_eq!(lignes(&b), avant);
}

#[test]
fn annuler_ajout_et_retrait_de_livres() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let l = creer(&b, TypeNouvelle::Lecture, "L", None, Some(vec![id_livre(0, 1), id_livre(0, 2)]));
    let depart = lignes(&b);
    b.ajouter_livres_liste(&l, vec![id_livre(1, 1)], None).unwrap();
    let apres_ajout = lignes(&b);
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Ajouter des livres à la liste"));
    b.retirer_livres_liste(&l, vec![id_livre(0, 1)]).unwrap();
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Retirer des livres de la liste"));
    assert!(annuler(&b).ok);
    assert_eq!(lignes(&b), apres_ajout);
    assert!(annuler(&b).ok);
    assert_eq!(lignes(&b), depart);
    // Réordonnancement.
    b.decaler_livres_liste(&l, vec![id_livre(0, 2)], true).unwrap();
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Réordonner les livres de la liste"));
    assert!(annuler(&b).ok);
    assert_eq!(lignes(&b), depart);
}

#[test]
fn deux_annulations_successives() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let base = lignes(&b);
    let id = creer(&b, TypeNouvelle::Lecture, "Un", None, None);
    let apres_creation = lignes(&b);
    b.renommer_liste(&id, "Deux").unwrap();
    assert_eq!(b.etat_historique().taille, 2);
    let r = annuler(&b);
    assert!(r.ok && r.libelle == "Renommer la liste");
    assert_eq!(lignes(&b), apres_creation);
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Créer la liste"));
    let r = annuler(&b);
    assert!(r.ok && r.libelle == "Créer la liste");
    assert_eq!(lignes(&b), base);
    assert!(!b.etat_historique().peut_annuler);
}

#[test]
fn conflit_refuse_et_entree_retiree() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let id = creer(&b, TypeNouvelle::Lecture, "Origine", None, None);
    b.renommer_liste(&id, "Renommée").unwrap();
    // Modification faite en dehors de l'historique (autre poste, transfert…).
    let mut s = Store::open_existing(&cfg(&b)).unwrap();
    let snap = s.list_rows().unwrap();
    let mut rows = snap.rows.clone();
    let r = rows.iter_mut().find(|r| r.id == id).unwrap();
    r.xml = r.xml.replace("Renommée", "Renommée ailleurs");
    r.name = "Renommée ailleurs".into();
    s.save_list_rows(&rows, snap.counter).unwrap();
    let modifiee = lignes(&b);

    let res = annuler(&b);
    assert!(!res.ok && res.libelle == "Renommer la liste", "{res:?}");
    assert!(res.message.unwrap().contains("modifiée depuis"));
    assert_eq!(lignes(&b), modifiee, "rien n'est écrit");
    // L'entrée inapplicable est retirée ; l'action d'avant (création) reste annulable.
    let e = b.etat_historique();
    assert_eq!((e.taille, e.libelle.as_deref()), (1, Some("Créer la liste")));
}

#[test]
fn pile_plafonnee_a_vingt_actions() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let id = creer(&b, TypeNouvelle::Lecture, "N0", None, None);
    for n in 1..=24 {
        b.renommer_liste(&id, &format!("N{n}")).unwrap();
    }
    let e = b.etat_historique();
    assert_eq!((e.taille, TAILLE_MAX), (20, 20));
    // 20 annulations : retour à « N4 » (les 5 plus anciennes actions sont oubliées).
    for _ in 0..20 {
        assert!(annuler(&b).ok);
    }
    assert_eq!(nom_de(&b, &id), "N4");
    assert!(!b.etat_historique().peut_annuler);
}

#[test]
fn rien_d_empile_si_rien_n_a_change() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let l = creer(&b, TypeNouvelle::Lecture, "L", None, Some(vec![id_livre(0, 1)]));
    let n = b.etat_historique().taille;
    // Livre déjà présent : rien n'est écrit.
    let r = b.ajouter_livres_liste(&l, vec![id_livre(0, 1)], None).unwrap();
    assert!(r.sauvegarde.is_none());
    // Déjà en tête : rien à décaler.
    b.decaler_livres_liste(&l, vec![id_livre(0, 1)], true).unwrap();
    // Même nom.
    b.renommer_liste(&l, "L").unwrap();
    assert_eq!(b.etat_historique().taille, n);
}

#[test]
fn echec_d_ecriture_n_empile_rien() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    assert!(b.renommer_liste("introuvable", "X").is_err());
    assert!(b
        .creer_liste(&DemandeCreation {
            type_liste: TypeNouvelle::Lecture,
            nom: Some("X".into()),
            parent: Some("pas-un-dossier".into()),
            position: None,
            livres: None,
            apres_liste: None,
        })
        .is_err());
    assert_eq!(b.etat_historique().taille, 0);
}

#[test]
fn trop_de_lignes_ne_s_empile_pas_et_vide_la_pile() {
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    b.historique().definir_lignes_max(3);
    let id = creer(&b, TypeNouvelle::Lecture, "Un", None, None);
    assert_eq!(b.etat_historique().taille, 1);
    // Supprimer un dossier de 3 listes (4 lignes) dépasse le plafond de 3.
    let dossier = creer(&b, TypeNouvelle::Dossier, "D", None, None);
    for n in 0..3 {
        creer(&b, TypeNouvelle::Lecture, &format!("S{n}"), Some(&dossier), None);
    }
    assert_eq!(b.etat_historique().taille, 5);
    b.supprimer_liste(&dossier, None).unwrap();
    assert_eq!(b.etat_historique().taille, 0, "pile vidée, rien d'empilé");
    assert_eq!(nom_de(&b, &id), "Un");
}

#[test]
fn pile_videe_au_changement_de_cle() {
    let h = Historique::nouveau();
    h.empiler("A", "cle1", Inverse::Listes(DeltaListes::default()));
    h.empiler("B", "cle1", Inverse::Listes(DeltaListes::default()));
    assert_eq!(h.taille(), 2);
    h.vider_si_autre("cle1");
    assert_eq!(h.taille(), 2);
    h.vider_si_autre("cle2");
    assert_eq!(h.taille(), 0);
    h.empiler("A", "cle1", Inverse::Listes(DeltaListes::default()));
    h.empiler("B", "cle2", Inverse::Listes(DeltaListes::default()));
    assert_eq!(h.taille(), 1, "empiler depuis une autre bibliothèque vide d'abord");
}

#[test]
fn la_notification_suit_chaque_changement() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    let d = tempfile::tempdir().unwrap();
    let b = biblio_autonome(d.path());
    let n = Arc::new(AtomicUsize::new(0));
    let n2 = n.clone();
    b.historique().definir_notification(move |_| {
        n2.fetch_add(1, Ordering::SeqCst);
    });
    let id = creer(&b, TypeNouvelle::Lecture, "L", None, None);
    b.renommer_liste(&id, "M").unwrap();
    assert_eq!(n.load(Ordering::SeqCst), 2);
    annuler(&b);
    assert_eq!(n.load(Ordering::SeqCst), 3);
    b.historique().vider();
    assert_eq!(n.load(Ordering::SeqCst), 4);
}

#[test]
fn comicdb_annulation_et_lecture_seule() {
    let d = tempfile::tempdir().unwrap();
    let (b, xml) = biblio_comicdb(d.path());
    ecriture(&b, true);
    let origine = std::fs::read(&xml).unwrap();
    let rows_origine = comicrust_core::lists_edit::ComicDbLists::read(&xml).unwrap().rows;
    let arbre = b.arbre_listes().unwrap();
    let id = arbre.listes.iter().find(|n| n.type_liste == TypeListe::Lecture).unwrap().id.clone();
    b.renommer_liste(&id, "Nom provisoire").unwrap();
    assert!(std::fs::read(&xml).unwrap() != origine);
    assert!(b.etat_historique().peut_annuler);

    // Option « Lecture et écriture » retirée : annulation indisponible, entrée gardée.
    ecriture(&b, false);
    let e = b.etat_historique();
    assert!(!e.peut_annuler && e.taille == 1 && e.raison_refus.is_some());
    let r = annuler(&b);
    assert!(!r.ok && r.message.is_some());
    assert_eq!(b.etat_historique().taille, 1);

    ecriture(&b, true);
    assert!(annuler(&b).ok);
    // Mêmes listes (lignes et XML de chaque liste) ; le fichier entier n'est pas comparé à l'octet
    // (l'enregistrement de ComicRust réécrit `<ComicLists>`).
    let rows_apres = comicrust_core::lists_edit::ComicDbLists::read(&xml).unwrap().rows;
    assert!(rows_apres == rows_origine, "listes de ComicDb.xml différentes après l'annulation");
}
