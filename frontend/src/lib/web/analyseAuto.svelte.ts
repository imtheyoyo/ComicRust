// Analyse périodique des dossiers par le serveur (docs/docker/API.md, section 13) : réglage, dernier et prochain
// passage. Le serveur décide de tout ; les dates sont montrées à l'heure du serveur, celle du réglage. Les livres
// trouvés arrivent par `bibliotheque-modifiee`, comme une modification faite ailleurs. Paquet web seulement.

import { baseCompte } from './baseCompte.svelte';
import { commandeWeb, ecouterWeb, surReconnexion, texteErreur, type ErreurHttp } from './http';

export type Frequence = 'jamais' | '1h' | '6h' | '12h' | 'quotidienne';
export type BibliothequeAnalysee = 'personnelle' | 'commune';

export interface Planification {
  frequence: Frequence;
  heure: string | null;
}

export interface DossierSaute {
  dossier: string;
  raison: 'absent' | 'illisible' | 'vide' | 'disparition';
  livres: number;
  message: string;
}

/** Seuls `debut`, `fin` et `dureeSecondes` sont rendus à un compte sans détail (bibliothèque commune). */
export interface Passage {
  debut: string;
  fin: string;
  dureeSecondes: number;
  resultat?: 'terminee' | 'partielle' | 'interrompue' | 'echec';
  message?: string | null;
  fichiers?: number;
  ajoutes?: number;
  misAJour?: number;
  deplaces?: number;
  retrouves?: number;
  manquants?: number;
  erreurs?: number;
  dossiersSautes?: DossierSaute[];
  autresSautes?: number;
  /** Livres retirés de la bibliothèque dont le fichier est toujours sur le disque. */
  ignores?: number;
}

export interface EtatBibliotheque {
  disponible: boolean;
  motif: string | null;
  modifiable: boolean;
  detaillee: boolean;
  planification: Planification;
  etat: 'inactive' | 'planifiee' | 'attente' | 'enCours';
  attente: string | null;
  prochain: string | null;
  dernier: Passage | null;
}

export interface EtatAnalyseAuto {
  fuseau: { nom: string | null; maintenant: string };
  personnelle: EtatBibliotheque;
  commune: EtatBibliotheque | null;
}

export const FREQUENCES: Array<{ id: Frequence; nom: string }> = [
  { id: 'jamais', nom: 'Jamais' },
  { id: '1h', nom: 'Toutes les heures' },
  { id: '6h', nom: 'Toutes les 6 heures' },
  { id: '12h', nom: 'Toutes les 12 heures' },
  { id: 'quotidienne', nom: 'Chaque jour' },
];

// ───── Dates ─────

const jourDe = (iso: string) => Date.UTC(+iso.slice(0, 4), +iso.slice(5, 7) - 1, +iso.slice(8, 10)) / 86_400_000;
export const heureDe = (iso: string) => iso.slice(11, 16);

/** « aujourd'hui à 14:30 », « demain à 03:00 », « le 05/01 à 03:00 », à l'heure du serveur. */
export function quand(iso: string, maintenant: string): string {
  const ecart = jourDe(iso) - jourDe(maintenant);
  const annee = iso.slice(0, 4) === maintenant.slice(0, 4) ? '' : `/${iso.slice(0, 4)}`;
  const jour = ecart === 0 ? 'aujourd\'hui' : ecart === 1 ? 'demain' : ecart === -1 ? 'hier' : `le ${iso.slice(8, 10)}/${iso.slice(5, 7)}${annee}`;
  return `${jour} à ${heureDe(iso)}`;
}

/** L'heure du serveur n'est pas celle de cet appareil (fuseau `TZ` oublié, le plus souvent). */
export function heureDifferente(maintenant: string): boolean {
  const m = /(?:([+-])(\d\d):(\d\d)|Z)$/.exec(maintenant);
  if (!m) return false;
  const serveur = m[1] ? (m[1] === '-' ? -1 : 1) * (+m[2] * 60 + +m[3]) : 0;
  return serveur !== -new Date(maintenant).getTimezoneOffset();
}

