# Installer ComicRust en Docker

Serveur web pour le réseau local : HTTP direct, sans proxy inverse, image `linux/amd64`.

> **Sécurité.** En HTTP, le mot de passe, le cookie de session et les jetons MCP circulent en clair.
> Ne pas exposer le port sur Internet (pas de redirection de port sur la box).
>
> Un navigateur partage les cookies entre tous les ports d'un même nom d'hôte : les autres services web du même serveur
> (`http://<serveur>:<autre port>`) reçoivent le cookie de session de ComicRust. N'y laisser que des services de confiance,
> ou donner à ComicRust un nom d'hôte à lui (par exemple `comicrust.local`).

## 1. Image

L'image `ghcr.io/imtheyoyo/comicrust` est publique : aucun compte ni jeton n'est nécessaire pour la tirer.

## 2. PUID et PGID

Le conteneur tourne sans droits root, sous le compte saisi dans `.env`. Choisir le compte de l'hôte qui doit
posséder les pages extraites, puis relever ses numéros :

```sh
id <utilisateur>     # uid=... -> PUID ; gid=... -> PGID
```

Ce compte doit pouvoir lire la bibliothèque et écrire dans les dossiers de données et d'extraction.
Sans `PUID` ou `PGID`, `docker compose` refuse de démarrer.

## 3. Lancement

1. Créer un dossier de pile et y copier `docker/compose.yaml` et `docker/.env.example` (renommé `.env`).
2. Créer les dossiers de données et d'extraction **avant** le premier lancement (sinon Docker les crée en root) :

```sh
sudo install -d -o <PUID> -g <PGID> /opt/comicrust/data /opt/comicrust/extraction
```

3. Remplir `.env` : `PUID`, `PGID`, `DOSSIER_DATA`, `DOSSIER_BD`, `DOSSIER_EXTRACTION`.
4. Démarrer et vérifier :

```sh
docker compose up -d
docker compose ps                       # état attendu : healthy
curl http://localhost:8080/sante        # ok
```

5. Relever le code d'installation, affiché dans le journal tant qu'aucun compte n'existe (il change à chaque démarrage) :

```sh
docker compose logs comicrust | grep "Code d'installation"
```

6. Ouvrir `http://<serveur>:8080` et créer le premier compte (administrateur) avec ce code. Mot de passe de
   10 caractères au minimum.

7. Créer les autres comptes : voir la section 4.

Dans Portainer (*Stacks*), coller `compose.yaml` et saisir les variables de `.env.example` dans *Environment variables*.

### Volumes

| Dans le conteneur | Contenu | Accès |
|---|---|---|
| `/data` | comptes, profils, bases | lecture et écriture, **à sauvegarder** |
| `/bd` | bibliothèque de BD | lecture seule |
| `/extraction` | pages extraites, un sous-dossier par livre, dans celui du compte s'il n'est pas administrateur | lecture et écriture |

Pour plusieurs bibliothèques : ajouter un volume `:ro` par dossier et lister les chemins du conteneur dans
`COMICRUST_BIBLIOTHEQUES`, séparés par `:`. Toutes les variables sont décrites dans [API.md](API.md), section 7.

## 4. Comptes et dossiers partagés

Un administrateur voit toute la bibliothèque. Tout autre compte ne voit que les dossiers qu'un administrateur lui partage.

**Créer un compte** : fenêtre « Compte », *Nouveau compte…*, identifiant et mot de passe (10 caractères au minimum), puis
cocher un ou plusieurs dossiers ou sous-dossiers. Un dossier coché comprend tout ce qu'il contient. La personne se connecte,
crée sa bibliothèque et n'a rien à ajouter : ses dossiers sont déjà surveillés et le premier scan part de lui-même (sinon, le
lancer).

**Changer les dossiers** : même fenêtre, *Dossiers…* en face du compte. L'effet est immédiat, même si la personne est en train
de lire. Ce qui sort de ses dossiers disparaît pour elle, sans être effacé : si le dossier est partagé de nouveau, elle retrouve
son avancement et ses listes. Après un ajout, elle lance le scan pour voir les nouveaux livres.

