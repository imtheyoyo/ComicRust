# Recette ComicRust Docker docker-v0.5.0

| | |
|---|---|
| Version | docker-v0.5.0 (analyse périodique, traduction, mise à jour des scripts, accueil « Étagères ») |
| Image | `ghcr.io/imtheyoyo/comicrust:0.5.0` (publique, `linux/amd64`) |
| Empreinte | `sha256:3fa709059f2c42b7d05990a46cf36a733430f2c439691c125deed52542643044` |
| Contenu | Analyse automatique des dossiers ; traduction en français des textes écrits par les scripts ; mise à jour des scripts fournis depuis GitHub ; accueil « Étagères » corrigé et complété |
| Origine | Demandes de Yoyo du 25/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Avant de commencer : sauvegarder le dossier de données, conteneur arrêté (`docs/docker/INSTALLATION.md`, section 5).
> L'analyse automatique ne concerne pas la bibliothèque de ComicRack : la tester sur une bibliothèque personnelle.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy (deux configurations), `cargo test --all`, `cargo deny`, `svelte-check`, builds Tauri et web | local et CI | OK |
| Tests MySQL : MariaDB 10.11 en local, MySQL 8 en CI | local et CI | OK |
| Analyse automatique : disque absent, dossier vide, disparition massive, changement d'heure, redémarrage, passage manqué | local | OK |
| Mise à jour des scripts : lots altérés, coupures, nouvelle image, deux administrateurs, script en cours (faux dépôt) | local | OK |
| Traduction : aperçu, pannes, quota, arrêt, clés jamais renvoyées (faux services) | local | OK |
| Paquet Windows de l'interface identique à l'octet près | local | OK |
| Revue de sécurité indépendante : aucune fuite, base ComicRack et fichiers jamais touchés ; quatre défauts trouvés puis corrigés | local | OK |
| Image : construction, démarrage, état de santé, arrêt propre ; compilation et tests Windows | CI | OK |

## 1. Mise à jour depuis la 0.4.0

- [ ] **U-01 [B]** Sauvegarder, passer l'étiquette à `0.5.0`, `docker compose pull`, `docker compose up -d` : conteneur `healthy`, version 0.5.0 affichée.
- [ ] **U-02 [B]** Sans rien régler : mêmes livres, listes, avancement, disposition et scripts qu'avant ; analyse automatique et traduction désactivées.

## 2. Accueil « Étagères »

- [ ] **D-01 [B]** Cliquer sur un livre de l'accueil, puis tirer la barre entre les livres et le détail : le détail s'élargit et se réduit. Double-clic : largeur par défaut.
- [ ] **D-02 [M]** Cette largeur est la même dans « Livres » et dans les autres dispositions, et elle est gardée après rechargement.
- [ ] **D-03 [M]** Sur l'accueil : sélectionner plusieurs livres avec Ctrl ou Maj, et utiliser le clic droit sur un livre et sur une série.

## 3. Analyse automatique des dossiers (bibliothèque personnelle)

- [ ] **A-01 [B]** Régler « Chaque jour » à une heure proche, fermer la page, ajouter un livre dans un dossier surveillé : après l'heure, le livre est là et les réglages montrent le dernier passage.
- [ ] **A-02 [B]** Redémarrer le conteneur : le réglage est gardé et le prochain passage est affiché.
- [ ] **A-03 [B]** Rendre un petit dossier surveillé vide ou inaccessible avant un passage (par exemple un dossier d'essai renommé) : il est annoncé comme sauté et aucun de ses livres n'est marqué manquant, même en rouvrant la page. Ne pas lancer le scan à la main pendant ce test.
- [ ] **A-04 [M]** Un livre lu pendant un passage reste fluide ; liste, défilement et sélection ne changent pas.
- [ ] **A-05 [M]** Compte sur la bibliothèque commune de ComicRack : une phrase explique qu'il n'y a rien à régler.
- [ ] **A-06 [B]** « Retirer de la bibliothèque » un livre d'essai, puis attendre un passage : il ne revient pas.
- [ ] **A-07 [B]** Choisir « Jamais » : plus aucun passage.

## 4. Mise à jour des scripts

- [ ] **S-01 [B]** Administrateur, *Gérer les scripts…*, *Mises à jour*, *Rechercher une mise à jour* : réponse claire, « à jour » si rien de nouveau n'est publié.
- [ ] **S-02 [B]** Scripts et réglages toujours présents après la mise à jour de l'image, clé Comic Vine comprise ; un script fourni se lance.
- [ ] **S-03 [M]** Si une mise à jour est proposée : l'installer, lancer Bedetheque, puis revenir aux scripts de l'image.

## 5. Traduction automatique

- [ ] **T-01 [B]** Choisir un service, saisir sa clé s'il en faut une, *Tester la connexion* : la phrase d'essai revient en français. La clé n'est plus jamais affichée.
- [ ] **T-02 [B]** Traduction activée, lancer Comic Vine sur un livre : l'aperçu montre le résumé en français, et la fiche aussi après *Appliquer*.
- [ ] **T-03 [M]** Avec une clé fausse : le script se termine, le texte d'origine est gardé et un avertissement s'affiche.
- [ ] **T-04 [M]** Traduction désactivée : le texte reste dans sa langue d'origine.

## 6. Droits, MCP et non-régression

- [ ] **P-01 [B]** Un compte non administrateur ne voit ni la mise à jour des scripts ni la traduction, et ne peut pas régler la bibliothèque commune.
- [ ] **M-01 [B]** Par MCP, les réglages de l'analyse automatique et de la traduction, et la mise à jour des scripts, sont refusés.
- [ ] **N-01 [B]** Lecture, scan manuel, recherche, listes, extraction, scripts et bibliothèque commune ComicRack fonctionnent comme en 0.4.0.

---

## Anomalies

- Aucune.

## Limites connues

- L'analyse automatique ne marque pas une série supprimée d'un coup (5 livres ou plus) : par prudence, elle le signale. Lancer le scan à la main pour confirmer.
- Elle ne s'applique pas à la bibliothèque de ComicRack, où ComicRack ajoute les livres.
- Livre retiré puis remplacé par un autre fichier au même endroit et sous le même nom : l'analyse automatique l'ignore ; un scan lancé à la main l'ajoute.
- Un scan lancé à la main ajoute de nouveau les livres retirés dont le fichier est toujours là, sans leurs notes ni leur avancement. Il marque aussi manquants les livres d'un
  disque absent.
- La traduction ne porte que sur les textes écrits par les scripts. Ces textes partent vers le service choisi.
- Mise à jour des scripts : tout le lot à la fois, seulement à la demande.
- Pas encore disponibles : scripts lancés tout seuls, serveur OPDS.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | **GO** (Yoyo, 26/12/2026) |
