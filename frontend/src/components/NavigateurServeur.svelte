<script lang="ts">
  // Version web : remplace les dialogues natifs « Ouvrir », « Choisir un dossier » et « Enregistrer
  // sous » en parcourant le disque du SERVEUR (commande `lister_repertoire`, limitée aux racines
  // autorisées). Le serveur vérifie chaque chemin ; ici on ne fait qu'afficher.
  import { onMount } from 'svelte';
  import Icone from './Icone.svelte';
  import { fermerModale, modale } from '../lib/modale';
  import { capacites, type Racine } from '../lib/web/cible';
  import { appelerWeb } from '../lib/web/http';
  import type { DemandeNavigateur } from '../lib/web/etat.svelte';

  interface Props {
    demande: DemandeNavigateur;
  }
  let { demande }: Props = $props();

  interface Entree { nom: string; dossier: boolean; taille: number | null }
  interface Repertoire { chemin: string | null; parent: string | null; racines: Racine[]; entrees: Entree[] }

  // Une demande = un montage (`{#key}` dans Racine) : lecture unique des propriétés.
  // svelte-ignore state_referenced_locally
  const { genre, options, repondre } = demande;
  /** Écriture voulue : seules les racines en écriture sont proposées. */
  const ecriture = genre === 'enregistrer' || !!options.ecriture;
  let racines = $state.raw((capacites()?.racines ?? []).filter((r) => !ecriture || r.ecriture));
  /** Champ d'un script : ses emplacements ne sont pas ceux du compte. */
  const pourScript = options.pourScript ? { pourScript: true } : {};
  const extensions = (options.filtres ?? []).flatMap((f) => f.extensions).map((e) => e.replace(/^\./, '').toLowerCase());

  let dialogue = $state<HTMLDialogElement>();
  /** `null` : liste des racines. */
  let chemin = $state<string | null>(null);
  let parent = $state<string | null>(null);
  let entrees = $state<Entree[]>([]);
  let choisi = $state('');
  let nomFichier = $state('');
  let tous = $state(extensions.length === 0 || extensions.includes('*'));
  let erreur = $state('');
  let chargement = $state(false);
  let demandes = 0;

  const joindre = (dossier: string, nom: string) => `${dossier.replace(/\/+$/, '')}/${nom}`;
  const dansRacines = (c: string) => racines.some((r) => c === r.chemin || c.startsWith(`${r.chemin.replace(/\/+$/, '')}/`));
  const visibles = $derived(
    entrees.filter((e) => e.dossier || (genre !== 'dossier' && (tous || extensions.includes(e.nom.split('.').pop()!.toLowerCase())))),
  );
  /** Le serveur n'écrase jamais un fichier (`409`) : le nom est à changer. */
  const existe = $derived(genre === 'enregistrer' && entrees.some((e) => !e.dossier && e.nom === nomFichier.trim()));
  const resultat = $derived(
    chemin === null || existe ? null
      : genre === 'dossier' ? chemin
        : genre === 'enregistrer'
          ? (nomFichier.trim() && !/[/\\]/.test(nomFichier) ? joindre(chemin, nomFichier.trim()) : null)
          : choisi ? joindre(chemin, choisi) : null,
  );

  async function aller(cible: string | null): Promise<boolean> {
    const numero = ++demandes;
    // Au-dessus d'une racine (ou hors des racines utilisables) : retour à la liste des racines.
    if (cible !== null && !dansRacines(cible)) cible = null;
    erreur = '';
    choisi = '';
    if (cible === null) {
      chemin = null;
      parent = null;
      entrees = [];
      return true;
    }
    chargement = true;
    try {
      const r = await appelerWeb<Repertoire>('lister_repertoire', { chemin: cible, ...pourScript });
      if (numero !== demandes) return false;
      chemin = r.chemin ?? cible;
      parent = r.parent;
      entrees = [...r.entrees].sort((a, b) => Number(b.dossier) - Number(a.dossier) || a.nom.localeCompare(b.nom, 'fr', { numeric: true }));
      return true;
    } catch (e) {
      if (numero === demandes) erreur = String(e);
      return false;
    } finally {
      if (numero === demandes) chargement = false;
    }
  }

  function terminer(valeur: string | null) {
    fermerModale(dialogue);
    repondre(valeur);
  }

  function ouvrirEntree(e: Entree) {
    if (e.dossier) void aller(joindre(chemin!, e.nom));
    else if (genre === 'enregistrer') nomFichier = e.nom;
    else choisi = e.nom;
  }

  onMount(() => {
    void (async () => {
      if (options.pourScript) {
        racines = [];
        chargement = true;
        try {
          racines = (await appelerWeb<Repertoire>('lister_repertoire', { chemin: null, ...pourScript })).racines.filter((r) => !ecriture || r.ecriture);
        } catch (e) {
          erreur = String(e);
          return;
        } finally {
          chargement = false;
        }
      }
      const initial = options.cheminInitial?.trim() ?? '';
      let depart = initial;
      if (genre === 'enregistrer' && initial) {
        const i = initial.lastIndexOf('/');
        nomFichier = initial.slice(i + 1);
        depart = i > 0 ? initial.slice(0, i) : '';
      }
      if (depart && dansRacines(depart) && (await aller(depart))) return;
      await aller(racines.length === 1 ? racines[0].chemin : null);
    })();
  });
