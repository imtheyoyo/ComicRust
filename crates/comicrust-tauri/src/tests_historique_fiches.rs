//! Tests de l'annulation des actions sur les fiches de livres (`historique_fiches.rs`) : modifier
//! des fiches, marquer lu / non lu, retirer de la bibliothèque, renommer / déplacer des fichiers,
//! appliquer un script. Base SQLite temporaire (CBZ générés ici) ; base MySQL de ComicRack si
//! `COMICRUST_TEST_MYSQL` est définie (base de test seulement).

use crate::avancement::Avancement;
use crate::biblio::{Biblio, ChoixPremierDemarrage, EvenementScan, Groupe, RequeteLivres, SensTri};
use crate::couvertures::cbz_de_test;
use crate::edition::{ChampModifie, DemandeModification, DemandeRenommage, Edition};
use crate::historique::ResultatAnnulation;
use crate::lecteur::Lecteur;
use crate::lecture_etat::marquer_lecture;
use crate::listes::{DemandeCreation, TypeNouvelle};
use crate::manquants::Manquants;
use crate::reglages::Mode;
use crate::scripts::apercu::{Applicateur, Plan};
use comicrust_core::edit::{self, EditTarget, FieldEdit};
use comicrust_core::library::LibraryBook;
use comicrust_core::store::{Store, StoreConfig};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

fn info(serie: &str, numero: &str, editeur: &str) -> String {
    format!(
        "<?xml version=\"1.0\"?><ComicInfo><Series>{serie}</Series><Number>{numero}</Number>\
         <Publisher>{editeur}</Publisher><Year>2020</Year></ComicInfo>"
    )
}

struct Monde {
    _d: tempfile::TempDir,
    data: PathBuf,
    racine: PathBuf,
    biblio: Biblio,
    edition: Edition,
    lecteur: Lecteur,
}

/// Bibliothèque autonome avec trois CBZ analysés ; lecteur branché sur l'historique.
fn monde() -> Monde {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let racine = d.path().join("BD");
    std::fs::create_dir_all(&racine).unwrap();
    let c = [180, 40, 40, 255];
    cbz_de_test(&racine.join("Thalor 01.cbz"), c, 3, Some(&info("Thalor", "1", "Marvel")));
    cbz_de_test(&racine.join("Thalor 02.cbz"), c, 4, Some(&info("Thalor", "2", "Marvel")));
    cbz_de_test(&racine.join("Asteron 01.cbz"), c, 2, Some(&info("Astéron", "1", "Dargaud")));
    let b = Biblio::nouvelle(data.clone());
    b.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    b.ajouter_dossier(&racine.to_string_lossy()).unwrap();
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    b.lancer_scan(Arc::new(move |e| {
        let _ = tx.lock().unwrap().send(e);
    }))
    .unwrap();
    loop {
        match rx.recv_timeout(Duration::from_secs(60)).expect("analyse terminée") {
            EvenementScan::Termine { .. } => break,
            EvenementScan::Erreur { message } => panic!("{message}"),
            _ => {}
        }
    }
    let lecteur = Lecteur::nouveau(data.clone(), b.clone());
    b.brancher_lecteur(lecteur.clone());
    let edition = Edition::nouvelle(b.clone(), lecteur.clone());
    Monde { _d: d, data, racine, biblio: b, edition, lecteur }
}

impl Monde {
    fn id(&self, nom: &str) -> String {
        let base = self.biblio.base().unwrap();
        base.books.iter().find(|x| x.file.as_deref().is_some_and(|f| f.ends_with(nom))).expect(nom).id.clone()
    }

    fn cfg(&self) -> StoreConfig {
        StoreConfig::Sqlite(self.data.join(comicrust_core::store::SQLITE_FILE_NAME))
    }

    /// Fiche telle que la base de ComicRust la relit.
    fn en_base(&self, id: &str) -> LibraryBook {
        Store::open_existing(&self.cfg()).unwrap().get(&[id.to_string()]).unwrap().remove(0)
    }

    fn modifier(&self, ids: &[&str], champs: &[(&str, &str)], ecrire: bool) {
        let dm = DemandeModification {
            ids: ids.iter().map(|s| s.to_string()).collect(),
            champs: champs.iter().map(|(n, v)| ChampModifie { nom: n.to_string(), valeur: v.to_string() }).collect(),
            pages: None,
            versions: Default::default(),
            ecrire_dans_fichier: ecrire,
            confirme: false,
        };
        let r = self.edition.appliquer_modifications(&dm, &|_| {}).unwrap();
        assert!(r.complet, "{}", r.rapport);
    }

    fn annuler(&self) -> ResultatAnnulation {
        self.biblio.annuler_derniere_action().unwrap()
    }
}

fn s(v: &[&str]) -> Vec<String> {
    v.iter().map(|x| x.to_string()).collect()
}

// ───────────────────────────── Fiches ─────────────────────────────

#[test]
fn annuler_une_modification_de_champs() {
    let m = monde();
    let (t1, t2) = (m.id("Thalor 01.cbz"), m.id("Thalor 02.cbz"));
    let (a1, a2) = (m.en_base(&t1), m.en_base(&t2));
    m.modifier(&[&t1, &t2], &[("Series", "Autre"), ("Publisher", "Panini")], false);
    assert_eq!(m.biblio.livre(&t1).unwrap().series.as_deref(), Some("Autre"));
    let e = m.biblio.etat_historique();
    assert_eq!((e.libelle.as_deref(), e.taille, e.peut_annuler), (Some("Modifier 2 livres"), 1, true));

    let r = m.annuler();
    assert!(r.ok && r.libelle == "Modifier 2 livres" && r.message.is_none(), "{r:?}");
    assert_eq!(r.livres.len(), 2, "livres à rafraîchir annoncés");
    for (id, avant) in [(&t1, &a1), (&t2, &a2)] {
        for f in [m.en_base(id), m.biblio.livre(id).unwrap()] {
            assert_eq!((&f.series, &f.publisher), (&avant.series, &avant.publisher), "{id}");
            // Fiche d'avant intégralement rétablie (dont l'état « à écrire dans le fichier »).
            assert_eq!(f.comic_info_is_dirty, avant.comic_info_is_dirty);
        }
    }
    assert_eq!(m.biblio.etat_historique().taille, 0);
    // L'annulation n'est pas vue comme une modification extérieure : aucune écriture « étrangère »
    // n'est détectée par la base (compteurs signalés).
    assert!(m.biblio.etat_historique().libelle.is_none());
}

