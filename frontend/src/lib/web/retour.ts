// Bouton et geste « retour » (Android, bord de l'écran sur iOS) dans la disposition mobile : il ferme ce
// qui est ouvert par-dessus la bibliothèque (lecteur, fiche, listes, fenêtre) au lieu de quitter
// ComicRust. Une entrée d'historique par élément ouvert ; `synchroniser` ramène l'historique à ce compte.

interface Entree {
  fermer: () => void;
  /** Fermeture demandée par « retour » : l'entrée ne compte plus, sauf si rien ne s'est fermé. */
  demande: number;
}

/** Au-delà, une fermeture demandée est tenue pour refusée (fiche modifiée et non enregistrée). */
const DELAI_REFUS = 1500;

const pile: Entree[] = [];
let ecoute = false;
/** Un `history.go` de `synchroniser` est en route. */
let enRoute = false;
let minuterie: ReturnType<typeof setTimeout> | undefined;

const profondeur = (): number => Number((history.state as { comicrust?: number } | null)?.comicrust ?? 0);
const comptees = () => pile.filter((e) => !e.demande || performance.now() - e.demande > DELAI_REFUS);

function synchroniser(): void {
  if (enRoute) return;
  const voulue = comptees().length;
  const reelle = profondeur();
  if (reelle > voulue) {
    enRoute = true;
    history.go(voulue - reelle);
  } else {
    for (let n = reelle + 1; n <= voulue; n++) history.pushState({ comicrust: n }, '');
  }
}

/** Différé : un lecteur remplacé par un autre (livre suivant) ne touche pas à l'historique. */
function programmer(delai = 60): void {
  clearTimeout(minuterie);
  minuterie = setTimeout(synchroniser, delai);
}

function surRetour(): void {
  if (enRoute) {
    enRoute = false;
    programmer(0);
    return;
  }
  const reelle = profondeur();
  for (const e of comptees().slice(reelle).reverse()) {
    e.demande = performance.now();
    e.fermer();
  }
  programmer(DELAI_REFUS + 100);
}

/** Déclare un élément ouvert ; la fonction rendue est à appeler à sa fermeture, quelle qu'en soit la cause. */
export function retenirRetour(fermer: () => void): () => void {
  if (!ecoute) {
    ecoute = true;
    window.addEventListener('popstate', surRetour);
  }
  const entree: Entree = { fermer, demande: 0 };
  pile.push(entree);
  programmer();
  return () => {
    const i = pile.indexOf(entree);
    if (i < 0) return;
    pile.splice(i, 1);
    programmer();
  };
}

/** Suit les fenêtres (`<dialog>`) et les menus ouverts où que ce soit dans la page. */
export function suivreFenetres(): () => void {
  const ouverts = new Map<Element, () => void>();
  const relever = () => {
    const presents = new Set<Element>(document.querySelectorAll('dialog[open], [data-testid="menu-contextuel"]'));
    for (const [el, oublier] of ouverts) {
      if (presents.has(el)) continue;
      ouverts.delete(el);
      oublier();
    }
    for (const el of presents) {
      if (ouverts.has(el)) continue;
      // Une fenêtre donne le focus à son premier champ : au doigt, le clavier couvrirait ce qu'elle montre.
      if (el instanceof HTMLDialogElement && document.activeElement?.matches('input, textarea') && el.contains(document.activeElement)) {
        el.tabIndex = -1;
        el.focus();
      }
      ouverts.set(el, retenirRetour(() => {
        // `cancel` : la fenêtre applique ses propres règles (lib/modale.ts), comme pour Échap.
        if (el instanceof HTMLDialogElement) el.dispatchEvent(new Event('cancel', { cancelable: true }));
        else el.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
      }));
    }
  };
  const observateur = new MutationObserver(relever);
  observateur.observe(document.body, { subtree: true, childList: true, attributes: true, attributeFilter: ['open'] });
  relever();
  return () => {
    observateur.disconnect();
    for (const oublier of ouverts.values()) oublier();
    ouverts.clear();
  };
}
