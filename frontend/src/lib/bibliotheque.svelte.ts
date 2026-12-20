// État d'affichage de la bibliothèque : requête courante et pages de livres chargées à la demande.
// Aucune logique métier : recherche, tri et groupement sont faits par le backend (lister_livres).
import { SvelteMap } from 'svelte/reactivity';
import {
  arreterScan, ecouter, groupesVue, lancerScanAuto, listerLivres, listerPiles, messageErreur, type BilanScan, type ClefTri,
  type ErreurScan, type FiltreLecture, type Groupe, type LivreResume, type Pile, type ProgressionScan, type ResultatScan, type SensTri,
} from './api';

export const TAILLE_PAGE = 200;
/** Pages gardées en mémoire de part et d'autre de la fenêtre visible. */
const PAGES_GARDEES = 8;

export interface ParametresRequete {
  recherche: string;
  /** Filtre rapide de lecture (absent : tous les livres). */
  filtre?: FiltreLecture;
  tri: ClefTri;
  sensTri: SensTri;
  groupe: Groupe;
  /** Étape 5 : liste affichée (absent : toute la bibliothèque). */
  liste?: string;
  /** Pile ouverte (vue empilée par série) : seulement les livres de cette série. */
  serie?: string;
}

export class Bibliotheque {
  params = $state<ParametresRequete>({ recherche: '', tri: 'serie', sensTri: 'asc', groupe: 'aucun' });

  /** `initiaux` : tri et groupe mémorisés, appliqués avant la première requête. */
  constructor(initiaux: Partial<ParametresRequete> = {}) {
    for (const [c, v] of Object.entries(initiaux)) {
      if (v !== undefined) (this.params as unknown as Record<string, unknown>)[c] = v;
    }
  }
  total = $state(0);
  /** Incrémenté à chaque nouvelle requête : les vues remettent alors le défilement en haut. */
  version = $state(0);
  erreur = $state('');
  /** Liste dont les livres sont affichés (`total` lui correspond), une fois la page 0 reçue. */
  listeChargee = $state<string | undefined | null>(null);
  pages = new SvelteMap<number, LivreResume[]>();
  /** Vue empilée par série affichée (grille) : `reinitialiser` charge aussi les piles. */
  empile = $state(false);
  /** Piles de la vue courante (recherche, liste, tri, groupe), chargées si `empile`. */
  piles = $state<Pile[]>([]);

  private generation = 0;
  private enCours = new Set<number>();
  private fenetre = { premier: 0, dernier: 0 };
  /** Page du livre courant : chargée et jamais évincée (panneau de détails), -1 si aucune. */
  private epinglee = -1;

  livre(i: number): LivreResume | undefined {
    return this.pages.get(Math.floor(i / TAILLE_PAGE))?.[i % TAILLE_PAGE];
  }

  /** Vrai si le livre précédent appartient à un autre groupe (ou s'il n'y a pas de précédent). */
  debutGroupe(i: number): boolean {
    if (this.params.groupe === 'aucun') return false;
    const l = this.livre(i);
    if (!l) return false;
    if (i === 0) return true;
    const p = this.livre(i - 1);
    return !!p && this.nomGroupe(p) !== this.nomGroupe(l);
  }

  nomGroupe(l: LivreResume): string {
    // Titre calculé par le backend (même clé que `groupes_vue`) ; repli si absent (anciens simulés).
    if (l.groupe !== undefined) return l.groupe;
    const v = this.params.groupe === 'serie' ? l.serie : l.editeur;
    return v || (this.params.groupe === 'serie' ? '(sans série)' : '(sans éditeur)');
  }

  /** Active ou désactive la vue empilée ; les piles sont chargées au prochain `reinitialiser`
   *  (rappelé ici si le réglage change). Renvoie vrai si le réglage a changé. */
  regler(empile: boolean): boolean {
    if (this.empile === empile) return false;
    this.empile = empile;
    return true;
  }

