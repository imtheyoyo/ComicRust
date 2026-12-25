// Bibliothèque du compte connecté : personnelle ou commune, et ce qu'il peut y faire (docs/docker/API.md,
// section 11.3). Le serveur décide et refuse de lui-même ; ici on choisit seulement ce qui est affiché.
// Ce module reste minuscule et sans appel réseau : il est importé par des composants communs à Tauri,
// où il n'est jamais utilisé (branches retirées à la compilation).

import type { EtatBiblio } from '../api';
import type { BaseCompte, Capacites } from './cible';

const LECTURE_SEULE = 'La bibliothèque commune est en lecture seule pour ce compte.';
const LISTES_LECTURE_SEULE = 'Les listes de la bibliothèque commune sont en lecture seule.';

class EtatBaseCompte {
  /** `null` : serveur antérieur à la 0.3.0 (bibliothèque personnelle seulement). */
  infos = $state.raw<BaseCompte | null>(null);
  admin = $state(false);
  /** Incrémenté quand le serveur a remplacé la bibliothèque (les livres ouverts ont été fermés). */
  changements = $state(0);
  /** Choix de source en cours sur cette page : l'événement qui en découle est déjà pris en compte. */
  enChoix = false;
  /** Branché par l'application : la bibliothèque a changé, tout est à relire (`e` : déjà rouverte). */
  surRemplacement: (e?: EtatBiblio) => Promise<void> | void = () => {};

  get commune(): boolean {
    return this.infos?.source === 'commune';
  }
  /** Raison pour laquelle les fiches ne se modifient pas (`undefined` : modifiables). */
  get refus(): string | undefined {
    return this.commune && !this.infos!.modifiable ? (this.infos!.motif ?? LECTURE_SEULE) : undefined;
  }
  /** Raison pour laquelle on ne retire ni ne déplace de livre (les fiches, elles, peuvent être modifiables). */
  get refusLivres(): string | undefined {
    return this.refus ?? (this.commune && this.infos!.fichesSeulement ? (this.infos!.motif ?? 'La base de ComicRack ne reçoit que des modifications de fiches.') : undefined);
  }
  get refusListes(): string | undefined {
    return this.commune && !this.infos!.listesModifiables ? (this.refus ?? LISTES_LECTURE_SEULE) : undefined;
  }
  /** Les fiches modifiées par ce compte sont écrites dans la base de ComicRack. */
  get ecritComicrack(): boolean {
    return this.commune && this.infos!.cible === 'comicrack' && this.infos!.modifiable;
  }
  /** Le compte a des dossiers à surveiller et une analyse à lancer. */
  get analyse(): boolean {
    return !this.commune || this.infos!.analyse;
  }

  poser(c: Capacites): void {
    this.infos = c.base ?? null;
    this.admin = c.utilisateur.admin;
  }
}

export const baseCompte = /* @__PURE__ */ new EtatBaseCompte();
