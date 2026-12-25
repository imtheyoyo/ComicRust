<script lang="ts">
  // Pages à ouvrir et textes à copier demandés par le script en cours. Un navigateur bloque une fenêtre ou une
  // copie que l'utilisateur n'a pas demandée : chacun attend donc un clic. Montré dans la fenêtre du script
  // et dans celles de ses questions, qui passent par-dessus.
  import Icone from '../Icone.svelte';
  import { adresseSure, copierDemande, scriptsWeb, type DemandeScript } from '../../lib/web/scriptsWeb.svelte';

  /** Textes que le navigateur a refusé de copier : montrés en entier, à sélectionner. */
  let refuses = $state<number[]>([]);
  async function copier(d: DemandeScript) {
    if (await copierDemande(d)) d.fait = true;
    else refuses = [...refuses, d.n];
  }
  const attente = $derived(scriptsWeb.demandes.filter((d) => !d.fait || d.genre === 'lien'));
</script>

{#if attente.length}
  <ul class="demandes" aria-label="Demandes du script" aria-live="polite" data-testid="demandes-script">
    {#each attente as d (d.n)}
      <li>
        {#if d.genre === 'lien'}
          {@const u = adresseSure(d.valeur)}
          {#if u}
            <a href={u.href} target="_blank" rel="noopener noreferrer" onclick={() => (d.fait = true)} data-testid="lien-script">{d.fait ? 'Rouvrir' : 'Ouvrir'} la page de {u.hostname}</a>
            <span class="adresse" title={u.href}>{u.href}</span>
          {/if}
        {:else}
          <button type="button" onclick={() => void copier(d)} data-testid="copier-script"><Icone nom="copier" /> Copier</button>
          {#if refuses.includes(d.n)}
            <label class="tout">Copie refusée par le navigateur : sélectionnez le texte, puis Ctrl+C.
              <textarea readonly rows="3" value={d.valeur} onfocus={(e) => e.currentTarget.select()}></textarea></label>
          {:else}<span class="adresse" title={d.valeur}>{d.valeur}</span>{/if}
        {/if}
      </li>
    {/each}
  </ul>
{/if}

<style>
  .demandes { list-style: none; flex: none; max-height: 132px; overflow-y: auto; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 10px; padding: 6px 8px; border: 1px solid var(--cr-accent); border-radius: var(--cr-rayon); }
  a { padding: 4px 10px; border-radius: var(--cr-rayon); background: var(--cr-accent); color: var(--cr-accent-texte); font-weight: 600; text-decoration: none; }
  a:hover { background: var(--cr-accent-survol); }
  .adresse { flex: 1; min-width: 0; font-size: 12px; color: var(--cr-texte-discret); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tout { flex: 1 1 100%; display: grid; gap: 4px; font-size: 12px; }
  textarea { width: 100%; }
</style>
