//! Vérification statique des gestionnaires d'évènements du front (`frontend/src/**/*.{ts,svelte}`) :
//! la cible d'un évènement n'est pas toujours un élément (évènement envoyé à `document` ou à
//! `window`). Recette tauri-v1.0.7 : `document.dispatchEvent(new KeyboardEvent('keydown', …))`
//! levait « e.target?.closest is not a function ». Les gestionnaires passent par
//! `elementCible` / `cibleDans` (`frontend/src/lib/cible.ts`), seul fichier où ces formes sont
//! permises.

use std::path::{Path, PathBuf};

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

/// Formes interdites : conversion de `target` (`target as HTMLElement`, `as Node`…) ou appel
/// direct d'une méthode d'élément sur `target`.
const INTERDITS: &[&str] = &[
    "target as ",
    "target?.closest(",
    "target.closest(",
    "target?.matches(",
    "target.matches(",
    "target?.tagName",
    "target.tagName",
    "target?.isContentEditable",
    "target.isContentEditable",
];

/// Lignes fautives d'une source (numéro de ligne à partir de 1, forme trouvée).
fn fautes(source: &str) -> Vec<(usize, &'static str)> {
    let mut v = Vec::new();
    for (n, ligne) in source.lines().enumerate() {
        for &f in INTERDITS {
            // `currentTarget` (élément du gestionnaire, toujours un élément) est permis.
            let mut depart = 0;
            while let Some(i) = ligne[depart..].find(f).map(|i| i + depart) {
                let avant = &ligne[..i];
                if !avant.ends_with("current") && !avant.ends_with("related") {
                    v.push((n + 1, f));
                }
                depart = i + f.len();
            }
        }
    }
    v
}

#[test]
fn analyse_des_formes_interdites() {
    assert_eq!(fautes("const t = e.target as HTMLElement;"), [(1, "target as ")]);
    assert_eq!(fautes("\nif (e.target?.closest('input')) return;"), [(2, "target?.closest(")]);
    assert_eq!(fautes("(e.target as HTMLElement | null)?.closest('x')"), [(1, "target as ")]);
    assert!(fautes("const b = e.currentTarget as HTMLButtonElement;").is_empty());
    assert!(fautes("if (cibleDans(e, 'input, select')) return;").is_empty());
    assert!(fautes("const t = e.target; if (t instanceof Element) t.closest('x');").is_empty());
}

#[test]
fn gestionnaires_sans_conversion_de_la_cible() {
    let racine = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/src");
    let mut fichiers = Vec::new();
    fichiers_front(&racine, &mut fichiers);
    assert!(fichiers.len() > 20, "sources du front introuvables : {}", racine.display());
    let utilitaire = racine.join("lib").join("cible.ts");
    assert!(utilitaire.is_file(), "frontend/src/lib/cible.ts absent");
    let mut erreurs = Vec::new();
    for f in fichiers.iter().filter(|f| **f != utilitaire) {
        let source = std::fs::read_to_string(f).unwrap();
        for (n, forme) in fautes(&source) {
            erreurs
                .push(format!("{}:{n} : « {forme} » (utiliser elementCible / cibleDans de lib/cible.ts)", f.display()));
        }
    }
    assert!(erreurs.is_empty(), "cible d'évènement supposée être un élément :\n{}", erreurs.join("\n"));
}
