# ComicRust

[![CI](https://github.com/imtheyoyo/ComicRust/actions/workflows/ci.yml/badge.svg?branch=tauri2-web)](https://github.com/imtheyoyo/ComicRust/actions/workflows/ci.yml?query=branch%3Atauri2-web)
[![Release](https://img.shields.io/github/v/release/imtheyoyo/ComicRust?include_prereleases)](https://github.com/imtheyoyo/ComicRust/releases)
[![Licence](https://img.shields.io/badge/licence-GPL--2.0--or--later-blue)](#licence)

**ComicRust** est un lecteur et gestionnaire de bandes dessinées pour Windows, écrit en **Rust**.
C'est une réimplémentation moderne de [ComicRack](https://github.com/maforget/ComicRackCE) : même
façon de ranger, de lire et de décrire ses BD, mêmes formats de fichiers et de listes, avec une
interface rapide, portable et entièrement en français.

![Bibliothèque ComicRust : grille de couvertures, listes et panneau de détails](docs/captures/02-bibliotheque.png)

## Sommaire

- [English summary](#english-summary)
- [Origine](#origine)
- [Fonctionnalités](#fonctionnalités)
- [Captures d'écran](#captures-décran)
- [Installation](#installation)
- [Compiler depuis les sources](#compiler-depuis-les-sources)
- [Organisation du dépôt](#organisation-du-dépôt)
- [Crédits et licence](#crédits-et-licence)

## English summary

**ComicRust** is a comic book reader and library manager for Windows, written in **Rust**. It is a
modern reimplementation of [ComicRack Community Edition](https://github.com/maforget/ComicRackCE):
ComicRack CE was reverse-engineered, its core (archive formats, ComicInfo, library, smart lists,
search, scripts) was ported to Rust (`comicrust-core`), and the current application uses **Tauri 2**
with a **Svelte 5 / TypeScript** interface. The interface and documentation are in French.

**Main features**
- Cover grid or table view, series stacks, grouping and sorting, quick search, watched folders,
  missing-book tracking.
- Folders, reading lists and smart lists compatible with ComicRack; `.cbl` import and export.
- Reader for CBZ, CBR, CB7, CBT, PDF, DjVu and image folders: single or double page, continuous
  scrolling, manga mode, zoom, magnifier, full screen, resume where you left off.
- ComicInfo editing (one or many books), page types, writing info into files, CBZ conversion,
  rename / move by pattern, Python scripts (embedded Python; Comic Vine, Bedetheque… samples).
- **Standalone** library (SQLite, or MySQL / MariaDB) or **linked to an existing ComicRack library**
  (`ComicDb.xml` or ComicRack's MySQL database, read-only by default).
- Portable (everything stays in `data\`), CSS themes, built-in updater (SHA-256 checked),
  `comicrust-cli` command-line tool.

**Installation**: download `ComicRust-Tauri-<version>-windows-x64.zip` from the
[releases](https://github.com/imtheyoyo/ComicRust/releases) (`tauri-vX.Y.Z` tags), unzip it into a
writable folder and run `ComicRust-Tauri.exe`. Requires Windows 11 x64 (or an up-to-date Windows 10)
with the WebView2 runtime; there is no installer (delete the folder to uninstall).

**Licence and credits**: GPL-2.0-or-later, like ComicRack Community Edition. The comics shown in the
screenshots are [**Pepper&Carrot**](https://www.peppercarrot.com) episodes by **David Revoy**,
licensed under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/); see
[`docs/captures/CREDITS.md`](docs/captures/CREDITS.md).

## Origine

[ComicRack](https://en.wikipedia.org/wiki/ComicRack) a longtemps été la référence pour gérer une
collection de BD numériques : bibliothèque, listes intelligentes, fiches ComicInfo, lecteur… Son
développement s'est arrêté au début des années 2020 ; la communauté l'a repris sous le nom de
**ComicRack Community Edition** (C# / .NET Framework, Windows Forms).

ComicRust est né de l'envie de prolonger cet outil sur des bases actuelles :

1. **Rétro-ingénierie** : l'exécutable de ComicRack CE et sa bibliothèque `ComicRack.Engine.dll` ont
   été analysés (types, méthodes, formats de données, comportements de l'interface). L'inventaire
   est dans [`docs/INVENTAIRE_REA.md`](docs/INVENTAIRE_REA.md).
2. **Portage en Rust** : le cœur (formats d'archives, ComicInfo, bibliothèque, listes, recherche,
   scripts) a été réécrit dans le crate `comicrust-core`, en reproduisant fidèlement les règles de
   ComicRack (tri des numéros, seuil « lu » à 95 %, listes intelligentes, fichiers `ComicDb.xml` et
   `.cbl`…).
3. **Interface** : une première interface egui a servi de prototype (versions `v0.x`, archivées) ;
   l'application actuelle utilise **Tauri 2** avec une interface **Svelte 5 / TypeScript**
   (versions `tauri-vX.Y.Z`).

Chaque version passe une **recette** manuelle documentée (dossier [`recette/`](recette/)) avant
publication, et la parité avec ComicRack est suivie dans
[`docs/tauri/audit-parite.md`](docs/tauri/audit-parite.md).

## Fonctionnalités

**Bibliothèque**
- Vue en **grille** de couvertures (taille réglable) ou en **tableau** (colonnes au choix), panneau
  de détails, piles « **Empiler par série** », groupements (série, éditeur, auteur, année, arc,
  genre, format, état de lecture) et tris multiples.
- **Recherche rapide** (`/`) dans tous les champs des fiches, comme ComicRack.
- **Dossiers surveillés** : les nouveaux livres, les livres modifiés ou déplacés sont détectés
  automatiquement ; suivi des **livres manquants**.
- **Jauges** à côté de chaque liste : nouveaux, non lus, total.

**Listes**
- Dossiers, **listes de lecture** (ordre libre, glisser-déposer) et **listes intelligentes**
  (critères combinables, groupes, « Non », limites), compatibles ComicRack.
- Import et export de listes **`.cbl`**, recherche des numéros manquants d'une liste.

**Lecteur**
- Formats **CBZ, CBR, CB7, CBT, PDF, DjVu**, dossier d'images ; images JPEG, PNG, WebP, AVIF/HEIF,
  JPEG XL…
- Page simple, **double page** (couverture seule), défilement continu, mode **manga**, zoom,
  loupe, plein écran ; reprise à la dernière page lue.

**Fiches et fichiers**
- Édition des infos **ComicInfo** sur un ou plusieurs livres (5 onglets : résumé, détails, intrigue,
  catalogue, personnalisé), onglet **Pages** (type de page, double page, couverture préférée).
- Écriture des infos dans le fichier, **conversion en CBZ**, **renommer / déplacer** selon un modèle.
- **Scripts Python** (Python embarqué, rien à installer) : commandes dans les menus, exemples
  livrés pour Comic Vine, Bedetheque, nettoyage des séries, rangement…

**Avec ou sans ComicRack**
- **Autonome** : base SQLite locale (ou serveur MySQL / MariaDB).
- **Lié à ComicRack** : lit la bibliothèque existante (`ComicDb.xml` ou base MySQL de ComicRack),
  **en lecture seule par défaut** ; transfert complet possible vers la base de ComicRust.

**Confort**
- **Portable** : rien n'est écrit hors du dossier de l'application (`data\`).
- **Thèmes** CSS (Moderne clair, Moderne sombre, Classique, ou le vôtre).
- **Mise à jour intégrée** depuis GitHub, vérifiée par empreinte SHA-256, « tout ou rien ».
- Outil en ligne de commande `comicrust-cli` et variante pilotable par une IA (serveur
  [MCP](https://modelcontextprotocol.io)) pour les tests.

## Captures d'écran

| | |
| --- | --- |
| ![Premier démarrage : choix autonome ou lié à ComicRack](docs/captures/01-bienvenue.png) | ![Vue tableau avec avancement de lecture et notes](docs/captures/03-tableau.png) |
| **Premier démarrage** : bibliothèque autonome ou liée à ComicRack | **Vue tableau** : colonnes au choix, avancement, notes |
| ![Fenêtre d'édition des infos ComicInfo](docs/captures/05-edition.png) | ![Éditeur de liste intelligente](docs/captures/06-liste-intelligente.png) |
| **Édition des fiches** ComicInfo | **Liste intelligente** avec aperçu en direct |

![Lecteur en mode double page](docs/captures/04-lecteur.jpg)
*Le lecteur en mode double page.*

![Thème Moderne sombre](docs/captures/07-theme-sombre.png)
*Le thème « Moderne sombre » sur une liste de lecture.*

## Installation

1. Téléchargez `ComicRust-Tauri-<version>-windows-x64.zip` depuis la page des
   [releases](https://github.com/imtheyoyo/ComicRust/releases) (versions `tauri-vX.Y.Z`).
2. Dézippez-le où vous voulez (disque de données, clé USB…), dans un dossier **accessible en
   écriture** (évitez `C:\Program Files`).
3. Lancez **`ComicRust-Tauri.exe`** et choisissez au premier démarrage :
   - **Bibliothèque autonome**, puis ajoutez vos dossiers de BD dans « Dossiers surveillés » ;
   - ou **Lié à ComicRack**, pour reprendre une bibliothèque ComicRack existante.

**Prérequis** : Windows 11 x64 (ou Windows 10 à jour) avec le runtime **WebView2**, déjà présent
sous Windows 11. Il n'y a pas d'installateur : pour désinstaller, supprimez le dossier.
L'exécutable n'est pas signé : SmartScreen peut demander une confirmation au premier lancement
(« Informations complémentaires » ▸ « Exécuter quand même »).

Le mode d'emploi détaillé (modes de bibliothèque, mises à jour, scripts, thèmes, ligne de commande,
limites connues) est dans [`README-Tauri.md`](README-Tauri.md), livré dans le zip sous le nom
`README.md`.

## Compiler depuis les sources

Prérequis : Rust stable, Node.js 22, et les dépendances système de Tauri 2 (WebView2 sous
Windows, `libwebkit2gtk-4.1-dev` sous Linux).

```
cd frontend && npm ci && npm run build && cd ..
cargo build --release -p comicrust-tauri --features app,custom-protocol
cargo test --all
```

Les tests PDF demandent la variable `PDFIUM_DYNAMIC_LIB_PATH` (dossier de la bibliothèque PDFium).
Les règles de développement (recette et CHANGELOG à chaque version, vérifications avant
publication) sont dans [`CLAUDE.md`](CLAUDE.md).

## Organisation du dépôt

| Dossier | Rôle |
| --- | --- |
| `crates/comicrust-tauri`, `frontend/` | l'application (backend Rust + interface Svelte/TypeScript) |
| `crates/comicrust-core` | cœur partagé : formats, bibliothèque, base, listes, scripts |
| `crates/comicrust-cli` | l'outil en ligne de commande |
| `docs/` | rétro-ingénierie, contrats IPC, audit de parité, thèmes, MCP, captures |
| `recette/` | document de recette de chaque version et rapports |

La version egui (`ComicRust.exe`, dernière : **v0.10.9**) n'est plus développée et a été retirée de
l'arbre : son code (crates `comicrust` et `egui-mcp`) est conservé dans la branche
[`egui-archive`](https://github.com/imtheyoyo/ComicRust/tree/egui-archive), son ancien README et la
documentation de son serveur MCP dans [`docs/egui-archive/`](docs/egui-archive/). Les commentaires
du code qui citent `crates/comicrust/…` renvoient à cette branche.

## Crédits et licence

ComicRust est distribué sous licence **GPL-2.0-or-later**, comme ComicRack Community Edition dont il
reproduit le fonctionnement. Les licences des composants tiers (PDFium, Python…) sont dans le
dossier `licences\` du zip.

Les BD visibles sur les captures d'écran sont des épisodes de
[**Pepper&Carrot**](https://www.peppercarrot.com) de **David Revoy**, publiés sous licence
[Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/) (versions PDF
anglaises compilées par [pSub/pepper-and-carrot-pdfs](https://github.com/pSub/pepper-and-carrot-pdfs)).
Les captures (dossier [`docs/captures/`](docs/captures/)) sont diffusées sous la même licence ;
détails dans [`docs/captures/CREDITS.md`](docs/captures/CREDITS.md).
