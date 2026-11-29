//! Vérification statique de l'accessibilité des composants Svelte (`frontend/src/**/*.svelte`),
//! sans navigateur (protocole manuel avec NVDA : `docs/tauri/accessibilite.md`) :
//! - chaque `<button>` dont le texte visible ne contient que des symboles (icône, glyphe, emoji) a un
//!   nom accessible : `aria-label`, `aria-labelledby` ou `title` ;
//! - chaque `<img>` a un attribut `alt` (vide pour une image décorative) ;
//! - la feuille globale respecte `prefers-reduced-motion` et `forced-colors`.
//!
//! Analyse volontairement simple (pas d'analyseur Svelte) : blocs `<script>` et `<style>` retirés,
//! expressions `{…}` lues pour leurs chaînes littérales ; une expression sans littéral (`{libelle}`)
//! compte comme du texte.

use std::path::{Path, PathBuf};

fn dossier_front() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/src")
}

fn fichiers_svelte(dossier: &Path, sortie: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dossier).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            fichiers_svelte(&p, sortie);
        } else if p.extension().is_some_and(|x| x == "svelte") {
            sortie.push(p);
        }
    }
}

/// Retire les blocs `<balise …>…</balise>` (script, style) en gardant les sauts de ligne (numéros).
fn retirer_blocs(source: &str, balise: &str) -> String {
    let mut s = source.to_string();
    let ouverture = format!("<{balise}");
    let fermeture = format!("</{balise}>");
    let mut depart = 0;
    while let Some(i) = s[depart..].find(&ouverture).map(|i| i + depart) {
        let Some(j) = s[i..].find(&fermeture).map(|j| j + i + fermeture.len()) else { break };
        let lignes = "\n".repeat(s[i..j].matches('\n').count());
        s.replace_range(i..j, &lignes);
        depart = i + lignes.len();
    }
    s
}

/// Fin (exclue) d'une balise ouvrante commençant à `debut` (`<`) : premier `>` hors expression
/// `{…}` et hors chaîne d'attribut.
fn fin_balise(s: &str, debut: usize) -> Option<usize> {
    let mut profondeur = 0usize;
    let mut guillemet: Option<char> = None;
    for (k, c) in s[debut..].char_indices() {
        match (guillemet, c) {
            (Some(g), c) if c == g => guillemet = None,
            (Some(_), _) => {}
            (None, '{') => profondeur += 1,
            (None, '}') => profondeur = profondeur.saturating_sub(1),
            (None, '"' | '\'') if profondeur == 0 => guillemet = Some(c),
            (None, '>') if profondeur == 0 => return Some(debut + k + 1),
            _ => {}
        }
    }
    None
}

/// Texte visible d'un contenu de bouton : texte hors balises et hors éléments `aria-hidden`, plus
/// les chaînes littérales des expressions. `None` : texte dynamique (expression sans littéral).
fn texte_visible(contenu: &str) -> Option<String> {
    let mut texte = String::new();
    let mut dynamique = false;
    // Éléments cachés aux lecteurs d'écran : leur texte ne compte pas.
    let sans_caches;
    {
        let mut s = contenu.to_string();
        while let Some(i) = s.find("aria-hidden=\"true\"") {
            let Some(debut) = s[..i].rfind('<') else { break };
            let nom: String = s[debut + 1..].chars().take_while(char::is_ascii_alphanumeric).collect();
            let fermeture = format!("</{nom}>");
            let Some(fin) = s[i..].find(&fermeture).map(|f| f + i + fermeture.len()) else { break };
            s.replace_range(debut..fin, "");
        }
        sans_caches = s;
    }
    let reste: &str = &sans_caches;
    let mut chars = reste.char_indices().peekable();
    while let Some((i, c)) = chars.next() {
        match c {
            '<' => {
                let fin = fin_balise(reste, i).unwrap_or(reste.len());
                while chars.peek().is_some_and(|(k, _)| *k < fin) {
                    chars.next();
                }
            }
            '{' => {
                // Expression : jusqu'à l'accolade fermante correspondante.
                let mut profondeur = 1;
                let mut expr = String::new();
                for (_, c) in chars.by_ref() {
                    match c {
                        '{' => profondeur += 1,
                        '}' => {
                            profondeur -= 1;
                            if profondeur == 0 {
                                break;
                            }
                        }
                        _ => {}
                    }
                    expr.push(c);
                }
                let expr = expr.trim();
                // Blocs de contrôle ({#if}, {:else}, {/if}) : ni texte ni dynamique.
                if expr.starts_with(['#', ':', '/']) {
                    continue;
                }
                let litteraux = litteraux(expr);
                if litteraux.is_empty() {
                    dynamique = true;
                } else {
                    texte.push_str(&litteraux.concat());
                }
            }
            c => texte.push(c),
        }
    }
    if dynamique {
        None
    } else {
        Some(texte)
    }
}

/// Chaînes littérales ('…', "…", `…`) d'une expression JavaScript.
fn litteraux(expr: &str) -> Vec<String> {
    let mut sortie = Vec::new();
    let mut courant: Option<(char, String)> = None;
    for c in expr.chars() {
        match &mut courant {
            Some((g, s)) if c == *g => {
                sortie.push(std::mem::take(s));
                courant = None;
            }
            Some((_, s)) => s.push(c),
            None if matches!(c, '\'' | '"' | '`') => courant = Some((c, String::new())),
            None => {}
        }
    }
    sortie
}

