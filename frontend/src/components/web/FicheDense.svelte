<script lang="ts">
  // Panneau de fiche de la disposition « tableau dense » : le panneau de détails commun, plus les pages du
  // livre et les informations de son fichier. L'extraction part d'ici, sans ouvrir le lecteur.
  import { type ComponentProps } from 'svelte';
  import Icone from '../Icone.svelte';
  import PanneauDetails from '../PanneauDetails.svelte';
  import DialogExtraction from '../DialogExtraction.svelte';
  import { detailLivre, fermerPages, lirePages, messageErreur, urlImagePage, type LivreDetail, type LivreOuvert, type PagesLivre } from '../../lib/api';
  import { dateCourte } from '../../lib/colonnes';
  import { toasts } from '../../lib/toast.svelte';
  import { racineExtraction } from '../../lib/web/pagesExtraites';

  type Details = ComponentProps<typeof PanneauDetails>;
  interface Props {
    details: Details;
  }
  let { details }: Props = $props();

  type Onglet = 'fiche' | 'pages' | 'fichier';
  const ONGLETS: Array<{ id: Onglet; nom: string }> = [{ id: 'fiche', nom: 'Fiche' }, { id: 'pages', nom: 'Pages' }, { id: 'fichier', nom: 'Fichier' }];
  let onglet = $state<Onglet>('fiche');

  /** Les onglets « Pages » et « Fichier » ne valent que pour un livre ; une pile n'a que sa fiche. */
  const livre = $derived(details.piles ? undefined : details.livre);
  const id = $derived(livre?.fichier ? livre.id : undefined);
  const actif = $derived<Onglet>(livre ? onglet : 'fiche');

  let detail = $state.raw<LivreDetail | null>(null);
  let pages = $state.raw<PagesLivre | null>(null);
  let erreur = $state('');
  $effect(() => {
    const cible = livre?.id;
    const quoi = actif;
    void details.rafraichir;
    detail = null;
    erreur = '';
    if (!cible || quoi !== 'fichier') return;
    let perime = false;
    detailLivre(cible).then((d) => { if (!perime) detail = d; }, (e) => { if (!perime) erreur = messageErreur(e); });
    return () => { perime = true; };
  });
  $effect(() => {
    const cible = id;
    pages = null;
    if (!cible || actif !== 'pages') return;
    let perime = false;
    let jeton = '';
    // Parcours rapide du tableau aux flèches : seul le livre sur lequel on s'arrête est ouvert.
    const attente = setTimeout(() => {
      erreur = '';
      lirePages(cible).then((p) => {
        if (perime) return void fermerPages(p.jeton).catch(() => {});
        jeton = p.jeton;
        pages = p;
      }, (e) => { if (!perime) erreur = messageErreur(e); });
    }, 250);
    return () => {
      perime = true;
      clearTimeout(attente);
      if (jeton) void fermerPages(jeton).catch(() => {});
    };
  });

  // ── Extraction ──
  /** Pages lues comme par l'onglet Pages, pas par le lecteur : extraire n'est pas lire (avancement, récents). */
  let ouvert = $state.raw<PagesLivre | null>(null);
  let ouverture = $state(false);
  const visibles = $derived(ouvert ? ouvert.pages.map((p, i) => (p.supprimee ? -1 : i)).filter((i) => i >= 0) : []);
  async function extraire() {
    if (!id || ouverture) return;
    ouverture = true;
    try {
      ouvert = await lirePages(id);
    } catch (e) {
      toasts.erreur(`Extraction impossible : ${messageErreur(e)}`, { cle: 'action' });
    } finally {
      ouverture = false;
    }
  }
  function finir() {
    const o = ouvert;
    ouvert = null;
    if (o) void fermerPages(o.jeton).catch(() => {});
  }

  function clavierOnglets(e: KeyboardEvent) {
    const k = ONGLETS.findIndex((o) => o.id === actif);
    const n = e.key === 'ArrowRight' ? k + 1 : e.key === 'ArrowLeft' ? k + ONGLETS.length - 1 : -1;
    if (n < 0 || !livre) return;
    e.preventDefault();
    onglet = ONGLETS[n % ONGLETS.length].id;
    document.getElementById(`onglet-fiche-${onglet}`)?.focus();
  }

  const taille = (o?: number) => (!o ? undefined : o >= 1048576 ? `${(o / 1048576).toLocaleString('fr-FR', { maximumFractionDigits: 1 })} Mo` : `${Math.round(o / 1024)} Ko`);
  const infosFichier = $derived.by(() => {
    const d = detail;
    if (!d) return [];
    const nom = d.fichier?.split(/[\\/]/).pop();
    const l: Array<[string, string | undefined]> = [
      ['Nom', nom], ['Dossier', nom ? d.fichier!.slice(0, -nom.length - 1) : undefined], ['Format', nom?.includes('.') ? nom.split('.').pop()!.toUpperCase() : undefined],
      ['Taille', taille(d.tailleFichier)], ['Pages', d.pages ? String(d.pages) : undefined], ['Ajouté le', dateCourte(livre?.ajoute)],
      ['État', d.sansCorrespondance ? 'Aucun dossier relié' : d.manquant ? 'Fichier manquant' : d.fichierPresent ? 'Présent' : 'Inaccessible pour le moment'],
    ];
    return l.filter((x): x is [string, string] => !!x[1]);
  });
