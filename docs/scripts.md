# Scripts Python de ComicRust

Depuis la v0.10.0, ComicRust exécute des **scripts Python 3** pour modifier les fiches,
renommer ou ranger les fichiers, récupérer des informations en ligne (Comic Vine…) ou
automatiser des tâches (scripts déclenchés tout seuls).

> **Deux versions, mêmes scripts.** Ce document vaut pour `ComicRust.exe` (interface egui,
> depuis la v0.10.0) et pour `ComicRust-Tauri.exe` (interface web, depuis la tauri-v0.9.0) :
> même moteur, même module `comicrust`, mêmes en-têtes, mêmes scripts fournis. Partout où il est
> écrit « à côté de `ComicRust.exe` », lire « à côté de l'exécutable » : `ComicRust-Tauri.exe`
> pour la version Tauri (`ComicRust-Tauri-mcp.exe` partage le même dossier). Les différences
> d'interface sont indiquées dans « Dans ComicRust ».

> **Version Docker.** Mêmes scripts et même module, pour les administrateurs : installation, dossiers et droits dans
> [INSTALLATION.md](docker/INSTALLATION.md), section 7. Pas d'automatisme ; les scripts fournis s'y mettent à jour en un seul lot, sans choix fichier par fichier ; un script y est
> enfermé (lecture de la bibliothèque, écriture dans son dossier de travail) et `os.environ["COMICRUST_SCRIPTS_LIB"]` y est défini.

> Ce ne sont **pas** les scripts IronPython de ComicRack : leur API (`ComicRack.App`,
> objets .NET) n'existe pas ici. Le principe des en-têtes `#@Name`, `#@Hook`… est repris.

## Où placer les scripts

- Dossier `scripts\` à côté de `ComicRust.exe` (sous-dossiers acceptés). Vos scripts vont
  à la racine de `scripts\` (ou dans vos propres sous-dossiers) ; `scripts\exemples\`
  contient les scripts fournis.
- `scripts\lib\` : modules Python partagés (importables par tous les scripts, jamais
  proposés comme scripts eux-mêmes).
- Le dossier du script est aussi importable : un script peut avoir ses propres modules
  à côté de lui.

Python est fourni : la distribution officielle « embeddable » est livrée dans `python\` à
côté de l'exe. Pour utiliser un autre interpréteur, définir la variable d'environnement
`COMICRUST_PYTHON` (chemin complet de `python.exe`).

ComicRust **lit** les scripts pour trouver leurs points d'entrée, sans les exécuter. Un
script n'est exécuté que lorsqu'on le lance (menu) ou que son événement survient.

## Scripts fournis

Le zip Windows contient dans `scripts\exemples\` des scripts prêts à l'emploi (dans le
dépôt : [`scripts-exemples/exemples/`](../scripts-exemples/exemples)), commentés pour
servir de modèles. Aucun ne supprime de fichier (hors la commande « Library Organizer – supprimer les dossiers vides », avec confirmation) ; ceux du menu passent par l'aperçu, sauf « Convertir en WebP » (voir plus bas).

Mise à jour intégrée et scripts :

- un fichier livré dans `scripts\` que vous n'avez **pas modifié** est mis à jour ;
- un fichier que vous avez **modifié** n'est jamais écrasé : la nouvelle version est posée
  à côté sous le nom `nom.py.nouveau` (pas proposé comme script) et la fenêtre de mise à
  jour la signale ; comparez puis renommez si vous la voulez ;
- un exemple que vous avez **supprimé** n'est pas réinstallé (ComicRust note les fichiers
  livrés et leur empreinte dans `data\scripts-livres.txt`). Limite : la liste est relevée
  au premier lancement de la v0.10.0 ; un exemple supprimé avant ce premier lancement
  revient une fois ;
- vos scripts (racine de `scripts\`, `scripts\lib\`) et vos fichiers `.old` ne sont
  jamais touchés : seuls les `.old` créés par la mise à jour (listés dans
  `data\maj\anciens.txt`) sont supprimés au lancement suivant.

Le plus simple reste de copier un exemple à la racine de `scripts\` sous un autre nom
avant de le modifier (pensez à changer son `#@Key`).

### Mettre à jour les scripts d'exemple seuls (depuis la 1.0.6)

Les exemples peuvent être corrigés (site Bedetheque qui change, nouvel exemple…) sans attendre
une nouvelle version de ComicRust : **📜 Scripts ▸ Gérer les scripts… ▸ onglet « Mises à
jour » ▸ « Rechercher des mises à jour des scripts »**. Si « Vérifier les mises à jour au
démarrage » est coché (Réglages), un bandeau signale aussi les mises à jour de scripts
disponibles au lancement ; rien n'est installé sans passer par cet onglet.

- ComicRust lit le **manifeste** publié sur GitHub (`scripts-exemples/manifeste.json` de la
  branche principale, qui n'avance qu'après la recette d'une version) : liste des fichiers
  livrés avec leur empreinte SHA-256 et leur taille, version du lot (`AAAA.MM.JJ`) et version
  minimale de ComicRust. Une copie est livrée dans `scripts\manifeste.json` (ne pas le
  modifier : il indique le lot installé).
- Chaque fichier est classé : **à jour** (non affiché) ; **mise à jour disponible** (vous ne
  l'avez pas modifié : coché) ; **nouveau fichier** (coché) ; **modifié localement** (votre
  empreinte diffère de celle livrée : décoché, avec l'avertissement « votre version sera
  sauvegardée ») ; **supprimé par vous** (décoché : cochez-le pour le réinstaller) ; **retiré
  du lot** (n'est plus publié : simplement signalé, jamais supprimé). S'il ne reste rien de
  nouveau à installer (seulement des fichiers retirés du lot, ou des exemples modifiés ou
  supprimés dont la version publiée est celle d'origine), l'onglet affiche « Les scripts
  d'exemple sont à jour. » au-dessus de ces fichiers signalés.
- « **Mettre à jour** » télécharge les fichiers cochés, vérifie la taille et l'empreinte de
  chacun, puis les remplace **tout ou rien** (préparation dans `data\maj-scripts\` ; à la
  moindre erreur, rien n'est modifié). Un fichier modifié coché est d'abord **sauvegardé** dans
  `data\sauvegardes\scripts\<date>_<heure>\` (même arborescence que `scripts\`), dossier
  indiqué dans le bilan. Les scripts sont ensuite rechargés.
- Vos propres scripts (fichiers qui ne font pas partie du lot) ne sont jamais lus ni modifiés.
  Rien n'est écrit hors de `scripts\` et `data\` ; un chemin douteux dans le manifeste (`..`,
  chemin absolu…) le fait refuser en entier, et un lien symbolique n'est jamais suivi.
- Refus lisibles : GitHub injoignable (vérifiez la connexion) ; aucun lot publié à l'adresse
  (manifeste introuvable) ; erreur de GitHub (code HTTP) ; lot qui demande une version plus
  récente de ComicRust (mettez d'abord l'application à jour) ; script ou mise à jour de
  ComicRust en cours. Juste après une publication, le cache de GitHub peut servir quelques
  minutes un fichier qui ne correspond pas encore au manifeste : l'installation est refusée
  (rien n'est modifié) et le message invite à réessayer dans quelques minutes. Si le
  lot publié est plus ancien que celui installé (version de ComicRust plus récente que la
  branche principale), rien n'est proposé.
- Le suivi des fichiers livrés est commun avec la mise à jour de l'application
  (`data\scripts-livres.txt`) : un exemple mis à jour ici est ensuite reconnu comme « non
  modifié » par la mise à jour de ComicRust, et inversement.

Pour les développeurs : après toute modification de `scripts-exemples/`, régénérer le
manifeste avec `cargo test -p comicrust-tauri --lib regenerer_manifeste_scripts -- --ignored`
(la version du lot devient la date du jour) ; un test refuse un manifeste qui ne correspond plus
aux fichiers. Contrat IPC : `docs/tauri/ipc-scripts-maj.md`.

| Script | Menu / déclenchement | Rôle | Réglages (bouton « Réglages ») |
|---|---|---|---|
| `nettoyage.py` | **Nettoyer les fiches** (`Books`, `Library`) | Espaces en trop ; listes d'auteurs, genres, personnages, étiquettes remises en forme (séparateur « , », doublons retirés) ; numéro normalisé (`001` → `1`, `#12` → `12`, `T03` → `3` ; `1.5`, `½`, `12a` gardés) ; série, numéro, année, titre vides complétés depuis le nom du fichier ; en option, casse des séries écrites TOUT EN MAJUSCULES ou tout en minuscules (une casse mixte comme « iZombie » n'est jamais touchée). | numéro, complément depuis le nom, casse des séries |
| `ranger_fichiers.py` | **Ranger les fichiers** (`Books`) | Renomme/déplace selon un modèle de nom (syntaxe de la fenêtre « Renommer » : `{series}[ v{volume}][ #{number:000}][ ({year})]`, `/` = sous-dossier), dans un dossier racine, avec sous-dossiers par série ou par éditeur/série. Deux livres de même nom ou un fichier déjà présent : suffixe « (2) », jamais d'écrasement ; chemin de plus de 259 caractères ignoré. | modèle (la question rappelle les champs utilisables `{series}`, `{volume}`, `{number}`, `{year}`, `{title}`, `{publisher}`…, la syntaxe `{number:000}`, `[ v{volume}]`, `/`, avec un exemple ; la suivante montre le nom obtenu sur le premier livre de la bibliothèque), dossier racine (vide = dossier actuel ; un fichier déjà dans le bon sous-dossier n'y est pas remis une seconde fois), sous-dossiers (aperçu de chaque choix) |
| `comic_vine.py` | **Infos depuis Comic Vine** (`Books`) | Cherche la série (nom + année) puis le numéro sur Comic Vine, demande de choisir si c'est ambigu, puis complète titre, résumé, scénaristes, dessinateurs, encreurs, coloristes, lettreurs, couverture, éditeurs, personnages, équipes, lieux, arcs, année/mois (date de couverture), éditeur, nombre de numéros, Web (page Comic Vine). Seuls les champs vides par défaut. | **clé d'API** (secrète), remplacer les champs remplis, écrire ComicInfo.xml |
| `automatisme_nouveaux.py` | automatique (`NewBooks`) | Étiquette « à lire » et série/numéro/année depuis le nom du fichier sur les nouveaux livres. **Désactivé par défaut** (`#@Enabled false`) : le cocher dans « Gérer les scripts » (et cocher « Exécuter les automatismes »). | étiquette, complément depuis le nom |
| `bedetheque_scraper2.py` | **Bedetheque Scraper 2** (`Books`, `Editor`), **QuickScrape BD2** (`Books`), **Configurer BD2** (`ConfigScript`, `Library`), **Bedetheque Scraper 2 – tester le site** (`Library`) | Portage Python 3 de *Bedetheque Scraper 2* (Franck, Mizio66, kiwi13 & maforget, v6.08) : cherche la série (liste par lettre, puis recherche du site) et l'album sur www.bedetheque.com, fenêtres de choix de la série / de l'album / de l'édition avec couvertures (sans fermeture automatique depuis la v0.10.3), puis série, numéro, titre, auteurs, éditeur, collection, format, ISBN, dépôt légal, évaluation, résumé, genre, langue, parution, nombre d'albums, lien Web, notes. QuickScrape : lien collé ; option « rescrape » depuis le lien Web. | réglages de l'original en 3 onglets (Préférences, Données, Logging), **import de l'`App.Config` de ComicRack**, « ne remplacer que les champs vides » (ajout) |
| `library_organizer.py` | une entrée **Library Organizer** (`#@Group`) et son sous-menu : **Ranger la sélection…** (`Books`), **Ranger avec le dernier profil** (`Books, Library` : la sélection, ou toute la bibliothèque sans sélection), **Réglages…** (`ConfigScript`, même fenêtre de configuration complète), **Annuler le dernier rangement**, **Supprimer les dossiers vides** (`Library`) | Portage Python 3 de *Library Organizer* 2.1.13 (Stonepaw, Apache 2.0) : profils multiples, modèles de dossier/nom à la syntaxe de l'original, règles (champ/opérateur/valeur, groupes imbriqués, dossiers exclus), modes Déplacer / Copier (simulé) / Simuler, doublons, journal, annulation. Moteur dans `library_organizer_moteur.py` (module, pas un script). Choisir un profil dans la liste le charge aussitôt (`submit_on_change`, ComicRust 1.0.13 ; avant, il s'affichait à l'action suivante : « Afficher ce profil » ou n'importe quel autre bouton), même si le profil quitté est incomplet. En mode Déplacer, après « Appliquer », ComicRust propose de supprimer les dossiers laissés vides (confirmation ; ComicRust 1.0.13). | fenêtre de configuration de l'original (Vue d'ensemble, Fichiers, Dossiers, Règles, Options, Jetons), import/export `.lop`, **import du `losettingsx.dat` de ComicRack** |

### Comic Vine

L'API de Comic Vine demande une clé personnelle gratuite (compte sur
<https://comicvine.gamespot.com>, puis <https://comicvine.gamespot.com/api/>) : la coller
dans « Comic Vine : réglages » (saisie masquée, jamais affichée ; laisser vide pour garder
la clé enregistrée ; enregistrée chiffrée sous Windows). La clé n'apparaît dans aucun
message ni journal, même en cas d'erreur. Requêtes utilisées
(`format=json`, `field_list` pour ne recevoir que les champs utiles) :

| Requête | Usage |
|---|---|
| `volumes/?filter=name:<série>` | séries (« volumes ») de ce nom, avec `start_year`, `publisher`, `count_of_issues` |
| `search/?query=<série>&resources=volume` | recherche plus souple si la précédente ne trouve rien |
| `issues/?filter=volume:<id>,issue_number:<n>` | le numéro dans la série choisie |
| `issue/4000-<id>/` | fiche complète : `description` (HTML), `person_credits` (avec `role`), `character_credits`, `team_credits`, `location_credits`, `story_arc_credits`, `cover_date`, `site_detail_url` |

Comic Vine limite à environ 200 requêtes par heure et par type de ressource et bloque les
rafales : le script attend 1,5 s entre deux requêtes (2 à 3 requêtes par livre) et
s'identifie par un `User-Agent`. Réponse `status_code` 100 (clé invalide) ou 107 (limite
atteinte) : le script s'arrête avec un message. Pour les essais, l'adresse de l'API se
change par le réglage `url_base` ou la variable d'environnement `COMICRUST_COMICVINE_URL`.

