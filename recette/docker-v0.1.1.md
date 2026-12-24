# Recette ComicRust Docker docker-v0.1.1

| | |
|---|---|
| Version | docker-v0.1.1 (corrective : données partagées entre les comptes) |
| Image | `ghcr.io/imtheyoyo/comicrust:0.1.1` (publique, `linux/amd64`) |
| Empreinte | `sha256:3befceb44dc1a032d9dfd9f37560a2a13cd93f6706b499c2171c3163afda5b6f` |
| Contenu | Couvertures dans un cache commun, thèmes livrés non recopiés, migration des données de la 0.1.0, nom et version Docker, refus 409 pendant une analyse |
| Origine | Rapport de recette docker-v0.1.0 du 23/12/2026 (remarque C-04) et anomalies relevées par MCP |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Sauvegarder le dossier de données avant la mise à jour (`docs/docker/INSTALLATION.md`, section 4).

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy (deux configurations), `cargo test --all`, `cargo deny`, tests Python | local | OK |
| Données créées par le programme 0.1.0, passage en 0.1.1, retour en 0.1.0, puis 0.1.1 : livres, lecture, listes, préférences et dossiers identiques | local | OK |
| Un compte ne reçoit pas la couverture d'un livre qu'il n'a pas ; il ne peut pas remplacer celle d'un autre | local (`tests/api.rs`) | OK |
| Image : construction, démarrage, état de santé, arrêt propre ; compilation et tests Windows | CI | OK |

## 1. Mise à jour depuis la 0.1.0

- [ ] **U-01 [B]** Sauvegarder les données, passer l'étiquette à `0.1.1`, puis `docker compose pull` et `docker compose up -d` : le conteneur devient `healthy` et l'interface affiche la version 0.1.1.
- [ ] **U-02 [B]** Les comptes existants se connectent avec leur mot de passe ; livres, listes, avancement et préférences sont conservés.
- [ ] **U-03 [M]** Le thème choisi est conservé ; tous les thèmes livrés restent proposés.

## 2. Données partagées

- [ ] **P-01 [B]** Les couvertures s'affichent pour tous les comptes (le premier affichage peut être plus lent : elles sont recalculées).
- [ ] **P-02 [B]** Dans le dossier de données, les profils n'ont plus de dossier `couvertures` ni `scripts-desactives` ; les couvertures sont dans `commun/couvertures`.
- [ ] **P-03 [M]** Le dossier `themes` d'un profil est absent, vide, ou ne contient que des thèmes importés ou modifiés.
- [ ] **P-04 [M]** Avec deux comptes ayant le même dossier de BD, l'affichage des couvertures par le second n'augmente pas le nombre de fichiers de `commun/couvertures`.

## 3. Corrections

- [ ] **C-01 [m]** Le rapport affiché après la modification d'une fiche commence par « ComicRust Docker v0.1.1 ».
- [ ] **C-02 [m]** Marquer un livre comme lu pendant un scan : message « analyse en cours », et l'action passe après le scan.

## 4. Non-régression

- [ ] **N-01 [B]** Scan, recherche, listes et « Annuler » fonctionnent.
- [ ] **N-02 [B]** Lecture d'un CBZ, d'un CBR et d'un PDF, reprise à la bonne page.
- [ ] **N-03 [B]** Extraction de pages vers le dossier dédié.
- [ ] **N-04 [M]** Le pilotage MCP répond toujours avec le jeton existant.

---

## Anomalies

Aucune. C-02 n'a pas été reproduit à la main (scan trop court) ; la correction est couverte par un test automatique.

## Limites connues

- Un livre dont le fichier est absent (supprimé, ou disque non monté) n'a plus de couverture tant que le fichier n'est pas revenu.
- Les profils des comptes déjà supprimés (`profils-supprimes`) ne sont pas allégés.
- Le cache commun est limité à 2 Gio et oublie les couvertures inutilisées depuis 90 jours ; elles sont recalculées au besoin.
- Limites de la 0.1.0 inchangées : HTTP sans chiffrement, pas de MySQL, de scripts, de traduction, de scan périodique ni des dispositions B et C.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 24/12/2026 (tests MCP et tests manuels, aucune anomalie) |
