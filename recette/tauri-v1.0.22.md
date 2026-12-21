# Recette ComicRust Tauri tauri-v1.0.22

| | |
|---|---|
| Version | tauri-v1.0.22 (extraire des pages vers un dossier) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.22-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.22-symboles-pdb.zip`, à part) |
| SHA-256 | à compléter après la publication |
| Contenu | Commande `extraire_pages`, boîte « Extraire des pages » du lecteur (bouton et touche `E`), extraction depuis l'onglet Pages des infos du livre |
| Origine | Demande de Yoyo du 21/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.
> Extraire dans un dossier vide créé pour la recette (par exemple `Bureau\extraction-test`).
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | à confirmer |
| Extraction : pages choisies dans l'ordre du livre, dossier créé, aucun fichier existant remplacé (variantes `(2)`, `(3)`), noms d'entrées dangereux nettoyés (`..`, séparateurs, caractères interdits), refus des demandes sans sens, archive CBZ avec sous-dossiers | local (tests de `extraction.rs`) | à confirmer |
| Permissions : la commande `extraire_pages` est dans la liste, le gestionnaire, les capacités et les appels du front | local (test des permissions) | à confirmer |
| CI Windows + Ubuntu | CI | à confirmer |

## 1. Mise à jour

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.0.22 et l'application redémarre avec la bibliothèque intacte.

## 2. Extraction depuis le lecteur

- [ ] **EX-01 [B]** Ouvrir un livre `.cbz` de test (par exemple « Thalor Quest 01 »), appuyer sur `E` : la boîte « Extraire des pages » s'ouvre, « Page affichée » est choisi.
- [ ] **EX-02 [B]** Cliquer « Choisir le dossier et extraire », choisir le dossier de test : le bilan indique « 1 page extraite » ; le dossier contient `001_...` (ou le numéro de la page affichée) ; l'image s'ouvre et est identique à la page.
- [ ] **EX-03 [M]** En mode double page, les deux pages affichées sont proposées (« Pages affichées (3 et 4) ») et les deux fichiers sont écrits.
- [ ] **EX-04 [B]** Choisir « Plage » et saisir `2-4, 6` : le résumé indique 4 pages ; l'extraction écrit exactement les pages 2, 3, 4 et 6, numérotées dans l'ordre du livre.
- [ ] **EX-05 [M]** Saisir `0`, `5-2`, `abc` ou un numéro au-delà du nombre de pages : un message d'erreur s'affiche sous le champ et le bouton d'extraction est grisé.
- [ ] **EX-06 [M]** Choisir « Toutes les pages » : tous les fichiers sont écrits ; une page marquée « Supprimée » dans l'onglet Pages n'est pas comptée (elle est masquée dans le lecteur).
- [ ] **EX-07 [m]** Le bouton « dossier » de la barre d'outils ouvre la même boîte ; `Échap` et « Annuler » la ferment sans rien écrire ; la touche `E` figure dans l'aide du lecteur (`?`).

## 3. Extraction depuis l'onglet Pages

- [ ] **EX-08 [B]** Infos du livre, onglet Pages : sélectionner trois pages (Ctrl+clic), clic droit, « Extraire vers un dossier… » : le message du bas indique « 3 pages extraites dans ... » et les trois fichiers sont présents.
- [ ] **EX-09 [M]** Le bouton « Extraire… » du bas de l'onglet fait la même chose, et il est grisé quand aucune page n'est sélectionnée.
- [ ] **EX-10 [M]** Sur une copie liée à ComicRack (bibliothèque en lecture seule), l'extraction fonctionne quand même (elle ne modifie rien).

## 4. Sécurité de l'écriture

- [ ] **EX-11 [B]** Extraire deux fois la même page dans le même dossier : le premier fichier est intact et le second s'appelle `... (2).jpg` ; rien n'est remplacé.
- [ ] **EX-12 [B]** Après extraction, le livre d'origine est inchangé (date de modification identique).
- [ ] **EX-13 [M]** Extraire d'un PDF de test (« Silver Sailor 03 ») : les pages sont écrites en PNG et s'ouvrent. Extraire d'un DjVu (« Captain Mirage 25 ») : idem.
- [ ] **EX-14 [m]** Choisir un dossier qui n'existe pas encore (nouveau sous-dossier saisi dans la fenêtre de choix) : il est créé. Choisir un dossier en lecture seule : un message clair s'affiche, rien n'est écrit.

## 5. Non-régression

- [ ] **N-01 [B]** Bibliothèque, listes, filtres rapides, piles, lecteur (pages, double page, défilement, loupe), fiche d'informations, glisser-déposer : fonctionnement inchangé.
- [ ] **N-02 [M]** Onglet Pages : déplacer, type, rotation, supprimée, favoris, aperçu agrandi et copie de la page fonctionnent comme avant.
- [ ] **N-03 [M]** Les raccourcis du lecteur (`I`, `T`, `L`, `D`, `V`, `M`, `F`) fonctionnent comme avant.
- [ ] **N-04 [M]** Copie liée à ComicRack : bibliothèque en lecture seule, chargement complet. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.21](tauri-v1.0.21.md).
- L'extraction n'applique ni la rotation ni les types de pages de la fiche : elle copie les images du fichier.
- Pas de barre de progression : un livre très long sur un disque réseau peut mettre quelques secondes.
- La signature cryptographique des mises à jour est en attente (choix de gestion de clé).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 8 | | |
| [M] majeurs | 9 | | |
| [m] mineurs | 2 | | |

**Décision :** à prononcer par Yoyo.
