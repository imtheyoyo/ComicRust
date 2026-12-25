# Recette ComicRust Docker docker-v0.3.0

| | |
|---|---|
| Version | docker-v0.3.0 (extraction par livre, téléphone et tablette, MySQL) |
| Image | `ghcr.io/imtheyoyo/comicrust:0.3.0` (publique, `linux/amd64`) |
| Empreinte | `sha256:081ee48dfec99f096d82f9f0546d28728eea81373b5102cb22b2c6f8846da654` |
| Contenu | Extraction dans un sous-dossier au nom du livre ; disposition automatique sur téléphone et tablette ; bibliothèque commune dans la base MySQL de ComicRack (lecture seule) ou de ComicRust ; migration entre SQLite et MySQL |
| Origine | Demandes et décisions de Yoyo du 24/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Avant de commencer : sauvegarder le dossier de données (`docs/docker/INSTALLATION.md`, section 5) et la base MySQL de ComicRack.
> Pour cette base, créer un utilisateur MySQL qui n'a que le droit `SELECT` (section 6).

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy (deux configurations), `cargo test --all`, `cargo deny`, `svelte-check`, builds Tauri et web | local et CI | OK |
| Tests MySQL : MariaDB 10.11 en local, MySQL 8 en CI | local et CI | OK |
| Base de ComicRack factice : écriture refusée par le serveur MySQL lui-même, contenu identique avant et après | local | OK |
| Migration interrompue à chaque étape, puis reprise ; aller-retour SQLite, MySQL, SQLite ; source inchangée | local | OK |
| Réglage, migration, lecture, panne et retour de MySQL dans un navigateur, au format ordinateur et téléphone | local | OK |
| Revue de sécurité indépendante : aucune fuite ; sept défauts trouvés puis corrigés. Contre-vérification : deux de plus, corrigés | local | OK |
| Image : construction, démarrage, état de santé, arrêt propre ; compilation et tests Windows | CI | OK |

## 1. Mise à jour depuis la 0.2.0

- [ ] **U-01 [B]** Sauvegarder, passer l'étiquette à `0.3.0`, `docker compose pull`, `docker compose up -d` : conteneur `healthy`, version 0.3.0 affichée.
- [ ] **U-02 [B]** Sans rien régler de MySQL : chaque compte retrouve ses livres, ses listes, son avancement et ses dossiers partagés.

## 2. Extraction par livre

- [ ] **E-01 [B]** Extraire des pages d'un livre : elles arrivent dans un sous-dossier au nom de ce livre.
- [ ] **E-02 [M]** Extraire d'autres pages du même livre : elles rejoignent le même sous-dossier, sans rien remplacer.
- [ ] **E-03 [M]** Compte restreint : le sous-dossier du livre est créé dans `extraction/<nom du compte>`.

## 3. Téléphone et tablette

- [ ] **T-01 [B]** Sur téléphone : la disposition adaptée s'affiche d'elle-même ; ouvrir une liste, chercher un livre, le lire.
- [ ] **T-02 [B]** Lecteur au doigt : tourner les pages, zoomer, sortir du livre.
- [ ] **T-03 [M]** Sur tablette, en portrait puis en paysage : tout reste accessible et lisible.
- [ ] **T-04 [B]** Sur ordinateur : l'interface est la même qu'en 0.2.0.

## 4. Bibliothèque de ComicRack (MySQL, lecture seule)

- [ ] **C-01 [B]** Mettre le mot de passe dans le fichier secret, démarrer avec `compose.mysql.yaml`, régler la base dans *Bibliothèque commune du serveur…* : « Tester la connexion » réussit. Le mot de passe n'apparaît nulle part dans l'interface.
- [ ] **C-02 [B]** « Proposer automatiquement » relie chaque partage réseau au dossier du serveur ; « Vérifier les chemins » trouve les fichiers.
- [ ] **C-03 [B]** Choisir la bibliothèque commune pour le compte principal : le nombre de livres est celui de ComicRack, les couvertures s'affichent et un livre s'ouvre.
- [ ] **C-04 [B]** Copier `ComicDb.xml` dans un dossier de la bibliothèque et le choisir : les listes de ComicRack apparaissent, avec leurs dossiers.
- [ ] **C-05 [B]** Lire quelques pages dans ComicRust, puis ouvrir ComicRack : aucune fiche ni aucun avancement n'y a changé.
- [ ] **C-06 [B]** Dans ComicRust, les commandes qui modifient une fiche, une liste ou un fichier sont absentes ou refusées.
- [ ] **C-07 [B]** Choisir par erreur « Celle de ComicRust » avec le nom de la base de ComicRack : refus, et aucune table ajoutée dans cette base.
- [ ] **C-08 [M]** Modifier une fiche dans ComicRack : le changement arrive dans ComicRust sans recharger la page.
- [ ] **C-09 [M]** Remplacer la copie de `ComicDb.xml` par une plus récente : les listes se mettent à jour et la date affichée change.
- [ ] **C-10 [M]** Avec la bibliothèque réelle, l'ouverture, le défilement et la recherche restent rapides.

