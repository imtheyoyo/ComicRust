// Disposition de l'interface sur ordinateur, au choix du compte et suivie d'un appareil à l'autre
// (préférence `disposition` du profil) : classique (A), étagères (B) ou tableau dense (C). Les trois montrent
// les mêmes composants et les mêmes commandes ; téléphone et tablette gardent leur propre affichage (`ecran`).
//
// `:root[data-disposition]` porte la disposition (absent : classique) ; les styles sont dans
// `dispositions.css`, chargé par `components/web/Racine.svelte`. Rien n'entre dans le paquet Windows : les
// composants communs ne s'y réfèrent que dans des branches `import.meta.env.MODE === 'web'` et entre les
// marqueurs `web:debut` / `web:fin`.

import { enregistrerPreference } from '../prefs';
import { ecran } from './ecran.svelte';
import { lireAppareil, noterAppareil } from './stockage';

export type Disposition = 'classique' | 'etageres' | 'dense';
export const DISPOSITIONS: Array<{ id: Disposition; nom: string; aide: string }> = [
  { id: 'classique', nom: 'Classique', aide: 'Listes à gauche, couvertures au centre, fiche à droite.' },
  { id: 'etageres', nom: 'Étagères', aide: 'Navigation en haut et page d\'accueil : lectures en cours, ajouts récents, séries.' },
  { id: 'dense', nom: 'Tableau dense', aide: 'Barre d\'icônes, tableau triable, fiche à onglets et tâches du serveur.' },
];

/** Ce que `VueBibliotheque` met à disposition de l'en-tête des étagères et de la barre d'icônes. */
export interface CommandesVue {
  readonly saisie: string;
  rechercher(v: string): void;
  /** Entrée ou flèche bas dans le champ : recherche tout de suite, puis focus sur les livres. */
  valider(versLivres: boolean): void;
  /** Séries empilées affichées (plutôt que les livres un par un). */
  readonly series: boolean;
  montrer(quoi: 'livres' | 'series'): void;
  readonly surListe: boolean;
  /** Une liste, une recherche, un filtre ou une sélection est en cours : l'accueil ne doit pas la cacher. */
  readonly occupee: boolean;
  /** Lit un fichier ou un dossier d'images du serveur. */
  ouvrirChemin(chemin: string): void;
}

class EtatDisposition {
  choix = $state<Disposition>('classique');
  active = $derived<Disposition>(ecran.mobile ? 'classique' : this.choix);
  classique = $derived(this.active === 'classique');
  etageres = $derived(this.active === 'etageres');
  dense = $derived(this.active === 'dense');

  /** Étagères : page d'accueil demandée (sinon les livres). */
  accueil = $state(true);
  /** Étagères et tableau dense : panneau des listes ouvert, pour cette page seulement. */
  listes = $state(false);
  /** Tableau dense : grille ou tableau, sans changer le choix des autres dispositions (cet appareil). */
  vueDense = $state<'grille' | 'tableau'>('tableau');
  vue = $state.raw<CommandesVue | null>(null);
  /** Champ de recherche de l'en-tête (raccourcis « / » et Ctrl+F). */
  champ = $state.raw<HTMLInputElement | null>(null);

  /** Préférences du compte lues, avant le premier affichage de la bibliothèque. */
  poser(d: Disposition | undefined): void {
    this.choix = DISPOSITIONS.some((x) => x.id === d) ? d! : 'classique';
    if (lireAppareil('vueDense') === 'grille') this.vueDense = 'grille';
  }

  /** Change la disposition tout de suite. Ce qui est affiché (liste, recherche, sélection) le reste. */
  choisir(d: Disposition): void {
    if (d === this.choix) return;
    this.accueil = !this.vue?.occupee;
    this.listes = !!this.vue?.surListe;
    this.choix = d;
    enregistrerPreference({ disposition: d });
  }

  choisirVueDense(v: 'grille' | 'tableau'): void {
    this.vueDense = v;
    noterAppareil('vueDense', v);
  }

  /** Reporte la disposition sur `:root` (suivie par `App`). */
  appliquer(): void {
    const r = document.documentElement;
    if (this.active === 'classique') delete r.dataset.disposition;
    else r.dataset.disposition = this.active;
  }
}

/** Absent du paquet Windows : la classe n'y est jamais construite, donc jamais incluse. */
export const disposition: EtatDisposition = import.meta.env.MODE === 'web' ? new EtatDisposition() : (undefined as never);
