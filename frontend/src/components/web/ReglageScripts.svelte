<script lang="ts">
  // Réglages : état des scripts Python du serveur, pour un administrateur. Rien si le serveur n'en propose pas.
  import Icone from '../Icone.svelte';
  import { scripts } from '../../lib/scripts.svelte';
  import { enPhrase } from '../../lib/web/scriptsWeb.svelte';
  import { capacites, scriptsActifs } from '../../lib/web/cible';

  interface Props {
    /** Ferme les réglages avant d'ouvrir la gestion des scripts. */
    onouvrir: () => void;
  }
  let { onouvrir }: Props = $props();
  const c = capacites()?.scripts;
  /** Droits relus avec la liste des scripts : ceux de la session datent de l'ouverture de la page. */
  const s = $derived(c ? { ...c, ecritureFichiers: scripts.etat?.ecritureFichiers ?? c.ecritureFichiers, motifFichiers: scripts.etat?.motifFichiers ?? c.motifFichiers } : null);
</script>

{#if s}
  <fieldset data-testid="reglage-scripts">
    <legend>Scripts Python</legend>
    {#if scriptsActifs()}
      <p>{s.ecritureFichiers ? 'Les scripts peuvent modifier les fiches et les fichiers des livres.' : 'Les scripts peuvent modifier les fiches, pas les fichiers des livres.'}
        {#if !s.ecritureFichiers && s.motifFichiers}<small>{enPhrase(s.motifFichiers)}</small>{/if}</p>
      {#if s.sansProtection}<p class="alerte" role="note"><Icone nom="avertissement" /> <span>Les scripts tournent sans enfermement : ils peuvent lire toutes les données du serveur. Ne lancez que des scripts sûrs.</span></p>{/if}
      <button type="button" onclick={() => { onouvrir(); scripts.ouvrirGestion(); }} data-testid="ouvrir-scripts"><Icone nom="script" /> Gérer les scripts…</button>
    {:else}
      <p class="alerte" role="note"><Icone nom="avertissement" /> <span>Scripts indisponibles : {s.motif ?? 'le serveur ne peut pas les lancer.'}</span></p>
    {/if}
  </fieldset>
{/if}

<style>
  fieldset { display: grid; gap: 8px; justify-items: start; margin: 12px 0; padding: 8px 12px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); min-width: 0; }
  legend { padding: 0 4px; font-weight: 600; }
  p { margin: 0; overflow-wrap: anywhere; }
  small { display: block; color: var(--cr-texte-discret); font-size: 12.5px; }
  .alerte { display: flex; align-items: flex-start; gap: 6px; }
  .alerte :global(svg) { flex: none; margin-top: 2px; color: var(--cr-avertissement); }
</style>