fn a_un_nom(attributs: &str) -> bool {
    ["aria-label=", "aria-label={", "aria-labelledby=", "title=", "{...", "{title}", "{ariaLabel}"]
        .iter()
        .any(|a| attributs.contains(a))
}

/// Problèmes d'un fichier : (ligne, description).
fn verifier_source(source: &str) -> Vec<(usize, String)> {
    let s = retirer_blocs(&retirer_blocs(source, "script"), "style");
    let mut problemes = Vec::new();
    let ligne = |i: usize| s[..i].matches('\n').count() + 1;
    for (i, _) in s.match_indices("<button") {
        if !s[i + 7..].starts_with(|c: char| c.is_whitespace() || c == '>') {
            continue;
        }
        let Some(fin) = fin_balise(&s, i) else { continue };
        let attributs = &s[i..fin];
        let Some(fermeture) = s[fin..].find("</button>").map(|f| f + fin) else { continue };
        let contenu = &s[fin..fermeture];
        if let Some(texte) = texte_visible(contenu) {
            if !texte.chars().any(char::is_alphanumeric) && !a_un_nom(attributs) {
                problemes.push((ligne(i), format!("bouton-icône sans aria-label ni title : {}", contenu.trim())));
            }
        }
    }
    for (i, _) in s.match_indices("<img") {
        let Some(fin) = fin_balise(&s, i) else { continue };
        if !s[i..fin].contains("alt=") && !s[i..fin].contains("{alt}") {
            problemes.push((ligne(i), "image sans attribut alt".into()));
        }
    }
    problemes
}

#[test]
fn analyse_des_boutons() {
    // Bouton-icône sans nom : signalé ; avec aria-label, title ou du texte : accepté.
    assert_eq!(verifier_source("<button onclick={() => { a(); }}>⚙</button>").len(), 1);
    assert_eq!(verifier_source("<button>\n  <span aria-hidden=\"true\">✖</span>\n</button>").len(), 1);
    assert!(verifier_source("<button aria-label=\"Fermer\">✖</button>").is_empty());
    assert!(verifier_source("<button title={t}>✖</button>").is_empty());
    assert!(verifier_source("<button><span aria-hidden=\"true\">📋</span> Copier</button>").is_empty());
    // Expressions : littéraux lus, expression sans littéral = texte dynamique.
    assert_eq!(verifier_source("<button>{ouvert ? '▾' : '▸'}</button>").len(), 1);
    assert!(verifier_source("<button>{copie ? 'Copié ✓' : 'Copier'}</button>").is_empty());
    assert!(verifier_source("<button>{libelle}</button>").is_empty());
    assert!(verifier_source("<button>{#if a}▸{:else}Ouvrir{/if}</button>").is_empty());
    // Blocs script et style ignorés ; images sans alt signalées.
    assert!(verifier_source("<script>const b = '<button>⚙</button>';</script>").is_empty());
    assert_eq!(verifier_source("<img src={u} />").len(), 1);
    assert!(verifier_source("<img src={u} alt=\"\" />").is_empty());
}

#[test]
fn composants_svelte_accessibles() {
    let mut fichiers = Vec::new();
    fichiers_svelte(&dossier_front(), &mut fichiers);
    assert!(fichiers.len() > 20, "composants introuvables dans {}", dossier_front().display());
    let mut problemes = Vec::new();
    for f in &fichiers {
        let source = std::fs::read_to_string(f).unwrap();
        for (ligne, p) in verifier_source(&source) {
            problemes.push(format!("{}:{ligne} : {p}", f.file_name().unwrap().to_string_lossy()));
        }
    }
    assert!(problemes.is_empty(), "accessibilité :\n{}", problemes.join("\n"));
}

#[test]
fn feuille_globale_mouvement_reduit_et_contraste() {
    let css = std::fs::read_to_string(dossier_front().join("app.css")).unwrap();
    assert!(css.contains("@media (prefers-reduced-motion: reduce)"));
    assert!(css.contains("@media (forced-colors: active)"));
    assert!(css.contains("Highlight") && css.contains(":focus-visible"));
}

/// Recette tauri-v1.0.7 : chaque `<img>` de couverture (`urlCouverture`) porte l'action
/// `use:couverture` (`frontend/src/lib/couverture.ts`) : une réponse 404 de `cr-couv` (livre sans
/// fichier) affiche une couverture neutre au lieu de l'icône d'image cassée.
#[test]
fn couvertures_avec_repli_neutre() {
    let mut fichiers = Vec::new();
    fichiers_svelte(&dossier_front(), &mut fichiers);
    let mut vues = 0;
    let mut erreurs = Vec::new();
    for f in &fichiers {
        let source = std::fs::read_to_string(f).unwrap();
        let mut depart = 0;
        while let Some(i) = source[depart..].find("<img").map(|i| i + depart) {
            let fin = fin_balise(&source, i).unwrap_or(source.len());
            let balise = &source[i..fin];
            if balise.contains("urlCouverture") {
                vues += 1;
                if !balise.contains("use:couverture") {
                    let ligne = source[..i].matches('\n').count() + 1;
                    erreurs.push(format!("{}:{ligne}", f.display()));
                }
            }
            depart = fin.max(i + 4);
        }
    }
    assert!(vues >= 6, "couvertures introuvables ({vues})");
    assert!(erreurs.is_empty(), "couverture sans `use:couverture` (icône d'image cassée) :\n{}", erreurs.join("\n"));
}
