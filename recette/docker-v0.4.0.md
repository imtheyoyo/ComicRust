# Recette ComicRust Docker docker-v0.4.0

| | |
|---|---|
| Version | docker-v0.4.0 (dispositions B et C, scripts Python, trois corrections) |
| Image | `ghcr.io/imtheyoyo/comicrust:0.4.0` (publique, `linux/amd64`) |
| Empreinte | `sha256:8b83c5d85bbe38a8388e5d9acf41150cc18007bc1bb3d40ed0629295ec577e12` |
| Contenu | Trois dispositions au choix de chaque compte ; scripts Python pour les administrateurs ; écriture facultative des fiches ComicRack ; 2 à 5 colonnes sur téléphone |
| Origine | Demandes et décisions de Yoyo du 25/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Avant de commencer : sauvegarder le dossier de données, conteneur arrêté (`docs/docker/INSTALLATION.md`, section 5).
> Avant les sections 5 et 6 : sauvegarder aussi la base MySQL de ComicRack et la bibliothèque, puis travailler sur quelques **copies** de livres.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy (deux configurations), `cargo test --all`, `cargo deny`, `svelte-check`, builds Tauri et web | local et CI | OK |
| Tests MySQL : MariaDB 10.11 en local, MySQL 8 en CI | local et CI | OK |
| Base de ComicRack factice comparée en entier avant et après : seuls les champs demandés changent | local | OK |
| Scripts hostiles : comptes, mots de passe, serveur et dossiers interdits hors d'atteinte | local | OK |
| Bedetheque, Comic Vine (faux sites), Library Organizer et WebP, de bout en bout sur des livres factices | local | OK |
| Dispositions, téléphone et tablette dans un navigateur ; paquet Windows de l'interface identique à l'octet près | local | OK |
| Revue de sécurité indépendante et contre-vérification : aucun compte ni mot de passe lu par un script hostile ; défauts trouvés corrigés | local | OK |
| Serveur tué net pendant des déplacements en série : livres intacts, fiches et fichiers remis d'accord au redémarrage | local | OK |
| Image : construction, démarrage, Python, état de santé, arrêt propre ; compilation et tests Windows | CI | OK |

## 1. Mise à jour depuis la 0.3.0

- [ ] **U-01 [B]** Sauvegarder, passer l'étiquette à `0.4.0`, `docker compose pull`, `docker compose up -d` : conteneur `healthy`, version 0.4.0 affichée.
- [ ] **U-02 [B]** Sans rien régler d'autre : même disposition qu'avant, mêmes livres, listes et avancement ; bibliothèque commune ComicRack toujours en lecture seule ; aucun menu *Scripts*.
- [ ] **U-03 [M]** Avec le fichier secret MySQL : la bibliothèque commune est en ligne et « Mot de passe : fichier secret Docker » reste affiché.

## 2. Dispositions

- [ ] **D-01 [B]** Choisir « Étagères » : accueil avec Reprendre la lecture, Ajoutés récemment et Séries ; ouvrir un livre depuis l'accueil.
- [ ] **D-02 [B]** Choisir « Tableau dense » : trier par une colonne, afficher la fiche, extraire des pages depuis l'onglet « Pages ».
- [ ] **D-03 [B]** Revenir à « Classique » : l'interface est la même qu'en 0.3.0.
- [ ] **D-04 [M]** La disposition est propre au compte et suit ce compte sur un autre ordinateur.
- [ ] **D-05 [M]** Dans les trois dispositions : listes, recherche, filtres, menu contextuel, réglages et changement de thème restent accessibles.
- [ ] **D-06 [M]** Compte restreint : l'accueil, les séries et les tâches du serveur ne montrent rien hors de ses dossiers.
- [ ] **D-07 [m]** Avec la bibliothèque réelle, le défilement reste agréable dans les trois dispositions.

## 3. Téléphone et bilan des listes

- [ ] **T-01 [B]** Sur téléphone, choisir 2, 3, 4 puis 5 colonnes : couvertures nettes, livre facile à toucher, choix gardé après rechargement.
- [ ] **T-02 [m]** Bilan des listes d'un compte restreint : plus de « ComicRack 0 ≠ ».

## 4. Scripts sur les fiches