### Bedetheque Scraper 2

Portage du script de ComicRack (mentions (c) de l'original conservées en tête du fichier).
Fichiers de l'original dans `scripts\exemples\bd2\` : `BDTranslations.Config` (textes
français/anglais, option « Langue du plugin »), `bd2.png`, `bd2q.png`. Mêmes réglages (mêmes
noms que l'`App.Config` de l'original : `CBSeries`, `CBStop`, `TIMEPOPUP`, `TIMEOUTS`…),
mêmes expressions régulières (v6.08, dans `bd2\motifs.json` : voir « Quand le site change »), mêmes en-têtes HTTP que son `BedethequeFetcher`
(navigateur Chrome, cookies gardés et renouvelés après un 403 ; le Python de ComicRust fait
les requêtes lui-même, sans « daemon »). Option « cloudscraper » : module `cloudscraper` et
ses dépendances dans `scripts\lib` (voir ci-dessous). Journaux de l'original
`BD2_Rename_Log.txt` et `BD2_Debug_Log.txt` dans `data\bedetheque\` à côté de
`ComicRust.exe` (réglage avancé `dossier_journaux` pour un autre dossier).

**Site qui bloque le script.** Une page de protection anti-robot à la place de la page
demandée ou trois refus HTTP 403 de suite pour une page, malgré de nouveaux cookies à
chaque essai, arrêtent les requêtes de pages pour le reste de l'exécution. Page
anti-robot :

- réponse refusée (403, 429, 503) avec une marque de défi (`cf-chl`, `challenge-platform`,
  Turnstile, captcha, « Just a moment », Cloudflare…) ;
- réponse normale (200) seulement si c'est une page de défi **complète** (titre « Just a
  moment... » ou « Attention Required! \| Cloudflare », formulaire `challenge-form`,
  `cf_chl_opt`, script `/cdn-cgi/challenge-platform/h/…`), courte et sans aucun élément de
  mise en page du site (classes `bdt-…`, `bandeau`, `liste-albums`). Les scripts Cloudflare
  (`/cdn-cgi/challenge-platform/scripts/jsd/main.js`, widget Turnstile) et le mot
  « captcha » que contiennent les pages ordinaires du site ne comptent pas. Une page du
  site sans les champs attendus relève de « Quand le site change », pas du blocage.

Une explication est donnée
**une seule fois** par exécution (journal du script, et fenêtre si le script a une
interface) :

- sans cloudscraper, la fenêtre « Site bloqué — cloudscraper » propose de l'installer :
  1. installer Python 3.13 pour Windows ([python.org](https://www.python.org/downloads/),
     bouton « Télécharger Python… ») ;
  2. dans une invite de commandes, exécuter (bouton « Copier la commande ») :
     `py -3.13 -m pip install cloudscraper --target "<dossier de ComicRust>\scripts\lib"` ;
  3. cocher l'option « cloudscraper » dans « Configurer BD2 », puis relancer ;
- module déjà dans `scripts\lib` mais option non cochée : la fenêtre dit de la cocher ;
- avec cloudscraper, si le site refuse toujours : message « le site refuse… réessayez plus
  tard » (le site limite les accès automatiques).

L'option cochée sans module installé est signalée une fois dans le journal
(« cloudscraper indisponible… », avec la commande d'installation) ; le script continue avec
des requêtes ordinaires.

« Configurer BD2 » ▸ « Importer les réglages de ComicRack… » : choisir l'`App.Config` du
dossier du script dans ComicRack (par ex.
`%AppData%\cYo\ComicRack\Scripts\Bedetheque Scraper 2\App.Config`).

Fenêtres de choix de la série, de l'album et de l'édition (v0.10.2) : **fiches avec
couverture** (titre en gras ; série : éditeur et pays du résultat, rang, lien ; album :
numéro, parution — dépôt légal —, éditeur, lien ; édition : numéro (et numéro
alternatif), dépôt légal, éditeur, ISBN, identifiant), aperçu agrandi, curseur « Taille ».

La fenêtre s'ouvre **tout de suite** ; les couvertures arrivent ensuite, une à une (celle
de la ligne survolée ou choisie d'abord), pendant que l'on lit la liste :

- **miniatures** du site (`cache/thb_couv/…`, quelques Ko) plutôt que les couvertures en
  grand (`media/Couvertures/…`, prise seulement si la miniature manque) : deux requêtes
  au plus par couverture ;
- couvertures des albums et des éditions : celles que donnent les pages ; adresses
  complètes, relatives ou sans schéma (`//www.bedetheque.com/…`), images chargées au
  défilement (`data-src`) ; dans la page d'une série, couverture, dépôt légal et éditeur
  de chaque album sont cherchés autour de son lien ; un album sans couverture dans cette
  page : sa page est lue **seulement si l'on survole sa ligne** ;
