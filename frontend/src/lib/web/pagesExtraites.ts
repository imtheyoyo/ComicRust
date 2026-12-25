// Relire des pages déjà extraites : choix d'un dossier de l'emplacement d'extraction, ouvert dans le lecteur
// comme un livre en dossier d'images. Paquet web seulement.

import { choisirDossier } from '../dialogue';
import { capacites } from './cible';
import { disposition } from './disposition.svelte';

export const racineExtraction = (): string | undefined => capacites()?.racines.find((r) => r.genre === 'extraction')?.chemin;

export async function lirePagesExtraites(): Promise<void> {
  const racine = racineExtraction();
  if (!racine) return;
  const dossier = await choisirDossier({ titre: 'Lire des pages extraites', cheminInitial: racine });
  if (dossier) disposition.vue?.ouvrirChemin(dossier);
}
