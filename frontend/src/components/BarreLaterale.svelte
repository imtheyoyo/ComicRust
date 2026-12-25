<script lang="ts">
  import Icone from './Icone.svelte';
  import type { ModeBiblio } from '../lib/api';
  import type { EtatListes } from '../lib/listes.svelte';
  import { manquants } from '../lib/manquants.svelte';
  import { jauges } from '../lib/jauges.svelte';
  import Jauges from './Jauges.svelte';
  import type { NomIcone } from './Icone.svelte';
  import PanneauListes from './PanneauListes.svelte';
  import { capacites, MODE_WEB } from '../lib/web/cible';
  import { etatWeb } from '../lib/web/etat.svelte';
  // web:debut
  import { baseCompte } from '../lib/web/baseCompte.svelte';
  import IndicateurEcriture from './web/IndicateurEcriture.svelte';
  // web:fin

  /** Version web : ferme la session puis revient à l'écran de connexion. */
  const deconnecter = () => {
    if (import.meta.env.MODE === 'web') void import('../lib/web/http').then((h) => h.deconnecter());
  };

  export type Section = 'bibliotheque' | 'listes';

  interface Props {
    section: Section;
    nbLivres: number;
    mode: ModeBiblio;
    onsection: (s: Section) => void;
    ondossiers: () => void;
    onreglages: () => void;
    /** Étape 5 : listes ComicRack (arbre sous la navigation). */
    listes: EtatListes;
    /** Liste choisie dans l'arbre (null : plus de liste affichée). */
    onliste: (id: string | null) => void;
    /** Largeur en px (réglable, mémorisée). */
    largeur?: number;
    /** Panneau des listes affiché (lot L7) ; masqué, la barre se réduit à une colonne de boutons. */
    listesVisibles?: boolean;
    /** Afficher / masquer le panneau des listes (bouton ; raccourci Ctrl+Maj+L géré par l'application). */
    onbasculerlistes?: () => void;
    /** Ouvre « À propos / Aide » (F1). */
    onaide?: () => void;
  }
  let {
    section, nbLivres, mode, onsection, ondossiers, onreglages, listes, onliste, largeur = 250,
    listesVisibles = true, onbasculerlistes, onaide,
  }: Props = $props();

  // « Listes » n'est plus une entrée : l'arbre des listes occupe le milieu du panneau.
  const entrees: Array<{ id: Section; titre: string; icone: NomIcone }> = [
    { id: 'bibliotheque', titre: 'Bibliothèque', icone: 'bibliotheque' },
  ];
</script>

