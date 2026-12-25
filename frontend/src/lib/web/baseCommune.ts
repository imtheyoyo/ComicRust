// Commandes de la bibliothèque commune et de la migration (docs/docker/API.md, section 11). Rejettent avec
// une `ErreurHttp` (le statut compte : 409, 501, 503). N'est chargé que par le paquet web.

import { configurerPremierDemarrage, ouvrirBibliotheque, type EtatBiblio, type ParametresMysql, type ParametresMysqlPublic } from '../api';
import { baseCompte } from './baseCompte.svelte';
import { definirCapacites, type Capacites } from './cible';
import { commandeWeb } from './http';

export type CibleBase = 'comicrack' | 'autonome';
export type SourceCompte = 'personnelle' | 'commune';
export type ReprisAvancement = 'aucun' | 'personnelle' | 'comicrack';

/** Préfixe de la base (`\\SERVEUR\partage`) relié à un dossier du serveur. */
export interface Correspondance {
  base: string;
  dossier: string;
}

export interface BaseServeur {
  configuree: boolean;
  revision: number;
  cible: CibleBase | null;
  connexion: ParametresMysqlPublic | null;
  /** `absent` alors que `configuree` est vrai : à ressaisir. */
  motDePasse: 'fichier' | 'saisi' | 'absent';
  cle: 'fichier' | 'data' | null;
  ecriture: boolean;
  /** Faux (serveur 0.3.0) : une base de ComicRack ne se règle qu'en lecture seule. */
  ecriturePossible: boolean;
  comicdb: { chemin: string; present: boolean; modifie: string | null } | null;
  ouverteAuxComptes: boolean;
  correspondances: Array<Correspondance & { present: boolean }>;
  etat: { enLigne: boolean; message?: string; nbLivres?: number; illisibles?: number };
  comptes: Array<{ identifiant: string; source: SourceCompte | null; suitComicrack: boolean }>;
  /** Seul serveur qui reçoit le mot de passe du fichier secret. */
  serveurImpose: { serveur: string; port: number } | null;
}

export interface ResultatTest {
  description: string;
  version: string;
  nbLivres: number | null;
  /** `comicrack` : la base est celle de ComicRack, ComicRust n'y crée rien. */
  schema: 'present' | 'absent' | 'ancien' | 'recent' | 'comicrack';
  chemins: 'windows' | 'conteneur' | 'mixtes' | 'aucun';
  prefixes: Array<{ base: string; livres: number }>;
  /** Base de ComicRack : cet utilisateur MySQL peut-il modifier les fiches ? Absent d'un serveur 0.3.0. */
  ecriture?: { possible: boolean; motif: string | null };
}

export interface Reste {
  base: string;
  livres: number;
  exemple: string;
}

export interface ApercuChemins {
  total: number;
  sansFichier: number;
  couverts: number;
  sansCorrespondance: number;
  verifies: number;
  trouves: number;
  absents: number;
  ambigus: number;
  /** Faux : la vérification sur le disque s'est arrêtée au bout de 10 s. */
  complet: boolean;
  regles: Array<Correspondance & { livres: number; verifies: number; trouves: number; exemple: { base: string; conteneur: string } | null }>;
  restes: Reste[];
}

export interface Propositions {
  propositions: Array<Correspondance & { livres: number; verifies: number; trouves: number }>;
  restes: Reste[];
}

/** Connexion à employer avant son enregistrement ; vide : celle qui est enregistrée. */
export type ConnexionProposee = { cible: CibleBase; connexion: ParametresMysql } | Record<string, never>;

export interface DemandeBase {
  revision: number;
  cible: CibleBase;
  connexion: ParametresMysql;
  ecriture: boolean;
  confirmerEcriture?: boolean;
  comicdb: string | null;
  ouverteAuxComptes: boolean;
  correspondances: Correspondance[];
}

export const lireBase = () => commandeWeb<BaseServeur>('base_lire');
export const testerBase = (cible: CibleBase, connexion: ParametresMysql) => commandeWeb<ResultatTest>('base_tester', { cible, connexion });
export const definirBase = (d: DemandeBase) => commandeWeb<BaseServeur>('base_definir', d);
export const retirerBase = (revision: number) => commandeWeb<null>('base_retirer', { revision });
export const apercuChemins = (c: ConnexionProposee, correspondances: Correspondance[]) =>
  commandeWeb<ApercuChemins>('base_apercu_chemins', { ...c, correspondances });
export const proposerChemins = (c: ConnexionProposee) => commandeWeb<Propositions>('base_proposer_chemins', c);

/** Copie de ComicDb.xml lue en entier, avant de la régler. */
export interface ControleComicdb {
  chemin: string;
  modifie: string | null;
  listes: number;
}
export const controlerComicdb = (chemin: string) => commandeWeb<ControleComicdb>('base_controler_comicdb', { chemin });

/** Relit ce que le compte peut faire. Les dossiers partagés sont suivis à part (`suiviPartages.ts`). */
export async function relireBaseCompte(): Promise<void> {
  const c = await commandeWeb<Capacites>('capacites');
  definirCapacites(c);
  baseCompte.poser(c);
}