</script>

<dialog bind:this={dialogue} use:modale={{ ouvrirAuMontage: true, fermer: () => terminer(null) }} aria-labelledby="titre-navigateur" data-testid="navigateur-serveur">
  <h2 id="titre-navigateur">{options.titre ?? (genre === 'dossier' ? 'Choisir un dossier' : genre === 'enregistrer' ? 'Enregistrer sous' : 'Ouvrir un fichier')}</h2>
  <p class="discret">Dossiers du serveur ComicRust.</p>

  <div class="barre">
    <button type="button" onclick={() => void aller(parent)} disabled={chemin === null} title="Dossier parent"><Icone nom="fleche-gauche" /> Remonter</button>
    <code title={chemin ?? ''}>{chemin ?? 'Emplacements autorisés'}</code>
  </div>

  <ul aria-busy={chargement}>
    {#if chemin === null}
      {#each racines as r (r.chemin)}
        <li><button type="button" onclick={() => void aller(r.chemin)}>
          <Icone nom="dossier" /> <span>{r.libelle}</span> <small>{r.chemin}{r.ecriture ? '' : ' (lecture seule)'}</small>
        </button></li>
      {:else}
        <li class="discret">Aucun emplacement {ecriture ? 'en écriture ' : ''}n'est déclaré sur le serveur.</li>
      {/each}
    {:else}
      {#each visibles as e (e.nom)}
        <li><button type="button" class:choisi={!e.dossier && (choisi || nomFichier) === e.nom} onclick={() => ouvrirEntree(e)}
          ondblclick={() => { if (!e.dossier && resultat) terminer(resultat); }}>
          <Icone nom={e.dossier ? 'dossier' : 'livre-ouvert'} /> <span>{e.nom}</span>
          {#if !e.dossier && e.taille !== null}<small>{e.taille < 1048576 ? `${Math.ceil(e.taille / 1024)} Ko` : `${(e.taille / 1048576).toLocaleString('fr-FR', { maximumFractionDigits: 1 })} Mo`}</small>{/if}
        </button></li>
      {:else}
        <li class="discret">{chargement ? 'Lecture…' : genre === 'dossier' ? 'Aucun sous-dossier.' : 'Aucun fichier à afficher.'}</li>
      {/each}
    {/if}
  </ul>

  {#if genre !== 'dossier' && extensions.length > 0 && !extensions.includes('*')}
    <label class="ligne"><input type="checkbox" bind:checked={tous} /> Afficher tous les fichiers</label>
  {/if}
  {#if genre === 'enregistrer'}
    <label class="ligne">Nom du fichier <input type="text" bind:value={nomFichier} spellcheck="false" autocomplete="off" /></label>
    {#if existe}<p class="erreur" role="alert">Ce fichier existe déjà : choisissez un autre nom.</p>{/if}
  {/if}
  {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}

  <div class="pied">
    <button type="button" onclick={() => terminer(null)}>Annuler</button>
    <button type="button" class="primaire" disabled={!resultat || chargement} onclick={() => terminer(resultat)} data-testid="navigateur-valider">
      {genre === 'dossier' ? 'Choisir ce dossier' : genre === 'enregistrer' ? 'Enregistrer' : 'Ouvrir'}
    </button>
  </div>
</dialog>

<style>
  .barre { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
  code { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  ul { list-style: none; margin: 0 0 8px; padding: 4px; height: min(320px, 45vh); overflow-y: auto; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  li button { width: 100%; display: flex; align-items: center; gap: 8px; text-align: left; border: 0; background: none; }
  li button span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  li button.choisi { background: var(--cr-fond-selection); }
  small, .discret { color: var(--cr-texte-discret); }
  .ligne { display: flex; align-items: center; gap: 8px; margin-bottom: 8px; }
  .ligne input[type='text'] { flex: 1; min-width: 0; }
  .erreur { color: var(--cr-erreur); }
  .pied { display: flex; justify-content: flex-end; gap: 8px; }
</style>
