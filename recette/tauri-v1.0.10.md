# Recette ComicRust Tauri tauri-v1.0.10

| | |
|---|---|
| Version | tauri-v1.0.10 (corrections des observations de la 1.0.9) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.10-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.10-symboles-pdb.zip`, à part) |
| SHA-256 | `4883fc27c14eaff359a5003e24676ed84e2c6ddd30f64239eda926ca99db2e15` |
| Contenu | Message « Fiche sans fichier » passager ; « Ouvrir le dossier du fichier » désactivé pour une fiche sans fichier |
| Origine | [recette tauri-v1.0.9](tauri-v1.0.9.md) : **GO** du 29/11/2026, 2 observations mineures ; correction demandée par Yoyo le 29/11/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Recette déroulée par Claude via le MCP.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.9 : mise à jour intégrée → Version **1.0.10** (deux copies). Noter : 1.0.10 / 1.0.10

## 2. Fiches sans fichier

- [x] **SF-01 [m]** Copie liée : double-clic sur une fiche sans fichier → message « Fiche sans fichier : rien à lire. », effacé seul après environ 5 secondes ; effacé aussi tout de suite par un changement de recherche ou l'ouverture d'un autre livre.
- [x] **SF-02 [m]** Clic droit sur une fiche sans fichier : « Ouvrir le dossier du fichier » grisé (bulle « Fiche sans fichier : aucun dossier à ouvrir ») ; actif pour un livre qui a son fichier.

## 3. Non-régression (abrégée)

- [x] **N-01 [B]** Bibliothèque, listes, piles, lecteur (simple, double, PDF), couvertures « Fichier absent », « Lire » grisé et lecture enchaînée des fiches sans fichier, édition d'une fiche : fonctionnement inchangé.
- [x] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.9](tauri-v1.0.9.md).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | Aucune anomalie | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 3 | 3 | 0 |
| [M] majeurs | 0 | 0 | 0 |
| [m] mineurs | 2 | 2 | 0 |

**Décision :** **GO** du 29/11/2026 (5/5 OK) — rapport : [rapports/tauri-v1.0.10-2026-11-29.txt](rapports/tauri-v1.0.10-2026-11-29.txt)
