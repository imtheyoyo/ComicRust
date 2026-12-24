// Gestes du lecteur sur écran tactile, posés sur la scène de `Lecteur.svelte` :
// - page entière : glisser à l'horizontale change de page (sens manga respecté) ;
// - page plus grande que l'écran, ou zoomée : glisser déplace la page et n'en change jamais ;
// - pincer, ou toucher deux fois : zoom autour du point visé ;
// - toucher le centre : commandes ; toucher un côté (page entière) : page précédente ou suivante.
//
// Événements tactiles et non « pointer » : eux seuls permettent de refuser, geste par geste, ceux du
// navigateur (retour par le bord, zoom de page, actualisation). En défilement continu, le défilement
// reste celui du navigateur, avec son inertie.

export interface ContexteGestes {
  /** Mode « défilement continu ». */
  continu: () => boolean;
  manga: () => boolean;
  zoom: () => number;
  /** Fixe le zoom ; résolue quand la page est redessinée. */
  definirZoom: (z: number) => Promise<void>;
  avancer: () => void;
  reculer: () => void;
  basculerBarres: () => void;
  masquerBarres: () => void;
  /** Loupe active : le doigt la promène, les autres gestes attendent. */
  loupe: () => boolean;
}

const SEUIL = 10;
const DELAI_DOUBLE = 260;
const ZOOM_DOUBLE = 2.5;
const ZOOM_MAXIMUM = 6;
const GLISSEMENT_MS = 140;

type Geste = 'rien' | 'attente' | 'page' | 'deplacer' | 'pincer' | 'ignorer';
interface Point { x: number; y: number }
/** Point d'une page, en fractions de sa taille : il reste vrai quand le zoom change. */
interface Repere { index: string; fx: number; fy: number }

const milieu = (t: TouchList): Point => ({ x: (t[0].clientX + t[1].clientX) / 2, y: (t[0].clientY + t[1].clientY) / 2 });
const ecartement = (t: TouchList): number => Math.max(1, Math.hypot(t[0].clientX - t[1].clientX, t[0].clientY - t[1].clientY));

