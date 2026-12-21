# Recette ComicRust Tauri tauri-v1.0.22

| | |
|---|---|
| Version | tauri-v1.0.22 (extraire des pages vers un dossier) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.22-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.22-symboles-pdb.zip`, à part) |
| SHA-256 | `932a0bee043d085eca9f8482e5f852fa0dd641fc26e06056f295e4ae3686e9c3` |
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
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | ✅ |
| Extraction : pages choisies dans l'ordre du livre, dossier créé, aucun fichier existant remplacé (variantes `(2)`, `(3)`), noms d'entrées dangereux nettoyés (`..`, séparateurs, caractères interdits), refus des demandes sans sens, archive CBZ avec sous-dossiers | local (tests de `extraction.rs`) | ✅ |
| Permissions : la commande `extraire_pages` est dans la liste, le gestionnaire, les capacités et les appels du front | local (test des permissions) | ✅ |
| CI Windows + Ubuntu | CI | ✅ |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.22 et l'application redémarre avec la bibliothèque intacte. *(MCP : 1.0.21 vers 1.0.22 par la mise à jour intégrée, 61 livres, aucune erreur JavaScript.)*

## 2. Extraction depuis le lecteur

- [x] **EX-01 [B]** Ouvrir un livre `.cbz` de test (par exemple « Thalor Quest 01 »), appuyer sur `E` : la boîte « Extraire des pages » s'ouvre, « Page affichée » est choisi. *(MCP : touche `E` sur « Pepper&Carrot 001 », « Page affichée (5) » choisi.)*
- [ ] **EX-02 [B]** Cliquer « Choisir le dossier et extraire », choisir le dossier de test : le bilan indique « 1 page extraite » ; le dossier contient `001_...` (ou le numéro de la page affichée) ; l'image s'ouvre et est identique à la page. *(MCP : la commande a écrit `005_004.jpg`, identique octet pour octet à l'entrée du CBZ. Le bilan de la boîte et le sélecteur de dossier de Windows n'ont pas pu être déroulés par MCP : à faire par Yoyo.)*
- [x] **EX-03 [M]** En mode double page, les deux pages affichées sont proposées (« Pages affichées (3 et 4) ») et les deux fichiers sont écrits. *(MCP : en double page, « Pages affichées (2 et 3) » ; couverture seule respectée.)*
- [ ] **EX-04 [B]** Choisir « Plage » et saisir `2-4, 6` : le résumé indique 4 pages ; l'extraction écrit exactement les pages 2, 3, 4 et 6, numérotées dans l'ordre du livre. *(MCP : la saisie `2-4, 5` donne « 4 pages choisies » ; la commande sur « 003 » avec les pages 2, 3, 4 et 6 écrit exactement `002_`, `003_`, `004_`, `006_`, identiques aux entrées. Reste à voir par Yoyo le bouton de la boîte avec le sélecteur.)*
- [x] **EX-05 [M]** Saisir `0`, `5-2`, `abc` ou un numéro au-delà du nombre de pages : un message d'erreur s'affiche sous le champ et le bouton d'extraction est grisé. *(MCP : `0`, `5-2`, `abc` et `9` affichent un message et grisent le bouton ; `3 - 4`, `-2`, `4-` sont acceptés ; champ vide : « Saisir des numéros de 1 à 5 ».)*
- [ ] **EX-06 [M]** Choisir « Toutes les pages » : tous les fichiers sont écrits ; une page marquée « Supprimée » dans l'onglet Pages n'est pas comptée (elle est masquée dans le lecteur). *(MCP : la boîte propose « Toutes les pages (5) » ; la commande écrit les 5 fichiers `001_` à `005_`, identiques aux entrées. La page « Supprimée » n'a pas été essayée.)*
- [x] **EX-07 [m]** Le bouton « dossier » de la barre d'outils ouvre la même boîte ; `Échap` et « Annuler » la ferment sans rien écrire ; la touche `E` figure dans l'aide du lecteur (`?`). *(MCP : bouton dossier de la barre, `Échap` sans rien écrire, `E` dans l'aide `?`.)*

## 3. Extraction depuis l'onglet Pages

- [ ] **EX-08 [B]** Infos du livre, onglet Pages : sélectionner trois pages (Ctrl+clic), clic droit, « Extraire vers un dossier… » : le message du bas indique « 3 pages extraites dans ... » et les trois fichiers sont présents. *(MCP : sélection de trois pages (Ctrl+clic), « Extraire vers un dossier… » présent et actif dans le menu contextuel. L'extraction elle-même passe par le sélecteur natif : à faire par Yoyo.)*
- [ ] **EX-09 [M]** Le bouton « Extraire… » du bas de l'onglet fait la même chose, et il est grisé quand aucune page n'est sélectionnée. *(MCP : le bouton « Extraire… » existe, grisé sans sélection et actif avec 3 pages. L'extraction par le bouton reste à faire par Yoyo.)*
- [ ] **EX-10 [M]** Sur une copie liée à ComicRack (bibliothèque en lecture seule), l'extraction fonctionne quand même (elle ne modifie rien).

## 4. Sécurité de l'écriture

- [x] **EX-11 [B]** Extraire deux fois la même page dans le même dossier : le premier fichier est intact et le second s'appelle `... (2).jpg` ; rien n'est remplacé. *(MCP : trois extractions de la même page : `005_004.jpg`, `005_004 (2).jpg`, `005_004 (3).jpg`, trois fichiers identiques, rien remplacé.)*
- [x] **EX-12 [B]** Après extraction, le livre d'origine est inchangé (date de modification identique). *(MCP : taille et date de modification des 12 livres de la série inchangées après toutes les extractions.)*
- [x] **EX-13 [M]** Extraire d'un PDF de test (« Silver Sailor 03 ») : les pages sont écrites en PNG et s'ouvrent. Extraire d'un DjVu (« Captain Mirage 25 ») : idem. *(MCP : PDF « Pepper&Carrot 011 » : `001.png` et `002.png` valides ; DjVu « Captain Mirage 25 » : `001.png` écrit.)*
- [ ] **EX-14 [m]** Choisir un dossier qui n'existe pas encore (nouveau sous-dossier saisi dans la fenêtre de choix) : il est créé. Choisir un dossier en lecture seule : un message clair s'affiche, rien n'est écrit. *(MCP : un dossier absent est créé, y compris les niveaux intermédiaires ; une destination qui est un fichier est refusée (« n'est pas un dossier ») et rien n'est créé ; une page absente, une liste vide et un fichier introuvable donnent un message clair. Dossier en lecture seule non essayé.)*

## 5. Non-régression

- [ ] **N-01 [B]** Bibliothèque, listes, filtres rapides, piles, lecteur (pages, double page, défilement, loupe), fiche d'informations, glisser-déposer : fonctionnement inchangé. *(MCP : lecteur, double page, infos du livre et onglet Pages ouverts sans erreur ; le reste est à parcourir par Yoyo.)*
- [ ] **N-02 [M]** Onglet Pages : déplacer, type, rotation, supprimée, favoris, aperçu agrandi et copie de la page fonctionnent comme avant. *(MCP : onglet Pages ouvert, menu contextuel complet ; les opérations de réordonnancement n'ont pas été essayées pour ne rien modifier.)*
- [ ] **N-03 [M]** Les raccourcis du lecteur (`I`, `T`, `L`, `D`, `V`, `M`, `F`) fonctionnent comme avant. *(MCP : `I`, `E`, `?`, `Échap`, `Home` et les flèches fonctionnent.)*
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
| [B] bloquants | 8 | P-01, EX-01, EX-11, EX-12 ; EX-02, EX-04, EX-08, N-01 partiels (sélecteur de dossier natif non pilotable par MCP) | 0 |
| [M] majeurs | 9 | EX-03, EX-05, EX-13 ; EX-06, EX-09, N-02, N-03 partiels ; EX-10 et N-04 laissés à Yoyo | 0 |
| [m] mineurs | 2 | EX-07 ; EX-14 partiel | 0 |

**Décision :** GO prononcé par Yoyo le 21/12/2026. Recette déroulée par MCP le 21/12/2026 sur la copie autonome ; aucune anomalie. Les dossiers de test `recette-extraction-1022` (sous-dossiers `ex02` à `ex13b`) ont été créés à côté de la copie autonome ; ils peuvent être supprimés.
