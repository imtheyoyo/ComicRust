//! Base MySQL de ComicRust comme bibliothèque commune : écrite par les administrateurs, lue par les autres.
//! Ses tables sont dans une base à part : le serveur n'écrit jamais dans celle de ComicRack.

use super::*;
use comicrust_core::chemins::Correspondances;
use comicrust_core::db::Cadre;
use comicrust_core::store::copie::VerrouLong;

/// Lignes de `comics` et de `changes`.
type Tables = (Vec<(String, Option<i64>, Option<String>)>, Vec<(String, i64, i64)>);

impl Decor {
    /// Contenu des tables de ComicRack seulement.
    pub fn comicrack(&mut self) -> Tables {
        let c = &mut self.cr.conn;
        let tables: Vec<String> = c.query("SHOW TABLES").unwrap();
        assert_eq!(tables, ["changes", "comics"], "rien n'est créé dans la base de ComicRack");
        (c.query("SELECT * FROM comics ORDER BY id").unwrap(), c.query("SELECT * FROM changes").unwrap())
    }

    pub fn demande_autonome(&self, revision: u64) -> Value {
        json!({ "revision": revision, "cible": "autonome", "connexion": self.cr.connexion_neuve(), "ecriture": true,
                "comicdb": null, "ouverteAuxComptes": true, "correspondances": [] })
    }

    pub fn bob(&self) -> String {
        let args = json!({ "identifiant": "bob", "motDePasse": MDP, "admin": true });
        self.b.ok(&self.admin, "compte_creer", args);
        Banc::cookie(&self.b.connexion("bob", MDP))
    }

    /// Livres de la base de ComicRust qui portent un avancement.
    pub fn lus_en_base(&mut self) -> u64 {
        let sql = format!(
            "SELECT COUNT(*) FROM {}.comicrust_books WHERE current_page > 0 OR last_page_read > 0 \
             OR opened IS NOT NULL OR open_count > 0",
            self.cr.neuve()
        );
        self.cr.conn.query_first(sql).unwrap().unwrap()
    }

    pub fn verrou_long(&self) -> Option<VerrouLong> {
        let url = std::env::var("COMICRUST_TEST_MYSQL").unwrap();
        let mut cfg = DbConfig::from_connection_string(&url).unwrap();
        cfg.database = self.cr.neuve().into();
        let cadre = Cadre {
            lecture_seule: false,
            correspondances: Some(Correspondances::enregistrees(&[]).unwrap()),
            ..Cadre::default()
        };
        VerrouLong::prendre(&cfg.avec_cadre(cadre)).unwrap()
    }
}

pub fn analyser(b: &Banc, c: &str) {
    let mut flux = b.flux(c);
    b.ok(c, "lancer_scan", json!({}));
    attendre(&mut flux, "event: scan-termine");
}

pub fn finissant(b: &Banc, c: &str, fin: &str) -> String {
    let l = livres(b, c, None);
    let l = l.iter().find(|l| l["fichier"].as_str().unwrap().ends_with(fin)).unwrap_or_else(|| panic!("{fin}"));
    l["id"].as_str().unwrap().to_string()
}

pub fn changer_serie(b: &Banc, c: &str, id: &str, serie: &str) -> u16 {
    let demande = json!({ "ids": [id], "champs": [{ "nom": "Series", "valeur": serie }] });
    b.statut(c, "appliquer_modifications", json!({ "demande": demande }))
}

