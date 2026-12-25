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

Pour deux bibliothèques : `docker/compose.partage2.yaml` monte `DOSSIER_BD2` sous `/bd2`. Au-delà : ajouter un volume `:ro` par dossier et lister les chemins du conteneur dans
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

### De la 0.2.0 à la 0.3.0

Suivre les commandes ci-dessus avec l'étiquette `0.3.0` et une sauvegarde nommée `data.sauvegarde-0.2.0`. Rien ne change
d'office : chaque compte garde sa bibliothèque personnelle, ses listes et son avancement. La bibliothèque commune MySQL est
facultative (section 6).

Retour à la 0.2.0 : remettre l'étiquette `0.2.0` et relancer **sans** `compose.mysql.yaml`.

- Chaque compte retrouve sa bibliothèque personnelle. Un compte qui n'a jamais utilisé que la commune revient à l'écran de
  premier démarrage.
- La bibliothèque commune et l'avancement qui s'y rattache sont ignorés, pas effacés : ils reviennent avec la 0.3.0. Pour emporter
  avant le retour les livres, les listes et votre avancement, migrer la commune vers votre bibliothèque personnelle (section 6).
- Une bibliothèque personnelle remplacée par une migration est gardée dans le profil, sous le nom `comicrust.avant-<date>.db`.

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

## 6. Bibliothèque commune MySQL (facultatif)

Une bibliothèque partagée par les comptes qui la choisissent. Deux bases possibles :

- **celle de ComicRack**, toujours en lecture seule. ComicRack continue de s'en servir ; ses changements arrivent en quelques
  secondes ;
- **celle de ComicRust**, modifiée et analysée par les administrateurs, consultée par les autres comptes.

Dans les deux cas, chaque compte garde son avancement de lecture et ne voit que ses dossiers partagés. Rien n'est jamais écrit dans
la base de ComicRack, avancement compris. La liaison MySQL n'est pas chiffrée : réseau local de confiance seulement.

> **Deux bases distinctes.** Pour « Celle de ComicRust », ne jamais donner le nom de la base de ComicRack : créer une base à part,
> vide. ComicRust refuse une base qui contient les tables de ComicRack, et n'y crée rien. Un utilisateur MySQL limité à `SELECT` sur la base de
> ComicRack est une seconde protection.

### Utilisateur MySQL

Créer un utilisateur réservé à ComicRust, avec un mot de passe qui ne sert nulle part ailleurs :

```sql
-- Base de ComicRack : lecture seulement
CREATE USER 'comicrust_lecture'@'<adresse>' IDENTIFIED BY '<mot de passe>';
GRANT SELECT ON `<base de ComicRack>`.* TO 'comicrust_lecture'@'<adresse>';

-- Base de ComicRust : base à part, créée vide
CREATE DATABASE comicrust CHARACTER SET utf8mb4;
CREATE USER 'comicrust'@'<adresse>' IDENTIFIED BY '<autre mot de passe>';
GRANT SELECT, INSERT, UPDATE, DELETE, CREATE, ALTER, INDEX, DROP ON comicrust.* TO 'comicrust'@'<adresse>';
```

`<adresse>` est celle que MySQL voit arriver :

| MySQL tourne sur | Adresse vue par MySQL | `MYSQL_SERVEUR` |
|---|---|---|
| une autre machine (PC, NAS) | adresse IP du serveur Docker | `<adresse de cette machine>:3306` |
| le serveur Docker, hors conteneur | adresse du conteneur, qui peut changer : autoriser son réseau, ex. `'172.18.%'` | adresse IP du serveur sur le réseau local, pas `localhost` |
| un conteneur de la même pile | adresse du conteneur : `'%'`, sans publier le port 3306 | `<nom du service>:3306` |

En cas de doute, tester la connexion dans l'interface : MySQL cite l'adresse refusée (`Access denied for user '...'@'<adresse>'` ou
`Host '<adresse>' is not allowed`). MySQL doit aussi écouter sur le réseau (`bind-address`) et le pare-feu de sa machine laisser
passer le serveur Docker sur le port 3306.

### Mémoire

Chaque compte connecté sur la bibliothèque commune en garde une copie en mémoire, réduite à ce qu'il peut voir. Mesuré sur le
programme seul, avec 20 000 livres de 30 pages, tous partagés avec chacun des comptes :

