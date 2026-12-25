//! Fiches de la base ComicRack modifiées par un administrateur (`docs/docker/API.md`, section 11.11).

use super::*;
use comicrust_core::db::LECTURE_SEULE;
use comicrust_tauri::commune::FICHES_SEULEMENT;
use comicrust_tauri::edition::FICHE_CHANGEE;

/// Demande de réglage, écriture demandée ; `confirme` : confirmation explicite.
fn demande(d: &Decor, revision: u64, confirme: bool) -> Value {
    let mut v = d.demande(revision);
    v["ecriture"] = json!(true);
    if confirme {
        v["confirmerEcriture"] = json!(true);
    }
    v
}

/// Administrateur sur la base commune, écriture des fiches activée.
fn en_ecriture() -> Option<Decor> {
    let d = decor()?;
    let l = d.b.ok(&d.admin, "base_definir", demande(&d, 0, true));
    assert_eq!((&l["ecriture"], &l["ecriturePossible"]), (&json!(true), &json!(true)));
    d.choisir(&d.admin, "commune", "aucun");
    Some(d)
}

fn modifier(d: &Decor, id: &str, champ: &str, valeur: &str, versions: Option<&Value>) -> Value {
    let mut dm = json!({ "ids": [id], "champs": [{ "nom": champ, "valeur": valeur }] });
    if let Some(v) = versions {
        dm["versions"] = v.clone();
    }
    d.b.ok(&d.admin, "appliquer_modifications", json!({ "demande": dm }))
}

fn versions(d: &Decor, id: &str) -> Value {
    d.b.ok(&d.admin, "lire_fiches", json!({ "ids": [id] }))["versions"].clone()
}

fn annuler(d: &Decor) -> Value {
    d.b.ok(&d.admin, "annuler_derniere_action", json!({}))
}

fn xml(cr: &mut Comicrack, id: &str) -> String {
    cr.conn.exec_first("SELECT data FROM comics WHERE id = ?", (id,)).unwrap().unwrap()
}

/// Journal général de MySQL, limité aux connexions du serveur à cette base. Sans le droit de l'ouvrir (CI) : `None`.
struct Journal {
    conn: mysql::Conn,
    avant: (String, i64),
    base: String,
    /// Heure du serveur MySQL à l'ouverture : les numéros de connexion resservent après son redémarrage.
    depuis: String,
    /// Le journal est commun au serveur MySQL : un seul essai s'en sert à la fois.
    _seul: MutexGuard<'static, ()>,
}

impl Journal {
    fn ouvrir(cr: &Comicrack) -> Option<Journal> {
        let cfg = DbConfig::from_connection_string(&std::env::var("COMICRUST_TEST_MYSQL").ok()?).ok()?;
        let opts = mysql::OptsBuilder::new().ip_or_hostname(Some(cfg.host)).tcp_port(cfg.port);
        let mut conn =
            mysql::Conn::new(opts.user(Some(cfg.user)).pass(Some(cfg.password)).prefer_socket(false)).ok()?;
        static SEUL: Mutex<()> = Mutex::new(());
        let seul = SEUL.lock().unwrap_or_else(PoisonError::into_inner);
        let avant = conn.query_first("SELECT @@GLOBAL.log_output, @@GLOBAL.general_log").ok()??;
        let depuis = conn.query_first("SELECT CAST(NOW(6) AS CHAR)").ok()??;
        conn.query_drop("SET GLOBAL log_output = 'TABLE'").ok()?;
        conn.query_drop("SET GLOBAL general_log = 1").ok()?;
        Some(Journal { conn, avant, base: cr.base.clone(), depuis, _seul: seul })
    }

