//! `new_books` : équivalence de la logique actuelle avec l'ancienne (une recherche `REPLACE`
//! par paquet de 200 ajouts en MySQL, quadratique) sur données synthétiques, et mesure de
//! durée. SQLite dans un dossier temporaire ; MySQL seulement si `COMICRUST_TEST_MYSQL`
//! est définie. Aucune donnée réelle : tous les noms et chemins sont fabriqués ici.

use std::time::Instant;

use super::schema::BOOKS;
use super::tests::{drop_tables, temp_cfg};
use super::*;

/// Copie fidèle de `new_books` d'avant la v1.0.18 (référence de comparaison).
fn new_books_ancien<'a>(
    conn: &mut Conn,
    added: &'a [LibraryBook],
) -> Result<(Vec<&'a LibraryBook>, Vec<String>), Error> {
    let mut known_ids: HashSet<String> = HashSet::new();
    let mut known_keys: HashSet<String> = HashSet::new();
    if added.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    let mysql = conn.engine() == Engine::MySql;
    if !mysql {
        conn.query_each(&format!("SELECT `file` FROM {BOOKS} WHERE `file` IS NOT NULL"), &[], |r| {
            if let Some(f) = r.into_iter().next().and_then(Val::into_text) {
                known_keys.insert(added_file_key(&f));
            }
            Ok(())
        })?;
    }
    for chunk in added.chunks(200) {
        let marks = vec!["?"; chunk.len()].join(",");
        let ids: Vec<Val> = chunk.iter().map(|b| Val::Text(b.id.clone())).collect();
        for r in conn.query(&format!("SELECT `id` FROM {BOOKS} WHERE `id` IN ({marks})"), &ids)? {
            if let Some(id) = r.into_iter().next().and_then(Val::into_text) {
                known_ids.insert(id.to_ascii_lowercase());
            }
        }
        if !mysql {
            continue;
        }
        let mut files: Vec<Val> = vec![Val::Text("\\".into())];
        for f in chunk.iter().filter_map(|b| b.file.as_deref()) {
            let slash = f.replace('\\', "/");
            for v in [slash.nfc().collect::<String>(), slash.nfd().collect()] {
                let v = Val::Text(v);
                if !files.contains(&v) {
                    files.push(v);
                }
            }
        }
        if files.len() == 1 {
            continue;
        }
        let marks = vec!["?"; files.len() - 1].join(",");
        let sql = format!("SELECT `file` FROM {BOOKS} WHERE REPLACE(`file`, ?, '/') IN ({marks})");
        for r in conn.query(&sql, &files)? {
            if let Some(f) = r.into_iter().next().and_then(Val::into_text) {
                known_keys.insert(added_file_key(&f));
            }
        }
    }
    let (mut insert, mut skipped) = (Vec::new(), Vec::new());
    for b in added {
        let new_id = known_ids.insert(b.id.to_ascii_lowercase());
        let new_file = b.file.as_deref().is_none_or(|f| known_keys.insert(added_file_key(f)));
        if new_id && new_file {
            insert.push(b);
        } else {
            skipped.push(b.id.clone());
        }
    }
    Ok((insert, skipped))
}

/// Identifiants (insérés, écartés) d'un résultat de `new_books`.
fn ids(r: (Vec<&LibraryBook>, Vec<String>)) -> (Vec<String>, Vec<String>) {
    (r.0.iter().map(|b| b.id.clone()).collect(), r.1)
}

fn livre(id: &str, file: Option<String>) -> LibraryBook {
    LibraryBook { id: id.into(), file, ..Default::default() }
}

fn id_de(n: usize) -> String {
    format!("cccccccc-0000-0000-0000-{n:012}")
}

/// Chemin synthétique n° `n`.
fn chemin(n: usize) -> String {
    format!(r"Z:\Fictif\Série é {n:06}.cbz")
}

