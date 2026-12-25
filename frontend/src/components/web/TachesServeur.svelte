<script lang="ts">
  // Encadré « Tâches du serveur » de la disposition « tableau dense » : s'affiche dès qu'un travail est en
  // cours, se replie, et reste accessible par l'horloge de la barre d'icônes.
  import Icone from '../Icone.svelte';
  import { analyseAuto, quand, resultat } from '../../lib/web/analyseAuto.svelte';
  import { taches } from '../../lib/web/taches.svelte';

  // Repli à la main : jusqu'à la fin des tâches ; une ouverture à la main, jusqu'à la fermeture.
  $effect(() => {
    if (taches.nombre === 0 && taches.voulu === false) taches.voulu = null;
  });
</script>

{#if taches.affichees}
  <section class="taches" aria-labelledby="titre-taches" data-testid="taches-serveur">
    <header>
      <h2 id="titre-taches">Tâches du serveur</h2>
      <span class="discret" role="status">{taches.nombre ? `${taches.nombre} en cours` : 'Aucune en cours'}</span>
      <button type="button" onclick={() => (taches.voulu = taches.nombre ? false : null)} aria-label="Replier les tâches" title="Replier"><Icone nom="bas" /></button>
    </header>
    {#each taches.liste as t (t.id)}
      <div class="tache" data-testid="tache-{t.id}">
        <p title="{t.nom} · {t.detail}"><strong>{t.nom}</strong> · {t.detail}</p>
        <div class="piste" class:inconnue={t.part === undefined} role="progressbar" aria-label="{t.nom}, {t.detail}" aria-valuemin="0" aria-valuemax="100"
          aria-valuenow={t.part === undefined ? undefined : Math.round(t.part * 100)}><div style:width="{t.part === undefined ? 30 : t.part * 100}%"></div></div>
        {#if t.arreter}<button type="button" class="arret" onclick={t.arreter} disabled={t.arretDemande} aria-label="Arrêter : {t.nom}">{t.arretDemande ? 'Arrêt…' : 'Arrêter'}</button>{/if}
      </div>
    {:else}
      <p class="discret vide">Vos extractions, scans et scripts apparaîtront ici.</p>
    {/each}
    {#each analyseAuto.visibles as { id, nom, b } (id)}
      {@const m = analyseAuto.etat!.fuseau.maintenant}
      {#if b.disponible && b.etat !== 'inactive' && b.etat !== 'enCours'}
        {@const d = b.dernier}
        {@const sautes = (d?.dossiersSautes?.length ?? 0) + (d?.autresSautes ?? 0)}
        <div class="auto" data-testid="tache-auto-{id}">
          <p><strong>Analyse automatique</strong> · {nom.toLowerCase()}</p>
          <p>{b.etat === 'attente' ? `En attente${b.attente ? ` : ${b.attente.replace(/\.$/, '')}` : ''}` : 'Prochain passage'}{#if b.prochain}{b.etat === 'attente' ? ', nouvel essai ' : ' '}{quand(b.prochain, m)}{/if}</p>
          {#if d}<p>Dernier passage {quand(d.debut, m)}{#if d.resultat}{' : '}{d.resultat === 'echec' ? 'échec' : resultat(d).replace(/^R/, 'r')}{/if}</p>{/if}
          {#if sautes}<p class="alerte"><Icone nom="avertissement" /> {sautes > 1 ? `${sautes.toLocaleString('fr-FR')} dossiers sautés` : 'Un dossier sauté'} (détail dans les réglages)</p>{/if}
        </div>
      {/if}
    {/each}
  </section>
{/if}

<style>
  .taches {
    position: absolute; left: 16px; bottom: 14px; z-index: 15; width: min(400px, calc(100% - 32px)); max-height: 50%; overflow-y: auto; padding: 10px 14px 12px;
    background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: 12px; box-shadow: var(--cr-ombre-forte);
  }
  header { display: flex; align-items: center; gap: 10px; margin-bottom: 6px; }
  h2 { flex: 1; margin: 0; font-size: 14px; }
  header button { border: 0; background: none; padding: 4px 6px; }
  p { margin: 0; }
  .discret { color: var(--cr-texte-discret); }
  .vide, header .discret { font-size: 12.5px; }
  .tache { display: grid; grid-template-columns: minmax(0, 1fr) auto; align-items: center; gap: 4px 10px; padding: 4px 0; }
  .tache p { grid-column: 1 / -1; font-size: 12.5px; color: var(--cr-texte-discret); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .tache strong { color: var(--cr-texte); font-weight: 600; }
  .auto { margin-top: 6px; padding-top: 8px; border-top: 1px solid var(--cr-bordure); font-size: 12.5px; color: var(--cr-texte-discret); display: grid; gap: 2px; }
  .auto strong { color: var(--cr-texte); font-weight: 600; }
  .alerte { display: flex; align-items: center; gap: 6px; color: var(--cr-texte); }
  .alerte :global(svg) { flex: none; color: var(--cr-avertissement); }
  .piste { height: 6px; overflow: hidden; border-radius: 3px; background: var(--cr-lecture-piste); }
  .piste:last-child { grid-column: 1 / -1; }
  .piste > div { height: 100%; border-radius: 3px; background: var(--cr-accent); transition: width 0.2s linear; }
  .inconnue > div { animation: va-et-vient 1.4s ease-in-out infinite alternate; }
  .arret { padding: 1px 8px; font-size: 12px; }
  @keyframes va-et-vient { from { margin-left: 0; } to { margin-left: 70%; } }
  @media (forced-colors: active) { .piste { border: 1px solid CanvasText; } .piste > div { background: Highlight; } }
</style>
