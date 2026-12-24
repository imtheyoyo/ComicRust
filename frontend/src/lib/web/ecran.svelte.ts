// Disposition de l'interface web selon l'appareil : ordinateur, tablette ou téléphone.
//
// `:root[data-ecran]` porte la disposition (absent : ordinateur) ; tous les styles sont dans
// `mobile.css`, chargé par `components/web/Racine.svelte`. Rien de tout cela n'entre dans le paquet
// Windows : les composants communs ne s'y réfèrent que dans des branches `import.meta.env.MODE === 'web'`
// et entre les marqueurs `web:debut` / `web:fin` (retirés par `vite.config.ts`).

import type { ModeLecture, PreferencesLecteur } from '../api';
import { reglagesLecteur } from '../prefs';
import { lireAppareil, noterAppareil } from './stockage';

export type TypeEcran = 'ordinateur' | 'tablette' | 'telephone';
export type ChoixEcran = 'auto' | TypeEcran;

/** Sous cette largeur (petit côté de l'écran, ou fenêtre en écran partagé) : téléphone. */
export const LIMITE_TELEPHONE = 600;

/** Ce que le navigateur dit de l'appareil. */
export interface Appareil {
  /** Le pointeur PRINCIPAL est le doigt (faux sur un ordinateur tactile muni d'une souris). */
  doigt: boolean;
  pointsTactiles: number;
  plateforme: string;
  agent: string;
  /** Petit côté de l'écran et largeur de la fenêtre, en pixels CSS. */
  petitCote: number;
  largeur: number;
}

/** La taille ne décide jamais seule : une petite fenêtre sur ordinateur garde l'affichage ordinateur. */
export function detecter(a: Appareil): TypeEcran {
  // Un iPad demande par défaut le site d'ordinateur et se présente comme un Mac : aucun Mac n'est tactile.
  const ipad = /iPad/.test(a.agent) || (/^Mac/.test(a.plateforme) && a.pointsTactiles > 1);
  const mobile = /iPhone|iPod|Android/.test(a.agent) && a.pointsTactiles > 0;
  if (!a.doigt && !ipad && !mobile) return 'ordinateur';
  return Math.min(a.petitCote, a.largeur) < LIMITE_TELEPHONE ? 'telephone' : 'tablette';
}

const DOIGT = '(pointer: coarse)';
const PORTRAIT = '(orientation: portrait)';

function appareil(): Appareil {
  return {
    doigt: matchMedia(DOIGT).matches,
    pointsTactiles: navigator.maxTouchPoints ?? 0,
    plateforme: navigator.platform ?? '',
    agent: navigator.userAgent,
    petitCote: Math.min(screen.width, screen.height),
    // Largeur de mise en page : `innerWidth` varie avec le zoom à deux doigts sur iOS.
    largeur: document.documentElement.clientWidth,
  };
}

const CHOIX: ChoixEcran[] = ['auto', 'ordinateur', 'tablette', 'telephone'];
/** `viewport-fit` : zones sûres (encoches) ; `interactive-widget` : le clavier d'Android réduit la page. */
const VUE_MOBILE = 'width=device-width, initial-scale=1.0, viewport-fit=cover, interactive-widget=resizes-content';

class Ecran {
  choix = $state<ChoixEcran>('auto');
  /** Le choix n'a pas pu être enregistré dans ce navigateur. */
  nonEnregistre = $state(false);
  private detecte = $state<TypeEcran>('ordinateur');
  portrait = $state(true);
  largeur = $state(0);
  type = $derived<TypeEcran>(this.choix === 'auto' ? this.detecte : this.choix);
  mobile = $derived(this.type !== 'ordinateur');
  telephone = $derived(this.type === 'telephone');

  // ── État de la navigation tactile, partagé par les composants ──
  /** Listes affichées (écran du téléphone, panneau de la tablette). Jamais la préférence du compte. */
  listes = $state(false);
  /** Champ de recherche du téléphone affiché. */
  recherche = $state(false);
  /** Colonnes de la grille (téléphone) et largeur visée des couvertures (tablette). */
  colonnes = $state<2 | 3>(3);
  taille = $state(170);

  /** Listes côte à côte avec la grille (tablette large) plutôt que par-dessus. */
  listesACote = $derived(this.type === 'tablette' && !this.portrait && this.largeur >= 960);

