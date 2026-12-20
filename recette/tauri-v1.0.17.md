# Recette ComicRust Tauri tauri-v1.0.17

| | |
|---|---|
| Version | tauri-v1.0.17 (corrections de la recette 1.0.16) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.17-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.17-symboles-pdb.zip`, à part) |
| SHA-256 | à renseigner après la publication |
| Contenu | Lisibilité du titre d'un livre manquant dans une ligne sélectionnée du tableau ; espace avant le séparateur du critère de tri sous les titres de la grille |
| Origine | [recette tauri-v1.0.16](tauri-v1.0.16.md), anomalies IC-03 et CL-03 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu, `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | à confirmer |
| Test Playwright : espace avant le séparateur du critère de tri | local | à confirmer |

## 1. Mise à jour

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.0.17.

## 2. Corrections

- [ ] **IC-03 [M]** Tableau, thèmes clair et classique : sélectionner une ligne dont le livre est manquant ; son titre et son avertissement restent lisibles sur le fond de sélection.
- [ ] **CL-03 [m]** Grille triée par pages ou parution : la légende s'affiche « n° 1 · 1 p. » (espace avant le point médian).

## 3. Non-régression

- [ ] **N-01 [M]** Tableau et grille : sélection, thèmes (clair, classique, sombre), filtres rapides et menu « Plus » inchangés.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.16](tauri-v1.0.16.md).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 1 | | |
| [M] majeurs | 2 | | |
| [m] mineurs | 1 | | |

**Décision :** à prononcer (GO / NO-GO).