#[test]
fn modification_sans_changement_ou_refusee_n_empile_rien() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    // Même valeur que l'actuelle : rien n'est écrit.
    m.modifier(&[&t1], &[("Series", "Thalor")], false);
    assert_eq!(m.biblio.etat_historique().taille, 0);
    // Valeur refusée (mois 13) : rien d'écrit, rien d'empilé.
    let dm = DemandeModification {
        ids: s(&[&t1]),
        champs: vec![ChampModifie { nom: "Month".into(), valeur: "13".into() }],
        pages: None,
        versions: Default::default(),
        ecrire_dans_fichier: false,
        confirme: false,
    };
    assert!(m.edition.appliquer_modifications(&dm, &|_| {}).is_err());
    assert_eq!(m.biblio.etat_historique().taille, 0);
}

#[test]
fn livre_modifie_entre_temps_conflit_et_entree_retiree() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    m.modifier(&[&t1], &[("Series", "Première")], false);
    m.modifier(&[&t1], &[("Publisher", "Seconde")], false);
    // Modification faite ailleurs (autre poste) : le compteur de la ligne change.
    let mut st = Store::open_existing(&m.cfg()).unwrap();
    edit::apply_edits(EditTarget::Store(&mut st), &[FieldEdit::set(&t1, "Title", "Ailleurs")]).unwrap();

    let r = m.annuler();
    assert!(!r.ok && r.libelle == "Modifier 1 livre", "{r:?}");
    assert!(r.message.as_deref().unwrap().contains("modifié depuis"), "{r:?}");
    let f = m.en_base(&t1);
    assert_eq!(
        (f.series.as_deref(), f.publisher.as_deref(), f.title.as_deref()),
        (Some("Première"), Some("Seconde"), Some("Ailleurs"))
    );
    // Entrée retirée ; la précédente porte sur la même ligne : conflit aussi (jamais d'écrasement).
    assert_eq!(m.biblio.etat_historique().taille, 1);
    let r = m.annuler();
    assert!(!r.ok);
    assert_eq!(m.biblio.etat_historique().taille, 0);
    assert_eq!(m.en_base(&t1).series.as_deref(), Some("Première"));
}

#[test]
fn comicinfo_ecrit_dans_le_fichier_n_est_pas_restaure_et_le_message_le_dit() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    m.modifier(&[&t1], &[("Series", "Réécrite")], true);
    let e = m.biblio.etat_historique();
    assert_eq!(e.libelle.as_deref(), Some("Modifier 1 livre"));
    let r = m.annuler();
    assert!(r.ok, "{r:?}");
    assert!(r.message.as_deref().unwrap().contains("ComicInfo.xml"), "{r:?}");
    let f = m.en_base(&t1);
    assert_eq!(f.series.as_deref(), Some("Thalor"));
    assert_eq!(f.comic_info_is_dirty, Some(true), "le fichier a gardé les valeurs d'après : fiche « à écrire »");
    // Le fichier garde ce que l'action y a écrit.
    let mut z = zip::ZipArchive::new(std::fs::File::open(m.racine.join("Thalor 01.cbz")).unwrap()).unwrap();
    let mut t = String::new();
    std::io::Read::read_to_string(&mut z.by_name("ComicInfo.xml").unwrap(), &mut t).unwrap();
    assert!(t.contains("<Series>Réécrite</Series>"), "{t}");
}

#[test]
fn plafond_de_fiches_rien_d_empile_et_pile_videe() {
    let m = monde();
    let (t1, t2) = (m.id("Thalor 01.cbz"), m.id("Thalor 02.cbz"));
    m.modifier(&[&t1], &[("Series", "Un")], false);
    assert_eq!(m.biblio.etat_historique().taille, 1);
    m.biblio.historique().definir_lignes_max(1);
    m.modifier(&[&t1, &t2], &[("Publisher", "Deux")], false);
    assert_eq!(m.biblio.etat_historique().taille, 0, "pile vidée, rien d'empilé");
    assert_eq!(m.en_base(&t2).publisher.as_deref(), Some("Deux"));
}

#[test]
fn pile_de_vingt_actions_sur_les_fiches() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    for n in 0..23 {
        m.modifier(&[&t1], &[("Series", &format!("S{n}"))], false);
    }
    assert_eq!(m.biblio.etat_historique().taille, 20);
    for _ in 0..20 {
        assert!(m.annuler().ok);
    }
    assert_eq!(m.en_base(&t1).series.as_deref(), Some("S2"));
}

// ───────────────────────────── Lu / non lu ─────────────────────────────

#[test]
fn annuler_lu_non_lu_avec_avancement_local() {
    let m = monde();
    let t2 = m.id("Thalor 02.cbz");
    let fichier = m.racine.join("Thalor 02.cbz");
    let local = Avancement { page: 1, page_max: 2, pages: 4, relecture: false };
    m.lecteur.fixer_avancement(&fichier, Some(local)).unwrap();
    // Fiche d'avant : page 2 de 4.
    let cfg = m.cfg();
    let mut st = Store::open_existing(&cfg).unwrap();
    st.set_progress(&t2, 2, 2, "2026-01-01T10:00:00").unwrap();
    drop(st);
    // Recharge l'affichage depuis la base.
    m.biblio.ouvrir().unwrap();
    let avant = m.biblio.livre(&t2).unwrap();
    assert_eq!((avant.current_page, avant.last_page_read), (Some(2), Some(2)));

    let bilan = marquer_lecture(&m.biblio, &m.edition, &m.lecteur, &s(&[&t2]), true).unwrap();
    assert_eq!(bilan.modifies, s(&[&t2]));
    let f = m.biblio.livre(&t2).unwrap();
    assert_eq!(f.last_page_read, Some(3));
    assert_eq!(m.lecteur.avancement_de(&fichier).unwrap().page_max, 3);
    assert_eq!(m.biblio.etat_historique().libelle.as_deref(), Some("Marquer comme lu"));

    let r = m.annuler();
    assert!(r.ok, "{r:?}");
    let f = m.en_base(&t2);
    assert_eq!((f.current_page, f.last_page_read), (Some(2), Some(2)));
    assert_eq!(m.biblio.livre(&t2).unwrap().last_page_read, Some(2), "affichage à jour");
    assert_eq!(m.lecteur.avancement_de(&fichier), Some(local), "avancement local remis");

    // Non lu, puis annulation : la lecture revient.
    marquer_lecture(&m.biblio, &m.edition, &m.lecteur, &s(&[&t2]), false).unwrap();
    assert_eq!(m.biblio.etat_historique().libelle.as_deref(), Some("Marquer comme non lu"));
    assert_eq!(m.lecteur.avancement_de(&fichier), None);
    assert!(m.annuler().ok);
    assert_eq!(m.en_base(&t2).last_page_read, Some(2));
    assert_eq!(m.lecteur.avancement_de(&fichier), Some(local));
}