    fn requetes(&mut self) -> Vec<String> {
        let lignes: Vec<(i64, String, Vec<u8>)> = self
            .conn
            .exec(
                "SELECT thread_id, command_type, argument FROM mysql.general_log WHERE event_time >= ? ORDER BY event_time",
                (&self.depuis,),
            )
            .unwrap();
        let ici = format!(" on {} ", self.base);
        let texte = |a: &[u8]| format!("{} ", String::from_utf8_lossy(a));
        let fils: std::collections::HashSet<i64> =
            lignes.iter().filter(|(_, c, a)| c == "Connect" && texte(a).contains(&ici)).map(|l| l.0).collect();
        lignes
            .into_iter()
            .filter(|(f, c, _)| fils.contains(f) && ["Query", "Execute", "Prepare"].contains(&c.as_str()))
            .map(|(_, _, a)| texte(&a).trim().to_string())
            .collect()
    }
}

/// Une connexion d'avant l'ouverture, de même numéro et sur la même base, n'est pas prise pour une du serveur.
#[test]
fn journal_limite_a_l_essai() {
    let Some(d) = decor() else { return };
    let ancien = Journal::ouvrir(&d.cr);
    let Some(mut j) = ancien else { return };
    d.b.ok(&d.admin, "base_tester", json!({ "cible": "comicrack", "connexion": d.cr.connexion() }));
    assert!(!j.requetes().is_empty());
    // Ce qui précède est, pour un journal ouvert maintenant, d'un autre temps.
    std::thread::sleep(Duration::from_millis(5));
    j.depuis = j.conn.query_first("SELECT CAST(NOW(6) AS CHAR)").unwrap().unwrap();
    assert_eq!(j.requetes(), Vec::<String>::new());
}

impl Drop for Journal {
    fn drop(&mut self) {
        let _ = self.conn.query_drop(format!("SET GLOBAL general_log = {}", self.avant.1));
        let _ = self.conn.exec_drop("SET GLOBAL log_output = ?", (&self.avant.0,));
    }
}

#[test]
fn choix_explicite_confirme_et_reversible() {
    let Some(mut d) = decor() else { return };
    let avant = d.cr.tout();
    let (b, admin) = (&d.b, d.admin.clone());
    let t = b.ok(&admin, "base_tester", json!({ "cible": "comicrack", "connexion": d.cr.connexion() }));
    assert_eq!(t["ecriture"], json!({ "possible": true, "motif": null }));

    let r = b.cmd(&admin, "base_definir", demande(&d, 0, false));
    assert!(r.statut == 400 && r.texte().contains("confirmation"), "{}", r.texte());
    let mut faux = demande(&d, 0, false);
    faux["confirmerEcriture"] = json!("oui");
    assert_eq!(b.statut(&admin, "base_definir", faux), 400);
    assert_eq!(b.ok(&admin, "base_lire", json!({}))["configuree"], json!(false), "rien d'enregistré");

    // Lecture seule par défaut, et rien de plus pour l'avoir réglée une fois.
    assert_eq!(d.regler()["ecriture"], json!(false));
    assert_eq!(b.statut(&admin, "base_definir", demande(&d, 1, false)), 400);
    assert_eq!(b.ok(&admin, "base_definir", demande(&d, 1, true))["ecriture"], json!(true));
    // Même base, déjà confirmée ; une autre base ne l'est pas.
    assert_eq!(b.ok(&admin, "base_definir", demande(&d, 2, false))["revision"], 3);
    for (champ, v) in [("base", json!("autre_test")), ("port", json!(1)), ("serveur", json!("localhost"))] {
        let mut x = demande(&d, 3, false);
        x["connexion"][champ] = v;
        let r = b.cmd(&admin, "base_definir", x);
        assert!(r.statut == 400 && r.texte().contains("confirmation"), "{champ} : {}", r.texte());
    }
    if d.cr.neuve.is_some() {
        // Passée par la base de ComicRust, elle est à confirmer de nouveau.
        let autre = json!({ "revision": 3, "cible": "autonome", "connexion": d.cr.connexion_neuve(), "ecriture": true,
                            "ouverteAuxComptes": true, "correspondances": [] });
        b.ok(&admin, "base_definir", autre);
        assert_eq!(b.statut(&admin, "base_definir", demande(&d, 4, false)), 400);
        b.ok(&admin, "base_definir", demande(&d, 4, true));
    }
    // Gardé au redémarrage, puis retiré d'un seul geste.
    let Decor { b, cr, .. } = d;
    let b = b.relancer();
    d = Decor { admin: Banc::cookie(&b.connexion("alice", MDP)), b, cr };
    let l = d.b.ok(&d.admin, "base_lire", json!({}));
    assert_eq!(l["ecriture"], json!(true));
    d.choisir(&d.admin, "commune", "aucun");
    assert!(versions(&d, A).is_object());
    d.b.ok(&d.admin, "base_definir", d.demande(l["revision"].as_u64().unwrap()));
    let dm = json!({ "demande": { "ids": [A], "champs": [{ "nom": "Rating", "valeur": "4" }] } });
    let r = d.b.cmd(&d.admin, "appliquer_modifications", dm);
    assert_eq!((r.statut, r.texte().as_str()), (403, LECTURE_SEULE));
    assert_eq!(d.cr.tout(), avant, "base identique");
}

