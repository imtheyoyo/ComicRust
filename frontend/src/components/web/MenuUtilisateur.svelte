<script lang="ts">
  // Bouton et menu du compte des dispositions « étagères » (avec le nom) et « tableau dense » (rond seul) :
  // tout ce que la disposition classique range au bas de la colonne de gauche.
  import Icone from '../Icone.svelte';
  import MenuContextuel, { type EntreeMenu } from '../MenuContextuel.svelte';
  import { scripts } from '../../lib/scripts.svelte';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { capacites, scriptsActifs } from '../../lib/web/cible';
  import { DISPOSITIONS, disposition, type Disposition } from '../../lib/web/disposition.svelte';
  import { etatWeb } from '../../lib/web/etat.svelte';
  import { fenetres } from '../../lib/web/fenetres.svelte';
  import { deconnecter } from '../../lib/web/http';

  interface Props {
    /** Nom affiché à côté du rond. */
    avecNom?: boolean;
    ondossiers: () => void;
    onreglages: () => void;
    onaide: () => void;
  }
  let { avecNom = false, ondossiers, onreglages, onaide }: Props = $props();

  const utilisateur = capacites()?.utilisateur;
  const nom = utilisateur?.identifiant ?? '';
  let position = $state<{ x: number; y: number } | null>(null);
  let etaitOuvert = false;

  function basculer(e: MouseEvent & { currentTarget: HTMLElement }) {
    if (etaitOuvert) { etaitOuvert = false; return; }
    const r = e.currentTarget.getBoundingClientRect();
    position = avecNom ? { x: r.right - 260, y: r.bottom + 4 } : { x: r.right + 6, y: r.top - 200 };
  }

  const entrees = $derived.by((): EntreeMenu[] => [
    { id: 'titre', libelle: `${nom}, ${utilisateur?.admin ? 'administrateur' : 'compte ordinaire'}`, titre: true },
    { id: 'reglages', icone: 'reglages', libelle: 'Réglages et thèmes…' },
    { id: 'disposition', icone: 'grille', libelle: 'Disposition',
      sousMenu: DISPOSITIONS.map((d) => ({ id: `d:${d.id}`, icone: disposition.choix === d.id ? 'coche' as const : undefined, libelle: disposition.choix === d.id ? `${d.nom} (actuelle)` : d.nom, aide: d.aide })) },
    { id: 'compte', icone: 'modifier', libelle: utilisateur?.admin ? 'Mon compte et administration des comptes…' : 'Mon compte…' },
    ...(baseCompte.admin && baseCompte.infos ? [{ id: 'base', icone: 'bibliotheque' as const, libelle: 'Bibliothèque commune…', separe: true }] : []),
    ...(baseCompte.analyse ? [{ id: 'dossiers', icone: 'dossier' as const, libelle: 'Dossiers surveillés…', separe: !(baseCompte.admin && baseCompte.infos) }] : []),
    ...(scriptsActifs() ? [{ id: 'scripts', icone: 'script' as const, libelle: 'Gérer les scripts…' }] : []),
    { id: 'aide', icone: 'info', libelle: 'Aide et à propos', raccourci: 'F1' },
    { id: 'sortir', icone: 'fleche-gauche', libelle: 'Se déconnecter', separe: true },
  ]);

  function choisir(id: string) {
    if (id.startsWith('d:')) disposition.choisir(id.slice(2) as Disposition);
    else if (id === 'reglages') onreglages();
    else if (id === 'compte') etatWeb.compte = true;
    else if (id === 'base') fenetres.base = 'tout';
    else if (id === 'dossiers') ondossiers();
    else if (id === 'scripts') scripts.ouvrirGestion();
    else if (id === 'aide') onaide();
    else if (id === 'sortir') void deconnecter();
  }
</script>

<button type="button" class="compte" class:rond={!avecNom} onpointerdown={() => (etaitOuvert = !!position)} onclick={basculer}
  aria-haspopup="menu" aria-expanded={!!position} aria-label="Compte {nom} : réglages, disposition, déconnexion" title="Compte « {nom} »" data-testid="menu-utilisateur">
  <span class="initiale" aria-hidden="true">{nom.charAt(0).toUpperCase() || '?'}</span>
  {#if avecNom}<span class="nom">{nom}</span><Icone nom="chevron-bas" taille={12} />{/if}
</button>
{#if position}
  <MenuContextuel x={position.x} y={position.y} {entrees} onchoix={choisir} onfermer={() => (position = null)} />
{/if}

<style>
  .compte { flex: none; display: flex; align-items: center; gap: 9px; padding: 4px 12px 4px 5px; border: 1px solid transparent; border-radius: 24px; background: var(--cr-fond-survol); }
  .compte:hover:not(:disabled) { border-color: var(--cr-bordure); }
  .rond { padding: 3px; border-radius: 50%; }
  .initiale { width: 30px; height: 30px; display: grid; place-items: center; border-radius: 50%; background: var(--cr-accent); color: var(--cr-accent-texte); font-weight: 700; }
  .nom { max-width: 130px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
</style>
