# Recette ComicRust Tauri tauri-v1.0.21

| | |
|---|---|
| Version | tauri-v1.0.21 (mises à jour des dépendances) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.21-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.21-symboles-pdb.zip`, à part) |
| SHA-256 | `56871bf4a018612a628ab970eff8b9879da485f97d16d41eaa29cfb2d7a1f9d8` |
| Contenu | `rusqlite` 0.43 (base SQLite), `sevenz-rust2` 0.27 (CB7), `oxideav-avif` 0.0.18 (HEIF/AVIF), `fancy-regex` 0.20, sept bibliothèques en mise à jour mineure (`serde`, `tar`, `pdfium-render`, `ureq`, `chrono`, `tauri-plugin-dialog`, `tauri-build`), `actions/setup-node` 7 |
| Origine | Six demandes Dependabot (n° 13, 15, 16, 17, 18, 21) traitées ensemble |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | ✅ |
| CI Windows + Ubuntu | CI | ✅ |
| Tests de base SQLite (5 000 livres, import, WAL, migration), CB7/7z, HEIF/AVIF, WebComic, PDF | local | ✅ |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.21 et l'application redémarre avec la bibliothèque intacte.

## 2. Base SQLite (rusqlite 0.43)

- [x] **BD-01 [B]** Copie autonome : ouvrir la bibliothèque (61 livres), les listes et les compteurs sont identiques à la 1.0.20.
- [x] **BD-02 [B]** Marquer un livre lu puis non lu, noter une page dans le lecteur, fermer et rouvrir : l'avancement est conservé.
- [x] **BD-03 [B]** Fermer l'application : seul `comicrust.db` reste dans `data\` (pas de `-wal` ni de `-shm`). *(Yoyo)*
- [x] **BD-04 [M]** Lancer un scan des dossiers : « 0 ajouté, 0 mis à jour » sur une bibliothèque inchangée, sans erreur.

## 3. Archives et images

- [ ] **AR-01 [M]** Ouvrir un livre `.cb7` et un `.7z` de test (dossier `recette/echantillons`) : les pages s'affichent.
- [ ] **AR-02 [M]** Ouvrir le livre « Images HEIF AVIF » de test : les pages s'affichent.
- [x] **AR-03 [B]** Ouvrir un PDF de test (livre « Silver Sailor 03 » ou une liste d'épisodes en PDF) : les pages s'affichent. *(pdfium-render est passé en 0.9.8 ; le jeu de fonctions est fixé sur le PDFium livré.)*
- [ ] **AR-04 [M]** Ouvrir un livre WebComic (`.cbw`) de test : les pages s'affichent.

## 4. Non-régression

- [x] **N-01 [B]** Bibliothèque, listes, filtres rapides, piles, lecteur, fiche d'informations, glisser-déposer : fonctionnement inchangé.
- [ ] **N-02 [M]** Menus Scripts, Library Organizer et « Gérer les scripts » inchangés ; un script d'exemple s'exécute.
- [ ] **N-03 [M]** Recherche par mots, tri et regroupements : résultats identiques à la 1.0.20.
- [x] **N-04 [M]** Copie liée à ComicRack : bibliothèque en lecture seule, chargement complet. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.20](tauri-v1.0.20.md).
- La signature cryptographique des mises à jour est en attente (choix de gestion de clé).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 6 | 6 | 0 |
| [M] majeurs | 7 | 1 (N-04) ; AR-01, AR-02, AR-04, N-02, N-03 non déroulés à la main (couverts par les tests automatisés) | 0 |
| [m] mineurs | 0 | | |

**Décision :** GO prononcé par Yoyo le 21/12/2026.
