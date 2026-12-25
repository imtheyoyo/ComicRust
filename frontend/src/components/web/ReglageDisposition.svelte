<script lang="ts">
  // Réglages : disposition de l'interface sur ordinateur, enregistrée dans le profil du compte.
  import { DISPOSITIONS, disposition } from '../../lib/web/disposition.svelte';
  import { ecran } from '../../lib/web/ecran.svelte';
</script>

<fieldset data-testid="reglage-disposition">
  <legend>Disposition sur ordinateur</legend>
  <div class="cartes">
    {#each DISPOSITIONS as d (d.id)}
      <label class:actif={disposition.choix === d.id}>
        <input type="radio" name="disposition" value={d.id} checked={disposition.choix === d.id} onchange={() => disposition.choisir(d.id)} data-testid="disposition-{d.id}" />
        <span class="croquis {d.id}" aria-hidden="true"><i></i><i></i><i></i></span>
        <span><strong>{d.nom}</strong><small>{d.aide}</small></span>
      </label>
    {/each}
  </div>
  <p>Appliquée tout de suite, et gardée pour votre compte sur tous vos ordinateurs. Les couleurs restent celles du thème.{ecran.mobile ? ' Téléphone et tablette ont leur propre affichage.' : ''}</p>
</fieldset>

<style>
  fieldset { min-width: 0; margin: 12px 0; padding: 8px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  legend { padding: 0 4px; font-weight: 600; }
  .cartes { display: grid; grid-template-columns: repeat(auto-fit, minmax(165px, 1fr)); gap: 8px; }
  label { display: grid; grid-template-columns: auto minmax(0, 1fr); align-content: start; gap: 8px; padding: 10px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); cursor: pointer; }
  label:hover { background: var(--cr-fond-survol); }
  label.actif { border-color: var(--cr-accent); box-shadow: inset 0 0 0 1px var(--cr-accent); }
  label > span:last-child { grid-column: 1 / -1; }
  input { margin: 0; align-self: center; }
  small { display: block; color: var(--cr-texte-discret); font-size: 12px; }
  p { margin: 8px 0 0; font-size: 12px; color: var(--cr-texte-discret); }
  .croquis { display: grid; gap: 2px; width: 60px; height: 38px; padding: 3px; border: 1px solid var(--cr-bordure); border-radius: 4px; background: var(--cr-fond); }
  .croquis i { border-radius: 1px; background: var(--cr-bordure); }
  .classique { grid-template-columns: 1fr 3fr 1.2fr; }
  .etageres { grid-template-rows: 1fr 3fr 2fr; }
  .dense { grid-template-columns: 0.5fr 3.5fr 1.2fr; }
  .croquis.classique i:nth-child(2), .croquis.dense i:nth-child(2) { background: repeating-linear-gradient(90deg, var(--cr-accent) 0 5px, transparent 5px 7px); }
  .croquis.dense i:nth-child(2) { background: repeating-linear-gradient(0deg, var(--cr-accent) 0 2px, transparent 2px 5px); }
  .croquis.etageres i:nth-child(2) { background: repeating-linear-gradient(90deg, var(--cr-accent) 0 8px, transparent 8px 10px); }
  @media (forced-colors: active) { label.actif { border: 3px solid Highlight; } }
</style>
