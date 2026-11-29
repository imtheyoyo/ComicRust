# Recette ComicRust Tauri tauri-v1.0.8

| | |
|---|---|
| Version | tauri-v1.0.8 (corrections des observations de la 1.0.7) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.8-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.8-symboles-pdb.zip`, à part) |
| SHA-256 | `c1b3709babd3a7ce91ba44bb31d99d4f49aec354af620165440568012deb1028` |
| Contenu | Cache des pages vidé à la fermeture ; rapport de plantage avec adresses `module+0x…`, identifiant de build et symboles publiés à part ; couverture neutre pour les livres sans fichier ; gestionnaires de touches robustes ; exception `cargo deny` RUSTSEC-2026-0620 validée |
| Origine | [recette tauri-v1.0.7](tauri-v1.0.7.md) : **GO** du 29/11/2026, 4 observations mineures ; GO de Yoyo du 29/11/2026 pour leur correction |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Recette déroulée par Claude via le MCP ; Yoyo pour l'installation et le contraste élevé.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| Page terminée après la fermeture d'un livre : jamais remise dans le cache (test qui échoue sans le correctif) | `cargo test` | ✅ |
| Rapport de plantage : adresses `module+0xRVA`, ligne Build, section Adresses | `cargo test` | ✅ |
| Mise à jour intégrée : ne prend jamais le zip de symboles | `cargo test` | ✅ |
| `cr-couv` : 404 immédiat pour un livre sans fichier ; toute image de couverture a le repli neutre | `cargo test` | ✅ |
| Aucun gestionnaire d'événement n'utilise la cible sans vérifier que c'est un élément | `cargo test` (vérification statique) | ✅ |
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `svelte-check`, `vite build` ; PDB produit et absent du zip de l'application | local + CI | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.7 : Réglages ▸ « Rechercher une mise à jour… » ; « Installer » puis « Redémarrer » → Version **1.0.8** (deux copies) ; la mise à jour a pris le zip de l'application, pas celui des symboles. Noter : 1.0.8 / 1.0.8

## 2. Cache des pages

- [x] **CA-01 [M]** Ouvrir plusieurs livres, feuilleter vite, tout fermer : `diagnostic_memoire` (MCP) indique `cachePages.entrees = 0`.

## 3. Rapport de plantage

- [x] **PL-01 [B]** Lancement avec `COMICRUST_SIMULER_PLANTAGE=1` : le rapport contient `Build : 1.0.8 (…)` et des adresses `ComicRust-Tauri.exe+0x…` ; plus de pile entièrement `<unknown>` ; fenêtre au lancement suivant inchangée.
- [x] **PL-02 [m]** Avec le zip de symboles : une adresse du rapport symbolisée (`llvm-symbolizer --obj=ComicRust-Tauri.exe --relative-address 0x…`) pointe vers le code du plantage simulé.

## 4. Livres sans fichier

- [x] **CO-01 [M]** Copie liée : les fiches sans fichier affichent une couverture neutre (« Fichier absent ») au lieu d'une image cassée, dans la grille, les piles, le tableau, le panneau de détails et la fenêtre Infos.
- [x] **CO-02 [m]** Même vérification en thème de contraste Windows.

## 5. Clavier

- [x] **CL-01 [M]** Touches simulées sur `document` (Suppr, Ctrl+Maj+L) dans la bibliothèque et dans le lecteur : aucune erreur JavaScript ajoutée au rapport de plantage.
- [x] **CL-02 [B]** Raccourcis réels inchangés : lecteur (flèches, D, M, T, Échap), recherche `/`, Suppr dans une liste, Ctrl+I.

## 6. Non-régression (abrégée)

- [x] **N-01 [B]** Bibliothèque, listes, lecteur (simple, double, PDF), édition d'une fiche, scripts, mise à jour des scripts : fonctionnement inchangé.
- [x] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.7](tauri-v1.0.7.md).
- RUSTSEC-2026-0620 (curve25519-dalek, pilote MySQL) : exception justifiée dans `deny.toml` (moteur AVX-512 compilé seulement en nightly ; ComicRust est compilé en stable), à retirer dès qu'une version corrigée compatible existe.
- La ligne Build d'une compilation locale peut citer un commit périmé (la CI fournit le bon).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| CO-01 | [m] | Pile dont la couverture est une fiche sans fichier : libellé « Couverture indisponible » au lieu de « Fichier absent » | Version suivante |
| PL-01 | [m] | Pile standard encore imprimée avec des lignes `<unknown>` (la section Adresses est complète) | Version suivante |
| — | [m] | Bouton « Lire » actif pour une fiche sans fichier (antérieur) | Version suivante |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 5 | 5 | 0 |
| [M] majeurs | 3 | 3 | 0 |
| [m] mineurs | 2 | 2 | 0 |

**Décision :** **GO** du 29/11/2026 (10/10 OK ; CO-02 validé par Yoyo) ; les 3 observations mineures sont corrigées en tauri-v1.0.9 — rapport : [rapports/tauri-v1.0.8-2026-11-29.txt](rapports/tauri-v1.0.8-2026-11-29.txt)
