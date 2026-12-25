<script lang="ts">
  // Réglages : disposition de cet appareil (enregistrée dans le navigateur, appliquée tout de suite).
  import { ecran, type ChoixEcran, type TypeEcran } from '../../lib/web/ecran.svelte';

  const NOMS: Record<TypeEcran, string> = { ordinateur: 'Ordinateur', tablette: 'Tablette', telephone: 'Téléphone' };
</script>

<fieldset data-testid="reglage-ecran">
  <legend>Affichage sur cet appareil</legend>
  <label>
    Type d'appareil
    <select value={ecran.choix} onchange={(e) => ecran.choisir(e.currentTarget.value as ChoixEcran)} data-testid="choix-ecran">
      <option value="auto">Automatique</option>
      {#each Object.entries(NOMS) as [id, nom] (id)}<option value={id}>{nom}</option>{/each}
    </select>
  </label>
  <p role="status">
    {ecran.choix === 'auto' ? `Reconnu : ${NOMS[ecran.type].toLowerCase()}. ` : ''}Ce choix s'applique tout de suite et ne vaut que pour ce navigateur.
    {#if ecran.nonEnregistre}<strong>Ce navigateur refuse d'enregistrer le choix : il sera perdu au prochain chargement de la page.</strong>{/if}
  </p>
</fieldset>

<style>
  fieldset { border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); margin: 12px 0; padding: 8px 12px; }
  legend { padding: 0 4px; font-weight: 600; }
  label { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  p { margin: 6px 0 0; font-size: 12px; color: var(--cr-texte-discret); }
  strong { color: var(--cr-avertissement); }
</style>
