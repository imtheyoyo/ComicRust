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

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.0.16.

## 2. Barre d'outils et filtres

- [ ] **BO-01 [B]** La rangée principale tient sur une ligne en fenêtre large ; le menu « Plus » contient Ouvrir un fichier…, Récents, Lancer le scan des dossiers, Relire ; « Scripts » reste sur la barre.
- [ ] **BO-02 [B]** Les puces Tous / Non lus / En cours / Lus / Manquants filtrent la liste affichée (compteur « filtré »), se combinent avec la recherche et fonctionnent aussi avec « Empiler par série ».
- [ ] **BO-03 [M]** Bibliothèque ou liste sans résultat (recherche absurde) : bouton « Effacer la recherche et le filtre » qui rétablit la liste.
- [ ] **BO-04 [M]** Une erreur (par exemple marquer lu en copie liée en lecture seule) reste affichée jusqu'au clic sur ✕ ; une confirmation disparaît seule.

## 3. Clavier et grille

- [ ] **CL-01 [M]** Échap vide la sélection ; Maj+R marque la sélection lue, Maj+U non lue ; ils sont listés dans l'aide (F1).
- [ ] **CL-02 [M]** Ctrl+molette sur la grille change la taille des couvertures (comme le curseur) sans zoomer la page.
- [ ] **CL-03 [m]** Tri par note, pages ou parution : la valeur du critère s'affiche sous le titre.
- [ ] **CL-04 [M]** Tableau : les en-têtes se trient au clavier (Tab, Entrée) ; le menu des colonnes prend le focus, Échap le ferme.

## 4. Icônes et thèmes

- [ ] **IC-01 [B]** Plus aucun emoji dans la barre d'outils, la barre latérale, les menus et le lecteur : des icônes dessinées, alignées avec le texte.
- [ ] **IC-02 [M]** Les icônes changent de couleur avec le thème (clair, sombre, classique) et restent lisibles au survol et à la sélection.
- [ ] **IC-03 [M]** Le titre d'une couverture ou d'une ligne sélectionnée (thème clair) reste lisible.

## 5. Non-régression

- [ ] **N-01 [B]** Bibliothèque, listes, piles, lecteur, fiche d'informations, glisser-déposer de livres dans une liste : fonctionnement inchangé.
- [ ] **N-02 [M]** Menus Scripts (barre et clic droit), Library Organizer et « Gérer les scripts » inchangés.
- [ ] **N-04 [M]** Copie liée à ComicRack : bibliothèque en lecture seule, bouton « Lancer le scan » absent du menu « Plus ». *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.15](tauri-v1.0.15.md).
- Le filtre rapide n'est pas mémorisé : il revient à « Tous » quand on change de liste.
- Les textes des messages venant du backend (rapports de scan, erreurs) gardent leurs pictogrammes textuels éventuels.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 5 | | |
| [M] majeurs | 9 | | |
| [m] mineurs | 1 | | |

**Décision :** à prononcer (GO / NO-GO).
