<script lang="ts">
  // Grille virtualisée : seules les lignes visibles (+ marge) sont dans le DOM ; les données sont
  // chargées par pages via la Bibliotheque (lister_livres debut/nombre).
  import Icone from './Icone.svelte';
  import { untrack } from 'svelte';
  import { couverture } from '../lib/couverture';
  import { dateCourte, etoiles, parution } from '../lib/colonnes';
  import type { LivreResume } from '../lib/api';
  import type { Bibliotheque } from '../lib/bibliotheque.svelte';
  import { cibleClavier } from '../lib/navigation';
  import { ecran } from '../lib/web/ecran.svelte';
  import { modificateurs, type Modificateurs, type Selection } from '../lib/selection.svelte';
  import { RectangleSelection, touchesGrille } from '../lib/rectangleSelection.svelte';

  interface Props {
    bib: Bibliotheque;
    /** Sélection multiple (curseur = livre courant). */
    sel: Selection;
    /** Largeur visée d'une couverture, en pixels. */
    zoom: number;
    /** Clic droit sur un livre (menu contextuel), en coordonnées de la fenêtre. */
    onmenu: (i: number, x: number, y: number) => void;
    onouvrir: (i: number) => void;
    /** Appui sur un livre (début possible d'un glisser-déposer, étape 5). */
    onappui?: (e: PointerEvent, i: number, groupes?: boolean) => void;
    /** Clic sur l'en-tête d'un groupe : sélection de tout le groupe (Ctrl : ajoutée). */
    ongroupe?: (i: number, m: Modificateurs) => void;
    /** Ctrl + molette : demande de changement de taille des couvertures (`pas` > 0 : agrandir, en pixels de
     *  largeur visée). Le parent applique le même réglage que le curseur « Taille » de la barre d'outils. */
    onzoom?: (pas: number) => void;
  }
  let { bib, sel, zoom, onmenu, onouvrir, onappui, ongroupe, onzoom }: Props = $props();

  // Téléphone (version web) : mesures selon le nombre de colonnes.
  const MARGE =
    // web:debut
    $derived(ecran.marge ??
    // web:fin
    16
    // web:debut
    )
    // web:fin
    ;
  const ESPACE =
    // web:debut
    $derived(ecran.espace ??
    // web:fin
    16
    // web:debut
    )
    // web:fin
    ;
  const LEGENDE =
    // web:debut
    $derived(ecran.legende ??
    // web:fin
    46
    // web:debut
    )
    // web:fin
    ;
  const SURPLUS = 2; // lignes rendues hors écran

  let zone = $state<HTMLDivElement>();
  let piste = $state<HTMLDivElement>();
  let largeur = $state(800);
  let hauteur = $state(600);
  let haut = $state(0);

  const colonnes = $derived(import.meta.env.MODE === 'web' && ecran.mobile
    ? ecran.colonnesPour(largeur, MARGE, ESPACE)
    : Math.max(1, Math.floor((largeur - 2 * MARGE + ESPACE) / (zoom + ESPACE))));
  const largeurCellule = $derived((largeur - 2 * MARGE - (colonnes - 1) * ESPACE) / colonnes);
  const hautCouverture = $derived(largeurCellule * 1.5);
  const hautLigne = $derived(hautCouverture + LEGENDE + ESPACE);
  const nbLignes = $derived(Math.ceil(bib.total / colonnes));
  const hautTotal = $derived(nbLignes * hautLigne + 2 * MARGE - ESPACE);

  const ligneA = $derived(Math.max(0, Math.floor((haut - MARGE) / hautLigne) - SURPLUS));
  const ligneB = $derived(Math.min(nbLignes - 1, Math.floor((haut + hauteur - MARGE) / hautLigne) + SURPLUS));
  const indices = $derived.by(() => {
    const premier = ligneA * colonnes;
    const dernier = Math.min(bib.total - 1, (ligneB + 1) * colonnes - 1);
    const liste: number[] = [];
    for (let i = premier; i <= dernier; i++) liste.push(i);
    return liste;
  });

  // `assurer` lit les pages chargées (SvelteMap) : sans `untrack`, l'effet se relancerait à chaque page
  // chargée ou évincée. Seuls la fenêtre visible et le total le déclenchent.
  $effect(() => {
    const total = bib.total;
    const a = ligneA * colonnes;
    const b = Math.min(total - 1, (ligneB + 1) * colonnes - 1);
    if (total > 0) untrack(() => bib.assurer(a, b));
  });

  // Position de défilement : une écriture par image affichée au plus (et non une par événement).
  let image = 0;
  function defiler() {
    if (image) return;
    image = requestAnimationFrame(() => {
      image = 0;
      if (zone && zone.scrollTop !== haut) haut = zone.scrollTop;
    });
  }
  $effect(() => () => { if (image) cancelAnimationFrame(image); });

  // Ctrl + molette : zoom des couvertures (écouteur non passif pour retenir le zoom de la page).
  $effect(() => {
    const z = zone;
    if (!z || !onzoom) return;
    const molette = (e: WheelEvent) => {
      if (!e.ctrlKey) return;
      e.preventDefault();
      onzoom(e.deltaY < 0 ? 10 : -10);
    };
    z.addEventListener('wheel', molette, { passive: false });
    return () => z.removeEventListener('wheel', molette);
  });

  /** Valeur du critère de tri, en libellé court sous le titre (vide pour le tri par série ou sans donnée). */
  function valeurTri(l: LivreResume): string {
    switch (bib.params.tri) {
      case 'parution': return parution(l);
      case 'note': return l.note && l.note > 0 ? `★ ${l.note}` : '';
      case 'pages': return l.pages ? `${l.pages} p.` : '';
      case 'ajout': return dateCourte(l.ajoute);
      case 'avancement': return l.avancement ? `${l.avancement} %` : '';
      case 'fichier': return l.fichier ? (l.fichier.split(/[\\/]/).pop() ?? '') : '';
      default: return '';
    }
  }

  /** Nom accessible de la cellule : titre, série, puis les états « lu » et « fichier introuvable ». */
  function nomAccessible(l: LivreResume): string {
    const serie = l.serie ? `, ${l.serie}${l.numero ? ` n° ${l.numero}` : ''}` : '';
    return `${l.titre}${serie}${l.lu ? ', lu' : ''}${l.manquant ? ', fichier introuvable' : ''}${import.meta.env.MODE === 'web' && l.sansCorrespondance ? ', sans correspondance' : ''}`;
  }

  // Nouvelle requête : retour en haut.
  $effect(() => {
    bib.version;
    if (zone) zone.scrollTop = 0;
  });

  // Rectangle de sélection tracé dans le vide (intersection calculée sur la géométrie de la grille :
  // les livres hors écran, absents du DOM, sont sélectionnés aussi).
  const rectangle = new RectangleSelection({
    sel: () => sel,
    zone: () => zone ?? null,
    piste: () => piste ?? null,
    touches: (b, px, py) =>
      touchesGrille(b, px, py, {
        total: bib.total, colonnes, marge: MARGE, largeur: largeurCellule, espace: ESPACE,
        hautCellule: hautCouverture + LEGENDE, hautLigne,
      }),
  });
  $effect(() => () => rectangle.detruire());

  function afficher(i: number) {
    if (!zone) return;
    const haute = MARGE + Math.floor(i / colonnes) * hautLigne;
    const basse = haute + hautCouverture + LEGENDE;
    if (haute < zone.scrollTop) zone.scrollTop = haute - MARGE;
    else if (basse > zone.scrollTop + hauteur) zone.scrollTop = basse - hauteur + MARGE;
  }

  function clavier(e: KeyboardEvent) {
    if (e.key === 'Enter' && sel.curseur >= 0) {
      e.preventDefault();
      onouvrir(sel.curseur);
      return;
    }
    // Ctrl+A : tous les livres de la vue (recherche comprise).
    if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === 'a') {
      e.preventDefault();
      sel.tout(bib.total);
      return;
    }
    // Touche « Menu » ou Maj+F10 : menu contextuel du livre courant.
    if ((e.key === 'ContextMenu' || (e.shiftKey && e.key === 'F10')) && sel.curseur >= 0) {
      e.preventDefault();
      const r = zone?.querySelector(`[data-index="${sel.curseur}"]`)?.getBoundingClientRect();
      sel.cliquerDroit(sel.curseur);
      onmenu(sel.curseur, r ? r.left + 20 : 100, r ? r.top + 20 : 100);
      return;
    }
    const lignesPage = Math.max(1, Math.floor(hauteur / hautLigne));
    const cible = cibleClavier(e.key, sel.curseur, bib.total, colonnes, lignesPage);
    if (cible === null) return;
    e.preventDefault();
    // Maj+flèches : étend la sélection depuis l'ancre.
    sel.deplacer(cible, modificateurs(e));
    afficher(cible);
  }

