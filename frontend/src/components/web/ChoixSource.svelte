<script module lang="ts">
  import type { ReprisAvancement, SourceCompte } from '../../lib/web/baseCommune';

  export interface ValeurSource {
    source: SourceCompte;
    avancement: ReprisAvancement;
  }
</script>

<script lang="ts">
  // Choix de la bibliothèque du compte, personnelle ou commune, et reprise de l'avancement de lecture
  // (docs/docker/API.md, sections 11.3 et 11.5). Employé au premier démarrage et dans les réglages.
  import { onMount } from 'svelte';
  import { configurationBiblio } from '../../lib/api';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { fenetres } from '../../lib/web/fenetres.svelte';

  interface Props {
    valeur: ValeurSource;
    desactive?: boolean;
    /** Bouton d'accès aux réglages de la bibliothèque commune (absent de leur propre fenêtre). */
    administration?: boolean;
  }
  let { valeur = $bindable(), desactive = false, administration = true }: Props = $props();

  const infos = $derived(baseCompte.infos);
  const communePossible = $derived(!!infos?.choix.includes('commune'));
  /** Une bibliothèque personnelle existe déjà : son avancement peut être repris. */
  let personnelleExiste = $state(baseCompte.infos?.source === 'personnelle');

  const reprises = $derived.by<Array<{ id: ReprisAvancement; titre: string; aide: string }>>(() => {
    if (valeur.source === 'personnelle') {
      return infos?.source !== 'commune' || !personnelleExiste ? [] : [
        { id: 'personnelle', titre: 'Reprendre ce que j\'ai lu dans la bibliothèque commune', aide: 'Pour les livres présents dans les deux. La lecture la plus récente et la page la plus avancée sont gardées.' },
        { id: 'aucun', titre: 'Ne rien reprendre', aide: 'La bibliothèque personnelle garde son avancement.' },
      ];
    }
    const r: Array<{ id: ReprisAvancement; titre: string; aide: string }> = [];
    if (baseCompte.admin && infos?.choix.includes('commune') && cibleComicrack) {
      r.push({ id: 'comicrack', titre: 'L\'avancement de ComicRack est le mien', aide: 'Vous voyez ce qui est lu dans ComicRack, passé et à venir, en plus de ce que vous lisez ici. Un seul administrateur peut le choisir.' });
    }
    if (personnelleExiste && infos?.source !== 'commune') {
      r.push({ id: 'personnelle', titre: 'Reprendre celui de ma bibliothèque personnelle', aide: 'Copié une fois, pour les livres présents dans les deux.' });
    }
    if (r.length) r.push({ id: 'aucun', titre: 'Partir de zéro', aide: 'Tous les livres sont « non lus » jusqu\'à ce que vous les lisiez ici.' });
    return r;
  });
  /** Genre de la base commune : inconnu d'un compte en bibliothèque personnelle, demandé pour un administrateur. */
  let cibleComicrack = $state(baseCompte.infos?.cible === 'comicrack');

  // La première proposition est la conseillée, tant que rien n'est choisi à la main pour cette source.
  let choisi = $state('');
  $effect(() => {
    if (choisi !== valeur.source || !reprises.some((r) => r.id === valeur.avancement)) valeur.avancement = reprises[0]?.id ?? 'aucun';
  });

  async function lireCible() {
    if (!baseCompte.admin || !communePossible) return;
    try {
      const { lireBase } = await import('../../lib/web/baseCommune');
      cibleComicrack = (await lireBase()).cible === 'comicrack';
    } catch {
      /* sans cette information, la reprise de ComicRack n'est pas proposée */
    }
  }
  $effect(() => {
    void baseCompte.infos; // base commune réglée depuis cet écran
    void lireCible();
  });

  onMount(() => {
    if (personnelleExiste) return;
    void configurationBiblio().then((c) => (personnelleExiste = c.baseSqlitePresente)).catch(() => {});
  });
</script>

<div class="source" data-testid="choix-source">
  <fieldset disabled={desactive}>
    <legend>Bibliothèque de ce compte</legend>
    <label class="choix" class:actif={valeur.source === 'personnelle'}>
      <input type="radio" name="source" value="personnelle" bind:group={valeur.source} />
      <span><strong>Bibliothèque personnelle</strong>
        <small>Vos livres, vos fiches et vos listes, séparés de ceux des autres comptes.</small></span>
    </label>
    {#if communePossible || baseCompte.admin || infos?.source === 'commune'}
      <label class="choix" class:actif={valeur.source === 'commune'} class:grise={!communePossible}>
        <input type="radio" name="source" value="commune" bind:group={valeur.source} disabled={!communePossible} />
        <span><strong>Bibliothèque commune</strong>
          <small>{communePossible ? 'Les livres et les listes partagés par les comptes du serveur. Votre avancement de lecture et vos réglages restent à vous.'
            : baseCompte.admin ? 'Aucune bibliothèque commune n\'est réglée sur ce serveur.'
            : 'La bibliothèque commune n\'est plus ouverte aux comptes : demandez à l\'administrateur.'}</small></span>
      </label>
    {/if}
  </fieldset>
  {#if baseCompte.admin && administration}
    <button type="button" class="reglage" onclick={() => (fenetres.base = 'tout')} disabled={desactive} data-testid="regler-commune">
      {communePossible ? 'Réglages de la bibliothèque commune…' : 'Régler une bibliothèque commune (MySQL)…'}</button>
  {/if}
  {#if reprises.length}
    <fieldset disabled={desactive} data-testid="choix-avancement">
      <legend>Avancement de lecture</legend>
      {#each reprises as r (r.id)}
        <label class="option">
          <input type="radio" name="avancement" value={r.id} bind:group={valeur.avancement} onchange={() => (choisi = valeur.source)} />
          <span>{r.titre}<small>{r.aide}</small></span>
        </label>
      {/each}
    </fieldset>
  {/if}
</div>

<style>
  .source { display: grid; gap: 12px; min-width: 0; }
  fieldset { border: 0; margin: 0; padding: 0; display: grid; gap: 8px; min-width: 0; }
  legend { padding: 0; margin-bottom: 6px; font-weight: 600; }
  label { display: flex; align-items: flex-start; gap: 10px; cursor: pointer; }
  label input { flex: none; margin-top: 3px; }
  label span { display: grid; gap: 2px; min-width: 0; }
  small { color: var(--cr-texte-discret); font-size: 12.5px; font-weight: 400; }
  .choix { padding: 10px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  .choix:hover:not(.grise) { background: var(--cr-fond-survol); }
  .choix.actif { border-color: var(--cr-accent); box-shadow: inset 0 0 0 1px var(--cr-accent); }
  .choix.grise { cursor: default; }
  .choix.grise strong { color: var(--cr-texte-discret); }
  .reglage { justify-self: start; }
  @media (forced-colors: active) { .choix.actif { border: 3px solid Highlight; } }
</style>
