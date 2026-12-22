<script lang="ts">
  // Version web : mon mot de passe, mes jetons d'accès MCP (contrat, section 9) et, pour les
  // administrateurs, les comptes. Toutes les règles sont vérifiées par le serveur.
  import { onMount } from 'svelte';
  import { fermerModale, modale } from '../../lib/modale';
  import { capacites } from '../../lib/web/cible';
  import { appelerWeb } from '../../lib/web/http';

  interface Props {
    onfermer: () => void;
  }
  let { onfermer }: Props = $props();

  interface Compte { identifiant: string; admin: boolean; cree: string | number }
  interface Jeton { id: string | number; libelle: string; cree: string | number }

  const moi = capacites()!.utilisateur;
  const adresseMcp = `${location.origin}/mcp`;
  const MINIMUM = 10;

  let dialogue = $state<HTMLDialogElement>();
  let erreur = $state('');
  let message = $state('');
  let occupe = $state(false);

  let ancien = $state('');
  let nouveau = $state('');
  let confirmation = $state('');

  let jetons = $state<Jeton[]>([]);
  let libelle = $state('');
  /** Valeur du jeton créé : affichée une seule fois, jamais enregistrée par le front. */
  let jetonCree = $state('');
  let jetonARetirer = $state<Jeton['id'] | null>(null);

  let comptes = $state<Compte[]>([]);
  let compte = $state({ identifiant: '', motDePasse: '', admin: false });
  let aSupprimer = $state('');
  let aReinitialiser = $state('');
  let motDePasseReinitialise = $state('');

  /** Date du serveur : texte ISO, ou secondes depuis 1970. */
  function date(v: string | number): string {
    const d = new Date(typeof v === 'number' ? v * 1000 : v);
    return Number.isNaN(d.getTime()) ? String(v) : d.toLocaleDateString('fr-FR');
  }

  async function agir(action: () => Promise<void>) {
    if (occupe) return;
    occupe = true;
    erreur = '';
    message = '';
    try {
      await action();
    } catch (e) {
      erreur = String(e);
    } finally {
      occupe = false;
    }
  }

  const lireJetons = async () => void (jetons = await appelerWeb<Jeton[]>('jetons_lister'));
  const lireComptes = async () => void (comptes = await appelerWeb<Compte[]>('comptes_lister'));

  const changerMotDePasse = () =>
    agir(async () => {
      if (nouveau !== confirmation) throw 'Les deux saisies du nouveau mot de passe diffèrent.';
      await appelerWeb('compte_changer_mot_de_passe', { identifiant: moi.identifiant, motDePasse: nouveau, ancienMotDePasse: ancien });
      ancien = nouveau = confirmation = '';
      message = 'Mot de passe changé. Vos autres sessions sont fermées et vos jetons MCP révoqués.';
      jetonCree = '';
      await lireJetons();
    });

  const creerJeton = () =>
    agir(async () => {
      jetonCree = '';
      const r = await appelerWeb<{ id: Jeton['id']; jeton: string }>('jeton_creer', { libelle: libelle.trim() });
      jetonCree = r.jeton;
      libelle = '';
      await lireJetons();
    });

  const retirerJeton = (id: Jeton['id']) =>
    agir(async () => {
      await appelerWeb('jeton_supprimer', { id });
      jetonARetirer = null;
      jetonCree = '';
      await lireJetons();
    });

  async function copierJeton() {
    try {
      await navigator.clipboard.writeText(jetonCree);
      message = 'Jeton copié.';
    } catch {
      erreur = 'Copie impossible : sélectionnez le jeton à la main.';
    }
  }

  const creerCompte = () =>
    agir(async () => {
      const identifiant = compte.identifiant.trim();
      await appelerWeb('compte_creer', { identifiant, motDePasse: compte.motDePasse, admin: compte.admin });
      compte = { identifiant: '', motDePasse: '', admin: false };
      message = `Compte « ${identifiant} » créé.`;
      await lireComptes();
    });

  const supprimerCompte = (identifiant: string) =>
    agir(async () => {
      await appelerWeb('compte_supprimer', { identifiant });
      aSupprimer = '';
      await lireComptes();
    });

  const reinitialiser = (identifiant: string) =>
    agir(async () => {
      await appelerWeb('compte_changer_mot_de_passe', { identifiant, motDePasse: motDePasseReinitialise });
      aReinitialiser = motDePasseReinitialise = '';
      message = `Mot de passe de « ${identifiant} » changé.`;
    });

  onMount(() => void agir(async () => {
    await lireJetons();
    if (moi.admin) await lireComptes();
  }));

  function fermer() {
    jetonCree = '';
    fermerModale(dialogue);
    onfermer();
  }
</script>

