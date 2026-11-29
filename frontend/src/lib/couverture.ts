/**
 * Couverture **neutre** à la place de l'icône d'image cassée de la WebView, quand le protocole
 * `cr-couv` répond 404 : livre sans fichier (fiche ComicRack seule), fichier introuvable ou
 * illisible. Recette tauri-v1.0.7.
 *
 * Action Svelte unique, posée sur chaque `<img>` de couverture (grille, piles, tableau, panneau
 * de détails, fenêtre Infos) : `<img src={l.urlCouverture} alt="" use:couverture={{ titre, numero,
 * sansFichier: !l.fichier }} />`. Elle ne change pas la structure du DOM (les styles des
 * composants s'appliquent toujours) : à l'échec du chargement, l'image affiche un cadre SVG aux
 * couleurs du thème (fond de panneau, bordure, texte), avec le titre, le numéro et une icône
 * discrète « fichier absent ». En contraste élevé (`forced-colors`), les couleurs sont celles du
 * système (`Canvas`, `CanvasText`, `GrayText`), le système ne modifiant pas les images.
 */

export interface ParamCouverture {
  /** Titre (ou série) affiché dans le cadre. */
  titre?: string;
  numero?: string;
  /** Livre sans fichier : « Fichier absent » ; sinon « Couverture indisponible ». */
  sansFichier?: boolean;
}

/** Attribut posé sur une image qui montre la couverture neutre. */
export const ATTRIBUT_ABSENTE = 'data-couv-absente';

const LARGEUR = 200;
const HAUTEUR = 300;

