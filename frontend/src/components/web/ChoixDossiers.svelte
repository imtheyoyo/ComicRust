<script lang="ts">
  // Choix des dossiers partagés avec un compte (docs/docker/API.md, section 10) : arbre à cases à cocher
  // des bibliothèques du serveur, sous-dossiers lus à la demande, et récapitulatif des dossiers choisis.
  // `choisis` ne contient jamais un dossier et son parent : le parent suffit.
  // Clavier (arbre ARIA) : flèches, Début, Fin, première lettre ; Espace ou Entrée pour cocher.
  import { onMount, tick } from 'svelte';
  import { SvelteMap, SvelteSet } from 'svelte/reactivity';
  import Icone from '../Icone.svelte';
  import { capacites } from '../../lib/web/cible';
  import { requete, type ErreurHttp } from '../../lib/web/http';
  import { dossiersBibliotheque, estCouvert, estDans } from '../../lib/web/partages.svelte';

  interface Props {
    choisis: string[];
    /** Nom de l'arbre pour les lecteurs d'écran. */
    etiquette: string;
    desactive?: boolean;
  }
  let { choisis = $bindable(), etiquette, desactive = false }: Props = $props();

  interface Ligne { chemin: string; nom: string; niveau: number; parent: string | null; rang: number; nombre: number }
  type Etat = 'choisi' | 'couvert' | 'partiel' | 'non';

  const toutes = [...new Set(dossiersBibliotheque(capacites()))];
  /** Une racine contenue dans une autre se trouve déjà dans l'arbre de celle-ci. */
  const racines = toutes.filter((r) => !toutes.some((autre) => estDans(r, autre)));
  /** Emplacements en écriture (extraction) : jamais partageables, même placés dans une bibliothèque. */
  const exclus = (capacites()?.racines ?? []).filter((r) => r.ecriture).map((r) => r.chemin);

  const enfants = new SvelteMap<string, string[]>();
  const ouverts = new SvelteSet<string>();
  const lectures = new SvelteSet<string>();
  const introuvables = new SvelteSet<string>();
  let courant = $state(racines[0] ?? '');
  let annonce = $state('');
  let erreur = $state('');
  let arbre = $state<HTMLUListElement>();
  let recapitulatif = $state<HTMLDivElement>();

  const nomDe = (chemin: string) => chemin.split('/').filter(Boolean).pop() ?? chemin;
  const joindre = (dossier: string, nom: string) => `${dossier.replace(/\/+$/, '')}/${nom}`;
  const lister = (chemin: string) =>
    requete<{ entrees: { nom: string; dossier: boolean }[] }>('/api/cmd/lister_repertoire', { chemin });

  const lignes = $derived.by(() => {
    const res: Ligne[] = [];
    const parcourir = (chemins: string[], niveau: number, parent: string | null) =>
      chemins.forEach((chemin, i) => {
        res.push({ chemin, nom: nomDe(chemin), niveau, parent, rang: i + 1, nombre: chemins.length });
        if (ouverts.has(chemin)) parcourir(enfants.get(chemin) ?? [], niveau + 1, chemin);
      });
    parcourir(racines, 1, null);
    return res;
  });
  const tries = $derived([...choisis].sort((a, b) => a.localeCompare(b, 'fr', { numeric: true })));

  function etat(chemin: string): Etat {
    if (choisis.includes(chemin)) return 'choisi';
    if (estCouvert(chemin, choisis)) return 'couvert';
    return choisis.some((c) => estDans(c, chemin)) ? 'partiel' : 'non';
  }
  /** Lu et sans sous-dossier : plus rien à déplier. */
  const feuille = (chemin: string) => enfants.get(chemin)?.length === 0;

  function basculer(chemin: string) {
    if (desactive) return;
    const e = etat(chemin);
    annonce = '';
    if (e === 'couvert') {
      annonce = `« ${nomDe(chemin)} » est déjà partagé par son dossier parent.`;
    } else if (e === 'choisi') {
      choisis = choisis.filter((c) => c !== chemin);
    } else {
      const inclus = choisis.filter((c) => estDans(c, chemin)).length;
      if (inclus > 0) annonce = `« ${nomDe(chemin)} » remplace ${inclus > 1 ? `les ${inclus} sous-dossiers choisis` : 'le sous-dossier choisi'}.`;
      choisis = [...choisis.filter((c) => !estDans(c, chemin)), chemin];
    }
  }

  async function deplier(chemin: string) {
    if (ouverts.has(chemin) || lectures.has(chemin) || feuille(chemin)) return;
    erreur = '';
    annonce = '';
    if (!enfants.has(chemin)) {
      lectures.add(chemin);
      try {
        const r = await lister(chemin);
        enfants.set(chemin, r.entrees.filter((e) => e.dossier).map((e) => joindre(chemin, e.nom))
          .filter((c) => !estCouvert(c, exclus))
          .sort((a, b) => a.localeCompare(b, 'fr', { numeric: true })));
      } catch (e) {
        erreur = `« ${nomDe(chemin)} » : ${(e as ErreurHttp).message ?? String(e)}`;
        return;
      } finally {
        lectures.delete(chemin);
      }
    }
    if (feuille(chemin)) annonce = `« ${nomDe(chemin)} » n'a pas de sous-dossier.`;
    else ouverts.add(chemin);
  }

  function replier(chemin: string) {
    ouverts.delete(chemin);
    // Le dossier courant vient d'être caché : son parent le remplace.
    if (estDans(courant, chemin)) courant = chemin;
  }

  async function viser(chemin: string | undefined) {
    if (chemin === undefined) return;
    courant = chemin;
    await tick();
    const el = arbre?.querySelector<HTMLElement>('[tabindex="0"]');
    el?.focus({ preventScroll: true });
    el?.scrollIntoView({ block: 'nearest' });
  }

  function clavier(e: KeyboardEvent) {
    if (e.ctrlKey || e.metaKey || e.altKey) return;
    const i = lignes.findIndex((l) => l.chemin === courant);
    const l = lignes[i];
    if (!l) return;
    switch (e.key) {
      case 'ArrowDown': void viser(lignes[i + 1]?.chemin); break;
      case 'ArrowUp': void viser(lignes[i - 1]?.chemin); break;
      case 'Home': void viser(lignes[0].chemin); break;
      case 'End': void viser(lignes[lignes.length - 1].chemin); break;
      case 'ArrowRight':
        if (ouverts.has(l.chemin)) void viser(enfants.get(l.chemin)?.[0]);
        else void deplier(l.chemin);
        break;
      case 'ArrowLeft':
        if (ouverts.has(l.chemin)) replier(l.chemin);
        else void viser(l.parent ?? undefined);
        break;
      case ' ': case 'Enter': basculer(l.chemin); break;
      default: {
        if (e.key.length !== 1) return;
        const lettre = e.key.toLocaleLowerCase('fr');
        const suite = [...lignes.slice(i + 1), ...lignes.slice(0, i)];
        void viser(suite.find((x) => x.nom.toLocaleLowerCase('fr').startsWith(lettre))?.chemin);
      }
    }
    e.preventDefault();
    e.stopPropagation();
  }

  /** Retire un dossier du récapitulatif ; le focus passe au bouton suivant, sinon à l'arbre. */
  async function retirer(chemin: string) {
    const i = tries.indexOf(chemin);
    choisis = choisis.filter((c) => c !== chemin);
    annonce = `« ${nomDe(chemin)} » retiré.`;
    await tick();
    const boutons = recapitulatif?.querySelectorAll<HTMLElement>('button') ?? [];
    (boutons[Math.min(i, boutons.length - 1)] ?? arbre?.querySelector<HTMLElement>('[tabindex="0"]'))?.focus();
  }

  onMount(() => {
    if (racines.length === 1) void deplier(racines[0]);
    // Le contrat ne dit pas si un dossier déjà partagé existe encore : on essaie de le lire.
    for (const c of choisis) {
      void lister(c).catch((e) => {
        if ([400, 403, 404, 500].includes((e as ErreurHttp).statut)) introuvables.add(c);
      });
    }
  });
