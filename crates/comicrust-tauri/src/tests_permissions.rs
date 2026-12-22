//! Permissions par commande (AppManifest Tauri 2, v1.0.20) : la liste des commandes IPC existe en
//! trois endroits qui doivent rester identiques, sans quoi la commande est refusée à l'exécution
//! (« not allowed ») ou une permission reste ouverte pour rien :
//! - `tauri::generate_handler![...]` de `src/app.rs` (ce que Rust sait exécuter) ;
//! - `commandes.txt` (lu par `build.rs`, qui génère `allow-<commande>` / `deny-<commande>`) ;
//! - `capabilities/default.json` (permissions `allow-<commande>` données à la fenêtre `main`).
//!
//! Le front (`frontend/src`, wrappers `appeler('...')` de `lib/api.ts`) ne doit appeler que des
//! commandes de la liste. Test statique : il n'exige pas la fonction `app` (ni Tauri, ni WebView).
//! Procédure d'ajout d'une commande : `docs/tauri/permissions.md`. Le registre des commandes neutres
//! (`commandes/`) est contrôlé par `tests_registre.rs`.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(crate) fn racine() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Commandes de `commandes.txt` (lignes vides et commentaires `#` ignorés).
pub(crate) fn commandes_declarees() -> Vec<String> {
    let texte = std::fs::read_to_string(racine().join("commandes.txt")).expect("commandes.txt illisible");
    texte.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')).map(String::from).collect()
}

/// Chemins complets de `generate_handler![...]` (`crate::x::f`, `f`…), tels qu'écrits dans `app.rs`.
pub(crate) fn chemins_du_gestionnaire(source: &str) -> Vec<String> {
    let debut =
        source.find("generate_handler![").expect("generate_handler! absent de app.rs") + "generate_handler![".len();
    let fin = debut + source[debut..].find(']').expect("generate_handler! non fermé");
    source[debut..fin].split(',').map(|e| e.trim().to_string()).filter(|e| !e.is_empty()).collect()
}

/// Noms de fonctions de `generate_handler![...]` : dernier segment du chemin (`crate::x::f` → `f`).
fn commandes_du_gestionnaire(source: &str) -> Vec<String> {
    chemins_du_gestionnaire(source).iter().map(|e| e.rsplit("::").next().unwrap_or("").trim().to_string()).collect()
}

/// Permissions `allow-…` (sans préfixe de plugin) de `capabilities/default.json`.
fn permissions_de_commandes() -> Vec<String> {
    let texte = std::fs::read_to_string(racine().join("capabilities/default.json")).unwrap();
    let json: serde_json::Value = serde_json::from_str(&texte).unwrap();
    json["permissions"]
        .as_array()
        .expect("permissions absentes")
        .iter()
        .map(|p| p.as_str().expect("permission non textuelle (objet à portée) non prévue").to_string())
        .filter(|p| !p.contains(':'))
        .collect()
}

fn permission_de(commande: &str) -> String {
    format!("allow-{}", commande.replace('_', "-"))
}

/// Commandes appelées par le front : `appeler<…>('nom'` dans les sources `.ts` / `.svelte`
/// (hors simulation : `simule*.ts` ne fait qu'imiter le backend).
fn commandes_du_front(source: &str) -> Vec<String> {
    let mut v = Vec::new();
    let mut reste = source;
    while let Some(i) = reste.find("appeler") {
        reste = &reste[i + "appeler".len()..];
        // Génériques éventuels (`<Foo<Bar>>`) puis `('nom'`.
        let mut profondeur = 0usize;
        let mut apres = reste;
        if apres.starts_with('<') {
            for (k, c) in apres.char_indices() {
                match c {
                    '<' => profondeur += 1,
                    '>' => {
                        profondeur -= 1;
                        if profondeur == 0 {
                            apres = &apres[k + 1..];
                            break;
                        }
                    }
                    _ => {}
                }
            }
        }
        if let Some(nom) = apres.strip_prefix("('").and_then(|a| a.split('\'').next()) {
            if !nom.is_empty() && nom.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_') {
                v.push(nom.to_string());
            }
        }
    }
    v
}

