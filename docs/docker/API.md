# Contrat de l'API web de ComicRust (version Docker)

Ce document fixe le contrat entre le serveur (`crates/comicrust-web`) et le front (`frontend`, mode « web »).
Il découle de `docs/docker/CONCEPTION.md` (sections 2.2, 2.3, 2.6 et 8). En cas de désaccord, ce fichier
fait foi pour la version `docker-v0.2.0` ; toute évolution se fait ici d'abord.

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
| `COMICRUST_ECRITURE_BIBLIOTHEQUE` | `0` | `1` autorise l'écriture dans les fichiers de la bibliothèque (non géré en v0.1.x) |
| `COMICRUST_URL_PUBLIQUE` | (vide) | URL publique, pour `Host`/`Origin` et le cookie `Secure` |
| `COMICRUST_SCRIPTS_ACTIFS` | `0` | scripts Python (désactivés en v0.1.x) |
| `COMICRUST_STATIQUE` | `/app/web` | dossier du front compilé |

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
