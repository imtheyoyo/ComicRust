# Recette ComicRust Tauri tauri-v1.0.18

| | |
|---|---|
| Version | tauri-v1.0.18 (performance : stockage, cache de vues, chargement MySQL, listes intelligentes) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.18-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.18-symboles-pdb.zip`, à part) |
| SHA-256 | à renseigner après la publication |
| Contenu | SQLite en WAL, détection des nouveaux livres linéaire en MySQL, sondes de fichier mutualisées, cache de vue à quatre entrées, copie de la base hors verrou, réglages mis en cache, analyse parallèle des fiches MySQL, listes intelligentes allégées |
| Origine | Relecture du code du 20/12/2026 ; [recette tauri-v1.0.17](tauri-v1.0.17.md) (GO le 20/12/2026) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu, `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | à confirmer |
| Équivalence ancien / nouveau code : `new_books` (0 à 450 ajouts, SQLite et MySQL), analyse parallèle des fiches, tri par série, 2 913 requêtes de listes intelligentes (empreinte identique) | local | à confirmer |
| Cache de vue (plusieurs entrées, invalidation), copie hors verrou avec lecteur actif, réglages par signature, sondes de fichier (volume mort sans gêne pour les autres) | local | à confirmer |

## 1. Mise à jour

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.0.18.

## 2. Base SQLite

- [ ] **PE-01 [B]** Copie autonome : après quelques actions (marquer lu, éditer une fiche), les fichiers `comicrust.db-wal` et `comicrust.db-shm` existent à côté de `comicrust.db` ; après fermeture de ComicRust, il ne reste que `comicrust.db`, et l'application le rouvre avec ses données.
- [ ] **PE-02 [M]** Copier le dossier `data\` pendant que ComicRust tourne (avec les trois fichiers) puis l'ouvrir avec une autre copie : la bibliothèque est complète.
- [ ] **PE-03 [M]** Dossier `data\` sur une clé USB ou un partage réseau : ComicRust s'ouvre et fonctionne (repli sans WAL accepté).

## 3. Réactivité

- [ ] **PE-04 [B]** Basculer entre deux listes, un filtre rapide et la bibliothèque, puis revenir : les contenus et les compteurs sont corrects et identiques aux premières ouvertures.
- [ ] **PE-05 [B]** Marquer un livre lu puis revenir sur une vue déjà affichée : le changement apparaît partout (grille, tableau, jauges, filtre « Lus »).
- [ ] **PE-06 [M]** Modifier une fiche (titre, série) puis changer de liste : la liste concernée est à jour.
- [ ] **PE-07 [M]** Réglages : modifier une option et valider, fermer et rouvrir ComicRust : l'option est conservée ; modifier le fichier `comicrust-tauri.json` à la main pendant que ComicRust est fermé : la valeur est prise en compte au démarrage.
- [ ] **PE-08 [M]** Livre dont le fichier a été déplacé ou supprimé : indiqué « manquant » (grille, fiche, liste « Livres manquants »).
- [ ] **PE-09 [M]** Listes intelligentes (dont tri par série) : contenus et ordre inchangés par rapport à la 1.0.17.

## 4. Non-régression

- [ ] **N-01 [B]** Bibliothèque, listes, piles, lecteur, fiche d'informations, scan des dossiers surveillés, glisser-déposer : fonctionnement inchangé.
- [ ] **N-02 [M]** Menus Scripts, Library Organizer et « Gérer les scripts » inchangés.
- [ ] **N-04 [M]** Copie liée à ComicRack (MySQL) : chargement complet de la bibliothèque, mêmes livres, mêmes listes et mêmes compteurs qu'en 1.0.17, lecture seule respectée. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.17](tauri-v1.0.17.md).
- Le gain du chargement parallèle n'a pas été chiffré (machine de mesure à un cœur utile) ; il sera apprécié par Yoyo sur le chargement de sa base ComicRack (N-04).
- Mode WAL : une copie de `data\` faite pendant que l'application tourne doit prendre les trois fichiers.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 5 | | |
| [M] majeurs | 8 | | |
| [m] mineurs | 0 | | |

**Décision :** à prononcer (GO / NO-GO).
