# Recette ComicRust Tauri tauri-v1.0.16

| | |
|---|---|
| Version | tauri-v1.0.16 (interface : barre d'outils allégée, filtres rapides, icônes dessinées, accessibilité) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.16-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.16-symboles-pdb.zip`, à part) |
| SHA-256 | `9c78ed3728be2fa1e8c2b30e3fa6b96882f27e466285ce3b111c7e14061cb24c` |
| Contenu | Menu « Plus », puces de filtre (non lus, en cours, lus, manquants), états vides actionnables, toasts, icônes SVG, raccourcis Échap / Maj+R / Maj+U / Ctrl+molette, accessibilité de la grille et du tableau |
| Origine | Relecture du code du 20/12/2026 ; [recette tauri-v1.0.15](tauri-v1.0.15.md) (GO le 20/12/2026) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu, `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test` (dont 5 tests du filtre rapide), `svelte-check`, `vite build` | local + CI | ✅ |
| Tests Playwright en mode simulé : menu Plus, puces, états vides, toasts, Échap, Maj+R / Maj+U, `aria-sort`, annonce lu / manquant, icônes SVG sans pictogramme dans les boutons | local | ✅ |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.16.

## 2. Barre d'outils et filtres

- [x] **BO-01 [B]** La rangée principale tient sur une ligne en fenêtre large ; le menu « Plus » contient Ouvrir un fichier…, Récents, Lancer le scan des dossiers, Relire ; « Scripts » reste sur la barre.
- [x] **BO-02 [B]** Les puces Tous / Non lus / En cours / Lus / Manquants filtrent la liste affichée (compteur « filtré »), se combinent avec la recherche et fonctionnent aussi avec « Empiler par série ».
- [x] **BO-03 [M]** Bibliothèque ou liste sans résultat (recherche absurde) : bouton « Effacer la recherche et le filtre » qui rétablit la liste.
- [ ] **BO-04 [M]** Une erreur (par exemple marquer lu en copie liée en lecture seule) reste affichée jusqu'au clic sur ✕ ; une confirmation disparaît seule.

## 3. Clavier et grille

- [x] **CL-01 [M]** Échap vide la sélection ; Maj+R marque la sélection lue, Maj+U non lue ; ils sont listés dans l'aide (F1).
- [x] **CL-02 [M]** Ctrl+molette sur la grille change la taille des couvertures (comme le curseur) sans zoomer la page.
- [x] **CL-03 [m]** Tri par note, pages ou parution : la valeur du critère s'affiche sous le titre.
- [x] **CL-04 [M]** Tableau : les en-têtes se trient au clavier (Tab, Entrée) ; le menu des colonnes prend le focus, Échap le ferme.

## 4. Icônes et thèmes

- [x] **IC-01 [B]** Plus aucun emoji dans la barre d'outils, la barre latérale, les menus et le lecteur : des icônes dessinées, alignées avec le texte.
- [x] **IC-02 [M]** Les icônes changent de couleur avec le thème (clair, sombre, classique) et restent lisibles au survol et à la sélection.
- [ ] **IC-03 [M]** Le titre d'une couverture ou d'une ligne sélectionnée (thème clair) reste lisible.

## 5. Non-régression

- [x] **N-01 [B]** Bibliothèque, listes, piles, lecteur, fiche d'informations, glisser-déposer de livres dans une liste : fonctionnement inchangé.
- [x] **N-02 [M]** Menus Scripts (barre et clic droit), Library Organizer et « Gérer les scripts » inchangés.
- [x] **N-04 [M]** Copie liée à ComicRack : bibliothèque en lecture seule, bouton « Lancer le scan » absent du menu « Plus ». *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.15](tauri-v1.0.15.md).
- Le filtre rapide n'est pas mémorisé : il revient à « Tous » quand on change de liste.
- Les textes des messages venant du backend (rapports de scan, erreurs) gardent leurs pictogrammes textuels éventuels.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| IC-03 | [M] | Thèmes clair et classique : le titre d'un livre manquant dans une ligne sélectionnée du tableau garde la couleur grisée des livres manquants (environ 1,4:1 sur le fond de sélection) et devient illisible. Les autres lignes sélectionnées restent lisibles (blanc, 4,55:1). | Corriger dans la 1.0.17 : couleur de texte de sélection imposée aussi aux cellules « manquant ». |
| CL-03 | [m] | Sous le titre, le critère de tri est collé au numéro (« n° 1· 1 p. ») : il manque l'espace avant le séparateur. | Corriger dans la 1.0.17. |
| BO-04 | [M] | Non rejoué : aucune erreur réelle n'a pu être provoquée sur la copie autonome (le comportement est couvert par le test automatisé `ergonomie-v1.0.16`). | À rejouer par Yoyo si une erreur survient. |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 5 | 5 | 0 |
| [M] majeurs | 9 | 7 | 1 |
| [m] mineurs | 1 | 1 | 0 |

Vérifié par pilotage automatique (MCP) le 20/12/2026 sur la copie autonome : mise à jour en 1.0.16 ; menu « Plus » (Ouvrir un fichier, Récents, Lancer le scan, Relire) ; puces de filtre (Non lus 54, En cours 3, Lus 4 sur 61 livres ; Manquants 17), combinées à la recherche et à l'empilement ; état vide avec « Effacer la recherche et le filtre » ; Échap, Maj+R, Maj+U et aide F1 ; Ctrl+molette (taille 150 puis 160) ; critère de tri sous le titre ; tri au clavier des en-têtes du tableau et menu des colonnes fermé par Échap ; aucun emoji dans les boutons ; thèmes clair, classique et sombre ; liste, piles, lecteur, fiche d'informations, menus Scripts (barre et clic droit), Library Organizer et « Gérer les scripts ». Non rejoués par MCP : BO-04 (erreur réelle) et le glisser-déposer de livres dans une liste (inclus dans N-01, couvert par les tests automatisés). N-04 : fait par Yoyo le 20/12/2026, OK.

**Décision :** GO prononcé par Yoyo le 20/12/2026, avec correction de IC-03 et CL-03 dans la [tauri-v1.0.17](tauri-v1.0.17.md).