| Situation | Fiches courantes (55 Mio) | Fiches à long résumé (109 Mio) |
|---|---|---|
| 1 compte | 255 Mio, pic 280 | 310 Mio, pic 345 |
| 5 comptes ouverts l'un après l'autre | 565 Mio, pic 630 | 850 Mio, pic 925 |
| 5 comptes ouverts ensemble après un redémarrage | 600 à 635 Mio, pic 725 | 930 Mio, pic 990 |
| les 20 000 fiches modifiées d'un coup dans ComicRack, 5 comptes ouverts | 735 à 870 Mio, pic 1 085 | 1 090 Mio, pic 1 370 |

Pour 20 000 livres et 5 comptes, prévoir **1,5 Gio**, ou **2 Gio** avec des fiches très longues. Ne pas fixer de limite Docker (`mem_limit`) plus
basse : le conteneur serait arrêté pendant une modification en masse. Une migration n'est pas comprise dans ces mesures. Les comptes chargent la base l'un après
l'autre : ouverts ensemble, le dernier attend quelques secondes. Un profil ouvert reste en mémoire jusqu'au redémarrage du conteneur.

### Mot de passe

**Conseillé : fichier secret Docker.** Un petit fichier du serveur Docker contient le mot de passe MySQL, et rien d'autre. Le conteneur le
lit à chaque connexion. Le mot de passe ne passe alors ni par le navigateur, ni par `/data`, ni par le fichier compose.

#### Exemple complet

Toutes les valeurs sont fictives : les remplacer par les vôtres, partout où elles reviennent.

| Élément | Valeur de l'exemple | Où la trouver |
|---|---|---|
| Dossier de la pile (`compose.yaml` et `.env`) | `/opt/comicrust` | dossier créé à l'installation |
| `PUID` et `PGID` | `1000` et `1000` | déjà dans `.env` |
| Serveur MySQL | `192.168.0.50`, port `3306` | adresse de la machine où tourne MySQL ; jamais `localhost` |
| Utilisateur MySQL | `comicrust_lecture` | créé plus haut, « Utilisateur MySQL » |
| Mot de passe de cet utilisateur | `Exemple-A-Remplacer` | celui choisi dans `CREATE USER` |
| Base de ComicRack | `comicrack` | nom de la base dans MySQL |

**Étape 1. Créer le fichier du mot de passe**, sur le serveur Docker, en SSH :

```sh
sudo install -d -m 700 -o 1000 -g 1000 /opt/comicrust/secrets
sudo install -m 400 -o 1000 -g 1000 /dev/null /opt/comicrust/secrets/mysql
sudo nano /opt/comicrust/secrets/mysql
```

Les deux premières commandes créent un dossier et un fichier vide que seul le compte `1000` (votre `PUID`) peut lire. Dans `nano`, taper le mot
de passe et rien d'autre, puis `Ctrl+O`, `Entrée` pour enregistrer et `Ctrl+X` pour quitter. Le fichier contient une seule ligne :

```
Exemple-A-Remplacer
```

Ni guillemets, ni espace, ni `motdepasse=` devant. Les caractères spéciaux (`$`, `#`, `;`…) s'écrivent tels quels.

Contrôler, sans afficher le mot de passe :

```sh
sudo ls -ln /opt/comicrust/secrets/mysql
```

La ligne doit commencer par `-r--------` et montrer deux fois `1000` : `-r-------- 1 1000 1000 20 … /opt/comicrust/secrets/mysql`. La taille
(ici `20`) est le nombre de caractères du mot de passe, plus un pour la fin de ligne ; une lettre accentuée compte double.

**Étape 2. Déclarer ce fichier.** Suivre **A** ou **B**, pas les deux.

**A. Pile gérée en ligne de commande.** Copier `docker/compose.mysql.yaml` dans `/opt/comicrust`, à côté de `compose.yaml`. Ne pas le modifier.
Ajouter à la fin de `/opt/comicrust/.env` :

```sh
MYSQL_SERVEUR=192.168.0.50:3306
SECRET_MYSQL=/opt/comicrust/secrets/mysql
COMPOSE_FILE=compose.yaml:compose.mysql.yaml
```

- `SECRET_MYSQL` est le **chemin** du fichier, pas le mot de passe.
- `COMPOSE_FILE` évite de répéter `-f compose.yaml -f compose.mysql.yaml` à chaque commande. Avec un deuxième partage, y ajouter
  `:compose.partage2.yaml` (section 3).

**B. Pile gérée dans Portainer, ou un seul fichier compose.** Ajouter les lignes marquées `# ajout` au service `comicrust`, sous les
rubriques `environment` et `volumes` qui existent déjà :

