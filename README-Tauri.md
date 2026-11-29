# ComicRust (version Tauri)

Lecteur et gestionnaire de BD, réimplémentation en Rust de
[ComicRack Community Edition](https://github.com/maforget/ComicRackCE), avec une interface web
(Tauri 2 + Svelte). Ce fichier est celui du **zip portable** `ComicRust-Tauri-<tag>-windows-x64.zip`
(releases `tauri-vX.Y.Z` de <https://github.com/imtheyoyo/ComicRust/releases>).

## Contenu du dossier

| Fichier | Rôle |
| --- | --- |
| `ComicRust-Tauri.exe` | l'application (à lancer) |
| `comicrust-cli.exe` | l'outil en ligne de commande (voir plus bas) |
| `ComicRust-Tauri-mcp.exe` | variante de test pilotable par une IA (voir plus bas), à ignorer en usage normal |
| `pdfium.dll` | lecture des PDF : à laisser à côté de l'exe |
| `python\` | Python embarqué, pour les scripts (rien à installer) |
| `scripts\` | vos scripts ; exemples livrés dans `scripts\exemples\` |
| `licences\` | licences des composants tiers (PDFium, Python…) |
| `MCP-tauri.md`, `scripts.md`, `RECETTE.md` | documentation du pilotage MCP, des scripts, et recette de la version |
| `data\` | créé au premier lancement : réglages, thèmes, base, miniatures, profil WebView2 |

## Installation : portable

Dézippez où vous voulez (clé USB, disque de données…) et lancez `ComicRust-Tauri.exe`. Il n'y a
**aucun installateur**. ComicRust n'écrit **rien en dehors de son dossier** : tout (réglages, base de
la bibliothèque, miniatures, thèmes, cache et profil de la fenêtre web) va dans `data\`. Copier le
dossier suffit pour tout emporter. Le dossier doit donc être accessible en écriture (éviter
`C:\Program Files`). Pour désinstaller : supprimer le dossier.

Prérequis : **Windows 11 x64** (ou Windows 10 à jour) avec **WebView2**, déjà présent sous Windows 11.
S'il manque, Windows le propose depuis le site de Microsoft (« Microsoft Edge WebView2 Runtime ») ;
il n'est pas livré dans le zip.

## Premier démarrage : autonome ou avec ComicRack

- **Autonome** : ComicRust a sa propre base locale (`data\`) et surveille les dossiers de BD que vous
  indiquez (« Dossiers surveillés » dans la barre latérale).
- **Avec ComicRack** : la bibliothèque de ComicRack est lue, **en lecture seule par défaut** : ComicRust
  ne modifie alors ni ses fiches ni les **fichiers des livres** (écrire les infos dans le fichier,
  convertir en CBZ, renommer / déplacer, scripts) ; ces entrées sont grisées avec la raison. Pour
  modifier, cocher « Lecture et écriture » (Réglages ▸ Bibliothèque ComicRack, de préférence
  ComicRack fermé). Quand ComicRust modifie les listes d'un `ComicDb.xml`, il en garde des
  sauvegardes dans `data\sauvegardes\comicdb\` (plus de `.bak` à côté du fichier de ComicRack).
- **Transfert** : réglages → transfert pour copier la bibliothèque de ComicRack dans la base de
  ComicRust, puis s'en passer. Le transfert peut être relancé sans créer de doublons.

## Utilisation

Bibliothèque en grille ou en liste, groupements et tris, recherche rapide (touche `/` : cherche dans
tous les champs des fiches, comme ComicRack), listes (dossiers, listes de lecture, listes
intelligentes), édition des fiches (menu contextuel et fenêtre d'édition), lecteur de pages (CBZ, CBR,
CB7, CBT, PDF, DjVu, dossier d'images).

- **Jauges des listes** (comme ComicRack) : à droite de chaque liste et de la Bibliothèque, rouge =
  nouveaux livres, jaune = non lus, vert = total (réglage « Afficher les jauges des listes »).
- **Réouverture sur la dernière liste** affichée à chaque démarrage (réglage « Rouvrir la dernière
  liste au démarrage », activé par défaut). La version figure dans le titre de la fenêtre.
- **Lu / non lu** : un livre est « lu » dès **95 %** de ses pages, comme ComicRack (pastille, jauges,
  regroupement « État de lecture »). Clic droit ▸ « Marquer comme lu » / « Marquer comme non lu »
  (plusieurs livres à la fois), y compris pour un livre d'une seule page (écrit comme ComicRack).
- **Instance unique par dossier** : relancer ComicRust (par exemple avec un livre glissé sur l'exe)
  alors qu'il tourne déjà sur ce dossier ramène la fenêtre existante, qui ouvre le livre. L'exe
  normal et `ComicRust-Tauri-mcp.exe` comptent pour une seule instance : lancé sur un dossier déjà
  ouvert, l'exe MCP ne démarre pas son serveur (message dans `data\mcp-journal.txt`). Deux copies
  dans des dossiers différents restent indépendantes.

## Mises à jour

Réglages → « Rechercher une mise à jour… » (et vérification automatique au démarrage, réglable).
La mise à jour télécharge le zip de la dernière release `tauri-v*`, **vérifie son empreinte SHA-256**,
puis remplace les fichiers par renommage (`.old`, supprimés au lancement suivant) et relance
l'application. L'installation est **« tout ou rien »** : en cas d'erreur, tous les fichiers déjà
remplacés sont remis en place ; si la fenêtre est fermée pendant l'installation, la fermeture attend
la fin. `data\` n'est jamais touché ; un script que vous avez modifié n'est jamais écrasé (la
nouvelle version est posée à côté, en `.nouveau`). `comicrust-cli.exe` est mis à jour avec le reste.

## Scripts Python

Les scripts `.py` du dossier `scripts\` (à côté de l'exe) ajoutent des commandes aux menus, modifient
les fiches, renomment ou rangent les fichiers, ou se déclenchent tout seuls. Le Python embarqué est
utilisé : rien à installer. Dans le clic droit des livres et des piles, les scripts sont regroupés
dans le sous-menu **« Scripts ▸ »** (survol, clic ou Flèche droite). Les exemples (nettoyage des
séries, Comic Vine, Bedetheque, rangement…) sont dans `scripts\exemples\`. Documentation complète : `scripts.md`.
Les exemples se mettent à jour seuls depuis GitHub, sans changer de version de ComicRust :
**Gérer les scripts… ▸ Mises à jour** (empreintes SHA-256 vérifiées, remplacement tout ou rien ; un
exemple que vous avez modifié n'est remplacé que si vous le cochez, après sauvegarde dans
`data\sauvegardes\scripts\`).

## Thèmes

Un thème est un fichier CSS de variables `--cr-*` dans `data\themes\` : copiez un thème livré,
changez les couleurs, il apparaît dans Réglages → Thèmes, sans rien recompiler. Trois thèmes sont
livrés (Moderne clair, Moderne sombre, Classique). Contrat des variables : `docs/tauri/themes.md`
dans le dépôt.

## Ligne de commande : `comicrust-cli.exe`

```
comicrust-cli info    <livre>                  format, métadonnées, pages
comicrust-cli render  <livre> <page> <sortie>  décode une page (n° à partir de 1) en PNG/JPEG
comicrust-cli cover   <livre> <sortie>         extrait la 1re page telle quelle
comicrust-cli cbl     <liste.cbl>              affiche une liste de lecture
comicrust-cli convert <livre.cbr|cb7|cbt>      crée le CBZ à côté (original gardé)
comicrust-cli missing <ComicDB.xml|dossier> <liste.cbl>   numéros de la liste introuvables
```

Sans argument valide, l'outil affiche cette aide. Il n'utilise ni la bibliothèque ni `data\`.

## Pilotage par une IA (MCP)

`ComicRust-Tauri-mcp.exe` est la même application avec un serveur [MCP](https://modelcontextprotocol.io)
(`--mcp`, port 47802) : une IA peut voir la fenêtre et la piloter. C'est un outil de **test et de
débogage** ; `ComicRust-Tauri.exe` n'embarque pas ce serveur. Voir `MCP-tauri.md`.

## Dépannage

- **ComicRust s'est fermé tout seul** : au lancement suivant, une fenêtre montre le rapport de plantage.
  « Copier » ou « Ouvrir le rapport », relisez-le (il peut citer le chemin d'un fichier), puis
  « Signaler le problème (GitHub) » et collez-le dans le signalement. Le journal est
  `data\plantage.txt` : les plantages, les erreurs internes non bloquantes et les erreurs de
  l'interface y sont ajoutés (200 Ko au plus, les plus récents sont gardés). Il ne contient ni fiche,
  ni liste, ni réglage ; votre dossier personnel y est remplacé par `%USERPROFILE%`. Vous pouvez le
  supprimer sans risque.
- **Pile d'appels du rapport** : l'exécutable publié ne contient pas ses symboles ; le rapport donne
  donc des adresses `ComicRust-Tauri.exe+0x1a2b3c` et une ligne `Build` (version et commit). Pour les
  traduire en noms de fonctions, téléchargez sur la page de la release le fichier
  `ComicRust-Tauri-<version>-symboles-pdb.zip` **de la même version**, décompressez-le, puis
  `llvm-symbolizer --obj=ComicRust-Tauri.exe --relative-address 0x1a2b3c` (ou, avec les outils de
  débogage de Windows, `cdb -z ComicRust-Tauri.exe -y . -c "ln ComicRust_Tauri+0x1a2b3c; q"`).
  Ce zip ne sert qu'au diagnostic : inutile pour utiliser ComicRust, jamais installé par la mise à jour.
- **Informations à joindre** : « À propos / Aide » → « Copier les informations de diagnostic ».
- **Fenêtre blanche ou très lente** : supprimez `data\webview2` (cache de l'interface, recréé au
  lancement suivant) ; vérifiez que le runtime WebView2 de Microsoft est à jour.
- **Contraste élevé, animations** : ComicRust suit les réglages d'accessibilité de Windows (thèmes de
  contraste, « Afficher les animations » désactivé) ; voir `docs/tauri/accessibilite.md` dans le dépôt.

## Limites connues de cette version

- La version egui (`ComicRust.exe`) est archivée : la version Tauri a repris toutes ses fonctions (audit de parité :
  `docs/tauri/audit-parite.md` dans le dépôt ; recette de la version : `RECETTE.md`).
- Pas de serveur OPDS / HTTP, ni d'association de fichiers Windows (hors périmètre pour l'instant).
- Pas d'installateur : l'application n'est pas enregistrée dans « Applications » de Windows.
- L'exécutable n'est pas signé numériquement : SmartScreen peut afficher un avertissement au premier
  lancement (« Informations complémentaires » puis « Exécuter quand même »).
- Les mises à jour exigent un dossier accessible en écriture et l'accès à GitHub.

## Licence

Voir `licences\` pour les composants tiers. Code source : <https://github.com/imtheyoyo/ComicRust>.
