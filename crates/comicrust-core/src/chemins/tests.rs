use super::*;
use std::fs;
use std::os::unix::fs::symlink;
use std::time::Duration;

struct Arbre {
    _t: tempfile::TempDir,
    r: PathBuf,
}

impl Arbre {
    fn nouveau(fichiers: &[&str]) -> Self {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().canonicalize().unwrap();
        let a = Arbre { _t: t, r };
        for f in fichiers {
            a.fichier(f);
        }
        a
    }

    fn fichier(&self, f: &str) {
        let p = self.r.join(f);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(p, "x").unwrap();
    }

    fn table(&self, lignes: &[(&str, &str)]) -> Correspondances {
        Correspondances::enregistrees(&self.lignes(lignes)).unwrap()
    }

    fn lignes(&self, lignes: &[(&str, &str)]) -> Vec<Correspondance> {
        lignes.iter().map(|(b, d)| Correspondance { base: b.to_string(), dossier: self.r.join(d) }).collect()
    }

    fn texte(&self, f: &str) -> String {
        self.r.join(f).to_str().unwrap().to_string()
    }

    fn attendre(&self, t: &Correspondances, base: &str, fichier: &str, etat: EtatChemin) {
        let c = t.conversion().convertir(base);
        assert_eq!((c.fichier, c.etat), (Some(self.texte(fichier)), etat), "{base}");
    }
}

fn sans(t: &Correspondances, base: &str) {
    let c = t.conversion().convertir(base);
    assert_eq!((c.fichier, c.etat), (None, EtatChemin::SansCorrespondance), "{base}");
}

use EtatChemin::{Absent, Inconnu, Present};

