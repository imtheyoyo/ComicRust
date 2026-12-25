// Scripts Python dans la version web (docs/docker/API.md, section 12) : avis avant de lancer, liens et textes
// à copier demandés par un script, reprise de l'exécution après un rechargement de la page ou une coupure du
// flux. Le reste est commun à l'application (`scripts.svelte.ts`). Paquet web seulement.

import { toasts } from '../toast.svelte';
import { ExecutionScript, scripts } from '../scripts.svelte';
import type { HookScript, InfoScript } from '../api';
import { commandeWeb, ecouterWeb, rejouerEvenements, surReconnexion } from './http';

// ───── Avis avant le lancement ─────

export interface DemandeLancement {
  script: InfoScript;
  hook: HookScript;
  ids: string[];
  /** Fiches en lecture seule : rien ne pourra être appliqué. Sinon, seulement les fichiers des livres. */
  fiches: boolean;
  motif: string;
}

/** Lien ou texte transmis par un script : un navigateur n'ouvre rien et ne copie rien sans un clic. */
export interface DemandeScript {
  n: number;
  genre: 'lien' | 'texte';
  valeur: string;
  fait: boolean;
}

/** Exécution gardée d'un chargement de la page à l'autre (l'événement ne nomme pas le script). */
interface Memoire {
  runId: string;
  script: InfoScript;
  hook: HookScript;
  ids: string[];
}
const CLE = 'comicrust.script.enCours';
/** Au-delà, les plus anciennes demandes partent (script qui ouvrirait une page par livre). */
const MAX_DEMANDES = 20;

/** Les raisons du serveur s'écrivent aussi au milieu d'une phrase : majuscule et point pour une phrase entière. */
export const enPhrase = (t: string): string => t.charAt(0).toUpperCase() + t.slice(1).replace(/([^.!?…])$/, '$1.');

/** Le serveur ne garde que la dernière demande d'un script : les autres sont gardées ici, pour un rechargement. */
const CLE_DEMANDES = 'comicrust.script.demandes';
function lireDemandes(runId: string): DemandeScript[] {
  try {
    const m = JSON.parse(sessionStorage.getItem(CLE_DEMANDES) ?? 'null') as { runId: string; liste: DemandeScript[] } | null;
    return m?.runId === runId && Array.isArray(m.liste) ? m.liste : [];
  } catch {
    return [];
  }
}

class ScriptsWeb {
  avis = $state.raw<DemandeLancement | null>(null);
  demandes = $state<DemandeScript[]>([]);
  private numero = 0;
  /** Avis « fichiers en lecture seule » déjà montré sur cette page. */
  fichiersAnnonces = false;

  ajouter(genre: DemandeScript['genre'], valeur: string): void {
    if (this.demandes.some((d) => d.genre === genre && d.valeur === valeur)) return;
    this.demandes = [...this.demandes.slice(-MAX_DEMANDES + 1), { n: ++this.numero, genre, valeur, fait: false }];
    this.garder();
  }
  /** Rend celles d'une exécution reprise. */
  reprendre(runId: string): void {
    this.demandes = lireDemandes(runId);
    this.numero = Math.max(this.numero, ...this.demandes.map((d) => d.n));
  }
  garder(): void {
    try {
      sessionStorage.setItem(CLE_DEMANDES, JSON.stringify({ runId: scripts.execution?.runId, liste: this.demandes }));
    } catch { /* stockage indisponible, ou texte trop long */ }
  }
  vider(): void {
    this.demandes = [];
    try { sessionStorage.removeItem(CLE_DEMANDES); } catch { /* stockage indisponible */ }
  }
}
export const scriptsWeb = /* @__PURE__ */ new ScriptsWeb();

/** Lance un script, après un avis si la base ou les fichiers des livres sont en lecture seule. */
export async function lancerAvecAvis(script: InfoScript, hook: HookScript, ids: string[]): Promise<void> {
  if (hook !== 'ConfigScript') {
    await scripts.charger(); // droits à jour : un administrateur a pu les changer
    const e = scripts.etat;
    if (e && !e.ecritureAutorisee) {
      scriptsWeb.avis = { script, hook, ids, fiches: true, motif: e.motifLectureSeule ?? 'La bibliothèque est en lecture seule.' };
      return;
    }
    if (e && e.ecritureFichiers === false && !scriptsWeb.fichiersAnnonces) {
      scriptsWeb.avis = { script, hook, ids, fiches: false, motif: e.motifFichiers ?? 'Les fichiers des livres sont en lecture seule.' };
      return;
    }
  }
  scriptsWeb.vider();
  await lancer(script, hook, ids);
}
/** Lancement refusé : la liste est relue, les scripts fournis ont pu changer (mise à jour, section 12.9). */
async function lancer(script: InfoScript, hook: HookScript, ids: string[]): Promise<void> {
  await scripts.lancer(script, hook, ids);
  if (scripts.execution?.erreur && !scripts.execution.runId) void scripts.charger();
}
export function confirmerLancement(): void {
  const d = scriptsWeb.avis;
  scriptsWeb.avis = null;
  if (!d) return;
  if (!d.fiches) scriptsWeb.fichiersAnnonces = true;
  scriptsWeb.vider();
  void lancer(d.script, d.hook, d.ids);
}

/** Adresse http(s) seulement, déjà vérifiée par le serveur ; tout le reste est ignoré. */
export function adresseSure(url: unknown): URL | null {
  try {
    const u = new URL(String(url));
    return (u.protocol === 'https:' || u.protocol === 'http:') && u.hostname ? u : null;
  } catch {
    return null;
  }
}

