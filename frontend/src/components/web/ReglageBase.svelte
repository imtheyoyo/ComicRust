<script lang="ts">
  // Bibliothèque du compte connecté : état, changement de source, suivi de ComicRack. Affiché dans les
  // réglages, et dans la fenêtre de la bibliothèque commune pour l'administrateur qui vient de la régler.
  import Icone from '../Icone.svelte';
  import ChoixSource, { type ValeurSource } from './ChoixSource.svelte';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { choisirSource, compter } from '../../lib/web/baseCommune';
  import { fenetres } from '../../lib/web/fenetres.svelte';
  import { texteErreur } from '../../lib/web/http';
  import { toasts } from '../../lib/toast.svelte';

  interface Props {
    /** Un livre est ouvert : on ne change pas de bibliothèque dessous. */
    lecteurOuvert?: boolean;
    /** Boutons « Bibliothèque commune » et « Migrer » (absents de la fenêtre qu'ils ouvrent). */
    administration?: boolean;
    /** La fenêtre qui contient ce bloc doit se fermer (bibliothèque changée, ou autre fenêtre ouverte). */
    onchange?: () => void;
  }
  let { lecteurOuvert = false, administration = true, onchange }: Props = $props();

  const infos = $derived(baseCompte.infos);
  const changeable = $derived(infos?.source === 'commune' || !!infos?.choix.includes('commune'));
  let valeur = $state<ValeurSource | null>(null);
  let occupe = $state(false);
  let erreur = $state('');

  function commencer() {
    erreur = '';
    const autre = infos?.source === 'commune' ? 'personnelle' : 'commune';
    valeur = { source: autre, avancement: 'aucun' };
  }

  async function appliquer(v: ValeurSource) {
    if (occupe) return;
    occupe = true;
    erreur = '';
    try {
      const e = await choisirSource(v.source, v.avancement);
      valeur = null;
      toasts.info(`Bibliothèque ${v.source} ouverte : ${compter(e.nbLivres, 'livre')}.`, { cle: 'bibliotheque', testid: 'info-bibliotheque' });
      onchange?.();
      await baseCompte.surRemplacement(e);
    } catch (e) {
      erreur = texteErreur(e);
    } finally {
      occupe = false;
    }
  }
</script>

{#if infos}
  <fieldset class="cadre-base" data-testid="reglage-base">
    <legend>Bibliothèque de mon compte</legend>
    <p data-testid="base-actuelle">
      <strong>{infos.source === 'commune' ? 'Commune' : infos.source === 'personnelle' ? 'Personnelle' : 'Pas encore choisie'}</strong>
      <small>{infos.source !== 'commune' ? 'Vos livres, vos fiches et vos listes, séparés de ceux des autres comptes.'
        : infos.cible === 'comicrack' ? 'Livres et listes de ComicRack. Votre avancement de lecture et vos réglages restent à vous.'
        : 'Livres et listes partagés. Votre avancement de lecture et vos réglages restent à vous.'}</small>
    </p>
    {#if baseCompte.refus}<p class="motif" data-testid="base-motif"><Icone nom="cadenas" /> <span>{baseCompte.refus}</span></p>
    {:else if baseCompte.refusListes}<p class="motif"><Icone nom="cadenas" /> <span>Fiches modifiables. {baseCompte.refusListes}</span></p>{/if}
    {#if infos.source === 'commune' && infos.cible === 'comicrack' && baseCompte.admin && !valeur}
      <label class="case">
        <input type="checkbox" checked={infos.suitComicrack} disabled={occupe || lecteurOuvert} data-testid="suit-comicrack"
          onchange={(e) => { const v = e.currentTarget.checked; e.currentTarget.checked = infos.suitComicrack; void appliquer({ source: 'commune', avancement: v ? 'comicrack' : 'aucun' }); }} />
        <span>L'avancement de ComicRack est le mien<small>Ce qui est lu dans ComicRack compte aussi ici. L'inverse n'est jamais écrit dans ComicRack.</small></span>
      </label>
    {/if}
    {#if valeur}
      <form onsubmit={(e) => { e.preventDefault(); if (valeur) void appliquer(valeur); }}>
        <ChoixSource bind:valeur desactive={occupe} administration={false} />
        <p class="discret">Rien n'est supprimé : l'autre bibliothèque reste en place et vous pourrez y revenir.</p>
        <div class="ligne">
          <button type="submit" class="primaire" disabled={occupe || valeur.source === infos.source} data-testid="appliquer-source">{occupe ? 'Ouverture…' : 'Changer de bibliothèque'}</button>
          <button type="button" disabled={occupe} onclick={() => (valeur = null)}>Annuler</button>
        </div>
      </form>
    {:else if changeable || (baseCompte.admin && administration)}
      <div class="ligne">
        {#if changeable}<button type="button" onclick={commencer} disabled={lecteurOuvert || occupe} data-testid="changer-source">Changer de bibliothèque…</button>{/if}
        {#if baseCompte.admin && administration}
          <button type="button" onclick={() => { onchange?.(); fenetres.base = 'tout'; }} data-testid="ouvrir-base">Bibliothèque commune du serveur…</button>
          <button type="button" onclick={() => { onchange?.(); fenetres.migration = true; }} disabled={lecteurOuvert} data-testid="ouvrir-migration">Migrer une bibliothèque…</button>
        {/if}
      </div>
      {#if lecteurOuvert}<p class="discret">Fermez d'abord le livre ouvert dans le lecteur.</p>{/if}
    {/if}
    {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
  </fieldset>
{/if}

<style>
  .cadre-base { display: grid; gap: 8px; margin: 12px 0; padding: 8px 12px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); min-width: 0; }
  legend { padding: 0 4px; font-weight: 600; }
  form { display: grid; gap: 12px; }
  p { margin: 0; }
  p > small, label small { display: block; }
  small, .discret { color: var(--cr-texte-discret); font-size: 12.5px; }
  .motif { display: flex; align-items: flex-start; gap: 6px; }
  .motif :global(svg) { flex: none; margin-top: 2px; }
  .case { display: flex; align-items: flex-start; gap: 8px; }
  .case input { flex: none; margin-top: 3px; }
  .ligne { display: flex; flex-wrap: wrap; gap: 8px; }
  .erreur { color: var(--cr-erreur); white-space: pre-wrap; overflow-wrap: anywhere; }
</style>
