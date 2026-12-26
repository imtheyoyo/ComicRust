# Journal des modifications

Toutes les versions de ComicRust, de la plus récente à la plus ancienne. Chaque section est
publiée telle quelle comme notes de la release GitHub correspondante (et affichée dans
ComicRust par « Nouveautés… » lors d'une mise à jour). Chaque version a sa recette dans
[`recette/`](recette).

## [tauri-v1.1.1] — 2026-12-26

### Corrections
- **Coupure pendant un déplacement ou un renommage** (plantage, courant) : à l'ouverture suivante, chaque fichier est remis là où la
  bibliothèque l'indique, sans rien remplacer. Un disque ou un partage absent ne bloque pas l'ouverture : la réparation attend.
  Dans une bibliothèque ComicRack en lecture seule, aucun fichier n'est touché.
- **Déplacement entre deux disques ou partages** : la copie est vérifiée avant que l'original soit supprimé, et une coupure ne laisse
  plus de livre incomplet sous son nom définitif. L'annulation fonctionne aussi entre deux disques.
- **« Annuler » avec la base ComicRack** : chaque livre est annulé avec son fichier. En cas d'échec, le message nomme les livres
  concernés et « Annuler » peut être relancé pour eux. Une fiche changée entre-temps dans ComicRack n'est pas écrasée ; si le script
  a aussi écrit dans les fichiers, ce contrôle reste celui de la 1.1.0.
- **Pages d'une fiche ComicRack** : les informations que ComicRust ne connaît pas sont conservées.
- **Traduction Google** : le message donne la vraie cause d'un refus (clé, facturation, quota, restriction…).
- Un script qui produit trop de modifications est arrêté avant de remplir la mémoire.
- Le mot de passe MySQL est masqué s'il figure dans un message d'erreur.

### À savoir pour la mise à jour
- Aucune fonction nouvelle, aucun réglage à changer.

### Recette
- [recette/tauri-v1.1.1.md](recette/tauri-v1.1.1.md)

## [docker-v0.5.0] — 2026-12-26

### Nouveautés
- **Analyse automatique des dossiers** : toutes les heures, 6 ou 12 heures, ou chaque jour à l'heure choisie, même sans page ouverte.
  Un disque absent ou un dossier vide est sauté et signalé, sans marquer ses livres manquants. Un livre retiré de la bibliothèque ne
  revient pas de lui-même. Désactivée par défaut.
- **Traduction automatique** en français des textes écrits par les scripts (résumé, notes, critique, informations de numérisation), avec
  DeepL, Google ou Google sans clé. Réservée aux administrateurs, désactivée par défaut.
- **Mise à jour des scripts fournis depuis GitHub**, à la demande d'un administrateur, sans changer d'image. Chaque fichier est
  contrôlé, vos scripts et vos réglages ne changent pas, et le retour aux scripts de l'image reste possible.
- **Accueil « Étagères »** : sélection de plusieurs livres, raccourcis clavier, menus complets sur les livres et les séries, glisser vers une liste.
- **Exemple d'installation complet** en un seul fichier compose (bibliothèque, MySQL, scripts), avec son `.env.example`.

### Corrections
- Accueil « Étagères » : la largeur du détail d'un livre se règle depuis cette page, à la souris, au doigt ou au clavier.
- Ouvrir la page pendant qu'un disque manque ne marque plus ses livres manquants.

### À savoir pour la mise à jour
- Rien ne change d'office. Les réglages et les scripts sont gardés.

### Recette
- [recette/docker-v0.5.0.md](recette/docker-v0.5.0.md)

## [docker-v0.4.0] — 2026-12-25

### Nouveautés
- **Trois dispositions** sur ordinateur, au choix de chaque compte : Classique, Étagères (accueil, reprise de lecture, séries) et
  Tableau dense (tableau, fiche à onglets, tâches du serveur).
- **Scripts Python** pour les administrateurs : Bedetheque, Comic Vine, nettoyage, Library Organizer, conversion en WebP, et vos propres
  scripts déposés sur le serveur. Désactivés par défaut. Un script ne peut lire ni les comptes, ni les mots de passe.
- **Fichiers des livres** modifiables par les scripts, seulement si vous l'activez dans le compose.
- **Fiches de la base ComicRack** modifiables par un administrateur, sur choix explicite. Seuls les champs changés sont écrits ; une fiche
  modifiée entre-temps par ComicRack n'est pas écrasée. L'avancement et les listes n'y sont jamais écrits.
- **Téléphone** : de 2 à 5 colonnes de couvertures.

### Corrections
- L'ancien mot de passe MySQL saisi dans l'interface est effacé des données après une première connexion réussie avec le fichier secret.
- Bilan des listes d'un compte limité : plus de faux écart avec ComicRack.

### À savoir pour la mise à jour
- Rien ne change d'office : disposition Classique, scripts désactivés, base ComicRack en lecture seule.
- Sauvegarder la bibliothèque et la base ComicRack avant d'autoriser une écriture.

### Recette
- [recette/docker-v0.4.0.md](recette/docker-v0.4.0.md)

## [docker-v0.3.0] — 2026-12-24

### Nouveautés
- **Extraction rangée par livre** : les pages extraites vont dans un sous-dossier au nom du livre.
- **Téléphone et tablette** : une disposition adaptée au doigt s'affiche d'elle-même. Rien ne change sur ordinateur.
- **Bibliothèque de ComicRack (MySQL)** : les comptes peuvent consulter et lire la bibliothèque de ComicRack, toujours en lecture
  seule. ComicRust refuse d'écrire dans une base de ComicRack, même réglée par erreur. Les chemins réseau sont reliés aux dossiers du serveur et les listes viennent d'une copie de `ComicDb.xml`.
- **Bibliothèque commune de ComicRust (MySQL)** : modifiée par les administrateurs, consultée par les autres comptes.
- **Avancement propre à chaque compte**, jamais écrit dans la base commune. Les dossiers partagés s'appliquent aussi à elle.
- **Migration** entre une bibliothèque personnelle et MySQL, dans les deux sens : copie, vérification, puis bascule sur demande.
  L'original n'est jamais modifié. Un ajout à la bibliothèque commune conserve les livres déjà présents.
- **Mot de passe MySQL dans un fichier secret Docker**, ou saisi dans l'interface et chiffré.

### Corrections
- Un sous-dossier n'est plus surveillé deux fois quand son parent l'est aussi.
- Un livre absent n'est plus affiché comme présent quand son dossier est vide.

### À savoir pour la mise à jour
- Rien ne change d'office : MySQL est facultatif et chaque compte garde sa bibliothèque personnelle.
- Un retour à la 0.2.0 ignore la bibliothèque commune, sans l'effacer.

### Recette
- [recette/docker-v0.3.0.md](recette/docker-v0.3.0.md)

## [docker-v0.2.0] — 2026-12-24

### Nouveautés
- **Dossiers partagés par compte** : à la création d'un compte, l'administrateur choisit dans un arbre les dossiers ou
  sous-dossiers visibles. Le compte ne voit rien d'autre : livres, listes, couvertures, explorateur, MCP.
- **Droits modifiables à tout moment**, avec effet immédiat. Après un retrait, les données du compte sont conservées : les livres
  reviennent avec leur avancement et leurs listes si le dossier est de nouveau partagé.
- **Dossiers partagés déjà surveillés** : le nouveau compte n'a rien à ajouter.
- **Extraction séparée** : chaque compte non administrateur a son propre sous-dossier.

### À savoir pour la mise à jour
- Les comptes non administrateurs existants n'ont accès à aucun livre jusqu'à ce que l'administrateur choisisse leurs dossiers.
- Un retour à la 0.1.1 supprime toutes les restrictions.

### Recette
- [recette/docker-v0.2.0.md](recette/docker-v0.2.0.md)

## [docker-v0.1.1] — 2026-12-23

### Nouveautés
- **Couvertures partagées entre les comptes** : chacune est calculée une seule fois et rangée dans un cache commun. Un compte ne
  voit toujours que celles de ses propres livres.
- **Profils allégés** : les thèmes livrés ne sont plus recopiés dans chaque profil, et les anciennes copies sont supprimées au
  premier démarrage. Comptes, livres, listes, avancement, préférences et thèmes personnels sont conservés.

### Corrections
- Les rapports et le diagnostic indiquent « ComicRust Docker » et sa version, au lieu de la version Windows.
- Une action refusée pendant une analyse des dossiers répond 409 et non plus 500.
- Un livre dont le fichier est absent n'affiche plus son ancienne couverture.

### Recette
- [recette/docker-v0.1.1.md](recette/docker-v0.1.1.md)

## [docker-v0.1.0] — 2026-12-22

Première version Docker de ComicRust, pour le réseau local. La version Windows ne change pas.

### Nouveautés
- **ComicRust dans un navigateur.** Un conteneur (`ghcr.io/imtheyoyo/comicrust:0.1.0`, `linux/amd64`) sert la même interface
  que la version Windows : bibliothèque, listes, fiches, lecteur. Installation : [docs/docker/INSTALLATION.md](docs/docker/INSTALLATION.md).
- **Comptes avec profil séparé** : chaque compte a sa bibliothèque SQLite, ses listes, son avancement et ses préférences.
- **Bibliothèque en lecture seule** : les fichiers de BD ne sont jamais modifiés.
- **Extraction de pages** vers un dossier dédié du serveur, au format d'origine.
- **Pilotage par une IA (MCP)** avec un jeton par compte, révocable.

### Limites
- HTTP sans chiffrement : à garder sur le réseau local.
- Pas encore de MySQL, de scripts, de traduction, de scan automatique ni des dispositions B et C.

### Recette
- [recette/docker-v0.1.0.md](recette/docker-v0.1.0.md)

## [tauri-v1.1.0] — 2026-12-22

### Nouveautés
- **Aucun changement visible dans cette version.** C'est un travail de fond : les commandes de ComicRust (bibliothèque,
  lecteur, édition, listes, scripts, mises à jour, transfert, diagnostic…) passent par une couche commune qui ne dépend plus
  de la fenêtre Tauri. Elle prépare la version Docker, qui utilisera exactement les mêmes commandes depuis un navigateur.
- Le dossier de données peut être imposé par la variable d'environnement `COMICRUST_DATA` (utile en conteneur ; sans elle,
  le comportement portable habituel reste inchangé). Les adresses des couvertures et des pages sont désormais un réglage du
  service plutôt qu'un test de plateforme.

### Corrections
- Aucune.

### Recette
- Non-régression complète demandée : voir `recette/tauri-v1.1.0.md`.

## [tauri-v1.0.27] — 2026-12-21

### Nouveautés
- **Annuler la dernière action.** Un bouton « Annuler » dans la barre d'outils et le raccourci Ctrl+Z défont les dernières
  actions faites par erreur, jusqu'à 20 en arrière (l'historique est gardé en mémoire et vidé à la fermeture de ComicRust ou
  au changement de bibliothèque). L'infobulle du bouton indique l'action qui sera annulée. Sont annulables : toutes les
  opérations sur les listes et les dossiers de listes (créer, renommer, supprimer, déplacer, ajouter ou retirer des livres,
  importer, modifier les critères), les modifications de fiches (à la main ou par un script), « marquer comme lu / non lu »,
  le retrait de la bibliothèque (mode ComicRust) et le renommage ou déplacement de fichiers. Si l'élément a été modifié
  entre-temps (par exemple depuis ComicRack), l'annulation est refusée avec un message clair. Ne sont pas annulables : la
  conversion CBR vers CBZ, l'écriture de ComicInfo.xml dans les fichiers, les scans, les transferts et les réglages.
- **Confirmation avant de retirer des livres d'une liste de lecture** avec la touche Suppr (jusqu'ici, aucun avertissement).

### Corrections
- **Fenêtre « Retirer de la bibliothèque » parfois vide.** La fenêtre ignore maintenant les réponses tardives d'une demande
  précédente, affiche toujours le résumé « Retirer N livre(s) de la bibliothèque ? », reste annulable pendant la vérification
  des fichiers et propose « Retirer sans vérifier » si la vérification est longue.
- **Bedetheque Scraper 2 : rang écrit avec des zéros** (par exemple « 0088 - Silver Surfer ») : le rang est retiré comme les
  autres.
- **Comic Vine : le journal indique le mode** (champs remplis remplacés ou non) et, pour chaque livre, les champs modifiés,
  ce qui permet de comprendre l'effet de l'option « Remplacer ».

### Recette
[recette/tauri-v1.0.27.md](recette/tauri-v1.0.27.md)

## [tauri-v1.0.26] — 2026-12-21

