// Cible de compilation du front et capacités annoncées par le serveur (docs/docker/API.md).
//
// `vite build --mode web` produit l'interface servie par `comicrust-web` (transport HTTP et SSE).
// Sans ce mode (Tauri, `npm run dev`), `MODE_WEB` est faux et toutes les fonctions sont réputées
// disponibles : le comportement de la version Windows ne change pas.

/** Constante de compilation : les branches « web » disparaissent du paquet Tauri. */
export const MODE_WEB: boolean = import.meta.env.MODE === 'web';

export interface Racine {
  chemin: string;
  /** `travail` : dossier des scripts du compte (seulement pour les champs d'un script). */
  genre: 'bibliotheque' | 'extraction' | 'travail';
  ecriture: boolean;
  libelle: string;
}

export interface Utilisateur {
  identifiant: string;
  admin: boolean;
}

/** Bibliothèque du compte connecté (docs/docker/API.md, section 11.3). `source: null` : rien de choisi. */
export interface BaseCompte {
  source: 'personnelle' | 'commune' | null;
  /** Sources que ce compte peut choisir. */
  choix: Array<'personnelle' | 'commune'>;
  /** Genre de la base commune ; `null` en bibliothèque personnelle. */
  cible: 'comicrack' | 'autonome' | null;
  modifiable: boolean;
  listesModifiables: boolean;
  analyse: boolean;
  suitComicrack: boolean;
  /** Raison à montrer quand `modifiable` est faux (ou, avec `fichesSeulement`, pour ce qui n'est pas une fiche). */
  motif?: string;
  /** Base de ComicRack ouverte en écriture : les fiches se modifient, rien d'autre (section 11.11). */
  fichesSeulement?: boolean;
}

/** Scripts Python du serveur, pour un administrateur (section 12.2). */
export interface CapacitesScripts {
  /** Activés mais inutilisables : pourquoi. */
  motif?: string;
  /** Les scripts peuvent modifier, renommer et déplacer les fichiers des livres. */
  ecritureFichiers: boolean;
  motifFichiers?: string;
  /** Lancés sans enfermement (choix fait dans le compose). */
  sansProtection: boolean;
}

/** Réponse de `capacites` (aussi jointe à `GET /api/session`). */
export interface Capacites {
  cible: string;
  version: string;
  utilisateur: Utilisateur;
  ecritureBibliotheque: boolean;
  scriptsActifs: boolean;
  /** `null` ou absent : rien à montrer à ce compte. */
  scripts?: CapacitesScripts | null;
  racines: Racine[];
  familles: string[];
  indisponibles: string[];
  /** Absent d'un serveur antérieur à la 0.3.0. */
  base?: BaseCompte;
}

let courantes: Capacites | null = null;

/** Posées à la connexion, avant le montage de l'application (ensuite, les racines et la bibliothèque peuvent changer :
 *  `suiviPartages.ts`, `suiviBase.ts`). */
export function definirCapacites(c: Capacites): void {
  courantes = c;
}

export const capacites = (): Capacites | null => courantes;

/** `indisponibles` est la liste fixe du serveur : les commandes de scripts y restent, ouvertes ou non à ce compte.
 *  C'est `scriptsActifs` qui le dit ; automatismes et mises à jour des scripts n'existent pas ici. */
const commandeDeScript = (c: string): boolean => /^scripts?_/.test(c) && c !== 'scripts_auto' && !c.startsWith('scripts_maj_');

/** La commande existe sur cette cible. */
export const disponible = (commande: string): boolean =>
  !MODE_WEB || !courantes?.indisponibles.includes(commande) || (courantes.scriptsActifs && commandeDeScript(commande));

/** Les fichiers de la bibliothèque peuvent être modifiés (écriture des infos, conversion, renommage). */
export const ecritureBibliotheque = (): boolean => !MODE_WEB || !!courantes?.ecritureBibliotheque;

export const scriptsActifs = (): boolean => !MODE_WEB || !!courantes?.scriptsActifs;

export const mysqlDisponible = (): boolean => disponible('configurer_mysql');
