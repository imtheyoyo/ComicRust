# Contrat IPC : fenêtre et lancement (lot L2)

Écarts 4, 6 et 11 de `audit-parite.md`. Code : `src/fenetre.rs` et `src/plantage.rs` (logique pure,
testée), `src/cmd_fenetre.rs` (Tauri, fonction `app`), front `lib/fenetre.ts`,
`components/DepotFichiers.svelte`, `components/DialogPlantage.svelte`.

## Réglages : section `fenetre` de `data\comicrust-tauri.json`
`{ x, y, largeur, hauteur, maximisee }` en pixels physiques ; géométrie « normale » (jamais celle d'une
fenêtre maximisée, réduite ou en plein écran). Section absente tant que rien n'est mémorisé. Lecture
tolérante (champ invalide ou hors bornes ignoré).

- **Restauration** (`restaurer_et_afficher`) : fenêtre créée masquée, taille bornée (800×500 au plus
  petit, taille du plus grand écran au plus grand), position gardée seulement si sa barre de titre
  recouvre un écran existant (100×16 px), sinon fenêtre centrée ; maximisée si elle l'était.
- **Sauvegarde** (`evenement_fenetre`) : redimensionnement et déplacement, au plus une écriture par
  seconde ; écriture finale à la fermeture.

## Commandes
| Commande | Arguments | Résultat |
|---|---|---|
| `definir_titre_fenetre` | `titre: string \| null` | titre « <titre> — ComicRust 1.0.1 » ou « ComicRust 1.0.1 » (voir ci-dessous) |
| `lancement_initial` | | `{ chemin, genre } \| null`, **une seule fois** |
| `fichiers_transmis` | | `[{ chemin, genre }]` : chemins transmis par d'autres lancements avant que le front écoute (appelée au montage de `DepotFichiers`, une fois l'écoute des dépôts en place) ; les suivants arrivent comme un dépôt (`tauri://drag-drop`) |
| `classer_chemin` | `chemin` | `'livre' \| 'dossier' \| 'liste' \| 'absent'` |
| `lire_plantage` | | `{ texte, resume, fichier, plantage, incidents } \| null` : rapports non vus (lecture seule, aussi appelable par MCP) |
| `acquitter_plantage` | | marque les rapports comme vus (le journal est gardé) |
| `noter_erreur_js` | `erreur: { genre, message, source, ligne, colonne, pile }` | `boolean` (`false` : ignorée par la limitation du débit) |
| `ouvrir_rapport_plantage` | | ouvre `data\plantage.txt` dans l'éditeur du système (chemin fixe) |

