<script lang="ts">
  // En-tête de la disposition « étagères » : navigation, recherche, compte. Au-dessous, `VueBibliotheque`
  // montre l'accueil ou les livres ; les listes s'ouvrent dans un panneau à gauche.
  import { tick } from 'svelte';
  import Icone from '../Icone.svelte';
  import IndicateurEcriture from './IndicateurEcriture.svelte';
  import MenuUtilisateur from './MenuUtilisateur.svelte';
  import { cibleDans } from '../../lib/cible';
  import { historique } from '../../lib/historique.svelte';
  import { disposition } from '../../lib/web/disposition.svelte';
  import { lirePagesExtraites, racineExtraction } from '../../lib/web/pagesExtraites';

  interface Props {
    surListe: boolean;
    onbibliotheque: () => void;
    onlistes: () => void;
    ondossiers: () => void;
    onreglages: () => void;
    onaide: () => void;
  }
  let { surListe, onbibliotheque, onlistes, ondossiers, onreglages, onaide }: Props = $props();

  const actif = $derived(disposition.accueil ? 'accueil' : surListe ? 'listes' : disposition.vue?.series ? 'series' : 'livres');

  async function vers(quoi: 'livres' | 'series') {
    onbibliotheque();
    await tick(); // liste quittée d'abord : elle a sa propre vue
    disposition.vue?.montrer(quoi);
  }
  function chercher(v: string) {
    if (v.trim()) disposition.accueil = false;
    disposition.vue?.rechercher(v);
  }
  function clavier(e: KeyboardEvent) {
    if (e.key === 'Escape') { chercher(''); disposition.champ?.blur(); }
    else if (e.key === 'Enter' || e.key === 'ArrowDown') {
      if (disposition.accueil) return;
      if (e.key === 'ArrowDown') e.preventDefault();
      disposition.vue?.valider(e.key === 'ArrowDown');
    }
  }
  /** Flèches d'un onglet à l'autre, en plus de Tab. */
  function flechesNavigation(e: KeyboardEvent) {
    if ((e.key !== 'ArrowRight' && e.key !== 'ArrowLeft') || !cibleDans(e, 'nav')) return;
    const l = [...document.querySelectorAll<HTMLElement>('.entete-etageres nav button')];
    const k = l.indexOf(document.activeElement as HTMLElement);
    if (k < 0) return;
    e.preventDefault();
    l[(k + (e.key === 'ArrowRight' ? 1 : l.length - 1)) % l.length].focus();
  }
</script>

<header class="entete-etageres" data-testid="entete-etageres">
  <strong class="marque">ComicRust</strong>
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <nav aria-label="Navigation principale" onkeydown={flechesNavigation}>
    <button type="button" class:actif={actif === 'accueil'} aria-current={actif === 'accueil' ? 'page' : undefined} onclick={() => (disposition.accueil = true)} data-testid="nav-accueil">Accueil</button>
    <button type="button" class:actif={actif === 'livres'} aria-current={actif === 'livres' ? 'page' : undefined} onclick={() => void vers('livres')} data-testid="nav-livres">Livres</button>
    <button type="button" class:actif={actif === 'series'} aria-current={actif === 'series' ? 'page' : undefined} onclick={() => void vers('series')} data-testid="nav-series">Séries</button>
    <button type="button" class:actif={actif === 'listes'} aria-current={actif === 'listes' ? 'page' : undefined} aria-expanded={disposition.listes} onclick={onlistes} title="Afficher ou masquer les listes (Ctrl+Maj+L)" data-testid="nav-listes">Listes</button>
    {#if racineExtraction()}<button type="button" onclick={() => void lirePagesExtraites()} title="Lire des pages déjà extraites" data-testid="nav-extractions">Extractions</button>{/if}
  </nav>
  <label class="recherche">
    <Icone nom="recherche" />
    <input type="search" bind:this={disposition.champ} placeholder="Rechercher un livre, une série…" aria-label="Rechercher dans la bibliothèque" title="Raccourci : /  ou  Ctrl+F"
      autocomplete="off" spellcheck="false" value={disposition.vue?.saisie ?? ''} oninput={(e) => chercher(e.currentTarget.value)} onkeydown={clavier} data-testid="recherche-etageres" />
  </label>
  <span class="espace"></span>
  <IndicateurEcriture />
  <button type="button" class="plat" onclick={() => void historique.annuler()} disabled={!historique.peutAnnuler} title={historique.infobulle} aria-label={historique.infobulle} data-testid="annuler-etageres"><Icone nom="annuler" /><span>Annuler</span></button>
  <MenuUtilisateur avecNom {ondossiers} {onreglages} {onaide} />
</header>

<style>
  .entete-etageres { flex: none; display: flex; align-items: center; gap: 18px; min-height: 62px; padding: 8px 28px; background: var(--cr-fond-entete); border-bottom: 1px solid var(--cr-bordure); }
  .marque { font-size: 19px; color: var(--app-accent-lisible); }
  nav { display: flex; gap: 4px; }
  nav button, .plat { border-color: transparent; background: none; padding: 8px 12px; color: var(--cr-texte-discret); white-space: nowrap; }
  nav button:hover:not(:disabled), .plat:hover:not(:disabled) { color: var(--cr-texte); }
  nav button.actif { background: var(--cr-fond-survol); color: var(--cr-texte); font-weight: 600; box-shadow: inset 0 -2px 0 var(--cr-accent); }
  .recherche { flex: 6 1 200px; max-width: 420px; min-width: 120px; display: flex; align-items: center; gap: 8px; padding-left: 14px; border: 1px solid var(--cr-bordure); border-radius: 22px; background: var(--cr-fond-panneau); color: var(--cr-texte-discret); }
  .recherche:focus-within { outline: 2px solid var(--cr-focus); outline-offset: 1px; }
  .recherche input { flex: 1; min-width: 0; padding: 8px 12px 8px 0; border: 0; background: none; outline: none; border-radius: 22px; }
  .espace { flex: 1 1 0; }
  .plat { display: flex; align-items: center; gap: 6px; }
  @media (max-width: 1240px) {
    .entete-etageres { gap: 10px; padding: 8px 16px; }
    .plat span { display: none; }
    nav button { padding: 8px 9px; }
  }
  @media (forced-colors: active) { nav button.actif { outline: 2px solid Highlight; } }
</style>