  /** Nouvelle requête (ou rafraîchissement) : charge la page 0 (et les piles en vue empilée, sauf
   *  pile ouverte), puis la fenêtre visible. Rafraîchissement (`nouvelle = false`) : les pages de la
   *  fenêtre visible sont demandées EN MÊME TEMPS que la page 0 et le cache est remplacé d'un seul
   *  coup (relecture B5 : avant, tout sauf la page 0 était vidé et la zone visible repassait en
   *  squelettes, couvertures redemandées). Renvoie vrai si la réponse a été appliquée (faux : une
   *  requête plus récente l'a remplacée). */
  async reinitialiser(nouvelle = true): Promise<boolean> {
    const gen = ++this.generation;
    this.enCours.clear();
    const params = { ...this.params };
    const fenetre = nouvelle ? [] : this.pagesFenetre().filter((p) => p !== 0);
    if (!nouvelle && this.epinglee > 0 && !fenetre.includes(this.epinglee)) fenetre.push(this.epinglee);
    try {
      const avecPiles = this.empile && params.serie === undefined;
      const [r, p, autres] = await Promise.all([
        listerLivres({ ...params, debut: 0, nombre: TAILLE_PAGE }),
        avecPiles ? listerPiles({ ...params, debut: 0, nombre: 0 }) : Promise.resolve(null),
        Promise.all(fenetre.map((k) => listerLivres({ ...params, debut: k * TAILLE_PAGE, nombre: TAILLE_PAGE }))),
      ]);
      if (gen !== this.generation) return false;
      this.erreur = '';
      if (p) this.piles = p.piles;
      this.total = r.total;
      this.listeChargee = params.liste;
      this.pages.clear();
      this.pages.set(0, r.livres);
      fenetre.forEach((k, j) => {
        if (autres[j].livres.length > 0) this.pages.set(k, autres[j].livres);
      });
      if (nouvelle) this.version++;
    } catch (e) {
      if (gen === this.generation) {
        this.erreur = messageErreur(e);
        this.total = 0;
        this.piles = [];
        this.pages.clear();
        this.listeChargee = params.liste;
      }
      return gen === this.generation;
    }
    this.assurer(this.fenetre.premier, this.fenetre.dernier);
    return true;
  }

  /** Pages de la fenêtre visible (+ une de chaque côté), d'après le dernier `assurer` et le total connu. */
  private pagesFenetre(): number[] {
    if (this.total === 0) return [];
    const derniere = Math.floor((this.total - 1) / TAILLE_PAGE);
    const pa = Math.max(0, Math.floor(this.fenetre.premier / TAILLE_PAGE) - 1);
    const pb = Math.min(derniere, Math.floor(this.fenetre.dernier / TAILLE_PAGE) + 1);
    const res: number[] = [];
    for (let p = pa; p <= pb; p++) res.push(p);
    return res;
  }

  /** Index, dans les pages chargées, de chaque identifiant demandé qui s'y trouve. */
  indexDansPages(ids: Iterable<string>): Map<string, number> {
    const voulus = new Set(ids);
    const res = new Map<string, number>();
    if (voulus.size === 0) return res;
    for (const [p, livres] of this.pages) {
      livres.forEach((l, k) => {
        if (voulus.has(l.id)) res.set(l.id, p * TAILLE_PAGE + k);
      });
    }
    return res;
  }

  /** Charge les pages couvrant les index [premier, dernier] (+ une page de chaque côté). */
  assurer(premier: number, dernier: number): void {
    this.fenetre = { premier, dernier };
    if (this.total === 0) return;
    const derniere = Math.floor((this.total - 1) / TAILLE_PAGE);
    const pa = Math.max(0, Math.floor(premier / TAILLE_PAGE) - 1);
    const pb = Math.min(derniere, Math.floor(dernier / TAILLE_PAGE) + 1);
    for (let p = pa; p <= pb; p++) {
      if (!this.pages.has(p) && !this.enCours.has(p)) void this.chargerPage(p);
    }
    for (const p of [...this.pages.keys()]) {
      if ((p < pa - PAGES_GARDEES || p > pb + PAGES_GARDEES) && p !== this.epinglee) this.pages.delete(p);
    }
  }

  /** Livre courant `i` (-1 : aucun) : sa page est chargée si besoin et gardée même loin de la fenêtre
   *  visible (livre suivi par identifiant jusqu'à un autre rang après une relecture, ou défilé loin). */
  epingler(i: number): void {
    this.epinglee = i >= 0 ? Math.floor(i / TAILLE_PAGE) : -1;
    const p = this.epinglee;
    if (p >= 0 && i < this.total && !this.pages.has(p) && !this.enCours.has(p)) void this.chargerPage(p);
  }

  /** Livres aux index donnés (sélection multiple) : les pages absentes du cache sont demandées
   *  au backend sans être gardées (la fenêtre visible n'est pas perturbée). */
  async livresDe(indices: number[]): Promise<LivreResume[]> {
    const manquantes = new Set<number>();
    for (const i of indices) {
      const p = Math.floor(i / TAILLE_PAGE);
      if (!this.pages.has(p)) manquantes.add(p);
    }
    const chargees = new Map<number, LivreResume[]>();
    await Promise.all(
      [...manquantes].map(async (p) => {
        const r = await listerLivres({ ...this.params, debut: p * TAILLE_PAGE, nombre: TAILLE_PAGE });
        chargees.set(p, r.livres);
      }),
    );
    const res: LivreResume[] = [];
    for (const i of indices) {
      const p = Math.floor(i / TAILLE_PAGE);
      const l = (this.pages.get(p) ?? chargees.get(p))?.[i % TAILLE_PAGE];
      if (l) res.push(l);
    }
    return res;
  }

