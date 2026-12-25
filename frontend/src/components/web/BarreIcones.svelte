<script lang="ts">
  // Barre d'icônes de la disposition « tableau dense » : bibliothèque, listes, pages extraites, tâches, compte.
  import Icone from '../Icone.svelte';
  import IndicateurEcriture from './IndicateurEcriture.svelte';
  import MenuUtilisateur from './MenuUtilisateur.svelte';
  import { taches } from '../../lib/web/taches.svelte';
  import { disposition } from '../../lib/web/disposition.svelte';
  import { lirePagesExtraites, racineExtraction } from '../../lib/web/pagesExtraites';

  interface Props {
    surListe: boolean;
    nbLivres: number;
    onbibliotheque: () => void;
    onlistes: () => void;
    ondossiers: () => void;
    onreglages: () => void;
    onaide: () => void;
  }
  let { surListe, nbLivres, onbibliotheque, onlistes, ondossiers, onreglages, onaide }: Props = $props();
</script>

<nav class="barre-icones" aria-label="Navigation principale" data-testid="barre-icones">
  <span class="logo" aria-hidden="true">CR</span>
  <button type="button" class:actif={!surListe} aria-current={surListe ? undefined : 'page'} onclick={onbibliotheque}
    title="Bibliothèque ({nbLivres.toLocaleString('fr-FR')} livres)" aria-label="Bibliothèque" data-testid="icone-bibliotheque"><Icone nom="bibliotheque" taille={20} /></button>
  <button type="button" class:actif={surListe} class:ouvert={disposition.listes} aria-expanded={disposition.listes} onclick={onlistes}
    title="Listes (Ctrl+Maj+L)" aria-label="Listes" data-testid="icone-listes"><Icone nom="menu" taille={20} /></button>
  {#if racineExtraction()}
    <button type="button" onclick={() => void lirePagesExtraites()} title="Lire des pages extraites" aria-label="Pages extraites" data-testid="icone-extractions"><Icone nom="telecharger" taille={20} /></button>
  {/if}
  <span class="espace"></span>
  <button type="button" class="taches" aria-expanded={taches.affichees} onclick={() => taches.basculer()}
    title="Tâches du serveur" aria-label="Tâches du serveur, {taches.nombre} en cours" data-testid="icone-taches"><Icone nom="horloge" taille={20} />{#if taches.nombre}<span class="nombre" aria-hidden="true">{taches.nombre}</span>{/if}</button>
  <IndicateurEcriture court />
  <button type="button" onclick={onreglages} title="Réglages" aria-label="Réglages" data-testid="icone-reglages"><Icone nom="reglages" taille={20} /></button>
  <MenuUtilisateur {ondossiers} {onreglages} {onaide} />
</nav>

<style>
  .barre-icones { flex: none; width: 64px; display: flex; flex-direction: column; align-items: center; gap: 8px; padding: 14px 0; overflow-y: auto; background: var(--cr-fond-entete); border-right: 1px solid var(--cr-bordure); }
  .logo { flex: none; width: 38px; height: 38px; margin-bottom: 4px; display: grid; place-items: center; border-radius: 10px; background: var(--cr-accent); color: var(--cr-accent-texte); font-weight: 800; }
  .barre-icones > button { flex: none; position: relative; width: 40px; height: 40px; padding: 0; display: grid; place-items: center; border-color: transparent; border-radius: 10px; background: none; color: var(--cr-texte-discret); }
  .barre-icones > button:hover:not(:disabled) { color: var(--cr-texte); background: var(--cr-fond-survol); }
  .barre-icones > button.actif { background: var(--cr-fond-survol); color: var(--cr-texte); box-shadow: inset 3px 0 0 var(--cr-accent); }
  .barre-icones > button.ouvert { border-color: var(--cr-bordure); color: var(--cr-texte); }
  .espace { flex: 1; }
  .nombre { position: absolute; top: -2px; right: -2px; min-width: 18px; height: 18px; padding: 0 4px; border-radius: 9px; background: var(--cr-accent); color: var(--cr-accent-texte); font-size: 11px; line-height: 18px; font-weight: 700; }
  @media (forced-colors: active) { .barre-icones > button.actif { outline: 2px solid Highlight; } }
</style>
