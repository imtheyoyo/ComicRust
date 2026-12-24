# Recette ComicRust Docker docker-v0.1.0

| | |
|---|---|
| Version | docker-v0.1.0 (première version Docker : serveur web pour le réseau local) |
| Image | `ghcr.io/imtheyoyo/comicrust:0.1.0` (publique, `linux/amd64`) |
| Empreinte | `sha256:5845e6040b3bca46273edc34aa684f3dcff0d7945567567070d98ac4a3e45a08` |
| Contenu | Comptes avec profil séparé, base SQLite, scan manuel, lecteur, extraction de pages, disposition A, pilotage MCP |
| Origine | Décisions de Yoyo du 22/12/2026 (`docs/docker/CONCEPTION.md`, section 8) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Pour cette première version, monter un petit dossier de copies de BD plutôt que la bibliothèque complète.
> La bibliothèque est montée en lecture seule : aucun fichier de BD ne peut être modifié.
> Ne pas exposer le port sur Internet : la connexion est en HTTP, sans chiffrement.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, `svelte-check`, builds Tauri et web | local | OK |
| Sans session : tout est refusé ; traversée de chemin, lien symbolique, écriture, CSRF, isolement des comptes, jetons MCP | local (`crates/comicrust-web/tests/api.rs`) | OK |
| Parcours dans un navigateur : premier compte, ajout de dossier, scan, couvertures, lecteur | local (Chromium, données factices) | OK |
| Revue de sécurité indépendante : dix défauts corrigés, un test par défaut | local | OK |
| Image : construction, démarrage sous un compte non root quelconque, état de santé, interface servie, arrêt propre | CI (`docker/essai_image.sh`) | OK |

## 1. Installation

- [ ] **I-01 [B]** En suivant `docs/docker/INSTALLATION.md` (`.env` rempli avec `PUID`, `PGID` et les trois dossiers), `docker compose up -d` tire l'image sans jeton et démarre ; `docker compose ps` affiche `healthy`.
- [ ] **I-02 [M]** Sans `PUID` ou `PGID` dans `.env`, `docker compose up` refuse de démarrer avec un message clair.
- [ ] **I-03 [B]** Depuis un autre poste du réseau, `http://<serveur>:8080` affiche l'écran de création du premier compte.

## 2. Comptes et sessions

- [ ] **C-01 [B]** Créer le premier compte (administrateur) avec le code d'installation affiché par `docker compose logs comicrust` ; un code faux est refusé, un mot de passe de moins de 10 caractères est refusé.
- [ ] **C-02 [B]** Se déconnecter puis se reconnecter ; un mauvais mot de passe est refusé.
- [ ] **C-03 [B]** Fenêtre « Compte » : créer un second compte non administrateur ; il se connecte mais ne voit pas la gestion des comptes.
- [ ] **C-04 [B]** Les deux comptes sont indépendants : bibliothèque, listes, avancement de lecture et préférences de l'un n'apparaissent pas chez l'autre.
- [ ] **C-05 [M]** Changer son mot de passe (les autres sessions et les jetons MCP du compte sont révoqués) ; réinitialiser puis supprimer le second compte depuis l'administrateur.
- [ ] **C-06 [m]** Après plusieurs mauvais mots de passe de suite, la connexion est bloquée un moment avec un message.

## 3. Bibliothèque

- [ ] **B-01 [B]** Première configuration : la bibliothèque du compte est créée, sans proposition ComicRack ni MySQL.
- [ ] **B-02 [B]** Ajouter un dossier avec l'explorateur du serveur : seuls les dossiers déclarés sont accessibles.
- [ ] **B-03 [B]** Scanner : la progression s'affiche, les livres et leurs couvertures apparaissent.
- [ ] **B-04 [B]** Recherche, tri, filtres, piles par série, vue tableau et panneau de détails fonctionnent.
- [ ] **B-05 [B]** Listes : créer, renommer, ajouter et retirer des livres, supprimer ; liste intelligente ; « Annuler » et Ctrl+Z.
- [ ] **B-06 [M]** Modifier une fiche : la valeur est enregistrée dans la base, le fichier de BD n'est pas modifié.
- [ ] **B-07 [M]** Changer de thème, recharger la page : le choix est conservé.

