# Accessibilité : ce qui est en place et protocole de test NVDA

Écart « accessibilité » de `audit-parite.md` (`prefers-reduced-motion`, `forced-colors`, test NVDA). Ce
document décrit l'état et le **protocole manuel** que le propriétaire déroule sous Windows 11 avec NVDA ; il
sera repris dans la recette de la version qui le demande.

## 1. En place
- **Rôles et noms** : barre latérale `nav` (« Navigation principale », `aria-current` sur la section),
  barre d'outils de la bibliothèque `role="toolbar"`, grille de couvertures et piles `listbox`/`option`
  (`aria-selected`, multi-sélection), tableau `grid`/`row`/`gridcell`, arbre des listes `tree`/`treeitem`,
  menus contextuels `menu`/`menuitem`, onglets `tablist`/`tab` (`aria-selected`, `aria-controls`, flèches),
  boîtes de dialogue `<dialog>` modales (`aria-labelledby`, focus piégé, Échap), messages `role="status"` /
  `aria-live="polite"` (bandeaux, avancement, barre d'état), boutons bascule `aria-pressed`.
- **Boutons-icônes** : tous ont un `aria-label` ou un `title` ; les glyphes et emoji décoratifs placés devant
  un texte sont `aria-hidden="true"` (NVDA lit « Copier les livres », pas « presse-papiers Copier les livres »).
  **Vérifié automatiquement** : `src/tests_accessibilite.rs` lit tous les `.svelte` (bouton dont le texte visible
  n'a que des symboles sans nom accessible, image sans `alt`) et la feuille globale.
- **Focus visible** : `:focus-visible` sur boutons, champs, liens, `summary`, conteneurs de grille, de tableau
  et d'arbre (couleur `--cr-focus` du thème).
- **Mouvement réduit** (`prefers-reduced-motion: reduce`, Windows : Paramètres ▸ Accessibilité ▸ Effets
  visuels ▸ « Effets d'animation » désactivé) : `app.css` coupe animations et transitions de toutes les
  feuilles (composants, lecteur, thèmes) et le défilement doux. Les thèmes livrés ne contiennent que des
  variables : rien à y couper. Aucun défilement « smooth » piloté par JavaScript hors lecteur.
- **Contraste élevé** (`forced-colors: active`, Windows : thèmes de contraste) : bordures `ButtonText`,
  focus `Highlight`, boutons désactivés `GrayText`, boutons enfoncés et onglet choisi marqués par
  `Highlight` ; dans chaque écran, la sélection (grille, piles, tableau, arbre des listes, menus,
  suggestions, onglets, pages du livre, choix de thème et d'assistant) passe en `Highlight` /
  `HighlightText` ; barres de progression et de lecture en `Highlight` sur `Canvas` ; note en étoiles :
  pleines `Highlight`, vides `GrayText` ; jauges des listes : couleurs gardées (`forced-color-adjust: none`,
  contraste 4,5:1 du thème) avec un liseré système, leur sens est dans le nom accessible et l'infobulle.
  Les aperçus de couleurs d'un thème (réglages) gardent leurs couleurs.
- **Lecteur** (`Lecteur.svelte`, depuis la 1.0.7) : boutons actifs de la barre d'outils en
  `Highlight` / `HighlightText`, miniature de la page courante cerclée de `Highlight`.
- **Onglet « Mises à jour » de « Gérer les scripts… »** (`DialogScripts.svelte`, depuis la 1.0.7) :
  état de chaque fichier (nouveau, modifié, retiré…) encadré en `CanvasText` sur `Canvas`, bouton
  principal (« Mettre à jour ») en `Highlight`.
- **Couvertures absentes** (livre sans fichier, couverture illisible : `lib/couverture.ts`) : cadre
  neutre dessiné avec les couleurs système (`Canvas`, `CanvasText`, `GrayText`) quand le contraste
  élevé est actif, le système ne modifiant pas les images ; texte alternatif « Fichier absent ».
- **Reste à faire** : rien de connu ; signaler tout élément illisible en contraste élevé.

## 2. Préparation du test NVDA
- NVDA 2024.x ou plus récent (<https://www.nvaccess.org>), voix française, mode de navigation activé.
- ComicRust portable, bibliothèque de test de quelques centaines de livres avec au moins une liste
  intelligente, une liste de lecture, une série de plusieurs numéros, un livre sans couverture.
- Souris débranchée ou non utilisée : **tout au clavier**.
- Noter pour chaque point : OK / KO, et ce que NVDA a lu quand c'est faux.

### Raccourcis NVDA utiles
| Touche | Effet |
|---|---|
| Insert (ou Verr. maj si configuré) = « NVDA » | touche de commande de NVDA |
| NVDA+Espace | bascule mode navigation / mode formulaire |
| NVDA+Tab | relit l'élément qui a le focus |
| NVDA+T | lit le titre de la fenêtre |
| NVDA+B | lit toute la boîte de dialogue au premier plan |
| NVDA+F7 | liste des éléments (liens, titres, boutons, repères) |
| NVDA+End | lit la barre d'état |
| D / Maj+D | repère suivant / précédent (mode navigation) |
| B, E, H | bouton, champ, titre suivant (mode navigation) |
| Ctrl | interrompt la parole |
| NVDA+N ▸ Outils ▸ Visionneuse de parole | garde la trace écrite de ce qui a été lu (à copier dans le rapport) |

## 3. Protocole
| # | Écran | Action | Attendu |
|---|---|---|---|
| N1 | Démarrage | lancer ComicRust, NVDA+T | « ComicRust 1.x.y » ; aucun élément muet au premier Tab |
| N2 | Barre latérale | Tab jusqu'à la navigation, flèches / Tab | « Navigation principale, repère » ; « Bibliothèque, bouton, page actuelle » ; chaque bouton nommé (y compris en barre réduite : « Réglages », « Dossiers surveillés »…) |
| N3 | Arbre des listes | Tab dans l'arbre, ↑ ↓ → ← | « arborescence » ; nom de la liste, niveau, « développé / réduit », « sélectionné » ; les jauges lues comme « N nouveaux, N non lus, N livres » |
| N4 | Barre d'outils | Tab dans les outils de la bibliothèque | « Outils de la bibliothèque, barre d'outils » ; recherche, tri, regroupement nommés ; « Grille, bouton bascule, enfoncé » ; « Empiler par série » sans lire l'emoji |
| N5 | Grille de couvertures | Tab dans la grille, flèches, Maj+flèches, Ctrl+Espace | « liste » ; titre du livre courant et « sélectionné » / « non sélectionné » ; nombre de livres sélectionnés annoncé dans la barre d'état (NVDA+End) |
| N6 | Piles | « Empiler par série », flèches, Entrée, Échap | nom de la série et nombre de livres ; Entrée ouvre la pile, Échap / « Piles » revient |
| N7 | Tableau | vue Tableau, flèches, Origine/Fin | « grille » ; ligne lue avec ses cellules ; en-têtes de colonnes annoncés |
| N8 | Panneau de détails | « Détails », Tab | titre, série, note lue en texte, « Lire » nommé |
| N9 | Menu contextuel | Maj+F10 (ou touche Menu) sur un livre, flèches, Échap | « menu » ; chaque entrée lue, entrées grisées « indisponible », sous-menus « sous-menu » ; Échap rend le focus au livre |
| N10 | Infos du livre | Ctrl+I | « boîte de dialogue, Infos… » lue par NVDA+B ; onglets « onglet, sélectionné, 1 sur 5 » ; chaque champ a son étiquette ; Échap ferme et rend le focus |
| N11 | Réglages | ouvrir les réglages, Tab partout | cases et listes nommées, thèmes lus avec leur nom, message « enregistré » annoncé (statut) |
| N12 | Dialogues | Dossiers surveillés, Renommer/déplacer, À propos, Rapport de plantage (`COMICRUST_SIMULER_PLANTAGE=1`) | titre lu à l'ouverture ; focus piégé dans la boîte ; Échap ferme ; focus rendu à l'élément d'origine |
| N13 | Bandeaux | provoquer « base hors ligne » ou une mise à jour disponible | annoncé sans déplacer le focus (statut) |
| N14 | Ordre de tabulation | Tab depuis le haut jusqu'au bas de la fenêtre, puis Maj+Tab | ordre logique (navigation, listes, outils, grille, détails, barre d'état), aucun piège, aucun élément invisible qui prend le focus |
| N15 | Focus visible (sans NVDA) | Tab sur chaque écran, thèmes clair, sombre et classique | contour de focus toujours visible |
| N16 | Contraste élevé | Windows : Paramètres ▸ Accessibilité ▸ Thèmes de contraste ▸ « Désert » puis « Crépuscule » | sélection de la grille, du tableau, de l'arbre et des menus visible ; onglet choisi et boutons enfoncés visibles ; barres de progression et de lecture visibles ; étoiles distinguables ; jauges lisibles ; focus visible |
| N17 | Mouvement réduit | Windows : « Effets d'animation » désactivé, relancer | plus d'animation (roue de la mise à jour, barre indéterminée des scripts, transitions du lecteur) ; l'application reste utilisable |
| N18 | Lecteur (lot du lecteur) | ouvrir un livre, flèches, Échap | page annoncée (« Page 3 ») ; barre d'outils nommée ; Échap revient à la bibliothèque, focus sur le livre |

## 4. Rapport
Pour chaque KO : numéro, écran, ce que NVDA a lu (visionneuse de parole), ce qui était attendu. Les KO
alimentent la version suivante (correctifs) ; les points OK deviennent la non-régression de la recette.