- couvertures des séries : les résultats de recherche du site n'en ont **pas** (un
  drapeau) et aucune adresse d'image ne se déduit du numéro de la série : la page des
  6 premières séries proposées (`NbVignettesSeries`, 12 au plus ; revues exclues) est lue
  pour prendre la couverture de leur premier album, celle des autres au survol ; la page
  de la série choisie n'est pas relue ensuite ;
- pauses : une requête à la fois, **au moins 1 s entre deux pages** lues pour une
  couverture et 0,4 s entre deux images téléchargées (l'original lit déjà 3 ou 4 pages
  par livre sans pause) ; une erreur est seulement notée au journal de débogage ;
- images demandées comme un navigateur : `Referer` du site, `Accept` WebP/PNG/JPEG/GIF
  (pas d'AVIF) ; une réponse qui n'est pas une image (page d'erreur) est ignorée ;
- **cache disque** `data\bedetheque\cache\` à côté de `ComicRust.exe` (toujours, même si
  `dossier_journaux` désigne un autre dossier) : images téléchargées et adresse de la
  couverture de chaque page déjà lue (60 jours ; 7 jours si la page n'en avait pas) : une
  série déjà proposée n'est plus relue ; image absente du site (404) : plus redemandée
  pendant 7 jours ; 800 images et 120 Mo au plus, jamais dépassés (avant d'écrire, les
  moins récemment utilisées partent pour faire la place) ;
- **pages gardées en mémoire pendant l'exécution** (v1.0.2) : index des séries par lettre
  (8 au plus), résultats de recherche (20) et dernières pages de série (4) ; pour plusieurs
  livres d'une même série, ces pages ne sont lues qu'une fois (au lieu d'une fois par
  livre) ;
- erreurs (v1.0.2) : une **seule** fenêtre d'erreur de lecture par exécution (réseau
  coupé), les suivantes vont au journal ; un livre qui provoque une erreur imprévue est
  compté « ignoré » (détail dans `BD2_Debug_Log.txt`) et les livres suivants sont traités ;
  recherche avec un nom encodé (« Tif & Tondu », « Sillage #1 »).

Réglages ajoutés (onglet Préférences, cadre « Fenêtres de choix (ComicRust) ») : hauteur
des couvertures (`TailleVignettes`, 150 px), couvertures des séries oui/non
(`VignettesSeries`) et nombre de séries lues d'office (`NbVignettesSeries`).

QuickScrape BD2 (v0.10.2) : fenêtre en quatre cadres — **livre concerné** (n° sur le
nombre de livres, série, numéro, titre, fichier) ; **lien** : champ sur toute la largeur
avec bouton « 📋 Coller », type de lien reconnu (album, série — l'album sera choisi dans
la liste de la série —, revue, ou non reconnu : lu comme une page d'album, comme
l'original), boutons « 👁 Aperçu du lien » (titre et couverture en miniature de la page du
lien ; la page lue n'est pas redemandée par le scrape qui suit) et « 🔎 Chercher « série »
sur le site » (ouvre la recherche dans le navigateur ; la fenêtre revient avec le lien
déjà saisi) ; **liens acceptés** (un exemple par sorte, adresses complètes — `https://`,
`http://` ou sans schéma — ou relatives) ; **options pour ce passage** (« Ne remplir que
les champs vides », « Choisir l'édition dans une liste », valables jusqu'à la fin du
passage, réglages enregistrés inchangés). Mêmes boutons que l'original : OK (sans lien :
arrêt ; **Entrée** = OK) et Annuler (arrêt).

« Langue du plugin » (`LANGENFR`), comme dans l'original : langue des fenêtres et messages
du script **et** du libellé ajouté au résumé (« Info édition: » / « Edition info: ») ; les
données lues sur le site ne changent pas. Un `App.Config` importé en anglais met donc le
script en anglais : repasser « Français » dans Préférences si besoin.

Résumé de la série (ajout du portage) : quand la page de l'album n'a pas de résumé, le
résumé de la **série** est écrit à la place dans le champ Résumé (tel quel, sans le marqueur
`>Titre<` réservé au résumé de l'album ; « Info édition » est ajouté ensuite comme
d'habitude). Option « Utiliser le résumé de la série si l'album n'en a pas » (onglet
Données, réglage `SerieResumeSiAlbumVide`, **activée par défaut**, jamais lue dans l'`App.Config`
de ComicRack). Aucune requête de plus en recherche ordinaire (la page de la série est déjà
lue) ; en lien direct vers un album (QuickScrape, rescrape), la page de la série est suivie
depuis le lien de la page de l'album, **une seule fois par série et par exécution** (série
sans résumé ou page illisible comprises). Série sans résumé : rien n'est écrit. Page de la
série illisible (réseau, 404, site qui bloque) : avertissement au journal, le reste de la
fiche est traité normalement. Le repli vaut pour **tous les tomes** : il est
indépendant de « Résumé de la série sur le 1er tome seulement » (qui ne règle que le résumé de
série placé devant un résumé d'album existant) ; l'adresse de la série est lue dans l'entête
de la page de l'album (ou son encart « Série »), jamais ailleurs dans la page. Sans effet si « Résumé » est décoché dans les données à
récupérer ; « Ne remplir que les champs vides » garde un résumé déjà présent.

Import de l'`App.Config` : un réglage fait seulement d'espaces et de retours à la ligne
(`<TBTags>⏎  </TBTags>`, écrit ainsi par l'indentation de l'original) est lu vide, comme le
fait l'original (v0.10.1 : gardé tel quel, ce qui vidait les étiquettes des livres ; un
réglage enregistré ainsi est corrigé à la lecture) ; les tailles des journaux restent à
l'octet près si on ne les change pas.

Différences : la couverture d'une fiche sans fichier n'est pas posée (seulement montrée dans
la fenêtre d'avancement) et le nombre de planches n'est pas écrit (`PageCount` en lecture
seule) ; le double-clic d'une fenêtre de choix choisit au lieu d'ouvrir la page dans le
navigateur ; série et numéro « proposés » (fichier sans série/numéro) déduits du nom du
fichier par le script. Pour les essais : réglage `url_base` ou variable
`COMICRUST_BEDETHEQUE_URL`.

#### Quand le site change

Les pages de bedetheque.com sont lues par des expressions régulières : si le site change sa
mise en page, des champs ne sont plus trouvés. Trois aides :

- **Détection** : une page d'album lue sans aucun des éléments essentiels (titre, auteurs,
  éditeur), une page de série sans liste d'albums, ou une recherche sans résultat alors que
  la page n'indique pas « 0 série trouvée » affiche **une fois par exécution** « La page de
  Bedetheque semble avoir changé de structure (… non trouvés) : la recherche peut être
  incomplète. Signale-le avec l'album essayé. » (avec l'album essayé et l'adresse) ; le
  détail de chaque page (adresse, éléments manquants, version des motifs) va dans
  `BD2_Debug_Log.txt` (lignes `STRUCTURE : …`). Seuls les champs trouvés sont appliqués.
