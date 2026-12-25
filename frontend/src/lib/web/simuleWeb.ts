// MODE SIMULÉ de la version web : essayer l'interface de Docker sans serveur (`npm run dev -- --mode web`, puis
// http://localhost:5173/?simule). Les commandes communes viennent de `simule.ts` ; ici, ce qui est propre au
// serveur : session, capacités, dossiers, comptes, base commune, scripts. Chargé en développement seulement.
//
// Paramètres d'adresse, en plus de ceux de `simule.ts` et `simuleScripts.ts` (`n`, `persistance`, `scripts`…) :
// - `?compte=lecteur` : compte non administrateur ; `?connexion` : écran de connexion d'abord ;
// - `?base=comicrack` : base commune de ComicRack, lecture seule ; `&ecriture` : fiches modifiables ;
//   `&droits=non` : l'utilisateur MySQL ne peut pas écrire ; `?base=autonome` : base commune de ComicRust ;
// - `?scripts=0` : scripts non activés ; `?scripts=motif` : activés mais indisponibles ;
//   `&fichiers` : fichiers des livres modifiables par les scripts ; `&sansProtection` ;
// - `?migration` : migration en cours (encadré des tâches) ; `?traduction=0` : traduction non proposée ;
// - analyse automatique et mise à jour des scripts : voir `simuleAnalyse.ts` et `simuleMajScripts.ts`.
// `window.__comicrustCouper()` simule une coupure du flux d'événements, puis son retour.

import type { BibliothequeModifiee, EtatScripts, InfoScript } from '../api';
import type { BaseServeur, EtatMigration } from './baseCommune';
import { disponible, type BaseCompte, type Capacites } from './cible';
import type { ErreurHttp } from './http';
import { creerAnalyseSimulee } from './simuleAnalyse';
import { creerMajScriptsSimulee } from './simuleMajScripts';

const q = new URLSearchParams(location.search);
const admin = q.get('compte') !== 'lecteur';
const genreBase = q.get('base') as 'comicrack' | 'autonome' | null;
let ecriture = q.has('ecriture');
if (genreBase === 'comicrack' && !q.has('mode')) {
  q.set('mode', 'comicrack'); // lu par `simule.ts` à son chargement
  history.replaceState(null, '', `?${q}`);
}
const { appelerSimule, ecouterSimule } = await import('../simule');

// Quelques lectures commencées, sans quoi « Reprendre la lecture » resterait vide.
if (q.get('n') !== '0') {
  for (const [id, page] of [['12', 9], ['27', 40], ['33', 21], ['41', 3], ['58', 15]] as const) {
    try {
      const o = await appelerSimule('ouvrir_livre', { id }) as { jeton: string };
      await appelerSimule('enregistrer_avancement', { jeton: o.jeton, page, termine: false });
      await appelerSimule('fermer_livre', { jeton: o.jeton });
    } catch { /* fichier manquant du jeu simulé */ }
  }
}

const refuser: (statut: number, message: string) => never = (statut, message) => { throw { statut, message } satisfies ErreurHttp; };
const pause = (ms: number) => new Promise((r) => setTimeout(r, ms));
const emettre = (nom: string, charge: unknown) =>
  (globalThis as unknown as { __comicrustSimule: { emettre: (n: string, c: unknown) => void } }).__comicrustSimule.emettre(nom, charge);

let connecte = !q.has('connexion');
const scriptsVoulus = q.get('scripts') !== '0';
const MOTIF_FICHES = 'La base de ComicRack ne reçoit que des modifications de fiches : les livres et les listes se gèrent dans ComicRack.';