/** Échappe un texte pour le SVG. */
function xml(s: string): string {
  return s.replace(/[<>&"']/g, (c) => ({ '<': '&lt;', '>': '&gt;', '&': '&amp;', '"': '&quot;', "'": '&apos;' })[c]!);
}

/** Coupe `texte` en au plus `lignes` lignes d'environ `largeur` caractères (points de suspension). */
export function couperTitre(texte: string, largeur = 16, lignes = 3): string[] {
  const mots = texte.trim().split(/\s+/).filter(Boolean);
  const sortie: string[] = [];
  let courante = '';
  for (const mot of mots) {
    const essai = courante ? `${courante} ${mot}` : mot;
    if (essai.length <= largeur || !courante) courante = essai;
    else {
      sortie.push(courante);
      courante = mot;
    }
  }
  if (courante) sortie.push(courante);
  const coupe = sortie.slice(0, lignes).map((l) => (l.length > largeur ? `${l.slice(0, largeur - 1)}…` : l));
  if (sortie.length > lignes) {
    const d = coupe[lignes - 1];
    coupe[lignes - 1] = `${d.length >= largeur ? d.slice(0, largeur - 1) : d}…`;
  }
  return coupe;
}

interface Couleurs { fond: string; bordure: string; texte: string; discret: string; police: string }

/** Couleur calculée d'une expression CSS (variable du thème ou couleur système) dans le document. */
function resoudre(expression: string, repli: string): string {
  if (typeof document === 'undefined' || !document.body) return repli;
  const s = document.createElement('span');
  s.style.display = 'none';
  s.style.color = repli;
  s.style.color = expression;
  document.body.appendChild(s);
  const c = getComputedStyle(s).color;
  s.remove();
  return c || repli;
}

function couleurs(): Couleurs {
  const contraste = typeof matchMedia !== 'undefined' && matchMedia('(forced-colors: active)').matches;
  const police = (typeof document !== 'undefined' && document.body ? getComputedStyle(document.body).fontFamily : '') || 'sans-serif';
  if (contraste) {
    return { fond: resoudre('Canvas', '#000'), bordure: resoudre('CanvasText', '#fff'), texte: resoudre('CanvasText', '#fff'), discret: resoudre('GrayText', '#888'), police };
  }
  return {
    fond: resoudre('var(--cr-fond-panneau, var(--cr-fond))', '#eee'),
    bordure: resoudre('var(--cr-bordure)', '#999'),
    texte: resoudre('var(--cr-texte)', '#222'),
    discret: resoudre('color-mix(in srgb, var(--cr-texte) 55%, transparent)', '#777'),
    police,
  };
}

/** SVG de la couverture neutre (testable sans document : couleurs données). */
export function svgCouverture(p: ParamCouverture, c: Couleurs): string {
  const lignes = couperTitre(p.titre ?? '');
  const message = p.sansFichier ? 'Fichier absent' : 'Couverture indisponible';
  const y0 = 196 - (lignes.length - 1) * 11;
  const titre = lignes
    .map((l, i) => `<text x="100" y="${y0 + i * 22}" font-size="17">${xml(l)}</text>`)
    .join('');
  const numero = p.numero ? `<text x="100" y="${y0 + lignes.length * 22 + 8}" font-size="22" font-weight="bold">#${xml(p.numero)}</text>` : '';
  // Icône discrète : feuille au coin plié, barrée.
  const icone = `<g fill="none" stroke="${c.discret}" stroke-width="4" stroke-linejoin="round" stroke-linecap="round">`
    + `<path d="M80 52h28l16 16v48H80z"/><path d="M108 52v16h16"/><path d="M72 124l60-76"/></g>`;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${LARGEUR}" height="${HAUTEUR}" viewBox="0 0 ${LARGEUR} ${HAUTEUR}">`
    + `<rect x="2" y="2" width="196" height="296" rx="8" fill="${c.fond}" stroke="${c.bordure}" stroke-width="3"/>`
    + icone
    + `<g fill="${c.texte}" font-family="${xml(c.police)}" text-anchor="middle">${titre}${numero}</g>`
    + `<text x="100" y="282" font-size="13" fill="${c.discret}" font-family="${xml(c.police)}" text-anchor="middle">${message}</text>`
    + `</svg>`;
}

/** Adresse `data:` de la couverture neutre. */
function adresse(p: ParamCouverture): string {
  return `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svgCouverture(p, couleurs()))}`;
}

/** Images affichant la couverture neutre, avec leurs paramètres (rafraîchies au changement de thème). */
const absentes = new Map<HTMLImageElement, ParamCouverture>();

function montrerAbsente(img: HTMLImageElement, p: ParamCouverture) {
  if (!img.hasAttribute(ATTRIBUT_ABSENTE)) img.dataset.altOrigine = img.alt;
  const origine = img.dataset.altOrigine ?? '';
  const message = p.sansFichier ? 'fichier absent' : 'couverture indisponible';
  img.setAttribute(ATTRIBUT_ABSENTE, '');
  img.alt = origine ? `${origine} (${message})` : message.charAt(0).toUpperCase() + message.slice(1);
  absentes.set(img, p);
  img.src = adresse(p);
}

/** Couverture neutre redessinée aux couleurs actuelles (thème changé, contraste élevé basculé). */
export function rafraichirCouverturesAbsentes(): void {
  for (const [img, p] of absentes) {
    if (!img.isConnected) absentes.delete(img);
    else img.src = adresse(p);
  }
}

if (typeof matchMedia !== 'undefined') {
  matchMedia('(forced-colors: active)').addEventListener?.('change', rafraichirCouverturesAbsentes);
}

/** L'image montre déjà la couverture neutre (pas une couverture servie en `data:` par le mode simulé). */
function montreNeutre(img: HTMLImageElement): boolean {
  return img.hasAttribute(ATTRIBUT_ABSENTE) && img.src.startsWith('data:image/svg+xml');
}

/** Action Svelte : `use:couverture={{ titre, numero, sansFichier }}` sur un `<img>` de couverture. */
export function couverture(img: HTMLImageElement, p: ParamCouverture = {}) {
  let param = p;
  const echec = () => {
    // Échec de la couverture neutre elle-même : on s'arrête (pas de boucle).
    if (montreNeutre(img)) return;
    montrerAbsente(img, param);
  };
  const charge = () => {
    // Nouvelle couverture chargée dans un élément réutilisé : on rend le texte d'origine.
    if (img.hasAttribute(ATTRIBUT_ABSENTE) && !montreNeutre(img)) {
      img.removeAttribute(ATTRIBUT_ABSENTE);
      img.alt = img.dataset.altOrigine ?? img.alt;
      absentes.delete(img);
    }
  };
  img.addEventListener('error', echec);
  img.addEventListener('load', charge);
  return {
    update(n: ParamCouverture = {}) {
      param = n;
      if (montreNeutre(img)) montrerAbsente(img, param);
    },
    destroy() {
      img.removeEventListener('error', echec);
      img.removeEventListener('load', charge);
      absentes.delete(img);
    },
  };
}
