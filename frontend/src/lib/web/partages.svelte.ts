// Dossiers partagés avec le compte connecté (docs/docker/API.md, section 10). Un administrateur voit
// tout ; un autre compte ne voit que les dossiers qu'un administrateur lui a partagés.
// Ce module reste minuscule et sans appel réseau : il est importé par des composants communs à Tauri,
// où il n'est jamais utilisé (branches retirées à la compilation).

import type { Capacites } from './cible';

/** `chemin` est strictement à l'intérieur de `parent`. */
export const estDans = (chemin: string, parent: string): boolean =>
  chemin !== parent && chemin.startsWith(`${parent.replace(/\/+$/, '')}/`);

/** `chemin` est l'un des `dossiers`, ou se trouve dans l'un d'eux. */
export const estCouvert = (chemin: string, dossiers: string[]): boolean =>
  dossiers.some((d) => d === chemin || estDans(chemin, d));

/** Racines de bibliothèque : tout sauf l'emplacement d'extraction, seul en écriture. */
export const dossiersBibliotheque = (c: Capacites | null): string[] =>
  (c?.racines ?? []).filter((r) => !r.ecriture).map((r) => r.chemin);

class EtatPartages {
  /** Compte limité aux dossiers partagés (non administrateur). */
  restreint = $state(false);
  dossiers = $state.raw<string[]>([]);
  /** Incrémenté à chaque changement des dossiers partagés pendant la session. */
  changements = $state(0);

  /** Aucun dossier partagé : rien à montrer, l'administrateur doit agir. */
  get aucun(): boolean {
    return this.restreint && this.dossiers.length === 0;
  }

  poser(c: Capacites): void {
    this.restreint = !c.utilisateur.admin;
    this.dossiers = dossiersBibliotheque(c);
  }
}

export const partages = /* @__PURE__ */ new EtatPartages();

export const AUCUN_DOSSIER_PARTAGE = "Aucun dossier partagé : demandez à l'administrateur.";