function capacites(): Capacites {
  const commune = !!genreBase;
  const modifiable = !commune || (admin && (genreBase === 'autonome' || ecriture));
  const fichesSeulement = genreBase === 'comicrack' && modifiable;
  return {
    cible: 'docker', version: '0.5.0-simule', utilisateur: { identifiant: admin ? 'lea' : 'tom', admin },
    ecritureBibliotheque: false,
    scriptsActifs: admin && scriptsVoulus && q.get('scripts') !== 'motif',
    scripts: !admin || !scriptsVoulus ? null : {
      ...(q.get('scripts') === 'motif' ? { motif: 'le noyau du serveur ne propose pas Landlock.' } : {}),
      ecritureFichiers: q.has('fichiers'), ...(q.has('fichiers') ? {} : { motifFichiers: 'La bibliothèque est montée en lecture seule.' }),
      sansProtection: q.has('sansProtection'),
    },
    racines: [
      { chemin: '/bd', genre: 'bibliotheque', ecriture: false, libelle: 'Bibliothèque' },
      { chemin: admin ? '/extraction' : '/extraction/tom', genre: 'extraction', ecriture: true, libelle: 'Pages extraites' },
    ],
    familles: ['bibliotheque', 'lecteur', 'listes', 'edition'],
    indisponibles: ['lancer_transfert', 'configurer_mysql', 'ouvrir_dossier_fichier', 'reveler_dossier_themes', ...(q.get('traduction') === '0' || !admin || !scriptsVoulus ? ['lire_reglages_traduction', 'enregistrer_reglages_traduction', 'tester_traduction'] : []), 'scripts_auto', 'scripts_lister', 'script_lancer', 'script_repondre', 'script_etat'],
    base: {
      source: commune ? 'commune' : 'personnelle', choix: commune ? ['personnelle', 'commune'] : ['personnelle'], cible: genreBase,
      modifiable, listesModifiables: !commune || (genreBase === 'autonome' && admin), analyse: !commune || (genreBase === 'autonome' && admin),
      suitComicrack: false, fichesSeulement,
      ...(!modifiable ? { motif: admin ? 'La base de ComicRack est en lecture seule.' : 'La bibliothèque commune est en lecture seule pour ce compte.' } : fichesSeulement ? { motif: MOTIF_FICHES } : {}),
    },
  };
}

// ───── Disque du serveur ─────

const DOSSIERS: Record<string, Array<[string, number | null]>> = {
  '/bd': [['Franco-belge', null], ['Comics', null], ['Mangas', null], ['ComicDb.xml', 4_200_000]],
  '/bd/Franco-belge': [['Thalor', null], ['Blaise et Morvan', null]],
  '/bd/Comics': [['Watchers', null], ['liste.cbl', 12_000]],
  '/bd/Mangas': [],
  '/extraction': [['Thalor 012', null], ['Watchers 003', null]],
  '/travail': [['couvertures', null], ['correspondances.csv', 3_400]],
};
function repertoire(chemin: string | null, pourScript: boolean) {
  const racines = pourScript
    ? [{ chemin: '/bd', genre: 'bibliotheque', ecriture: q.has('fichiers'), libelle: 'Bibliothèque' }, { chemin: '/travail', genre: 'travail', ecriture: true, libelle: 'Dossier de travail des scripts' }]
    : capacites().racines;
  if (chemin === null) return { chemin: null, parent: null, racines, entrees: [] };
  if (!racines.some((r) => chemin === r.chemin || chemin.startsWith(`${r.chemin}/`))) refuser(403, 'Ce dossier n\'est pas accessible.');
  const parent = racines.some((r) => r.chemin === chemin) ? null : chemin.slice(0, chemin.lastIndexOf('/'));
  return { chemin, parent, racines, entrees: (DOSSIERS[chemin] ?? []).map(([nom, taille]) => ({ nom, dossier: taille === null, taille })) };
}

// ───── Base commune ─────

let revision = 1;
let base: BaseServeur | null = null;
function lireBase(): BaseServeur {
  base ??= {
    configuree: !!genreBase, revision, cible: genreBase, connexion: genreBase ? { serveur: 'mysql.local', port: 3306, utilisateur: 'comicrust', motDePasseDefini: true, base: genreBase === 'comicrack' ? 'comicrack' : 'comicrust' } : null,
    motDePasse: genreBase ? 'saisi' : 'absent', cle: 'fichier', ecriture: genreBase === 'autonome' || ecriture, ecriturePossible: true,
    comicdb: null, ouverteAuxComptes: true, correspondances: genreBase ? [{ base: '\\\\SERVEUR\\partage', dossier: '/bd', present: true }] : [],
    etat: { enLigne: !!genreBase, nbLivres: 5000 }, comptes: [{ identifiant: 'lea', source: genreBase ? 'commune' : 'personnelle', suitComicrack: false }, { identifiant: 'tom', source: null, suitComicrack: false }],
    serveurImpose: null,
  };
  return { ...base, revision };
}
const apercuChemins = () => ({
  total: 5000, sansFichier: 3, couverts: 4997, sansCorrespondance: 0, verifies: 4997, trouves: 4990, absents: 7, ambigus: 0, complet: true,
  regles: [{ base: '\\\\SERVEUR\\partage', dossier: '/bd', livres: 4997, verifies: 4997, trouves: 4990, exemple: { base: '\\\\SERVEUR\\partage\\Thalor\\Thalor 001.cbz', conteneur: '/bd/Thalor/Thalor 001.cbz' } }], restes: [],
});

// ───── Scripts ─────