```yaml
services:
  comicrust:
    # … lignes existantes …
    environment:
      # … lignes existantes …
      COMICRUST_MYSQL_SERVEUR: "192.168.0.50:3306"                               # ajout
      COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER: /run/secrets/mysql_comicrust         # ajout, ne pas changer
    volumes:
      # … lignes existantes …
      - type: bind                                                               # ajout
        source: /opt/comicrust/secrets/mysql      # fichier de l'étape 1         # ajout
        target: /run/secrets/mysql_comicrust      # ne pas changer               # ajout
        read_only: true                                                          # ajout
        bind:                                                                    # ajout
          create_host_path: false                                                # ajout
```

Ne pas écrire une deuxième fois `environment:` ou `volumes:`.

**Étape 3. Recréer le conteneur.** Un simple redémarrage ne suffit pas la première fois.

- **A**, dans `/opt/comicrust` : `docker compose up -d`, puis `docker compose ps` (état attendu : `healthy`).
- **B** : *Update the stack*.

**Étape 4. Vérifier.** Dans ComicRust, compte administrateur : *Réglages*, « Bibliothèque de mon compte », *Bibliothèque commune du serveur…*

- La fenêtre affiche « **Mot de passe : fichier secret Docker** » et `192.168.0.50:3306`. Le champ du mot de passe a disparu.
- Saisir l'utilisateur `comicrust_lecture` et la base `comicrack` si les champs sont vides, puis *Tester la connexion*.

#### Le mot de passe était déjà saisi dans l'interface

Suivre les mêmes étapes, avec dans `MYSQL_SERVEUR` la même adresse que dans le champ « Serveur ». Les autres réglages sont gardés et le fichier
passe aussitôt avant le mot de passe saisi.

L'ancien mot de passe reste toutefois, chiffré, dans `/data` et dans ses sauvegardes. Pour qu'il ne serve plus à rien, le changer dans
MySQL, puis écrire le nouveau dans le fichier secret seulement :

```sql
ALTER USER 'comicrust_lecture'@'<adresse>' IDENTIFIED BY '<nouveau mot de passe>';
```

#### Changer le mot de passe plus tard

Le changer dans MySQL, puis dans le fichier avec `sudo nano`, et relancer le conteneur : `docker compose restart comicrust`, ou *Restart* dans
Portainer.

#### En cas d'erreur

| Message ou symptôme | Cause et correction |
|---|---|
| La fenêtre propose encore de saisir un mot de passe | le fichier n'est pas déclaré : étape 2, puis **recréer** le conteneur (étape 3) |
| `saisir MYSQL_SERVEUR dans .env` ou `saisir SECRET_MYSQL dans .env` | variable absente de `.env`, ou commande lancée depuis un autre dossier |
| Le conteneur ne démarre pas, `bind source path does not exist` | chemin du fichier inexact, ou fichier non créé (étape 1) |
| « Le fichier est déclaré, mais le serveur ne peut pas le lire » | propriétaire différent de `PUID` et `PGID` : refaire le contrôle de l'étape 1 |
| « n'est envoyé qu'au serveur … » | le serveur choisi n'est pas celui de `MYSQL_SERVEUR` : écrire la même adresse aux deux endroits |
| `Access denied for user` | mot de passe inexact dans le fichier, ou adresse non autorisée dans MySQL (« Utilisateur MySQL » plus haut) |

#### Un seul mot de passe à la fois

Il n'y a qu'un fichier secret. Si ComicRust passe de la base de ComicRack à la sienne sur le même serveur MySQL, changer le contenu du fichier, ou
donner aux deux utilisateurs le même mot de passe. Une migration entre ces deux bases emploie aussi ce seul mot de passe.

#### Sinon : saisie dans l'interface

Le mot de passe est chiffré dans `/data/serveur`, à côté de sa clé : qui copie tout `/data` peut le déchiffrer.
`COMICRUST_CLE_FICHIER` permet de ranger la clé ailleurs ([API.md](API.md), section 11.9).

### Réglage

Avec un compte administrateur : *Réglages*, « Bibliothèque de mon compte », *Bibliothèque commune du serveur…*

