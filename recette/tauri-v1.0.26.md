# Recette ComicRust Tauri tauri-v1.0.26

| | |
|---|---|
| Version | tauri-v1.0.26 (Comic Vine : couvertures dans les listes ; Bedetheque : rang devant la série déduite du nom du fichier) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.26-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.26-symboles-pdb.zip`, à part) |
| SHA-256 | `3a44d31ca08497e22e724227125ac82a74a12234bd1117a1a650f24a3f01eedc` |
| Contenu | Listes de choix Comic Vine avec couvertures ; recherche Bedetheque sans le rang du nom de fichier |
| Origine | Rapport de recette 1.0.25 de Yoyo (BD-01 en échec) et demande du 21/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Aperçu sans appliquer, ou copie de quelques livres de test : ne pas modifier les fichiers existants.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | OK |
| Comic Vine : liste de choix en fiches (une vignette par ligne), choix de la 2e série, livre ignoré si annulé | local (`scripts_exemples.rs`) | à renseigner |
| Bedetheque : « 088 - Inconnue (1987) #3.cbz » sans série dans la fiche → recherche « inconnue », jamais « 088 » | local (`bedetheque.rs`) | à renseigner |
| CI Windows + Ubuntu, build de la release Windows | CI | OK |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.26 (scripts compris) et l'application redémarre avec la bibliothèque intacte. *(vérifié par Claude sur la copie autonome : version 1.0.26, scripts mis à jour)*

## 2. Bedetheque Scraper 2

- [ ] **BD-01 [B]** Livre « 088 - Silver Surfer (1987) #44.cbz » (série vide dans la fiche ou « 088 - Silver Surfer ») : la recherche porte sur « Silver Surfer » (le journal ne montre plus `RechTexte=088`) et le message « la page semble avoir changé de structure » n'apparaît plus.
- [ ] **BD-02 [M]** Une série sans rang (par exemple Blacksad) se recherche comme avant.

## 3. Comic Vine

- [ ] **CV-01 [B]** « Infos depuis Comic Vine » sur un livre dont plusieurs séries Comic Vine conviennent : la liste de choix s'ouvre en fiches avec la **couverture** de chaque série (arrivant pendant que la fenêtre est ouverte), le nom, l'année de début, l'éditeur et le nombre de numéros.
- [ ] **CV-02 [M]** Choisir une ligne (double-clic ou Entrée) remplit le livre comme avant ; « Annuler » ignore le livre sans erreur.
- [ ] **CV-03 [m]** Quand plusieurs numéros portent le même numéro dans la série, la liste de choix des numéros montre aussi les couvertures.
- [ ] **CV-04 [B]** Série, numéro et volume restent bien écrits (non-régression de la 1.0.25).

## 4. Non-régression

- [ ] **N-01 [B]** Traduction automatique, autres scripts, bibliothèque, listes, lecteur : fonctionnement inchangé.

---

## Anomalies

*(à remplir pendant la recette)*

## Limites connues

- Le Volume écrit par Comic Vine est l'année de début de la série (Comic Vine n'a pas de numéro de volume).
- Le service gratuit de Google Traduction reste non officiel.
- La signature cryptographique des mises à jour reste en attente.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 21/12/2026 |
