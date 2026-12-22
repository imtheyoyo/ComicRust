# Contrat IPC : lecteur (étape 2, `tauri-v0.3.0`)

Contrat entre le backend (`crates/comicrust-tauri/src/lecteur.rs`, `avancement.rs`) et le front.
Mêmes règles que [`ipc-bibliotheque.md`](ipc-bibliotheque.md) : commandes asynchrones (`invoke`),
promesse rejetée avec un **texte en français**, JSON en **camelCase**, aucune logique métier côté
front (l'ordre des pages, la reprise et l'avancement sont calculés par le backend).

## Index des pages

Une page est désignée par son **index = numéro de page du livre** (ComicRack : rang dans la liste
complète des pages, **pages supprimées comprises**, à partir de 0). C'est le numéro que ComicRack
enregistre (`CurrentPage`, `LastPageRead`) ; il sert dans l'URL des pages, `pageReprise` et
`enregistrer_avancement`.

`pages` est la **liste complète, dans l'ordre de lecture** de la fiche de la bibliothèque (à défaut,
du `ComicInfo.xml` du fichier, à défaut l'ordre naturel des noms : 2 avant 10) ; `pages[i].index === i`.
Comme la version egui à l'affichage :

- le front **masque** les pages `supprimee` (si toutes le sont, aucune n'est marquée) ;
- le front **applique** `rotation` : l'image servie n'est **pas** tournée ;
- une page `double` est affichée seule en mode double page.

## Types

```ts
interface PageInfo {
  index: number;       // numéro de page du livre (voir plus haut)
  image: number;       // image du fichier (rang dans l'ordre naturel des noms) ; ≠ index si réordonné
  largeur?: number;    // taille de l'image d'origine (avant rotation) si la fiche / le ComicInfo.xml
  hauteur?: number;    //   la donne ; sinon absente (la vraie taille arrive avec l'image)
  double: boolean;     // DoublePage du ComicInfo.xml, ou largeur > hauteur connue
  type?: string;       // type ComicRack (FrontCover, Other, Deleted…) ; absent = page d'histoire
  supprimee: boolean;  // page « Supprimée » : masquée par le lecteur
  rotation: number;    // 0 | 90 | 180 | 270, à appliquer à l'affichage
}

interface LivreOuvert {
  jeton: string;       // séance de lecture : URL des pages, avancement, fermeture
  id?: string;         // GUID du livre ; absent pour un fichier hors bibliothèque
  titre: string;       // titre, sinon « Série #n » ; hors bibliothèque : nom du fichier
  fichier: string;     // chemin complet (extension au contrat)
  format: string;      // « eComic (ZIP) », « Document PDF », « Dossier d'images »… (extension)
  nbPages: number;     // = pages.length (pages supprimées comprises)
  pageReprise: number; // index où reprendre (jamais une page supprimée : la suivante visible)
  pageRepriseComicrack?: number; // extension : présent si la page de ComicRack (base) diffère de
                                 // celle de ComicRust (mémoire locale) ; pageReprise = celle de
                                 // ComicRust. Le front peut demander (réglage egui « Demander »).
  manga: boolean;      // Manga = YesAndRightToLeft dans la fiche (ou le ComicInfo.xml hors bibliothèque)
  urlBase: string;     // base des URL de pages, sans barre finale (voir « Pages »)
  pages: PageInfo[];
}
```

## Commandes

| Commande | Arguments | Résultat |
|---|---|---|
| `ouvrir_livre` | `{id}` | `LivreOuvert`. Erreur si le livre est inconnu, sans fichier, illisible, ou si l'ouverture dépasse 40 s (NAS muet ; un fichier en cours de réécriture par ComicRack est attendu 20 s). |
| `ouvrir_fichier` | `{chemin}` | `LivreOuvert` pour un fichier ou un dossier d'images hors bibliothèque (guillemets autour tolérés). Si le fichier **est** dans la bibliothèque (même chemin, casse indifférente), sa fiche sert (ordre des pages, reprise, `id`), comme la version egui. Une **image seule** ouvre son dossier, à cette image. |
| `url_page_base` | `{jeton}` | `string` = `urlBase` de la séance ; erreur si le jeton est inconnu. |
| `enregistrer_avancement` | `{jeton, page, termine}` | `void`. `page` : index de la page affichée (borné à la dernière). `termine` : la dernière page a été vue. Voir « Avancement ». Erreur si le jeton est inconnu. |
| `fermer_livre` | `{jeton}` | `void`. Écrit la lecture dans la base (voir « Avancement »), arrête le fil du livre, retire ses pages du cache. Jeton inconnu : sans effet. |

Formats : CBZ/ZIP, CBR/RAR, CB7/7z, CBT/TAR, PDF (PDFium), DjVu, WebComic (`.cbw`), dossiers
d'images ; images JPEG, PNG, GIF, WebP, BMP, TIFF, JPEG XL, HEIF/HEIC, AVIF (celles du cœur).

Au plus **4 livres ouverts** : à l'ouverture d'un cinquième, le moins récemment utilisé est fermé
(lecture enregistrée) ; son jeton devient inconnu (404).

## Pages : protocole `cr-page`

```
Windows (WebView2) : http://cr-page.localhost/<jeton>/<index>?l=<largeurMax>
ailleurs           : cr-page://localhost/<jeton>/<index>?l=<largeurMax>
```

Le front construit l'URL avec `${urlBase}/${index}?l=${largeurMax}` (pas de reconstruction de l'hôte).

