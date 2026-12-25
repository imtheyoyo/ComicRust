<script lang="ts" module>
  // Jeu d'icônes de l'interface (tauri-v1.0.16) : des tracés SVG dessinés ici, en `currentColor`, pour
  // remplacer les emojis et symboles Unicode (rendus différemment d'un poste à l'autre, insensibles
  // au thème). Chaque icône suit donc la couleur du texte qui l'entoure.
  export type NomIcone =
    | 'bibliotheque' | 'dossier' | 'dossier-ouvert' | 'fichier' | 'recherche' | 'reglages'
    | 'grille' | 'tableau' | 'menu' | 'fermer' | 'plein-ecran' | 'info' | 'plus' | 'moins'
    | 'haut' | 'bas' | 'modifier' | 'corbeille' | 'copier' | 'dupliquer' | 'script' | 'relire'
    | 'livre-ouvert' | 'avertissement' | 'etoile' | 'etoile-vide' | 'coche'
    | 'chevron-gauche' | 'chevron-droit' | 'chevron-haut' | 'chevron-bas'
    | 'triangle-haut' | 'triangle-bas' | 'cadenas' | 'arret' | 'annuler'
    | 'debut' | 'fin' | 'fleche-gauche' | 'page' | 'double-page' | 'defilement'
    | 'oeil' | 'oeil-barre' | 'horloge' | 'interdit'
    | 'points' | 'reglettes' | 'telecharger'; // version web seulement

  interface Dessin {
    /** Tracés (attribut `d`), dans un repère 24 × 24. */
    d: string[];
    /** Icône pleine (remplie avec la couleur courante) plutôt que filaire. */
    plein?: boolean;
  }

  const DESSINS = {
    bibliotheque: { d: ['M4 4h3.5v16H4z', 'M9.5 4H13v16H9.5z', 'M15 5.6l3.3-.9 3.3 14.7-3.3.9z'] },
    dossier: { d: ['M3 7a2 2 0 0 1 2-2h4l2 2h8a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z'] },
    'dossier-ouvert': { d: [
      'M3 18V6a2 2 0 0 1 2-2h4l2 2h6a2 2 0 0 1 2 2v2',
      'M3 18l2.4-7.6A2 2 0 0 1 7.3 9h13.9a1 1 0 0 1 .96 1.3L19.8 17.6A2 2 0 0 1 17.9 19H5a2 2 0 0 1-2-1z'] },
    fichier: { d: ['M6 3h8l5 5v11a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2z', 'M14 3v5h5', 'M8 13h8', 'M8 17h5'] },
    recherche: { d: ['M11 4.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13z', 'M16 16l5 5'] },
    reglages: { d: [
      'M12 9.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5z', 'M12 5.5a6.5 6.5 0 1 0 0 13a6.5 6.5 0 1 0 0-13z',
      'M18.5 12h3', 'M2.5 12h3', 'M12 2.5v3', 'M12 18.5v3',
      'M16.6 7.4l2.1-2.1', 'M5.3 18.7l2.1-2.1', 'M7.4 7.4L5.3 5.3', 'M18.7 18.7l-2.1-2.1'] },
    grille: { d: ['M4 4h6v6H4z', 'M14 4h6v6h-6z', 'M4 14h6v6H4z', 'M14 14h6v6h-6z'] },
    tableau: { d: ['M4 5h16v14H4z', 'M4 10h16', 'M4 15h16', 'M10 5v14'] },
    menu: { d: ['M4 6.5h16', 'M4 12h16', 'M4 17.5h16'] },
    fermer: { d: ['M6 6l12 12', 'M18 6L6 18'] },
    'plein-ecran': { d: ['M4 9V4h5', 'M20 9V4h-5', 'M4 15v5h5', 'M20 15v5h-5'] },
    info: { d: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z', 'M12 11v5.5', 'M12 7.6v.01'] },
    plus: { d: ['M12 5v14', 'M5 12h14'] },
    moins: { d: ['M5 12h14'] },
    haut: { d: ['M12 19V5', 'M6 11l6-6 6 6'] },
    bas: { d: ['M12 5v14', 'M6 13l6 6 6-6'] },
    modifier: { d: ['M4 20l1-4L16.5 4.5a2.1 2.1 0 0 1 3 3L8 19z', 'M14.5 6.5l3 3'] },
    corbeille: { d: ['M4 7h16', 'M9 7V4h6v3', 'M6 7l1 13h10l1-13', 'M10 11v5', 'M14 11v5'] },
    copier: { d: ['M9 3h6v4H9z', 'M9 5H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7a2 2 0 0 0-2-2h-3'] },
    dupliquer: { d: ['M9 9h11v11H9z', 'M15 9V4H4v11h5'] },
    script: { d: ['M18 17V5a2 2 0 0 0-2-2H8a2 2 0 0 0-2 2v14a2 2 0 0 0 4 0v-2h11v2a2 2 0 0 1-2 2H8', 'M10 8h5', 'M10 12h5'] },
    relire: { d: ['M20 12a8 8 0 1 1-2.5-5.8', 'M20 4v5h-5'] },
    'livre-ouvert': { d: ['M12 6c-2-1.5-5-2-8-2v14c3 0 6 .5 8 2 2-1.5 5-2 8-2V4c-3 0-6 .5-8 2z', 'M12 6v14'] },
    avertissement: { d: ['M12 4l9.5 16.5h-19z', 'M12 10v4.5', 'M12 17.5v.01'] },
    etoile: { plein: true, d: ['M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1-5.4-3-5.4 3 1-6.1L3.2 9.5l6.1-.9z'] },
    'etoile-vide': { d: ['M12 3l2.7 5.6 6.1.9-4.4 4.3 1 6.1-5.4-3-5.4 3 1-6.1L3.2 9.5l6.1-.9z'] },
    coche: { d: ['M5 12.5l4.5 4.5L19 7.5'] },
    'chevron-gauche': { d: ['M15 5l-7 7 7 7'] },
    'chevron-droit': { d: ['M9 5l7 7-7 7'] },
    'chevron-haut': { d: ['M5 15l7-7 7 7'] },
    'chevron-bas': { d: ['M5 9l7 7 7-7'] },
    'triangle-haut': { plein: true, d: ['M6.5 15.5L12 8.5l5.5 7z'] },
    'triangle-bas': { plein: true, d: ['M6.5 8.5L12 15.5l5.5-7z'] },
    cadenas: { d: ['M6 11h12v9H6z', 'M8.5 11V8a3.5 3.5 0 0 1 7 0v3'] },
    arret: { plein: true, d: ['M6.5 6.5h11v11h-11z'] },
    annuler: { d: ['M4 12a8 8 0 1 0 2.5-5.8', 'M4 4v5h5'] },
    debut: { d: ['M5 5v14', 'M19 12H9', 'M13 8l-4 4 4 4'] },
    fin: { d: ['M19 5v14', 'M5 12h10', 'M11 8l4 4-4 4'] },
    'fleche-gauche': { d: ['M20 12H5', 'M11 6l-6 6 6 6'] },
    page: { d: ['M8 4h8a1 1 0 0 1 1 1v14a1 1 0 0 1-1 1H8a1 1 0 0 1-1-1V5a1 1 0 0 1 1-1z'] },
    'double-page': { d: ['M3 6h8v12H3z', 'M13 6h8v12h-8z'] },
    defilement: { d: ['M12 3v18', 'M8 7l4-4 4 4', 'M8 17l4 4 4-4'] },
    oeil: { d: ['M2 12s3.7-6.5 10-6.5S22 12 22 12s-3.7 6.5-10 6.5S2 12 2 12z', 'M12 9.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5z'] },
    'oeil-barre': { d: ['M2 12s3.7-6.5 10-6.5S22 12 22 12s-3.7 6.5-10 6.5S2 12 2 12z', 'M12 9.5a2.5 2.5 0 1 0 0 5a2.5 2.5 0 1 0 0-5z', 'M4 4l16 16'] },
    horloge: { d: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z', 'M12 7v5l3 2'] },
    interdit: { d: ['M12 3a9 9 0 1 0 0 18a9 9 0 1 0 0-18z', 'M5.6 5.6l12.8 12.8'] },
    // web:debut
    points: { d: ['M12 5v.01', 'M12 12v.01', 'M12 19v.01'] },
    telecharger: { d: ['M12 4v11', 'M7 10.5l5 5 5-5', 'M4.5 20h15'] },
    reglettes: { d: ['M4 7h9', 'M19 7h1', 'M16 4.5v5', 'M4 17h1', 'M11 17h9', 'M8 14.5v5'] },
    // web:fin
  };
</script>

<script lang="ts">
  interface Props {
    nom: NomIcone;
    /** Taille (côté du carré) : nombre de pixels ou longueur CSS. Défaut : `1em`, donc celle du texte. */
    taille?: number | string;
    /** Titre accessible : sans lui, l'icône est décorative (`aria-hidden`), le texte voisin la nomme. */
    titre?: string;
  }
  let { nom, taille = '1em', titre }: Props = $props();

  const dessin = $derived((DESSINS as Record<NomIcone, Dessin>)[nom]);
  const cote = $derived(typeof taille === 'number' ? `${taille}px` : taille);
</script>

<svg class="icone" data-icone={nom} viewBox="0 0 24 24" width={cote} height={cote}
  fill={dessin.plein ? 'currentColor' : 'none'} stroke="currentColor" stroke-width="1.9"
  stroke-linecap="round" stroke-linejoin="round"
  role={titre ? 'img' : undefined} aria-hidden={titre ? undefined : 'true'} focusable="false">
  {#if titre}<title>{titre}</title>{/if}
  {#each dessin.d as d (d)}<path {d} />{/each}
</svg>

<style>
  .icone { display: inline-block; vertical-align: -0.125em; flex: none; }
</style>
