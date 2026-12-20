# Recette ComicRust Tauri tauri-v1.0.17

| | |
|---|---|
| Version | tauri-v1.0.17 (corrections de la recette 1.0.16) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.17-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.17-symboles-pdb.zip`, à part) |
| SHA-256 | `dafcf1a1d99bdfb8eb264ef0681912080b938a71d61c9d1ede49bb90427a3ed7` |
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
| CI Windows + Ubuntu, `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | ✅ |
| Test Playwright : espace avant le séparateur du critère de tri (ajouté à `accessibilite-v1.0.16`) | écrit, non rejoué en local | — |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.17.

## 2. Corrections

- [x] **IC-03 [M]** Tableau, thèmes clair et classique : sélectionner une ligne dont le livre est manquant ; son titre et son avertissement restent lisibles sur le fond de sélection.
- [x] **CL-03 [m]** Grille triée par pages ou parution : la légende s'affiche « n° 1 · 1 p. » (espace avant le point médian).

## 3. Non-régression

- [x] **N-01 [M]** Tableau et grille : sélection, thèmes (clair, classique, sombre), filtres rapides et menu « Plus » inchangés.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.16](tauri-v1.0.16.md).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 1 | 1 | 0 |
| [M] majeurs | 2 | 2 | 0 |
| [m] mineurs | 1 | 1 | 0 |

Vérifié par pilotage automatique (MCP) le 20/12/2026 sur la copie autonome : mise à jour en 1.0.17 ; légende de la grille triée par pages « n° 25 · 1 p. » avec espace avant le séparateur ; ligne manquante sélectionnée du tableau, titre et avertissement en blanc sur le fond de sélection (contraste 4,55:1 en thème clair, fond orange du thème classique lisible) ; thème sombre rétabli. Toute la recette est faite.

**Décision :** GO prononcé par Yoyo le 20/12/2026.
