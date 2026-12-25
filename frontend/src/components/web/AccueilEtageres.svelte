<script lang="ts" module>
  import type { LivreResume } from '../../lib/api';

  interface Serie { titre: string; nombre: number; urlCouverture: string; sansFichier: boolean }
  interface Etageres { reprise: Array<LivreResume & { page?: number }>; recents: LivreResume[]; series: Serie[] }
  /** Dernier contenu affiché : montré tout de suite au retour sur l'accueil, puis relu. */
  let gardees: Etageres | null = null;
  let gardeesDe = -1;
</script>

<script lang="ts">
  // Accueil de la disposition « étagères » : lectures en cours, ajouts récents, séries. Mêmes commandes que
  // le reste (`lister_livres`, `groupes_vue`) ; seules les étagères qui tiennent à l'écran sont demandées.
  import { untrack } from 'svelte';
  import Icone from '../Icone.svelte';
  import PanneauDetails from '../PanneauDetails.svelte';
  import { detailLivre, groupesVue, listerLivres, messageErreur, type RequeteLivres } from '../../lib/api';
  import { dateCourte } from '../../lib/colonnes';
  import { couverture } from '../../lib/couverture';
  import { cibleDans } from '../../lib/cible';

  interface Props {
    /** Change quand les livres, les fiches ou l'avancement ont pu changer. */
    version: number;
    /** Largeur du panneau de détails, commune aux autres vues. */
    largeurDetails: number;
    onlire: (l: LivreResume) => void;
    onmodifier: (l: LivreResume) => void;
    onmenu: (l: LivreResume, x: number, y: number) => void;
    onserie: (titre: string) => void;
    /** « Tout voir » : lectures en cours, ajouts récents ou séries. */
    ontout: (quoi: 'en_cours' | 'ajout' | 'series') => void;
  }
  let { version, largeurDetails, onlire, onmodifier, onmenu, onserie, ontout }: Props = $props();

  const MAX_REPRISE = 12;
  const MAX_RECENTS = 48;
  const MAX_SERIES = 18;
  const SANS_SERIE = '(sans série)';

  let largeur = $state(1200);
  let hauteur = $state(700);
  let etageres = $state.raw<Etageres | null>(gardees);
  let erreur = $state('');
  /** Livre dont la fiche est ouverte à droite. */
  let choisi = $state.raw<LivreResume | null>(null);
  /** Dernière activation au clavier : Entrée ouvre la fiche, puis une seconde fois le livre. */
  let cibleClavier = false;

  const colonnes = (min: number, espace: number) => Math.max(1, Math.floor((largeur - 56 + espace) / (min + espace)));
  const colReprise = $derived(colonnes(300, 18));
  const colRecents = $derived(colonnes(130, 16));
  const colSeries = $derived(colonnes(250, 14));
  const nbReprise = $derived(Math.min(MAX_REPRISE, colReprise));
  const nbRecents = $derived(Math.min(MAX_RECENTS, colRecents * (hauteur > 860 ? 2 : 1)));
  const nbSeries = $derived(Math.min(MAX_SERIES, colSeries * (hauteur > 900 ? 3 : 2)));

  const requete = (r: Partial<RequeteLivres>): RequeteLivres => ({ recherche: '', tri: 'serie', sensTri: 'asc', groupe: 'aucun', debut: 0, nombre: 0, ...r });

  /** Séries à montrer : celles des lectures et des ajouts récents d'abord, puis les plus fournies. */
  async function lireSeries(reprise: LivreResume[], recents: LivreResume[]): Promise<Serie[]> {
    const groupes = (await groupesVue(requete({ groupe: 'serie', nombre: 1 }))).filter((g) => g.titre !== SANS_SERIE);
    const parNom = new Map(groupes.map((g) => [g.titre.toLowerCase(), g]));
    const voulues = new Map<string, Serie>();
    for (const l of [...reprise, ...recents]) {
      const g = l.serie ? parNom.get(l.serie.toLowerCase()) : undefined;
      if (g && !voulues.has(g.titre) && voulues.size < MAX_SERIES) voulues.set(g.titre, { titre: g.titre, nombre: g.nombre, urlCouverture: l.urlCouverture, sansFichier: !l.fichier });
    }
    const reste = groupes.filter((g) => !voulues.has(g.titre)).sort((a, b) => b.nombre - a.nombre).slice(0, MAX_SERIES - voulues.size);
    const premiers = await Promise.all(reste.map((g) => listerLivres(requete({ serie: g.titre, nombre: 1 })).then((r) => r.livres[0], () => undefined)));
    reste.forEach((g, i) => {
      const l = premiers[i];
      if (l) voulues.set(g.titre, { titre: g.titre, nombre: g.nombre, urlCouverture: l.urlCouverture, sansFichier: !l.fichier });
    });
    return [...voulues.values()];
  }

  let lectures = 0;
  async function charger(v: number) {
    const n = ++lectures;
    try {
      const [enCours, ajouts] = await Promise.all([
        listerLivres(requete({ filtre: 'en_cours', tri: 'lecture', sensTri: 'desc', nombre: MAX_REPRISE })),
        listerLivres(requete({ tri: 'ajout', sensTri: 'desc', nombre: MAX_RECENTS })),
      ]);
      if (n !== lectures) return;
      const anciennes = etageres?.reprise;
      const poser = (e: Etageres) => { etageres = gardees = e; };
      poser({ reprise: enCours.livres.map((l) => ({ ...l, page: anciennes?.find((a) => a.id === l.id)?.page })), recents: ajouts.livres, series: etageres?.series ?? [] });
      gardeesDe = v;
      erreur = '';
      if (choisi) choisi = [...enCours.livres, ...ajouts.livres].find((l) => l.id === choisi!.id) ?? choisi;
      // Page atteinte et séries : demandées ensuite, l'écran n'attend pas.
      const [pages, series] = await Promise.all([
        Promise.all(enCours.livres.slice(0, untrack(() => nbReprise)).map((l) => detailLivre(l.id).then((d) => d.pageLue ?? (d.pageCourante ? d.pageCourante + 1 : undefined), () => undefined))),
        lireSeries(enCours.livres, ajouts.livres),
      ]);
      if (n === lectures) poser({ ...etageres!, reprise: etageres!.reprise.map((l, i) => ({ ...l, page: pages[i] ?? l.page })), series });
    } catch (e) {
      if (n === lectures) erreur = messageErreur(e);
    }
  }
  // Une seule relecture pour plusieurs changements rapprochés.
  $effect(() => {
    const v = version;
    const m = setTimeout(() => void charger(v), untrack(() => gardeesDe === -1 || gardeesDe === v) ? 0 : 150);
    return () => clearTimeout(m);
  });

  const compter = (n: number, mot: string) => `${n.toLocaleString('fr-FR')} ${mot}${n > 1 ? 's' : ''}`;
  const sousTitre = (l: LivreResume) => [l.serie, l.numero ? `n° ${l.numero}` : ''].filter(Boolean).join(' · ');
  const dernierAjout = $derived(dateCourte(etageres?.recents[0]?.ajoute));

  function menu(e: MouseEvent & { currentTarget: HTMLElement }, l: LivreResume) {
    e.preventDefault();
    const r = e.currentTarget.getBoundingClientRect();
    // Touche Menu : le navigateur donne le coin de l'élément ; au pointeur, l'endroit cliqué.
    onmenu(l, e.clientX || r.left + 20, e.clientY || r.top + 20);
  }
  /** Flèches : d'une carte à l'autre, comme dans la grille (Tab passe par toutes). */
  function fleches(e: KeyboardEvent) {
    const pas = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: 0, ArrowUp: 0 }[e.key];
    if (pas === undefined || !cibleDans(e, '[data-carte]')) return;
    const cartes = [...document.querySelectorAll<HTMLElement>('.accueil [data-carte]')];
    const actuelle = document.activeElement as HTMLElement;
    let cible: HTMLElement | undefined;
    if (pas) cible = cartes[cartes.indexOf(actuelle) + pas];
    else {
      const a = actuelle.getBoundingClientRect();
      const bas = e.key === 'ArrowDown';
      const cote = (c: DOMRect) => Math.abs(c.left + c.width / 2 - a.left - a.width / 2);
      const rangs = cartes.map((c) => ({ c, r: c.getBoundingClientRect() })).filter(({ r }) => (bas ? r.top >= a.bottom - 2 : r.bottom <= a.top + 2));
      const y = bas ? Math.min(...rangs.map(({ r }) => r.top)) : Math.max(...rangs.map(({ r }) => r.top));
      cible = rangs.filter(({ r }) => Math.abs(r.top - y) < 8).sort((p, q) => cote(p.r) - cote(q.r))[0]?.c;
    }
    if (!cible) return;
    e.preventDefault();
    cible.focus();
  }
