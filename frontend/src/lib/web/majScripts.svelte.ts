// Mise à jour des scripts fournis avec le serveur, depuis GitHub (docs/docker/API.md, section 12.9). Un lot est
// installé en entier : rien à cocher, contrairement à l'application Windows. L'état survit à la fermeture de la
// fenêtre : une installation continue sur le serveur. Paquet web seulement.

import type { EtatScripts } from '../api';
import { scripts } from '../scripts.svelte';
import { disponible } from './cible';
import { commandeWeb, texteErreur, type ErreurHttp } from './http';

export interface EtatMajScripts {
  source: 'image' | 'miseAJour';
  versionImage: string | null;
  versionInstallee: string | null;
  avis?: string;
}

export interface ChangementLot {
  chemin: string;
  etat: 'miseAJour' | 'nouveau' | 'retire';
  taille: number;
}

export interface VerifLot {
  versionLot: string;
  versionLotInstallee: string | null;
  versionImage: string | null;
  source: 'image' | 'miseAJour';
  lotPlusAncien: boolean;
  scriptsAJour: boolean;
  aJour: number;
  disponibles: number;
  changements: ChangementLot[];
}

interface Reponse {
  etat: EtatScripts;
  maj: EtatMajScripts;
}

export const majScriptsPossible = (): boolean => disponible('scripts_maj_verifier');

class MajScriptsWeb {
  etat = $state.raw<EtatMajScripts | null>(null);
  verif = $state.raw<VerifLot | null>(null);
  occupation = $state<'recherche' | 'installation' | 'retour' | null>(null);
  erreur = $state('');
  message = $state('');

  /** Version en service, sans accès à Internet. */
  async charger(): Promise<void> {
    if (this.occupation) return;
    try {
      this.etat = await commandeWeb<EtatMajScripts>('scripts_maj_etat');
    } catch (e) {
      this.erreur ||= texteErreur(e);
    }
  }

  private async faire(quoi: 'recherche' | 'installation' | 'retour', action: () => Promise<void>): Promise<void> {
    if (this.occupation) return;
    this.occupation = quoi;
    this.erreur = this.message = '';
    try {
      await action();
    } catch (e) {
      // Connexion coupée : le serveur a pu finir seul. Version publiée changée entre-temps : à rechercher de nouveau.
      const statut = (e as ErreurHttp | null)?.statut;
      this.erreur = texteErreur(e);
      if (quoi !== 'recherche') this.verif = null;
      this.occupation = null;
      if (statut !== 0) {
        await this.charger();
        void scripts.charger();
      }
    } finally {
      this.occupation = null;
    }
  }

  private recevoir(r: Reponse): void {
    this.etat = r.maj;
    this.verif = null;
    scripts.etat = r.etat;
  }

  rechercher = () =>
    this.faire('recherche', async () => {
      this.verif = null;
      this.verif = await commandeWeb<VerifLot>('scripts_maj_verifier');
    });

  installer = () =>
    this.faire('installation', async () => {
      const versionLot = this.verif?.versionLot;
      if (!versionLot) return;
      this.recevoir(await commandeWeb<Reponse>('scripts_maj_installer', { versionLot }));
      this.message = `Version ${versionLot} installée. Vos scripts personnels et vos réglages sont gardés.`;
    });

  revenir = () =>
    this.faire('retour', async () => {
      this.recevoir(await commandeWeb<Reponse>('scripts_maj_image'));
      this.message = 'Les scripts livrés avec le serveur sont de nouveau en service.';
    });
}

export const majScriptsWeb = /* @__PURE__ */ new MajScriptsWeb();
