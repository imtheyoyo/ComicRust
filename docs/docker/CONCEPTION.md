# ComicRust version Docker : conception et découpage en versions

Document de conception rédigé le 21/12/2026 à partir du code de la branche `tauri2-web` (workspace 0.10.9, crate `comicrust-tauri` 1.0.21). Les tailles sont des estimations en jours de travail avec des agents IA en parallèle, recette de Yoyo non comprise.

## 1. Synthèse

Le portage est faisable sans réécriture du métier. La règle du projet (« aucune logique métier dans la couche Tauri ni dans le front ») a déjà fait le gros du travail. Voici les points d'appui constatés dans le code.

- **Le crate `comicrust-tauri` compile et se teste sans Tauri.** La fonction `app` est optionnelle. La CI Ubuntu fait déjà tourner clippy et les tests sur Linux, avec PDFium et Python.
- **Les services sont neutres.** `Biblio`, `Lecteur`, `Edition`, `Scripts`, `Manquants`, `Transfert`, `Surveillance` et `Maj` sont des structures clonables à base d'`Arc`. Elles émettent leurs événements par un rappel `Arc<dyn Fn(Evenement)>`, avec une méthode `pour_le_front()` qui donne le couple nom et charge JSON. Seul le dernier maillon (`app.emit(nom, charge)`) dépend de Tauri.
- **Le protocole des pages est déjà asynchrone et sans Tauri.** `Lecteur::servir(jeton, index, params, repondre)` et `Biblio::servir(id, repondre)` prennent un rappel. Les protocoles `cr-page` et `cr-couv` ne sont donc qu'un habillage HTTP de quelques lignes.
- **Le front passe par un seul point d'appel.** `frontend/src/lib/api.ts` expose `appeler()` et `ecouter()`, avec un aiguillage Tauri ou simulé. Seuls 3 fichiers importent `@tauri-apps` (7 imports, tous dynamiques) : `api.ts`, `dialogue.ts` et `fenetre.ts`.
- **Le serveur peut se brancher sur des briques déjà compilées.** `Cargo.lock` contient `tokio` 1.54, `hyper` 1.13, `hyper-util`, `http-body-util`, `tower` 0.5, `tower-http` 0.6, `tokio-util`, `futures-util`, `rustls` 0.23, `reqwest`, `rand`, `sha2` et `subtle`. Il n'y a ni `axum`, ni `tungstenite`, ni `argon2`.

Le travail réel se concentre sur quatre points.

1. Écrire un registre de commandes neutre (144 commandes) à la place des 144 fonctions `#[tauri::command]`.
2. Ajouter un **bac à sable de chemins**. Aujourd'hui l'application fait confiance à n'importe quel chemin, puisque c'est la machine de l'utilisateur. Sur un port réseau, `ouvrir_fichier`, `exporter_cbl` ou `ajouter_dossier` deviennent des lectures et écritures arbitraires. C'est le risque n°1.
3. Remplacer les dialogues natifs par un explorateur de dossiers côté serveur.
4. Ajouter l'authentification, qui n'existe pas du tout aujourd'hui.

Ordre proposé, du plus petit au plus gros :

