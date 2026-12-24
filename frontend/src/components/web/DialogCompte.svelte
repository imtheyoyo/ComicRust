<script lang="ts">
  // Version web : mon mot de passe, mes jetons d'accès MCP (contrat, section 9) et, pour les
  // administrateurs, les comptes et leurs dossiers partagés (section 10). Toutes les règles sont vérifiées par le serveur.
  import { onMount, tick } from 'svelte';
  import ChoixDossiers from './ChoixDossiers.svelte';
  import Icone from '../Icone.svelte';
  import { fermerModale, modale } from '../../lib/modale';
  import { capacites } from '../../lib/web/cible';
  import { appelerWeb } from '../../lib/web/http';
  import { estCouvert } from '../../lib/web/partages.svelte';

  interface Props {
    onfermer: () => void;
  }
  let { onfermer }: Props = $props();

  /** `dossiers` : `null` pour un administrateur (il voit tout). */
  interface Compte { identifiant: string; admin: boolean; cree: string | number; dossiers: string[] | null; dossiersAbsents: string[] | null }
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
  const compteVide = () => ({ identifiant: '', motDePasse: '', admin: false, dossiers: [] as string[] });
  let compte = $state(compteVide());
  let creation = $state(false);
  let aSupprimer = $state('');
  let aReinitialiser = $state('');
  let motDePasseReinitialise = $state('');

  /** Compte dont les dossiers partagés sont en cours de modification. */
  let aPartager = $state('');
  let partage = $state<string[]>([]);
  let partageInitial = $state.raw<string[]>([]);
  let retraitAConfirmer = $state(false);
  let boutonRevenir = $state<HTMLButtonElement>();
  /** Dossiers que le compte ne verra plus (un dossier désormais inclus dans son parent n'est pas perdu). */
  const retires = $derived(partageInitial.filter((d) => !estCouvert(d, partage)));
  const partageModifie = $derived(
    !!aPartager && (partage.length !== partageInitial.length || partage.some((d) => !partageInitial.includes(d))),
  );
  const sansDossier = (c: Compte) => !c.admin && !c.dossiers?.length;
  const nbSansDossier = $derived(comptes.filter(sansDossier).length);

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
      // `dossiers` est obligatoire pour un compte ordinaire et refusé pour un administrateur.
      await appelerWeb('compte_creer', {
        identifiant, motDePasse: compte.motDePasse, admin: compte.admin, ...(compte.admin ? {} : { dossiers: compte.dossiers }),
      });
      compte = compteVide();
      creation = false;
      message = `Compte « ${identifiant} » créé.`;
      await lireComptes();
      await focaliser('[data-testid="nouveau-compte"]');
    });

  async function focaliser(selecteur: string) {
    await tick();
    dialogue?.querySelector<HTMLElement>(selecteur)?.focus();
  }
  const boutonDossiers = (identifiant: string) => `[data-partage="${CSS.escape(identifiant)}"]`;

  async function ouvrirPartage(c: Compte) {
    erreur = message = '';
    aPartager = c.identifiant;
    partageInitial = c.dossiers ?? [];
    partage = [...partageInitial];
    retraitAConfirmer = false;
    await focaliser('[data-testid="modifier-partage"] [role="tree"] [tabindex="0"]');
  }

  async function fermerPartage() {
    const identifiant = aPartager;
    aPartager = '';
    retraitAConfirmer = false;
    await focaliser(boutonDossiers(identifiant));
  }

  /** Un retrait d'accès est confirmé d'abord ; toute nouvelle modification redemande la confirmation. */
  async function enregistrerPartage(confirme = false) {
    if (retires.length > 0 && !confirme) {
      retraitAConfirmer = true;
      await tick();
      boutonRevenir?.focus();
      return;
    }
    let enregistre = false;
    await agir(async () => {
      const identifiant = aPartager;
      await appelerWeb('compte_definir_dossiers', { identifiant, dossiers: partage });
      message = `Dossiers partagés avec « ${identifiant} » enregistrés.`;
      enregistre = true;
      await lireComptes();
    });
    // Après `agir` : tant qu'il est occupé, le bouton qui reprend le focus est désactivé.
    if (enregistre) await fermerPartage();
  }
  $effect(() => {
    void partage;
    retraitAConfirmer = false;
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

<dialog bind:this={dialogue} use:modale={{ ouvrirAuMontage: true, fermer, peutFermer: () => !jetonCree && !partageModifie && compte.dossiers.length === 0 }} aria-labelledby="titre-compte" data-testid="dialogue-compte">
  <h2 id="titre-compte">Compte « {moi.identifiant} »</h2>
  {#if erreur || message}
    <div class="annonce">
      {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
      {#if message}<p role="status">{message}</p>{/if}
    </div>
  {/if}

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
      {#if nbSansDossier > 0}
        <p class="signal" role="status" data-testid="comptes-sans-dossier"><Icone nom="avertissement" />
          <span>{nbSansDossier > 1 ? `${nbSansDossier} comptes n'ont` : "Un compte n'a"} aucun dossier partagé et ne {nbSansDossier > 1 ? 'voient' : 'voit'} aucun livre.</span></p>
      {/if}
      <ul class="comptes">
        {#each comptes as c (c.identifiant)}
          <li class="compte" data-compte={c.identifiant}>
            <span>{c.identifiant} <small>{c.admin ? 'administrateur, ' : ''}créé le {date(c.cree)}</small></span>
            {#if c.identifiant !== moi.identifiant}
              {#if aSupprimer === c.identifiant}
                <button type="button" class="danger" disabled={occupe} onclick={() => void supprimerCompte(c.identifiant)}>Confirmer la suppression</button>
                <button type="button" onclick={() => (aSupprimer = '')}>Annuler</button>
              {:else if aReinitialiser === c.identifiant}
                <input type="password" bind:value={motDePasseReinitialise} placeholder="Nouveau mot de passe" aria-label="Nouveau mot de passe de {c.identifiant}" autocomplete="new-password" />
                <button type="button" disabled={occupe || motDePasseReinitialise.length < MINIMUM} onclick={() => void reinitialiser(c.identifiant)}>Valider</button>
                <button type="button" onclick={() => (aReinitialiser = '')}>Annuler</button>
              {:else if aPartager !== c.identifiant}
                {#if !c.admin}
                  <button type="button" class:primaire={sansDossier(c)} disabled={occupe || partageModifie} data-partage={c.identifiant}
                    aria-label="Dossiers partagés avec {c.identifiant}" onclick={() => void ouvrirPartage(c)}>Dossiers…</button>
                {/if}
                <button type="button" onclick={() => { aReinitialiser = c.identifiant; motDePasseReinitialise = ''; }}>Mot de passe…</button>
                <button type="button" onclick={() => (aSupprimer = c.identifiant)}>Supprimer</button>
              {/if}
            {/if}
            {#if aPartager === c.identifiant}
              <div class="partage" role="group" aria-label="Dossiers partagés avec {c.identifiant}" data-testid="modifier-partage">
                <p class="discret">Cochez les dossiers que « {c.identifiant} » peut voir. Un dossier coché comprend tous ses sous-dossiers.</p>
                <ChoixDossiers bind:choisis={partage} absents={c.dossiersAbsents ?? []} etiquette="Dossiers du serveur à partager avec {c.identifiant}" desactive={occupe} />
                {#if retraitAConfirmer}
                  <div class="signal" role="alertdialog" aria-label="Confirmer le retrait d'accès" aria-describedby="texte-retrait" data-testid="confirmer-retrait">
                    <Icone nom="avertissement" />
                    <div class="corps">
                      <div id="texte-retrait">
                        <p><strong>{partage.length === 0 ? `« ${c.identifiant} » n'aura plus accès à aucun livre.` : `« ${c.identifiant} » perdra l'accès à :`}</strong></p>
                        {#if partage.length > 0}<ul>{#each retires as d (d)}<li><code>{d}</code></li>{/each}</ul>{/if}
                        <p>Les livres concernés disparaîtront tout de suite pour ce compte. Son avancement et ses listes sont gardés : ils
                          reviennent si le dossier est de nouveau partagé.</p>
                      </div>
                      <div class="ligne">
                        <button type="button" bind:this={boutonRevenir} onclick={() => { retraitAConfirmer = false; void focaliser('[data-testid="enregistrer-partage"]'); }}>Revenir</button>
                        <button type="button" class="danger" disabled={occupe} onclick={() => void enregistrerPartage(true)}>Retirer l'accès</button>
                      </div>
                    </div>
                  </div>
                {:else}
                  <div class="ligne">
                    <button type="button" class="primaire" disabled={occupe || !partageModifie} onclick={() => void enregistrerPartage()} data-testid="enregistrer-partage">Enregistrer</button>
                    <button type="button" disabled={occupe} onclick={() => void fermerPartage()}>Annuler</button>
                  </div>
                {/if}
              </div>
            {:else if c.admin}
              <small class="dossiers">Voit toute la bibliothèque.</small>
            {:else if sansDossier(c)}
              <strong class="dossiers absent"><Icone nom="avertissement" /> Aucun dossier partagé</strong>
            {:else}
              <ul class="dossiers" aria-label="Dossiers partagés avec {c.identifiant}">
                {#each c.dossiers ?? [] as d (d)}<li><Icone nom={c.dossiersAbsents?.includes(d) ? 'avertissement' : 'dossier'} /> <code>{d}</code>{#if c.dossiersAbsents?.includes(d)} <strong>introuvable</strong>{/if}</li>{/each}
              </ul>
            {/if}
          </li>
        {/each}
      </ul>
      {#if !creation}
        <div><button type="button" onclick={() => { creation = true; void focaliser('[data-testid="creer-compte"] input'); }} data-testid="nouveau-compte">Nouveau compte…</button></div>
      {:else}
        <form class="partage" onsubmit={(e) => { e.preventDefault(); void creerCompte(); }} data-testid="creer-compte">
          <strong>Nouveau compte</strong>
          <div class="ligne">
            <input type="text" bind:value={compte.identifiant} placeholder="Identifiant" aria-label="Identifiant du nouveau compte" autocomplete="off" spellcheck="false" />
            <input type="password" bind:value={compte.motDePasse} placeholder="Mot de passe ({MINIMUM} au moins)" aria-label="Mot de passe du nouveau compte" autocomplete="new-password" />
            <label><input type="checkbox" bind:checked={compte.admin} /> Administrateur</label>
          </div>
          {#if compte.admin}
            <p class="discret" data-testid="admin-voit-tout">Un administrateur voit toute la bibliothèque et gère les comptes : il n'y a pas de dossier à choisir.</p>
          {:else}
            <p class="discret">Cochez les dossiers à partager avec ce compte (un au moins). Un dossier coché comprend tous ses sous-dossiers.</p>
            <ChoixDossiers bind:choisis={compte.dossiers} etiquette="Dossiers du serveur à partager avec le nouveau compte" desactive={occupe} />
          {/if}
          <div class="ligne">
            <button type="submit" class="primaire" disabled={occupe || !compte.identifiant.trim() || compte.motDePasse.length < MINIMUM || (!compte.admin && compte.dossiers.length === 0)}>Créer le compte</button>
            <button type="button" disabled={occupe} onclick={() => { compte = compteVide(); creation = false; void focaliser('[data-testid="nouveau-compte"]'); }}>Annuler</button>
          </div>
        </form>
      {/if}
    </fieldset>
  {/if}

  <div class="pied"><button type="button" onclick={fermer}>Fermer</button></div>
</dialog>

<style>
  dialog { max-height: calc(100vh - 32px); overflow-y: auto; }
  fieldset { display: grid; gap: 8px; margin: 0 0 12px; padding: 8px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
  li { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  li > span { flex: 1 1 160px; min-width: 0; overflow-wrap: anywhere; }
  .comptes { gap: 0; }
  .compte { padding: 8px 0; border-bottom: 1px solid var(--cr-bordure); }
  .dossiers { flex-basis: 100%; min-width: 0; }
  .dossiers li { flex-wrap: nowrap; gap: 6px; color: var(--cr-texte-discret); font-size: 12px; }
  .absent { display: flex; align-items: center; gap: 6px; }
  .absent :global(svg), .signal > :global(svg) { flex: none; color: var(--cr-avertissement); }
  .partage { flex-basis: 100%; min-width: 0; display: grid; gap: 8px; padding: 10px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  .signal { display: flex; align-items: flex-start; gap: 8px; padding: 8px 10px; border: 1px solid var(--cr-avertissement); border-left-width: 4px; border-radius: var(--cr-rayon); }
  .signal .corps { flex: 1; min-width: 0; display: grid; gap: 8px; }
  /* Reste visible quand la fenêtre défile (les comptes sont en bas). */
  .annonce { position: sticky; top: -16px; z-index: 1; padding: 4px 10px; margin-bottom: 8px; background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  p { margin: 4px 0; }
  .ligne { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .alerte { display: grid; gap: 6px; padding: 8px 10px; border: 1px solid var(--cr-accent); border-radius: var(--cr-rayon); }
  code { overflow-wrap: anywhere; }
  small, .discret { color: var(--cr-texte-discret); }
  .erreur { color: var(--cr-erreur); }
  .pied { display: flex; justify-content: flex-end; }
</style>