/// Parcours complet : seule la fiche visée change, et MySQL ne reçoit que les deux `UPDATE` prévus.
#[test]
fn seules_les_fiches_modifiees_sont_ecrites() {
    let Some(mut d) = decor() else { return };
    let mut journal = Journal::ouvrir(&d.cr);
    d.b.ok(&d.admin, "base_definir", demande(&d, 0, true));
    d.choisir(&d.admin, "commune", "comicrack");
    let lea = d.lea();
    let comicdb = std::fs::read(d.b.chemin("bd/comicrack/ComicDb.xml")).unwrap();
    let depart = d.cr.tout();
    let c = d.b.ok(&d.admin, "capacites", json!({}))["base"].clone();
    for (champ, v) in
        [("modifiable", true), ("fichesSeulement", true), ("listesModifiables", false), ("analyse", false)]
    {
        assert_eq!(c[champ], json!(v), "{c}");
    }
    assert_eq!(c["motif"], json!(FICHES_SEULEMENT));

    // Tout le reste est refusé à l'administrateur, et tout au compte limité.
    for nom in REFUSEES_COMMUNE.iter().filter(|n| **n != "appliquer_modifications") {
        let r = d.b.cmd(&d.admin, nom, json!({}));
        assert_eq!((r.statut, r.texte().as_str()), (403, FICHES_SEULEMENT), "{nom}");
    }
    let c = d.b.ok(&lea, "capacites", json!({}))["base"].clone();
    assert_eq!((&c["modifiable"], &c["fichesSeulement"]), (&json!(false), &json!(false)));
    assert_eq!(d.b.ok(&lea, "lire_fiches", json!({ "ids": [A] })).get("versions"), None);
    for nom in REFUSEES_COMMUNE {
        let r = d.b.cmd(&lea, nom, json!({}));
        assert_eq!((r.statut, r.texte().as_str()), (403, LECTURE_SEULE), "{nom}");
    }

    // Lire et marquer n'écrivent rien dans la base.
    let o = d.b.ok(&d.admin, "ouvrir_livre", json!({ "id": A }));
    d.b.ok(&d.admin, "enregistrer_avancement", json!({ "jeton": o["jeton"], "page": 2, "termine": true }));
    d.b.ok(&d.admin, "fermer_livre", json!({ "jeton": o["jeton"] }));
    d.b.ok(&d.admin, "marquer_lecture", json!({ "ids": [A, B], "lu": true }));
    d.b.ok(&d.admin, "verifier_manquants", json!({}));
    assert_eq!(d.cr.tout(), depart);

    let r = modifier(&d, A, "Writer", "Auteur Neuf", Some(&versions(&d, A)));
    assert_eq!((&r["complet"], &r["livres"][0]["statut"]), (&json!(true), &json!("ok")), "{r}");
    let mut attendu = depart.clone();
    let x = attendu.0[0].2.as_ref().unwrap().clone();
    let x = x.replace("<PageCount>", "<Writer>Auteur Neuf</Writer><PageCount>");
    let x = x.replace("<Missing>", "<ComicInfoIsDirty>true</ComicInfoIsDirty><Missing>");
    attendu.0[0].1 = Some(2);
    attendu.0[0].2 = Some(x.clone());
    attendu.1[0].1 = 2;
    let apres = d.cr.tout();
    assert_eq!((&apres.0, &apres.1, &apres.2), (&attendu.0, &attendu.1, &attendu.2), "une fiche, et le compteur");
    // L'avancement du compte reste celui du compte.
    assert_eq!(livre(&d.b, &d.admin, A)["fichier"], json!(d.b.chemin("bd/Serie/a.cbz")));
    // Suite immédiate, avant tout sondage.
    let r = modifier(&d, A, "BookOwner", "Moi", Some(&versions(&d, A)));
    assert_eq!(r["complet"], json!(true), "{r}");
    attendre_que("vu par l'autre compte", || livre(&d.b, &lea, A).to_string().contains("Auteur Neuf"));

    // Annulées l'une après l'autre.
    assert_eq!(annuler(&d)["ok"], json!(true));
    assert_eq!(xml(&mut d.cr, A), x);
    assert_eq!(annuler(&d)["ok"], json!(true));
    assert_eq!(
        xml(&mut d.cr, A),
        x.replace("<Writer>Auteur Neuf</Writer>", ""),
        "à écrire dans le fichier, comme ComicRack"
    );
    let fin = d.cr.tout();
    assert_eq!((&fin.0[1..], &fin.2, fin.1[0].2), (&depart.0[1..], &depart.2, 0), "aucune autre fiche, aucune table");
    assert_eq!(std::fs::read(d.b.chemin("bd/comicrack/ComicDb.xml")).unwrap(), comicdb);

    let Some(j) = &mut journal else { return eprintln!("journal général inaccessible : requêtes non vérifiées") };
    let requetes = j.requetes();
    let commence = |r: &str, debuts: &[&str]| debuts.iter().any(|d| r.starts_with(d));
    let ecritures: Vec<&String> = requetes
        .iter()
        .filter(|r| {
            !commence(r, &["SELECT ", "SET SESSION ", "SET TRANSACTION ", "START TRANSACTION", "COMMIT", "ROLLBACK"])
        })
        .collect();
    assert!(ecritures.len() >= 8, "{requetes:?}");
    for r in ecritures {
        let permis = commence(
            r,
            &[
                "UPDATE changes SET update_counter = COALESCE(update_counter, 0) + 1 WHERE id = ",
                "UPDATE comics SET data = ? , update_counter",
                "UPDATE comics SET data = '<?xml",
                "UPDATE comics SET data = ?, update_counter = ? WHERE id = ? AND",
                "UPDATE comics SET data = data, update_counter = update_counter WHERE 1 = 0",
                "UPDATE changes SET update_counter = update_counter WHERE 1 = 0",
            ],
        );
        assert!(permis, "{r}");
    }
}

