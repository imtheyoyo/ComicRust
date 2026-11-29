# Recette ComicRust Tauri tauri-v1.0.9

| | |
|---|---|
| Version | tauri-v1.0.9 (corrections des observations de la 1.0.8) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.9-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.9-symboles-pdb.zip`, à part) |
| SHA-256 | `055c423af973cc46baf03d7681dca5164e61fa03c780a6277bbcf7f8ef698853` |
| Contenu | Libellé « Fichier absent » sur les piles ; pile standard du rapport de plantage omise sans symboles ; « Lire » désactivé pour les fiches sans fichier |
| Origine | [recette tauri-v1.0.8](tauri-v1.0.8.md) : **GO** du 29/11/2026, 3 observations mineures ; correction demandée par Yoyo le 29/11/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Recette déroulée par Claude via le MCP ; Yoyo pour l'installation si besoin.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| Pile dont le premier livre est sans fichier : `sansFichier` dans le JSON (absent sinon) | `cargo test` | ✅ |
| Rapport de plantage : pile `std` omise quand seules des trames du système sont nommées | `cargo test` | ✅ |
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `svelte-check`, `vite build` | local + CI | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.8 : Réglages ▸ « Rechercher une mise à jour… » ; « Installer » puis « Redémarrer » → Version **1.0.9** (deux copies). Noter : 1.0.9 / 1.0.9

## 2. Piles

- [x] **PI-01 [m]** Copie liée, vue en piles : une pile dont la couverture est une fiche sans fichier affiche « Fichier absent ».

## 3. Rapport de plantage

- [x] **PL-01 [M]** Lancement avec `COMICRUST_SIMULER_PLANTAGE=1` : le rapport contient Build 1.0.9 et la section Adresses, sans pile de lignes `<unknown>` ; fenêtre au lancement suivant inchangée.

## 4. Fiches sans fichier

- [x] **SF-01 [M]** Copie liée, fiche sans fichier sélectionnée : « Lire » grisé dans le panneau de détails et dans le menu contextuel (bulle « Fiche sans fichier : rien à lire ») ; double-clic ou Entrée : message « Fiche sans fichier : rien à lire. », le lecteur ne s'ouvre pas.
- [x] **SF-02 [m]** Lecture enchaînée : en fin de livre, une fiche sans fichier qui suit dans la vue est sautée.

## 5. Non-régression (abrégée)

- [x] **N-01 [B]** Bibliothèque, listes, piles, lecteur (simple, double, PDF), couvertures, édition d'une fiche, scripts : fonctionnement inchangé ; un livre avec fichier s'ouvre normalement.
- [x] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.8](tauri-v1.0.8.md).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| SF-01 | [m] | Le message « Fiche sans fichier : rien à lire. » reste dans la barre d'état après une autre action (recherche, ouverture d'un autre livre) | Version suivante |
| — | [m] | « Ouvrir le dossier du fichier » actif pour une fiche sans fichier (antérieur) | Version suivante |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 3 | 3 | 0 |
| [M] majeurs | 2 | 2 | 0 |
| [m] mineurs | 2 | 2 | 0 |

**Décision :** **GO** du 29/11/2026 (7/7 OK) ; les 2 observations mineures sont corrigées en tauri-v1.0.10 — rapport : [rapports/tauri-v1.0.9-2026-11-29.txt](rapports/tauri-v1.0.9-2026-11-29.txt)
