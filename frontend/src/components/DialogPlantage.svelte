<script lang="ts">
  // Rapport de plantage des sessions précédentes (journal `data\plantage.txt`, comme la version egui et
  // le rapport d'exception de ComicRack) : montré une fois au lancement suivant **si l'application
  // s'est arrêtée** (panique du fil principal). Les incidents non bloquants (panique d'un fil de
  // travail, erreur JavaScript) restent dans le journal sans ouvrir cette fenêtre. « Ouvrir le
  // rapport » ouvre le journal, « Copier » met les rapports non vus dans le presse-papiers, « Signaler
  // le problème » ouvre la page des signalements du dépôt ; la fermeture les marque comme vus (le
  // journal est gardé). Créé au démarrage de l'application, avant même le choix de la bibliothèque.
  import Icone from './Icone.svelte';
  import { onMount } from 'svelte';
  import {
    acquitterPlantage,
    lirePlantage,
    majOuvrirPage,
    ouvrirRapportPlantage,
    PAGE_SIGNALEMENTS,
    type RapportPlantage,
  } from '../lib/api';
  import { modale } from '../lib/modale';

  let rapport = $state<RapportPlantage | null>(null);
  let copie = $state(false);
  let echecCopie = $state(false);
  let erreur = $state('');
  let texte = $state<HTMLTextAreaElement>();

  onMount(() => {
    // Jamais bloquant : un échec de lecture du rapport ne gêne pas le démarrage.
    void lirePlantage()
      // Incidents non bloquants seuls : pas de fenêtre (ils restent dans le journal).
      .then((r) => (rapport = r?.plantage ? r : null))
      .catch((e) => console.warn('rapport de plantage', e));
  });

  async function copier() {
    echecCopie = false;
    try {
      await navigator.clipboard.writeText(rapport?.texte ?? '');
      copie = true;
      setTimeout(() => (copie = false), 1500);
    } catch {
      // Presse-papiers refusé : le texte est sélectionné, Ctrl+C le copie.
      echecCopie = true;
      texte?.focus();
      texte?.select();
    }
  }

  async function ouvrir() {
    erreur = '';
    try {
      await ouvrirRapportPlantage();
    } catch (e) {
      erreur = `Ouverture impossible : ${String(e)}`;
    }
  }

  async function signaler() {
    erreur = '';
    try {
      await majOuvrirPage(PAGE_SIGNALEMENTS);
    } catch (e) {
      erreur = `Ouverture impossible : ${String(e)}`;
    }
  }

  /** Fermeture (bouton ou Échap) : les rapports sont marqués comme vus, ils ne reviendront pas. */
  function fermer() {
    rapport = null;
    void acquitterPlantage().catch((e) => console.warn('suppression du rapport de plantage', e));
  }
</script>

{#if rapport}
  <dialog use:modale={{ ouvrirAuMontage: true, fermer }} aria-labelledby="titre-plantage" data-testid="dialogue-plantage">
    <h2 id="titre-plantage">ComicRust s'est fermé de façon inattendue</h2>
    <p>Lors de la dernière utilisation, ComicRust a rencontré une erreur et s'est arrêté. Vous pouvez copier le rapport ci-dessous et le joindre à un signalement : relisez-le d'abord, il peut citer le chemin d'un fichier.</p>
    <pre class="resume" data-testid="plantage-resume">{rapport.resume}</pre>
    {#if rapport.incidents > 1}
      <p class="discret" data-testid="plantage-incidents">{rapport.incidents} rapports enregistrés depuis le dernier affichage (dont des erreurs non bloquantes).</p>
    {/if}
    <details>
      <summary>Rapport complet</summary>
      <textarea bind:this={texte} readonly rows="12" spellcheck="false" aria-label="Rapport complet" data-testid="plantage-texte">{rapport.texte}</textarea>
    </details>
    <p class="discret">Fichier : {rapport.fichier} (conservé ; seuls les rapports les plus récents sont gardés, 200 Ko au plus).</p>
    {#if echecCopie}<p class="alerte" role="alert">Copie impossible : le rapport est sélectionné, utilisez Ctrl+C.</p>{/if}
    {#if erreur}<p class="alerte" role="alert">{erreur}</p>{/if}
    <div class="pied">
      <button type="button" onclick={() => void ouvrir()} data-testid="plantage-ouvrir">Ouvrir le rapport</button>
      <button type="button" onclick={() => void copier()} data-testid="plantage-copier">{#if copie}Copié <Icone nom="coche" />{:else}Copier{/if}</button>
      <button type="button" onclick={() => void signaler()} title={PAGE_SIGNALEMENTS} data-testid="plantage-signaler">Signaler le problème (GitHub)</button>
      <button type="button" class="principal" onclick={fermer} data-testid="plantage-fermer">Fermer</button>
    </div>
  </dialog>
{/if}

<style>
  .resume { margin: 8px 0; padding: 8px; white-space: pre-wrap; overflow-wrap: anywhere; font-size: 12px; background: var(--cr-fond-survol); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  details { margin: 8px 0; }
  textarea { width: 100%; box-sizing: border-box; margin-top: 6px; font-family: ui-monospace, Consolas, monospace; font-size: 11px; resize: vertical; }
  .discret { color: var(--cr-texte-discret); font-size: 12px; overflow-wrap: anywhere; }
  .alerte { color: var(--cr-erreur); }
  .pied { display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin-top: 12px; }
  .pied .principal { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
</style>