/// ComicRack ouvert en même temps : ce qu'il a écrit n'est jamais perdu.
#[test]
fn fiche_changee_dans_comicrack_non_ecrasee() {
    let Some(mut d) = en_ecriture() else { return };
    let ouverte = versions(&d, A);
    let neuve = xml(&mut d.cr, A).replace("<Number>1<", "<Number>77<");
    d.cr.ecrire(A, &neuve);
    let avant = d.cr.tout();
    let refuse = |r: Value| {
        assert_eq!(r["complet"], json!(false));
        assert_eq!((&r["livres"][0]["statut"], &r["livres"][0]["message"]), (&json!("erreur"), &json!(FICHE_CHANGEE)));
    };
    // Avant que le serveur ne l'ait vue, avec ou sans version, puis après.
    refuse(modifier(&d, A, "Number", "5", None));
    refuse(modifier(&d, A, "Number", "5", Some(&ouverte)));
    attendre_que("modification vue", || livre(&d.b, &d.admin, A).to_string().contains("77"));
    refuse(modifier(&d, A, "Number", "5", Some(&ouverte)));
    assert_eq!(d.cr.tout(), avant, "base identique");
    // Un livre refusé n'empêche pas l'autre.
    let mut deux = ouverte.clone();
    deux[B] = versions(&d, B)[B].clone();
    let dm = json!({ "ids": [A, B], "champs": [{ "nom": "BookOwner", "valeur": "Moi" }], "versions": deux });
    let r = d.b.ok(&d.admin, "appliquer_modifications", json!({ "demande": dm }));
    assert_eq!((&r["livres"][0]["statut"], &r["livres"][1]["statut"]), (&json!("erreur"), &json!("ok")), "{r}");
    assert_eq!(d.cr.tout().0[0], avant.0[0]);

    // Fiche rouverte : écrite. ComicRack la réécrit ensuite : l'annulation est refusée, sans rien écrire.
    assert_eq!(modifier(&d, A, "Number", "5", Some(&versions(&d, A)))["complet"], json!(true));
    let echo = xml(&mut d.cr, A);
    assert!(echo.contains("<Number>5<"));
    d.cr.ecrire(A, &echo);
    let avant = d.cr.tout();
    let r = annuler(&d);
    assert!(r["ok"] == json!(false) && r.to_string().contains("modifié depuis"), "{r}");
    assert_eq!(d.cr.tout(), avant);
}