- `l` : largeur maximale en pixels (bornée à 16–16384) ; absent ou `0` = taille d'origine. L'image
  n'est **jamais agrandie**. Pour profiter du cache, demander la même largeur pour la page affichée
  et les pages préchargées (le front arrondit au multiple de 512).
- Réponse : JPEG, PNG, GIF, WebP ou BMP d'origine **tels quels** quand ils tiennent dans `l`
  (aucun réencodage) ; sinon image réduite et réencodée en **JPEG** (qualité 90), ou **PNG** si elle
  a de la transparence. HEIF/AVIF/JPEG XL/TIFF sont décodés côté Rust ; PDF et DjVu rendus côté Rust.
- Statuts : `200` (`Cache-Control: private, max-age=3600`), `404` jeton inconnu, page hors du livre
  ou adresse invalide, `500` fichier illisible / réécrit avec d'autres pages, `504` page pas prête
  après **25 s** (NAS muet ; le travail continue et remplit le cache s'il aboutit). Erreurs : texte,
  `no-store`.
- `p=1` : page **préchargée** par le front (planches voisines décodées hors écran) ; servie après la
  page affichée. N'entre pas dans la clé du cache (seule `l` compte) : la page préchargée sert la page
  affichée ensuite. Les autres clés (`t=`) sont ignorées.
- **Ordre de service** : le fil du livre lit une page à la fois. Une **miniature** est une demande
  avec `l` ≤ 384 (`LARGEUR_MINIATURE` : bandeau du lecteur à `l=256`, vignettes de l'onglet Pages à
  `l=192`) ; les pages affichées sont demandées à un multiple de 512 ou en taille d'origine, sans
  `p=1`. Ordre :
  1. **page affichée** : la plus récente d'abord, parmi les pages affichées demandées depuis la
     dernière servie (navigation rapide : la page à l'écran passe devant tout le reste) ;
  2. **préchargements du front** (`p=1`), dans l'ordre de leur demande (page suivante d'abord) ;
  3. **pages quittées** : pages affichées demandées avant la dernière servie (ou servie depuis le
     cache), la plus récente d'abord ; c'est aussi le rang de l'autre page d'une planche double,
     servie aussitôt après ;
  4. **miniatures**, dans l'ordre de leur demande (le bandeau les demande de gauche à droite, zone
     visible d'abord ; la miniature de la page courante est chargée sans attendre, `loading="eager"`) ;
  5. **préchargements dépassés** : chaque page affichée demandée (ou servie depuis le cache) relègue
     ici les préchargements du front encore en attente (ils entouraient une page quittée) ;
  6. préchargement du fil.

  Une demande déjà répondue (504 après le délai) est abandonnée sans être lue. Jusqu'à
  tauri-v1.0.5, tout passait « la plus récente d'abord » : à l'ouverture avec le bandeau visible, la
  page affichée et les premières miniatures sortaient en dernier (plusieurs secondes, 504 sur un NAS
  lent). En tauri-v1.0.6, les préchargements du front (même largeur, sans marqueur) passaient pour
  des pages affichées : après 6 appuis rapides sur →, la page 6 sortait après 9, 8 et 7.
- **Préchargement côté front** : les planches voisines (3 après, 1 avant ; aucune en défilement
  continu) sont demandées avec `p=1`, **seulement une fois la planche à l'écran arrivée** (chargée
  ou en erreur) : pendant une navigation rapide, les préchargements d'une planche quittée sont
  retirés avant d'être demandés. La page affichée reprend l'URL de son préchargement s'il est déjà
  arrivé (image déjà dans la WebView et décodée : page suivante instantanée) ; sinon elle fait sa
  propre requête sans `p=1`, servie avant le préchargement encore en cours. L'échec d'un
  préchargement ne marque pas la page « illisible ».
