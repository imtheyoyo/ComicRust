// MODE SIMULÉ (tauri-v1.0.6) : faux backend de la mise à jour des scripts
// (docs/tauri/ipc-scripts-maj.md), utilisé seulement hors de Tauri. Rien n'est téléchargé.
//
// Paramètres d'adresse :
// - `?scriptsMaj=ajour` : tout est à jour ; `?scriptsMaj=echec` : GitHub injoignable ;
// - `?scriptsMaj=version` : version minimale de l'application non atteinte ;
// - `?scriptsMaj=ancien` : lot publié plus ancien que le lot installé ;
// - `?scriptsMaj=echecInstall` : empreinte d'un fichier téléchargé fausse (rien n'est modifié).
import type { BilanScriptsMaj, ChangementScript, EtatFichierScript, VerifScripts } from './api';

export interface ContexteScriptsMaj {
  pause: (ms: number) => Promise<unknown>;
  /** État des scripts (relu après l'installation). */
  etatScripts: () => unknown;
}

const LOT: Array<[string, EtatFichierScript, number]> = [
  ['exemples/nettoyage.py', 'miseAJour', 21_400],
  ['exemples/bd2/motifs.json', 'miseAJour', 6_100],
  ['exemples/nouveau_script.py', 'nouveau', 3_800],
  ['exemples/ranger_fichiers.py', 'modifie', 15_200],
  ['exemples/comic_vine.py', 'supprime', 18_900],
  ['exemples/ancien_exemple.py', 'retire', 0],
];

export function creerScriptsMajSimulee(ctx: ContexteScriptsMaj) {
  const variante = new URLSearchParams(location.search).get('scriptsMaj') ?? '';
  /** Fichiers encore à installer (retirés au fil des installations simulées). */
  let restants = variante === 'ajour' ? LOT.filter(([, e]) => e === 'retire') : [...LOT];
  let installee = '2026.11.29';

  function verif(): VerifScripts {
    const ancien = variante === 'ancien';
    const changements: ChangementScript[] = ancien
      ? []
      : restants.map(([chemin, etat, taille]) => ({ chemin, etat, taille, coche: etat === 'miseAJour' || etat === 'nouveau' }));
    return {
      versionLot: ancien ? '2026.11.20' : '2026.12.01', versionLotInstallee: installee, versionMinimale: '1.0.6',
      versionApplication: '1.0.6', lotPlusAncien: ancien, aJour: 7, disponibles: changements.filter((c) => c.coche).length, changements,
    };
  }

  async function appeler(commande: string, args: Record<string, unknown>): Promise<unknown> {
    switch (commande) {
      case 'scripts_maj_verifier':
        await ctx.pause(600);
        if (variante === 'echec') throw new Error('GitHub injoignable ou manifeste des scripts absent : connexion refusée (simulé)');
        if (variante === 'version') {
          throw new Error('les scripts publiés demandent ComicRust 9.0.0 ou plus récent (version actuelle : 1.0.6) : mettez d\'abord l\'application à jour (Aide ▸ Rechercher des mises à jour)');
        }
        return verif();
      case 'scripts_maj_installer': {
        await ctx.pause(800);
        const chemins = new Set(((args.chemins as string[]) ?? []).map((c) => c.toLowerCase()));
        if (variante === 'echecInstall') {
          throw new Error('« exemples/nettoyage.py » : fichier téléchargé différent de celui annoncé (taille ou empreinte SHA-256) : rien n\'a été modifié');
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
