# Recette ComicRust Tauri tauri-v1.0.13

| | |
|---|---|
| Version | tauri-v1.0.13 (WebP déjà présent, profil chargé au choix, suppression des dossiers laissés vides) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.13-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.13-symboles-pdb.zip`, à part) |
| SHA-256 | `a13c2c8839bf9d870dce54de99f10d0b8ead8c4df44efb6f3c0bb3ea0428398d` |
| Contenu | Choix conserver / recompresser les pages WebP ; liste des profils du Library Organizer qui charge le profil seule ; proposition de supprimer les dossiers vides après « Déplacer » |
| Origine | Demandes de Yoyo du 14/12/2026 ; [recette tauri-v1.0.12](tauri-v1.0.12.md) (tous les tests OK, GO formel non prononcé) |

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
| Tests Python des scripts : WebP (conserver, recompresser, livre tout-WebP ignoré), profils (liste qui charge seule, hôte ancien) | local | ✅ |
| Tests Rust : suppression des dossiers vides (vide supprimé, `Thumbs.db` conservé, aucun fichier supprimé, refus = rien supprimé, liens et chemins relatifs refusés) ; événement « liste modifiée » des formulaires | local | ✅ |

## 1. Installation

- [x] **P-01 [B]** Depuis la 1.0.12 : mise à jour intégrée → Version **1.0.13** et lot de scripts 2026.12.15.2 (deux copies). Noter : …

## 2. Convertir en WebP : pages déjà en WebP

Préparer des CBZ de test (copies) : un mixte (pages PNG et WebP), un tout en WebP, un sans WebP.

- [x] **WP-06 [B]** CBZ mixte : une seule fenêtre de confirmation avec « N livre(s) sur M contiennent déjà P page(s) en WebP » et le choix « Les conserver telles quelles » coché par défaut.
- [x] **WP-07 [M]** « Conserver » : les pages WebP gardent leur taille, seules les autres sont converties ; lecture correcte, ordre des pages inchangé.
- [x] **WP-08 [M]** « Recompresser » : les pages WebP sont recompressées (taille différente) ; l'original d'une page est gardé si le résultat est plus lourd.
- [x] **WP-09 [M]** CBZ tout en WebP en mode « Conserver » : signalé « déjà en WebP » dans le résumé, fichier non réécrit (date de modification inchangée).
- [x] **WP-10 [m]** CBZ sans WebP : la confirmation simple d'avant s'affiche ; Annuler ne modifie aucun fichier.

## 3. Library Organizer : profil chargé au choix

Importer le `losettingsx-test.dat` fictif de la recette 1.0.12 (3 profils).

- [x] **LO-10 [B]** Choisir un profil dans la liste : ses valeurs apparaissent aussitôt dans tous les onglets, sans bouton « Afficher ce profil » (le bouton a disparu).
- [x] **LO-11 [M]** Quitter un profil incomplet pour un autre : le changement réussit avec l'avertissement « incomplet ».
- [x] **LO-12 [m]** OK enregistre le profil choisi ; Annuler ne change rien.

## 4. Library Organizer : dossiers vides après « Déplacer »

Préparer 3 CBZ de test dans un dossier de série à ranger (plus un `Thumbs.db` dans un second dossier de série), profil en mode « Déplacer ».

- [x] **LO-13 [B]** Ranger les livres du premier dossier, « Appliquer » : une liste des dossiers laissés vides s'affiche sous le bilan avec Supprimer / Conserver ; « Supprimer » retire ces dossiers, aucun fichier n'est supprimé, le dossier de base reste.
- [x] **LO-14 [B]** Le dossier contenant un `Thumbs.db` n'est jamais proposé.
- [x] **LO-15 [M]** « Conserver » ou fermer sans répondre : rien n'est supprimé.
- [x] **LO-16 [M]** Mode « Simuler » : aucune proposition de suppression ; la liste figure dans le rapport.
- [x] **LO-17 [m]** Le journal `data\renommages\dossiers-vides.log` existe et liste les dossiers supprimés.

## 5. Non-régression (abrégée)

- [ ] **N-01 [B]** Bibliothèque, listes, piles, lecteur, édition d'une fiche : fonctionnement inchangé. *(non déroulé en 1.0.12)*
- [x] **N-03 [M]** « Écrire les infos » en tâche de fond, avec rechargement de la page : la pastille revient.
- [x] **N-04 [M]** Copie liée à ComicRack : le bouton « Lancer le scan » est absent, la bibliothèque s'ouvre en lecture seule. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.12](tauri-v1.0.12.md).
- Fermer la fenêtre du bilan sans répondre à la proposition revient à « Conserver » ; les dossiers restent listés pour la commande « supprimer les dossiers vides ».
- Dans une application plus ancienne que la 1.0.13, le script garde le bouton « Afficher ce profil » et la commande séparée pour les dossiers vides.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 6 | 5 | 0 |
| [M] majeurs | 8 | 8 | 0 |
| [m] mineurs | 3 | 3 | 0 |

Vérifié par pilotage automatique (MCP) le 14/12/2026 sur la copie autonome en 1.0.13, lot 2026.12.15.2 : tous les tests sauf N-01 sont conformes ; N-04 validé par Yoyo.
- LO-15 : « Conserver » laisse le dossier en place et le consigne au journal ; la fermeture de la fenêtre sans réponse n'a pas été essayée.
- LO-16 : en « Simuler », aucune proposition ; le rapport indique le dossier qui serait supprimé et rien n'est touché.
- N-03 : après rechargement en cours d'écriture, la pastille revient (1/4, livre en cours, Annuler).
Non déroulé : N-01 (bibliothèque, listes, piles, lecteur, fiche).
Constat de conception : avec l'option « Dossier de série seulement » (activée par défaut), seul un dossier source nommé comme la série est proposé.

**Décision :** GO prononcé par Yoyo le 14/12/2026.