## Titre de la fenêtre et version
Le repère fixe « ComicRust <version> » est **toujours** dans le titre : « ComicRust 1.0.1 » au démarrage, dans
la bibliothèque, dans les Réglages et lecteur fermé ; « <livre> — ComicRust 1.0.1 » avec un livre ouvert dans
le lecteur (même forme que `update_title` d'egui, avec la version en plus). La version est celle du paquet
(`env!("CARGO_PKG_VERSION")` dans `fenetre::nom_et_version` / `titre_fenetre`) : elle n'est écrite ni dans le
front ni dans `tauri.conf.json` (qui ne déclare aucune fenêtre : elle est créée dans `app.rs` avec
`.title(fenetre::nom_et_version())`, donc le titre est correct dès l'affichage de la fenêtre). Le front envoie
seulement le titre du livre (`definirLivreOuvert`) ; le backend nettoie (caractères de contrôle, 200 caractères
au plus) et ajoute le repère. Hors Tauri, `simuleFenetre.ts` imite la commande (`document.title`, version
`0.0.0-simule`). Tests : `fenetre::tests::titre_dynamique` et `titre_porte_la_version_du_paquet`.

## Ligne de commande
`ComicRust-Tauri.exe [fichier | dossier | liste.cbl] [--mcp] [--attendre-pid N]` : le premier argument qui
n'est pas une option est le chemin (rendu absolu). Les options `--…` sont ignorées.

**Instance unique par dossier `data\`** (module `portable`, Windows) : mutex nommé `Local\<clé>-premiere`
et canal nommé `\\.\pipe\<clé>-transmission`, où la clé est l'identifiant de `tauri.conf.json` suivi
d'un hachage du dossier `data\` canonique (deux copies portables restent indépendantes). L'identifiant
de l'application n'est jamais modifié et le profil WebView2 est fixé à `data\webview2`
(`data_directory` de la fenêtre et `WEBVIEW2_USER_DATA_FOLDER`). Un lancement suivant écrit son dossier
courant et ses arguments dans le canal puis s'arrête ; l'instance ouverte passe au premier plan et
traite le chemin comme un dépôt. L'exe `--mcp` lancé sur un dossier déjà ouvert l'indique
(« serveur MCP non démarré », sortie d'erreur et `data\mcp-journal.txt`).

## Front
- Dépôt (`onDragDropEvent`, permission `core:event` de `core:default`) : premier chemin seulement.
  `.cbl` : import dans les listes ; fichier : lecteur ; dossier : choix lecture comme livre / ajout aux
  dossiers et analyse. Le chemin du lancement est traité de même, une fois la bibliothèque ouverte.
- F11 (plein écran, permissions `set-fullscreen` et `is-fullscreen`), Échap pour en sortir, Ctrl+O.
- **Point d'extension du lot « dialogue natif »** : `definirDialogueFichier(() => Promise<string | null>)`
  dans `lib/fenetre.ts` ; tant qu'il n'est pas branché, Ctrl+O ouvre la saisie du chemin existante.
- Le lecteur annonce son titre (`definirLivreOuvert`) et sa présence (`signalerLecteur`).

## Plantage : journal `data\plantage.txt`
Comme ComicRack (rapport d'exception) et la version egui, les incidents sont **ajoutés** au journal
`data\plantage.txt` (`src/plantage.rs`), borné à 200 Ko : au-delà, le début est supprimé (150 Ko les
plus récents gardés, coupés au début d'un rapport, réécriture par fichier temporaire). Chaque rapport :

```
════ ComicRust-Tauri v1.0.8 — 2026-12-01 10:00:00 — plantage ════
Système : windows x86_64
Build : 1.0.8 (abc1234)
Fil : main
Message : …
Emplacement : crates/…/x.rs:12:5
Adresses (module+RVA, à symboliser avec le PDB de la release) :
  0: ComicRust-Tauri.exe+0x1a2b3c
  1: ComicRust-Tauri.exe+0x4f00a1
  …
 14: kernel32.dll+0x17614
 15: ntdll.dll+0x526f0
```

- **Build** : version et commit court de la compilation (`build.rs` : `GITHUB_SHA` en CI, sinon
  `git rev-parse`), pour retrouver les sources et le PDB exacts.
- **Pile d'appels** (`std::backtrace`) : écrite seulement si au moins une trame est nommée (en
  développement). L'exécutable publié n'embarque pas ses symboles : toutes les trames y seraient
  `<unknown>` (recette tauri-v1.0.7), la pile est donc omise.
- **Adresses** (`src/plantage_pile.rs`) : pour chaque trame, l'adresse **relative au module** qui la
  contient (`nom+0xRVA`), calculée avec l'adresse de chargement des modules (Windows :
  `RtlCaptureStackBackTrace` et instantané ToolHelp des modules ; Linux : `backtrace()` et
  `/proc/self/maps`). Elle ne dépend pas de l'ASLR. L'adresse écrite est celle de l'**appel**
  (adresse de retour − 1). Seul le nom de fichier du module est écrit, jamais son chemin.

### Symboliser un rapport

Chaque release publie, à côté du zip de l'application, `ComicRust-Tauri-<tag>-symboles-pdb.zip` (et
son `.sha256`) : PDB de `ComicRust-Tauri.exe` et de `comicrust-cli.exe`, PDB de la variante MCP dans
`mcp\`, et une copie de `ComicRust-Tauri.exe`. Les symboles sont produits par `[profile.release]`
(`debug = "line-tables-only"` : noms de fonctions et lignes, `split-debuginfo = "packed"` : fichier
séparé) ; l'exécutable du zip de l'application ne les contient pas (il ne garde que le nom du PDB) et la
mise à jour intégrée ne télécharge jamais le zip des symboles. Utiliser le zip de symboles **de la même
version** que le rapport (ligne `Build`).

Décompresser le zip de symboles, puis, pour une ligne `ComicRust-Tauri.exe+0x1a2b3c` :

- **LLVM** : `llvm-symbolizer --obj=ComicRust-Tauri.exe --relative-address 0x1a2b3c` (le PDB doit être
  dans le même dossier que l'exécutable) ; plusieurs adresses à la suite sont acceptées ;
- **WinDbg / cdb** (outils de débogage de Windows) :
  `cdb -z ComicRust-Tauri.exe -y . -c "lm; ln ComicRust_Tauri+0x1a2b3c; q"` ; le nom du module à
  utiliser avant `+` est celui qu'affiche `lm` (`ComicRust_Tauri` en général). Dans WinDbg :
  *File → Open Dump File* sur l'exécutable, `.sympath` vers le dossier du PDB, puis `ln`.

Les trames des DLL du système (`ntdll.dll`, `kernel32.dll`…) se symbolisent avec le serveur de
symboles de Microsoft (`.symfix` dans WinDbg) ; celles de `WebView2Loader.dll` ou `pdfium.dll` restent
en général sans nom. Placer le PDB à côté de `ComicRust-Tauri.exe` sur la machine qui plante permet en
principe à `std::backtrace` de nommer les fonctions directement dans les rapports suivants.

Trois genres :
- **plantage** : panique du fil principal (`main`), l'application s'arrête ; pile d'appels complète ;
- **panique d'un fil de travail** (crochet installé pour **tous les fils**) : souvent rattrapée
  (commande Tauri, décodeur `catch_unwind`), l'application continue ; 20 rapports au plus par session,
  les 5 premiers avec leur pile d'appels (une archive abîmée ne doit ni remplir le journal ni ralentir
  l'analyse) ;
- **erreur JavaScript** non rattrapée (`window.onerror`, `unhandledrejection`, `lib/erreursJs.ts`) :
  envoyée par `noter_erreur_js`. Côté fenêtre : message 2 000 caractères, pile 4 000, une même erreur une
  fois par session, 20 envois au plus, un par seconde au plus, bruit « ResizeObserver loop » ignoré ;
  côté backend : message 2 Ko, pile 8 Ko, 10 par minute et 50 par session.

**Au lancement suivant**, `lire_plantage` rend les rapports écrits après la dernière marque « rapports
vus le … ». La fenêtre « s'est fermé de façon inattendue » (`DialogPlantage.svelte`) n'est montrée que
s'il y a au moins un **plantage** (`plantage: true`) : résumé, rapport complet, « Ouvrir le rapport »,
« Copier », « Signaler le problème (GitHub) » (page des issues, via `maj_ouvrir_page`) et « Fermer ».
La fermeture ajoute la marque « vus » : le journal est gardé pour un signalement ultérieur. Les incidents
non bloquants seuls n'ouvrent pas de fenêtre (ils seront joints au prochain plantage, ou lus dans le
fichier). Un journal d'une version précédente (sans en-tête « ════ ») est lu comme un plantage.

**Données personnelles** : version, date, système, nom du fil, message, emplacement dans le code et pile
d'appels (chemins des sources de la compilation, noms de fichiers des modules et adresses relatives). Jamais de contenu de fiche, de liste ni de réglage. Le
message d'une panique (ou d'une erreur JavaScript) peut citer un chemin de livre : il est gardé, car c'est
souvent la seule piste pour reproduire, mais le dossier personnel (`C:\Users\<nom>`) est remplacé par
`%USERPROFILE%`. Rien n'est envoyé : l'utilisateur relit le rapport avant de le joindre à un signalement.

Recette : `COMICRUST_SIMULER_PLANTAGE=1` provoque une panique au démarrage (comme egui).

## Mode simulé
`?ouvrir=<chemin>`, `?plantage`, `?incidents` (incidents non bloquants seuls : pas de fenêtre), événements `comicrust-simule-depot` / `comicrust-simule-survol`,
traces dans `window.__comicrustSimule.fenetre` (`simuleFenetre.ts`).