#[test]
fn lu_non_lu_deja_dans_l_etat_ou_refuse_n_empile_rien() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    // Déjà non lu : rien à écrire.
    marquer_lecture(&m.biblio, &m.edition, &m.lecteur, &s(&[&t1]), false).unwrap();
    assert_eq!(m.biblio.etat_historique().taille, 0);
    // Livre inconnu : erreur, rien d'empilé.
    assert!(marquer_lecture(&m.biblio, &m.edition, &m.lecteur, &s(&["inconnu"]), true).is_err());
    assert_eq!(m.biblio.etat_historique().taille, 0);
}

#[test]
fn lecture_modifiee_depuis_conflit() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    marquer_lecture(&m.biblio, &m.edition, &m.lecteur, &s(&[&t1]), true).unwrap();
    // Le livre est lu ensuite dans ComicRust (la ligne change).
    Store::open_existing(&m.cfg()).unwrap().set_progress(&t1, 0, 2, "2026-02-02T10:00:00").unwrap();
    let r = m.annuler();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("modifié depuis"), "{r:?}");
    assert_eq!(m.en_base(&t1).last_page_read, Some(2), "rien n'est écrasé");
    assert_eq!(m.biblio.etat_historique().taille, 0);
}

#[test]
fn lecteur_ouvert_refuse_l_annulation_et_garde_l_entree() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    marquer_lecture(&m.biblio, &m.edition, &m.lecteur, &s(&[&t1]), true).unwrap();
    let o = m.lecteur.ouvrir_livre(&t1).unwrap();
    let r = m.annuler();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("ouvert dans le lecteur"), "{r:?}");
    assert_eq!(m.biblio.etat_historique().taille, 1, "refus passager : entrée gardée");
    m.lecteur.fermer_livre(&o.jeton).unwrap();
}

// ───────────────────────────── Retrait de la bibliothèque ─────────────────────────────

fn requete(liste: Option<&str>) -> RequeteLivres {
    RequeteLivres {
        recherche: None,
        tri: "fichier".into(),
        sens_tri: SensTri::Asc,
        groupe: Some(Groupe::Aucun),
        debut: 0,
        nombre: 100,
        liste: liste.map(str::to_string),
        serie: None,
        filtre: None,
    }
}

#[test]
fn annuler_un_retrait_memes_identifiants_et_listes_retrouvees() {
    let m = monde();
    let (t1, t2, a1) = (m.id("Thalor 01.cbz"), m.id("Thalor 02.cbz"), m.id("Asteron 01.cbz"));
    let liste = m
        .biblio
        .creer_liste(&DemandeCreation {
            type_liste: TypeNouvelle::Lecture,
            nom: Some("À lire".into()),
            parent: None,
            position: None,
            livres: Some(s(&[&t1, &t2])),
            apres_liste: None,
        })
        .unwrap()
        .creee
        .unwrap();
    let avant = m.en_base(&t1);
    let service = Manquants::nouveau(m.biblio.clone(), Arc::new(|_| {}));
    let bilan = service.retirer(&s(&[&t1, &t2]), true).unwrap();
    assert!(bilan.annulable && bilan.nb == 2, "{bilan:?}");
    assert_eq!(m.biblio.etat_historique().libelle.as_deref(), Some("Retirer 2 livres de la bibliothèque"));
    assert!(m.biblio.livre(&t1).is_none());
    assert_eq!(m.biblio.lister(&requete(Some(&liste))).unwrap().total, 0, "livres retirés des listes");
    assert_eq!(m.biblio.lister(&requete(None)).unwrap().total, 1);

    let r = m.annuler();
    assert!(r.ok, "{r:?}");
    assert_eq!(m.biblio.lister(&requete(None)).unwrap().total, 3);
    assert_eq!(m.biblio.lister(&requete(Some(&liste))).unwrap().total, 2, "listes de lecture retrouvées");
    let retour = m.en_base(&t1);
    assert_eq!(retour.id, t1, "même identifiant");
    assert_eq!((retour.series, retour.file, retour.file_size), (avant.series, avant.file, avant.file_size));
    assert!(m.biblio.livre(&a1).is_some());
    // Les fichiers n'ont jamais été touchés.
    assert!(m.racine.join("Thalor 01.cbz").is_file());
}

#[test]
fn retrait_deja_revenu_par_analyse_est_un_conflit() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    let service = Manquants::nouveau(m.biblio.clone(), Arc::new(|_| {}));
    service.retirer(&s(&[&t1]), true).unwrap();
    // L'analyse des dossiers retrouve le fichier et recrée la fiche (autre identifiant).
    let (tx, rx) = mpsc::channel();
    let tx = Mutex::new(tx);
    m.biblio
        .lancer_scan(Arc::new(move |e| {
            let _ = tx.lock().unwrap().send(e);
        }))
        .unwrap();
    while !matches!(rx.recv_timeout(Duration::from_secs(60)).unwrap(), EvenementScan::Termine { .. }) {}
    assert_eq!(m.biblio.lister(&requete(None)).unwrap().total, 3);
    let r = m.annuler();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("déjà revenu"), "{r:?}");
    assert_eq!(m.biblio.lister(&requete(None)).unwrap().total, 3, "pas de doublon");
    assert_eq!(m.biblio.etat_historique().taille, 0);
}