### Nouveautés
- **Comic Vine : couvertures dans les listes de choix.** Quand plusieurs séries (ou plusieurs numéros) conviennent, la liste
  est présentée en fiches avec la couverture de chacun, chargée pendant que la fenêtre est ouverte (celle de la ligne survolée
  d'abord), comme pour Bedetheque. Les colonnes donnent le nom, l'année de début, l'éditeur et le nombre de numéros.
  « Annuler » ignore le livre.

### Corrections
- **Bedetheque Scraper 2 : rang devant le nom de la série, quand la série vient du nom du fichier.** La 1.0.25 retirait le rang
  seulement si la série était écrite dans la fiche. Avec un fichier nommé « 088 - Silver Surfer (1987) #44.cbz » et une fiche
  sans série, la recherche portait encore sur « 088 ». Le rang est maintenant retiré dans les deux cas.

### Recette
[recette/tauri-v1.0.26.md](recette/tauri-v1.0.26.md)

## [tauri-v1.0.25] — 2026-12-21

### Corrections
- **Comic Vine : série, numéro et volume sont maintenant récupérés.** Le script ne les écrivait jamais (il remplissait
  seulement titre, résumé, crédits, date, éditeur et nombre de numéros). Il écrit la série, le numéro et le volume (année
  de début de la série). Les champs déjà remplis sont gardés, sauf avec l'option « Remplacer » ; sans série ni numéro dans
  la fiche, ils sont déduits du nom du fichier.
- **Bedetheque Scraper 2 : séries dont le nom commence par un rang** (par exemple « 088 - Silver Surfer »). Le script coupait
  le nom au premier tiret et cherchait « 088 », sans résultat (message « la page semble avoir changé de structure »). Le rang
  est maintenant retiré avant la recherche.
- **Bedetheque Scraper 2 – tester le site** vérifie aussi la recherche de la série par son nom (page de la lettre et
  recherche du site), qui n'était pas couverte.

### Recette
[recette/tauri-v1.0.25.md](recette/tauri-v1.0.25.md)

## [tauri-v1.0.24] — 2026-12-21

### Nouveautés
- **Traduction automatique : nouveau choix « Google Traduction (gratuit, sans clé) »** (Réglages, bloc « Traduction automatique »).
  Il utilise le service web de translate.google.com : aucune clé d'API à saisir, même qualité que le site.
  - **Service non officiel** : les conditions d'utilisation de Google n'autorisent pas l'accès automatisé hors de leur API
    payante, et le service peut être modifié ou bloquer l'adresse IP sans préavis (erreur 429). Un avertissement est affiché
    dans les Réglages.
  - **Débit volontairement limité** : une phrase par requête, au moins 0,6 seconde entre deux requêtes, 30 000 caractères
    au plus par exécution d'un script. Pour une grosse bibliothèque, DeepL ou Google avec clé restent préférables.
  - Comme pour les autres services : le texte d'origine est gardé si la traduction échoue, et le texte envoyé ne passe jamais
    dans une adresse.

### Limites connues
- Seule la traduction vers le français est gérée.
- La signature cryptographique des mises à jour reste en attente (choix de gestion de clé).

### Recette
[recette/tauri-v1.0.24.md](recette/tauri-v1.0.24.md)

## [tauri-v1.0.23] — 2026-12-21

### Nouveautés
- **Traduction automatique en français des informations écrites par les scripts** (par exemple le plugin Comic Vine).
  Quand un script remplit le **Résumé**, les **Notes**, la **Critique** ou les **Informations de numérisation** avec un
  texte dans une autre langue, ComicRust le traduit en français et **remplace le texte d'origine**.
  - **Désactivée par défaut.** À activer dans Réglages, bloc « Traduction automatique » : choisir **DeepL** ou **Google**,
    saisir votre clé d'API (chiffrée, jamais réaffichée), puis « Tester la connexion ».
  - La traduction se fait avant l'aperçu : vous voyez déjà le texte français dans la fenêtre de validation et vous pouvez
    décocher une ligne. `ComicInfo.xml` reçoit aussi la version française.
  - Les textes déjà en français ne sont pas envoyés, les lignes techniques (adresses, signatures de scraper) restent telles
    quelles, et en cas d'échec le texte d'origine est gardé avec un avertissement dans le journal du script.
  - Les textes sont envoyés au service choisi : tenez compte de ses quotas et de ses tarifs.

### Limites connues
- Les noms de champs et l'interface restent en français ; seule la langue de destination française est gérée.
- La clé d'API n'est conservée que sous Windows et sur le compte qui l'a saisie (comme le mot de passe MySQL).
- La signature cryptographique des mises à jour reste en attente (choix de gestion de clé).

### Recette
[recette/tauri-v1.0.23.md](recette/tauri-v1.0.23.md)

## [tauri-v1.0.22] — 2026-12-21

### Nouveautés
- **Extraire des pages vers un dossier** : les pages d'un livre peuvent être copiées dans un dossier de votre choix.
  - Dans le **lecteur** : bouton « dossier » de la barre d'outils ou touche `E`. On choisit la ou les pages affichées,
    toutes les pages, ou une plage (par exemple `3-7, 10`). Les numéros sont ceux affichés par le lecteur.
  - Dans les **infos du livre, onglet Pages** : sélectionner des pages, puis « Extraire vers un dossier… » (clic droit)
    ou le bouton « Extraire… » du bas de l'onglet.
  - Les images sont copiées telles qu'elles sont dans le livre (sans rotation ni réencodage) ; les PDF et DjVu sont
    enregistrés en PNG. Les fichiers sont numérotés dans l'ordre du livre (`012_page-12.jpg`).
  - **Aucun fichier existant n'est remplacé** : si un nom est déjà pris, un suffixe `(2)`, `(3)`… est ajouté. Le livre
    n'est jamais modifié.

### Limites connues
- La signature cryptographique des mises à jour reste en attente (choix de gestion de clé).

### Recette
[recette/tauri-v1.0.22.md](recette/tauri-v1.0.22.md)

## [tauri-v1.0.21] — 2026-12-21

### Mises à jour des dépendances
- **Base SQLite** : `rusqlite` 0.40 vers 0.43 (SQLite embarqué `libsqlite3-sys` 0.40).
- **Archives 7z (CB7)** : `sevenz-rust2` 0.24 vers 0.27.
- **Images HEIF et AVIF** : `oxideav-avif` 0.0.16 vers 0.0.18.
- **Expressions régulières** : `fancy-regex` 0.14 vers 0.20 (lecteur WebComic, noms de fichiers) ; le code s'adapte au nouveau
  type de capture.
- **Autres bibliothèques** : `serde`, `tar`, `pdfium-render`, `ureq`, `chrono`, `tauri-plugin-dialog`, `tauri-build`, et leurs
  dépendances indirectes (mises à jour mineures et correctifs).
- **PDF** : `pdfium-render` 0.9.8 attend par défaut une version de PDFium plus récente que celle livrée dans le zip
  (chromium/8111) ; l'ensemble de fonctions est donc fixé sur celle livrée, pour que les PDF restent lisibles.
- **Intégration continue** : `actions/setup-node` passe de la version 6 à la version 7.
- Aucune fonction ne change : cette version ne contient que des mises à jour. La recette vérifie surtout la base, les
  archives 7z, les images HEIF/AVIF, les expressions régulières et les PDF.

### Limites connues
- La signature cryptographique des mises à jour reste en attente (choix de gestion de clé).

### Recette
[recette/tauri-v1.0.21.md](recette/tauri-v1.0.21.md)

## [tauri-v1.0.20] — 2026-12-21

### Sécurité
- **Permissions par commande** : l'interface ne peut plus appeler que les commandes que l'application déclare
  (140 commandes listées dans `crates/comicrust-tauri/commandes.txt`, une permission par commande dans
  `capabilities/default.json`). Un contenu injecté dans la page ne peut plus invoquer une commande non prévue. Des tests
  vérifient que la liste, les commandes enregistrées, les permissions et les appels de l'interface restent d'accord
  (`docs/tauri/permissions.md` explique comment ajouter une commande).
- **Serveur MCP** : 8 connexions simultanées au plus ; la neuvième reçoit une réponse « 503, trop de connexions » puis est
  fermée, et le compteur se libère même si une connexion tombe en erreur. Le délai de lecture d'une connexion inactive passe
  de 120 s à 30 s.

### Corrections
- **Scripts Python** : si ComicRust se fermait juste au démarrage d'un script, l'interruption pouvait être ignorée et le
  script tournait encore jusqu'à 5 secondes. L'annulation est revérifiée après le démarrage. De plus, si ComicRust
  était lancé avec le signal d'interruption ignoré (tâche de fond, planificateur), l'arrêt d'un script n'avait aucun effet
  avant l'arrêt forcé : le gestionnaire est maintenant installé explicitement.
- **Tests** : le test de l'écriture différée de l'avancement n'attend plus une durée fixe (instable sur la CI Windows).

### Intégration continue
- `actions/upload-artifact` passe de la version 4 à la version 7 (Node 24), ce qui supprime l'avertissement de GitHub sur
  Node.js 20.

### Limites connues
- La signature cryptographique des mises à jour est mise en attente (choix de gestion de clé à faire par Yoyo).
- Le refus d'une commande par Tauri à l'exécution n'est vérifié que dans l'application Windows (recette PC-01 à PC-03).

### Recette
[recette/tauri-v1.0.20.md](recette/tauri-v1.0.20.md)

## [tauri-v1.0.19] — 2026-12-20

### Corrections
- **Base SQLite fermée** : à la fermeture de ComicRust, la connexion du surveillant de la base est fermée ; il ne reste plus
  `comicrust.db-wal` ni `comicrust.db-shm` à côté de `comicrust.db` (anomalie PE-01 de la tauri-v1.0.18).
- **Fiabilité des fichiers de données** : le cache d'index, l'avancement et la troncature du journal de plantage sont écrits
  de façon atomique (fichier temporaire puis renommage). Une coupure ou un plantage en cours d'écriture ne laisse plus de
  fichier tronqué ; un cache d'index illisible est ignoré et reconstruit.
- **Cache d'index** : il est reconstruit à chaque scan, les entrées des fichiers supprimés ou déplacés n'y restent plus.
- **Valeurs proposées par le nom de fichier** : après un déplacement ou une relocalisation d'un livre, elles suivent le
  nouveau nom (elles gardaient celles de l'ancien chemin).
- **Vérification des mises à jour** : une erreur interne pendant la vérification n'immobilise plus l'interface sur
  « vérification en cours » ; un message d'erreur s'affiche.

### Sécurité
- **Paquets de mise à jour** : l'extraction refuse les chemins dangereux (absolus, `..`, lettres de lecteur, flux
  alternatifs, liens symboliques) et les archives démesurées (nombre d'entrées, taille, taux de compression). Le paquet est
  alors refusé en entier, sans rien modifier, avec un message en français. Avant, une entrée dangereuse était ignorée
  sans bruit.
- **Politique de sécurité du contenu** : `base-uri`, `form-action`, `object-src` et `frame-src` sont interdits.
- **Serveur MCP** : comparaison du jeton sans sortie anticipée ; la passerelle `--mcp-stdio` transmet le jeton par variable
  d'environnement et non plus en argument de ligne de commande ; corps de requête limités à 1 Mio, lignes à 8 Kio, 64
  en-têtes au plus ; coordonnées, index, textes et zones de capture bornés. Le comportement sans jeton est inchangé.

### Limites connues
- Pas de limite du nombre de connexions simultanées au serveur MCP.
- La signature cryptographique des mises à jour et les permissions par commande ne sont pas traitées dans cette version.

### Recette
[recette/tauri-v1.0.19.md](recette/tauri-v1.0.19.md)

## [tauri-v1.0.18] — 2026-12-20

### Nouveautés
- **Base SQLite plus rapide** : la base de ComicRust passe en mode WAL (journal séparé). Les écritures successives sont
  jusqu'à sept fois plus rapides sur les mesures de test. Base fermée, `data\comicrust.db` reste seul et complet ; base
  ouverte (ou après un plantage), une copie du dossier `data\` doit prendre aussi `comicrust.db-wal` et `comicrust.db-shm`.
  Sur un support en lecture seule ou un partage réseau qui ne gère pas le WAL, l'ancien mode est conservé sans erreur.
- **Ajout de nombreux livres en base MySQL** : la détection des nouveaux livres lit les chemins en une fois au lieu de
  les chercher par paquets (5,5 s contre 0,9 s pour 30 000 ajouts sur les mesures de test).
- **Vérification des fichiers** : les sondes « le fichier existe-t-il ? » réutilisent un petit groupe de fils au lieu d'en
  créer un par appel ; un volume réseau injoignable continue d'être signalé comme manquant sans bloquer les autres.
- **Changement de liste ou de filtre** : les quatre dernières vues sont gardées en mémoire, un retour à une vue déjà
  affichée est immédiat.
- **Marquer lu, éditer, scanner** : la copie de la base pour modification se fait hors du verrou quand l'affichage la
  partage, ce qui évite de bloquer l'interface.
- **Réglages** : le fichier de réglages n'est plus relu ni analysé tant qu'il n'a pas changé.
- **Chargement de la base ComicRack (MySQL)** : l'analyse des fiches se fait par lots en parallèle (résultat identique).
- **Listes intelligentes** : moins de copies de texte, tri par série deux fois plus rapide.

### Corrections
- Un fichier enregistré en base avec une normalisation Unicode mélangée (NFC et NFD) est maintenant reconnu lors de la
  détection des nouveaux livres en base MySQL de plus de 200 ajouts.

### Limites connues
- Le gain du chargement parallèle n'a pas pu être chiffré sur la machine de mesure (un seul cœur utile) ; à confirmer sur
  un poste multicœur.
- Le gain de la lecture des réglages n'est pas mesurable sur un petit fichier.

### Recette
[recette/tauri-v1.0.18.md](recette/tauri-v1.0.18.md)

## [tauri-v1.0.17] — 2026-12-20

### Corrections
- **Tableau, thèmes clair et classique** : le titre d'un livre manquant dans une ligne sélectionnée reprend la couleur de la
  sélection et redevient lisible (il restait grisé sur le fond de sélection).
- **Grille** : sous le titre, l'espace manquant avant le séparateur du critère de tri est rétabli (« n° 1 · 1 p. »).

### Recette
[recette/tauri-v1.0.17.md](recette/tauri-v1.0.17.md)

## [tauri-v1.0.16] — 2026-12-20

### Nouveautés
- **Barre d'outils allégée** : la rangée principale garde la recherche, le tri, le groupement, l'empilement, la taille des
  couvertures, la vue (grille ou tableau), « Détails » et « Scripts ». « Ouvrir un fichier… », « Récents », « Lancer le scan
  des dossiers » et « Relire » passent dans un menu « Plus ».
- **Filtres rapides** : des puces « Tous · Non lus · En cours · Lus · Manquants » sous la barre d'outils, qui se combinent
  avec la recherche, la liste, le tri et les piles.
- **États vides utiles** : une bibliothèque vide propose « Ajouter un dossier surveillé » et « Lancer le scan des
  dossiers » ; une recherche ou un filtre sans résultat propose « Effacer la recherche et le filtre ».
- **Notifications unifiées** : les erreurs restent affichées jusqu'à leur fermeture (✕), les confirmations disparaissent
  seules après quelques secondes.
- **Icônes dessinées** à la place des emojis : même rendu sur tous les postes, couleurs du thème respectées.
- **Raccourcis** : Échap vide la sélection, Maj+R marque lu, Maj+U marque non lu, Ctrl+molette règle la taille des couvertures.
- **Grille** : sous le titre, la valeur du critère de tri (parution, note, pages, date d'ajout, avancement, fichier).
- **Accessibilité** : en-têtes du tableau triables au clavier avec leur sens de tri annoncé, état « lu » et « fichier
  introuvable » annoncé pour chaque couverture, menu des colonnes utilisable au clavier, compteur de sélection sorti de la
  zone annoncée, texte coloré du thème clair assombri pour atteindre le contraste 4,5:1.
- Nouvelles variantes de boutons `primaire` et `danger` et variables d'espacement et de taille de texte (facultatives dans
  les thèmes).

### Corrections
- Le défilement de la grille et du tableau ne relance plus le chargement à chaque page reçue ou évincée, et les couvertures
  des lignes proches de l'écran ne sont plus retardées.
- Les poignées de redimensionnement (panneau de détails, colonne des listes) se rebornent quand la fenêtre est réduite.

### Limites connues
- Le filtre rapide n'est pas mémorisé : il revient à « Tous » quand on change de liste.

### Recette
[`recette/tauri-v1.0.16.md`](recette/tauri-v1.0.16.md).

## [tauri-v1.0.15] — 2026-12-19

### Nouveautés
- **Bedetheque Scraper 2** : la commande « Configurer BD2 » en double disparaît du sous-menu. « Réglages… »
  ouvre la même fenêtre de réglages (Préférences, Données, Logging, import de l'`App.Config` de ComicRack).

### Corrections
- Le lot de scripts passe à la version 2026.12.19.2 (application 1.0.14 minimum). Si tu avais désactivé l'ancienne
  commande « Configurer BD2 », son état n'a plus d'effet.

### Recette
[`recette/tauri-v1.0.15.md`](recette/tauri-v1.0.15.md).

## [tauri-v1.0.14] — 2026-12-19

### Nouveautés
- **Un script, une entrée de menu** : dans le menu « Scripts » de la barre d'outils et dans « Scripts ▸ » du clic droit,
  chaque script n'apparaît plus qu'une fois, avec un sous-menu de ses commandes et, à la fin, « Réglages… » quand il en
  a. Un script qui n'a qu'une commande et pas de réglages la lance directement. Les menus à plusieurs niveaux se
  parcourent aussi au clavier (flèches, Échap).
- **Library Organizer simplifié** : le sous-menu propose « Ranger la sélection… », « Ranger avec le dernier profil »,
  « Annuler le dernier rangement », « Supprimer les dossiers vides » et « Réglages… ». « Ranger avec le dernier
  profil » range la sélection, ou toute la bibliothèque quand rien n'est sélectionné (elle remplace les deux commandes
  « Quick »). « Configurer Library Organizer » disparaît : « Réglages… » ouvre la même fenêtre, avec l'aperçu des noms.
- **« Gérer les scripts »** : une ligne par script (nom, état, bouton « Réglages »), ses commandes repliées dessous.
  L'interrupteur active ou désactive toutes les commandes du script d'un coup.
- Nouveaux en-têtes de script facultatifs `#@Group` (titre du script) et `#@Menu` (libellé court de la commande).
  Une fonction peut déclarer `#@Hook Books, Library` : sélection → livres choisis, sans sélection → bibliothèque entière.

### Corrections
- Le lot de scripts passe à la version 2026.12.19.1 (application 1.0.14 minimum). Les clés des commandes conservées
  sont inchangées, donc l'état actif ou inactif choisi est gardé.
- Version erronée de `@types/estree` dans `package-lock.json` corrigée.

### Recette
[`recette/tauri-v1.0.14.md`](recette/tauri-v1.0.14.md).

## [tauri-v1.0.13] — 2026-12-15

### Nouveautés
- **Convertir en WebP** : quand des CBZ sélectionnés contiennent déjà des pages en WebP, la confirmation propose
  de les **conserver telles quelles** (choix par défaut, octets identiques) ou de les **recompresser**. Un CBZ dont
  toutes les pages sont déjà en WebP est ignoré et reste intact (« déjà en WebP » dans le résumé).
- **Library Organizer : profil chargé dès qu'on le choisit** : choisir un profil dans la liste affiche aussitôt ses
  valeurs, sans passer par « Afficher ce profil » ni « Aperçu ». Pour cela, les formulaires de script gagnent une
  option « liste qui renvoie le formulaire au script dès qu'on change de valeur ». Dans une application plus
  ancienne, le script garde son comportement précédent.
- **Library Organizer : dossiers laissés vides après « Déplacer »** : une fois les déplacements appliqués,
  ComicRust vérifie quels dossiers de départ sont réellement vides (aucun fichier : un dossier avec un `Thumbs.db`
  est conservé) et propose de les supprimer, avec **Supprimer** ou **Conserver**. Seuls des dossiers vides sont
  supprimés, jamais un fichier, jamais le dossier de base. En mode Simuler, rien n'est supprimé et la liste figure
  dans le rapport. Les suppressions sont écrites dans le journal `data\renommages\dossiers-vides.log`.
  La commande « Library Organizer – supprimer les dossiers vides » reste disponible.

### Corrections
- Le lot de scripts passe à la version 2026.12.15.2.

### Recette
[`recette/tauri-v1.0.13.md`](recette/tauri-v1.0.13.md).

## [tauri-v1.0.12] — 2026-12-14

### Corrections
- **Rechargement de la page pendant « Écrire les infos »** : l'application n'affiche plus l'écran d'erreur
  « opération d'édition en cours ». Rouvrir la bibliothèque déjà ouverte réussit sans rien interrompre (aussi
  pendant une analyse des dossiers), la pastille de progression réapparaît avec son bouton Annuler, et le bilan
  d'une écriture terminée pendant le rechargement s'affiche une seule fois. Changer de bibliothèque ou
  « ⟳ Relire » restent refusés tant que l'opération dure.
- **Library Organizer** : après l'import des réglages d'un `losettingsx.dat` (ou d'un `.lop`), choisir un profil
  dans la liste affiche maintenant ses paramètres (dossiers, fichiers, règles, options, jetons) quel que soit
  le bouton cliqué ensuite. Le profil quitté est conservé même s'il est incomplet (avec un avertissement),
  ce qui évite de rester bloqué sur un profil importé sans dossier de base. Le lot de scripts passe à la
  version 2026.12.14.1.

### Recette
[`recette/tauri-v1.0.12.md`](recette/tauri-v1.0.12.md).

## [tauri-v1.0.11] — 2026-12-13

### Nouveautés
- **Écrire les infos dans les fichiers en tâche de fond** : l'opération réécrit chaque archive, ce qui est long sur
  les gros fichiers. Elle ne bloque plus l'application : une pastille en bas à droite affiche la progression
  (« Écriture des infos : 3/12 ») avec un bouton Annuler, puis un message « Infos écrites » ou, en cas d'erreur,
  une pastille qui ouvre le bilan détaillé. La lecture, la navigation, la recherche et le lecteur restent
  utilisables. Une autre opération sur les fichiers (renommage, conversion, script qui écrit, analyse des
  dossiers) est refusée avec un message clair tant que l'écriture n'est pas finie. Ouvrir le livre dont le
  fichier est en cours d'écriture attend la fin de ce fichier. Fermer la fenêtre pendant l'écriture termine
  d'abord le fichier en cours, puis l'application se ferme.
- **Lancer le scan des dossiers** : nouveau bouton dans la barre d'outils de la bibliothèque (absent en mode lié
  à ComicRack). La progression s'affiche dans la barre d'état, sans ouvrir le dialogue des dossiers surveillés.
- **Script « Convertir en WebP »** : convertit les pages des CBZ sélectionnés en WebP (qualité réglable, mode sans
  perte, taille maximale, copie des originaux en option). Une page dont le WebP serait plus lourd garde son
  original. Nécessite Pillow dans `scripts\lib` (voir `docs/scripts.md`). Les CBR, CB7 et CBT doivent d'abord
  être convertis en CBZ. La fiche du livre se met à jour à la prochaine analyse des dossiers.
- **Library Organizer** : l'option « Seulement le dossier de la série » (activée par défaut) limite la
  commande « supprimer les dossiers vides » au dossier source de la série des livres déplacés, une fois le
  lot terminé. Un dossier parent, la racine ou un dossier qui contient encore un fichier (même `Thumbs.db`)
  ne sont jamais proposés. La suppression écrit maintenant un journal, comme les rangements.

### Corrections
- **Sécurité** : `serde_json` passe de 1.0.154 à 1.0.157 (avis RUSTSEC-2026-0649, -0650 et -0659).
- Les scripts savent si la bibliothèque est en lecture seule (`comicrust.read_only_reason()`) ; le lot de
  scripts passe à la version 2026.12.13.1 et exige ComicRust 1.0.11.

### Recette
[`recette/tauri-v1.0.11.md`](recette/tauri-v1.0.11.md).

## [tauri-v1.0.10] — 2026-11-29

### Corrections
- **Fiches sans fichier** : le message « Fiche sans fichier : rien à lire. » s'efface tout seul après quelques
  secondes, et dès qu'un autre livre s'ouvre ou que la vue change (recherche, liste, tri).
- **Menu contextuel** : « Ouvrir le dossier du fichier » est désactivé pour une fiche sans fichier.

### Recette
[`recette/tauri-v1.0.10.md`](recette/tauri-v1.0.10.md).

## [tauri-v1.0.9] — 2026-11-29

### Corrections
- **Piles** : une pile dont la couverture est une fiche sans fichier affiche « Fichier absent » (et non
  « Couverture indisponible »), comme les autres vues.
- **Rapport de plantage** : la pile d'appels de la bibliothèque standard n'est plus recopiée quand seules des
  trames du système sont nommées (version publiée sans symboles) ; la section des adresses `module+0x…` suffit.
- **Fiches sans fichier** : « Lire » est désactivé (panneau de détails, menu contextuel), l'ouverture par
  double-clic ou Entrée affiche « Fiche sans fichier : rien à lire. », et la lecture enchaînée (livre suivant)
  les saute.

### Recette
[`recette/tauri-v1.0.9.md`](recette/tauri-v1.0.9.md).

## [tauri-v1.0.8] — 2026-11-29

### Corrections
- **Lecteur** : le cache des pages est entièrement vidé à la fermeture d'un livre (une page terminée juste après
  la fermeture y restait).
