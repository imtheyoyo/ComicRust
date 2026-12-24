// Migration de bibliothèque en cours sur le serveur (docs/docker/API.md, section 11.7). Elle continue sans
// cette page : l'état est relu à l'ouverture de l'assistant et après une coupure. Paquet web seulement.

import { toasts } from '../toast.svelte';
import { etatMigration, type CibleMigration, type EtapeMigration, type EtatMigration } from './baseCommune';
import { fenetres } from './fenetres.svelte';
import { ecouterWeb, surReconnexion, type ErreurHttp } from './http';

const ACTIVES: EtapeMigration[] = ['lecture', 'copie', 'verification'];
/** Relecture de secours pendant une migration (événements perdus). */
const RELECTURE_MS = 5000;

const FIN: Partial<Record<EtapeMigration, string>> = {
  verifiee: 'Copie vérifiée. Il reste à basculer sur la nouvelle bibliothèque : Réglages, puis « Migrer une bibliothèque ».',
  terminee: 'Migration terminée.',
};

class SuiviMigration {
  etat = $state.raw<EtatMigration | null>(null);
  /** Migration lancée depuis cette page, et le genre de sa cible (le serveur ne rend que sa description). */
  lancee = $state.raw<{ id: string; cible: CibleMigration['genre'] } | null>(null);
  /** Le serveur ne propose pas encore la migration (501). */
  indisponible = $state('');

  get active(): boolean {
    return !!this.etat && ACTIVES.includes(this.etat.etape);
  }

  private poser(e: EtatMigration | null): void {
    const etaitActive = this.active;
    this.etat = e;
    if (!etaitActive || !e || this.active || fenetres.migration) return;
    const texte = FIN[e.etape];
    if (texte) toasts.info(texte, { cle: 'migration', testid: 'info-migration', duree: 12000 });
    else if (e.etape !== 'annulee') toasts.erreur(`Migration interrompue. ${e.message ?? ''}`.trim(), { cle: 'migration' });
  }

  async relire(): Promise<void> {
    try {
      this.poser(await etatMigration());
      this.indisponible = '';
    } catch (e) {
      const x = e as ErreurHttp;
      if (x.statut === 501) this.indisponible = x.message;
      else throw e;
    }
  }

  demarrer(): () => void {
    let arrete = false;
    let desabonner: (() => void) | undefined;
    void ecouterWeb('migration-progression', (e) => this.poser(e as EtatMigration)).then((f) => {
      if (arrete) f();
      else desabonner = f;
    });
    const relire = () => void this.relire().catch(() => { /* état indisponible un instant */ });
    relire();
    const oublier = surReconnexion(relire);
    const minuterie = setInterval(() => { if (this.active) relire(); }, RELECTURE_MS);
    return () => {
      arrete = true;
      desabonner?.();
      oublier();
      clearInterval(minuterie);
    };
  }
}

export const migration = new SuiviMigration();
