<script lang="ts">
  // Opération sur les fichiers en arrière-plan : pastille NON modale en bas de la fenêtre
  // (« Écriture des infos : 3/12 — nom du livre », barre, Arrêter), puis message de fin : toast
  // « Infos écrites » quand tout va bien, ou pastille cliquable qui ouvre le détail (erreurs,
  // livres ignorés, arrêt). L'interface reste utilisable pendant l'écriture.
  import Icone from './Icone.svelte';
  import { onMount } from 'svelte';
  import { modale } from '../lib/modale';
  import { operationFond as op } from '../lib/operationFond.svelte';
  import ResultatsLot, { pourcent } from './ResultatsLot.svelte';

  onMount(() => {
    void op.demarrer();
    return () => op.arreter();
  });

  const c = $derived(op.cours);
  const progression = $derived(c ? { operation: c.operation ?? 'ecritureInfos', fait: c.fait, total: c.total, livre: c.livre } : null);
</script>

<div class="zone" aria-live="polite">
  {#if c}
    <div class="pastille" data-testid="operation-fond">
      <span class="texte" data-testid="operation-fond-texte">
        {op.titre(c.operation)} : {c.fait.toLocaleString('fr-FR')}/{c.total.toLocaleString('fr-FR')}{c.livre ? ' — ' + c.livre : ''}
      </span>
      <span class="barre-progression petite" role="progressbar" aria-label="Progression de l'opération" aria-valuemin="0" aria-valuemax="100" aria-valuenow={pourcent(progression)}>
        <span style:width="{pourcent(progression)}%"></span>
      </span>
      <button onclick={() => void op.annuler()} disabled={c.annulationDemandee} data-testid="operation-fond-annuler"
        title="Arrêter entre deux livres (le fichier en cours est toujours terminé)">
        {c.annulationDemandee ? 'Arrêt…' : 'Annuler'}
      </button>
      {#if op.fermetureDifferee}<span class="note" data-testid="operation-fond-fermeture">ComicRust se fermera à la fin du fichier en cours</span>{/if}
    </div>
  {:else if op.fin}
    {#if op.fin.probleme}
      <div class="pastille probleme" data-testid="operation-fond-fin">
        <button class="lien" onclick={() => op.ouvrirDetail()} data-testid="operation-fond-detail"><Icone nom="avertissement" /> {op.fin.texte} — voir le détail</button>
        <button class="fermer" onclick={() => op.fermerFin()} aria-label="Fermer">×</button>
      </div>
    {:else}
      <div class="pastille ok" role="status" data-testid="operation-fond-fin">
        <span><Icone nom="coche" /> {op.fin.texte}</span>
        <button class="fermer" onclick={() => op.fermerFin()} aria-label="Fermer">×</button>
      </div>
    {/if}
  {/if}
  {#if op.erreur}<div class="pastille probleme" role="alert">{op.erreur}</div>{/if}
</div>

{#if op.detail}
  <dialog aria-labelledby="titre-detail-fond" use:modale={{ fermer: () => (op.detail = null), ouvrirAuMontage: true }} data-testid="operation-fond-dialogue">
    <h2 id="titre-detail-fond">{op.titre(op.detail.operation)}</h2>
    <ResultatsLot bilan={op.detail} />
    <div class="pied">
      <button class="principal" onclick={() => (op.detail = null)} data-testid="operation-fond-fermer">Fermer</button>
    </div>
  </dialog>
{/if}

<style>
  .zone { display: flex; flex-direction: column; gap: 6px; align-items: flex-end; pointer-events: none; }
  .pastille {
    pointer-events: auto; display: flex; align-items: center; flex-wrap: wrap; gap: 8px; max-width: min(520px, 90vw);
    padding: 6px 10px; font-size: 12px; background: var(--cr-fond-panneau, var(--cr-fond)); color: var(--cr-texte);
    border: 1px solid var(--cr-bordure); border-radius: 6px; box-shadow: 0 2px 10px rgb(0 0 0 / 0.35);
  }
  .petite { display: inline-block; width: 120px; height: 8px; overflow: hidden; }
  .petite > span { display: block; height: 100%; background: var(--cr-accent); }
  .texte { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; max-width: 300px; }
  .note { flex-basis: 100%; color: var(--cr-texte-discret); }
  .ok { border-color: var(--cr-accent); }
  .probleme { border-color: var(--cr-erreur); }
  .lien { border: none; background: none; color: inherit; cursor: pointer; text-align: left; padding: 0; text-decoration: underline; }
  .fermer { border: none; background: none; color: var(--cr-texte-discret); cursor: pointer; font-size: 16px; line-height: 1; }
  .pied { display: flex; justify-content: flex-end; margin-top: 12px; }
  button.principal { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
</style>
