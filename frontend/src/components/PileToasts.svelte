<script lang="ts">
  // Pile des messages passagers (lib/toast.svelte.ts) : erreurs jusqu'à fermeture, succès qui
  // disparaissent seuls. Chaque message est sa propre région vive (`alert` pour une erreur, `status`
  // pour un succès) : le conteneur n'en est pas une, sinon les lecteurs d'écran annonceraient deux fois.
  import Icone from './Icone.svelte';
  import { toasts } from '../lib/toast.svelte';
</script>

{#if toasts.liste.length}
  <div class="pile" data-testid="pile-toasts">
    {#each toasts.liste as t (t.id)}
      <div class="toast {t.type}" role={t.type === 'erreur' ? 'alert' : 'status'} data-testid={t.testid ?? (t.type === 'erreur' ? 'toast-erreur' : 'toast-info')}>
        <span class="texte">{t.texte}</span>
        <button class="fermer" onclick={() => toasts.fermer(t.id)} aria-label="Fermer" title="Fermer" data-testid="toast-fermer"><Icone nom="fermer" /></button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .pile { display: flex; flex-direction: column; gap: 6px; align-items: flex-end; margin-top: 6px; pointer-events: none; }
  .toast {
    pointer-events: auto; display: flex; align-items: flex-start; gap: 8px; max-width: min(520px, 90vw);
    padding: 6px 10px; font-size: 12px; background: var(--cr-fond-panneau, var(--cr-fond)); color: var(--cr-texte);
    border: 1px solid var(--cr-bordure); border-radius: 6px; box-shadow: 0 2px 10px rgb(0 0 0 / 0.35);
  }
  .toast.erreur { border-color: var(--cr-erreur); }
  .toast.info { border-color: var(--cr-accent); }
  .texte { overflow-wrap: anywhere; }
  .fermer { border: none; background: none; color: var(--cr-texte-discret); cursor: pointer; font-size: 13px; line-height: 1; padding: 2px 4px; }
  .fermer:hover { color: var(--cr-texte); }
</style>