- **Nouvelle tentative (front)** : une miniature en erreur (504 ou autre) est redemandée après 1 s,
  3 s puis 8 s (paramètre `t=<n>` ajouté à l'URL, ignoré par le backend : seule la clé `l` compte,
  et le cache est commun), puis abandonnée. Les pages affichées ne sont pas redemandées
  (« Page illisible »).
- **Préchargement du fil** : après chaque page affichée servie (rang 1, ou depuis le cache), les 3
  pages lues suivantes et la précédente (pages supprimées sautées) sont préparées en arrière-plan, à
  la même largeur, une fois toutes les demandes servies. Une miniature, une page quittée ou un
  préchargement du front ne déplacent pas ce préchargement.
- **Cache mémoire borné** : 256 Mo et 48 pages au plus, tous livres confondus (le moins récemment
  utilisé part en premier) ; pages d'un livre retirées à sa fermeture.
- **Fichier jamais gardé ouvert** : les fournisseurs du cœur ouvrent le fichier le temps d'une
  lecture (`providers/on_demand.rs`) ; un livre affiché peut être réécrit, renommé ou déplacé sous
  Windows. Fichier réécrit (infos écrites par ComicRack…) : le livre est rouvert avant la lecture
  suivante (pages différentes : erreur 500, rouvrir le livre).
- **Écriture par ComicRust** (infos, pages, rangement de l'original converti, renommage) : le
  fichier est d'abord **libéré** (séances qui l'affichent arrêtées après leur lecture en cours,
  pages en cache oubliées, nouvelles lectures de ce fichier — pages, vignettes, couvertures —
  suspendues jusqu'à la fin de l'écriture, 25 s au plus), puis les séances le **rechargent**
  (`liberation.rs`, `Lecteur::liberer` ; voir `ipc-pages.md`). Corrige l'« os error 5 » possible sous
  Windows quand une lecture (préchargement, bandeau de miniatures) tombait pendant le remplacement.
- La CSP (`tauri.conf.json`) autorise ces origines dans `img-src` et `connect-src`.

## Avancement

Repris de la version egui (`remember_position`, `store_progress`) :

1. **Mémoire locale**, à chaque `enregistrer_avancement`, quel que soit le mode :
   `data\avancement.json` (`{ "<chemin du fichier>": {page, pageMax, pages} }`, équivalent de
   `last_pages` / `read_progress` de `comicrust.ron`). `pageMax` ne recule jamais.
   `relecture: true` (absent sinon ; tauri-v0.7.3) : la séance qui a noté `page` a été ouverte sur
   un livre **déjà lu** (fiche à 100 % ou `pageMax` à la fin) et n'a pas encore revu la dernière
   page ; `detail_livre` rend alors `relecture: {page, total, pourcentage}` (`ipc-bibliotheque.md`).
   Rien n'est écrit dans ComicRack pour cela.

Côté interface (`Lecteur.svelte`), les envois d'avancement sont **enchaînés** et tous les chemins
de fermeture (✖, Fermer, Échap, Ctrl+W, Annuler de la question de reprise, autre livre ouvert à la
place, démontage) passent par un point unique, `terminer()` : dernier envoi attendu (même lancé
par la minuterie de 800 ms), `fermer_livre`, **puis** rappel `onlecturefinie` qui relit la liste et
le panneau Détail (recette tauri-v0.7.2, C-06 : Échap pressé pendant l'envoi de la minuterie
relisait l'ancienne page).
2. **Base de ComicRust** (mode autonome, livre de la bibliothèque) : **une fois par séance**, à
   `fermer_livre`, à `enregistrer_avancement` avec `termine: true`, à l'éviction (5ᵉ livre) et à la
   fermeture de l'application : `CurrentPage` = page courante, `LastPageRead` = max(ancienne valeur,
   page la plus loin vue ; avec `termine`, la dernière page lue), `Opened` = maintenant,
   `OpenCount + 1`. La bibliothèque affichée (`lister_livres`, `detail_livre`) est mise à jour sans
   rechargement.