/// Utilisateur MySQL sans droit : dit au test et au réglage, rien n'est écrit ni enregistré.
#[test]
fn utilisateur_sans_droit_d_ecrire() {
    let Some(mut d) = decor() else { return };
    let hote: String = d.cr.conn.query_first("SELECT SUBSTRING_INDEX(CURRENT_USER(), '@', -1)").unwrap().unwrap();
    let (nom, base) = (format!("cr_web_{}", std::process::id()), d.cr.base.clone());
    let qui = format!("'{nom}'@'{hote}'");
    let creer = [
        format!("CREATE USER {qui} IDENTIFIED BY 'mdp-de-test'"),
        format!("GRANT SELECT ON {base}.comics TO {qui}"),
        format!("GRANT SELECT ON {base}.changes TO {qui}"),
    ];
    if creer.into_iter().any(|s| d.cr.conn.query_drop(s).is_err()) {
        let _ = d.cr.conn.query_drop(format!("DROP USER IF EXISTS {qui}"));
        return eprintln!("compte MySQL de test sans droit de créer un utilisateur : test ignoré");
    }
    let avant = d.cr.tout();
    let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut x = demande(&d, 0, true);
        x["connexion"]["utilisateur"] = json!(nom);
        x["connexion"]["motDePasse"] = json!("mdp-de-test");
        let t = d.b.ok(&d.admin, "base_tester", json!({ "cible": "comicrack", "connexion": x["connexion"] }));
        assert_eq!((&t["ecriture"]["possible"], &t["nbLivres"]), (&json!(false), &json!(6)));
        assert!(t["ecriture"]["motif"].as_str().unwrap().contains("UPDATE"), "{t}");
        let r = d.b.cmd(&d.admin, "base_definir", x.clone());
        assert!(r.statut == 400 && r.texte().contains("UPDATE") && !r.texte().contains("mdp-de-test"), "{}", r.texte());
        assert_eq!(d.b.ok(&d.admin, "base_lire", json!({}))["configuree"], json!(false));
        // En lecture seule, ces droits suffisent. Avec ceux de la documentation, l'écriture aussi.
        x["ecriture"] = json!(false);
        d.b.ok(&d.admin, "base_definir", x.clone());
        for s in [
            format!("GRANT UPDATE (data, update_counter) ON {base}.comics TO {qui}"),
            format!("GRANT UPDATE (update_counter) ON {base}.changes TO {qui}"),
        ] {
            d.cr.conn.query_drop(s).unwrap();
        }
        (x["ecriture"], x["revision"]) = (json!(true), json!(1));
        d.b.ok(&d.admin, "base_definir", x);
        d.choisir(&d.admin, "commune", "aucun");
        assert_eq!(d.cr.tout(), avant);
        assert_eq!(modifier(&d, A, "Rating", "4", None)["complet"], json!(true));
        // Droit retiré ensuite : le livre est en erreur, avec le motif.
        d.cr.conn.query_drop(format!("REVOKE UPDATE (update_counter) ON {base}.changes FROM {qui}")).unwrap();
        let avant = d.cr.tout();
        let r = modifier(&d, B, "Rating", "4", None);
        assert!(r["livres"][0]["message"].as_str().unwrap().contains("UPDATE"), "{r}");
        assert_eq!(d.cr.tout(), avant);
    }));
    d.cr.conn.query_drop(format!("DROP USER {qui}")).unwrap();
    r.unwrap();
}