- **Rapport de plantage** : chaque trame de la pile d'appels est notée `module+0x…` avec un identifiant de build,
  au lieu de `<unknown>` ; les symboles (`.pdb`) sont publiés à part dans chaque release
  (`…-symboles-pdb.zip`) pour retrouver les noms de fonctions. La mise à jour intégrée ne télécharge jamais ce
  fichier.
- **Livres sans fichier** (fiches ComicRack seules) : une couverture neutre « Fichier absent » remplace l'icône
  d'image cassée dans la grille, les piles, le tableau, le panneau de détails et la fenêtre Infos.
- **Clavier** : les gestionnaires de touches ne lèvent plus d'erreur sur un événement dont la cible n'est pas un
  élément.

### Maintenance
- `cargo deny` : exception justifiée pour RUSTSEC-2026-0620 (curve25519-dalek, moteur AVX-512 compilé seulement
  en Rust nightly ; ComicRust est compilé en stable).

### Recette
[`recette/tauri-v1.0.8.md`](recette/tauri-v1.0.8.md).

## [tauri-v1.0.7] — 2026-11-29

### Nouveautés
- **Rapport de plantage** : en cas de plantage, d'incident dans un fil de travail ou d'erreur de l'interface,
  un rapport est ajouté à `data\plantage.txt` (taille bornée, dossier personnel masqué, rien n'est envoyé).
  Au lancement suivant, une fenêtre propose d'ouvrir ou de copier le rapport et de signaler le problème sur
  GitHub.
- **Accessibilité** : animations coupées quand Windows le demande, prise en charge des thèmes de contraste
  élevé de Windows (sélection, focus, étoiles, jauges, boutons actifs), noms accessibles des boutons-icônes ;
  protocole de test avec le lecteur d'écran NVDA (`docs/tauri/accessibilite.md`).
- **Mesure de la mémoire** de l'application et de WebView2 (commande de diagnostic, utilisable par le pilotage
  MCP ; protocole dans `docs/tauri/memoire.md`).
- **README** : résumé en anglais.

### Corrections
- **Lecteur** : pendant une navigation rapide, la page atteinte s'affiche avant les pages préchargées et les
  pages déjà quittées ; la page suivante reste instantanée.
- **Mise à jour des scripts** : messages clairs (aucun lot publié, GitHub injoignable, code d'erreur, fichier
  différent du manifeste juste après une publication avec le conseil de réessayer dans quelques minutes) ;
  phrase « Les scripts d'exemple sont à jour » quand il n'y a rien à installer.
- **Bedetheque Scraper 2** : le journal affiche « État de la série : … » au lieu du libellé trompeur
  « Série en cours   non trouvé ».

### Recette
[`recette/tauri-v1.0.7.md`](recette/tauri-v1.0.7.md).

## [tauri-v1.0.6] — 2026-11-29

### Nouveautés
- **Mise à jour des scripts d'exemple depuis GitHub** : « Gérer les scripts… » ▸ onglet **Mises à jour**.
  Les scripts livrés non modifiés sont mis à jour, les nouveaux sont proposés ; un script que tu as modifié
  n'est remplacé que si tu le coches, et ta version est d'abord sauvegardée dans
  `data\sauvegardes\scripts\`. Un script retiré du lot est seulement signalé, jamais supprimé. Mêmes
  garde-fous que la mise à jour de l'application (HTTPS, empreintes SHA-256, remplacement « tout ou
  rien ») ; seuls les scripts validés en recette (branche `main`) sont proposés. Avec « Vérifier les mises
  à jour au démarrage », un bandeau signale les scripts à mettre à jour.

### Corrections
- **Lecteur** : les miniatures du bas ne restent plus vides. La page affichée passe avant les miniatures,
  qui sont produites de gauche à droite (celle de la page courante d'abord) et redemandées en cas d'échec.
- **Scripts d'exemple** : l'album de référence de « Bedetheque Scraper 2 – tester le site » (Blacksad) et les
  exemples des scripts de nettoyage et de rangement retrouvent leurs vrais titres.
- **Échantillons de recette** : couverture redessinée avec un titre neutre.

### Recette
[`recette/tauri-v1.0.6.md`](recette/tauri-v1.0.6.md).

## [tauri-v1.0.5] — 2026-11-28

Version de fiabilité et de maintenance, sans nouvelle fonction.

### Corrections
- **Mise à jour** : une recherche manuelle lancée pendant la vérification automatique du démarrage ne peut
  plus laisser l'interface sur « Recherche… » (l'annonce de la recherche partait parfois après son résultat).

### Maintenance
- **Dépendances à jour** (Tauri 2.12.7, Svelte 5.59, Vite 8.4, bibliothèques d'archives et réseau…), en
  restant sur des versions compatibles.
- **Contrôle de sécurité** des dépendances à chaque poussée (`cargo deny` : vulnérabilités connues,
  licences compatibles avec la GPL, provenance).
- **Intégration continue unique** sous Windows et Linux, avec un vrai serveur MySQL pour les tests de la
  base : les tests MySQL tournent désormais sur la branche de développement, plus seulement sur `main`.
- **Ancienne interface egui** retirée de l'arbre du dépôt (elle reste dans la branche `egui-archive`) ;
  dépendance inutilisée retirée du cœur.

### Recette
[`recette/tauri-v1.0.5.md`](recette/tauri-v1.0.5.md).

## [tauri-v1.0.4] — 2026-11-28

### Corrections
- **Mise à jour** : « Rechercher une mise à jour » (Réglages) ne tourne plus sans fin. La vérification
  automatique du démarrage signale toujours sa fin à l'interface, et la recherche manuelle est relancée même
  si l'interface croyait une vérification en cours (sauf pendant une installation).

### Recette
[`recette/tauri-v1.0.4.md`](recette/tauri-v1.0.4.md).

## [tauri-v1.0.3] — 2026-11-28

Petits correctifs relevés à la recette de la tauri-v1.0.2 (GO du 28/11/2026).

### Corrections
- **Onglet Pages** : une page de type « Advertisment » (orthographe de ComicRack) s'affiche « Publicité » et
  ne bloque plus les opérations sur les pages ; la fiche n'est pas réécrite tant que rien n'est modifié.
- **Lecture seule ComicRack** : la raison affichée sur « Écrire les infos », « Convertir » et « Renommer / déplacer »
  parle désormais des fichiers des livres.
- **Tri « Avancement »** : les livres jamais ouverts comptent pour 0 % (comme ComicRack) : en tête en croissant.
- **Série déduite du nom de fichier** : un nombre collé au milieu d'un mot n'est plus pris pour un numéro
  (« Recette102 - Ordre des pages » donnait la série « Re - Ordre des pages » n° 102). Écart volontaire avec
  ComicRack, qui tronque ce cas.
- **Piles et livres d'une liste de lecture** : déposer dans l'espace vide après le dernier élément les place en fin de liste.
- **Documentation** : README du paquet complété (nouveautés des 1.0.1 et 1.0.2) ; taille des exécutables de la
  1.0.2 corrigée dans ce journal.

### Recette
[`recette/tauri-v1.0.3.md`](recette/tauri-v1.0.3.md).

## [tauri-v1.0.2] — 2026-11-28

Version **corrective** issue de la relecture complète du code (six relectures indépendantes, 24/11/2026)
et des décisions de Yoyo du 25/11/2026.

### Corrections
- **Archives piégées ou corrompues** : lectures en mémoire bornées (ZIP, 7z, RAR, TAR, ComicInfo) ; un CBZ
  qui annonce une taille énorme ou une « bombe » ZIP donne une erreur au lieu de fermer l'application ;
  WebComic (`.cbw`) sans plantage sur un chemin accentué, tailles bornées ; JPEG XL démesuré refusé.
- **Écritures plus sûres** : CBZ réécrit puis synchronisé sur le disque avant remplacement, jamais d'écrasement
  d'un CBZ apparu entre-temps, original recontrôlé ; ComicInfo en UTF-16 conservé ; types de page écrits par
  ComicRack (« Advertisment », types combinés) acceptés (écriture des infos, conversion et analyse).
- **Lecture seule ComicRack** : en mode lié sans « Lecture et écriture », **aucune écriture dans les fichiers
  des livres** non plus (infos dans les fichiers, conversion, renommage, scripts) ; entrées grisées avec la raison.
- **Sauvegardes de ComicDb.xml** dans `data\sauvegardes\comicdb\` (plus de `.bak` chez ComicRack).
- **Mot de passe MySQL** : le mot de passe chiffré n'est plus effacé quand la version portable démarre sur un
  autre poste ; un ancien mot de passe en clair est rechiffré ; réutilisé seulement pour le même serveur.
- **Mise à jour intégrée** « tout ou rien » (retour arrière complet en cas d'erreur), fermeture bloquée pendant
  l'installation, redirections HTTPS uniquement (effectif à partir de la mise à jour suivante).
- **Instance unique** par dossier : ouvrir un livre alors que ComicRust tourne l'ouvre dans la fenêtre existante ;
  fermer la fenêtre pendant une installation de mise à jour reporte la fermeture à la fin de l'installation.
- **Sélection** suivie par livre (et non par rang) quand la vue est relue : plus d'action sur un autre livre
  après « Marquer comme lu », une analyse ou la fermeture du lecteur.
- **Lecteur** : le clavier ne peut plus atteindre les boutons cachés de la bibliothèque.
- **Serveur MCP** : requêtes venant d'une page web refusées (origine `null`, type et hôte contrôlés).
- **Parité ComicRack** : expression régulière des listes intelligentes sans casse ; pages triées par valeur
  numérique (2, 9, 010, 011) ; livre d'une seule page « lu » (et « Marquer comme lu » accepté) ; un livre est
  « lu » dès **95 %** (règle `HasBeenRead` de ComicRack) pour la pastille, les jauges et les regroupements.
- **Bedetheque Scraper 2** : séries avec « & » ou « # » trouvées ; une erreur sur un livre n'arrête plus le lot ;
  une seule fenêtre d'erreur réseau par exécution.
- Divers : fiches en double et corbeilles du NAS à l'analyse et dans la recherche des manquants, couverture
  mise à jour après analyse, `avancement.json` protégé, réglages écrits de façon sûre avec copie de secours,
  caches cohérents, scripts (caractères invalides, clés `#@Key` en double, fin de script), affichage (compteur,
  mois de parution, accessibilité).

