<script lang="ts">
  // « Extraire des pages » du lecteur (v1.0.22) : copie dans un dossier les images du livre
  // (octets d'origine, sans jamais remplacer un fichier existant). Le choix des pages est local :
  // page(s) affichée(s), toutes les pages, ou une plage saisie (« 3-7, 10 »). Les numéros sont ceux
  // que montre le lecteur (rang parmi les pages non supprimées). Aucune logique métier : le
  // backend (`extraire_pages`) écrit les fichiers.
  import { modale } from '../lib/modale';
  import { choisirDossier } from '../lib/dialogue';
  import { extrairePages, messageErreur, type LivreOuvert, type RapportExtraction } from '../lib/api';
  import { rangsDePlage } from '../lib/extraction';

  interface Props {
    livre: LivreOuvert;
    /** Pages non supprimées, dans l'ordre de lecture (index de `livre.pages`). */
    visibles: number[];
    /** Rangs (0, 1…) parmi `visibles` des pages affichées en ce moment. */
    affichees: number[];
    onfermer: () => void;
  }
  let { livre, visibles, affichees, onfermer }: Props = $props();

  type Portee = 'affichees' | 'toutes' | 'plage';
  let portee = $state<Portee>('affichees');
  // web:debut
  // Lancée hors du lecteur : aucune page affichée.
  // svelte-ignore state_referenced_locally
  if (affichees.length === 0) portee = 'toutes';
  // web:fin
  let plage = $state('');
  let enCours = $state(false);
  let erreur = $state('');
  let rapport = $state<RapportExtraction | null>(null);

  const choix = $derived(rangsDePlage(plage, visibles.length));
  /** Rangs (parmi `visibles`) à extraire selon la portée choisie. */
  const rangs = $derived(
    portee === 'affichees' ? affichees : portee === 'toutes' ? visibles.map((_, k) => k) : choix.rangs,
  );
  const libelleAffichees = $derived(
    affichees.length === 0 ? 'Aucune page affichée' : `Page${affichees.length > 1 ? 's' : ''} affichée${affichees.length > 1 ? 's' : ''} (${affichees.map((k) => k + 1).join(' et ')})`,
  );
  const peut = $derived(!enCours && rangs.length > 0 && (portee !== 'plage' || !choix.erreur));

  async function extraire() {
    if (!peut) return;
    erreur = '';
    try {
      const dossier = await choisirDossier({ titre: 'Dossier où extraire les pages', ecriture: true });
      if (!dossier) return;
      enCours = true;
      // Rang de l'image dans le fichier (`PageInfo.image`) de chaque page choisie.
      const images = rangs.map((k) => livre.pages[visibles[k]].image);
      rapport = await extrairePages(livre.fichier, images, dossier);
    } catch (e) {
      erreur = messageErreur(e);
    } finally {
      enCours = false;
    }
  }
</script>

<dialog use:modale={{ ouvrirAuMontage: true, fermer: onfermer, peutFermer: () => !enCours }} aria-labelledby="titre-extraction" data-testid="dialogue-extraction">
  <h2 id="titre-extraction">Extraire des pages</h2>
  {#if rapport}
    <p role="status" data-testid="extraction-bilan">
      {rapport.nbExtraites} page{rapport.nbExtraites > 1 ? 's' : ''} extraite{rapport.nbExtraites > 1 ? 's' : ''} dans <strong>{rapport.dossier}</strong>.
    </p>
    {#if rapport.erreurs.length > 0}
      <ul class="erreurs" data-testid="extraction-erreurs">
        {#each rapport.erreurs as e (e)}<li>{e}</li>{/each}
      </ul>
    {/if}
    <p><button onclick={onfermer} data-testid="extraction-fermer">Fermer</button></p>
  {:else}
    <p class="discret">Les images sont copiées telles qu'elles sont dans le livre. Aucun fichier existant n'est remplacé.</p>
    <fieldset disabled={enCours}>
      <legend>Pages à extraire</legend>
      <!-- web:debut -->{#if affichees.length}<!-- web:fin -->
      <label><input type="radio" bind:group={portee} value="affichees" disabled={affichees.length === 0} /> {libelleAffichees}</label>
      <!-- web:debut -->{/if}<!-- web:fin -->
      <label><input type="radio" bind:group={portee} value="toutes" /> Toutes les pages ({visibles.length})</label>
      <label>
        <input type="radio" bind:group={portee} value="plage" /> Plage :
        <input type="text" bind:value={plage} onfocus={() => (portee = 'plage')} placeholder="3-7, 10" aria-label="Plage de pages" data-testid="extraction-plage" />
      </label>
      {#if portee === 'plage'}
        <p class="discret" class:erreur={!!choix.erreur} aria-live="polite" data-testid="extraction-resume">
          {choix.erreur ?? (rangs.length === 0 ? `Saisir des numéros de 1 à ${visibles.length}.` : `${rangs.length} page${rangs.length > 1 ? 's' : ''} choisie${rangs.length > 1 ? 's' : ''}.`)}
        </p>
      {/if}
    </fieldset>
    {#if erreur}<p class="erreur" role="alert" data-testid="extraction-erreur">{erreur}</p>{/if}
    <p class="boutons">
      <button class="principal" onclick={() => void extraire()} disabled={!peut} data-testid="extraction-lancer">
        {enCours ? 'Extraction…' : 'Choisir le dossier et extraire'}
      </button>
      <button onclick={onfermer} disabled={enCours}>Annuler</button>
    </p>
  {/if}
</dialog>

<style>
  fieldset { display: grid; gap: 6px; border: 1px solid var(--bordure, #8884); border-radius: 6px; padding: 8px 12px; margin: 8px 0; }
  label { display: flex; align-items: center; gap: 6px; }
  .discret { opacity: 0.75; margin: 4px 0; }
  .erreur { color: var(--erreur, #c0392b); }
  .erreurs { margin: 4px 0; padding-left: 18px; }
  .boutons { display: flex; gap: 8px; justify-content: flex-end; }
</style>
