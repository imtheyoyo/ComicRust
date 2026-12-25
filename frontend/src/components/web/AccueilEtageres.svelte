<script lang="ts" module>
  import type { LivreResume } from '../../lib/api';

  interface Serie { titre: string; nombre: number; urlCouverture: string; sansFichier: boolean }
  interface Etageres { reprise: Array<LivreResume & { page?: number }>; recents: LivreResume[]; series: Serie[] }
  /** Dernier contenu affiché : montré tout de suite au retour sur l'accueil, puis relu. */
  let gardees: Etageres | null = null;
  let gardeesDe = -1;

  /** Ce que vise une action de l'accueil. */
  export type CibleAccueil = { livres: LivreResume[] } | { serie: string; nombre: number };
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
  import { cibleDans, elementCible } from '../../lib/cible';
  import type { Attachment } from 'svelte/attachments';

  interface Props {
    /** Change quand les livres, les fiches ou l'avancement ont pu changer. */
    version: number;
    /** Largeur du panneau de détails, commune aux autres vues. */
    largeurDetails: number;
    /** Poignée de cette largeur : celle de la vue des livres (souris, doigt, clavier, double-clic). */
    poignee: { attacher: Attachment<HTMLElement>; min: number; max: number };
    onlire: (l: LivreResume) => void;
    onserie: (titre: string) => void;
    /** Action du menu ou du clavier, sur les livres choisis ou sur une série entière. */
    onaction: (id: string, cible: CibleAccueil) => void;
    onmenu: (cible: CibleAccueil, x: number, y: number) => void;
    /** Appui sur une carte : le glisser vers une liste peut commencer. */
    onappui: (e: PointerEvent, cible: CibleAccueil) => void;
    /** « Tout voir » : lectures en cours, ajouts récents ou séries. */
    ontout: (quoi: 'en_cours' | 'ajout' | 'series') => void;
  }
  let { version, largeurDetails, poignee, onlire, onserie, onaction, onmenu, onappui, ontout }: Props = $props();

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
  /** Livres choisis (Ctrl ou Maj + clic, Ctrl+A), par identifiant : les étagères changent d'une relecture à l'autre. */
  let choisis = $state.raw<string[]>([]);
  /** Départ de la sélection Maj + clic. */
  let ancre = '';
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
      const presents = new Set([...enCours.livres, ...ajouts.livres].map((l) => l.id));
      if (choisis.some((id) => !presents.has(id))) choisis = choisis.filter((id) => presents.has(id));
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

  // ───── Sélection, menu et clavier : comme dans la grille des livres ─────

  /** Livres affichés, dans l'ordre de l'écran. */
  const affiches = $derived(etageres ? [...etageres.reprise.slice(0, nbReprise), ...etageres.recents.slice(0, nbRecents)] : []);
  const livresDe = (ids: string[]) => {
    const tous = new Map([...(etageres?.reprise ?? []), ...(etageres?.recents ?? [])].map((l) => [l.id, l] as const));
    return ids.map((id) => tous.get(id)).filter((l): l is LivreResume => !!l);
  };
  /** Livres visés par une action sur `l` : toute la sélection s'il en fait partie, sinon lui seul. */
  const vises = (l: LivreResume | null): LivreResume[] => (l && !choisis.includes(l.id) ? [l] : livresDe(choisis));

  function choisir(l: LivreResume, ctrl = false, maj = false) {
    const ids = affiches.map((x) => x.id);
    if (maj && ids.includes(ancre)) {
      const [a, b] = [ids.indexOf(ancre), ids.lastIndexOf(l.id)].sort((x, y) => x - y);
      choisis = [...new Set([...(ctrl ? choisis : []), ...ids.slice(a, b + 1)])];
    } else {
      ancre = l.id;
      if (!ctrl) choisis = [l.id];
      else if (!choisis.includes(l.id)) choisis = [...choisis, l.id];
      else {
        choisis = choisis.filter((x) => x !== l.id);
        choisi = livresDe(choisis).at(-1) ?? null;
        return;
      }
    }
    choisi = l;
  }
  function vider() {
    choisis = [];
    choisi = null;
  }

  function menu(e: MouseEvent & { currentTarget: HTMLElement }, cible: LivreResume | { serie: string; nombre: number }) {
    e.preventDefault();
    const r = e.currentTarget.getBoundingClientRect();
    // Touche Menu : le navigateur donne le coin de l'élément ; au pointeur, l'endroit cliqué.
    const [x, y] = [e.clientX || r.left + 20, e.clientY || r.top + 20];
    if ('serie' in cible && 'nombre' in cible) return onmenu(cible, x, y);
    const l = cible as LivreResume;
    if (!choisis.includes(l.id)) {
      choisis = [l.id];
      ancre = l.id;
      if (choisi) choisi = l; // fiche déjà ouverte : elle suit ; sinon l'écran ne bouge pas sous le menu
    }
    onmenu({ livres: vises(l) }, x, y);
  }

  /** Cible du clavier : la série qui a le focus, sinon la sélection, sinon le livre qui a le focus. */
  function cibleClavierDe(e: KeyboardEvent): CibleAccueil | null {
    const carte = elementCible(e)?.closest<HTMLElement>('[data-carte]');
    if (carte?.dataset.serie !== undefined) return { serie: carte.dataset.serie, nombre: Number(carte.dataset.nombre) };
    // Une sélection l'emporte sur la carte qui a le focus : Ctrl + clic peut venir de la désélectionner.
    const livres = vises(choisis.length ? null : (carte && affiches.find((l) => l.id === carte.dataset.id)) || null);
    return livres.length ? { livres } : choisi ? { livres: [choisi] } : null;
  }
  function clavier(e: KeyboardEvent) {
    if (e.defaultPrevented || cibleDans(e, 'input, textarea, select, [role="separator"]')) return;
    const ctrl = (e.ctrlKey || e.metaKey) && !e.altKey;
    const touche = e.key.toLowerCase();
    if (e.key === 'Escape' && (choisi || choisis.length)) {
      const id = choisi?.id ?? choisis[0];
      vider();
      document.querySelector<HTMLElement>(`.accueil [data-carte][data-id="${CSS.escape(id)}"]`)?.focus();
    } else if (ctrl && !e.shiftKey && touche === 'a') {
      const recents = etageres?.recents.slice(0, nbRecents) ?? [];
      if (!recents.length) return;
      choisis = recents.map((l) => l.id);
      choisi ??= recents[0];
      ancre = recents[0].id;
    } else {
      const id = ctrl && touche === 'i' ? 'infos' : e.shiftKey && !ctrl && touche === 'r' ? 'marquerLu' : e.shiftKey && !ctrl && touche === 'u' ? 'marquerNonLu'
        : e.key === 'Delete' ? 'retirerBib' : null;
      const cible = id && cibleClavierDe(e);
      if (!cible) return fleches(e);
      onaction(id, cible);
    }
    e.preventDefault();
  }
  /** Flèches : d'une carte à l'autre, comme dans la grille (Tab passe par toutes) ; Maj : étend la sélection. */
  function fleches(e: KeyboardEvent) {
    const pas = { ArrowRight: 1, ArrowLeft: -1, ArrowDown: 0, ArrowUp: 0, Home: 0, End: 0 }[e.key];
    if (pas === undefined || !cibleDans(e, '[data-carte]')) return;
    const cartes = [...document.querySelectorAll<HTMLElement>('.accueil [data-carte]')];
    const actuelle = document.activeElement as HTMLElement;
    let cible: HTMLElement | undefined;
    if (e.key === 'Home' || e.key === 'End') cible = cartes.at(e.key === 'Home' ? 0 : -1);
    else if (pas) cible = cartes[cartes.indexOf(actuelle) + pas];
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
    if (!e.shiftKey) return;
    const [de, vers] = [actuelle, cible].map((c) => affiches.find((l) => l.id === c.dataset.id));
    if (!vers) return;
    if (!choisis.length && de) ancre = de.id;
    choisir(vers, false, true);
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="accueil" data-testid="accueil-etageres" onkeydown={clavier}>
  <main class="etageres" bind:clientWidth={largeur} bind:clientHeight={hauteur} aria-label="Accueil">
    {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
    {#if !etageres && !erreur}<p class="discret" role="status">Chargement de l'accueil…</p>{/if}
    {#if etageres}
      <section aria-labelledby="t-reprise">
        <div class="tete"><h2 id="t-reprise">Reprendre la lecture</h2><span class="discret">Votre avancement, propre à votre compte</span>
          {#if etageres.reprise.length > nbReprise}<button type="button" class="tout" onclick={() => ontout('en_cours')} data-testid="tout-reprise">Tout voir <Icone nom="chevron-droit" taille={12} /></button>{/if}</div>
        {#if etageres.reprise.length}
          <div class="rangee" style:--colonnes={colReprise} style:--espace="18px">
            {#each etageres.reprise.slice(0, nbReprise) as l (l.id)}
              <button type="button" class="carte reprise" class:choisi={choisis.includes(l.id)} data-carte data-id={l.id}
                onclick={(e) => (e.ctrlKey || e.metaKey || e.shiftKey ? choisir(l, e.ctrlKey || e.metaKey, e.shiftKey) : onlire(l))} onpointerdown={(e) => onappui(e, { livres: vises(l) })} oncontextmenu={(e) => menu(e, l)} title="Continuer « {l.titre} »" data-testid="carte-reprise">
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
            <button type="button" class="livre" class:choisi={choisis.includes(l.id)} data-carte data-id={l.id} aria-pressed={choisis.includes(l.id)} title={l.titre}
              onclick={(e) => (choisi?.id === l.id && cibleClavier && !e.ctrlKey ? onlire(l) : choisir(l, e.ctrlKey || e.metaKey, e.shiftKey))} ondblclick={(e) => { if (!e.ctrlKey && !e.shiftKey) onlire(l); }} oncontextmenu={(e) => menu(e, l)}
              onkeydown={(e) => (cibleClavier = e.key === 'Enter')} onpointerdown={(e) => { cibleClavier = false; onappui(e, { livres: vises(l) }); }} data-testid="carte-recent">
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
              <button type="button" class="carte serie" data-carte data-serie={s.titre} data-nombre={s.nombre} onclick={() => onserie(s.titre)}
                oncontextmenu={(e) => menu(e, { serie: s.titre, nombre: s.nombre })} onpointerdown={(e) => onappui(e, { serie: s.titre, nombre: s.nombre })} title={s.titre} data-testid="carte-serie">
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
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div class="poignee" role="separator" aria-orientation="vertical" aria-label="Largeur du panneau de détails" aria-valuemin={poignee.min} aria-valuemax={poignee.max}
      aria-valuenow={largeurDetails} tabindex="0" title="Tirer pour élargir ou réduire le panneau de détails (double-clic : largeur par défaut)"
      {@attach poignee.attacher} data-testid="poignee-details-accueil"></div>
    <div class="fiche">
      <button type="button" class="fermer" onclick={vider} aria-label="Fermer la fiche" title="Fermer la fiche"><Icone nom="fermer" /></button>
      <PanneauDetails livre={choisi} largeur={largeurDetails} nbSelection={Math.max(1, choisis.length)} rafraichir={version} onouvrir={() => onlire(choisi!)}
        onmodifier={() => onaction('infos', { livres: vises(choisi) })} />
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
  .carte.choisi { border-color: var(--cr-accent); box-shadow: 0 0 0 2px var(--cr-accent); }
  .livre.choisi .vignette { outline: 3px solid var(--cr-accent); outline-offset: 1px; }
  .livre:focus-visible { outline: none; }
  .livre:focus-visible .vignette { outline: 3px solid var(--cr-focus); outline-offset: 2px; }
  .livre .discret { font-size: 12.5px; }
  .lu { position: absolute; right: 6px; bottom: 6px; width: 22px; height: 22px; display: grid; place-items: center; border-radius: 50%; background: var(--cr-accent); color: var(--cr-accent-texte); font-size: 12px; }
  .poignee { flex: none; width: 5px; margin-right: -5px; position: relative; z-index: 2; cursor: col-resize; touch-action: none; }
  .poignee:hover, .poignee:focus-visible, .poignee:active { background: var(--cr-accent); outline: none; }
  .fiche { position: relative; flex: none; display: flex; }
  .fermer { position: absolute; top: 8px; right: 14px; z-index: 1; padding: 6px 8px; border-color: transparent; background: none; }
  @media (forced-colors: active) {
    .piste { border: 1px solid CanvasText; }
    .piste > span { background: Highlight; }
    .poignee:hover, .poignee:focus-visible { background: Highlight; }
    .livre.choisi .vignette { outline-color: Highlight; }
  }
</style>