## 4. Lecteur

- [ ] **L-01 [B]** Ouvrir un CBZ, un CBR et un PDF : les pages s'affichent ; page simple, double page, défilement et zoom fonctionnent.
- [ ] **L-02 [B]** Fermer puis rouvrir un livre : la lecture reprend à la bonne page ; le livre passe en « lu » à la fin.
- [ ] **L-03 [m]** Lecture depuis un téléphone ou une tablette du réseau.

## 5. Extraction

- [ ] **E-01 [B]** Extraire des pages : les images arrivent dans le dossier d'extraction du NAS, au format d'origine.
- [ ] **E-02 [B]** Les fichiers extraits appartiennent bien au compte `PUID:PGID`.
- [ ] **E-03 [B]** Il est impossible de choisir une destination hors du dossier d'extraction.

## 6. Pilotage MCP

- [ ] **M-01 [B]** Fenêtre « Compte » : créer un jeton MCP ; il n'est affiché qu'une fois.
- [ ] **M-02 [M]** Un client MCP configuré avec ce jeton liste les commandes et lit la bibliothèque du compte.
- [ ] **M-03 [B]** Après suppression du jeton, le client est refusé.

## 7. Exploitation

- [ ] **X-01 [B]** `docker compose down` puis `up -d` : comptes, bibliothèque et avancement sont conservés (il faut se reconnecter).
- [ ] **X-02 [M]** Mémoire et processeur raisonnables pendant un scan et une lecture (`docker stats`).
- [ ] **X-03 [m]** L'interface masque ce qui n'existe pas en Docker : mises à jour, scripts, traduction, conversion et renommage de fichiers.

---

## Anomalies

- **E-02** : levée le 23/12/2026. Les fichiers appartiennent au bon compte et sont lisibles par tous ; l'explorateur Windows
  montrait une ancienne liste du partage réseau. Ils sont apparus après réouverture du dossier. Aucun défaut de ComicRust.
- Les rapports et le diagnostic affichent « ComicRust-Tauri v1.1.0 » au lieu de la version Docker.
- Une action lancée pendant un scan répond 500 au lieu de 409 ; elle passe une fois le scan terminé.
- L'interface lance un scan à son ouverture : la limite « pas de scan automatique » vise seulement le scan périodique.
- **C-04** (remarque) : couvertures et thèmes livrés sont copiés dans chaque profil.

## Limites connues

- HTTP sans chiffrement : mot de passe, cookie et jetons MCP circulent en clair sur le réseau local.
- Les WebComics (`.cbw`) ne s'ouvrent pas en Docker : ils peuvent désigner n'importe quel fichier ou adresse, ce qui contournerait la protection des dossiers.
- Le dossier d'extraction est commun à tous les comptes ; un export de liste refuse un nom de fichier déjà pris.
- Au-delà d'environ six onglets ComicRust ouverts dans un même navigateur, l'interface peut se bloquer.
- Un redémarrage du conteneur déconnecte tous les comptes.
- Chaque compte a sa propre base : chacun ajoute ses dossiers et lance son scan.
- Pas encore disponibles : dispositions B et C, MySQL et migration, scripts, traduction, scan automatique, écriture dans les fichiers de BD, téléchargement depuis le navigateur.
- En HTTP, le navigateur interdit la copie d'une image de page dans le presse-papiers.
- La progression d'un scan disparaît après une coupure réseau, jusqu'à l'événement suivant.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | Remplacée par `docker-v0.1.1` (NO-GO proposé le 23/12/2026 pour E-02, levé ensuite : aucun défaut de ComicRust) |