#[test]
fn retrait_trop_gros_n_est_pas_annulable() {
    let m = monde();
    let (t1, t2) = (m.id("Thalor 01.cbz"), m.id("Thalor 02.cbz"));
    m.modifier(&[&t1], &[("Series", "Avant")], false);
    m.biblio.historique().definir_lignes_max(1);
    let service = Manquants::nouveau(m.biblio.clone(), Arc::new(|_| {}));
    let bilan = service.retirer(&s(&[&t1, &t2]), true).unwrap();
    assert!(!bilan.annulable);
    assert_eq!(m.biblio.etat_historique().taille, 0, "pile vidée");
}

// ───────────────────────────── Renommer / déplacer ─────────────────────────────

fn demande_renommage(ids: &[&str], dossier: &Path) -> DemandeRenommage {
    DemandeRenommage {
        ids: s(ids),
        modele: "{publisher}/{series} #{number:000}".into(),
        dossier_cible: Some(dossier.to_string_lossy().into()),
        apercu: false,
        confirme: false,
    }
}

#[test]
fn annuler_un_renommage_fichier_fiche_et_dossier_cree() {
    let m = monde();
    let (t1, t2) = (m.id("Thalor 01.cbz"), m.id("Thalor 02.cbz"));
    let (a1, a2) = (m.en_base(&t1), m.en_base(&t2));
    let cible = m.racine.parent().unwrap().join("Rangé");
    let r = m.edition.renommer_deplacer(&demande_renommage(&[&t1, &t2], &cible), &|_| {}).unwrap();
    assert!(r.bilan.unwrap().complet);
    assert!(cible.join("Marvel").join("Thalor #001.cbz").is_file() && !m.racine.join("Thalor 01.cbz").exists());
    assert_eq!(m.biblio.etat_historique().libelle.as_deref(), Some("Renommer ou déplacer 2 fichiers"));

    let rep = m.annuler();
    assert!(rep.ok, "{rep:?}");
    assert!(m.racine.join("Thalor 01.cbz").is_file() && m.racine.join("Thalor 02.cbz").is_file());
    assert!(!cible.join("Marvel").join("Thalor #001.cbz").exists());
    assert!(!cible.exists(), "dossiers créés par l'action retirés (vides)");
    for (id, avant) in [(&t1, &a1), (&t2, &a2)] {
        for f in [m.en_base(id), m.biblio.livre(id).unwrap()] {
            assert_eq!((&f.file, f.file_size), (&avant.file, avant.file_size), "{id}");
        }
    }
    assert_eq!(m.biblio.etat_historique().taille, 0);
}

#[test]
fn dossier_cree_non_vide_est_conserve() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    let cible = m.racine.parent().unwrap().join("Rangé");
    m.edition.renommer_deplacer(&demande_renommage(&[&t1], &cible), &|_| {}).unwrap();
    // Un fichier de l'utilisateur est arrivé dans le dossier créé : il n'est jamais supprimé.
    std::fs::write(cible.join("Marvel").join("perso.txt"), b"a moi").unwrap();
    assert!(m.annuler().ok);
    assert!(m.racine.join("Thalor 01.cbz").is_file());
    assert_eq!(std::fs::read(cible.join("Marvel").join("perso.txt")).unwrap(), b"a moi");
}

#[test]
fn renommage_refuse_si_l_origine_est_occupee() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    let cible = m.racine.parent().unwrap().join("Rangé");
    m.edition.renommer_deplacer(&demande_renommage(&[&t1], &cible), &|_| {}).unwrap();
    let nouveau = cible.join("Marvel").join("Thalor #001.cbz");
    let apres = m.en_base(&t1);
    // Un autre fichier a pris l'emplacement d'origine.
    std::fs::write(m.racine.join("Thalor 01.cbz"), b"autre fichier").unwrap();
    let r = m.annuler();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("occupé"), "{r:?}");
    assert_eq!(std::fs::read(m.racine.join("Thalor 01.cbz")).unwrap(), b"autre fichier", "jamais écrasé");
    assert!(nouveau.is_file(), "le fichier déplacé n'a pas bougé");
    assert_eq!(m.en_base(&t1).file, apres.file, "fiche inchangée");
    assert_eq!(m.biblio.etat_historique().taille, 0, "conflit : entrée retirée");
}

#[test]
fn renommage_refuse_si_le_fichier_deplace_a_disparu() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    let cible = m.racine.parent().unwrap().join("Rangé");
    m.edition.renommer_deplacer(&demande_renommage(&[&t1], &cible), &|_| {}).unwrap();
    std::fs::remove_file(cible.join("Marvel").join("Thalor #001.cbz")).unwrap();
    let r = m.annuler();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("n'existe plus"), "{r:?}");
    assert!(!m.racine.join("Thalor 01.cbz").exists());
}

// ───────────────────────────── Script ─────────────────────────────

#[test]
fn annuler_un_script_fiches_et_renommage() {
    let m = monde();
    let (t1, a1) = (m.id("Thalor 01.cbz"), m.id("Asteron 01.cbz"));
    let (av_t1, av_a1) = (m.en_base(&t1), m.en_base(&a1));
    let applicateur = Applicateur { biblio: m.biblio.clone(), edition: m.edition.clone(), lecteur: m.lecteur.clone() };
    let nouveau_t1 = m.racine.join("Thalor renommé.cbz");
    let nouveau_a1 = m.racine.join("Sous").join("Asteron renommé.cbz");
    let plan = Plan {
        edits: vec![FieldEdit::set(&t1, "Series", "Par script")],
        renames: vec![
            (m.biblio.livre(&t1).unwrap(), nouveau_t1.clone()),
            (m.biblio.livre(&a1).unwrap(), nouveau_a1.clone()),
        ],
        write_info: Vec::new(),
        ..Default::default()
    };
    let r = applicateur.appliquer(&plan, &AtomicBool::new(false), &|_| {});
    assert!(r.complet(), "{:?}", r.problemes(|i| i.to_string()));
    m.biblio.empiler_script("Mon script", &r, &Default::default());
    let e = m.biblio.etat_historique();
    assert_eq!(e.libelle.as_deref(), Some("Appliquer le script Mon script"));
    assert!(nouveau_t1.is_file() && nouveau_a1.is_file());

    let rep = m.annuler();
    assert!(rep.ok, "{rep:?}");
    assert!(m.racine.join("Thalor 01.cbz").is_file() && m.racine.join("Asteron 01.cbz").is_file());
    assert!(!nouveau_t1.exists() && !nouveau_a1.exists() && !m.racine.join("Sous").exists());
    let (f1, fa) = (m.en_base(&t1), m.en_base(&a1));
    assert_eq!((&f1.series, &f1.file), (&av_t1.series, &av_t1.file));
    assert_eq!((&fa.series, &fa.file), (&av_a1.series, &av_a1.file));
    assert_eq!(m.biblio.livre(&t1).unwrap().file, av_t1.file);
}

