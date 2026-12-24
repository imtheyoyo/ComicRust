// Appui long du doigt = clic droit. iOS n'envoie jamais `contextmenu`, Android l'envoie avec ses propres
// délais : ici, un même `contextmenu` est envoyé partout, et tous les menus existants (livres, piles,
// listes, colonnes du tableau, pages) marchent sans code particulier.

import { cibleDans, elementCible } from '../cible';

const DELAI = 480;
const TOLERANCE = 10;
/** Éléments qui ont un menu. Ailleurs (texte, champs), le navigateur garde son appui long. */
const AVEC_MENU = '[data-index], [data-pile], [data-liste-id], [data-image], [data-testid="tableau"] .entete';
const EXCLUS = 'input, textarea, select, button';

export function installerAppuiLong(): () => void {
  let minuterie: ReturnType<typeof setTimeout> | undefined;
  let x = 0;
  let y = 0;
  /** Le doigt qui vient d'ouvrir le menu est encore posé : le clic de son lever est ignoré. */
  let ouvert = false;
  let notre = false;
  /** Dernier doigt posé : un clic droit de souris, lui, n'en est jamais précédé. */
  let pose = -Infinity;

  const oublier = () => clearTimeout(minuterie);

  const debut = (e: TouchEvent) => {
    oublier();
    ouvert = false;
    pose = performance.now();
    const cible = elementCible(e, false);
    if (e.touches.length !== 1 || !cible || !cible.closest(AVEC_MENU) || cible.closest(EXCLUS)) return;
    x = e.touches[0].clientX;
    y = e.touches[0].clientY;
    minuterie = setTimeout(() => {
      ouvert = true;
      navigator.vibrate?.(12);
      notre = true;
      cible.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true, cancelable: true, clientX: x, clientY: y, button: 2 }));
      notre = false;
    }, DELAI);
  };
  const bouge = (e: TouchEvent) => {
    const t = e.touches[0];
    if (t && Math.hypot(t.clientX - x, t.clientY - y) > TOLERANCE) oublier();
  };
  const fin = (e: TouchEvent) => {
    oublier();
    if (ouvert && e.cancelable) e.preventDefault(); // pas de clic après l'appui long
  };
  /** `contextmenu` du navigateur (Android) : le nôtre le remplace. */
  const menu = (e: MouseEvent) => {
    if (notre || performance.now() - pose > 3000 || !cibleDans(e, AVEC_MENU, false) || cibleDans(e, EXCLUS, false)) return;
    e.preventDefault();
    e.stopPropagation();
  };

  window.addEventListener('touchstart', debut, { capture: true, passive: true });
  window.addEventListener('touchmove', bouge, { capture: true, passive: true });
  window.addEventListener('touchend', fin, { capture: true, passive: false });
  window.addEventListener('touchcancel', oublier, true);
  window.addEventListener('contextmenu', menu, true);
  return () => {
    oublier();
    window.removeEventListener('touchstart', debut, true);
    window.removeEventListener('touchmove', bouge, true);
    window.removeEventListener('touchend', fin, true);
    window.removeEventListener('touchcancel', oublier, true);
    window.removeEventListener('contextmenu', menu, true);
  };
}
