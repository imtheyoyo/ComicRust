<script lang="ts">
  // Onglet « Réglages » du téléphone : ce qui est en bas de la barre latérale sur ordinateur.
  import Icone, { type NomIcone } from '../Icone.svelte';
  import { modale } from '../../lib/modale';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { capacites } from '../../lib/web/cible';
  import { etatWeb } from '../../lib/web/etat.svelte';
  import { fenetres } from '../../lib/web/fenetres.svelte';
  import { deconnecter } from '../../lib/web/http';

  interface Props {
    ondossiers: () => void;
    onreglages: () => void;
    onaide: () => void;
    onfermer: () => void;
  }
  let { ondossiers, onreglages, onaide, onfermer }: Props = $props();

  const identifiant = capacites()?.utilisateur.identifiant ?? '';
  const entrees: Array<{ nom: string; icone: NomIcone; agir: () => void; test: string }> = [
    { nom: 'Réglages', icone: 'reglages', agir: () => onreglages(), test: 'menu-reglages' },
    { nom: `Compte « ${identifiant} »`, icone: 'modifier', agir: () => (etatWeb.compte = true), test: 'menu-compte' },
    ...(baseCompte.admin && baseCompte.infos ? [{ nom: 'Bibliothèque commune', icone: 'bibliotheque' as const, agir: () => (fenetres.base = 'tout'), test: 'menu-base' }] : []),
    ...(baseCompte.analyse ? [{ nom: 'Dossiers surveillés', icone: 'dossier' as const, agir: () => ondossiers(), test: 'menu-dossiers' }] : []),
    { nom: 'Aide et à propos', icone: 'info', agir: () => onaide(), test: 'menu-aide' },
    { nom: 'Se déconnecter', icone: 'fleche-gauche', agir: () => void deconnecter(), test: 'menu-deconnexion' },
  ];
  function choisir(agir: () => void) {
    onfermer();
    agir();
  }
</script>

<dialog class="feuille" use:modale={{ ouvrirAuMontage: true, fermer: onfermer }} aria-labelledby="titre-menu-compte" data-testid="feuille-compte"
  onclick={(e) => { if (e.target === e.currentTarget) onfermer(); }}>
  <h2 id="titre-menu-compte">Réglages et compte</h2>
  {#each entrees as e (e.test)}
    <button type="button" onclick={() => choisir(e.agir)} data-testid={e.test}><Icone nom={e.icone} taille={20} /> <span>{e.nom}</span></button>
  {/each}
  <button type="button" class="fermer" onclick={onfermer}><span>Fermer</span></button>
</dialog>

<style>
  button { width: 100%; min-height: 52px; display: flex; align-items: center; gap: 14px; padding: 6px 8px; text-align: left; border: 0; background: none; }
  button span { min-width: 0; overflow-wrap: anywhere; }
  .fermer { justify-content: center; margin-top: 6px; border: 1px solid var(--cr-bordure); }
</style>
