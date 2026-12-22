// Fenêtres propres à la version web, demandées de n'importe où et affichées par
// `components/web/Racine.svelte` : explorateur du serveur et fenêtre « Compte ».
// Ce module reste minuscule : il est aussi importé par des composants communs à Tauri.

import type { GenreDialogue, OptionsDialogue } from '../dialogue';

export interface DemandeNavigateur {
  genre: GenreDialogue;
  options: OptionsDialogue;
  repondre: (chemin: string | null) => void;
}

class EtatWeb {
  navigateur = $state.raw<DemandeNavigateur | null>(null);
  compte = $state(false);

  /** Remplace les dialogues natifs : rend le chemin choisi sur le serveur, ou `null` (annulé). */
  choisir(genre: GenreDialogue, options: OptionsDialogue): Promise<string | null> {
    this.navigateur?.repondre(null);
    return new Promise((resoudre) => {
      this.navigateur = {
        genre,
        options,
        repondre: (chemin) => {
          this.navigateur = null;
          resoudre(chemin);
        },
      };
    });
  }
}

export const etatWeb = new EtatWeb();
