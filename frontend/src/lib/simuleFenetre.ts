// MODE SIMULÉ (lot L2) : faux backend de la fenêtre et du lancement (docs/tauri/ipc-fenetre.md),
// utilisé seulement hors de Tauri pour développer et tester l'interface.
//
// Paramètres d'adresse :
// - `?ouvrir=<chemin>` : chemin « passé en argument » au lancement (rendu une seule fois) ;
// - `?plantage` : un rapport de plantage de la session précédente existe (rendu jusqu'à son acquittement) ;
// - `?incidents` : seulement des incidents non bloquants (erreurs JavaScript) : aucune fenêtre au lancement.
// Les erreurs JavaScript envoyées (`noter_erreur_js`) sont gardées dans les traces (`erreursJs`).
// Un dépôt de fichiers est simulé par `window.dispatchEvent(new CustomEvent('comicrust-simule-depot',
// { detail: ['D:\\BD\\x.cbz'] }))` (survol : événement `comicrust-simule-survol`, détail booléen).
// `window.__comicrustSimule.fenetre` expose les traces pour les tests.
import type { ErreurJs, GenreChemin, LancementInitial, RapportPlantage } from './api';

/** Même règle que `fenetre::classer_chemin`, sur le seul texte du chemin (rien n'existe vraiment). */
export function genreSimule(chemin: string): GenreChemin {
  const c = chemin.trim().replace(/^"|"$/g, '');
  if (/absent|introuvable/i.test(c)) return 'absent';
  if (/\.cbl$/i.test(c)) return 'liste';
  const dernier = c.split(/[\\/]/).filter(Boolean).pop() ?? '';
  if (/[\\/]$/.test(c) || !dernier.includes('.')) return 'dossier';
  return 'livre';
}

/** Version affichée dans le titre simulé (le vrai backend utilise `CARGO_PKG_VERSION`). */
export const VERSION_SIMULEE = '0.0.0-simule';

export const COMMANDES_FENETRE = ['definir_titre_fenetre', 'lancement_initial', 'fichiers_transmis', 'classer_chemin', 'lire_plantage', 'acquitter_plantage', 'noter_erreur_js', 'ouvrir_rapport_plantage'];

export interface TracesFenetre {
  /** Titres de fenêtre demandés, dans l'ordre. */
  titres: string[];
  plantageAcquitte: boolean;
  /** Erreurs JavaScript reçues par `noter_erreur_js`. */
  erreursJs: ErreurJs[];
  /** Nombre de « Ouvrir le rapport ». */
  rapportsOuverts: number;
  /** Chemins d'argument déjà rendus. */
  lancements: string[];
}

export function creerFenetreSimulee() {
  const url = new URLSearchParams(location.search);
  let initial = url.get('ouvrir');
  const traces: TracesFenetre = { titres: [], plantageAcquitte: false, lancements: [], erreursJs: [], rapportsOuverts: 0 };
  const entete = '════ ComicRust-Tauri v0.0.0-simule — 2026-11-21 10:00:00 — plantage ════';
  const plantage = url.has('plantage');
  const rapport: RapportPlantage = {
    texte: [
      entete,
      'Système : windows x86_64',
      'Fil : main',
      'Message : plantage simulé',
      'Emplacement : crates/comicrust-tauri/src/exemple.rs:12:5',
      "Pile d'appels :",
      '   0: exemple::fonction\n   1: exemple::main',
      '',
      '════ ComicRust-Tauri v0.0.0-simule — 2026-11-21 09:59:00 — erreur JavaScript ════',
      'Système : windows x86_64',
      "Message : TypeError: x is undefined",
    ].join('\n'),
    resume: plantage
      ? [entete, 'Système : windows x86_64', 'Fil : main', 'Message : plantage simulé'].join('\n')
      : ['════ ComicRust-Tauri v0.0.0-simule — 2026-11-21 09:59:00 — erreur JavaScript ════', 'Message : TypeError: x is undefined'].join('\n'),
    fichier: '(mode simulé) data/plantage.txt',
    plantage,
    incidents: plantage ? 2 : 1,
  };
  const g = globalThis as unknown as { __comicrustSimule?: Record<string, unknown> };
  g.__comicrustSimule ??= {};
  g.__comicrustSimule.fenetre = traces;
  // Titre initial (le vrai backend le fixe à la création de la fenêtre) : repère « ComicRust <version> ».
  document.title = `ComicRust ${VERSION_SIMULEE}`;

  return {
    appeler(commande: string, args: Record<string, unknown>): unknown {
      switch (commande) {
        case 'definir_titre_fenetre': {
          const t = typeof args.titre === 'string' ? args.titre.trim() : '';
          const titre = t ? `${t} — ComicRust ${VERSION_SIMULEE}` : `ComicRust ${VERSION_SIMULEE}`;
          traces.titres.push(titre);
          document.title = titre;
          return null;
        }
        case 'fichiers_transmis':
          // Pas d'autre lancement en mode simulé (un dépôt se simule par `comicrust-simule-depot`).
          return [];
        case 'lancement_initial': {
          if (!initial) return null;
          const l: LancementInitial = { chemin: initial, genre: genreSimule(initial) };
          traces.lancements.push(initial);
          initial = null;
          return l;
        }
        case 'classer_chemin':
          return genreSimule(String(args.chemin ?? ''));
        case 'lire_plantage':
          return (url.has('plantage') || url.has('incidents')) && !traces.plantageAcquitte ? rapport : null;
        case 'acquitter_plantage':
          traces.plantageAcquitte = true;
          return null;
        case 'noter_erreur_js':
          traces.erreursJs.push(args.erreur as ErreurJs);
          return true;
        case 'ouvrir_rapport_plantage':
          traces.rapportsOuverts++;
          return null;
        default:
          return undefined;
      }
    },
  };
}
