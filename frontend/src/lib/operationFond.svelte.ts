// Opération sur les fichiers lancée EN ARRIÈRE-PLAN (écriture des infos dans les CBZ) : état partagé
// de l'interface. Le travail tourne dans un fil du backend ; ici on suit la progression
// (`edition-progression`), la fin (`edition-terminee`) et l'état (`etat_operation`, relu au
// démarrage : la page rechargée retrouve l'opération en cours). Contrat : docs/tauri/ipc-edition.md.
import {
  annulerOperation, ecouter, etatOperation, messageErreur,
  type BilanOperation, type EtatOperation, type FinOperation, type ProgressionEdition,
} from './api';

/** Durée d'affichage du toast « tout s'est bien passé » (ms). */
const DUREE_TOAST_MS = 5000;

/** Message de fin : texte, et le détail (bilan) s'ouvre en cliquant quand quelque chose mérite d'être lu. */
export interface MessageFin {
  texte: string;
  /** Erreurs, livres ignorés ou arrêt : le bilan détaillé reste affiché jusqu'à sa fermeture. */
  probleme: boolean;
  bilan: BilanOperation;
}

/** Clé (sessionStorage, survit au rechargement de la page) du dernier numéro d'opération dont la fin a été montrée. */
const CLE_VU = 'comicrust.operation.dernierVu';

function lireVu(): number {
  try {
    return Number(sessionStorage.getItem(CLE_VU)) || 0;
  } catch {
    return 0;
  }
}

function ecrireVu(numero: number): void {
  try {
    sessionStorage.setItem(CLE_VU, String(numero));
  } catch {
    /* stockage indisponible : au pire, le bilan sera remontré une fois */
  }
}

const TITRES: Record<string, string> = { ecritureInfos: 'Écriture des infos' };

/** Le bilan est-il sans histoire (rien d'ignoré, aucune erreur, pas d'arrêt) ? */
export function bilanSansProbleme(b: BilanOperation): boolean {
  return b.complet && !b.interrompu && b.livres.every((l) => l.statut === 'ok' || l.statut === 'inchange');
}

class OperationFond {
  /** Opération en cours (`null` : aucune). */
  cours = $state<EtatOperation | null>(null);
  /** Dernier message de fin (toast, ou pastille cliquable s'il y a un problème). */
  fin = $state<MessageFin | null>(null);
  /** Bilan détaillé affiché (fenêtre ouverte en cliquant le message de fin). */
  detail = $state<BilanOperation | null>(null);
  /** L'application doit se fermer après le fichier en cours (fermeture demandée pendant l'écriture). */
  fermetureDifferee = $state(false);
  erreur = $state('');
  private minuteur: ReturnType<typeof setTimeout> | undefined;
  private abonnes: Array<() => void> = [];
  private demarre = false;
  private dernierTermine = 0;

  /** Titre d'une opération pour la barre d'état. */
  titre(operation?: string): string {
    return (operation && TITRES[operation]) || 'Opération sur les fichiers';
  }

  /** Branche les événements et relit l'état du backend (appelé une fois, au montage de l'application). */
  async demarrer(): Promise<void> {
    if (this.demarre) return;
    this.demarre = true;
    this.abonnes.push(
      await ecouter<ProgressionEdition>('edition-progression', (p) => {
        if (this.cours && p.operation === this.cours.operation) {
          this.cours = { ...this.cours, fait: p.fait, total: p.total, livre: p.livre };
        }
      }),
      await ecouter<FinOperation>('edition-terminee', (f) => this.terminer(f.numero, f.bilan)),
      await ecouter<unknown>('edition-fermeture-differee', () => (this.fermetureDifferee = true)),
    );
    try {
      const e = await etatOperation();
      if (e.enCours) this.cours = e;
      // Terminée pendant le rechargement (l'événement `edition-terminee` a été manqué) : bilan
      // montré une seule fois, grâce au dernier numéro vu gardé d'un chargement à l'autre.
      else if (e.bilan && e.numero > Math.max(this.dernierTermine, lireVu())) this.terminer(e.numero, e.bilan);
    } catch {
      /* état illisible : la barre se remplira au prochain événement */
    }
  }

  arreter(): void {
    for (const f of this.abonnes) f();
    this.abonnes = [];
    this.demarre = false;
    clearTimeout(this.minuteur);
  }

  /** Une opération vient d'être lancée par cette fenêtre (réponse de `lancer_ecriture_infos`). */
  lancee(operation: EtatOperation['operation'], total: number, numero: number): void {
    // Petit lot : `edition-terminee` a pu arriver avant la réponse de la commande.
    if (numero <= this.dernierTermine) return;
    this.fin = null;
    clearTimeout(this.minuteur);
    this.cours = { enCours: true, operation, fait: 0, total, livre: '', annulationDemandee: false, numero };
  }

  private terminer(numero: number, bilan: BilanOperation): void {
    const operation = bilan.operation;
    this.dernierTermine = Math.max(this.dernierTermine, numero);
    ecrireVu(this.dernierTermine);
    this.cours = null;
    clearTimeout(this.minuteur);
    const probleme = !bilanSansProbleme(bilan);
    const n = bilan.livres.filter((l) => l.statut === 'ok').length;
    const texte = probleme
      ? `${this.titre(operation)} : ${bilan.resume}`
      : n > 1 ? `Infos écrites dans ${n.toLocaleString('fr-FR')} fichiers` : 'Infos écrites';
    this.fin = { texte, probleme, bilan };
    if (!probleme) this.minuteur = setTimeout(() => (this.fin = null), DUREE_TOAST_MS);
  }

  ouvrirDetail(): void {
    if (this.fin) this.detail = this.fin.bilan;
    this.fin = null;
    clearTimeout(this.minuteur);
  }

  fermerFin(): void {
    this.fin = null;
    clearTimeout(this.minuteur);
  }

  async annuler(): Promise<void> {
    if (this.cours) this.cours = { ...this.cours, annulationDemandee: true };
    try {
      await annulerOperation();
    } catch (e) {
      this.erreur = messageErreur(e);
    }
  }
}

export const operationFond = new OperationFond();