#[test]
fn script_sans_changement_ou_en_echec_n_empile_rien() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    let applicateur = Applicateur { biblio: m.biblio.clone(), edition: m.edition.clone(), lecteur: m.lecteur.clone() };
    let plan = Plan { edits: vec![FieldEdit::set(&t1, "Series", "Thalor")], ..Default::default() };
    let r = applicateur.appliquer(&plan, &AtomicBool::new(false), &|_| {});
    m.biblio.empiler_script("Rien", &r, &Default::default());
    assert_eq!(m.biblio.etat_historique().taille, 0);
    let r = crate::scripts::apercu::Resultat { fatal: Some("lecture seule".into()), ..Default::default() };
    m.biblio.empiler_script("Échec", &r, &Default::default());
    assert_eq!(m.biblio.etat_historique().taille, 0);
}

// ───────────────────────────── Enchaînement des annulations ─────────────────────────────

#[test]
fn modifier_retirer_puis_annuler_les_deux_dans_l_ordre() {
    let m = monde();
    let (t1, t2) = (m.id("Thalor 01.cbz"), m.id("Thalor 02.cbz"));
    let avant = m.en_base(&t1);
    m.modifier(&[&t1, &t2], &[("Series", "Modifiée")], false);
    let service = Manquants::nouveau(m.biblio.clone(), Arc::new(|_| {}));
    service.retirer(&s(&[&t1]), true).unwrap();
    assert_eq!(m.biblio.etat_historique().taille, 2);
    // Retrait annulé : la ligne revient avec un nouveau compteur ; la modification reste annulable.
    assert!(m.annuler().ok);
    assert_eq!(m.en_base(&t1).series.as_deref(), Some("Modifiée"));
    let r = m.annuler();
    assert!(r.ok, "{r:?}");
    assert_eq!(m.en_base(&t1).series, avant.series);
    assert_eq!(m.en_base(&t2).series.as_deref(), Some("Thalor"));
}

#[test]
fn modifier_puis_renommer_puis_annuler_les_deux() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    m.modifier(&[&t1], &[("Series", "Modifiée")], false);
    let cible = m.racine.parent().unwrap().join("Rangé");
    m.edition.renommer_deplacer(&demande_renommage(&[&t1], &cible), &|_| {}).unwrap();
    assert!(m.annuler().ok);
    assert!(m.racine.join("Thalor 01.cbz").is_file());
    assert_eq!(m.en_base(&t1).series.as_deref(), Some("Modifiée"));
    assert!(m.annuler().ok);
    assert_eq!(m.en_base(&t1).series.as_deref(), Some("Thalor"));
    assert!(m.racine.join("Thalor 01.cbz").is_file());
}

#[test]
fn lecture_seule_refuse_et_garde_l_entree() {
    let m = monde();
    let t1 = m.id("Thalor 01.cbz");
    m.modifier(&[&t1], &[("Series", "Modifiée")], false);
    // Source passée en lecture seule (ComicDb.xml) : ici simulée par l'absence de bibliothèque
    // modifiable via la raison de refus de la cible.
    let e = m.biblio.etat_historique();
    assert!(e.peut_annuler && e.raison_refus.is_none());
    // Opération en cours (garde d'édition prise) : refus passager, entrée gardée.
    let _garde = m.biblio.prendre_edition().unwrap();
    let r = m.annuler();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("opération"), "{r:?}");
    assert_eq!(m.biblio.etat_historique().taille, 1);
}

// ───────────────────────────── ComicRack MySQL ─────────────────────────────

fn fiche_ce(id: &str, fichier: &Path, serie: &str) -> String {
    format!(
        "<ComicBook Id=\"{id}\" File=\"{}\"><Series>{serie}</Series><Number>1</Number><PageCount>10</PageCount>\
         <MyExtra a=\"1\">inconnu</MyExtra></ComicBook>",
        fichier.display()
    )
}