fn fichiers_front(dossier: &Path, sortie: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dossier).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            fichiers_front(&p, sortie);
        } else if p.extension().is_some_and(|x| x == "svelte" || x == "ts") {
            sortie.push(p);
        }
    }
}

fn sans_doublon(nom: &str, liste: &[String]) {
    let ensemble: BTreeSet<_> = liste.iter().collect();
    assert_eq!(ensemble.len(), liste.len(), "{nom} : doublon");
}

#[test]
fn analyse_du_gestionnaire_et_du_front() {
    let src = "x.invoke_handler(tauri::generate_handler![\n  a,\n  crate::m::b,\n  c\n]).setup()";
    assert_eq!(commandes_du_gestionnaire(src), ["a", "b", "c"]);
    let front = "appeler<Foo>('un', {}); await appeler<Record<string, X[]>>('deux_2');\nappeler(`x`); appeler(nom); // appeler ('non')";
    assert_eq!(commandes_du_front(front), ["un", "deux_2"]);
    assert_eq!(permission_de("lire_plantage"), "allow-lire-plantage");
}

#[test]
fn gestionnaire_et_liste_declaree_identiques() {
    let source = std::fs::read_to_string(racine().join("src/app.rs")).unwrap();
    let gestionnaire = commandes_du_gestionnaire(&source);
    let declarees = commandes_declarees();
    assert!(declarees.len() > 100, "commandes.txt presque vide : {}", declarees.len());
    sans_doublon("generate_handler!", &gestionnaire);
    sans_doublon("commandes.txt", &declarees);
    let g: BTreeSet<_> = gestionnaire.iter().collect();
    let d: BTreeSet<_> = declarees.iter().collect();
    let manquantes: Vec<_> = g.difference(&d).collect();
    let superflues: Vec<_> = d.difference(&g).collect();
    assert!(
        manquantes.is_empty(),
        "commandes de generate_handler! absentes de commandes.txt (refusées à l'exécution) : {manquantes:?}"
    );
    assert!(superflues.is_empty(), "commandes de commandes.txt absentes de generate_handler! : {superflues:?}");
}

#[test]
fn capacite_main_autorise_exactement_les_commandes_declarees() {
    let declarees = commandes_declarees();
    let permissions = permissions_de_commandes();
    sans_doublon("capabilities/default.json", &permissions);
    let attendues: BTreeSet<String> = declarees.iter().map(|c| permission_de(c)).collect();
    let presentes: BTreeSet<String> = permissions.iter().cloned().collect();
    let manquantes: Vec<_> = attendues.difference(&presentes).collect();
    let superflues: Vec<_> = presentes.difference(&attendues).collect();
    assert!(manquantes.is_empty(), "permissions manquantes dans capabilities/default.json : {manquantes:?}");
    assert!(superflues.is_empty(), "permissions superflues (aucune commande déclarée) : {superflues:?}");
}

#[test]
fn le_front_n_appelle_que_des_commandes_declarees() {
    let declarees: BTreeSet<String> = commandes_declarees().into_iter().collect();
    let racine_front = racine().join("../../frontend/src");
    let mut fichiers = Vec::new();
    fichiers_front(&racine_front, &mut fichiers);
    assert!(fichiers.len() > 20, "sources du front introuvables : {}", racine_front.display());
    let mut appelees = BTreeSet::new();
    let mut erreurs = Vec::new();
    for f in fichiers.iter().filter(|f| !f.file_name().unwrap().to_string_lossy().starts_with("simule")) {
        for c in commandes_du_front(&std::fs::read_to_string(f).unwrap()) {
            if !declarees.contains(&c) {
                erreurs.push(format!("{} : commande « {c} » non déclarée (commandes.txt)", f.display()));
            }
            appelees.insert(c);
        }
    }
    assert!(appelees.len() > 100, "appels du front non détectés : {}", appelees.len());
    assert!(erreurs.is_empty(), "{}", erreurs.join("\n"));
}
