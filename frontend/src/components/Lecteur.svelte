<script lang="ts">
  // Lecteur plein écran (étape 2). Ouvre le livre (ouvrir_livre), affiche les pages servies par le
  // backend à `${urlBase}/${index}?l=${largeur}` et renvoie l'avancement (enregistrer_avancement).
  // Modes : page simple, double page (pages doubles seules, couverture seule), défilement vertical
  // continu ; sens manga ; ajustements ; zoom ; loupe. Clavier et souris comme la version egui
  // (crates/comicrust/src/input.rs et ui/viewer.rs), Échap ferme le lecteur.
  import Icone from './Icone.svelte';
  import { cibleDans } from '../lib/cible';
  import { onMount, tick, untrack } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import {
    enregistrerAvancement, fermerLivre, messageErreur, ouvrirFichier, ouvrirLivre, pleinEcran, urlPage,
    type Ajustement, type ChoixReprise, type LivreOuvert, type ModeLecture, type PageInfo, type SourceLecteur,
  } from '../lib/api';
  import { modale } from '../lib/modale';
  import { recents } from '../lib/recents.svelte';
  import DialogInfos from './DialogInfos.svelte';
  import DialogExtraction from './DialogExtraction.svelte';
  import {
    borneZoom, debutPlanche, DELAIS_REESSAI_MINIATURE, DIMENSIONS_DEFAUT, dimensionsAffichees, echelleAjustement,
    LARGEUR_MINIATURE, largeurDemandee, libelleTaille, urlAvecTentative, urlPrechargement, urlSansPrechargement, pagesVisibles, planche, positionDe, precedente, RACCOURCIS_LECTEUR, suivante, type ContexteNavigation, type Dimensions,
  } from '../lib/lecteur';
  import { enregistrerReglagesLecteur, reglagesLecteur } from '../lib/prefs';
  import { definirLivreOuvert, pleinEcranFenetreActif, signalerLecteur } from '../lib/fenetre';
  import { isoler } from '../lib/isolement';
  import { partages } from '../lib/web/partages.svelte';
  import { baseCompte } from '../lib/web/baseCompte.svelte';
  import { ecran } from '../lib/web/ecran.svelte';
  import { installerGestes } from '../lib/web/gestesLecteur';
  import { retenirRetour } from '../lib/web/retour';
  // web:debut
  import AideGestes from './web/AideGestes.svelte';
  // web:fin
  import { toasts } from '../lib/toast.svelte';

  interface Props {
    /** Livre de la bibliothèque (`{id}` = LivreResume.id) ou fichier hors bibliothèque (`{chemin}`). */
    source: SourceLecteur;
    /** Demande de fermeture (appelée APRÈS `onlecturefinie`) : le parent retire le lecteur. */
    onfermer: () => void;
    /** Séance terminée : avancement enregistré et livre fermé côté backend, par n'importe quel
     *  chemin (y compris le démontage) ; le parent relit la liste et le panneau Détail. */
    onlecturefinie?: () => void;
    /** Fin (ou début) de livre : ouvrir le livre suivant (précédent) de la vue affichée. Le parent
     *  termine la séance de ce livre puis ouvre l'autre à sa place. Rend `'ouvert'`, `'fin'` (dernier
     *  ou premier livre : rien ne change) ou `'aucune'` (livre ouvert hors de la vue : pas de suite). */
    onvoisin?: (arriere: boolean) => Promise<'ouvert' | 'fin' | 'aucune'>;
  }
  let { source, onfermer, onlecturefinie, onvoisin }: Props = $props();

  /** Délai avant l'envoi de l'avancement après un changement de page (ms). */
  const DELAI_AVANCEMENT = 800;
  /** Délai d'inactivité de la souris avant de masquer les barres (ms). */
  const DELAI_BARRES = 2500;
  /** Délai minimal entre deux changements de page à la molette (ms, comme egui). */
  const DELAI_MOLETTE = 180;
  /** Planches préchargées après / avant la planche courante. */
  const PRECHARGE_APRES = 3;
  const PRECHARGE_AVANT = 1;
  /** Défilement continu : espace entre les pages et pages chargées autour de la zone visible. */
  const ECART = 8;
  const MARGE_DEFILEMENT = 3;
  const TAILLE_LOUPE = 260;

  // ── Réglages mémorisés (data\comicrust-tauri.json, section vue.lecteur) ──
  const memo = import.meta.env.MODE === 'web' && ecran.mobile ? ecran.reglagesLecteur() : reglagesLecteur();
  let mode = $state<ModeLecture>(memo.mode ?? 'simple');
  let ajustement = $state<Ajustement>(memo.ajustement ?? 'meilleur');
  let couvertureSeule = $state(memo.couvertureSeule ?? true);
  let miniatures = $state(memo.miniatures ?? false);
  let grossissement = $state(memo.grossissementLoupe ?? 2.5);

  $effect(() => {
    if (import.meta.env.MODE === 'web' && ecran.mobile) {
      ecran.noterLecteur({ ajustement, couvertureSeule, miniatures, grossissementLoupe: grossissement });
      return;
    }
    enregistrerReglagesLecteur({ mode, ajustement, couvertureSeule, miniatures, grossissementLoupe: grossissement });
  });

  // ── Livre ──
  let livre = $state<LivreOuvert | null>(null);
  let erreur = $state('');
  let manga = $state(false);
  let position = $state(0);
  let zoom = $state(1);
  /** Dimensions réelles des images chargées (avant rotation), par index de page. */
  const dimsChargees = new SvelteMap<number, Dimensions>();
  const pagesEnErreur = new SvelteSet<number>();
  /** Taille d'origine (avant rotation) des pages dont l'image chargée n'a pas été réduite. */
  const taillesReelles = new SvelteMap<number, Dimensions>();

  const visibles = $derived(livre ? pagesVisibles(livre.pages, livre.nbPages) : []);
  const infos = $derived(new Map<number, PageInfo>((livre?.pages ?? []).map((p) => [p.index, p])));
  const rotation = (index: number) => infos.get(index)?.rotation ?? 0;

  function dimsBrutes(index: number): Dimensions {
    const d = dimsChargees.get(index);
    if (d) return d;
    const p = infos.get(index);
    if (p?.largeur && p?.hauteur) return { largeur: p.largeur, hauteur: p.hauteur };
    return p?.double ? { largeur: DIMENSIONS_DEFAUT.largeur * 2, hauteur: DIMENSIONS_DEFAUT.hauteur } : DIMENSIONS_DEFAUT;
  }
  const dimsDe = (index: number) => dimensionsAffichees(dimsBrutes(index), rotation(index));

  const ctx = $derived<ContexteNavigation>({
    nb: visibles.length,
    double: mode === 'double',
    couvertureSeule,
    large: (k: number) => {
      const index = visibles[k];
      if (index === undefined) return false;
      if (infos.get(index)?.double) return true;
      const d = dimsDe(index);
      return d.largeur > d.hauteur;
    },
  });

  const positions = $derived(mode === 'defilement' ? [position] : planche(ctx, position));
  const ordreAffichage = $derived(manga ? [...positions].reverse() : positions);

  // ── Zone d'affichage ──
  let scene = $state<HTMLDivElement>();
  let racine = $state<HTMLDivElement>();
  let sceneL = $state(1000);
  let sceneH = $state(700);
  let largeurFenetre = $state(1280);
  const largeurL = $derived(
    largeurDemandee(largeurFenetre, zoom, ajustement, typeof devicePixelRatio === 'number' ? devicePixelRatio : 1),
  );
  const url = (index: number, l = largeurL) => (livre ? urlPage(livre, index, l) : '');
  /** Pages affichées dont l'image est arrivée (chargée ou en erreur), par URL sans `p=1` : les
   *  préchargements attendent que la planche à l'écran soit là (voir `precharges`). */
  const affichagesPrets = new SvelteSet<string>();
  /** Préchargements arrivés (URL avec `p=1`). Non réactif : lu quand une page est affichée. */
  const prechargesArrives = new Set<string>();
  /** URL d'une page affichée : celle de son préchargement s'il est **déjà arrivé** (image prise
   *  dans le cache de la WebView, déjà décodée : page suivante instantanée) ; sinon l'URL sans
   *  `p=1`, nouvelle requête que le backend sert avant tout préchargement (un préchargement encore
   *  en cours garderait sa priorité basse). */
  function urlAffichee(index: number, l: number): string {
    const u = url(index, l);
    const p = urlPrechargement(u);
    return p !== u && prechargesArrives.has(p) ? p : u;
  }

  // Modes page : planche ramenée à une hauteur commune, puis ajustée (viewer.rs).
  const disposition = $derived.by(() => {
    const tailles = ordreAffichage.map((k) => dimsDe(visibles[k]));
    const refH = Math.max(1, ...tailles.map((t) => t.hauteur));
    const ramenees = tailles.map((t) => ({ largeur: (t.largeur * refH) / t.hauteur, hauteur: refH }));
    const total = { largeur: ramenees.reduce((s, t) => s + t.largeur, 0), hauteur: refH };
    const echelle = echelleAjustement(ajustement, total, { largeur: sceneL, hauteur: sceneH }) * zoom;
    return {
      pages: ordreAffichage.map((k, i) => ({
        position: k, index: visibles[k], largeur: ramenees[i].largeur * echelle, hauteur: ramenees[i].hauteur * echelle,
      })),
      largeur: total.largeur * echelle,
      hauteur: total.hauteur * echelle,
    };
  });
  const defilable = $derived(
    mode === 'defilement' || disposition.largeur > sceneL + 1 || disposition.hauteur > sceneH + 1,
  );

  // Défilement continu : hauteur de chaque page et décalage cumulé.
  const colonne = $derived.by(() => {
    if (mode !== 'defilement') return { tailles: [] as Dimensions[], hauts: [] as number[], total: 0, largeur: 0 };
    const tailles = visibles.map((index) => {
      const d = dimsDe(index);
      const s = echelleAjustement(ajustement, d, { largeur: sceneL, hauteur: sceneH }) * zoom;
      return { largeur: d.largeur * s, hauteur: d.hauteur * s };
    });
    const hauts: number[] = [];
    let y = 0;
    for (const t of tailles) {
      hauts.push(y);
      y += t.hauteur + ECART;
    }
    return { tailles, hauts, total: Math.max(0, y - ECART), largeur: Math.max(0, ...tailles.map((t) => t.largeur)) };
  });
  let hautScene = $state(0);
  /** Page affichée en haut et décalage dans celle-ci : conservés quand les hauteurs changent. */
  let ancre = { position: 0, decalage: 0 };

  function positionAuHaut(y: number): number {
    const h = colonne.hauts;
    let a = 0;
    let b = h.length - 1;
    while (a < b) {
      const m = (a + b + 1) >> 1;
      if (h[m] <= y) a = m;
      else b = m - 1;
    }
    return a;
  }
  const plageDefilement = $derived.by(() => {
    if (mode !== 'defilement' || visibles.length === 0) return { a: 0, b: -1 };
    return {
      a: Math.max(0, positionAuHaut(hautScene) - MARGE_DEFILEMENT),
      b: Math.min(visibles.length - 1, positionAuHaut(hautScene + sceneH) + MARGE_DEFILEMENT),
    };
  });

  $effect(() => {
    // Hauteurs recalculées (image chargée, zoom, taille de fenêtre) : on garde la page du haut.
    const hauts = colonne.hauts;
    if (mode !== 'defilement' || !scene || hauts.length === 0) return;
    untrack(() => {
      const cible = (hauts[ancre.position] ?? 0) + ancre.decalage;
      if (Math.abs(scene!.scrollTop - cible) > 1) scene!.scrollTop = cible;
    });
  });

  function surDefilement() {
    if (!scene || mode !== 'defilement') return;
    hautScene = scene.scrollTop;
    const p = positionAuHaut(hautScene);
    ancre = { position: p, decalage: hautScene - (colonne.hauts[p] ?? 0) };
    const lue = positionAuHaut(hautScene + sceneH * 0.25);
    if (lue !== position) position = lue;
  }

  // ── Navigation ──
  async function aller(p: number) {
    if (visibles.length === 0) return;
    position = Math.min(Math.max(0, p), visibles.length - 1);
    if (mode === 'defilement') {
      ancre = { position, decalage: 0 };
      if (scene) scene.scrollTop = colonne.hauts[position] ?? 0;
      return;
    }
    await tick();
    if (scene) {
      scene.scrollTop = 0;
      scene.scrollLeft = manga ? scene.scrollWidth : 0;
    }
  }
  function avancer() {
    const s = mode === 'defilement' ? (position + 1 < visibles.length ? position + 1 : null) : suivante(ctx, position);
    if (s !== null) void aller(s);
    else void livreVoisin(false);
  }
  function reculer() {
    const s = mode === 'defilement' ? (position > 0 ? position - 1 : null) : precedente(ctx, position);
    if (s !== null) void aller(s);
    else if (position === 0) void livreVoisin(true);
  }

  // ── Livre suivant / précédent ──
  // Règle d'egui (`next_page` / `prev_page` → `next_book`) : « page suivante » sur la dernière page
  // ouvre le livre suivant de la liste affichée, « page précédente » sur la première ouvre le
  // précédent ; sans confirmation, sans réglage, sans bouclage (le dernier livre reste affiché).
  let voisinEnCours = false;
  let avis = $state('');
  let minuterieAvis: ReturnType<typeof setTimeout> | undefined;
  function dire(texte: string) {
    avis = texte;
    clearTimeout(minuterieAvis);
    minuterieAvis = setTimeout(() => (avis = ''), 2500);
  }
  async function livreVoisin(arriere: boolean) {
    if (!onvoisin || voisinEnCours || !livre || questionReprise) return;
    voisinEnCours = true;
    try {
      const r = await onvoisin(arriere);
      if (r === 'fin') dire(arriere ? 'Premier livre de la liste.' : 'Dernier livre de la liste.');
    } catch (e) {
      dire(messageErreur(e));
    } finally {
      voisinEnCours = false;
    }
  }

  // ── Infos du livre (I) et aide (?) ──
  let infosOuvertes = $state(false);
  let aide = $state(false);
  function ouvrirInfos() {
    if (livre) infosOuvertes = true;
  }
  function infosFermees() {
    infosOuvertes = false;
    racine?.focus();
  }

  // ── Extraire des pages vers un dossier (E) ──
  let extractionOuverte = $state(false);
  function ouvrirExtraction() {
    if (livre) extractionOuverte = true;
  }
  function extractionFermee() {
    extractionOuverte = false;
    racine?.focus();
  }
  const allerA = (k: number) => void aller(mode === 'defilement' ? k : debutPlanche(ctx, k));

  // web:debut
  /** Mode changé par la rotation du téléphone, pas par l'utilisateur : il n'est pas retenu. */
  let parRotation = false;
  // web:fin
  function changerMode(m: ModeLecture) {
    if (m === mode) return;
    if (import.meta.env.MODE === 'web' && ecran.mobile && !parRotation) ecran.noterLecteur({ mode: m }); // propre à cet appareil
    const p = position;
    mode = m;
    void tick().then(() => aller(m === 'defilement' ? p : debutPlanche(ctx, p)));
  }
  function changerAjustement(a: Ajustement) {
    ajustement = a;
    zoom = 1;
    if (mode !== 'defilement') void aller(position);
  }
  function basculerManga() {
    manga = !manga;
    if (!livre?.manga) enregistrerReglagesLecteur({ manga });
  }

  if (import.meta.env.MODE === 'web') {
    // Téléphone tourné : page simple en portrait, retour à la double page choisie en paysage.
    let portrait = ecran.portrait;
    $effect(() => {
      if (ecran.portrait === portrait) return;
      portrait = ecran.portrait;
      if (!ecran.telephone) return;
      untrack(() => {
        parRotation = true;
        if (portrait && mode === 'double') changerMode('simple');
        else if (!portrait && mode === 'simple' && ecran.modeVoulu() === 'double') changerMode('double');
        parRotation = false;
      });
    });
  }

  // ── Zoom ──
  async function zoomer(nouveau: number, px?: number, py?: number) {
    const z = borneZoom(nouveau);
    if (!scene || z === zoom) return;
    const r = z / zoom;
    const x = px ?? sceneL / 2;
    const y = py ?? sceneH / 2;
    const gx = scene.scrollLeft + x;
    const gy = scene.scrollTop + y;
    zoom = z;
    if (mode === 'defilement') return; // l'ancre garde la page du haut
    await tick();
    scene.scrollLeft = gx * r - x;
    scene.scrollTop = gy * r - y;
  }

  // ── Avancement ──
  let minuterieAvancement: ReturnType<typeof setTimeout> | undefined;
  let dernierEnvoi = '';
  const etatAvancement = $derived.by(() => {
    if (!livre || visibles.length === 0) return null;
    const termine =
      mode === 'defilement'
        ? hautScene + sceneH >= colonne.total - 2 || position === visibles.length - 1
        : positions.includes(visibles.length - 1);
    return { page: visibles[position], termine };
  });
  $effect(() => {
    const a = etatAvancement;
    if (!a) return;
    dernierEtat = a;
    clearTimeout(minuterieAvancement);
    minuterieAvancement = setTimeout(envoyerAvancement, DELAI_AVANCEMENT);
  });
  /** Dernier état d'avancement connu, copie non réactive : la fin de séance lancée au démontage
   *  ne dépend pas de la relecture des valeurs dérivées d'un composant en cours de destruction. */
  let dernierEtat: { page: number; termine: boolean } | null = null;
  let termineVu = false;
  /** Page de reprise (numéro de page du livre) tant que le lecteur n'en a pas bougé ; `null` une
   *  fois quittée, ou si le livre a été ouvert au début. Tant qu'on y est, rien n'est envoyé : la
   *  reprise n'est pas une lecture. Sans cela, un livre **lu** rouvert à sa dernière page (page
   *  mémorisée à la fin de la séance précédente) envoyait aussitôt « terminé » : fin « revue »,
   *  relecture jamais notée, lecture écrite dès l'ouverture, et le Détail restait sur « Lu » quelle
   *  que soit la page où l'on s'arrêtait (recettes tauri-v0.7.3 / v0.8.0, C-05). */
  let pageDepart: number | null = null;
  /** Envois d'avancement enchaînés (un seul à la fois, dans l'ordre). La promesse renvoyée se
   *  résout quand **le dernier envoi** est fini, y compris celui lancé plus tôt par la minuterie :
   *  avant la tauri-v0.7.3, un envoi déjà parti (même page) faisait revenir tout de suite
   *  `envoyerAvancement`, la fermeture n'attendait pas sa fin et le Détail pouvait relire l'ancienne
   *  page (Échap pressé juste après la minuterie de 800 ms ; recette tauri-v0.7.2, C-06). */
  let envois: Promise<void> = Promise.resolve();
  function envoyerAvancement(): Promise<void> {
    clearTimeout(minuterieAvancement);
    const a = etatAvancement ?? dernierEtat;
    const l = livre;
    if (!l || !a || questionReprise) return envois;
    if (pageDepart !== null) {
      if (a.page === pageDepart) return envois; // toujours à la page de reprise
      pageDepart = null;
    }
    termineVu ||= a.termine; // une fois la fin vue, le livre reste « lu » pour cette session
    const termine = termineVu;
    const clef = `${a.page}/${termine}`;
    if (clef === dernierEnvoi) return envois;
    dernierEnvoi = clef;
    envois = envois.then(() =>
      enregistrerAvancement(l.jeton, a.page, termine).catch((e) => console.warn('avancement non enregistré', e)),
    );
    return envois;
  }

  /** **Point unique de fin de séance**, quel que soit le chemin (bouton ✖ ou Fermer, Échap,
   *  Ctrl+W, Annuler de la question de reprise, autre livre ouvert à la place, lecteur démonté) :
   *  1. avancement enregistré (attend tous les envois en cours, voir `envoyerAvancement`) ;
   *  2. livre fermé côté backend (lecture écrite dans la base s'il y a lieu) ;
   *  3. PUIS `onlecturefinie` : le parent relit la liste et le Détail (« Lu dans ComicRust… »).
   *  L'ordre compte : relu avant l'enregistrement, le Détail montrait l'ancienne page. Une seule
   *  exécution par séance. */
  let terminaison: Promise<void> | null = null;
  /** Exportée : le parent l'attend avant d'ouvrir un autre livre à la place de celui-ci (C-05). */
  export function terminer(): Promise<void> {
    terminaison ??= (async () => {
      const l = livre;
      if (!l) return; // livre pas encore ouvert : l'ouverture en cours le refermera (`vivant`)
      await envoyerAvancement();
      try {
        await fermerLivre(l.jeton);
      } catch (e) {
        console.warn('fermeture du livre', e);
      }
      onlecturefinie?.();
    })();
    return terminaison;
  }

  let fermeture = false;
  /** Fermeture demandée par l'utilisateur : séance terminée (`terminer`), puis le parent retire
   *  le lecteur. */
  async function fermer() {
    if (fermeture) return;
    fermeture = true;
    if (pleinEcranActif) void basculerPleinEcran();
    await terminer();
    onfermer();
  }

  // ── Version web : dossiers partagés modifiés, ou bibliothèque remplacée ──
  // Le serveur ferme les livres ouverts avant de prévenir, parfois même ceux qui restent partagés : une
  // page répond alors 404 (ou 403). Le livre est rouvert à la même page ; s'il est refusé, le lecteur se ferme.
  if (import.meta.env.MODE === 'web') {
    let vus = partages.changements + baseCompte.changements;
    $effect(() => {
      const n = partages.changements + baseCompte.changements;
      if (n === vus) return;
      vus = n;
      const l = untrack(() => livre);
      if (!l) return;
      const page = untrack(() => visibles[position] ?? 0);
      void (async () => {
        try {
          const r = await fetch(urlPage(l, page, LARGEUR_MINIATURE), { credentials: 'same-origin', cache: 'no-store' });
          if ((r.status !== 404 && r.status !== 403) || livre !== l) return;
        } catch {
          return; // serveur injoignable : rien à conclure
        }
        try {
          const rouvert = await ('id' in source ? ouvrirLivre(source.id) : ouvrirFichier(source.chemin));
          if (terminaison || livre !== l) void fermerLivre(rouvert.jeton).catch(() => {});
          else livre = rouvert; // même livre, nouvelle séance côté serveur : la page affichée ne change pas
        } catch {
          if (terminaison || livre !== l) return;
          toasts.info(`« ${l.titre} » a été fermé : ce livre n'est plus accessible.`, { cle: 'livre-ferme', testid: 'info-livre-ferme', duree: 8000 });
          void fermer();
        }
      })();
    });
  }

  // ── Plein écran ──
  // Départ : plein écran déjà décidé dans la bibliothèque (F11) → Échap en sort d'abord.
  let pleinEcranActif = $state(pleinEcranFenetreActif());
  async function basculerPleinEcran() {
    const voulu = !pleinEcranActif;
    try {
      await pleinEcran(voulu);
      pleinEcranActif = voulu;
    } catch (e) {
      console.warn('plein écran', e);
    }
  }

  // ── Barres auto-masquées ──
  let barres = $state(true);
  let surBarre = false;
  // web:debut
  /** Disposition tactile : barres affichées en touchant le centre, elles y restent jusqu'au toucher suivant. */
  let barresTenues = false;
  /** Disposition tactile : commandes rares dépliées sous la barre du haut. */
  let options = $state(false);
  // web:fin
  let minuterieBarres: ReturnType<typeof setTimeout> | undefined;
  function montrerBarres() {
    barres = true;
    clearTimeout(minuterieBarres);
    if (import.meta.env.MODE === 'web' && ecran.mobile && barresTenues) return;
    minuterieBarres = setTimeout(() => {
      const focus = document.activeElement;
      // Au doigt, « survol » veut seulement dire que le dernier toucher était là.
      if (((import.meta.env.MODE === 'web' && ecran.mobile) || !surBarre) && !(focus instanceof HTMLSelectElement)) barres = false;
    }, DELAI_BARRES);
  }

  /** Barres : restent visibles tant que la souris ou le focus clavier y est. Écouteurs posés par
   *  attachement (une barre d'outils ARIA n'est pas elle-même focalisable). */
  function survolBarre(el: HTMLElement) {
    const entre = () => (surBarre = true);
    const sort = () => (surBarre = false);
    el.addEventListener('pointerenter', entre);
    el.addEventListener('pointerleave', sort);
    el.addEventListener('focusin', montrerBarres);
    return () => {
      el.removeEventListener('pointerenter', entre);
      el.removeEventListener('pointerleave', sort);
      el.removeEventListener('focusin', montrerBarres);
    };
  }

  // ── Loupe ──
  let loupe = $state(false);
  let loupeVue = $state<{ x: number; y: number; index: number; l: number; h: number; rx: number; ry: number } | null>(null);
  function suivreLoupe(e: PointerEvent) {
    if (!loupe) return;
    const cible = (document.elementsFromPoint(e.clientX, e.clientY) as HTMLElement[]).find((el) => el.dataset?.page);
    if (!cible) {
      loupeVue = null;
      return;
    }
    const r = cible.getBoundingClientRect();
    loupeVue = {
      x: e.clientX, y: e.clientY, index: Number(cible.dataset.page), l: r.width, h: r.height,
      rx: (e.clientX - r.left) / r.width, ry: (e.clientY - r.top) / r.height,
    };
  }

  // ── Souris : clic (tiers gauche/droit), clic droit, glisser quand zoomé ──
  let appui: { x: number; y: number; gauche: number; haut: number; deplace: boolean; id: number } | null = null;
  let glisse = $state(false);
  function pointeurBas(e: PointerEvent) {
    if (import.meta.env.MODE === 'web' && ecran.mobile && e.pointerType !== 'mouse') return; // lib/web/gestesLecteur.ts
    if (e.button !== 0 || !scene) return;
    appui = { x: e.clientX, y: e.clientY, gauche: scene.scrollLeft, haut: scene.scrollTop, deplace: false, id: e.pointerId };
  }
  function pointeurBouge(e: PointerEvent) {
    if (!(import.meta.env.MODE === 'web' && ecran.mobile && e.pointerType !== 'mouse')) montrerBarres();
    suivreLoupe(e);
    if (!appui || !scene || e.pointerId !== appui.id) return;
    const dx = e.clientX - appui.x;
    const dy = e.clientY - appui.y;
    if (!appui.deplace && Math.hypot(dx, dy) > 4 && defilable) {
      appui.deplace = true;
      scene.setPointerCapture(e.pointerId);
    }
    if (appui.deplace) {
      glisse = true;
      scene.scrollLeft = appui.gauche - dx;
      scene.scrollTop = appui.haut - dy;
    }
  }
  function pointeurHaut(e: PointerEvent) {
    if (!appui || e.pointerId !== appui.id) return;
    const { deplace } = appui;
    appui = null;
    glisse = false;
    if (scene?.hasPointerCapture(e.pointerId)) scene.releasePointerCapture(e.pointerId);
    if (deplace || !scene) return;
    // Tiers gauche / droit de la vue : page précédente / suivante (inversé en manga), centre : rien.
    const r = scene.getBoundingClientRect();
    const rel = (e.clientX - r.left) / r.width;
    const inverse = manga && mode !== 'defilement';
    if (rel > 0.67) inverse ? reculer() : avancer();
    else if (rel < 0.33) inverse ? avancer() : reculer();
  }
  function menuContextuel(e: MouseEvent) {
    e.preventDefault();
    if (import.meta.env.MODE === 'web' && ecran.mobile && (e as PointerEvent).pointerType !== 'mouse') return; // appui long
    reculer();
  }

  let derniereMolette = 0;
  function molette(e: WheelEvent) {
    if (e.ctrlKey) {
      e.preventDefault();
      const r = scene!.getBoundingClientRect();
      void zoomer(zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1), e.clientX - r.left, e.clientY - r.top);
      return;
    }
    if (mode === 'defilement' || defilable) return; // défilement natif
    e.preventDefault();
    if (e.deltaY === 0 || performance.now() - derniereMolette < DELAI_MOLETTE) return;
    derniereMolette = performance.now();
    if (e.deltaY > 0) avancer();
    else reculer();
  }
  /** Molette non passive (preventDefault pour Ctrl+molette et le changement de page). */
  function ecouterMolette(el: HTMLElement) {
    el.addEventListener('wheel', molette, { passive: false });
    return () => el.removeEventListener('wheel', molette);
  }
  if (import.meta.env.MODE === 'web') {
    const masquer = () => {
      barresTenues = barres = options = false;
      clearTimeout(minuterieBarres);
    };
    $effect(() => {
      if (!ecran.mobile || !scene) return;
      return installerGestes(scene, {
        continu: () => mode === 'defilement',
        manga: () => manga,
        zoom: () => zoom,
        definirZoom: (z) => zoomer(z),
        avancer,
        reculer,
        basculerBarres: () => {
          if (barres) return masquer();
          barresTenues = true;
          montrerBarres();
        },
        masquerBarres: masquer,
        loupe: () => loupe,
      });
    });
    $effect(() => {
      if (ecran.mobile) return untrack(() => retenirRetour(() => void fermer()));
    });
  }

  // ── Clavier (input.rs) ──
  function clavier(e: KeyboardEvent) {
    // Aide ouverte : elle garde le clavier (Échap la ferme, pas le lecteur). Fenêtre Infos ouverte :
    // elle a son propre clavier (le lecteur est enregistré avant elle, il passe donc le premier).
    if (aide) {
      if (['Escape', '?', 'F1'].includes(e.key)) aide = false;
      e.preventDefault();
      return;
    }
    if (infosOuvertes || document.querySelector('dialog[open]')) return;
    if ((!livre || questionReprise) && e.key !== 'Escape') return;
    if (cibleDans(e, 'input, select, textarea') && e.key !== 'Escape') return;
    if (e.altKey || ((e.ctrlKey || e.metaKey) && !['w', 'W'].includes(e.key))) return;
    const continu = mode === 'defilement';
    const pas = (f: number) => scene?.scrollBy({ top: f * sceneH });
    switch (e.key) {
      case 'ArrowRight': if (manga && !continu) reculer(); else avancer(); break;
      case 'ArrowLeft': if (manga && !continu) avancer(); else reculer(); break;
      case 'ArrowDown': pas(0.15); break;
      case 'ArrowUp': pas(-0.15); break;
      case ' ':
        if (continu) pas(e.shiftKey ? -0.9 : 0.9);
        else if (e.shiftKey) reculer();
        else avancer();
        break;
      case 'PageDown': if (continu) pas(0.9); else avancer(); break;
      case 'PageUp': if (continu) pas(-0.9); else reculer(); break;
      case 'Backspace': reculer(); break;
      case 'Home': void aller(0); break;
      case 'End': allerA(visibles.length - 1); break;
      case 'Escape': if (pleinEcranActif) void basculerPleinEcran(); else void fermer(); break;
      case 'w': case 'W': if (e.ctrlKey || e.metaKey) void fermer(); else return; break;
      case 'F11': case 'f': case 'F': void basculerPleinEcran(); break;
      case '1': changerAjustement('meilleur'); break;
      case '2': changerAjustement('largeur'); break;
      case '3': changerAjustement('hauteur'); break;
      case '4': changerAjustement('reelle'); break;
      case 'd': case 'D': changerMode(mode === 'double' ? 'simple' : 'double'); break;
      case 'v': case 'V': changerMode(mode === 'defilement' ? 'simple' : 'defilement'); break;
      case 'm': case 'M': basculerManga(); break;
      case 't': case 'T': miniatures = !miniatures; break;
      // `L` : loupe (la liste de lecture d'egui est ici la bibliothèque ; voir RACCOURCIS_LECTEUR).
      case 'l': case 'L': loupe = !loupe; if (!loupe) loupeVue = null; break;
      case 'i': case 'I': ouvrirInfos(); break;
      case 'e': case 'E': ouvrirExtraction(); break;
      case '?': case 'F1': aide = true; break;
      case '+': case '=': void zoomer(zoom * 1.25); break;
      case '-': void zoomer(zoom / 1.25); break;
      case '0': void zoomer(1); break;
      default: return;
    }
    e.preventDefault();
  }

  // ── Préchargement : planches voisines décodées hors écran ──
  // Demandés avec `p=1` (`urlPrechargement`) et seulement une fois la planche à l'écran arrivée :
  // pendant une navigation rapide, rien ne passe devant la page affichée, et les préchargements
  // d'une planche quittée sont retirés avant d'avoir été demandés (recette tauri-v1.0.6).
  const planchePrete = $derived(
    positions.every((k) => {
      const index = visibles[k];
      return index === undefined || pagesEnErreur.has(index) || affichagesPrets.has(url(index));
    }),
  );
  const precharges = $derived.by(() => {
    if (!livre || visibles.length === 0) return [] as number[];
    const liste: number[] = [];
    if (mode === 'defilement') return liste; // la colonne charge déjà ses voisines
    if (!planchePrete) return liste;
    let p: number | null = position;
    for (let k = 0; k < PRECHARGE_APRES && p !== null; k++) {
      p = suivante(ctx, p);
      if (p !== null) for (const q of planche(ctx, p)) liste.push(visibles[q]);
    }
    p = position;
    for (let k = 0; k < PRECHARGE_AVANT && p !== null; k++) {
      p = precedente(ctx, p);
      if (p !== null) for (const q of planche(ctx, p)) liste.push(visibles[q]);
    }
    return liste;
  });

  /** Suit le chargement d'une image : dimensions réelles (détection des pages doubles) et erreurs.
   *  `prechargement` : image de préchargement (`p=1`) ; son échec ne marque pas la page illisible
   *  (la page affichée fera sa propre requête). */
  function suivreImage(index: number, prechargement = false) {
    return (img: HTMLImageElement) => {
      const charge = () => {
        if (img.naturalWidth > 0) {
          // Attribut tel qu'écrit (pas l'URL normalisée de `img.src`) : c'est la clé des ensembles.
          const src = img.getAttribute('src') ?? '';
          if (prechargement) prechargesArrives.add(src);
          else affichagesPrets.add(urlSansPrechargement(src));
          const d = { largeur: img.naturalWidth, hauteur: img.naturalHeight };
          const avant = dimsChargees.get(index);
          if (!avant || avant.largeur !== d.largeur || avant.hauteur !== d.hauteur) {
            // Seul le rapport largeur/hauteur compte (l'image peut être réduite par ?l=).
            const connue = dimsBrutes(index);
            if (Math.abs(connue.largeur / connue.hauteur - d.largeur / d.hauteur) > 0.01) dimsChargees.set(index, d);
          }
          // Le backend réduit à `?l=` pixels de large : la taille n'est exacte que si l'image est
          // plus étroite que la demande (ou demandée en taille d'origine).
          const demande = Number(/[?&]l=(\d+)/.exec(img.currentSrc || img.src)?.[1] ?? 0);
          if (demande === 0 || img.naturalWidth < demande) taillesReelles.set(index, d);
          pagesEnErreur.delete(index);
        }
      };
      const echec = () => {
        if (prechargement) return;
        affichagesPrets.add(urlSansPrechargement(img.getAttribute('src') ?? ''));
        pagesEnErreur.add(index);
      };
      if (img.complete && img.naturalWidth > 0) charge();
      img.addEventListener('load', charge);
      img.addEventListener('error', echec);
      return () => {
        img.removeEventListener('load', charge);
        img.removeEventListener('error', echec);
      };
    };
  }
  function decoder(img: HTMLImageElement) {
    img.decode?.().catch(() => { /* erreur gérée par suivreImage */ });
  }

  // ── Miniatures ──
  let bandeau = $state<HTMLDivElement>();
  /** Tentatives déjà faites par miniature (clé `jeton:index`) : une miniature en erreur est
   *  redemandée après `DELAIS_REESSAI_MINIATURE[n]`, puis abandonnée. */
  const essaisMiniatures = new SvelteMap<string, number>();
  const cleMiniature = (index: number) => `${livre?.jeton ?? ''}:${index}`;
  function urlMiniature(index: number): string {
    return urlAvecTentative(url(index, LARGEUR_MINIATURE), essaisMiniatures.get(cleMiniature(index)) ?? 0);
  }
  /** Redemande une miniature en erreur (nouvelle URL après un délai croissant, quelques fois). */
  function reessayerMiniature(index: number) {
    return (img: HTMLImageElement) => {
      let minuteur: ReturnType<typeof setTimeout> | undefined;
      const echec = () => {
        const cle = cleMiniature(index);
        const n = essaisMiniatures.get(cle) ?? 0;
        if (n >= DELAIS_REESSAI_MINIATURE.length) return;
        clearTimeout(minuteur);
        minuteur = setTimeout(() => essaisMiniatures.set(cle, n + 1), DELAIS_REESSAI_MINIATURE[n]);
      };
      img.addEventListener('error', echec);
      return () => {
        clearTimeout(minuteur);
        img.removeEventListener('error', echec);
      };
    };
  }
  $effect(() => {
    const p = position;
    if (!miniatures || !bandeau) return;
    const m = bandeau.querySelector<HTMLElement>(`[data-miniature="${p}"]`);
    if (!m) return;
    // Pas de scrollIntoView : il fait défiler TOUS les ancêtres, y compris le cadre du lecteur
    // (overflow masqué mais défilable par script). Bandeau bas rétracté (translateY(100%)), la
    // miniature est sous la fenêtre : tout le lecteur remontait de la hauteur du bandeau et le
    // haut de la page était coupé (recette tauri-v0.7.1, anomalie lecteur). On ne fait défiler
    // que le bandeau, horizontalement, pour centrer la miniature.
    const b = bandeau.getBoundingClientRect();
    const r = m.getBoundingClientRect();
    bandeau.scrollLeft += r.left + r.width / 2 - (b.left + b.width / 2);
  });

  /** Garde-fou : le cadre du lecteur ne doit jamais défiler (focus d'un élément d'un bandeau
   *  rétracté, etc.) ; seule la scène défile. */
  function cadreFixe() {
    if (racine && (racine.scrollTop !== 0 || racine.scrollLeft !== 0)) {
      racine.scrollTop = 0;
      racine.scrollLeft = 0;
    }
  }

  // ── Reprise : la bibliothèque et ce poste n'ont pas retenu la même page (windows.rs,
  // `resume_window` de la version egui) ──
  let questionReprise = $state<{ bibliotheque: number; poste: number } | null>(null);
  let toujoursCeChoix = $state(false);
  let boutonReprise = $state<HTMLButtonElement>();

  /** Affiche le livre à partir de la page `index` (numéro de page du livre). */
  async function demarrer(index: number) {
    if (!livre) return;
    const vis = pagesVisibles(livre.pages, livre.nbPages);
    dernierEnvoi = `${vis[positionDe(vis, index)]}/false`;
    await tick();
    const depart = mode === 'defilement' ? positionDe(vis, index) : debutPlanche(ctx, positionDe(vis, index));
    // Reprise en cours de livre : rien n'est noté avant d'avoir quitté cette page (voir `pageDepart`).
    // Ouverture au début : comportement inchangé (un livre d'une seule planche peut être « terminé »).
    pageDepart = index > 0 ? (vis[depart] ?? null) : null;
    void aller(depart);
    racine?.focus();
  }

  function choisirReprise(index: number, choix?: Exclude<ChoixReprise, 'demander'>) {
    questionReprise = null;
    if (toujoursCeChoix && choix) enregistrerReglagesLecteur({ reprise: choix });
    void demarrer(index);
  }

  // ── Ouverture ──
  // Titre de la fenêtre : « <livre> — ComicRust » (lib/fenetre.ts), retiré à la fermeture du lecteur.
  $effect(() => definirLivreOuvert(livre?.titre ?? null));

  onMount(() => {
    signalerLecteur(true);
    // Tout le reste de l'application est inerte tant que le lecteur est affiché (focus piégé, B2).
    const leverIsolement = racine ? isoler(racine) : () => {};
    racine?.focus();
    montrerBarres();
    let vivant = true;
    ('id' in source ? ouvrirLivre(source.id) : ouvrirFichier(source.chemin))
      .then(async (l) => {
        if (!vivant) {
          void fermerLivre(l.jeton).catch(() => {});
          return;
        }
        manga = l.manga || (memo.manga ?? false);
        livre = l;
        void recents.ajouter(l.fichier);
        const autre = l.pageRepriseComicrack;
        if (autre === undefined || autre === l.pageReprise) return demarrer(l.pageReprise);
        const reprise = memo.reprise ?? 'demander';
        if (reprise === 'comicrack') return demarrer(autre);
        if (reprise === 'comicrust') return demarrer(l.pageReprise);
        // Rien n'est envoyé tant que la page n'est pas choisie (page de départ inconnue).
        dernierEnvoi = `${l.pageReprise}/false`;
        questionReprise = { bibliotheque: autre, poste: l.pageReprise };
        await tick();
        boutonReprise?.focus();
      })
      .catch((e) => {
        erreur = messageErreur(e);
        // Comme egui (events.rs) : un fichier qui ne s'ouvre pas quitte les récents.
        if ('chemin' in source) void recents.retirer(source.chemin);
      });
    const quitter = () => void envoyerAvancement();
    const pleinEcranDoc = () => {
      if (!document.fullscreenElement && pleinEcranActif && !('__TAURI_INTERNALS__' in window)) pleinEcranActif = false;
    };
    window.addEventListener('pagehide', quitter);
    document.addEventListener('fullscreenchange', pleinEcranDoc);
    return () => {
      vivant = false;
      leverIsolement();
      signalerLecteur(false);
      definirLivreOuvert(null);
      // Lecteur démonté sans passer par `fermer` (autre livre ouvert à sa place, vue quittée) :
      // même fin de séance (enregistrement puis rafraîchissement du Détail).
      void terminer();
      clearTimeout(minuterieBarres);
      clearTimeout(minuterieAvis);
      clearTimeout(minuterieAvancement);
      window.removeEventListener('pagehide', quitter);
      document.removeEventListener('fullscreenchange', pleinEcranDoc);
    };
  });

  const libellePage = $derived.by(() => {
    if (visibles.length === 0) return '';
    const nums = [...positions].sort((a, b) => a - b).map((k) => k + 1);
    return `${nums.length > 1 ? 'Pages' : 'Page'} ${nums.join('-')} / ${visibles.length}`;
  });
  /** Barre d'état (status_bar.rs d'egui) : format, page(s), taille de l'image de la page courante. */
  const tailleCourante = $derived.by(() => {
    const index = visibles[position];
    if (index === undefined) return '';
    const p = infos.get(index);
    const d = taillesReelles.get(index) ?? (p?.largeur && p?.hauteur ? { largeur: p.largeur, hauteur: p.hauteur } : undefined);
    return d ? libelleTaille(d) : '';
  });
  const AJUSTEMENTS: Array<{ id: Ajustement; titre: string }> = [
    { id: 'meilleur', titre: 'Page entière (1)' },
    { id: 'largeur', titre: 'Largeur (2)' },
    { id: 'hauteur', titre: 'Hauteur (3)' },
    { id: 'reelle', titre: 'Taille réelle (4)' },
  ];