</script>

<div class="fiche-dense" style:width="{details.largeur ?? 320}px" data-testid="fiche-dense">
  <div class="onglets" role="tablist" aria-label="Fiche du livre" tabindex="-1" onkeydown={clavierOnglets}>
    {#each ONGLETS as o (o.id)}
      <button type="button" role="tab" id="onglet-fiche-{o.id}" aria-selected={actif === o.id} aria-controls="contenu-fiche" tabindex={actif === o.id ? 0 : -1}
        class:actif={actif === o.id} disabled={!livre && o.id !== 'fiche'} onclick={() => (onglet = o.id)} data-testid="onglet-fiche-{o.id}">{o.nom}</button>
    {/each}
  </div>
  <div id="contenu-fiche" class="contenu" role="tabpanel" aria-labelledby="onglet-fiche-{actif}">
    {#if actif === 'fiche'}
      <PanneauDetails {...details} />
    {:else}
      <div class="interieur">
        {#if erreur}<p class="erreur" role="alert">{erreur}</p>{/if}
        {#if actif === 'pages'}
          {#if !id}<p class="discret">Fiche sans fichier : aucune page à montrer.</p>
          {:else if pages}
            <p class="discret">{pages.pages.length.toLocaleString('fr-FR')} page{pages.pages.length > 1 ? 's' : ''}</p>
            <ol class="pages" data-testid="pages-fiche">
              {#each pages.pages as p, i (i)}
                <li><img src={urlImagePage(pages, p, 160)} alt="Page {i + 1}" loading="lazy" decoding="async" draggable="false" /><span aria-hidden="true">{i + 1}</span></li>
              {/each}
            </ol>
          {:else if !erreur}<p class="discret" role="status">Lecture des pages…</p>{/if}
        {:else if detail}
          <dl>{#each infosFichier as [nom, valeur] (nom)}<dt>{nom}</dt><dd>{valeur}</dd>{/each}</dl>
        {:else if !erreur}<p class="discret" role="status">Chargement…</p>{/if}
      </div>
    {/if}
  </div>
  {#if id && racineExtraction()}
    <div class="bas">
      <button type="button" onclick={() => void extraire()} disabled={ouverture} data-testid="fiche-extraire"><Icone nom="telecharger" /> {ouverture ? 'Ouverture…' : 'Extraire des pages…'}</button>
    </div>
  {/if}
</div>
{#if ouvert}
  <DialogExtraction livre={ouvert as unknown as LivreOuvert} {visibles} affichees={[]} onfermer={finir} />
{/if}

<style>
  .fiche-dense { flex: none; max-width: 60vw; min-height: 0; display: flex; flex-direction: column; background: var(--cr-fond-panneau); border-left: 1px solid var(--cr-bordure); }
  .onglets { flex: none; display: flex; gap: 4px; padding: 10px 14px 0; }
  .onglets button { padding: 5px 12px; border-color: transparent; background: none; color: var(--cr-texte-discret); }
  .onglets button.actif { background: var(--cr-fond-survol); color: var(--cr-texte); font-weight: 600; }
  .contenu { flex: 1; min-height: 0; display: flex; }
  .contenu > :global(.panneau) { width: auto !important; max-width: none; flex: 1; min-width: 0; border: 0; }
  .interieur { flex: 1; min-width: 0; overflow-y: auto; padding: 14px; }
  p { margin: 0 0 10px; }
  .discret { color: var(--cr-texte-discret); }
  .erreur { color: var(--cr-erreur); overflow-wrap: anywhere; }
  .pages { list-style: none; margin: 0; padding: 0; display: grid; grid-template-columns: repeat(auto-fill, minmax(78px, 1fr)); gap: 10px; }
  .pages li { display: grid; gap: 2px; text-align: center; font-size: 12px; color: var(--cr-texte-discret); content-visibility: auto; contain-intrinsic-size: auto 134px; }
  .pages img { width: 100%; aspect-ratio: 2 / 3; object-fit: contain; border-radius: 4px; background: var(--cr-fond-survol); }
  dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 6px 12px; margin: 0; }
  dt { color: var(--cr-texte-discret); }
  dd { margin: 0; overflow-wrap: anywhere; }
  .bas { flex: none; padding: 10px 14px; border-top: 1px solid var(--cr-bordure); }
  .bas button { width: 100%; padding: 8px 12px; color: var(--app-accent-lisible); font-weight: 600; }
  @media (forced-colors: active) { .onglets button.actif { outline: 2px solid Highlight; } }
</style>
