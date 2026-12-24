<script lang="ts">
  // Connexion MySQL de la version Docker (docs/docker/API.md, section 11.2). Le mot de passe vient d'abord du
  // fichier secret de Docker ; la saisie reste possible quand aucun fichier n'est déclaré (le serveur refuse
  // les deux à la fois). Un mot de passe saisi n'est jamais relu.
  import Icone from '../Icone.svelte';
  import type { ValeursMysql } from '../FormulaireMysql.svelte';
  import { pageEnClair, type BaseServeur } from '../../lib/web/baseCommune';

  interface Props {
    valeurs: ValeursMysql;
    /** Réglage du serveur : fichier secret déclaré, clé, mot de passe déjà enregistré. */
    serveur: Pick<BaseServeur, 'serveurImpose' | 'cle' | 'motDePasse'>;
    /** Un mot de passe est enregistré pour ce serveur, ce port et cet utilisateur : champ vide = gardé. */
    memorise?: boolean;
    exempleBase?: string;
    desactive?: boolean;
    id: string;
  }
  let { valeurs = $bindable(), serveur, memorise = false, exempleBase = '', desactive = false, id }: Props = $props();

  const impose = $derived(serveur.serveurImpose);
  const enClair = pageEnClair();
</script>

<fieldset class="connexion" disabled={desactive} data-testid={id}>
  <legend class="cache-legende">Connexion</legend>
  <div class="champs">
    <label class="long">Serveur
      <input type="text" bind:value={valeurs.serveur} readonly={!!impose} autocomplete="off" spellcheck="false" autocapitalize="none" placeholder="serveur.local" data-testid="{id}-serveur" /></label>
    <label class="court">Port
      <input type="text" inputmode="numeric" bind:value={valeurs.port} readonly={!!impose} autocomplete="off" data-testid="{id}-port" /></label>
    <label>Utilisateur
      <input type="text" bind:value={valeurs.utilisateur} autocomplete="off" spellcheck="false" autocapitalize="none" data-testid="{id}-utilisateur" /></label>
    <label>Nom de la base
      <input type="text" bind:value={valeurs.base} autocomplete="off" spellcheck="false" autocapitalize="none" placeholder={exempleBase} data-testid="{id}-base" /></label>
  </div>
  {#if impose}
    <div class="note" data-testid="{id}-secret">
      <Icone nom="cadenas" />
      <div>
        <p><strong>Mot de passe : fichier secret Docker</strong></p>
        <p class="discret">Le serveur le lit à chaque connexion et ne l'envoie qu'à <code>{impose.serveur}:{impose.port}</code>. Rien à saisir ici.</p>
        {#if serveur.motDePasse === 'absent'}<p class="alerte">Le fichier est déclaré, mais le serveur ne peut pas le lire : vérifiez son chemin et ses droits, puis redémarrez le conteneur.</p>{/if}
      </div>
    </div>
  {:else}
    <details class="conseil" open={!memorise} data-testid="{id}-conseil">
      <summary>Conseillé : mot de passe dans un fichier secret Docker</summary>
      <p>Déclarez dans le fichier compose <code>COMICRUST_MYSQL_MOT_DE_PASSE_FICHIER</code> et <code>COMICRUST_MYSQL_SERVEUR</code>, puis recréez
        le conteneur. Le mot de passe ne passe alors ni par cette page, ni par les données de ComicRust.</p>
    </details>
    <label>Ou mot de passe saisi ici
      <input type="password" bind:value={valeurs.motDePasse} autocomplete="new-password" aria-describedby="{id}-avis"
        placeholder={memorise ? 'Enregistré (laisser vide pour le garder)' : ''} data-testid="{id}-mot-de-passe" /></label>
    <div class="avis" id="{id}-avis">
      {#if enClair}<p class="alerte" data-testid="{id}-http"><Icone nom="avertissement" /> <span>Cette page est ouverte en HTTP : ce que vous saisissez circule en clair entre ce navigateur et le serveur. Préférez le fichier secret, ou ouvrez ComicRust en HTTPS.</span></p>{/if}
      {#if serveur.cle !== 'fichier'}<p class="discret">Il est chiffré dans <code>/data</code>, à côté de sa clé : qui copie tout ce dossier peut le déchiffrer. <code>COMICRUST_CLE_FICHIER</code> permet de ranger la clé ailleurs.</p>{/if}
    </div>
  {/if}
</fieldset>

<style>
  .connexion { display: grid; gap: 10px; margin: 0; padding: 0; border: 0; min-width: 0; }
  .cache-legende { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .champs { display: flex; flex-wrap: wrap; gap: 10px; }
  label { flex: 1 1 200px; display: grid; gap: 4px; min-width: 0; }
  label.long { flex: 3 1 200px; }
  label.court { flex: 1 1 80px; max-width: 120px; }
  input { width: 100%; min-width: 0; }
  input[readonly] { background: var(--cr-fond-survol); }
  p { margin: 0; }
  .note, .alerte { display: flex; align-items: flex-start; gap: 8px; }
  .note { padding: 8px 10px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); background: var(--cr-fond); }
  .note > div { display: grid; gap: 4px; min-width: 0; }
  .note :global(svg), .alerte :global(svg) { flex: none; margin-top: 2px; }
  .conseil { padding: 6px 10px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); background: var(--cr-fond); }
  .conseil summary { cursor: pointer; font-weight: 600; }
  .conseil p { margin: 6px 0 4px; }
  .avis { display: grid; gap: 6px; font-size: 12.5px; }
  .alerte { color: var(--cr-avertissement); }
  .discret { color: var(--cr-texte-discret); }
  code { overflow-wrap: anywhere; }
</style>