/** Script de démonstration : une page à ouvrir, un texte à copier, puis une question. */
const LIEN: InfoScript = {
  id: 'perso/fiche.py:ouvrir', nom: 'Ouvrir la fiche en ligne', groupe: 'Ouvrir la fiche en ligne', fichier: 'perso/fiche.py', hooks: ['Books'], actif: true, origine: 'personnel',
  description: 'Propose la page du livre et copie sa référence.',
};
const WEBP: InfoScript = {
  id: 'conversion_webp.py:convertir', nom: 'Convertir en WebP', groupe: 'Convertir en WebP', fichier: 'conversion_webp.py', hooks: ['Books'], actif: true, origine: 'fourni', modifieFichiers: true,
  description: 'Réécrit les images des livres en WebP.',
};
let runLien: string | null = null;
const journaux = new Map<string, Array<{ nom: string; charge: Record<string, unknown> }>>();
for (const nom of ['script:journal', 'script:progression', 'script:question', 'script:formulaire', 'script:choix', 'script:vignette', 'script:fin', 'script:applique', 'script:ouvrir-url', 'script:copier-texte']) {
  ecouterSimule(nom, (c) => {
    const charge = c as { runId: string };
    journaux.set(charge.runId, [...(journaux.get(charge.runId) ?? []), { nom, charge }]);
  });
}
const repondues = new Set<string>();

async function commandeScript(nom: string, a: Record<string, unknown>): Promise<unknown> {
  if (!capacites().scriptsActifs) refuser(admin ? 501 : 403, 'Les scripts ne sont pas disponibles.');
  if (nom === 'script_lancer' && a.id === LIEN.id) {
    const runId = (runLien = `lien${Date.now()}`);
    setTimeout(() => {
      emettre('script:journal', { runId, genre: 'systeme', texte: 'perso/fiche.py : ouvrir()' });
      emettre('script:ouvrir-url', { runId, url: 'https://www.example.org/bd/thalor-12' });
      emettre('script:ouvrir-url', { runId, url: 'javascript:alert(1)' });
      emettre('script:copier-texte', { runId, texte: 'Thalor, tome 12, référence 978-0-00-000000-2' });
      emettre('script:question', { runId, reqId: 1, genre: 'message', titre: LIEN.nom, texte: 'La page du livre est prête : ouvrez-la, puis revenez ici.' });
    }, 60);
    return runId;
  }
  if (a.runId !== undefined && a.runId === runLien) {
    if (nom === 'script_etat') return { runId: runLien, evenements: journaux.get(runLien!) ?? [] };
    emettre('script:fin', { runId: runLien, etat: nom === 'script_arreter' ? 'annule' : 'termine', nbModifs: 0 });
    return null;
  }
  if (nom === 'script_etat') {
    const runId = (a.runId as string | undefined) ?? (await appelerSimule('scripts_lister', {}) as EtatScripts).executionEnCours;
    const l = runId ? journaux.get(runId) : undefined;
    return l ? { runId, evenements: l.filter((x) => !repondues.has(`${runId}#${String(x.charge.reqId)}`)) } : null;
  }
  if (nom === 'script_repondre') repondues.add(`${String(a.runId)}#${String(a.reqId)}`);
  const r = await appelerSimule(nom, a);
  if (nom !== 'scripts_lister' && nom !== 'scripts_recharger' && nom !== 'scripts_activer') return r;
  const e = r as EtatScripts;
  return {
    ...e, auto: false, ecritureFichiers: q.has('fichiers'), ...(q.has('fichiers') ? {} : { motifFichiers: capacites().scripts?.motifFichiers }),
    scripts: e.scripts.length ? [...e.scripts.filter((s) => !s.hooks.includes('NewBooks')).map((s) => ({ ...s, origine: 'fourni' as const })), WEBP, LIEN] : [],
  };
}

const majScripts = creerMajScriptsSimulee({ pause, refuser, etatScripts: () => commandeScript('scripts_lister', {}) });
const analyse = creerAnalyseSimulee({ base: () => capacites().base as BaseCompte, admin, emettre, refuser });

// ───── Migration ─────

let fait = 1200;
const migration = (): EtatMigration | null => (!q.has('migration') || !admin ? null : {
  id: 'm1', nature: 'copie', etape: 'copie', fait, total: 5000, source: 'base personnelle', cible: 'comicrust@mysql.local', cibleGenre: 'mysql', debut: new Date().toISOString(),
  fin: null, message: null, bilan: null, peut: ['annuler'],
});
if (q.has('migration')) {
  setInterval(() => {
    fait = Math.min(4900, fait + 40);
    emettre('migration-progression', migration());
  }, 800);
}

// ───── Aiguillage ─────

