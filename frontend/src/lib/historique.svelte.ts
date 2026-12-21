// Historique des actions annulables (v1.0.27) : bouton « Annuler » de la barre d'outils et Ctrl+Z.
// Aucune logique métier : la pile d'annulation, les refus et l'annulation elle-même sont dans le
// backend (commandes `etat_historique` et `annuler_derniere_action`, événement `historique-change`).
import { annulerDerniereAction, ecouter, etatHistorique, messageErreur, type EtatHistorique } from './api';
import { toasts } from './toast.svelte';

const ETAT_VIDE: EtatHistorique = { peutAnnuler: false, libelle: null, taille: 0, raisonRefus: null };

class Historique {
  etat = $state<EtatHistorique>({ ...ETAT_VIDE });
  /** Une annulation est en cours (le bouton et Ctrl+Z sont inactifs). */
  occupe = $state(false);
  /** Incrémenté après chaque annulation réussie ou tentée : les vues relisent leurs données. */
  annulations = $state(0);
  /** Branché par l'application : relire les listes (comptes, arbre) et les jauges après une annulation. */
  surAnnulation: () => void = () => {};

  private desabonner: (() => void) | undefined;
  /** Jeton des démarrages / arrêts (un abonnement tardif d'un ancien démarrage est retiré). */
  private demarrages = 0;
  /** Jeton des relectures : une réponse d'`etat_historique` périmée est ignorée. */
  private lectures = 0;

  get peutAnnuler(): boolean {
    return this.etat.peutAnnuler && !this.occupe;
  }

  /** Infobulle du bouton : « Annuler : <libellé> (Ctrl+Z) », ou la raison du refus. */
  get infobulle(): string {
    if (this.etat.peutAnnuler) return `Annuler : ${this.etat.libelle ?? 'dernière action'} (Ctrl+Z)`;
    return this.etat.raisonRefus ?? 'Rien à annuler';
  }

  async demarrer(): Promise<void> {
    this.arreter();
    const n = this.demarrages;
    try {
      const desabonner = await ecouter<unknown>('historique-change', () => void this.rafraichir());
      if (n !== this.demarrages) {
        desabonner();
        return;
      }
      this.desabonner = desabonner;
    } catch {
      /* pas d'événements (simulation, hors Tauri) : l'état se relit après chaque action */
    }
    await this.rafraichir();
  }

  arreter(): void {
    this.demarrages++;
    this.desabonner?.();
    this.desabonner = undefined;
  }

  async rafraichir(): Promise<void> {
    const n = ++this.lectures;
    try {
      const e = await etatHistorique();
      if (n === this.lectures) this.etat = e;
    } catch {
      /* état indisponible un instant : le prochain événement le relira */
    }
  }

  /** Annule la dernière action. Retour : l'annulation a eu lieu. */
  async annuler(): Promise<boolean> {
    if (this.occupe || !this.etat.peutAnnuler) return false;
    this.occupe = true;
    let ok = false;
    try {
      const r = await annulerDerniereAction();
      ok = r.ok;
      if (r.ok) {
        const suite = r.message ? ` ${r.message}` : '';
        toasts.info(`Annulé : ${r.libelle}.${suite}`, { cle: 'annuler', testid: 'info-annule' });
      } else {
        toasts.erreur(r.message ?? 'Annulation impossible.', { cle: 'annuler', testid: 'erreur-annule' });
      }
    } catch (e) {
      toasts.erreur(messageErreur(e), { cle: 'annuler', testid: 'erreur-annule' });
    } finally {
      this.occupe = false;
    }
    // L'état de la pile et les vues sont relus dans tous les cas (même un échec a pu changer des choses).
    this.annulations++;
    this.surAnnulation();
    await this.rafraichir();
    return ok;
  }
}

export const historique = new Historique();
