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

### Exemple complet en un seul fichier

Le dossier [`docker/exemple-complet`](../../docker/exemple-complet) réunit la bibliothèque, MySQL (section 6) et les scripts Python (section 7)
dans un seul `compose.yaml`. Il remplace `docker/compose.yaml` et ses compléments `compose.mysql.yaml`, `compose.scripts.yaml` et
`compose.ecriture.yaml` : ne pas les mélanger, et ne pas mettre `COMPOSE_FILE` dans `.env`. Il convient aussi à Portainer.

1. Copier `compose.yaml` et `.env.example` (renommé `.env`) dans le dossier de la pile, puis remplir `.env`.
2. Créer les dossiers et le fichier du mot de passe **avant** le premier lancement, avec vos chemins, votre `PUID` et votre `PGID` :

```sh
sudo install -d -m 755 -o 1000 -g 1000 /opt/comicrust/data /opt/comicrust/extraction /opt/comicrust/scripts
sudo install -d -m 700 -o 1000 -g 1000 /opt/comicrust/secrets
sudo install -m 400 -o 1000 -g 1000 /dev/null /opt/comicrust/secrets/mysql
sudo nano /opt/comicrust/secrets/mysql        # le mot de passe MySQL, rien d'autre
```

3. Démarrer : `docker compose up -d`, puis reprendre au point 5 ci-dessus.

> La dernière commande `install` **vide** le fichier du mot de passe s'il existe déjà : ne pas la relancer sur une installation en service.

| Réglage dans `.env` | Effet |
|---|---|
| `SCRIPTS_ACTIFS=1` | scripts Python pour les administrateurs ; lire d'abord la section 7 |
| `ECRITURE_LIVRES=1` **et** `ACCES_BD=rw` | les scripts peuvent modifier les fichiers des livres ; sauvegarder la bibliothèque avant |

MySQL est obligatoire dans cet exemple. Sans MySQL, retirer de `compose.yaml` les deux lignes `COMICRUST_MYSQL_…` et la ligne `SECRET_MYSQL`.
Si le fichier du mot de passe manque au démarrage, Docker crée un **dossier** à sa place : arrêter le conteneur, supprimer ce dossier vide avec `sudo rmdir`, puis créer le
fichier.

### Volumes

| Dans le conteneur | Contenu | Accès |
|---|---|---|
| `/data` | comptes, profils, bases | lecture et écriture, **à sauvegarder** |
| `/bd` | bibliothèque de BD | lecture seule, sauf choix pour les scripts (section 7) |
| `/scripts` | vos scripts Python, facultatif (section 7) | lecture seule |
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

**Livres ajoutés après le premier scan** : lancer l'analyse à la main, ou la programmer (« Analyse automatique des dossiers », ci-dessous).

**Pages extraites** : elles sont rangées dans un sous-dossier au nom du livre, dans le dossier choisi (sauf si celui-ci porte déjà ce
nom). Extraire de nouveau le même livre complète ce sous-dossier sans rien remplacer. Deux livres de même nom extraits au même
endroit partagent le sous-dossier : choisir deux dossiers différents pour les séparer.

