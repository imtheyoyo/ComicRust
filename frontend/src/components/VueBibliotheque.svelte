<script lang="ts">
  // Vue Bibliothèque : barre d'outils (recherche, tri, groupement, vue), grille ou tableau
  // virtualisés, panneau de détails et barre d'état. Les données viennent de lister_livres.
  import Icone, { type NomIcone } from './Icone.svelte';
  import { cibleDans, elementCible } from '../lib/cible';
  import { retenirRetour } from '../lib/web/retour';
  import { onMount, tick, untrack } from 'svelte';
  import {
    ajouterLivresListe, creerListe, lancerScan, relireBibliotheque, decalerGroupeListe, decalerLivresListe, decalerPileListe, deplacerGroupesListe, deplacerLivresListe, deplacerPilesListe, ecouter,
    dansTauri, groupesVue, marquerLecture, messageErreur, ouvrirDossierFichier, rangsVue, retirerLivresListe,
    type BibliothequeModifiee, type ClefTri, type FiltreLecture, type LivreResume, type Groupe, type Pile, type VueListe, type NoeudListe, type RequeteLivres, type SourceLecteur,
  } from '../lib/api';
  import { GlisserLivres } from '../lib/glisserLivres.svelte';
  import { DEPOSER_SUR_LECTURE, TRIER_POUR_REORDONNER, iconeListe, type EtatListes } from '../lib/listes.svelte';
  import type { Modificateurs } from '../lib/selection.svelte';
  import { Bibliotheque, TAILLE_PAGE, type SuiviScan } from '../lib/bibliotheque.svelte';
  import { enregistrerPreference, enregistrerVueListe, preferences, vueListe } from '../lib/prefs';
  import { Selection } from '../lib/selection.svelte';
  import { memoriser, retrouver } from '../lib/suiviSelection';
  import DialogInfos from './DialogInfos.svelte';
  import { fermerModale, modale } from '../lib/modale';
  import { demanderOuvertureFichier, enregistrerOuvreur } from '../lib/fenetre';
  import DialogOperation from './DialogOperation.svelte';
  import DialogRenommer from './DialogRenommer.svelte';
  import GrilleCouvertures from './GrilleCouvertures.svelte';
  import GrillePiles from './GrillePiles.svelte';
  import MenuContextuel, { type EntreeMenu } from './MenuContextuel.svelte';
  import Lecteur from './Lecteur.svelte';
  import MenuPlus from './MenuPlus.svelte';
  import { disponible, ecritureBibliotheque, MODE_WEB, scriptsActifs } from '../lib/web/cible';
  import { baseCompte } from '../lib/web/baseCompte.svelte';
  import { AUCUN_DOSSIER_PARTAGE, partages } from '../lib/web/partages.svelte';
  import { toasts } from '../lib/toast.svelte';
  import { trouverVoisin } from '../lib/lecteur';
  import PanneauDetails from './PanneauDetails.svelte';
  import VueTableau from './VueTableau.svelte';
  import { scripts } from '../lib/scripts.svelte';
  import { besoinSelection, entreesScripts, lancerCommande } from '../lib/menuScripts';
  import { jauges } from '../lib/jauges.svelte';
  import { historique } from '../lib/historique.svelte';
  import { ID_MANQUANTS, manquants } from '../lib/manquants.svelte';
  import BandeauManquants from './BandeauManquants.svelte';
  import BoutonsRapport from './BoutonsRapport.svelte';
  import { ecran } from '../lib/web/ecran.svelte';
  // web:debut
  import EnteteBibliotheque from './web/EnteteBibliotheque.svelte';
  import FicheMobile from './web/FicheMobile.svelte';
  import AccueilEtageres, { type CibleAccueil } from './web/AccueilEtageres.svelte';
  import FicheDense from './web/FicheDense.svelte';
  import TachesServeur from './web/TachesServeur.svelte';
  import { disposition } from '../lib/web/disposition.svelte';
  import { listerLivres } from '../lib/api';
  // web:fin

  interface Props {
    scan: SuiviScan;
    /** Nombre de livres de la bibliothèque (hors filtre), maintenu pour la barre latérale. */
    nbLivres: number;
    /** Incrémenté par le parent quand le contenu a pu changer (fin de scan). */
    rafraichir: number;
    /** Étape 5 : état des listes (glisser-déposer, commandes de liste). */
    listes: EtatListes;
    /** Liste affichée (null : toute la bibliothèque). */
    liste: NoeudListe | null;
    /** Mode de la bibliothèque ('autonome' ou 'comicrack') : le scan des dossiers n'existe qu'en autonome. */
    mode?: string | null;
    /** Ouvre le dialogue « Dossiers surveillés » (état vide : « Ajouter un dossier surveillé »). */
    ondossiers?: () => void;
  }
  let { scan, nbLivres = $bindable(), rafraichir, listes, liste, mode = null, ondossiers }: Props = $props();

  /** « Lancer le scan des dossiers » (barre d'outils) : même démarche que le dialogue « Dossiers
   *  surveillés » ; la progression s'affiche dans la barre d'état, sans ouvrir de dialogue. */
  async function lancerScanDossiers() {
    if (scan.enCours) return;
    scan.annoncer();
    try {
      await lancerScan();
    } catch (e) {
      scan.enCours = false;
      scan.erreur = messageErreur(e);
    }
  }

  // Préférences mémorisées (data\comicrust-tauri.json), chargées par App avant ce composant :
  // le premier lister_livres part directement avec le tri et le groupe enregistrés.
  const prefs = preferences();
  // Chaque liste a sa propre vue (tri, sens, groupe, grille / tableau), comme dans ComicRack,
  // mémorisée dans data\comicrust-tauri.json (`vue.listes`, jamais dans ComicDb.xml) ; la
  // bibliothèque garde la sienne (champs de premier niveau de `vue`). Une liste jamais réglée
  // s'affiche : liste de lecture dans l'ordre de la liste (« # » croissant), sans groupe ; autre
  // liste avec le tri et le groupe de la bibliothèque.
  const listeInitiale = untrack(() => liste);
  let biblio: VueListeComplete = {
    tri: prefs.tri ?? 'serie', sensTri: prefs.sensTri ?? 'asc', groupe: prefs.groupe ?? 'aucun', vue: prefs.vue ?? 'grille',
    empiler: prefs.empiler ?? false,
  };
  const vueDefaut = (l: NoeudListe): VueListeComplete =>
    l.type === 'lecture' ? { tri: 'ordre', sensTri: 'asc', groupe: 'aucun', vue: biblio.vue, empiler: false } : { ...biblio };
  const vueDe = (l: NoeudListe): VueListeComplete => ({ ...vueDefaut(l), ...(vueListe(l.id) ?? {}) });
  const vueInitiale = listeInitiale ? vueDe(listeInitiale) : biblio;
  const bib = new Bibliotheque({
    tri: vueInitiale.tri, sensTri: vueInitiale.sensTri, groupe: vueInitiale.groupe, liste: listeInitiale?.id,
  });
  // Vue empilée par série (grille seulement) : réglage de la bibliothèque, ou propre à chaque liste.
  bib.empile = vueInitiale.empiler && vueInitiale.vue === 'grille';
  let vue = $state<'grille' | 'tableau'>(vueInitiale.vue);
  let empiler = $state(vueInitiale.empiler);
  // web:debut
  /** Tableau dense : `vue` suit `disposition.vueDense` ; le choix des autres dispositions est gardé ici. */
  let vueAutres = untrack(() => vue);
  let etaitDense = false;
  function suivreDense() {
    const d = disposition.dense;
    const v = disposition.vueDense;
    untrack(() => {
      if (d) {
        if (!etaitDense) vueAutres = vue;
        vue = v;
      } else if (etaitDense) vue = vueAutres;
      etaitDense = d;
    });
  }
  untrack(suivreDense);
  bib.empile = untrack(() => empiler && vue === 'grille');
  $effect.pre(suivreDense);
  // web:fin
  let zoom = $state(prefs.zoom ?? 150);
  let details = $state(prefs.details ?? true);
  const LARGEUR_MIN = 220;
  const LARGEUR_MAX = 800;
  const LARGEUR_DEFAUT = 320;
  let largeurDetails = $state(prefs.largeurDetails ?? LARGEUR_DEFAUT);
  /** Sélection multiple (Ctrl+clic, Maj+clic, Ctrl+A, Maj+flèches) ; `sel.curseur` : livre courant. */
  const sel = new Selection();
  /** Sélection multiple des piles (vue empilée), par rang dans `bib.piles` ; `selPiles.curseur` :
   *  pile courante. Un clic sélectionne la pile sans l'ouvrir. */
  const selPiles = new Selection(true);
  /** Séries des piles sélectionnées au moment d'ouvrir une pile : à la fermeture, les piles sont
   *  rechargées (autres rangs possibles) et la sélection est retrouvée par titre. Hors état réactif. */
  let memoPiles: { titres: string[]; courant: string } | null = null;
  /** Menu contextuel ouvert (position ; `piles` : menu des piles sélectionnées plutôt que des livres). */
  let menu = $state<{ x: number; y: number; piles?: boolean } | null>(null);
  /** Piles visées par le menu ouvert (livres de toutes les piles sélectionnées, et la série quand il
   *  n'y en a qu'une), retenues hors de l'état réactif : le menu se ferme (`menu = null`) AVANT
   *  d'appeler l'action choisie. Lire `menu` à ce moment-là levait une erreur (menu nul) et aucune
   *  entrée du menu n'agissait (« Modifier les infos » sans effet alors que Ctrl+I marchait). */
  let pilesMenu: { ids: string[]; serie: string | null; series: string[] } | undefined;
  function ouvrirMenu(x: number, y: number, piles = false) {
    pilesMenu = piles ? { ids: idsPiles(), serie: nbPilesSel === 1 ? pileSelectionnee : null, series: seriesPilesSel() } : undefined;
    menu = { x, y, piles };
    // Scripts applicables, listés directement dans le menu : chargés sans attendre (les entrées
    // se mettent à jour quand la liste arrive).
    if (scriptsActifs()) void scripts.charger();
    // Raison de lecture seule à jour pour les entrées grisées (« Marquer comme lu »…).
    void manquants.rafraichir();
  }

  // ───── Scripts Python (tauri-v0.9.0) : menu de la barre d'outils ; sous-menu « Scripts ▸ » du clic droit ─────

  /** Menu des scripts ouvert : entrées et livres visés (null : sélection lue au choix). */
  let menuScripts = $state<{ x: number; y: number; entrees: EntreeMenu[]; ids: string[] | null } | null>(null);

  /** Entrée « Scripts ▸ » du menu contextuel (`n` livres visés) : un sous-menu latéral qui défile s'il
   *  est long (pas de limite d'affichage). Une entrée par script (sous-sous-menu de ses commandes,
   *  voir lib/menuScripts.ts), repli propre si chargement en cours / indisponible / aucun script, et
   *  « Gérer les scripts… » (`scripts-gerer`) en bas ; les choix sont traités par `agirSurIds`. */
  function entreesScriptsMenu(n: number): EntreeMenu[] {
    if (!scriptsActifs()) return [];
    const gerer: EntreeMenu = { id: 'scripts-gerer', libelle: 'Gérer les scripts…', separe: true };
    const sousMenu = ((): EntreeMenu[] => {
      if (!scripts.etat) {
        if (scripts.erreur) return [{ id: 'scripts-indispo', libelle: 'Scripts indisponibles', desactive: true, aide: scripts.erreur }, gerer];
        return [{ id: 'scripts-charge', libelle: 'Chargement des scripts…', desactive: true }];
      }
      const liste = entreesScripts(n);
      if (liste.length === 0) return [{ id: 'scripts-aucun', libelle: 'Aucun script', desactive: true, aide: 'Aucun script actif' }, gerer];
      return [...liste, gerer];
    })();
    return [{ id: 'scripts', icone: 'script' as const, libelle: 'Scripts', separe: true, sousMenu }];
  }

  function ouvrirMenuScripts(ev: MouseEvent) {
    const r = (ev.currentTarget as HTMLElement).getBoundingClientRect();
    void scripts.charger();
    const liste = entreesScripts(nbSel || (sel.curseur >= 0 ? 1 : 0));
    const entrees: EntreeMenu[] = [
      ...(liste.length ? liste : [{ id: 'scripts-aucun', libelle: 'Aucun script actif', desactive: true }]),
      { id: 'gerer', libelle: 'Gérer les scripts…', separe: true },
      { id: 'recharger', icone: 'relire' as const, libelle: 'Recharger les scripts' },
      { id: 'journal', libelle: 'Journal des automatismes…' },
    ];
    // web:debut
    entrees.splice(entrees.findIndex((x) => x.id === 'journal'), 1); // pas d'automatismes dans la version web
    // web:fin
    menuScripts = { x: r.left, y: r.bottom + 2, entrees, ids: null };
  }

  async function choixScript(id: string) {
    const cible = menuScripts?.ids ?? null;
    if (id === 'gerer') { scripts.ouvrirGestion(); return; }
    if (id === 'journal') { scripts.ouvrirGestion('journal'); return; }
    if (id === 'recharger') { void scripts.recharger(); return; }
    if (!['books:', 'lib:', 'both:', 'cfg:'].some((p) => id.startsWith(p))) return;
    let ids: string[] = cible ?? [];
    if (besoinSelection(id) && !cible) {
      try {
        // Sans sélection ni curseur : liste vide (commande « both » → toute la bibliothèque).
        ids = await idsSelection();
      } catch (e) {
        signalerErreur(messageErreur(e));
        return;
      }
    }
    lancerCommande(id, ids);
  }
  function choixMenu(id: string) {
    if (import.meta.env.MODE === 'web' && ecran.mobile && (id === 'selection-multiple' || id === 'groupe')) {
      modeSelection = true; // tout un groupe choisi : la suite est dans « Actions »
      if (id === 'selection-multiple') return;
    }
    const pm = pilesMenu;
    void (pm ? actionPiles(id, pm) : action(id));
  }
  /** Fenêtres de l'édition (étape 3), sur les identifiants de la sélection au moment de l'ouverture. */
  let infosDe = $state<string[] | null>(null);
  let operation = $state<{ type: 'conversion' | 'ecritureInfos'; ids: string[] } | null>(null);
  let renommerDe = $state<string[] | null>(null);
  /** Messages de la vue : passent par la pile de toasts partagée (lib/toast.svelte.ts), jamais par la
   *  barre d'état. Une erreur reste jusqu'à sa fermeture ; une information disparaît seule. */
  const signalerErreur = (texte: string) => void toasts.erreur(texte, { cle: 'action' });
  const signalerInfo = (texte: string) => void toasts.info(texte, { cle: 'info-lecture', testid: 'info-lecture' });
  /** Le message de la vue précédente ou de l'action précédente ne vaut plus. */
  const effacerMessages = () => toasts.retirerCle('action');
  /** Incrémenté quand des fiches ont changé (bibliotheque-modifiee) ou à la fermeture du lecteur
   *  (progression de lecture) : le panneau relit le détail. */
  let fichesModifiees = $state(0);
  /** Livre ouvert dans le lecteur plein écran (livre de la bibliothèque ou fichier), ou null. */
  let livreLu = $state<SourceLecteur | null>(null);
  /** Ouverture d'un fichier hors bibliothèque : chemin saisi (pas de sélecteur de fichiers). */
  let dialogueFichier = $state<HTMLDialogElement>();
  let cheminFichier = $state('');
  let champRecherche = $state<HTMLInputElement>();
  let saisie = $state('');
  let minuterie: ReturnType<typeof setTimeout> | undefined;

  const tris: Array<{ id: ClefTri; titre: string }> = [
    { id: 'serie', titre: 'Série' },
    { id: 'titre', titre: 'Titre' },
    { id: 'parution', titre: 'Parution' },
    { id: 'ajout', titre: "Date d'ajout" },
    { id: 'lecture', titre: 'Dernière lecture' },
    { id: 'note', titre: 'Note' },
    { id: 'pages', titre: 'Pages' },
    { id: 'avancement', titre: 'Avancement' },
    { id: 'taille', titre: 'Taille du fichier' },
    { id: 'fichier', titre: 'Nom du fichier' },
  ];
  const groupes: Array<{ id: Groupe; titre: string }> = [
    { id: 'aucun', titre: 'Aucun groupement' },
    { id: 'serie', titre: 'Par série' },
    { id: 'editeur', titre: 'Par éditeur' },
    { id: 'scenariste', titre: 'Par scénariste' },
    { id: 'annee', titre: 'Par année' },
    { id: 'arc', titre: 'Par arc' },
    { id: 'genre', titre: 'Par genre' },
    { id: 'format', titre: 'Par format' },
    { id: 'etat', titre: 'Par état de lecture' },
  ];

  onMount(() => {
    void bib.reinitialiser();
    // Fiches modifiées par l'édition : liste rechargée sans perdre défilement ni sélection.
    let desabonner: (() => void) | undefined;
    void ecouter<BibliothequeModifiee>('bibliotheque-modifiee', () => {
      void relire();
      fichesModifiees++;
    }).then((f) => (desabonner = f));
    // MODE SIMULÉ seulement : ouverture d'un autre livre (indice dans la vue) alors que le lecteur
    // est ouvert, pour tester ce chemin (recette tauri-v0.7.3, C-05) sans interface dédiée.
    const essais = (globalThis as { __comicrustSimule?: { ouvrirALaPlace?: (i: number) => Promise<void> } }).__comicrustSimule;
    if (!dansTauri() && essais) essais.ouvrirALaPlace = (i) => ouvrir(i);
    // « Réessayer » de la fenêtre « Disque inaccessible » : le livre s'ouvre si le disque répond.
    manquants.surRouvrir = (id) => {
      const n = ++ouverture;
      void (async () => {
        if (livreLu && lecteur) await lecteur.terminer();
        if (n === ouverture) {
          rangLu = null;
          livreLu = { id };
        }
      })();
    };
    return () => {
      clearTimeout(minuterie);
      desabonner?.();
      manquants.surRouvrir = () => {}; // la vue (et son lecteur) n'existe plus
      glisser.detruire();
      glisserPile.detruire();
    };
  });

  // Toute modification d'un réglage d'affichage est enregistrée (avec délai, voir prefs.ts). Tri,
  // groupe et grille / tableau d'une liste vont dans sa propre vue (seulement si elle a été réglée :
  // une liste jamais touchée suit les valeurs par défaut) ; ceux de la bibliothèque, dans les siens.
  $effect(() => {
    // Téléphone ou tablette : taille et panneaux sont propres à l'appareil, pas au compte.
    if (!(import.meta.env.MODE === 'web' && ecran.mobile)) enregistrerPreference({ zoom, details, largeurDetails });
    const v: VueListeComplete = { tri: bib.params.tri, sensTri: bib.params.sensTri, groupe: bib.params.groupe ?? 'aucun', vue, empiler };
    // web:debut
    if (disposition.dense) v.vue = vueAutres;
    // web:fin
    const id = bib.params.liste;
    untrack(() => {
      if (!id) {
        biblio = v;
        enregistrerPreference(v);
      } else if (liste?.id === id && (vueListe(id) || !memeVue(v, vueDefaut(liste)))) {
        enregistrerVueListe(id, v);
      }
    });
  });

  // Liste choisie dans le panneau : la vue montre ses livres (ou revient à la bibliothèque).
  $effect(() => {
    const id = liste?.id;
    untrack(() => {
      if (id === bib.params.liste) return;
      const v = liste ? vueDe(liste) : biblio;
      // web:debut
      if (disposition.dense) {
        vueAutres = v.vue;
        empiler = v.empiler;
        bib.regler(v.empiler && vue === 'grille');
        void changer({ liste: liste?.id, tri: v.tri, sensTri: v.sensTri, groupe: v.groupe, serie: undefined, filtre: undefined });
        return;
      }
      // web:fin
      vue = v.vue;
      empiler = v.empiler;
      bib.regler(v.empiler && v.vue === 'grille');
      changer({ liste: liste?.id, tri: v.tri, sensTri: v.sensTri, groupe: v.groupe, serie: undefined, filtre: undefined });
    });
  });

  // Vue empilée activée ou désactivée (ou passage au tableau) : les piles sont chargées ou oubliées ;
  // une pile ouverte est refermée si la vue n'est plus empilée.
  const enPiles = $derived(empiler && vue === 'grille');
  $effect(() => {
    const e = enPiles;
    untrack(() => {
      if (!bib.regler(e)) return;
      // La sélection ne vaut plus quand la vue change de nature (piles ↔ livres).
      sel.vider();
      selPiles.vider();
      memoPiles = null;
      if (!e && bib.params.serie !== undefined) changer({ serie: undefined });
      else void bib.reinitialiser(false);
    });
  });
  const pileOuverte = $derived(enPiles && bib.params.serie !== undefined);
  /** Les piles (et non les livres) sont affichées. */
  const pilesAffichees = $derived(enPiles && !pileOuverte);
  /** Pile courante (série) si elle existe encore dans la vue. */
  const pileSelectionnee = $derived(enPiles && selPiles.curseur >= 0 ? (bib.piles[selPiles.curseur]?.serie ?? null) : null);
  const nbPilesSel = $derived(enPiles ? selPiles.nombre : 0);
  /** Total des livres des piles sélectionnées. */
  const nbLivresPilesSel = $derived(enPiles ? selPiles.indices().reduce((n, i) => n + (bib.piles[i]?.nbLivres ?? 0), 0) : 0);
  /** Identifiants des livres de toutes les piles sélectionnées. */
  const idsPiles = (): string[] => selPiles.indices().flatMap((i) => bib.piles[i]?.ids ?? []);

  // Piles remplacées (fin de scan, listes modifiées, lecteur fermé, fermeture d'une pile…) : les rangs
  // de la sélection ne valent plus. Elle est retrouvée PAR TITRE de série : celle retenue à l'ouverture
  // d'une pile (`memoPiles`) ou, sinon, celle lue dans les piles précédentes (`pilesRef`). Effet du
  // parent : il passe avant celui de la grille.
  let pilesRef: Pile[] = untrack(() => bib.piles);
  $effect(() => {
    const piles = bib.piles;
    untrack(() => {
      const anciennes = pilesRef;
      pilesRef = piles;
      if (anciennes === piles) return;
      let titres: string[];
      let courant: string | null;
      if (memoPiles && bib.params.serie === undefined) {
        ({ titres, courant } = memoPiles);
        memoPiles = null;
      } else if (bib.params.serie !== undefined) {
        return; // pile ouverte : les piles ne sont pas rechargées, rien ne bouge
      } else {
        titres = selPiles.indices().map((i) => anciennes[i]?.serie).filter((t): t is string => t !== undefined);
        courant = anciennes[selPiles.curseur]?.serie ?? null;
      }
      const rangs = new Map(piles.map((p, i) => [p.serie, i] as const));
      selPiles.vider();
      const ctrl = { ctrl: true, maj: false };
      for (const t of titres) {
        const r = rangs.get(t);
        if (t !== courant && r !== undefined) selPiles.cliquer(r, ctrl);
      }
      const rc = courant === null ? undefined : rangs.get(courant);
      if (rc !== undefined) selPiles.cliquer(rc, ctrl); // la courante en dernier : curseur
    });
  });

  // Listes modifiées (ajout, retrait, réordonnancement, critères…) : la liste affichée est relue
  // sans perdre le défilement.
  let versionListes = untrack(() => listes.version);
  $effect(() => {
    const v = listes.version;
    if (v !== versionListes && untrack(() => bib.params.liste)) void relire();
    versionListes = v;
  });

  // Action annulée (bouton « Annuler », Ctrl+Z) : liste relue sans perdre défilement ni sélection, détail relu.
  let dernieresAnnulations = untrack(() => historique.annulations);
  $effect(() => {
    const n = historique.annulations;
    if (n !== dernieresAnnulations) {
      void relire();
      fichesModifiees++;
    }
    dernieresAnnulations = n;
  });

  // Fin de scan : on recharge sans toucher au défilement ni à la sélection.
  let derniereVersion = -1;
  $effect(() => {
    const v = rafraichir;
    if (derniereVersion >= 0 && v !== derniereVersion) void relire();
    derniereVersion = v;
  });

  $effect(() => {
    // Bibliothèque entière seulement : ni recherche, ni filtre, ni liste, ni pile ouverte, ni erreur (B4).
    if (bib.params.recherche === '' && !bib.params.filtre && !bib.params.liste && bib.params.serie === undefined && !bib.erreur) nbLivres = bib.total;
    sel.borner(bib.total);
    selPiles.borner(bib.piles.length);
  });

  /** Vue complète d'une liste ou de la bibliothèque (tous les champs renseignés). */
  type VueListeComplete = Required<VueListe>;
  function memeVue(a: VueListeComplete, b: VueListeComplete) {
    return a.tri === b.tri && a.sensTri === b.sensTri && a.groupe === b.groupe && a.vue === b.vue && a.empiler === b.empiler;
  }

  /** Relecture en cours (la dernière) : « Infos du livre ▸ Suivant » l'attend avant de chercher le voisin. */
  let relectureEnCours: Promise<void> = Promise.resolve();
  let relectures = 0;
  /** Relit la vue (même requête) SANS perdre défilement ni sélection : la sélection est suivie par
   *  identifiant (lib/suiviSelection.ts, relecture B1), plus par rang. */
  function relire(): Promise<void> {
    const n = ++relectures;
    const memo = memoriser(sel, bib.total, (i) => bib.livre(i));
    const p = (async () => {
      if (!(await bib.reinitialiser(false)) || n !== relectures) return;
      const req = requete();
      await retrouver(sel, memo, { total: bib.total, indexDansPages: (ids) => bib.indexDansPages(ids), rangs: (ids) => rangsVue(req, ids) });
    })();
    relectureEnCours = p.catch(() => {});
    return relectureEnCours;
  }

  /** Change la requête : sélection vidée, première page rechargée (promesse : chargement fini).
   *  `garderPiles` : ouverture ou fermeture d'une pile, la sélection des piles est conservée. */
  function changer(patch: Partial<typeof bib.params>, garderPiles = false): Promise<void> {
    Object.assign(bib.params, patch);
    sel.vider();
    // Message de la vue précédente (« Fiche sans fichier… », erreur d'action) : effacé (recette tauri-v1.0.9).
    effacerMessages();
    if (!garderPiles) {
      selPiles.vider();
      memoPiles = null;
    }
    return bib.reinitialiser().then(() => {});
  }

  /** Filtres rapides de lecture (puces sous la barre d'outils), exclusifs ; `undefined` : « Tous ». */
  const filtres: Array<{ id: FiltreLecture | undefined; titre: string; aide: string; testid: string }> = [
    { id: undefined, titre: 'Tous', aide: 'Tous les livres', testid: 'filtre-tous' },
    { id: 'non_lu', titre: 'Non lus', aide: 'Livres jamais ouverts (aucune progression)', testid: 'filtre-non_lu' },
    { id: 'en_cours', titre: 'En cours', aide: 'Livres commencés, pas encore terminés', testid: 'filtre-en_cours' },
    { id: 'lu', titre: 'Lus', aide: 'Livres lus jusqu\'au bout', testid: 'filtre-lu' },
    { id: 'manquant', titre: 'Manquants', aide: 'Livres dont le fichier est introuvable', testid: 'filtre-manquant' },
  ];

  /** Change le filtre rapide : la vue est rechargée comme pour une recherche. Il n'est pas mémorisé
   *  (le backend ne stocke ni ne rend ce réglage) et repasse à « Tous » quand la liste affichée change. */
  function choisirFiltre(f: FiltreLecture | undefined) {
    if (bib.params.filtre === f) return;
    void changer({ filtre: f });
  }

  /** Efface la recherche ET le filtre (bouton de l'état vide « Aucun résultat »). */
  function effacerRechercheEtFiltre() {
    clearTimeout(minuterie);
    saisie = '';
    void changer({ recherche: '', filtre: undefined });
  }

  /** Vue restreinte par la recherche ou le filtre rapide (état vide : « aucun résultat », pas « vide »). */
  const restreinte = $derived(!!bib.params.recherche || !!bib.params.filtre);

  function recherche(v: string) {
    saisie = v;
    clearTimeout(minuterie);
    minuterie = setTimeout(() => changer({ recherche: v.trim() }), 200);
  }

  function trier(clef: ClefTri) {
    if (bib.params.tri === clef) changer({ sensTri: bib.params.sensTri === 'asc' ? 'desc' : 'asc' });
    else changer({ tri: clef, sensTri: 'asc' });
  }

  /** Lecteur affiché (pour terminer sa séance avant d'en ouvrir une autre à sa place). */
  let lecteur = $state<Lecteur>();
  /** Ouverture en cours (la dernière demandée l'emporte). */
  let ouverture = 0;

  /** Ouvre le livre `i` dans le lecteur. Si un livre est déjà ouvert, sa séance est d'abord
   *  terminée (avancement enregistré, livre fermé, Détail relu) et SEULEMENT ENSUITE le nouveau
   *  livre est ouvert : avant la tauri-v0.8.0, le second s'ouvrait pendant l'enregistrement du
   *  premier, et le Détail du premier, resélectionné tout de suite, montrait l'ancienne page
   *  (recette tauri-v0.7.3, C-05). */
  /** « Fiche sans fichier : rien à lire. » : message passager (toast qui disparaît seul ; recette
   *  tauri-v1.0.9 : il restait dans la barre d'état). */
  function signalerSansFichier() {
    toasts.info('Fiche sans fichier : rien à lire.', { cle: 'action', duree: 5000 });
  }

  async function ouvrir(i: number, deja?: LivreResume) {
    const l = deja ?? bib.livre(i);
    if (!l) return;
    sel.unique(i);
    // Fiche sans fichier (fiche ComicRack seule) : rien à lire (recette tauri-v1.0.8).
    if (!l.fichier) {
      signalerSansFichier();
      return;
    }
    // Un livre s'ouvre : l'ancien message ne le concerne plus (recette tauri-v1.0.9).
    effacerMessages();
    const n = ++ouverture;
    // Livres manquants : le fichier est examiné avant l'ouverture (fenêtre « Fichier introuvable »).
    if (!(await manquants.peutOuvrir(l.id)) || n !== ouverture) return;
    if (livreLu && lecteur) await lecteur.terminer();
    if (n === ouverture) {
      rangLu = i;
      livreLu = { id: l.id };
    }
  }

  /** Rang, dans la vue affichée, du livre de la bibliothèque ouvert dans le lecteur (`null` : fichier
   *  hors bibliothèque, ou pas de vue : pas de livre suivant). */
  let rangLu: number | null = null;

  /** Fin de livre dans le lecteur : ouvre le livre suivant (ou précédent) de la vue affichée, comme
   *  `next_book` d'egui. Les groupes sont transparents (la suite passe d'un groupe au suivant) ; dans
   *  une pile ouverte, la vue est la pile ; les livres manquants sont sautés ; aucun bouclage. Le
   *  voisin est cherché AVANT de terminer la séance : la relecture de la liste qui suit pourrait
   *  changer l'ordre (tri par dernière lecture). */
  async function ouvrirVoisin(arriere: boolean): Promise<'ouvert' | 'fin' | 'aucune'> {
    const lu = livreLu;
    // web:debut
    if (rangLu === null && lu && 'id' in lu && serieAccueil) return voisinDeSerie(lu.id, serieAccueil, arriere);
    // web:fin
    if (rangLu === null || !lu || !('id' in lu)) return 'aucune';
    let depart = rangLu;
    if (bib.livre(depart)?.id !== lu.id) {
      // La vue a été rechargée : le livre est cherché dans les pages gardées.
      const p = [...bib.pages.entries()].find(([, ls]) => ls.some((x) => x.id === lu.id));
      if (!p) return 'aucune';
      depart = p[0] * TAILLE_PAGE + p[1].findIndex((x) => x.id === lu.id);
    }
    const v = await trouverVoisin(bib.total, depart, arriere, async (k) => (await bib.livresDe([k]))[0]);
    if (!v) return 'fin';
    await ouvrir(v.rang, v.livre);
    return 'ouvert';
  }

  /** Zone de la liste des livres affichée (grille, tableau ou grille des piles) : cible du focus, du
   *  glisser-déposer et du clavier. `testid` : une seule de ces trois zones. */
  const SELECTEUR_LISTE = '[data-testid="grille"], [data-testid="tableau"], [data-testid="grille-piles"]';
  const zoneListe = (testid?: string) =>
    document.querySelector<HTMLElement>(testid ? `[data-testid="${testid}"]` : SELECTEUR_LISTE);

  /** Le focus peut-il être déplacé vers la zone affichée ? Oui s'il est perdu (la grille des piles
   *  ou des livres vient d'être démontée) ou déjà dans la liste ; pas si l'utilisateur est parti
   *  ailleurs (recherche, fenêtre…) pendant le chargement. */
  function focusLibre(): boolean {
    const a = document.activeElement;
    return !a || a === document.body || a === document.documentElement || !!a.closest('.liste');
  }

  /** Ouvre la pile d'une série : ses livres s'affichent en grille (Échap ou « Piles » pour revenir).
   *  Comme la version egui, le premier livre devient le livre courant et la grille prend le focus :
   *  les flèches marchent tout de suite (sans cela, la grille des piles démontée laissait le focus
   *  sur <body> et il fallait cliquer un livre avant de naviguer). */
  async function ouvrirPile(serie: string) {
    const rang = bib.piles.findIndex((p) => p.serie === serie);
    if (rang >= 0) selPiles.cliquerDroit(rang); // la pile devient courante (sélection gardée si elle en fait partie)
    memoPiles = {
      titres: selPiles.indices().map((i) => bib.piles[i]?.serie).filter((t): t is string => t !== undefined),
      courant: serie,
    };
    await changer({ serie }, true);
    if (bib.params.serie !== serie || bib.erreur) return; // autre requête entre-temps
    if (bib.total > 0 && sel.curseur < 0) sel.unique(0);
    await tick();
    if (focusLibre()) zoneListe('grille')?.focus();
  }

  /** Retour aux piles : la pile qui était ouverte reste sélectionnée, visible (GrillePiles la fait
   *  défiler) et la grille des piles reprend le focus. */
  async function fermerPile() {
    await changer({ serie: undefined }, true);
    if (bib.params.serie !== undefined) return;
    await tick();
    if (focusLibre()) zoneListe('grille-piles')?.focus();
  }

  /** Lit un fichier ou un dossier hors bibliothèque (séance en cours terminée d'abord). */
  async function ouvrirChemin(chemin: string) {
    const n = ++ouverture;
    if (livreLu && lecteur) await lecteur.terminer();
    if (n === ouverture) {
      rangLu = null;
      livreLu = { chemin };
    }
  }

  function ouvrirFichier() {
    const chemin = cheminFichier.trim();
    if (!chemin) return;
    fermerModale(dialogueFichier);
    void ouvrirChemin(chemin);
  }

  // Ctrl+O, fichier déposé ou passé en argument (lib/fenetre.ts) : cette vue porte le lecteur.
  onMount(() => enregistrerOuvreur({ ouvrirChemin, saisirChemin: () => dialogueFichier?.showModal() }));

  /** Séance de lecture terminée (rappel `onlecturefinie` du lecteur, appelé APRÈS l'enregistrement
   *  de l'avancement et la fermeture du livre côté backend, quel que soit le chemin : ✖, Échap,
   *  Ctrl+W, autre livre ouvert…). Seul point qui relit la liste (sans perdre sélection ni
   *  défilement) et le détail du livre affiché : même id, donc sans le compteur le panneau gardait
   *  l'ancien détail (recette tauri-v0.7.1, D-02 ; tauri-v0.7.2, C-06). */
  function lectureFinie() {
    void relire();
    fichesModifiees++;
    jauges.rafraichir(); // la lecture notée change les non lus / nouveaux des listes
  }

  /** Lecteur fermé (après `lectureFinie`) : on le retire et on rend le focus à la liste. */
  async function lecteurFerme() {
    ouverture++;
    livreLu = null;
    await tick();
    zoneListe()?.focus();
    // web:debut
    if (accueilVisible) document.querySelector<HTMLElement>(luAccueil ? `[data-carte][data-id="${CSS.escape(luAccueil)}"]` : '[data-carte]')?.focus();
    // web:fin
  }

  /** « Relire la bibliothèque » (menu « Plus ») : recharge tout depuis la source, puis la vue et les listes. */
  async function relireTout() {
    try {
      await relireBibliotheque();
      toasts.info('Bibliothèque relue.');
      void relire();
      void listes.charger();
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  function choisirVue(v: 'grille' | 'tableau') {
    // web:debut
    if (disposition.dense) {
      disposition.choisirVueDense(v);
      return;
    }
    // web:fin
    vue = v;
  }

  // Largeur du panneau de détails : poignée à tirer (ou flèches gauche/droite au clavier).
  const borner = (l: number) =>
    Math.round(Math.min(Math.max(l, LARGEUR_MIN), Math.min(LARGEUR_MAX, Math.max(LARGEUR_MIN, window.innerWidth * 0.6))));

  /** Fenêtre redimensionnée : le panneau ne doit pas dépasser 60 % de la nouvelle largeur. */
  function rebornerDetails() {
    largeurDetails = borner(largeurDetails);
  }

  function debutRedimension(e: PointerEvent) {
    if (e.button !== 0) return;
    const poignee = e.currentTarget as HTMLElement;
    // preventDefault() (plus bas) annule la prise de focus du clic : on la fait nous-mêmes, sinon
    // le clavier de la poignée ne marche qu'après un Tab (recette tauri-v0.7.1 R-02).
    poignee.focus({ preventScroll: true });
    poignee.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const l0 = largeurDetails;
    const bouger = (m: PointerEvent) => (largeurDetails = borner(l0 + x0 - m.clientX));
    const finir = () => {
      poignee.removeEventListener('pointermove', bouger);
      poignee.removeEventListener('pointerup', finir);
      poignee.removeEventListener('pointercancel', finir);
    };
    poignee.addEventListener('pointermove', bouger);
    poignee.addEventListener('pointerup', finir);
    poignee.addEventListener('pointercancel', finir);
    e.preventDefault();
  }

  /** Écouteurs posés par attachement : un séparateur focalisable est un composant interactif
   *  (ARIA), ce que la règle a11y de Svelte ne reconnaît pas sur une `<div>`. */
  function ecouteursPoignee(el: HTMLElement) {
    const defaut = () => (largeurDetails = borner(LARGEUR_DEFAUT));
    el.addEventListener('pointerdown', debutRedimension);
    el.addEventListener('keydown', clavierPoignee);
    el.addEventListener('dblclick', defaut);
    return () => {
      el.removeEventListener('pointerdown', debutRedimension);
      el.removeEventListener('keydown', clavierPoignee);
      el.removeEventListener('dblclick', defaut);
    };
  }

  /** Clavier de la poignée (même comportement que celle de la colonne des listes, dans App) :
   *  flèches (Maj : grand pas), Début / Fin : largeur minimale / maximale. Le panneau est à droite :
   *  la flèche gauche l'élargit. */
  function clavierPoignee(e: KeyboardEvent) {
    const pas = e.shiftKey ? 64 : 16;
    if (e.key === 'ArrowLeft') largeurDetails = borner(largeurDetails + pas);
    else if (e.key === 'ArrowRight') largeurDetails = borner(largeurDetails - pas);
    else if (e.key === 'Home') largeurDetails = borner(LARGEUR_MIN);
    else if (e.key === 'End') largeurDetails = borner(LARGEUR_MAX);
    else return;
    e.preventDefault();
  }

  /** Une fenêtre de l'édition (ou une autre boîte de dialogue) est ouverte. */
  const fenetreOuverte = () => !!(infosDe || operation || renommerDe || document.querySelector('dialog[open]'));

  function clavierGlobal(e: KeyboardEvent) {
    if (livreLu) return; // le lecteur a son propre clavier
    // web:debut
    // Accueil des étagères : les livres sont dessous, seuls la recherche et « Annuler » gardent leur touche.
    if (accueilVisible && e.key !== '/' && !((e.ctrlKey || e.metaKey) && ['f', 'z'].includes(e.key.toLowerCase()))) return;
    // web:fin
    const saisieTexte = cibleDans(e, 'input, textarea, select');
    // Ctrl+I : infos de la sélection (comme ComicRack et la version egui).
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'i' && !fenetreOuverte()) {
      e.preventDefault();
      if (pilesAffichees && nbPilesSel > 0) void agirSurIds('infos', idsPiles());
      else void action('infos');
      return;
    }
    // Ctrl+Z : annuler la dernière action. Pas dans un champ de saisie (annulation de frappe du
    // navigateur), ni dans un éditeur de texte, ni avec une fenêtre ouverte.
    if ((e.ctrlKey || e.metaKey) && !e.altKey && !e.shiftKey && e.key.toLowerCase() === 'z') {
      if (saisieTexte || cibleDans(e, '[contenteditable]:not([contenteditable="false"])') || fenetreOuverte() || menu || menuScripts) return;
      e.preventDefault();
      if (historique.peutAnnuler) void historique.annuler();
      return;
    }
    // Échap : referme la pile ouverte (retour aux piles).
    if (e.key === 'Escape' && pileOuverte && !saisieTexte && !menu && !fenetreOuverte()) {
      e.preventDefault();
      void fermerPile();
      return;
    }
    // Échap : vide la sélection (ni pile ouverte, ni menu, ni fenêtre, ni saisie en cours).
    if (e.key === 'Escape' && !saisieTexte && !menu && !menuScripts && !fenetreOuverte() && (nbSel > 0 || nbPilesSel > 0)) {
      e.preventDefault();
      sel.vider();
      selPiles.vider();
      return;
    }
    // Maj+R / Maj+U : marquer la sélection lue / non lue (mêmes actions que le menu contextuel).
    if (e.shiftKey && !e.ctrlKey && !e.metaKey && !e.altKey && !saisieTexte && !menu && !menuScripts && !fenetreOuverte()
      && cibleDans(e, SELECTEUR_LISTE)) {
      const touche = e.key.toLowerCase();
      if (touche === 'r' || touche === 'u') {
        e.preventDefault();
        const id = touche === 'r' ? 'marquerLu' : 'marquerNonLu';
        // Base commune : l'avancement est propre au compte, il se note même en lecture seule.
        if (manquants.raison && !(MODE_WEB && baseCompte.commune)) { signalerErreur(manquants.raison); return; } // fiches non modifiables (lecture seule)
        if (pilesAffichees) {
          if (nbPilesSel > 0) void agirSurIds(id, idsPiles());
        } else if (sel.curseur >= 0) void action(id);
        return;
      }
    }
    // Suppr dans une liste de lecture : retirer les livres de la liste (jamais les fichiers).
    if (e.key === 'Delete' && !saisieTexte && !fenetreOuverte() && liste?.type === 'lecture'
      && cibleDans(e, SELECTEUR_LISTE)) {
      e.preventDefault();
      // Avec confirmation (v1.0.27) : le retrait de la liste s'annule ensuite par Ctrl+Z.
      if (pilesAffichees) {
        if (nbPilesSel > 0) demanderRetraitListe(idsPiles());
      } else void demanderRetraitListeSelection();
      return;
    }
    // Suppr ailleurs que dans une liste de lecture : « Retirer de la bibliothèque » (avec confirmation,
    // les fichiers ne sont jamais supprimés), comme la version egui.
    if (e.key === 'Delete' && !saisieTexte && !fenetreOuverte() && liste?.type !== 'lecture'
      && cibleDans(e, SELECTEUR_LISTE)) {
      e.preventDefault();
      if (pilesAffichees) {
        if (nbPilesSel > 0) void agirSurIds('retirerBib', idsPiles());
      } else void action('retirerBib');
      return;
    }
    if ((e.key === '/' && !saisieTexte) || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'f')) {
      e.preventDefault();
      champRecherche?.focus();
      champRecherche?.select();
      // web:debut
      disposition.champ?.focus();
      disposition.champ?.select();
      // web:fin
    }
  }

  function clavierRecherche(e: KeyboardEvent) {
    if (e.key === 'Escape') {
      recherche('');
      (e.currentTarget as HTMLElement).blur();
    } else if (e.key === 'Enter' || e.key === 'ArrowDown') {
      clearTimeout(minuterie);
      if (saisie.trim() !== bib.params.recherche) changer({ recherche: saisie.trim() });
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        zoneListe()?.focus();
      }
    }
  }

  // Page du livre courant toujours chargée (Détails), même s'il a changé de rang à une relecture.
  $effect(() => {
    const c = sel.curseur;
    void bib.total;
    untrack(() => bib.epingler(c));
  });
  const livreSelectionne = $derived(sel.curseur >= 0 ? bib.livre(sel.curseur) : undefined);
  const nbSel = $derived(sel.nombre);
  /** Résumé des piles sélectionnées pour le panneau de détails (undefined hors vue empilée). */
  const resumePiles = $derived(pilesAffichees
    ? { nbPiles: nbPilesSel, pile: nbPilesSel === 1 ? bib.piles[selPiles.curseur] : undefined }
    : undefined);

  // ───── Édition (étape 3) : menu contextuel et fenêtres ─────

  /** Version web : actions sans objet masquées (fichiers en lecture seule, explorateur du poste). */
  function entreePermise(e: EntreeMenu): boolean {
    // web:debut
    // Bibliothèque commune en lecture seule : ce qui la modifie est retiré (la raison est dans « Voir les infos »).
    if (baseCompte.refusLivres && ['retrouver', 'chercherDossier', 'retirerBib'].includes(e.id)) return false;
    if (baseCompte.refusListes && /^(ajouter|retirer|(monter|descendre)(-serie|-pile)?)$/.test(e.id)) return false;
    // web:fin
    if (e.id === 'ecritureInfos' || e.id === 'conversion' || e.id === 'renommer') return ecritureBibliotheque();
    return e.id !== 'dossier' || disponible('ouvrir_dossier_fichier');
  }

  const entreesMenu = $derived.by<EntreeMenu[]>(() => {
    const plusieurs = nbSel > 1;
    const sansFichier = !plusieurs && sel.curseur >= 0 && !!bib.livre(sel.curseur) && !bib.livre(sel.curseur)?.fichier;
    const quoi = plusieurs ? `les ${nbSel.toLocaleString('fr-FR')} livres` : 'le livre';
    const raison = listes.raison;
    const refusOrdre = refusReordonner();
    const entreesListes: EntreeMenu[] = [
      { id: 'ajouter', icone: 'plus' as const, libelle: `Ajouter ${quoi} à une liste…`, separe: true, desactive: !!raison, aide: raison },
      ...(liste?.type === 'lecture'
        ? [
            { id: 'retirer', icone: 'moins' as const, libelle: `Retirer ${quoi} de la liste`, raccourci: 'Suppr', desactive: !!raison, aide: raison ?? 'Les fichiers ne sont pas supprimés' },
            { id: 'monter', icone: 'haut' as const, libelle: 'Monter dans la liste', desactive: !!refusOrdre, aide: refusOrdre ?? undefined },
            { id: 'descendre', icone: 'bas' as const, libelle: 'Descendre dans la liste', desactive: !!refusOrdre, aide: refusOrdre ?? undefined },
            ...(bib.params.groupe !== 'aucun'
              ? [
                  { id: 'monter-serie', icone: 'haut' as const, libelle: `Monter ${bib.params.groupe === 'serie' ? 'la série' : 'le groupe'}`, desactive: !!refusOrdre, aide: refusOrdre ?? undefined },
                  { id: 'descendre-serie', icone: 'bas' as const, libelle: `Descendre ${bib.params.groupe === 'serie' ? 'la série' : 'le groupe'}`, desactive: !!refusOrdre, aide: refusOrdre ?? undefined },
                ]
              : []),
          ]
        : []),
      ...(bib.params.groupe !== 'aucun'
        ? [{ id: 'groupe', libelle: bib.params.groupe === 'serie' ? 'Sélectionner toute la série' : bib.params.groupe === 'editeur' ? 'Sélectionner tout l\'éditeur' : 'Sélectionner tout le groupe' }]
        : []),
    ];
    return [
      { id: 'lire', libelle: 'Lire', raccourci: 'Entrée', desactive: plusieurs || sansFichier,
        aide: plusieurs ? 'Un seul livre à la fois' : sansFichier ? 'Fiche sans fichier : rien à lire' : undefined },
      ...entreesLecture(),
      { id: 'infos', icone: 'modifier' as const, libelle: MODE_WEB && baseCompte.refus ? 'Voir les infos…' : plusieurs ? `Modifier les infos des ${nbSel.toLocaleString('fr-FR')} livres…` : 'Modifier les infos…', raccourci: 'Ctrl+I', separe: true },
      { id: 'ecritureInfos', libelle: plusieurs ? 'Écrire les infos dans les fichiers…' : 'Écrire les infos dans le fichier', separe: true,
        desactive: !!raisonFichiers(), aide: raisonFichiers() ?? 'Seuls les CBZ reçoivent les infos (convertir d\'abord en CBZ)' },
      { id: 'conversion', libelle: plusieurs ? 'Convertir les CBR / CB7 / CBT en CBZ…' : 'Convertir en CBZ',
        desactive: !!raisonFichiers(), aide: raisonFichiers() ?? 'Seuls les CBR, CB7 et CBT se convertissent' },
      { id: 'renommer', libelle: 'Renommer / déplacer…', desactive: !!raisonFichiers(), aide: raisonFichiers() },
      { id: 'dossier', libelle: 'Ouvrir le dossier du fichier', separe: true, desactive: plusieurs || sansFichier,
        aide: plusieurs ? 'Un seul livre à la fois' : sansFichier ? 'Fiche sans fichier : aucun dossier à ouvrir' : 'Montre le fichier dans l\'Explorateur de Windows' },
      ...entreesScriptsMenu(nbSel || (sel.curseur >= 0 ? 1 : 0)),
      ...entreesListes,
      ...entreesManquants(),
    ].filter(entreePermise);
  });

  /** Raison pour laquelle les fichiers des livres ne sont pas modifiables (D1 : bibliothèque ComicRack
   *  en lecture seule, base injoignable) : « Écrire les infos », « Convertir » et « Renommer » sont
   *  grisés avec elle. Le backend décide (`Cible::fichiers_modifiables`) et donne le texte, propre aux
   *  fichiers des livres (`raisonFichiers` de `etat_manquants`, même texte que son refus). */
  function raisonFichiers(): string | undefined {
    return manquants.raisonFichiers;
  }

  /** Entrées « livres manquants » du menu contextuel (lot L3) : désactivées si les fiches ne sont pas
   *  modifiables (lecture seule, hors ligne) ; « Retrouver » seulement pour un livre manquant. */
  function entreesManquants(): EntreeMenu[] {
    const raison = manquants.raison;
    const plusieurs = nbSel > 1;
    return [
      ...(livreSelectionne?.manquant && !plusieurs
        ? [{ id: 'retrouver', icone: 'dossier-ouvert' as const, libelle: 'Retrouver le fichier…', separe: true, desactive: !!raison, aide: raison }]
        : []),
      { id: 'chercherDossier', icone: 'recherche' as const, libelle: 'Rechercher les fichiers manquants dans un dossier…', separe: !(livreSelectionne?.manquant && !plusieurs), desactive: !!raison, aide: raison },
      { id: 'retirerBib', icone: 'corbeille' as const, libelle: plusieurs ? `Retirer les ${nbSel.toLocaleString('fr-FR')} livres de la bibliothèque…` : 'Retirer de la bibliothèque…', raccourci: liste?.type === 'lecture' ? undefined : 'Suppr',
        desactive: !!raison, aide: raison ?? 'Les fichiers ne sont pas supprimés' },
    ];
  }

  /** « Marquer comme lu » / « Marquer comme non lu » (comme ComicRack : deux entrées, sans bascule).
   *  Désactivées quand les fiches ne sont pas modifiables (ComicRack en lecture seule, hors ligne). */
  function entreesLecture(): EntreeMenu[] {
    const raison = MODE_WEB && baseCompte.commune ? undefined : manquants.raison;
    return [
      { id: 'marquerLu', icone: 'coche' as const, libelle: 'Marquer comme lu', desactive: !!raison, aideVisible: true, aide: raison ?? 'Progression à 100 %' },
      { id: 'marquerNonLu', icone: 'annuler' as const, libelle: 'Marquer comme non lu', desactive: !!raison, aideVisible: true, aide: raison ?? 'Remet la progression à zéro' },
    ];
  }

  /** Marque les livres lus ou non lus ; la vue se recharge par `bibliotheque-modifiee` (sélection gardée). */
  /** Résumé « 3 : pages inconnues ; 2 : modifié par ailleurs » des livres non modifiés, par raison. */
  function resumeIgnores(ignores: Array<{ raison: string }>): string {
    const n = new Map<string, number>();
    for (const i of ignores) n.set(i.raison, (n.get(i.raison) ?? 0) + 1);
    return [...n].map(([r, k]) => `${k.toLocaleString('fr-FR')} : ${r}`).join(' ; ');
  }
  async function marquerLus(ids: string[], lu: boolean) {
    try {
      const b = await marquerLecture(ids, lu);
      if (b.ignores.length) {
        signalerErreur(`Livres non modifiés — ${resumeIgnores(b.ignores)}`);
      } else if (b.modifies.length === 0 && b.inchanges > 0) {
        signalerInfo(lu ? 'Déjà marqué comme lu.' : 'Déjà marqué comme non lu.');
      }
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  /** Menu contextuel des piles : les actions portent sur les livres de TOUTES les piles sélectionnées. */
  const entreesPiles = $derived.by<EntreeMenu[]>(() => {
    const n = nbLivresPilesSel;
    const np = nbPilesSel;
    const f = (k: number) => k.toLocaleString('fr-FR');
    const quoi = np > 1 ? `les ${f(n)} livres de ${f(np)} piles` : n > 1 ? `les ${f(n)} livres` : 'le livre';
    const raison = listes.raison;
    const refusHaut = refusDecalerPile(true);
    const refusBas = refusDecalerPile(false);
    return [
      ...(np === 1 ? [{ id: 'ouvrir', icone: 'dossier-ouvert' as const, libelle: 'Ouvrir la pile', raccourci: 'Entrée' }] : []),
      ...entreesLecture(),
      { id: 'infos', icone: 'modifier' as const, libelle: MODE_WEB && baseCompte.refus ? 'Voir les infos…' : n > 1 ? `Modifier les infos ${quoi.replace(/^les /, 'des ')}…` : 'Modifier les infos…', raccourci: 'Ctrl+I', separe: np === 1 },
      { id: 'ecritureInfos', libelle: n > 1 ? 'Écrire les infos dans les fichiers…' : 'Écrire les infos dans le fichier', separe: true,
        desactive: !!raisonFichiers(), aide: raisonFichiers() ?? 'Seuls les CBZ reçoivent les infos (convertir d\'abord en CBZ)' },
      { id: 'conversion', libelle: n > 1 ? 'Convertir les CBR / CB7 / CBT en CBZ…' : 'Convertir en CBZ',
        desactive: !!raisonFichiers(), aide: raisonFichiers() ?? 'Seuls les CBR, CB7 et CBT se convertissent' },
      { id: 'renommer', libelle: 'Renommer / déplacer…', desactive: !!raisonFichiers(), aide: raisonFichiers() },
      ...entreesScriptsMenu(n),
      { id: 'ajouter', icone: 'plus' as const, libelle: `Ajouter ${quoi} à une liste…`, separe: true, desactive: !!raison, aide: raison },
      ...(liste?.type === 'lecture'
        ? [
            { id: 'retirer', icone: 'moins' as const, libelle: `Retirer ${quoi} de la liste`, raccourci: 'Suppr', desactive: !!raison, aide: raison ?? 'Les fichiers ne sont pas supprimés' },
            { id: 'monter-pile', icone: 'haut' as const, libelle: np > 1 ? 'Monter les piles' : 'Monter la pile', raccourci: 'Alt+↑', desactive: !!refusHaut, aide: refusHaut ?? undefined, aideVisible: true },
            { id: 'descendre-pile', icone: 'bas' as const, libelle: np > 1 ? 'Descendre les piles' : 'Descendre la pile', raccourci: 'Alt+↓', desactive: !!refusBas, aide: refusBas ?? undefined, aideVisible: true },
          ]
        : []),
    ].filter(entreePermise);
  });

  /** Action du menu des piles (`cible` : retenue à l'ouverture du menu, voir `pilesMenu`). */
  async function actionPiles(id: string, cible: { ids: string[]; serie: string | null; series: string[] }) {
    effacerMessages();
    if (id === 'ouvrir') {
      if (cible.serie !== null) void ouvrirPile(cible.serie);
    } else if (id === 'monter-pile' || id === 'descendre-pile') {
      await decalerPiles(cible.series, id === 'monter-pile');
    } else await agirSurIds(id, cible.ids);
  }

  /** Titres (séries) des piles sélectionnées, dans l'ordre de la vue. */
  const seriesPilesSel = (): string[] => selPiles.indices().flatMap((i) => (bib.piles[i] ? [bib.piles[i].serie] : []));

  /** Raison pour laquelle « Monter / Descendre la pile » est sans effet (null : possible) : pas une liste
   *  de lecture dans son ordre, aucune pile choisie, ou pile(s) déjà en tête (monter) / en queue (descendre).
   *  Plusieurs piles : le bloc des piles sélectionnées bouge d'un cran (déjà en tête : rangs 0…k-1). */
  function refusDecalerPile(haut: boolean): string | null {
    const refus = refusReordonner();
    if (refus) return refus;
    const rangs = selPiles.indices().filter((i) => i < bib.piles.length);
    const k = rangs.length;
    if (k === 0) return 'Sélectionne une pile';
    const n = bib.piles.length;
    if (haut && rangs[k - 1] < k) return k === 1 ? 'Cette pile est déjà la première de la liste' : 'Ces piles sont déjà en tête de la liste';
    if (!haut && rangs[0] >= n - k) return k === 1 ? 'Cette pile est déjà la dernière de la liste' : 'Ces piles sont déjà en queue de la liste';
    return null;
  }

  /** Décale d'un cran la pile `series[0]` ou, pour plusieurs piles, le bloc des piles sélectionnées
   *  (déposées à la frontière précédant / suivant le bloc ; une sélection dispersée est regroupée). */
  async function decalerPiles(series: string[], haut: boolean) {
    if (series.length === 0) return;
    if (series.length === 1) { await decalerPile(series[0], haut); return; }
    if (!liste) return;
    const idl = liste.id;
    const req = requete();
    const rangs = series.map((t) => bib.piles.findIndex((p) => p.serie === t)).filter((i) => i >= 0);
    if (rangs.length === 0) return;
    const insertion = haut ? Math.max(0, Math.min(...rangs) - 1) : Math.max(...rangs) + 2;
    try {
      await listes.executer('Réordonnancement de la liste', () => deplacerPilesListe(idl, req, series, insertion));
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  /** Monte ou descend la pile `serie` d'un cran dans la liste de lecture ; la pile reste sélectionnée
   *  (retrouvée par titre quand les piles sont rechargées). */
  async function decalerPile(serie: string, haut: boolean) {
    if (!liste) return;
    const idl = liste.id;
    const req = requete();
    try {
      await listes.executer('Réordonnancement de la liste', () => decalerPileListe(idl, req, serie, haut));
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  /** Alt+↑ / Alt+↓ dans la grille des piles (liste de lecture) : décale la pile courante ou le bloc des
   *  piles sélectionnées. Sans effet possible (déjà en tête / en queue) : message bref, pas une erreur. */
  function decalerPileClavier(haut: boolean) {
    if (liste?.type !== 'lecture') return;
    const refus = refusDecalerPile(haut);
    if (refus) {
      if (refusReordonner()) signalerErreur(refus);
      else signalerInfo(refus);
    } else void decalerPiles(nbPilesSel > 1 ? seriesPilesSel() : pileSelectionnee !== null ? [pileSelectionnee] : [], haut);
  }

  /** Piles déposées à la frontière `insertion` entre piles : les piles saisies au début du glisser. */
  function deplacerPiles(insertion: number) {
    if (!liste) return;
    const idl = liste.id;
    const req = requete();
    const series = pilesGlissees.map((p) => p.serie);
    if (!series.length) return;
    void (async () => {
      try {
        await listes.executer('Réordonnancement de la liste', () => deplacerPilesListe(idl, req, series, insertion));
      } catch (e) {
        signalerErreur(messageErreur(e));
      }
    })();
  }

  /** Identifiants des livres sélectionnés (pages non chargées demandées au backend). */
  async function idsSelection(): Promise<string[]> {
    if (sel.nombre === 0 && sel.curseur >= 0) sel.unique(sel.curseur);
    return (await bib.livresDe(sel.indices())).map((l) => l.id);
  }

  async function action(id: string) {
    effacerMessages();
    if (id === 'lire') {
      if (sel.curseur >= 0) ouvrir(sel.curseur);
      return;
    }
    if (id === 'groupe') {
      if (sel.curseur >= 0) void selectionnerGroupe(sel.curseur, { ctrl: false, maj: false });
      return;
    }
    if (id === 'monter-serie' || id === 'descendre-serie') {
      if (!liste || sel.curseur < 0) return;
      const idl = liste.id;
      const req = requete();
      try {
        const g = trouverGroupe(await groupesVue(req), sel.curseur);
        if (!g) return;
        const r = await listes.executer('Réordonnancement de la liste', () => decalerGroupeListe(idl, req, g.titre, id === 'monter-serie'));
        if (r) await selectionnerGroupes([g.titre]);
      } catch (e) {
        signalerErreur(messageErreur(e));
      }
      return;
    }
    let ids: string[];
    try {
      ids = await idsSelection();
    } catch (e) {
      signalerErreur(messageErreur(e));
      return;
    }
    if (ids.length === 0) return;
    if (id === 'monter' || id === 'descendre') {
      if (!liste) return;
      const idl = liste.id;
      const ind = sel.indices();
      const r = await listes.executer('Réordonnancement de la liste', () => decalerLivresListe(idl, ids, id === 'monter'));
      if (r?.info && ind.length) {
        const pas = id === 'monter' ? -1 : 1;
        sel.plage(ind[0] + pas, ind[ind.length - 1] + pas, false);
      }
      return;
    }
    await agirSurIds(id, ids);
  }

  /** Retrait de la liste de lecture demandé par Suppr : boîte de confirmation (les livres restent dans la bibliothèque). */
  let retraitListe = $state<{ ids: string[]; idListe: string; nom: string } | null>(null);

  function demanderRetraitListe(ids: string[]) {
    if (!liste || ids.length === 0) return;
    const raison = MODE_WEB && baseCompte.refusListes ? baseCompte.refusListes : manquants.raison;
    if (raison) { signalerErreur(raison); return; } // fiches non modifiables : même refus que le menu
    retraitListe = { ids: [...ids], idListe: liste.id, nom: liste.nom };
  }

  async function demanderRetraitListeSelection() {
    effacerMessages();
    try {
      demanderRetraitListe(await idsSelection());
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  async function confirmerRetraitListe() {
    const r = retraitListe;
    if (!r) return;
    retraitListe = null;
    const res = await listes.executer('Retrait de la liste', () => retirerLivresListe(r.idListe, r.ids));
    if (res) {
      sel.vider();
      selPiles.vider();
      void historique.rafraichir();
    }
  }

  /** Action du menu sur des livres connus par leur identifiant (sélection ou pile entière). */
  async function agirSurIds(id: string, ids: string[]) {
    if (id === 'ajouter') {
      ajoutDe = ids;
      choixAjout = listes.listeProposee();
      nomNouvelle = 'Nouvelle liste de lecture';
      return;
    }
    if (id === 'retirer') {
      if (!liste) return;
      const idl = liste.id;
      const r = await listes.executer('Retrait de la liste', () => retirerLivresListe(idl, ids));
      if (r) {
        sel.vider();
        selPiles.vider();
      }
      return;
    }
    if (id === 'retrouver') {
      const l = livreSelectionne;
      if (l) manquants.demanderRetrouver(l.id, [l.serie, l.numero ? `#${l.numero}` : '', l.titre].filter(Boolean).join(' '));
      return;
    }
    if (id === 'chercherDossier') {
      // Sélection : ses livres manquants (un seul livre : celui-là) ; sinon (vue des manquants) tous.
      manquants.demanderDossier(liste?.id === ID_MANQUANTS && nbSel === 0 ? [] : ids);
      return;
    }
    if (id === 'retirerBib') {
      if (MODE_WEB && baseCompte.refusLivres) { signalerErreur(baseCompte.refusLivres); return; }
      void manquants.demanderRetrait(ids);
      return;
    }
    if (id === 'marquerLu' || id === 'marquerNonLu') {
      await marquerLus(ids, id === 'marquerLu');
      return;
    }
    if (id === 'scripts-gerer') {
      scripts.ouvrirGestion();
      return;
    }
    if (lancerCommande(id, ids)) return;
    if (id === 'infos') {
      infosDe = ids;
      infosCourant = null;
      if (ids.length === 1 && !pilesAffichees && bib.livre(sel.curseur)?.id === ids[0]) void suivreInfos(ids[0], sel.curseur);
    }
    else if (id === 'conversion' || id === 'ecritureInfos') operation = { type: id, ids };
    else if (id === 'renommer') renommerDe = ids;
    else if (id === 'dossier') {
      try {
        await ouvrirDossierFichier(ids[0]);
      } catch (e) {
        signalerErreur(`Ouvrir le dossier : ${messageErreur(e)}`);
      }
    }
  }

  /** Bandeau de la vue des manquants, « Retirer… » : la sélection, à défaut tous les livres affichés. */
  async function retirerTousManquants() {
    try {
      const ids = nbSel > 0 ? await idsSelection()
        : (await bib.livresDe(Array.from({ length: bib.total }, (_, k) => k))).map((l) => l.id);
      if (ids.length) void manquants.demanderRetrait(ids);
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  /** « Infos du livre » d'un seul livre : livre affiché et ses voisins dans la vue AU MOMENT où il y
   *  est devenu courant. Précédent / Suivant vont à ces livres-là, retrouvés par identifiant : une
   *  fiche enregistrée qui déplace le livre (série changée, vue triée par série) ne fait plus sauter
   *  un livre, et la fenêtre et la sélection de la vue restent sur le même livre (relecture B1). */
  let infosCourant = $state<{ id: string; prec: string | null; suiv: string | null } | null>(null);

  async function suivreInfos(id: string, i: number) {
    const [p, s] = await Promise.all([
      i > 0 ? bib.livresDe([i - 1]) : Promise.resolve([]),
      i + 1 < bib.total ? bib.livresDe([i + 1]) : Promise.resolve([]),
    ]);
    infosCourant = { id, prec: p[0]?.id ?? null, suiv: s[0]?.id ?? null };
  }

  /** Rang actuel d'un livre dans la vue (pages chargées, sinon backend), null s'il n'y est plus. */
  async function rangDe(id: string): Promise<number | null> {
    const i = bib.indexDansPages([id]).get(id);
    if (i !== undefined) return i;
    const [r] = await rangsVue(requete(), [id]);
    return typeof r === 'number' ? r : null;
  }

  /** Précédent / Suivant de « Infos du livre » : la sélection suit, comme dans ComicRack. */
  async function voisin(pas: -1 | 1): Promise<string | null> {
    await relectureEnCours; // vue relue après l'enregistrement de la fiche : rangs à jour
    const c = infosCourant;
    let cible = c ? (pas < 0 ? c.prec : c.suiv) : null;
    let i = cible ? await rangDe(cible) : null;
    if (i === null) {
      // Voisin sorti de la vue (ou inconnu) : rang du livre affiché ± 1.
      const base = c ? await rangDe(c.id) : sel.curseur;
      if (base === null || base < 0) return null;
      i = base + pas;
      if (i < 0 || i >= bib.total) return null;
      const [l] = await bib.livresDe([i]);
      if (!l) return null;
      cible = l.id;
    }
    if (!cible) return null;
    sel.unique(i);
    document.querySelector(`[data-index="${i}"]`)?.scrollIntoView({ block: 'nearest' });
    await suivreInfos(cible, i);
    return cible;
  }
  const avoisin = (pas: -1 | 1) =>
    infosCourant
      ? !!(pas < 0 ? infosCourant.prec : infosCourant.suiv)
      : sel.curseur >= 0 && sel.curseur + pas >= 0 && sel.curseur + pas < bib.total;

  // ───── Listes (étape 5) : glisser-déposer, en-têtes de groupe, ajout à une liste ─────

  /** Réordonner dans la vue : seulement une liste de lecture triée dans l'ordre de la liste, croissant. */
  function refusReordonner(): string | null {
    if (!liste || liste.type !== 'lecture') return DEPOSER_SUR_LECTURE;
    // Lecture seule d'abord : inutile de proposer de trier quand rien ne peut s'écrire.
    if (listes.raison) return listes.raison;
    if (bib.params.tri !== 'ordre' || bib.params.sensTri !== 'asc') return TRIER_POUR_REORDONNER;
    return null;
  }

  /** Requête de la vue affichée : le backend refait la même vue pour traduire rangs et groupes. */
  const requete = (): RequeteLivres => ({ ...bib.params, debut: 0, nombre: TAILLE_PAGE });

  /** Groupes de la vue (`groupes_vue`) avec le premier et le dernier index de chacun. */
  type GroupeIndexe = { titre: string; rang: number; debut: number; fin: number };
  function indexer(g: Array<{ titre: string; nombre: number }>): GroupeIndexe[] {
    let debut = 0;
    return g.map((x, rang) => {
      const r = { titre: x.titre, rang, debut, fin: debut + x.nombre - 1 };
      debut += x.nombre;
      return r;
    });
  }
  const trouverGroupe = (g: Array<{ titre: string; nombre: number }>, i: number) => indexer(g).find((x) => i >= x.debut && i <= x.fin);
  /** Groupes connus pendant un glisser de séries entières. */
  let groupesGlisser: GroupeIndexe[] | null = null;

  /** Sélectionne les groupes nommés (après un déplacement de séries). */
  async function selectionnerGroupes(titres: string[]) {
    const g = indexer(await groupesVue(requete())).filter((x) => titres.includes(x.titre));
    g.forEach((x, k) => sel.plage(x.debut, x.fin, k > 0));
  }

  /** Dernière sélection d'en-tête de série en cours : le glisser l'attend avant de démarrer (L-08). */
  let selectionGroupeEnCours: Promise<void> = Promise.resolve();
  function cliquerGroupe(i: number, m: Modificateurs) {
    selectionGroupeEnCours = selectionnerGroupe(i, m);
  }

  /** Sélectionne tout le groupe (série) qui contient `i` (Ctrl ou Maj : ajouté à la sélection). */
  async function selectionnerGroupe(i: number, m: Modificateurs) {
    try {
      const [a, b] = await bib.bornesGroupe(i);
      sel.plage(a, b, m.ctrl || m.maj);
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  async function ajouterA(idListe: string, indices: number[]) {
    try {
      await ajouterIdsA(idListe, (await bib.livresDe(indices)).map((l) => l.id));
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }

  async function ajouterIdsA(idListe: string, ids: string[]) {
    if (await listes.executer('Ajout à la liste', () => ajouterLivresListe(idListe, ids))) listes.derniereAjout = idListe;
  }

  /** Glisser dans la vue : les livres `indices` vont au rang d'insertion `avant` (le backend calcule
   *  le repère et la position dans la liste). */
  function deplacer(indices: number[], avant: number) {
    if (!liste) return;
    const idl = liste.id;
    const req = requete();
    void (async () => {
      try {
        const ids = (await bib.livresDe(indices)).map((x) => x.id);
        const r = await listes.executer('Réordonnancement de la liste', () => deplacerLivresListe(idl, ids, req, avant));
        if (!r) return;
        // Les livres déplacés restent sélectionnés, à leur nouvelle place.
        const debut = avant - indices.filter((k) => k < avant).length;
        sel.plage(debut, debut + indices.length - 1, false);
      } catch (e) {
        signalerErreur(messageErreur(e));
      }
    })();
  }

  /** Séries entières déposées à la frontière `insertion` : les groupes entièrement sélectionnés. */
  function deplacerGroupes(insertion: number) {
    if (!liste || !groupesGlisser) return;
    const idl = liste.id;
    const req = requete();
    const titres = groupesGlisser.filter((g) => {
      for (let i = g.debut; i <= g.fin; i++) if (!sel.contient(i)) return false;
      return true;
    }).map((g) => g.titre);
    if (!titres.length) return;
    void (async () => {
      const r = await listes.executer('Réordonnancement de la liste', () => deplacerGroupesListe(idl, req, titres, insertion));
      if (r) await selectionnerGroupes(titres).catch(() => {});
    })();
  }

  const glisser = new GlisserLivres({
    debut: (groupes) => {
      listes.viderDepots();
      groupesGlisser = null;
      if (groupes) {
        void groupesVue(requete()).then((g) => {
          groupesGlisser = indexer(g);
          glisser.recalculer();
        }, (e) => signalerErreur(messageErreur(e)));
      }
    },
    groupeDe: (i) => groupesGlisser?.find((g) => i >= g.debut && i <= g.fin) ?? null,
    deplacerGroupes,
    // Dépôt dans le vide après le dernier livre : fin de liste.
    dernier: () => bib.total - 1,
    contient: (i) => sel.contient(i),
    choisir: (i) => sel.unique(i),
    selectionPrete: () => selectionGroupeEnCours,
    motGroupe: () => (bib.params.groupe === 'serie' ? 'série' : 'groupe'),
    indices: () => sel.indices(),
    series: (ind) => {
      if (bib.params.groupe === 'aucun') return 0;
      return new Set(ind.map((i) => bib.livre(i)).filter((l) => !!l).map((l) => bib.nomGroupe(l!))).size;
    },
    surListe: (id) => ({ refus: listes.depot(id), nom: listes.noeud(id)?.nom ?? '' }),
    refusReordonner,
    horizontal: () => vue === 'grille',
    zone: () => zoneListe(),
    ajouter: (idListe, indices) => void ajouterA(idListe, indices),
    deplacer,
  });
  /** Piles figées au début du glisser (voir `debut`). */
  let pilesGlissees: Pile[] = [];
  // Glisser une pile : vers une liste du panneau, tous ses livres sont ajoutés ; entre deux piles
  // (liste de lecture triée dans l'ordre de la liste), les piles sélectionnées sont réordonnées.
  const glisserPile = new GlisserLivres({
    cellule: 'pile',
    debut: () => {
      listes.viderDepots();
      // Les piles glissées sont figées ici : si bib.piles est remplacé pendant le geste (fin de scan…),
      // le dépôt ne doit pas relire des rangs périmés.
      pilesGlissees = selPiles.indices().flatMap((i) => (bib.piles[i] ? [bib.piles[i]] : []));
    },
    // Chaque pile est un groupe d'un seul élément.
    groupeDe: (i) => ({ rang: i, debut: i, fin: i }),
    deplacerGroupes: deplacerPiles,
    // Dépôt dans le vide après la dernière pile (à sa droite ou sous la dernière rangée) : fin de liste.
    dernier: () => bib.piles.length - 1,
    // Glisser une pile de la sélection : toutes les piles sélectionnées partent ; hors sélection :
    // seulement celle-là.
    contient: (i) => selPiles.contient(i),
    choisir: (i) => selPiles.unique(i),
    selectionPrete: () => Promise.resolve(),
    indices: () => selPiles.indices(),
    nombreLivres: (ind) => ind.reduce((n, i) => n + (bib.piles[i]?.nbLivres ?? 0), 0),
    series: (ind) => ind.length,
    surListe: (id) => ({ refus: listes.depot(id), nom: listes.noeud(id)?.nom ?? '' }),
    refusReordonner: () => (liste?.type === 'lecture' ? refusReordonner() : 'Dépose la pile sur une liste de lecture, dans le panneau des listes.'),
    horizontal: () => true,
    zone: () => zoneListe('grille-piles'),
    ajouter: (idListe) => void ajouterIdsA(idListe, pilesGlissees.flatMap((p) => p.ids)),
    deplacer: () => {},
  });
  $effect(() => {
    listes.survolDepot = glisserPile.actif ? glisserPile.survol : glisser.survol;
  });
  // Réponse de depot_livres_possible arrivée pendant le glisser : badge et mise en évidence à jour.
  $effect(() => {
    void listes.depots.size;
    untrack(() => {
      glisser.recalculer();
      glisserPile.recalculer();
    });
  });

  // Fenêtre « Ajouter à une liste ».
  let ajoutDe = $state<string[] | null>(null);
  let choixAjout = $state('');
  // Dernière liste de lecture affichée : proposée par « Ajouter à une liste… » depuis la Bibliothèque.
  $effect(() => {
    const c = listes.courante;
    if (c && listes.noeud(c)?.type === 'lecture') listes.derniereOuverte = c;
  });
  let nomNouvelle = $state('');
  async function validerAjout() {
    const ids = ajoutDe;
    if (!ids) return;
    ajoutDe = null;
    if (choixAjout === '+') {
      const nom = nomNouvelle.trim();
      if (!nom) return;
      await listes.executer('Création de la liste', () => creerListe({ type: 'lecture', nom, livres: ids }));
    } else if (choixAjout) {
      const idl = choixAjout;
      listes.derniereAjout = idl;
      await listes.executer('Ajout à la liste', () => ajouterLivresListe(idl, ids));
    }
  }

  // ───── Téléphone et tablette (version web) ─────

  // web:debut
  /** Fiche du livre courant ouverte (plein écran, ou panneau de la tablette). */
  let ficheOuverte = $state(false);
  /** Sélection multiple au doigt : chaque toucher ajoute ou retire. */
  let modeSelection = $state(false);
  const compteMobile = $derived(
    bib.listeChargee !== (liste?.id ?? undefined) ? 'Chargement…'
      : `${pilesAffichees ? `${bib.piles.length.toLocaleString('fr-FR')} pile${bib.piles.length > 1 ? 's' : ''}, ` : ''}${bib.total.toLocaleString('fr-FR')} livre${bib.total > 1 ? 's' : ''}${restreinte ? ' (filtré)' : ''}`,
  );

  function basculerSelection(active: boolean) {
    modeSelection = active;
    sel.vider();
    selPiles.vider();
  }

  /** Un doigt posé sur un livre ouvre sa fiche, sur une pile l'ouvre ; en sélection, il choisit. */
  function toucher(e: MouseEvent) {
    const cellule = cibleDans(e, '[data-index], [data-pile]', false) ? elementCible(e, false)!.closest<HTMLElement>('[data-index], [data-pile]')! : null;
    if (!cellule) return;
    e.stopPropagation(); // le clic de l'ordinateur ne ferait que sélectionner
    const pile = cellule.dataset.pile !== undefined;
    const i = Number(cellule.dataset.pile ?? cellule.dataset.index);
    if (modeSelection) (pile ? selPiles : sel).cliquer(i, { ctrl: true, maj: false });
    else if (pile) void ouvrirPile(bib.piles[i].serie);
    else {
      sel.unique(i);
      ficheOuverte = true;
    }
  }

  /** Menu de l'appui long : celui du clic droit, avec l'entrée dans la sélection multiple. */
  const avecSelection = (entrees: EntreeMenu[]): EntreeMenu[] =>
    modeSelection ? entrees : [{ id: 'selection-multiple', icone: 'coche', libelle: 'Sélectionner plusieurs livres' }, ...entrees];
  // web:fin
  if (import.meta.env.MODE === 'web') {
    $effect(() => {
      const zone = ecran.mobile ? document.querySelector<HTMLElement>('.vue > .corps') : null;
      zone?.addEventListener('click', toucher, true);
      return () => zone?.removeEventListener('click', toucher, true);
    });
    // Autre liste, pile ouverte ou refermée : les rangs choisis n'existent plus.
    $effect(() => {
      void bib.params.liste;
      void bib.params.serie;
      void enPiles;
      untrack(() => (modeSelection = false));
    });
    $effect(() => {
      if (ecran.mobile && modeSelection) return untrack(() => retenirRetour(() => basculerSelection(false)));
    });
  }

  // ───── Dispositions « étagères » et « tableau dense » (version web, ordinateur) ─────

  // web:debut
  /** L'accueil couvre les livres, qui restent en place dessous (liste, recherche, sélection, défilement).
   *  Bibliothèque vide : le message habituel, avec ses boutons, est plus utile. */
  const accueilVisible = $derived(disposition.etageres && disposition.accueil
    && !(bib.version > 0 && bib.total === 0 && !restreinte && !liste && bib.params.serie === undefined));
  $effect(() => {
    const inerte = accueilVisible;
    const zones = document.querySelectorAll<HTMLElement>('.vue > :is(.outils, .filtres, .corps)');
    zones.forEach((z) => (z.inert = inerte));
  });

  function montrer(quoi: 'livres' | 'series') {
    if (quoi === 'livres') empiler = false;
    else {
      vue = 'grille';
      empiler = true;
      if (bib.params.serie !== undefined) void fermerPile();
    }
  }
  disposition.vue = {
    get saisie() { return saisie; },
    rechercher: recherche,
    valider(versLivres) {
      clearTimeout(minuterie);
      if (saisie.trim() !== bib.params.recherche) void changer({ recherche: saisie.trim() });
      if (versLivres) zoneListe()?.focus();
    },
    get series() { return enPiles; },
    montrer,
    get surListe() { return !!liste; },
    get occupee() { return restreinte || !!liste || bib.params.serie !== undefined || nbSel > 0 || nbPilesSel > 0; },
    ouvrirChemin: (chemin) => void ouvrirChemin(chemin),
  };
  onMount(() => () => { disposition.vue = null; });

  /** De l'accueil à la bibliothèque entière (la liste gardée dessous est quittée). */
  async function quitterAccueil(quoi: 'livres' | 'series') {
    listes.surSelection(null);
    await tick();
    montrer(quoi);
    await tick();
  }
  async function toutVoir(quoi: 'en_cours' | 'ajout' | 'series') {
    await quitterAccueil(quoi === 'series' ? 'series' : 'livres');
    if (quoi !== 'series') void changer(quoi === 'ajout' ? { tri: 'ajout', sensTri: 'desc', filtre: undefined } : { filtre: 'en_cours' });
    zoneListe()?.focus();
  }
  async function voirSerie(titre: string) {
    await quitterAccueil('series');
    await ouvrirPile(titre);
  }

  /** Livre ouvert depuis l'accueil, et sa série : elle tient lieu de vue pour le livre suivant. */
  let luAccueil = '';
  let serieAccueil: string | null = null;
  async function lireDepuisAccueil(l: LivreResume) {
    if (!l.fichier) return signalerSansFichier();
    effacerMessages();
    const n = ++ouverture;
    if (!(await manquants.peutOuvrir(l.id)) || n !== ouverture) return;
    if (livreLu && lecteur) await lecteur.terminer();
    if (n !== ouverture) return;
    rangLu = null;
    luAccueil = l.id;
    serieAccueil = l.serie ?? null;
    livreLu = { id: l.id };
  }
  async function voisinDeSerie(id: string, serie: string, arriere: boolean): Promise<'ouvert' | 'fin' | 'aucune'> {
    const r = await listerLivres({ tri: 'serie', sensTri: 'asc', groupe: 'aucun', serie, debut: 0, nombre: TAILLE_PAGE });
    const k = r.livres.findIndex((l) => l.id === id);
    if (k < 0) return 'aucune';
    const v = await trouverVoisin(r.livres.length, k, arriere, async (i) => r.livres[i]);
    if (!v) return 'fin';
    await lireDepuisAccueil(v.livre);
    return 'ouvert';
  }

  let menuAccueil = $state.raw<{ x: number; y: number; cible: CibleAccueil } | null>(null);
  /** Livres visés, gardés hors de l'état : le menu se ferme avant d'appeler l'action. */
  let viseAccueil: CibleAccueil | null = null;
  function ouvrirMenuAccueil(cible: CibleAccueil, x: number, y: number) {
    viseAccueil = cible;
    menuAccueil = { x, y, cible };
    if (scriptsActifs()) void scripts.charger();
    void manquants.rafraichir();
  }
  const nombreVise = (c: CibleAccueil) => ('serie' in c ? c.nombre : c.livres.length);
  const entreesAccueil = $derived.by<EntreeMenu[]>(() => {
    const c = menuAccueil?.cible;
    if (!c) return [];
    const raison = listes.raison;
    const n = nombreVise(c);
    const nb = n.toLocaleString('fr-FR');
    const l = 'livres' in c && n === 1 ? c.livres[0] : null;
    const refus = manquants.raison;
    return [
      ...('serie' in c ? [{ id: 'voir-serie', icone: 'dossier-ouvert' as const, libelle: 'Ouvrir la série' }]
        : [{ id: 'lire', libelle: 'Lire', desactive: !l?.fichier, aide: !l ? 'Un seul livre à la fois' : l.fichier ? undefined : 'Fiche sans fichier : rien à lire' },
          ...(l?.serie ? [{ id: 'voir-serie', icone: 'bibliotheque' as const, libelle: 'Voir la série' }] : [])]),
      ...entreesLecture(),
      { id: 'infos', icone: 'modifier' as const, libelle: baseCompte.refus ? 'Voir les infos…' : n > 1 ? `Modifier les infos des ${nb} livres…` : 'Modifier les infos…', raccourci: 'Ctrl+I', separe: true },
      ...entreesScriptsMenu(n),
      { id: 'ajouter', icone: 'plus' as const, libelle: `Ajouter ${n > 1 ? `les ${nb} livres` : 'le livre'} à une liste…`, separe: true, desactive: !!raison, aide: raison },
      ...(l?.manquant ? [{ id: 'retrouver', icone: 'dossier-ouvert' as const, libelle: 'Retrouver le fichier…', separe: true, desactive: !!refus, aide: refus }] : []),
      { id: 'retirerBib', icone: 'corbeille' as const, libelle: n > 1 ? `Retirer les ${nb} livres de la bibliothèque…` : 'Retirer de la bibliothèque…', raccourci: 'Suppr', separe: !l?.manquant,
        desactive: !!refus, aide: refus ?? 'Les fichiers ne sont pas supprimés' },
    ].filter(entreePermise);
  });
  /** Identifiants visés ; ceux d'une série sont demandés au serveur. */
  async function idsVises(c: CibleAccueil): Promise<string[]> {
    if ('livres' in c) return c.livres.map((l) => l.id);
    const ids: string[] = [];
    for (let total = 1; ids.length < total;) {
      const r = await listerLivres({ tri: 'serie', sensTri: 'asc', groupe: 'aucun', serie: c.serie, debut: ids.length, nombre: TAILLE_PAGE });
      if (!r.livres.length) break;
      ids.push(...r.livres.map((l) => l.id));
      total = r.total;
    }
    return ids;
  }
  async function actionAccueil(id: string, c: CibleAccueil | null = viseAccueil) {
    if (!c) return;
    viseAccueil = c;
    const l = 'livres' in c ? c.livres[0] : null;
    if (id === 'lire') return l ? void lireDepuisAccueil(l) : undefined;
    if (id === 'voir-serie') return void voirSerie('serie' in c ? c.serie : l!.serie!);
    if (id === 'retrouver') return manquants.demanderRetrouver(l!.id, [l!.serie, l!.numero ? `#${l!.numero}` : '', l!.titre].filter(Boolean).join(' '));
    effacerMessages();
    // Raccourcis Maj+R et Maj+U : même refus que dans la grille. L'avancement d'une base commune est propre au compte.
    if ((id === 'marquerLu' || id === 'marquerNonLu') && manquants.raison && !baseCompte.commune) return signalerErreur(manquants.raison);
    try {
      const ids = await idsVises(c);
      if (!ids.length) return;
      await agirSurIds(id, ids);
      if (id === 'infos' && ids.length === 1) infosCourant = { id: ids[0], prec: null, suiv: null }; // pas de vue, donc pas de voisin
    } catch (e) {
      signalerErreur(messageErreur(e));
    }
  }
  /** Fenêtre ouverte depuis l'accueil puis fermée : retour sur la carte visée (la grille, dessous, est inerte). */
  function focusAccueil() {
    const c = viseAccueil;
    const attr = !c ? '' : 'serie' in c ? `[data-serie="${CSS.escape(c.serie)}"]` : `[data-id="${CSS.escape(c.livres[0]?.id ?? '')}"]`;
    (document.querySelector<HTMLElement>(`.accueil [data-carte]${attr}`) ?? document.querySelector<HTMLElement>('.accueil [data-carte]'))?.focus();
  }

  /** Glisser des cartes de l'accueil vers une liste du panneau (il n'y a pas d'ordre à changer ici). */
  let glisse: CibleAccueil | null = null;
  const glisserAccueil = new GlisserLivres({
    debut: () => listes.viderDepots(),
    contient: () => true,
    choisir: () => {},
    indices: () => [0],
    nombreLivres: () => (glisse ? nombreVise(glisse) : 0),
    series: () => (glisse && 'serie' in glisse ? 1 : 0),
    selectionPrete: () => Promise.resolve(),
    surListe: (id) => ({ refus: listes.depot(id), nom: listes.noeud(id)?.nom ?? '' }),
    refusReordonner: () => 'Déposez sur une liste de lecture, dans le panneau des listes.',
    groupeDe: () => null,
    horizontal: () => true,
    zone: () => document.querySelector<HTMLElement>('.accueil .etageres'),
    ajouter: (idListe) => {
      if (glisse) void idsVises(glisse).then((ids) => ajouterIdsA(idListe, ids), (e) => signalerErreur(messageErreur(e)));
    },
    deplacer: () => {},
    deplacerGroupes: () => {},
  });
  function appuiAccueil(e: PointerEvent, cible: CibleAccueil) {
    if (e.pointerType === 'touch') return; // le doigt fait défiler
    glisse = cible;
    glisserAccueil.appui(e, 0);
  }
  onMount(() => () => glisserAccueil.detruire());
  $effect(() => {
    listes.survolDepot = glisserAccueil.survol;
  });
  $effect(() => {
    void listes.depots.size;
    untrack(() => glisserAccueil.recalculer());
  });
  // web:fin

  const iconeTitre = $derived<NomIcone | null>(liste ? (liste.id === ID_MANQUANTS ? 'avertissement' : iconeListe(liste)) : null);

  async function fenetreFermee() {
    infosDe = null;
    infosCourant = null;
    operation = null;
    renommerDe = null;
    await tick();
    zoneListe()?.focus();
    // web:debut
    if (accueilVisible) focusAccueil();
    // web:fin
  }
</script>

<svelte:window onkeydown={clavierGlobal} onresize={rebornerDetails} />

<div class="vue">
  <!-- web:debut -->
  {#if ecran.mobile}
    <EnteteBibliotheque titre={liste?.nom ?? 'Bibliothèque'} compte={compteMobile} {saisie} onrecherche={recherche}
      onvalider={() => { clearTimeout(minuterie); if (saisie.trim() !== bib.params.recherche) void changer({ recherche: saisie.trim() }); }}
      selection={modeSelection} nombre={pilesAffichees ? nbPilesSel : nbSel} onselection={basculerSelection}
      ontout={() => (pilesAffichees ? selPiles.tout(bib.piles.length) : sel.tout(bib.total))} onactions={(x, y) => ouvrirMenu(x, y, pilesAffichees)}
      reglages={{
        filtre: bib.params.filtre, filtres, onfiltre: choisirFiltre,
        tri: bib.params.tri, tris: liste?.type === 'lecture' ? [{ id: 'ordre', titre: 'Ordre de la liste' }, ...tris] : tris,
        croissant: bib.params.sensTri === 'asc', ontri: (tri) => void changer({ tri }),
        onsens: () => void changer({ sensTri: bib.params.sensTri === 'asc' ? 'desc' : 'asc' }),
        groupe: bib.params.groupe ?? 'aucun', groupes, ongroupe: (groupe) => void changer({ groupe }),
        empiler: enPiles, onempiler: (v) => { if (v) vue = 'grille'; empiler = v; }, vue, onvue: choisirVue,
      }}>
      {#snippet plus()}
        <MenuPlus
          onouvrirfichier={() => void demanderOuvertureFichier()}
          onouvrirrecent={ouvrirChemin}
          onscan={mode !== 'comicrack' && !(MODE_WEB && (partages.aucun || !baseCompte.analyse)) ? () => void lancerScanDossiers() : undefined}
          scanEnCours={scan.enCours}
          onrelire={() => void relireTout()}
        />
      {/snippet}
    </EnteteBibliotheque>
  {/if}
  <!-- web:fin -->
  <!-- web:debut -->
  {#if accueilVisible}
    <AccueilEtageres version={rafraichir + fichesModifiees + historique.annulations} {largeurDetails}
      poignee={{ attacher: ecouteursPoignee, min: LARGEUR_MIN, max: LARGEUR_MAX }} onlire={(l) => void lireDepuisAccueil(l)} onaction={(id, c) => void actionAccueil(id, c)}
      onmenu={ouvrirMenuAccueil} onappui={appuiAccueil} onserie={(t) => void voirSerie(t)} ontout={(q) => void toutVoir(q)} />
  {/if}
  <!-- web:fin -->
  <header class="outils" role="toolbar" aria-label="Outils de la bibliothèque">
    <!-- web:debut -->{#if disposition.dense && !liste}<h1 class="titre-liste">Bibliothèque</h1>{/if}<!-- web:fin -->
    {#if liste}<h1 class="titre-liste" title={liste.description || liste.nom} data-testid="titre-liste">{#if iconeTitre}<Icone nom={iconeTitre} /> {/if}{liste.nom}</h1>
      <BoutonsRapport type="copier" requete={{ ...bib.params, debut: 0, nombre: 0 }} titre={liste.nom} />{/if}
    <!-- web:debut -->{#if disposition.dense}<span class="compte-dense" data-testid="compte-dense">{compteMobile}</span>{/if}<!-- web:fin -->
    <input
      bind:this={champRecherche}
      class="recherche"
      type="search"
      placeholder="Rechercher…"
      title="Rechercher dans la série, le titre, les auteurs, le résumé… (raccourci : /  ou  Ctrl+F)"
      aria-label="Rechercher dans la bibliothèque"
      value={saisie}
      oninput={(e) => recherche(e.currentTarget.value)}
      onkeydown={clavierRecherche}
      data-testid="recherche"
    />
    <label class="outil">Tri
      <select value={bib.params.tri} onchange={(e) => changer({ tri: e.currentTarget.value as ClefTri })} data-testid="tri">
        {#if liste?.type === 'lecture'}<option value="ordre"># Ordre de la liste</option>{/if}
        {#each tris as t (t.id)}<option value={t.id}>{t.titre}</option>{/each}
      </select>
    </label>
    <button
      onclick={() => changer({ sensTri: bib.params.sensTri === 'asc' ? 'desc' : 'asc' })}
      aria-label={bib.params.sensTri === 'asc' ? 'Tri croissant (cliquer pour décroissant)' : 'Tri décroissant (cliquer pour croissant)'}
      title="Sens du tri"
    ><Icone nom={bib.params.sensTri === 'asc' ? 'triangle-haut' : 'triangle-bas'} /></button>
    <label class="outil">Groupe
      <select value={bib.params.groupe} onchange={(e) => changer({ groupe: e.currentTarget.value as Groupe })} data-testid="groupe">
        {#each groupes as g (g.id)}<option value={g.id}>{g.titre}</option>{/each}
      </select>
    </label>
    {#if vue === 'grille'}
      <button
        aria-pressed={empiler}
        class:actif={empiler}
        onclick={() => (empiler = !empiler)}
        title="Une pile par série : un clic la sélectionne, un double-clic (ou Entrée) l'ouvre"
        data-testid="empiler"
      ><Icone nom="bibliotheque" /> Empiler par série</button>
    {/if}
    <span class="espace"></span>
    {#if vue === 'grille'}
      <label class="outil">Taille
        <input type="range" min="100" max="260" step="10" bind:value={zoom} aria-label="Taille des couvertures" />
      </label>
    {/if}
    <div class="groupe-boutons" role="group" aria-label="Type de vue">
      <button aria-pressed={vue === 'grille'} class:actif={vue === 'grille'} onclick={() => choisirVue('grille')} title="Grille de couvertures"><Icone nom="grille" /> Grille</button>
      <button aria-pressed={vue === 'tableau'} class:actif={vue === 'tableau'} onclick={() => choisirVue('tableau')} title="Tableau"><Icone nom="tableau" /> Tableau</button>
    </div>
    <button
      onclick={() => void historique.annuler()}
      disabled={!historique.peutAnnuler}
      title={historique.infobulle}
      aria-label={historique.infobulle}
      data-testid="annuler"
    ><Icone nom="annuler" /> Annuler</button>
    <button
      aria-pressed={details}
      class:actif={details}
      onclick={() => (details = !details)}
      title="Afficher ou masquer le panneau de détails"
    >Détails</button>
    <MenuPlus
      onouvrirfichier={() => void demanderOuvertureFichier()}
      onouvrirrecent={ouvrirChemin}
      onscan={mode !== 'comicrack' && !(MODE_WEB && (partages.aucun || !baseCompte.analyse)) ? () => void lancerScanDossiers() : undefined}
      scanEnCours={scan.enCours}
      onrelire={() => void relireTout()}
    />
    {#if scriptsActifs()}
      <button onclick={ouvrirMenuScripts} aria-haspopup="menu" aria-expanded={!!menuScripts && !menuScripts.ids} title="Scripts Python (bibliothèque, livres sélectionnés, gestion)" data-testid="menu-scripts"><Icone nom="script" /> Scripts <Icone nom="chevron-bas" /></button>
    {/if}
  </header>

  <div class="filtres" role="group" aria-label="Filtre rapide de lecture" data-testid="filtres">
    {#each filtres as f (f.testid)}
      <button
        class="puce"
        class:actif={bib.params.filtre === f.id}
        aria-pressed={bib.params.filtre === f.id}
        title={f.aide}
        onclick={() => choisirFiltre(f.id)}
        data-testid={f.testid}
      >{f.titre}</button>
    {/each}
  </div>

  {#if liste?.id === ID_MANQUANTS}
    <BandeauManquants onretirer={() => void retirerTousManquants()} />
  {/if}

  <div class="corps">
    <div class="liste">
      {#if pileOuverte && !bib.erreur}
        <div class="barre-pile" data-testid="barre-pile">
          <button onclick={() => void fermerPile()} title="Revenir aux piles (Échap)" data-testid="fermer-pile"><Icone nom="fleche-gauche" /> Piles</button>
          <strong class="nom-pile"><Icone nom="bibliotheque" /> {bib.params.serie}</strong>
          <span class="discret">{bib.total.toLocaleString('fr-FR')} livre{bib.total > 1 ? 's' : ''}</span>
        </div>
      {/if}
      {#if bib.erreur}
        <p class="erreur" role="alert">{bib.erreur}</p>
      {:else if bib.total === 0 && bib.version > 0}
        <div class="vide" data-testid="etat-vide">
          <p>{MODE_WEB && partages.aucun ? AUCUN_DOSSIER_PARTAGE
            : restreinte ? (bib.params.recherche ? 'Aucun livre ne correspond à la recherche' + (bib.params.filtre ? ' et au filtre.' : '.') : 'Aucun livre ne correspond au filtre.')
            : import.meta.env.MODE === 'web' && ecran.mobile && liste?.type === 'lecture' ? 'Liste vide : dans la bibliothèque, laissez le doigt sur un livre, puis « Ajouter à une liste ».'
            : liste?.type === 'lecture' ? 'Liste vide : glisse des livres de la bibliothèque sur son nom, dans le panneau des listes.'
            : liste?.id === ID_MANQUANTS ? 'Aucun livre manquant : tous les fichiers de la bibliothèque sont présents.'
            : liste?.inconnu ? `ComicRust ne connaît pas encore le contenu de cette liste : ${liste.inconnu}.`
            : liste ? 'Aucun livre dans cette liste.'
            : MODE_WEB && !baseCompte.analyse ? (baseCompte.admin ? 'La bibliothèque commune ne contient aucun livre.' : 'Aucun livre de la bibliothèque commune ne se trouve dans vos dossiers partagés.')
            : MODE_WEB && partages.restreint ? (pileOuverte ? 'Cette pile est vide.' : 'La bibliothèque est vide : lancez le scan des dossiers partagés avec vous.')
            : 'La bibliothèque est vide : ajoutez un dossier surveillé, puis lancez un scan.'}</p>
          {#if MODE_WEB && partages.aucun}
            <!-- Rien à proposer : seul un administrateur peut partager un dossier. -->
          {:else if restreinte}
            <div class="actions-vide">
              <button onclick={effacerRechercheEtFiltre} data-testid="vide-effacer">Effacer la recherche et le filtre</button>
            </div>
          {:else if !liste && mode !== 'comicrack' && !(MODE_WEB && !baseCompte.analyse)}
            <div class="actions-vide">
              {#if !(MODE_WEB && partages.restreint)}<button class="principal" onclick={() => ondossiers?.()} data-testid="vide-ajouter-dossier">Ajouter un dossier surveillé</button>{/if}
              <button class:principal={MODE_WEB && partages.restreint} onclick={() => void lancerScanDossiers()} disabled={scan.enCours} data-testid="vide-lancer-scan">Lancer le scan des dossiers</button>
            </div>
          {/if}
        </div>
      {:else if enPiles && !pileOuverte}
        <GrillePiles piles={bib.piles} sel={selPiles} version={bib.version} {zoom} onouvrir={ouvrirPile}
          onmenu={(x, y) => ouvrirMenu(x, y, true)}
          onappui={(e, i) => glisserPile.appui(e, i)} ondecaler={decalerPileClavier} />
      {:else if (import.meta.env.MODE === 'web' && ecran.telephone) || vue === 'grille'}
        <GrilleCouvertures {bib} {sel} {zoom} onzoom={(pas) => (zoom = Math.min(260, Math.max(100, zoom + pas)))} onmenu={(_, x, y) => ouvrirMenu(x, y)} onouvrir={ouvrir}
          onappui={(e, i, g) => glisser.appui(e, i, g)} ongroupe={cliquerGroupe} />
      {:else}
        <VueTableau {bib} {sel} onmenu={(_, x, y) => ouvrirMenu(x, y)} onouvrir={ouvrir} ontri={trier}
          onappui={(e, i, g) => glisser.appui(e, i, g)} ongroupe={cliquerGroupe} />
      {/if}
      <!-- web:debut -->{#if disposition.dense}<TachesServeur />{/if}<!-- web:fin -->
    </div>
    {#if import.meta.env.MODE === 'web' && ecran.mobile ? false : details}
      <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
      <div
        class="poignee"
        role="separator"
        aria-orientation="vertical"
        aria-label="Largeur du panneau de détails"
        aria-valuemin={LARGEUR_MIN}
        aria-valuemax={LARGEUR_MAX}
        aria-valuenow={largeurDetails}
        tabindex="0"
        title="Tirer pour élargir ou réduire le panneau de détails (double-clic : largeur par défaut)"
        {@attach ecouteursPoignee}
        data-testid="poignee-details"
      ></div>
      <!-- web:debut -->
      {#if disposition.dense}
        <FicheDense details={{
          livre: pilesAffichees ? undefined : livreSelectionne, largeur: largeurDetails, nbSelection: pilesAffichees ? nbLivresPilesSel : nbSel, piles: resumePiles, rafraichir: fichesModifiees,
          onouvrir: () => (pilesAffichees ? (pileSelectionnee !== null && void ouvrirPile(pileSelectionnee)) : ouvrir(sel.curseur)),
          onmodifier: () => (pilesAffichees ? void agirSurIds('infos', idsPiles()) : void action('infos')),
        }} />
      {:else}
      <!-- web:fin -->
      <PanneauDetails livre={pilesAffichees ? undefined : livreSelectionne} largeur={largeurDetails}
        onouvrir={() => (pilesAffichees ? (pileSelectionnee !== null && void ouvrirPile(pileSelectionnee)) : ouvrir(sel.curseur))}
        onmodifier={() => (pilesAffichees ? void agirSurIds('infos', idsPiles()) : void action('infos'))}
        nbSelection={pilesAffichees ? nbLivresPilesSel : nbSel} piles={resumePiles} rafraichir={fichesModifiees} />
      <!-- web:debut -->{/if}<!-- web:fin -->
    {/if}
  </div>

  <footer class="etat">
    <span data-testid="compteur">
      {#if bib.listeChargee !== (liste?.id ?? undefined)}Chargement…{:else}
        {bib.total.toLocaleString('fr-FR')} livre{bib.total > 1 ? 's' : ''}{liste ? ` dans « ${liste.nom} »` : ''}{restreinte ? ' (filtré)' : ''}
      {/if}
      {#if pilesAffichees}· {bib.piles.length.toLocaleString('fr-FR')} pile{bib.piles.length > 1 ? 's' : ''}{#if nbPilesSel === 1}{' '}· pile « {pileSelectionnee} » · {nbLivresPilesSel.toLocaleString('fr-FR')} livre{nbLivresPilesSel > 1 ? 's' : ''}{:else if nbPilesSel > 1}{' '}· {nbPilesSel.toLocaleString('fr-FR')} piles sélectionnées · {nbLivresPilesSel.toLocaleString('fr-FR')} livres{/if}
      {:else if nbSel > 1}· {nbSel.toLocaleString('fr-FR')} sélectionnés{:else if sel.curseur >= 0}· sélection {(sel.curseur + 1).toLocaleString('fr-FR')}{/if}
    </span>
    <span class="espace"></span>
    {#if scan.enCours}
      <span class="scan">
        Scan {scan.fait.toLocaleString('fr-FR')} / {scan.total.toLocaleString('fr-FR')}
        <span class="barre-progression petite" role="progressbar" aria-valuemin="0" aria-valuemax="100" aria-valuenow={scan.total ? Math.round((scan.fait / scan.total) * 100) : 0} aria-label="Progression du scan"
          ><span style:width="{scan.total ? (scan.fait / scan.total) * 100 : 0}%"></span></span>
        <button class="arret-scan" onclick={() => void scan.arreterAnalyse()} disabled={scan.arretDemande} data-testid="barre-arreter-analyse">{scan.arretDemande ? 'Arrêt…' : 'Arrêter'}</button>
      </span>
    {:else if scan.erreur}
      <span class="alerte" role="alert">Échec du scan : {scan.erreur}</span>
    {:else if scan.resultat}
      <span role="status" data-testid="etat-scan">{scan.arretee ? 'Scan arrêté' : 'Scan terminé'} : {scan.resultat.ajoutes} ajoutés, {scan.resultat.misAJour} mis à jour, {scan.resultat.manquants} manquants{#if scan.bilan && scan.bilan.erreursTotal > 0}{' '}· {scan.bilan.erreursTotal.toLocaleString('fr-FR')} erreur{scan.bilan.erreursTotal > 1 ? 's' : ''} (voir Dossiers){/if}<!-- web:debut -->{#if scan.bilan?.dossiersSautes?.length}{' '}· {scan.bilan.dossiersSautes.length.toLocaleString('fr-FR')} dossier{scan.bilan.dossiersSautes.length > 1 ? 's' : ''} sauté{scan.bilan.dossiersSautes.length > 1 ? 's' : ''} par prudence (voir Dossiers){/if}<!-- web:fin --></span>
    {/if}
  </footer>
</div>

<dialog bind:this={dialogueFichier} use:modale={{ peutFermer: () => !cheminFichier.trim() }} aria-labelledby="titre-ouvrir-fichier" data-testid="dialogue-fichier">
  <h2 id="titre-ouvrir-fichier">Ouvrir un fichier</h2>
  <form class="ouvrir-fichier" onsubmit={(e) => { e.preventDefault(); ouvrirFichier(); }}>
    <label for="chemin-fichier">Chemin d'une BD (CBZ, CBR, CB7, PDF…), d'un dossier d'images ou d'une image :</label>
    <input id="chemin-fichier" type="text" bind:value={cheminFichier} placeholder="D:\BD\Thalor 01.cbz" spellcheck="false" autocomplete="off" data-testid="chemin-fichier" />
    <div class="pied">
      <button type="button" onclick={() => fermerModale(dialogueFichier)}>Annuler</button>
      <button type="submit" disabled={!cheminFichier.trim()}>Ouvrir</button>
    </div>
  </form>
</dialog>

{#if glisser.actif || glisserPile.actif
  // web:debut
  || glisserAccueil.actif
  // web:fin
}
  {@const g =
    // web:debut
    glisserAccueil.actif ? glisserAccueil :
    // web:fin
    glisserPile.actif ? glisserPile : glisser}
  {@const b = g.badge}
  <div class="badge-glisser" class:refus={b.refus} style:left="{g.x + 14}px" style:top="{g.y + 16}px" data-testid="badge-glisser" aria-hidden="true">
    <div><Icone nom="bibliotheque" /> {b.quoi}</div>
    {#if b.action}<div class="action">{#if b.refus}<Icone nom="interdit" /> {/if}{b.action}</div>{/if}
  </div>
  {#if g.trait}
    <div class="trait-insertion" style:left="{g.trait.x}px" style:top="{g.trait.y}px" style:width="{g.trait.l}px" style:height="{g.trait.h}px" data-testid="trait-insertion"></div>
  {/if}
{/if}

{#if ajoutDe}
  <dialog use:modale={{ ouvrirAuMontage: true, fermer: () => (ajoutDe = null) }} aria-labelledby="titre-ajout" data-testid="dialogue-ajout-liste">
    <h2 id="titre-ajout">Ajouter {ajoutDe.length > 1 ? `${ajoutDe.length.toLocaleString('fr-FR')} livres` : 'le livre'} à une liste</h2>
    <form class="ouvrir-fichier" onsubmit={(e) => { e.preventDefault(); void validerAjout(); }}>
      <label for="choix-liste">Liste de lecture :</label>
      <select id="choix-liste" bind:value={choixAjout} data-testid="choix-liste">
        {#each listes.listesDeLecture() as l (l.id)}<option value={l.id}>{l.nom}</option>{/each}
        <option value="+">Nouvelle liste de lecture…</option>
      </select>
      {#if choixAjout === '+'}
        <label for="nom-nouvelle">Nom de la nouvelle liste :</label>
        <input id="nom-nouvelle" type="text" bind:value={nomNouvelle} spellcheck="false" />
      {/if}
      <div class="pied">
        <button type="button" onclick={() => (ajoutDe = null)}>Annuler</button>
        <button type="submit" disabled={!choixAjout || (choixAjout === '+' && !nomNouvelle.trim())} data-testid="valider-ajout">Ajouter</button>
      </div>
    </form>
  </dialog>
{/if}

{#if retraitListe}
  <dialog use:modale={{ ouvrirAuMontage: true, fermer: () => (retraitListe = null) }}
    onkeydown={(e) => { if (e.key === 'Enter' && !(e.target instanceof HTMLButtonElement)) { e.preventDefault(); void confirmerRetraitListe(); } }}
    aria-labelledby="titre-retrait-liste" data-testid="dialogue-retrait-liste">
    <h2 id="titre-retrait-liste">Retirer de la liste</h2>
    <p>Retirer {retraitListe.ids.length.toLocaleString('fr-FR')} livre{retraitListe.ids.length > 1 ? 's' : ''} de la liste « {retraitListe.nom} » ?</p>
    <p class="discret">Les livres restent dans la bibliothèque. Vous pourrez annuler avec Ctrl+Z.</p>
    <div class="ouvrir-fichier">
      <div class="pied">
        <button type="button" onclick={() => (retraitListe = null)} data-testid="retrait-liste-annuler">Annuler</button>
        <!-- svelte-ignore a11y_autofocus -->
        <button type="button" class="danger" autofocus onclick={() => void confirmerRetraitListe()} data-testid="retrait-liste-confirmer">Retirer</button>
      </div>
    </div>
  </dialog>
{/if}

{#if menu}
  <MenuContextuel x={menu.x} y={menu.y} entrees={import.meta.env.MODE === 'web' && ecran.mobile ? avecSelection(menu.piles ? entreesPiles : entreesMenu) : menu.piles ? entreesPiles : entreesMenu}
    onchoix={choixMenu} onfermer={() => (menu = null)} />
{/if}
{#if menuScripts}
  <MenuContextuel x={menuScripts.x} y={menuScripts.y} entrees={menuScripts.entrees} onchoix={(id) => void choixScript(id)}
    onfermer={() => { const m = menuScripts; queueMicrotask(() => { if (menuScripts === m) menuScripts = null; }); }} />
{/if}
<!-- web:debut -->
{#if menuAccueil}
  <MenuContextuel x={menuAccueil.x} y={menuAccueil.y} entrees={entreesAccueil} onchoix={(id) => void actionAccueil(id)} onfermer={() => (menuAccueil = null)} />
{/if}
{#if ecran.mobile && ficheOuverte && livreSelectionne && !livreLu}
  <FicheMobile entrees={entreesMenu} onmenu={() => { pilesMenu = undefined; void manquants.rafraichir(); }} onchoix={choixMenu} onfermer={() => (ficheOuverte = false)}
    details={{
      livre: livreSelectionne, nbSelection: nbSel, rafraichir: fichesModifiees, onmodifier: () => void action('infos'),
      onouvrir: () => { ficheOuverte = false; void ouvrir(sel.curseur); },
    }} />
{/if}
<!-- web:fin -->
{#if infosDe}
  <DialogInfos ids={infosDe} onvoisin={voisin} {avoisin} onfermer={fenetreFermee} />
{/if}
{#if operation}
  <DialogOperation operation={operation.type} ids={operation.ids} onfermer={fenetreFermee} />
{/if}
{#if renommerDe}
  <DialogRenommer ids={renommerDe} onfermer={fenetreFermee} />
{/if}

{#if livreLu}
  {#key livreLu}
    <Lecteur bind:this={lecteur} source={livreLu} onfermer={lecteurFerme} onlecturefinie={lectureFinie} onvoisin={ouvrirVoisin} />
  {/key}
{/if}

<style>
  .vue { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .ouvrir-fichier { display: grid; gap: 8px; min-width: min(520px, calc(100vw - 64px)); }
  .ouvrir-fichier .pied { display: flex; justify-content: flex-end; gap: 8px; }
  .outils {
    display: flex; flex-wrap: wrap; align-items: center; gap: 8px; padding: 8px 12px;
    background: var(--cr-fond-panneau); border-bottom: 1px solid var(--cr-bordure);
  }
  .recherche { width: min(340px, 100%); }
  .titre-liste { margin: 0 6px 0 0; font-size: 15px; font-weight: 700; max-width: 260px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .barre-pile {
    display: flex; align-items: center; gap: 10px; padding: 6px 12px;
    background: var(--cr-fond-panneau); border-bottom: 1px solid var(--cr-bordure);
  }
  .nom-pile { max-width: 50%; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .discret { color: var(--cr-texte-discret); }
  .badge-glisser {
    position: fixed; z-index: 60; pointer-events: none; padding: 5px 9px; font-size: 12px; max-width: 340px;
    background: var(--cr-fond-panneau); border: 1px solid var(--cr-accent); border-radius: var(--cr-rayon); box-shadow: var(--cr-ombre);
  }
  .badge-glisser .action { color: var(--cr-accent); font-weight: 600; }
  .badge-glisser.refus { border-color: var(--cr-erreur); }
  .badge-glisser.refus .action { color: var(--cr-erreur); }
  .trait-insertion { position: fixed; z-index: 59; pointer-events: none; background: var(--cr-accent); border-radius: 2px; }
  :global(body.glisser-livres), :global(body.glisser-livres *) { cursor: grabbing !important; }
  .outil { display: flex; align-items: center; gap: 6px; color: var(--cr-texte-discret); }
  .outil input[type='range'] { width: 90px; padding: 0; accent-color: var(--cr-accent); }
  .espace { flex: 1; }
  .groupe-boutons { display: flex; }
  .groupe-boutons button:first-child { border-top-right-radius: 0; border-bottom-right-radius: 0; }
  .groupe-boutons button:last-child { border-top-left-radius: 0; border-bottom-left-radius: 0; margin-left: -1px; }
  button.actif { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); }
  button.actif:hover:not(:disabled) { background: var(--cr-accent); }
  .corps { flex: 1; min-height: 0; display: flex; }
  .poignee { flex: none; width: 5px; margin-right: -5px; position: relative; z-index: 1; cursor: col-resize; touch-action: none; }
  .poignee:hover, .poignee:focus-visible { background: var(--cr-accent); outline: none; }
  .liste { flex: 1; min-width: 0; display: flex; flex-direction: column; background: var(--cr-fond); }
  .vide, .erreur { margin: 40px auto; color: var(--cr-texte-discret); text-align: center; max-width: 420px; }
  .vide p { margin: 0 0 12px; }
  .actions-vide { display: flex; flex-wrap: wrap; justify-content: center; gap: 8px; }
  .actions-vide .principal { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
  .filtres {
    display: flex; flex-wrap: wrap; align-items: center; gap: 6px; padding: 4px 12px;
    background: var(--cr-fond-panneau); border-bottom: 1px solid var(--cr-bordure);
  }
  .puce { border-radius: 999px; padding: 2px 12px; font-size: 12px; }
  .erreur { color: var(--cr-erreur); }
  .etat {
    display: flex; align-items: center; gap: 16px; padding: 4px 12px; min-height: 28px; font-size: 12px;
    background: var(--cr-fond-panneau); border-top: 1px solid var(--cr-bordure); color: var(--cr-texte-discret);
  }
  .alerte { color: var(--cr-erreur); }
  .scan { display: flex; align-items: center; gap: 8px; }
  .arret-scan { padding: 0 8px; font-size: 12px; }
  .petite { display: inline-block; width: 140px; height: 8px; overflow: hidden; background: var(--cr-fond-survol); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  .petite > span { display: block; height: 100%; background: var(--cr-accent); }
  /* Contraste élevé de Windows (forced-colors) : la sélection et les états ne reposent plus sur les
     couleurs du thème (remplacées par le système) mais sur les couleurs système Highlight / CanvasText. */
  @media (forced-colors: active) {
    .poignee:hover, .poignee:focus-visible { background: Highlight; }
    button.actif, button.actif:hover:not(:disabled) { background: Highlight; color: HighlightText; border-color: Highlight; }
  }
</style>