- **Motifs dans un fichier** : toutes les expressions d'analyse des pages sont dans
  `scripts\exemples\bd2\motifs.json` (`"version"` `MAJEUR.MINEUR`, `"date"`,
  `"commentaire"`, `"reference"`, `"motifs"` : nom → `{"motif", "options", "gabarit"}`),
  identiques à celles intégrées au script (valeur de secours si le fichier est absent,
  illisible ou d'un autre `MAJEUR` : avertissement dans le journal). Un motif invalide
  (expression qui ne compile pas, groupes `(…)` / `(?P<nom>…)` ou `%s` manquants) garde sa
  valeur de secours, les autres sont pris. Ce fichier est remplacé par chaque mise à jour.
- **« Bedetheque Scraper 2 – tester le site »** (menu Scripts, hook `Library`) : lit
  l'album de référence (Blacksad tome 1, `"reference"` de motifs.json), son résumé, puis sa
  série (après la pause `TIMEOUTS` entre deux albums) et affiche un rapport ✔/✖ par champ
  (titre, série, numéro, scénariste, dessinateur, coloriste, éditeur, dépôt légal, format,
  ISBN, évaluation, résumé, couverture ; nom, genre, parution, langue, résumé, liste et
  nombre d'albums de la série), la version des motifs utilisée et une conclusion (« Tout
  est trouvé » / « N champ(s) ne sont plus trouvés : le site a changé ») ; bouton « Copier
  le rapport ». Ne modifie aucun livre.

**Corriger un motif soi-même** : copier `scripts\exemples\bd2\motifs.json` dans
`data\bedetheque\motifs.json` (à côté de `ComicRust.exe`) ; ce fichier est **prioritaire**
et jamais touché par une mise à jour. Y garder seulement `"version"` (même `MAJEUR`, `1.x`)
et les motifs à corriger, par exemple :

```json
{
  "version": "1.1",
  "date": "2026-12-01",
  "commentaire": "Libellé « Éditeur » renommé par le site",
  "motifs": {
    "ALBUM_EDITEUR": {"motif": "<dt>Maison d'édition</dt>\\s+<dd>(.*?)</dd>", "options": "IMD"}
  }
}
```

Dans le JSON, chaque `\` de l'expression s'écrit `\\` ; options `I` (casse ignorée), `M`
(multiligne), `D` (`.` reconnaît aussi les retours à la ligne) ; garder les groupes du motif
d'origine (le script les lit) et, pour un gabarit, le même nombre de `%s`. Relancer « tester
le site » : la ligne « Motifs corrigés par les fichiers » liste les motifs pris dans les
fichiers, les avertissements (motif invalide, inconnu…) s'affichent en tête du rapport. Une
fois le fichier livré corrigé par une mise à jour, supprimer sa propre copie.

### Library Organizer

Profils enregistrés dans les réglages du script ; import et export au format de l'original
(`losettingsx.dat` : racine `Profiles` et attribut `LastUsed`, ou profil `.lop` exporté ;
format 1.7 `Settings/Setting` relu aussi). Syntaxe des modèles (celle de l'original, pas
celle de la fenêtre « Renommer ») :

| Jeton | Résultat |
|---|---|
| `{préfixe<champ>suffixe}` | valeur du champ entourée du préfixe et du suffixe ; rien si le champ est vide (ou la valeur de substitution des options) |
| `{<number3>}`, `{<year0>}` | nombre complété sur 3 chiffres ; `0` = d'après le dernier numéro de la série |
| `<month>` / `<month#>` / `<month#2>` | mois en texte (noms des options, 13-16 = saisons) / en nombre |
| `<startyear>`, `<startmonth>`, `<startmonth#2>`, `<EndYear>`, `<EndMonth>`, `<firstissuenumber>`, `<lastissuenumber3>` | calculés sur la série (même éditeur, série, volume) parmi les livres transmis |
| `<writer(, )(issue)>`, `<tags(, )(series)>` | champ multiple : choix des valeurs par numéro ou pour la série (fenêtre ; option « un dossier par valeur ») |
| `<manga(Manga)>`, `<seriesComplete(Fini)(!)>` | texte si Oui (avec `(!)` : si Non) |
| `<read(Lu)(=)(100)>` | texte selon le pourcentage lu (`=`, `>`, `<`) |
| `<first(Series)>` | première lettre, sans article (the, le, la, les, der…) |
| `<counter(1)(1)(3)>` | compteur : début, pas, chiffres |
| `<AddedDate(dd/MM/yy)>`, `<ReleasedDate(D)>` | date au format .NET (culture française) |
| `<Custom(clé)>` | valeur personnalisée |
| `{texte<?series(Batman)>}`, `{texte<?series(!^Bat)>}` | conditionnel : préfixe+suffixe si égal / si l'expression correspond |
| `{texte<!series>}`, `{texte<!series(X)>}` | inversé : si vide / si différent |
| `\` (modèle de dossier) | sous-dossier |

Les jetons s'imbriquent (`{ ({<month>, }<year>)}`). Caractères interdits remplacés selon
la table des options (`:` → ` - `, `?` retiré…), espaces multiples réduites, niveaux de
dossier vides retirés ou remplacés, chemin de plus de 259 caractères : fenêtre pour le
raccourcir. Un livre déjà à l'emplacement calculé n'est pas déplacé.

Ce que ComicRust ne permet pas à un script, et ce qui est fait à la place : copier un
fichier (mode Copier → simulation signalée), créer l'image d'un livre sans fichier (échec
signalé), écraser un fichier existant (fenêtre des doublons : « garder les deux » = suffixe
« (1) », ou « ne pas déplacer »), supprimer les dossiers vides pendant l'application. À la
place (ComicRust 1.0.13 et suivants) : le script transmet à ComicRust la liste des dossiers
« à supprimer s'ils sont vides » (`comicrust.remove_empty_dirs_after_apply`) ; après
« Appliquer » et le bilan, ComicRust recalcule lesquels sont **réellement vides** (aucun
fichier ni sous-dossier : un `Thumbs.db` suffit à garder le dossier), affiche la liste avec
**Supprimer** / **Conserver**, puis ne fait que des `rmdir` (jamais de suppression
récursive, jamais de fichier supprimé, jamais un dossier de base ni une racine, selon les
options du profil). Mode Simuler : rien n'est transmis ni supprimé (liste dans le rapport).
Les dossiers sont aussi listés dans le rapport et dans `data\library_organizer\dossiers_vides.txt`
et la commande « supprimer les dossiers vides » reste disponible en secours (et seule
utilisable dans une application plus ancienne, qui ignore la liste). L'automatisme « Startup » de l'original devient la commande « Quick –
toute la bibliothèque » (aucun livre n'est transmis au démarrage). Journal (10 derniers),
`rangement_demande.json` et `dossiers_vides.txt` dans `data\library_organizer\` (ou le
dossier choisi dans les options).

Valeurs calculées sur la série (`<startyear>`, `<startmonth>`, `<EndYear>`,
`<firstissuenumber>`, `<lastissuenumber>`, `<number0>`, valeurs « series » des champs
multiples) : calculées sur **toute la bibliothèque**, comme l'original, même si un seul livre
est sélectionné (`comicrust.library_books()`, lue seulement si un modèle en a besoin).

Annulation (« … annuler le dernier rangement ») : elle part du **bilan des renommages
réellement appliqués** que ComicRust écrit après « Appliquer » (`comicrust.applied_renames()`,
voir plus bas) : un aperçu abandonné ou un renommage refusé n'est jamais « annulé », et un
livre qui n'est plus à sa destination est signalé en échec. `rangement_demande.json` ne sert
qu'à retrouver le profil de chaque déplacement. Une annulation appliquée remplace le bilan :
la relancer répond « déjà annulé » au lieu de refaire le rangement.

Dossiers vides : on ne remonte aux dossiers parents devenus vides qu'**à l'intérieur du
dossier de base** du profil (jamais le dossier de base lui-même ni au-dessus) ; hors du
dossier de base, seul le dossier qui contenait le livre est proposé ; une racine (`D:\`,
`\\serveur\partage`, `/`) n'est jamais proposée, même ajoutée à la main à la liste.

Option du profil « **Seulement le dossier de la série** » (activée par défaut, sous « Supprimer les
dossiers vides ») : une fois **tous** les livres du lot déplacés, seul le dossier qui les contenait
est proposé, et seulement si c'est le dossier de leur série (nom égal à la série ou commençant
par elle, casse, accents et ponctuation ignorés : « Blacksad », « Blacksad (2000) »). Jamais un
dossier parent, le dossier de base, une racine ni un dossier qui contient encore quelque chose :
sous-dossier, `Thumbs.db`, `desktop.ini`… (ces fichiers ne sont pas ignorés, le dossier n'est
donc pas vide). Désactivée : comportement précédent (remontée aux parents devenus vides dans le
dossier de base). Option propre à ComicRust, non écrite dans les fichiers `.lop`. La
suppression est proposée par ComicRust après « Appliquer » (voir plus haut) ou, en secours, par
la commande « supprimer les dossiers vides » (confirmation, `rmdir` seulement) ; elle est
consignée dans un journal (journal de l'exécution et `data\renommages\dossiers-vides.log` pour
la proposition de ComicRust, journal des rangements pour la commande).
En mode **Simuler**, le rapport indique les dossiers qui seraient proposés ; rien n'est
supprimé ni enregistré dans la liste.

### Convertir en WebP

Menu **Convertir en WebP** (livres sélectionnés), réglages : qualité (80), sans perte, taille
maximale du plus grand côté, copie de l'original dans `Originaux-avant-WebP\`. Convertit les
pages PNG / JPEG / BMP / TIFF des **CBZ** (CBR, CB7, CBT : convertir d'abord en CBZ ; GIF
laissés tels quels ; pages déjà en WebP : voir ci-dessous), garde l'ordre et les noms (extension `.webp`),
recopie `ComicInfo.xml` (seuls `ImageSize`, `ImageWidth`, `ImageHeight` des `<Page>` converties
sont remis à jour), garde l'original d'une page si son WebP serait plus lourd. L'archive est
écrite sous un nom temporaire, vérifiée, puis substituée atomiquement : l'original n'est jamais
perdu en cas d'erreur.

**Pages déjà en WebP.** Si au moins un livre sélectionné en contient, la confirmation devient un
formulaire qui indique combien de livres et de pages sont concernés et propose : « Les conserver
telles quelles » (par défaut, recommandé : ces pages sont recopiées octet pour octet, seules les
autres sont converties) ou « Les recompresser » (elles passent par la conversion comme les autres,
avec une perte de qualité supplémentaire en mode avec perte ; l'original d'une page est gardé si
le résultat n'est pas plus léger). Un CBZ dont **toutes** les pages sont déjà en WebP est ignoré
en mode « conserver » (« déjà en WebP » dans le résumé et le journal) : le fichier n'est pas
réécrit. Sans interface, les pages WebP sont conservées.

Particularités : le fichier est **réécrit tout de suite, sans aperçu** (confirmation demandée) ;
refusé si la bibliothèque est en lecture seule (`comicrust.read_only_reason()`) ; la fiche
(taille du fichier, nombre et liste des pages) est relue par la prochaine analyse des dossiers,
car la taille du fichier a changé. **Pillow n'est pas fourni** : voir « Modules supplémentaires »
(`py -3.13 -m pip install Pillow --target "<dossier de ComicRust>\scripts\lib"`) ; sans lui, le
script l'explique et ne fait rien.

## En-têtes

Chaque fonction proposée par un fichier est précédée d'en-têtes en commentaires, juste
au-dessus de son `def` (fonction de premier niveau, non indentée). Plusieurs fonctions par
fichier sont possibles.

```python
#@Name Nettoyer les séries
#@Group Nettoyage
#@Menu Nettoyer les séries
#@Hook Books
#@Description Retire les espaces en trop dans le nom des séries.
#@Key nettoyer-series
#@Image nettoyer.png
def nettoyer(books):
    ...
```

| En-tête | Rôle |
|---|---|
| `#@Name` | Libellé dans les menus (obligatoire). |
| `#@Group` | Optionnel. Titre de l'entrée du script dans les menus, partagé par toutes les fonctions du même fichier (une entrée avec un sous-menu au lieu d'une entrée par fonction). Sans `#@Group`, c'est le `#@Name` de la première fonction du fichier. Une version plus ancienne de ComicRust le signale comme en-tête inconnu, sans autre effet. |
| `#@Menu` | Optionnel. Libellé court de la commande dans le sous-menu du script ; sans lui, `#@Name`. Même compatibilité que `#@Group`. |
| `#@Hook` | Quand le script est appelé (obligatoire ; plusieurs séparés par des virgules). |
| `#@Description` | Explication (plusieurs lignes possibles). |
| `#@Key` | Identifiant stable (sinon `fichier.py:fonction`), utilisé pour activer/désactiver. Unique : une clé déjà prise par un autre script (copie non renommée) est signalée et la fonction ignorée. |
| `#@Image` | Icône du menu, relative au dossier du script. |
| `#@Enabled` | `false` : désactivé tant que l'utilisateur ne le coche pas dans « Gérer les scripts » (son choix prime ; conseillé pour un automatisme). Par défaut `true`. |

