<script lang="ts" module>
  import type { NomIcone } from './Icone.svelte';

  export interface EntreeMenu {
    id: string;
    /** Intitulé (sans pictogramme : l'icône va dans `icone`, le nom accessible reste le texte seul). */
    libelle: string;
    /** Icône SVG affichée avant le libellé (décorative). */
    icone?: NomIcone;
    raccourci?: string;
    desactive?: boolean;
    /** Infobulle (raison de la désactivation, par exemple). */
    aide?: string;
    /** Séparateur avant l'entrée. */
    separe?: boolean;
    /** Simple intitulé de section (non interactif, `role="presentation"`), pas une commande. */
    titre?: boolean;
    /** Désactivée : la raison (`aide`) est aussi écrite sous le libellé, pas seulement en infobulle. */
    aideVisible?: boolean;
    /** Sous-menu latéral : l'entrée ouvre le sous-menu au survol, au clic ou à Flèche droite ; elle
     *  n'a pas d'action propre (son `id` n'est jamais passé à `onchoix`). Les entrées du sous-menu sont
     *  de même forme et peuvent avoir leur propre sous-menu (plusieurs niveaux, un panneau par niveau). */
    sousMenu?: EntreeMenu[];
  }
</script>

<script lang="ts">
  // Menu contextuel (clic droit, touche Menu ou Maj+F10) : flèches, Entrée, Échap, clic ailleurs.
  // Sous-menus (`EntreeMenu.sousMenu`, sur plusieurs niveaux) : un panneau latéral par niveau, à côté du
  // précédent, ouvert au survol (après un court délai), au clic ou à Flèche droite ; refermé par
  // Flèche gauche, Échap (un niveau à la fois) ou en survolant une autre entrée du niveau parent (avec
  // délai, pour ne pas se fermer en traversant le menu en diagonale).
  import { elementCible } from '../lib/cible';
  import Icone from './Icone.svelte';
  import { onDestroy, onMount, tick } from 'svelte';
  import { origineFocus, restaurerFocus } from '../lib/modale';

  interface Props {
    x: number;
    y: number;
    entrees: EntreeMenu[];
    onchoix: (id: string) => void;
    onfermer: () => void;
  }
  let { x, y, entrees, onchoix, onfermer }: Props = $props();

  /** Délai avant l'ouverture d'un sous-menu au survol (évite les ouvertures en passant). */
  const DELAI_OUVERTURE = 150;
  /** Délai avant la fermeture d'un sous-menu quand le pointeur le quitte ou survole une autre entrée :
   *  laisse le temps de traverser en diagonale vers le sous-menu. */
  const DELAI_FERMETURE = 400;

  // Élément qui avait le focus avant l'ouverture : on le lui rend à la fermeture (Suppr, F2… continuent de marcher).
  const origine = origineFocus();
  onDestroy(() => {
    clearTimeout(minuterie);
    restaurerFocus(origine);
  });

  let menu = $state<HTMLDivElement>();
  /** Panneaux des sous-menus : `sousPanneaux[p]` est le panneau de niveau p (p ≥ 1 ; 0 : menu principal). */
  let sousPanneaux = $state<Array<HTMLDivElement | null>>([]);
  let pos = $state({ x: 0, y: 0 });
  /** Entrées ouvertes : `ouverts[k]` = id de l'entrée du panneau de niveau k dont le sous-menu est ouvert
   *  (le panneau de niveau k + 1). */
  let ouverts = $state<string[]>([]);
  /** Position de chaque panneau de sous-menu, par niveau (null : pas encore placé). */
  let positions = $state<Array<{ x: number; y: number } | null>>([]);
  let minuterie: ReturnType<typeof setTimeout> | undefined;

  /** Entrées de chaque niveau : [menu principal, sous-menu ouvert du niveau 0, …]. S'arrête dès qu'une
   *  entrée ouverte a disparu, est désactivée ou n'a pas de sous-menu. */
  const niveaux = $derived.by(() => {
    const r: Array<{ liste: EntreeMenu[]; parent?: EntreeMenu }> = [{ liste: entrees }];
    for (const id of ouverts) {
      const e = r[r.length - 1].liste.find((x) => x.id === id && x.sousMenu && !x.desactive);
      if (!e?.sousMenu) break;
      r.push({ liste: e.sousMenu, parent: e });
    }
    return r;
  });
  const idSous = (p: number) => `menu-contextuel-sous-${p}`;
  const panneauDe = (p: number) => (p === 0 ? menu : sousPanneaux[p] ?? undefined);

  onMount(() => {
    void (async () => {
      pos = { x, y };
      await tick();
      // Garde le menu dans la fenêtre.
      const r = menu!.getBoundingClientRect();
      pos = { x: Math.max(4, Math.min(x, innerWidth - r.width - 4)), y: Math.max(4, Math.min(y, innerHeight - r.height - 4)) };
      boutons(0)[0]?.focus();
    })();
  });

  const boutons = (p: number) =>
    [...(panneauDe(p)?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [])];
  /** Bouton de l'entrée `id` dans le panneau de niveau `p`. */
  const boutonDe = (p: number, id: string) =>
    [...(panneauDe(p)?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]') ?? [])].find((b) => b.dataset.menu === id);

  /** Place le panneau de niveau `p` (≥ 1) : à droite de son parent, à gauche s'il n'y a pas la place,
   *  toujours dans la fenêtre, aligné sur l'entrée ; plus haut que la fenêtre, il défile
   *  (`max-height` + `overflow-y`). */
  function placer(p: number) {
    const b = ouverts[p - 1] === undefined ? undefined : boutonDe(p - 1, ouverts[p - 1]);
    const panneau = sousPanneaux[p];
    const parent = panneauDe(p - 1);
    if (!b || !panneau || !parent) return;
    const rb = b.getBoundingClientRect();
    const rm = parent.getBoundingClientRect();
    const l = panneau.offsetWidth;
    const h = panneau.offsetHeight;
    let gauche = rm.right - 2;
    if (gauche + l > innerWidth - 4) gauche = rm.left - l + 2;
    gauche = Math.max(4, Math.min(gauche, innerWidth - l - 4));
    const haut = Math.max(4, Math.min(rb.top - 5, innerHeight - h - 4));
    positions[p] = { x: gauche, y: haut };
  }
  const placerTout = () => { for (let p = 1; p < niveaux.length; p++) placer(p); };

  // Placement (après rendu) à l'ouverture et quand le contenu d'un sous-menu change (scripts chargés
  // pendant que le menu est ouvert). Les panneaux sont placés du parent vers l'enfant.
  $effect(() => {
    void ouverts.length;
    for (const n of niveaux) void n.liste.length;
    if (niveaux.length < 2) return;
    void tick().then(placerTout);
  });

  function ouvrir(p: number, id: string, focus: boolean) {
    clearTimeout(minuterie);
    if (ouverts[p] !== id) {
      ouverts = [...ouverts.slice(0, p), id];
      positions = positions.slice(0, p + 1);
    }
    // Le panneau reste invisible tant qu'il n'est pas placé, et un élément invisible ne prend pas le focus :
    // placement d'abord, focus après le rendu qui le rend visible.
    if (focus) {
      void tick().then(() => { placerTout(); return tick(); }).then(() => {
        const panneau = sousPanneaux[p + 1];
        (boutons(p + 1)[0] ?? panneau)?.focus();
      });
    }
  }
  /** Referme les sous-menus au-delà du niveau `n` (garde `n` niveaux de sous-menus ouverts). Si le focus
   *  était dans un panneau fermé, ou si `rendreFocus`, il revient à l'entrée parente du premier panneau
   *  fermé (sinon il tombe sur le body et plus aucune touche n'atteint le menu). */
  function fermerA(n: number, rendreFocus: boolean) {
    clearTimeout(minuterie);
    if (ouverts.length <= n) return;
    const idParent = ouverts[n];
    const focusDedans = sousPanneaux.slice(n + 1).some((s) => !!s?.contains(document.activeElement));
    ouverts = ouverts.slice(0, n);
    positions = positions.slice(0, n + 1);
    if (rendreFocus || focusDedans) boutonDe(n, idParent)?.focus();
  }
  /** Fermeture différée des sous-menus au-delà du niveau `n`. */
  function planifierFermeture(n = 0) {
    clearTimeout(minuterie);
    if (ouverts.length > n) minuterie = setTimeout(() => fermerA(n, false), DELAI_FERMETURE);
  }

  /** Survol d'une entrée du panneau de niveau `p` : ouvre son sous-menu (avec délai) ou ferme celui d'une autre entrée. */
  function survol(e: EntreeMenu, p: number) {
    clearTimeout(minuterie);
    if (e.sousMenu && !e.desactive) {
      if (ouverts[p] === e.id) { planifierFermeture(p + 1); return; }
      minuterie = setTimeout(() => ouvrir(p, e.id, false), ouverts.length <= p ? DELAI_OUVERTURE : 0);
    } else planifierFermeture(p);
  }

  function clavier(e: KeyboardEvent, p: number) {
    const liste = boutons(p);
    const k = liste.indexOf(document.activeElement as HTMLButtonElement);
    const courante = k >= 0 ? niveaux[p]?.liste.find((x) => x.id === liste[k].dataset.menu) : undefined;
    if (e.key === 'ArrowDown') liste[(k + 1) % liste.length]?.focus();
    else if (e.key === 'ArrowUp') liste[k < 0 ? liste.length - 1 : (k - 1 + liste.length) % liste.length]?.focus();
    else if (e.key === 'Home') liste[0]?.focus();
    else if (e.key === 'End') liste[liste.length - 1]?.focus();
    else if (e.key === 'ArrowRight' && courante?.sousMenu && !courante.desactive) ouvrir(p, courante.id, true);
    else if (e.key === 'ArrowLeft' && p > 0) fermerA(p - 1, true);
    else if (e.key === 'Escape' && (p > 0 || ouverts.length > 0)) fermerA(Math.max(0, p - 1), true);
    else if (e.key === 'Escape' || e.key === 'Tab') onfermer();
    else return;
    // Le focus quitte l'entrée parente d'un sous-menu ouvert au survol → on le referme.
    if (ouverts.length > p && ['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(e.key)
      && (document.activeElement as HTMLElement | null)?.dataset.menu !== ouverts[p]) fermerA(p, false);
    e.preventDefault();
    e.stopPropagation();
  }

  function dehors(e: PointerEvent) {
    const cible = elementCible(e, false);
    if (menu && !menu.contains(cible) && !sousPanneaux.some((s) => s?.contains(cible))) onfermer();
  }

  function cliquer(e: EntreeMenu, p: number) {
    if (e.sousMenu) { if (!e.desactive) ouvrir(p, e.id, true); return; }
    onfermer();
    onchoix(e.id);
  }
</script>

<svelte:window onpointerdown={dehors} onblur={onfermer} onresize={onfermer} />

{#snippet entreesDe(liste: EntreeMenu[], p: number)}
  {#each liste as e (e.id)}
    {#if e.separe}<div class="separateur" role="separator"></div>{/if}
    {#if e.titre}
      <div class="titre" role="presentation" data-menu={e.id}>{e.libelle}</div>
    {:else}
      {@const parent = !!e.sousMenu}
      <button role="menuitem" disabled={e.desactive} aria-disabled={e.desactive ? 'true' : undefined} title={e.aide}
        aria-haspopup={parent ? 'menu' : undefined} aria-expanded={parent ? ouverts[p] === e.id : undefined}
        aria-controls={parent && ouverts[p] === e.id ? idSous(p + 1) : undefined}
        class:ouvert={parent && ouverts[p] === e.id}
        onpointerenter={() => survol(e, p)}
        onclick={() => cliquer(e, p)} data-menu={e.id}>
        <span class="lib">{#if e.icone}<Icone nom={e.icone} />{/if}<span>{e.libelle}{#if e.desactive && e.aideVisible && e.aide}<small class="raison">{e.aide}</small>{/if}</span></span>{#if parent}<span class="chevron" aria-hidden="true">▸</span>{:else if e.raccourci}<kbd>{e.raccourci}</kbd>{/if}
      </button>
    {/if}
  {/each}
{/snippet}

<div class="menu" bind:this={menu} role="menu" tabindex="-1" aria-label="Actions sur la sélection" style:left="{pos.x}px" style:top="{pos.y}px"
  onkeydown={(e) => clavier(e, 0)} oncontextmenu={(e) => e.preventDefault()} onscroll={placerTout}
  onpointerenter={() => clearTimeout(minuterie)} onpointerleave={() => planifierFermeture(0)} data-testid="menu-contextuel">
  {@render entreesDe(entrees, 0)}
</div>

{#each niveaux.slice(1) as n, i (n.parent?.id ?? i)}
  {@const p = i + 1}
  <div class="menu sous" id={idSous(p)} bind:this={sousPanneaux[p]} role="menu" tabindex="-1" aria-label={n.parent?.libelle}
    style:left="{positions[p]?.x ?? 0}px" style:top="{positions[p]?.y ?? 0}px" style:visibility={positions[p] ? 'visible' : 'hidden'}
    onkeydown={(e) => clavier(e, p)} oncontextmenu={(e) => e.preventDefault()}
    onpointerenter={() => clearTimeout(minuterie)} onpointerleave={() => planifierFermeture(p - 1)}
    data-testid={p === 1 ? 'sous-menu-contextuel' : `sous-menu-contextuel-${p}`} data-parent={n.parent?.id}>
    {@render entreesDe(n.liste, p)}
  </div>
{/each}

<style>
  .menu {
    position: fixed; z-index: 50; min-width: 240px; padding: 4px; display: flex; flex-direction: column;
    max-height: calc(100vh - 8px); overflow-y: auto; /* menu long : défile plutôt que déborder */
    background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); box-shadow: var(--cr-ombre);
  }
  .menu.sous { z-index: 51; max-width: min(420px, calc(100vw - 8px)); }
  .menu button {
    display: flex; justify-content: space-between; gap: 18px; text-align: left; border: 0; background: none; padding: 6px 10px;
  }
  .menu button:hover:not(:disabled), .menu button:focus-visible { background: var(--cr-accent); color: var(--cr-accent-texte); outline: none; }
  /* Entrée dont le sous-menu est ouvert : reste repérée quand le pointeur est dans le sous-menu. */
  .menu button.ouvert:not(:disabled) { background: var(--cr-accent); color: var(--cr-accent-texte); }
  .chevron { opacity: 0.75; }
  .titre { padding: 4px 10px 2px; font-size: 12px; opacity: 0.7; }
  .lib { display: inline-flex; align-items: baseline; gap: 8px; }
  .raison { display: block; font-size: 11px; opacity: 0.8; max-width: 260px; white-space: normal; }
  kbd { font: inherit; font-size: 12px; opacity: 0.75; }
  .separateur { height: 1px; margin: 4px 2px; background: var(--cr-bordure); }
  /* Contraste élevé de Windows (forced-colors) : la sélection et les états ne reposent plus sur les
     couleurs du thème (remplacées par le système) mais sur les couleurs système Highlight / CanvasText. */
  @media (forced-colors: active) {
    .menu button:hover:not(:disabled), .menu button:focus-visible, .menu button.ouvert:not(:disabled) {
      background: Highlight; color: HighlightText;
    }
  }
</style>
