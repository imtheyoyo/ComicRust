# Recette ComicRust Tauri tauri-v1.0.14

| | |
|---|---|
| Version | tauri-v1.0.14 (un script = une entrée de menu, « Gérer les scripts » simplifié, Library Organizer regroupé) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.14-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.14-symboles-pdb.zip`, à part) |
| SHA-256 | `c105eaaa55d3f964f0824458332d1f5119fb9d76be6aef5c99cc28980802fb19` |
| Contenu | Menus « Scripts » à une entrée par script avec sous-menu ; « Ranger avec le dernier profil » (sélection ou bibliothèque entière) ; « Réglages » ; fenêtre « Gérer les scripts » en une ligne par script ; en-têtes `#@Group` et `#@Menu` |
| Origine | Demande de Yoyo du 14/12/2026 ; [recette tauri-v1.0.13](tauri-v1.0.13.md) (GO le 14/12/2026) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, copiés au besoin, sans modifier les fichiers existants.
> Pour tout test qui range des fichiers : profil en mode « Simuler », ou dossiers de test seulement.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | ✅ |
| Tests Python des scripts : un `#@Group` par fichier, commandes de Library Organizer, fonction « dernier profil » avec liste vide ou non, réglages | local | ✅ |
| Tests Rust : en-têtes `#@Group` / `#@Menu`, en-tête inconnu sans effet, champs `groupe` / `menu` de l'IPC, lancement d'une commande à deux hooks | local | ✅ |
| Menus en mode simulé (navigateur) : sous-menus à plusieurs niveaux, clavier, interrupteur de groupe, « Réglages… » | local | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.13 : mise à jour intégrée → Version **1.0.14** et lot de scripts 2026.12.19.1 (deux copies). Noter : …

## 2. Menus « Scripts »

Sélectionner quelques livres de test.

- [x] **MN-01 [B]** Menu « Scripts » de la barre d'outils : une ligne par script (Library Organizer, Bedetheque Scraper 2…), plus de lignes « Configurer Library Organizer », « Library Organizer : réglages », « (Quick) » ni « annuler… / supprimer… » séparées.
- [x] **MN-02 [B]** Le sous-menu de Library Organizer propose : Ranger la sélection…, Ranger avec le dernier profil, Annuler le dernier rangement, Supprimer les dossiers vides, puis Réglages… (séparé).
- [x] **MN-03 [B]** « Ranger avec le dernier profil » (profil en mode **Simuler**) : avec une sélection, seuls les livres choisis sont traités ; sans sélection, toute la bibliothèque (rapport de simulation, rien n'est déplacé).
- [x] **MN-04 [M]** « Réglages… » ouvre la fenêtre de configuration complète de Library Organizer (profils, onglets, aperçu des noms).
- [ ] **MN-05 [M]** Un script qui n'a qu'une commande et pas de réglages (par exemple « Nettoyer les fiches ») se lance directement depuis sa ligne, sans sous-menu.
- [x] **MN-06 [M]** Clic droit sur un livre → « Scripts ▸ » : même organisation ; flèche droite ouvre un sous-menu, flèche gauche et Échap le ferment un niveau à la fois.

## 3. « Gérer les scripts »

- [x] **GS-01 [B]** Une ligne par script (nom, état), ses commandes repliées dessous (libellé court, hooks, description).
- [x] **GS-02 [B]** Le bouton « Réglages » d'un script ouvre ses réglages ; il n'y a plus de bouton « Configurer… » en double.
- [x] **GS-03 [M]** L'interrupteur d'un script le désactive en entier : il disparaît des menus ; le réactiver ramène toutes ses commandes.
- [x] **GS-04 [m]** « Valeurs enregistrées… » reste accessible et ne casse rien.

## 4. Mise à jour des scripts

- [ ] **MJ-01 [M]** Après la mise à jour du lot, un script que tu avais désactivé avant (par exemple « Annuler le dernier rangement ») reste désactivé ; les profils de Library Organizer sont intacts.

## 5. Non-régression (abrégée)

- [x] **N-01 [B]** Bibliothèque, listes, piles, lecteur, édition d'une fiche : fonctionnement inchangé.
- [x] **N-02 [M]** Library Organizer, « Ranger la sélection… » en mode Déplacer sur des dossiers de test : déplacements proposés dans l'aperçu, puis proposition de supprimer le dossier laissé vide (dossier nommé comme la série).
- [x] **N-04 [M]** Copie liée à ComicRack : le bouton « Lancer le scan » est absent, la bibliothèque s'ouvre en lecture seule. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.13](tauri-v1.0.13.md).
- Bedetheque Scraper 2 garde une commande « Configurer BD2 » en plus de « Réglages… » (doublon à retirer plus tard).
- La version d'un script n'est pas affichée dans « Gérer les scripts » (l'IPC ne la fournit pas encore).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 7 | 7 | 0 |
| [M] majeurs | 7 | 5 | 0 |
| [m] mineurs | 1 | 1 | 0 |

Vérifié par pilotage automatique (MCP) le 19/12/2026 sur la copie autonome mise à jour en 1.0.14 (lot 2026.12.19.1) : P-01, MN-01 à MN-04, MN-06, GS-01 à GS-04, N-01 et N-02 conformes. MN-03 : sans sélection, toute la bibliothèque est traitée en simulation (rien déplacé) ; avec sélection, vérifié seulement en mode simulé (navigateur) et par les tests automatiques. MN-06 : le sous-menu Scripts du clic droit propose la même organisation, la flèche gauche et Échap ferment un niveau à la fois. N-01 : liste, lecteur, fiche d'informations et piles inchangés. N-02 : trois livres sélectionnés, mode Déplacer, trois déplacements proposés dans l'aperçu, puis proposition de supprimer le dossier laissé vide (nommé comme la série), supprimé après confirmation.
Non déroulés : MN-05 (aucun script du lot n'a une seule commande sans réglages) ; MJ-01 seulement en partie (un script désactivé le reste après rechargement de l'interface ; le cas « mise à jour du lot » demande un lot plus récent que le 2026.12.19.1, indisponible) .
N-04 : validé OK par Yoyo le 19/12/2026.
Remarque : le fichier de réglages garde une ancienne clé de commande désactivée (`nouveaux-livres`) sans effet visible : le script « Nouveaux livres » apparaît actif dans les menus.
Restes dans la copie autonome : le profil de test « Recette 1013 » de Library Organizer est remis en mode Simuler ; les trois livres « Rangee Gamma » ont été déplacés dans un dossier de test voisin.

**Décision :** GO prononcé par Yoyo le 19/12/2026.