  /** Premier et dernier index du groupe qui contient `i`, en UN appel (`groupes_vue`, relecture B3 :
   *  avant, le début du groupe était cherché livre par livre, un appel IPC par pas hors du cache —
   *  71 s pour un groupe de 10 000 livres). Sans regroupement : [i, i]. */
  async bornesGroupe(i: number): Promise<[number, number]> {
    if (this.params.groupe === 'aucun') return [i, i];
    const groupes = await groupesVue({ ...this.params, debut: 0, nombre: TAILLE_PAGE });
    let debut = 0;
    for (const g of groupes) {
      const fin = debut + g.nombre - 1;
      if (i >= debut && i <= fin) return [debut, fin];
      debut = fin + 1;
    }
    return [i, i];
  }

  private async chargerPage(p: number): Promise<void> {
    const gen = this.generation;
    this.enCours.add(p);
    try {
      const r = await listerLivres({ ...this.params, debut: p * TAILLE_PAGE, nombre: TAILLE_PAGE });
      if (gen !== this.generation) return;
      this.total = r.total;
      this.pages.set(p, r.livres);
    } catch (e) {
      if (gen === this.generation) this.erreur = messageErreur(e);
    } finally {
      if (gen === this.generation) this.enCours.delete(p);
    }
  }
}

/** État du scan des dossiers surveillés, alimenté par les événements du backend. */
export class SuiviScan {
  enCours = $state(false);
  fait = $state(0);
  total = $state(0);
  resultat = $state<ResultatScan | null>(null);
  erreur = $state('');
  /** Bilan de la dernière analyse terminée (erreurs, dossiers, texte à copier), `null` avant la première. */
  bilan = $state<BilanScan | null>(null);
  /** « Arrêter l'analyse » demandé : l'analyse s'arrête au plus tôt (état « arrêt en cours »). */
  arretDemande = $state(false);
  /** La dernière analyse a été arrêtée par l'utilisateur (état « arrêtée »). */
  get arretee(): boolean {
    return !this.enCours && !!this.bilan?.arretee;
  }
  /** Nombre d'événements reçus (détecte un événement arrivé avant la réponse d'une commande). */
  private evenements = 0;
  private desabonner: Array<() => void> = [];

  async demarrer(surTermine: () => void, surErreur: () => void = surTermine): Promise<void> {
    this.desabonner.push(
      await ecouter<ProgressionScan>('scan-progression', (p) => {
        this.evenements++;
        this.enCours = true;
        this.fait = p.fait;
        this.total = p.total;
      }),
      await ecouter<BilanScan>('scan-bilan', (b) => {
        this.evenements++;
        this.bilan = b;
      }),
      await ecouter<ResultatScan>('scan-termine', (r) => {
        this.evenements++;
        this.enCours = false;
        this.arretDemande = false;
        this.resultat = r;
        surTermine();
      }),
      await ecouter<ErreurScan>('scan-erreur', (e) => {
        this.evenements++;
        this.enCours = false;
        this.arretDemande = false;
        this.erreur = e?.message || 'Erreur inconnue.';
        surErreur(); // le scan a pu ajouter des livres avant d'échouer : on recharge la liste
      }),
    );
  }

  /** À appeler juste après `lancer_scan()` pour afficher la barre sans attendre le 1er événement. */
  annoncer(): void {
    this.enCours = true;
    this.arretDemande = false;
    this.fait = 0;
    this.total = 0;
    this.resultat = null;
    this.bilan = null;
    this.erreur = '';
  }

  /** Analyse du chargement de la bibliothèque (réglage « Analyser les dossiers au démarrage »).
   *  Le backend décide : rien si mode lié, hors ligne, sans dossier ou désactivée. Jamais bloquant. */
  async lancerAuto(): Promise<void> {
    if (this.enCours) return;
    const avant = this.evenements;
    try {
      const lance = await lancerScanAuto();
      // Un événement a pu arriver avant la réponse (petite bibliothèque) : ne pas ré-annoncer.
      if (lance && this.evenements === avant) this.annoncer();
    } catch (e) {
      this.erreur = messageErreur(e);
    }
  }

  /** « Arrêter l'analyse » : le bilan partiel arrive ensuite (`scan-bilan` puis `scan-termine`). */
  async arreterAnalyse(): Promise<void> {
    if (!this.enCours || this.arretDemande) return;
    this.arretDemande = true;
    try {
      if (!(await arreterScan())) this.arretDemande = false; // déjà terminée
    } catch (e) {
      this.arretDemande = false;
      this.erreur = messageErreur(e);
    }
  }

  arreter(): void {
    this.desabonner.forEach((f) => f());
    this.desabonner = [];
  }
}