</script>

<div class="accueil" data-testid="accueil-etageres">
  <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
  <main class="etageres" bind:clientWidth={largeur} bind:clientHeight={hauteur} onkeydown={fleches} aria-label="Accueil">
    {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
    {#if !etageres && !erreur}<p class="discret" role="status">Chargement de l'accueil…</p>{/if}
    {#if etageres}
      <section aria-labelledby="t-reprise">
        <div class="tete"><h2 id="t-reprise">Reprendre la lecture</h2><span class="discret">Votre avancement, propre à votre compte</span>
          {#if etageres.reprise.length > nbReprise}<button type="button" class="tout" onclick={() => ontout('en_cours')} data-testid="tout-reprise">Tout voir <Icone nom="chevron-droit" taille={12} /></button>{/if}</div>
        {#if etageres.reprise.length}
          <div class="rangee" style:--colonnes={colReprise} style:--espace="18px">
            {#each etageres.reprise.slice(0, nbReprise) as l (l.id)}
              <button type="button" class="carte reprise" data-carte data-id={l.id} onclick={() => onlire(l)} oncontextmenu={(e) => menu(e, l)} title="Continuer « {l.titre} »" data-testid="carte-reprise">
                <span class="vignette"><img src={l.urlCouverture} alt="" decoding="async" draggable="false" use:couverture={{ titre: l.serie || l.titre, numero: l.numero, sansFichier: !l.fichier }} /></span>
                <span class="textes">
                  <span class="titre">{l.titre}</span><span class="discret une">{sousTitre(l)}</span>
                  <span class="bas"><span class="piste" aria-hidden="true"><span style:width="{l.avancement ?? 0}%"></span></span>
                    <span class="pied"><span class="discret">{l.page && l.pages ? `Page ${l.page} sur ${l.pages}` : `${l.avancement ?? 0} %`}</span><span class="continuer">Continuer</span></span></span>
                </span>
              </button>
            {/each}
          </div>
        {:else}<p class="discret">Aucune lecture en cours. Ouvrez un livre : il vous attendra ici.</p>{/if}
      </section>

      <section aria-labelledby="t-recents">
        <div class="tete"><h2 id="t-recents">Ajoutés récemment</h2>{#if dernierAjout}<span class="discret">Dernier ajout le {dernierAjout}</span>{/if}
          <button type="button" class="tout" onclick={() => ontout('ajout')} data-testid="tout-recents">Tout voir <Icone nom="chevron-droit" taille={12} /></button></div>
        <div class="rangee" style:--colonnes={colRecents} style:--espace="16px">
          {#each etageres.recents.slice(0, nbRecents) as l (l.id)}
            <button type="button" class="livre" class:choisi={choisi?.id === l.id} data-carte data-id={l.id} aria-pressed={choisi?.id === l.id} title={l.titre}
              onclick={() => (choisi?.id === l.id && cibleClavier ? onlire(l) : (choisi = l))} ondblclick={() => onlire(l)} oncontextmenu={(e) => menu(e, l)}
              onkeydown={(e) => (cibleClavier = e.key === 'Enter')} onpointerdown={() => (cibleClavier = false)} data-testid="carte-recent">
              <span class="vignette"><img src={l.urlCouverture} alt="" decoding="async" draggable="false" use:couverture={{ titre: l.serie || l.titre, numero: l.numero, sansFichier: !l.fichier }} />
                {#if l.lu}<span class="lu" title="Lu"><Icone nom="coche" titre="Lu" /></span>{/if}</span>
              <span class="nom une">{l.serie || l.titre}</span><span class="discret une">{l.numero ? `n° ${l.numero}` : l.serie ? l.titre : ''}&nbsp;</span>
            </button>
          {/each}
        </div>
      </section>

      {#if etageres.series.length}
        <section aria-labelledby="t-series">
          <div class="tete"><h2 id="t-series">Séries</h2>
            <button type="button" class="tout" onclick={() => ontout('series')} data-testid="tout-series">Tout voir <Icone nom="chevron-droit" taille={12} /></button></div>
          <div class="rangee" style:--colonnes={colSeries} style:--espace="14px">
            {#each etageres.series.slice(0, nbSeries) as s (s.titre)}
              <button type="button" class="carte serie" data-carte onclick={() => onserie(s.titre)} title={s.titre} data-testid="carte-serie">
                <span class="vignette"><img src={s.urlCouverture} alt="" decoding="async" draggable="false" use:couverture={{ titre: s.titre, sansFichier: s.sansFichier }} /></span>
                <span class="textes"><span class="nom une">{s.titre}</span><span class="discret">{compter(s.nombre, 'livre')}</span></span>
              </button>
            {/each}
          </div>
        </section>
      {/if}
    {/if}
  </main>
  {#if choisi}
    <div class="fiche">
      <button type="button" class="fermer" onclick={() => (choisi = null)} aria-label="Fermer la fiche" title="Fermer la fiche"><Icone nom="fermer" /></button>
      <PanneauDetails livre={choisi} largeur={largeurDetails} nbSelection={1} rafraichir={version} onouvrir={() => onlire(choisi!)} onmodifier={() => onmodifier(choisi!)} />
    </div>
  {/if}
</div>

<style>
  .accueil { position: absolute; inset: 0 0 24px; z-index: 5; display: flex; background: var(--cr-fond); }
  .etageres { flex: 1; min-width: 0; overflow-y: auto; padding: 26px 28px; display: flex; flex-direction: column; gap: 26px; }
  .tete { display: flex; align-items: baseline; flex-wrap: wrap; gap: 4px 12px; margin-bottom: 12px; }
  h2 { margin: 0; font-size: 20px; }
  p { margin: 0; }
  .discret { color: var(--cr-texte-discret); }
  .erreur { color: var(--cr-erreur); }
  .tout { margin-left: auto; padding: 2px 6px; border-color: transparent; background: none; color: var(--app-accent-lisible); }
  .rangee { display: grid; grid-template-columns: repeat(var(--colonnes), minmax(0, 1fr)); gap: 16px var(--espace); }
  .carte, .livre { min-width: 0; text-align: left; font-size: inherit; }
  .carte { display: flex; gap: 14px; padding: 12px; border-radius: 12px; background: var(--cr-fond-panneau); }
  .carte:hover:not(:disabled) { border-color: var(--cr-accent); }
  .vignette { position: relative; display: block; flex: none; aspect-ratio: 2 / 3; overflow: hidden; border-radius: 8px; background: var(--cr-fond-survol); }
  .vignette img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .reprise .vignette { width: 86px; }
  .serie { align-items: center; }
  .serie .vignette { width: 44px; border-radius: 5px; }
  .textes { flex: 1; min-width: 0; display: flex; flex-direction: column; gap: 3px; }
  .titre { font-weight: 700; font-size: 15.5px; line-height: 1.25; display: -webkit-box; -webkit-line-clamp: 2; line-clamp: 2; -webkit-box-orient: vertical; overflow: hidden; }
  .nom { font-weight: 600; }
  .une { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .bas { margin-top: auto; display: grid; gap: 7px; }
  .piste { display: block; height: 6px; overflow: hidden; border-radius: 3px; background: var(--cr-lecture-piste); }
  .piste > span { display: block; height: 100%; background: var(--cr-accent); }
  .pied { display: flex; justify-content: space-between; gap: 8px; font-size: 12.5px; }
  .continuer { color: var(--app-accent-lisible); font-weight: 600; }
  .livre { display: flex; flex-direction: column; padding: 0; border: 0; background: none; }
  .livre:hover:not(:disabled) { background: none; }
  .livre .vignette { width: 100%; margin-bottom: 6px; border: 1px solid var(--cr-bordure); box-shadow: var(--cr-ombre); border-radius: 10px; }
  .livre:hover .vignette { border-color: var(--cr-accent); }
  .livre.choisi .vignette { outline: 3px solid var(--cr-accent); outline-offset: 1px; }
  .livre:focus-visible { outline: none; }
  .livre:focus-visible .vignette { outline: 3px solid var(--cr-focus); outline-offset: 2px; }
  .livre .discret { font-size: 12.5px; }
  .lu { position: absolute; right: 6px; bottom: 6px; width: 22px; height: 22px; display: grid; place-items: center; border-radius: 50%; background: var(--cr-accent); color: var(--cr-accent-texte); font-size: 12px; }
  .fiche { position: relative; flex: none; display: flex; }
  .fermer { position: absolute; top: 8px; right: 14px; z-index: 1; padding: 6px 8px; border-color: transparent; background: none; }
  @media (forced-colors: active) {
    .piste { border: 1px solid CanvasText; }
    .piste > span { background: Highlight; }
    .livre.choisi .vignette { outline-color: Highlight; }
  }
</style>
