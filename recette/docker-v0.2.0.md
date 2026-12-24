# Recette ComicRust Docker docker-v0.2.0

| | |
|---|---|
| Version | docker-v0.2.0 (dossiers partagés par compte) |
| Image | `ghcr.io/imtheyoyo/comicrust:0.2.0` (publique, `linux/amd64`) |
| Empreinte | `sha256:0f112925d52ae307e9e75eab4f3ef9cf7ac0d01b83f970967e82afff0787090e` |
| Contenu | Choix des dossiers ou sous-dossiers visibles par chaque compte, modifiable à tout moment ; extraction séparée par compte |
| Origine | Demande de Yoyo du 24/12/2026 : seul le compte principal a accès à tous les dossiers |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Sauvegarder le dossier de données avant la mise à jour (`docs/docker/INSTALLATION.md`, section 4).
> Un retour à la 0.1.1 supprime toutes les restrictions : chaque compte y revoit la bibliothèque entière.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy (deux configurations), `cargo test --all`, `cargo deny`, `svelte-check`, builds Tauri et web | local | OK |
| Chaque commande prenant un chemin ou un livre essayée hors des dossiers partagés : refusée | local (`tests/dossiers.rs`) | OK |
| Revue de sécurité indépendante : aucune fuite ni élévation ; sept défauts trouvés puis corrigés | local | OK |
| Image : construction, démarrage, état de santé, arrêt propre ; compilation et tests Windows | CI | OK |

## 1. Mise à jour depuis la 0.1.1

- [ ] **U-01 [B]** Sauvegarder, passer l'étiquette à `0.2.0`, `docker compose pull`, `docker compose up -d` : conteneur `healthy`, version 0.2.0 affichée.
- [ ] **U-02 [B]** Le compte principal retrouve ses livres, ses listes et son avancement, et voit tous les dossiers.
- [ ] **U-03 [B]** Un ancien compte non administrateur se connecte, ne voit aucun livre et lit « Aucun dossier partagé : demandez à l'administrateur. »
- [ ] **U-04 [B]** Dans la fenêtre « Compte » de l'administrateur, ce compte est signalé sans dossier. Après partage de son ancien dossier, il retrouve ses livres, ses listes et son avancement.

## 2. Création d'un compte

- [ ] **C-01 [B]** « Nouveau compte… » : l'arbre montre les dossiers et sous-dossiers du serveur, sans le dossier d'extraction ; la création est impossible sans dossier coché.
- [ ] **C-02 [B]** Cocher un seul sous-dossier : le nouveau compte ne voit que lui, dans la bibliothèque comme dans l'explorateur de dossiers.
- [ ] **C-03 [M]** Cocher un dossier parent coche et verrouille ses sous-dossiers ; cocher un sous-dossier laisse le parent en état intermédiaire.
- [ ] **C-04 [M]** Le scan du nouveau compte ne trouve que les livres des dossiers partagés, sans dossier à ajouter à la main.
- [ ] **C-05 [M]** Créer un administrateur : pas d'arbre, et l'explication « voit tous les dossiers ».

## 3. Modification des droits

- [ ] **D-01 [B]** Ajouter un dossier à un compte connecté sur un autre poste : ses nouveaux livres deviennent accessibles sans reconnexion.
- [ ] **D-02 [B]** Retirer un dossier pendant que ce compte lit un de ses livres : le lecteur se ferme avec un message, et les livres disparaissent de la bibliothèque, des listes et de la recherche.
- [ ] **D-03 [B]** Remettre le dossier : les livres reviennent avec leur avancement et leur place dans les listes.
- [ ] **D-04 [M]** Un avertissement s'affiche avant tout retrait d'accès.
- [ ] **D-05 [m]** Compte restreint, dossier retiré : supprimer une liste qui contient des livres masqués affiche un avertissement.

## 4. Extraction

- [ ] **E-01 [B]** Un compte restreint extrait une page : elle arrive dans `extraction/<nom du compte>` ; il ne voit ni les fichiers des autres comptes ni la racine du dossier.
- [ ] **E-02 [M]** Le compte principal voit tout le dossier d'extraction.

## 5. MCP et non-régression

- [ ] **M-01 [B]** Avec le jeton d'un compte restreint, un client MCP ne voit que les dossiers partagés.
- [ ] **N-01 [B]** Compte principal : scan, recherche, listes, lecture, extraction et couvertures fonctionnent comme en 0.1.1.
- [ ] **N-02 [M]** Avec la bibliothèque réelle, l'ouverture et la recherche restent rapides pour un compte restreint.

---

## Anomalies

- Aucun échec (rapport : `rapports/docker-v0.2.0-2026-12-24.txt`). E-02 non testé.
- Mineur, relevé par MCP : après un changement de droits, un sous-dossier reste dans les dossiers surveillés alors que son parent
  y est aussi. Sans effet sur les livres (aucun doublon) ; à nettoyer dans une prochaine version.

## Limites connues

- Tout compte administrateur voit tous les dossiers.
- Les pages extraites avant un retrait d'accès restent dans le sous-dossier du compte.
- Un livre masqué déplacé vers un dossier partagé garde son avancement seulement si son nom et sa taille le désignent sans ambiguïté.
- L'historique « Annuler » d'un compte est vidé quand ses droits changent.
- Pas encore disponibles : MySQL et migration, scripts, traduction, scan périodique, dispositions B et C.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 24/12/2026 (18 OK, E-02 non testé, tests MCP complémentaires) |