**Dossiers surveillés** : chaque compte peut retirer de sa surveillance un dossier partagé, ou l'y remettre. Quand un parent est
surveillé, ses sous-dossiers ne sont plus listés à part après un changement de partage. Si vous partagez un dossier plus large, il est
surveillé en entier, même si la personne avait retiré un de ses sous-dossiers.

**Pages extraites** : elles sont rangées dans un sous-dossier au nom du livre, dans le dossier choisi (sauf si celui-ci porte déjà ce
nom). Extraire de nouveau le même livre complète ce sous-dossier sans rien remplacer. Deux livres de même nom extraits au même
endroit partagent le sous-dossier : choisir deux dossiers différents pour les séparer.

Un compte non administrateur écrit dans son propre sous-dossier de `/extraction`, qui porte son nom (suivi
d'un numéro si ce nom a déjà servi). Un administrateur voit tout `/extraction`. Retirer un dossier n'efface
pas les pages que le compte en a déjà extraites : elles restent dans son sous-dossier ; les supprimer si besoin. Ces règles valent dans ComicRust : quiconque a
accès au partage réseau du NAS y voit ce que les droits du NAS lui permettent.

## 5. Mise à jour et retour arrière

Les étiquettes sont figées : rien ne change tant que `compose.yaml` n'est pas modifié. Il n'y a pas d'étiquette
`latest`.

```sh
docker compose stop
sudo cp -a /opt/comicrust/data /opt/comicrust/data.sauvegarde-0.1.0
# Changer l'étiquette dans compose.yaml : image: ghcr.io/imtheyoyo/comicrust:X.Y.Z
docker compose pull
docker compose up -d
```

Ne mettre à jour qu'après validation de la recette de la version. Retour arrière : remettre l'ancienne étiquette
et, si la version plus récente a modifié les données, restaurer la copie de `/data`.

### De la 0.1.1 à la 0.2.0

Suivre les commandes ci-dessus avec l'étiquette `0.2.0` et une sauvegarde nommée `data.sauvegarde-0.1.1`. Ensuite :

1. Se connecter avec un compte administrateur. Rien ne change pour ces comptes.
2. Ouvrir la fenêtre « Compte ». **Les autres comptes n'ont plus accès à aucun livre** tant que vous ne leur avez pas partagé de
   dossiers (*Dossiers…*). Leurs livres, listes et avancement sont conservés et reviennent avec les dossiers.
3. Les pages qu'ils avaient extraites directement dans `/extraction` ne leur sont plus visibles ; un administrateur ou le partage
   réseau y donnent accès. Chacun a maintenant son sous-dossier.

Retour à la 0.1.1 : remettre l'étiquette `0.1.1` et relancer. La 0.1.1 relit les données de la 0.2.0 sans erreur.

> **Attention.** La 0.1.1 ne connaît pas les restrictions : dès le retour, **chaque compte voit de nouveau toute la
> bibliothèque et tout `/extraction`**, y compris les livres qui lui étaient masqués. Si ce n'est pas acceptable, supprimer
> ces comptes ou changer leur mot de passe avant le retour.

De plus, dès qu'elle modifie un compte, un mot de passe ou un jeton, la 0.1.1 réécrit `comptes.json` sans les dossiers partagés.
En revenant ensuite à la 0.2.0, les comptes concernés repartent sans accès (à partager de nouveau) et reçoivent un nouveau
sous-dossier d'extraction.

### De la 0.1.0 à la 0.1.1

Suivre les commandes ci-dessus (sauvegarde comprise) avec l'étiquette `0.1.1`. Rien à faire de plus : comptes,
bibliothèques, listes, avancement et préférences sont conservés. Il faut seulement se reconnecter.

Au premier démarrage, le serveur retire des profils ce qui y était copié : couvertures (recalculées à l'affichage dans
`/data/commun/couvertures`, commun aux comptes), thèmes livrés non modifiés et dossier `scripts-desactives`. Un thème
livré que vous avez modifié est gardé. Le journal indique le nombre de fichiers supprimés.

Retour à la 0.1.0 :

```sh
docker compose stop
# Remettre dans compose.yaml : image: ghcr.io/imtheyoyo/comicrust:0.1.0
docker compose up -d
```

La 0.1.0 relit les données de la 0.1.1 et recrée ses copies ; `/data/commun` ne lui sert pas et peut être supprimé. Pour
revenir exactement à l'état d'avant la mise à jour (ce qui a été fait depuis est alors perdu), restaurer la sauvegarde
avant `docker compose up -d` :

```sh
sudo mv /opt/comicrust/data /opt/comicrust/data.0.1.1
sudo cp -a /opt/comicrust/data.sauvegarde-0.1.0 /opt/comicrust/data
```

## 6. Pilotage par une IA (MCP)

Le serveur expose `POST /mcp` sur le même port ([API.md](API.md), section 9). Chaque jeton reprend les droits et le
profil de son compte. Sans jeton, le point d'accès répond `401`.

Le plus simple : dans l'interface, fenêtre « Compte », section des jetons MCP. Ou avec `curl` :

```sh
BASE=http://<serveur>:8080
TEMOINS=$(mktemp)
read -rs MDP     # mot de passe du compte (ni guillemet ni barre oblique inverse avec cette forme)
printf '{"identifiant":"%s","motDePasse":"%s"}' '<identifiant>' "$MDP" |
  curl -sS -c "$TEMOINS" -H 'Content-Type: application/json' -H 'X-ComicRust: 1' -d @- "$BASE/api/connexion"
curl -sS -b "$TEMOINS" -H 'Content-Type: application/json' -H 'X-ComicRust: 1' \
  -d '{"libelle":"assistant"}' "$BASE/api/cmd/jeton_creer"
rm -f "$TEMOINS"; unset MDP
```

La réponse contient `jeton`, **affiché cette seule fois**. Déclaration dans un client MCP « Streamable HTTP »,
par exemple Claude Code :

```sh
claude mcp add --transport http comicrust http://<serveur>:8080/mcp --header "Authorization: Bearer <jeton>"
```

Outils disponibles : `lister_commandes` et `executer_commande`. Les comptes et les jetons ne sont pas gérables par
MCP ; il n'y a ni capture d'écran ni clic. Révocation : `jetons_lister`, puis `jeton_supprimer` avec l'`id`.
Changer le mot de passe du compte révoque aussi tous ses jetons.

## 7. Dépannage

| Symptôme | Piste |
|---|---|
| `denied` ou `unauthorized` au tirage | vérifier l'étiquette ; sinon `docker logout ghcr.io` (ancien jeton expiré enregistré) |
| Erreur de droits sur `/data` au démarrage | le propriétaire du dossier ne correspond pas à `PUID:PGID` |
| Bibliothèque vide | lancer un scan depuis l'interface ; vérifier que `PUID` peut lire `DOSSIER_BD` |
| « Aucun dossier partagé : demandez à l'administrateur. » | un administrateur doit partager des dossiers avec ce compte (section 4) |
| Extraction impossible pour un compte non administrateur | `docker compose logs comicrust` : son sous-dossier de `/extraction` n'a pas pu être créé (droits, ou lien à sa place) ; corriger puis redémarrer |
| Accès refusé avec un nom DNS local (ex. `bd.maison.fr`) | saisir `COMICRUST_URL_PUBLIQUE` dans `.env` ([API.md](API.md), précisions de la section 3) |
| Pages extraites absentes de l'explorateur Windows alors qu'elles sont sur le serveur | Windows affiche une ancienne liste du partage réseau ; appuyer sur F5 ou rouvrir le dossier |
| Code d'installation refusé | reprendre le dernier affiché : `docker compose logs comicrust` (il change à chaque démarrage) |
| Conteneur `unhealthy` | `docker compose logs comicrust` |
