<script lang="ts">
  // « Gérer les scripts… » ▸ « Mises à jour » : scripts fournis, livrés avec le serveur ou installés depuis GitHub.
  import Icone from '../Icone.svelte';
  import { majScriptsWeb as maj, type ChangementLot } from '../../lib/web/majScripts.svelte';

  let confirmer = $state(false);
  void maj.charger();

  const ETATS: Record<ChangementLot['etat'], string> = { miseAJour: 'modifié', nouveau: 'nouveau', retire: 'retiré' };
  const compte = $derived.by(() => {
    const n = (e: ChangementLot['etat']) => maj.verif?.changements.filter((c) => c.etat === e).length ?? 0;
    const s = (k: number) => (k > 1 ? 's' : '');
    const [m, a, r] = [n('miseAJour'), n('nouveau'), n('retire')];
    return [m && `${m} fichier${s(m)} modifié${s(m)}`, a && `${a} nouveau${a > 1 ? 'x' : ''}`, r && `${r} retiré${s(r)}`].filter(Boolean).join(', ');
  });
  const attente = $derived(maj.occupation === 'recherche' ? 'Recherche sur GitHub…' : maj.occupation === 'installation' ? 'Téléchargement et vérification des scripts… Vous pouvez fermer cette fenêtre.' : 'Retour aux scripts livrés avec le serveur…');
</script>

<div class="maj" data-testid="maj-scripts-web">
  <p class="discret">Les scripts fournis se mettent à jour depuis GitHub, sans changer d'image Docker. Vos scripts personnels et vos réglages ne sont pas touchés.</p>
  {#if maj.etat}
    <dl>
      <dt>En service</dt>
      <dd data-testid="maj-en-service">{maj.etat.versionInstallee ?? 'version inconnue'} <span class="discret">({maj.etat.source === 'image' ? 'livrée avec l\'image Docker' : 'installée depuis GitHub'})</span></dd>
      {#if maj.etat.source === 'miseAJour'}<dt>Dans l'image Docker</dt><dd data-testid="maj-image">{maj.etat.versionImage ?? 'version inconnue'}</dd>{/if}
    </dl>
    {#if maj.etat.avis}<p class="avis" role="note" data-testid="maj-avis"><Icone nom="avertissement" /> <span>{maj.etat.avis}</span></p>{/if}
  {/if}

  {#if maj.occupation}
    <div class="attente" role="status">
      <p>{attente}</p>
      <div class="piste" role="progressbar" aria-label={attente}><div></div></div>
    </div>
  {/if}
  {#if maj.erreur}<p class="erreur" role="alert" data-testid="maj-erreur">{maj.erreur}</p>{/if}
  {#if maj.message}<p class="ok" role="status" data-testid="maj-message"><Icone nom="coche" /> <span>{maj.message}</span></p>{/if}

  {#if maj.verif}
    {@const v = maj.verif}
    {#if v.lotPlusAncien}
      <p role="status" data-testid="maj-a-jour">Les scripts en service sont plus récents que ceux publiés ({v.versionLot}) : rien à installer.</p>
    {:else if v.scriptsAJour}
      <p class="ok" role="status" data-testid="maj-a-jour"><Icone nom="coche" /> <span>Les scripts sont à jour.</span></p>
    {:else}
      <section aria-label="Mise à jour disponible" data-testid="maj-disponible">
        <p><strong>Version {v.versionLot} disponible</strong>{#if compte}<span class="discret">{' : '}{compte}</span>{/if}</p>
        {#if v.changements.length}
          <details open={v.changements.length <= 8}>
            <summary>Fichiers concernés</summary>
            <ul>
              {#each v.changements as c (c.chemin)}<li><span class="etat {c.etat}">{ETATS[c.etat]}</span> <code>{c.chemin}</code></li>{/each}
            </ul>
          </details>
        {/if}
        <button type="button" class="principal" disabled={!!maj.occupation} onclick={() => void maj.installer()} data-testid="maj-installer">Mettre à jour</button>
      </section>
    {/if}
  {/if}

  <div class="boutons">
    <button type="button" disabled={!!maj.occupation} onclick={() => { confirmer = false; void maj.rechercher(); }} data-testid="maj-rechercher"><Icone nom="relire" /> Rechercher une mise à jour</button>
    {#if maj.etat?.source === 'miseAJour' && !confirmer}
      <button type="button" disabled={!!maj.occupation} onclick={() => (confirmer = true)} data-testid="maj-revenir">Revenir aux scripts de l'image…</button>
    {/if}
  </div>
  {#if confirmer && maj.etat?.source === 'miseAJour'}
    <div class="confirmation" role="alertdialog" aria-label="Revenir aux scripts de l'image">
      <p>Remettre en service la version {maj.etat.versionImage ?? 'livrée avec l\'image'} ? La version installée depuis GitHub sera retirée. Vos réglages sont gardés.</p>
      <div class="boutons">
        <button type="button" onclick={() => (confirmer = false)}>Annuler</button>
        <button type="button" class="principal" onclick={() => { confirmer = false; void maj.revenir(); }} data-testid="maj-confirmer-retour">Revenir à cette version</button>
      </div>
    </div>
  {/if}
</div>

<style>
  .maj, section, .attente, .confirmation { display: grid; gap: 10px; justify-items: start; }
  p { margin: 0; overflow-wrap: anywhere; }
  .discret { color: var(--cr-texte-discret); }
  dl { display: grid; grid-template-columns: max-content minmax(0, 1fr); gap: 4px 14px; margin: 0; }
  dt { color: var(--cr-texte-discret); }
  dd { margin: 0; overflow-wrap: anywhere; }
  section, .confirmation { width: 100%; box-sizing: border-box; padding: 10px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); }
  .avis, .ok { display: flex; align-items: flex-start; gap: 6px; }
  .avis :global(svg), .ok :global(svg) { flex: none; margin-top: 2px; }
  .avis :global(svg) { color: var(--cr-avertissement); }
  .erreur { color: var(--cr-erreur); white-space: pre-wrap; }
  .attente { width: 100%; }
  .piste { width: 100%; height: 6px; overflow: hidden; border-radius: 3px; background: var(--cr-lecture-piste); }
  .piste > div { width: 30%; height: 100%; border-radius: 3px; background: var(--cr-accent); animation: va-et-vient 1.4s ease-in-out infinite alternate; }
  @keyframes va-et-vient { from { margin-left: 0; } to { margin-left: 70%; } }
  details { width: 100%; }
  summary { cursor: pointer; }
  ul { list-style: none; margin: 6px 0 0; padding: 0; display: grid; gap: 4px; max-height: 240px; overflow-y: auto; }
  code { font-family: ui-monospace, Consolas, monospace; font-size: 12.5px; overflow-wrap: anywhere; }
  .etat { display: inline-block; min-width: 58px; text-align: center; font-size: 11.5px; padding: 0 6px; border: 1px solid var(--cr-bordure); border-radius: 999px; }
  .etat.nouveau, .etat.miseAJour { border-color: var(--cr-accent); }
  .etat.retire { color: var(--cr-texte-discret); }
  .boutons { display: flex; flex-wrap: wrap; gap: 8px; }
  .principal { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
  @media (forced-colors: active) { .piste { border: 1px solid CanvasText; } .piste > div { background: Highlight; } }
</style>