/// Base de `m` livres (un sur sept sans fichier, un sur cinq écrit en NFD) et liste d'ajouts
/// qui mêle nouveautés, doublons dans la liste, identifiants connus (autre casse),
/// fichiers connus (casse, séparateurs, NFC / NFD différents).
fn jeu(m: usize, n: usize) -> (Vec<LibraryBook>, Vec<LibraryBook>) {
    let existants: Vec<LibraryBook> = (0..m)
        .map(|i| {
            let f = match i % 7 {
                0 => None,
                _ if i % 5 == 0 => Some(chemin(i).nfd().collect::<String>()),
                _ => Some(chemin(i)),
            };
            livre(&id_de(i), f)
        })
        .collect();
    let ajouts: Vec<LibraryBook> = (0..n)
        .map(|k| match k % 9 {
            // Nouveau livre, nouveau fichier.
            0..=2 => livre(&id_de(100_000 + k), Some(chemin(100_000 + k))),
            // Fichier connu, autre casse et séparateurs `/`.
            3 => livre(&id_de(100_000 + k), Some(chemin(k % m).to_uppercase().replace('\\', "/"))),
            // Fichier connu écrit en NFC / NFD opposé à celui de la base.
            4 => {
                let c = chemin(k % m);
                livre(&id_de(100_000 + k), Some(if (k % m).is_multiple_of(5) { c } else { c.nfd().collect() }))
            }
            // Identifiant connu (casse différente), fichier neuf.
            5 => livre(&id_de(k % m).to_uppercase(), Some(chemin(200_000 + k))),
            // Doublon dans la liste (même fichier que l'ajout précédent).
            6 => livre(&id_de(300_000 + k), Some(chemin(100_000 + k - 6))),
            // Sans fichier : toujours inséré (sauf identifiant connu).
            7 => livre(&id_de(400_000 + k), None),
            // Même identifiant deux fois dans la liste.
            _ => livre(&id_de(100_000 + k - 8), Some(chemin(500_000 + k))),
        })
        .collect();
    (existants, ajouts)
}

/// Compare ancienne et nouvelle logique sur la base `cfg` (vidée au préalable).
pub(super) fn equivalence_scenario(cfg: &StoreConfig) {
    let mut s = Store::open(cfg).unwrap();
    let (existants, grand) = jeu(700, 450);
    s.upsert(&existants).unwrap();
    // Un seul paquet (≤ 200 : recherche ciblée en MySQL), deux paquets, plus de deux, rien.
    for n in [0, 1, 37, 200, 201, 450] {
        let a = &grand[..n.min(grand.len())];
        let avant = ids(new_books_ancien(&mut s.conn, a).unwrap());
        let apres = ids(new_books(&mut s.conn, a, &mut Passe::default()).unwrap());
        assert_eq!(avant, apres, "{n} ajouts");
        if n == 450 {
            assert!(!avant.0.is_empty() && !avant.1.is_empty(), "le jeu doit mêler insérés et écartés");
        }
    }
}

#[test]
fn new_books_equivalent_sqlite() {
    let (_dir, cfg) = temp_cfg();
    equivalence_scenario(&cfg);
}

/// Mesure (`cargo test -p comicrust-core --release new_books_chrono -- --ignored --nocapture`).
/// `NB_M` livres en base, `NB_N` ajouts (défauts 20 000 et 5 000).
#[test]
#[ignore = "mesure de durée, pas un test de non-régression"]
fn new_books_chrono() {
    let lire = |k: &str, d: usize| std::env::var(k).ok().and_then(|v| v.parse().ok()).unwrap_or(d);
    let (m, n) = (lire("NB_M", 20_000), lire("NB_N", 5_000));
    let (existants, ajouts) = jeu(m, n);
    let mut cfgs = vec![("SQLite", temp_cfg())];
    if let Some(url) = crate::db::tests::test_mysql_url("COMICRUST_TEST_MYSQL absent : mesure MySQL ignorée") {
        let db_cfg = DbConfig::from_connection_string(&url).unwrap();
        drop_tables(&db_cfg);
        let dir = tempfile::tempdir().unwrap();
        cfgs.push(("MySQL", (dir, StoreConfig::MySql(db_cfg))));
    }
    for (nom, (_dir, cfg)) in &cfgs {
        let mut s = Store::open(cfg).unwrap();
        s.upsert(&existants).unwrap();
        let t = Instant::now();
        let avant = ids(new_books_ancien(&mut s.conn, &ajouts).unwrap());
        let t_avant = t.elapsed();
        let t = Instant::now();
        let apres = ids(new_books(&mut s.conn, &ajouts, &mut Passe::default()).unwrap());
        let t_apres = t.elapsed();
        assert_eq!(avant, apres);
        eprintln!("new_books {nom} : {m} en base, {n} ajouts : ancien {t_avant:?}, nouveau {t_apres:?}");
        let _ = BOOKS;
    }
    if let Some((_, (_, StoreConfig::MySql(c)))) = cfgs.get(1) {
        drop_tables(c);
    }
}