3. **Mode lié à ComicRack** : par défaut lecture seule, **rien n'est écrit dans ComicRack** ; seule
   la mémoire locale garde la lecture. Avec l'option « Lecture et écriture » (réglage
   `edition.ecritureComicrack`, base MySQL seulement, voir `ipc-edition.md`), la lecture est écrite
   dans la fiche ComicRack au même moment que ci-dessus (`CurrentPage`, `LastPageRead` jamais
   reculée, `Opened`, `OpenCount + 1`, `NewPages = 0`, `PageCount` s'il manque), comme la version
   egui ; une erreur d'écriture est rendue par `fermer_livre` (la lecture reste dans la mémoire locale).

**Reprise** à l'ouverture (`Start::Auto` de la version egui) : page de ComicRust (mémoire locale)
sinon page de la fiche (`CurrentPage` : base ComicRust en autonome, base ComicRack en mode lié) ;
si les deux existent et diffèrent, `pageReprise` = ComicRust et `pageRepriseComicrack` = ComicRack.
Une page de reprise supprimée donne la suivante visible.

Côté front, quand `pageRepriseComicrack` est présent, le lecteur suit le réglage `vue.lecteur.reprise`
(`demander` par défaut, `comicrack`, `comicrust`) ; « Demander » affiche la question de la version
egui (page de la bibliothèque, page de ce poste, depuis le début, « Toujours faire ce choix »,
Annuler).

## Réglages du lecteur

Section `vue.lecteur` de `data\comicrust-tauri.json`, envoyée **en entier** par
`enregistrer_preferences_vue` (le sous-objet remplace le précédent) et relue par
`lire_preferences_vue`. Lecture tolérante (`reglages.rs`) : `mode` ∈ {simple, double, defilement},
`ajustement` ∈ {meilleur, largeur, hauteur, reelle}, `couvertureSeule` / `manga` / `miniatures`
booléens, `grossissementLoupe` ramené dans 1,5–6, `reprise` ∈ {demander, comicrack, comicrust} ;
toute autre valeur est ignorée.

## Plein écran

`getCurrentWindow().setFullscreen()` (permission `core:window:allow-set-fullscreen` de
`capabilities/default.json`) ; repli sur le plein écran du document hors de Tauri.

---

## Lot L6 : fichiers récents, livre suivant, infos et barre d'état

Écarts 8 et 21 de `audit-parite.md`. Code : `src/reglages.rs` (bloc `recents`, logique pure testée),
`src/commandes/lecteur.rs` (commandes neutres du registre, enveloppes Tauri avec la fonction `app`), front `components/Lecteur.svelte`,
`components/MenuRecents.svelte`, `lib/recents.svelte.ts`, `lib/lecteur.ts` (`trouverVoisin`,
`RACCOURCIS_LECTEUR`).

### Fichiers récents (menu 🕘)
Référence egui : `Settings::recent` / `push_recent` (`MAX_RECENT` = 15), menu « 🕘 Récents » de
`ui/toolbar.rs`.

Section `recents` de `data\comicrust-tauri.json` : tableau de chemins (chaînes), le plus récent
d'abord, 15 au plus. Absente quand la liste est vide. Lecture tolérante (élément non texte, vide ou
doublon ignoré ; bloc illisible = liste vide, les autres réglages ne sont jamais perdus). Dédoublonnage
sans tenir compte de la casse sous Windows. Le fichier n'est réécrit que si la liste change.

| Commande | Arguments | Résultat |
|---|---|---|
| `lire_recents` | | `RecentFichier[]` |
| `ajouter_recent` | `chemin` | `RecentFichier[]` (le chemin passe en tête) |
| `retirer_recent` | `chemin` | `RecentFichier[]` |
| `vider_recents` | | `RecentFichier[]` (vide) |

`RecentFichier = { chemin, nom, existe }` : `existe` est vérifié à chaque réponse (commandes `async` :
un disque réseau éteint ne fige pas la fenêtre) ; le menu grise les entrées absentes.

Alimentation : le lecteur appelle `ajouter_recent(livre.fichier)` dès que le livre est ouvert, quelle
que soit l'origine (double-clic dans la bibliothèque, Ctrl+O, fichier passé en argument, déposé, ou
choisi dans le menu). Un fichier qui ne s'ouvre pas est retiré (comme `events.rs` d'egui).
Limite : les `.cbl` ne sont pas mémorisés (en Tauri, l'import les copie dans les listes : il n'y a pas
de « liste ouverte » à rouvrir).

