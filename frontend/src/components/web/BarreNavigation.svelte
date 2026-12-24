<script lang="ts">
  // Navigation du téléphone : en bas en portrait, sur le côté en paysage (la hauteur y est comptée).
  // La tablette garde la colonne de boutons de `BarreLaterale`.
  import { flushSync, onMount } from 'svelte';
  import Icone, { type NomIcone } from '../Icone.svelte';
  import MenuCompte from './MenuCompte.svelte';
  import { ecran } from '../../lib/web/ecran.svelte';
  import { retenirRetour, suivreFenetres } from '../../lib/web/retour';
  import { installerAppuiLong } from '../../lib/web/appuiLong';
  import { suivreClavier } from '../../lib/web/clavierVirtuel';
  import { cibleDans } from '../../lib/cible';

  interface Props {
    /** Une liste (et non la bibliothèque entière) est affichée. */
    surListe: boolean;
    onbibliotheque: () => void;
    ondossiers: () => void;
    onreglages: () => void;
    onaide: () => void;
  }
  let { surListe, onbibliotheque, ondossiers, onreglages, onaide }: Props = $props();

  let menu = $state(false);

  onMount(() => {
    const arrets = [suivreFenetres(), installerAppuiLong(), suivreClavier()];
    return () => arrets.forEach((a) => a());
  });

  $effect.pre(() => ecran.appliquer());

  /** Listes posées par-dessus la grille : « retour » les ferme ; choisir une liste aussi. */
  const parDessus = $derived(ecran.listes && !ecran.listesACote);
  $effect(() => {
    if (parDessus) return retenirRetour(() => (ecran.listes = false));
  });
  $effect(() => {
    if (ecran.telephone && ecran.recherche) return retenirRetour(fermerRecherche);
  });

  /** Le champ de recherche se vide en disparaissant (voir `EnteteBibliotheque`). */
  function fermerRecherche() {
    ecran.recherche = false;
  }

  function clicListes(e: MouseEvent) {
    if (!parDessus) return;
    const dansPanneau = cibleDans(e, '.laterale', false);
    if (dansPanneau) {
      if (cibleDans(e, '.triangle, .menu-ligne, .renommage, dialog, [role="menu"]', false)) return;
      if (cibleDans(e, '[data-liste-id], [data-testid="liste-manquants"], .laterale:not(.rail) > ul .entree', false)) {
        // Après le clic lui-même : la ligne choisie doit encore exister quand il lui parvient.
        setTimeout(() => (ecran.listes = false), 0);
      }
    } else if (!ecran.telephone && !cibleDans(e, 'dialog, [role="menu"], .notifications', false)) {
      // Tablette : toucher à côté du panneau le ferme, sans rien faire d'autre.
      e.preventDefault();
      e.stopPropagation();
      ecran.listes = false;
    }
  }

  function versBibliotheque() {
    ecran.listes = false;
    fermerRecherche();
    onbibliotheque();
  }
  function versListes() {
    fermerRecherche();
    ecran.listes = !ecran.listes;
  }
  function versRecherche() {
    // Rendu immédiat : iOS n'ouvre le clavier que si le champ prend le focus pendant le toucher.
    flushSync(() => {
      ecran.listes = false;
      ecran.recherche = true;
    });
    document.querySelector<HTMLInputElement>('[data-testid="recherche-mobile"]')?.focus();
  }

  const actif = $derived(ecran.listes ? 'listes' : ecran.recherche ? 'recherche' : surListe ? 'listes' : 'bibliotheque');
  const onglets: Array<{ id: string; nom: string; icone: NomIcone; agir: () => void }> = [
    { id: 'bibliotheque', nom: 'Bibliothèque', icone: 'bibliotheque', agir: versBibliotheque },
    { id: 'listes', nom: 'Listes', icone: 'dossier-ouvert', agir: versListes },
    { id: 'recherche', nom: 'Recherche', icone: 'recherche', agir: versRecherche },
    { id: 'reglages', nom: 'Réglages', icone: 'reglages', agir: () => (menu = true) },
  ];
</script>

<svelte:window onclickcapture={clicListes} />

{#if ecran.telephone}
  <nav class="navigation" aria-label="Navigation principale" data-testid="navigation-mobile">
    {#each onglets as o (o.id)}
      <button type="button" class:actif={actif === o.id} aria-current={actif === o.id ? 'page' : undefined}
        aria-haspopup={o.id === 'reglages' ? 'dialog' : undefined} onclick={o.agir} data-testid="onglet-{o.id}">
        <Icone nom={o.icone} taille={22} /><span>{o.nom}</span>
      </button>
    {/each}
  </nav>
{/if}
{#if menu}
  <MenuCompte {ondossiers} {onreglages} {onaide} onfermer={() => (menu = false)} />
{/if}

<style>
  .navigation {
    flex: none; display: flex; z-index: 20; background: var(--cr-fond-panneau); border-top: 1px solid var(--cr-bordure);
    padding: 0 env(safe-area-inset-right) env(safe-area-inset-bottom) env(safe-area-inset-left);
  }
  button {
    flex: 1 1 0; min-width: 0; min-height: 56px; display: flex; flex-direction: column; align-items: center; justify-content: center; gap: 3px;
    padding: 4px 2px; border: 0; border-radius: 0; background: none; color: var(--cr-texte-discret); font-size: 12px;
  }
  button span { max-width: 100%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button:hover:not(:disabled) { background: none; }
  button.actif { color: var(--app-accent-lisible); font-weight: 600; box-shadow: inset 0 3px 0 var(--cr-accent); }
  button:focus-visible { outline-offset: -3px; }
  :global(:root[data-clavier]) .navigation { display: none; }
  :global(:root[data-paysage]) .navigation {
    position: fixed; left: 0; top: 0; bottom: 0; width: calc(84px + env(safe-area-inset-left)); flex-direction: column; justify-content: center;
    border-top: 0; border-right: 1px solid var(--cr-bordure); padding: env(safe-area-inset-top) 0 env(safe-area-inset-bottom) env(safe-area-inset-left);
  }
  :global(:root[data-paysage]) button { flex: 0 1 72px; font-size: 11.5px; }
  :global(:root[data-paysage]) button.actif { box-shadow: inset 3px 0 0 var(--cr-accent); }
  @media (forced-colors: active) {
    button.actif { outline: 2px solid Highlight; outline-offset: -3px; }
  }
</style>
