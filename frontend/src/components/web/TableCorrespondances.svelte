<script lang="ts">
  // Correspondance entre les partages de la base (`\\SERVEUR\partage`) et les dossiers du serveur, avec
  // le résultat de la vérification (docs/docker/API.md, section 11.4). Rien n'est enregistré ici.
  import { tick } from 'svelte';
  import Icone from '../Icone.svelte';
  import { choisirDossier } from '../../lib/dialogue';
  import { compter, nombre, type ApercuChemins, type Correspondance, type Reste } from '../../lib/web/baseCommune';

  interface Props {
    lignes: Correspondance[];
    /** Dernière vérification, si elle porte sur ces lignes. */
    apercu: ApercuChemins | null;
    /** Partages trouvés dans la base et encore sans ligne. */
    restes: Reste[];
    /** Dossiers déjà réglés et introuvables en ce moment. */
    absents?: string[];
    desactive?: boolean;
  }
  let { lignes = $bindable(), apercu, restes, absents = [], desactive = false }: Props = $props();

  let zone = $state<HTMLDivElement>();
  const regle = (l: Correspondance) => apercu?.regles.find((r) => r.base === l.base && r.dossier === l.dossier);
  const aRelier = $derived(restes.filter((r) => !lignes.some((l) => l.base.trim().toLowerCase() === r.base.toLowerCase())));

  async function parcourir(i: number) {
    const d = await choisirDossier({ titre: `Dossier du serveur pour ${lignes[i].base || 'ce partage'}`, cheminInitial: lignes[i].dossier });
    if (d) lignes[i].dossier = d;
  }
  async function ajouter(base = '') {
    lignes = [...lignes, { base, dossier: '' }];
    await tick();
    const l = zone?.querySelectorAll<HTMLElement>('[data-ligne]');
    l?.[l.length - 1]?.querySelector<HTMLElement>(base ? 'button' : 'input')?.focus();
  }
  async function retirer(i: number) {
    lignes = lignes.filter((_, k) => k !== i);
    await tick();
    (zone?.querySelectorAll<HTMLElement>('[data-retirer]')[Math.min(i, lignes.length - 1)] ?? zone?.querySelector<HTMLElement>('[data-ajouter]'))?.focus();
  }
  async function monter(i: number) {
    const l = [...lignes];
    [l[i - 1], l[i]] = [l[i], l[i - 1]];
    lignes = l;
    await tick();
    zone?.querySelectorAll<HTMLElement>('[data-ligne]')[i - 1]?.querySelector<HTMLElement>('input')?.focus();
  }
</script>

<div class="table" bind:this={zone} data-testid="correspondances">
  {#each lignes as l, i (i)}
    {@const r = regle(l)}
    <div class="ligne-chemin" role="group" aria-label="Correspondance {i + 1}" data-ligne={i}>
      <label>Chemin dans la base
        <input type="text" class="mono" bind:value={l.base} disabled={desactive} placeholder="\\SERVEUR\partage" autocomplete="off" spellcheck="false" autocapitalize="none" /></label>
      <div class="dossier">
        <span class="nom" id="dossier-{i}">Dossier du serveur</span>
        <button type="button" class="mono" onclick={() => void parcourir(i)} disabled={desactive} aria-describedby="dossier-{i}" data-testid="choisir-dossier"><Icone nom="dossier" /> <span>{l.dossier || 'Choisir…'}</span></button>
      </div>
      <div class="boutons-ligne">
        {#if i > 0}<button type="button" onclick={() => void monter(i)} disabled={desactive} aria-label="Monter la ligne {i + 1}" title="Monter : à précision égale, la première ligne sert pour écrire un nouveau chemin"><Icone nom="haut" /></button>{/if}
        <button type="button" onclick={() => void retirer(i)} disabled={desactive} aria-label="Retirer la ligne {i + 1}" title="Retirer" data-retirer><Icone nom="corbeille" /></button>
      </div>
      {#if absents.includes(l.dossier)}<p class="bilan alerte"><Icone nom="avertissement" /> <span>Dossier introuvable en ce moment (disque absent ?). La ligne est gardée.</span></p>{/if}
      {#if r}
        {@const faible = r.verifies > 0 && r.trouves < r.verifies * 0.8}
        <div class="bilan" class:alerte={faible || r.livres === 0} data-testid="bilan-ligne">
          <Icone nom={faible || r.livres === 0 ? 'avertissement' : 'coche'} />
          <span>{compter(r.livres, 'livre')}{#if r.verifies > 0}{' : '}{nombre(r.trouves)} {r.trouves > 1 ? 'fichiers trouvés' : 'fichier trouvé'} sur {nombre(r.verifies)} {r.verifies > 1 ? 'vérifiés' : 'vérifié'}{/if}.{faible ? ' Vérifiez le dossier choisi.' : ''}
            {#if r.exemple}<small><code>{r.exemple.base}</code> devient <code>{r.exemple.conteneur}</code></small>{/if}</span>
        </div>
      {/if}
    </div>
  {:else}
    <p class="discret">Aucune ligne. Si la base vient de ComicRack sous Windows, reliez chaque partage à un dossier du serveur.</p>
  {/each}
  {#if aRelier.length}
    <div class="restes" data-testid="restes">
      <p><strong>Partages de la base sans dossier</strong></p>
      <ul>
        {#each aRelier as r (r.base)}
          <li><span><code>{r.base}</code> <small>{compter(r.livres, 'livre')}</small></span>
            <button type="button" onclick={() => void ajouter(r.base)} disabled={desactive} aria-label="Relier {r.base}">Relier…</button></li>
        {/each}
      </ul>
    </div>
  {/if}
  <div><button type="button" onclick={() => void ajouter()} disabled={desactive || lignes.length >= 100} data-ajouter data-testid="ajouter-ligne"><Icone nom="plus" /> Ajouter une ligne</button></div>
</div>

<style>
  .table { display: grid; gap: 10px; min-width: 0; }
  p { margin: 0; }
  .ligne-chemin { display: flex; flex-wrap: wrap; align-items: flex-end; gap: 8px; padding: 10px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  label, .dossier { flex: 1 1 220px; min-width: 0; display: grid; gap: 4px; }
  .nom, label { font-size: 13px; }
  label input { width: 100%; }
  .dossier button { display: flex; align-items: center; gap: 8px; text-align: left; width: 100%; min-width: 0; }
  .dossier button span { min-width: 0; overflow-wrap: anywhere; }
  .dossier button :global(svg) { flex: none; }
  .mono { font-family: ui-monospace, Consolas, monospace; }
  .boutons-ligne { display: flex; gap: 6px; margin-left: auto; }
  .bilan { flex: 1 1 100%; display: flex; align-items: flex-start; gap: 6px; font-size: 13px; min-width: 0; }
  .bilan :global(svg) { flex: none; margin-top: 2px; color: var(--cr-succes); }
  .bilan.alerte :global(svg) { color: var(--cr-avertissement); }
  .bilan span { min-width: 0; }
  .bilan small { display: block; }
  small, .discret { color: var(--cr-texte-discret); }
  code { overflow-wrap: anywhere; }
  .restes { display: grid; gap: 6px; padding: 8px 10px; border: 1px solid var(--cr-avertissement); border-left-width: 4px; border-radius: var(--cr-rayon); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: 6px 10px; }
  li > span { flex: 1 1 180px; min-width: 0; }
</style>