  /** À appeler une fois, avant tout affichage. */
  demarrer(): void {
    const c = lireAppareil<ChoixEcran>('ecran');
    if (c && CHOIX.includes(c)) this.choix = c;
    const n = lireAppareil<number>('colonnes');
    this.colonnes = n === 2 || n === 3 ? n : screen.width < 380 ? 2 : 3;
    const t = lireAppareil<number>('taille');
    if (typeof t === 'number' && t >= 120 && t <= 260) this.taille = t;
    this.mesurer();
    const mesurer = () => this.mesurer();
    for (const q of [DOIGT, PORTRAIT]) matchMedia(q).addEventListener('change', mesurer);
    window.addEventListener('resize', mesurer);
    this.listes = this.listesACote;
  }

  private mesurer(): void {
    const a = appareil();
    this.detecte = detecter(a);
    // Le clavier virtuel peut rendre la fenêtre plus large que haute : seule une vraie rotation compte.
    const p = matchMedia(PORTRAIT).matches;
    if (p || a.largeur !== this.largeur) this.portrait = p;
    this.largeur = a.largeur;
    this.appliquer();
  }

  /** Reporte la disposition sur `:root` (suivie par `BarreNavigation` pour l'état des listes). */
  appliquer(): void {
    const r = document.documentElement;
    if (this.mobile) r.dataset.ecran = this.type;
    else delete r.dataset.ecran;
    r.toggleAttribute('data-paysage', this.mobile && !this.portrait);
    // `data-listes` : panneau des listes ouvert, `dessus` s'il couvre la grille.
    if (this.mobile && this.listes) r.dataset.listes = this.listesACote ? 'a-cote' : 'dessus';
    else delete r.dataset.listes;
    const meta = document.querySelector<HTMLMetaElement>('meta[name="viewport"]');
    const voulu = this.mobile ? VUE_MOBILE : 'width=device-width, initial-scale=1.0';
    if (meta && meta.content !== voulu) meta.content = voulu;
  }

  choisir(c: ChoixEcran): void {
    this.choix = c;
    this.nonEnregistre = !noterAppareil('ecran', c);
    this.recherche = false;
    this.listes = this.listesACote;
    this.appliquer();
  }

  choisirColonnes(n: 2 | 3): void {
    this.colonnes = n;
    noterAppareil('colonnes', n);
  }

  choisirTaille(n: number): void {
    this.taille = n;
    noterAppareil('taille', n);
  }

  /** Colonnes de la grille : 2 ou 3 sur un téléphone droit, sinon selon la taille voulue des couvertures. */
  colonnesPour(largeur: number, marge: number, espace: number): number {
    if (this.telephone && this.portrait) return this.colonnes;
    const visee = !this.telephone ? this.taille : this.colonnes === 2 ? 150 : 110;
    return Math.max(1, Math.floor((largeur - 2 * marge + espace) / (visee + espace)));
  }

  // ── Lecteur : réglages de cet appareil, par-dessus ceux du compte (manga, reprise…) ──

  /** Téléphone : page simple par défaut, et toujours en portrait à l'ouverture. */
  reglagesLecteur(): PreferencesLecteur {
    const compte = reglagesLecteur();
    const ici = lireAppareil<PreferencesLecteur>('lecteur') ?? {};
    const mode: ModeLecture | undefined = ici.mode ?? (this.telephone ? 'simple' : compte.mode);
    return {
      ...compte, ajustement: 'meilleur', miniatures: false, ...ici,
      mode: mode === 'double' && this.telephone && this.portrait ? 'simple' : mode,
    };
  }

  noterLecteur(p: PreferencesLecteur): void {
    noterAppareil('lecteur', { ...lireAppareil<PreferencesLecteur>('lecteur'), ...p });
  }

  /** Mode choisi sur cet appareil (repris en paysage après un passage en portrait). */
  modeVoulu(): ModeLecture | undefined {
    return lireAppareil<PreferencesLecteur>('lecteur')?.mode;
  }
}

/** Absent du paquet Windows : la classe n'y est jamais construite, donc jamais incluse. */
export const ecran: Ecran = import.meta.env.MODE === 'web' ? new Ecran() : (undefined as never);