#[test]
fn base_de_comicrust_partagee() {
    let Some(mut d) = decor_neuf() else { return };
    let comicrack = d.comicrack();
    let mut sans_ecriture = d.demande_autonome(0);
    sans_ecriture["ecriture"] = json!(false);
    assert_eq!(d.b.statut(&d.admin, "base_definir", sans_ecriture), 400);
    let l = d.b.ok(&d.admin, "base_definir", d.demande_autonome(0));
    assert_eq!((&l["cible"], &l["ecriture"], &l["ecriturePossible"]), (&json!("autonome"), &json!(true), &json!(true)));
    assert_eq!((&l["etat"]["enLigne"], &l["etat"]["nbLivres"]), (&json!(true), &json!(0)));
    let suivre = json!({ "source": "commune", "avancement": "comicrack" });
    assert_eq!(d.b.statut(&d.admin, "base_choisir", suivre), 400, "pas une base de ComicRack");
    d.choisir(&d.admin, "commune", "aucun");
    let c = d.b.ok(&d.admin, "capacites", json!({}))["base"].clone();
    for champ in ["modifiable", "listesModifiables", "analyse"] {
        assert_eq!(c[champ], json!(true), "{c}");
    }
    assert!(c.get("motif").is_none() && c["cible"] == "autonome", "{c}");
    d.b.ok(&d.admin, "ajouter_dossier", json!({ "chemin": d.b.chemin("bd") }));

    // Une analyse à la fois, tous serveurs confondus.
    let verrou = d.verrou_long().expect("libre");
    let r = d.b.cmd(&d.admin, "lancer_scan", json!({}));
    assert_eq!(r.statut, 409, "{}", r.texte());
    drop(verrou);
    analyser(&d.b, &d.admin);
    assert_eq!(ids(&d.b, &d.admin, None).len(), 3);

    let (lea, bob) = (d.lea(), d.bob());
    d.choisir(&bob, "commune", "aucun");
    let b = &d.b;
    let (a, prive) = (finissant(b, &bob, "Serie/a.cbz"), finissant(b, &bob, "Prive/b.cbz"));
    assert_eq!(ids(b, &lea, None), std::slice::from_ref(&a));
    let c = b.ok(&lea, "capacites", json!({}))["base"].clone();
    assert_eq!((&c["modifiable"], &c["analyse"]), (&json!(false), &json!(false)));
    for nom in ["lancer_scan", "creer_liste", "appliquer_modifications", "retirer_livres", "ajouter_dossier"] {
        let r = b.cmd(&lea, nom, json!({}));
        assert_eq!((r.statut, r.texte().as_str()), (403, comicrust_core::db::LECTURE_SEULE), "{nom}");
    }

    // Fiche et liste d'un administrateur vues par les autres, chacun dans ses dossiers.
    let mut flux = b.flux(&lea);
    assert_eq!(changer_serie(b, &bob, &a, "Commune"), 200);
    attendre(&mut flux, "event: bibliotheque-modifiee");
    for c in [&d.admin, &lea] {
        attendre_que("fiche modifiée", || livre(b, c, &a)["serie"] == "Commune");
    }
    let demande = json!({ "type": "lecture", "nom": "Partagée", "livres": [prive, a] });
    let liste = b.ok(&bob, "creer_liste", json!({ "demande": demande }))["creee"].as_str().unwrap().to_string();
    attendre(&mut flux, "event: listes-modifiees");
    assert_eq!(ids(b, &lea, Some(&liste)), std::slice::from_ref(&a));
    attendre_que("liste chez l'autre administrateur", || {
        b.ok(&d.admin, "arbre_listes", json!({})).to_string().contains("Partagée")
    });
    // Les deux administrateurs modifient deux fiches en même temps.
    std::thread::scope(|s| {
        s.spawn(|| assert_eq!(changer_serie(b, &d.admin, &a, "Un"), 200));
        s.spawn(|| assert_eq!(changer_serie(b, &bob, &prive, "Deux"), 200));
    });
    for c in [&d.admin, &bob] {
        attendre_que("deux fiches", || livre(b, c, &a)["serie"] == "Un" && livre(b, c, &prive)["serie"] == "Deux");
    }

    // Avancement : par compte, jamais en base, même après une modification de la fiche.
    lire_jusqu_a(b, &lea, &a, 1);
    b.ok(&bob, "marquer_lecture", json!({ "ids": [a, prive], "lu": true }));
    assert_eq!(changer_serie(b, &bob, &a, "Trois"), 200);
    let vus = [&d.admin, &bob, &lea].map(|c| livre(b, c, &a)["pageLue"].clone());
    assert_eq!(vus, [json!(null), json!(3), json!(2)]);
    assert_eq!(livre(b, &bob, &a)["lu"], json!(true));
    assert_eq!(d.lus_en_base(), 0);

    // Fichier disparu : marqué par l'analyse, vu par tous, même si son dossier est maintenant vide.
    std::fs::remove_file(d.b.chemin("bd/Prive/b.cbz")).unwrap();
    analyser(&d.b, &bob);
    attendre_que("manquant", || livre(&d.b, &d.admin, &prive)["manquant"] == json!(true));

    // MySQL arrêté : lecture possible, écriture refusée en 503 ; redémarrage : tout est relu.
    d.cr.relais.couper();
    attendre_que("hors ligne", || d.b.ok(&bob, "etat_base", json!({}))["enLigne"] == json!(false));
    assert_eq!(changer_serie(&d.b, &bob, &a, "Perdue"), 503);
    assert_eq!(d.b.statut(&bob, "lancer_scan", json!({})), 503);
    lire_jusqu_a(&d.b, &bob, &a, 0);
    d.cr.relais.retablir();
    attendre_que("en ligne", || d.b.ok(&bob, "etat_base", json!({}))["enLigne"] == json!(true));
    let Decor { b, cr, .. } = d;
    let b = b.relancer();
    let admin = Banc::cookie(&b.connexion("bob", MDP));
    d = Decor { b, cr, admin };
    d.b.ok(&d.admin, "ouvrir_bibliotheque", json!({}));
    assert_eq!(livre(&d.b, &d.admin, &a)["serie"], "Trois");
    assert_eq!(ids(&d.b, &d.admin, Some(&liste)).len(), 2);
    assert_eq!(d.comicrack(), comicrack, "tables de ComicRack intactes");
}
