// Clavier virtuel : iOS le pose par-dessus la page sans la réduire (Android la réduit, voir `VUE_MOBILE`).
// `--app-clavier` : hauteur cachée ; `data-clavier` : une saisie est en cours (la barre du bas s'efface).

import { elementCible } from '../cible';

const SAISIE = 'input:not([type="checkbox"], [type="radio"], [type="range"], [type="file"]), textarea';

export function suivreClavier(): () => void {
  const racine = document.documentElement;
  const vue = window.visualViewport;
  let minuterie: ReturnType<typeof setTimeout> | undefined;

  const mesurer = () => {
    // Page agrandie à deux doigts : la zone visible est plus petite sans qu'il y ait de clavier.
    const cachee = vue && vue.scale < 1.05 ? Math.max(0, window.innerHeight - vue.height - vue.offsetTop) : 0;
    racine.style.setProperty('--app-clavier', `${cachee > 80 ? Math.round(cachee) : 0}px`);
  };
  const entree = (e: FocusEvent) => {
    const el = elementCible(e, false);
    if (!el?.matches(SAISIE)) return;
    racine.toggleAttribute('data-clavier', true);
    clearTimeout(minuterie);
    minuterie = setTimeout(() => el.scrollIntoView({ block: 'nearest' }), 350); // clavier déployé
  };
  const sortie = () => racine.toggleAttribute('data-clavier', false);

  mesurer();
  vue?.addEventListener('resize', mesurer);
  vue?.addEventListener('scroll', mesurer);
  document.addEventListener('focusin', entree);
  document.addEventListener('focusout', sortie);
  return () => {
    clearTimeout(minuterie);
    vue?.removeEventListener('resize', mesurer);
    vue?.removeEventListener('scroll', mesurer);
    document.removeEventListener('focusin', entree);
    document.removeEventListener('focusout', sortie);
    sortie();
    racine.style.removeProperty('--app-clavier');
  };
}