export function installerGestes(scene: HTMLElement, ctx: ContexteGestes): () => void {
  let geste: Geste = 'rien';
  let depart: Point & { t: number } = { x: 0, y: 0, t: 0 };
  let dernier: Point & { t: number } = { x: 0, y: 0, t: 0 };
  /** Positions récentes du doigt : la vitesse est une moyenne, un événement en retard ne la fausse pas. */
  let traces: Array<Point & { t: number }> = [];
  let toucher: (Point & { t: number }) | null = null;
  let attenteToucher: ReturnType<typeof setTimeout> | undefined;
  let inertie = 0;
  let dernierDefilement = 0;
  let pince: { d0: number; c0: Point; z0: number; echelle: number; c: Point; repere: Repere | null } | null = null;
  let vivant = true;

  const contenu = () => scene.querySelector<HTMLElement>('.plan, .colonne');
  const calme = () => matchMedia('(prefers-reduced-motion: reduce)').matches;
  const debordeX = () => scene.scrollWidth > scene.clientWidth + 1;
  const debordeY = () => scene.scrollHeight > scene.clientHeight + 1;
  const zoome = () => ctx.zoom() > 1.01;

  function poser(transformation: string, duree = 0) {
    const el = contenu();
    if (!el) return;
    el.style.transition = duree ? `transform ${duree}ms ease-out` : '';
    el.style.transform = transformation;
  }
  function arreterInertie() {
    cancelAnimationFrame(inertie);
    inertie = 0;
  }

  /** Page la plus proche du point, et place du point dans cette page. */
  function reperer(p: Point): Repere | null {
    let meilleur: { el: HTMLElement; r: DOMRect; d: number } | null = null;
    for (const el of scene.querySelectorAll<HTMLElement>('[data-page]')) {
      const r = el.getBoundingClientRect();
      const d = Math.hypot(Math.max(r.left - p.x, 0, p.x - r.right), Math.max(r.top - p.y, 0, p.y - r.bottom));
      if (!meilleur || d < meilleur.d) meilleur = { el, r, d };
    }
    if (!meilleur) return null;
    const { el, r } = meilleur;
    const borne = (v: number) => Math.min(1, Math.max(0, v));
    return { index: el.dataset.page!, fx: borne((p.x - r.left) / r.width), fy: borne((p.y - r.top) / r.height) };
  }

  /** Applique le zoom en amenant le repère sous le point `p`. */
  async function zoomerSur(z: number, repere: Repere | null, p: Point) {
    await ctx.definirZoom(z);
    if (!vivant) return;
    poser('');
    const el = repere && scene.querySelector<HTMLElement>(`[data-page="${repere.index}"]`);
    if (!el) return;
    const r = el.getBoundingClientRect();
    scene.scrollLeft += r.left + repere.fx * r.width - p.x;
    scene.scrollTop += r.top + repere.fy * r.height - p.y;
  }

  function toucherSimple(p: Point) {
    const r = scene.getBoundingClientRect();
    const rel = (p.x - r.left) / r.width;
    if (ctx.continu() || zoome() || ctx.loupe() || (rel >= 0.28 && rel <= 0.72)) return ctx.basculerBarres();
    ctx.masquerBarres();
    if ((rel > 0.72) !== ctx.manga()) ctx.avancer();
    else ctx.reculer();
  }

  function debut(e: TouchEvent) {
    arreterInertie();
    if (e.touches.length === 2 && geste !== 'ignorer' && !ctx.loupe()) {
      if (e.cancelable) e.preventDefault();
      if (geste === 'page') poser('');
      const c0 = milieu(e.touches);
      pince = { d0: ecartement(e.touches), c0, c: c0, z0: ctx.zoom(), echelle: 1, repere: reperer(c0) };
      geste = 'pincer';
      ctx.masquerBarres();
      return;
    }
    if (e.touches.length !== 1) {
      geste = 'ignorer';
      return;
    }
    // Page à page : aucun geste du navigateur, même parti du bord de l'écran.
    if (!ctx.continu() && e.cancelable) e.preventDefault();
    const t = e.touches[0];
    depart = dernier = { x: t.clientX, y: t.clientY, t: e.timeStamp };
    traces = [depart];
    // Doigt posé pour arrêter un défilement lancé : pas un toucher.
    geste = ctx.continu() && e.timeStamp - dernierDefilement < 90 ? 'ignorer' : 'attente';
  }

  function bouge(e: TouchEvent) {
    if (geste === 'pincer' && pince && e.touches.length >= 2) {
      if (e.cancelable) e.preventDefault();
      const el = contenu();
      if (!el) return;
      pince.c = milieu(e.touches);
      const min = 0.85 / pince.z0;
      pince.echelle = Math.min(ZOOM_MAXIMUM / pince.z0, Math.max(min, ecartement(e.touches) / pince.d0));
      // Aperçu par transformation ; la page n'est redessinée (et redemandée) qu'à la fin du geste.
      poser('');
      const r = el.getBoundingClientRect();
      el.style.transformOrigin = `${pince.c0.x - r.left}px ${pince.c0.y - r.top}px`;
      poser(`translate(${pince.c.x - pince.c0.x}px, ${pince.c.y - pince.c0.y}px) scale(${pince.echelle})`);
      return;
    }
    if (e.touches.length !== 1 || geste === 'rien' || geste === 'ignorer') return;
    const t = e.touches[0];
    const dx = t.clientX - depart.x;
    const dy = t.clientY - depart.y;
    if (geste === 'attente') {
      if (Math.hypot(dx, dy) < SEUIL) return;
      if (ctx.continu()) {
        geste = 'ignorer'; // défilement du navigateur
        ctx.masquerBarres();
        return;
      }
      if (ctx.loupe()) geste = 'ignorer';
      else if (zoome() || debordeX()) geste = 'deplacer';
      else if (Math.abs(dx) > Math.abs(dy)) geste = 'page';
      else geste = debordeY() ? 'deplacer' : 'ignorer';
      if (geste !== 'ignorer') ctx.masquerBarres();
    }
    if (e.cancelable) e.preventDefault();
    if (geste === 'deplacer') {
      scene.scrollLeft -= t.clientX - dernier.x;
      scene.scrollTop -= t.clientY - dernier.y;
    } else if (geste === 'page') {
      const el = contenu();
      if (el) el.style.transformOrigin = '';
      poser(`translateX(${dx}px)`);
    }
    dernier = { x: t.clientX, y: t.clientY, t: e.timeStamp };
    traces.push(dernier);
    if (traces.length > 30) traces.shift();
  }

  /** Vitesse du doigt (px/ms) sur les 100 dernières millisecondes. */
  function vitesse(): Point {
    const a = traces.find((p) => dernier.t - p.t <= 100) ?? dernier;
    const dt = Math.max(16, dernier.t - a.t);
    return { x: (dernier.x - a.x) / dt, y: (dernier.y - a.y) / dt };
  }

  function lancerInertie() {
    let { x, y } = vitesse();
    if (calme() || Math.hypot(x, y) < 0.15) return;
    let avant = performance.now();
    const pas = (t: number) => {
      const dt = Math.min(40, t - avant);
      avant = t;
      scene.scrollLeft -= x * dt;
      scene.scrollTop -= y * dt;
      const frein = Math.exp(-dt / 260);
      x *= frein;
      y *= frein;
      inertie = Math.hypot(x, y) > 0.03 ? requestAnimationFrame(pas) : 0;
    };
    inertie = requestAnimationFrame(pas);
  }

  function finPage(dx: number) {
    const l = scene.clientWidth;
    const v = vitesse().x;
    const rapide = Math.abs(v) > 0.35 && Math.abs(dx) > 30 && Math.sign(v) === Math.sign(dx);
    if (Math.abs(dx) < Math.min(110, l * 0.22) && !rapide) {
      poser('translateX(0)', calme() ? 0 : GLISSEMENT_MS);
      return;
    }
    // Doigt vers la gauche : page suivante ; l'inverse en sens manga.
    const tourner = () => {
      if (!vivant) return;
      if ((dx < 0) !== ctx.manga()) ctx.avancer();
      else ctx.reculer();
      // Après le rendu de la nouvelle page (ou retour en place : début ou fin de liste).
      requestAnimationFrame(() => poser(''));
    };
    if (calme()) {
      tourner();
      return;
    }
    poser(`translateX(${Math.sign(dx) * l}px)`, GLISSEMENT_MS);
    setTimeout(tourner, GLISSEMENT_MS);
  }

  function finPince() {
    const p = pince;
    pince = null;
    if (!p) return;
    const z = p.z0 * p.echelle;
    void zoomerSur(z < 1.06 ? 1 : z, p.repere, p.c);
  }

  function fin(e: TouchEvent) {
    if (geste === 'pincer') {
      if (e.touches.length < 2) {
        finPince();
        geste = e.touches.length ? 'ignorer' : 'rien';
      }
      return;
    }
    if (e.touches.length) return;
    const g = geste;
    geste = 'rien';
    if (g === 'page') finPage(dernier.x - depart.x);
    else if (g === 'deplacer') {
      if (e.timeStamp - dernier.t < 60) lancerInertie();
    } else if (g === 'attente' && e.timeStamp - depart.t < 450) {
      if (e.cancelable) e.preventDefault(); // ni clic simulé, ni zoom du navigateur
      const ici = depart;
      const avant = toucher;
      if (avant && ici.t - avant.t < DELAI_DOUBLE + 60 && Math.hypot(ici.x - avant.x, ici.y - avant.y) < 45) {
        clearTimeout(attenteToucher);
        toucher = null;
        if (!ctx.loupe()) void zoomerSur(zoome() ? 1 : ZOOM_DOUBLE, reperer(ici), ici);
        return;
      }
      toucher = ici;
      clearTimeout(attenteToucher);
      attenteToucher = setTimeout(() => {
        toucher = null;
        toucherSimple(ici);
      }, DELAI_DOUBLE);
    }
  }

  function annule() {
    if (geste === 'pincer') finPince();
    else if (geste === 'page') poser('');
    geste = 'rien';
  }
  const defile = () => (dernierDefilement = performance.now());
  /** Safari : zoom de page à deux doigts, y compris sur les barres du lecteur. */
  const sansZoomDePage = (e: Event) => e.preventDefault();

  scene.addEventListener('touchstart', debut, { passive: false });
  scene.addEventListener('touchmove', bouge, { passive: false });
  scene.addEventListener('touchend', fin, { passive: false });
  scene.addEventListener('touchcancel', annule);
  scene.addEventListener('scroll', defile, { passive: true });
  document.addEventListener('gesturestart', sansZoomDePage, { passive: false });
  return () => {
    vivant = false;
    arreterInertie();
    clearTimeout(attenteToucher);
    scene.removeEventListener('touchstart', debut);
    scene.removeEventListener('touchmove', bouge);
    scene.removeEventListener('touchend', fin);
    scene.removeEventListener('touchcancel', annule);
    scene.removeEventListener('scroll', defile);
    document.removeEventListener('gesturestart', sansZoomDePage);
  };
}
