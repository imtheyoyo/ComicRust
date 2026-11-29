# Recette ComicRust Tauri tauri-v1.0.7

| | |
|---|---|
| Version | tauri-v1.0.7 (finitions, rapport de plantage, accessibilité, mesure de la mémoire) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.7-windows-x64.zip` |
| SHA-256 | `784ee28f4be4c22a3707a6b206df845693f9f702f8418e8aa85bd06063b43cc0` |
| Contenu | Messages clairs de la mise à jour des scripts ; page affichée avant le préchargement ; journal Bedetheque corrigé ; rapport de plantage `data\plantage.txt` ; accessibilité (mouvement réduit, contraste élevé, noms accessibles) ; mesure de la mémoire (`diagnostic_memoire`) ; résumé anglais du README |
| Origine | [recette tauri-v1.0.6](tauri-v1.0.6.md) : **GO** du 29/11/2026, 4 observations ; GO de Yoyo du 29/11/2026 (observations, libellé Bedetheque, résumé anglais, audit de parité) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Recette déroulée par Claude via le MCP ; Yoyo pour l'installation, NVDA et le contraste élevé.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| Page affichée servie avant les préchargements et les pages quittées (tests qui échouent sans le correctif) | `cargo test` | ✅ |
| Messages de la mise à jour des scripts (404, injoignable, code HTTP, fichier différent du manifeste), état « à jour » | `cargo test` (faux serveur) | ✅ |
| Journal Bedetheque « État de la série : … » | `cargo test` | ✅ |
| Rapport de plantage : format, masquage du dossier personnel, taille bornée, limiteur, crochet sur tous les fils | `cargo test` | ✅ |
| Accessibilité : chaque bouton-icône a un nom, chaque image un `alt`, règles mouvement réduit / contraste élevé présentes | `cargo test` (vérification statique) | ✅ |
| CI Windows + Ubuntu (MySQL réel), `cargo deny`, rustfmt, clippy `-D warnings`, `svelte-check`, `vite build` | local + CI | ✅ |

## 1. Installation

- [ ] **P-01 [B]** Depuis la 1.0.6 : Réglages ▸ « Rechercher une mise à jour… » ; « Installer » puis « Redémarrer » → Version **1.0.7** (deux copies). Noter : ……… / ………

## 2. Lecteur : navigation rapide (observation de la 1.0.6)

- [ ] **LE-01 [B]** Album d'une cinquantaine de grandes pages, page 1 : six appuis rapides sur → ; la page atteinte s'affiche en moins d'environ 1 s, avant les pages préchargées (mesure `performance` via le MCP).
- [ ] **LE-02 [B]** Une fois arrêté sur une page : la page suivante s'affiche instantanément (préchargement conservé) ; miniatures toujours de gauche à droite.
- [ ] **LE-03 [m]** Même essai en double page : la planche atteinte sort avant ses préchargements.

## 3. Mise à jour des scripts (observations de la 1.0.6)

- [ ] **SM-01 [M]** Recherche avec tout à jour (`main`) : phrase **« Les scripts d'exemple sont à jour. »** ; un fichier retiré ou modifié localement reste seulement signalé en dessous.
- [ ] **SM-02 [M]** Adresse sans lot publié : message « Aucun lot de scripts publié à cette adresse… », sans « http status » brut.
- [ ] **SM-03 [m]** Sans réseau : « GitHub injoignable : vérifie la connexion… ».
- [ ] **SM-04 [m]** (si l'occasion se présente) Juste après une publication : un fichier différent du manifeste est refusé avec le conseil de réessayer dans quelques minutes ; rien n'est modifié.

## 4. Bedetheque

- [ ] **BD-01 [M]** Bedetheque Scraper 2 sur un album d'une série en cours : le journal affiche **« État de la série : Série en cours »** (plus de « non trouvé »).

## 5. Rapport de plantage

- [ ] **PL-01 [B]** Lancer la copie autonome avec `COMICRUST_SIMULER_PLANTAGE=1` : l'application s'arrête et écrit `data\plantage.txt` (version, date, système, fil, message, pile ; dossier personnel masqué). Au lancement suivant, la fenêtre de plantage propose « Ouvrir le rapport », « Copier », « Signaler le problème (GitHub) », « Fermer » ; après « Fermer », le fichier est conservé et la fenêtre ne revient plus.
- [ ] **PL-02 [M]** Erreur JavaScript provoquée (MCP) : ajoutée à `data\plantage.txt`, **sans** fenêtre au lancement suivant.

## 6. Accessibilité

- [ ] **AC-01 [M]** Paramètres Windows ▸ Accessibilité ▸ Effets visuels ▸ « Effets d'animation » désactivé : plus d'animations ni de transitions (menus, dialogues, barres du lecteur).
- [ ] **AC-02 [M]** Thème de contraste Windows (« Désert » ou « Crépuscule ») : sélection, focus, onglets, étoiles, jauges et boutons actifs du lecteur restent visibles.
- [ ] **AC-03 [m]** Lecteur d'écran NVDA : protocole N1 à N18 de [`docs/tauri/accessibilite.md`](../docs/tauri/accessibilite.md) (noter les points en échec).

## 7. Mémoire de WebView2

- [ ] **ME-01 [M]** Copie liée (grosse bibliothèque), commande `diagnostic_memoire` via le MCP : processus principal **et** processus `msedgewebview2.exe` listés ; mesures M1 à M4 de [`docs/tauri/memoire.md`](../docs/tauri/memoire.md) notées dans le rapport, dans les seuils indicatifs.

## 8. Non-régression (abrégée)

- [ ] **N-01 [B]** Bibliothèque, listes, lecteur (simple, double, PDF), édition d'une fiche, scripts du clic droit, mise à jour des scripts : fonctionnement inchangé.
- [ ] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable.
- [ ] **N-03 [m]** README : section « English summary » présente et liée depuis le sommaire.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.6](tauri-v1.0.6.md).
- Le cache de raw.githubusercontent.com (5 minutes) ne peut pas être contourné : juste après une publication, la mise à jour des scripts peut être refusée quelques minutes (message explicite).
- Les pages quittées pendant une navigation rapide sont reléguées, pas abandonnées : elles occupent encore le fil après les préchargements.
- Le rapport de plantage garde le message de panique tel quel (il peut citer le chemin d'un livre) ; rien n'est envoyé automatiquement.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| ME-01 | [m] | 2 entrées (1,2 Mo) restent dans le cache des pages après la fermeture de tous les livres | version suivante |
| PL-01 | [m] | Pile d'appels sans noms de fonctions dans la version publiée (emplacement exact) | version suivante |
| N-02 | [m] | Livres sans fichier : icône d'image cassée au lieu d'une couverture neutre (antérieur) | version suivante |
| — | [m] | Gestionnaire de touches : « e.target?.closest is not a function » sur un événement simulé | version suivante |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 6 | 6 | 0 |
| [M] majeurs | 7 | 7 | 0 |
| [m] mineurs | 5 | 2 | 0 (3 non testés) |

Recette du 29/11/2026 ([rapport](rapports/tauri-v1.0.7-2026-11-29.txt)) par Claude via le MCP, AC-01 et AC-02 par Yoyo : 15 OK, 3 non testés (mineurs), 4 observations mineures.

**Décision : GO** confirmé par Yoyo le 29/11/2026.
