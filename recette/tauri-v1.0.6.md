# Recette ComicRust Tauri tauri-v1.0.6

| | |
|---|---|
| Version | tauri-v1.0.6 (miniatures du lecteur, mise à jour des scripts depuis GitHub) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.6-windows-x64.zip` |
| SHA-256 | `f896fdd1e736184af9d7f4b3019947b8c47ef8775ed6e789f35361c995eb6032` |
| Contenu | Miniatures du lecteur servies dans l'ordre et redemandées ; mise à jour des scripts d'exemple depuis GitHub ; scripts d'exemple et échantillons corrigés après l'anonymisation |
| Origine | [recette tauri-v1.0.5](tauri-v1.0.5.md) : **GO** du 29/11/2026, 3 anomalies ; demande de Yoyo du 29/11/2026 (mise à jour des scripts) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Recette déroulée par Claude via le MCP ; Yoyo pour l'installation et la vérification visuelle.
> Tant que `main` n'a pas avancé (après le GO), la mise à jour des scripts est testée sur un lot
> de recette publié dans la branche `recette-scripts-106` : lancer la variante MCP avec le fichier
> `recette-scripts.cmd` fourni (variable `COMICRUST_SCRIPTS_URL`).

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| Ordre de service des pages : page affichée d'abord, miniatures dans l'ordre (test qui échoue sans le correctif) | `cargo test` | ✅ |
| Mise à jour des scripts : 18 tests avec faux serveur (classement, sauvegarde, tout ou rien, empreinte fausse, chemins malveillants, version minimale, lot plus ancien, serveur injoignable) | `cargo test` | ✅ |
| Manifeste `scripts-exemples/manifeste.json` conforme aux fichiers livrés | `cargo test` | ✅ |
| Tests Bedetheque et formulaires sur les vraies pages publiques | `cargo test` | ✅ |
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `svelte-check`, `vite build` | local + CI | ✅ |

## 1. Installation

- [ ] **P-01 [B]** Depuis la 1.0.5 : Réglages ▸ « Rechercher une mise à jour… » ; « Installer » puis « Redémarrer » → Version **1.0.6** (deux copies) ; le dossier `scripts\` contient `manifeste.json`. Noter : ……… / ………

## 2. Miniatures du lecteur (anomalie de la 1.0.5)

- [ ] **MI-01 [B]** Ouvrir un album d'une cinquantaine de pages, bandeau des miniatures affiché (bouton ▦ ou T) : la page affichée apparaît tout de suite, puis les miniatures se remplissent **de gauche à droite**, celle de la page courante en premier ; aucune ne reste vide.
- [ ] **MI-02 [M]** Navigation rapide (plusieurs pages suivantes d'affilée, bandeau ouvert) : la page à l'écran s'affiche avant les miniatures restantes ; la page suivante reste instantanée (préchargement).
- [ ] **MI-03 [m]** Onglet Pages de « Modifier les infos » : vignettes affichées ; mode manga et pages tournées dans le bandeau corrects.

## 3. Mise à jour des scripts depuis GitHub

- [ ] **SM-01 [B]** Gérer les scripts ▸ onglet **Mises à jour** ▸ « Rechercher » (lot de recette) : un script d'exemple non modifié annoncé **« Mise à jour »** (coché), un **nouveau** script proposé, un fichier **« Retiré du lot »** signalé sans case.
- [ ] **SM-02 [B]** « Mettre à jour » : bilan affiché ; le script mis à jour et le nouveau script sont sur le disque et apparaissent après rechargement ; le fichier retiré est toujours présent.
- [ ] **SM-03 [B]** Modifier un exemple à la main puis rechercher : il est **« Modifié localement »**, décoché, avec l'avertissement ; le cocher et mettre à jour → ta version est copiée dans `data\sauvegardes\scripts\<date>\` avant d'être remplacée.
- [ ] **SM-04 [M]** Après la mise à jour, nouvelle recherche : « Les scripts sont à jour ».
- [ ] **SM-05 [M]** Sans réseau (ou adresse injoignable) : message d'erreur clair, `scripts\` intact.
- [ ] **SM-06 [m]** « Vérifier les mises à jour au démarrage » coché : bandeau « Mises à jour des scripts d'exemple disponibles » au lancement (lot de recette), « Plus tard » le ferme.

## 4. Scripts et échantillons corrigés

- [ ] **SC-01 [M]** « Bedetheque Scraper 2 – tester le site » : la série de référence est **Blacksad** et tout est trouvé.
- [ ] **EC-01 [m]** Échantillons de recette (CBZ, faux CBR, CBR, CB7, CBT, DjVu) : couverture « THALOR QUEST », pages lisibles.

## 5. Non-régression (abrégée)

- [ ] **N-01 [B]** Bibliothèque, listes, lecteur (simple et double page, PDF), édition d'une fiche, scripts du clic droit : fonctionnement inchangé.
- [ ] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.5](tauri-v1.0.5.md).
- La mise à jour des scripts lit la branche `main` : avant le GO de cette version, `main` ne contient pas encore de manifeste et la recherche répond par une erreur (d'où le lot de recette).
- Un script lancé pendant l'installation d'une mise à jour de scripts n'est pas bloqué (seul le démarrage de l'installation vérifie qu'aucun script ne tourne).
- Une miniature en échec est redemandée trois fois (après 1 s, 3 s, 8 s), puis reste vide jusqu'à la réouverture du livre.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| | | | |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 7 | 7 | 0 |
| [M] majeurs | 4 | 4 | 0 |
| [m] mineurs | 3 | 3 | 0 |

Recette du 29/11/2026 ([rapport](rapports/tauri-v1.0.6-2026-11-29.txt)) par Claude via le MCP : 14/14 OK, 4 observations mineures.

**Décision : GO** confirmé par Yoyo le 29/11/2026.