#[test]
fn mysql_comicrack_annulation_des_fiches() {
    use crate::edition::LECTURE_SEULE_COMICRACK;
    use crate::reglages::{self, ReglagesEdition};
    use comicrust_core::db::{ComicDatabase, DbConfig};
    use mysql::prelude::Queryable;
    // Garde commune du cœur : base « …test… » seulement.
    let Some(url) = comicrust_core::db::test_mysql_url("COMICRUST_TEST_MYSQL absent : test MySQL ignoré") else {
        return;
    };
    let cfg = DbConfig::from_connection_string(&url).unwrap();
    let opts = mysql::OptsBuilder::new()
        .ip_or_hostname(Some(cfg.host.clone()))
        .tcp_port(cfg.port)
        .user(Some(cfg.user.clone()))
        .pass(Some(cfg.password.clone()))
        .db_name(Some(cfg.database.clone()));
    let Ok(mut conn) = mysql::Conn::new(opts) else {
        eprintln!("MySQL de test injoignable : test ignoré");
        return;
    };
    let _verrou = crate::tests_transfert::verrou_mysql();
    let d = tempfile::tempdir().unwrap();
    let (id1, id2) = ("5f0c1a2b-0000-4000-8000-0000000000b1", "5f0c1a2b-0000-4000-8000-0000000000b2");
    conn.query_drop("DROP TABLE IF EXISTS comics").unwrap();
    conn.query_drop("DROP TABLE IF EXISTS changes").unwrap();
    conn.query_drop(
        "Create table changes (id varchar(40) not null primary key, update_counter bigint default 0, delete_counter bigint default 0)",
    )
    .unwrap();
    conn.query_drop(
        "Create table comics (id varchar(40) not null primary key, update_counter bigint default 0, data mediumtext)",
    )
    .unwrap();
    conn.exec_drop("Insert into changes values (?, 10, 0)", (comicrust_core::db::write::STORAGE_GUID,)).unwrap();
    for (n, id) in [id1, id2].iter().enumerate() {
        let f = d.path().join(format!("livre{n}.cbz"));
        conn.exec_drop("Insert into comics values (?, ?, ?)", (id, 5 + n as i64, fiche_ce(id, &f, "Thalor"))).unwrap();
    }
    let ligne = |c: &mut mysql::Conn, id: &str| -> (String, i64) {
        c.exec_first::<(String, i64), _, _>("Select data, update_counter from comics where id = ?", (id,))
            .unwrap()
            .unwrap()
    };

    let data = d.path().join("data");
    let b = Biblio::nouvelle(data.clone());
    b.installer(Mode::Comicrack, ComicDatabase::load(&cfg, None).unwrap(), None);
    b.installer_comicrack_mysql(cfg.clone());
    let lecteur = Lecteur::nouveau(data.clone(), b.clone());
    b.brancher_lecteur(lecteur.clone());
    let e = Edition::nouvelle(b.clone(), lecteur.clone());
    let dm = |champs: &[(&str, &str)]| DemandeModification {
        ids: s(&[id1, id2]),
        champs: champs.iter().map(|(n, v)| ChampModifie { nom: n.to_string(), valeur: v.to_string() }).collect(),
        pages: None,
        versions: Default::default(),
        ecrire_dans_fichier: false,
        confirme: false,
    };

    // Lecture seule : rien n'est modifié, rien n'est empilé.
    assert_eq!(e.appliquer_modifications(&dm(&[("Series", "X")]), &|_| {}).unwrap_err(), LECTURE_SEULE_COMICRACK);
    assert_eq!(b.etat_historique().taille, 0);
    // Déplacement coupé noté avant le passage en lecture seule : le fichier n'est pas touché, la note reste.
    let ici = d.path().join("ailleurs.cbz");
    std::fs::write(&ici, "contenu").unwrap();
    let journal = data.join(crate::deplacements::FICHIER);
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(
        &journal,
        serde_json::json!([{ "source": b.source_des_notes(), "livre": id1, "de": d.path().join("livre0.cbz"), "vers": &ici }])
            .to_string(),
    )
    .unwrap();
    b.reprendre_deplacements();
    assert!(ici.is_file() && journal.is_file() && !d.path().join("livre0.cbz").exists());

    reglages::enregistrer_reglages_edition(
        &data,
        ReglagesEdition { ecriture_comicrack: Some(true), ..Default::default() },
    )
    .unwrap();
    b.reprendre_deplacements();
    assert!(!ici.exists() && !journal.exists() && d.path().join("livre0.cbz").is_file());
    // Modifier, puis annuler : valeurs d'avant, éléments inconnus intacts.
    assert!(e.appliquer_modifications(&dm(&[("Series", "Modifiée")]), &|_| {}).unwrap().complet);
    assert!(ligne(&mut conn, id1).0.contains("<Series>Modifiée</Series>"));
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Modifier 2 livres"));
    let r = b.annuler_derniere_action().unwrap();
    assert!(r.ok, "{r:?}");
    let (xml, compteur) = ligne(&mut conn, id1);
    assert!(xml.contains("<Series>Thalor</Series>") && !xml.contains("Modifiée"), "{xml}");
    assert!(xml.contains("<MyExtra a=\"1\">inconnu</MyExtra>"), "{xml}");
    assert!(compteur > 10);
    assert_eq!(b.livre(id1).unwrap().series.as_deref(), Some("Thalor"), "affichage à jour");

    // Modifié dans ComicRack entre-temps : conflit, rien d'écrit (même pour le livre non touché).
    assert!(e.appliquer_modifications(&dm(&[("Series", "Encore")]), &|_| {}).unwrap().complet);
    conn.exec_drop("Update comics set update_counter = update_counter + 100 where id = ?", (id1,)).unwrap();
    let r = b.annuler_derniere_action().unwrap();
    assert!(!r.ok && r.message.as_deref().unwrap().contains("modifié depuis"), "{r:?}");
    assert!(ligne(&mut conn, id1).0.contains("<Series>Encore</Series>"));
    assert!(ligne(&mut conn, id2).0.contains("<Series>Encore</Series>"), "tout ou rien");
    assert_eq!(b.etat_historique().taille, 0);

    // Lu puis annulation : CurrentPage / LastPageRead retirés (valeurs d'avant : absentes).
    let bilan = marquer_lecture(&b, &e, &lecteur, &s(&[id2]), true).unwrap();
    assert_eq!(bilan.modifies.len(), 1, "{bilan:?}");
    assert!(ligne(&mut conn, id2).0.contains("<LastPageRead>9</LastPageRead>"));
    assert_eq!(b.etat_historique().libelle.as_deref(), Some("Marquer comme lu"));
    assert!(b.annuler_derniere_action().unwrap().ok);
    let (xml, _) = ligne(&mut conn, id2);
    assert!(!xml.contains("<LastPageRead>9") && !xml.contains("<CurrentPage>9"), "{xml}");
    assert!(xml.contains("<PageCount>10</PageCount>"), "{xml}");
}

/// `n` fichiers et leurs fiches ; de quoi les ranger dans `Neuf/`.
fn a_ranger(d: &Path, n: usize) -> (Biblio, Applicateur, Plan) {
    let (data, bd) = (d.join("data"), d.join("BD"));
    std::fs::create_dir_all(&bd).unwrap();
    std::fs::write(bd.join("autre.txt"), "").unwrap();
    let livres: Vec<LibraryBook> = (0..n)
        .map(|i| {
            let f = bd.join(format!("{i}.cbz"));
            std::fs::write(&f, format!("contenu {i}")).unwrap();
            LibraryBook { id: format!("id-{i}"), file: Some(f.display().to_string()), ..Default::default() }
        })
        .collect();
    let b = Biblio::nouvelle(data.clone());
    b.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    let cfg = StoreConfig::Sqlite(data.join(comicrust_core::store::SQLITE_FILE_NAME));
    Store::open_existing(&cfg).unwrap().upsert(&livres).unwrap();
    b.ouvrir().unwrap();
    let lecteur = Lecteur::nouveau(data, b.clone());
    b.brancher_lecteur(lecteur.clone());
    let edition = Edition::nouvelle(b.clone(), lecteur.clone());
    let a = Applicateur { biblio: b.clone(), edition, lecteur };
    let livre = |i: usize| b.livre(&format!("id-{i}")).unwrap();
    let renames = (0..n).map(|i| (livre(i), bd.join(format!("Neuf/{i}.cbz")))).collect();
    (b, a, Plan { renames, ..Default::default() })
}

