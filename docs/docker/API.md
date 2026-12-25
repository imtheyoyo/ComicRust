# Contrat de l'API web de ComicRust (version Docker)

Ce document fixe le contrat entre le serveur (`crates/comicrust-web`) et le front (`frontend`, mode « web »).
Il découle de `docs/docker/CONCEPTION.md` (sections 2.2, 2.3, 2.6 et 8). En cas de désaccord, ce fichier
fait foi pour la version `docker-v0.3.0` ; toute évolution se fait ici d'abord.

## 1. Principes

- Un seul binaire, `comicrust-web`, sert l'API JSON, les images, le flux d'événements et les fichiers statiques du front.
- Rien n'est accessible sans session, sauf `GET /sante`, `GET /api/etat-initial`, `POST /api/connexion`,
  `POST /api/premier-compte` (seulement tant qu'aucun compte n'existe) et les fichiers statiques du front.
- Tous les textes d'erreur sont en français, en `text/plain; charset=utf-8`, lisibles tels quels par le front.
- Les POST exigent `Content-Type: application/json` et l'en-tête `X-ComicRust: 1` (protection CSRF), en plus du
  contrôle de `Host` et d'`Origin`.
- Un compte = un profil : un dossier de données propre (`/data/profils/<nom aléatoire>/`, noté dans `comptes.json` et jamais réutilisé, base SQLite, préférences,
  récents, avancement de lecture, thèmes importés ou modifiés). Les fichiers de la bibliothèque sont en lecture seule ; un
  compte non administrateur ne voit que les dossiers qui lui sont partagés (section 10).

## 2. Authentification et session

| Appel | Corps | Réponse |
|---|---|---|
| `GET /api/etat-initial` | | `200 {"configure": bool, "version": "x.y.z"}` : `configure` vaut `false` tant qu'aucun compte n'existe |
| `POST /api/premier-compte` | `{"identifiant","motDePasse","codeInstallation"}` | `200 {"utilisateur":{"identifiant","admin":true}}` + cookie ; `403` code faux ou absent ; `409` si un compte existe déjà ; `429` trop d'essais |
| `POST /api/connexion` | `{"identifiant","motDePasse"}` | `200 {"utilisateur":{"identifiant","admin"}}` + cookie ; `401` identifiants faux ; `429` trop d'essais (en-tête `Retry-After`) |
| `POST /api/deconnexion` | `{}` | `204`, cookie supprimé |
| `GET /api/session` | | `200 {"utilisateur":{...},"capacites":{...}}` ou `401` |

Cookie : `comicrust_session`, `HttpOnly`, `SameSite=Strict`, `Path=/`, `Secure` seulement si l'URL publique est en https.
Mot de passe : 10 caractères au minimum, empreinte `argon2id`.

Code d'installation : tant qu'aucun compte n'existe, le serveur en tire un au hasard à chaque démarrage et l'affiche dans son
journal (`docker compose logs comicrust`). Il est exigé pour créer le premier compte (casse, espaces et tirets indifférents),
essais limités.

Changer un mot de passe, le sien ou celui d'un autre, ferme les autres sessions du compte et révoque ses jetons MCP.

Administration des comptes (réservée aux comptes `admin`, commandes ordinaires via `POST /api/cmd/<nom>`) :

- `comptes_lister` → `[{"identifiant","admin","cree","dossiers","dossiersAbsents"}]` (section 10)
- `compte_creer` `{"identifiant","motDePasse","admin","dossiers"}` → `null` (section 10)
- `compte_definir_dossiers` `{"identifiant","dossiers"}` → `null` (section 10)
- `compte_supprimer` `{"identifiant"}` → `null` (le dernier administrateur ne peut pas être supprimé)
- `compte_changer_mot_de_passe` `{"identifiant","motDePasse"}` → `null` (un compte peut changer le sien avec `ancienMotDePasse`)

## 3. Commandes

`POST /api/cmd/<nom>`, corps = objet JSON des arguments, **mêmes noms (camelCase) que les commandes Tauri**
(`commandes.txt`). Réponse `200` avec la valeur JSON renvoyée (`null` pour une commande sans résultat).

