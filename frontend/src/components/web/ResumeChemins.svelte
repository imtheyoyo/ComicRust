<script lang="ts">
  // Aperçu chiffré des chemins, avant tout enregistrement (docs/docker/API.md, `base_apercu_chemins`).
  import Icone from '../Icone.svelte';
  import { nombre, type ApercuChemins } from '../../lib/web/baseCommune';

  let { apercu }: { apercu: ApercuChemins } = $props();

  const chiffres = $derived([
    { nom: 'Livres dans la base', n: apercu.total },
    { nom: 'Reliés à un dossier du serveur', n: apercu.couverts },
    { nom: 'Sans correspondance', n: apercu.sansCorrespondance, alerte: apercu.sansCorrespondance > 0 },
    ...(apercu.sansFichier ? [{ nom: 'Fiches sans fichier', n: apercu.sansFichier }] : []),
    { nom: 'Fichiers trouvés', n: apercu.trouves, sur: apercu.verifies },
    ...(apercu.absents ? [{ nom: 'Fichiers introuvables', n: apercu.absents, alerte: true }] : []),
    ...(apercu.ambigus ? [{ nom: 'Noms ambigus (majuscules, accents)', n: apercu.ambigus, alerte: true }] : []),
  ] as Array<{ nom: string; n: number; sur?: number; alerte?: boolean }>);
</script>

<div class="resume" role="status" data-testid="apercu-chemins">
  <dl>
    {#each chiffres as c (c.nom)}
      <div class:alerte={c.alerte}><dt>{c.nom}</dt><dd>{#if c.alerte}<Icone nom="avertissement" /> {/if}{nombre(c.n)}{#if c.sur !== undefined}<small> sur {nombre(c.sur)}</small>{/if}</dd></div>
    {/each}
  </dl>
  {#if !apercu.complet}<p>La vérification sur le disque s'est arrêtée au bout de 10 secondes : les fichiers trouvés ne portent que sur une partie des livres.</p>{/if}
  {#if apercu.sansCorrespondance > 0}<p>Les livres sans correspondance ne s'ouvriront pas. Seuls les administrateurs les verront.</p>{/if}
</div>

<style>
  .resume { display: grid; gap: 6px; padding: 10px; background: var(--cr-fond); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  dl { margin: 0; display: grid; gap: 4px; }
  dl > div { display: flex; justify-content: space-between; gap: 12px; }
  dt { min-width: 0; }
  dd { display: flex; align-items: center; gap: 5px; margin: 0; flex: none; font-weight: 600; font-variant-numeric: tabular-nums; }
  small { font-weight: 400; color: var(--cr-texte-discret); }
  .alerte dd { color: var(--cr-avertissement); }
  p { margin: 0; font-size: 12.5px; color: var(--cr-texte-discret); }
</style>
