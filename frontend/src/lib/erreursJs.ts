// Erreurs JavaScript non rattrapées (`window.onerror`, `unhandledrejection`) : envoyées au backend
// (commande `noter_erreur_js`), qui les ajoute au journal `data\plantage.txt` (docs/tauri/ipc-fenetre.md).
//
// Bornes côté fenêtre (le backend borne et limite aussi de son côté) :
// - message 2 000 caractères, pile 4 000, adresse du script 300 ;
// - une même erreur (message + emplacement) n'est envoyée qu'une fois par session ;
// - 20 envois au plus par session, et pas plus d'un par seconde (les suivantes sont ignorées) ;
// - les avertissements bénins de Chromium (« ResizeObserver loop… ») sont ignorés ;
// - un échec d'envoi est ignoré en silence (jamais de boucle d'erreurs).
import { noterErreurJs, type ErreurJs } from './api';

const MAX_MESSAGE = 2000;
const MAX_PILE = 4000;
const MAX_SOURCE = 300;
const MAX_ENVOIS = 20;
const INTERVALLE_MS = 1000;

/** Messages ignorés : bruit connu du moteur, sans conséquence. */
const BENINS = [/^ResizeObserver loop/i, /^Script error\.?$/i];

/** Coupe un texte à `max` caractères. */
export function borner(texte: string, max: number): string {
  return texte.length <= max ? texte : `${texte.slice(0, max)}… [tronqué]`;
}

/** Texte d'une valeur rejetée (Error, chaîne, objet quelconque). */
export function decrire(valeur: unknown): { message: string; pile: string } {
  if (valeur instanceof Error) return { message: `${valeur.name}: ${valeur.message}`, pile: valeur.stack ?? '' };
  if (typeof valeur === 'string') return { message: valeur, pile: '' };
  try {
    return { message: JSON.stringify(valeur) ?? String(valeur), pile: '' };
  } catch {
    return { message: String(valeur), pile: '' };
  }
}

/** Filtre (doublons, débit, bruit) : `true` si l'erreur doit être envoyée. Exporté pour être testé. */
export function creerFiltre(maintenant: () => number = () => Date.now()) {
  const vues = new Set<string>();
  let envois = 0;
  let dernier = -Infinity;
  return (e: ErreurJs): boolean => {
    if (!e.message.trim() || BENINS.some((r) => r.test(e.message.trim()))) return false;
    const cle = `${e.message}|${e.source}:${e.ligne}:${e.colonne}`;
    if (vues.has(cle) || envois >= MAX_ENVOIS) return false;
    const t = maintenant();
    if (t - dernier < INTERVALLE_MS) return false;
    vues.add(cle);
    envois++;
    dernier = t;
    return true;
  };
}

let installe = false;

/** Branche les écouteurs (une seule fois, avant le montage de l'interface). */
export function installerErreursJs(): void {
  if (installe) return;
  installe = true;
  const accepter = creerFiltre();
  const envoyer = (e: ErreurJs) => {
    const borne: ErreurJs = {
      ...e,
      message: borner(e.message, MAX_MESSAGE),
      source: borner(e.source, MAX_SOURCE),
      pile: borner(e.pile, MAX_PILE),
    };
    if (!accepter(borne)) return;
    noterErreurJs(borne).catch(() => {
      /* backend indisponible : rien à faire, surtout pas une nouvelle erreur */
    });
  };
  window.addEventListener('error', (ev: ErrorEvent) => {
    // Erreur de chargement d'une ressource (image, script) : pas une exception JavaScript.
    if (!(ev instanceof ErrorEvent)) return;
    const { message, pile } = ev.error !== undefined && ev.error !== null ? decrire(ev.error) : { message: ev.message, pile: '' };
    envoyer({ genre: 'erreur', message: message || ev.message, source: ev.filename ?? '', ligne: ev.lineno ?? 0, colonne: ev.colno ?? 0, pile });
  });
  window.addEventListener('unhandledrejection', (ev: PromiseRejectionEvent) => {
    const { message, pile } = decrire(ev.reason);
    envoyer({ genre: 'promesse', message, source: '', ligne: 0, colonne: 0, pile });
  });
}