/// Le nombre noté par ComicRack compterait des livres que le compte limité ne voit pas.
#[test]
fn bilan_des_listes_d_un_compte_limite() {
    let Some(d) = Decor::commun("aucun") else { return };
    let lea = d.lea();
    let bilan = |c: &str| d.b.ok(c, "bilan_listes", json!({})).as_str().unwrap().to_string();
    let t = bilan(&lea);
    assert!(t.contains("Mixte — ComicRust 1\n"), "{t}");
    assert!(!t.contains("ComicRack") && !t.contains('≠'), "{t}");
    assert!(!d.b.ok(&lea, "arbre_listes", json!({})).to_string().contains("nbComicrack"));
    let t = bilan(&d.admin);
    assert!(t.contains("Mixte — ComicRust 3 / ComicRack "), "{t}");
    assert!(d.b.ok(&d.admin, "arbre_listes", json!({})).to_string().contains("nbComicrack"));
}

/// Un jeton MCP, même d'administrateur, ne modifie pas la base de ComicRack ; il garde le reste.
#[test]
fn mcp_ne_modifie_pas_les_fiches_de_comicrack() {
    let Some(mut d) = en_ecriture() else { return };
    let jeton = jeton(&d.b, &d.admin);
    let avant = d.cr.tout();
    let dm = json!({ "demande": { "ids": [A], "champs": [{ "nom": "Rating", "valeur": "4" }] } });
    let refus = mcp(&d.b, &jeton, "appliquer_modifications", dm);
    assert!(refus.starts_with("403 : ") && refus.contains("ne se modifient pas par MCP"), "{refus}");
    assert_eq!(d.cr.tout(), avant);
    // Ce que l'interface a écrit ne s'annule pas non plus par MCP.
    modifier(&d, A, "Rating", "4", None);
    let ecrit = d.cr.tout();
    assert_eq!(mcp(&d.b, &jeton, "annuler_derniere_action", json!({})), refus);
    assert_eq!(d.cr.tout(), ecrit);
    let c: Value = serde_json::from_str(&mcp(&d.b, &jeton, "capacites", json!({}))).unwrap();
    assert_eq!((&c["base"]["modifiable"], &c["base"]["fichesSeulement"]), (&json!(false), &json!(false)));
    // L'avancement est au compte.
    let marquer = json!({ "ids": [A], "lu": true });
    assert!(!mcp(&d.b, &jeton, "marquer_lecture", marquer).starts_with("403"));
    assert!(mcp(&d.b, &jeton, "annuler_derniere_action", json!({})).contains("\"ok\":true"));
    assert_eq!(d.cr.tout(), ecrit);
    assert_eq!(annuler(&d)["ok"], json!(true), "toujours annulable dans l'interface");
}

// ───────────────────────────── Ancien mot de passe ─────────────────────────────