export function duree(s: number): string {
  if (s < 60) return `${Math.max(1, Math.round(s))} s`;
  const m = Math.round(s / 60);
  return m < 60 ? `${m} min` : `${Math.floor(m / 60)} h ${String(m % 60).padStart(2, '0')}`;
}

/** « 12 livres ajoutés, 3 mis à jour », ou « Rien de nouveau ». */
export function resultat(p: Passage): string {
  const s = (n: number) => (n > 1 ? 's' : '');
  const f = (n: number) => n.toLocaleString('fr-FR');
  const { ajoutes = 0, misAJour = 0, deplaces = 0, retrouves = 0, manquants = 0 } = p;
  // Un dossier sauté est aussi compté comme une erreur : il est montré à part.
  const erreurs = Math.max(0, (p.erreurs ?? 0) - (p.dossiersSautes?.length ?? 0) - (p.autresSautes ?? 0));
  const l = [
    ajoutes && `${f(ajoutes)} livre${s(ajoutes)} ajouté${s(ajoutes)}`, misAJour && `${f(misAJour)} mis à jour`, deplaces && `${f(deplaces)} déplacé${s(deplaces)}`,
    retrouves && `${f(retrouves)} retrouvé${s(retrouves)}`, manquants && `${f(manquants)} manquant${s(manquants)}`, erreurs && `${f(erreurs)} erreur${s(erreurs)}`,
  ].filter(Boolean);
  return l.length ? l.join(', ') : 'Rien de nouveau';
}

// ───── État ─────

class AnalyseAuto {
  /** `null` : pas encore lu, ou serveur qui ne propose pas l'analyse automatique. */
  etat = $state.raw<EtatAnalyseAuto | null>(null);
  enregistrement = $state<BibliothequeAnalysee | null>(null);
  erreur = $state('');
  private lectures = 0;

  /** Bibliothèques à montrer : celle du compte, et la commune à un administrateur, qui la règle pour tous. */
  visibles = $derived.by((): Array<{ id: BibliothequeAnalysee; nom: string; b: EtatBibliotheque }> => {
    const e = this.etat;
    if (!e) return [];
    return [
      ...(baseCompte.commune ? [] : [{ id: 'personnelle' as const, nom: 'Ma bibliothèque', b: e.personnelle }]),
      ...(e.commune && (baseCompte.commune || baseCompte.admin) ? [{ id: 'commune' as const, nom: 'Bibliothèque commune', b: e.commune }] : []),
    ];
  });

  charger = async (): Promise<void> => {
    const n = ++this.lectures;
    try {
      const e = await commandeWeb<EtatAnalyseAuto>('analyse_auto_lire');
      if (n === this.lectures) this.etat = e;
    } catch (e) {
      if (n === this.lectures && [404, 501].includes((e as ErreurHttp).statut)) this.etat = null;
      else console.warn('analyse automatique non relue', e);
    }
  };

  async definir(bibliotheque: BibliothequeAnalysee, planification: Planification): Promise<void> {
    this.enregistrement = bibliotheque;
    this.erreur = '';
    const n = ++this.lectures;
    try {
      const e = await commandeWeb<EtatAnalyseAuto>('analyse_auto_definir', { bibliotheque, planification });
      if (n === this.lectures) this.etat = e;
    } catch (e) {
      this.erreur = texteErreur(e);
      await this.charger();
    } finally {
      this.enregistrement = null;
    }
  }

  /** Suivi pendant la session ; rend la fonction d'arrêt. */
  demarrer(): () => void {
    let arrete = false;
    const arrets: Array<() => void> = [surReconnexion(() => void this.charger())];
    for (const nom of ['analyse-auto-etat', 'bibliotheque-remplacee']) {
      void ecouterWeb(nom, () => void this.charger()).then((f) => (arrete ? f() : arrets.push(f)));
    }
    void this.charger();
    return () => {
      arrete = true;
      arrets.forEach((f) => f());
    };
  }
}

export const analyseAuto = /* @__PURE__ */ new AnalyseAuto();
