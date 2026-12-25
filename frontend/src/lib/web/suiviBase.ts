// Suivi de la bibliothèque du compte pendant la session (docs/docker/API.md, section 11.6) : bibliothèque
// remplacée par le serveur, listes relues, et rattrapage après une coupure du flux. Paquet web seulement.

import { analyseAuto } from './analyseAuto.svelte';
import { baseCompte } from './baseCompte.svelte';
import { relireBaseCompte } from './baseCommune';
import { ecouterWeb, surReconnexion } from './http';
import { migration } from './migration.svelte';

export function suivreBase(surListes: () => void): () => void {
  let arrete = false;
  const arrets: Array<() => void> = [];

  /** `annonce` : le serveur dit avoir remplacé la bibliothèque ; sinon on ne prévient que d'une différence. */
  async function relire(annonce: boolean) {
    const avant = JSON.stringify(baseCompte.infos);
    try {
      await relireBaseCompte();
    } catch (e) {
      console.warn('capacités non relues', e);
    }
    // Choix fait ici même : `choisirSource` relit et rouvre déjà la bibliothèque.
    if (arrete || baseCompte.enChoix || (!annonce && avant === JSON.stringify(baseCompte.infos))) return;
    baseCompte.changements++;
    await baseCompte.surRemplacement();
  }

  const abonner = (nom: string, rappel: () => void) =>
    void ecouterWeb(nom, rappel).then((f) => {
      if (arrete) f();
      else arrets.push(f);
    });
  abonner('bibliotheque-remplacee', () => void relire(true));
  abonner('listes-modifiees', surListes);
  arrets.push(surReconnexion(() => void relire(false)));
  arrets.push(analyseAuto.demarrer());
  if (baseCompte.admin && baseCompte.infos) arrets.push(migration.demarrer());
  return () => {
    arrete = true;
    arrets.forEach((f) => f());
  };
}