Une fonction peut déclarer deux hooks (`#@Hook Books, Library`) : avec une sélection, l'interface lance le hook `Books` avec les identifiants des livres ; sans sélection, le hook `Library` avec toute la bibliothèque. La fonction `ConfigScript` reste découverte mais n'apparaît pas dans les menus (bouton « Réglages »).

Hooks :

| Hook | Déclenchement | Appel |
|---|---|---|
| `Books` | Menu Scripts sur les livres sélectionnés | `fonction(books)` |
| `Library` | Menu Scripts sur toute la bibliothèque | `fonction(books)` |
| `BookOpened` | Ouverture d'un livre dans le lecteur | `fonction(book)` |
| `BookClosed` | Fermeture d'un livre | `fonction(book)` |
| `NewBooks` | Après une analyse qui a ajouté des livres | `fonction(books)` |
| `Startup` | Au démarrage de ComicRust | `fonction()` |
| `ConfigScript` | Bouton « Réglages » du script | `fonction()` |

**Menu Scripts (1.0.14).** Chaque fichier a une entrée (son `#@Group`) et un sous-menu de ses
commandes (`#@Menu`). Les fonctions dont le seul hook est `ConfigScript` n'y figurent pas :
le menu ajoute en fin de sous-menu « Réglages… », qui lance la fonction `ConfigScript`.
**Règle des deux hooks** : une fonction qui déclare `#@Hook Books, Library` n'apparaît
qu'une fois dans le sous-menu ; avec une sélection elle est appelée par le hook `Books`,
sans sélection par le hook `Library` (toute la bibliothèque). Un seul `#@Key` suffit donc
(l'état actif/inactif de l'utilisateur est conservé), et la fonction reçoit une liste
`books` éventuellement vide à traiter selon le contexte. Un ComicRust plus ancien ignore
`#@Group` et `#@Menu`.

```python
#@Name Library Organizer (Quick)
#@Group Library Organizer
#@Menu Ranger avec le dernier profil
#@Hook Books, Library
#@Key library-organizer-quick
def ranger_rapide(books):
    ...

#@Name Library Organizer : réglages
#@Group Library Organizer
#@Menu Réglages…
#@Hook ConfigScript
#@Key library-organizer-reglages
def reglages():
    ...
```

Une fonction sans paramètre est appelée sans argument. `BookOpened`, `BookClosed`,
`NewBooks` et `Startup` sont des **automatismes** : pas de question à l'utilisateur
(valeurs par défaut), modifications appliquées au fil de l'eau, délai maximum (5 min par
défaut, temps d'application des modifications par ComicRust non compté). Pour `Books` et `Library`, ComicRust montre un **aperçu** des modifications avant
de les appliquer.

En-têtes mal formés (sans valeur, hook inconnu, `#@Name` manquant…) : la fonction est
ignorée et un avertissement est affiché dans la fenêtre des scripts. Chaque script peut
être désactivé dans les réglages.

## Le module `comicrust`

```python
import comicrust
```

### Livres

- `comicrust.books()` : livres du contexte (sélection, bibliothèque, livre ouvert, nouveaux
  livres). Se parcourt comme une liste (`len`, `books[i]`, `for`), lue par lots de 500 :
  une bibliothèque de 5 000 livres ne pose pas de problème.
- `comicrust.book()` : premier livre du contexte (le livre ouvert).
- `comicrust.library_books()` : **toute** la bibliothèque, en **lecture seule**, lue par lots
  de 500 à la demande comme `books()` (calculs sur une série entière, doublons…). Les livres
  du contexte y sont les mêmes objets que dans `books()` ; modifier un autre livre est
  refusé par ComicRust (modification rejetée, signalée au journal).
  `comicrust.in_context(book)` dit si un livre est modifiable.
- `comicrust.applied_renames()` : bilan des renommages **réellement appliqués** lors de la
  dernière application (aperçu ▸ « Appliquer ») d'une exécution d'un script **du même
  fichier**, ou `None` : `{"script", "entry", "function", "date", "renames": [{"book",
  "from", "to"}]}`. ComicRust l'écrit dans `data\renommages\` après chaque application qui
  renomme au moins un fichier (seuls les renommages réussis y figurent) ; utile pour
  proposer d'annuler un rangement.
- Champs : `book.series` ou `book["Series"]` (noms en snake_case ou noms ComicRack :
  `book.language_iso` = `book["LanguageISO"]`). Champ vide → `None`.
- `book.id` (identifiant), `book.file` (chemin complet du fichier), `book.to_dict()`.

### Écrire soi-même dans un fichier