- [ ] **S-01 [B]** Suivre la notice (section 7, étapes 1 à 3) : le journal annonce « Scripts Python activés » et le menu *Scripts* apparaît pour un administrateur.
- [ ] **S-02 [B]** Un compte non administrateur ne voit aucun menu *Scripts*.
- [ ] **S-03 [B]** Lancer « Nettoyer les fiches » sur quelques livres d'une bibliothèque personnelle : aperçu, puis *Appliquer* ; les fiches changent. *Annuler* les remet.
- [ ] **S-04 [M]** Bedetheque sur un livre : choix de la série et de l'album avec couvertures, aperçu, application.
- [ ] **S-05 [M]** Comic Vine sur un livre, avec votre clé : même parcours ; la clé n'est jamais réaffichée.
- [ ] **S-06 [M]** Déposer le script d'exemple de la notice dans le dossier des scripts, *Recharger*, le lancer.
- [ ] **S-07 [M]** Recharger la page pendant un script : il continue et sa fenêtre se retrouve. *Arrêter* l'arrête.

## 5. Scripts sur les fichiers (facultatif, sur des copies)

- [ ] **F-01 [B]** Sans l'étape 4 de la notice : Library Organizer et « Convertir en WebP » sont refusés avant tout travail, avec une explication.
- [ ] **F-02 [B]** Étape 4 faite : Library Organizer range deux ou trois copies ; fichiers déplacés, fiches à jour, livres lisibles. *Annuler* les remet en place.
- [ ] **F-03 [B]** « Convertir en WebP » sur une copie : le livre s'ouvre, ses pages sont complètes, et il s'ouvre aussi depuis un PC par le partage réseau.

## 6. Fiches de la base ComicRack (facultatif)

- [ ] **C-01 [B]** Avec l'utilisateur MySQL limité à `SELECT` : l'écriture est annoncée impossible, avec les droits à donner ; rien n'est enregistré.
- [ ] **C-02 [B]** Droits donnés et écriture confirmée : changer la note d'un livre dans ComicRust ; ComicRack montre cette note, et rien d'autre n'a changé sur ce livre.
- [ ] **C-03 [B]** Ouvrir une fiche dans ComicRust, modifier et enregistrer le même livre dans ComicRack, puis enregistrer dans ComicRust : refus clair, la valeur de ComicRack est gardée.
- [ ] **C-04 [B]** Lire quelques pages dans ComicRust : l'avancement ne change pas dans ComicRack.
- [ ] **C-05 [M]** Bedetheque ou Comic Vine sur un livre de cette bibliothèque : le résultat apparaît dans ComicRack.
- [ ] **C-06 [B]** Un compte non administrateur ne peut toujours rien modifier.

## 7. MCP et non-régression

- [ ] **M-01 [B]** Par MCP, les commandes de scripts et de réglage de la base commune sont refusées.
- [ ] **N-01 [B]** Lecture, extraction par livre, scan, recherche, listes et dossiers partagés fonctionnent comme en 0.3.0.

---

## Anomalies

- D-01, accueil « Étagères » : la largeur du détail du livre ne se règle pas depuis cette page (elle se règle dans « Livres »). Correctif prévu dans la
  prochaine grande mise à jour.

## Limites connues

- Le réseau reste ouvert aux scripts : ne déposer que des scripts dont l'origine est connue.
- Avec l'écriture des fichiers activée, un script défectueux peut abîmer un livre : sauvegarder d'abord.
- Pas de scripts lancés tout seuls (automatismes) ni de mise à jour des scripts depuis GitHub.
- Base ComicRack : tables InnoDB exigées ; ComicRack ouvert réécrit parfois la fiche reçue, « Annuler » est alors refusé.
- Listes, ajout, retrait et déplacement de livres à la main restent impossibles dans la bibliothèque commune ComicRack.
- Par MCP, les fiches de la base ComicRack restent en lecture seule, même pour un administrateur.
- Un dossier créé par un script appartient au compte `PUID`, avec les droits par défaut du conteneur.
- L'extraction s'affiche sans pourcentage dans « Tâches du serveur ».
- Pas encore disponibles : traduction, scan périodique.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | **GO** (Yoyo, 25/12/2026) |