async function commande(nom: string, a: Record<string, unknown>): Promise<unknown> {
  if (!disponible(nom)) refuser(501, 'Cette fonction n\'est pas disponible dans la version Docker.');
  if (nom.startsWith('scripts_maj_')) return majScripts(nom, a);
  if (nom.startsWith('script')) return commandeScript(nom, a);
  switch (nom) {
    case 'analyse_auto_lire': return analyse.lire();
    case 'analyse_auto_definir': return analyse.definir(a as unknown as Parameters<typeof analyse.definir>[0]);
    case 'capacites': return capacites();
    case 'lister_repertoire': return repertoire((a.chemin as string | null) ?? null, a.pourScript === true);
    case 'jetons_lister': return [];
    case 'comptes_lister': return [{ identifiant: 'lea', admin: true, cree: '2026-01-05', dossiers: null, dossiersAbsents: null }, { identifiant: 'tom', admin: false, cree: '2026-02-11', dossiers: ['/bd/Mangas'], dossiersAbsents: [] }];
    case 'base_lire': return admin ? lireBase() : refuser(403, 'Action réservée aux administrateurs.');
    case 'base_tester':
      await pause(500);
      return { description: 'comicrust@mysql.local:3306/comicrack', version: '8.0.40', nbLivres: 5000, schema: a.cible === 'comicrack' ? 'present' : 'absent', chemins: 'windows', prefixes: [{ base: '\\\\SERVEUR\\partage', livres: 4997 }],
        ...(a.cible === 'comicrack' ? { ecriture: q.get('droits') === 'non' ? { possible: false, motif: 'L\'utilisateur MySQL « comicrust » ne peut pas modifier la table comics.' } : { possible: true, motif: null } } : {}) };
    case 'base_apercu_chemins': return apercuChemins();
    case 'base_proposer_chemins': return { propositions: [{ base: '\\\\SERVEUR\\partage', dossier: '/bd', livres: 4997, verifies: 200, trouves: 199 }], restes: [] };
    case 'base_definir': {
      await pause(400);
      const d = a as unknown as BaseServeur & { confirmerEcriture?: boolean };
      if (d.cible === 'comicrack' && d.ecriture && !d.confirmerEcriture) refuser(400, 'Confirmez l\'écriture dans la base de ComicRack.');
      ecriture = d.ecriture;
      revision++;
      base = { ...lireBase(), ecriture: d.ecriture, ouverteAuxComptes: d.ouverteAuxComptes, configuree: true, cible: d.cible };
      await appelerSimule('enregistrer_reglages_edition', { reglages: { ecritureComicrack: ecriture } });
      setTimeout(() => emettre('bibliotheque-remplacee', {}), 50);
      return lireBase();
    }
    case 'migration_etat': return migration();
    case 'extraire_pages': await pause(6000); break;
    case 'lancer_scan_auto': return false;
    case 'lire_fiches': {
      const f = await appelerSimule(nom, a) as { ids: string[] };
      return ecriture ? { ...f, versions: Object.fromEntries(f.ids.map((id) => [id, 1])) } : f;
    }
  }
  try {
    return await appelerSimule(nom, a);
  } catch (e) {
    return refuser(500, e instanceof Error ? e.message : String(e));
  }
}

/** Remplace `requete` : mêmes chemins, mêmes rejets que le serveur. */
export async function requeteSimulee(chemin: string, corps?: unknown): Promise<unknown> {
  if (genreBase === 'comicrack' && ecriture) await ouvrirEcriture;
  if (chemin === '/api/etat-initial') return { configure: true, version: '0.5.0-simule' };
  if (chemin === '/api/session') return connecte ? { utilisateur: capacites().utilisateur, capacites: capacites() } : refuser(401, 'Session fermée.');
  if (chemin === '/api/connexion') { connecte = true; return { utilisateur: capacites().utilisateur }; }
  if (chemin === '/api/deconnexion') return null;
  return commande(decodeURIComponent(chemin.replace('/api/cmd/', '')), (corps ?? {}) as Record<string, unknown>);
}
const ouvrirEcriture = genreBase === 'comicrack' && ecriture ? appelerSimule('enregistrer_reglages_edition', { reglages: { ecritureComicrack: true } }) : null;

export const ecouterWebSimule = (nom: string, rappel: (c: unknown) => void): (() => void) => ecouterSimule(nom, rappel);

(globalThis as { __comicrustWeb?: unknown }).__comicrustWeb = {
  emettre,
  passer: () => analyse.passer(),
  /** Modification venue de ComicRack ou d'un autre compte. */
  modifier: () => emettre('bibliotheque-modifiee', { ids: [], origine: 'externe' } as unknown as BibliothequeModifiee),
};
