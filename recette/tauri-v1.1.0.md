# Recette ComicRust Tauri tauri-v1.1.0

| | |
|---|---|
| Version | tauri-v1.1.0 (couche de commandes neutre, préparation de la version Docker) |
| Paquet | `ComicRust-Tauri-tauri-v1.1.0-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.1.0-symboles-pdb.zip`, à part) |
| SHA-256 | `16bb5f9a724af6b0af6e960c3ab081105d6e3530ce4737870fe48c09aefa3f70` |
| Contenu | Toutes les commandes passent par un registre commun sans dépendance à Tauri ; adresses des images et dossier de données paramétrables ; aucun changement visible |
| Origine | Décision de Yoyo du 22/12/2026 : commencer le travail Docker par la version B |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

**Particularité de cette version :** rien ne doit changer pour l'utilisateur. Toute différence de comportement
par rapport à la 1.0.27 est une anomalie. La recette est donc une non-régression complète : chaque famille de
commandes est exercée au moins une fois.

> Utiliser une bibliothèque de test ou quelques livres de test : ne pas modifier les fichiers existants.
> Les tests d'écriture dans les fichiers se font sur des copies.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (sans fonctionnalité, puis avec `app,mcp`), `cargo test --all` (dont MySQL), `cargo deny`, tests Python, `svelte-check`, `vite build` | local | OK |
| Registre des commandes : aucun doublon, tous les noms dans `commandes.txt`, chaque commande est dans le registre ou dans la liste « Tauri seul » documentée, chemins de `generate_handler!` cohérents | local (`tests_registre.rs`) | OK |
| Pour chaque commande portée : appel par le registre (JSON, sans Tauri) identique à l'appel direct | local (`tests_lot1` à `tests_lot5`, `tests_registre`) | OK |
| Permissions Tauri : chaque commande autorisée dans `capabilities/default.json` | local (`tests_permissions.rs`) | OK |
| Adresses des images : formes Tauri (Windows et autres) et HTTP vérifiées | local (`tests_biblio.rs`, `tests_lecteur.rs`) | OK |
| `COMICRUST_DATA` et dossier des scripts : choix du dossier testé sans toucher à l'environnement | local (`portable.rs`, `tests_scripts.rs`) | OK |
| CI Windows + Ubuntu, build de la release Windows | CI | OK |

## 1. Mise à jour

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.1.0 (scripts compris) et l'application redémarre avec la bibliothèque intacte.
- [ ] **P-02 [M]** « À propos » affiche la version 1.1.0 ; « Nouveautés… » affiche le texte de cette version.

## 2. Démarrage et fermeture

- [ ] **D-01 [B]** Démarrage à froid : la bibliothèque s'ouvre, les couvertures s'affichent, aucune erreur dans le journal.
- [ ] **D-02 [B]** Fermeture puis réouverture : réglages, dernière liste, tailles de fenêtre retrouvés.
- [ ] **D-03 [M]** Lancer une seconde fois ComicRust avec un fichier en argument : le fichier s'ouvre dans l'instance déjà lancée.
- [ ] **D-04 [M]** Les scripts d'exemple sont présents au premier démarrage et les scripts automatiques se lancent.

## 3. Bibliothèque, images et lecteur

- [ ] **B-01 [B]** Liste des livres, tri, recherche, filtres, piles : affichage normal, nombres corrects.
- [ ] **B-02 [B]** Les couvertures s'affichent (vue grille, liste, piles) ; les vignettes du lecteur aussi.
- [ ] **B-03 [B]** Ouvrir un CBZ, un CBR et un PDF : les pages s'affichent, le zoom, le mode double page et le changement de page fonctionnent.
- [ ] **B-04 [B]** La page lue est mémorisée à la fermeture et reprise à la réouverture ; le livre passe en « lu » en fin de lecture.
- [ ] **B-05 [M]** Fichiers récents : ajout, retrait d'une entrée, « Vider ».
- [ ] **B-06 [M]** Extraction de pages d'un livre vers un dossier de test : fichiers créés, rapport affiché.
- [ ] **B-07 [M]** Ajouter puis retirer un dossier de la bibliothèque (mode ComicRust) ; lancer un scan : progression affichée, bilan correct, aucune erreur.
- [ ] **B-08 [M]** Livres manquants : la détection, la recherche d'un fichier déplacé et l'application des relocalisations fonctionnent sur des copies.