</script>

<svelte:window onkeydown={clavier} bind:innerWidth={largeurFenetre} />

{#snippet image(index: number, largeur: number, hauteur: number, l: number)}
  {@const r = rotation(index)}
  {@const quart = ((r % 180) + 180) % 180 === 90}
  <img
    src={urlAffichee(index, l)}
    alt="Page {index + 1}"
    draggable="false"
    decoding="async"
    style:width="{quart ? hauteur : largeur}px"
    style:height="{quart ? largeur : hauteur}px"
    style:transform={r ? `translate(-50%, -50%) rotate(${r}deg)` : 'translate(-50%, -50%)'}
    {@attach suivreImage(index)}
  />
{/snippet}

{#snippet page(index: number, largeur: number, hauteur: number)}
  <div class="page" data-page={index} style:width="{largeur}px" style:height="{hauteur}px">
    {#if pagesEnErreur.has(index)}
      <span class="illisible"><Icone nom="avertissement" /> Page {index + 1} illisible</span>
    {:else}
      <span class="attente">Chargement…</span>
      {@render image(index, largeur, hauteur, largeurL)}
    {/if}
  </div>
{/snippet}

<div
  class="lecteur"
  class:sans-curseur={!barres && !loupe}
  bind:this={racine}
  tabindex="-1"
  role="dialog"
  aria-modal="true"
  aria-label="Lecteur{livre ? ' : ' + livre.titre : ''}"
  data-testid="lecteur"
  data-mode={mode}
  data-manga={manga}
  data-position={position}
  onscroll={cadreFixe}
>
  {#if erreur}
    <div class="message erreur" role="alert">
      <p>Impossible d'ouvrir ce livre : {erreur}</p>
      <button onclick={() => void fermer()}>Fermer</button>
    </div>
  {:else if !livre}
    <p class="message">Ouverture du livre…</p>
  {:else if visibles.length === 0}
    <div class="message">
      <p>Ce livre ne contient aucune page lisible.</p>
      <button onclick={() => void fermer()}>Fermer</button>
    </div>
  {:else}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="scene"
      class:defilable
      class:glisse
      class:loupe-active={loupe}
      bind:this={scene}
      bind:clientWidth={sceneL}
      bind:clientHeight={sceneH}
      onpointerdown={pointeurBas}
      onpointermove={pointeurBouge}
      onpointerup={pointeurHaut}
      onpointercancel={() => { appui = null; glisse = false; }}
      onpointerleave={() => (loupeVue = null)}
      oncontextmenu={menuContextuel}
      onscroll={surDefilement}
      {@attach ecouterMolette}
      data-testid="scene"
    >
      {#if mode === 'defilement'}
        <div class="colonne" style:height="{colonne.total}px" style:width="{Math.max(colonne.largeur, sceneL)}px">
          {#each visibles as index, k (index)}
            {@const t = colonne.tailles[k]}
            <div class="case" style:top="{colonne.hauts[k]}px" style:width="{t.largeur}px" style:height="{t.hauteur}px">
              {#if k >= plageDefilement.a && k <= plageDefilement.b}
                {@render page(index, t.largeur, t.hauteur)}
              {:else}
                <div class="page vide" style:width="{t.largeur}px" style:height="{t.hauteur}px"></div>
              {/if}
            </div>
          {/each}
        </div>
      {:else}
        <div class="plan" style:width="{Math.max(disposition.largeur, sceneL)}px" style:height="{Math.max(disposition.hauteur, sceneH)}px">
          <div class="planche" style:width="{disposition.largeur}px" style:height="{disposition.hauteur}px">
            {#each disposition.pages as p (p.index)}
              {@render page(p.index, p.largeur, p.hauteur)}
            {/each}
          </div>
        </div>
      {/if}
    </div>

    <div class="prechargement" aria-hidden="true">
      {#each precharges as index (index)}
        <img src={urlPrechargement(url(index))} alt="" decoding="async" {@attach suivreImage(index, true)} {@attach decoder} />
      {/each}
    </div>

    {#if loupe && loupeVue}
      {@const g = grossissement}
      <div
        class="loupe"
        style:left="{loupeVue.x - TAILLE_LOUPE / 2}px"
        style:top="{loupeVue.y - TAILLE_LOUPE / 2}px"
        style:width="{TAILLE_LOUPE}px"
        style:height="{TAILLE_LOUPE}px"
        data-testid="loupe"
      >
        <div
          class="page"
          style:width="{loupeVue.l * g}px"
          style:height="{loupeVue.h * g}px"
          style:left="{TAILLE_LOUPE / 2 - loupeVue.rx * loupeVue.l * g}px"
          style:top="{TAILLE_LOUPE / 2 - loupeVue.ry * loupeVue.h * g}px"
        >
          {@render image(loupeVue.index, loupeVue.l * g, loupeVue.h * g, largeurL)}
        </div>
      </div>
    {/if}
  {/if}

  {#if questionReprise && livre}
    {@const q = questionReprise}
    <div class="reprise" role="alertdialog" aria-modal="true" aria-labelledby="titre-reprise" aria-describedby="texte-reprise" data-testid="question-reprise">
      <h2 id="titre-reprise">Reprendre la lecture</h2>
      <p class="nom">{livre.titre}</p>
      <p id="texte-reprise">La bibliothèque et ce poste n'ont pas retenu la même page :</p>
      <button bind:this={boutonReprise} onclick={() => choisirReprise(q.bibliotheque, 'comicrack')} data-testid="reprise-bibliotheque"><Icone nom="livre-ouvert" /> Page {q.bibliotheque + 1} — lue dans la bibliothèque</button>
      <button onclick={() => choisirReprise(q.poste, 'comicrust')} data-testid="reprise-poste"><Icone nom="livre-ouvert" /> Page {q.poste + 1} — lue dans ComicRust (ce poste)</button>
      <button onclick={() => choisirReprise(0)}><Icone nom="debut" /> Depuis le début</button>
      <label><input type="checkbox" bind:checked={toujoursCeChoix} /> Toujours faire ce choix</label>
      <button onclick={() => void fermer()}>Annuler</button>
    </div>
  {/if}

  {#if avis}
    <p class="avis" role="status" data-testid="avis-lecteur">{avis}</p>
  {/if}

  {#if aide}
    <div class="aide" role="dialog" aria-modal="true" aria-label="Raccourcis du lecteur" data-testid="aide-lecteur">
      <h2>Raccourcis du lecteur</h2>
      <dl>
        {#each RACCOURCIS_LECTEUR as r (r.touches)}
          <dt>{r.touches}</dt><dd>{r.effet}</dd>
        {/each}
      </dl>
      <!-- web:debut -->
      {#if ecran.mobile}<AideGestes />{/if}
      <!-- web:fin -->
      <button onclick={() => { aide = false; racine?.focus(); }}>Fermer (Échap)</button>
    </div>
  {/if}

  {#if extractionOuverte && livre}
    <DialogExtraction {livre} {visibles} affichees={positions} onfermer={extractionFermee} />
  {/if}

  {#if infosOuvertes && livre}
    {#if livre.id}
      <DialogInfos ids={[livre.id]} onfermer={infosFermees} />
    {:else}
      <!-- Fichier hors bibliothèque : pas de fiche à éditer, comme la fenêtre « Informations » d'egui. -->
      <dialog use:modale={{ ouvrirAuMontage: true, fermer: infosFermees }} aria-labelledby="titre-infos-fichier" data-testid="infos-fichier">
        <h2 id="titre-infos-fichier">Informations</h2>
        <dl class="infos-fichier">
          <dt>Fichier</dt><dd>{livre.fichier}</dd>
          <dt>Format</dt><dd>{livre.format}</dd>
          <dt>Pages</dt><dd>{livre.nbPages}</dd>
        </dl>
        <p><button onclick={infosFermees}>Fermer</button></p>
      </dialog>
    {/if}
  {/if}

  <header
    class="barre haut"
    class:cachee={!barres}
    {@attach survolBarre}
    role="toolbar"
    aria-label="Outils du lecteur"
  >
    <button onclick={() => void fermer()} title="Fermer le lecteur (Échap)" aria-label="Fermer le lecteur" data-testid="fermer-lecteur"><Icone nom="fermer" /></button>
    <span class="titre" title={livre?.titre}>{livre?.titre ?? ''}</span>
    <span class="numero" data-testid="numero-page">{libellePage}</span>
    <span class="espace"></span>
    <!-- web:debut -->
    {#if ecran.mobile}
      <button type="button" class="plus-options" class:actif={options} aria-expanded={options} aria-label="Réglages de lecture"
        onclick={() => { options = !options; barresTenues = true; montrerBarres(); }} data-testid="options-lecteur"><Icone nom="reglages" taille={20} /></button>
    {/if}
    <!-- web:fin -->
    <div class="groupe-boutons" role="group" aria-label="Mode d'affichage">
      <button aria-pressed={mode === 'simple'} class:actif={mode === 'simple'} onclick={() => changerMode('simple')} title="Page simple"><Icone nom="page" /> Page</button>
      <button aria-pressed={mode === 'double'} class:actif={mode === 'double'} onclick={() => changerMode('double')} title="Double page (D)"><Icone nom="double-page" /> Double</button>
      <button aria-pressed={mode === 'defilement'} class:actif={mode === 'defilement'} onclick={() => changerMode('defilement')} title="Défilement vertical continu (V)"><Icone nom="defilement" /> Défilement</button>
    </div>
    {#if mode === 'double'}
      <button aria-pressed={couvertureSeule} class:actif={couvertureSeule} onclick={() => (couvertureSeule = !couvertureSeule)} title="Couverture affichée seule en double page">Couv. seule</button>
    {/if}
    <select value={ajustement} onchange={(e) => changerAjustement(e.currentTarget.value as Ajustement)} aria-label="Ajustement" data-testid="ajustement">
      {#each AJUSTEMENTS as a (a.id)}<option value={a.id}>{a.titre}</option>{/each}
    </select>
    <button aria-pressed={manga} class:actif={manga} onclick={basculerManga} title="Sens manga, de droite à gauche (M)"><Icone nom="fleche-gauche" /> Manga</button>
    <div class="groupe-boutons" role="group" aria-label="Zoom">
      <button onclick={() => void zoomer(zoom / 1.25)} title="Zoom arrière (−, Ctrl+molette)" aria-label="Zoom arrière">−</button>
      <button onclick={() => void zoomer(1)} title="Zoom 100 % (0)" data-testid="zoom">{Math.round(zoom * 100)} %</button>
      <button onclick={() => void zoomer(zoom * 1.25)} title="Zoom avant (+, Ctrl+molette)" aria-label="Zoom avant">+</button>
    </div>
    <button aria-pressed={loupe} class:actif={loupe} onclick={() => { loupe = !loupe; loupeVue = null; }} title="Loupe (L)" aria-label="Loupe"><Icone nom="recherche" /></button>
    {#if loupe}
      <label class="outil" title="Grossissement de la loupe">×{grossissement}<input type="range" min="1.5" max="6" step="0.5" bind:value={grossissement} aria-label="Grossissement de la loupe" /></label>
    {/if}
    <button aria-pressed={miniatures} class:actif={miniatures} onclick={() => (miniatures = !miniatures)} title="Miniatures (T)" aria-label="Miniatures"><Icone nom="grille" /></button>
    <button onclick={ouvrirInfos} title="Infos du livre (I)" aria-label="Infos du livre" data-testid="bouton-infos"><Icone nom="info" /></button>
    <button onclick={ouvrirExtraction} title="Extraire des pages vers un dossier (E)" aria-label="Extraire des pages" data-testid="bouton-extraire"><Icone nom="dossier" /></button>
    <button aria-pressed={pleinEcranActif} class:actif={pleinEcranActif} onclick={() => void basculerPleinEcran()} title="Plein écran (F, F11)" aria-label="Plein écran"><Icone nom="plein-ecran" /></button>
    <button onclick={() => (aide = true)} title="Raccourcis du lecteur (?)" aria-label="Aide du lecteur" data-testid="bouton-aide">?</button>
  </header>

  {#if livre && visibles.length > 0}
    <footer class="barre bas" class:cachee={!barres} {@attach survolBarre}>
      {#if miniatures}
        <div class="miniatures" bind:this={bandeau} dir={manga ? 'rtl' : 'ltr'} data-testid="miniatures">
          {#each visibles as index, k (index)}
            <button
              class="miniature"
              class:courante={positions.includes(k)}
              data-miniature={k}
              onclick={() => allerA(k)}
              title="Page {k + 1}"
              aria-label="Aller à la page {k + 1}"
              aria-current={positions.includes(k) ? 'page' : undefined}
            >
              <!-- Cadre fixe : une page tournée de 90/270° garde ses proportions (largeur et
                   hauteur échangées avant rotation) sans déborder (recette tauri-v0.3.0 E-03). -->
              <span class="cadre-miniature">
                <!-- Miniature de la page courante chargée tout de suite (eager) : demandée avant
                     les autres, chargées à l'approche de la zone visible (lazy). -->
                <img src={urlMiniature(index)} alt="" loading={positions.includes(k) ? 'eager' : 'lazy'}
                  decoding="async" draggable="false" {@attach reessayerMiniature(index)}
                  class:quart={rotation(index) % 180 === 90}
                  style:transform="translate(-50%, -50%) rotate({rotation(index)}deg)" />
              </span>
              <span>{k + 1}</span>
            </button>
          {/each}
        </div>
      {/if}
      <div class="etat" data-testid="barre-etat">
        <span class="fmt" data-testid="etat-format">{livre.format}</span>
        <span data-testid="etat-pages">{libellePage}</span>
        {#if tailleCourante}<span data-testid="etat-taille">{tailleCourante}</span>{/if}
      </div>
      <div class="curseur">
        <button onclick={() => (manga && mode !== 'defilement' ? avancer() : reculer())} title={manga ? 'Page suivante' : 'Page précédente'} aria-label={manga ? 'Page suivante' : 'Page précédente'}><Icone nom="chevron-gauche" /></button>
        <input
          type="range"
          min="1"
          max={visibles.length}
          value={position + 1}
          dir={manga && mode !== 'defilement' ? 'rtl' : 'ltr'}
          oninput={(e) => allerA(Number(e.currentTarget.value) - 1)}
          aria-label="Page"
          aria-valuetext={libellePage}
          data-testid="curseur-page"
        />
        <button onclick={() => (manga && mode !== 'defilement' ? reculer() : avancer())} title={manga ? 'Page précédente' : 'Page suivante'} aria-label={manga ? 'Page précédente' : 'Page suivante'}><Icone nom="chevron-droit" /></button>
      </div>
    </footer>
  {/if}
</div>

<style>
  /* Fond du lecteur : variable facultative --cr-fond-lecteur (repli sur --cr-fond). */
  /* overflow: clip (et non hidden) : le cadre n'est pas un conteneur défilable, aucun
     scrollIntoView ni focus ne peut le décaler (repli hidden + garde-fou cadreFixe). */
  .lecteur {
    position: fixed; inset: 0; z-index: 50; overflow: hidden; overflow: clip; outline: none;
    background: var(--cr-fond-lecteur); color: var(--cr-texte);
  }
  .lecteur.sans-curseur .scene { cursor: none; }
  .message { position: absolute; inset: 0; display: grid; place-content: center; justify-items: center; gap: 12px; color: var(--cr-texte-discret); margin: 0; }
  .message.erreur { color: var(--cr-erreur); }
  .reprise {
    position: absolute; z-index: 3; left: 50%; top: 50%; transform: translate(-50%, -50%);
    display: grid; gap: 8px; min-width: min(420px, calc(100vw - 32px)); padding: 18px 20px;
    background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon);
    box-shadow: var(--cr-ombre-forte);
  }
  .reprise h2 { margin: 0; font-size: 18px; }
  .reprise p { margin: 0; }
  .reprise .nom { font-weight: 600; }
  .reprise button { text-align: left; }
  .reprise label { display: flex; align-items: center; gap: 6px; color: var(--cr-texte-discret); }
  .scene {
    position: absolute; inset: 0; overflow: auto; user-select: none; touch-action: none;
    scrollbar-color: var(--cr-bordure) transparent;
  }
  .scene.defilable { cursor: grab; }
  .scene.glisse { cursor: grabbing; }
  .scene.loupe-active { cursor: crosshair; }
  .plan { display: flex; align-items: center; justify-content: center; }
  .planche { display: flex; flex: none; }
  .colonne { position: relative; }
  .case { position: absolute; left: 50%; transform: translateX(-50%); }
  .page {
    position: relative; flex: none; overflow: hidden;
    background: color-mix(in srgb, var(--cr-fond-panneau) 60%, transparent);
  }
  .page.vide { background: color-mix(in srgb, var(--cr-fond-panneau) 35%, transparent); }
  .page img { position: absolute; left: 50%; top: 50%; display: block; max-width: none; }
  .attente, .illisible {
    position: absolute; inset: 0; display: grid; place-content: center; font-size: 15px; color: var(--cr-texte-discret);
  }
  .illisible { color: var(--cr-erreur); border: 1px solid var(--cr-erreur); margin: 8px; border-radius: var(--cr-rayon); }
  .prechargement { position: absolute; left: -10000px; top: 0; width: 1px; height: 1px; overflow: hidden; pointer-events: none; }
  .prechargement img { width: 1px; height: 1px; }
  .loupe {
    position: fixed; z-index: 3; overflow: hidden; pointer-events: none; border-radius: 50%;
    border: 3px solid var(--cr-accent); box-shadow: var(--cr-ombre); background: var(--cr-fond);
  }
  .loupe .page { position: absolute; background: none; }

  .barre {
    position: absolute; left: 0; right: 0; z-index: 2; display: flex; align-items: center; gap: 8px; padding: 6px 10px;
    background: color-mix(in srgb, var(--cr-fond-panneau) 92%, transparent); color: var(--cr-texte);
    box-shadow: var(--cr-ombre); transition: opacity 0.2s, transform 0.2s;
  }
  .barre.haut { top: 0; flex-wrap: wrap; border-bottom: 1px solid var(--cr-bordure); }
  .barre.bas { bottom: 0; flex-direction: column; align-items: stretch; border-top: 1px solid var(--cr-bordure); }
  .barre.haut.cachee { opacity: 0; transform: translateY(-100%); pointer-events: none; }
  .barre.bas.cachee { opacity: 0; transform: translateY(100%); pointer-events: none; }
  .titre { flex: 0 1 auto; min-width: 60px; font-weight: 600; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .numero { color: var(--cr-texte-discret); font-variant-numeric: tabular-nums; white-space: nowrap; }
  .espace { flex: 1 0 0; }
  .barre.haut button, .barre.haut select { padding: 4px 9px; }
  .outil { display: flex; align-items: center; gap: 4px; color: var(--cr-texte-discret); }
  .outil input { width: 80px; accent-color: var(--cr-accent); }
  .groupe-boutons { display: flex; }
  .groupe-boutons button { border-radius: 0; margin-left: -1px; }
  .groupe-boutons button:first-child { border-radius: var(--cr-rayon) 0 0 var(--cr-rayon); margin-left: 0; }
  .groupe-boutons button:last-child { border-radius: 0 var(--cr-rayon) var(--cr-rayon) 0; }
  button.actif { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); }
  button.actif:hover:not(:disabled) { background: var(--cr-accent); }
  .etat { display: flex; gap: 14px; color: var(--cr-texte-discret); font-size: 13px; font-variant-numeric: tabular-nums; }
  .etat .fmt { font-weight: 600; color: var(--cr-texte); }
  .avis {
    position: absolute; z-index: 3; left: 50%; bottom: 90px; transform: translateX(-50%); margin: 0; padding: 8px 14px;
    background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); box-shadow: var(--cr-ombre);
  }
  .aide {
    position: absolute; z-index: 4; left: 50%; top: 50%; transform: translate(-50%, -50%); display: grid; gap: 10px;
    width: min(720px, calc(100vw - 32px)); max-height: calc(100vh - 48px); overflow: auto; padding: 16px 20px;
    background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); box-shadow: var(--cr-ombre-forte);
  }
  .aide h2 { margin: 0; font-size: 18px; }
  .aide dl, .infos-fichier { display: grid; grid-template-columns: max-content 1fr; gap: 6px 16px; margin: 0; }
  .aide dt, .infos-fichier dt { font-weight: 600; }
  .aide dd, .infos-fichier dd { margin: 0; overflow-wrap: anywhere; }
  .curseur { display: flex; align-items: center; gap: 8px; }
  .curseur input { flex: 1; accent-color: var(--cr-accent); }
  .miniatures { display: flex; gap: 6px; overflow-x: auto; padding: 2px 2px 6px; scrollbar-color: var(--cr-bordure) transparent; }
  .miniature {
    flex: none; width: 64px; padding: 2px; display: flex; flex-direction: column; align-items: center; gap: 2px;
    background: var(--cr-fond); font-size: 11px; color: var(--cr-texte-discret);
  }
  .cadre-miniature { position: relative; display: block; width: 58px; height: 84px; overflow: hidden; background: var(--cr-fond-survol); }
  .cadre-miniature img { position: absolute; left: 50%; top: 50%; width: 58px; height: 84px; object-fit: contain; }
  .cadre-miniature img.quart { width: 84px; height: 58px; }
  .miniature.courante { border-color: var(--cr-accent); outline: 2px solid var(--cr-accent); color: var(--cr-texte); }
  /* Contraste élevé de Windows (forced-colors) : états actifs et page courante en couleurs système. */
  @media (forced-colors: active) {
    .barre button.actif { background: Highlight; color: HighlightText; border-color: Highlight; }
    .miniature.courante { outline-color: Highlight; border-color: Highlight; }
  }
</style>
