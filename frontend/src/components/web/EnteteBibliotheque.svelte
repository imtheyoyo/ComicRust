<script lang="ts">
  // En-tête de la bibliothèque sur téléphone et tablette : remplace la barre d'outils et les puces de
  // `VueBibliotheque`, dont il reçoit l'état et les actions. Tri, groupement, filtres et affichage sont
  // dans `PanneauFiltres`. En sélection multiple, il devient la barre de la sélection.
  import { untrack, type Snippet } from 'svelte';
  import Icone from '../Icone.svelte';
  import PanneauFiltres, { type ReglagesVue } from './PanneauFiltres.svelte';
  import { ecran } from '../../lib/web/ecran.svelte';
  import { historique } from '../../lib/historique.svelte';

  interface Props {
    titre: string;
    /** « 128 livres », « 12 piles »… */
    compte: string;
    saisie: string;
    onrecherche: (v: string) => void;
    /** Entrée : recherche tout de suite. */
    onvalider: () => void;
    reglages: ReglagesVue;
    /** Sélection multiple en cours, et nombre d'éléments choisis. */
    selection: boolean;
    nombre: number;
    onselection: (active: boolean) => void;
    ontout: () => void;
    onactions: (x: number, y: number) => void;
    /** Menu « Plus » de la barre d'outils. */
    plus: Snippet;
  }
  let {
    titre, compte, saisie, onrecherche, onvalider, reglages, selection, nombre, onselection, ontout, onactions, plus,
  }: Props = $props();

  let filtres = $state(false);
  const avecRecherche = $derived(!ecran.telephone || ecran.recherche);
  const filtree = $derived(!!reglages.filtre);

  // Champ de recherche refermé (onglet, geste « retour ») : la recherche s'arrête avec lui.
  $effect(() => {
    if (!avecRecherche && untrack(() => saisie)) untrack(() => onrecherche(''));
  });

  function ouvrirActions(e: MouseEvent & { currentTarget: HTMLElement }) {
    const r = e.currentTarget.getBoundingClientRect();
    onactions(r.left, r.bottom + 2);
  }
</script>

<header class="entete" data-testid="entete-mobile">
  {#if selection}
    <div class="rang" role="toolbar" aria-label="Sélection multiple" data-testid="barre-selection">
      <button type="button" class="icone" onclick={() => onselection(false)} aria-label="Quitter la sélection" data-testid="quitter-selection"><Icone nom="fermer" taille={20} /></button>
      <strong class="titre" aria-live="polite">{nombre === 0 ? 'Touchez des livres' : `${nombre.toLocaleString('fr-FR')} choisi${nombre > 1 ? 's' : ''}`}</strong>
      <button type="button" onclick={ontout}>Tout</button>
      <button type="button" class="primaire" disabled={nombre === 0} onclick={ouvrirActions} aria-haspopup="menu" data-testid="actions-selection">Actions</button>
    </div>
  {:else}
    <div class="rang">
      <h1 class="titre"><span class="nom">{titre}</span><small data-testid="compteur-mobile">{compte}</small></h1>
      {#if !ecran.telephone}{@render champ()}{/if}
      {#if historique.peutAnnuler}
        <button type="button" class="icone" onclick={() => void historique.annuler()} aria-label={historique.infobulle}><Icone nom="annuler" taille={20} /></button>
      {/if}
      <button type="button" class="icone" onclick={() => onselection(true)} aria-label="Sélectionner plusieurs livres" data-testid="selectionner"><Icone nom="coche" taille={20} /></button>
      <button type="button" class="icone" class:actif={filtree} onclick={() => (filtres = true)} aria-haspopup="dialog"
        aria-label={filtree ? 'Filtres et tri (filtre actif)' : 'Filtres et tri'} data-testid="ouvrir-filtres"><Icone nom="reglettes" taille={20} /></button>
      {@render plus()}
    </div>
    {#if ecran.telephone && ecran.recherche}
      <div class="rang">
        {@render champ()}
        <button type="button" onclick={() => (ecran.recherche = false)}>Fermer</button>
      </div>
    {/if}
  {/if}
</header>

{#snippet champ()}
  <input type="search" class="recherche" placeholder="Rechercher…" aria-label="Rechercher dans la bibliothèque" enterkeyhint="search"
    autocomplete="off" autocapitalize="none" spellcheck="false" value={saisie} oninput={(e) => onrecherche(e.currentTarget.value)}
    onkeydown={(e) => { if (e.key === 'Enter') { onvalider(); e.currentTarget.blur(); } }} data-testid="recherche-mobile" />
{/snippet}

{#if filtres}
  <PanneauFiltres {reglages} onfermer={() => (filtres = false)} />
{/if}

<style>
  .entete { flex: none; background: var(--cr-fond-entete); border-bottom: 1px solid var(--cr-bordure); }
  .rang { display: flex; align-items: center; gap: 6px; padding: 6px 10px; min-height: 56px; }
  .rang + .rang { padding-top: 0; }
  .titre { flex: 1; min-width: 0; margin: 0; font-size: 17px; line-height: 1.25; }
  .nom { display: block; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  small { display: block; font-size: 12px; font-weight: 400; color: var(--cr-texte-discret); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .recherche { flex: 1.4; min-width: 0; }
  .icone { flex: none; width: 44px; padding: 0; display: grid; place-items: center; }
  .icone.actif { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); }
</style>