{#if !listesVisibles}
  <!-- Panneau des listes masqué : colonne étroite, les fonctions restent accessibles. -->
  <nav class="laterale rail" aria-label="Navigation principale" data-testid="barre-reduite">
    <button class="entree" class:actif={section === 'bibliotheque' && !manquants.affiche} aria-current={section === 'bibliotheque' ? 'page' : undefined} onclick={() => onsection('bibliotheque')}
      title="Bibliothèque ({nbLivres.toLocaleString('fr-FR')} livres)" aria-label="Bibliothèque"><span class="glyphe"><Icone nom="bibliotheque" taille={18} /></span></button>
    <button class="entree" onclick={() => onbasculerlistes?.()} title="Afficher les listes (Ctrl+Maj+L)" aria-label="Afficher les listes" data-testid="afficher-listes"><span class="glyphe"><Icone nom="dossier-ouvert" taille={18} /></span></button>
    <div class="bas">
      <!-- web:debut --><IndicateurEcriture court />{#if baseCompte.analyse}<!-- web:fin -->
      <button class="entree" onclick={ondossiers} title="Dossiers surveillés" aria-label="Dossiers surveillés"><span class="glyphe"><Icone nom="dossier" taille={18} /></span></button>
      <!-- web:debut -->{/if}<!-- web:fin -->
      <button class="entree" onclick={onreglages} title="Réglages" aria-label="Réglages"><span class="glyphe"><Icone nom="reglages" taille={18} /></span></button>
      <button class="entree" onclick={() => onaide?.()} title="Aide et à propos (F1)" aria-label="Aide et à propos"><span class="glyphe"><Icone nom="info" taille={18} /></span></button>
      {#if MODE_WEB}
        <button class="entree" onclick={() => (etatWeb.compte = true)} title="Compte « {capacites()?.utilisateur.identifiant} »" aria-label="Compte"><span class="glyphe"><Icone nom="modifier" taille={18} /></span></button>
        <button class="entree" onclick={deconnecter} title="Se déconnecter" aria-label="Se déconnecter"><span class="glyphe"><Icone nom="fleche-gauche" taille={18} /></span></button>
      {/if}
    </div>
  </nav>
{:else}
<nav class="laterale" aria-label="Navigation principale" style:width="{largeur}px">
  <div class="marque">ComicRust</div>
  <ul>
    {#each entrees as e (e.id)}
      <li>
        <button class="entree" class:actif={section === e.id && !(e.id === 'bibliotheque' && manquants.affiche)} aria-current={section === e.id ? 'page' : undefined} onclick={() => onsection(e.id)}>
          <span class="glyphe"><Icone nom={e.icone} taille={18} /></span>
          <span class="nom">{e.titre}</span>
          {#if e.id === 'bibliotheque'}
            {#if jauges.racine}<Jauges jauge={jauges.racine} />{:else}<span class="compte">{nbLivres.toLocaleString('fr-FR')}</span>{/if}
          {/if}
        </button>
      </li>
    {/each}
  </ul>
  <PanneauListes {listes} onafficher={onliste} />
  <div class="bas">
    <button class="entree" onclick={() => onbasculerlistes?.()} title="Masquer le panneau des listes (Ctrl+Maj+L)" data-testid="masquer-listes"><span class="glyphe"><Icone nom="dossier-ouvert" taille={18} /></span><span class="nom">Masquer les listes</span></button>
    <!-- web:debut -->{#if baseCompte.analyse}<!-- web:fin -->
    <button class="entree" onclick={ondossiers}><span class="glyphe"><Icone nom="dossier" taille={18} /></span><span class="nom">Dossiers surveillés</span></button>
    <!-- web:debut -->{/if}<!-- web:fin -->
    <button class="entree" onclick={onreglages}><span class="glyphe"><Icone nom="reglages" taille={18} /></span><span class="nom">Réglages</span></button>
    <button class="entree" onclick={() => onaide?.()} title="Version, PDFium, raccourcis, diagnostic (F1)" data-testid="ouvrir-apropos"><span class="glyphe"><Icone nom="info" taille={18} /></span><span class="nom">Aide et à propos</span></button>
    {#if MODE_WEB}
      <button class="entree" onclick={() => (etatWeb.compte = true)} title="Mot de passe, jetons MCP, comptes" data-testid="ouvrir-compte"><span class="glyphe"><Icone nom="modifier" taille={18} /></span><span class="nom">Compte « {capacites()?.utilisateur.identifiant} »</span></button>
      <button class="entree" onclick={deconnecter} data-testid="deconnexion"><span class="glyphe"><Icone nom="fleche-gauche" taille={18} /></span><span class="nom">Se déconnecter</span></button>
    {/if}
    <!-- web:debut -->
    {#if baseCompte.commune}
      <div class="mode" title={baseCompte.refus ?? baseCompte.refusListes} data-testid="mode-commune">{#if baseCompte.refus}<Icone nom="cadenas" />{/if} Bibliothèque commune{baseCompte.refus ? ', lecture seule' : ''}</div>
      {#if baseCompte.ecritComicrack}<div class="mode"><IndicateurEcriture /></div>{/if}
    {:else}
    <!-- web:fin -->
    <div class="mode" title="Mode de la bibliothèque">{mode === 'comicrack' ? 'Lié à ComicRack' : 'Autonome'}</div>
    <!-- web:debut -->{/if}<!-- web:fin -->
  </div>
</nav>
{/if}

<style>
  .laterale {
    width: 250px; flex: none; min-height: 0; display: flex; flex-direction: column; padding: 12px 8px;
    background: var(--cr-fond-panneau); border-right: 1px solid var(--cr-bordure);
  }
  .laterale.rail { width: 48px; padding: 12px 4px; align-items: stretch; }
  .rail .entree { justify-content: center; padding: 8px 0; }
  .marque { font-size: 18px; font-weight: 700; padding: 4px 10px 14px; color: var(--cr-accent); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 2px; }
  .bas { margin-top: 8px; display: grid; gap: 2px; border-top: 1px solid var(--cr-bordure); padding-top: 6px; }
  .entree {
    width: 100%; display: flex; align-items: center; gap: 10px; text-align: left; padding: 8px 10px;
    background: none; border: 0; border-radius: var(--cr-rayon);
  }
  .entree.actif { background: var(--cr-accent); color: var(--cr-accent-texte); }
  .entree.actif:hover:not(:disabled) { background: var(--cr-accent); }
  .glyphe { width: 18px; display: inline-flex; justify-content: center; }
  .nom { flex: 1; }
  .compte { font-size: 12px; opacity: 0.8; font-variant-numeric: tabular-nums; }
  .mode { padding: 8px 10px 0; color: var(--cr-texte-discret); font-size: 12px; }
  /* Contraste élevé de Windows (forced-colors) : la sélection et les états ne reposent plus sur les
     couleurs du thème (remplacées par le système) mais sur les couleurs système Highlight / CanvasText. */
  @media (forced-colors: active) {
    .entree.actif, .entree.actif:hover:not(:disabled) { background: Highlight; color: HighlightText; }
  }
</style>
