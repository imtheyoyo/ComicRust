<script lang="ts">
  // Fiche d'un livre : plein écran sur téléphone, panneau à droite sur tablette. Même contenu que le
  // panneau de détails de l'ordinateur, avec le menu du clic droit.
  import { type ComponentProps } from 'svelte';
  import Icone from '../Icone.svelte';
  import MenuContextuel, { type EntreeMenu } from '../MenuContextuel.svelte';
  import PanneauDetails from '../PanneauDetails.svelte';
  import { modale } from '../../lib/modale';

  interface Props {
    details: ComponentProps<typeof PanneauDetails>;
    entrees: EntreeMenu[];
    /** Appelé juste avant l'ouverture du menu (données des entrées à jour). */
    onmenu: () => void;
    onchoix: (id: string) => void;
    onfermer: () => void;
  }
  let { details, entrees, onmenu, onchoix, onfermer }: Props = $props();

  let menu = $state<{ x: number; y: number } | null>(null);
  function ouvrirMenu(e: MouseEvent & { currentTarget: HTMLElement }) {
    const r = e.currentTarget.getBoundingClientRect();
    onmenu();
    menu = { x: r.left, y: r.bottom + 2 };
  }
  function choisir(id: string) {
    // La fiche passe au-dessus des messages et du lecteur : elle ne reste que sous une autre fenêtre.
    if (id !== 'infos') onfermer();
    onchoix(id);
  }
</script>

<dialog class="fiche" use:modale={{ ouvrirAuMontage: true, fermer: onfermer }} aria-label="Fiche du livre" data-testid="fiche-mobile"
  onclick={(e) => { if (e.target === e.currentTarget) onfermer(); }}>
  <header>
    <button type="button" class="icone" onclick={onfermer} aria-label="Fermer la fiche" data-testid="fermer-fiche"><Icone nom="fleche-gauche" taille={20} /></button>
    <strong>{details.livre?.serie || details.livre?.titre || 'Fiche'}{details.livre?.numero ? ` n° ${details.livre.numero}` : ''}</strong>
    <button type="button" class="icone" onclick={ouvrirMenu} aria-haspopup="menu" aria-label="Actions sur le livre" data-testid="actions-fiche"><Icone nom="points" taille={20} /></button>
  </header>
  <PanneauDetails {...details} />
  {#if menu}
    <MenuContextuel x={menu.x} y={menu.y} {entrees} onchoix={choisir} onfermer={() => (menu = null)} />
  {/if}
</dialog>

<style>
  header { flex: none; display: flex; align-items: center; gap: 8px; padding: 6px 8px; border-bottom: 1px solid var(--cr-bordure); }
  strong { flex: 1; min-width: 0; text-align: center; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .icone { flex: none; width: 44px; padding: 0; display: grid; place-items: center; }
</style>