fn ranger(b: &Biblio, a: &Applicateur, plan: &Plan) {
    let r = a.appliquer(plan, &AtomicBool::new(false), &|_| {});
    assert_eq!(r.moves.len(), plan.renames.len(), "{:?}", r.rename_errors);
    b.empiler_script("x", &r, &Default::default());
}

/// Mesure : 2 000 renommages puis leur annulation (`--ignored --nocapture`).
#[test]
#[ignore = "mesure de durée"]
fn mesure_renommages_et_annulation() {
    let d = tempfile::tempdir().unwrap();
    let (b, a, plan) = a_ranger(d.path(), 2000);
    let t = std::time::Instant::now();
    ranger(&b, &a, &plan);
    println!("application : {:?}", t.elapsed());
    let t = std::time::Instant::now();
    assert!(b.annuler_derniere_action().unwrap().ok);
    println!("annulation : {:?}", t.elapsed());
}

/// Le journal des déplacements est écrit une fois au début et une fois à la fin, quel que soit le nombre de fichiers.
#[test]
fn journal_des_deplacements_ecrit_par_lot() {
    use crate::deplacements::{ECRITURES, FICHIER};
    let d = tempfile::tempdir().unwrap();
    let (b, a, plan) = a_ranger(d.path(), 30);
    for _ in 0..2 {
        ECRITURES.set(0);
        ranger(&b, &a, &plan);
        assert_eq!(ECRITURES.get(), 2, "application");
        ECRITURES.set(0);
        assert!(b.annuler_derniere_action().unwrap().ok);
        assert_eq!(ECRITURES.get(), 2, "annulation");
        assert!(!d.path().join("data").join(FICHIER).exists());
    }
}

const DOSSIER_ENFANT: &str = "COMICRUST_ESSAI_COUPURE";

/// Processus tué par le test suivant.
#[test]
#[ignore = "lancé par tue_en_plein_lot_puis_repare"]
fn enfant_a_tuer() {
    let Some(d) = std::env::var_os(DOSSIER_ENFANT) else { return };
    let (b, a, plan) = a_ranger(Path::new(&d), 1500);
    ranger(&b, &a, &plan);
    std::fs::write(Path::new(&d).join("applique"), "").unwrap();
    let _ = b.annuler_derniere_action();
}

/// Serveur tué net pendant un lot, à l'aller ou au retour : à l'ouverture suivante, chaque fichier est où sa fiche le dit.
#[test]
fn tue_en_plein_lot_puis_repare() {
    for retour in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let mut enfant = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--ignored", "--exact", "tests_historique_fiches::enfant_a_tuer"])
            .env(DOSSIER_ENFANT, d.path())
            .stdout(std::process::Stdio::null())
            .spawn()
            .unwrap();
        let ranges = || std::fs::read_dir(d.path().join("BD/Neuf")).map_or(0, |l| l.count());
        let atteint = || match retour {
            false => ranges() >= 200,
            true => d.path().join("applique").exists() && ranges() <= 1200,
        };
        let debut = std::time::Instant::now();
        while !atteint() {
            assert!(debut.elapsed() < Duration::from_secs(120));
        }
        enfant.kill().unwrap();
        enfant.wait().unwrap();
        let journal = d.path().join("data").join(crate::deplacements::FICHIER);
        let b = Biblio::nouvelle(d.path().join("data"));
        b.ouvrir().unwrap();
        for l in &b.base().unwrap().books {
            assert!(Path::new(l.file.as_deref().unwrap()).is_file(), "retour {retour} : {l:?}");
        }
        assert!(!journal.exists(), "tout est repris");
    }
}

/// Bibliothèque rouverte : chaque fichier est où sa fiche le dit, et rien n'est resté noté.
fn rouvrir_et_verifier(d: &Path) -> Biblio {
    let b = Biblio::nouvelle(d.join("data"));
    b.ouvrir().unwrap();
    for l in &b.base().unwrap().books {
        assert!(Path::new(l.file.as_deref().unwrap()).is_file(), "{l:?}");
    }
    assert!(!d.join("data").join(crate::deplacements::FICHIER).exists());
    b
}

/// Base SQLite de ces essais.
fn sqlite(d: &Path) -> rusqlite::Connection {
    rusqlite::Connection::open(d.join("data").join(comicrust_core::store::SQLITE_FILE_NAME)).unwrap()
}

const REFUS: &str = "CREATE TRIGGER refus BEFORE UPDATE ON comicrust_books BEGIN SELECT RAISE(ABORT, 'refus'); END;";

