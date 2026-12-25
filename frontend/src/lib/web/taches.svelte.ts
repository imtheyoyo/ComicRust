// Travaux du serveur en cours, réunis pour l'encadré « Tâches du serveur » de la disposition « tableau
// dense ». Chaque source ne connaît que ce que le serveur envoie à ce compte : ses analyses, ses extractions,
// ses scripts, l'analyse automatique, et la migration pour les administrateurs. Paquet web seulement.

import type { SuiviScan } from '../bibliotheque.svelte';
import { operationFond } from '../operationFond.svelte';
import { scripts } from '../scripts.svelte';
import { analyseAuto } from './analyseAuto.svelte';
import { extractions } from './extractions.svelte';
import { migration } from './migration.svelte';

export interface Tache {
  id: string;
  nom: string;
  detail: string;
  /** De 0 à 1 ; absent : durée inconnue. */
  part?: number;
  arreter?: () => void;
  arretDemande?: boolean;
  /** Travail de fond périodique : compté, mais n'ouvre pas l'encadré de lui-même. */
  discret?: boolean;
}

const part = (fait: number, total: number) => (total > 0 ? Math.min(1, fait / total) : undefined);
const n = (v: number) => v.toLocaleString('fr-FR');
const ETAPES: Record<string, string> = { lecture: 'lecture', copie: 'copie', verification: 'vérification' };

class Taches {
  /** Analyse des dossiers du compte (posée par `App`). */
  scan = $state.raw<SuiviScan | null>(null);
  /** Encadré ouvert ou replié à la main ; `null` : affiché dès qu'une tâche est en cours. */
  voulu = $state<boolean | null>(null);

  liste = $derived.by((): Tache[] => {
    const l: Tache[] = [];
    for (const x of extractions.enCours) l.push({ id: `x${x.id}`, nom: 'Extraction', detail: `${x.livre} · ${n(x.pages)} page${x.pages > 1 ? 's' : ''}` });
    const s = this.scan;
    if (s?.enCours) {
      l.push({ id: 'scan', nom: 'Scan des dossiers', detail: s.total ? `${n(s.fait)} sur ${n(s.total)}` : 'recherche des fichiers', part: part(s.fait, s.total),
        arreter: () => void s.arreterAnalyse(), arretDemande: s.arretDemande });
    }
    for (const { id, nom, b } of analyseAuto.visibles) {
      if (b.etat === 'enCours') l.push({ id: `auto-${id}`, nom: 'Analyse automatique', detail: nom.toLowerCase(), discret: true });
    }
    const m = migration.active ? migration.etat : null;
    if (m) l.push({ id: 'migration', nom: 'Migration', detail: `${ETAPES[m.etape] ?? m.etape} · ${n(m.fait)} sur ${n(m.total)}`, part: part(m.fait, m.total) });
    const e = scripts.execution;
    if (e && (e.enCours || e.application)) {
      l.push({ id: 'script', nom: 'Script', detail: `${e.script.nom}${e.application ? ' · application' : ''}`, part: e.application ? undefined : e.progression.fraction,
        arreter: () => void scripts.arreterScript(), arretDemande: e.arretDemande || e.arretApplication });
    }
    const o = operationFond.cours;
    if (o) l.push({ id: 'operation', nom: operationFond.titre(o.operation), detail: `${n(o.fait)} sur ${n(o.total)}`, part: part(o.fait, o.total) });
    return l;
  });
  nombre = $derived(this.liste.length);
  affichees = $derived(this.voulu ?? this.liste.some((t) => !t.discret));

  basculer(): void {
    this.voulu = !this.affichees;
    if (this.voulu) void analyseAuto.charger(); // « aujourd'hui », « demain » : à jour
  }
}

export const taches = /* @__PURE__ */ new Taches();