### Livre suivant en fin de livre
Règle d'egui reprise à l'identique (`navigation.rs` : `next_page` / `prev_page` → `next_book`) :
- « page suivante » (clavier, clic tiers droit, molette, bouton ▶) sur la **dernière page** ouvre le
  livre suivant ; « page précédente » sur la **première** ouvre le précédent ;
- **pas de confirmation, pas de réglage** (egui n'en a pas), **pas de bouclage** : au dernier (premier)
  livre, rien ne change ; Tauri ajoute un avis discret « Dernier livre de la liste. » ;
- le livre ouvert est celui de la **vue affichée** (tri, filtre, liste, pile ouverte) ; les livres
  **manquants sont sautés** (egui saute les entrées sans fichier) ; les en-têtes de groupe sont
  transparents ; dans une pile ouverte, la suite s'arrête à la fin de la pile ;
- un fichier ouvert hors bibliothèque (Ctrl+O, dépôt, récent) n'a pas de suite ;
- la séance du livre quitté est terminée normalement (avancement, fermeture, relecture du Détail)
  avant l'ouverture du suivant ; le suivant s'ouvre à sa page de reprise. Le voisin est cherché avant
  cette relecture (un tri par « dernière lecture » changerait l'ordre) ;
- défilement continu : la fin du livre déclenche la suite par les mêmes commandes (flèche droite,
  Espace sur la dernière page…), pas par le simple défilement.

### Infos du livre (`I`) et barre d'état
- `I` (ou le bouton ℹ) : livre de la bibliothèque → `DialogInfos` (même fenêtre que dans la
  bibliothèque, éditable) ; fichier hors bibliothèque → fenêtre « Informations » (fichier, format,
  pages), comme `info_window` d'egui. Les touches du lecteur sont suspendues tant qu'une fenêtre est
  ouverte (Échap ne ferme que la fenêtre).
  Limite : modifier les pages (onglet Pages) d'un livre en cours de lecture ne recharge pas le lecteur.
- Barre d'état (en bas, avec les barres auto-masquées) : format, « Page(s) x / n », taille de l'image
  de la page courante. La taille n'est affichée que si elle est exacte (fiche du livre, ou image non
  réduite par le paramètre `?l=`).

### Conflit de touche `L`
egui : `L` = panneau de la liste de lecture. Tauri : `L` = loupe (déjà en place, sans équivalent
d'egui). **Décision : `L` reste la loupe**, le panneau de liste n'ayant pas lieu d'être (la liste
est la bibliothèque, un Échap plus loin). Documenté dans l'aide du lecteur (`?` ou F1, bouton ?).

### Mode simulé
`?recents=<chemin>;<chemin>` : liste de départ ; un chemin contenant « absent », « introuvable » ou
« fantome » est un fichier disparu. `window.__comicrustSimule.recents` expose la liste (`simuleLecteur.ts`).

## Extraction de pages vers un dossier (v1.0.22)

Commande `extraire_pages(fichier, images, dossier)` (module `src/extraction.rs`, enveloppe dans
`src/commandes/lecteur.rs`, appel `extrairePages` de `frontend/src/lib/api.ts`).

- `fichier` : chemin du livre (archive ou dossier d'images). `images` : rang des images dans le fichier
  (`PageInfo.image` du lecteur, `PageLivre.image` de l'onglet Pages), sans doublon utile : la commande trie et
  dédoublonne. `dossier` : destination, créée si elle n'existe pas.
- Les pages sont écrites **telles quelles** (octets d'origine, ni rotation ni réencodage). Les formats « document »
  (PDF, DjVu) sont rendus puis écrits en PNG.
- Nom écrit : numéro de page sur au moins 3 chiffres, puis le dernier élément du nom de l'entrée nettoyé
  (`012_page-12.jpg`) ; `012.png` pour un document rendu.
- **Aucun fichier existant n'est remplacé** : un nom déjà pris reçoit un suffixe (`012_page-12 (2).jpg`).
  Le livre est ouvert en lecture seule et n'est jamais modifié.
- Réponse : `{ dossier, nbExtraites, fichiers, erreurs }`. Une page illisible est notée dans `erreurs` et les autres
  continuent ; une erreur d'écriture (disque plein, droits) arrête l'extraction. Aucune page extraite : erreur.
- Interface : lecteur (bouton dossier de la barre ou touche `E` : page(s) affichée(s), toutes les pages, ou plage
  « 3-7, 10 » ; numéros du lecteur, pages supprimées exclues) et onglet Pages des infos du livre (menu contextuel ou
  bouton « Extraire… » : pages sélectionnées).