1. **Base** : ComicRack ou ComicRust, serveur, utilisateur, nom de la base, puis *Tester la connexion* (n'écrit rien).
2. **Dossiers** (base de ComicRack) : ComicRack enregistre des chemins Windows. Chaque partage est relié au dossier du conteneur où il est monté :

   | Chemin dans la base | Dossier de l'hôte | Dossier du serveur ComicRust |
   |---|---|---|
   | `\\SERVEUR\partage` | `DOSSIER_BD` | `/bd` |
   | `\\SERVEUR\archives` (s'il y a un deuxième partage) | `DOSSIER_BD2` | `/bd2` |

   *Proposer automatiquement* compare la base et les dossiers montés ; *Vérifier les chemins* compte les fichiers trouvés. Le nom du serveur, son adresse
   IP et une lettre de lecteur (`Z:\`) sont des chemins différents : une ligne pour chacun. Pour un troisième partage, ajouter un volume `:ro` et
   son chemin dans `COMICRUST_BIBLIOTHEQUES`.
3. **Listes de ComicRack** : elles ne sont pas dans MySQL mais dans `ComicDb.xml`. Fermer ComicRack, copier ce fichier (sous Windows,
   `%APPDATA%\cYo\ComicRack Community Edition\ComicDb.xml`) dans un dossier de la bibliothèque,
   puis le choisir. L'interface montre la date de cette copie. Pour actualiser les listes, remplacer la copie : elle est relue d'elle-même.
4. **Ouvrir aux comptes non administrateurs**, si voulu. Enregistrer.

Chaque compte choisit ensuite sa bibliothèque dans ses réglages ; personne n'est basculé d'office. Un seul administrateur peut déclarer sien
l'avancement de ComicRack ; tous les autres comptes partent de zéro.

Si MySQL s'arrête, ce qui est déjà chargé reste consultable et lisible, et l'avancement est enregistré. Le retour est automatique.

### Migrer une bibliothèque

*Réglages*, *Migrer une bibliothèque…* (administrateurs). Trajets possibles :

| De | Vers |
|---|---|
| bibliothèque personnelle | nouvelle base de ComicRust |
| base de ComicRack ou `ComicDb.xml` | nouvelle base de ComicRust, bibliothèque personnelle, ou commune de ComicRust déjà en service (ajout) |
| commune de ComicRust | bibliothèque personnelle |

1. Sauvegarder `/data`, **conteneur arrêté** (une base SQLite ouverte ne se copie pas sans risque), et les bases MySQL concernées :

   ```sh
   docker compose stop
   sudo cp -a /opt/comicrust/data /opt/comicrust/data.avant-migration
   docker compose start
   ```

2. Choisir l'origine et la destination, *Vérifier*, puis *Lancer la copie*. Fermer la page n'arrête rien.
3. La copie est comparée à l'original. Rien ne change pour les comptes avant *Basculer*.

**Ajouter des livres de ComicRack à une bibliothèque qui en a déjà** : seuls les livres nouveaux sont ajoutés. Un livre déjà présent (même fichier ou même
identifiant) garde sa fiche, sa place dans les listes et l'avancement de chaque compte ; une liste déjà présente ne change pas non plus. S'il est demandé,
l'avancement de ComicRack ne sert qu'aux livres que votre compte n'a jamais ouverts ici. La vérification annonce les deux nombres avant de commencer.

L'original n'est ni modifié, ni supprimé ; un ajout à la commune en service modifie seulement cette dernière, sans bascule. Une copie arrêtée (panne,
redémarrage) se reprend depuis la même fenêtre. *Oublier cette migration* avant la bascule efface la copie. Si l'original a changé entre-temps, un livre lu
compris pour une bibliothèque personnelle, ComicRust demande de copier de nouveau.

L'avancement repris est celui du compte qui migre ; les autres gardent le leur. Après une migration vers MySQL, sauvegarder aussi cette base : elle n'est
pas dans `/data`.

## 7. Pilotage par une IA (MCP)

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

Outils disponibles : `lister_commandes` et `executer_commande`. Les comptes, les jetons et la bibliothèque commune ne sont pas gérables par
MCP ; il n'y a ni capture d'écran ni clic. Révocation : `jetons_lister`, puis `jeton_supprimer` avec l'`id`.
Changer le mot de passe du compte révoque aussi tous ses jetons.

## 8. Dépannage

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
| « Bibliothèque commune injoignable » | MySQL arrêté, pare-feu, ou adresse refusée ; un administrateur voit le détail dans la fenêtre de la bibliothèque commune |
| Livres « sans correspondance » | ajouter une ligne pour leur partage (section 6) |
| Listes de ComicRack anciennes | remplacer la copie de `ComicDb.xml` |
| Conteneur `unhealthy` | `docker compose logs comicrust` |