/** Change la bibliothèque du compte puis l'ouvre. Une bibliothèque personnelle absente est créée. */
export async function choisirSource(source: SourceCompte, avancement: ReprisAvancement): Promise<EtatBiblio> {
  baseCompte.enChoix = true;
  try {
    await commandeWeb<null>('base_choisir', { source, avancement });
    await relireBaseCompte();
    let e = await ouvrirBibliotheque();
    if (e.premierDemarrage && source === 'personnelle') {
      e = await configurerPremierDemarrage({ mode: 'autonome' });
      await relireBaseCompte();
    }
    baseCompte.changements++;
    return e;
  } finally {
    baseCompte.enChoix = false;
  }
}

// ───────────────────────────── Migration (section 11.7) ─────────────────────────────

export type SourceMigration =
  | { genre: 'personnelle' }
  | { genre: 'commune' }
  | { genre: 'comicrack'; connexion: ParametresMysql; comicdb: string | null }
  | { genre: 'comicdb'; comicdb: string };
export type CibleMigration = { genre: 'personnelle' } | { genre: 'commune' } | { genre: 'mysql'; connexion: ParametresMysql };
export type NatureMigration = 'copie' | 'import' | 'fusion';

export interface ApercuMigration {
  source: { description: string; livres: number; listes: number; dossiers: number };
  cible: { description: string; livres: number; listes: number; vide: boolean; schema: string };
  nature: NatureMigration;
  chemins: ApercuChemins | null;
  /** Ajout à une bibliothèque qui a déjà des livres. */
  ajout: { ajoutes: number; conserves: number } | null;
  /** Présent : la migration ne peut pas partir. */
  bloque: string | null;
  avertissements: string[];
}

export type EtapeMigration = 'lecture' | 'copie' | 'verification' | 'verifiee' | 'terminee' | 'interrompue' | 'annulee' | 'echec';
/** `avancement` : bibliothèque en service, avancement de lecture encore à reprendre. */
export type ActionMigration = 'annuler' | 'reprendre' | 'basculer' | 'oublier' | 'avancement';

export interface EtatMigration {
  id: string;
  nature: NatureMigration;
  etape: EtapeMigration;
  fait: number;
  total: number;
  source: string;
  cible: string;
  /** Ce que la bascule changera : la base du compte, ou celle de tous. */
  cibleGenre: CibleMigration['genre'];
  debut: string;
  fin: string | null;
  message: string | null;
  bilan: {
    livres: { source: number; cible: number; differents: number };
    listes: { source: number; cible: number; differents: number };
    dossiers: { source: number; cible: number };
    ajoutes: number;
    /** Fusion : livres déjà là, laissés tels quels. */
    conserves: number;
    misAJour: number;
    ecartes: number;
    sansCorrespondance: number;
    lectures: number;
    doublons: number;
    avertissements: string[];
  } | null;
  peut: ActionMigration[];
}

export interface DemandeMigration {
  source: SourceMigration;
  cible: CibleMigration;
  correspondances: Correspondance[];
}
export interface OptionsMigration {
  listes: boolean;
  dossiers: boolean;
  avancement: 'moi' | 'aucun';
}

export const apercuMigration = (d: DemandeMigration) => commandeWeb<ApercuMigration>('migration_apercu', d);
export const lancerMigration = (d: DemandeMigration, options: OptionsMigration, confirmerFusion: boolean) =>
  commandeWeb<{ id: string }>('migration_lancer', { ...d, options, ...(confirmerFusion ? { confirmerFusion } : {}) });
export const etatMigration = () => commandeWeb<EtatMigration | null>('migration_etat');
export const annulerMigration = (id: string, effacer: boolean) => commandeWeb<null>('migration_annuler', { id, effacer });
export const reprendreMigration = (id: string) => commandeWeb<null>('migration_reprendre', { id });
export const reprendreAvancement = (id: string) => commandeWeb<null>('migration_avancement', { id });
export const oublierMigration = (id: string) => commandeWeb<null>('migration_oublier', { id });
export const basculerMigration = (id: string, ouverteAuxComptes?: boolean) =>
  commandeWeb<null>('migration_basculer', { id, ...(ouverteAuxComptes === undefined ? {} : { ouverteAuxComptes }) });

// ───────────────────────────── Affichage ─────────────────────────────

export const nombre = (n: number) => n.toLocaleString('fr-FR');
export const compter = (n: number, mot: string) => `${nombre(n)} ${mot}${n > 1 ? 's' : ''}`;

/** Date du serveur (texte ISO) en clair ; texte d'origine si elle n'est pas reconnue. */
export function dateHeure(v: string | null): string {
  if (!v) return 'date inconnue';
  const d = new Date(v);
  return Number.isNaN(d.getTime()) ? v : d.toLocaleString('fr-FR', { dateStyle: 'long', timeStyle: 'short' });
}

/** La page est servie sans chiffrement, hors de cet ordinateur : une saisie circule en clair. */
export const pageEnClair = (): boolean =>
  location.protocol === 'http:' && !['localhost', '127.0.0.1', '[::1]'].includes(location.hostname);