</script>

<div class="choix" data-testid="choix-dossiers">
  {#if racines.length === 0}
    <p class="discret">Aucune bibliothèque n'est disponible sur le serveur.</p>
  {:else}
    <ul class="arbre" role="tree" aria-label={etiquette} aria-disabled={desactive} bind:this={arbre} onkeydown={clavier}>
      {#each lignes as l (l.chemin)}
        {@const e = etat(l.chemin)}
        <!-- Le clavier est géré par l'arbre (un seul arrêt de tabulation). -->
        <!-- svelte-ignore a11y_click_events_have_key_events -->
        <li role="treeitem" aria-level={l.niveau} aria-posinset={l.rang} aria-setsize={l.nombre} aria-selected={l.chemin === courant}
          aria-expanded={feuille(l.chemin) ? undefined : ouverts.has(l.chemin)} aria-busy={lectures.has(l.chemin)}
          aria-checked={e === 'partiel' ? 'mixed' : e !== 'non'} aria-disabled={e === 'couvert'}
          tabindex={l.chemin === courant ? 0 : -1} style:--niveau={l.niveau - 1} title={l.chemin}
          data-chemin={l.chemin} data-etat={e}
          onfocus={() => (courant = l.chemin)} onclick={() => { courant = l.chemin; basculer(l.chemin); }}>
          <span class="chevron" class:cache={feuille(l.chemin)} data-testid="deplier"
            onclick={(ev) => { ev.stopPropagation(); courant = l.chemin; if (ouverts.has(l.chemin)) replier(l.chemin); else void deplier(l.chemin); }} role="presentation">
            <Icone nom={ouverts.has(l.chemin) ? 'chevron-bas' : 'chevron-droit'} />
          </span>
          <span class="case" class:pleine={e === 'choisi' || e === 'couvert'} class:couverte={e === 'couvert'}>
            {#if e === 'partiel'}<Icone nom="moins" taille={14} />{:else if e !== 'non'}<Icone nom="coche" taille={14} />{/if}
          </span>
          <span class="nom">{l.nom}
            {#if l.niveau === 1 && l.chemin !== `/${l.nom}`}<small>{l.chemin}</small>{/if}
            {#if e === 'couvert'}<small>inclus dans le dossier parent</small>{/if}
            {#if lectures.has(l.chemin)}<small>lecture…</small>{/if}
          </span>
        </li>
      {/each}
    </ul>
  {/if}
  <p class="discret annonce" role="status">{annonce}</p>
  {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}

  <div class="recapitulatif" bind:this={recapitulatif} data-testid="dossiers-choisis">
    <strong>Dossiers choisis ({tries.length})</strong>
    {#if tries.length === 0}
      <p class="discret">Aucun dossier choisi.</p>
    {:else}
      <ul>
        {#each tries as d (d)}
          <li>
            <code>{d}</code>
            {#if introuvables.has(d)}<span class="absent"><Icone nom="avertissement" /> introuvable ou illisible sur le serveur</span>{/if}
            <button type="button" disabled={desactive} onclick={() => void retirer(d)} aria-label="Retirer {d}">Retirer</button>
          </li>
        {/each}
      </ul>
    {/if}
  </div>
</div>

<style>
  .choix { display: grid; gap: 6px; min-width: 0; }
  ul { list-style: none; margin: 0; padding: 0; }
  p { margin: 0; }
  .arbre { max-height: min(300px, 40vh); overflow: auto; padding: 4px; background: var(--cr-fond); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  .arbre li { display: flex; align-items: center; gap: 6px; min-height: 32px; padding: 2px 6px 2px calc(var(--niveau) * 18px); border-radius: 4px; cursor: pointer; }
  .arbre li:hover { background: var(--cr-fond-survol); }
  .arbre li:focus-visible { outline: 2px solid var(--cr-focus); outline-offset: -2px; }
  .arbre li[aria-disabled='true'] { cursor: default; }
  .chevron { flex: none; width: 28px; height: 28px; display: inline-flex; align-items: center; justify-content: center; border-radius: 4px; cursor: pointer; }
  .chevron:hover { background: var(--cr-fond-selection); }
  .chevron.cache { visibility: hidden; }
  .case { flex: none; width: 18px; height: 18px; display: inline-flex; align-items: center; justify-content: center; border: 1px solid var(--cr-texte-discret); border-radius: 3px; background: var(--cr-fond-panneau); }
  .case.pleine { background: var(--cr-accent); border-color: var(--cr-accent); color: var(--cr-accent-texte); }
  /* Couverte par le parent : verrouillée, sans le fond plein d'une case cochée à la main. */
  .case.couverte { background: var(--cr-fond-survol); border-color: var(--cr-bordure); color: var(--cr-texte-discret); }
  .nom { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  small, .discret { color: var(--cr-texte-discret); }
  .annonce { min-height: 1.3em; font-size: 12px; }
  .erreur { color: var(--cr-erreur); }
  .recapitulatif { display: grid; gap: 4px; }
  .recapitulatif li { display: flex; flex-wrap: wrap; align-items: center; gap: 4px 8px; padding: 2px 0; }
  code { flex: 1 1 160px; min-width: 0; overflow-wrap: anywhere; }
  .absent { display: inline-flex; align-items: center; gap: 4px; font-size: 12px; }
  @media (pointer: coarse) {
    .arbre li { min-height: 44px; }
    .chevron { width: 40px; height: 40px; }
  }
  @media (forced-colors: active) {
    .case { border-color: CanvasText; }
    .case.pleine { forced-color-adjust: none; background: Highlight; color: HighlightText; }
    .case.couverte { background: Canvas; color: GrayText; border-color: GrayText; }
  }
</style>