### Optimisations
- Profil de compilation optimisé : exécutables plus petits (environ −7 % sous Windows : 33,4 Mo au lieu de 36,2 Mo ; −29 % pour l'outil en ligne de commande sous Linux).
- Tri par série environ 4 fois plus rapide ; « Sélectionner tout le groupe » quasi instantané.
- Moins de requêtes pour Bedetheque (pages gardées en mémoire pendant l'exécution).
- Analyse plus légère (CBT lus sans parcours complet, moins d'accès disque sur le NAS), couverture des RAR
  solides et 7z sans tout décompresser, couvertures lues hors du fil de l'interface, `avancement.json` écrit en différé.

### Recette
[`recette/tauri-v1.0.2.md`](recette/tauri-v1.0.2.md) : les correctifs et la non-régression complète.

## [tauri-v1.0.1] — 2026-11-22

Version d'améliorations suite à la recette tauri-v1.0.0 (GO du 22/11/2026, 44/44 OK).

### Nouveautés
- **Jauges des listes** (comme ComicRack) : trois compteurs à droite de chaque liste et de la Bibliothèque,
  rouge = nouveaux livres, jaune = livres non lus, vert = total. Se mettent à jour après lecture, marquage lu /
  non lu, analyse, import. Réglage « Afficher les jauges des listes » ; couleurs via les thèmes
  (variables facultatives `--cr-jauge-*`, les trois thèmes livrés sont mis à jour).
- **Scripts en sous-menu latéral** dans le clic droit des livres et des piles (survol, clic ou Flèche droite) ;
  sous-menu générique, défilant, accessible au clavier.
- **Monter / Descendre la pile** grisés sur la première / dernière pile (avec la raison) ; Monter / Descendre
  déplacent aussi un bloc de plusieurs piles.
- **Bedetheque Scraper 2** : si l'album n'a pas de résumé, le résumé de la **série** est repris (option
  « Utiliser le résumé de la série si l'album n'en a pas », activée par défaut).
- **Version dans le titre** de la fenêtre (« ComicRust 1.0.1 »).
- **Réouverture sur la dernière liste** à chaque démarrage (réglage « Rouvrir la dernière liste au
  démarrage », activé par défaut).

### Recette
[`recette/tauri-v1.0.1.md`](recette/tauri-v1.0.1.md) : les nouveautés et la non-régression complète.

## [tauri-v1.0.0] — 2026-11-22

Étape 11 de la feuille de route : **première release** de la version Tauri. Les fonctions sont gelées :
la parité avec la version egui (v0.10.9) est atteinte (audit de la tauri-v0.11.0, GO du 22/11/2026). Après
la validation de cette version, la version egui est archivée et la version Tauri devient la seule maintenue.

### Nouveautés
- **Menu du livre (clic droit)** : la liste des **scripts** s'affiche directement dans le menu (plus de
  sous-menu à ouvrir), avec repli propre (scripts indisponibles, aucun script, liste longue).
- **Marquer comme lu / non lu** : sur un ou plusieurs livres ou piles. Écrit dans la base ComicRust ; avec
  ComicRack, seulement en mode « Lecture et écriture » (refusé en lecture seule, avec la raison affichée). Les livres ouverts dans le lecteur ou d'une seule page sont ignorés avec leur raison.
- **Documentation** finalisée : README du paquet, aide (F1), docs du dépôt.

### Recette
[`recette/tauri-v1.0.0.md`](recette/tauri-v1.0.0.md) : les nouveautés et **toute** la non-régression de
la tauri-v0.11.0.

## [tauri-v0.11.0] — 2026-11-22

Étape 10 de la feuille de route : **audit de parité** avec la version egui (v0.10.9). Tous les écarts
bloquants et majeurs de [`docs/tauri/audit-parite.md`](docs/tauri/audit-parite.md) sont traités. Reprend
la demande de la recette tauri-v0.10.0 (réordonner les séries d'une liste de lecture).

### Nouveautés
- **Piles réordonnables** : dans une liste de lecture triée « Ordre de la liste » avec « Empiler par série »,
  glisser une ou plusieurs piles entre deux autres (trait d'insertion), ou « Monter / Descendre la pile »
  (Alt+↑/↓) ; une série dispersée est regroupée au dépôt.
- **Livres manquants** : marquage après analyse, dialogue « Livres manquants » (recherche des fichiers déplacés,
  relocalisation, retrait de la bibliothèque).
- **Analyse** au démarrage, bouton **Arrêter**, **bilan** de fin.
- **Fenêtre** : taille et position mémorisées, titre dynamique, F11 en bibliothèque, fichier passé en
  argument ou déposé sur la fenêtre (`.cbl` importé, dossier : lire ou ajouter), Ctrl+O avec le **dialogue
  natif** Windows, fichiers récents, rapport de plantage `data\plantage.txt`.
- **Lecteur** : livre suivant en fin de livre, infos du livre (`I`).
- **Réglages et aide** : fenêtre **À propos / Aide** (F1, diagnostic sans secret, raccourcis), **assistant de
  configuration rejouable**, thème « Comme Windows », panneau Listes masquable (Ctrl+Maj+L).
- **Bibliothèque** : 9 regroupements comme en egui, tableau à 11 colonnes redimensionnables, « Copier les
  livres », « Relire ».
- **Paquet** : `comicrust-cli.exe` et un `README.md` propre à la version Tauri dans le zip.

### Corrections
- Relectures indépendantes : marques « manquant » pendant l'analyse, faux rapports de plantage d'un fil
  secondaire, deux livres relocalisés sur un même fichier, F1 doublé dans le lecteur, Ctrl+O sur `.cbl`,
  raccourcis actifs sous les fenêtres modales.

### Recette
[`recette/tauri-v0.11.0.md`](recette/tauri-v0.11.0.md).

## [tauri-v0.10.0] — 2026-11-14

Étape 8 de la feuille de route : **thèmes**. Reprend aussi la remarque de la recette tauri-v0.9.1
(sélection par rectangle avec « Empiler par série »).

### Nouveautés
- **Thèmes** : contrat de variables `--cr-*` documenté ([`docs/tauri/themes.md`](docs/tauri/themes.md)),
  appliqué à **toutes** les vues ; trois thèmes livrés complets (Moderne clair, Moderne sombre, Classique,
  contrastes vérifiés) ; un thème perso est un simple fichier `.css` dans `data\themes`, sans recompiler.
- **Réglages ▸ Thème** : liste avec pastilles de couleurs, **aperçu en direct** (OK enregistre, Annuler
  restaure), « Recharger » (aussi au retour sur la fenêtre), **Importer un thème…**, **Copier le CSS**,
  « Ouvrir le dossier des thèmes », Supprimer (thèmes perso), « Réinitialiser les thèmes livrés »
  (l'ancien fichier est gardé en `.css.avant`), « Thème par défaut ».
- **Sécurité des thèmes** : le CSS est assaini avant application (`@import`, `@font-face`, `url()`
  externes… retirés et signalés ; fichier suspect refusé) ; un thème invalide ne casse jamais l'application.
- **Sélection par rectangle avec « Empiler par série »** : le rectangle sélectionne plusieurs piles ;
  Maj/Ctrl + clic, Ctrl+A ; le menu clic droit, Ctrl+I, Suppr et le glisser vers une liste portent sur tous
  les livres des piles sélectionnées ; le Détail montre une carte de série.

### Changements visibles
- Bordures des thèmes Moderne légèrement plus marquées (contraste) ; Classique suit les gris de la version egui.

### Recette
[`recette/tauri-v0.10.0.md`](recette/tauri-v0.10.0.md).

## [tauri-v0.9.1] — 2026-11-14

Version corrective suite à la recette tauri-v0.9.0 (GO du 14/11/2026) : remarques de Yoyo.

### Nouveautés
- **Sélection par rectangle** : cliquer dans le vide de la grille (ou d'une pile ouverte, ou sous les
  lignes du tableau) puis glisser entoure plusieurs livres ; Maj ajoute, Ctrl bascule, Échap annule ;
  défilement automatique près des bords. Un simple clic dans le vide vide la sélection.

### Corrections
- **Formulaires des scripts** : la liste des champs de l'onglet « Données » de « Configurer BD2 »
  était écrasée (libellés trop larges dans les colonnes). Les listes à cocher, listes, tableaux et textes
  multilignes prennent toute la largeur, avec « Tout cocher / Tout décocher ».
- **« Ranger les fichiers »** : les réglages expliquent les champs utilisables (`{series}`, `{volume}`,
  `{number:000}`, `[ v{volume}]`…) et montrent le nom obtenu sur un livre.
- Copie autonome dont la base `comicrust.db` a disparu : l'écran propose « Créer une nouvelle base » (ou
  « Réessayer » / « Choisir une autre bibliothèque… ») au lieu d'un message sans issue.

### Recette
[`recette/tauri-v0.9.1.md`](recette/tauri-v0.9.1.md).

## [tauri-v0.9.0] — 2026-11-13

Étape « scripts Python » de la version Tauri (même moteur et mêmes scripts que la version egui).

### Nouveautés
- **Scripts Python** : Python embarqué et scripts d'exemple livrés dans le paquet (`python\`, `scripts\`,
  `scripts.md`) ; menu **📜 Scripts** et sous-menu du clic droit (livres ou pile), « Gérer les
  scripts… » (scripts actifs, Python trouvé, réglages, journal des automatismes).
- Fenêtre d'exécution : progression, journal, Arrêter ; questions (oui/non, texte, choix),
  **formulaires** et **choix à vignettes** générés par les scripts ; **aperçu** des modifications
  (livre / champ / avant → après, cases à cocher, conflits signalés) puis Appliquer ; en lecture seule
  (ComicRack sans écriture, ComicDb.xml, hors ligne) l'aperçu reste visible mais n'est pas appliqué.
- Scripts d'exemple : nettoyage des fiches, rangement des fichiers, Comic Vine, nouveaux livres,
  **Bedetheque Scraper 2** (avec QuickScrape et « tester le site ») et **Library Organizer**.
- Bouton **Scripts** dans la fenêtre Infos (les champs se remplissent, rien n'est enregistré avant OK).
- **Automatismes** (désactivés par défaut) : démarrage, ouverture et fermeture d'un livre, nouveaux livres.
- Réglages des scripts gardés dans `data\comicrust-tauri.json`, **clés et mots de passe chiffrés**.
- **Mise à jour intégrée** : un script que tu as modifié n'est jamais écrasé (la nouvelle version est
  posée à côté en `.nouveau`) ; un script livré que tu as supprimé n'est pas réinstallé.

### Recette
[`recette/tauri-v0.9.0.md`](recette/tauri-v0.9.0.md).

## [tauri-v0.8.1] — 2026-11-12

Version corrective ; c'est aussi la **première vraie mise à jour** proposée par la mise à jour
intégrée de la tauri-v0.8.0.

### Corrections
- **C-05** : un livre déjà lu, rouvert à sa dernière page, était aussitôt compté « terminé » (même sans
  rien lire) : la relecture n'était jamais notée et le Détail restait sur « Lu ». La reprise d'un livre
  n'est plus comptée comme une lecture tant qu'on n'a pas quitté la page de reprise.

### Recette
[`recette/tauri-v0.8.1.md`](recette/tauri-v0.8.1.md).

## [tauri-v0.8.0] — 2026-11-12

Étape « mises à jour » de la version Tauri, avancée par Yoyo avant les scripts Python et les thèmes.

### Nouveautés
- **Mise à jour automatique** depuis les releases `tauri-v*` de GitHub (les releases egui `v*` sont
  ignorées) : vérification au démarrage (désactivable) et à la demande (Réglages ▸ « Rechercher une
  mise à jour… »), bandeau « tauri-vX.Y.Z est disponible » (Installer / Nouveautés… / Plus tard /
  Ignorer cette version), fenêtre avec les notes de version et la progression.
- Installation sûre : **empreinte SHA-256 vérifiée avant toute modification**, programmes remplacés
  par renommage en `.old` (supprimés au lancement suivant), **`data\` jamais touché** (réglages,
  profil WebView2, thèmes), redémarrage avec les mêmes options (`--mcp=PORT` compris).

### Corrections
- C-05 : ouvrir un autre livre à la place du premier enregistre d'abord la page lue du premier.

### Recette
[`recette/tauri-v0.8.0.md`](recette/tauri-v0.8.0.md).

## [tauri-v0.7.3] — 2026-11-12

Version corrective suite à la recette tauri-v0.7.2 (12 OK sur 13, C-06 en échec).

### Corrections
- **Panneau Détail après fermeture du lecteur par Échap** (C-06) : la dernière page tournée pouvait ne pas
  être encore enregistrée quand le Détail était relu. Les enregistrements d'avancement passent
  maintenant l'un après l'autre et toute fermeture (bouton, Échap, Ctrl+W, ouverture d'un autre livre)
  attend le dernier avant de rafraîchir le Détail.
- **Relecture d'un livre déjà lu** : le livre reste « Lu », et le Détail affiche aussi la relecture en
  cours (« Lu — relecture en cours : 12 % (page 7 / 59) »). Revoir la dernière page termine la
  relecture. Rien n'est écrit dans ComicRack.

### Recette
[`recette/tauri-v0.7.3.md`](recette/tauri-v0.7.3.md).

## [tauri-v0.7.2] — 2026-11-12

Version corrective suite à la recette tauri-v0.7.1 (24 OK sur 25, R-02 en échec) et aux constats de Yoyo.

### Corrections
- **Clic droit sur un livre ou une pile** : « Modifier les infos » et les autres entrées du menu ne
  faisaient plus rien depuis la tauri-v0.7.1 (le menu se refermait avant l'action) ; Ctrl+I marchait.
- **Lecteur** : bandeaux rétractés et miniatures affichées, passer à la page suivante décalait tout le
  lecteur vers le haut et coupait le haut de la page. Seul le bandeau des miniatures défile désormais.
- **Poignées des colonnes** (listes et Détail) : utilisables au clavier (flèches, Début, Fin) dès qu'on
  les a cliquées (R-02) ; la poignée du Détail gagne Début, Fin et le double-clic.
- **Panneau Détail** rafraîchi à la fermeture du lecteur : la progression apparaît sans resélectionner
  le livre (D-02).
- **Piles** : à l'ouverture, le premier livre est sélectionné et les flèches marchent tout de suite ;
  au retour, le focus revient sur la pile quittée.

### Recette
[`recette/tauri-v0.7.2.md`](recette/tauri-v0.7.2.md).

## [tauri-v0.7.1] — 2026-11-12

Version corrective de l'étape 6, suite à la recette tauri-v0.7.0 (GO du 12/11/2026) : remarques de
Yoyo et écart de parité avec la version egui.

### Nouveautés
- **Vue empilée par série** (« 📚 Empiler par série », grille de la Bibliothèque) : une pile de
  couvertures par série, nombre de livres et barre de lecture (infobulle « N livres, M lus »).
  Un clic sélectionne la pile, un double-clic ou Entrée l'ouvre, « ← Piles » ou Échap revient ;
  glisser une pile vers une liste y ajoute tous ses livres. Réglage mémorisé pour la Bibliothèque
  et pour chaque liste.
- **Panneau Détail** : progression de lecture (« Lu : x % (page n / total) », barre ; la lecture faite
  dans ComicRust prime si elle est plus avancée) et **note en étoiles** jaunes et grises.
- **Colonne des listes redimensionnable** (souris, clavier, double-clic pour la largeur par défaut),
  largeur mémorisée.

### Corrections
- Clic droit dans une sélection de plusieurs livres : le menu s'applique à toute la sélection
  (vérifié en simulation ; à confirmer dans la vraie fenêtre).

### Recette
[`recette/tauri-v0.7.1.md`](recette/tauri-v0.7.1.md).

## [tauri-v0.7.0] — 2026-11-12

Étape 6 de la version Tauri : **MySQL**, base de ComicRust, transfert depuis ComicRack, surveillance
de la base et comportement hors ligne ; plus les anomalies mineures de la recette tauri-v0.6.3.

### Nouveautés
- **Connexion MySQL** (serveur, port, utilisateur, mot de passe, base) avec bouton **Tester**, pour la
  base de ComicRust (SQLite par défaut, ou MySQL) et pour une base ComicRack saisie à la main (sans
  `ComicRack.ini`). Réglages dans `data\comicrust-tauri.json`, **mot de passe chiffré pour ton compte
  Windows** (jamais en clair, jamais renvoyé à l'interface).
- **Transfert de la bibliothèque ComicRack** (livres, lecture, listes, dossiers) vers la base de
  ComicRust : source MySQL ou `ComicDb.xml` en **lecture seule**, progression, annulation, résumé,
  sans doublon si on le relance.
- **Surveillance de la base** toutes les 5 s (changements faits par ComicRack appliqués, vue rafraîchie)
  et **mode hors ligne** : bandeau « Base injoignable, nouvel essai… », bouton Réessayer, écritures
  refusées proprement tant que la base ne répond pas, reprise automatique.

### Corrections
- Monter / Descendre grisés dans les listes en lecture seule ; message de lecture seule renvoyant vers
  Réglages ▸ Bibliothèque ComicRack.
- « # Ordre de la liste » n'est plus proposé pour une liste intelligente.
- Option sélectionnée de « Déplacer dans… » lisible en thème sombre.
- Supprimer une liste ou un dossier efface aussi les vues mémorisées des sous-listes.
- Glisser plusieurs séries sélectionnées au Ctrl+clic : la sélection n'est plus écrasée au début du
  glisser (L-08).
- Pont MCP : la valeur d'un champ mot de passe n'est jamais renvoyée au client MCP ; « Lecture et écriture »
  est retirée quand on change de base ComicRack.
- Pont MCP : un port déjà pris est signalé (stderr du pont, erreur et titre de fenêtre) au lieu d'échouer
  en silence ; relance de l'application plus robuste.

### Recette
[`recette/tauri-v0.7.0.md`](recette/tauri-v0.7.0.md).

## [tauri-v0.6.3] — 2026-11-11

Même contenu que la tauri-v0.6.2, plus le **pilotage par une IA** intégré au paquet.

### Nouveautés
- **Pilotage par une IA pour les tests** : le zip contient désormais `ComicRust-Tauri-mcp.exe`
  (fonction Cargo `mcp`), construite à partir du même code que `ComicRust-Tauri.exe`. Lancée avec
  `--mcp` (port 47802, `127.0.0.1` seulement), elle embarque un serveur MCP : captures, éléments
  de la page, clics, clavier, console JavaScript et commandes du backend **en lecture seule**, par
  le protocole DevTools de WebView2. `ComicRust-Tauri.exe` ne contient pas le serveur. Voir
  [`docs/MCP-tauri.md`](docs/MCP-tauri.md).

### Recette
[`recette/tauri-v0.6.3.md`](recette/tauri-v0.6.3.md) : celle de la tauri-v0.6.2 (non encore passée),
plus la vérification de la variante MCP.

## [tauri-v0.6.2] — 2026-11-11

Version corrective de l'étape 5 (**listes ComicRack**), suite aux recettes tauri-v0.6.0 et
tauri-v0.6.1 du 11/11/2026 (la seconde passée avec l'ancien programme : ses tests sont repris).

### Nouveautés
- **Chaque liste garde son tri, son sens, son groupement et sa vue** (Grille / Tableau), comme dans
  ComicRack ; la Bibliothèque garde les siens. Mémorisé dans `data\comicrust-tauri.json`, jamais
  dans ComicRack. Une liste de lecture jamais réglée s'ouvre triée par « # Ordre de la liste ».

### Corrections
- **Éditeur de listes intelligentes** : un critère sans marqueur `genre` est désormais accepté par
  le backend (plus d'« Aperçu impossible : missing field `genre` »).
- **Focus clavier** rendu à la grille, au tableau ou à l'arbre après « Ouvrir un fichier… », les
  fenêtres (même fermées sans événement) et les menus contextuels.
- « Ajouter à une liste… » propose la **dernière liste utilisée** dans la session, y compris depuis
  la Bibliothèque et après un glisser-déposer sur l'arbre.
- Reprend les corrections de la tauri-v0.6.1 (série, numéro et volume déduits du nom de fichier ;
  focus ; listes déroulantes lisibles en thème sombre).

### Recette
[`recette/tauri-v0.6.2.md`](recette/tauri-v0.6.2.md) : installation vérifiée dans les deux copies,
vues par liste, tests repris des tauri-v0.6.0 et v0.6.1, écriture de `ComicDb.xml`.

## [tauri-v0.6.1] — 2026-11-10

Version corrective de l'étape 5 (**listes ComicRack**), issue d'essais pilotés par l'IA sur la
tauri-v0.6.0.

### Corrections
- **Éditeur de listes intelligentes** : changer le champ d'un critère ne provoque plus l'erreur
  « Aperçu impossible : missing field `genre` » (aperçu et enregistrement fonctionnent).
- **Série, numéro et volume déduits du nom de fichier** quand la fiche n'en a pas, comme ComicRack :
  affichage, tri et regroupement par série, rattachement des livres d'un `.cbl` (`Silver Sailor
  #3 ok.pdf`…) et export `.cbl`. La fiche reste prioritaire et rien de déduit n'est écrit dans les
  fichiers.
- **Focus clavier** : après un menu contextuel ou la fermeture d'une fenêtre (Échap), Suppr et F2
  répondent sans qu'il faille recliquer.
- « Ajouter à une liste… » propose la dernière liste utilisée ; la liste native de « Déplacer
  dans… » est lisible en thème sombre.

### Recette
[`recette/tauri-v0.6.1.md`](recette/tauri-v0.6.1.md) : correctifs, non-régression et tests de la
tauri-v0.6.0 à reprendre.

## [tauri-v0.6.0] — 2026-11-09

Étape 5 de la version **Tauri 2** (branche `tauri2-web`) : les **listes ComicRack**. Voir
[`docs/tauri/PLAN.md`](docs/tauri/PLAN.md) et le contrat
[`docs/tauri/ipc-listes.md`](docs/tauri/ipc-listes.md).

> ⚠ Avec « Lecture et écriture », cette version peut réécrire les listes de ComicRack
> (`ComicDb.xml`, ComicRack fermé) : sauvegarder `ComicDb.xml` et la base MySQL de ComicRack avant
> les essais.

### Nouveautés
- **Panneau des listes** sous la navigation : arbre **identique à ComicRack** (ordre, dossiers,
  types), nombre de livres calculé par ComicRust à côté de chaque liste, infobulle « ComicRust : n
  livres / ComicRack (dernier enregistrement) : m livres », « 📋 Copier le bilan des listes »
  (comparaison avec ComicRack, lignes différentes marquées « ≠ »). Clavier : ↑ ↓, Début / Fin,
  Pg préc. / suiv., → ← pour déplier / replier, Entrée, F2, Suppr, Maj+F10.
- **Vue d'une liste** : titre de la liste, tri « # Ordre de la liste » et colonne « # » pour une
  liste de lecture ; retour à « ▦ Bibliothèque » avec son propre tri.
- **Listes de lecture** : ajout de livres par **glisser-déposer** sur l'arbre ou par « ➕ Ajouter …
  à une liste… » (ou dans une nouvelle liste) ; retrait par **Suppr** (aucun fichier supprimé) ;
  « ⬆ Monter / ⬇ Descendre dans la liste » ; réordonnancement **au glisser** (couvertures et
  tableau) ; **séries entières** déplacées par leur en-tête (« ⬆ Monter / ⬇ Descendre la série »).
- **Gestion de l'arbre** : nouvelle liste de lecture, nouvelle liste intelligente, nouveau dossier,
  Renommer (F2), « ✏ Modifier… » (description, combinaison d'un dossier), « ⎘ Dupliquer »,
  « 🗑 Supprimer… » (sous-listes et listes intelligentes dépendantes signalées), « 📄 Convertir en
  liste de lecture… », « Déplacer dans… », glisser-déposer des listes, « ⬆ Monter / ⬇ Descendre ».
- **Éditeur de listes intelligentes** (comme ComicRack et la version egui) : critères et opérateurs
  du catalogue de ComicRack, groupes imbriqués, case **Non**, liste de départ (« pas dans cette
  liste »), limite (livres, Mo, Go ; au hasard, par position, par série), aperçu du nombre de livres,
  **OK / Appliquer** (Ctrl+Entrée) ; consultation seule en lecture seule.
- **Écriture de `ComicDb.xml`** avec « Lecture et écriture », **jamais ComicRack lancé** (vérifié
  avant l'opération et juste avant d'écrire) : seul `<ComicLists>` est remplacé, une liste non
  modifiée reste identique à l'octet ; sauvegardes `ComicDb.comicrust-origine-….xml.bak` (la
  première, gardée) et `ComicDb.comicrust-….xml.bak` (10 dernières) ; arbre relu tout seul quand
  ComicRack réécrit le fichier. En autonome, les listes sont dans la base de ComicRust.
- **Import / export `.cbl`** (nouveau par rapport à la version egui) : analyse avant import
  (trouvés par identifiant ou par série et numéro, numéros manquants, bilan copiable), création
  d'une liste de lecture dans l'ordre du fichier ; export au format ComicRack, possible en lecture
  seule.

### Corrections
- Recette tauri-v0.5.0 D-01 : Échap ne ferme plus « Renommer / déplacer » quand le modèle de nom ou
  le dossier cible a été modifié (Annuler pour fermer) ; même règle pour « Ouvrir un fichier… »,
  « Dossiers surveillés » et les fenêtres des listes.

### Recette
[recette/tauri-v0.6.0.md](recette/tauri-v0.6.0.md)

## [tauri-v0.5.0] — 2026-11-08

Étape 4 de la version **Tauri 2** (branche `tauri2-web`) : les **pages**. Voir
[`docs/tauri/PLAN.md`](docs/tauri/PLAN.md) et le contrat
[`docs/tauri/ipc-pages.md`](docs/tauri/ipc-pages.md).

> ⚠ Cette version réécrit l'ordre et le type des pages (base, et sur demande fichier CBZ et base
> de ComicRack) : faire une sauvegarde de la base ComicRack avant les essais en « Lecture et écriture ».

### Nouveautés
- Onglet **« Pages »** dans la fenêtre « Infos du livre » (un seul livre), repris de la version egui
  et de ComicRack : **vignettes** (trois tailles, Ctrl+molette) ou liste **détaillée** ; sélection
  multiple (clic, Ctrl, Maj, flèches, Ctrl+A) ; **glisser-déposer** avec trait d'insertion ;
  ◀ ▶ (Alt+← / Alt+→), **Au début / À la fin** (Ctrl+Alt+T / B).
- **Types de page** (liste, menu, Alt+Maj+A…K), **rotation** (Alt+Maj+6…9), **position en double
  page** (Proche / Éloignée), **Supprimer / Restaurer** (Suppr), **favori** (Ctrl+Maj+B / D),
  **aperçu agrandi** (Entrée, double-clic), **copie** de la page (Ctrl+C), **Réinitialiser ▾**
  (ordre d'origine, tri par nom, types, tout). Page double **⧉** affichée en lecture seule,
  calculée comme ComicRack.
- Les pages s'enregistrent **avec les champs** (OK / Appliquer, Précédent / Suivant) : base de
  ComicRust ; base MySQL de ComicRack en « Lecture et écriture » (sans écraser une modification
  faite dans ComicRack) ; élément `<Pages>` du `ComicInfo.xml` si « Écrire aussi les infos dans le
  fichier » est cochée (sinon : « infos pas encore écrites dans le fichier »). Le lecteur suit
  l'ordre, les suppressions et la rotation.
- Consultation seule de l'onglet en lecture seule (ComicRack sans écriture, `ComicDb.xml`).

### Corrections
- Recette tauri-v0.4.0 I-03 : Échap appuyé plusieurs fois ne ferme plus de force la fenêtre
  « Infos » (qui ne se rouvrait plus) ; même correctif pour Renommer, Convertir / Écrire les infos,
  Réglages, Dossiers surveillés et « Ouvrir un fichier ».
- Fichier **libéré avant toute écriture** (infos, pages, rangement de l'original, renommage) puis
  rechargé : lecteur, vignettes et couvertures ne gardent plus le fichier ouvert pendant son
  remplacement (« Accès refusé (os error 5) » sur le NAS, recette egui v0.10.6).

### Recette
[recette/tauri-v0.5.0.md](recette/tauri-v0.5.0.md)

## [tauri-v0.4.0] — 2026-11-07

Étape 3 de la version **Tauri 2** (branche `tauri2-web`) : **infos et édition**. Voir
[`docs/tauri/PLAN.md`](docs/tauri/PLAN.md) et le contrat
[`docs/tauri/ipc-edition.md`](docs/tauri/ipc-edition.md).

> ⚠ Première version Tauri qui modifie des fichiers BD et, sur demande, la base de ComicRack :
> faire une sauvegarde de la base ComicRack avant d'activer « Lecture et écriture ».

### Nouveautés
- **Sélection multiple** dans la grille et le tableau : Ctrl+clic, Maj+clic, Ctrl+Maj+clic,
  Maj+flèches, **Ctrl+A** ; nombre de livres sélectionnés dans la barre d'état et le panneau de détails.
- **Menu contextuel** (clic droit, touche Menu, Maj+F10) : Lire, Modifier les infos (Ctrl+I), Écrire
  les infos dans le fichier, Convertir en CBZ, Renommer / déplacer, **Ouvrir le dossier du fichier**
  (le fichier sélectionné dans l'Explorateur).
- Fenêtre **« Infos du livre »** (Ctrl+I, menu, bouton « ✏ Modifier » du panneau) reprise de la
  version egui : onglets Résumé, Détails, Intrigue et notes, Catalogue, Personnalisé ;
  **autocomplétion** avec les valeurs de la bibliothèque ; **validation** pendant la saisie ;
  ↺ pour revenir à la valeur enregistrée ; OK / Appliquer / Annuler ; **Précédent / Suivant**.
- **Plusieurs livres** à la fois : « (valeurs multiples) » quand les livres diffèrent, **seuls les
  champs touchés sont écrits**, ✖ pour vider un champ pour tous ; progression, Arrêter, bilan par
  livre et « Copier le rapport ».
- **Écriture du `ComicInfo.xml`** dans les CBZ (case « Écrire aussi les infos dans le fichier » ou
  menu « Écrire les infos dans le fichier ») : archive réécrite sans recompression puis remplacée
  d'un coup, nouvelles tentatives si le fichier est momentanément refusé (NAS, antivirus).
- **Conversion CBR / CB7 / CBT → CBZ**, original laissé en place ou rangé dans `_originaux`.
- **Renommer / déplacer** d'après un modèle de nom (modèles de ComicRack, sous-dossiers), avec
  **aperçu** ; collisions refusées, jamais d'écrasement ; la fiche suit le fichier.
- **Garde-fou** : au-delà de 100 livres, une opération demande confirmation.
- **Mode lié ComicRack** : **lecture seule par défaut** (rien n'est écrit dans ComicRack ; fichiers
  seulement) ; nouvelle option **« Lecture et écriture »** (⚙ Réglages, avec avertissement) : fiches,
  fichiers convertis ou renommés et **avancement de lecture** écrits dans la base MySQL de ComicRack,
  seuls les éléments touchés de la fiche, sans écraser une modification faite dans ComicRack.
  `ComicDb.xml` reste en lecture seule pour les fiches.

### Corrections
- Recette tauri-v0.3.0 E-03 : la miniature d'une page tournée reste dans son cadre dans le bandeau
  des miniatures.

### Recette
[recette/tauri-v0.4.0.md](recette/tauri-v0.4.0.md)

## [tauri-v0.3.0] — 2026-11-03

Étape 2 de la version **Tauri 2** (branche `tauri2-web`) : le **lecteur**. Voir
[`docs/tauri/PLAN.md`](docs/tauri/PLAN.md) et le contrat
[`docs/tauri/ipc-lecteur.md`](docs/tauri/ipc-lecteur.md).

### Nouveautés
- **Lecteur plein écran** ouvert depuis la bibliothèque (double-clic, Entrée, bouton « Lire ») ou
  par **« Ouvrir un fichier… »** (chemin d'une BD, d'un dossier d'images ou d'une image ; un
  fichier de la bibliothèque y garde sa fiche). Échap ou Ctrl+W ferment le lecteur et rendent la
  main à la liste.
- **Formats** : CBZ/ZIP, CBR/RAR, CB7/7z, CBT/TAR, PDF, DjVu, WebComic (`.cbw`), dossiers d'images ;
  pages JPEG, PNG, GIF, WebP, BMP, TIFF, JPEG XL, HEIF/HEIC et AVIF.
- **Modes** : page simple, **double page** (couverture seule, pages doubles et paysage seules),
  **défilement vertical continu** (touche V, nouveau par rapport à la version egui), sens
  **manga** (M, ou automatique d'après la fiche).
- **Ajustements** page entière / largeur / hauteur / taille réelle (1 à 4), **zoom** (+ − 0,
  Ctrl+molette autour du pointeur, glisser quand la page déborde), **loupe** (L), **plein écran**
  (F, F11).
- **Clavier et souris** comme la version egui : flèches, Espace, Page suiv./préc., Début, Fin,
  clic sur les tiers de la page, clic droit, molette ; barres masquées automatiquement ;
  **miniatures** (T) et curseur de pages.
- **Ordre, pages supprimées et rotation** de la fiche (ComicRack ou ComicRust), à défaut ordre du
  `ComicInfo.xml` du fichier.
- **Préchargement** des pages suivantes et de la précédente, cache mémoire borné ; le fichier
  n'est **jamais gardé ouvert** (on peut le renommer ou le déplacer pendant la lecture) ; NAS muet :
  message par page, pas de gel.
- **Reprise de lecture** à la dernière page lue ; en mode lié, fenêtre **« Reprendre la
  lecture »** quand ComicRack et ce poste n'ont pas retenu la même page (« Toujours faire ce
  choix » possible).
- **Avancement** : en mode autonome, écrit dans la base de ComicRust **une fois par séance**
  (page, page la plus loin, date et nombre d'ouvertures) ; en mode lié, mémorisé seulement dans
  `data\avancement.json` (**rien n'est écrit dans ComicRack** avant l'étape 6).
- **Réglages du lecteur mémorisés** (mode, ajustement, couverture seule, miniatures, loupe, manga,
  choix de reprise) dans `data\comicrust-tauri.json` (`vue.lecteur`).

### Recette
[recette/tauri-v0.3.0.md](recette/tauri-v0.3.0.md)

## [tauri-v0.2.1] — 2026-11-02

Correctifs de la tauri-v0.2.0 (recette NO-GO, [rapport](recette/rapports/tauri-v0.2.0-2026-11-02.txt)).

### Corrections
- **Recherche fidèle à ComicRack** (R-01 : « thalor » donnait 80 livres contre 283 dans
  ComicRack) : la zone de recherche reproduit la recherche rapide de ComicRack en mode « Tout ».
  Elle porte sur tous les champs (dont résumé, notes, personnages, lieux, groupe de séries, infos
  de scan…), tous les mots doivent se trouver dans un même champ, la virgule ou le point-virgule
  séparent les termes (sinon les espaces), la casse est ignorée mais pas les accents, comme dans
  ComicRack. Une recherche à plusieurs mots peut donc donner moins de résultats qu'avant.
- **Préférences d'affichage mémorisées** (R-08, G-03) : tri, sens, groupe, vue grille/tableau,
  taille des couvertures, panneau de détails (affiché, largeur) et thème sont enregistrés dans
  `data\comicrust-tauri.json` (section `vue`) et repris au redémarrage ; plus rien dans le stockage
  local du WebView2 (les anciens réglages sont repris une fois). Valeur inconnue ou fausse dans le
  fichier : ignorée sans erreur.
- **Panneau de détails redimensionnable** : nouvelle poignée (souris ou flèches au clavier).
- D-05 : le message « aucun livre… indique son ComicRack.ini » sur le `ComicDb.xml` d'une
  installation MySQL est le comportement attendu ; le test est reformulé.

### Recette
[recette/tauri-v0.2.1.md](recette/tauri-v0.2.1.md)

## [tauri-v0.2.0] — 2026-11-02

Étape 1 de la version **Tauri 2** (branche `tauri2-web`) : la **vue Bibliothèque**. Pas encore de
lecteur. Voir [`docs/tauri/PLAN.md`](docs/tauri/PLAN.md) et le contrat
[`docs/tauri/ipc-bibliotheque.md`](docs/tauri/ipc-bibliotheque.md).

### Nouveautés
- **Premier démarrage** : assistant au premier lancement, au choix **bibliothèque autonome**
  (base SQLite `data\comicrust.db`) ou **liée à ComicRack** (`ComicRack.ini` / MySQL ou
  `ComicDb.xml`, en lecture seule : rien n'est copié ni écrit dans ComicRack). Le choix est
  mémorisé dans `data\comicrust-tauri.json`.
- **Vue Bibliothèque** : grille de couvertures virtualisée et tableau, taille des couvertures
  réglable, recherche en direct (tous les mots requis), tri (11 critères, ordre naturel des
  numéros, valeurs vides en dernier), groupement par série ou éditeur, panneau de détails,
  navigation au clavier (flèches, Début/Fin, pages, Entrée, `/` et Ctrl+F) et à la souris.
- **Dossiers surveillés** (mode autonome) : ajout et retrait, scan avec progression, livres
  ajoutés, mis à jour ou **manquants** (conservés dans la liste).
- **Couvertures** : miniatures en cache dans `data\couvertures`, servies par le protocole
  `cr-couv` (aucune image en base64 dans l'IPC), visuel de remplacement si illisible.
- Volume : 5 000 livres restent fluides (défilement, recherche, tri).
- Les thèmes de la tauri-v0.1.0 s'appliquent à toute la vue ; le mode portable est conservé
  (rien hors de `data\`).

### Corrections
- Aucune : première version de cette vue. Limites connues : pas de lecteur, pas de sélection
  multiple, groupes sans vraies sections, chemins saisis à la main.

### Recette
[recette/tauri-v0.2.0.md](recette/tauri-v0.2.0.md)

## [tauri-v0.1.0] — 2026-11-02

Squelette de la version **Tauri 2** (branche `tauri2-web`), parallèle à la version egui : aucune
fonction de ComicRust n'est encore portée. Voir [`docs/tauri/PLAN.md`](docs/tauri/PLAN.md).

### Nouveautés
- Fenêtre Tauri 2 (WebView2) avec un front Svelte + TypeScript ; la logique métier reste dans
  `comicrust-core`.
- **Toujours portable** : données dans `data\` à côté de l'exécutable, profil WebView2 dans
  `data\webview2`, rien dans `%APPDATA%` ni dans le registre.
- **Thèmes** : fichiers CSS à variables dans `data\themes\` (Moderne clair, Moderne sombre et
  Classique livrés) ; on en ajoute sans recompiler.
- Paquet : zip portable, sans installateur, avec empreinte SHA-256.

### Recette
[recette/tauri-v0.1.0.md](recette/tauri-v0.1.0.md)

## [v0.10.9] — 2026-11-11

### Nouveautés
- **Pilotage par une IA pour les tests de débogage (serveur MCP)** : une variante
  `ComicRust-mcp.exe`, lancée avec `--mcp`, ouvre un serveur [MCP](docs/egui-archive/MCP.md) en boucle
  locale (port 47801). Une IA (Claude Code, Claude Desktop…) peut alors voir la fenêtre
  (capture), lister les widgets, cliquer, saisir du texte, appuyer sur des touches, lire le
  dernier rapport de plantage, et utiliser des outils propres à ComicRust (état, livres,
  ouverture d'un livre, changement de page, listes, recherche). L'exécutable normal
  `ComicRust.exe` n'en contient rien. Aucune action destructive n'est exposée.
  `ComicRust-mcp.exe` est livrée dans le zip (même code que `ComicRust.exe`) ; la variante
  Tauri a la sienne (`ComicRust-Tauri-mcp.exe`, port 47802), les deux peuvent tourner ensemble.

### Recette
[`recette/v0.10.9.md`](recette/v0.10.9.md) : variante MCP et non-régression courte.

## [v0.10.8] — 2026-11-03

### Corrections
- **Recherche rapide de la bibliothèque fidèle à ComicRack** : elle ne regardait qu'une
  douzaine de champs (série, titre, scénariste, dessinateur, arc, éditeur, personnages,
  équipes, étiquettes, genre, série alternative, fichier). Les livres où le mot n'apparaît que
  dans le résumé, les notes, la critique, les lieux, le personnage principal, le groupe de
  séries, les infos de scan… étaient oubliés (« thalor » : 80 livres au lieu de 283).
  Elle suit désormais la boîte de recherche de ComicRack en mode « Tout » :
  - tous les champs de « Toutes les propriétés » sont examinés ;
  - un livre est retenu si **un même champ** contient **tous** les mots ;
  - les mots sont séparés par `,` ou `;` s'il y en a, sinon par les espaces
    (« indigo gauntlet, thalor ») ;
  - majuscules et minuscules sont confondues, les accents ne le sont pas.

### Recette
[recette/v0.10.8.md](recette/v0.10.8.md).

## [v0.10.7] — 2026-11-01

Correctifs de la v0.10.6 (recette NO-GO).

### Corrections
- **Onglet Pages, « Appliquer » avec écriture dans le fichier** : l'erreur « Accès refusé (os
  error 5) » est corrigée. ComicRust gardait lui-même le CBZ ouvert, pour les vignettes et le
  lecteur. Désormais :
  - les fichiers CBZ, CBT et PDF ne sont ouverts que le temps d'une lecture ;
  - les vignettes sont libérées avant l'écriture, puis rechargées ;
  - le lecteur rouvre un livre réécrit ;
  - en cas d'accès refusé passager (antivirus, partage réseau), l'écriture est retentée
    pendant environ 3 s.
- **Bedetheque Scraper 2** : une page normale du site n'est plus prise pour une page
  anti-robot, même si Cloudflare y ajoute un script. Seules les vraies pages de défi
  déclenchent la proposition d'installer cloudscraper.

### Recette
[recette/v0.10.7.md](recette/v0.10.7.md).

## [v0.10.6] — 2026-11-01

### Nouveautés
- **Onglet « Pages » de la fenêtre « Infos du livre »**, comme dans ComicRack :
  - vignettes numérotées, sélection multiple, glisser-déposer pour changer l'ordre ;
  - menu contextuel : Type de page (Alt+Maj+A à K), Rotation, Position, favoris, Mettre au
    début / à la fin, Remettre dans l'ordre d'origine, Copier la page, Tout sélectionner,
    Inverser la sélection, Marquer comme Supprimée (Suppr) ;
  - « Pages ▾ » (vignettes ou détails, taille) et « Réinitialiser ▾ » ;
  - enregistrement dans la base ComicRust, ou dans la base MySQL de ComicRack (écriture
    activée), au format exact de ComicRack ; au choix aussi dans le ComicInfo.xml du CBZ.
- **Lecteur** : il suit l'ordre des pages de la fiche, masque les pages « Supprimée » et
  applique la rotation.
- **Bedetheque Scraper 2** : quand le site bloque les requêtes (403 répétés, page anti-robot),
  une fenêtre propose d'installer cloudscraper, avec Python 3.13 et la commande à copier.

### Recette
[recette/v0.10.6.md](recette/v0.10.6.md) — NO-GO (6/8) : corrigé en v0.10.7.

## [v0.10.5] — 2026-11-01

### Corrections
- **Bedetheque Scraper 2 – tester le site** :
  - l'album de référence est bien Blackmoor tome 1 (adresses données par Yoyo ; les anciennes
    pointaient vers Achille Talus #19 et Astéron) ;
  - le coloriste et le résumé de l'album sont facultatifs : s'ils manquent, ils sont marqués ⚠
    sans conclure que le site a changé.

### Recette
[recette/v0.10.5.md](recette/v0.10.5.md) — GO (3/3 OK).

## [v0.10.4] — 2026-11-01

Bedetheque Scraper 2 face aux changements du site.

### Nouveautés
- **Alerte quand le site change.** Une page d'album, de série ou de recherche lue sans ses
  éléments essentiels déclenche un message unique (« La page de Bedetheque semble avoir changé
  de structure… »). Le détail va dans le journal de débogage. Seuls les champs trouvés sont
  proposés.
- **Motifs dans un fichier à part.** Les 69 expressions qui lisent les pages sont dans
  `scripts\exemples\bd2\motifs.json`. Pour une correction, `data\bedetheque\motifs.json`
  remplace seulement les motifs voulus et n'est jamais écrasé par une mise à jour. Un motif
  invalide reprend la valeur intégrée au script.
- **📜 Scripts → « Bedetheque Scraper 2 – tester le site »** :
  - lit un album de référence (Blackmoor tome 1, modifiable dans `motifs.json`) et sa série ;
  - affiche ✔/✖ pour 20 champs, avec une conclusion ;
  - bouton « Copier le rapport ».

### Recette
[recette/v0.10.4.md](recette/v0.10.4.md) — GO (5/5 OK).

## [v0.10.3] — 2026-11-01

Demandes de la recette de la v0.10.2.

### Nouveautés
- **Thème « Moderne »**, inspiré de la maquette Nebula BD, devenu le thème par défaut. Il existe
  en sombre et en clair :
  - accent violet, panneaux et fenêtres en plusieurs niveaux, coins arrondis, ombres douces ;
  - boutons « pilule » dans les barres d'outils ;
  - couvertures arrondies avec bord d'accent pour la sélection ;
  - tableau à lignes alternées ;
  - contrastes AA vérifiés.

  ⚙ → Thème : Style (Moderne / Classique) et Luminosité (Sombre / Clair / Comme Windows).
  L'ancien thème reste disponible sous le nom « Classique ».

### Corrections
- **Bedetheque Scraper 2 / QuickScrape BD2** : plus de choix automatique, la fenêtre de choix
  attend toujours ta décision. L'option « fermeture automatique » est retirée des réglages ;
  un `App.Config` importé garde sa valeur pour ComicRack.

### Recette
[recette/v0.10.3.md](recette/v0.10.3.md) — GO (11/11 OK).

## [v0.10.2] — 2026-11-01

Améliorations demandées à la recette de la v0.10.1.

### Nouveautés
- **Icônes** : elles ne s'affichent plus en carrés. Les polices de symboles d'egui sont
  réactivées, et Segoe UI Symbol / Segoe UI / Segoe UI Emoji de Windows servent de secours.
- **Déplacer une série entière dans une liste de lecture** (liste triée par « ordre de la
  liste », livres groupés par série) :
  - un clic sur l'en-tête ou sur la pile sélectionne toute la série ; Ctrl ajoute une série,
    Maj une plage de séries ;
  - on la glisse d'un bloc entre deux autres séries ;
  - le menu de l'en-tête propose Monter / Descendre la série ;
  - une série dispersée dans la liste est regroupée à l'endroit du dépôt.
- **Livres dont le fichier a disparu** :
  - bandeau « ⚠ manquant » sur la couverture, icône dans le tableau ;
  - liste « Livres manquants (N) » dans le panneau des listes ;
  - « Retrouver le fichier… » et « Chercher dans un dossier… » (la lecture, la note et les infos
    sont gardées) ;
  - « Retirer de la bibliothèque… » : la fiche seulement, jamais le fichier, avec confirmation.
    Avec ComicRack en écriture, le retrait se fait comme ComicRack le fait ;
  - à l'ouverture, une fenêtre propose ces choix ; si le disque ou le NAS ne répond pas, elle ne
    propose que « Réessayer » ;
  - un NAS injoignable ou une disparition massive ne marque rien.
- **Bedetheque Scraper 2** :
  - miniatures des couvertures dans les choix de série, d'album et d'édition. Elles sont
    chargées après l'ouverture de la fenêtre, avec une pause entre les images et un cache dans
    `data\bedetheque\cache\` ;
  - **QuickScrape** : nouvelle fenêtre avec un bouton Coller, des exemples de liens et
    l'aperçu du lien (couverture et titre).
- **Tes réglages ComicRack** (`App.Config` de Bedetheque, `losettingsx.dat` de Library
  Organizer) : import vérifié valeur par valeur. Les chemins de tes 7 profils sont identiques à
  ceux de l'original.

### Corrections (relecture avant publication)
- Un livre déplacé pendant une vérification n'est plus marqué manquant.
- Les vérifications de fichiers ne bloquent plus l'interface (ouverture, Réessayer, Retrouver).
- Suppr ne vise plus un livre masqué par la recherche.
- Il faut cocher une case pour retirer un livre dont le fichier existe encore.
- Plus de seconde fiche pour un fichier vu deux fois pendant une analyse.

### Recette
[recette/v0.10.2.md](recette/v0.10.2.md) — GO (19/19 OK).

## [v0.10.1] — 2026-10-31

Demandes de la recette de la v0.10.0 : modifier les fiches à la main, les flèches du clavier,
et les deux scripts de ComicRack les plus utilisés.

### Nouveautés
- **Fenêtre « Infos du livre »** (Ctrl+I, clic droit → « Modifier les infos… », double-clic sur
  la couverture des détails) :
  - onglets Résumé, Détails, Intrigue et notes, Catalogue, Personnalisé ;
  - suggestions tirées de la bibliothèque, note en étoiles ; chaque erreur s'affiche sous son
    champ ;
  - **plusieurs livres à la fois** : un champ qui diffère affiche « (valeurs multiples) » et
    n'est modifié que si tu le changes ;
  - Précédent / Suivant ; case « Écrire aussi les infos dans le fichier » ;
  - en lecture seule : consultation seulement ;
  - l'analyse des dossiers n'écrase pas une fiche modifiée à la main.
- **Flèches du clavier** :
  - couvertures : ← → ↑ ↓, Début/Fin, Page préc./suiv., Maj pour étendre la sélection, Ctrl
    pour déplacer le curseur, Espace pour (dé)sélectionner, Entrée pour ouvrir ;
  - tableau : mêmes touches ;
  - arbre des listes : ↑/↓ pour changer de liste, → pour déplier, ← pour replier ;
  - Tab passe de la vue à l'arbre.
- **Bedetheque Scraper 2**, portage en Python 3 du script de ComicRack (v6.08, crédits
  conservés) :
  - mêmes réglages et mêmes fenêtres de choix (série, album, édition) avec couvertures, choix
    automatique après un délai, QuickScrape par lien ;
  - mêmes pauses entre les requêtes ;
  - bouton dans la fenêtre « Infos du livre » ;
  - import de l'`App.Config` de ComicRack ;
  - option en plus : ne remplir que les champs vides.
- **Library Organizer**, portage en Python 3 du script de ComicRack (2.1.13, licence Apache
  2.0) :
  - profils, syntaxe d'origine des modèles `{préfixe<champ>suffixe}` avec tous les jetons
    (valeurs calculées sur toute la bibliothèque, comme l'original), règles ;
  - Déplacer / Simuler, doublons (garder les deux ou ne pas déplacer, jamais d'écrasement) ;
  - journal, annulation du dernier rangement réellement appliqué, suppression des dossiers
    devenus vides sur confirmation ;
  - import de `losettingsx.dat` de ComicRack.
- **Scripts** : formulaires à onglets, liste de choix avec vignettes, `open_url`, lecture de toute
  la bibliothèque (`library_books()`), bilan des renommages appliqués.

### Corrections (relecture avant publication)
- Clavier sans effet sur la bibliothèque quand une fenêtre de script est ouverte.
- Nettoyage des dossiers vides limité au dossier de base du profil (jamais une racine).
- Journaux de Bedetheque dans `data\bedetheque\`.

### Recette
[recette/v0.10.1.md](recette/v0.10.1.md) — GO (23/23 OK).

## [v0.10.0] — 2026-10-26

Scripts Python, avec Python embarqué dans le zip.

### Nouveautés
- **Scripts Python** dans le dossier `scripts\` à côté de l'exe, avec **Python 3.13 embarqué**
  (dossier `python\` : rien à installer). Le guide est dans `scripts.md`.
  - Un script qui plante ne fait pas tomber ComicRust : Python tourne dans un processus à part.
  - Les scripts ne modifient jamais directement la base ni les fichiers : ils demandent les
    modifications à ComicRust, qui les applique avec ses protections.
- **Menu 📜 Scripts**, et **Scripts ▸** dans le menu contextuel des livres. Une fenêtre suit
  l'exécution : avancement, journal, bouton Arrêter, questions du script.
- **Aperçu avant application** de ce que le script veut faire :
  - pour chaque livre : le champ, la valeur avant et la valeur après ;
  - les renommages (ancien → nouveau chemin) et les écritures dans les fichiers ;
  - une case à cocher par livre ; les conflits sont signalés et ne sont pas appliqués.
- **Automatismes** (au démarrage, à l'ouverture ou à la fermeture d'un livre, sur les nouveaux
  livres d'une analyse) : **désactivés par défaut** (« Gérer les scripts… »), jamais lancés en
  lecture seule.
- **Modification des fiches et des fichiers** par les scripts :
  - 57 champs de ComicRack, valeurs personnalisées comprises, contrôlés selon leur type ;
  - renommage et déplacement des fichiers avec mise à jour de la fiche. Pas d'écrasement, nom
    vérifié pour Windows ; si la fiche ne peut pas être mise à jour, le fichier est remis en
    place ;
  - en mode ComicRack, il faut l'écriture activée ; seuls les éléments modifiés sont réécrits.
- **Scripts fournis** dans `scripts\exemples\` :
  - **Nettoyage des fiches** : espaces, numéros, champs complétés depuis le nom du fichier ;
  - **Ranger les fichiers** : modèle de nom et sous-dossiers série ou éditeur ;
  - **Comic Vine** : infos d'un livre en ligne, avec ta clé d'API, gardée chiffrée et jamais
    affichée ;
  - un automatisme pour les nouveaux livres, désactivé.
- **Mises à jour** : un script d'exemple que tu as modifié n'est jamais écrasé. La nouvelle
  version est posée à côté (`.py.nouveau`).

### Corrections (relecture avant publication)
- Fermer ComicRust pendant « Appliquer » : il attend la fin du livre en cours (un fichier ne
  peut plus être séparé de sa fiche).
- Chemins des renommages normalisés (pas de `..`, même écriture de la racine que le livre :
  pas de doublon dans ComicRack).
- Rien n'est écrit hors du dossier de ComicRust (module Python dans `data\python\`).
- Aperçu préparé en arrière-plan (pas de blocage sur un NAS), processus Python toujours arrêtés.

### Recette
[recette/v0.10.0.md](recette/v0.10.0.md) — GO (18/18 OK).

## [v0.9.1] — 2026-10-25

Les livres se sélectionnent et se déplacent à la souris, comme dans ComicRack et l'explorateur
Windows (demande de la recette de la v0.9.0).

### Nouveautés
- **Sélection à la souris** :
  - vue des couvertures : tirer un **rectangle de sélection** depuis un espace vide (Ctrl :
    ajouté à la sélection) ; la vue défile toute seule quand le pointeur approche du bord ;
  - vue tableau : cliquer sur une ligne **non sélectionnée** et glisser vers le haut ou le bas
    sélectionne les lignes balayées (Ctrl : ajoutées à la sélection) ;
  - **Ctrl+A** : tous les livres affichés ; **Échap** ou **clic dans le vide** : plus de
    sélection.
- **Réordonner une liste de lecture en glissant** (couvertures et tableau) : glisser un livre,
  ou la sélection, et le déposer entre deux livres. Un trait montre où il ira, la vue défile
  près des bords ; la liste est enregistrée une seule fois, au lâcher.
  - Vue pas triée dans l'ordre de la liste : curseur « interdit » et message « Trier dans
    l'ordre de la liste pour réordonner ».
  - Dans le tableau, on glisse depuis une ligne **déjà sélectionnée** (depuis une autre ligne,
    c'est une sélection).
- **Ajouter des livres à une liste par glisser-déposer** : déposer la sélection sur une liste
  de lecture du panneau des listes. La liste survolée est mise en évidence ; un badge « N
  livres » suit le pointeur et dit ce que fera le dépôt. Listes intelligentes, dossiers,
  Bibliothèque, liste affichée et listes en lecture seule : curseur « interdit », avec la
  raison.
- Un glisser ne démarre qu'après un petit déplacement (un clic reste un clic) ; double-clic
  pour ouvrir et clic droit inchangés ; Échap pendant un glisser l'annule. **Aucun glisser ne
  déplace ni ne supprime de fichier** : seules les listes changent.

### Recette
[recette/v0.9.1.md](recette/v0.9.1.md) — GO (19/19 OK).

## [v0.9.0] — 2026-10-25

Gestion complète des listes et écriture dans la base de ComicRack.

### Nouveautés
- **Gestion des listes** (panneau des listes) :
  - bouton « ＋ » : nouvelle liste de lecture, liste intelligente ou dossier ;
  - menu contextuel : Modifier, Renommer (F2), Dupliquer, Supprimer (avec avertissement des
    listes intelligentes qui en partent), Convertir en liste de lecture, Monter / Descendre,
    Déplacer dans ▸ ;
  - glisser-déposer dans l'arbre.
- **Livres et listes de lecture** : sélection multiple (Ctrl / Maj + clic), « Ajouter à la
  liste ▸ » (ou nouvelle liste avec les livres choisis) ; dans une liste de lecture : « Retirer
  de la liste » (Suppr : ne supprime jamais de fichier), Monter / Descendre.
- **Éditeur de listes intelligentes**, comme celui de ComicRack :
  - critères (tous / au moins un), Non, groupes imbriqués ;
  - liste de départ, limite ;
  - aperçu en direct du nombre de livres.

  Les critères que tu ne touches pas sont gardés à l'identique.
- **Où sont enregistrées les listes** :
  - en autonome : dans la base de ComicRust ;
  - avec ComicRack : dans `ComicDb.xml`, **seulement quand ComicRack est fermé** et si
    l'écriture est activée. Une sauvegarde est faite avant chaque modification : la première,
    `ComicDb.comicrust-origine-….xml.bak`, est gardée pour toujours, plus les 10 dernières.
- **Écriture dans la base MySQL de ComicRack** (assistant → « Lecture et écriture » ; lecture
  seule par défaut) :
  - ce qui est enregistré : la lecture (page, date, nombre d'ouvertures), les fichiers convertis
    en CBZ, les infos écrites dans les fichiers ;
  - ComicRack lancé voit les modifications en quelques secondes ;
  - seuls les éléments concernés de la fiche sont modifiés ;
  - les lectures faites dans ComicRust en lecture seule sont proposées au report, sans jamais
    faire reculer ComicRack.

### Corrections (relecture avant publication)
- Caractères interdits en XML retirés des noms et descriptions (ComicRack aurait refusé
  `ComicDb.xml`).
- Nombres décimaux écrits avec le séparateur de Windows (« 4,5 »), comme ComicRack les lit.
- Mode lecture seule : les listes de ComicRack ne sont plus modifiables.
- ComicRack lancé pendant l'enregistrement : vérifié à nouveau juste avant d'écrire.
- Écritures en attente gardées à la fermeture de ComicRust et refaites au lancement suivant.

### Recette
[recette/v0.9.0.md](recette/v0.9.0.md) — GO (21/21 OK).

## [v0.8.0] — 2026-10-24

Se passer de ComicRack : sa bibliothèque peut être transférée dans la base de ComicRust.

### Nouveautés
- **⚙ → « Transférer la bibliothèque ComicRack… »** : copie dans la base de ComicRust (fichier
  local portable `data\comicrust.db` ou base MySQL configurée dans l'assistant) :
  - les **livres** avec toutes leurs infos : lecture (page, date, nombre d'ouvertures), notes,
    champs « Book… », signets et attributs de page, valeurs personnalisées ;
  - les **listes** : dossiers, listes de lecture, listes intelligentes, avec leurs
    identifiants d'origine ;
  - les **dossiers** de BD surveillés par ComicRack.
  - Source : la base MySQL de ComicRack (avec `ComicDb.xml` pour les listes et les dossiers) ou
    un `ComicDb.xml` seul.
  - Ensuite, ComicRust passe en autonome (case cochée par défaut).
- **ComicRack n'est jamais modifié** : sa base et `ComicDb.xml` sont seulement lus.
- **Livres déjà ajoutés par l'analyse des dossiers** : remplacés par leur fiche ComicRack (même
  identifiant), la lecture la plus récente est gardée.
- **Transfert relancé** : pas de doublon de livres ni de listes. La lecture faite dans ComicRust
  et les fichiers convertis ou déplacés dans ComicRust sont gardés.
- **Même partage sous deux noms** (`Z:\…` et `\NAS\…`) : le dossier n'est pas ajouté
  deux fois, les chemins des livres sont ramenés sous le dossier surveillé ; les livres hors de
  tout dossier surveillé sont signalés.
- **Mode autonome : les listes s'affichent** (relues dans la base de ComicRust quand elles
  changent) et les listes intelligentes sont calculées.

### Corrections (relecture avant publication)
- Transfert interrompu : ComicRust ne bascule plus sur une bibliothèque incomplète.
- Pas de transfert pendant une analyse des dossiers, ni d'analyse pendant un transfert
  (doublons évités) ; la fenêtre ne peut plus lancer deux transferts à la fois.
- `ComicDb.xml` illisible avec MySQL : les livres sont transférés, un avertissement le signale.
- Message clair quand un `ComicDb.xml` ne contient aucun livre (bibliothèque MySQL).

### Recette
[recette/v0.8.0.md](recette/v0.8.0.md) — GO (17/17 OK).

## [v0.7.3] — 2026-10-24

Correctif de sécurité signalé pendant la recette de la v0.7.2.

### Corrections
- **Mot de passe MySQL plus jamais en clair** dans `data\comicrust.ron`. Cela concerne celui
  saisi dans l'assistant (base de ComicRack « Saisir les paramètres », ou base autonome
  MySQL).
  - Il est chiffré avec la protection de données de Windows (DPAPI), liée à ton compte
    Windows : seul ce compte, sur ce PC, peut le relire.
  - ComicRust copié sur un autre PC ou ouvert par un autre compte garde tous ses réglages,
    sauf ce mot de passe, à saisir à nouveau dans l'assistant (le message d'erreur le dit).
  - Les réglages existants sont réécrits chiffrés au premier enregistrement.
  - Rappel : avec « Paramètres lus dans ComicRack.ini », le mot de passe n'est jamais recopié
    dans ComicRust.

### Recette
[recette/v0.7.3.md](recette/v0.7.3.md) — GO (8/8 OK).

## [v0.7.2] — 2026-10-24

Correctif de la v0.7.1 (recette NO-GO, A-03).

### Corrections
- **Changement de bibliothèque** (assistant) vers une bibliothèque plus petite, par exemple une
  base MySQL neuve : ComicRust se fermait. La présentation calculée pour l'ancienne
  bibliothèque était relue dans la nouvelle. Elle est maintenant oubliée à chaque changement
  (A-03, cause trouvée grâce au rapport de plantage de la v0.7.1).

### Recette
[recette/v0.7.2.md](recette/v0.7.2.md) — GO (7/7 OK).

## [v0.7.1] — 2026-10-24

Correctif de la v0.7.0 (recette : 21/22, A-03).

### Corrections
- **Assistant, ComicRust autonome avec MySQL** : ComicRust se fermait au clic sur
  « Terminer » sans garder la configuration (A-03, non reproduit dans l'atelier).
  - Piles agrandies pour tous les fils (16 Mio) et pour le fil principal (8 Mio) : un
    débordement de pile fermait le programme sans message.
  - Les réglages sont enregistrés dès la fin de l'assistant.
  - Une erreur inattendue pendant la vérification s'affiche dans l'assistant.
- **Rapport de plantage** : si ComicRust se ferme de façon inattendue, le détail est écrit
  dans `data\plantage.txt` et montré au lancement suivant (fichier gardé sous
  `plantage-<date>.txt`, à joindre au rapport de recette).

### Recette
[recette/v0.7.1.md](recette/v0.7.1.md) — NO-GO (A-03 : plantage localisé par le nouveau rapport, corrigé en v0.7.2).

## [v0.7.0] — 2026-10-24

Première étape vers un ComicRust qui peut se passer de ComicRack : assistant de premier
démarrage et mode autonome.

### Nouveautés
- **Assistant de premier démarrage** (et menu ⚙ → « Assistant de configuration… ») :
  - **ComicRust autonome** : sa propre base, en fichier local portable (`data\comicrust.db`,
    SQLite) ou sur un serveur MySQL / MariaDB (tables `comicrust_…`, qui peuvent partager la
    base de ComicRack sans la toucher), et un ou plusieurs **dossiers de BD** ;
  - **avec ComicRack** : `ComicRack.ini` cherché à son emplacement habituel, `ComicDb.xml` et
    `Config.xml` retrouvés d'après lui ; bibliothèque lue dans la base **MySQL** de ComicRack
    ou dans son **`ComicDb.xml`** (ComicRack sans MySQL) ; lecture seule (l'écriture viendra
    en v0.9.0).
  - Une version précédente déjà reliée à la base MySQL de ComicRack garde ses réglages sans
    passer par l'assistant.
- **Analyse des dossiers de BD** (mode autonome, au démarrage et bouton « 🔍 Analyser les
  dossiers ») : nouveaux fichiers ajoutés avec les infos de leur `ComicInfo.xml`, fichiers
  modifiés relus, fichiers déplacés suivis, fichiers disparus marqués « manquants » ; bilan
  avec les fichiers illisibles. Les ajouts sont enregistrés au fil de l'analyse.
  - Un dossier vide (partage du NAS non monté) ou une disparition massive ne marque aucun
    livre manquant ; la corbeille du NAS (`.recycle`, `#recycle`, `@eaDir`, `$RECYCLE.BIN`…)
    et `_originaux` sont ignorés.
- **Lecture enregistrée dans la base de ComicRust** (mode autonome) : page, dernière page lue,
  date et nombre d'ouvertures, à la fermeture du livre ou de ComicRust.
- Bibliothèque `ComicDb.xml` relue automatiquement quand ComicRack l'enregistre.
- Écrire les infos dans les CBZ et convertir en CBZ fonctionnent avec les trois bibliothèques ;
  en mode autonome, la fiche du livre est mise à jour (sans toucher à sa lecture).

### Recette
[recette/v0.7.0.md](recette/v0.7.0.md) — GO (21/22 OK ; A-03 → v0.7.1).

## [v0.6.0] — 2026-10-22

Piste « Fichiers BD » : ComicRust peut modifier des fichiers BD ; la base ComicRack reste en
lecture seule.

### Nouveautés
- **Écrire les infos dans le fichier** (menu « 🛠 Fichiers » de la bibliothèque, ou clic droit
  sur une couverture ; livre sélectionné ou tous les livres affichés) : la fiche du livre dans
  la base ComicRack (série, numéro, auteurs, résumé, pages…) est écrite dans le
  `ComicInfo.xml` du CBZ, comme « Mettre à jour les fichiers » de ComicRack : mêmes éléments,
  même ordre, éléments ajoutés par d'autres logiciels gardés. Les pages sont recopiées sans
  recompression dans un fichier temporaire, vérifié avant de remplacer l'original ; un fichier
  déjà à jour n'est pas touché ; un fichier que ComicRack est en train d'enregistrer est
  laissé. Un livre écrit sort de « Fichiers à mettre à jour » dans ComicRust, tant que sa
  fiche ne change pas dans ComicRack.
- **Convertir en CBZ** les CBR, CB7 et CBT : nouveau `.cbz` à côté de l'original (mêmes pages,
  `ComicInfo.xml` de la base) ; l'original est gardé ou rangé dans le sous-dossier
  `_originaux`. La base ComicRack indiquant toujours l'ancien fichier, ComicRust ouvre le CBZ
  à sa place quand l'original n'est plus là.
- Fenêtre d'avancement (bouton « ⏹ Arrêter ») et bilan copiable avec les erreurs.
- **Pages HEIF/HEIC et AVIF** dans les archives et les dossiers d'images : AVIF décodé en pur
  Rust ; HEIC par le décodeur de Windows (extensions HEIF et HEVC du Microsoft Store), à défaut
  par un décodeur pur Rust.
- **WebComic : scrapers et composition**, comme ComicRack : scraper d'index (`!`) et de
  navigation (`?`), motifs `<Part>` avec leurs options (`Cut`, `Reverse`, `AddOwn`, `Sort`,
  `MaximumMatches`), `<base href>` ; plusieurs images par page (lignes × colonnes ou taille de
  page fixe, bordure, fond, droite à gauche). Exemples dans les échantillons de recette.
- `comicrust-cli convert <livre.cbr>` : conversion en ligne de commande.

### Corrections
- WebComic composé de droite à gauche avec une bordure : images décalées de deux bordures
  dans ComicRack ; centrées dans ComicRust. Page de taille fixe : une image qui ne tient plus
  en hauteur passe à la page suivante au lieu de déborder.

### Recette
[recette/v0.6.0.md](recette/v0.6.0.md) — GO (28/28 OK).

## [v0.5.2] — 2026-10-22

Améliorations et correctifs demandés après la recette v0.5.1.

### Nouveautés
- **Chaque liste garde sa présentation** : tri, sens, regroupement et « Empiler par série »
  sont mémorisés pour chaque liste et pour toute la bibliothèque. Une liste ouverte pour la
  première fois reprend la présentation de la bibliothèque (une liste de lecture : son ordre,
  sans groupes).
- **Piles : double-clic** (ou Entrée) pour ouvrir une pile ; un clic la sélectionne.
- « 📋 Copier les livres » au-dessus d'une liste : la liste des livres affichés (série,
  numéro, volume, année, fichier), pour comparer avec ComicRack.

### Corrections
- **Lecture faite dans ComicRust** : la barre orange, la part lue des piles, la colonne « Lu »
  et la fiche (« Lu dans ComicRust : x % (page n) ») en tiennent compte ; le plus avancé entre
  ComicRack et ComicRust est affiché. La base ComicRack n'est toujours pas modifiée.
- **Valeurs proposées d'après le nom du fichier** : quand la fiche ne donne pas la série, le
  numéro, le volume, l'année ou le format, ComicRust les déduit du nom du fichier avec
  l'algorithme de ComicRack (`ComicNameInfo`), comme ComicRack pour ses doublons, ses
  statistiques de série et ses listes intelligentes (recette v0.5.1 : 66 doublons contre 54).

### Recette
[recette/v0.5.2.md](recette/v0.5.2.md) — GO (18/18 OK ; doublons 54 / 54 comme ComicRack).

## [v0.5.1] — 2026-10-22

Améliorations demandées après la recette v0.5.0 (GO), avant la v0.6.0.

### Nouveautés
- **Bouton « ✖ Fermer »** dans le lecteur (et Ctrl+W) : ferme le livre en mémorisant sa page
  et revient à la bibliothèque.
- **« 🗂 Empiler par série »** (vue en couvertures, aussi dans les listes) : une pile par série,
  avec le nombre de livres et la part déjà lue ; un clic ouvre la pile, « ◀ Toutes les piles »
  ou Échap y revient. Compatible avec le regroupement (éditeur, scénariste, année…).

### Corrections
- « Doublons » : regroupement sensible à la casse (série et chemin), comme ComicRack
  (recette v0.5.0 : 66 doublons trouvés contre 54 pour ComicRack).

### Recette
[recette/v0.5.1.md](recette/v0.5.1.md) — GO (16/18, bloquants OK) ; D-01 et E-06 → v0.5.2.

## [v0.5.0] — 2026-10-22

### Nouveautés
- **Listes intelligentes calculées par ComicRust** : ComicRack ne garde pas leur contenu quand
  la bibliothèque est dans MySQL ; ComicRust lit leurs critères dans `ComicDb.xml` et les
  applique lui-même, avec les règles de ComicRack : critères texte (est, contient, contient
  l'un de / tous, commence, finit, liste contient, expression régulière), nombres, dates
  (« dans les N derniers jours »), oui/non, groupes « tous / au moins un », critères inversés,
  liste de départ, limites, **série entièrement complète**, **doublons**, **fichiers à mettre
  à jour**. Les 29 listes intelligentes de ta bibliothèque sont toutes prises en charge.
- Bulle d'aide de chaque liste : nombre de livres selon ComicRust et selon ComicRack ;
  « 📋 Copier le bilan des listes » compare les deux pour toutes les listes.
- **Reprise de lecture** : quand ComicRack et ComicRust n'ont pas retenu la même page, une
  question propose les deux (ou le début), avec « Toujours faire ce choix » ; réglable dans le
  menu ⚙ (Demander / Page de ComicRack / Page de ComicRust).
- **Thème clair ou sombre** (ou celui de Windows), dans le menu ⚙.

### Corrections
- « 📖 Lire (page N) » dans la fiche ouvre bien à la page N enregistrée par ComicRack (la page
  mémorisée par ComicRust passait avant).
- Les listes sont calculées dans un fil séparé : l'interface ne se fige pas quand ComicRack
  modifie la base.

### Recette
[recette/v0.5.0.md](recette/v0.5.0.md) — GO (27/27 OK).

## [v0.4.1] — 2026-10-21

Correctif de la v0.4.0 (recette NO-GO).

### Corrections
- **Livre en cours d'enregistrement par ComicRack** : quand ComicRack écrit ses informations
  dans un CBZ, il renomme brièvement le fichier en `….cbz.tmp`. ComicRust attend maintenant
  la fin de l'écriture (jusqu'à 20 s, message « ComicRack enregistre ce fichier, patience… »)
  au lieu d'afficher « fichier introuvable ». Les couvertures attendent de la même façon.
- **Suivi de la base plus sûr** : en plus des compteurs de ComicRack (toutes les 5 s), la liste
  complète des livres est comparée chaque minute ; tout livre ajouté, modifié ou retiré est
  rattrapé.
- **Fiche du livre** : libellés identiques à la fenêtre « Informations » de ComicRack
  (« Éditeur » = Publisher, « Collection » = Editor…), rubriques Détails, Artistes, Plus,
  Lecture, Fichier ; Année, Mois, Éditeur et Série complète toujours affichés.
- Colonne « Scénariste » du tableau (au lieu de « Scénario »).

### Recette
[recette/v0.4.1.md](recette/v0.4.1.md) — GO (13/14 OK, 0 échec) ; corrige R-02, R-03, D-02 de la v0.4.0.
Les listes intelligentes (L-04) sont prévues en v0.5.0.

## [v0.4.0] — 2026-10-21

### Nouveautés
- **Suivi automatique des modifications faites dans ComicRack** : livre ajouté, modifié,
  supprimé ou lu dans ComicRack apparaît en quelques secondes, sans recharger (même méthode que
  ComicRack : compteurs de la table `changes`). Désactivable dans le menu ⚙.
- **Listes de ComicRack** (panneau 📂 Listes) : dossiers, listes de lecture et listes
  intelligentes, lues dans `ComicDb.xml` (trouvé d'après `ComicRack.ini`, ou choisi à la main).
  Une liste de lecture s'affiche dans son ordre, numérotée.
- **Panneau de détails** : fiche complète du livre sélectionné, avec « Lire (page N) » et
  « Depuis le début ».
- **Tri et regroupement au choix** (série, titre, parution, ajout, dernière lecture, note,
  pages, avancement, taille, chemin, ordre de la liste ; groupes par série, éditeur,
  scénariste, année, arc, genre, format, état de lecture), croissant ou décroissant.
- **Vue tableau** : une ligne par livre, tri d'un clic sur les titres de colonnes.
- **Couverture choisie dans ComicRack** (page « Couverture ») au lieu de la première page.
- Un clic sélectionne un livre ; double-clic ou Entrée l'ouvre.

### Recette
[recette/v0.4.0.md](recette/v0.4.0.md) — NO-GO (R-02), corrigé en v0.4.1.

## [v0.3.0] — 2026-10-21

### Nouveautés
- **Base MySQL de ComicRack, en lecture seule** : paramètres lus dans `ComicRack.ini`
  (le mot de passe n'est jamais recopié) ou saisis ; « Tester la connexion ».
- **Vue Bibliothèque** : couvertures (cache `data\couvertures`), recherche, regroupement par
  série, barre de lecture ; un clic ouvre le livre à la page où ComicRack l'avait laissé.
- **Listes `.cbl` résolues par l'identifiant** des livres dans la base, puis par la recherche
  dans un dossier.
- **Mise à jour intégrée** : nouvelles versions cherchées sur GitHub au démarrage, paquet
  vérifié (SHA-256) puis installé, redémarrage en un clic ; le dossier `data` n'est jamais
  touché.
- **Version exclusivement portable** : tout est dans `data\` à côté de l'exe ; les réglages de
  la version précédente sont repris.
- Code de l'application découpé en modules.

### Recette
[recette/v0.3.0.md](recette/v0.3.0.md) — GO (44/46 OK, 0 échec).

## [v0.2.1] — 2026-10-21

Correctif de la v0.2.0 (recette NO-GO).

### Corrections
- **Listes `.cbl` générées par ComicRack** : les livres sont retrouvés d'après leur
  `ComicInfo.xml` (série, numéro, volume), puis d'après le nom du fichier (numéro après `#`) ;
  la v0.2.0 prenait le dernier nombre du nom et ne trouvait rien.
- Cache de l'index des BD (`index-bd.json`) : les recherches suivantes sont quasi immédiates.
- Barre d'avancement pendant la recherche, bilan et « Copier le diagnostic ».

### Recette
[recette/v0.2.1.md](recette/v0.2.1.md) — GO (26/26 OK).

## [v0.2.0] — 2026-10-20

### Nouveautés
- **Lecteur** (egui) : page entière, largeur, hauteur, taille réelle, zoom, double page
  (couverture seule), lecture manga, plein écran, vignettes, navigation clavier et souris,
  reprise à la dernière page lue, fichiers récents, glisser-déposer.
- **Formats** : CBZ/ZIP, CBR/RAR (RAR4, RAR5, archives solides), CB7/7z, CBT/TAR, PDF
  (PDFium fourni), DjVu, CBW (web comics), dossiers d'images ; pages JPEG, PNG, GIF, BMP,
  TIFF, WebP, JPEG XL ; détection par signature (un ZIP renommé en `.cbr` s'ouvre).
- **Listes de lecture `.cbl`** : panneau de liste, livre suivant en fin de livre.
- Outil en ligne de commande `comicrust-cli` (info, render, cover, cbl, missing).

### Recette
[recette/v0.2.0.md](recette/v0.2.0.md) — NO-GO (C-06 : listes `.cbl`), corrigé en v0.2.1.

## [v0.1.0] — 2026-10-20

### Nouveautés
- Inventaire REA de ComicRack CE (`docs/INVENTAIRE_REA.md`) : structure, formats, base,
  correspondance .NET → Rust.
- Cœur `comicrust-core` : `ComicInfo.xml`, archives CBZ, listes `.cbl`, `ComicDB.xml`.
- Première version de l'outil en ligne de commande.
- Intégration continue (Windows + Linux) et release Windows 11 x64 automatique.