## 5. Comptes et bibliothèque commune

- [ ] **P-01 [B]** Ouvrir la bibliothèque commune aux comptes non administrateurs : un compte restreint n'y voit que les livres de ses dossiers partagés, dans les listes et la recherche aussi.
- [ ] **P-02 [B]** Le même livre lu par deux comptes garde un avancement différent pour chacun.
- [ ] **P-03 [B]** Un compte revient à sa bibliothèque personnelle : ses livres, listes et avancement y sont intacts.

## 6. MySQL arrêté

- [ ] **A-01 [B]** Arrêter MySQL pendant une lecture : un message l'indique, le livre reste lisible et l'avancement est gardé.
- [ ] **A-02 [B]** Redémarrer MySQL : la bibliothèque revient seule, sans redémarrer le conteneur.

## 7. Base de ComicRust et migration

- [ ] **G-01 [B]** Migrer une bibliothèque personnelle vers une base MySQL vide : la copie est vérifiée, rien ne change avant « Basculer ».
- [ ] **G-02 [B]** Après la bascule : livres, listes et avancement sont les mêmes qu'avant.
- [ ] **G-03 [B]** Migrer de MySQL vers une bibliothèque personnelle : même résultat.
- [ ] **G-04 [M]** Ajouter la bibliothèque de ComicRack à la base commune de ComicRust : les livres déjà présents gardent leur fiche, leur place dans les listes et l'avancement de chacun ; seuls les nouveaux sont ajoutés.
- [ ] **G-05 [M]** Redémarrer le conteneur pendant une copie : la migration est « interrompue » et peut être reprise ou oubliée ; l'original est intact.
- [ ] **G-06 [M]** Sur la base de ComicRust, un administrateur modifie une fiche : un autre compte voit le changement ; un compte non administrateur ne peut rien modifier.

## 8. MCP et non-régression

- [ ] **M-01 [B]** Par MCP, les commandes de réglage MySQL et de migration sont refusées ; un compte restreint ne voit que ses dossiers.
- [ ] **N-01 [B]** Bibliothèque personnelle : scan, recherche, listes, lecture, extraction et couvertures fonctionnent comme en 0.2.0.
- [ ] **N-02 [M]** Partager puis retirer un dossier à un compte : effet immédiat, et aucun sous-dossier en double dans les dossiers surveillés.

---

## Anomalies

- (à remplir pendant la recette)

## Limites connues

- La base de ComicRack est toujours en lecture seule. Les listes viennent d'une copie de `ComicDb.xml`, à remplacer à la main.
- La liaison avec MySQL n'est pas chiffrée : réseau local seulement.
- Un nom de serveur, son adresse IP et une lettre de lecteur comptent pour des chemins différents : une ligne de correspondance pour chacun.
- Un seul fichier secret, donc un seul mot de passe MySQL à la fois ; une migration entre deux bases avec ce fichier exige le même serveur et le même mot de passe.
- Mémoire avec 20 000 livres et cinq comptes : environ 600 Mio, avec des pointes de 1,1 Gio après une modification en masse dans
  ComicRack. Prévoir 1,5 Gio, ou 2 Gio si les fiches sont très longues.
- Ajout à une base en service : un livre ajouté sans correspondance de chemin garde son chemin Windows, et refaire l'ajout ne le corrige pas.
  Vérifier les chemins dans l'aperçu avant de lancer. Une liste déjà présente n'est pas remplacée par une version plus récente.
- Un retour à la 0.2.0 ignore la bibliothèque commune, sans l'effacer.
- Pas encore disponibles : scripts, traduction, scan périodique, dispositions B et C.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | **GO** (Yoyo, 25/12/2026) |
