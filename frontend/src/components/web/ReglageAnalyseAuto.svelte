<script lang="ts">
  // Réglages : analyse périodique des dossiers par le serveur, pour la bibliothèque du compte et, si administrateur,
  // pour la bibliothèque commune. Enregistré tout de suite.
  import Icone from '../Icone.svelte';
  import { analyseAuto, duree, FREQUENCES, heureDe, heureDifferente, quand, resultat, type BibliothequeAnalysee, type EtatBibliotheque, type Frequence } from '../../lib/web/analyseAuto.svelte';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import { enPhrase } from '../../lib/web/scriptsWeb.svelte';

  const HEURE = '03:00';
  const e = $derived(analyseAuto.etat);
  const reglable = $derived(analyseAuto.visibles.some((v) => v.b.disponible));

  /** Heure saisie : enregistrée une fois la frappe finie (chaque chiffre du champ est un changement). */
  let minuterie: ReturnType<typeof setTimeout> | undefined;
  let saisie: { id: BibliothequeAnalysee; heure: string } | null = null;
  function saisirHeure(id: BibliothequeAnalysee, heure: string) {
    clearTimeout(minuterie);
    saisie = heure ? { id, heure } : null;
    if (saisie) minuterie = setTimeout(enregistrerHeure, 1200);
  }
  function enregistrerHeure() {
    clearTimeout(minuterie);
    const s = saisie;
    saisie = null;
    if (s && e?.[s.id]?.planification.heure !== s.heure) void analyseAuto.definir(s.id, { frequence: 'quotidienne', heure: s.heure });
  }
  $effect(() => () => enregistrerHeure());
  function choisir(id: BibliothequeAnalysee, b: EtatBibliotheque, frequence: Frequence) {
    clearTimeout(minuterie);
    saisie = null;
    void analyseAuto.definir(id, { frequence, heure: frequence === 'quotidienne' ? (b.planification.heure ?? HEURE) : null });
  }
  const enClair = (b: EtatBibliotheque) => {
    const f = FREQUENCES.find((x) => x.id === b.planification.frequence)!.nom;
    return b.planification.frequence === 'quotidienne' ? `${f} à ${b.planification.heure}` : f;
  };
</script>

