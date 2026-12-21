# Recette ComicRust Tauri tauri-v1.0.20

| | |
|---|---|
| Version | tauri-v1.0.20 (permissions par commande, limite MCP) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.20-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.20-symboles-pdb.zip`, à part) |
| SHA-256 | `042eb270854ffc5b49d73abcd95926896fee9a43b2669277689c88d6b2eb27bb` |
| Contenu | Permissions par commande Tauri (140 commandes déclarées, une permission chacune), 8 connexions MCP simultanées au plus et délai de lecture de 30 s, correction de l'arrêt des scripts Python (course au démarrage, SIGINT ignoré), `actions/upload-artifact` en version 7 (Node 24) |
| Origine | [recette tauri-v1.0.19](tauri-v1.0.19.md), points laissés ouverts (permissions par commande, limite MCP, avertissement Node 20 de la CI) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | ✅ |
| CI Windows + Ubuntu | CI | ✅ |
| Cohérence des permissions : commandes enregistrées, liste déclarée, permissions de la fenêtre, appels de l'interface (le test échoue si l'une manque) | local | ✅ |
| Serveur MCP : 8 connexions tenues, la neuvième refusée en 503, une nouvelle acceptée après fermeture, compteur à 0 après erreur ou panique | local | ✅ |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.20 et l'application redémarre avec la bibliothèque intacte.

## 2. Permissions par commande

- [x] **PC-01 [B]** Parcourir chaque écran : bibliothèque (grille, tableau, piles), listes, filtres rapides, lecteur (ouvrir un livre, tourner les pages, fermer), fiche d'informations, édition d'un livre de test, livres manquants, dossiers surveillés, Réglages (thèmes, connexion), « Aide et à propos ». Aucune fonction ne reste inactive, aucun message d'erreur de type « commande non autorisée ».
- [x] **PC-02 [B]** Menus Scripts et Plus : lancer un script d'exemple sur un livre de test (par exemple Nettoyage en aperçu) : le formulaire s'ouvre, le résultat s'affiche.
- [x] **PC-03 [M]** Console du navigateur intégré (`get_logs`) : aucune erreur de permission après le parcours de PC-01 et PC-02.
- [x] **PC-04 [M]** Fenêtre : plein écran (F11) et sortie (Échap), déplacement et redimensionnement, fermeture et réouverture : la taille et la position sont restaurées. Boîtes Ouvrir un fichier et Enregistrer sous (export d'un thème) fonctionnent.

## 3. Serveur MCP

- [x] **MC-01 [M]** Pilotage MCP habituel (captures, clics, saisie, attente) : fonctionne comme en 1.0.19.
- [ ] **MC-02 [m]** Plus de 8 connexions ouvertes en même temps : la neuvième reçoit « trop de connexions » ; après fermeture d'une, une nouvelle connexion est acceptée. L'application reste utilisable pendant le test.

## 4. Non-régression

- [x] **N-01 [B]** Bibliothèque, listes, filtres rapides, piles, lecteur, fiche d'informations, glisser-déposer : fonctionnement inchangé.
- [x] **N-02 [M]** Menus Scripts, Library Organizer et « Gérer les scripts » inchangés.
- [x] **N-03 [M]** Marquer un livre lu, fermer l'application : seul `comicrust.db` reste dans `data\` (pas de `-wal` ni de `-shm`). *(Yoyo)*
- [x] **N-04 [M]** Copie liée à ComicRack : bibliothèque en lecture seule, chargement complet. *(Yoyo)*

## 5. Intégration continue

- [x] **CI-01 [m]** Dans le résumé d'une exécution de la CI sur GitHub, l'avertissement « Node.js 20 is deprecated » concernant `actions/upload-artifact` n'apparaît plus. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.19](tauri-v1.0.19.md).
- La signature cryptographique des mises à jour est en attente (choix de gestion de clé).
- Le comportement des permissions à l'exécution ne peut être validé que dans l'application Windows (PC-01 à PC-04).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 4 | 4 (P-01, PC-01, PC-02, N-01) | 0 |
| [M] majeurs | 6 | 6 | 0 |
| [m] mineurs | 2 | 1 (CI-01) ; MC-02 non déroulé (couvert par les tests automatisés) | 0 |

**Décision :** GO prononcé par Yoyo le 21/12/2026.
