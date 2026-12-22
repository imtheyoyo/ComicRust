# Contrat de l'API web de ComicRust (version Docker)

Ce document fixe le contrat entre le serveur (`crates/comicrust-web`) et le front (`frontend`, mode « web »).
Il découle de `docs/docker/CONCEPTION.md` (sections 2.2, 2.3, 2.6 et 8). En cas de désaccord, ce fichier
fait foi pour la version `docker-v0.1.0` ; toute évolution se fait ici d'abord.

## 1. Principes

- Un seul binaire, `comicrust-web`, sert l'API JSON, les images, le flux d'événements et les fichiers statiques du front.
- Rien n'est accessible sans session, sauf `GET /sante`, `GET /api/etat-initial`, `POST /api/connexion`,
  `POST /api/premier-compte` (seulement tant qu'aucun compte n'existe) et les fichiers statiques du front.
- Tous les textes d'erreur sont en français, en `text/plain; charset=utf-8`, lisibles tels quels par le front.
- Les POST exigent `Content-Type: application/json` et l'en-tête `X-ComicRust: 1` (protection CSRF), en plus du
  contrôle de `Host` et d'`Origin`.
- Un compte = un profil : un dossier de données propre (`/data/profils/<identifiant>/`, base SQLite, préférences,
  récents, avancement de lecture, thèmes). Les fichiers de la bibliothèque sont partagés, en lecture seule.

## 2. Authentification et session

| Appel | Corps | Réponse |
|---|---|---|
| `GET /api/etat-initial` | | `200 {"configure": bool, "version": "x.y.z"}` : `configure` vaut `false` tant qu'aucun compte n'existe |
| `POST /api/premier-compte` | `{"identifiant","motDePasse"}` | `200 {"utilisateur":{"identifiant","admin":true}}` + cookie ; `409` si un compte existe déjà |
| `POST /api/connexion` | `{"identifiant","motDePasse"}` | `200 {"utilisateur":{"identifiant","admin"}}` + cookie ; `401` identifiants faux ; `429` trop d'essais (en-tête `Retry-After`) |
| `POST /api/deconnexion` | `{}` | `204`, cookie supprimé |
| `GET /api/session` | | `200 {"utilisateur":{...},"capacites":{...}}` ou `401` |

Cookie : `comicrust_session`, `HttpOnly`, `SameSite=Strict`, `Path=/`, `Secure` seulement si l'URL publique est en https.
Mot de passe : 10 caractères au minimum, empreinte `argon2id`.

Administration des comptes (réservée aux comptes `admin`, commandes ordinaires via `POST /api/cmd/<nom>`) :

- `comptes_lister` → `[{"identifiant","admin","cree"}]`
- `compte_creer` `{"identifiant","motDePasse","admin"}` → `null`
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
| `409` | opération déjà en cours |
| `429` | trop de requêtes |
| `500` | erreur interne (texte de l'erreur de la commande) |
| `501` | commande présente dans `commandes.txt` mais pas disponible dans la version Docker : texte « Cette fonction n'est pas disponible dans la version Docker. » |

Les commandes de `commandes/tauri_seul.txt` et celles marquées `local` dans le registre répondent `501`.

### Commandes propres au serveur

- `capacites` (sans argument) → `{"cible":"docker","version","utilisateur":{"identifiant","admin"},
  "ecritureBibliotheque":false,"scriptsActifs":false,"racines":[{"chemin","ecriture":bool,"libelle"}],
  "familles":["bibliotheque","lecteur",...],"indisponibles":["nom_commande",...]}`
- `lister_repertoire` `{"chemin": string|null}` → `{"chemin","parent": string|null,"racines":[...],
  "entrees":[{"nom","dossier":bool,"taille": number|null}]}`. Sans chemin : liste les racines. Refuse (`403`) tout
  chemin hors des racines déclarées. Sert au composant `NavigateurServeur` (choix d'un dossier ou d'un fichier).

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
- `GET /api/page/<jeton>/<index>?l=<largeur>` : page d'un livre ouvert, mêmes statuts que `cr-page` (404, 504).

Le serveur construit `Services` avec `BaseUrlImages::http("/api/couverture/", "/api/page/")` : les champs
`urlCouverture` et `urlBase` des réponses sont donc des chemins relatifs, utilisables tels quels (`urlBase + "/" + index`).
Elles exigent le cookie de session.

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
| `COMICRUST_ECRITURE_BIBLIOTHEQUE` | `0` | `1` autorise l'écriture dans les fichiers de la bibliothèque (non géré en v0.1.0) |
| `COMICRUST_URL_PUBLIQUE` | (vide) | URL publique, pour `Host`/`Origin` et le cookie `Secure` |
| `COMICRUST_SCRIPTS_ACTIFS` | `0` | scripts Python (désactivés en v0.1.0) |
| `COMICRUST_STATIQUE` | `/app/web` | dossier du front compilé |
| `COMICRUST_JOURNAL` | `info` | niveau de journal |

## 8. Bac à sable de chemins

Tout argument de chemin passe par un composant central, d'après `chemins:` du descripteur de la commande :
chemin absolu, canonicalisé, sans `..`, liens symboliques résolus, contenu dans une racine déclarée, en mode `Lecture`
(racines de bibliothèque et d'extraction) ou `Ecriture` (racine d'extraction seulement). Sinon `403`.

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
