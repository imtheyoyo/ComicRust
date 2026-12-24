// Suivi des dossiers partagés pendant la session : événement `dossiers-partages-modifies`, et relecture
// après une coupure du flux (l'événement a pu être perdu). N'est chargé que par le paquet web.

import { definirCapacites, type Capacites } from './cible';
import { appelerWeb, ecouterWeb, surReconnexion } from './http';
import { partages } from './partages.svelte';

/** Ce qui a changé : `ajout` vaut vrai si au moins un nouveau dossier est partagé. */
export type RappelPartages = (changement: { ajout: boolean }) => void;

export function suivrePartages(surChangement: RappelPartages): () => void {
  let arrete = false;
  let numero = 0;
  /** Changement annoncé par le serveur et pas encore transmis (gardé si une relecture en remplace une autre). */
  let annonce = false;
  let desabonner: (() => void) | undefined;

  /** Sans annonce du serveur (retour du flux), on ne prévient que si la liste diffère. */
  async function relire() {
    const n = ++numero;
    const avant = partages.dossiers;
    let apres = avant;
    try {
      const c = await appelerWeb<Capacites>('capacites');
      if (arrete || n !== numero) return;
      definirCapacites(c);
      partages.poser(c);
      apres = partages.dossiers;
    } catch (e) {
      console.warn('capacités non relues', e);
      if (arrete || n !== numero) return;
    }
    const ajout = apres.some((d) => !avant.includes(d));
    if (!annonce && !ajout && apres.length === avant.length) return;
    annonce = false;
    partages.changements++;
    surChangement({ ajout });
  }

  void ecouterWeb('dossiers-partages-modifies', () => {
    annonce = true;
    void relire();
  }).then((f) => {
    if (arrete) f();
    else desabonner = f;
  });
  const oublier = surReconnexion(() => void relire());
  return () => {
    arrete = true;
    desabonner?.();
    oublier();
  };
}