#[test]
fn prefixes_unc_lettres_et_chemins_unix() {
    let a = Arbre::nouveau(&["bd/Serie/a.cbz", "bd2/BD/Serie/a.cbz", "bd2/BD/Special/s.cbz", "ailleurs/s.cbz"]);
    let t = a.table(&[
        (r"\\SERVEUR\partage\", "bd"),
        (r"\\SERVEUR\archives\BD", "bd2/BD"),
        (r"\\SERVEUR\archives\BD\Special", "ailleurs"),
        (r"\\192.0.2.1\partage", "bd"),
        ("Z:", "bd"),
        ("/vieux/bd", "bd"),
    ]);
    assert_eq!(t.lignes()[0].base, r"\\SERVEUR\partage");
    assert_eq!(t.lignes()[4].base, r"Z:\");
    for base in [
        r"\\SERVEUR\partage\Serie\a.cbz",
        r"\\serveur\PARTAGE\Serie\a.cbz",
        r"\\?\UNC\SERVEUR\partage\Serie\a.cbz",
        "//SERVEUR/partage/Serie/a.cbz",
        r"\\SERVEUR\partage/Serie\a.cbz",
        r"\\192.0.2.1\partage\Serie\a.cbz",
        r"z:\Serie\a.cbz",
        r"\\?\Z:\Serie\a.cbz",
        "/vieux/bd/Serie/a.cbz",
    ] {
        a.attendre(&t, base, "bd/Serie/a.cbz", Present);
    }
    a.attendre(&t, r"\\SERVEUR\archives\bd\Serie\a.cbz", "bd2/BD/Serie/a.cbz", Present);
    a.attendre(&t, r"\\SERVEUR\archives\BD\Special\s.cbz", "ailleurs/s.cbz", Present);
    for base in [
        r"\\SERVEUR\partage2\Serie\a.cbz",
        r"\\SERVEUR\archives\Autre\a.cbz",
        r"\\serveur.local\partage\Serie\a.cbz",
        r"\\SERVEUR\partage",
        r"Y:\Serie\a.cbz",
        r"Z:Serie\a.cbz",
        r"\Serie\a.cbz",
        r"Serie\a.cbz",
        r"\\.\Z:\Serie\a.cbz",
        r"\\?\GLOBALROOT\Serie\a.cbz",
        "",
    ] {
        sans(&t, base);
    }
    // Un préfixe `/...` est exact.
    assert_ne!(t.conversion().convertir("/vieux/BD/Serie/a.cbz").ligne, Some(5));
}

#[test]
fn table_refusee() {
    let a = Arbre::nouveau(&["bd/x.cbz", "prive/x.cbz"]);
    let invalide = |l: &[(&str, &str)]| {
        assert!(matches!(Correspondances::enregistrees(&a.lignes(l)), Err(ErreurCorrespondance::Invalide(_))), "{l:?}")
    };
    for base in
        ["", r"\\SERVEUR", r"\\SERVEUR\", "partage", r"\\SERVEUR\partage\..\x", r"\\SERVEUR\partage\\x", r"\\?\x"]
    {
        invalide(&[(base, "bd")]);
    }
    invalide(&[(r"\\SERVEUR\partage", "bd"), (r"//serveur/PARTAGE/", "bd")]);
    invalide(&vec![(r"\\S\p", "bd"); LIGNES_MAX + 1]);

    let racines = [a.r.join("bd")];
    let valider = |d: &str, deja: &[Correspondance]| {
        Correspondances::valider(&a.lignes(&[(r"\\SERVEUR\partage", d)]), &racines, deja)
    };
    assert!(valider("bd", &[]).is_ok());
    symlink(a.r.join("prive"), a.r.join("bd/lien")).unwrap();
    for d in ["prive", "bd/lien", "prive/absent"] {
        assert!(matches!(valider(d, &[]), Err(ErreurCorrespondance::Interdite(_))), "{d}");
    }
    assert!(matches!(valider("bd/../prive", &[]), Err(ErreurCorrespondance::Invalide(_))));
    assert!(matches!(valider("bd/absent", &[]), Err(ErreurCorrespondance::Invalide(_))));
    assert!(valider("bd/absent", &a.lignes(&[(r"\\X\y", "bd/absent")])).is_ok(), "déjà réglé : gardé");
}

#[test]
fn noms_reels_casse_et_accents() {
    let (nfc, nfd) = ("Epop\u{e9}e", "Epope\u{301}e");
    let a = Arbre::nouveau(&[
        &format!("bd/{nfd}/Tome \u{e9}.cbz"),
        "bd/Exact/a.cbz",
        "bd/Exact/A.cbz",
        "bd/Ambigu/B.cbz",
        "bd/Ambigu/b.CBZ",
        "bd/Straße/x.cbz",
    ]);
    let t = a.table(&[(r"\\SERVEUR\partage", "bd")]);
    let reel = format!("bd/{nfd}/Tome \u{e9}.cbz");
    a.attendre(&t, &format!(r"\\SERVEUR\partage\{nfc}\Tome é.cbz"), &reel, Present);
    a.attendre(&t, &format!(r"\\SERVEUR\partage\{}\TOME E{}.CBZ", nfc.to_uppercase(), '\u{301}'), &reel, Present);
    a.attendre(&t, r"\\SERVEUR\partage\exact\a.cbz", "bd/Exact/a.cbz", Present);
    a.attendre(&t, r"\\SERVEUR\partage\exact\A.cbz", "bd/Exact/A.cbz", Present);
    a.attendre(&t, r"\\SERVEUR\partage\STRASSE\x.cbz", "bd/STRASSE/x.cbz", Absent);
    let c = t.conversion().convertir(r"\\SERVEUR\partage\Ambigu\b.cbz");
    assert_eq!((c.etat, c.ambigu), (Absent, true));
    // Deux formes d'un même accent : l'exact d'abord, sinon ambigu.
    a.fichier(&format!("bd/{nfc}/autre.cbz"));
    a.attendre(&t, &format!(r"\\SERVEUR\partage\{nfc}\autre.cbz"), &format!("bd/{nfc}/autre.cbz"), Present);
    assert!(t.conversion_fraiche().convertir(&format!(r"\\SERVEUR\partage\{}\autre.cbz", nfc.to_uppercase())).ambigu);
}

#[test]
fn etats_et_disque_non_monte() {
    let a = Arbre::nouveau(&["bd/Serie/a.cbz"]);
    fs::create_dir(a.r.join("vide")).unwrap();
    let t = a.table(&[(r"\\S\p", "bd"), (r"\\S\vide", "vide"), (r"\\S\parti", "parti")]);
    a.attendre(&t, r"\\S\p\serie\B.cbz", "bd/Serie/B.cbz", Absent);
    a.attendre(&t, r"\\S\p\Autre\b.cbz", "bd/Autre/b.cbz", Absent);
    a.attendre(&t, r"\\S\p\Serie\a.cbz\b.cbz", "bd/Serie/a.cbz/b.cbz", Absent);
    a.attendre(&t, r"\\S\vide\Serie\a.cbz", "vide/Serie/a.cbz", Inconnu);
    a.attendre(&t, r"\\S\parti\Serie\a.cbz", "parti/Serie/a.cbz", Inconnu);
    assert_eq!(t.presentes(), [true, true, false]);
    // Le disque revient.
    a.fichier("parti/Serie/a.cbz");
    a.attendre(&t, r"\\S\parti\Serie\a.cbz", "parti/Serie/a.cbz", Present);
    // Dossier renommé depuis sa lecture : retrouvé sans vérification.
    fs::rename(a.r.join("parti/Serie"), a.r.join("parti/SERIE")).unwrap();
    a.fichier("parti/SERIE/b.cbz");
    a.attendre(&t, r"\\S\parti\Serie\b.cbz", "parti/SERIE/b.cbz", Present);
    // Fichier disparu : vu par la vérification.
    fs::remove_file(a.r.join("bd/Serie/a.cbz")).unwrap();
    assert_eq!(t.conversion_fraiche().convertir(r"\\S\p\Serie\a.cbz").etat, Absent);
}

/// Aucun composant ne fait sortir du dossier de la ligne.
#[test]
fn aucune_sortie_du_dossier() {
    let a = Arbre::nouveau(&["bd/Serie/a.cbz", "prive/secret.cbz"]);
    symlink(a.r.join("prive"), a.r.join("bd/vers-prive")).unwrap();
    symlink(a.r.join("prive/secret.cbz"), a.r.join("bd/Serie/lien.cbz")).unwrap();
    symlink("../../prive/secret.cbz", a.r.join("bd/Serie/relatif.cbz")).unwrap();
    symlink(a.r.join("bd/Serie"), a.r.join("bd/interne")).unwrap();
    symlink("boucle", a.r.join("bd/boucle")).unwrap();
    symlink("rien", a.r.join("bd/casse")).unwrap();
    symlink("/dev/null", a.r.join("bd/Serie/nul.cbz")).unwrap();
    let _prise = std::os::unix::net::UnixListener::bind(a.r.join("bd/Serie/prise.cbz")).unwrap();
    let t = a.table(&[(r"\\S\p", "bd"), ("/base", "bd")]);
    for suite in [
        r"..\prive\secret.cbz",
        r"Serie\..\..\prive\secret.cbz",
        r"Serie/../../prive/secret.cbz",
        r".\Serie\a.cbz",
        r"Serie\\a.cbz",
        r"\Serie\a.cbz",
        r"Serie\a.cbz\",
        "Serie\\a.cbz\0",
        r"vers-prive\secret.cbz",
        r"VERS-PRIVE\secret.cbz",
        r"Serie\lien.cbz",
        r"Serie\relatif.cbz",
        r"Serie\nul.cbz",
    ] {
        sans(&t, &format!(r"\\S\p\{suite}"));
    }
    sans(&t, "/base/../prive/secret.cbz");
    sans(&t, "/base/Serie/../../prive/secret.cbz");
    a.attendre(&t, r"\\S\p\interne\a.cbz", "bd/interne/a.cbz", Present);
    for f in ["boucle", "casse", r"boucle\a.cbz", r"Serie\prise.cbz"] {
        assert_eq!(t.conversion().convertir(&format!(r"\\S\p\{f}")).etat, Absent, "{f}");
    }
    // `\` est un caractère ordinaire dans un nom Linux : il ne devient pas un séparateur.
    assert_eq!(t.conversion().convertir(r"/base/..\prive\secret.cbz").etat, Absent);
    // Trop long, trop profond.
    sans(&t, &format!(r"\\S\p\{}", "a".repeat(LONGUEUR_MAX)));
    sans(&t, &format!(r"\\S\p\{}a.cbz", r"interne\".repeat(SEGMENTS_MAX)));

    // Contrôle avant ouverture.
    assert_eq!(t.chemin_sur(&a.r.join("bd/interne/a.cbz")), Some(a.r.join("bd/Serie/a.cbz")));
    for f in ["bd/Serie/lien.cbz", "bd/vers-prive/secret.cbz", "bd/../prive/secret.cbz", "bd/Serie/prise.cbz", "bd/x"] {
        assert_eq!(t.chemin_sur(&a.r.join(f)), None, "{f}");
    }
}

/// Un dossier déjà lu puis remplacé par un lien n'est plus suivi.
#[test]
fn dossier_remplace_par_un_lien() {
    let a = Arbre::nouveau(&["bd/Serie/a.cbz", "prive/Serie/a.cbz"]);
    let t = a.table(&[(r"\\S\p", "bd")]);
    a.attendre(&t, r"\\S\p\Serie\a.cbz", "bd/Serie/a.cbz", Present);
    fs::remove_dir_all(a.r.join("bd/Serie")).unwrap();
    symlink(a.r.join("prive/Serie"), a.r.join("bd/Serie")).unwrap();
    assert_eq!(t.chemin_sur(&a.r.join("bd/Serie/a.cbz")), None);
    assert_eq!(t.conversion_fraiche().convertir(r"\\S\p\Serie\a.cbz").etat, EtatChemin::SansCorrespondance);
    // Le dossier de la ligne lui-même.
    fs::rename(a.r.join("bd"), a.r.join("ancien")).unwrap();
    symlink(a.r.join("prive"), a.r.join("bd")).unwrap();
    assert_eq!(t.conversion_fraiche().convertir(r"\\S\p\Serie\a.cbz").etat, Inconnu);
    assert_eq!(t.chemin_sur(&a.r.join("bd/Serie/a.cbz")), None);
}

#[test]
fn chemin_unix_sans_ligne_pris_tel_quel() {
    let a = Arbre::nouveau(&["bd/Serie/a.cbz"]);
    let t = a.table(&[]);
    a.attendre(&t, &a.texte("bd/Serie/a.cbz"), "bd/Serie/a.cbz", Present);
    a.attendre(&t, &a.texte("bd/Serie/A.cbz"), "bd/Serie/A.cbz", Absent);
    a.attendre(&t, &a.texte("bd/parti/a.cbz"), "bd/parti/a.cbz", Absent);
    sans(&t, &a.texte("bd/../bd/Serie/a.cbz"));
    sans(&t, r"\\S\p\Serie\a.cbz");
}

/// Une lecture par dossier, pour tous les comptes ; une relecture par passe au plus.
#[test]
fn une_lecture_par_dossier() {
    let a = Arbre::nouveau(&[]);
    for d in 0..5 {
        for f in 0..40 {
            a.fichier(&format!("bd/S{d}/{f}.cbz"));
        }
    }
    let t = a.table(&[(r"\\S\p", "bd")]);
    let lectures = || t.0.dossiers.acces.swap(0, Ordering::Relaxed) / 2;
    let tous = |t: &Correspondances, fraiche: bool, extra: usize| {
        let mut c = if fraiche { t.conversion_fraiche() } else { t.conversion() };
        for d in 0..5 {
            for f in 0..40 + extra {
                let attendu = if f < 40 { Present } else { Absent };
                assert_eq!(c.convertir(&format!(r"\\S\p\s{d}\{f}.cbz")).etat, attendu);
            }
        }
    };
    std::thread::scope(|s| {
        for _ in 0..4 {
            let t = t.clone();
            s.spawn(move || tous(&t, false, 0));
        }
    });
    assert_eq!(lectures(), 6, "quatre comptes, six dossiers");
    tous(&t, false, 0);
    assert_eq!(lectures(), 0);
    tous(&t, false, 30);
    assert_eq!(lectures(), 6, "150 livres manquants : chaque dossier relu une fois");
    tous(&t, true, 30);
    assert_eq!(lectures(), 6);
}

#[test]
fn ecriture_inverse() {
    let a = Arbre::nouveau(&["bd/Serie/a.cbz", "bd/Special/s.cbz", "bd2/x.cbz"]);
    let t = a.table(&[
        (r"\\SERVEUR\partage", "bd"),
        (r"Z:\", "bd"),
        (r"\\SERVEUR\partage\Special", "bd2"),
        (r"\\SERVEUR\bis", "bd/Serie"),
    ]);
    let v = |f: &str| t.vers_base(&a.r.join(f));
    assert_eq!(v("bd/Nouvelle/é.cbz").unwrap(), r"\\SERVEUR\partage\Nouvelle\é.cbz");
    assert_eq!(v("bd/Serie/b.cbz").unwrap(), r"\\SERVEUR\bis\b.cbz", "dossier le plus précis");
    assert_eq!(v("bd2/x.cbz").unwrap(), r"\\SERVEUR\partage\Special\x.cbz");
    // La première ligne serait relue vers bd2 : la suivante sert.
    assert_eq!(v("bd/Special/s.cbz").unwrap(), r"Z:\Special\s.cbz");
    for nom in ["a:b", "a?", "a*", "a|b", "a<b", "a>b", "a\"b", "a\\b", "a.", "a ", "a\tb"] {
        assert!(v(&format!("bd/{nom}/x.cbz")).unwrap_err().contains("interdit"), "{nom}");
    }
    assert!(v("ailleurs/x.cbz").is_err() && v("bd").is_err());
    assert!(t.vers_base(Path::new("bd/x.cbz")).is_err());
    assert!(t.vers_base(&a.r.join("bd/../bd2/x.cbz")).is_err());

    let mut c = t.conversion();
    let texte = r"\\serveur\PARTAGE\serie/A.cbz";
    assert_eq!(c.texte_a_ecrire(Some(texte), &a.texte("bd/Serie/a.cbz")), Ok(None), "texte d'origine gardé");
    assert_eq!(c.texte_a_ecrire(Some(r"Y:\x.cbz"), r"Y:\x.cbz"), Ok(None));
    assert_eq!(
        c.texte_a_ecrire(Some(texte), &a.texte("bd2/x.cbz")).unwrap().unwrap(),
        r"\\SERVEUR\partage\Special\x.cbz"
    );
    // Sans aucune ligne, la base est en forme du conteneur.
    let vide = a.table(&[]);
    assert_eq!(vide.vers_base(&a.r.join("bd/a:b.cbz")).unwrap(), a.texte("bd/a:b.cbz"));
}

fn base(chemins: &[String]) -> Vec<Option<String>> {
    chemins.iter().cloned().map(Some).chain([None, Some(" ".into())]).collect()
}

#[test]
fn apercu_d_une_table() {
    let a = Arbre::nouveau(&["bd/S/1.cbz", "bd/S/2.cbz", "bd/S/X.cbz", "bd/S/x.CBZ"]);
    fs::create_dir(a.r.join("vide")).unwrap();
    let t = a.table(&[(r"\\SERVEUR\partage", "bd"), (r"\\SERVEUR\vide", "vide")]);
    let mut chemins: Vec<String> = [1, 2, 3].iter().map(|n| format!(r"\\serveur\partage\S\{n}.cbz")).collect();
    chemins.push(r"\\SERVEUR\partage\S\x.cbz".into());
    chemins.extend([r"\\SERVEUR\autre\a.cbz", r"\\serveur\AUTRE\b.cbz", r"Y:\c.cbz"].map(String::from));
    let p = apercu(&t, &base(&chemins), Duration::from_secs(10));
    assert_eq!((p.total, p.sans_fichier, p.couverts, p.sans_correspondance), (9, 2, 4, 3));
    assert_eq!((p.verifies, p.trouves, p.absents, p.ambigus, p.complet), (4, 2, 1, 1, true));
    assert_eq!((p.regles[0].livres, p.regles[0].verifies, p.regles[0].trouves), (4, 4, 2));
    assert_eq!(p.regles[0].exemple.as_ref().unwrap().conteneur, a.texte("bd/S/1.cbz"));
    assert_eq!((p.restes[0].base.as_str(), p.restes[0].livres), (r"\\SERVEUR\autre", 2));
    assert_eq!(p.restes[1].base, r"Y:\");
    let json = serde_json::to_value(&p).unwrap();
    assert!(json["sansCorrespondance"] == 3 && json["regles"][1]["exemple"].is_null());

    let court = apercu(&t, &base(&chemins), Duration::ZERO);
    assert_eq!((court.couverts, court.verifies, court.complet), (4, 0, false));
    // Disque non monté : rien n'est annoncé absent.
    let p = apercu(&t, &base(&[r"\\SERVEUR\vide\S\1.cbz".into()]), Duration::from_secs(10));
    assert_eq!((p.couverts, p.absents, p.complet), (1, 0, false));

    assert_eq!(genre_chemins(&base(&chemins)), GenreChemins::Windows);
    assert_eq!(genre_chemins(&base(&["/bd/a.cbz".into()])), GenreChemins::Conteneur);
    assert_eq!(genre_chemins(&base(&["/bd/a.cbz".into(), r"Z:\a".into()])), GenreChemins::Mixtes);
    assert_eq!(genre_chemins(&base(&[])), GenreChemins::Aucun);
    assert_eq!(prefixes(&base(&chemins))[0], Prefixe { base: r"\\serveur\partage".into(), livres: 4 });
}

#[test]
fn proposition_automatique() {
    let a = Arbre::nouveau(&["bd/leurre.txt", "bd2/leurre.txt"]);
    let mut chemins = Vec::new();
    for s in 0..30 {
        for n in 0..10 {
            a.fichier(&format!("bd/Série {s}/T{n}.cbz"));
            chemins.push(format!(r"\\SERVEUR\partage\Comics\série {s}\t{n}.cbz"));
            if s < 10 {
                a.fichier(&format!("bd2/Stock/BD/Album {s}/T{n}.cbz"));
                chemins.push(format!(r"X:\Album {s}\T{n}.cbz"));
            }
        }
    }
    chemins.extend((0..5).map(|n| format!(r"\\SERVEUR\perdu\S\{n}.cbz")));
    let racines = [a.r.join("bd"), a.r.join("bd2")];
    let p = proposer(&base(&chemins), &racines, LimitesProposition::default());
    let vues: Vec<_> = p.propositions.iter().map(|p| (p.base.as_str(), p.dossier.clone(), p.livres)).collect();
    assert_eq!(vues, [(r"\\SERVEUR\partage\Comics", a.r.join("bd"), 300), (r"X:\", a.r.join("bd2/Stock/BD"), 100)]);
    assert!(p.propositions.iter().all(|p| p.trouves == p.verifies && p.verifies > 0));
    assert_eq!((p.restes.len(), p.restes[0].base.as_str(), p.restes[0].livres), (1, r"\\SERVEUR\perdu", 5));

    // Limites : rien n'est proposé sans vérification.
    for l in [
        LimitesProposition { duree: Duration::ZERO, ..Default::default() },
        LimitesProposition { acces: 0, ..Default::default() },
    ] {
        assert!(proposer(&base(&chemins), &racines, l).propositions.is_empty());
    }
    // Moins de 80 % de fichiers trouvés, ou un seul segment commun : pas de ligne.
    let rares: Vec<String> = (0..20).map(|n| format!(r"\\S\p\Série 1\T{n}.cbz")).collect();
    assert!(proposer(&base(&rares), &racines, LimitesProposition::default()).propositions.is_empty());
    let court = [r"\\S\p\leurre.txt".to_string()];
    assert!(proposer(&base(&court), &racines, LimitesProposition::default()).propositions.is_empty());
    // Déjà en forme du conteneur : rien à faire.
    let justes = [a.texte("bd/Série 1/T1.cbz")];
    assert_eq!(proposer(&base(&justes), &racines, LimitesProposition::default()), Propositions::default());
}

#[test]
fn proposition_bornee_en_acces() {
    let a = Arbre::nouveau(&[]);
    for d in 0..300 {
        a.fichier(&format!("bd/D{d}/x.txt"));
    }
    let chemins: Vec<String> = (0..500).map(|n| format!(r"\\S\p\Serie\{n}.cbz")).collect();
    let p = proposer(&base(&chemins), &[a.r.join("bd")], LimitesProposition { acces: 100, ..Default::default() });
    assert!(p.propositions.is_empty() && p.restes[0].livres == 500);
}
