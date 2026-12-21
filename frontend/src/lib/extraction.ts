// Extraction de pages (v1.0.22) : lecture de la plage saisie dans « Extraire des pages ».
// Aucune logique métier : seulement l'analyse du texte (« 3-7, 10 ») en rangs de pages.

export interface PlageLue {
  /** Rangs (à partir de 0) triés et sans doublon. Vide tant que rien n'est saisi ou si `erreur`. */
  rangs: number[];
  /** Message à afficher sous le champ quand la saisie est incorrecte. */
  erreur?: string;
}

/**
 * Lit « 3-7, 10 » (séparateurs « , » « ; » ou espace) pour un livre de `nb` pages. Numéros à partir
 * de 1, comme dans le lecteur. « 5- » veut dire de la page 5 à la dernière, « -3 » jusqu'à la 3.
 */
export function rangsDePlage(texte: string, nb: number): PlageLue {
  // « 3 - 7 » est une seule plage : les espaces autour du tiret ne séparent pas.
  const morceaux = texte.replace(/\s*[-–]\s*/g, '-').split(/[,;\s]+/).filter(Boolean);
  if (morceaux.length === 0) return { rangs: [] };
  const choisis = new Set<number>();
  for (const m of morceaux) {
    const t = /^(\d*)\s*[-–]\s*(\d*)$/.exec(m);
    let debut: number;
    let fin: number;
    if (t) {
      if (t[1] === '' && t[2] === '') return { rangs: [], erreur: `« ${m} » n'est pas une plage.` };
      debut = t[1] === '' ? 1 : Number(t[1]);
      fin = t[2] === '' ? nb : Number(t[2]);
    } else if (/^\d+$/.test(m)) {
      debut = fin = Number(m);
    } else {
      return { rangs: [], erreur: `« ${m} » n'est pas un numéro de page.` };
    }
    if (debut < 1 || fin < 1) return { rangs: [], erreur: 'Les pages sont numérotées à partir de 1.' };
    if (debut > fin) return { rangs: [], erreur: `La plage « ${m} » va à l'envers.` };
    if (fin > nb) return { rangs: [], erreur: `Page ${fin} absente : le livre en compte ${nb}.` };
    for (let p = debut; p <= fin; p++) choisis.add(p - 1);
  }
  return { rangs: [...choisis].sort((a, b) => a - b) };
}
