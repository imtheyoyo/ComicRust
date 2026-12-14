# Recette ComicRust Tauri tauri-v1.0.11

| | |
|---|---|
| Version | tauri-v1.0.11 (écriture des infos en tâche de fond, bouton de scan, script WebP, Library Organizer) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.11-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.11-symboles-pdb.zip`, à part) |
| SHA-256 | `dde88dcafd3e1d716be40e7efc8901222bafa0ac3b4a7bd0b31c2ddd2f7022cb` |
| Contenu | « Écrire les infos » en tâche de fond ; bouton « Lancer le scan des dossiers » ; script « Convertir en WebP » ; suppression du dossier de série vidé (Library Organizer) |
| Origine | Demande de Yoyo du 13/12/2026 ; [recette tauri-v1.0.10](tauri-v1.0.10.md) : **GO** du 29/11/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, copiés au besoin, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | à confirmer |
| Tests Python des scripts (`tests-scripts`) : dossiers vides du Library Organizer, conversion WebP | local | à confirmer |
| Écriture en fond : retour immédiat, refus d'une 2e opération, annulation, lecture seule, ouverture d'un livre en cours d'écriture | tests Rust | à confirmer |
| Parcours simulé de l'écriture en fond (Playwright) | local | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.10 : mise à jour intégrée → Version **1.0.11** (deux copies). Noter : 1.0.11 / 1.0.11 (les deux copies étaient déjà en 1.0.11)

## 2. Écrire les infos en tâche de fond

- [x] **EI-01 [B]** Sélectionner plusieurs livres de test (copies), clic droit → « Écrire les infos dans le fichier » → « Écrire » : le dialogue se ferme tout de suite, une pastille « Écriture des infos : n/N » avec barre et bouton Annuler apparaît en bas à droite, puis un message « Infos écrites ».
- [x] **EI-02 [B]** Pendant l'écriture, la bibliothèque reste utilisable : défilement, recherche, ouverture d'un autre livre dans le lecteur.
- [x] **EI-03 [B]** Pendant l'écriture, lancer un renommage ou une conversion : refus avec le message « Une opération sur les fichiers est déjà en cours… ».
- [x] **EI-04 [M]** Annuler en cours de lot : l'écriture s'arrête entre deux fichiers, le bilan indique les livres faits et non faits, aucun fichier tronqué ni `.comicrust.tmp` restant.
- [ ] **EI-05 [M]** Ouvrir le livre dont le fichier est en cours d'écriture : il s'ouvre dès que ce fichier est terminé (jamais à moitié écrit).
- [x] **EI-06 [M]** Un lot avec une erreur (fichier de test en lecture seule ou verrouillé) : une pastille « ⚠ … voir le détail » reste affichée et ouvre le bilan complet.
- [ ] **EI-07 [m]** Recharger la page pendant l'écriture : la pastille réapparaît.
- [ ] **EI-08 [m]** Fermer la fenêtre pendant l'écriture : message « ComicRust se fermera à la fin du fichier en cours », puis fermeture seule.
- [ ] **EI-09 [m]** Plus de 100 livres : la confirmation s'affiche avant le lancement.

## 3. Lancer le scan des dossiers

- [x] **SC-01 [B]** Copie autonome avec un dossier surveillé de test : le bouton « Lancer le scan des dossiers » est dans la barre d'outils ; un clic lance le scan, la progression s'affiche dans la barre d'état, sans ouvrir de dialogue.
- [x] **SC-02 [m]** Le bouton est grisé pendant un scan, et la barre d'état affiche le bilan à la fin.
- [x] **SC-03 [m]** Copie liée à ComicRack : le bouton n'apparaît pas. *(Yoyo)*

## 4. Script « Convertir en WebP »

- [x] **WP-01 [B]** Pillow installé dans `scripts\lib`, sur une copie d'un CBZ de test : le script apparaît dans le menu Scripts et demande confirmation ; après conversion, le CBZ contient des pages `.webp`, ComicInfo.xml conservé, ordre des pages inchangé, lecture correcte dans ComicRust.
- [x] **WP-02 [M]** Après une analyse des dossiers, la fiche du livre (taille, liste des pages) est à jour.
- [x] **WP-03 [M]** Sans Pillow : message clair en français, aucun fichier modifié.
- [ ] **WP-04 [m]** Un CBR de test : signalé avec le conseil de le convertir d'abord en CBZ, fichier intact.
- [ ] **WP-05 [m]** Option « Conserver l'original » : copie dans `Originaux-avant-WebP`.

## 5. Library Organizer

- [x] **LO-01 [B]** Ranger par lot plusieurs livres de test d'un dossier de série, appliquer, puis lancer « supprimer les dossiers vides » : le dossier de la série vidé est proposé, il est supprimé après confirmation, un journal est écrit.
- [ ] **LO-02 [M]** Même scénario avec un `Thumbs.db` dans le dossier : le dossier est conservé.
- [ ] **LO-03 [M]** Option « Seulement le dossier de la série » (onglet Options du profil) : un dossier parent vide n'est pas proposé ; décochée, il l'est. En mode Simuler, le rapport indique les dossiers concernés sans rien écrire.

## 6. Non-régression (abrégée)

- [x] **N-01 [B]** Bibliothèque, listes, piles, lecteur (simple, double, PDF), édition d'une fiche, mise à jour des scripts : fonctionnement inchangé.
- [x] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable, « Écrire les infos » est refusé avec un message clair. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.10](tauri-v1.0.10.md).
- Pendant l'écriture en fond, enregistrer une fiche dans la fenêtre « Infos » est refusé (verrou d'opération unique).
- La conversion CBR vers CBZ et l'écriture lancée depuis la fenêtre « Infos » restent synchrones.
- Le script WebP réécrit le fichier sans aperçu (confirmation avant) ; la fiche du livre ne se met à jour qu'à la prochaine analyse des dossiers.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| EI-07 | [m] | Recharger la page pendant l'écriture : au lieu de retrouver la pastille, l'application affiche « opération d'édition en cours : attends sa fin avant de changer de bibliothèque » avec « Réessayer ». Après la fin de l'écriture, « Réessayer » rouvre normalement la bibliothèque. | Au rechargement, rouvrir la bibliothèque déjà ouverte sans la « changer », et réafficher la pastille (`etat_operation`) |
| EI-05, EI-08, EI-09, WP-04, WP-05, LO-02, LO-03 | — | Non déroulés par le MCP (couverts par les tests automatiques Rust et Python ; l'option du Library Organizer a été vue cochée par défaut et le rapport de simulation ne propose que le dossier de la série) | À refaire à la main si besoin |
| SC-03, N-02 | — | Copie liée à ComicRack : **OK** (Yoyo, 14/12/2026) | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 9 | 9 | 0 |
| [M] majeurs | 7 | 4 | 0 |
| [m] mineurs | 7 | 2 | 1 |

Non déroulés : EI-05, LO-02, LO-03 (majeurs) et 4 mineurs (voir « Anomalies »).

**Décision :** tous les bloquants OK, dont N-02 et SC-03 confirmés par Yoyo le 14/12/2026 ; Yoyo demande la correction de EI-07 (et un bug du Library Organizer) dans la version suivante. GO formel non prononcé.
