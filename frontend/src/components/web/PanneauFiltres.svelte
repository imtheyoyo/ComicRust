<script lang="ts" module>
  import type { ClefTri, FiltreLecture, Groupe } from '../../lib/api';

  /** État et actions de `VueBibliotheque` montrés par le panneau. */
  export interface ReglagesVue {
    filtre: FiltreLecture | undefined;
    filtres: Array<{ id: FiltreLecture | undefined; titre: string }>;
    onfiltre: (f: FiltreLecture | undefined) => void;
    tri: ClefTri;
    tris: Array<{ id: ClefTri; titre: string }>;
    croissant: boolean;
    ontri: (t: ClefTri) => void;
    onsens: () => void;
    groupe: Groupe;
    groupes: Array<{ id: Groupe; titre: string }>;
    ongroupe: (g: Groupe) => void;
    empiler: boolean;
    onempiler: (v: boolean) => void;
    vue: 'grille' | 'tableau';
    onvue: (v: 'grille' | 'tableau') => void;
  }
</script>

<script lang="ts">
  import Icone from '../Icone.svelte';
  import { modale } from '../../lib/modale';
  import { COLONNES, ecran, type Colonnes } from '../../lib/web/ecran.svelte';

  interface Props {
    reglages: ReglagesVue;
    onfermer: () => void;
  }
  let { reglages: r, onfermer }: Props = $props();
  const TAILLES: Record<Colonnes, string> = { 2: 'Grandes', 3: 'Moyennes', 4: 'Petites', 5: 'Très petites' };
  const grille = $derived(ecran.telephone || r.vue === 'grille');
</script>

<dialog class="feuille" use:modale={{ ouvrirAuMontage: true, fermer: onfermer }} aria-labelledby="titre-filtres" data-testid="panneau-filtres"
  onclick={(e) => { if (e.target === e.currentTarget) onfermer(); }}>
  <h2 id="titre-filtres">Filtres et tri</h2>

  <div class="bloc" role="group" aria-labelledby="titre-lecture">
    <h3 id="titre-lecture">Lecture</h3>
    <div class="choix">
      {#each r.filtres as f (f.titre)}
        <button type="button" class:actif={r.filtre === f.id} aria-pressed={r.filtre === f.id} onclick={() => r.onfiltre(f.id)}>{f.titre}</button>
      {/each}
    </div>
  </div>

  <div class="bloc">
    <label for="tri-mobile">Trier par</label>
    <div class="ligne">
      <select id="tri-mobile" value={r.tri} onchange={(e) => r.ontri(e.currentTarget.value as ClefTri)} data-testid="tri-mobile">
        {#each r.tris as t (t.id)}<option value={t.id}>{t.titre}</option>{/each}
      </select>
      <button type="button" class="sens" onclick={r.onsens} aria-label={r.croissant ? 'Ordre croissant, passer en décroissant' : 'Ordre décroissant, passer en croissant'}>
        <Icone nom={r.croissant ? 'haut' : 'bas'} /> {r.croissant ? 'Croissant' : 'Décroissant'}</button>
    </div>
  </div>

  <div class="bloc">
    <label for="groupe-mobile">Grouper</label>
    <select id="groupe-mobile" value={r.groupe} onchange={(e) => r.ongroupe(e.currentTarget.value as Groupe)} data-testid="groupe-mobile">
      {#each r.groupes as g (g.id)}<option value={g.id}>{g.titre}</option>{/each}
    </select>
  </div>

  {#if !ecran.telephone}
    <div class="bloc" role="group" aria-labelledby="titre-vue">
      <h3 id="titre-vue">Affichage</h3>
      <div class="choix">
        <button type="button" class:actif={r.vue === 'grille'} aria-pressed={r.vue === 'grille'} onclick={() => r.onvue('grille')}><Icone nom="grille" /> Grille</button>
        <button type="button" class:actif={r.vue === 'tableau'} aria-pressed={r.vue === 'tableau'} onclick={() => r.onvue('tableau')}><Icone nom="tableau" /> Tableau</button>
      </div>
    </div>
  {/if}
  {#if grille}
    <label class="case"><input type="checkbox" checked={r.empiler} onchange={(e) => r.onempiler(e.currentTarget.checked)} data-testid="empiler-mobile" /> Empiler par série</label>
    {#if ecran.telephone}
      <div class="bloc" role="group" aria-labelledby="titre-colonnes">
        <h3 id="titre-colonnes">{ecran.portrait ? 'Colonnes' : 'Couvertures'}</h3>
        <div class="choix">
          {#each COLONNES as n (n)}
            <button type="button" class="nombre" class:actif={ecran.colonnes === n} aria-pressed={ecran.colonnes === n} aria-label={ecran.portrait ? `${n} colonnes` : undefined}
              onclick={() => ecran.choisirColonnes(n)} data-testid="colonnes-{n}">{ecran.portrait ? n : TAILLES[n]}</button>
          {/each}
        </div>
        {#if ecran.colonnes === 5}<p class="aide" role="status">Le titre est masqué : touchez une couverture pour ouvrir sa fiche.</p>{/if}
      </div>
    {:else}
      <label class="bloc">Taille des couvertures
        <input type="range" min="120" max="260" step="10" value={ecran.taille} oninput={(e) => ecran.choisirTaille(Number(e.currentTarget.value))} />
      </label>
    {/if}
  {/if}

  <button type="button" class="primaire" onclick={onfermer} data-testid="fermer-filtres">Voir les livres</button>
</dialog>

<style>
  .bloc { display: grid; gap: 6px; margin-bottom: 14px; }
  h3, .bloc > label { margin: 0; font-size: 13px; font-weight: 600; color: var(--cr-texte-discret); }
  .choix { display: flex; flex-wrap: wrap; gap: 8px; }
  .choix button { flex: 1 1 28%; }
  .choix .nombre { flex: 1 1 20%; padding: 4px 6px; }
  .choix .actif { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
  .ligne { display: flex; gap: 8px; }
  .aide { margin: 0; font-size: 12.5px; color: var(--cr-texte-discret); }
  select { flex: 1; min-width: 0; width: 100%; }
  .sens { flex: none; white-space: nowrap; }
  .case { display: flex; align-items: center; gap: 10px; min-height: 44px; margin-bottom: 8px; }
  input[type='range'] { width: 100%; min-height: 44px; }
  .primaire { width: 100%; }
  @media (forced-colors: active) {
    .choix .actif { background: Highlight; color: HighlightText; border-color: Highlight; }
  }
</style>