| Version | Contenu | Taille |
|---|---|---|
| `tauri-v1.0.22` | Extraction de pages vers un dossier (fonction demandée, sur Windows d'abord) | S, 2 à 3 j |
| `tauri-v1.1.0` | Couche de commandes neutre (refactor sans changement visible) | M, 6 à 8 j |
| `docker-v0.1.0` | MVP : un utilisateur, derrière proxy, bibliothèque, lecteur, extraction | L, 10 à 14 j |
| `docker-v0.1.1` | CI de construction et publication GHCR, compose avec `image:` | S, 1 à 2 j |
| `docker-v0.2.0` | Scripts Python | M, 4 à 6 j |
| `docker-v0.3.0` | Scan automatique, surveillance, livres manquants | M, 4 à 6 j |
| `docker-v0.4.0` | MySQL (ComicRack ou ComicRust), transfert, secrets | M, 4 à 6 j |
| `docker-v0.5.0` | Authentification multi-utilisateur | L, 8 à 12 j |
| `docker-v0.6.0` | Parité (édition de fichiers, conversion, renommage, téléversement, divers) | M à L, 6 à 10 j |

Total : environ 45 à 65 jours. Le premier Docker utilisable (v0.1.1) arrive après environ 20 à 28 jours. Chaque version a sa recette `recette/<tag>.md` et sa section de `CHANGELOG.md`, comme l'exige `CLAUDE.md`. Les tags Docker (`docker-vX.Y.Z`) sont distincts des tags Windows (`tauri-vX.Y.Z`), pour que `release-tauri.yml` ne s'en mêle pas.

## 2. Étude du code

### 2.1 Les commandes et leur dépendance à Tauri

`crates/comicrust-tauri/commandes.txt` liste 144 commandes. Elles sont réparties en environ 110 dans `src/app.rs` (1 479 lignes) et 34 dans les modules `cmd_*.rs`. Un test (`tests_permissions.rs`) garantit déjà que `commandes.txt`, `generate_handler!` et `capabilities/default.json` restent identiques. Le même principe servira pour le nouveau registre.

Dépendances à Tauri relevées (nombre de paramètres `tauri::State` dans `app.rs`) :

| Service | Paramètres `State` dans `app.rs` | Remarque |
|---|---|---|
| `Biblio` | 43 | Neutre, clonable |
| `Scripts` | 22 | Neutre, ses événements passent par un rappel |
| `DossierData` | 14 | Simple `PathBuf` |
| `Edition` | 12 | Neutre |
| `Lecteur` | 6 | Neutre, sert les pages par rappel |
| `Maj` | 6 | À neutraliser (voir 2.4) |
| `Transfert` | 3 | Neutre |
| `MajScripts` | 2 | À décider |
| `Surveillance` | 1 | Neutre |

Les modules annexes ont aussi des paramètres de ce type : manquants (9 commandes, `State<Manquants>`), diagnostic (6), fenêtre (8, `State<EtatFenetre>`, `WebviewWindow`, `AppHandle`), scan (4), lecteur (4), lecture (1), jauges et vue (1 chacun). Cet état des lieux date d'avant la version B : ces commandes vivent maintenant dans `commandes/manquants.rs`, `diagnostic.rs`, `fenetre.rs` (et `cmd_fenetre.rs` pour les trois restées en Tauri seul), `scan.rs`, `lecteur.rs` et `jauges_vue.rs`.

Commandes qui touchent à `AppHandle` : seulement 10, toutes pour émettre un événement ou redémarrer.

- `lancer_scan` et `lancer_scan_auto` (désormais `commandes/scan.rs`).
- `marquer_lecture` (désormais `commandes/lecteur.rs`).
- `appliquer_modifications`, `ecrire_infos_fichiers`, `lancer_ecriture_infos`, `convertir_cbr_cbz` et `renommer_deplacer` (via l'aide `sortie_edition(app)`).
- `lancer_transfert`.
- `maj_redemarrer`.

Une seule commande utilise la fenêtre : `definir_titre_fenetre` (`WebviewWindow`).

Les émissions d'événements sont au nombre de 13 côté front : `base-etat`, `bibliotheque-modifiee`, `edition-progression`, `edition-terminee`, `edition-fermeture-differee`, `maj://statut`, `maj://progression`, `maj://fermeture-differee`, `scan-progression`, `scan-termine`, `scan-erreur`, `scan-bilan`, `scripts:auto`, `transfert-progression`. Les événements `script:*` s'y ajoutent. Dans le code Rust, on compte une dizaine de sites `app.emit(...)` : `app.rs` (lignes 219, 580, 746, 1042, 1377, 1390, 1400, 1437), `cmd_scan.rs:30` et `cmd_lecture_etat.rs:24` (fichiers supprimés en version B : ces émissions passent par `Emetteur`, voir `commandes/scan.rs` et `commandes/lecteur.rs`). Il y a aussi `cmd_fenetre.rs:152` (`emit_to("main", "tauri://drag-drop")`), qui sert le glisser-déposer et n'a pas d'équivalent web.

**Conception recommandée : un registre de commandes.**

- Un nouveau module `crates/comicrust-tauri/src/commandes/` (sans aucune dépendance Tauri) contient une fonction par commande. Elle a la forme « services, arguments désérialisés, résultat sérialisable ou erreur texte ».
- Une structure `Services` regroupe les services listés plus haut. Une structure `Emetteur` (un rappel `Fn(&str, serde_json::Value)`) remplace `AppHandle`.
- Un macro déclaratif (ou un tableau de descripteurs) génère deux choses : l'enveloppe `#[tauri::command]` et l'entrée du registre HTTP « nom, désérialiseur des arguments, fonction ». C'est ce qui évite d'écrire 144 fonctions deux fois.
- Les arguments HTTP doivent respecter la convention de `invoke`. Tauri convertit les clés camelCase du JS en snake_case Rust. Le registre doit faire pareil (`#[serde(rename_all = "camelCase")]` sur des structures d'arguments par commande).
- Chaque entrée porte des **métadonnées** : famille (thèmes, bibliothèque, lecteur, pages, scripts, etc.), indicateur « écrit » ou « lit seulement », et la liste des arguments qui sont des chemins avec leur mode (lecture ou écriture). Ces métadonnées servent au bac à sable de chemins et à l'activation par version.
- Test de conformité : l'ensemble des noms du registre égale `commandes.txt`. Une commande non encore prise en charge répond HTTP 501 « disponible dans une version suivante ». Aucune commande n'est donc oubliée silencieusement.

Les modules du crate qui ont encore des dépendances Windows ou Tauri à neutraliser sont listés en 2.4.

### 2.2 Servir les commandes : framework et transport

- **Framework : `axum`.** Il s'appuie sur `hyper`, `tower` et `tower-http`, déjà présents dans `Cargo.lock`. Il ajoute `axum`, `axum-core` et `matchit` et peu d'autres crates. Il fournit nativement le routage, les extracteurs, le SSE et un bon contrôle des limites de corps, de délais et de concurrence. Autre option envisagée : réutiliser le serveur HTTP maison de `mcp/http.rs` (336 lignes, `TcpListener` et un fil par connexion, 8 connexions maximum). Il n'est pas adapté : pas de TLS, pas de flux, pas de pool, gardes pensées pour 127.0.0.1. Il reste utile comme source d'idées pour les gardes (`mcp/garde.rs` : origine, hôte, type du corps, parade au DNS rebinding).
- **Un runtime `tokio` multi-fil.** Les commandes actuelles sont synchrones et parfois longues (NAS, archives). Elles s'exécutent déjà dans les fils de Tauri (`#[tauri::command(async)]`). Dans le serveur, chaque appel passe par `spawn_blocking` (ou un pool dédié aux commandes bloquantes), avec un plafond de concurrence. Les services ont leurs propres fils internes, rien n'est à changer de ce côté.
- **Appels : `POST /api/cmd/<nom>`**, corps JSON des arguments, réponse JSON. En cas d'erreur, un statut 4xx ou 5xx avec le texte français de l'erreur, que le front affiche déjà (`messageErreur`).
- **Événements : SSE (`GET /api/evenements`) plutôt que WebSocket.** Tous les événements vont du serveur vers le navigateur. Les réponses du front (par exemple `script_repondre`) passent déjà par une commande POST. SSE passe mieux derrière un proxy, se reconnecte tout seul et n'ajoute aucune dépendance (`tungstenite` est absent du lock). Un `tokio::sync::broadcast` alimente les connexions. Après une reconnexion, le front relit l'état avec les commandes déjà prévues pour le rechargement de page (`etat_operation`, `etat_manquants`, `etat_base`, `maj_etat`). Un battement toutes les 15 secondes évite les coupures du proxy. Il faut désactiver la mise en tampon côté proxy (`X-Accel-Buffering: no`).
- **Images : `GET /api/couverture/<id>` et `GET /api/page/<jeton>/<index>?l=<largeur>`.** Ces routes reprennent `lecteur::analyser_uri`, `Lecteur::servir` et `Biblio::servir`, avec les mêmes statuts (404, 504) et les mêmes en-têtes de cache. Elles sont authentifiées par le cookie de session (voir 2.6) : une balise `<img>` ne peut pas envoyer d'en-tête `Authorization`.
- **Front servi par le même serveur** : fichiers statiques de `frontend/dist-web`, compressés (`tower-http`), avec repli sur `index.html`.
- **Santé : `GET /sante`**, sans authentification, pour le `HEALTHCHECK` Docker.
- **Nouveau crate `crates/comicrust-web`** (binaire `comicrust-web`), qui dépend de `comicrust-tauri` (la bibliothèque sans `app`). Le nom du crate de bibliothèque est un peu trompeur ; un renommage en `comicrust-services` est possible plus tard, mais pas nécessaire au départ. Le binaire est distinct de `ComicRust-Tauri` : la compilation Docker n'a jamais besoin de webkit ni de Tauri.
- **`comicrust-cli`** ne sert pas de base : c'est un outil de test et de scripts, pas un serveur.

### 2.3 Adaptation du front

`api.ts` (1 787 lignes) a une porte d'entrée unique. L'adaptation reste donc locale :

- **`appeler()` et `ecouter()`** gagnent un troisième mode « web ». `dansTauri()` est utilisé à 14 endroits ; il est à remplacer par une notion de cible (`natif`, `web`, `simule`) fournie à la compilation (`VITE_CIBLE`, via `vite build --mode web`) plutôt que par la détection de `__TAURI_INTERNALS__`. Le mode web fait `fetch` sur `/api/cmd/<nom>` et `EventSource` sur `/api/evenements`. Le mode simulé (`simule*.ts`, 4 851 lignes) reste réservé à `import.meta.env.DEV`.
- **Images** : `urlCouverture` et `urlBase` viennent aujourd'hui du backend, avec une variante `cfg!(windows)` dans `lecteur::url_base` et dans la couverture (`http://cr-page.localhost/...` ou `cr-page://localhost/...`). En web, le backend renvoie des URL relatives (`/api/page/<jeton>`). Le plus propre est de passer la forme d'URL en paramètre du service (`Lecteur::nouveau`) au lieu de `cfg!(windows)`.
- **Dialogues** (`dialogue.ts`, 117 lignes) : ils appellent `plugin:dialog|open` et `plugin:dialog|save`. Les dialogues sont utilisés dans 4 composants : `PanneauListes`, `DialogDossiers`, `PremierDemarrage`, `DialogTransfert`, plus `ControlesScript`. En web, `choisirFichier`, `choisirDossier` et `enregistrerSous` ouvrent un composant Svelte **`NavigateurServeur.svelte`** qui parcourt le disque du serveur, limité aux racines autorisées, via une nouvelle commande `lister_repertoire`. Pour les exports (par exemple `exporterCbl`), une variante « télécharger le fichier » est préférable à « enregistrer sous » côté serveur.
- **Fenêtre** (`fenetre.ts`, 215 lignes) : le plein écran a déjà un repli sur `document.requestFullscreen`. Le titre devient `document.title`. Le glisser-déposer de chemins (`ecouterDepots`, `DepotFichiers.svelte`) n'a pas de sens dans un navigateur : un dépôt de fichier est un téléversement, pas un chemin. Il est désactivé au départ et reprend en v0.6 sous forme de téléversement. `lancementInitial`, `fichiersTransmis` (ouverture par double-clic ou ligne de commande) sont sans objet.
- **Liens externes** : `majOuvrirPage` a déjà un repli `window.open` hors Tauri. Les 3 composants qui l'utilisent n'ont rien à changer.
- **Capacités** : la commande `infos` (ou une nouvelle `capacites`) annonce `cible: "docker"`, la liste des familles actives et les racines. Le front masque les boutons des fonctions absentes (mise à jour intégrée, révéler le dossier, ouvrir dans l'Explorateur, pilotage MCP, plantage). Un panneau « fonction non disponible dans cette version » évite les erreurs 501 brutes.
- **Build** : sortie `frontend/dist-web`, avec un contrôle en CI qu'aucun import `@tauri-apps` ne se retrouve dans le paquet web.

### 2.4 Code propre à Windows à neutraliser

| Élément | Fichier | Traitement pour Docker |
|---|---|---|
| Dossier `data` à côté de l'exécutable | `portable.rs` (`data_dir`, `exe_dir`) | Variable `COMICRUST_DATA` (défaut `/data`), prioritaire |
| Instance unique (mutex et canal nommés, `windows-sys`) | `portable.rs` | Verrou `flock` sur `data/.verrou` (`libc` est déjà une dépendance unix). Indispensable : deux conteneurs sur le même `/data` corrompraient les écritures |
| Mots de passe protégés par DPAPI | `comicrust-core/src/secret.rs` | Hors Windows, le mot de passe MySQL n'est **pas enregistré** : inutilisable pour un service. Prévoir une clé de chiffrement fournie par variable ou secret Docker (AES-GCM) ou une injection du mot de passe par variable (v0.4) |
| Scripts : Python embarqué `python\`, Job Object | `scripting/runner.rs`, `scripts.rs` | `find_python` sait déjà utiliser `python3` hors Windows ; `COMICRUST_PYTHON` existe. Dossier des scripts en `COMICRUST_SCRIPTS` au lieu de `exe_dir/scripts` (`ConfigScripts::portable`) |
| `explorer`, `xdg-open`, `clip.exe` | `scripts/hote.rs`, `themes.rs`, `edition.rs` (`ouvrir_dossier_fichier`), `maj.rs` | Désactivés : `ouvrir_url` et `copier_texte` du serveur ne font rien. Les commandes `reveler_dossier_themes` et `ouvrir_dossier_fichier` répondent « sans objet » |
| Mise à jour intégrée | `maj.rs` (1 574 lignes), commandes `maj_*` (6) | Désactivée. Une image Docker se met à jour par `docker compose pull`. Rendre `Maj::installable()` faux et masquer l'interface |
| Mise à jour des scripts d'exemple | `scripts_maj.rs`, `scripts_maj_*` (2) | À décider (voir 6). Au départ désactivée |
| Rapport de plantage | `plantage.rs`, `plantage_pile.rs` (Windows), `cmd_fenetre` (`lire_plantage`, etc.) | Le crochet de panique reste utile (écrit `data/plantage.txt`). Pile d'appels Windows non reprise. L'ouverture du rapport est retirée. `noter_erreur_js` devient une ligne de journal |
| Chemins Windows (`\\`, `C:`, `\\?\`) | `portable.rs`, `edition.rs:1012` et `:1947`, `classer_chemin` | Fonctionnent sur des textes. Voir 2.5 pour la correspondance de chemins d'une base venue de Windows |
| Décodage HEIC par WIC | `providers/heif.rs` | Hors Windows il ne reste que le décodeur Rust. Limite connue à noter dans la recette |
| `win-system-proxy` d'`ureq` | `Cargo.toml` | Sans effet sur Linux |
| Pilotage MCP (WebView2, CDP) | `mcp/` et fonction `mcp` | Non compilé dans l'image. `mcp/http.rs` n'est pas utilisé |
| Fenêtre, dialogues natifs, `tauri-plugin-dialog` | `app.rs`, `cmd_fenetre.rs` | Non compilés (fonction `app` absente) |
| Mémoire des processus | `memoire.rs` | A déjà une branche `target_os = "linux"` ; à vérifier dans le conteneur (cgroups) |
| `renameat2(RENAME_NOREPLACE)` | `edit/files.rs` | Déjà prévu pour Linux, utile à l'extraction de pages (jamais d'écrasement) |

Le cœur (`comicrust-core`) est déjà compilé et testé sur Ubuntu en CI : le travail se limite à la couche `comicrust-tauri`.

### 2.5 Volumes, chemins et variables d'environnement

Principes :

- **Bibliothèque en lecture seule par défaut.** Le montage est `:ro` dans le compose. De plus, `Edition::raison_lecture_seule` existe déjà et refuse les écritures sur une cible en lecture seule : on le réutilise, avec un réglage `COMICRUST_ECRITURE_BIBLIOTHEQUE=0` (défaut). Les écritures de la base (fiches, listes, avancement de lecture) n'écrivent pas dans les fichiers et restent possibles.
- **Sortie d'extraction séparée.** Les pages extraites vont dans un volume en lecture et écriture distinct, jamais dans la bibliothèque.
- **Un répertoire par rôle** : données (`/data`), bibliothèque(s) (`/bd`, éventuellement plusieurs), extraction (`/extraction`), scripts (`/scripts`).
- **Sécurité des chemins** : toutes les racines sont déclarées par l'administrateur. Aucun chemin reçu du navigateur n'est utilisé tel quel (voir 2.6).
- **Correspondance de chemins.** Une base SQLite ou ComicRack venue de Windows contient des chemins `D:\Bibliotheque\...` ou `\\serveur\partage\...`. Prévoir un réglage de réécriture de préfixes (`COMICRUST_CORRESPONDANCES=D:\Bibliotheque=/bd`). `appliquer_relocalisations` et `path_key` existent déjà : à étudier pour éviter une migration à la main. Si la bibliothèque est recréée par un scan dans le conteneur, la question ne se pose pas.
- **NAS, mergerfs, NFS** : les notifications de fichiers (inotify) ne sont pas fiables sur ces montages. La surveillance de v0.3 se fait par scan périodique, pas par événements système.
- **Utilisateur** : processus non root ; `PUID` et `PGID` configurables (convention familière sur OpenMediaVault), ou `user:` dans le compose.

Variables d'environnement proposées (les deux premières existent déjà dans le cœur) :

| Variable | Rôle | Défaut |
|---|---|---|
| `PDFIUM_DYNAMIC_LIB_PATH` | Dossier de `libpdfium.so` | `/opt/pdfium/lib` (dans l'image) |
| `COMICRUST_PYTHON` | Interpréteur Python | `python3` |
| `COMICRUST_DATA` | Données, base, réglages, caches | `/data` |
| `COMICRUST_BIBLIOTHEQUES` | Racines de bibliothèque (liste) | `/bd` |
| `COMICRUST_ECRITURE_BIBLIOTHEQUE` | Autoriser l'écriture dans les fichiers | `0` |
| `COMICRUST_EXTRACTION` | Racine de sortie des extractions | `/extraction` |
| `COMICRUST_SCRIPTS` | Dossier des scripts | `/scripts` |
| `COMICRUST_SCRIPTS_ACTIFS` | Autoriser le lancement de scripts | `0` (v0.2 : modifiable) |
| `COMICRUST_ECOUTE` | Adresse d'écoute | `0.0.0.0:8080` |
| `COMICRUST_URL_PUBLIQUE` | URL vue par l'utilisateur (contrôle de `Host` et `Origin`, cookies) | obligatoire hors développement |
| `COMICRUST_MOT_DE_PASSE_HASH` ou `_FICHIER` | Empreinte du mot de passe (secret Docker) | obligatoire |
| `COMICRUST_PROXY_CONFIANCE` | Réseaux dont on croit `X-Forwarded-*` | vide |
| `COMICRUST_CORRESPONDANCES` | Réécriture de préfixes de chemins | vide |
| `COMICRUST_JOURNAL` | Niveau de journal (sortie standard) | `info` |
| `TZ`, `PUID`, `PGID` | Fuseau et utilisateur | selon l'hôte |

### 2.6 Sécurité minimale obligatoire avant toute exposition réseau

Rien de ceci n'est optionnel dès `docker-v0.1.0`.

1. **Authentification.** Aujourd'hui il n'y a aucune authentification, et le jeton du serveur MCP est même facultatif. Pour le MVP : un mot de passe unique, enregistré sous forme d'empreinte `argon2id` (nouvelle dépendance, de la famille RustCrypto ; `subtle` est déjà là pour la comparaison à temps constant). Le serveur **refuse de démarrer** sans mot de passe configuré ; un mode « sans authentification » n'existe que si l'écoute est sur loopback et si une variable explicite le demande.
2. **Session par cookie** `HttpOnly`, `Secure`, `SameSite=Strict`, jeton aléatoire long (`rand`, déjà présent), durée limitée avec renouvellement. Un cookie plutôt qu'un jeton en en-tête, parce que les `<img>` et `EventSource` n'envoient pas d'en-têtes personnalisés. Les jetons de session ne sont jamais écrits dans les journaux.
3. **Protection contre le CSRF et le DNS rebinding.** Contrôle de `Host` et d'`Origin` par rapport à `COMICRUST_URL_PUBLIQUE` (principe repris de `mcp/garde.rs`), `Content-Type: application/json` exigé sur les POST, en-tête personnalisé (`X-ComicRust`) exigé.
4. **Anti-force brute.** Limitation du nombre d'essais de connexion par adresse (en tenant compte de `X-Forwarded-For` uniquement si `COMICRUST_PROXY_CONFIANCE` le permet) et délai croissant.
5. **HTTPS par le proxy inverse.** Le conteneur ne gère pas TLS (pas de `rustls-pemfile` dans le lock, et le proxy le fait mieux). Le cookie `Secure` n'est posé que si l'URL publique est en `https`. La documentation donne un exemple de configuration de proxy (Nginx, Traefik ou Caddy selon le choix de Yoyo), avec le SSE sans tampon et des délais longs.
6. **Bac à sable de chemins.** Un composant central valide chaque argument « chemin » d'après les métadonnées du registre : canonicalisation, refus de `..`, suivi des liens symboliques vérifié, appartenance à une racine déclarée, mode lecture ou écriture. Commandes les plus sensibles : `ouvrir_fichier`, `ajouter_dossier`, `importer_cbl`, `exporter_cbl`, `exporter_theme`, `importer_theme`, `chercher_manquants`, `proposer_fichier`, `appliquer_relocalisations`, les écritures d'infos et de conversion, `lancer_transfert` (`ComicDb.xml`), et la nouvelle extraction.
7. **Limites.** Taille maximale du corps (1 Mo par défaut, comme le serveur MCP actuel), délais de lecture et d'écriture, nombre maximal de connexions, nombre maximal d'extractions et de scans simultanés, limite de taille d'une extraction.
8. **En-têtes de sécurité** : CSP stricte adaptée au web (`default-src 'self'`, `img-src 'self' data: blob:`, `connect-src 'self'`) à la place de celle de `tauri.conf.json`, `X-Content-Type-Options`, `Referrer-Policy: no-referrer`, `X-Frame-Options: DENY`.
9. **Scripts Python = exécution de code arbitraire.** Ils restent désactivés par défaut (`COMICRUST_SCRIPTS_ACTIFS=0`) jusqu'à v0.2. En v0.2 : processus non root, système de fichiers du conteneur en lecture seule sauf `/data` et `/tmp`, journal de chaque lancement, et recommandation de couper le réseau sortant du conteneur si les scripts n'en ont pas besoin. Le téléchargement de scripts depuis GitHub (`scripts_maj`) reste désactivé tant que Yoyo n'a pas tranché.
10. **Journalisation** : tentatives de connexion, échecs, commandes sensibles, jamais de mot de passe ni de jeton.
11. **Rien d'exposé en dehors de `/sante`** sans session valide, y compris les images et le SSE.

### 2.7 Image Docker, compose et CI

**Dockerfile multi-étapes** (`docker/Dockerfile`) :

1. *Front* : image Node, `npm ci` et `vite build --mode web` vers `dist-web`.
2. *PDFium* : récupération de `pdfium-linux-x64.tgz` du dépôt `bblanchon/pdfium-binaries` à la version `chromium/8111` (le `PDFIUM_TAG` déjà utilisé dans `ci.yml` et `release-tauri.yml`). Il faut une **source unique du numéro de version** (un fichier lu par les workflows et le Dockerfile), sinon les trois dérivent. Le cœur est lié à `pdfium_7881` : il faut garder le binaire et la feature alignés (commentaire de `comicrust-core/Cargo.toml`).
3. *Rust* : image `rust` sur la même base Debian que l'image finale (même glibc). Prérequis de compilation : compilateur C et C++ (`unrar-ng`, `rusqlite` en mode `bundled`, `zip` avec ses codecs), pas de webkit. Cache de dépendances (`cargo-chef` ou cache de montage BuildKit). Profil `release`, avec `debug = "line-tables-only"` et `split-debuginfo` déjà configurés : en Linux, les symboles séparés ne sont pas conservés dans l'image.
4. *Exécution* : `debian:bookworm-slim` (ou la version stable en cours), paquets `python3`, `ca-certificates`, `tini`, `tzdata`, `libgcc`. Copie du binaire, de `libpdfium.so`, du paquet web, des scripts d'exemple (`scripts-exemples/`) et des licences (`licences/`, GPL-2.0-or-later : la licence de PDFium doit être jointe, comme dans le zip Windows). Utilisateur non root, `HEALTHCHECK` sur `/sante`, `ENTRYPOINT` via `tini`, `VOLUME /data`.
5. Plateformes : `linux/amd64` d'abord ; `linux/arm64` en option plus tard (PDFium existe pour arm64, mais l'ARM triple le temps de compilation).

**docker-compose.yml d'exemple** (à valider en recette, illustratif) :

```
services:
  comicrust:
    image: ghcr.io/imtheyoyo/comicrust:latest   # ou build: . en v0.1.0
    container_name: comicrust
    restart: unless-stopped
    user: "1000:1000"
    ports: ["8080:8080"]            # ou aucun port, si le proxy est sur le même réseau Docker
    environment:
      TZ: Europe/Paris
      COMICRUST_URL_PUBLIQUE: https://bd.exemple.fr
      COMICRUST_MOT_DE_PASSE_FICHIER: /run/secrets/comicrust_mdp
    volumes:
      - /srv/docker/comicrust/data:/data
      - /srv/bd:/bd:ro
      - /srv/docker/comicrust/extraction:/extraction
    secrets: [comicrust_mdp]
    read_only: true
    tmpfs: [/tmp]
    security_opt: ["no-new-privileges:true"]
secrets:
  comicrust_mdp:
    file: ./comicrust_mdp.txt
```

Ce compose doit aussi tourner depuis une pile Portainer (variables, secrets en fichier). Le dossier de données conseillé est sous `/srv/docker/comicrust/`, comme les autres conteneurs du serveur.

**Intégration continue**

- `.github/workflows/ci.yml` : ajouter la compilation de `comicrust-web` et un test de bout en bout minimal (démarrage du serveur sur un petit jeu d'échantillons, connexion, liste des livres, une page, SSE). Le job Ubuntu a déjà PDFium et Python.
- `.github/workflows/release-docker.yml` (nouveau, déclenché par le tag `docker-v*`) : construction avec Buildx, cache GitHub Actions, publication dans **GHCR** (`ghcr.io/imtheyoyo/comicrust`) avec les étiquettes `X.Y.Z`, `X.Y` et `latest`, provenance et SBOM, analyse des vulnérabilités (Trivy) sans bloquer au début. Il faut mêmes contrôles de pré-publication que `release-tauri.yml` : présence de `recette/docker-vX.Y.Z.md` et de la section du `CHANGELOG.md`. Droits `packages: write` pour `GITHUB_TOKEN` ; le paquet GHCR est à rendre public (ou privé) par Yoyo.
- `cargo deny` : ajouter la cible `x86_64-unknown-linux-gnu` pour `comicrust-web` (déjà dans `targets`) et vérifier les licences d'`axum` et d'`argon2` (MIT ou Apache-2.0, compatibles GPL-2.0-or-later pour Apache-2.0 avec réserve : à confirmer par `cargo deny`).
- Dependabot : ajouter l'écosystème `docker` pour l'image de base.

## 3. Découpage en versions

Chaque version liste son contenu, sa taille, les fichiers principaux et sa recette manuelle (identifiants provisoires). Une version n'est démarrée que lorsque la précédente est validée GO, selon la règle de `CLAUDE.md`.

### Version A : `tauri-v1.0.22`, extraction de pages vers un dossier (taille S, 2 à 3 jours)

C'est la fonction demandée par Yoyo. Elle est livrée d'abord sur Windows, parce qu'elle sera ensuite une commande du registre (donc écrite dès le début dans le style neutre : sans `AppHandle`, avec un `Emetteur`).

Comportement proposé :

- Sélection de pages dans l'onglet Pages de l'édition (miniatures existantes) et dans le lecteur (page courante, ou plage). Boutons « Extraire les pages sélectionnées… » et « Extraire tout le livre… ».
- Choix du dossier de destination (dialogue natif sous Windows, explorateur serveur en Docker). Sous-dossier proposé au nom du livre (nettoyé).
- Options : images **d'origine** (octets du fichier, sans réencodage, nom d'origine conservé) ou **converties** (JPEG, PNG, WebP), numérotation `001`, `002`... pour garder l'ordre, prise en compte (ou non) de l'ordre et des rotations de l'onglet Pages, inclusion ou non des pages marquées supprimées.
- **Jamais d'écrasement** : un fichier existant reçoit un suffixe (`-2`), ou l'opération s'arrête selon le choix. Le renommage sans remplacement existe déjà dans `edit/files.rs`.
- Noms de fichiers assainis : séparateurs, noms réservés de Windows (`CON`, `NUL`...), longueur de chemin, caractères interdits. Aucun nom d'entrée d'archive n'est jamais utilisé comme chemin (risque de type « zip slip »).
- Opération en arrière-plan avec progression par `edition-progression` et bilan par `edition-terminee`, annulation par `annuler_operation` : le mécanisme de `Edition` (lancement en fond, `SortieFond`) est réutilisé.
- Bilan : nombre de pages écrites, ignorées, en erreur, dossier de sortie, bouton pour l'ouvrir (Windows seulement).

Fichiers concernés :

- `crates/comicrust-core/src/pages.rs` (ou nouveau module d'extraction) pour la lecture des pages d'origine par `read_page` ; le lecteur sait déjà le faire (`lecteur.rs:391`).
- `crates/comicrust-tauri/src/pages_livre.rs` (opération et options), `edition.rs` (nouvelle méthode `lancer_extraction_pages` sur le modèle de `lancer_ecriture_infos`), `app.rs` (commande), `commandes.txt`, `capabilities/default.json`, `permissions/` (cohérence vérifiée par `tests_permissions.rs`).
- Front : `frontend/src/lib/api.ts`, composants de l'onglet Pages et du lecteur, `simulePages.ts` (mode simulé), `docs/tauri/ipc-pages.md` (contrat).
- Tests : cas des noms hostiles, sans écrasement, pages doubles, livres PDF, rotation, annulation, dossier en lecture seule.

Recette (principales vérifications) : E-01 extraction d'un CBZ complet vers un dossier vide, pages et ordre corrects ; E-02 sélection partielle ; E-03 formats d'origine inchangés (comparaison d'empreintes) ; E-04 conversion en JPEG et en PNG ; E-05 relancer dans le même dossier, aucun écrasement ; E-06 noms réservés Windows et caractères interdits ; E-07 CBR, 7z, PDF et EPUB ; E-08 annulation en cours ; E-09 dossier inaccessible ou disque plein, message lisible ; E-10 gros livre sur le NAS, interface non figée ; E-11 non-régression de l'onglet Pages et du lecteur.

### Version B : `tauri-v1.1.0`, couche de commandes neutre (taille M, 6 à 8 jours)

Refactor sans changement visible pour l'utilisateur Windows. C'est la version la plus risquée en régression, d'où sa livraison séparée et sa recette de non-régression complète.

Contenu :

- Module `crates/comicrust-tauri/src/commandes/` : les 144 commandes déplacées dans des fonctions neutres, regroupées par famille (thèmes, bibliothèque, scan, lecteur, pages, édition, listes, manquants, transfert, scripts, maj, diagnostic, fenêtre).
- `Services` et `Emetteur` ; un seul code de branchement des événements (`pour_le_front`).
- Génération des enveloppes Tauri à partir du registre ; `app.rs` ne garde que la construction de la fenêtre, les protocoles, l'instance unique et la mise à jour (environ 600 lignes de moins).
- Registre avec métadonnées (famille, écriture, chemins).
- Tests : conformité registre et `commandes.txt` (étend `tests_permissions.rs`), tests d'appel du registre sans Tauri, ce qui permet pour la première fois de tester l'IPC sans fenêtre.
- Remplacement de `cfg!(windows)` dans `lecteur::url_base` par un paramètre de service ; `COMICRUST_DATA` dans `portable.rs` ; `ConfigScripts` avec dossier configurable.

Fichiers : `app.rs`, `cmd_*.rs` (tous), `lib.rs`, `portable.rs`, `lecteur.rs`, `scripts.rs`, `commandes.txt`, `tests_permissions.rs`, nouveau dossier `commandes/`.

Recette : R-01 parcours complet de `recette/tauri-v1.0.21.md` (non-régression intégrale) ; R-02 toutes les familles d'événements arrivent (scan, édition, transfert, scripts) ; R-03 couvertures et pages affichées ; R-04 démarrage et fermeture (scripts, lecteur, surveillance) ; R-05 mise à jour intégrée (installation, redémarrage) ; R-06 mémoire et performances inchangées (`docs/tauri/performances.md`) ; R-07 pilotage MCP toujours fonctionnel.

#### État de la version B

Couche neutre faite (branche `tauri2-web`, avant la publication de `tauri-v1.1.0`) :

- registre `commandes/` : toutes les commandes sauf cinq y sont, avec `Services`, `Emetteur` et la macro `commande!` ;
- adresses d'images : `urls::BaseUrlImages`, portée par `Biblio` (couvertures) et reprise par `Lecteur` (pages) ; défaut = comportement historique (`http://<protocole>.localhost` sous Windows, `<protocole>://localhost` ailleurs), `BaseUrlImages::http(...)` pour le serveur web ;
- `COMICRUST_DATA` impose le dossier de données (absolu, prioritaire sur le mode portable ; `portable::choisir_data`, fonction pure testée) ;
- `ConfigScripts::portable_avec` choisit le dossier des scripts (`None` = `scripts\` à côté de l'exécutable) ; `ConfigScripts::depuis_environnement` lit `COMICRUST_SCRIPTS` pour le serveur ;
- `Services::assembler` est prêt pour le serveur web ; `app.rs` garde son propre câblage (risque de dérive noté dans `docs/tauri/permissions.md`).

Commandes **Tauri seul** (liste et raisons dans `commandes/tauri_seul.txt`, vérifiées par `tests_registre`) :

| Commande | Raison |
|---|---|
| `maj_redemarrer` | ferme l'application (`AppHandle::exit`) |
| `maj_regler` | lit la requête brute (`tauri::ipc::Request`) |
| `definir_titre_fenetre` | fenêtre native |
| `lancement_initial` | état de lancement de la fenêtre principale |
| `fichiers_transmis` | file des fichiers transmis par les lancements suivants |

Le serveur web ne les expose pas : le front les masque ou les ignore en mode web (version C).

### Version C : `docker-v0.1.0`, MVP « un utilisateur derrière proxy » (taille L, 10 à 14 jours)

Périmètre minimal utilisable : se connecter, voir la bibliothèque, lire un livre, extraire des pages.

Contenu fonctionnel actif (le reste répond « disponible dans une version suivante » par le registre) :

- Connexion par mot de passe unique, session par cookie, déconnexion.
- Premier démarrage guidé : base SQLite créée dans `/data`, ajout d'un dossier de bibliothèque parmi les racines déclarées, **scan manuel** (bouton existant, `lancer_scan`, progression par SSE ; sans lui la bibliothèque serait vide).
- Bibliothèque : liste, piles, détail, tri, recherche, couvertures, dossiers, thèmes (`lister_themes`, `charger_theme`, importer et exporter par téléchargement), préférences d'affichage.
- Lecteur complet : ouverture, pages (`/api/page`), avancement et marquage de lecture, récents.
- Onglet Pages et **extraction de pages** vers `/extraction` (explorateur serveur limité à cette racine, plus téléchargement en ZIP si Yoyo le valide).
- Listes en lecture seule (arbre, livres d'une liste), jauges. L'édition des fiches dans la base est autorisée, mais pas l'écriture dans les fichiers (`COMICRUST_ECRITURE_BIBLIOTHEQUE=0`).

Contenu technique :

- Crate `crates/comicrust-web` (axum, SSE, statiques, limites, journal), module d'authentification (`argon2`, sessions, limitation d'essais), bac à sable de chemins, `lister_repertoire`.
- Front : mode web de `appeler` et `ecouter`, `NavigateurServeur.svelte`, page de connexion, masquage des fonctions absentes, build `dist-web`.
- Docker : `docker/Dockerfile`, `docker/docker-compose.yml`, `.dockerignore`, `docs/docker/README.md` (installation, variables, proxy, sauvegarde de `/data`).
- Verrou d'instance par `flock`.

Fichiers : `crates/comicrust-web/` (nouveau), `commandes/` (ajout de `lister_repertoire`, `capacites`, `connexion`), `portable.rs`, `lecteur.rs`, `biblio.rs`, `frontend/src/lib/api.ts`, `dialogue.ts`, `fenetre.ts`, `frontend/src/components/NavigateurServeur.svelte`, `frontend/vite.config.ts`, `Cargo.toml` (workspace), `deny.toml`.

Recette : D-01 `docker compose up` sur le serveur, démarrage et état de santé ; D-02 refus de démarrer sans mot de passe ; D-03 connexion, mauvais mot de passe, verrouillage après plusieurs essais ; D-04 accès sans session refusé (API, images, SSE) ; D-05 premier démarrage, ajout du dossier, scan de la vraie bibliothèque (temps comparé à Windows) ; D-06 liste, tri, recherche, couvertures ; D-07 lecture d'un CBZ, CBR, PDF, EPUB, avancement conservé après rechargement et redémarrage du conteneur ; D-08 extraction vers `/extraction` : fichiers présents sur l'hôte avec les bons droits ; D-09 tentative d'accès hors des racines (`../`, lien symbolique, chemin absolu) refusée ; D-10 écriture dans la bibliothèque refusée (montage `:ro`) avec message clair ; D-11 derrière le proxy inverse en HTTPS : cookie `Secure`, SSE sans coupure, WebSocket non requis ; D-12 `Host` ou `Origin` incorrect refusé ; D-13 deux conteneurs sur le même `/data` : le second refuse ; D-14 `docker compose down` puis `up` : aucune perte ; D-15 consommation de mémoire sur la bibliothèque de Yoyo (environ 5 000 livres) ; D-16 fonctions non disponibles bien masquées (pas d'erreur 501 visible).

### Version D : `docker-v0.1.1`, CI et publication GHCR (taille S, 1 à 2 jours)

- `.github/workflows/release-docker.yml`, source unique de `PDFIUM_TAG`, étiquettes, provenance, SBOM, analyse Trivy, vérification de `recette/docker-v*.md` et du `CHANGELOG.md`.
- Compose avec `image: ghcr.io/imtheyoyo/comicrust:<version>`, procédure de mise à jour (`docker compose pull`) et de retour arrière par version figée.
- Mise à jour de `CLAUDE.md` et de `docs/methode-release-github.md` pour les tags `docker-v*`.

Recette : G-01 publication d'un tag de test, image visible dans GHCR ; G-02 tirage anonyme (ou avec jeton) depuis le serveur, démarrage de l'image publiée ; G-03 mise à jour vers une version suivante sans perte de données ; G-04 retour arrière ; G-05 l'image ne contient ni secret ni outil de compilation (taille et contenu inspectés).

### Version E : `docker-v0.2.0`, scripts Python (taille M, 4 à 6 jours)

- Activation de la famille `scripts_*` et `script_*` (lancement, aperçu, application, réponses aux formulaires, vignettes, arrêt, réglages, dossiers vides).
- Dossier `/scripts` monté, scripts d'exemple copiés au premier démarrage, `COMICRUST_SCRIPTS_ACTIFS=1` explicite.
- Durcissement : processus non root, `read_only`, journal de chaque lancement, délai maximal, arrêt propre à la fermeture du conteneur (`Scripts::fermer`, attente de 8 s : régler `stop_grace_period` du compose).
- Hôte de scripts : `ouvrir_url` et `copier_texte` neutralisés (le navigateur ouvre les liens), formulaires et listes de choix par SSE et POST.
- Décision sur `scripts_maj_*` (voir 6).

Fichiers : `scripts.rs`, `scripts/hote.rs`, `scripts/apercu.rs`, `scripts/formulaires.rs`, `commandes/scripts.rs`, composants de scripts, `docker/Dockerfile` (python3), documentation.

Recette : S-01 Python trouvé dans l'image ; S-02 lancer un script d'exemple, journal et progression ; S-03 formulaire et choix interactifs ; S-04 aperçu puis application des modifications (base uniquement, écriture fichiers interdite) ; S-05 arrêt d'un script ; S-06 script qui tente de sortir de `/data` ou de la bibliothèque (refusé) ; S-07 arrêt du conteneur pendant un script ; S-08 automatismes `Startup` et `BookOpened`.

### Version F : `docker-v0.3.0`, scan automatique, surveillance, livres manquants (taille M, 4 à 6 jours)

- Planification du scan (`lancer_scan_auto`, réglages d'analyse) avec un minuteur côté serveur (plus de dépendance à une fenêtre ouverte), reprise après redémarrage, un seul scan à la fois.
- Surveillance de la base (`Surveillance`, sondage toutes les 5 secondes, état en ligne ou hors ligne par `base-etat`), utile surtout pour les bases partagées.
- Livres manquants : vérification, recherche dans un dossier (limité aux racines), relocalisation, retrait.
- Automatismes de scripts `NewBooks` liés au scan.
- Détection des changements par parcours périodique (compatible mergerfs et NFS), pas par inotify.

Fichiers : `biblio.rs`, `biblio_surveillance.rs`, `surveillance.rs`, `manquants.rs`, `commandes/scan.rs`, `commandes/manquants.rs`, `commandes/`, `crates/comicrust-web` (tâches de fond, arrêt propre).

Recette : V-01 scan planifié se déclenche sans navigateur ouvert ; V-02 ajout de livres, apparition après le scan ; V-03 retrait d'un fichier, livre marqué manquant ; V-04 relocalisation ; V-05 scan interrompu par un redémarrage, reprise propre ; V-06 temps de scan sur la bibliothèque complète ; V-07 un seul scan simultané ; V-08 événements reçus après reconnexion du navigateur.

### Version G : `docker-v0.4.0`, MySQL (taille M, 4 à 6 jours)

- Connexion à une base MySQL de ComicRust ou de ComicRack (`connexion.rs`, `configurer_mysql`, `test_connexion_mysql`), mode ComicRack, transfert ComicRack vers ComicRust (`lancer_transfert`, `ComicDb.xml` déposé dans une racine autorisée).
- **Secrets** : hors Windows, `secret.rs` ne conserve pas le mot de passe. Proposition : lecture du mot de passe depuis une variable ou un secret Docker (`COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER`), et chiffrement au repos par une clé fournie en secret. Le mot de passe ne revient jamais au navigateur (règle actuelle conservée) ; les messages d'erreur le masquent (`masquer`).
- Réseau : le service MySQL est joint par le réseau Docker ; la documentation propose une pile compose avec MySQL.
- Surveillance des modifications d'une base partagée (`Watcher` ou `StoreWatcher`).

Fichiers : `connexion.rs`, `transfert.rs`, `comicrust-core/src/secret.rs`, `comicrust-core/src/db.rs` et `store.rs`, `commandes/`, composants MySQL et transfert, documentation.

Recette : M-01 connexion à la base MySQL de ComicRack existante ; M-02 base de ComicRust sur MySQL ; M-03 mot de passe jamais visible (réglages, journaux, réponses) ; M-04 redémarrage du conteneur, connexion rétablie sans ressaisie ; M-05 transfert complet d'une bibliothèque (comparer aux chiffres de la v0.8.0 : 1 223 livres et 47 listes sur la base de test) ; M-06 modification faite dans ComicRack, vue dans ComicRust ; M-07 serveur MySQL arrêté, bascule hors ligne et reprise.

### Version H : `docker-v0.5.0`, authentification multi-utilisateur (taille L, 8 à 12 jours)

C'est la version qui change le modèle de données. Aujourd'hui l'avancement de lecture (`avancement.json`), les préférences de vue (`comicrust-tauri.json`), les réglages et les récents sont ceux d'**un seul utilisateur**. Deux approches :

- **Approche 1 (recommandée) : un profil par utilisateur.** Chaque utilisateur a son répertoire de données (`/data/utilisateurs/<id>/` : base SQLite, préférences, avancement, récents). Les fichiers de bibliothèque sont partagés en lecture seule. Cela réutilise presque tout le code existant (un jeu de `Services` par utilisateur actif, instancié à la connexion). Inconvénient : fiches, listes et notes ne sont pas partagées entre utilisateurs.
- **Approche 2 : une base commune avec des tables de surcouche par utilisateur** (avancement, lu ou non lu, listes personnelles). Plus juste fonctionnellement, mais ajoute un schéma et touche au cœur (`store`) ; incompatible avec une base ComicRack MySQL existante, qui est à un seul utilisateur.

Contenu : comptes (création, mot de passe, suppression), rôles (administrateur, lecteur), jetons d'invitation, sessions par utilisateur, SSE ciblé par utilisateur (les événements de scan restent globaux, ceux de scripts et d'édition sont par session), droits par racine de bibliothèque, journal d'audit, quotas d'extraction. Protection contre l'élévation de privilèges : un lecteur ne peut ni lancer de scripts, ni modifier les dossiers, ni écrire hors de son dossier d'extraction.

Fichiers : module d'authentification de `comicrust-web`, `portable.rs`, `reglages.rs`, `avancement.rs`, `biblio.rs`, `commandes/` (contexte utilisateur dans chaque appel), composants (administration des comptes), documentation.

Recette : U-01 création de deux comptes ; U-02 avancement de lecture indépendant ; U-03 un lecteur ne voit pas les commandes d'administration, et l'API les refuse ; U-04 isolation des extractions ; U-05 suppression d'un compte ; U-06 session révoquée, SSE coupé ; U-07 migration depuis le profil unique de la v0.4 (le compte administrateur reprend les données existantes) ; U-08 tentative d'usurpation (jeton d'un autre utilisateur, `id` de livre d'une racine interdite).

### Version I : `docker-v0.6.0`, parité (taille M à L, 6 à 10 jours)

- Édition avec écriture dans les fichiers (`ecrire_infos_fichiers`, `lancer_ecriture_infos`), conversion CBR vers CBZ, renommage et déplacement, derrière l'interrupteur `COMICRUST_ECRITURE_BIBLIOTHEQUE=1` et un montage en écriture.
- Téléversement de livres par glisser-déposer (remplace `ecouterDepots`), importation de `.cbl` par téléversement, exports par téléchargement.
- Diagnostic (`texte_diagnostic`, `infos_diagnostic`, `diagnostic_memoire` selon cgroups), page « À propos » adaptée (version de l'image).
- Journal d'erreurs du navigateur (`noter_erreur_js` vers le journal serveur).
- Option : serveur MCP en HTTP pour piloter l'application sans WebView2 (`mcp/` à réécrire sans CDP ; à ne faire que si Yoyo en a l'usage).
- Option : compatibilité OPDS pour des lecteurs tiers.
- Contrôle de parité à partir de `docs/tauri/audit-parite.md`.

Recette : P-01 écriture de `ComicInfo.xml` dans un CBZ ; P-02 conversion ; P-03 renommage selon un modèle ; P-04 téléversement d'un fichier et d'un dossier ; P-05 export `.cbl` ; P-06 diagnostic copiable sans secret ; P-07 liste de parité fonction par fonction.

## 4. Chronologie et dépendances

L'ordre A, B, C, D est strict. Les versions E à I dépendent de C et D, et peuvent se permuter. Voici les raisons d'ordre que je recommande :

- E (scripts) avant F (scan automatique), parce que les automatismes `NewBooks` ont besoin des scripts.
- G (MySQL) avant H (multi-utilisateur), parce que le choix du modèle de H dépend du fait que Yoyo garde ou non une base MySQL de ComicRack partagée.
- I en dernier : les écritures dans les fichiers sont la fonction la plus risquée pour une bibliothèque partagée.

Les agents IA se répartissent bien le travail sur ce projet (préférence de Yoyo) : un agent pour la couche de commandes et le registre (B), un pour le serveur et la sécurité (C), un pour le front web (C), un pour le Dockerfile et la CI (C et D), un relecteur sécurité transverse. B est la seule étape peu parallélisable (un seul fichier pivot, `app.rs`).

## 5. Risques

1. **Chemins arbitraires** (voir 2.6, point 6) : une seule commande oubliée dans les métadonnées suffit à ouvrir une lecture ou écriture arbitraire. Parades : liste explicite par commande, test qui échoue si une commande avec un argument de type chemin n'a pas de métadonnée, revue sécurité dédiée avant v0.1.0.
2. **Régression Windows pendant le refactor B.** Parades : version séparée, recette de non-régression intégrale, enveloppes générées (pas de réécriture à la main).
3. **Corruption des données par deux instances** sur le même `/data` : verrou `flock` ; sur NFS, `flock` peut ne pas protéger : conseiller un volume local.
4. **SQLite sur partage réseau** (NFS, SMB) : verrous peu fiables. Mettre `/data` sur disque local, pas sur le NAS.
5. **Performances** : le scan et la lecture d'archives sur un NAS lent ; les pools internes existent (`Biblio::pool`), mais la concurrence de plusieurs navigateurs est nouvelle. Limites et mesures en recette.
6. **Mémoire du conteneur** : le cache de pages et de couvertures sans limite de cgroup. Documenter une limite (`mem_limit`) et mesurer.
7. **Scripts** : exécution de code arbitraire dans le conteneur ; désactivés par défaut.
8. **Dépendances** : `unrar-ng` (compilation C++ et licence particulière de unrar : à confirmer dans `licences/`), `axum` et `argon2` nouveaux, avis RustSec déjà ignorés dans `deny.toml` (zip, quick-xml) à réexaminer pour un service exposé : un CBZ hostile peut déclencher les défauts de `quick-xml` (déni de service) ; ils étaient acceptables en local, ils le sont moins sur un réseau.
9. **Archives hostiles** (bombes de décompression) : plafonds de taille et de nombre d'entrées à ajouter côté serveur, surtout pour les extractions.
10. **Décodage HEIC** absent hors Windows (limite connue) ; formats AVIF et JXL en Rust pur disponibles.
11. **Compatibilité de la base** entre l'application Windows et la version Docker : une même base `comicrust.db` utilisée par les deux versions ; à tester, et à documenter (sauvegarde avant bascule).
12. **Dérive de PDFium** entre CI, release et Docker : source unique du numéro.
13. **Licence** : image distribuée contenant PDFium (BSD), `unrar` et des paquets Debian ; fichiers de licence à inclure.

## 6. Points à décider par Yoyo

1. **Nom et lieu de publication** : `ghcr.io/imtheyoyo/comicrust`, dépôt public ou privé, paquet public ou privé ?
2. **Proxy inverse** : lequel utilisez-vous (Nginx Proxy Manager, Traefik, Caddy, autre) ? Nom de domaine et certificat (Let's Encrypt) ? Exposition à Internet ou réseau local seulement ? Cela fixe le niveau d'exigence de sécurité (une exposition Internet justifie d'avancer l'authentification solide et la limitation d'essais, déjà en v0.1.0).
3. **Extraction** : sorties dans un volume dédié (recommandé) ou aussi un téléchargement ZIP depuis le navigateur ? Conversion de format souhaitée, ou images d'origine seulement ? Respect de l'ordre et des rotations de l'onglet Pages ?
4. **Mot de passe unique ou comptes** dès le départ ? Si plusieurs personnes (famille) doivent utiliser le serveur bientôt, la v0.5.0 peut être avancée. Pour le multi-utilisateur : profils séparés (approche 1) ou surcouche partagée (approche 2) ?
5. **Base de données du serveur** : repartir d'une base SQLite neuve dans Docker (recommandé pour v0.1.0), ou reprendre la base MySQL de ComicRack existante tout de suite (alors v0.4.0 devient prioritaire) ? Les chemins de la base actuelle sont-ils au format `Z:\...` ou `\\NAS\...` ?
6. **Bibliothèque en écriture** : toujours en lecture seule dans Docker (recommandé), ou prévoir un jour l'écriture de `ComicInfo.xml` et la conversion (v0.6.0) ?
7. **Scripts** : voulez-vous exécuter des scripts Python dans le conteneur, et lesquels (exemples livrés, Library Organizer) ? Faut-il laisser la mise à jour des scripts depuis GitHub (`scripts_maj`) ?
8. **Plateformes** : `linux/amd64` seulement, ou aussi `linux/arm64` (Raspberry Pi) ? Le serveur de Yoyo est de type Debian et OpenMediaVault.
9. **Utilisateur d'exécution** : `PUID` et `PGID` du compte propriétaire des volumes sur l'hôte (droits des fichiers extraits).
10. **Mises à jour** : étiquette `latest` et mise à jour automatique (Watchtower) acceptées, ou versions figées par tag ?
11. **MCP et pilotage par IA** : sans usage en Docker, mais vous aviez ce mode sous Windows ; à garder pour la v0.6.0 ou à abandonner pour Docker ?
12. **Désactivation** de la version Windows : aucune. Les deux cibles coexistent (`tauri-v*` et `docker-v*`), dans le même dépôt, avec le même cœur.
13. **Recette** : faut-il une page à cocher par version Docker comme pour Windows (`recette/outil/generer_page.py`) ? Je recommande oui.

## 7. Proposition de recette transversale (à chaque version Docker)

Lancer `docker compose up` sur le serveur de Yoyo avec la bibliothèque réelle montée en lecture seule ; contrôler l'état de santé ; vérifier qu'aucun port ni service n'est accessible sans session ; vérifier la consommation de mémoire et de processeur ; vérifier l'arrêt propre (`docker compose stop` en moins de 15 secondes) ; vérifier les sauvegardes (copie de `/data` à froid) ; relire le journal du conteneur pour détecter fuite d'information (chemins hôtes, jetons, mots de passe).

### Critical Files for Implementation

- le dépôt/crates/comicrust-tauri/src/app.rs
- le dépôt/crates/comicrust-tauri/commandes.txt
- le dépôt/frontend/src/lib/api.ts
- le dépôt/crates/comicrust-tauri/src/portable.rs
- le dépôt/crates/comicrust-tauri/src/lecteur.rs

## 8. Décisions de Yoyo du 22/12/2026

Réponses aux points de la section 6 :

1. **Réseau** : serveur en réseau local seulement, pas d'exposition sur Internet.
2. **Publication** : image sur GHCR, privée pour l'instant (le tirage demande donc un jeton sur le serveur).
3. **Base de données** : choix SQLite ou MySQL à la première configuration, comme sous Windows, avec possibilité de passer de l'une à l'autre ou de migrer définitivement.
4. **Comptes** : plusieurs comptes dès le départ, avec un **profil séparé par utilisateur** (approche 1 de la version H : un répertoire de données par utilisateur, bibliothèque partagée en lecture seule).
5. **Extraction** : écriture dans un volume dédié du serveur, relié à un dossier du NAS.
6. **Plateforme** : `linux/amd64` seulement.

Les autres points de la section 6 (proxy inverse, téléchargement ZIP, conversion de format, scripts, mises à jour, MCP, `PUID` et `PGID`, page à cocher) restent à confirmer avant la version C. Le proxy inverse devient facultatif, puisque le serveur reste sur le réseau local.

### Conséquences sur le découpage (proposition, à valider)

- La version H (comptes) est intégrée à la première version Docker : `docker-v0.1.0` gagne environ 8 à 12 jours.
- Le choix SQLite ou MySQL à la première configuration, la bascule et la migration (version G) sont avancés juste après la première version Docker, avant les scripts et le scan automatique.
- Ordre proposé : B (`tauri-v1.1.0`), C (`docker-v0.1.0` : comptes, SQLite, extraction, lecteur), D (publication GHCR privée), puis MySQL avec bascule et migration, puis scripts, scan automatique et surveillance, et enfin la parité.
- Question de conception à trancher avant la version MySQL : avec un profil séparé par utilisateur, en mode MySQL tous les comptes se connectent à la même base MySQL, et seuls l'avancement de lecture, les préférences et les récents restent propres à chaque profil.

### Maquettes de l'interface web (22/12/2026)

Trois maquettes de la bibliothèque web ont été présentées (artifact « ComicRust Docker : maquettes de l'interface web », planches A, B, C et écrans propres à Docker). Yoyo les retient **toutes les trois** :

- **A, Classique** : colonne de listes à gauche, barre d'outils, grille de couvertures, panneau de détails à droite (même organisation que la version Windows).
- **B, Étagères** : navigation en haut, accueil avec « Reprendre la lecture », « Ajoutés récemment » et séries.
- **C, Tableau dense et tâches** : barre d'icônes, tableau triable, panneau de fiche, encadré « Tâches du serveur » (extractions et scan en cours).

Conséquences de conception (proposition, à valider avec le découpage) :

- Ce sont trois **dispositions** de l'interface, pas seulement trois feuilles de couleurs : un thème CSS ne peut pas changer la structure de la page. Chaque compte choisit sa disposition dans ses préférences (stockée dans son profil), et la couleur reste réglée par les thèmes CSS existants, qui s'appliquent aux trois dispositions.
- Les trois dispositions partagent les mêmes composants (grille, tableau, lecteur, fiche, tâches) et les mêmes commandes. Seul l'agencement change.
- Cela ajoute environ 6 à 10 jours à la version `docker-v0.1.0`. Si besoin, la disposition A sort la première, B et C suivent dans `docker-v0.1.1` et `docker-v0.2.0`.
- Les écrans propres à Docker (connexion, première configuration SQLite ou MySQL, administration des comptes) sont communs aux trois dispositions.

### Décisions pour `docker-v0.1.0` (Yoyo, 22/12/2026)

- **Publication** : image publique sur GHCR (remplace le point 2 ci-dessus : le dépôt est public, et une image publiée par
  GitHub Actions reprend par défaut sa visibilité).
- **Proxy inverse** : aucun, HTTP direct sur le réseau local. Le cookie `Secure` n'est posé que si l'URL publique est en https.
- **Extraction** : volume dédié seulement, images d'origine sans conversion, ordre et rotations de l'onglet Pages respectés.
- **Scripts Python** : plus tard (`COMICRUST_SCRIPTS_ACTIFS=0`).
- **Mises à jour** : versions figées par étiquette, changée dans le compose après validation de la recette.
- **MCP** : dès la version 0.1.0 (voir `docs/docker/API.md`, section 9).
- **Utilisateur d'exécution** : `PUID` et `PGID` saisis dans le compose (`user: "${PUID}:${PGID}"`), sans script d'entrée.
- **Recette** : une page à cocher par version Docker, comme pour Windows.

Autres valeurs de cette version (proposées, non demandées à Yoyo) : serveur web axum, comptes avec profil séparé et
SQLite, première configuration, scan manuel, lecteur, extraction, disposition A ; bibliothèque en lecture seule.
Dispositions B et C, MySQL, scripts, scan automatique et surveillance viennent ensuite.
L'API de référence est `docs/docker/API.md`.

### Version corrective `docker-v0.1.1`

Suite à la recette de la 0.1.0 (remarque C-04 : données copiées dans chaque profil). Les évolutions prévues pour la 0.1.1
dans les sections précédentes (dispositions B et C, notamment) sont reportées.

- **Couvertures** : un cache commun, `/data/commun/couvertures`. Le droit de voir un livre reste vérifié dans le profil du
  compte, avant toute lecture du cache. La clé est calculée par le serveur sur le fichier réel et le rang de l'image, jamais
  sur une valeur choisie par un compte : une fiche modifiée ne change que l'entrée demandée, pas son contenu. Un même fichier
  demandé plusieurs fois en même temps n'est lu qu'une fois.
- **Thèmes livrés** : servis par le programme. Le profil ne contient que les thèmes importés ou modifiés.
- **Migration** : à chaque démarrage, le serveur retire des profils les anciennes couvertures, les copies non modifiées des
  thèmes livrés et le dossier vide `scripts-desactives`. Tout élément inattendu est laissé et aucun lien n'est suivi.
  Les profils des comptes supprimés (`/data/profils-supprimes`) ne sont pas touchés.
- **Compatibilité** : bases et réglages gardent leur format ; la 0.1.0 relit les données de la 0.1.1.
- **Nom et version** des rapports fournis par le programme hôte (`comicrust_tauri::hote`) ; sans hôte déclaré, les textes de
  l'application Windows sont inchangés.

### `docker-v0.2.0` : dossiers partagés par compte (Yoyo, 24/12/2026)

Demande : seul le compte principal a accès à tous les dossiers ; à la création d'un autre compte, on choisit les dossiers ou
sous-dossiers qui lui sont partagés. Contrat : `docs/docker/API.md`, section 10.

Choix faits pour appliquer cette règle : tout compte administrateur voit tout (il peut de toute façon changer les droits) ; les
comptes non administrateurs existants repartent sans accès jusqu'au choix de l'administrateur, sans perte de données ; chacun a
son propre sous-dossier d'extraction, pour qu'une page extraite d'un dossier réservé ne soit pas lisible par les autres.

Cette version passe avant MySQL : avec une base commune, le filtrage par dossier doit déjà exister.

### `docker-v0.3.0` : extraction par livre, mobile et tablette, MySQL (Yoyo, 24/12/2026)

**Extraction.** Les pages vont dans un sous-dossier au nom du livre (nom du fichier sans extension, nettoyé), sous le dossier
choisi. Une nouvelle extraction du même livre va dans le même dossier, sans rien écraser. L'application Windows ne change pas.

**Mobile et tablette.** Une disposition adaptée s'applique d'elle-même sur téléphone et tablette, avec un choix manuel retenu par
appareil (automatique, ordinateur, tablette, téléphone). Les couleurs restent celles du thème CSS. Téléphone : navigation en bas,
grille de 2 ou 3 colonnes, fiche en plein écran. Tablette : listes dans un panneau repliable, grille plus large. Lecteur :
glisser pour changer de page, pincer pour zoomer, toucher le centre pour afficher les commandes.

**MySQL.** Comme sous Windows : base SQLite ou MySQL au choix à la première configuration, passage de l'une à l'autre, migration
définitive. Principes retenus :

- La connexion MySQL est un réglage du serveur, réservé aux administrateurs. Le mot de passe n'est jamais renvoyé au navigateur,
  ni écrit dans un journal, une erreur, un rapport ou une réponse MCP.
- En mode MySQL, les comptes partagent les livres, les fiches et les listes ; l'avancement de lecture, les préférences et les
  fichiers récents restent propres à chaque compte.
- Les dossiers partagés (0.2.0) s'appliquent à la base commune : un compte ne voit que les livres et les contenus de listes de ses
  dossiers. Un compte non administrateur consulte les données communes sans les modifier : une modification faite sans voir les
  livres masqués pourrait abîmer les listes des autres. Il peut garder une base SQLite personnelle s'il veut ses propres listes.
- Une base écrite par ComicRack contient des chemins Windows (`Z:\...`, `\\serveur\partage\...`) : une table de correspondance,
  réglée par l'administrateur, les relie aux dossiers du conteneur, sans modifier la base.
- Aucune écriture dans une base ComicRack sans choix explicite « Lecture et écriture », comme sous Windows.
- Une migration copie, vérifie, puis bascule ; la base d'origine n'est jamais modifiée ni supprimée.

Précision de Yoyo (24/12/2026) : la version Docker utilisera la base MySQL **de ComicRack** existante, dont les chemins sont en UNC
(`\\SERVEUR\partage\...`). C'est l'étape 1. La base MySQL de ComicRust et la migration définitive forment l'étape 2. Contrat : `API.md`,
section 11.

**Découpage de MySQL.** Un fichier n'a qu'un responsable à la fois. `S` : `crates/comicrust-tauri/src`, `C` : `crates/comicrust-core/src`,
`W` : `crates/comicrust-web/src`.

| Lot | Contenu | Fichiers | Après |
|---|---|---|---|
| 1A cœur | cadre de `DbConfig` (lecture seule, correspondances), conversion, casse et accents, écriture inverse | `C/db/*`, `C/chemins.rs` (nouveau), `C/lib.rs`, `Cargo.toml` du cœur | |
| 1B services | source commune, avancement par compte, états des livres, listes conservées, veille et réveil du sondage | `S/biblio*.rs`, `S/surveillance.rs`, `S/lecteur.rs`, `S/lecture_etat.rs`, `S/lecture_compte.rs` (nouveau), `S/historique_fiches.rs`, `S/listes.rs`, `S/manquants.rs`, `S/edition.rs`, `S/diagnostic.rs`, `S/commandes/services.rs` | 1A |
| 1C serveur | réglage, secret, `base_*`, droits, statuts, MCP, remplacement des profils | `W/base_commune/` (nouveau), `W/config.rs`, `W/commandes.rs`, `W/profils.rs`, `W/http.rs`, `W/mcp.rs`, `crates/comicrust-web/tests/mysql.rs` (nouveau), `deny.toml` | signatures de 1A et 1B |
| 1D interface | réglage, correspondances, choix de la source, états, boutons masqués, mode simulé | `frontend/src/components/web/`, `lib/web/`, `lib/api.ts`, `FormulaireMysql.svelte`, `PremierDemarrage.svelte`, `BandeauBase.svelte`, `simuleBase.ts` | contrat seul |
| 1E livraison | compose, installation, recette, notes de version, CI | `docker/`, `docs/docker/INSTALLATION.md`, `recette/`, `CHANGELOG.md`, `.github/workflows/ci.yml` | contrat seul |
| 1F relecture | sécurité : fuites, périmètre, lecture seule | aucun | 1A à 1E |
| 2A cœur | cadre dans `Store`, copie, empreintes, verrou | `C/store/*`, `C/store/copie.rs` (nouveau) | étape 1 |
| 2B serveur | `cible: "autonome"`, analyse commune, `migration_*` | `W/migration_base.rs` (nouveau), `W/base_commune/`, `W/commandes.rs`, `S/biblio.rs` | 2A |
| 2C interface | assistant de migration | `frontend/src/components/web/` | contrat seul |

1A fixe d'abord les signatures (cadre, table de correspondance), puis 1B et 1C avancent ensemble ; 1D et 1E peuvent partir tout de suite.

#### Décisions de Yoyo pour MySQL (24/12/2026)

- Base utilisée : la base MySQL de ComicRack existante, chemins UNC.
- Avancement lu dans Docker : jamais reporté dans la base ComicRack, qui reste en lecture seule.
- Listes ComicRack : lues dans une copie de `ComicDb.xml` déposée sur le NAS. L'interface affiche la date de cette copie et la
  relit d'elle-même quand le fichier est remplacé.
- Mot de passe : fichier secret Docker présenté en premier dans la notice ; la saisie dans l'interface reste possible.
- Contenu : les deux étapes sortent dans la `docker-v0.3.0`, base MySQL de ComicRust et migration comprises.

### `docker-v0.4.0` : dispositions B et C, scripts Python, trois corrections (Yoyo, 25/12/2026)

**Corrections issues de la recette de la 0.3.0.**

- Téléphone : de 2 à 5 colonnes de couvertures (3 au plus auparavant).
- Bilan des listes d'un compte limité : le nombre de ComicRack n'est pas connu de ce compte ; ne plus l'afficher comme `0`, ni signaler un écart.
- Fichier secret déclaré : l'ancien mot de passe MySQL chiffré est retiré de `/data` au démarrage, dès que le fichier est lisible et
  déclaré pour le même serveur. Le reste du réglage ne change pas.

**Dispositions.** Chaque compte choisit A (classique), B (étagères) ou C (tableau dense et tâches), sur ordinateur. Mêmes composants, mêmes
commandes, mêmes thèmes de couleurs. Téléphone et tablette gardent leur disposition. A reste le choix par défaut. Le paquet Windows ne change pas.

**Décisions de Yoyo pour les scripts (25/12/2026).**

- Lancement et réglage réservés aux **administrateurs**.
- Écriture dans les **fichiers des livres** par les scripts (Library Organizer, conversion WebP) : possible, désactivée par défaut, à activer
  dans le compose, avec `/bd` monté en écriture.
- **Fiches de la base ComicRack** : écriture possible sur choix explicite d'un administrateur, avec un utilisateur MySQL qui en a le droit.
- Scripts disponibles : ceux qui sont **fournis** avec l'image et ceux que Yoyo **dépose dans un dossier du serveur**, jamais envoyés par le
  navigateur.

**Choix faits pour appliquer ces décisions.**

- `COMICRUST_SCRIPTS_ACTIFS=0` par défaut. Les scripts personnels sont dans `/scripts`, monté en lecture seule ; les scripts fournis sont dans
  l'image et suivent sa version (pas de mise à jour depuis GitHub).
- Un script tourne sous le même utilisateur que le serveur. Sans protection, il pourrait lire `/data` (comptes, clé, jetons) et le
  fichier secret MySQL. Il est donc enfermé par **Landlock** : lecture de Python, des scripts et de la bibliothèque ; écriture dans un
  dossier de travail propre au compte, et dans la bibliothèque seulement si elle est ouverte en écriture. Environnement vidé des variables du
  serveur. Noyau sans Landlock : lancement refusé avec un message clair, sauf variable explicite.
- Le réseau reste ouvert aux scripts (Bedetheque, Comic Vine) : la notice le dit.
- MCP ne lance et ne règle aucun script, et n'ouvre pas l'écriture.
- Automatismes (`Startup`, `NewBooks`, `BookOpened`, `BookClosed`) : hors de cette version.
- `COMICRUST_ECRITURE_BIBLIOTHEQUE=1` n'ouvre que les scripts : les commandes de fichiers de l'interface (écrire les infos, renommer,
  convertir) restent indisponibles.
- Écriture dans la base ComicRack : fiches seulement (`UPDATE` des champs modifiés, et chemin du fichier déplacé par un script). Jamais de création
  ou de changement de table, d'ajout ou de suppression de livre, ni d'écriture des listes. L'avancement lu dans Docker n'y est toujours
  jamais reporté. Une fiche changée entre-temps par ComicRack n'est pas écrasée. Comptes non administrateurs : lecture seule, comme avant.

**Découpage.**

| Lot | Contenu | Fichiers |
|---|---|---|
| 1 base | écriture des fiches ComicRack, retrait de l'ancien mot de passe, bilan des listes | cœur `db/`, `base_commune/`, services de fiches, `API.md` section 11 |
| 2 scripts | exécution, enfermement, droits, dossiers, écriture des fichiers, image | `scripts*`, cœur `scripting/`, `commandes.rs`, `http.rs`, `mcp.rs`, `docker/`, `API.md` section 12, `INSTALLATION.md` |
| 3 interface | dispositions B et C, 5 colonnes, écrans des scripts, choix de l'écriture ComicRack | `frontend/` |
| 4 relecture | sécurité et sûreté des données | aucun |

### Prochaine grande mise à jour, `docker-v0.5.0` (demandes de Yoyo, commencée le 25/12/2026)

- **Accueil « Étagères » (25/12/2026).** Poignée de redimensionnement entre les livres et le détail du livre, à la souris, au doigt et au clavier, comme dans
  « Livres » ; une seule largeur enregistrée pour toutes les pages.
- **Mise à jour des scripts fournis depuis GitHub (25/12/2026).** Un bouton dans « Gérer les scripts… », réservé aux administrateurs, comme dans
  l'application Windows. Aujourd'hui les scripts fournis suivent la version de l'image. Points à respecter :
  - vérification et installation seulement à la demande d'un administrateur, jamais automatiques, et refusées par MCP ;
  - scripts mis à jour rangés dans `/data/serveur`, hors de portée en écriture des scripts eux-mêmes ; l'image reste intacte ;
  - même contrôle d'intégrité que sous Windows (manifeste et empreintes), dépôt officiel seulement ;
  - la version la plus récente l'emporte entre l'image et la mise à jour, pour qu'une nouvelle image ne soit pas masquée par d'anciens fichiers ;
  - réglages gardés ; retour possible aux scripts de l'image.
- **Analyse périodique des dossiers (25/12/2026).** Les nouveaux livres apparaissent sans lancer le scan à la main.
  - Réglage par bibliothèque : chaque compte pour sa bibliothèque personnelle, un administrateur pour la bibliothèque commune de ComicRust.
    Sans objet pour la base de ComicRack, où c'est ComicRack qui ajoute les livres.
  - Jamais (par défaut), toutes les heures, toutes les 6 ou 12 heures, ou chaque jour à une heure choisie. Fonctionne sans page ouverte et
    après un redémarrage.
  - Même analyse que le bouton, un seul compte à la fois sur le serveur, sans gêner la lecture ; jamais pendant une migration, un script ou une autre analyse.
  - Disque absent ou dossier surveillé vide : l'analyse de ce dossier est sautée et signalée ; aucun livre n'y est marqué manquant.
  - Dernier passage, résultat et prochain passage visibles dans les réglages. Pas d'accès par MCP au réglage.
- **Traduction automatique des textes (25/12/2026).** Comme sous Windows : Résumé, Notes, Critique et Informations de numérisation écrits par les scripts,
  traduits en français (DeepL, Google, ou Google gratuit sans clé). Désactivée par défaut.
  - Réservée aux administrateurs, comme les scripts, et réglée par compte. Clés chiffrées comme les autres secrets du serveur, jamais renvoyées ni
    journalisées, hors de portée des scripts. Réglage refusé par MCP.

**Découpage de la 0.5.0**

| Lot | Contenu | Fichiers |
|---|---|---|
| 1 analyse | planification, garde-fous, état | `biblio.rs`, `scan`, `reglages.rs` (analyse), nouveau module du serveur, `API.md` section 13 |
| 2 scripts | mise à jour depuis GitHub, traduction, version, notice | `scripts_maj.rs`, `traduction.rs`, `scripts/`, `docker/`, `API.md` section 12, `INSTALLATION.md` |
| 3 interface | poignée de l'accueil, écrans des lots 1 et 2 | `frontend/` |
| 4 relecture | sécurité et sûreté des données | aucun |