{#if e && analyseAuto.visibles.length}
  <fieldset data-testid="reglage-analyse-auto">
    <legend>Analyse automatique des dossiers</legend>
    {#if reglable}<p class="discret">Le serveur cherche de lui-même les livres ajoutés, modifiés ou déplacés, même sans page ouverte.</p>{/if}
    {#each analyseAuto.visibles as { id, nom, b } (id)}
      <section aria-labelledby="titre-auto-{id}" data-testid="analyse-auto-{id}">
        <h3 id="titre-auto-{id}">{nom}</h3>
        {#if !b.disponible}
          <p data-testid="auto-motif">{enPhrase(b.motif ?? 'L\'analyse automatique n\'est pas possible pour cette bibliothèque.')}</p>
        {:else}
          {#if b.modifiable}
            <div class="choix">
              <label>Analyser
                <select value={b.planification.frequence} disabled={analyseAuto.enregistrement === id} onchange={(x) => choisir(id, b, x.currentTarget.value as Frequence)} data-testid="auto-frequence">
                  {#each FREQUENCES as f (f.id)}<option value={f.id}>{f.nom}</option>{/each}
                </select>
              </label>
              {#if b.planification.frequence === 'quotidienne'}
                <label>à <input type="time" value={b.planification.heure ?? HEURE} required oninput={(x) => saisirHeure(id, x.currentTarget.value)} onblur={enregistrerHeure} data-testid="auto-heure" /></label>
              {/if}
            </div>
            {#if id === 'commune'}<p class="discret">Un seul réglage pour tout le serveur, partagé par les administrateurs.</p>{/if}
          {:else}
            <p>{enClair(b)} <span class="discret">(réglé par un administrateur)</span></p>
          {/if}
          {#if b.etat !== 'inactive'}
            <p role="status" data-testid="auto-prochain">
              {#if b.etat === 'enCours'}<strong>Analyse en cours…</strong>
              {:else if b.etat === 'attente'}En attente{b.attente ? ` : ${b.attente.replace(/\.$/, '')}` : ''}.{#if b.prochain}{' '}Nouvel essai {quand(b.prochain, e.fuseau.maintenant)}.{/if}
              {:else if b.prochain}Prochain passage : <strong>{quand(b.prochain, e.fuseau.maintenant)}</strong>{/if}
            </p>
          {/if}
          {#if b.dernier}
            {@const d = b.dernier}
            {@const sautes = d.dossiersSautes ?? []}
            {@const nb = sautes.length + (d.autresSautes ?? 0)}
            <div class="dernier" data-testid="auto-dernier">
              <p>Dernier passage : {quand(d.debut, e.fuseau.maintenant)}, en {duree(d.dureeSecondes)}.
                {#if d.resultat === 'echec'}<span class="erreur">Échec.</span>{:else if d.resultat === 'interrompue'}Interrompu, il reprendra.{/if}
                {#if d.resultat && d.resultat !== 'echec'}{resultat(d)}.{/if}</p>
              {#if d.message}<p class={d.resultat === 'echec' ? 'erreur' : 'discret'}>{enPhrase(d.message)}</p>{/if}
              {#if d.ignores}<p class="discret" data-testid="auto-ignores">{d.ignores > 1 ? `${d.ignores.toLocaleString('fr-FR')} livres retirés de la bibliothèque sont laissés de côté` : 'Un livre retiré de la bibliothèque est laissé de côté'}. Pour les reprendre, lancez le scan depuis « Dossiers surveillés ».</p>{/if}
              {#if nb}
                <div class="sautes" role="note" data-testid="auto-sautes">
                  <p><Icone nom="avertissement" /> <strong>{nb > 1 ? `${nb.toLocaleString('fr-FR')} dossiers sautés` : 'Un dossier sauté'}</strong></p>
                  <ul>
                    {#each sautes as s (s.dossier)}<li><code>{s.dossier}</code><span>{enPhrase(s.message)}</span></li>{/each}
                  </ul>
                  {#if d.autresSautes}<p class="discret">Et {d.autresSautes.toLocaleString('fr-FR')} autre{d.autresSautes > 1 ? 's' : ''}.</p>{/if}
                  <p class="discret">Par prudence, aucun de leurs livres n'est marqué manquant. Si les fichiers ont vraiment été supprimés, lancez le scan depuis « Dossiers surveillés ».</p>
                </div>
              {/if}
            </div>
          {/if}
        {/if}
      </section>
    {/each}
    {#if reglable}
      <p class="discret" data-testid="auto-fuseau">Heure du serveur : {heureDe(e.fuseau.maintenant)}{e.fuseau.nom ? ` (${e.fuseau.nom})` : ' (UTC)'}.
        {#if heureDifferente(e.fuseau.maintenant)}Elle diffère de celle de cet appareil{baseCompte.admin ? ' : le fuseau du serveur se règle avec la variable TZ' : ''}.{/if}</p>
    {/if}
    {#if analyseAuto.erreur}<p class="erreur" role="alert">{analyseAuto.erreur}</p>{/if}
  </fieldset>
{/if}

<style>
  fieldset { display: grid; gap: 10px; margin: 12px 0; padding: 8px 12px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); min-width: 0; }
  legend { padding: 0 4px; font-weight: 600; }
  section { display: grid; gap: 6px; min-width: 0; }
  section + section { padding-top: 10px; border-top: 1px solid var(--cr-bordure); }
  h3 { margin: 0; font-size: 14px; }
  p { margin: 0; overflow-wrap: anywhere; }
  .discret { color: var(--cr-texte-discret); font-size: 12.5px; }
  .choix { display: flex; flex-wrap: wrap; align-items: center; gap: 8px 12px; }
  .choix label { display: flex; align-items: center; gap: 8px; }
  input[type='time'] { font: inherit; color: var(--cr-texte); background: var(--cr-fond); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); padding: 4px 8px; color-scheme: inherit; }
  .dernier, .sautes { display: grid; gap: 6px; min-width: 0; }
  .sautes { padding: 8px 10px; border: 1px solid var(--cr-avertissement); border-radius: var(--cr-rayon); }
  .sautes > p:first-child { display: flex; align-items: flex-start; gap: 6px; }
  .sautes > p:first-child :global(svg) { flex: none; margin-top: 2px; color: var(--cr-avertissement); }
  ul { list-style: none; margin: 0; padding: 0; display: grid; gap: 6px; max-height: 220px; overflow-y: auto; }
  li { display: grid; gap: 1px; }
  li span { font-size: 12.5px; }
  code { font-family: ui-monospace, Consolas, monospace; font-size: 12.5px; overflow-wrap: anywhere; }
  .erreur { color: var(--cr-erreur); }
</style>
