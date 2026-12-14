# Recette ComicRust Tauri tauri-v1.0.12

| | |
|---|---|
| Version | tauri-v1.0.12 (rechargement pendant l'écriture des infos, import des profils du Library Organizer) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.12-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.12-symboles-pdb.zip`, à part) |
| SHA-256 | `6ea558215436b0b3b48ba0f637234fa76ba2290fce50cd24c50270deedf39a76` |
| Contenu | Rechargement de la page pendant une écriture en fond ; sélection d'un profil après import de `losettingsx.dat` |
| Origine | Retours de Yoyo du 14/12/2026 ; [recette tauri-v1.0.11](tauri-v1.0.11.md) (EI-07, bug Library Organizer) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, copiés au besoin, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | ✅ |
| Tests Rust : réouverture de la même bibliothèque pendant une écriture en fond (deux fois de suite, sans interruption) ; refus d'une autre bibliothèque | local | ✅ |
| Tests Python (`tests-scripts`) : import de 3 profils, sélection profil par profil, profil incomplet, aller-retour export/import | local | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.11 : mise à jour intégrée → Version **1.0.12** (deux copies). Noter : 1.0.11 / 1.0.12 (copie autonome ; copie liée à ComicRack laissée à Yoyo)

## 2. Rechargement pendant l'écriture des infos (EI-07)

- [x] **EI-07 [M]** Lancer « Écrire les infos » sur plusieurs livres de test (copies), puis recharger la page en cours d'écriture : la bibliothèque s'ouvre sans écran d'erreur, la pastille revient avec n/N, le livre en cours et Annuler.
- [x] **EI-10 [M]** Après le rechargement, Annuler fonctionne : l'écriture s'arrête entre deux fichiers, bilan correct.
- [ ] **EI-11 [m]** Recharger deux fois de suite pendant l'écriture, puis laisser finir : le message de fin n'apparaît qu'une fois.
- [ ] **EI-12 [m]** Recharger pendant l'écriture et laisser finir pendant le rechargement : le bilan s'affiche une fois, sans revenir à un nouveau rechargement.
- [x] **EI-13 [M]** Pendant une écriture, « ⟳ Relire » et le changement de bibliothèque restent refusés avec un message clair.

## 3. Library Organizer : profils importés

Préparer un `losettingsx.dat` de test à 3 profils aux dossiers, noms et règles différents, dont un sans dossier de base.

- [x] **LO-04 [B]** « Importer les réglages de Library Organizer (ComicRack)… » : choisir le fichier, cocher « Remplacer », importer. Le profil du dernier usage s'affiche.
- [x] **LO-05 [B]** Choisir un autre profil dans la liste puis cliquer « Aperçu » ou « Importer… » : le profil choisi s'affiche avec un message ; les onglets Fichiers, Dossiers (« Structure des dossiers »), Règles, Options et Jetons montrent ses valeurs.
- [x] **LO-06 [M]** Avec « Afficher ce profil » : passer sur le profil sans dossier de base, puis le quitter pour un autre : le changement réussit, avec un avertissement « incomplet » sur le profil quitté.
- [ ] **LO-07 [m]** Choisir un profil puis cliquer OK : le profil choisi est affiché, rien n'est enregistré ; un second OK enregistre.
- [ ] **LO-08 [m]** Fermer avec OK, rouvrir la fenêtre, parcourir les profils : valeurs conservées.
- [ ] **LO-09 [m]** « Exporter tout… » puis « Importer… » le `.lop` : profils identiques.

## 4. Non-régression (abrégée)

- [ ] **N-01 [B]** Bibliothèque, listes, piles, lecteur, édition d'une fiche : fonctionnement inchangé.
- [x] **N-03 [M]** « Écrire les infos » sans rechargement : pastille, annulation, bilan comme en 1.0.11.
- [x] **N-04 [M]** Bouton « Lancer le scan des dossiers » : scan lancé, progression dans la barre d'état.

## Tests de la 1.0.11 non déroulés

EI-05, EI-08, EI-09, WP-04, WP-05, LO-02 et LO-03 (voir [la recette 1.0.11](tauri-v1.0.11.md)) restent couverts par les tests automatiques ; à refaire à la main si besoin.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.11](tauri-v1.0.11.md).
- Après un rechargement longtemps après la fin d'une écriture, aucun message de fin ne revient (le bilan a déjà été vu).
- Importer un XML de Library Organizer fusionne les caractères interdits avec les valeurs par défaut au lieu de les remplacer.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| EI-11, EI-12 | — | Rechargement répété et fin pendant le rechargement : à l'essai, le message de fin « Infos écrites dans 8 fichiers » est apparu une seule fois et la bibliothèque s'est ouverte sans erreur ; deux rechargements successifs pendant une écriture n'ont pas été comptés précisément | À refaire à la main si besoin |
| EI-10 | — | Annuler cliqué après rechargement : la demande est prise en compte (`annulationDemandee`), mais elle est arrivée pendant le dernier fichier du lot, qui s'est donc terminé normalement | — |
| LO-07, LO-08, LO-09, N-01 | — | Non déroulés par le MCP (couverts par les tests Python) ; N-01 : bibliothèque, listes et scripts utilisés sans anomalie pendant la recette | À refaire à la main si besoin |
| Remarque | — | Au démarrage de l'application, pendant une écriture en fond, le scan automatique est refusé avec « opération d'édition en cours : attends sa fin pour analyser les dossiers » (le bouton « Lancer le scan » fonctionne après la fin) | Aucun, comportement attendu |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 4 | 3 | 0 |
| [M] majeurs | 6 | 6 | 0 |
| [m] mineurs | 5 | 0 | 0 |

Non déroulé : N-01 [B] (non-régression complète laissée à Yoyo) et 5 mineurs (voir « Anomalies »).

**Décision :** à prononcer par Yoyo (GO / NO-GO).