Un compte non administrateur écrit dans son propre sous-dossier de `/extraction`, qui porte son nom (suivi
d'un numéro si ce nom a déjà servi). Un administrateur voit tout `/extraction`. Retirer un dossier n'efface
pas les pages que le compte en a déjà extraites : elles restent dans son sous-dossier ; les supprimer si besoin. Ces règles valent dans ComicRust : quiconque a
accès au partage réseau du NAS y voit ce que les droits du NAS lui permettent.

### Analyse automatique des dossiers

Le serveur cherche de lui-même les nouveaux livres, à l'heure voulue, même sans page ouverte. Désactivée par défaut. Aucun fichier n'est modifié.

| Votre bibliothèque | Qui règle |
|---|---|
| personnelle | chaque compte, pour la sienne |
| commune, base de ComicRust | un administrateur, une fois pour tout le serveur |
| commune, base de ComicRack | sans objet : c'est ComicRack qui ajoute les livres |

1. Ouvrir *Réglages*, bloc « Analyse automatique des dossiers ».
2. Comparer l'« Heure du serveur » affichée à la vôtre. Si elle diffère, corriger `TZ` dans `.env` (par exemple `TZ=Europe/Paris`), puis `docker compose up -d`.
3. *Analyser* : choisir la fréquence, de toutes les heures à une fois par jour. Exemple : chaque jour à `03:30`. Le réglage s'applique tout de suite.
4. Le prochain passage s'affiche ; le lendemain, le dernier passage, sa durée et ce qu'il a trouvé.

À savoir :

- « Toutes les 6 heures » fait un premier passage dans 6 heures. Pour voir vos livres maintenant, lancer l'analyse à la main.
- Une seule analyse automatique à la fois sur le serveur, en faible priorité. Elle attend la fin d'un script, d'une modification ou d'une migration, et leur cède la place.
- Conteneur arrêté à l'heure prévue : un seul rattrapage, quelques minutes après le démarrage.
- **Un disque débranché ne vide pas la bibliothèque.** Dossier absent, illisible, vide, ou qui a perdu d'un coup beaucoup de livres ou une série entière (5 tomes ou plus) : il est
  signalé et sauté, et ses livres ne sont pas marqués manquants. Ouvrir une page pendant ce temps ne change rien non plus ; ne pas lancer l'analyse à la main avant le retour du
  disque : elle, marque les livres manquants.
- **Un livre retiré de la bibliothèque ne revient pas** tant que son fichier reste sur le disque. Pour le reprendre : « Annuler », ou lancer l'analyse à la main.

| Message ou symptôme | Cause et correction |
|---|---|
| « Un dossier n'a pas été analysé » | disque non monté ou droits : sur l'hôte, `ls` du dossier doit montrer les livres ; le remonter, puis redémarrer le conteneur (`docker compose restart`) |
| Le même message, mais vous avez vraiment supprimé ces livres | lancer l'analyse à la main : elle les marque manquants |
| Un livre retiré est revenu | l'analyse a été lancée à la main, ou il a été retiré depuis l'application Windows : le retirer de nouveau ici |
| « Une analyse automatique de cette bibliothèque est déjà en cours » (`409`) après 15 secondes d'attente, plusieurs fois de suite | un disque ne répond plus et bloque l'analyse. Sur l'hôte, `ls` du dossier reste figé : réparer ou remonter le disque, puis redémarrer le conteneur (`docker compose restart`) |
| Passage « en attente » | autre travail en cours sur cette bibliothèque : nouvel essai toutes les 10 minutes |
| Le passage a lieu une ou deux heures trop tôt ou trop tard | `TZ` absente ou inexacte, point 2 |
| Échec, bibliothèque commune | MySQL injoignable : nouvel essai de lui-même, au plus tard une heure après |
| Le réglage ne se modifie pas | bibliothèque commune : demander à un administrateur |
| Pas d'analyse automatique possible | le motif est affiché : base de ComicRack, ou bibliothèque personnelle pas encore créée ou remplacée par la commune |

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

### De la 0.4.0 à la 0.5.0

Suivre les commandes ci-dessus avec l'étiquette `0.5.0` et une sauvegarde nommée `data.sauvegarde-0.4.0`. Aucune ligne à ajouter dans `compose.yaml` ni dans `.env`. Rien
d'autre ne change d'office ; trois réglages nouveaux sont dans l'interface, désactivés ou sans effet tant que vous n'y touchez pas :

| Nouveauté | Pour qui | Notice |
|---|---|---|
| Analyse automatique des dossiers | chaque compte ; un administrateur pour la bibliothèque commune | section 4 |
| Mise à jour des scripts fournis | administrateurs, scripts activés | section 7 |
| Traduction automatique des textes des scripts | administrateurs, scripts activés | section 7 |

Le conteneur contacte Internet seulement si vous employez les deux dernières (ou un script qui le fait).

Retour à la 0.4.0 : remettre l'étiquette `0.4.0` et relancer. Les analyses automatiques cessent, un livre retiré dont le fichier est resté revient à la prochaine analyse, les scripts redeviennent ceux de l'image 0.4.0, les textes déjà traduits le
restent. Les clés de traduction peuvent être à saisir de nouveau après un retour à la 0.5.0.

### De la 0.3.0 à la 0.4.0

Suivre les commandes ci-dessus avec l'étiquette `0.4.0` et une sauvegarde nommée `data.sauvegarde-0.3.0`. Reprendre aussi le `compose.yaml` de cette version, ou
y passer `stop_grace_period` à `45s`. Rien d'autre ne change d'office : les scripts Python (section 7) et l'écriture dans la base de ComicRack sont
désactivés tant que vous ne les choisissez pas.

Retour à la 0.3.0 : remettre l'étiquette `0.3.0` et relancer **sans** `compose.scripts.yaml` ni `compose.ecriture.yaml`. Les réglages des scripts sont
ignorés, pas effacés ; les fichiers renommés ou convertis par un script le restent.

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

- **celle de ComicRack**, en lecture seule sauf choix contraire. ComicRack continue de s'en servir ; ses changements arrivent en quelques
  secondes. Un administrateur peut y autoriser la modification des fiches : « Modifier les fiches de ComicRack » plus bas ;
- **celle de ComicRust**, modifiée et analysée par les administrateurs, consultée par les autres comptes.

Dans les deux cas, chaque compte garde son avancement de lecture et ne voit que ses dossiers partagés. Tant que vous n'avez pas choisi l'écriture, rien
n'est écrit dans la base de ComicRack ; l'avancement n'y est jamais écrit, même alors. La liaison MySQL n'est pas chiffrée : réseau local de confiance seulement.

> **Deux bases distinctes.** Pour « Celle de ComicRust », ne jamais donner le nom de la base de ComicRack : créer une base à part,
> vide. ComicRust refuse une base qui contient les tables de ComicRack, et n'y crée rien. Un utilisateur MySQL limité à `SELECT` sur la base de
> ComicRack (ou aux trois colonnes de « Modifier les fiches de ComicRack ») est une seconde protection.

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

L'ancien mot de passe, gardé chiffré dans `/data`, en est effacé seulement après une connexion réussie avec celui du fichier secret, pour le même serveur, le même port et
le même utilisateur. Tant que le fichier est vide ou inexact, ou MySQL arrêté, il est conservé. Il reste aussi dans vos sauvegardes de `/data` : pour qu'il
ne serve plus à rien, le changer dans MySQL, puis écrire le nouveau dans le fichier secret seulement :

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

### Modifier les fiches de ComicRack (facultatif)

Par défaut, ComicRust ne fait que lire la base de ComicRack. Un administrateur peut l'autoriser à en modifier les **fiches**, depuis la fenêtre « Infos » ou par un
script (section 7). Les autres comptes restent en lecture seule.

| Écrit dans la base | Jamais écrit |
|---|---|
| les champs que vous modifiez, les pages, les valeurs personnalisées | l'avancement de lecture |
| le chemin d'un fichier déplacé par un script, la taille et la date d'un fichier réécrit | les listes, les livres ajoutés ou retirés, la structure des tables |

Une fiche que ComicRack a changée entre-temps n'est pas écrasée : ComicRust la signale et la laisse telle quelle. L'inverse n'est pas garanti : ComicRack ouvert garde
les fiches en mémoire et peut réenregistrer sa copie par-dessus une modification de ComicRust. Pour quelques fiches, il peut rester ouvert ; **le fermer avant un
script qui modifie ou déplace beaucoup de livres**.

Une IA reliée par MCP (section 8) ne peut pas modifier ces fiches, même avec le jeton d'un administrateur : elles se modifient seulement dans l'interface.

Si le serveur s'arrête pendant le déplacement d'un fichier, ce déplacement est noté dans `/data/profils/<profil>/deplacements-en-cours.json`. À l'ouverture suivante de la
bibliothèque, ComicRust remet le fichier là où sa fiche le dit. S'il n'y arrive pas, le journal du conteneur donne les deux chemins. Ne pas supprimer ce fichier.

#### Exemple complet

Mêmes valeurs fictives que dans « Mot de passe » : serveur MySQL `192.168.0.50`, base `comicrack`, utilisateur `comicrust_lecture`. `192.168.0.20` est l'adresse du serveur
Docker vue par MySQL, celle déjà écrite après `@` dans votre `CREATE USER`.

**Étape 1. Sauvegarder la base de ComicRack.** « Annuler » ne remplace pas une sauvegarde. Fermer ComicRack, puis, sur une machine où `mysqldump` est installé :

```sh
mysqldump -h 192.168.0.50 -P 3306 -u root -p --single-transaction --default-character-set=utf8mb4 \
  --databases comicrack > comicrack-avant-ecriture.sql
tail -n 1 comicrack-avant-ecriture.sql
```

`root` est l'administrateur de MySQL ; son mot de passe est demandé. La dernière ligne doit commencer par `-- Dump completed`. Sinon la sauvegarde est incomplète :
ne pas continuer. Si `root` ne peut se connecter que depuis la machine de MySQL, lancer la commande sur celle-ci, sans `-h` ni `-P`. Sous Windows, dans l'invite de commandes, écrire tout
sur une seule ligne sans `\` et ouvrir le fichier pour en lire la fin.

Pour restaurer un jour, ComicRack fermé et conteneur arrêté. Tout ce qui a changé depuis la sauvegarde est alors perdu :

```sh
mysql -h 192.168.0.50 -P 3306 -u root -p --default-character-set=utf8mb4 < comicrack-avant-ecriture.sql
```

**Étape 2. Vérifier les tables**, connecté à MySQL en administrateur :

```sql
SELECT table_name, engine FROM information_schema.tables
WHERE table_schema = 'comicrack' AND table_name IN ('comics', 'changes');
```

Les deux lignes doivent indiquer `InnoDB`. Avec un autre moteur (`MyISAM`), une écriture interrompue ne pourrait pas être annulée : ComicRust refuse ce mode.
Après la sauvegarde, ComicRack fermé, elles se convertissent avec `ALTER TABLE comicrack.comics ENGINE=InnoDB;` et `ALTER TABLE comicrack.changes ENGINE=InnoDB;`.

**Étape 3. Donner les droits.** L'utilisateur existant garde son mot de passe et son `SELECT` ; il reçoit la modification de trois colonnes, rien de plus :

```sql
GRANT SELECT, UPDATE (data, update_counter) ON comicrack.comics TO 'comicrust_lecture'@'192.168.0.20';
GRANT SELECT, UPDATE (update_counter) ON comicrack.changes TO 'comicrust_lecture'@'192.168.0.20';
SHOW GRANTS FOR 'comicrust_lecture'@'192.168.0.20';
```

La dernière commande doit montrer ces deux droits. Ne donner ni `INSERT`, ni `DELETE`, ni `CREATE`, `ALTER` ou `DROP` : ComicRust ne s'en sert pas ici, et leur absence protège la base.
Rien à changer dans le compose, dans `.env` ou dans le fichier secret ; ne pas redémarrer le conteneur.

**Étape 4. Autoriser dans ComicRust.** Compte administrateur : *Réglages*, « Bibliothèque de mon compte », *Bibliothèque commune du serveur…*, « Droits » :

1. Choisir *Lecture et écriture des fiches*. La fenêtre doit dire « L'utilisateur MySQL peut modifier les fiches. »
2. Cocher les deux confirmations, puis *Autoriser l'écriture*.
3. **Enregistrer** : avant cela, rien n'est actif.

**Étape 5. Vérifier.** Modifier les notes d'un seul livre et enregistrer. Dans ComicRack, la modification apparaît à son actualisation suivante. Contrôler ce livre avant d'en modifier d'autres.

#### Revenir à la lecture seule

Dans la même fenêtre, choisir *Lecture seule*, puis *Enregistrer* : effet immédiat. Retirer ensuite les droits dans MySQL :

```sql
REVOKE UPDATE (data, update_counter) ON comicrack.comics FROM 'comicrust_lecture'@'192.168.0.20';
REVOKE UPDATE (update_counter) ON comicrack.changes FROM 'comicrust_lecture'@'192.168.0.20';
```

La consultation continue. Les fiches déjà modifiées le restent.

#### En cas d'erreur

| Message ou symptôme | Cause et correction |
|---|---|
| « L'utilisateur MySQL n'a pas le droit de modifier les fiches » | étape 3 non faite, ou faite pour une autre adresse après `@` : comparer avec `SELECT user, host FROM mysql.user;` |
| `There is no such grant defined` au `REVOKE` | l'adresse ou le nom diffère de ceux du `GRANT` : reprendre ce que montre `SHOW GRANTS` |
| `Can't find any matching row in the user table` ou `You are not allowed to create a user with GRANT` | l'utilisateur n'existe pas avec cette adresse : le créer d'abord (« Utilisateur MySQL » plus haut) |
| « n'est pas en InnoDB » | étape 2 |
| « La table « changes » n'a pas la ligne attendue de ComicRack » | ouvrir puis fermer une fois ComicRack sur cette base ; vérifier que c'est bien la sienne |
| « Fiche modifiée dans ComicRack entre-temps : non écrite » | normal : rouvrir la fiche et recommencer |
| « Annuler » refusé juste après une modification | ComicRack, ouvert, a déjà réécrit la fiche : corriger le champ à la main |
| « chemin refusé » pour un fichier déplacé | aucune ligne de correspondance pour ce dossier, ou chemin trop long pour Windows ; le fichier n'a pas bougé |
| `mysqldump: command not found` | l'installer (`mariadb-client` sous Debian), ou lancer la commande sur la machine de MySQL |
| `Access denied; you need (at least one of) the PROCESS privilege(s)` | ajouter `--no-tablespaces` à la commande `mysqldump` |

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

## 7. Scripts Python (facultatif)

Les mêmes scripts que dans l'application Windows : nettoyage des fiches, Bedetheque, Comic Vine, Library Organizer, conversion en WebP… et les
vôtres. Désactivés par défaut, réservés aux comptes **administrateurs**, jamais accessibles par MCP. Écrire un script :
[scripts.md](../scripts.md).

> **Un script est un programme.** ComicRust l'enferme : il ne peut lire ni les comptes, ni les mots de passe, ni la base du serveur, seulement la
> bibliothèque, les scripts et son dossier de travail. Mais :
>
> - **le réseau lui reste ouvert** (il en faut pour Bedetheque et Comic Vine) : un script malveillant peut envoyer ailleurs ce qu'il lit, c'est-à-dire vos
>   livres, leurs fiches et ses propres réglages, clé Comic Vine comprise ;
> - avec l'écriture activée (étape 4), un script malveillant ou défectueux peut **abîmer ou supprimer des livres**.
>
> Ne déposer que des scripts dont vous connaissez l'origine, et sauvegarder la bibliothèque avant d'activer l'écriture.

| Ce que vous voulez faire | À activer |
|---|---|
| Compléter ou nettoyer des **fiches** (Bedetheque, Comic Vine, nettoyage) | étapes 1 à 3 |
| Renommer, déplacer, convertir des **fichiers** (Library Organizer, « Ranger les fichiers », WebP) | étapes 1 à 4 |
| Enregistrer les fiches dans la base **de ComicRack** | en plus, section 6, « Modifier les fiches de ComicRack » |

### Exemple complet

Toutes les valeurs sont fictives : les remplacer par les vôtres, partout où elles reviennent.

| Élément | Valeur de l'exemple | Où la trouver |
|---|---|---|
| Dossier de la pile (`compose.yaml` et `.env`) | `/opt/comicrust` | dossier créé à l'installation |
| `PUID` et `PGID` | `1000` et `1000` | déjà dans `.env` |
| Bibliothèque sur l'hôte | `/srv/exemple/bd` | déjà dans `.env`, `DOSSIER_BD` |
| Dossier de vos scripts | `/opt/comicrust/scripts` | créé à l'étape 2 |

**Étape 1. Vérifier le serveur**, en SSH. L'enfermement s'appuie sur une protection du noyau Linux, Landlock :

```sh
uname -r                                           # 5.13 au moins, 6.12 ou plus conseillé
sudo cat /sys/kernel/security/lsm                  # la ligne doit contenir « landlock »
docker version --format '{{.Server.Version}}'      # 20.10.18 au moins
```

Exemple de réponses correctes : `6.12.9-amd64`, puis `lockdown,capability,landlock,yama,apparmor`, puis `28.0.1`. Si « landlock » manque, voir
« Noyau sans Landlock » plus bas. Un conteneur emploie le noyau de l'hôte : rien à installer dans l'image.

**Étape 2. Créer le dossier de vos scripts**, même si vous n'en avez aucun. Ceux de ComicRust sont déjà dans l'image, ne pas les copier ici.

```sh
sudo install -d -m 755 -o 1000 -g 1000 /opt/comicrust/scripts
sudo ls -ld /opt/comicrust/scripts
```

La seconde commande doit répondre `drwxr-xr-x 2 1000 1000 …`, ou le nom du compte à la place de `1000`.

**Étape 3. Activer les scripts.** Suivre **A** ou **B**, pas les deux.

**A. Pile gérée en ligne de commande.** Copier `docker/compose.scripts.yaml` dans `/opt/comicrust`, à côté de `compose.yaml`. Ne pas le modifier.
Dans `/opt/comicrust/.env`, ajouter les lignes suivantes. Si `COMPOSE_FILE` y est déjà (MySQL, deuxième partage), garder ce qu'il contient et ajouter
seulement `:compose.scripts.yaml` à la fin.

```sh
DOSSIER_SCRIPTS=/opt/comicrust/scripts
COMPOSE_FILE=compose.yaml:compose.scripts.yaml
```

Exemple avec MySQL : `COMPOSE_FILE=compose.yaml:compose.mysql.yaml:compose.scripts.yaml`. Puis, dans `/opt/comicrust` :

```sh
docker compose up -d
docker compose logs comicrust | grep "Scripts Python"
```

**B. Pile gérée dans Portainer, ou un seul fichier compose.** Ajouter les lignes marquées `# ajout` au service `comicrust`, sous les rubriques
`environment` et `volumes` qui existent déjà, puis *Update the stack* :

```yaml
services:
  comicrust:
    # … lignes existantes …
    pids_limit: 512                                # ajout
    environment:
      # … lignes existantes …
      COMICRUST_SCRIPTS_ACTIFS: "1"                # ajout
    volumes:
      # … lignes existantes …
      - /opt/comicrust/scripts:/scripts:ro         # ajout : votre dossier à gauche, ne pas changer la droite
```

Ne pas écrire une deuxième fois `environment:` ou `volumes:`. Garder les guillemets autour de `"1"`.

**Vérifier.** Le journal du conteneur (*Logs* dans Portainer) doit contenir :

```
Scripts Python activés pour les administrateurs, fichiers des livres en lecture seule (COMICRUST_ECRITURE_BIBLIOTHEQUE).
```

Dans ComicRust, avec un compte administrateur, recharger la page : le menu *Scripts* apparaît. Les autres comptes ne le voient pas.

**Étape 4. Autoriser l'écriture dans les fichiers des livres (facultatif).** Seulement pour Library Organizer, « Ranger les fichiers », la conversion en WebP et
vos scripts qui touchent aux fichiers. Sans cette étape, ils sont refusés avec un message, avant tout travail.

1. **Sauvegarder la bibliothèque** `/srv/exemple/bd` sur un autre disque. ComicRust ne garde pas de copie des fichiers modifiés.
2. Vérifier que le compte du conteneur peut y écrire (`1000:1000` est `PUID:PGID`) :

   ```sh
   sudo setpriv --reuid 1000 --regid 1000 --clear-groups sh -c 'touch /srv/exemple/bd/essai && rm /srv/exemple/bd/essai' && echo correct
   ```

   `correct` doit s'afficher. Sinon, donner à ce compte le droit d'écrire dans le dossier partagé (réglage des droits du NAS).
3. **A.** Copier `docker/compose.ecriture.yaml` dans `/opt/comicrust`, ajouter `:compose.ecriture.yaml` à la fin de `COMPOSE_FILE`, puis `docker compose up -d` :

   ```sh
   COMPOSE_FILE=compose.yaml:compose.scripts.yaml:compose.ecriture.yaml
   ```

   **B.** Deux changements, puis *Update the stack* :

   ```yaml
       environment:
         COMICRUST_ECRITURE_BIBLIOTHEQUE: "1"       # ajout
       volumes:
         - /srv/exemple/bd:/bd                      # ligne existante : retirer « :ro » à la fin
   ```

   Un deuxième partage (`/bd2`) garde son `:ro` : retirer aussi celui-là pour y autoriser l'écriture (dans `compose.partage2.yaml` pour **A**).
4. Le journal doit maintenant contenir `écriture dans les fichiers des livres permise`.

Cette autorisation ne vaut que pour les scripts : les commandes « Écrire les infos », « Renommer » et « Convertir » de l'interface restent indisponibles. Les comptes non
administrateurs n'y gagnent rien. Pour revenir en arrière, défaire le point 3 et relancer.

### Votre premier script

1. Créer le fichier `/opt/comicrust/scripts/a_relire.py`, par exemple avec `sudo nano`, et y coller :

   ```python
   import comicrust

   #@Name Étiqueter « à relire »
   #@Hook Books
   #@Key exemple-a-relire
   #@Description Ajoute l'étiquette « à relire » aux livres sélectionnés.
   def a_relire(books):
       for livre in books:
           etiquettes = [e.strip() for e in (livre.tags or "").split(",") if e.strip()]
           if "à relire" not in etiquettes:
               livre.tags = ", ".join(etiquettes + ["à relire"])
       comicrust.log("%d livre(s) traité(s)" % len(books))
   ```

2. Le rendre lisible par le conteneur : `sudo chmod 644 /opt/comicrust/scripts/a_relire.py`. Pas de redémarrage.
3. Dans ComicRust : *Scripts*, *Gérer les scripts…*, *Recharger*. Le script est listé, son fichier s'appelle `perso/a_relire.py`.
4. Sélectionner un ou deux livres, menu *Scripts*, « Étiqueter « à relire » ». L'aperçu montre l'étiquette avant et après ; rien n'est enregistré avant
   *Appliquer*.

Pour modifier un script fourni, le copier dans ce dossier sous un autre nom **et** changer chaque ligne `#@Key` : à identifiant égal, le script fourni l'emporte. Les scripts fournis sont
dans le [dépôt](https://github.com/imtheyoyo/ComicRust/tree/main/scripts-exemples/exemples). Un script de l'application Windows convient tel quel s'il n'emploie ni
chemin `C:\…`, ni programme Windows. Les scripts IronPython de ComicRack, eux, ne fonctionnent pas.

### Ce qu'il faut savoir

- **Chemins.** Un script voit la bibliothèque sous `/bd`, pas sous `\\SERVEUR\partage`. Dans Library Organizer, le dossier de base est donc `/bd` ou un de ses
  sous-dossiers.
- **Importer un réglage de ComicRack** (`App.Config` de Bedetheque, `losettingsx.dat` de Library Organizer) : copier le fichier dans un dossier de la bibliothèque, puis le
  choisir dans la fenêtre du script.
- **Dossier de travail.** Journaux, caches et exports des scripts sont dans `/data/profils/<profil>/travail-scripts`, un par compte, à choisir aussi dans les fenêtres d'export. Rien
  n'en limite la taille ; il peut être vidé quand aucun script ne tourne.
- **Renommages.** Ils passent par l'aperçu et sont faits par ComicRust, fiche et fichier ensemble : jamais de fichier remplacé, noms valables sous Windows. *Annuler la dernière
  action* les défait. « Convertir en WebP », elle, réécrit les fichiers tout de suite, après confirmation ; une option garde l'original.
- **Réglages.** Chaque administrateur a les siens. La clé Comic Vine est enregistrée chiffrée et n'est jamais réaffichée.
- **Page fermée.** Le script continue sur le serveur et se retrouve en rouvrant ComicRust. Une question laissée 30 minutes sans réponse l'arrête.
- **Limites** : un script à la fois par compte, trois pour le serveur, 4 heures, 2 Gio de mémoire. Pour changer les deux dernières :
  `COMICRUST_SCRIPTS_DELAI` (minutes) et `COMICRUST_SCRIPTS_MEMOIRE` (Mio) sous `environment` ([API.md](API.md), section 12.8).
- **Absents de la version Docker** : automatismes (scripts lancés tout seuls).

### Mettre à jour les scripts fournis

Un site change et un script fourni ne marche plus ? Sa correction s'installe depuis GitHub, sans attendre une nouvelle image. Seulement à votre demande, jamais tout seul.

1. *Scripts*, *Gérer les scripts…*, onglet *Mises à jour*. La version en service s'affiche, par exemple `2026.12.25.1` (date de publication).
2. *Rechercher une mise à jour*. ComicRust interroge le dépôt officiel et montre les fichiers changés, ajoutés ou retirés.
3. *Mettre à jour*. Tout est téléchargé et vérifié, puis mis en service d'un coup. Pas de redémarrage, pour tous les administrateurs.

Pour revenir en arrière : même onglet, *Revenir aux scripts de l'image…*.

- **Vos scripts** (`/scripts`) et **vos réglages** ne changent pas, clés comprises. L'image non plus : la mise à jour est dans `/data/serveur/scripts-maj`.
- Les scripts fournis se mettent à jour tous ensemble. Pour garder votre version de l'un d'eux, en faire une copie personnelle (« Votre premier script », plus haut).
- Un script retiré de la publication disparaît de la liste.
- **Nouvelle image Docker** : la version la plus récente des deux est employée. Une ancienne mise à jour ne masque donc jamais les scripts d'une image plus récente.
- Un script en cours pendant la mise à jour finit avec ses anciens fichiers.
- Si un fichier installé est abîmé ou modifié à la main dans `/data`, il n'est pas exécuté : ComicRust reprend les scripts de l'image et l'annonce.

| Message | Cause et correction |
|---|---|
| « GitHub injoignable » | le conteneur n'a pas accès à Internet, ou pas de DNS : `docker exec comicrust curl -sSI https://raw.githubusercontent.com` doit répondre |
| « GitHub a répondu une erreur » | panne passagère : réessayer plus tard |
| « ne correspond pas au manifeste publié » | mise à jour publiée à l'instant : réessayer dans quelques minutes |
| « demandent une version plus récente de ComicRust » | changer d'abord l'étiquette de l'image (section 5) |
| « La version publiée a changé depuis la recherche » | rechercher de nouveau |
| « déjà en cours » | un autre administrateur installe la même mise à jour : attendre une minute, puis rouvrir l'onglet |
| « impossible à enregistrer » | disque plein, ou `/data` non inscriptible par `PUID:PGID` |
| « Mise à jour des scripts abandonnée » | fichier modifié ou manquant dans `/data` : refaire la mise à jour |
| « Les scripts fournis viennent de changer » | relancer le script |

Dans tous ces cas, rien n'est installé à moitié.

### Traduction automatique des textes

Comic Vine donne ses résumés en anglais. ComicRust peut traduire en français les textes que les scripts écrivent dans **Résumé, Notes, Critique et Informations de numérisation**. La
traduction remplace le texte d'origine ; elle se voit dans l'aperçu, avant *Appliquer*. Désactivée par défaut, réglée par chaque administrateur pour lui-même.

> **Ces textes quittent votre serveur** : ils partent vers le service choisi. Pas le nom des fichiers, ni les autres champs, ni votre clé Comic Vine. Un texte déjà en français, une ligne
> de moins de quatre mots ou qui contient une adresse web ne partent pas. Ce que vous saisissez à la main n'est jamais envoyé.

| Service | Clé | À savoir |
|---|---|---|
| DeepL | oui | quota et tarif de votre abonnement DeepL API |
| Google Traduction (clé d'API) | oui | API « Cloud Translation » de Google Cloud, facturée à votre compte |
| Google Traduction (gratuit) | non | service non officiel, lent, peut s'arrêter ou vous bloquer un moment |

**Étape 1. Obtenir une clé** (inutile pour le service gratuit).

- **DeepL.** Créer un compte sur [deepl.com](https://www.deepl.com/fr/pro#api) avec un abonnement **DeepL API** (il existe une offre gratuite). Puis [deepl.com/your-account/keys](https://www.deepl.com/your-account/keys), onglet
  des clés d'API (*API Keys & Limits*), *Create key*, et copier la clé. Forme, avec une clé fictive : `00000000-aaaa-bbbb-cccc-000000000000:fx`. La fin `:fx` désigne l'offre gratuite ; la copier aussi.
- **Google.** Dans la [console Google Cloud](https://console.cloud.google.com/) : un projet avec la facturation activée, activer *Cloud Translation API*, puis *API et services*, *Identifiants*, *Créer des
  identifiants*, *Clé API*. Limiter la clé à cette seule API et fixer un quota.

**Étape 2. Régler ComicRust.**

1. *Réglages*, bloc « Traduction automatique des textes des scripts » : choisir le service.
2. Coller la clé, *Enregistrer la clé*. « Clé enregistrée » s'affiche ; la clé elle-même n'est plus jamais montrée.
3. *Tester la connexion* : une phrase traduite doit apparaître.
4. Cocher *Traduire en français les textes écrits par les scripts*. Le choix vaut dès le prochain script lancé.

**Étape 3. Vérifier.** Lancer « Infos depuis Comic Vine » sur un livre sans résumé. L'aperçu montre le résumé en français, et le journal du script contient `traduction automatique : 1 texte(s) traduit(s)`.

- La clé est chiffrée dans `/data` et n'est envoyée qu'à son service. Les scripts ne la voient pas.
- Au plus 200 000 caractères par script lancé (30 000 avec le service gratuit).
- Si la traduction échoue, le script continue : le texte d'origine est gardé et le journal du script le dit.

| Message | Cause et correction |
|---|---|
| « aucune clé d'API … enregistrée » | étape 2, point 2 ; si elle y était, la clé de chiffrement du serveur a changé ou a été perdue : la saisir de nouveau |
| « Ce n'est pas une clé d'API » | espace, retour à la ligne ou texte en trop dans le copier-coller |
| « clé d'API refusée par le service » | clé inexacte, révoquée, ou sans son `:fx` ; Google : API non activée, ou clé limitée à une autre API |
| « le service a refusé la demande (HTTP 400) » | Google : clé inexacte |
| « quota ou crédit du service épuisé » | attendre le mois suivant, ou changer d'abonnement ou de service |
| « service injoignable » | le conteneur n'a pas accès à Internet, ou pare-feu |
| « service momentanément indisponible (HTTP 429) » | trop de demandes, fréquent avec le service gratuit : réessayer plus tard |
| « limite de … caractères traduits par exécution atteinte » | sélectionner moins de livres à la fois |
| « service de traduction abandonné pour cette exécution » | trois échecs de suite ; la vraie cause est dans la ligne au-dessus |

### Modules Python supplémentaires

Pillow est fourni. Pour un autre module (`cloudscraper`, proposé par Bedetheque quand le site bloque le script), l'installer dans le sous-dossier `lib` de vos scripts, depuis l'hôte,
avec la même version de Python que l'image (3.13). Créer d'abord le dossier, sinon Docker le crée au nom de `root` et l'installation échoue ; `1000` est à remplacer par vos
`PUID` et `PGID` :

```sh
sudo install -d -o 1000 -g 1000 /opt/comicrust/scripts/lib
docker run --rm --user 1000:1000 -e HOME=/tmp -v /opt/comicrust/scripts/lib:/lib-scripts \
  python:3.13-slim pip install --target /lib-scripts cloudscraper
```

Un module est aussi un programme : même prudence que pour un script.

### En cas d'erreur

| Message ou symptôme | Cause et correction |
|---|---|
| Pas de menu *Scripts* | compte non administrateur, page non rechargée, ou étape 3 non prise en compte : chercher `Scripts Python` dans le journal, puis **recréer** le conteneur |
| « Les scripts ne sont pas activés » | `COMICRUST_SCRIPTS_ACTIFS` absente du conteneur, ou différente de `"1"` |
| `saisir DOSSIER_SCRIPTS dans .env` | variable absente de `.env`, ou commande lancée depuis un autre dossier |
| `bind source path does not exist` | dossier de l'étape 2 non créé, ou chemin inexact |
| `Scripts Python indisponibles : … Landlock …` | étape 1, puis « Noyau sans Landlock » |
| `Scripts Python indisponibles : essai de Python …` | la fin du message dit pourquoi ; vérifier que `COMICRUST_PYTHON` n'est pas dans votre compose |
| Votre script n'est pas dans la liste | *Recharger* ; droits du fichier (`chmod 644`) ; lignes `#@Name` et `#@Hook` juste au-dessus de `def` ; sinon lire les avertissements de *Gérer les scripts…* |
| « identifiant … déjà pris » | changer la ligne `#@Key` de votre copie |
| « les scripts n'ont pas le droit de modifier les fichiers des livres » | étape 4 |
| « est relié au serveur en lecture seule » | étape 4, point 3 : la variable est là, mais le montage a gardé `:ro` |
| « Le serveur n'a pas le droit d'écrire dans le dossier … » | étape 4, point 2 : droits de `PUID` et `PGID` |
| « Un script est déjà en cours » | un seul à la fois par compte : attendre sa fin ou l'arrêter |
| L'aperçu s'affiche, mais *Appliquer* est refusé | bibliothèque en lecture seule, le motif est affiché ; base de ComicRack : section 6, « Modifier les fiches de ComicRack » |
| « modifié depuis l'aperçu, laissé tel quel » | la fiche a changé entre-temps, dans ComicRack par exemple : relancer le script |
| `PermissionError` dans le journal du script | il vise un fichier hors de `/bd`, `/scripts` et de son dossier de travail (celui de `TMPDIR` et `HOME`), ou l'écriture n'est pas activée |
| `MemoryError`, ou « Script arrêté : plus de 2048 Mio de mémoire » | traiter moins de livres à la fois, ou augmenter `COMICRUST_SCRIPTS_MEMOIRE` |
| Bedetheque : « Site bloqué » | le site limite les accès automatiques : réessayer plus tard, ou installer `cloudscraper` (plus haut) |

### Noyau sans Landlock

ComicRust refuse alors de lancer un script, car rien ne l'empêcherait de lire `/data`. Dans l'ordre :

1. Mettre à jour Docker s'il est antérieur à 20.10.18.
2. Mettre à jour le noyau s'il est antérieur à 5.13, et redémarrer l'hôte.
3. Noyau récent, mais « landlock » absent de `/sys/kernel/security/lsm` : l'activer au démarrage. Relever la ligne actuelle, par exemple
   `lockdown,capability,yama,apparmor`, et y ajouter `landlock` dans `/etc/default/grub` :

   ```sh
   GRUB_CMDLINE_LINUX_DEFAULT="quiet lsm=landlock,lockdown,yama,apparmor"
   ```

   (`capability` ne s'écrit pas : il est toujours actif.) Puis `sudo update-grub` et redémarrer l'hôte.

En dernier recours, `COMICRUST_SCRIPTS_SANS_PROTECTION: "1"` sous `environment` lance les scripts **sans enfermement**. Tout script peut alors lire et modifier `/data` : comptes, jetons, mot de
passe MySQL. À réserver à un serveur où vous ne lancez que les scripts fournis. Le journal le rappelle à chaque démarrage, l'interface aussi. Sans effet si Landlock est présent.

## 8. Pilotage par une IA (MCP)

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

Outils disponibles : `lister_commandes` et `executer_commande`. Les comptes, les jetons, la bibliothèque commune et les scripts ne sont pas accessibles par
MCP ; il n'y a ni capture d'écran ni clic. Révocation : `jetons_lister`, puis `jeton_supprimer` avec l'`id`.
Changer le mot de passe du compte révoque aussi tous ses jetons.

## 9. Dépannage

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
