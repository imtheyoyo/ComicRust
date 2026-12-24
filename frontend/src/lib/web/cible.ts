// Cible de compilation du front et capacités annoncées par le serveur (docs/docker/API.md).
//
// `vite build --mode web` produit l'interface servie par `comicrust-web` (transport HTTP et SSE).
// Sans ce mode (Tauri, `npm run dev`), `MODE_WEB` est faux et toutes les fonctions sont réputées
// disponibles : le comportement de la version Windows ne change pas.

/** Constante de compilation : les branches « web » disparaissent du paquet Tauri. */
export const MODE_WEB: boolean = import.meta.env.MODE === 'web';

export interface Racine {
  chemin: string;
  genre: 'bibliotheque' | 'extraction';
  ecriture: boolean;
  libelle: string;
}

export interface Utilisateur {
  identifiant: string;
  admin: boolean;
}

/** Réponse de `capacites` (aussi jointe à `GET /api/session`). */
export interface Capacites {
  cible: string;
  version: string;
  utilisateur: Utilisateur;
  ecritureBibliotheque: boolean;
  scriptsActifs: boolean;
  racines: Racine[];
  familles: string[];
  indisponibles: string[];
}

let courantes: Capacites | null = null;

/** Posées à la connexion, avant le montage de l'application (ensuite, seules les racines peuvent changer :
 *  `suiviPartages.ts`). */
export function definirCapacites(c: Capacites): void {
  courantes = c;
}

export const capacites = (): Capacites | null => courantes;

/** La commande existe sur cette cible. */
export const disponible = (commande: string): boolean => !MODE_WEB || !courantes?.indisponibles.includes(commande);

/** Les fichiers de la bibliothèque peuvent être modifiés (écriture des infos, conversion, renommage). */
export const ecritureBibliotheque = (): boolean => !MODE_WEB || !!courantes?.ecritureBibliotheque;

export const scriptsActifs = (): boolean => !MODE_WEB || !!courantes?.scriptsActifs;

export const mysqlDisponible = (): boolean => disponible('configurer_mysql');