</script>

<!-- svelte-ignore a11y_interactive_supports_focus -->
<div
  class="zone"
  bind:this={zone}
  bind:clientWidth={largeur}
  bind:clientHeight={hauteur}
  onscroll={defiler}
  onkeydown={clavier}
  onpointerdown={rectangle.appui}
  role="listbox"
  tabindex="0"
  aria-label="Couvertures des livres"
  aria-activedescendant={sel.curseur >= 0 && sel.curseur >= indices[0] && sel.curseur <= indices[indices.length - 1] ? `livre-${sel.curseur}` : undefined}
  aria-multiselectable="true"
  data-testid="grille"
>
  <!-- Au moins toute la hauteur visible : le vide sous la dernière ligne fait partie de la piste. -->
  <div class="piste" bind:this={piste} style:height="{hautTotal}px" style:min-height="{hauteur}px">
    {#each indices as i (i)}
      {@const l = bib.livre(i)}
      {@const debut = l ? bib.debutGroupe(i) : false}
      {@const ligne = Math.floor(i / colonnes)}
      {@const col = i % colonnes}
      <!-- Le clavier est géré par la zone (aria-activedescendant). -->
      <!-- svelte-ignore a11y_click_events_have_key_events -->
      <div
        id="livre-{i}"
        class="cellule"
        class:selectionne={sel.contient(i)}
        class:courant={i === sel.curseur}
        data-index={i}
        style:width="{largeurCellule}px"
        style:transform="translate({MARGE + col * (largeurCellule + ESPACE)}px, {MARGE + ligne * hautLigne}px)"
        role="option"
        aria-selected={sel.contient(i)}
        aria-label={l ? nomAccessible(l) : undefined}
        tabindex="-1"
        onclick={(e) => sel.cliquer(i, modificateurs(e))}
        oncontextmenu={(e) => { e.preventDefault(); sel.cliquerDroit(i); onmenu(i, e.clientX, e.clientY); }}
        ondblclick={() => onouvrir(i)}
        onpointerdown={(e) => onappui?.(e, i)}
      >
        <div class="couverture" style:height="{hautCouverture}px">
          {#if l}
            <img src={l.urlCouverture} alt="" decoding="async" draggable="false" use:couverture={{ titre: l.serie || l.titre, numero: l.numero, sansFichier: !l.fichier }} />
            {#if l.lu}<span class="lu" title="Lu" aria-hidden="true"><Icone nom="coche" /></span>{/if}
            {#if l.manquant}<span class="manquant" title="Fichier introuvable" data-testid="badge-manquant" aria-hidden="true"><Icone nom="avertissement" /> manquant</span>{/if}
            <!-- web:debut -->{#if l.sansCorrespondance}<span class="manquant" title="Aucun dossier du serveur n'est relié à ce chemin" data-testid="badge-sans-correspondance" aria-hidden="true"><Icone nom="avertissement" /> non relié</span>{/if}<!-- web:fin -->
            {#if debut}
              <!-- En-tête du groupe : clic = toute la série (ou tout l'éditeur) ; on peut la glisser aussitôt. -->
              <!-- svelte-ignore a11y_no_static_element_interactions -->
              <span class="groupe" title="{bib.nomGroupe(l)} — cliquer pour sélectionner tout le groupe (Ctrl : l'ajouter)" data-groupe={i}
                onpointerdown={(e) => { if (e.button !== 0) return; e.stopPropagation(); ongroupe?.(i, modificateurs(e)); onappui?.(e, i, true); }}
                onclick={(e) => e.stopPropagation()}>{bib.nomGroupe(l)}</span>
            {/if}
          {/if}
        </div>
        <div class="legende">
          {#if l}
            <div class="titre" title={l.titre}>{l.titre}</div>
            {@const valeur = valeurTri(l)}
            <div class="sous">{l.serie ?? '—'}{l.numero ? ` · n° ${l.numero}` : ''}{#if valeur}{' '}<span class="valeur-tri" data-testid="valeur-tri">· {valeur}</span>{/if}</div>
            <!-- web:debut -->{#if ecran.telephone}<div class="sous numero-seul">{l.numero ? `n° ${l.numero}` : l.titre}</div>{/if}<!-- web:fin -->
          {:else}
            <div class="squelette"></div>
          {/if}
        </div>
      </div>
    {/each}
    {#if rectangle.boite}
      {@const b = rectangle.boite}
      <div class="rectangle" data-testid="rectangle-selection" style:left="{b.x1}px" style:top="{b.y1}px"
        style:width="{b.x2 - b.x1}px" style:height="{b.y2 - b.y1}px"></div>
    {/if}
  </div>
</div>

<style>
  .zone { position: relative; overflow-y: auto; overflow-x: hidden; flex: 1; min-height: 0; outline: none; }
  .zone:focus-visible { box-shadow: inset 0 0 0 2px var(--cr-accent); }
  .piste { position: relative; width: 100%; }
  /* Rectangle de sélection, aux couleurs du thème. */
  .rectangle {
    position: absolute; z-index: 3; pointer-events: none; border: 1px solid var(--cr-rectangle-bordure);
    background: var(--cr-rectangle-fond); border-radius: 2px;
  }
  .cellule {
    position: absolute; top: 0; left: 0; cursor: pointer; user-select: none;
    border-radius: var(--cr-rayon); padding: 0; contain: layout paint;
  }
  .couverture {
    position: relative; overflow: hidden; background: var(--cr-fond-survol);
    border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); box-shadow: var(--cr-ombre);
  }
  .couverture img { width: 100%; height: 100%; object-fit: cover; display: block; }
  .legende { height: 46px; padding: 4px 2px 0; overflow: hidden; }
  .titre { font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .sous { color: var(--cr-texte-discret); font-size: 12px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .valeur-tri { font-variant-numeric: tabular-nums; }
  .squelette { height: 12px; width: 70%; margin-top: 4px; background: var(--cr-fond-survol); border-radius: var(--cr-rayon); }
  .cellule:hover .couverture { border-color: var(--cr-accent); }
  .cellule.selectionne .couverture { outline: 3px solid var(--cr-accent); outline-offset: 1px; border-color: var(--cr-accent); }
  .cellule.selectionne .titre { color: var(--app-accent-lisible); }
  .cellule.courant:not(.selectionne) .couverture { outline: 2px dashed var(--cr-accent); outline-offset: 1px; }
  .lu {
    position: absolute; right: 6px; bottom: 6px; width: 20px; height: 20px; border-radius: 50%;
    background: var(--cr-accent); color: var(--cr-accent-texte); font-size: 12px; line-height: 20px; text-align: center;
  }
  .lu:has(~ .manquant) { bottom: 28px; }
  .manquant {
    position: absolute; left: 0; right: 0; bottom: 0; padding: 2px 6px; text-align: center; font-size: 11px; font-weight: 600;
    background: color-mix(in srgb, var(--cr-erreur) 88%, black); color: #fff;
  }
  .groupe {
    position: absolute; left: 6px; top: 6px; max-width: calc(100% - 12px); padding: 1px 7px;
    border-radius: var(--cr-rayon); background: var(--cr-accent); color: var(--cr-accent-texte);
    font-size: 11px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; cursor: pointer;
  }
  .groupe:hover { filter: brightness(1.15); }
  /* Contraste élevé de Windows (forced-colors) : la sélection et les états ne reposent plus sur les
     couleurs du thème (remplacées par le système) mais sur les couleurs système Highlight / CanvasText. */
  @media (forced-colors: active) {
    .cellule.selectionne .couverture { outline: 3px solid Highlight; }
    .cellule.selectionne .titre { background: Highlight; color: HighlightText; }
    .cellule.courant:not(.selectionne) .couverture { outline: 2px dashed CanvasText; }
    .zone:focus-visible { outline: 2px solid Highlight; outline-offset: -2px; }
  }
</style>
