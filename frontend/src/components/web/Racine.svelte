<script lang="ts">
  // Racine de la version web : premier compte, connexion, puis l'application commune (même
  // organisation que la version Windows), avec l'explorateur du serveur et la fenêtre « Compte ».
  import { onMount } from 'svelte';
  import App from '../../App.svelte';
  import NavigateurServeur from '../NavigateurServeur.svelte';
  import DialogBase from './DialogBase.svelte';
  import DialogCompte from './DialogCompte.svelte';
  import DialogMigration from './DialogMigration.svelte';
  import { definirCapacites, type Capacites, type Utilisateur } from '../../lib/web/cible';
  import { requete, sessionOuverte, type ErreurHttp } from '../../lib/web/http';
  import { etatWeb } from '../../lib/web/etat.svelte';
  import { fenetres } from '../../lib/web/fenetres.svelte';
  import { partages } from '../../lib/web/partages.svelte';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { ecran as disposition } from '../../lib/web/ecran.svelte';
  import '../../lib/web/mobile.css';
  import '../../lib/web/dispositions.css';

  disposition.demarrer();

  type Ecran = 'attente' | 'premier' | 'connexion' | 'application' | 'injoignable';
  const MINIMUM = 10;

  let ecran = $state<Ecran>('attente');
  let version = $state('');
  let identifiant = $state('');
  let motDePasse = $state('');
  let confirmation = $state('');
  /** Code affiché dans le journal du serveur tant qu'aucun compte n'existe. */
  let codeInstallation = $state('');
  let erreur = $state('');
  let occupe = $state(false);

  async function ouvrirSession(): Promise<void> {
    const s = await requete<{ utilisateur: Utilisateur; capacites: Capacites }>('/api/session');
    definirCapacites(s.capacites);
    partages.poser(s.capacites);
    baseCompte.poser(s.capacites);
    sessionOuverte();
    motDePasse = confirmation = codeInstallation = '';
    ecran = 'application';
  }

  async function demarrer() {
    erreur = '';
    ecran = 'attente';
    try {
      const e = await requete<{ configure: boolean; version: string }>('/api/etat-initial');
      version = e.version;
      if (!e.configure) {
        ecran = 'premier';
        return;
      }
      try {
        await ouvrirSession();
      } catch (x) {
        if ((x as ErreurHttp).statut !== 401) throw x;
        ecran = 'connexion';
      }
    } catch (x) {
      erreur = (x as ErreurHttp).message ?? String(x);
      ecran = 'injoignable';
    }
  }

  async function valider() {
    if (occupe) return;
    erreur = '';
    if (ecran === 'premier' && motDePasse !== confirmation) {
      erreur = 'Les deux saisies du mot de passe diffèrent.';
      return;
    }
    occupe = true;
    try {
      const saisie = { identifiant: identifiant.trim(), motDePasse };
      if (ecran === 'premier') await requete('/api/premier-compte', { ...saisie, codeInstallation });
      else await requete('/api/connexion', saisie);
      await ouvrirSession();
    } catch (x) {
      const e = x as ErreurHttp;
      erreur = e.message ?? String(x);
      if (e.statut === 429 && e.attente) erreur += ` Réessayez dans ${e.attente} s.`;
      // Un compte vient d'être créé ailleurs : place à la connexion.
      if (e.statut === 409 && ecran === 'premier') ecran = 'connexion';
    } finally {
      occupe = false;
    }
  }

  /** Un fichier déposé sur la page ne doit pas faire quitter l'application (pas de téléversement). */
  function bloquerDepot(e: DragEvent) {
    if (e.dataTransfer?.types.includes('Files')) e.preventDefault();
  }

  onMount(() => void demarrer());
</script>

<svelte:window ondragover={bloquerDepot} ondrop={bloquerDepot} />

{#if ecran === 'application'}
  <App />
  {#if etatWeb.compte}
    <DialogCompte onfermer={() => (etatWeb.compte = false)} />
  {/if}
  {#if fenetres.base}
    <DialogBase onfermer={() => (fenetres.base = false)} />
  {/if}
  {#if fenetres.migration}
    <DialogMigration onfermer={() => (fenetres.migration = false)} />
  {/if}
  {#if etatWeb.navigateur}
    {#key etatWeb.navigateur}
      <NavigateurServeur demande={etatWeb.navigateur} />
    {/key}
  {/if}
{:else}
  <main class="ecran">
    {#if ecran === 'attente'}
      <p role="status">Connexion au serveur…</p>
    {:else if ecran === 'injoignable'}
      <div class="carte">
        <p class="erreur" role="alert">{erreur}</p>
        <button type="button" onclick={() => void demarrer()}>Réessayer</button>
      </div>
    {:else}
      <form class="carte" onsubmit={(e) => { e.preventDefault(); void valider(); }} data-testid="ecran-{ecran}">
        <h1>{ecran === 'premier' ? 'Bienvenue dans ComicRust' : 'ComicRust'}</h1>
        {#if ecran === 'premier'}
          <p class="discret">Créez le premier compte : il sera administrateur.</p>
          <label>Code d'installation
            <input type="text" name="code-installation" bind:value={codeInstallation} autocomplete="off" spellcheck="false"
              autocapitalize="characters" placeholder="XXXX-XXXX-XXXX" aria-describedby="aide-code" required />
          </label>
          <p class="discret petit" id="aide-code">Visible dans <code>docker compose logs comicrust</code>.</p>
        {/if}
        <label>Identifiant
          <input type="text" name="username" bind:value={identifiant} autocomplete="username" spellcheck="false" autocapitalize="none" required />
        </label>
        <label>Mot de passe{ecran === 'premier' ? ` (${MINIMUM} caractères au moins)` : ''}
          <input type="password" name="password" bind:value={motDePasse} autocomplete={ecran === 'premier' ? 'new-password' : 'current-password'}
            minlength={ecran === 'premier' ? MINIMUM : undefined} required />
        </label>
        {#if ecran === 'premier'}
          <label>Confirmer le mot de passe
            <input type="password" bind:value={confirmation} autocomplete="new-password" required />
          </label>
        {/if}
        {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
        <button type="submit" class="primaire" disabled={occupe}>
          {ecran === 'premier' ? 'Créer le compte' : 'Se connecter'}
        </button>
        <p class="discret petit">Version {version}</p>
      </form>
    {/if}
  </main>
{/if}

<style>
  /* Aucun thème n'est chargé avant la connexion : couleurs de secours locales. */
  .ecran {
    --cr-accent: #2f6fed; --cr-accent-texte: #fff; --cr-fond-panneau: #fff; --cr-bordure: #c9ced8; --cr-rayon: 6px;
    --cr-fond-survol: #eceff4; --cr-texte: #1d2330; --cr-texte-discret: #5b6472; --cr-erreur: #b3261e;
    min-height: 100%; display: grid; place-items: center; padding: 24px 16px;
  }
  .carte {
    width: min(380px, 100%); display: grid; gap: 12px; padding: 24px; background: var(--cr-fond-panneau);
    border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon);
  }
  h1 { margin: 0; font-size: 22px; }
  label { display: grid; gap: 4px; }
  p { margin: 0; }
  .discret { color: var(--cr-texte-discret); }
  .petit { font-size: 12px; }
  .erreur { color: var(--cr-erreur); white-space: pre-wrap; }
</style>
