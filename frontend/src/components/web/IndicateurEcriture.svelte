<script lang="ts">
  // Rappel discret : ce compte peut écrire dans la base de ComicRack (choix fait par un administrateur).
  import Icone from '../Icone.svelte';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { fenetres } from '../../lib/web/fenetres.svelte';

  interface Props {
    /** Icône seule (barre d'icônes). */
    court?: boolean;
  }
  let { court = false }: Props = $props();
  const texte = 'Écriture ComicRack active';
  const aide = 'Les fiches modifiées ici sont écrites dans la base de ComicRack. Cliquer pour voir ou changer ce réglage.';
</script>

{#if baseCompte.ecritComicrack}
  <button type="button" class:court onclick={() => (fenetres.base = 'tout')} title={court ? `${texte}. ${aide}` : aide} aria-label={court ? texte : undefined} data-testid="ecriture-active">
    <Icone nom="modifier" taille={court ? 18 : 13} />{#if !court}<span>{texte}</span>{/if}
  </button>
{/if}

<style>
  button { display: inline-flex; align-items: center; gap: 6px; padding: 3px 9px; font-size: 12px; border: 1px solid var(--cr-avertissement); border-radius: 999px; background: none; }
  button :global(svg) { color: var(--cr-avertissement); }
  .court { width: 40px; height: 40px; justify-content: center; padding: 0; border-radius: 10px; }
</style>
