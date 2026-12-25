<script lang="ts">
  // Avant de lancer un script : la base ou les fichiers des livres sont en lecture seule. Le script peut
  // tourner, mais tout ou partie de son travail ne pourra pas être appliqué.
  import Icone from '../Icone.svelte';
  import { modale } from '../../lib/modale';
  import { confirmerLancement, enPhrase, scriptsWeb } from '../../lib/web/scriptsWeb.svelte';
  import { prendreFocus } from '../../lib/web/focus';

  const fermer = () => (scriptsWeb.avis = null);
</script>

{#if scriptsWeb.avis}
  {@const d = scriptsWeb.avis}
  <dialog class="feuille" use:modale={{ ouvrirAuMontage: true, fermer }} aria-labelledby="titre-avis-script" aria-describedby="texte-avis-script" data-testid="avis-script">
    <h2 id="titre-avis-script"><Icone nom="cadenas" /> {d.fiches ? 'Bibliothèque en lecture seule' : 'Fichiers en lecture seule'}</h2>
    <div id="texte-avis-script">
      <p>{d.fiches ? `« ${d.script.nom} » peut tourner et montrer un aperçu, mais aucune modification ne pourra être appliquée.`
        : `« ${d.script.nom} » pourra modifier les fiches, mais pas renommer, déplacer ni convertir les fichiers des livres.`}</p>
      <p class="discret">{enPhrase(d.motif)}</p>
    </div>
    <div class="pied">
      <button type="button" onclick={fermer}>Annuler</button>
      <button type="button" class="primaire" use:prendreFocus onclick={confirmerLancement} data-testid="avis-script-lancer">{d.fiches ? 'Lancer quand même' : 'Lancer'}</button>
    </div>
  </dialog>
{/if}

<style>
  dialog { width: min(480px, calc(100vw - 32px)); }
  p { margin: 0 0 10px; overflow-wrap: anywhere; }
  .discret { color: var(--cr-texte-discret); font-size: 13px; }
  .pied { display: flex; justify-content: flex-end; gap: 8px; }
</style>