/// L'ancien mot de passe chiffré quitte `/data` quand MySQL a accepté celui du fichier secret, pas avant.
#[test]
fn ancien_mot_de_passe_retire_apres_une_connexion_reussie() {
    use std::os::unix::fs::PermissionsExt;
    let Some(cr) = Comicrack::nouveau() else { return };
    let b = Banc::regle(Delais::default(), |r, c| {
        let serveur = std::fs::read_to_string(r.join("serveur-mysql")).ok();
        c.mysql_mot_de_passe_fichier = serveur.is_some().then(|| r.join("secret-mysql"));
        c.mysql_serveur = serveur;
    });
    let (port, utilisateur) = (cr.relais.port, cr.utilisateur.clone());
    let serveur = Path::new(&b.chemin("data/serveur")).to_path_buf();
    let secrets = Secrets { cle_data: serveur.join("cle"), ..Default::default() };
    let pour = Destinataire { serveur: "127.0.0.1", port, utilisateur: &utilisateur };
    let chiffre = || json!(secrets.chiffrer(&SECRET, &pour).unwrap());
    let mut reglage = json!({ "revision": 3, "reglage": { "cible": "comicrack",
        "serveur": "127.0.0.1", "port": port, "utilisateur": utilisateur, "base": cr.base, "chiffre": chiffre(),
        "comicdb": null, "ecriture": true, "ouverte_aux_comptes": true,
        "correspondances": [{ "base": r"\\SERVEUR\partage", "dossier": b.chemin("bd") }] } });
    let cote = |base: &str| json!({ "serveur": "127.0.0.1", "port": port, "utilisateur": utilisateur, "base": base, "chiffre": chiffre() });
    let mut migration = json!({ "id": "m1", "compte": "x", "lancee_par": "alice", "source_commune": true,
        "source": { "comicrack": { "connexion": cote(&cr.base), "comicdb": null } },
        // Base disparue depuis : c'est le même utilisateur, donc le même mot de passe.
        "cible": { "comicrust": cote("comicrust_test_disparue") },
        "genre_cible": "mysql", "nature": "import", "correspondances": null,
        "options": { "listes": true, "dossiers": true, "moi": false }, "etape": "echec", "fait": 1, "total": 2,
        "source_texte": "a", "cible_texte": "b", "debut": "x", "fin": null, "message": null, "bilan": null,
        "suiveur": null, "avancement_manque": false });
    let (f1, f2) = (serveur.join("base-commune.json"), serveur.join("migration.json"));
    std::fs::write(&f1, reglage.to_string()).unwrap();
    std::fs::write(&f2, migration.to_string()).unwrap();
    let lire = |f: &Path| -> Value { serde_json::from_slice(&std::fs::read(f).unwrap()).unwrap() };

    // Fichier non déclaré, absent, vide, au contenu faux, pour un autre serveur, ou MySQL arrêté : rien n'est retiré.
    let mut b = b.relancer();
    let (secret, declare) = (b.chemin("secret-mysql"), b.chemin("serveur-mysql"));
    let ici = format!("127.0.0.1:{port}");
    let intact = |quand: &str| {
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(lire(&f1), reglage, "{quand}");
        assert_eq!(lire(&f2), migration, "{quand}");
    };
    intact("non déclaré");
    std::fs::write(&declare, &ici).unwrap();
    for (quand, contenu) in [("absent", None), ("vide", Some("\n")), ("faux", Some("MauvaisMotDePasse43"))] {
        if let Some(c) = contenu {
            std::fs::write(&secret, c).unwrap();
        }
        b = b.relancer();
        intact(quand);
    }
    std::fs::write(&secret, SECRET.as_str()).unwrap();
    std::fs::write(&declare, "127.0.0.1:2").unwrap();
    b = b.relancer();
    intact("autre serveur");
    std::fs::write(&declare, &ici).unwrap();
    cr.relais.couper();
    b = b.relancer();
    intact("MySQL arrêté");
    cr.relais.retablir();

    let _b = b.relancer();
    attendre_que("ancien mot de passe retiré", || {
        ![&f1, &f2].iter().any(|f| std::fs::read_to_string(f).unwrap().contains("chiffre"))
    });
    reglage["reglage"].as_object_mut().unwrap().remove("chiffre");
    migration["source"]["comicrack"]["connexion"].as_object_mut().unwrap().remove("chiffre");
    migration["cible"]["comicrust"].as_object_mut().unwrap().remove("chiffre");
    assert_eq!((lire(&f1), lire(&f2)), (reglage, migration), "le reste du réglage est intact");
    for f in [f1, f2] {
        assert_eq!(std::fs::metadata(f).unwrap().permissions().mode() & 0o777, 0o600);
    }
}
