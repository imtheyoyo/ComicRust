<script lang="ts">
  // Menu « Plus ▾ » de la barre d'outils : les actions rares (ouvrir un fichier, fichiers récents,
  // scan des dossiers, relecture de la bibliothèque), pour alléger la rangée principale. Les fichiers
  // récents (les 15 derniers ouverts : bibliothèque, lecteur, fichier passé en argument ou déposé) sont
  // un sous-menu ; la liste est tenue par le backend (lib/recents.svelte.ts) et chaque entrée est
  // vérifiée à l'ouverture du menu : un fichier absent est grisé. Le menu « Scripts » reste, lui, sur
  // la barre (sous-menus multi-niveaux, accessible en un clic).
  import Icone from './Icone.svelte';
  import { onMount } from 'svelte';
  import { recents } from '../lib/recents.svelte';
  import MenuContextuel, { type EntreeMenu } from './MenuContextuel.svelte';

  interface Props {
    /** « Ouvrir un fichier… » : demande le chemin d'un fichier hors bibliothèque. */
    onouvrirfichier: () => void;
    /** Lire ce fichier (ou dossier d'images) dans le lecteur. */
    onouvrirrecent: (chemin: string) => void | Promise<void>;
    /** « Lancer le scan des dossiers » (absent en mode ComicRack : pas de dossiers surveillés). */
    onscan?: () => void;
    scanEnCours?: boolean;
    /** « Relire » toute la bibliothèque depuis sa source. */
    onrelire: () => void;
  }
  let { onouvrirfichier, onouvrirrecent, onscan, scanEnCours = false, onrelire }: Props = $props();

  let position = $state<{ x: number; y: number } | null>(null);
  let bouton = $state<HTMLButtonElement>();

  onMount(() => void recents.recharger());

  /** Le menu se ferme dès le `pointerdown` ailleurs (donc aussi sur ce bouton) : le clic qui suit
   *  ne doit pas le rouvrir, sinon le bouton ne servirait jamais à le refermer. */
  let etaitOuvert = false;
  const fermer = () => (position = null);

  function ouvrirMenu() {
    if (etaitOuvert) {
      etaitOuvert = false;
      return;
    }
    if (position) return;
    const r = bouton!.getBoundingClientRect();
    position = { x: r.left, y: r.bottom + 2 };
    void recents.recharger(); // l'existence des fichiers est revérifiée à chaque ouverture
  }

  const PREFIXE = 'r:';
  const entrees = $derived.by((): EntreeMenu[] => {
    const sousRecents: EntreeMenu[] = recents.liste.length === 0
      ? [{ id: 'recents-aucun', libelle: 'Aucun fichier récent', desactive: true }]
      : [
          ...recents.liste.map((r) => ({
            id: PREFIXE + r.chemin,
            libelle: r.existe ? r.nom : `${r.nom} (absent)`,
            desactive: !r.existe,
            aide: r.existe ? r.chemin : `Fichier introuvable : ${r.chemin}`,
          })),
          { id: 'recents-vider', libelle: 'Vider la liste', separe: true },
        ];
    return [
      { id: 'ouvrir-fichier', icone: 'dossier-ouvert' as const, libelle: 'Ouvrir un fichier…', raccourci: 'Ctrl+O', aide: "Lire un fichier qui n'est pas dans la bibliothèque" },
      { id: 'recents', icone: 'horloge' as const, libelle: 'Récents', aide: 'Derniers fichiers ouverts (15 au plus)', sousMenu: sousRecents },
      ...(onscan
        ? [{ id: 'lancer-scan', icone: 'recherche' as const, libelle: 'Lancer le scan des dossiers', separe: true, desactive: scanEnCours,
            aide: scanEnCours ? 'Un scan est déjà en cours' : 'Analyser les dossiers surveillés : ajoute les nouveaux livres et signale les manquants' }]
        : []),
      { id: 'relire', icone: 'relire' as const, libelle: 'Relire la bibliothèque', separe: !onscan, aide: 'Relire toute la bibliothèque depuis sa source' },
    ];
  });

  function choisir(id: string) {
    if (id === 'ouvrir-fichier') onouvrirfichier();
    else if (id === 'lancer-scan') onscan?.();
    else if (id === 'relire') onrelire();
    else if (id === 'recents-vider') void recents.vider();
    else if (id.startsWith(PREFIXE)) void onouvrirrecent(id.slice(PREFIXE.length));
  }
</script>

<button
  bind:this={bouton}
  onpointerdown={() => (etaitOuvert = !!position)}
  onclick={ouvrirMenu}
  aria-haspopup="menu"
  aria-expanded={!!position}
  title="Ouvrir un fichier, fichiers récents, scan des dossiers, relecture de la bibliothèque"
  data-testid="menu-plus"
>Plus <Icone nom="chevron-bas" /></button>

{#if position}
  <MenuContextuel x={position.x} y={position.y} {entrees} onchoix={choisir} onfermer={fermer} />
{/if}
