// Petites valeurs propres à cet appareil (disposition, réglages tactiles du lecteur), gardées dans le
// navigateur et non dans le profil du compte : un téléphone ne doit pas changer l'affichage de l'ordinateur.
// Stockage indisponible (navigation privée, cookies bloqués, quota) : la valeur vit jusqu'au rechargement.

const PREFIXE = 'comicrust.appareil.';
const memoire = new Map<string, string>();

export function lireAppareil<T>(cle: string): T | undefined {
  let brut: string | null | undefined;
  try {
    brut = localStorage.getItem(PREFIXE + cle);
  } catch {
    /* stockage indisponible : mémoire de la page */
  }
  brut ??= memoire.get(cle);
  if (brut === undefined) return undefined;
  try {
    return JSON.parse(brut) as T;
  } catch {
    return undefined; // valeur abîmée : ignorée
  }
}

/** Rend `false` si la valeur n'a pas pu être enregistrée (elle reste valable jusqu'au rechargement). */
export function noterAppareil(cle: string, valeur: unknown): boolean {
  const brut = JSON.stringify(valeur);
  memoire.set(cle, brut);
  try {
    localStorage.setItem(PREFIXE + cle, brut);
    return true;
  } catch {
    return false;
  }
}
