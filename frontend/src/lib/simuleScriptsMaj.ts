// MODE SIMULÉ (tauri-v1.0.6) : faux backend de la mise à jour des scripts
// (docs/tauri/ipc-scripts-maj.md), utilisé seulement hors de Tauri. Rien n'est téléchargé.
//
// Paramètres d'adresse :
// - `?scriptsMaj=ajour` : à jour, avec des fichiers seulement signalés (retiré du lot, exemple
//   modifié sans nouvelle version) ; `?scriptsMaj=vide` : tout est à jour, rien à signaler ;
// - `?scriptsMaj=echec` : GitHub injoignable ; `?scriptsMaj=introuvable` : manifeste absent (404) ;
// - `?scriptsMaj=version` : version minimale de l'application non atteinte ;
// - `?scriptsMaj=ancien` : lot publié plus ancien que le lot installé ;
// - `?scriptsMaj=echecInstall` : fichier téléchargé qui ne correspond pas au manifeste (cache de
//   GitHub juste après une publication : rien n'est modifié).
import type { BilanScriptsMaj, ChangementScript, EtatFichierScript, VerifScripts } from './api';

export interface ContexteScriptsMaj {
  pause: (ms: number) => Promise<unknown>;
  /** État des scripts (relu après l'installation). */
  etatScripts: () => unknown;
}

/** [chemin, état, taille, nouvelle version publiée] */
const LOT: Array<[string, EtatFichierScript, number, boolean]> = [
  ['exemples/nettoyage.py', 'miseAJour', 21_400, true],
  ['exemples/bd2/motifs.json', 'miseAJour', 6_100, true],
  ['exemples/nouveau_script.py', 'nouveau', 3_800, true],
  ['exemples/ranger_fichiers.py', 'modifie', 15_200, true],
  ['exemples/comic_vine.py', 'supprime', 18_900, true],
  ['exemples/ancien_exemple.py', 'retire', 0, false],
];
/** Variante « ajour » : seulement des fichiers signalés. */
const SIGNALES: Array<[string, EtatFichierScript, number, boolean]> = [
  ['exemples/ranger_fichiers.py', 'modifie', 15_200, false],
  ['exemples/ancien_exemple.py', 'retire', 0, false],
];

export function creerScriptsMajSimulee(ctx: ContexteScriptsMaj) {
  const variante = new URLSearchParams(location.search).get('scriptsMaj') ?? '';
  /** Fichiers encore à installer (retirés au fil des installations simulées). */
  let restants = variante === 'ajour' ? [...SIGNALES] : variante === 'vide' ? [] : [...LOT];
  let installee = '2026.11.29';

  function verif(): VerifScripts {
    const ancien = variante === 'ancien';
    const changements: ChangementScript[] = ancien
      ? []
      : restants.map(([chemin, etat, taille, nouvelleVersion]) => ({
        chemin, etat, taille, coche: etat === 'miseAJour' || etat === 'nouveau', nouvelleVersion,
      }));
    return {
      versionLot: ancien ? '2026.11.20' : '2026.12.01', versionLotInstallee: installee, versionMinimale: '1.0.6',
      versionApplication: '1.0.6', lotPlusAncien: ancien, aJour: 7, disponibles: changements.filter((c) => c.coche).length,
      scriptsAJour: !changements.some((c) => c.nouvelleVersion), changements,
    };
  }

  async function appeler(commande: string, args: Record<string, unknown>): Promise<unknown> {
    switch (commande) {
      case 'scripts_maj_verifier':
        await ctx.pause(600);
        if (variante === 'echec') throw new Error('GitHub injoignable : vérifie la connexion (connexion refusée, simulé)');
        if (variante === 'introuvable') throw new Error('Aucun lot de scripts publié à cette adresse (manifeste introuvable, code 404)');
        if (variante === 'version') {
          throw new Error('les scripts publiés demandent ComicRust 9.0.0 ou plus récent (version actuelle : 1.0.6) : mettez d\'abord l\'application à jour (Aide ▸ Rechercher des mises à jour)');
        }
        return verif();
      case 'scripts_maj_installer': {
        await ctx.pause(800);
        const chemins = new Set(((args.chemins as string[]) ?? []).map((c) => c.toLowerCase()));
        if (variante === 'echecInstall') {
          throw new Error('« exemples/nettoyage.py » : le fichier téléchargé ne correspond pas au manifeste publié (taille différente) : '
            + 'installation refusée par sécurité ; si une nouvelle version des scripts vient d\'être publiée sur GitHub, son cache peut encore '
            + 'servir l\'ancienne pendant quelques minutes : réessaie dans quelques minutes. Rien n\'a été modifié.');
        }
        const pris = restants.filter(([c, e]) => chemins.has(c.toLowerCase()) && e !== 'retire');
        restants = restants.filter((r) => !pris.includes(r));
        installee = '2026.12.01';
        const sauvegardes = pris.filter(([, e]) => e === 'modifie').map(([c]) => c);
        const bilan: BilanScriptsMaj = {
          versionLot: '2026.12.01', installes: pris.map(([c]) => c), sauvegardes,
          ...(sauvegardes.length ? { dossierSauvegarde: '(mode simulé) data\\sauvegardes\\scripts\\2026-12-01_10-00-00' } : {}),
        };
        return { bilan, etat: await ctx.etatScripts() };
      }
      default:
        return undefined;
    }
  }

  return { appeler };
}