// ───── Reprise ─────

function lireMemoire(): Memoire | null {
  try {
    const m = JSON.parse(sessionStorage.getItem(CLE) ?? 'null') as Memoire | null;
    return m?.runId && m.script?.nom ? m : null;
  } catch {
    return null;
  }
}
/** Appelé par la fenêtre du script tant qu'elle est ouverte ; la fonction rendue oublie l'exécution. */
export function memoriserExecution(e: ExecutionScript): () => void {
  const runId = e.runId;
  // Différé : pendant la destruction d'un composant, Svelte rend encore les anciennes valeurs.
  const oublier = () => queueMicrotask(() => {
    if (scripts.execution?.runId === runId) return; // fenêtre refaite pour la même exécution (reprise)
    if (!scripts.execution) scriptsWeb.vider();
    if (lireMemoire()?.runId === runId) sessionStorage.removeItem(CLE);
  });
  if (!runId) return () => {};
  try {
    const m: Memoire = { runId, script: { ...e.script, image: undefined }, hook: e.hook, ids: e.ids.length > 500 ? [] : [...e.ids] };
    sessionStorage.setItem(CLE, JSON.stringify(m));
  } catch { /* stockage indisponible : au pire, le script reprend sans son nom */ }
  return oublier;
}

interface EtatExecution {
  runId: string;
  evenements: Array<{ nom: string; charge: Record<string, unknown> }>;
}
const etatExecution = (runId?: string) => commandeWeb<EtatExecution | null>('script_etat', runId ? { runId } : {});

const inconnu = (): InfoScript => ({ id: '', nom: 'Script en cours', fichier: '', hooks: [], actif: true });

/** Fenêtre remise à zéro, puis tout ce que le serveur a gardé est rejoué dans l'ordre. */
function rejouer(etat: EtatExecution): void {
  const avant = scripts.execution;
  const m = lireMemoire();
  const connu = avant?.runId === etat.runId ? avant : m?.runId === etat.runId ? m : null;
  const e = new ExecutionScript(connu?.script ?? inconnu(), connu?.hook ?? ('' as HookScript), connu?.ids ?? [], avant === connu ? avant?.editeur : undefined);
  e.runId = etat.runId;
  scriptsWeb.reprendre(etat.runId);
  scripts.execution = e;
  const courante = scripts.execution!; // version réactive
  rejouerEvenements(etat.evenements);
  // Modifications en cours d'application : le serveur occupe encore le créneau après la fin du script.
  if (courante.fin && !courante.bilan && scripts.etat?.executionEnCours === etat.runId) courante.application = true;
}

let relectures = 0;
/** Retrouve l'exécution : après un rechargement, une coupure du flux ou un changement de bibliothèque. */
export async function resynchroniserScripts(): Promise<void> {
  const n = ++relectures;
  const e = scripts.execution;
  const runId = e?.runId ?? (e ? undefined : lireMemoire()?.runId);
  if (e && (!e.runId || e.bilan)) return; // lancement en cours de réponse, ou déjà terminé : rien à rattraper
  try {
    await scripts.charger();
    let etat = runId ? await etatExecution(runId) : null;
    if (!etat && !e) etat = await etatExecution();
    if (n !== relectures || scripts.execution !== e) return;
    if (etat) rejouer(etat);
    else if (e?.enCours || e?.application) {
      // Arrêté d'office par le serveur (droits ou bibliothèque changés, redémarrage) : aucune fin n'est annoncée.
      e.question = null;
      e.formulaire = null;
      e.choix = null;
      e.application = false;
      e.ajouterJournal('systeme', 'Le serveur a arrêté ce script : la bibliothèque ou ses droits ont changé, ou le serveur a redémarré.');
      e.fin = { runId: e.runId!, etat: 'annule', nbModifs: 0 };
    } else {
      try { sessionStorage.removeItem(CLE); } catch { /* stockage indisponible */ }
    }
  } catch (x) {
    console.warn('état du script non relu', x);
  }
}

let demarre = false;
/** Après `scripts.demarrer()` : événements propres au web, puis reprise d'une exécution en cours. */
export function demarrerScriptsWeb(): void {
  if (demarre) return void resynchroniserScripts();
  demarre = true;
  const siCourant = (c: unknown, f: (c: Record<string, unknown>) => void) => {
    const x = c as Record<string, unknown>;
    if (scripts.execution && (scripts.execution.runId === null || x.runId === scripts.execution.runId)) f(x);
  };
  void ecouterWeb('script:ouvrir-url', (c) => siCourant(c, (x) => {
    const u = adresseSure(x.url);
    if (u) scriptsWeb.ajouter('lien', u.href);
  }));
  void ecouterWeb('script:copier-texte', (c) => siCourant(c, (x) => scriptsWeb.ajouter('texte', String(x.texte ?? ''))));
  // Bilan reçu sans l'avoir demandé d'ici (page rechargée pendant l'application).
  void ecouterWeb('script:applique', (c) => siCourant(c, () => {
    if (scripts.execution) scripts.execution.application = false;
  }));
  surReconnexion(() => void resynchroniserScripts());
  void resynchroniserScripts();
}

/** Copie sur un clic ; `false` : impossible, le texte reste à sélectionner. */
export async function copierDemande(d: DemandeScript): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(d.valeur);
    toasts.info('Texte copié.', { cle: 'copie-script' });
    return true;
  } catch {
    return false;
  }
}
