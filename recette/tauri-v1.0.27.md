# Recette ComicRust Tauri tauri-v1.0.27

| | |
|---|---|
| Version | tauri-v1.0.27 (annuler la dernière action, confirmation sur Suppr en liste de lecture, fenêtre « Retirer » vide, Bedetheque « 0088 », journal Comic Vine) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.27-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.27-symboles-pdb.zip`, à part) |
| SHA-256 | `e5b72afe236287a749f21cd06683b08a2ed0f8ed86b07e089365730389e31f62` |
| Contenu | Historique d'annulation (20 niveaux), bouton « Annuler » et Ctrl+Z ; avertissements et fenêtre de retrait renforcés ; deux corrections de scripts |
| Origine | Demande de Yoyo du 21/12/2026 (version 1.0.27) et rapport de recette 1.0.26 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser une bibliothèque de test ou quelques livres de test : ne pas modifier les fichiers existants.
> Les tests d'annulation de fichiers (AN-07) se font sur des copies.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | OK |
| Annulation : listes (création, renommage, suppression avec sous-arbre, déplacement, livres d'une liste), pile de 20, conflit refusé | local (`tests_historique.rs`) | OK |
| Annulation : fiches, lu / non lu, retrait, renommage | local (tests Rust) | OK |
| Bedetheque : « 0088 - Inconnue (1987) #3.cbz » → recherche « inconnue » | local (`bedetheque.rs`) | OK |
| Comic Vine : « Remplacer » = OUI remplace Number et Title ; journal avec mode et champs | local (`scripts_exemples.rs`) | OK |
| CI Windows + Ubuntu, build de la release Windows | CI | OK |

## 1. Mise à jour

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.0.27 (scripts compris) et l'application redémarre avec la bibliothèque intacte.

## 2. Annuler la dernière action

- [ ] **AN-01 [B]** Le bouton « Annuler » est dans la barre d'outils. Grisé au démarrage ; son infobulle donne l'action à annuler dès qu'il y en a une.
- [ ] **AN-02 [B]** Renommer une liste, puis Ctrl+Z : le nom d'origine revient. Même chose avec le bouton.
- [ ] **AN-03 [B]** Supprimer une liste contenant des sous-listes, puis annuler : la liste et ses sous-listes reviennent à la même place.
- [ ] **AN-04 [B]** Déplacer une liste par glisser-déposer, ajouter puis retirer des livres d'une liste de lecture : chaque action s'annule dans l'ordre inverse.
- [ ] **AN-05 [B]** Modifier un champ de plusieurs livres (fiche), puis annuler : les anciennes valeurs reviennent pour tous.
- [ ] **AN-06 [M]** « Marquer comme lu » puis annuler : la page courante et l'état lu reviennent.
- [ ] **AN-07 [B]** Sur une copie de test : renommer ou déplacer un livre avec « Renommer / déplacer », puis annuler : le fichier revient à sa place d'origine et la fiche pointe dessus.
- [ ] **AN-08 [B]** Retirer des livres de la bibliothèque (mode ComicRust), puis annuler : les livres reviennent avec les mêmes listes de lecture.
- [ ] **AN-09 [M]** Faire plus de 20 actions : seules les 20 dernières sont annulables.
- [ ] **AN-10 [M]** Modifier une liste depuis un autre poste ou ComicRack, puis annuler dans ComicRust : l'annulation est refusée avec un message clair, sans rien casser.
- [ ] **AN-11 [m]** Ctrl+Z dans un champ de texte annule la saisie du champ (et pas l'action de la bibliothèque).
- [ ] **AN-12 [m]** En lecture seule (base ComicRack sans écriture), le bouton est grisé avec la raison dans l'infobulle.

## 3. Suppression et retrait

- [ ] **SU-01 [B]** Dans une liste de lecture, Suppr sur des livres demande confirmation (« Retirer N livre(s) de la liste… ») ; Entrée confirme, Échap annule ; les livres restent dans la bibliothèque.
- [ ] **SU-02 [B]** Dans la bibliothèque, Suppr ouvre « Retirer de la bibliothèque » avec le résumé « Retirer N livre(s)… » toujours visible, jamais vide, y compris après une sélection à la souris suivie de Suppr.
- [ ] **SU-03 [M]** Avec une grosse sélection (Ctrl+A), « Annuler » reste utilisable pendant « Vérification des fichiers… » ; après quelques secondes « Retirer sans vérifier » apparaît.

## 4. Scripts

- [ ] **BD-01 [B]** Livre « 0088 - Silver Surfer (1987) #44.cbz » : la recherche Bedetheque porte sur « Silver Surfer ».
- [ ] **CV-01 [B]** Comic Vine avec « Remplacer » = OUI : le journal commence par « Mode : les champs déjà remplis sont remplacés » et chaque livre liste ses champs modifiés.
- [ ] **CV-02 [M]** Comic Vine avec « Remplacer » = NON : le journal indique que seuls les champs vides sont remplis.

## 5. Non-régression

- [ ] **N-01 [B]** Bibliothèque, listes, lecteur, scripts, traduction automatique : fonctionnement inchangé.
- [ ] **N-02 [M]** Les listes créées, renommées ou supprimées dans ComicRust s'ouvrent normalement dans ComicRack (sur une copie de la base).

---

## Anomalies

*(à remplir pendant la recette)*

## Limites connues

- L'historique d'annulation est gardé en mémoire : il est vidé à la fermeture de l'application et au changement de bibliothèque.
- Non annulables : conversion CBR vers CBZ, écriture de ComicInfo.xml dans les fichiers, scans, transferts, réglages, thèmes, retrait de la bibliothèque en mode ComicRack (MySQL).
- Annuler une modification de fiche ne restaure pas un ComicInfo.xml déjà écrit dans le fichier.
- La suppression de pages (onglet Pages, touche Suppr) n'a pas de confirmation, par choix de Yoyo (22/12/2026) ; elle s'annule avec Annuler.
- Le Volume écrit par Comic Vine est l'année de début de la série.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 22/12/2026 (rapport du 22/12/2026 : 21 OK sur 21) |