- `comicrust.read_only_reason()` : motif pour lequel les **fichiers** des livres ne doivent
  pas être modifiés (bibliothèque ComicRack liée en lecture seule, base hors ligne), ou `None`.
  Un script qui écrit directement dans un fichier (au lieu de passer par l'aperçu) doit
  refuser s'il rend un motif. Absent des ComicRust antérieurs à cette version :
  `getattr(comicrust, "read_only_reason", None)`.

### Modifications (mises en attente)

Un script ne modifie jamais directement la base ni les fichiers : il **demande**, ComicRust
vérifie et applique.

- `book.series = "X"`, `book["Series"] = "X"`, `book.set("Series", "X")` ; `None` vide le
  champ ; une liste devient un texte séparé par des virgules.
- `comicrust.rename_file(book, nouveau_chemin)` : chemin complet, ou simple nom de
  fichier (même dossier).
- `comicrust.write_info(book)` : écrire la fiche (ComicInfo.xml) dans le fichier.
- `comicrust.remove_empty_dirs_after_apply(dossiers)` : propose de supprimer ces dossiers
  **s'ils sont vides** une fois les renommages de l'exécution appliqués. Simples candidats :
  après « Appliquer », ComicRust recalcule lesquels sont réellement vides (aucun fichier ni
  sous-dossier ; un parent dont le seul contenu est un candidat vide devient vide à son tour),
  demande confirmation (Supprimer / Conserver), puis ne fait que des `rmdir` — jamais de
  suppression récursive ni de fichier supprimé, jamais une racine (lecteur, partage), un lien
  ou un chemin relatif. Rien n'est supprimé si l'aperçu est abandonné ou si aucun renommage
  n'a été fait. Rend le nombre de dossiers retenus. Absent des ComicRust antérieurs à 1.0.13 :
  tester `getattr(comicrust, "REMOVE_EMPTY_DIRS_AFTER_APPLY", False)` ; la liste est alors
  simplement ignorée et le script garde son secours (commande séparée).
- `comicrust.flush()` : envoyer tout de suite (fait automatiquement tous les 500
  changements et à la fin).

Champs modifiables : exactement ceux que ComicRust sait écrire (la même liste sert à
l'interface et aux scripts) — Series, Number, Count, Volume, Year, Month, Day, Title,
Publisher, Imprint, Writer, Penciller, Inker, Colorist, Letterer, CoverArtist, Editor,
Translator, Genre, StoryArc, SeriesGroup, AlternateSeries, AlternateNumber, AlternateCount,
Summary, Notes, Review, Web, LanguageISO, Format, AgeRating, BlackAndWhite, Manga,
PreferredFrontCover, Characters, Teams, MainCharacterOrTeam, Locations, CommunityRating,
ScanInformation, Tags, Released, Rating, EnableProposed, SeriesComplete, Checked, BookPrice,
BookAge, BookCondition, BookStore, BookOwner, BookCollectionStatus, BookNotes, BookLocation,
ISBN, CustomValuesStore.
En lecture seule : Id, File, FileSize, FileModifiedTime, FileCreationTime, PageCount, Pages,
Added, Opened, OpenCount, CurrentPage, LastPageRead, NewPages, Missing, ComicInfoIsDirty,
ComicBookIsDirty, CustomThumbnailKey, LastOpenedFromListId.

Une valeur refusée (année qui n'est pas un nombre, mois 13…) l'est **tout de suite** : elle
est notée dans le journal du script et ne figure pas dans l'aperçu.

Valeurs personnalisées (`GetCustomValue` / `SetCustomValue` de ComicRack) :
`book.custom_value("clé", défaut)` et `book.set_custom_value("clé", "valeur")` (`None` ou
`""` la supprime) ; c'est le champ `CustomValue:<clé>` (`book.set("CustomValue:clé", …)`).

Une demande sur un livre hors du contexte du script est refusée (journal).

### Interface

- `comicrust.progress(fraction, texte, detail=None, image=None)` : barre d'avancement
  (0 à 1) ; `detail` : sous-texte sous la barre ; `image` : image affichée à côté
  (couverture de l'album traité : octets JPEG/PNG/WebP/GIF/BMP ou chemin de fichier,
  2 Mo au plus ; `b""` la retire). `None` = inchangé : n'envoyer l'image que quand elle
  change.
- `comicrust.cancelled()` : vrai si l'utilisateur a cliqué sur « Arrêter » — à tester dans
  les boucles. Sans réaction en 1 s, `KeyboardInterrupt` est levée dans le script ; sans
  réaction quelques secondes de plus, le processus est arrêté.
  `comicrust.check_cancelled()` lève `comicrust.Cancelled`.
- `print(...)` et `comicrust.log(..., level="info"|"warning"|"error")` : journal du script.
- `comicrust.message(texte)` : message à l'utilisateur.
- `comicrust.ask(question, défaut)`, `comicrust.ask_choice(question, choix, défaut)`,
  `comicrust.confirm(question, défaut)` : questions (valeur par défaut pour un
  automatisme ou si l'utilisateur ferme la fenêtre).
- `comicrust.ask(question, valeur_actuelle, secret=True)` : saisie masquée (clé d'API,
  mot de passe) ; la valeur actuelle n'est ni affichée ni envoyée à l'interface, une
  réponse vide la garde.
- Valeurs de champ : texte, entier, réel, booléen ou `None`. Un réel non fini (`NaN`,
  infini) lève `ValueError` pour cette seule modification (interceptable) ; si le script
  s'arrête sur une erreur, les modifications valides déjà demandées restent visibles en
  aperçu.
- `comicrust.hook()`, `comicrust.interactive()`, `comicrust.args()`.
- `comicrust.form(...)`, `comicrust.choose(...)` : formulaires et listes de choix avec
  vignettes (section suivante).
- `comicrust.open_url(url)` : ouvre une adresse `http://` ou `https://` dans le
  navigateur (`ValueError` pour toute autre adresse) ; renvoie `False` sans rien ouvrir
  pour un automatisme.
- `comicrust.clipboard_set(texte)` : copie dans le presse-papiers (`False` pour un
  automatisme).

### Fenêtres : formulaires et listes de choix (v0.10.1)

Pour des réglages riches (onglets, listes à cocher, règles…) et le choix d'un album parmi
plusieurs résultats avec sa couverture, comme les fenêtres de Bedetheque Scraper ou de
Library Organizer dans ComicRack.

**Sans interface** (automatismes `NewBooks`, `BookOpened`… : personne pour répondre),
`form` et `choose` **renvoient toujours `None`** sans rien afficher (une ligne est écrite
dans le journal) : prévoir des valeurs par défaut. `None` aussi si l'utilisateur annule,
ferme la fenêtre (Échap) ou clique sur « Arrêter le script ».

#### `comicrust.form`

```python
bouton_et_valeurs = comicrust.form(titre, controles, buttons=("OK", "Annuler"),
                                   values=None, width=None, message=None, cancel=…,
                                   label_width=None)
```

- Renvoie `(bouton, valeurs)` : `bouton` = libellé du bouton du bas cliqué, ou clé d'un
  `ui.button` ; `valeurs` = dictionnaire clé → valeur de **tous** les contrôles (y compris
  ceux d'onglets non visités ou désactivés). Ou `None`.
- `buttons` : boutons du bas, alignés à droite dans l'ordre donné, le premier mis en avant
  (**Entrée** dans un champ d'une ligne le valide, sauf s'il annule) ; `cancel` : celui
  qui annule (rend `None`, sans vérification) — par défaut le **dernier** quand il y en a
  plusieurs, `cancel=None` : aucun.
- `values` : valeurs initiales qui remplacent les `default` (pour rouvrir un formulaire
  avec la saisie précédente) ; `width` : largeur en pixels (560 par défaut) ; `message` :
  texte d'introduction ; `label_width` (v0.10.2) : largeur de la colonne des libellés à
  gauche des champs (170 px par défaut, de 60 à 600 ; un libellé trop long est coupé et
  montré en entier au survol ; un champ sans libellé n'est pas décalé). Un formulaire trop
  haut défile.
- Avant de fermer, ComicRust vérifie les champs **actifs** : champ `required` vide, nombre
  hors de `min`/`max`, doublon dans une `list_edit` ; l'erreur s'affiche sous le champ,
  l'onglet concerné s'ouvre (marqué ⚠), le formulaire reste ouvert.
- Une description invalide (type inconnu, clé en double, `enabled_if` vers une clé
  inconnue, image trop grosse…) lève `comicrust.ScriptError` avec la raison.

Contrôles (`from comicrust import ui`) ; chacun est un simple dictionnaire
(`{"type": "text", "key": …}` s'écrit aussi à la main). Paramètres communs : `key` (nom de
la valeur), `label`, `default`, `help` (infobulle), `enabled_if` (actif seulement si :
`"clé"` cochée ou non vide, `"!clé"`, `"clé=valeur"`, `"clé!=valeur"` ; un conteneur
désactivé désactive son contenu), `width` (pixels).

| Fonction | Valeur rendue | Particularités |
|---|---|---|
| `ui.text(key, label, default="", placeholder=, required=, inserts=, paste=False, hints=, hint_none=)` | `str` | `inserts` : menu « Insérer ▾ » qui insère au curseur, ex. `[("{series}", "Série"), ("{number}", "Numéro")]` (modèles de nom) ; par groupes : `{"Texte": [("{series}", "Série")], "Nombres": [...]}` (titre par groupe) ; au-delà de 8 morceaux, un champ « Filtrer… » en tête du menu. `paste=True` (v0.10.2) : bouton « 📋 Coller » (remplace le texte par celui du presse-papiers). `hints` (v0.10.2) : aperçu sous le champ pendant la saisie, paires `(expression_régulière, texte)` : la première qui correspond au texte saisi s'affiche (✔), sinon `hint_none` (⚠) si le champ n'est pas vide ; expressions de la caisse Rust `regex` (syntaxe de Python sans références arrière ni assertions avant/arrière), 32 au plus |
| `ui.textarea(key, label, default="", rows=4, …)` | `str` | plusieurs lignes, `inserts` aussi |
| `ui.secret(key, label, default=valeur_actuelle, paste=False)` | `str` | saisie masquée ; la valeur actuelle n'est **ni affichée ni envoyée** à l'interface ; vide = valeur actuelle rendue ; `paste=True` : bouton « Coller » |
| `ui.checkbox(key, label, default=False)` | `bool` | |
| `ui.number(key, label, default=0, min=, max=, step=1, decimals=0)` | `int` (ou `float` si `decimals`) | bornes vérifiées |
| `ui.choice(key, label, choices, default=None, editable=False, required=False, submit_on_change=False)` | valeur du choix | liste déroulante ; `editable` : saisie libre (texte rendu tel quel) ; `submit_on_change=True` : choisir une valeur rend aussitôt le formulaire au script (voir « Liste qui renvoie le formulaire ») |
| `ui.radio(key, label, choices, default=None, horizontal=False)` | valeur du choix | premier choix par défaut |
| `ui.multichoice(key, label, choices, default=(), height=None, required=False)` | `list` des valeurs cochées | liste à cocher avec « Tout » / « Rien » (champs à récupérer…) |
| `ui.list_edit(key, label, default=(), choices=None, unique=True, required=False)` | `list` de `str` | ajouter (Entrée), retirer, monter, descendre ; `choices` : suggestions |
| `ui.table(key, label, columns, default=())` | `list` de lignes (`list`) | tableau éditable : `ui.column(titre, type="text"|"number"|"checkbox"|"choice", choices=, width=)` ; ajouter, retirer, ordonner les lignes |
| `ui.folder(key, label, default="", required=)` | `str` | bouton « Parcourir… » |
| `ui.file(key, label, default="", filters=[("Images", ["jpg", "png"])], save=False)` | `str` | `save=True` : « Enregistrer sous » |
| `ui.label(texte, style=None)` | — | `style` : `"bold"`, `"small"`, `"weak"`, `"heading"`, `"warning"`, `"error"` |
| `ui.separator()` | — | |
| `ui.image(octets_ou_chemin, caption=None, max_width=240, max_height=320)` | — | couverture… (2 Mo au plus) |
| `ui.group(titre, [contrôles])` | — | cadre titré |
| `ui.columns([contrôles], [contrôles], …, widths=None)` | — | colonnes côte à côte (2 couvertures à comparer…) ; `widths` (v0.10.2) : largeur de chaque colonne en pixels, `None` pour partager la place restante (ex. `widths=[120, None]` : couverture étroite, texte à côté) ; sans `widths`, colonnes égales |
| `ui.tabs({"Onglet": [contrôles], …})` | — | onglets |
| `ui.button(key, label, validate=False)` | — | ferme le formulaire et rend `(key, valeurs)` (voir plus bas) |

`choices` : liste de textes, de paires `(valeur, libellé)` ou dictionnaire
`{valeur: libellé}`.

Exemple (réglages à onglets, à la manière de Bedetheque Scraper) :

```python
import comicrust
from comicrust import ui

CHAMPS = ["Series", "Title", "Writer", "Penciller", "Colorist", "Summary", "Genre"]

#@Name Réglages
#@Hook ConfigScript
def reglages():
    s = comicrust.settings()
    r = comicrust.form("Réglages du scraper", [
        ui.tabs({
            "Options": [
                ui.radio("langue", "Langue", [("fr", "Français"), ("en", "Anglais")], horizontal=True),
                ui.checkbox("debug", "Journal de débogage"),
                ui.number("log_max", "Taille max du journal (Ko)", 500, min=10, max=10000, enabled_if="debug"),
                ui.choice("choix", "Choix de l'album", [("0", "Jamais"), ("1", "Toujours"),
                                                        ("2", "Automatique après délai")]),
                ui.number("delai", "Délai (s)", 5, min=1, max=60, enabled_if="choix=2"),
                ui.secret("cle", "Clé d'API", default=s.get("cle")),
            ],
            "Champs": [ui.multichoice("champs", "Champs à récupérer", CHAMPS, default=CHAMPS)],
        }),
    ], values=s)
    if r is None:
        return                      # annulé : rien n'est changé
    bouton, valeurs = r
    s.update(valeurs)
    s.mark_secret("cle")
```

**Formulaire dynamique** (profils de Library Organizer : nouveau, renommer, supprimer…) :
un `ui.button` ferme le formulaire et rend sa clé avec les valeurs saisies ; le script
fait l'action et rouvre le formulaire avec `values=` :

```python
valeurs = {"profil": "Défaut"}
while True:
    profils = sorted(tous_les_profils)
    r = comicrust.form("Library Organizer", [
        ui.choice("profil", "Profil", profils),
        ui.button("nouveau", "Nouveau profil…"),
        ui.text("modele", "Modèle", "{publisher}/{series}", required=True,
                inserts=[("{series}", "Série"), ("{number}", "Numéro"), ("{year}", "Année")]),
        ui.table("regles", "Ne pas déplacer si", [
            ui.column("Champ", "choice", choices=["Series", "Publisher", "Tags"]),
            ui.column("Opérateur", "choice", choices=["est", "contient"]),
            ui.column("Valeur")]),
        ui.list_edit("exceptions", "Dossiers vides à garder"),
    ], buttons=("Enregistrer", "Fermer"), values=valeurs)
    if r is None:
        break
    bouton, valeurs = r
    if bouton == "nouveau":
        nom = comicrust.ask("Nom du nouveau profil :")
        ...                         # créer le profil, puis la boucle rouvre le formulaire
        continue
    enregistrer(valeurs)
    break
```

**Liste qui renvoie le formulaire** (`submit_on_change=True`, ComicRust 1.0.13) : choisir une valeur
dans la liste ferme le formulaire comme le ferait un bouton, sans valider les champs : `comicrust.form`
rend `(clé_de_la_liste, valeurs)` — la **clé du champ** sert de « bouton » et `valeurs` contient la valeur
choisie. Le script réagit puis rouvre le formulaire avec `values=`, comme pour un `ui.button`. Sans effet
sur une liste `editable`. Pour rester compatible avec une application plus ancienne (qui ignorerait l'option),
tester la constante `comicrust.FORM_SUBMIT_ON_CHANGE` :

```python
auto = getattr(comicrust, "FORM_SUBMIT_ON_CHANGE", False)
liste = ui.choice("profil", "Profil", profils, submit_on_change=True) if auto else ui.choice("profil", "Profil", profils)
# ... si auto est faux, garder un bouton « Afficher ce profil » (ui.button) pour recharger
```

Fenêtre des doublons (deux couvertures côte à côte et des boutons) :

```python
r = comicrust.form("Ce fichier existe déjà", [
    ui.columns(
        [ui.label("À déplacer", style="bold"), ui.image(couv_nouveau), ui.label(infos_nouveau)],
        [ui.label("Déjà présent", style="bold"), ui.image(couv_ancien), ui.label(infos_ancien)],
    ),
    ui.checkbox("tous", "Faire de même pour tous les conflits"),
], buttons=("Remplacer", "Garder les deux", "Ne pas déplacer", "Annuler"))
```

#### `comicrust.choose`

```python
rang = comicrust.choose(titre, colonnes, lignes, images=None, multi=False, default=None,
                        message=None, filter=None, timeout=None, thumb_size=None,
                        layout=None)
```

- Deux présentations (`layout`, v0.10.2) :
  - `"cards"` (**fiches**, par défaut quand `images` est donné) : une fiche par résultat,
    la couverture à gauche, la **première colonne en gras** puis les autres colonnes, une
    par ligne (« Colonne : valeur », cellules vides omises) ; liste « Trier par » (ordre
    d'origine ou une colonne, ⬆/⬇) ;
  - `"table"` (par défaut sans image) : tableau **triable** (clic sur un titre de
    colonne : numérique si les cellules sont des nombres, sinon ordre « naturel » 2 < 10),
    avec une colonne de vignettes si `images` est donné (survoler une vignette l'agrandit).
- L'image de la ligne survolée ou choisie est montrée en grand à droite, avec toutes ses
  cellules. Curseur « Taille » : hauteur des vignettes (de 48 à 320 px). **Double-clic**
  (ou Entrée) = choisir ; ↑/↓ (Page préc./suiv. : 5 lignes) changent de ligne.
- `colonnes` : titres ; `lignes` : une liste de cellules par ligne (ou un simple texte).
- `images` : une par ligne, `None` pour aucune : octets JPEG/PNG/WebP/GIF/BMP ou chemin de
  fichier ; **2 Mo au plus chacune et 12 Mo en tout** (`ValueError` sinon, avant tout
  envoi). Elles sont décodées et réduites par ComicRust, hors de l'interface.
- Renvoie le **rang** de la ligne choisie dans `lignes` (quel que soit le tri ou le
  filtre), la liste des rangs avec `multi=True` (lignes cochées par clic), ou `None`.
- `default` : rang (ou liste) choisi au départ ; `filter` : champ de filtre (tous les mots,
  sans casse ; par défaut au-delà de 8 lignes) ; `timeout` : secondes après lesquelles la
  sélection est validée toute seule (option « choix automatique » de Bedetheque Scraper ;
  toute action de l'utilisateur arrête le compte à rebours ; sans sélection : `None`) ;
  `thumb_size` : hauteur des vignettes au départ (64 px par défaut, 320 au plus).
- **Images chargées après l'ouverture** (v0.10.2) : à la place d'une image, une
  **fonction** sans argument qui rend l'image (octets, chemin ou `None`). La fenêtre
  s'ouvre tout de suite (indicateur animé dans la vignette) ; pendant qu'elle est ouverte,
  le module `comicrust` appelle ces fonctions une à une (dans l'ordre des lignes, la ligne
  par défaut d'abord, et **la ligne survolée ou choisie en priorité**) et envoie chaque
  image dès qu'elle est prête. `comicrust.on_demand(fonction)` : appelée **seulement** si
  l'utilisateur survole ou choisit la ligne (« 👁 » dans la vignette). Les fonctions
  tournent dans le fil du script, entre deux vérifications de la réponse : dès que
  l'utilisateur a choisi, plus rien n'est chargé (au plus l'image en cours). Une erreur
  dans une fonction laisse la ligne sans image (avertissement au journal, trois au plus).
  Mêmes limites (2 Mo par image, 12 Mo pour la fenêtre).

```python
albums = chercher(book.series)               # [(titre, numéro, année, url_couv, url), …]
couvs = [comicrust.http_get(a[3]) if a[3] else None for a in albums]
i = comicrust.choose("Quel album ?", ["Titre", "N°", "Année"],
                     [a[:3] for a in albums], images=couvs, default=0,
                     timeout=10 if reglages["choix"] == "2" else None)
if i is None:
    return                                   # ignoré
album = albums[i]

# Fenêtre ouverte tout de suite, couvertures téléchargées ensuite (survol d'abord) :
couvs = [(lambda u=a[3]: comicrust.http_get(u)) if a[3] else None for a in albums]
i = comicrust.choose("Quel album ?", ["Titre", "N°", "Année"], [a[:3] for a in albums],
                     images=couvs)
```

### Réglages du script

```python
s = comicrust.settings()          # dictionnaire, commun aux fonctions du fichier
s["api_key"] = "…"
s.mark_secret("api_key")          # stockée chiffrée (Windows) ; ailleurs non conservée
s.save()                          # aussi fait automatiquement à la fin si modifié
```

### Outils

- `comicrust.format_name("{publisher}/{series} #{number:03} ({year})", book)` : nom de
  fichier à partir des champs ; caractères interdits remplacés par `_` dans les valeurs ;
  champ vide → texte vide.
- `comicrust.http_get(url, headers)`, `http_get_text`, `http_get_json` : téléchargement
  avec `urllib` (bibliothèque standard, utilisable directement aussi). Un `User-Agent` est
  ajouté (Comic Vine refuse celui de Python). Sous Windows, les certificats SSL sont ceux
  du magasin Windows.

## Dans ComicRust

- Menu **📜 Scripts** de la barre d'outils : scripts `Library` (toute la bibliothèque) et
  `Books` (livres sélectionnés), « Ouvrir le dossier des scripts », « Recharger les
  scripts », « Gérer les scripts… » et la case « Exécuter les automatismes ».
- Menu contextuel d'un livre : **📜 Scripts ▸** (scripts `Books` sur la sélection).
- **Gérer les scripts** : scripts rangés par hook, case pour activer / désactiver chacun,
  description, fichier, bouton « Réglages… » quand le fichier a une fonction `ConfigScript`,
  avertissements de lecture des en-têtes, journal des automatismes.
- Un script lancé d'un menu ouvre une fenêtre (avancement, journal copiable, « Arrêter ») ;
  ses questions s'affichent dans une petite fenêtre (Annuler = valeur par défaut ; arrêter le
  script pendant une question rend aussi la valeur par défaut). À la fin, un **aperçu**
  montre pour chaque livre les champs (avant → après), les renommages (conflits signalés :
  destination existante, deux livres vers le même fichier, fichier introuvable) et les
  écritures d'infos ; on coche les livres à modifier puis « Appliquer » (ou « Annuler »).
  Après un arrêt, ce qui avait déjà été demandé peut être vu en aperçu ; rien n'est appliqué
  sans accord.
- Application : fiches, puis renommages, puis écriture des infos dans les fichiers (comme
  « Écrire les infos dans le fichier »), suivies d'un bilan.
- Bibliothèque en lecture seule (ComicRack MySQL sans écriture, `ComicDb.xml`) : l'aperçu
  s'affiche mais « Appliquer » est refusé, avec la marche à suivre ; les automatismes ne
  sont pas lancés (signalé une fois par session).
- Chemins des renommages : normalisés avant l'aperçu, et c'est ce texte qui est écrit dans
  la fiche (ComicRack compare les chemins comme du texte : `D:\BD\x.cbz` et `D:/BD//x.cbz`
  seraient deux livres). Séparateur `\` pour un chemin Windows (lettre de lecteur ou
  partage `\\serveur\partage`), `/` sinon ; refusés : `.` et `..`, chemin Windows sans
  lecteur ni partage (`\BD\…`). Sous la même racine que le livre, l'écriture d'origine est
  gardée (casse comprise : un livre en `\\NAS\BD\…` reste en `\\NAS\BD\…`).
- **Automatismes** (`Startup` après le chargement de la bibliothèque, `BookOpened` /
  `BookClosed` dans le lecteur, `NewBooks` après une analyse des dossiers qui a ajouté des
  livres) : **désactivés par défaut** (case « Exécuter les automatismes ») car ils modifient
  la bibliothèque sans aperçu. Un seul automatisme à la fois par hook (les suivants
  attendent), jamais pendant un transfert ; erreurs signalées avec le nom du script.
- Réglages des scripts gardés dans `data\comicrust.ron` (valeurs secrètes chiffrées).
- **Version Tauri (`ComicRust-Tauri.exe`)** : même fonctionnement, avec ces différences
  d'interface. Menu **📜 Scripts** de la barre d'outils : scripts `Library`, scripts `Books`,
  « Gérer les scripts… », « Recharger les scripts » (le dossier `scripts\` est indiqué dans
  « Gérer les scripts »). Dans « Gérer les scripts » : case « Exécuter les scripts
  automatiques » (décochée par défaut), « ⚙ Configurer… » (lance la fonction `ConfigScript` du
  fichier) et « Réglages… » (réglages enregistrés, communs à tout le fichier ; une valeur
  secrète s'affiche « •••• » et reste inchangée si on n'y touche pas). Questions : saisie de
  texte (masquée pour `secret=True`), choix dans une liste (`ask_choice`) ou Oui / Non
  (`confirm`) ; Annuler ou Échap = valeur par défaut. Fenêtre **Infos** : bouton
  **📜 Scripts ▾** (scripts `Editor`) qui remplit les champs sans rien enregistrer (et coche
  « Écrire aussi les infos dans le fichier » si le script le demande). Réglages des scripts
  enregistrés dans `data\comicrust-tauri.json` (section `scripts`).

## Exemples

### Nettoyer les séries (menu)

```python
import comicrust

#@Name Nettoyer les séries
#@Hook Books, Library
#@Description Retire les espaces en trop dans le nom des séries.
def nettoyer(books):
    for i, book in enumerate(books):
        if comicrust.cancelled():
            break
        comicrust.progress(i / len(books), book.series or "")
        if book.series:
            book.series = " ".join(book.series.split())
```

### Ranger les fichiers

```python
import os
import comicrust

#@Name Ranger par éditeur et série
#@Hook Books
def ranger(books):
    racine = comicrust.ask("Dossier de destination ?", r"D:\BD")
    for book in books:
        if not book.file or not book.series:
            continue
        ext = os.path.splitext(book.file)[1]
        nom = comicrust.format_name("{publisher}/{series}/{series} #{number:03}", book)
        comicrust.rename_file(book, os.path.join(racine, nom + ext))
```

### Comic Vine, avec réglages

```python
import urllib.parse
import comicrust

#@Name Réglages Comic Vine
#@Hook ConfigScript
def reglages():
    s = comicrust.settings()
    s["api_key"] = comicrust.ask("Clé d'API Comic Vine :", s.get("api_key", ""), secret=True)
    s.mark_secret("api_key")

#@Name Résumé depuis Comic Vine
#@Hook Books
def resume(books):
    cle = comicrust.settings().get("api_key")
    if not cle:
        comicrust.message("Indiquez d'abord la clé d'API (Réglages du script).")
        return
    for book in books:
        q = urllib.parse.urlencode({"api_key": cle, "format": "json",
                                    "filter": "name:%s" % book.series, "limit": 1})
        r = comicrust.http_get_json("https://comicvine.gamespot.com/api/volumes/?" + q)
        if r.get("results"):
            book.summary = r["results"][0].get("deck")
    # puis écrire les fiches dans les fichiers :
    for book in books:
        comicrust.write_info(book)
```

### Automatisme : noter la date de lecture

```python
import datetime

#@Name Noter l'ouverture
#@Hook BookOpened
def ouvert(book):
    book.notes = "Ouvert le %s" % datetime.date.today().isoformat()
```

## Fonctionnement (pour les curieux)

- Chaque exécution lance un processus Python séparé : un script qui plante ou boucle ne
  fait pas tomber ComicRust.
- Dialogue en JSON par lignes : entrée standard (ComicRust → script) et sortie standard
  d'origine (script → ComicRust). `print()` est redirigé vers le journal (stderr). Le
  protocole porte un numéro de version (3 depuis la v0.10.1 : formulaires, listes de
  choix, `open_url`, presse-papiers, image de progression, lecture de toute la
  bibliothèque, bilan des renommages appliqués) : un module `comicrust.py` plus ancien ou
  plus récent que ComicRust est refusé avec un message clair (le module est réécrit par
  ComicRust à chaque lancement, il a donc toujours la bonne version). Les images
  voyagent en base64 (un message fait 20 Mo au plus). v0.10.2 (même protocole 3, ajout
  compatible) : vignettes d'une liste de choix envoyées après son ouverture
  (`choose_image`) et lignes attendues signalées au script (`choose_want`).
- Journal d'une exécution : 1 Mo au plus ; au-delà, les lignes ne sont plus transmises à la
  fenêtre (« journal tronqué »). Un texte non encodable en UTF-8 (nom de fichier mal encodé)
  arrive avec le caractère « � » au lieu de faire échouer le message. Python terminé mais
  canal resté ouvert (processus fils) : l'exécution se termine après le délai de grâce.
- Le module `comicrust.py` est intégré à ComicRust et écrit à chaque lancement dans
  `data\python\` à côté de `ComicRust.exe` (ComicRust est portable : rien n'est écrit
  hors de son dossier) ; ne pas le modifier.
- Fermeture de ComicRust pendant un script : le script est arrêté (annulation, puis arrêt
  forcé de Python) ; pendant « Appliquer », ComicRust attend la fin du livre en cours
  (« Application des modifications en cours… ») et se ferme ensuite : un fichier déplacé a
  toujours sa fiche à jour. Si ComicRust disparaît (plantage), Python s'arrête de lui-même
  (fin du dialogue détectée) ; sous Windows, Python et les programmes lancés par le script
  sont dans un « Job Object » fermé avec ComicRust.
- Python est lancé en mode isolé (`-I`) : `PYTHONPATH` et le dossier utilisateur sont
  ignorés ; ComicRust ajoute lui-même le dossier du script et `scripts\lib` à `sys.path`.

### Paquet Windows (Python « embeddable »)

- Le zip contient dans `python\` la distribution officielle `python-3.13.17-embed-amd64.zip`
  (Python 3.13.17), téléchargée par la CI depuis python.org et **refusée si son empreinte
  SHA-256 diffère** de celle figée dans `.github/python-embarque.env` (relevée sur la page
  de la version). Sa licence (PSF) est dans `licences\Python-LICENSE.txt`.
- Contenu : `python.exe`, `python313.dll`, `python3.dll`, `python313.zip` (bibliothèque
  standard), `python313._pth`, les `.pyd` (`_ssl`, `_socket`, `select`, `_hashlib`,
  `unicodedata`, `_ctypes`, `_lzma`, `_bz2`, `pyexpat`, `_sqlite3`…) et leurs DLL
  (`libssl-3*.dll`, `libcrypto-3*.dll`, `libffi-8.dll`, `sqlite3.dll`, `vcruntime140*.dll`).
- `python313._pth` est laissé tel quel (`import site` commenté : pas de `site-packages`) ;
  ComicRust ajoute lui-même le dossier du script et `scripts\lib` à `sys.path`.
- Certificats : `ssl.create_default_context()` charge sous Windows les magasins « ROOT » et
  « CA » du système ; aucun fichier de certificats à livrer. (Un PC très ancien ou hors
  ligne peut ne pas avoir toutes les racines : Windows les télécharge à la demande pour
  ses propres connexions, pas pour Python.)
- La CI vérifie le paquet : modules natifs (`ssl`, `sqlite3`…), une connexion HTTPS, puis
  les scripts fournis exécutés avec ce Python (test `tests/scripts_exemples.rs`).

## Modules supplémentaires

- **Module pur Python** (sans fichier `.pyd` compilé) : copier le dossier du paquet (celui
  qui contient `__init__.py`), ou le fichier `.py` d'un module simple, dans `scripts\lib\`.
  Une « wheel » (`.whl`) de PyPI est un zip : l'ouvrir et en copier le dossier. Les
  dépendances s'installent de la même façon.
- **Avec un autre Python 3.13 installé** sur le PC (même version mineure, 64 bits), pip
  peut installer directement dans `scripts\lib` :
  `py -3.13 -m pip install --target "C:\…\ComicRust\scripts\lib" nom-du-paquet` (les
  modules compilés conviennent alors aussi, puisqu'ils visent la même version).
- **pip dans le Python embarqué** : non fourni. Pour l'activer, à vos risques (une mise à
  jour de ComicRust remet le `python313._pth` d'origine : il faut alors décommenter à
  nouveau `import site` ; un changement de version de Python rend les paquets compilés
  inutilisables) : décommenter
  `import site` dans `python\python313._pth`, télécharger `get-pip.py`
  (<https://bootstrap.pypa.io/get-pip.py>) et lancer `python\python.exe get-pip.py` ; les
  paquets vont alors dans `python\Lib\site-packages`. Préférer `scripts\lib`, qui
  survit aux mises à jour.
- Autre solution : un Python complet désigné par `COMICRUST_PYTHON` (voir plus haut).