/// Fait `action` pendant que la base est verrouillée. Dès que `atteint` : `coupure`, puis la base refuse l'écriture attendue.
fn base_refusee_pendant<T: Send>(
    d: &Path,
    action: impl FnOnce() -> T + Send,
    atteint: impl Fn() -> bool,
    coupure: impl FnOnce(),
) -> T {
    let c = sqlite(d);
    std::thread::scope(|s| {
        c.execute_batch(&format!("BEGIN IMMEDIATE; {REFUS}")).unwrap();
        let r = s.spawn(action);
        let debut = std::time::Instant::now();
        while !atteint() {
            assert!(debut.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        coupure();
        c.execute_batch("COMMIT").unwrap();
        r.join().unwrap()
    })
}

/// Partage perdu entre le renommage et la fiche, base qui refuse l'écriture : réparé une fois le partage revenu.
#[test]
fn partage_perdu_pendant_un_deplacement() {
    for retour in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (b, a, plan) = a_ranger(d.path(), 1);
        let (bd, loin) = (d.path().join("BD"), d.path().join("loin"));
        b.ajouter_dossier(bd.to_str().unwrap()).unwrap();
        if retour {
            ranger(&b, &a, &plan);
        }
        let attendu = bd.join(if retour { "0.cbz" } else { "Neuf/0.cbz" });
        let action = || {
            if retour {
                assert!(!b.annuler_derniere_action().unwrap().ok);
            } else {
                let r = a.appliquer(&plan, &AtomicBool::new(false), &|_| {});
                assert_eq!((r.moves.len(), r.rename_errors.len()), (0, 1));
            }
        };
        base_refusee_pendant(
            d.path(),
            action,
            || attendu.is_file(),
            || {
                // Windows : refusé tant que l'autre fil a encore le fichier ouvert.
                let debut = std::time::Instant::now();
                while std::fs::rename(&bd, &loin).is_err() {
                    assert!(debut.elapsed() < Duration::from_secs(5));
                    std::thread::sleep(Duration::from_millis(5));
                }
            },
        );
        // Rouverte sans le partage : rien ne se perd.
        Biblio::nouvelle(d.path().join("data")).ouvrir().unwrap();
        assert!(d.path().join("data").join(crate::deplacements::FICHIER).is_file(), "retour {retour}");
        std::fs::rename(&loin, &bd).unwrap();
        rouvrir_et_verifier(d.path());
    }
}

/// La base refuse net et le fichier est revenu : rien ne reste noté, un déplacement refait à la main ne sera pas défait.
#[test]
fn refus_net_ne_laisse_pas_de_note() {
    for retour in [false, true] {
        let d = tempfile::tempdir().unwrap();
        let (b, a, plan) = a_ranger(d.path(), 1);
        if retour {
            ranger(&b, &a, &plan);
        }
        let ou = b.livre("id-0").unwrap().file.unwrap();
        sqlite(d.path()).execute_batch(REFUS).unwrap();
        if retour {
            assert!(!b.annuler_derniere_action().unwrap().ok);
        } else {
            let r = a.appliquer(&plan, &AtomicBool::new(false), &|_| {});
            assert_eq!((r.moves.len(), r.rename_errors.len()), (0, 1));
        }
        assert!(Path::new(&ou).is_file());
        assert!(!d.path().join("data").join(crate::deplacements::FICHIER).exists(), "retour {retour}");
    }
}

/// Coupure pendant l'annulation, fichier revenu mais fiche pas encore écrite : le dossier neuf de chaque livre est encore là.
#[test]
fn coupure_pendant_l_annulation_dans_des_dossiers_neufs() {
    let d = tempfile::tempdir().unwrap();
    let (b, a, mut plan) = a_ranger(d.path(), 3);
    let bd = d.path().join("BD");
    b.ajouter_dossier(bd.to_str().unwrap()).unwrap();
    for (i, (_, vers)) in plan.renames.iter_mut().enumerate() {
        *vers = bd.join(format!("Neuf/{i}/{i}.cbz"));
    }
    ranger(&b, &a, &plan);
    let journal = d.path().join("data").join(crate::deplacements::FICHIER);
    let mut note = String::new();
    let refus = base_refusee_pendant(
        d.path(),
        || b.annuler_derniere_action().unwrap(),
        || (0..3).all(|i| bd.join(format!("{i}.cbz")).is_file()),
        || {
            assert!((0..3).all(|i| bd.join(format!("Neuf/{i}")).is_dir()), "dossiers gardés jusqu'aux fiches");
            note = std::fs::read_to_string(&journal).unwrap();
        },
    );
    assert!(!refus.ok);
    // Remis dans l'état de la coupure : fichiers revenus, dossiers vides, fiches inchangées.
    sqlite(d.path()).execute_batch("DROP TRIGGER refus").unwrap();
    for i in 0..3 {
        std::fs::rename(bd.join(format!("Neuf/{i}/{i}.cbz")), bd.join(format!("{i}.cbz"))).unwrap();
    }
    std::fs::write(&journal, &note).unwrap();
    rouvrir_et_verifier(d.path());
    assert!((0..3).all(|i| bd.join(format!("Neuf/{i}/{i}.cbz")).is_file()), "la fiche fait foi");
}

/// Annulation réussie : dossiers neufs retirés, après les fiches.
#[test]
fn annulation_retire_les_dossiers_neufs() {
    let d = tempfile::tempdir().unwrap();
    let (b, a, mut plan) = a_ranger(d.path(), 3);
    let bd = d.path().join("BD");
    for (i, (_, vers)) in plan.renames.iter_mut().enumerate() {
        *vers = bd.join(format!("Neuf/{i}/{i}.cbz"));
    }
    ranger(&b, &a, &plan);
    assert!(b.annuler_derniere_action().unwrap().ok);
    assert!(!bd.join("Neuf").exists());
    rouvrir_et_verifier(d.path());
}

/// Note périmée dont l'ancien chemin est devenu celui d'un autre livre : rien n'est touché, la note est rayée.
#[test]
fn note_perimee_fichier_d_un_autre_livre() {
    for (contenu, en_place) in [("autre", true), ("contenu 0", true), ("autre", false)] {
        let d = tempfile::tempdir().unwrap();
        let (b, a, plan) = a_ranger(d.path(), 1);
        let bd = d.path().join("BD");
        let journal = d.path().join("data").join(crate::deplacements::FICHIER);
        let (de, vers) = (bd.join("0.cbz"), bd.join("Neuf").join("0.cbz"));
        let note = serde_json::json!([{ "source": b.source_des_notes(), "livre": "id-0", "de": &de, "vers": &vers }]);
        ranger(&b, &a, &plan);
        std::fs::write(&de, contenu).unwrap();
        // Même avec un témoin de copie.
        edit::files::poser_temoin(&vers, &de).unwrap();
        if !en_place {
            std::fs::remove_file(&vers).unwrap();
        }
        let autre = LibraryBook { id: "id-9".into(), file: Some(de.display().to_string()), ..Default::default() };
        let cfg = StoreConfig::Sqlite(d.path().join("data").join(comicrust_core::store::SQLITE_FILE_NAME));
        Store::open_existing(&cfg).unwrap().upsert(&[autre]).unwrap();
        std::fs::write(&journal, note.to_string()).unwrap();
        Biblio::nouvelle(d.path().join("data")).ouvrir().unwrap();
        assert_eq!(std::fs::read_to_string(&de).unwrap(), contenu);
        assert_eq!(vers.is_file(), en_place);
        assert!(!journal.exists());
    }
}