## 4. Listes

- [ ] **L-01 [B]** Créer, renommer, dupliquer, déplacer et supprimer une liste de lecture ; ajouter et retirer des livres.
- [ ] **L-02 [B]** Liste intelligente : modifier les critères, aperçu, enregistrement ; le contenu se met à jour.
- [ ] **L-03 [M]** Importer et exporter une liste au format CBL (sur des fichiers de test).
- [ ] **L-04 [B]** « Annuler » et Ctrl+Z défont la dernière action (liste, fiche, lu / non lu, retrait).
- [ ] **L-05 [M]** Groupes et piles : déplacer un groupe ou une pile dans une liste, décaler.

## 5. Édition

- [ ] **E-01 [B]** Modifier un champ d'un livre puis de plusieurs livres : valeurs enregistrées, bilan affiché, événements reçus (la fenêtre se met à jour sans rechargement).
- [ ] **E-02 [B]** Sur une copie : écrire les informations dans le fichier (ComicInfo.xml) ; progression affichée.
- [ ] **E-03 [M]** Sur une copie : conversion CBR vers CBZ ; progression, annulation possible.
- [ ] **E-04 [M]** Sur une copie : renommer / déplacer avec modèle de nom ; annuler l'opération en cours.
- [ ] **E-05 [M]** Propositions de valeurs, vérification des champs, valeur personnalisée.
- [ ] **E-06 [M]** Onglet Pages : lire, supprimer, transformer des pages (rotation) d'un livre de test.

## 6. Scripts

- [ ] **S-01 [B]** Lancer un script d'exemple sur un livre : journal affiché, résultat appliqué.
- [ ] **S-02 [M]** Bedetheque, Comic Vine : la recherche fonctionne (clé factice acceptée pour Comic Vine ; ne pas enregistrer de clé réelle dans ce rapport).
- [ ] **S-03 [M]** Réglages d'un script : lecture, écriture, rechargement des scripts, scripts automatiques.
- [ ] **S-04 [M]** Mise à jour des scripts depuis le menu : vérification et installation.

## 7. Réglages, thèmes, traduction, transfert

- [ ] **R-01 [B]** Changer de thème et de disposition, redémarrer : choix conservés.
- [ ] **R-02 [M]** Réglages de traduction (DeepL, Google) : test de la traduction fonctionnel ; la clé n'apparaît nulle part en clair.
- [ ] **R-03 [M]** Connexion MySQL (base de test uniquement) : test de connexion et ouverture.
- [ ] **R-04 [M]** Transfert de livres vers un dossier de test : progression, annulation.
- [ ] **R-05 [m]** Fenêtre de diagnostic : mémoire et système renseignés ; ouvrir le rapport de plantage fonctionne.

## 8. Événements, mémoire, pilotage

- [ ] **EV-01 [B]** Les quatre familles d'événements arrivent : scan, édition, transfert, scripts (barres de progression et mises à jour de la vue, sans rechargement manuel).
- [ ] **MEM-01 [M]** Mémoire et performances comparables à la 1.0.27 (protocole `docs/tauri/performances.md`, ouverture et défilement sur une grande bibliothèque).
- [ ] **MCP-01 [M]** Le pilotage MCP de la copie autonome fonctionne toujours (état, liste des livres, ouverture d'un livre, capture d'écran).

---

## Anomalies

*(à remplir pendant la recette)*

## Limites connues

- Aucune fonctionnalité nouvelle : seules les variables d'environnement `COMICRUST_DATA` et `COMICRUST_SCRIPTS` sont ajoutées, utiles surtout à la version Docker.
- Cinq commandes restent propres à Tauri (fermeture et réglages de la mise à jour, titre de fenêtre, lancement initial, fichiers transmis) ; la liste et les raisons sont dans `crates/comicrust-tauri/src/commandes/tauri_seul.txt`.
- Rien n'a pu être compilé ni exécuté sous Windows dans l'environnement de développement : la recette est la première exécution réelle sous Windows de la nouvelle couche.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 22/12/2026 (recette complète : tests MCP sur la copie autonome et tests manuels, aucune anomalie) |