<dialog bind:this={dialogue} use:modale={{ ouvrirAuMontage: true, fermer, peutFermer: () => !jetonCree }} aria-labelledby="titre-compte" data-testid="dialogue-compte">
  <h2 id="titre-compte">Compte « {moi.identifiant} »</h2>
  {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
  {#if message}<p role="status">{message}</p>{/if}

  <form onsubmit={(e) => { e.preventDefault(); void changerMotDePasse(); }}>
    <fieldset>
      <legend>Changer mon mot de passe</legend>
      <p class="discret">Ferme vos autres sessions et révoque vos jetons MCP.</p>
      <input type="password" bind:value={ancien} placeholder="Mot de passe actuel" aria-label="Mot de passe actuel" autocomplete="current-password" />
      <input type="password" bind:value={nouveau} placeholder="Nouveau mot de passe ({MINIMUM} caractères au moins)" aria-label="Nouveau mot de passe" autocomplete="new-password" />
      <input type="password" bind:value={confirmation} placeholder="Confirmer le nouveau mot de passe" aria-label="Confirmer le nouveau mot de passe" autocomplete="new-password" />
      <button type="submit" disabled={occupe || !ancien || nouveau.length < MINIMUM || !confirmation}>Changer le mot de passe</button>
    </fieldset>
  </form>

  <fieldset data-testid="jetons-mcp">
    <legend>Jetons d'accès MCP (pilotage par une IA)</legend>
    <p class="discret">Adresse du serveur MCP : <code>{adresseMcp}</code>. Un jeton a les mêmes droits que votre compte.</p>
    {#if jetonCree}
      <div class="alerte" role="alert">
        <p>Copiez ce jeton maintenant : il ne sera plus jamais affiché.</p>
        <input type="text" readonly value={jetonCree} aria-label="Nouveau jeton" onfocus={(e) => e.currentTarget.select()} data-testid="jeton-valeur" />
        <div class="ligne">
          <button type="button" onclick={() => void copierJeton()}>Copier</button>
          <button type="button" onclick={() => (jetonCree = '')}>J'ai noté le jeton</button>
        </div>
      </div>
    {/if}
    <ul>
      {#each jetons as j (j.id)}
        <li>
          <span>{j.libelle} <small>créé le {date(j.cree)}</small></span>
          {#if jetonARetirer === j.id}
            <button type="button" class="danger" disabled={occupe} onclick={() => void retirerJeton(j.id)}>Confirmer la suppression</button>
            <button type="button" onclick={() => (jetonARetirer = null)}>Annuler</button>
          {:else}
            <button type="button" onclick={() => (jetonARetirer = j.id)}>Supprimer</button>
          {/if}
        </li>
      {:else}
        <li class="discret">Aucun jeton : l'accès MCP refuse tout.</li>
      {/each}
    </ul>
    <form class="ligne" onsubmit={(e) => { e.preventDefault(); void creerJeton(); }}>
      <input type="text" bind:value={libelle} placeholder="Libellé du jeton" aria-label="Libellé du jeton" maxlength="100" autocomplete="off" />
      <button type="submit" disabled={occupe || !libelle.trim()}>Créer un jeton</button>
    </form>
  </fieldset>

  {#if moi.admin}
    <fieldset data-testid="comptes">
      <legend>Comptes</legend>
      <ul>
        {#each comptes as c (c.identifiant)}
          <li>
            <span>{c.identifiant} <small>{c.admin ? 'administrateur, ' : ''}créé le {date(c.cree)}</small></span>
            {#if c.identifiant !== moi.identifiant}
              {#if aSupprimer === c.identifiant}
                <button type="button" class="danger" disabled={occupe} onclick={() => void supprimerCompte(c.identifiant)}>Confirmer la suppression</button>
                <button type="button" onclick={() => (aSupprimer = '')}>Annuler</button>
              {:else if aReinitialiser === c.identifiant}
                <input type="password" bind:value={motDePasseReinitialise} placeholder="Nouveau mot de passe" aria-label="Nouveau mot de passe de {c.identifiant}" autocomplete="new-password" />
                <button type="button" disabled={occupe || motDePasseReinitialise.length < MINIMUM} onclick={() => void reinitialiser(c.identifiant)}>Valider</button>
                <button type="button" onclick={() => (aReinitialiser = '')}>Annuler</button>
              {:else}
                <button type="button" onclick={() => { aReinitialiser = c.identifiant; motDePasseReinitialise = ''; }}>Mot de passe…</button>
                <button type="button" onclick={() => (aSupprimer = c.identifiant)}>Supprimer</button>
              {/if}
            {/if}
          </li>
        {/each}
      </ul>
      <form class="ligne" onsubmit={(e) => { e.preventDefault(); void creerCompte(); }}>
        <input type="text" bind:value={compte.identifiant} placeholder="Identifiant" aria-label="Identifiant du nouveau compte" autocomplete="off" spellcheck="false" />
        <input type="password" bind:value={compte.motDePasse} placeholder="Mot de passe ({MINIMUM} au moins)" aria-label="Mot de passe du nouveau compte" autocomplete="new-password" />
        <label><input type="checkbox" bind:checked={compte.admin} /> Administrateur</label>
        <button type="submit" disabled={occupe || !compte.identifiant.trim() || compte.motDePasse.length < MINIMUM}>Créer le compte</button>
      </form>
    </fieldset>
  {/if}

  <div class="pied"><button type="button" onclick={fermer}>Fermer</button></div>
</dialog>

<style>
  dialog { max-height: calc(100vh - 32px); overflow-y: auto; }
  fieldset { display: grid; gap: 8px; margin: 0 0 12px; padding: 8px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  li span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  p { margin: 4px 0; }
  .ligne { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .alerte { display: grid; gap: 6px; padding: 8px 10px; border: 1px solid var(--cr-accent); border-radius: var(--cr-rayon); }
  code { overflow-wrap: anywhere; }
  small, .discret { color: var(--cr-texte-discret); }
  .erreur { color: var(--cr-erreur); }
  .pied { display: flex; justify-content: flex-end; }
</style>