| Statut | Sens |
|---|---|
| `400` | arguments invalides ou erreur de validation (texte de l'erreur) |
| `401` | pas de session |
| `403` | chemin refusé par le bac à sable, écriture interdite, ou action réservée aux administrateurs |
| `404` | commande inconnue |
| `409` | analyse des dossiers ou autre opération en cours (réessayer après) ; fichier d'export déjà présent ; dossiers partagés du compte modifiés pendant la commande (recharger, puis réessayer) |
| `429` | trop de requêtes |
| `500` | erreur interne (texte de l'erreur de la commande) |
| `501` | commande présente dans `commandes.txt` mais pas disponible dans la version Docker : texte « Cette fonction n'est pas disponible dans la version Docker. » |

Les commandes de `commandes/tauri_seul.txt` et celles marquées `local` dans le registre répondent `501`.

### Commandes propres au serveur

- `capacites` (sans argument) → `{"cible":"docker","version","utilisateur":{"identifiant","admin"},
  "ecritureBibliotheque":false,"scriptsActifs":false,"racines":[{"chemin","genre":"bibliotheque"|"extraction","ecriture":bool,"libelle"}],
  "familles":["bibliotheque","lecteur",...],"indisponibles":["nom_commande",...]}`
- `lister_repertoire` `{"chemin": string|null}` → `{"chemin","parent": string|null,"racines":[...],
  "entrees":[{"nom","dossier":bool,"taille": number|null}]}`. Sans chemin : liste les racines. Refuse (`403`) tout
  chemin hors des racines déclarées. Sert au composant `NavigateurServeur` (choix d'un dossier ou d'un fichier).

### Précisions des versions 0.1.x

- `501` aussi pour les scripts, les mises à jour, la traduction, le transfert et MySQL. Une commande non classée par le serveur répond `501`.
- `403` pour ce qui écrit dans les fichiers de la bibliothèque : écriture des infos, conversion, renommage (aperçu compris),
  et `appliquer_modifications` avec `ecrireDansFichier: true`.
- Une erreur renvoyée par la commande elle-même répond `500`, avec son texte. Exception (0.1.1) : un refus parce qu'une
  analyse ou une opération est en cours répond `409`.
- Rapports, diagnostic et `infos` portent « ComicRust Docker » et la version du serveur (0.1.1). `infos` et
  `infos_diagnostic` ont un champ `application` ; `dossier_webview` (ou `dossierWebview`) y est vide.
- Les thèmes livrés sont servis par le programme, sans copie dans le profil (0.1.1). Un fichier de même nom dans le
  dossier `themes` du profil passe avant.
- `lister_repertoire` sans chemin rend `racines` remplies et `entrees` vide.
- Sans `COMICRUST_URL_PUBLIQUE`, `Host` doit être une adresse IP, un nom sans point, ou finir par `.local`, `.lan`, `.home`,
  `.home.arpa` ou `.internal`. Avec cette variable, seules l'URL publique et la boucle locale sont acceptées.
- Un compte supprimé voit son profil déplacé dans `/data/profils-supprimes/`, pas effacé.
- Le format WebComic (`.cbw`, ou tout fichier reconnu comme tel par son contenu) est refusé : il référence des fichiers et des adresses
  du réseau. L'analyse ignore un lien symbolique dont la cible sort des racines.
- `exporter_cbl` ne remplace jamais un fichier : `409` si le nom est déjà pris.
- Limites : corps reçu en 15 s (`408`), 4 Mio (`413`), 16 Kio sans session ; envoi coupé après 120 s sans aucun progrès ;
  128 connexions par adresse (IPv6 : par /64) ; 20 flux d'événements par compte (`429`).

- Au plus 4 commandes en cours par compte, sessions et jetons MCP confondus : les suivantes attendent leur tour, 30 s au plus
  (`429` ensuite). La gestion des comptes a ses propres places : retirer un accès n'attend pas les autres commandes.
- `/bd/Serie` et `/bd/serie` sont deux dossiers différents, comme pour le système de fichiers (0.2.0).

### Extraction par livre (`docker-v0.3.0`)

`extraire_pages` `{"fichier","images","dossier"}` écrit dans `<dossier>/<nom du livre>/`. Arguments et forme de la réponse sont
inchangés ; `dossier` dans la réponse est le dossier réel, sous-dossier compris : c'est lui qu'il faut afficher. L'application
Windows, elle, écrit toujours directement dans le dossier choisi.

- Nom : celui du fichier sans son extension (celui du dossier pour un livre en dossier d'images), rendu valable sous Windows :
  caractères interdits remplacés ou retirés, ni point au début, ni point ou espace à la fin, nom réservé (`CON`, `NUL`…)
  complété par `_`. Au-delà de 150 octets, le début et la fin sont gardés, séparés par « … ». Un nom vide devient `Livre`.
- Le même livre va toujours dans le même dossier. Une page déjà extraite n'est pas remplacée : la nouvelle reçoit ` (2)`, ` (3)`…
- **Deux livres de même nom**, venus de dossiers différents, partagent ce sous-dossier s'ils sont extraits au même endroit, sans
  rien écraser. Pour les séparer, choisir deux dossiers différents.
- Si le dossier choisi porte déjà le nom du livre (sans tenir compte de la casse), les pages y vont directement. La racine
  d'extraction et le sous-dossier d'un compte ne comptent pas comme dossier d'un livre : un administrateur qui extrait `lea.cbz`
  dans `/extraction` obtient `/extraction/lea (livre)` si `lea` est le sous-dossier d'un compte.
- Les dossiers sont créés avec la première page ; aucun ne reste si aucune page n'est extraite. `500` si un lien symbolique ou un
  fichier occupe la place du sous-dossier, ou si celui-ci est le livre lui-même (pages extraites rouvertes comme un livre).

## 4. Événements

`GET /api/evenements` : flux SSE (`text/event-stream`), un abonnement par session. Format de chaque message :

```
event: <nom de l'événement Tauri>
data: <charge utile JSON>

```

Les noms et les charges sont ceux déjà émis par `Emetteur` (`scan-termine`, `bibliotheque-modifiee`, `edition-*`,
`historique-change`, `script:*`, ...). Commentaire de battement toutes les 15 s (`: ping`). En-tête
`X-Accel-Buffering: no`. Chaque événement n'est envoyé qu'au compte concerné (celui dont la commande l'a provoqué).
Après une reconnexion, le front relit l'état avec les commandes d'état existantes.

## 5. Images

- `GET /api/couverture/<id>` : couverture du livre, mêmes en-têtes de cache et mêmes statuts que `cr-couv`.
  Les images viennent d'un cache commun aux comptes, `/data/commun/couvertures` (0.1.1). Le serveur vérifie d'abord que
  le livre est dans la bibliothèque du compte et son fichier dans les racines. La clé est calculée sur le fichier réel
  (chemin canonique, taille, date de modification) et le rang de l'image de couverture ; la rotation des pages n'est
  pas appliquée aux couvertures. Une entrée non servie depuis 90 jours est supprimée, et les moins récentes au-delà de
  2 Gio ; elle se recalcule à la demande. Un livre dont le fichier est absent répond `404`, même s'il a déjà eu une couverture.
- `GET /api/page/<jeton>/<index>?l=<largeur>` : page d'un livre ouvert, mêmes statuts que `cr-page` (404, 504).

Le serveur construit `Services` avec `BaseUrlImages::http("/api/couverture/", "/api/page/")` : les champs
`urlCouverture` et `urlBase` des réponses sont donc des chemins relatifs, utilisables tels quels (`urlBase + "/" + index`).
Elles exigent le cookie de session.

Pour un compte non administrateur, couvertures et pages sont en `Cache-Control: private, no-cache` avec un `ETag` : le navigateur
les redemande à chaque affichage et reçoit `304` si elles n'ont pas changé. Une image déjà vue ne se réaffiche donc plus après un
retrait d'accès (`403` ou `404`).

## 6. Santé et statiques

- `GET /sante` : `200 ok` sans authentification (`HEALTHCHECK`).
- Tout autre `GET` hors `/api` : fichiers de `COMICRUST_STATIQUE` (par défaut `/app/web`), repli sur `index.html`.

## 7. Variables d'environnement

| Variable | Défaut | Rôle |
|---|---|---|
| `COMICRUST_DATA` | `/data` | dossier de données (comptes, profils) |
| `COMICRUST_ECOUTE` | `0.0.0.0:8080` | adresse d'écoute |
| `COMICRUST_BIBLIOTHEQUES` | `/bd` | racines de bibliothèque, séparées par `:` (lecture seule) |
| `COMICRUST_EXTRACTION` | `/extraction` | racine d'écriture des pages extraites |
| `COMICRUST_ECRITURE_BIBLIOTHEQUE` | `0` | `1` : les scripts peuvent modifier les fichiers des livres (section 12.8) |
| `COMICRUST_URL_PUBLIQUE` | (vide) | URL publique, pour `Host`/`Origin` et le cookie `Secure` |
| `COMICRUST_SCRIPTS_ACTIFS`, `COMICRUST_SCRIPTS_*`, `COMICRUST_PYTHON` | `0` | scripts Python (section 12.8) |
| `COMICRUST_STATIQUE` | `/app/web` | dossier du front compilé |
| `COMICRUST_MYSQL_*`, `COMICRUST_CLE_FICHIER` | (vide) | base commune (section 11.9) |

## 8. Bac à sable de chemins

Tout argument de chemin passe par un composant central, d'après `chemins:` du descripteur de la commande :
chemin absolu, canonicalisé, sans `..`, liens symboliques résolus, contenu dans une racine déclarée, en mode `Lecture`
(racines de bibliothèque et d'extraction) ou `Ecriture` (racine d'extraction seulement). Sinon `403`. Les racines sont celles
du compte (section 10). Le chemin tel qu'écrit doit lui aussi être dans une racine : c'est contrôlé en premier, avant tout accès
au disque.

## 9. Pilotage MCP

- `POST /mcp` : serveur MCP (transport « Streamable HTTP », JSON-RPC 2.0, réponses JSON), sur le même port que l'interface.
- Authentification par jeton : `Authorization: Bearer <jeton>`. Chaque jeton appartient à un compte et en reprend
  les droits, le profil et le bac à sable de chemins. Sans jeton créé, le point d'accès répond `401` à tout.
- Gestion des jetons (session ordinaire, `POST /api/cmd/<nom>`) : `jetons_lister` → `[{"id","libelle","cree"}]`,
  `jeton_creer` `{"libelle"}` → `{"id","jeton"}` (la valeur n'est affichée qu'à la création ; seule son empreinte
  est enregistrée), `jeton_supprimer` `{"id"}` → `null`.
- Un contrôle d'`Origin` s'applique : une requête portant une `Origin` étrangère est refusée.
- Outils : `lister_commandes` (nom, description, arguments, écriture ou non) et `executer_commande`
  (`{"nom","arguments"}`), avec les mêmes commandes, statuts et refus que `POST /api/cmd/<nom>`. Les commandes de
  comptes et de jetons ne sont pas accessibles par MCP. Il n'y a pas de capture d'écran ni de clic : le serveur
  n'a pas d'interface à piloter.

## 10. Dossiers partagés par compte (`docker-v0.2.0`)

Un compte administrateur voit toutes les racines. Tout autre compte ne voit que les dossiers qu'un administrateur lui a
partagés : une racine de bibliothèque ou n'importe lequel de ses sous-dossiers.

### Administration

- `comptes_lister` → `[{"identifiant","admin","cree","dossiers": [chemin] | null, "dossiersAbsents": [chemin] | null}]` : `null`
  pour un administrateur (tout). `dossiersAbsents` : ceux de `dossiers` introuvables en ce moment (disque absent, dossier
  supprimé, renommé, ou remplacé par un lien) ; `[]` si tous sont là. `lister_repertoire` sur un tel dossier répond `403` ou `400`.
- `compte_creer` `{"identifiant","motDePasse","admin","dossiers": [chemin]}` : `dossiers` obligatoire et non vide si `admin`
  est faux (`400` sinon), refusé (`400`) si `admin` est vrai, sauf `null` ou absent.
- `compte_definir_dossiers` `{"identifiant","dossiers": [chemin]}` → `null`, réservée aux administrateurs. Une liste vide
  retire tout accès. `400` pour un administrateur.
- Chaque chemin est canonicalisé et doit être un dossier existant dans une racine de bibliothèque (`403` sinon ; `/extraction`
  n'est pas partageable). Un dossier contenu dans un autre de la liste est retiré : le parent suffit. 500 dossiers au plus.
- Pour garder un accès sur un disque momentanément absent, un dossier déjà partagé et inchangé est accepté tel quel.

### Effets

- Les dossiers partagés remplacent les racines de bibliothèque du compte partout : `capacites.racines`, `lister_repertoire`
  (sans parent au-dessus d'un dossier partagé), analyse, ouverture, pages, couvertures, extraction, import, MCP. Tout le reste
  répond `403`, sans révéler si le chemin existe.
- Les dossiers partagés sont surveillés d'office : le compte n'a rien à ajouter et n'a qu'à lancer l'analyse. Un compte peut
  retirer ou remettre un dossier de sa surveillance, dans la limite de ce qui lui est partagé (son dossier d'extraction ne se surveille pas). Un dossier
  qu'il a retiré n'est remis d'office que s'il cesse d'être partagé puis l'est de nouveau.
- À chaque changement de droits (0.3.0), un dossier surveillé dont un parent est surveillé aussi est retiré de la liste : le parent
  suffit. Un parent que le compte a retiré ne compte pas, ses sous-dossiers choisis restent. Si le partage se réduit à une partie
  d'un dossier que le compte avait retiré, cette partie n'est pas remise d'office. **Limite** : si le partage s'élargit à un parent,
  ce parent est un nouveau dossier, donc surveillé d'office, y compris un sous-dossier retiré auparavant.
- Un changement s'applique tout de suite, sessions et jetons MCP compris. Quand `compte_definir_dossiers` répond et que le
  front du compte reçoit l'événement `dossiers-partages-modifies` (`{}`), les nouveaux droits sont en vigueur partout.
  - **Tous** les livres ouverts du compte sont fermés, avancement enregistré : leurs pages répondent `404`. `ouvrir_livre` et
    `ouvrir_fichier` suivent déjà les nouveaux droits : un livre encore permis se rouvre aussitôt, à la même page.
  - L'analyse, la vérification des fichiers et la recherche en cours sont arrêtées, ce qui est déjà lu est gardé. Aucun
    événement de fin n'est envoyé pour elles (ni `scan-termine`, ni `scan-bilan`) : à la réception de
    `dossiers-partages-modifies`, le front considère qu'aucune analyse n'est en cours.
  - Une commande en cours pendant le changement répond `409` ; ce qu'elle a déjà écrit reste écrit.
  - « Annuler la dernière action » est vidé.
  - Redonner la même liste ne change rien et n'interrompt rien.
- Un livre déjà connu qui sort des dossiers partagés disparaît de toutes les réponses (livres, fiches, listes et leurs totaux,
  piles, propositions de valeurs, récents, manquants, rapports, exports). Ses données restent dans la base du compte : il
  revient avec son avancement et ses listes, à la même place, si le dossier est de nouveau partagé. L'envoi de son identifiant
  à n'importe quelle commande répond `403`.
- Supprimer une liste efface aussi la place qu'y avaient ses livres masqués, et une liste intelligente convertie en liste de lecture
  ne garde que les livres visibles. `infos_suppression` (sous-listes comprises) et `infos_conversion` rendent alors
  `livresNonPartages: true`, sans nombre ni nom ; champ absent sinon. Le front affiche un avertissement avant de confirmer.
- Un livre masqué dont le fichier est déplacé vers un dossier partagé est reconnu par l'analyse et garde sa fiche (avancement,
  listes), à condition que ce soit sûr : même nom, même taille, une seule correspondance de part et d'autre, et fichier parti de
  son ancien emplacement alors que le disque répond. **Limite** : sinon, une nouvelle fiche est créée, et l'ancienne réapparaît, avec
  son avancement, si son dossier est de nouveau partagé. Les deux fiches ne sont pas fusionnées.
- Un lien symbolique placé dans un dossier partagé et menant ailleurs n'est ni montré, ni analysé, ni lu, ni nommé dans le bilan de
  l'analyse. La vérification des fichiers l'ignore : le livre n'est compté ni présent ni manquant.
- `configuration_biblio` ne rend pas `baseSqliteTaille` à un compte non administrateur.
- `/extraction` : un administrateur voit tout le dossier. Tout autre compte n'a que son sous-dossier, `/extraction/<nom>`,
  créé par le serveur, réservé à ce compte et jamais repris par un homonyme créé plus tard : si le nom a déjà servi ou existe
  sur le disque, un numéro est ajouté (`/extraction/lea-2`). Lire le chemin dans `racines`. Sans aucun dossier partagé, ce
  sous-dossier n'est pas accessible non plus ; son contenu reste sur le disque. Avec au moins un
  dossier partagé, les pages déjà extraites restent lisibles par le compte, **même celles d'un dossier qui ne lui est plus partagé** : ce sont des copies à lui.

### Comptes créés avant la 0.2.0

Un compte non administrateur sans liste de dossiers n'a accès à aucun livre jusqu'à ce qu'un administrateur lui en partage.
Ses données sont conservées. `comptes_lister` rend alors `dossiers: []` ; l'interface de l'administrateur le signale, et celle du
compte affiche « Aucun dossier partagé : demandez à l'administrateur. »

## 11. MySQL (`docker-v0.3.0`)

État : codé, étapes 1 et 2. Complète les sections 3, 4, 7 et 9. Cas principal : la base MySQL **de ComicRack**
existante, dont les livres ont des chemins UNC (`\\SERVEUR\partage\...`), ComicRack restant utilisé sur un PC.

- **Étape 1** : base ComicRack, correspondance des chemins, avancement par compte (11.1 à 11.6).
- **Étape 2** : base MySQL de ComicRust, migration et import (parties marquées « étape 2 », et 11.7).

Vocabulaire : **base personnelle**, le `comicrust.db` du profil d'un compte ; **base commune**, la base MySQL réglée par un administrateur, une
seule par serveur ; **forme de la base**, `\\SERVEUR\partage\Serie\a.cbz` ; **forme du conteneur**, `/bd/Serie/a.cbz`.

### 11.1 Modes

| Mode | Livres et listes | Écriture | Analyse des dossiers |
|---|---|---|---|
| Base personnelle | SQLite du profil | le compte | par le compte |
| Commune `comicrack`, lecture seule (**défaut**) | table `comics`, listes de `ComicDb.xml` | personne | non, ComicRack gère sa bibliothèque |
| Commune `comicrack`, lecture et écriture (`docker-v0.4.0`, 11.11) | les mêmes | administrateurs, fiches seulement | non |
| Commune `autonome` (étape 2) | tables `comicrust_*` | administrateurs | administrateurs |

Chaque compte utilise une source à la fois, `personnelle` ou `commune`, et peut en changer sans rien perdre. Une base injoignable n'est
**jamais** remplacée d'office par l'autre.

**Une base ComicRack est en lecture seule, sauf choix explicite d'un administrateur** (depuis la 0.4.0, voir 11.11). Une base de ComicRust
(`cible: "autonome"`) est toujours écrite par les administrateurs : `ecriture: true` obligatoire (`400` sinon).

Repris de Windows tel quel : lecture de `comics` et `changes`, écriture par élément conditionnée par le compteur (`update_books`), `Watcher`,
schéma `comicrust_*`, `StoreWatcher`, `Store::import_comicrack`, formes `ParametresMysql`, `ParametresMysqlPublic` et `CibleTest`, champs de
`FormulaireMysql.svelte`. Non repris : `ComicRack.ini`, et la connexion rangée dans les réglages d'un compte. `test_connexion_mysql`,
`lire_connexions_mysql`, `configurer_mysql`, `apercu_transfert`, `lancer_transfert` et `annuler_transfert` restent donc en `501` : elles règlent
un seul compte, et le test y crée des tables. Les commandes ci-dessous les remplacent.

**ComicRack ouvert en même temps sur le PC.** C'est l'usage normal.

- En lecture seule, le serveur n'exécute que des `SELECT` : aucun effet sur ComicRack. Ses ajouts, modifications et suppressions arrivent
  par le sondage de 5 s, sans rechargement.
- En lecture et écriture, une fiche changée par ComicRack depuis son affichage n'est pas écrite (11.11). ComicRack voit la modification à son actualisation suivante, puis réécrit lui-même la fiche : cet écho est normal.
- Les listes ne passent pas par MySQL : ComicRack les garde dans `ComicDb.xml`, qu'il réécrit à sa fermeture et de temps en temps. Elles sont
  **toujours en lecture seule** ici, car le serveur ne peut pas savoir si ComicRack est ouvert. `ComicDb.xml` est facultatif ; il se
  choisit dans une racine. Une simple copie n'est à jour qu'à sa date, que l'interface affiche (`etat_listes.modifie`, pour tous les comptes). Une copie
  n'est prise que si elle est entière (balise racine fermée, fichier inchangé pendant la lecture) : absente, incomplète ou abîmée, les dernières
  listes lues restent affichées, `etat_listes.erreur` le dit et la lecture est retentée. Cette dernière version est en mémoire : elle ne survit pas à
  un redémarrage du serveur. Sans ce fichier, il n'y a pas de listes.
  Les critères « dossier » et « chemin complet » des listes intelligentes sont calculés sur les chemins de la base, pas sur ceux du conteneur.

### 11.2 Réglage par un administrateur

Commandes de session, réservées aux administrateurs (`403`), absentes de `commandes.txt`, refusées par MCP (11.8).

```
ParametresMysql       {"serveur","port"?: 3306,"utilisateur","motDePasse"?,"base"}
ParametresMysqlPublic {"serveur","port","utilisateur","motDePasseDefini": bool,"base"}
Correspondance        {"base": "\\\\SERVEUR\\partage","dossier": "/bd"}
```

**`base_lire`** `{}` →

```
{"configuree": bool, "revision": number,
 "cible": "comicrack"|"autonome"|null, "connexion": ParametresMysqlPublic|null,
 "motDePasse": "fichier"|"saisi"|"absent", "cle": "fichier"|"data"|null,
 "ecriture": bool, "ecriturePossible": bool,
 "comicdb": {"chemin","present": bool,"modifie": string|null,"erreur"?: string}|null, "ouverteAuxComptes": bool,
 "correspondances": [{"base","dossier","present": bool}],
 "etat": {"enLigne": bool, "message"?: string, "nbLivres"?: number, "illisibles"?: number},
 "comptes": [{"identifiant","source": "personnelle"|"commune"|null,"suitComicrack": bool}],
 "serveurImpose": {"serveur","port"}|null}
```

`motDePasse: "absent"` alors que `configuree` est vrai : clé perdue ou fichier absent, à ressaisir. `illisibles` : fiches au XML invalide, ignorées.
`ecriturePossible` : voir 11.11. `cle` : clé qui sert, ou servirait, à chiffrer un
mot de passe saisi ; `null` si le mot de passe vient du fichier secret. `serveurImpose` : `null` sans fichier secret déclaré. `comicdb.modifie` : date de la
version affichée, la dernière valable ; `comicdb.erreur` : pourquoi le fichier actuel n'est pas lisible.

**`base_controler_comicdb`** `{"chemin"}` → `{"chemin","modifie": string|null,"listes": number}`. Lit la copie en entier, dès son choix et sans rien
enregistrer. `403` hors des racines ; `400` si elle est absente, trop grosse, incomplète ou n'est pas un `ComicDb.xml`.

**`base_tester`** `{"cible","connexion": ParametresMysql}` →
`{"description": "utilisateur@serveur:port/base","version","nbLivres": number|null,"schema": "present"|"absent"|"ancien"|"recent"|"comicrack",
"chemins": "windows"|"conteneur"|"mixtes"|"aucun","prefixes": [{"base": "\\\\SERVEUR\\partage","livres"}]}`

- **N'écrit rien** (connexion en lecture seule, 11.5). `schema` porte sur les tables de la cible ; `recent` : version ultérieure, base refusée ;
  `comicrack` : `autonome` demandé pour la base de ComicRack, refusée elle aussi, le front propose le genre `comicrack`.
- `400` : connexion impossible, base absente, table `comics` absente pour `comicrack`. Délai de connexion : 8 s.

**`base_definir`** `{"revision","cible","connexion","ecriture": bool,"comicdb": string|null,"ouverteAuxComptes": bool,
"correspondances": [Correspondance]}` → forme de `base_lire`.

- Ouvre et charge d'abord la base, puis enregistre. En cas d'échec, l'ancien réglage reste. Rien n'est créé dans une base ComicRack.
- `ecriture: true` exige `"confirmerEcriture": true` pour `comicrack` (`400` sinon), voir 11.11. Un autre serveur, une autre base ou une autre
  `cible` demande une nouvelle confirmation.
- `409` : `revision` dépassée (autre administrateur) ou migration en cours. `403` : dossier hors des racines de bibliothèque, `comicdb` hors des
  racines de bibliothèque et d'extraction. `400` : `ComicDb.xml` de plus de 512 Mio ou illisible.

**`base_retirer`** `{"revision"}` → `null`. Oublie la connexion et le mot de passe, sans toucher à la base, à l'avancement ni aux bases
personnelles. Les comptes concernés choisissent de nouveau une source.

Un changement remplace les profils concernés par le mécanisme de la section 10 : livres fermés, avancement enregistré, travaux arrêtés,
commande en cours en `409`, « Annuler » vidé. Leur front reçoit `bibliotheque-remplacee`.

#### Mot de passe

1. **Fichier secret** (prioritaire) : `COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER`, lu à la connexion (fin de ligne finale retirée), jamais recopié.
   Exige `COMICRUST_MYSQL_SERVEUR` : il n'est envoyé qu'à ce serveur. Autre serveur, ou `motDePasse` saisi en plus : `400`.
2. **Saisi dans l'interface** : chiffré dans `/data/serveur/base-commune.json` (`0600`), en XChaCha20-Poly1305 à nonce aléatoire ; serveur,
   port et utilisateur sont authentifiés avec lui, donc un texte chiffré déplacé vers une autre connexion ne se déchiffre pas. La clé vient de
   `COMICRUST_CLE_FICHIER` (32 octets en hexadécimal), sinon de `/data/serveur/cle`, créé par le serveur (`0600`). Dans ce second cas
   (`cle: "data"`), qui copie tout `/data` peut déchiffrer : le front l'écrit sous le formulaire.

- `motDePasse` absent : l'ancien est repris si serveur, port et utilisateur sont identiques, comme sous Windows.
- Jamais rendu par une réponse, un événement, un rapport, `Debug`, le journal ou MCP. Tout message du pilote passe par `masquer`. Un corps de
  requête n'est jamais journalisé ; une erreur nomme le champ, pas sa valeur.
- Jamais écrit dans un profil : `DbConfig` n'est enregistré que par le module du serveur ; `comicrust_core::secret` reste inchangé.
- `COMICRUST_MYSQL_MOT_DE_PASSE` (valeur en clair) n'est pas lue ; le journal signale qu'elle est ignorée.
- Un compte non administrateur ne reçoit ni serveur, ni utilisateur, ni nom de base : son `etat_base.message` est
  « Bibliothèque commune injoignable. »

### 11.3 Choix de la source par un compte

`capacites` (et `GET /api/session`) gagne :

```
"base": {"source": "personnelle"|"commune"|null, "choix": ["personnelle","commune"],
         "cible": "comicrack"|"autonome"|null, "modifiable": bool, "listesModifiables": bool,
         "analyse": bool, "suitComicrack": bool, "motif"?: string}
```

`source: null` : rien de choisi. `cible` : `null` en personnelle. Les booléens règlent l'affichage des boutons ; `motif` est le texte à montrer
quand `modifiable` est faux.

**`base_choisir`** `{"source","avancement": "aucun"|"personnelle"|"comicrack"}` → `null`, pour le compte de la session, administrateur ou non.
`avancement` : voir 11.5.

- `"commune"` : `403` si `ouverteAuxComptes` est faux et le compte non administrateur ; `503` si elle est injoignable (choix non enregistré).
- `"personnelle"` sans base existante : `source` redevient `null` ; écran de premier démarrage et `configurer_premier_demarrage` inchangés.

- `"personnelle"` avec `avancement: "personnelle"` copie aussi, dans l'autre sens : `503` si la base commune est injoignable (choisir alors `"aucun"`).
- `409` si aucune base commune n'est réglée. Après `base_retirer`, `source` vaut `null`, même si une base personnelle existe : `ouvrir_bibliotheque` répond
  `premierDemarrage: true`, et `base_choisir` ou `configurer_premier_demarrage` rouvrent la base personnelle telle quelle.
- `configuration_biblio` décrit toujours la base **personnelle** du compte (`baseSqlite`, `baseSqlitePresente`), même en source commune : elle dit si un retour
  retrouve une bibliothèque ou en crée une. Seuls `mode` et `comicrackMysql` décrivent alors la base commune.

Le choix est dans `<profil>/bibliotheque.json`, ignoré par une version antérieure, qui rouvre la base personnelle. Aucun compte n'est basculé
d'office. Si `ouverteAuxComptes` est refermé, `ouvrir_bibliotheque` répond `403` avec le motif et `choix` ne contient plus que `personnelle`.

### 11.4 Correspondance des chemins

Une ligne relie un préfixe de la base à un dossier du conteneur, sans modifier la base. Exemple avec deux partages :

| `base` | `dossier` |
|---|---|
| `\\SERVEUR\partage` | `/bd` |
| `\\SERVEUR\archives\BD` | `/bd2/BD` |

- `base` : `\\serveur\partage[\...]` (serveur **et** partage obligatoires), `X:\...` ou `/...`. `/` et `\` se valent dans un chemin Windows ;
  `\\?\UNC\` et `\\?\X:\` sont ramenés à la forme courte. Le nom du serveur, son adresse IP, son nom complet et une lettre de lecteur sont des
  préfixes différents : une ligne pour chacun, vers le même dossier si besoin.
- `dossier` : dossier existant d'une racine de bibliothèque, canonicalisé (`403` sinon). Un dossier déjà réglé, momentanément absent, est gardé.
- 100 lignes au plus ; deux lignes de même `base` : `400`. Le préfixe le plus long l'emporte et s'arrête à un séparateur (`\\SERVEUR\partage` ne
  prend pas `\\SERVEUR\partage2`).
- Un préfixe Windows (serveur, partage, dossiers) se compare sans la casse, accents composés ou décomposés confondus. Un préfixe `/...` est exact.

**Suite du chemin.** `\` devient `/`, puis chaque segment prend le nom **réel** du disque Linux, dans cet ordre : nom exact ; même nom aux accents
composés ou décomposés près (NFC) ; même nom sans la casse. Plusieurs noms possibles au même rang : le chemin est **ambigu**, traité comme absent.
Un segment vide, `.`, `..`, contenant `/` ou un octet nul : livre sans correspondance. Chaque dossier est lu une fois, pour tous les comptes ; il est relu
à la vérification des fichiers, au changement de réglage, ou si un livre qui y est cherché manque. Un chemin `/...` sans ligne est pris tel quel.

**États d'un livre**

| État | Condition | Réponses |
|---|---|---|
| présent | fichier trouvé | normal |
| absent | dossier de la ligne lisible, fichier introuvable ou ambigu | `manquant: true`, ouverture `404`, couverture `404` |
| inconnu | dossier de la ligne illisible ou vide (disque non monté) | `manquant: false`, `fichierPresent: false`, ouverture `503` |
| sans correspondance | aucune ligne, ou segment refusé | `sansCorrespondance: true`, `manquant: false`, ouverture `403`, couverture `404` |

- Sur une base ComicRack, « manquant » est calculé par le serveur et gardé en mémoire : la marque de ComicRack, vue depuis le PC, est ignorée et
  jamais modifiée. `verifier_manquants` relit les dossiers et n'écrit rien.
- Sur une base de ComicRust, l'état constaté l'emporte ; la marque posée par une analyse sert quand le disque ne permet pas de trancher (dossier vidé).
- `sansCorrespondance` (`LivreResume`, `LivreDetail`, absent si faux) n'est montré qu'à un administrateur, avec la forme de la base dans
  `fichier`. Pour tout autre compte, ces livres sont masqués, et la forme de la base n'est jamais rendue.

- Une fiche sans fichier n'est dans aucun dossier partagé : elle est masquée aux comptes non administrateurs.

**Périmètre.** La conversion a lieu **avant** le filtre du compte. Seule la forme du conteneur, à la casse réelle, entre dans la vue, le bac à
sable, les couvertures, les pages et l'extraction, avec les contrôles de la section 10, liens symboliques compris.

**Écriture** de `File` (relocalisation) et, à l'étape 2, des colonnes de fichiers et dossiers surveillés :

- chemin inchangé : le texte d'origine est gardé au caractère près, une modification de fiche ne le réécrit jamais ;
- chemin nouveau : converti par la ligne au dossier le plus précis et, à égalité, la première de la table (leur ordre se change dans l'interface) ;
- aucune ligne ne convient, ou nom interdit sous Windows (`< > : " | ? *`, `\`, caractère de contrôle, point ou espace final) : ce livre est
  refusé avec son motif, les autres sont écrits.

**`base_apercu_chemins`** `{"cible"?,"connexion"?,"correspondances": [Correspondance]|null}` (`null` : celles enregistrées) →

```
{"total","sansFichier","couverts","sansCorrespondance",
 "verifies","trouves","absents","ambigus","complet": bool,
 "regles": [{"base","dossier","livres","verifies","trouves","exemple": {"base","conteneur"}|null}],
 "restes": [{"base": "\\\\SERVEUR\\autre","livres","exemple"}]}
```

N'enregistre rien. La présence est vérifiée pendant 10 s au plus ; `complet: false` sinon. `restes` : préfixes sans ligne, les 20 plus fréquents.

**`base_proposer_chemins`** `{"cible"?,"connexion"?}` → `{"propositions": [{"base","dossier","livres","verifies","trouves"}],"restes": [...]}`. Prend
200 chemins au plus, répartis entre les partages, et cherche sous les racines la plus longue fin de chemin qui existe ; le début donne la ligne.
Il faut deux segments communs et 80 % de fichiers trouvés. 10 s et 5 000 accès au plus. Rien n'est appliqué sans `base_definir`.

Pour ces deux commandes, `cible` et `connexion` servent avant le premier enregistrement. `409` sans connexion, `503` base injoignable.

### 11.5 Commun ou propre au compte, et droits

| Commun (base) | Propre au compte (profil) |
|---|---|
| livres, fiches, notes et critiques, pages, valeurs personnalisées | page courante, dernière page lue, date et nombre d'ouvertures |
| listes et leur ordre | préférences, thèmes, réglages de vue par liste |
| état « manquant », dossiers surveillés (étape 2) | fichiers récents, « Annuler », pages extraites |

**Avancement.** `<profil>/lecture-commune.db` (SQLite), une ligne par livre lu, clé : identifiant du livre en minuscules. Les identifiants étant
gardés par l'import, il survivra au passage à la base de ComicRust. À la lecture d'une fiche, les quatre champs de lecture de la base sont **remplacés** par ceux
du compte : filtres, tris, piles, listes « non lus » et jauges suivent le compte. `avancement.json` garde son rôle (reprise à la page, par
fichier). Lire un livre ou `marquer_lecture` n'écrit **jamais** dans la base commune, même en lecture et écriture, et marche base arrêtée.

**Avancement déjà présent dans ComicRack.** ComicRack n'a qu'un lecteur : cet avancement est celui d'une seule personne.

- **Administrateur** : en choisissant la base commune, il peut le déclarer sien (`avancement: "comicrack"`, proposé par défaut par le front).
  Il voit alors ce qui est lu dans ComicRack, passé **et à venir**, en plus de ce qu'il lit ici. Pour chaque livre, le dernier côté qui a changé donne
  la page courante et la date ; la dernière page lue est la plus avancée des deux, sauf si ce dernier changement est « non lu ». Pour cela, sa
  ligne garde aussi les valeurs de ComicRack vues à sa dernière lecture ici. Le retour ne se fait pas : ComicRack ne voit pas ce qui est lu dans Docker.
- Un seul administrateur à la fois : `409` si un autre l'a déjà déclaré. `"aucun"` rend la déclaration et garde ses propres lectures.
- **Tout autre compte**, administrateur compris : part de zéro. L'avancement de ComicRack ne lui est ni montré ni proposé (`403` pour un compte non
  administrateur) ; ses livres sont « non lus » jusqu'à ce qu'il les lise.
- `avancement: "personnelle"`, pour tous : copie une fois l'avancement de la base personnelle, par fichier identique (forme du conteneur), avec
  les règles de l'import (date la plus récente, page la plus avancée). Avec `source: "personnelle"`, copie dans l'autre sens.

**Lecture seule.** Une décision, un endroit : le `DbConfig` donné aux services porte un cadre (`lecture_seule`, `correspondances`), fixé à
l'ouverture du profil. `lecture_seule` est vrai si le compte n'est pas administrateur, ou si la base ComicRack est en lecture seule.
`db::connect`, par où passe toute connexion MySQL, exécute alors `SET SESSION TRANSACTION READ ONLY` : MySQL refuse lui-même toute écriture (erreur
1792), même si une commande a été oubliée. Si l'instruction échoue, la connexion est abandonnée. Essayé sur MariaDB 10.11 : `INSERT`, `UPDATE`,
`DELETE`, `CREATE`, `ALTER` et `DROP` refusés, tables MyISAM comprises pour `INSERT`. À confirmer sur MySQL 8 par la CI.

Du même cadre viennent `capacites.base`, `etat_listes` et le refus lisible en `403`, avant exécution : « La bibliothèque commune est en lecture
seule pour ce compte. » Commandes refusées à un compte non administrateur en source commune :

- `ajouter_dossier`, `retirer_dossier`, `lancer_scan`, `verifier_manquants`, `proposer_fichier`, `chercher_manquants`, `appliquer_relocalisations`,
  `preparer_retrait`, `retirer_livres`, `appliquer_modifications` ;
- `creer_liste`, `renommer_liste`, `modifier_liste`, `dupliquer_liste`, `supprimer_liste`, `deplacer_liste`, `decaler_liste`, `deposer_liste`,
  `convertir_en_lecture`, `ajouter_livres_liste`, `retirer_livres_liste`, `decaler_livres_liste`, `deplacer_livres_liste`, `deplacer_groupes_liste`,
  `decaler_groupe_liste`, `deplacer_piles_liste`, `decaler_pile_liste`, `importer_cbl`, `enregistrer_criteres`, `lire_criteres`, `apercu_criteres`.

Administrateur sur une base ComicRack : dossiers, analyse, listes, relocalisation et retrait toujours en `403` ; fiches en `403` sauf en lecture
et écriture (11.11). Restent permis à tous : consultation, lecture, `marquer_lecture`, `annuler_derniere_action`, `exporter_cbl`, `extraire_pages`,
préférences et récents. `lancer_scan_auto` rend `false` ; `sonder_livre` répond sans rien enregistrer. Un test classe chaque commande `ecrit: true`
autorisée en « base » ou « compte » ; une commande non classée fait échouer la CI.

**Compte limité à des dossiers.** Section 10, avec deux différences : ses dossiers partagés ne sont pas mis sous surveillance, et une liste sans aucun livre
visible pour lui est absente de l'arbre, comme un dossier de listes devenu vide (son nom en dirait trop) ; la demander par identifiant
répond comme pour une liste inconnue. `etat_listes.chemin` est absent pour un compte non administrateur.

### 11.6 Plusieurs comptes sur la même base

- **Vues.** Une par profil, en mémoire. En commun : le réglage, les correspondances, les contenus de dossiers lus, les couvertures.
- **Propagation.** Chaque profil actif sonde la base toutes les 5 s. Après une écriture, le serveur réveille aussi le sondage des autres. Le
  front reçoit `bibliotheque-modifiee` (`origine: "externe"`), que la modification vienne d'un compte ou de ComicRack.
- **Listes.** Le sondage suit aussi la date et la taille de `ComicDb.xml`, ou `lists_counter` (étape 2), et émet `listes-modifiees`.
- **Un compte à la fois** lit la base, au chargement comme au sondage, pour ne pas en tenir plusieurs copies entières. Attente bornée : 60 s pour
  charger (`503` ensuite), 10 s pour sonder (au tour suivant sinon). Elle n'est faite sous aucun verrou de compte.
- **Veille.** Sans flux d'événements ni commande depuis 10 min, un profil ferme sa connexion. La requête suivante sonde avant de répondre.
- **Même fiche modifiée par deux administrateurs** : champs différents, tout est gardé ; même champ, le dernier l'emporte. « Annuler » refuse une fiche
  modifiée depuis.
- **Étape 2.** Listes changées entre-temps : `409`, rien n'est écrit. Une seule analyse ou migration à la fois sur la base, tous conteneurs
  confondus : `GET_LOCK('comicrust.<empreinte de la base>.long', 0)` sur une connexion dédiée, rendu par MySQL si elle tombe ; `409` sinon. L'édition reste
  permise pendant l'analyse, qui n'écrit que les colonnes des fichiers dont le chemin n'a pas changé. L'application Windows ne
  prend pas ce verrou : ne pas analyser la même base des deux côtés en même temps.

**Serveur MySQL arrêté** (par exemple s'il tourne sur le PC). Le conteneur démarre et `/sante` répond `200`. Base jamais chargée :
`ouvrir_bibliotheque` répond `503` et le sondage réessaie toutes les 30 s ; quand elle revient, le front reçoit `base-etat` puis `bibliotheque-remplacee`. Base déjà chargée : consultation, pages, couvertures et avancement continuent ; une commande
qui a besoin de la base répond `503` aussitôt. `base-etat` signale la perte et le retour. Au retour, une vérification complète rattrape
les changements manqués, suppressions comprises. Une écriture interrompue est annulée par sa transaction, pas rejouée.

**Serveur MySQL muet** (connexion acceptée, aucune réponse). Compter, tester et sonder abandonnent après 10 s, charger ou basculer après 30 s
sans réponse. MySQL est interrogé hors de tout verrou, puis les droits et le réglage sont vérifiés de nouveau : supprimer un compte, changer ses
dossiers ou retirer la base n'attend pas. Les commandes `base_*` et `migration_*` ont leurs propres places, distinctes de celles des comptes.

`503`, nouveau statut : base commune ou disque injoignable, réessayer plus tard (`Retry-After: 30`).

| Événement | Charge | Effet dans le front |
|---|---|---|
| `bibliotheque-remplacee` | `{}` | aucune analyse en cours ; relire `capacites`, puis `ouvrir_bibliotheque` |
| `listes-modifiees` | `{"origine": "externe"}` | relire `arbre_listes` |
| `migration-progression` (étape 2) | forme de `migration_etat` | tous les administrateurs, 5 par seconde au plus |

### 11.7 Étape 2 : base de ComicRust, migration et import

`cible: "autonome"` : `base_definir` crée ou complète le schéma `comicrust_*`. Les correspondances s'appliquent aussi à une base partagée avec
l'application Windows ; sans aucune ligne, la base est en forme du conteneur. Migrations : administrateurs seulement, une à la fois.

```
Source  {"genre": "personnelle"} | {"genre": "commune"}
        | {"genre": "comicrack","connexion": ParametresMysql,"comicdb": string|null} | {"genre": "comicdb","comicdb": string}
Cible   {"genre": "personnelle"} | {"genre": "commune"} | {"genre": "mysql","connexion": ParametresMysql}
```

| Source | Cible | Nature |
|---|---|---|
| personnelle | mysql | copie exacte, base cible vide |
| commune `autonome` | personnelle | copie exacte, fichier neuf |
| comicrack, comicdb, commune `comicrack` | mysql | import, base cible vide |
| comicrack, comicdb, commune `comicrack` | personnelle | import dans une **copie** de la base personnelle |
| comicrack, comicdb | commune `autonome` | fusion sur place, avec `confirmerFusion: true` |

Autre combinaison : `400`. `personnelle` : celle de l'administrateur connecté. « Vide » : aucune ligne dans les tables `comicrust_*`.

**Le serveur n'écrit jamais dans la base de ComicRack.** Une base qui contient une table `comics` ou `changes` est refusée comme base de ComicRust et comme
cible, avant toute création : `base_definir` répond `400`, `migration_apercu` remplit `bloque`, `migration_lancer` et `migration_basculer` répondent `409`.
Contrôlé d'abord en lecture seule, puis de nouveau par `db::connect` à chaque connexion en écriture du serveur (reprise, oubli et redémarrage compris) ; oublier une
migration dont la cible est devenue celle de ComicRack n'y efface rien. L'application Windows garde le droit de cohabiter.

- **`migration_apercu`** `{"source","cible","correspondances"}` → `{"source": {"description","livres","listes","dossiers"},"cible": {"description",
  "livres","listes","vide": bool,"schema"},"nature": "copie"|"import"|"fusion","ajout": {"ajoutes","conserves"}|null,"chemins": <base_apercu_chemins>|null,"bloque": string|null,
  "avertissements": [string]}`. N'écrit rien. Un livre sans correspondance est importé avec son chemin d'origine, et compté.
- **`migration_lancer`** `{"source","cible","correspondances","options": {"listes": bool,"dossiers": bool,"avancement": "moi"|"aucun"},
  "confirmerFusion"?}` → `{"id"}` tout de suite. `409` : cible non vide (sauf fusion), migration ou analyse en cours. `400` : source et cible identiques.
- **`migration_etat`** `{}` → `null` ou la forme ci-dessous. `cibleGenre` dit ce que la bascule changera (base du compte ou base de tous).
- **`migration_annuler`** `{"id","effacer": bool}`, **`migration_reprendre`** `{"id"}`, **`migration_oublier`** `{"id"}`, **`migration_avancement`** `{"id"}`,
  **`migration_basculer`** `{"id","ouverteAuxComptes"?: bool}` → `null` ; `409` si `peut` ne contient pas l'action.

```
{"id","nature","etape": "lecture"|"copie"|"verification"|"verifiee"|"terminee"|"interrompue"|"annulee"|"echec",
 "fait","total","source": string,"cible": string,"cibleGenre": "personnelle"|"commune"|"mysql","debut","fin": string|null,"message": string|null,
 "bilan": {"livres": {"source","cible","differents"},"listes": {"source","cible","differents"},"dossiers": {"source","cible"},
           "ajoutes","conserves","misAJour","ecartes","sansCorrespondance","lectures","doublons","avertissements": [string]}|null,
 "peut": ["annuler"|"reprendre"|"basculer"|"oublier"|"avancement"]}
```

1. **Lecture** de la source dans une seule transaction, en lecture seule ; ses compteurs sont notés.
2. **Copie** par lots de 200 livres, une transaction par lot, puis listes et dossiers, identifiants et ordre gardés. Cible `mysql` : un repère
   `migration` est écrit d'abord dans `comicrust_meta` ; tant qu'il est là, `base_definir` refuse cette base. Cible personnelle : fichier
   `comicrust.db.migration` à côté de l'actuel.
3. **Vérification** sur une nouvelle connexion : nombre et empreinte SHA-256 de chaque fiche (hors compteur et avancement), liste et dossier. Un seul
   écart : `echec`, pas de bascule. Import : chaque livre de la source est présent.
   Fusion : chaque livre nouveau est présent, tout ce qui était là est inchangé.
4. **Avancement** : jamais écrit dans une base commune. Il va dans `lecture-commune.db` de l'administrateur (`"moi"`), ou dans les colonnes de sa
   base personnelle si elle est la cible ; `lectures` le compte. Celui des autres comptes suit tout seul, par identifiant.
5. **Bascule** sur ordre seulement ; `409` si la source a changé depuis la copie (reprendre d'abord). Vers `mysql` : la connexion devient la base
   commune, le repère est retiré ; l'ancienne base commune n'est ni modifiée ni supprimée. Vers la base personnelle : l'ancien fichier
   devient `comicrust.avant-<date>.db`. L'ajout à la
   commune n'a jamais de bascule, même si elle est encore vide : il se fait sur place, son réglage et ses correspondances ne changent pas. Si l'avancement ne peut pas être écrit, la
   bibliothèque change quand même : `terminee`, `message` le dit et `peut` contient `avancement` ; `migration_avancement` le reprend.

**Fusion** (ajout à la commune en service, ou à une base personnelle remplie). Un livre de ComicRack déjà présent, par identifiant ou sinon par fichier, est
**conservé tel quel** : identifiant, fiche, listes, avancement de tous les comptes. Seuls les livres nouveaux sont ajoutés. Une liste de même
identifiant est conservée ; une liste nouvelle est ajoutée après les autres et désigne le livre conservé. Avec `avancement: "moi"`, un livre que le
compte n'a jamais lu ni marqué prend l'avancement de ComicRack. `ajout` (aperçu) et `ajoutes`, `conserves` (bilan) comptent les livres. Relancer n'ajoute rien de plus.
Chemins, dans une commune qui a sa table : un chemin qu'elle couvre est gardé tel quel. Un autre est converti par les `correspondances` de la demande, puis mis en forme
de la base si une ligne de la commune le permet ; sinon il est écrit en forme du conteneur, lisible aussi. Reprise : `409` si la commune n'est plus la même base.
L'import de l'application Windows garde sa règle : la fiche de ComicRack y remplace celle de la base.

**Annulation** entre deux lots. `effacer: true` ne retire que ce que la migration a écrit, dans une cible trouvée vide qui porte son repère ou dans son
fichier temporaire. Une fusion annulée garde ses lots complets ; la relancer la termine sans doublon. **Reprise** après annulation, panne ou
redémarrage, jamais d'office (`/data/serveur/migration.json`, mot de passe chiffré comme en 11.2) : la source est relue, les lignes identiques
sont laissées, les autres réécrites, les disparues retirées (sauf fusion). **Oubli** d'une migration non terminée (sauf fusion) : ce qu'elle a écrit est
effacé ; `503`, et elle reste, si la base est injoignable. Terminée, seul son compte rendu disparaît.

**La source n'est jamais modifiée ni supprimée**, schéma compris. Pendant une copie depuis la base personnelle ou vers elle, ses modifications
répondent `409` ; la lecture de livres continue. Un livre lu pendant ou après la copie d'une base personnelle compte comme un changement : la bascule
demande alors de reprendre. `base_definir` et `base_retirer` répondent `409` pendant une copie. Une copie vers une base personnelle ne se bascule que
par le compte qui l'a lancée (`403`).

### 11.8 MCP

Toutes les commandes `base_*` et `migration_*` (`base_choisir` comprise) répondent `403 : la base commune ne se règle pas par MCP.`, même avec le jeton
d'un administrateur, et sont absentes de `lister_commandes`. Les autres suivent la source et les droits du compte.

Exception : quand l'écriture des fiches de la base de ComicRack est activée (11.11), `appliquer_modifications` et l'annulation d'une modification de
fiches répondent aussi `403` par MCP, même avec le jeton d'un administrateur : elles se font dans l'interface. `capacites` y rend donc
`modifiable: false`. L'avancement du compte (`marquer_lecture` et son annulation) reste permis.

### 11.9 Variables et exemple compose

| Variable | Défaut | Rôle |
|---|---|---|
| `COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER` | (vide) | fichier contenant le mot de passe MySQL |
| `COMICRUST_MYSQL_SERVEUR` | (vide) | `hôte[:port]`, seul serveur qui reçoit ce mot de passe ; obligatoire avec la précédente |
| `COMICRUST_CLE_FICHIER` | (vide) | clé de chiffrement d'un mot de passe saisi (`openssl rand -hex 32`) |

Un fichier déclaré mais illisible n'empêche pas de démarrer : journal, et base commune hors ligne. Une clé déclarée et illisible n'est jamais remplacée
par `/data/serveur/cle`. Utilisateur, base et correspondances se règlent dans l'interface.

Base ComicRack existante, sans service MySQL dans la pile (`docker/compose.mysql.yaml`, ajouté par
`docker compose -f compose.yaml -f compose.mysql.yaml up -d`) :

```yaml
services:
  comicrust:
    environment:
      COMICRUST_MYSQL_SERVEUR: "${MYSQL_SERVEUR:?saisir MYSQL_SERVEUR dans .env, ex. serveur.local:3306}"
      COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER: /run/secrets/mysql_comicrust
      # Un dossier du conteneur par partage UNC de la base.
      COMICRUST_BIBLIOTHEQUES: "/bd:/bd2"
    volumes:
      - "${DOSSIER_BD2:?saisir DOSSIER_BD2 dans .env}:/bd2:ro"
    secrets: [mysql_comicrust]
secrets:
  mysql_comicrust:
    # Fichier de l'hôte, lisible par PUID (chmod 400).
    file: "${SECRET_MYSQL:?saisir SECRET_MYSQL dans .env}"
```

Avec un service MariaDB (étape 2), ajouter `COMICRUST_MYSQL_SERVEUR: "mariadb:3306"` et :

```yaml
  mariadb:
    image: mariadb:11.4
    restart: unless-stopped
    environment:
      MARIADB_DATABASE: comicrust
      MARIADB_USER: comicrust
      MARIADB_PASSWORD_FILE: /run/secrets/mysql_comicrust
      MARIADB_RANDOM_ROOT_PASSWORD: "1"
    secrets: [mysql_comicrust]
    volumes:
      - "${DOSSIER_MARIADB:?saisir DOSSIER_MARIADB dans .env}:/var/lib/mysql"   # disque local
    # Aucun port publié : seul ComicRust le joint, par le réseau de la pile.
```

- Compte MySQL conseillé pour ComicRack en lecture seule : un utilisateur dédié, `SELECT` seulement sur cette base, autorisé depuis l'adresse du serveur
  Docker. En écriture : voir 11.11. Base ComicRust : plus `INSERT`, `UPDATE`, `DELETE`, `CREATE`, `ALTER`, `INDEX`, `DROP`.
- Liaison MySQL non chiffrée (TLS non géré) : réseau local de confiance seulement.
- `/data` ne contient pas la base commune : la sauvegarder à part.
- Retour à la 0.2.0 : chaque compte retrouve sa base personnelle ; base commune et `lecture-commune.db` sont ignorés.

### 11.10 Tests

Exemples et données de test : `\\SERVEUR\partage`, jamais un nom réel. Étape 1, sans serveur MySQL :

1. UNC : serveur et partage en casse différente, deux partages, `partage2`, adresse IP, `\\?\UNC\`, barres `/`, préfixe le plus long ; suite en casse
   différente, accents NFC et NFD, exact prioritaire, ambigu ; `..`, segment vide, octet nul ; lettre de lecteur et chemin `/`.
2. États : présent, absent, disque non monté, sans correspondance, avec les réponses de 11.4, pour un administrateur et un compte limité.
3. Périmètre : livre converti hors du dossier partagé, casse différente du dossier partagé, lien vers l'extérieur ; liste sans livre visible.
4. Écriture inverse : texte inchangé gardé, chemin nouveau en UNC, nom interdit sous Windows.
5. Proposition et aperçu sur une arborescence fabriquée ; rien d'enregistré ; limites de temps et d'accès.
6. Secret : mauvaise clé, texte déplacé vers un autre serveur, droits `0600`, clé illisible, serveur imposé différent.
7. Fuite : un mot de passe fictif reconnaissable est cherché dans réponses, événements, journal, rapports, `Debug`, fichiers de `/data` et MCP, y compris
   après un échec de connexion et un JSON invalide.
8. Droits : chaque `base_*` pour un compte ordinaire et par MCP ; classement de toutes les commandes `ecrit: true`.
9. Avancement : administrateur qui suit ComicRack (lecture d'un côté puis de l'autre, « non lu » de chaque côté), second administrateur en `409`, autre
   compte à zéro, reprise depuis la base personnelle.
10. Port fermé : démarrage, `/sante`, `503`, pas de repli sur SQLite.

Étape 1, avec `COMICRUST_TEST_MYSQL` (garde `test_mysql_url`, base au nom contenant « test » ; ignorés sinon ; un verrou par binaire ; MySQL 8 en CI,
MariaDB en local), tables `comics` et `changes` fabriquées :

11. Lecture seule : écritures et DDL refusés par le serveur, par `update_books`, `delete_books` et `Store` ; base identique après `base_tester`,
    `base_definir`, lecture et `marquer_lecture`.
12. ComicRack ouvert, simulé par une seconde connexion qui suit son protocole de compteurs : ajout, modification, suppression vus par deux comptes ;
    conflit d'écriture ; écho sans boucle.
13. Lecture et écriture : seuls l'élément modifié et les compteurs changent, `File` identique au caractère près ; relocalisation en UNC.
14. Relais TCP coupé puis rétabli : `503`, avancement noté, rattrapage des suppressions.
15. Mesures : 20 000 livres, 2 000 dossiers ; premier chargement et mémoire avec 1 puis 5 comptes.

Étape 2 :

16. SQLite vers MySQL et retour : empreintes identiques (UTF-8 sur 4 octets, textes de plus de 64 Kio, `NULL` et texte vide, listes imbriquées), source
    identique, avancement rendu ; texte trop long : jamais de bascule.
17. Cible non vide, repère d'une autre migration, source modifiée avant la bascule, source égale à la cible.
18. Import et fusion depuis `comics` et `ComicDb.xml`, relancés sans doublon ; annulation, coupure et reprise à chaque étape.
19. Base partagée en forme Windows : l'analyse depuis le conteneur reconnaît les livres sans doublon ; analyses concurrentes en `409`, verrou rendu après
    coupure ; conflit de listes en `409`.

### 11.11 Écriture des fiches dans la base de ComicRack (`docker-v0.4.0`)

Choix explicite d'un administrateur, jamais actif de lui-même : désactivé par défaut et sur un réglage venu de la 0.3.0. Cette section l'emporte
sur ce qui est dit plus haut de la 0.3.0.

**Ce qui est écrit.** Seulement des `UPDATE` d'une ligne existante de `comics` (`data`, `update_counter`) et du compteur de `changes`, comme le fait
ComicRack. Dans `data`, seuls les éléments demandés changent ; tout le reste, éléments inconnus compris, est gardé à l'octet près et contrôlé avant
l'écriture. Un champ de ComicInfo modifié met aussi `ComicInfoIsDirty` à vrai, comme ComicRack.

| Écrit | Jamais écrit |
|---|---|
| champs de la fenêtre « Infos », valeurs personnalisées, pages | page courante, dernière page lue, date et nombre d'ouvertures |
| chemin du fichier, seul, quand un script le déplace ; taille et date de modification, quand il le réécrit | date de création du fichier, ajout ou suppression de livre, tables, marque « manquant » |
| | listes, `ComicDb.xml`, dossiers |

Chemin déplacé : converti en forme de la base (11.4) **avant** de toucher au fichier. Aucune ligne ne convient, nom interdit sous Windows ou chemin
Windows de plus de 259 caractères : ce livre est refusé, son fichier ne bouge pas.

**Fiche changée entre-temps.** Une fiche n'est écrite que si elle a encore le compteur que le compte voyait, et si son texte n'a pas bougé depuis sa
relecture : l'`UPDATE` porte ces deux conditions, dans sa transaction. Sinon rien n'est écrit pour ce livre, il est rendu en erreur, et la bibliothèque est relue. Le texte
enregistré est relu avant validation : une base qui ne sait pas garder un caractère annule l'écriture.

**Connexion.** Toutes les sessions restent `READ ONLY`. L'écriture d'une fiche ouvre une seule transaction `READ WRITE`, le temps de cette fiche.

**`base_lire`** : `ecriture` dit si le mode est actif ; `ecriturePossible` vaut maintenant toujours `true` (`false` : serveur 0.3.0).

**`base_tester`** avec `cible: "comicrack"` gagne `"ecriture": {"possible": bool, "motif": string|null}` : l'utilisateur MySQL peut-il modifier les fiches ?
`motif` est le texte à montrer si `possible` est faux. Contrôlé par des `UPDATE` qui ne visent aucune ligne (`WHERE 1 = 0`), dans une transaction
annulée : rien n'est écrit. Absent pour `autonome`.

**`base_definir`** `{…,"ecriture": true,"confirmerEcriture": true}` :

- `400` sans `confirmerEcriture: true` si le mode n'était pas actif, ou si le serveur, le port, la base ou la `cible` change. Réenregistrer le même réglage déjà
  confirmé ne le redemande pas (l'envoyer quand même est permis).
- `400` si l'utilisateur MySQL n'a pas les droits, si les tables ne sont pas en InnoDB, ou si `changes` n'a pas la ligne de ComicRack. `message` donne la
  raison ; rien n'est enregistré, l'ancien réglage reste.
- `ecriture: false` : retour immédiat à la lecture seule.

**`capacites.base`** gagne `fichesSeulement: bool`. Administrateur, mode actif :

```
{"source": "commune", "cible": "comicrack", "modifiable": true, "fichesSeulement": true,
 "listesModifiables": false, "analyse": false, "motif": "La base de ComicRack ne reçoit que des modifications de fiches : …"}
```

`fichesSeulement: true` : montrer « Modifier les infos », cacher retrait, relocalisation, dossiers, analyse et listes ; `motif` est le texte à montrer pour ces
actions. Sinon `fichesSeulement` vaut `false`. Compte non administrateur : rien ne change (`modifiable: false`).

**Commandes ouvertes** à l'administrateur dans ce mode : `appliquer_modifications`, et « Annuler » de ces modifications. `ajouter_dossier`, `retirer_dossier`,
`lancer_scan`, `proposer_fichier`, `chercher_manquants`, `appliquer_relocalisations`, `preparer_retrait`, `retirer_livres` et les listes restent en `403`.
Par MCP, aucune fiche ne se modifie dans ce mode (11.8).

**`lire_fiches`** rend en plus, dans ce mode, `"versions": {"<id>": number}`. Le front le garde tel quel et le renvoie dans la demande de
**`appliquer_modifications`** : `{"demande": {"ids", "champs", "pages"?, "versions"?, …}}`. Une fiche changée dans ComicRack pendant que la fenêtre
était ouverte est alors refusée. Sans `versions`, la comparaison part de la fiche affichée au moment d'enregistrer.

La réponse garde sa forme (`BilanOperation`) : `200`, `complet: false`, et le livre refusé a `"statut": "erreur"` avec
`"message": "Fiche modifiée dans ComicRack entre-temps : non écrite. La rouvrir, puis recommencer."` ; les autres livres sont écrits. Droit retiré après coup :
même forme, avec le motif.

**« Annuler la dernière action »** remet les champs modifiés, si chaque fiche est encore celle qui a été écrite. Sinon l'action est refusée et
retirée de l'historique, sans rien écrire. Avec ComicRack ouvert c'est fréquent : il réécrit lui-même une fiche qu'il vient de recevoir.

Les fiches s'écrivent une par une : fichier et fiche d'un livre sont annulés **ensemble**, livre par livre. Si l'un d'eux est refusé en cours de route,
son fichier est remis où la fiche le dit, et les autres livres sont annulés. La réponse est alors `ok: false`, `livres` donne les livres annulés, et
`message` nomme les autres : changés entre-temps, ils ne s'annuleront plus ; momentanément refusés (fiche occupée, base arrêtée), ils restent dans
l'historique, « Annuler » peut être relancé pour eux seuls.

**Serveur coupé pendant un déplacement**, entre le fichier et sa fiche : les déplacements en cours sont notés dans le profil
(`deplacements-en-cours.json`), avec la bibliothèque concernée. À l'ouverture suivante de cette bibliothèque, le fichier est remis où la fiche le dit, sans
écrire la fiche, remplacer un fichier ni créer un dossier. Rien n'est touché, la note reste et le journal du serveur donne les chemins si :

- le disque de destination n'est pas monté (dossier absent, ou racine de bibliothèque vide) ;
- les scripts ne peuvent pas modifier les fichiers (`COMICRUST_SCRIPTS_ACTIFS=0` ou `COMICRUST_ECRITURE_BIBLIOTHEQUE=0`) ;
- la note vient d'une version qui n'y inscrivait pas la bibliothèque.

Nouvel essai à l'ouverture suivante, sauf dans le dernier cas : à vérifier à la main. D'ici là, le livre apparaît absent.

**Droits MySQL**, à la place de ceux de la lecture seule :

```sql
-- Remplacer comicrack (nom de la base), 192.0.2.10 (adresse du serveur Docker vue par MySQL) et le mot de passe.
CREATE USER 'comicrust'@'192.0.2.10' IDENTIFIED BY 'mot-de-passe-a-choisir';
GRANT SELECT, UPDATE (data, update_counter) ON comicrack.comics  TO 'comicrust'@'192.0.2.10';
GRANT SELECT, UPDATE (update_counter)       ON comicrack.changes TO 'comicrust'@'192.0.2.10';
```

Ni `INSERT`, ni `DELETE`, ni `CREATE`, `ALTER` ou `DROP` : inutiles, et leur absence protège la base même en cas de défaut. En lecture seule :
`GRANT SELECT` sur les deux tables.

**Bilan des listes d'un compte limité.** Le nombre de livres noté par ComicRack ne lui est pas connu : `nbComicrack` est **absent** des nœuds de `arbre_listes`, et
`bilan_listes` ne donne ni ce nombre ni « ≠ ». Le front n'affiche rien à sa place.

**Ancien mot de passe.** Le mot de passe chiffré est retiré de `base-commune.json` et de `migration.json` une fois que MySQL a **accepté** celui de
`COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER` pour le même serveur, le même port et le même utilisateur. Essai au démarrage, puis chaque minute ; le reste du
réglage ne change pas. Fichier illisible, vide ou au contenu faux, autre serveur, MySQL arrêté : rien n'est retiré. Revenir ensuite à un mot de passe
saisi demande de le saisir de nouveau.

## 12. Scripts Python (`docker-v0.4.0`)

Commandes, types et événements : ceux de l'application ([ipc-scripts.md](../tauri/ipc-scripts.md)), avec les différences ci-dessous.
Guide des scripts : [scripts.md](../scripts.md). Mise en service : [INSTALLATION.md](INSTALLATION.md), section 7.

### 12.1 Qui et quand

- `COMICRUST_SCRIPTS_ACTIFS=1` **et** compte administrateur **et** session web. Sinon, aucune commande `script_*`, `scripts_*` ou de traduction (12.10) ne répond.
- Refus, dans cet ordre : `403` par MCP (toujours) ; `501` si les scripts ne sont pas activés ; `403` pour un compte non administrateur ;
  `501` si le serveur ne peut pas les enfermer (12.5) ou n'a pas Python.
- Un script interactif à la fois par compte, trois à la fois pour tout le serveur (`409` au-delà, avec le motif).
- Script arrêté d'office : compte supprimé, droits ou bibliothèque du compte changés (`dossiers-partages-modifies` ou `bibliotheque-remplacee` ;
  pas de `script:fin`), 30 minutes sans réponse à une question, délai maximal (`COMICRUST_SCRIPTS_DELAI`, temps d'attente des réponses non compté),
  mémoire dépassée, arrêt du conteneur.
- Fermer l'onglet n'arrête pas le script : il se retrouve avec `script_etat`.

### 12.2 `capacites`

```
"scriptsActifs": bool,
"scripts": null | {"motif"?: string, "ecritureFichiers": bool, "motifFichiers"?: string, "sansProtection": bool}
```

- `scriptsActifs` : tout ce qui suit est utilisable par ce compte. Toujours faux par MCP.
- `scripts: null` : scripts non activés, compte non administrateur ou MCP ; l'interface ne montre rien.
- `scripts.motif` (avec `scriptsActifs: false`) : pourquoi ils sont indisponibles alors qu'ils sont activés ; à montrer à l'administrateur.
- `ecritureFichiers` : les scripts peuvent modifier, renommer et déplacer les fichiers des livres ; sinon `motifFichiers` dit pourquoi.
- `indisponibles` ne cite `script_*`, `scripts_*` et les commandes de traduction que si ce compte ne peut pas les employer (`scripts_auto` toujours).
- `sansProtection` : scripts lancés sans enfermement (12.5) ; l'interface l'affiche.
- `ecritureBibliotheque` reste `false` : il concerne les commandes de fichiers de l'interface, toujours indisponibles.

### 12.3 Commandes

| Commande | Différence avec l'application |
|---|---|
| `scripts_lister`, `scripts_recharger`, `scripts_activer` | champs en plus, voir dessous ; `python.chemin` et `auto` sans objet (`auto` toujours faux) |
| `script_lancer` | `403` avant tout travail si le script ne sert qu'à modifier des fichiers et que `ecritureFichiers` est faux |
| `script_repondre`, `script_vignettes_voulues`, `script_arreter`, `script_apercu` | aucune |
| `script_appliquer` | `403` si les fiches ne sont pas modifiables ; chaque ligne interdite porte un `conflit` dès l'aperçu |
| `script_dossiers_vides`, `script_hook_editeur`, `script_reglages_lire`, `script_reglages_ecrire` | aucune |
| `scripts_auto` | `501` : pas d'automatisme |
| `scripts_maj_verifier`, `scripts_maj_installer` | voir 12.9 (`docker-v0.5.0`) |
| `lire_reglages_traduction`, `enregistrer_reglages_traduction`, `tester_traduction` | voir 12.10 (`docker-v0.5.0`) |

`EtatScripts` gagne `ecritureFichiers: bool` et `motifFichiers?: string`. `ecritureAutorisee` et `motifLectureSeule` ne parlent que des **fiches** :
s'il est faux, le script peut tourner, mais rien ne pourra être appliqué. L'interface l'annonce **avant** de lancer.

`InfoScript` gagne `origine: "fourni"|"personnel"` et `modifieFichiers?: true` (script fourni dont c'est le seul rôle : à griser si
`ecritureFichiers` est faux). `fichier` d'un script personnel commence par `perso/`. Un point d'entrée purement automatique (`NewBooks`…) n'est
pas listé. Deux points d'entrée de même identifiant : le script fourni est gardé, l'autre est signalé dans `avertissements`.

Commande propre au serveur :

**`script_etat`** `{"runId"?: string}` → `null` ou `{"runId","evenements": [{"nom","charge"}]}`. Sans `runId` : l'exécution en cours, sinon `null`. Après un
rechargement de page ou une reconnexion, le front remet à zéro sa fenêtre et rejoue `evenements` comme s'ils arrivaient : journal (500 dernières lignes),
dernière progression, adresses à ouvrir et textes à copier (tous, 20 au plus), question, formulaire ou liste encore sans réponse (mêmes `reqId`, vignettes comprises), fin, bilan.

**Choix d'un fichier ou d'un dossier** (contrôles `folder` et `file`) : `lister_repertoire` `{"chemin","pourScript": true}`. Racines rendues : celles de la
bibliothèque (`ecriture` selon `ecritureFichiers`) et le dossier de travail des scripts du compte (`genre: "travail"`, `ecriture: true`). Avec `save: true`,
ne proposer que les racines `ecriture: true`. `pourScript` est refusé comme les autres commandes de script. L'extraction n'est pas ouverte aux scripts.

### 12.4 Événements

Seul le compte qui a lancé le script les reçoit, dans tous ses onglets. En plus de ceux de l'application (sauf `scripts:auto`) :

| Événement | Charge | Effet dans le front |
|---|---|---|
| `script:ouvrir-url` | `{"runId","url"}` | montrer un lien à cliquer (`target="_blank"`, `rel="noopener noreferrer"`) : un navigateur bloque une fenêtre ouverte sans clic. Adresse http(s) déjà vérifiée ; ne rien ouvrir d'autre |
| `script:copier-texte` | `{"runId","texte"}` | copier, ou montrer le texte avec un bouton *Copier* (en HTTP, `navigator.clipboard` n'existe pas) |

Pour le script, `open_url` et `clipboard_set` rendent « fait » dès que la demande est transmise ; au-delà de 20 par exécution, elles sont ignorées.
Progressions limitées à 10 par seconde, leurs images à 2 par seconde et 512 Kio.

### 12.5 Enfermement

Un script est un programme quelconque, qui tourne sous le même utilisateur que le serveur. Il est lancé par un petit processus, le lanceur, qui l'enferme
(Landlock et filtre d'appels système) avant de démarrer Python :

| | Accès du script |
|---|---|
| Python, bibliothèques du système, certificats, `/app/scripts`, `/scripts` | lecture |
| scripts mis à jour (12.9), s'ils sont en service : le dossier de ce lot, à la place de `/app/scripts` | lecture |
| `/bd` et les autres racines de bibliothèque | lecture ; écriture seulement si `COMICRUST_ECRITURE_BIBLIOTHEQUE=1` |
| dossier de travail du compte, `/data/profils/<profil>/travail-scripts`, temporaire compris | lecture et écriture |
| reste de `/data`, `/run/secrets`, `/proc`, `/extraction`, `/tmp`, mémoire et signaux des autres processus | aucun |
| réseau | **ouvert** |

- Environnement neuf (ni variable du serveur, ni secret), aucun descripteur hérité, `no_new_privs`.
- Limites : mémoire (`COMICRUST_SCRIPTS_MEMOIRE`, par processus et au total), 64 processus, fichier de 8 Gio au plus. Tous les processus du script sont tués à
  sa fin, même détachés.
- Le module `comicrust.py` est écrit au démarrage du serveur dans `/data/serveur/scripts-python`, que les scripts ne peuvent que lire. Python n'importe rien du dossier de
  travail : un script n'y laisse pas de code pour le suivant.
- `os.chmod` sur un chemin est sans effet. Sans `COMICRUST_ECRITURE_BIBLIOTHEQUE=1`, droits, dates, propriétaire et attributs étendus ne changent pas non plus par un
  fichier ouvert (sans erreur).
- Refusés : mémoire partagée, sémaphores et files System V ou POSIX, `memfd_create`, `mmap` partagé anonyme (sans fichier), surveillance de dossiers (`inotify`,
  `fanotify`). Les verrous, files et `Pool` de `multiprocessing` ne fonctionnent donc pas ; employer `threading`.
- Un script fourni qui réécrit un livre passe par un fichier provisoire `.comicrust-provisoire-…` voisin, qui reprend droits et groupe de l'original. Script
  arrêté ou tué : le serveur retire les siens, et eux seuls. Arrêt brutal du serveur : il peut en rester un, à supprimer à la main.
- Noyau antérieur à 6.12 : un script ne peut envoyer un signal qu'à son propre groupe (`os.kill(0, …)`).
- Noyau sans Landlock (avant 5.13, ou désactivé), ou appels bloqués par Docker : scripts indisponibles, `scripts.motif` dit pourquoi.
  `COMICRUST_SCRIPTS_SANS_PROTECTION=1` les lance quand même **sans aucun enfermement**, avec un avertissement dans le journal à chaque démarrage et à chaque lancement.

### 12.6 Application des modifications

- Fiches : service des sections 3 et 11, avec les droits de la bibliothèque du compte. Les renommages demandés sont faits par le serveur, pas par le script.
- Chaque chemin, d'origine et d'arrivée, est vérifié à l'aperçu puis juste avant l'opération : dans une racine de bibliothèque, sans `..`, liens résolus, nom valable sous
  Windows. Un dossier qui existe avec une autre casse est réutilisé ; un fichier qui existe, même avec une autre casse, n'est **jamais** remplacé.
- Une valeur qui a changé depuis l'aperçu (ComicRack, autre administrateur) n'est pas écrasée : elle est laissée et citée dans le bilan.
- Fichier et fiche changent ensemble : si la fiche ne peut pas être écrite, le fichier revient à sa place.
- Un fichier que le script a réécrit lui-même (conversion en WebP) : à la fin du script, sa taille et sa date sont mises à jour dans la fiche,
  si la bibliothèque est modifiable ; le journal du script le dit. Ce que le script écrit lui-même dans `/bd` ne passe pas par les contrôles ci-dessus.
- Dossiers laissés vides : seulement sous une racine de bibliothèque, jamais la racine elle-même.

### 12.7 Réglages et secrets

Réglages et choix d'activation dans le profil du compte. Une valeur secrète (clé Comic Vine) est chiffrée avec la clé de la section 11.2 et liée au compte, au
script et à son nom ; rendue `"••••"`, jamais dans une réponse, un événement ou le journal du serveur. Clé perdue : à ressaisir. Le script, lui, la reçoit en clair.

### 12.8 Variables

| Variable | Défaut | Rôle |
|---|---|---|
| `COMICRUST_SCRIPTS_ACTIFS` | `0` | `1` : scripts ouverts aux administrateurs |
| `COMICRUST_ECRITURE_BIBLIOTHEQUE` | `0` | `1` : les scripts peuvent modifier les fichiers des livres (monter aussi `/bd` en écriture) |
| `COMICRUST_SCRIPTS` | `/scripts` | scripts personnels, facultatif, à monter en lecture seule ; modules partagés dans `lib/` |
| `COMICRUST_SCRIPTS_DELAI` | `240` | durée maximale d'un script, en minutes |
| `COMICRUST_SCRIPTS_MEMOIRE` | `2048` | mémoire maximale d'un script, en Mio |
| `COMICRUST_SCRIPTS_SANS_PROTECTION` | `0` | `1` : lancer sans enfermement si le noyau ne le permet pas (déconseillé) |
| `COMICRUST_PYTHON` | `python3` | interpréteur, sous `/usr` ou `/opt` |
| `COMICRUST_SCRIPTS_FOURNIS` | `/app/scripts` | scripts de l'image |

### 12.9 Mise à jour des scripts fournis (`docker-v0.5.0`)

Mêmes droits que les autres commandes de scripts (12.1), MCP refusé. Rien n'est cherché ni installé sans une de ces commandes.

Les scripts fournis viennent soit de l'**image**, soit d'un **lot** téléchargé de la branche `main` du dépôt officiel. Un lot est toujours complet et remplace ceux de
l'image en entier (modules partagés compris) : pas de choix fichier par fichier, contrairement à l'application Windows. Les scripts personnels et tous les réglages sont gardés.

| Commande | Arguments | Réponse |
|---|---|---|
| `scripts_maj_etat` | aucun | `EtatMajScripts`, sans accès à Internet |
| `scripts_maj_verifier` | aucun | `VerifScripts`, champs ci-dessous ; interroge GitHub |
| `scripts_maj_installer` | `{"versionLot": string}` : celle que `scripts_maj_verifier` vient d'annoncer | `{"bilan": {"versionLot", "installes": string[], "sauvegardes": []}, "etat": EtatScripts, "maj": EtatMajScripts}` |
| `scripts_maj_image` | aucun | `{"etat": EtatScripts, "maj": EtatMajScripts}` : revient aux scripts de l'image ; sans effet s'ils sont déjà en service |

```
EtatMajScripts = {
  "source": "image"|"miseAJour",       // scripts fournis en service
  "versionImage": string|null,         // lot livré avec l'image, ex. "2026.12.25.1"
  "versionInstallee": string|null,     // lot en service
  "avis"?: string                      // ex. : mise à jour abandonnée car un fichier a été modifié sur le disque ; à montrer
}
VerifScripts = {
  "versionLot": string,                // publiée
  "versionLotInstallee": string|null, "versionImage": string|null, "source": "image"|"miseAJour",
  "versionMinimale": string, "versionApplication": string,   // moteur de ComicRust (pas la version de l'image Docker) ; ne pas afficher
  "lotPlusAncien": bool,               // publié plus ancien que celui en service : rien à installer
  "scriptsAJour": bool,                // rien à installer : ne pas montrer « Mettre à jour »
  "aJour": number, "disponibles": number,                    // fichiers identiques ; fichiers changés, ajoutés ou retirés
  "changements": [{"chemin", "etat": "miseAJour"|"nouveau"|"retire", "taille": number, "coche": true, "nouvelleVersion": bool}]
}
```

- `changements` est à lire seulement (aucune case à cocher). `retire` : ce fichier de l'image ou du lot en service n'est plus publié ; il ne sera plus proposé.
- Un script en cours finit avec les fichiers qu'il a commencés ; le suivant prend les nouveaux. Aucune mise à jour n'est donc refusée à cause d'un script.
- `EtatScripts.avertissements` contient aussi `avis`. Une autre page ouverte, ou un autre administrateur, voit les nouveaux scripts à la prochaine lecture de la liste.
- Durée : 5 minutes au plus. `409` : une mise à jour est déjà en cours, la version publiée a changé depuis la recherche, elle n'est pas plus récente que celle en service, ou elle
  demande une version plus récente de ComicRust. `502` : GitHub injoignable ou en erreur, lot publié illisible ou non conforme. `500` : disque plein ou
  `/data` non inscriptible. Le texte de la réponse est à montrer ; dans tous les cas, rien n'a changé.
- `script_lancer` répond `409` si les scripts fournis viennent de changer ou si un fichier du lot est altéré : relire la liste (`scripts_lister`), puis relancer.

Rangement et sûreté :

- Dépôt officiel seulement (`https://raw.githubusercontent.com/imtheyoyo/ComicRust/main/scripts-exemples/`), sans variable pour le changer. Mêmes contrôles que sous
  Windows : HTTPS, manifeste, SHA-256 et taille de chaque fichier, chemins douteux refusés, tailles bornées, version minimale.
- Lot rangé dans `/data/serveur/scripts-maj/<version>-<aléa>/`, téléchargé et vérifié en entier dans un dossier provisoire, écrit sur le disque, puis mis en service par le
  remplacement d'un seul petit fichier (`actif`). Coupure à n'importe quel moment : l'ancien état ou le nouveau, jamais un mélange. Les restes sont retirés au démarrage.
- `/app/scripts` n'est jamais modifié. Un script lit le lot en service et rien d'autre de `/data/serveur`, sauf son module ; il ne peut écrire dans aucun des deux.
- Avant chaque lancement et à chaque lecture de la liste, le lot est relu : fichier changé, manquant, en trop, ou lien → lot abandonné, retour à l'image, `avis`.
- Au démarrage, le lot n'est gardé que s'il est **plus récent** que celui de l'image et convient à cette version de ComicRust ; sinon il est effacé.

### 12.10 Traduction automatique (`docker-v0.5.0`)

Fonctionnement, services et limites : [ipc-traduction.md](../tauri/ipc-traduction.md). `lire_reglages_traduction`, `enregistrer_reglages_traduction` et `tester_traduction` ont
les mêmes arguments et réponses que dans l'application. Mêmes droits que les scripts (12.1), MCP refusé.

- Réglage propre à chaque compte administrateur, désactivé par défaut, relu à chaque lancement de script. Services : `deepl`, `google`, `gratuit` ; leurs adresses sont fixes.
- Clés chiffrées comme les secrets des scripts (12.7), chacune liée au compte et à son service : elle ne se déchiffre pas pour un autre. Jamais dans une réponse, une erreur, un
  événement ou un journal. Une clé devenue illisible (clé de chiffrement perdue) est annoncée comme absente (`deeplDefinie: false`) : la saisir à nouveau.
- `400` : clé qui n'a pas la forme d'une clé (espace, accent, plus de 200 caractères). `502` : `tester_traduction` a échoué ; le texte dit pourquoi.
- La traduction est faite par le serveur, avant l'aperçu : le script ne voit ni la clé, ni le texte traduit. Arrêter le script abandonne aussitôt la traduction en cours.
- Échec du service ou plafond atteint : le texte d'origine est gardé et le journal du script porte un avertissement, sans le texte ni la clé.

## 13. Analyse périodique des dossiers (`docker-v0.5.0`)

Le serveur analyse de lui-même les dossiers surveillés, sans page ouverte ni session. Désactivée par défaut. Même analyse que « Analyser les dossiers »
(nouveaux livres, fichiers modifiés, déplacés, manquants, retrouvés), avec des garde-fous plus stricts (13.4). Aucun fichier de livre n'est modifié.

### 13.1 Quelle bibliothèque, qui règle

| Bibliothèque | Réglée par | Analysée |
|---|---|---|
| `personnelle` | le compte, administrateur ou non | dans la limite des dossiers partagés avec lui |
| `commune`, base de ComicRust (`cible: "autonome"`) | tout administrateur, un seul réglage pour le serveur | une fois par passage, quel que soit le nombre d'administrateurs |
| `commune`, base de ComicRack | personne : `disponible: false` | jamais, c'est ComicRack qui ajoute les livres |

- Le réglage de la bibliothèque personnelle est gardé, mais suspendu, tant que le compte utilise la bibliothèque commune.
- Le réglage de la commune est lié à sa base : si un administrateur règle un autre serveur ou une autre base, il revient à « jamais ».

### 13.2 Commandes

`POST /api/cmd/<nom>`, session web seulement. Par MCP : `403 : l'analyse automatique ne se règle pas par MCP.`

**`analyse_auto_lire`** `{}` → `AnalyseAuto`, pour tout compte :

```
AnalyseAuto   {"fuseau": {"nom": string|null, "maintenant": string},
               "personnelle": Bibliotheque, "commune": Bibliotheque|null}
Bibliotheque  {"disponible": bool, "motif": string|null, "modifiable": bool, "detaillee": bool,
               "planification": Planification,
               "etat": "inactive"|"planifiee"|"attente"|"enCours", "attente": string|null,
               "prochain": string|null, "dernier": Passage|null}
Planification {"frequence": "jamais"|"1h"|"6h"|"12h"|"quotidienne", "heure": "HH:MM"|null}
Passage       {"debut": string, "fin": string, "dureeSecondes": number,
               "resultat": "terminee"|"partielle"|"interrompue"|"echec", "message": string|null,
               "fichiers", "ajoutes", "misAJour", "deplaces", "retrouves", "manquants", "erreurs": number,
               "dossiersSautes": [{"dossier": string, "raison": "absent"|"illisible"|"vide"|"disparition",
                                   "livres": number, "message": string}], "autresSautes": number,
               "ignores": number}
```

- Les dates sont en ISO 8601 avec le décalage du serveur (`2027-01-05T03:30:00+01:00`). `fuseau.nom` : variable `TZ` ; `fuseau.maintenant` : l'heure
  du serveur, à montrer à côté du choix de l'heure.
- `commune: null` : aucune base commune, ou elle n'est pas ouverte à ce compte.
- `disponible: false` : pas d'analyse automatique en ce moment, `motif` est le texte à montrer (base de ComicRack ; compte qui utilise la
  bibliothèque commune ; bibliothèque pas encore configurée). `modifiable: false` : montrer le réglage sans permettre de le changer.
- `heure` : toujours présente pour `quotidienne`, `null` sinon.
- `etat` : `inactive` (jamais, ou `disponible: false`) ; `planifiee` ; `attente` (l'heure est passée, le serveur attend : `attente` dit
  pourquoi, `prochain` donne l'essai suivant) ; `enCours`.
- `resultat` : `partielle` si un dossier au moins a été sauté ; `interrompue` : l'analyse a cédé la place (13.3), ce qui est lu est gardé ;
  `echec` : `message` dit pourquoi. `dossiersSautes` : 50 au plus, `autresSautes` compte le reste. `livres` : livres connus de ce dossier que l'analyse n'a
  pas marqués manquants. `message` : texte prêt à afficher. `ignores` : fichiers de livres retirés de la bibliothèque, laissés de côté (13.4) ; absent d'un passage
  antérieur vaut `0`.
- `dernier` est la dernière tentative, échec compris.
- **Compte non administrateur, bibliothèque commune** : `detaillee: false`, `modifiable: false`, et `dernier` ne contient que `debut`, `fin` et
  `dureeSecondes` : ni nombre, ni dossier, ni message. `attente` et `motif` ne nomment jamais un dossier, un serveur ou un compte.

**`analyse_auto_definir`** `{"bibliotheque": "personnelle"|"commune", "planification": {"frequence", "heure"?}}` → `AnalyseAuto` à jour.

| Statut | Cas |
|---|---|
| `400` | bibliothèque ou fréquence inconnue, `heure` absente ou mal formée (`HH:MM`, de `00:00` à `23:59`) avec `quotidienne` |
| `403` | `commune` par un compte non administrateur ; par MCP |
| `409` | `disponible: false` (texte : `motif`) ; `jamais` reste toujours accepté |

Un nouveau réglage compte à partir de maintenant : « toutes les 6 heures » fait un premier passage dans 6 heures. Enregistrer le même réglage ne décale rien.
Choisir `jamais` arrête l'analyse automatique en cours de cette bibliothèque.

**Événement `analyse-auto-etat`** `{"bibliotheque": "personnelle"|"commune"}` : début, fin, attente ou réglage changé ; relire `analyse_auto_lire`.
Personnelle : au compte seulement. Commune : aux administrateurs et aux comptes qui l'utilisent. Les livres ajoutés, modifiés ou manquants
arrivent par l'événement habituel `bibliotheque-modifiee` (`origine: "externe"`), 5 secondes plus tard au plus ; il n'y a ni `scan-progression`, ni `scan-termine`.

### 13.3 Déroulement

- **Une seule analyse automatique à la fois** pour tout le serveur, en faible priorité (processeur et disque, un seul fichier lu à la fois). Lecture,
  recherche, listes et modification des fiches restent permises pendant ce temps.
- **Jamais avec** une analyse manuelle, un script, une vérification des fichiers, une opération d'édition ou une migration de la même bibliothèque. Si l'une d'elles est en
  cours, le passage est remis de 10 minutes. Il n'y a jamais plus d'un passage en attente par bibliothèque.
- **Elle cède la place** : lancer l'une d'elles, changer un dossier surveillé, les droits du compte ou la base commune arrête l'analyse automatique, qui garde ce
  qu'elle a lu et reprend 10 minutes plus tard. `409` si elle n'a pas pu s'arrêter en 15 secondes (disque muet). `lancer_scan_auto` répond `false` si elle est en cours.
- **Échec** (MySQL arrêté, par exemple) : rien n'est modifié ; nouvel essai après 10, 20, 40 puis 60 minutes, sans dépasser l'heure du passage suivant.
- **Redémarrage** : aucun passage pendant les 3 premières minutes. Des passages manqués pendant l'arrêt donnent un seul rattrapage.
- **Heure** : fuseau du conteneur (`TZ`, UTC sans elle). Une heure qui n'existe pas au passage à l'heure d'été est remplacée par la première qui existe ; une heure
  qui existe deux fois au retour à l'heure d'hiver ne compte qu'une fois. Horloge avancée : un seul rattrapage ; horloge reculée : le compte repart de la nouvelle heure.
- **Mémoire** : aucun profil n'est ouvert pour un compte absent. La bibliothèque n'est en mémoire que pendant son analyse.
- **Enregistré** dans `/data/serveur/analyses.json` (`0600`). Un compte supprimé y est oublié.
- **Journal** : une ligne par passage qui a changé quelque chose ; un échec ou un dossier sauté n'est écrit qu'une fois tant qu'il dure.

### 13.4 Garde-fous et livres retirés

Pendant une analyse automatique, périodique ou à l'ouverture d'une page, aucun livre n'est marqué manquant, et aucune fiche n'est déplacée vers un autre fichier, à cause :

- d'un dossier surveillé ou d'un sous-dossier **absent** ou **illisible** ;
- d'un dossier surveillé **vide** alors que la bibliothèque y connaît des livres (disque non monté) ;
- d'une **disparition massive** :
  - dans un dossier surveillé ou un de ses sous-dossiers directs : au moins 50 livres d'un coup, ou au moins 5 livres et 10 % des siens ;
  - dans n'importe quel dossier, à toute profondeur : tous ses livres d'un coup, s'il en avait au moins 5 (une série entière sur un disque absent d'un
    pool mergerfs) ; dans un dossier surveillé, dès le premier.

**Livre déplacé** (même nom, même taille, ailleurs) : reconnu, dossier entier renommé compris. Mais si son dossier d'origine a perdu trop de livres et que moins de la
moitié d'entre eux sont retrouvés, le fichier nouveau n'est peut-être qu'une copie : la fiche ne bouge pas, et ce fichier n'est pas ajouté non plus tant que le
dossier est signalé.

Juste avant l'enregistrement, chaque fichier absent est cherché de nouveau : revenu entre-temps, son livre n'est ni marqué manquant, ni déplacé.

Le dossier est annoncé dans `dossiersSautes`, à chaque passage tant que cela dure ; seul le plus haut dossier concerné est nommé. Si les fichiers ont vraiment été supprimés, l'analyse manuelle le constate : elle garde ses
propres seuils (200 livres, ou 20 livres et plus de la moitié). Une fiche corrigée à la main n'est jamais remplacée par le contenu du fichier.

**Ouverture d'une page** (`lancer_scan_auto`) : mêmes garde-fous que l'analyse périodique, à la vitesse de l'analyse manuelle. Les dossiers sautés ne sont pas comptés
dans `erreurs` ni `erreursTotal` de `scan-bilan` : ils sont dans `dossiersSautes`, de même forme que ci-dessus (`dossier`, `raison`, `livres`, `message`), champ
absent s'il n'y en a pas. `resume` et `texte` les annoncent aussi. `lancer_scan` n'a jamais ce champ.

**Livre retiré de la bibliothèque, fichier laissé sur le disque** : l'analyse automatique, et celle de l'ouverture d'une page (`lancer_scan_auto`), ne le ramènent pas.
`ignores` compte ces fichiers dans `dernier` ; ce n'est pas une anomalie.

- L'analyse demandée (`lancer_scan`) le reprend comme un nouveau livre. « Annuler » le retrait rend la même fiche. Dans les deux cas le fichier quitte la liste.
- Fichier rangé ailleurs dans un dossier surveillé : toujours reconnu comme retiré. Introuvable pendant 30 jours, alors que son dossier est lu : oublié.
- Fichier déjà absent au moment du retrait : pas retenu ; s'il revient, il est ajouté.
- Liste propre à chaque bibliothèque, dans sa base (table `comicrust_removed`, créée au premier retrait), et recopiée par une migration. La 0.4.0 et l'application Windows
  l'ignorent : un livre retiré depuis Windows dans une base partagée n'y est pas inscrit.
