// Menus des scripts (v1.0.14) : une entrée par script (fichier), avec un sous-menu de ses commandes.
// Partagé par le menu « Scripts » de la barre d'outils et le sous-menu « Scripts ▸ » du clic droit.
//
// Identifiants des entrées de commande (`<genre>:<id du point d'entrée>`) :
// - `books:` hook Books (livres sélectionnés) ;
// - `lib:` hook Library (toute la bibliothèque) ;
// - `both:` commande qui déclare Books ET Library : avec une sélection, hook Books ; sans, hook Library ;
// - `cfg:` « Réglages… » (point d'entrée ConfigScript).
// Une entrée de script à sous-menu a l'id `grp:<fichier>` (jamais passé à l'action).
import type { EntreeMenu } from '../components/MenuContextuel.svelte';
import type { HookScript, InfoScript } from './api';
import { scripts, type CommandeScript, type GroupeScript } from './scripts.svelte';
import { lancerAvecAvis } from './web/scriptsWeb.svelte';

export type GenreCommande = 'books' | 'lib' | 'both' | 'cfg';

const genreDe = (c: CommandeScript): GenreCommande => (c.livres && c.biblio ? 'both' : c.livres ? 'books' : 'lib');

/** Entrée de menu d'une commande. `n` : nombre de livres visés (0 : aucun). */
function entreeCommande(c: CommandeScript, libelle: string, n: number, indispo: string | undefined): EntreeMenu {
  const genre = genreDe(c);
  const desc = c.script.description;
  const base = { id: `${genre}:${c.script.id}`, libelle };
  if (import.meta.env.MODE === 'web' && c.script.modifieFichiers && scripts.etat?.ecritureFichiers === false) {
    indispo ??= scripts.etat.motifFichiers ?? 'Les fichiers des livres sont en lecture seule.';
  }
  if (genre === 'books') {
    return { ...base, desactive: !!indispo || n === 0, aide: indispo ?? (n === 0 ? 'Sélectionner des livres d\'abord' : desc) };
  }
  if (genre === 'both') {
    const portee = n > 0 ? 'Agit sur les livres sélectionnés.' : 'Aucun livre sélectionné : agit sur toute la bibliothèque.';
    return { ...base, desactive: !!indispo, aide: indispo ?? (desc ? `${portee} ${desc}` : portee) };
  }
  return { ...base, desactive: !!indispo, aide: indispo ?? (desc ? `Toute la bibliothèque. ${desc}` : 'Toute la bibliothèque') };
}

/** Entrées d'un script : une ligne qui lance directement sa commande s'il n'en a qu'une et pas de
 *  réglages, sinon une ligne à sous-menu (commandes, puis « Réglages… » séparé). */
export function entreesGroupe(g: GroupeScript, n: number, indispo: string | undefined): EntreeMenu | null {
  const { commandes, reglages } = g;
  if (commandes.length === 0 && !reglages) return null;
  if (commandes.length === 1 && !reglages) return entreeCommande(commandes[0], g.titre, n, indispo);
  const sousMenu: EntreeMenu[] = commandes.map((c) => entreeCommande(c, c.libelle, n, indispo));
  if (reglages) {
    sousMenu.push({
      id: `cfg:${reglages.id}`, libelle: 'Réglages…', separe: commandes.length > 0, desactive: !!indispo,
      aide: indispo ?? reglages.description ?? 'Fenêtre de réglages du script',
    });
  }
  return { id: `grp:${g.cle}`, libelle: g.titre, sousMenu };
}

/** Une entrée par script actif (à sous-menu quand il a plusieurs commandes ou des réglages). */
export function entreesScripts(n: number): EntreeMenu[] {
  const indispo = scripts.raisonIndisponible;
  return scripts.groupes(true).map((g) => entreesGroupe(g, n, indispo)).filter((e): e is EntreeMenu => e !== null);
}

/** Lance la commande d'une entrée (`books:`, `lib:`, `both:`, `cfg:`). `ids` : livres visés (peut être
 *  vide). Rend false si l'id n'est pas une commande de script. */
export function lancerCommande(id: string, ids: string[]): boolean {
  const k = id.indexOf(':');
  if (k < 0) return false;
  const genre = id.slice(0, k);
  if (genre !== 'books' && genre !== 'lib' && genre !== 'both' && genre !== 'cfg') return false;
  const s: InfoScript | undefined = scripts.script(id.slice(k + 1));
  if (!s) return true;
  const hook: HookScript = genre === 'cfg' ? 'ConfigScript' : genre === 'lib' ? 'Library' : genre === 'books' ? 'Books' : ids.length > 0 ? 'Books' : 'Library';
  if (hook === 'Books' && ids.length === 0) return true;
  if (import.meta.env.MODE === 'web') void lancerAvecAvis(s, hook, hook === 'Books' ? ids : []);
  else void scripts.lancer(s, hook, hook === 'Books' ? ids : []);
  return true;
}

/** La commande a-t-elle besoin de la sélection (pour que l'appelant la lise) ? */
export const besoinSelection = (id: string) => id.startsWith('books:') || id.startsWith('both:');
