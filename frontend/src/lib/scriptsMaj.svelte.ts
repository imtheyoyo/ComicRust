// Mise à jour des scripts d'exemple (tauri-v1.0.6) : état de l'onglet « Mises à jour » de « Gérer
// les scripts… » et du bandeau. Contrat : docs/tauri/ipc-scripts-maj.md. Aucune logique métier :
// le backend classe les fichiers, télécharge, vérifie le SHA-256 et remplace tout ou rien ; ici on
// affiche la liste, on garde les cases cochées et on transmet le choix.
import {
  messageErreur, scriptsMajInstaller, scriptsMajVerifier,
  type BilanScriptsMaj, type ChangementScript, type EtatFichierScript, type VerifScripts,
} from './api';
import { scripts } from './scripts.svelte';

/** Libellés des catégories (ordre d'affichage du backend). */
export const LIBELLES_ETAT: Record<EtatFichierScript, string> = {
  aJour: 'À jour',
  miseAJour: 'Mise à jour disponible',
  nouveau: 'Nouveau fichier',
  modifie: 'Modifié localement',
  supprime: 'Supprimé par vous',
  retire: 'Retiré du lot',
};

class MajScripts {
  verif = $state<VerifScripts | null>(null);
  /** Chemins cochés. */
  coches = $state<Set<string>>(new Set());
  recherche = $state(false);
  installation = $state(false);
  erreur = $state('');
  bilan = $state<BilanScriptsMaj | null>(null);
  /** Bandeau de la vérification automatique (au démarrage) : mises à jour disponibles. */
  bandeau = $state(false);

  get occupe(): boolean {
    return this.recherche || this.installation;
  }

  /** Fichiers que l'on peut cocher (tout sauf « retiré »). */
  installables(): ChangementScript[] {
    return (this.verif?.changements ?? []).filter((c) => c.etat !== 'retire');
  }

  private recevoir(v: VerifScripts) {
    this.verif = v;
    this.coches = new Set(v.changements.filter((c) => c.coche).map((c) => c.chemin));
  }

  /** « Rechercher des mises à jour des scripts » (le résultat et les erreurs sont toujours montrés). */
  async verifier(): Promise<void> {
    if (this.occupe) return;
    this.recherche = true;
    this.erreur = '';
    this.bilan = null;
    try {
      this.recevoir(await scriptsMajVerifier());
    } catch (e) {
      this.verif = null;
      this.erreur = messageErreur(e);
    } finally {
      this.recherche = false;
    }
  }

  /** Vérification automatique au démarrage (si « Vérifier au démarrage » est coché) : silencieuse,
   *  seul un bandeau signale des mises à jour ; rien n'est installé. */
  async verifierAuDemarrage(): Promise<void> {
    if (this.occupe || this.verif) return;
    try {
      const v = await scriptsMajVerifier();
      if (!this.verif) this.recevoir(v);
      this.bandeau = v.disponibles > 0;
    } catch {
      /* GitHub injoignable : rien à signaler au démarrage */
    }
  }

  basculer(chemin: string, coche: boolean) {
    const s = new Set(this.coches);
    if (coche) s.add(chemin);
    else s.delete(chemin);
    this.coches = s;
  }

  /** Fichiers modifiés localement cochés (ils seront sauvegardés avant remplacement). */
  get modifiesCoches(): number {
    return this.installables().filter((c) => c.etat === 'modifie' && this.coches.has(c.chemin)).length;
  }

  /** « Mettre à jour » : installe les fichiers cochés puis relit la liste. */
  async installer(): Promise<void> {
    const chemins = this.installables().filter((c) => this.coches.has(c.chemin)).map((c) => c.chemin);
    if (!chemins.length || this.occupe) return;
    this.installation = true;
    this.erreur = '';
    this.bilan = null;
    try {
      const r = await scriptsMajInstaller(chemins);
      this.bilan = r.bilan;
      scripts.etat = r.etat;
      this.bandeau = false;
      // Liste relue : ce qui reste (fichiers non cochés, retirés).
      try {
        this.recevoir(await scriptsMajVerifier());
      } catch {
        this.verif = null;
      }
    } catch (e) {
      this.erreur = messageErreur(e);
    } finally {
      this.installation = false;
    }
  }

  /** Bandeau « Voir… » : ouvre l'onglet des mises à jour. */
  ouvrir() {
    this.bandeau = false;
    scripts.ouvrirGestion('maj');
  }
}

/** Une seule instance pour l'application. */
export const majScripts = new MajScripts();

/** Taille lisible (« 12,3 Ko »). */
export const enKo = (o: number): string =>
  `${(o / 1024).toLocaleString('fr-FR', { minimumFractionDigits: 1, maximumFractionDigits: 1 })} Ko`;
