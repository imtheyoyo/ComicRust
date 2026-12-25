<script lang="ts">
  // « Gérer les scripts… » (comme scripts_manager_window de la version egui) : Python trouvé ou
  // erreur lisible, avertissements de lecture des scripts, case « Exécuter les scripts
  // automatiques » (désactivée par défaut), Recharger, liste des scripts (nom, description, hooks,
  // actif), configuration (hook ConfigScript) ou réglages enregistrés (secrets masqués : un
  // réglage secret est toujours un champ mot de passe, même non défini, avec un bouton pour
  // afficher la saisie), journal des automatismes (événement scripts:auto) et, depuis tauri-v1.0.6,
  // onglet « Mises à jour » des scripts d'exemple (docs/tauri/ipc-scripts-maj.md).
  import Icone from './Icone.svelte';
  import {
    CLE_SECRETS, imageScriptSure, messageErreur, scriptReglagesEcrire, scriptReglagesLire, SECRET_MASQUE, type HookScript, type InfoScript,
  } from '../lib/api';
  import { modale } from '../lib/modale';
  import { scripts } from '../lib/scripts.svelte';
  import { enKo, LIBELLES_ETAT, majScripts } from '../lib/scriptsMaj.svelte';
  // web:debut
  import { capacites, MODE_WEB } from '../lib/web/cible';
  import MajScripts from './web/MajScripts.svelte';
  import { majScriptsPossible } from '../lib/web/majScripts.svelte';
  const protection = capacites()?.scripts;
  // web:fin

  const HOOKS: Record<HookScript, string> = {
    Books: 'Livres choisis', Library: 'Bibliothèque', Editor: 'Fenêtre Infos', ConfigScript: 'Configuration',
    BookOpened: 'Livre ouvert (auto)', BookClosed: 'Livre fermé (auto)', NewBooks: 'Nouveaux livres (auto)', Startup: 'Démarrage (auto)',
  };

  /** Réglages en cours de modification : script, valeurs lues (sans la clé réservée des
   *  secrets), clés secrètes, valeurs saisies. */
  interface Reglages {
    script: InfoScript; lues: Record<string, unknown>; secrets: Set<string>; saisies: Record<string, unknown>;
    erreur: string; message: string; json: Record<string, string>;
  }
  let reglages = $state<Reglages | null>(null);
  /** Secrets dont la saisie est affichée en clair (bouton œil ; le backend ne renvoie jamais la valeur). */
  let visibles = $state<Set<string>>(new Set());
  let dialogue = $state<HTMLDialogElement>();

  const etat = $derived(scripts.etat);
  /** Script du menu en cours (la mise à jour des scripts attend sa fin ; le backend le vérifie aussi). */
  const scriptEnCours = $derived(!!(scripts.execution?.enCours || scripts.execution?.application || scripts.etat?.executionEnCours));

  /** Réglages rendus par le backend → état du formulaire (liste des clés secrètes retirée). */
  function etatReglages(s: InfoScript, brutes: Record<string, unknown> | null | undefined, message = ''): Reglages {
    const lues = { ...(brutes ?? {}) };
    const liste = lues[CLE_SECRETS];
    delete lues[CLE_SECRETS];
    const secrets = new Set(Array.isArray(liste) ? liste.map((k) => String(k)) : []);
    // Ancien contrat (sans liste) : un secret défini se reconnaît à sa valeur masquée.
    for (const [k, v] of Object.entries(lues)) if (v === SECRET_MASQUE) secrets.add(k);
    const json: Record<string, string> = {};
    for (const [k, v] of Object.entries(lues)) if (!secrets.has(k) && v !== null && typeof v === 'object') json[k] = JSON.stringify(v, null, 1);
    visibles = new Set();
    return { script: s, lues, secrets, saisies: { ...lues }, erreur: '', message, json };
  }

  async function ouvrirReglages(s: InfoScript) {
    try {
      reglages = etatReglages(s, await scriptReglagesLire(s.id));
    } catch (e) {
      reglages = { ...etatReglages(s, {}), erreur: messageErreur(e) };
    }
  }

  async function enregistrerReglages() {
    if (!reglages) return;
    const r = reglages;
    const valeurs: Record<string, unknown> = { ...r.saisies };
    try {
      for (const [k, t] of Object.entries(r.json)) valeurs[k] = JSON.parse(t);
    } catch {
      r.erreur = 'Une valeur au format JSON est illisible.';
      return;
    }
    try {
      // Le backend rend les réglages enregistrés (secrets masqués) : ils remplacent la saisie.
      reglages = etatReglages(r.script, await scriptReglagesEcrire(r.script.id, valeurs), 'Réglages enregistrés.');
    } catch (e) {
      r.erreur = messageErreur(e);
    }
  }

  /** Lance le point d'entrée ConfigScript du script (`GroupeScript.reglages`). Il se lance même si le
   *  script est désactivé (comme la version egui). */
  function configurer(c: InfoScript) {
    void scripts.lancer(c, 'ConfigScript', []);
  }

  const peutFermer = () => true;
  function fermer() {
    scripts.gestionOuverte = false;
    reglages = null;
  }
  const estSecret = (k: string) => !!reglages?.secrets.has(k);
  function basculerVisible(k: string) {
    const v = new Set(visibles);
    if (v.has(k)) v.delete(k);
    else v.add(k);
    visibles = v;
  }
</script>

<dialog bind:this={dialogue} class="gestion" aria-labelledby="titre-gestion-scripts" use:modale={{ peutFermer, fermer, ouvrirAuMontage: true }} data-testid="dialogue-scripts">
  <h2 id="titre-gestion-scripts">Scripts</h2>

  <!-- web:debut -->{#if !MODE_WEB}<!-- web:fin -->
  <div class="onglets" role="tablist" aria-label="Onglets de la gestion des scripts">
    <button role="tab" id="onglet-scripts" aria-selected={scripts.ongletGestion === 'scripts'} aria-controls="panneau-gestion" class:actif={scripts.ongletGestion === 'scripts'}
      onclick={() => (scripts.ongletGestion = 'scripts')}>Scripts</button>
    <button role="tab" id="onglet-journal" aria-selected={scripts.ongletGestion === 'journal'} aria-controls="panneau-gestion" class:actif={scripts.ongletGestion === 'journal'}
      onclick={() => (scripts.ongletGestion = 'journal')} data-testid="onglet-journal-auto">Journal des automatismes{scripts.journalAuto.length ? ` (${scripts.journalAuto.length})` : ''}</button>
    <button role="tab" id="onglet-maj-scripts" aria-selected={scripts.ongletGestion === 'maj'} aria-controls="panneau-gestion" class:actif={scripts.ongletGestion === 'maj'}
      onclick={() => (scripts.ongletGestion = 'maj')} data-testid="onglet-maj-scripts">Mises à jour{majScripts.verif?.disponibles ? ` (${majScripts.verif.disponibles})` : ''}</button>
  </div>

  <!-- web:debut -->
  {:else if majScriptsPossible()}
    <div class="onglets" role="tablist" aria-label="Onglets de la gestion des scripts">
      {#each [['scripts', 'Scripts'], ['maj', 'Mises à jour']] as const as [id, nom] (id)}
        <button role="tab" id="onglet-{id === 'maj' ? 'maj-scripts' : id}" aria-selected={scripts.ongletGestion === id} aria-controls="panneau-gestion" class:actif={scripts.ongletGestion === id}
          onclick={() => (scripts.ongletGestion = id)} data-testid="onglet-web-{id}">{nom}</button>
      {/each}
    </div>
  {/if}
  <!-- web:fin -->
  <div id="panneau-gestion" role="tabpanel" aria-labelledby={scripts.ongletGestion === 'scripts' ? 'onglet-scripts' : scripts.ongletGestion === 'journal' ? 'onglet-journal' : 'onglet-maj-scripts'} class="panneau">
    <!-- web:debut -->{#if MODE_WEB && scripts.ongletGestion === 'maj'}<MajScripts />{:else}<!-- web:fin -->
    {#if scripts.ongletGestion === 'maj'}
      {@const v = majScripts.verif}
      <p class="discret petit">
        Compare les scripts d'exemple installés à ceux publiés sur GitHub (branche principale du projet). Vos propres scripts ne sont jamais touchés ;
        un exemple que vous avez modifié n'est remplacé que si vous le cochez, et votre version est alors sauvegardée.
      </p>
      <div class="python">
        <span class="discret petit" data-testid="maj-scripts-versions">
          {#if v}Lot publié : {v.versionLot} — lot installé : {v.versionLotInstallee ?? 'inconnu'}{/if}
        </span>
        <button onclick={() => void majScripts.verifier()} disabled={majScripts.occupe} aria-busy={majScripts.recherche} data-testid="maj-scripts-rechercher">
          {majScripts.recherche ? 'Recherche…' : 'Rechercher des mises à jour des scripts'}
        </button>
      </div>
      {#if majScripts.erreur}<p class="erreur" role="alert" data-testid="maj-scripts-erreur">{majScripts.erreur}</p>{/if}
      {#if majScripts.bilan}
        {@const b = majScripts.bilan}
        <div class="note" role="status" data-testid="maj-scripts-bilan">
          {#if b.installes.length}
            <p><Icone nom="coche" /> {b.installes.length} fichier(s) installé(s) (lot {b.versionLot}). Les scripts ont été rechargés.</p>
          {:else}
            <p>Aucun fichier à installer.</p>
          {/if}
          {#if b.sauvegardes.length}
            <p class="petit">Vos versions modifiées ({b.sauvegardes.join(', ')}) ont été sauvegardées dans : <span class="chemin">{b.dossierSauvegarde}</span></p>
          {/if}
        </div>
      {/if}
      {#if v}
        {#if v.lotPlusAncien}
          <p class="note" role="status">Les scripts installés (lot {v.versionLotInstallee}) sont plus récents que ceux publiés : rien à mettre à jour.</p>
        {:else if v.changements.length === 0}
          <p class="ok" role="status" data-testid="maj-scripts-a-jour">Les scripts d'exemple sont à jour ({v.aJour} fichier(s)).</p>
        {:else}
          {#if v.scriptsAJour}
            <p class="ok" role="status" data-testid="maj-scripts-a-jour">Les scripts d'exemple sont à jour.</p>
            <p class="discret petit">Aucune nouvelle version n'est publiée. Fichiers seulement signalés :</p>
          {/if}
          <ul class="liste" aria-label="Changements des scripts" data-testid="maj-scripts-liste">
            {#each v.changements as c (c.chemin)}
              <li class="changement">
                {#if c.etat === 'retire'}
                  <span class="nom-fichier"><span class="etat retire">{LIBELLES_ETAT[c.etat]}</span> {c.chemin}</span>
                  <span class="discret petit">N'est plus publié. Le fichier est conservé : supprimez-le vous-même s'il ne vous sert plus.</span>
                {:else}
                  <label class="case">
                    <input type="checkbox" checked={majScripts.coches.has(c.chemin)} disabled={majScripts.occupe}
                      onchange={(e) => majScripts.basculer(c.chemin, e.currentTarget.checked)}
                      aria-describedby={c.etat === 'modifie' || c.etat === 'supprime' ? `avert-${c.chemin}` : undefined}
                      data-testid="maj-scripts-case-{c.chemin}" />
                    <span class="etat {c.etat}">{LIBELLES_ETAT[c.etat]}</span>
                    <span class="nom-fichier">{c.chemin}</span>
                    <span class="discret petit">{enKo(c.taille)}</span>
                  </label>
                  {#if c.etat === 'modifie' && !c.nouvelleVersion}
                    <span id="avert-{c.chemin}" class="discret petit">Vous avez modifié ce fichier ; aucune nouvelle version n'est publiée. Cochez-le seulement pour revenir à la version d'origine (votre version sera sauvegardée).</span>
                  {:else if c.etat === 'modifie'}
                    <span id="avert-{c.chemin}" class="avertissement"><Icone nom="avertissement" /> Vous avez modifié ce fichier : si vous le cochez, votre version sera sauvegardée puis remplacée.</span>
                  {:else if c.etat === 'supprime'}
                    <span id="avert-{c.chemin}" class="discret petit">Vous aviez supprimé ce fichier : cochez-le pour le réinstaller{c.nouvelleVersion ? ' (une nouvelle version est publiée)' : ''}.</span>
                  {/if}
                {/if}
              </li>
            {/each}
          </ul>
          <div class="boutons">
            {#if majScripts.modifiesCoches}
              <span class="avertissement">{majScripts.modifiesCoches} fichier(s) modifié(s) : votre version sera sauvegardée.</span>
            {/if}
            <button class="principal" onclick={() => void majScripts.installer()} aria-busy={majScripts.installation}
              disabled={majScripts.occupe || scriptEnCours || majScripts.installables().every((c) => !majScripts.coches.has(c.chemin))}
              title={scriptEnCours ? 'Un script est en cours : attendre sa fin.' : 'Télécharger et installer les fichiers cochés (tout ou rien)'}
              data-testid="maj-scripts-installer">{majScripts.installation ? 'Mise à jour…' : 'Mettre à jour'}</button>
          </div>
        {/if}
      {/if}
    {:else if scripts.ongletGestion === 'journal'}
      <p class="discret petit">Exécutions automatiques (livre ouvert, nouveaux livres…) depuis le lancement de ComicRust.</p>
      <div class="journal-auto" role="log" aria-label="Journal des automatismes" data-testid="journal-auto">
        {#each scripts.journalAuto as l (l.n)}
          <div><span class="discret">{l.heure}</span> <strong>{l.script}</strong> <span class="discret">({l.hook})</span> — {l.ligne}</div>
        {:else}
          <div class="discret">Rien pour l'instant.{etat && !etat.auto ? ' Les scripts automatiques sont désactivés.' : ''}</div>
        {/each}
      </div>
    {:else}
      {#if scripts.erreur}<p class="erreur" role="alert">{scripts.erreur}</p>{/if}
      {#if etat}
        <div class="python">
          {#if etat.python.erreur}
            <p class="erreur" role="alert" data-testid="python-erreur"><Icone nom="avertissement" /> {etat.python.erreur}</p>
          {:else}
            <!-- web:debut -->{#if MODE_WEB}<p class="discret petit">Scripts livrés avec le serveur, et ceux que vous déposez dans son dossier de scripts.</p>{:else}<!-- web:fin -->
            <p class="discret petit" data-testid="python-chemin">Python : {etat.python.chemin ?? 'trouvé'}</p>
            <!-- web:debut -->{/if}<!-- web:fin -->
          {/if}
          <button onclick={() => void scripts.recharger()} data-testid="recharger-scripts"><Icone nom="relire" /> Recharger</button>
        </div>
        {#if !etat.ecritureAutorisee}
          <p class="note" role="note"><Icone nom="cadenas" /> {etat.motifLectureSeule ?? 'Bibliothèque en lecture seule'} — les scripts peuvent montrer un aperçu mais rien ne sera appliqué.</p>
        {/if}
        <!-- web:debut -->
        {#if etat.ecritureFichiers === false}<p class="note" role="note" data-testid="note-fichiers"><Icone nom="cadenas" /> Les scripts ne peuvent ni renommer, ni déplacer, ni convertir les fichiers des livres{etat.motifFichiers ? ` : ${etat.motifFichiers.replace(/\.$/, '')}` : ''}.</p>{/if}
        {#if protection?.sansProtection}<p class="note" role="note"><Icone nom="avertissement" /> Les scripts tournent sans enfermement : ils peuvent lire toutes les données du serveur. Ne lancez que des scripts sûrs.</p>{/if}
        {#if !MODE_WEB}
        <!-- web:fin -->
        <label class="case" title="Scripts lancés tout seuls (livre ouvert ou fermé, nouveaux livres, démarrage)">
          <input type="checkbox" checked={etat.auto} onchange={(e) => void scripts.basculerAuto(e.currentTarget.checked)} data-testid="scripts-auto" />
          Exécuter les scripts automatiques
        </label>
        <!-- web:debut -->{/if}<!-- web:fin -->
        {#each etat.avertissements as a, k (k)}<p class="avertissement"><Icone nom="avertissement" /> {a}</p>{/each}

        {#if etat.scripts.length === 0}
          <!-- web:debut -->{#if MODE_WEB}<p class="discret">Aucun script. Déposez des fichiers .py dans le dossier de scripts du serveur, puis « Recharger ».</p>{:else}<!-- web:fin -->
          <p class="discret">Aucun script : place des fichiers .py dans le dossier « scripts » de ComicRust{etat.dossier ? ` (${etat.dossier})` : ''}, puis « Recharger ».</p>
          <!-- web:debut -->{/if}<!-- web:fin -->
        {:else}
          <!-- web:debut -->{#if !MODE_WEB}<!-- web:fin -->
          <p class="discret petit" data-testid="dossier-scripts">Dossier : {etat.dossier}</p>
          <!-- web:debut -->{/if}<!-- web:fin -->
          <ul class="liste" data-testid="liste-scripts">
            {#each scripts.groupes() as g (g.cle)}
              {@const s = g.entrees[0]}
              {@const image = imageScriptSure(g.entrees.find((e) => e.image)?.image)}
              {@const auteur = g.entrees.find((e) => e.auteur)?.auteur}
              <li class:inactif={!g.actif}>
                <label class="case nom">
                  <input type="checkbox" checked={g.actif} onchange={(e) => void scripts.activerGroupe(g, e.currentTarget.checked)} aria-label="Activer {g.titre}" data-testid="activer-{g.cle}" />
                  {#if image}<img src={image} alt="" class="icone" />{/if}
                  <strong>{g.titre}</strong>
                  <span class="etat-actif" class:actif={g.actif}>{g.actif ? 'actif' : 'inactif'}</span>
                  <!-- web:debut -->{#if s.origine}<span class="etat-actif" data-testid="origine-{g.cle}">{s.origine === 'fourni' ? 'fourni' : 'personnel'}</span>{/if}<!-- web:fin -->
                </label>
                <p class="discret petit">{g.cle}{auteur ? ` — ${auteur}` : ''}</p>
                <div class="actions">
                  {#if g.reglages}
                    <button class="mini" disabled={!!scripts.raisonIndisponible} title={scripts.raisonIndisponible ?? 'Fenêtre de configuration du script'}
                      onclick={() => configurer(g.reglages!)} data-testid="configurer-{g.reglages.id}">Réglages</button>
                  {/if}
                  <button class="mini discret-bouton" onclick={() => void ouvrirReglages(s)} title="Valeurs enregistrées du fichier {g.cle} (communes à ses commandes) : lecture et modification directes, secrets masqués"
                    data-testid="reglages-{s.id}">Valeurs enregistrées…</button>
                </div>
                <!-- Commandes du script, repliées : libellé court, hooks lisibles, description. -->
                <details class="commandes" data-testid="commandes-{g.cle}">
                  <summary>{g.entrees.length > 1 ? `${g.entrees.length} commandes` : '1 commande'}</summary>
                  <ul class="liste-commandes" aria-label="Commandes de {g.titre}">
                    {#each g.entrees as c (c.id)}
                      <li>
                        <span class="libelle-commande"><strong>{c.menu || c.nom}</strong>
                          {#each c.hooks as h (h)}<span class="hook">{HOOKS[h] ?? h}</span>{/each}</span>
                        {#if c.description}<span class="petit discret">{c.description}</span>{/if}
                      </li>
                    {/each}
                  </ul>
                </details>
                {#if reglages?.script.id === s.id}
                  {@const r = reglages}
                  <form class="reglages" onsubmit={(e) => { e.preventDefault(); void enregistrerReglages(); }} aria-label="Réglages de {g.titre}" data-testid="reglages-script">
                    {#if Object.keys(r.lues).length === 0 && !r.erreur}<p class="discret petit">Aucun réglage enregistré pour ce script.</p>{/if}
                    {#each Object.keys(r.lues) as k (k)}
                      {@const v = r.saisies[k]}
                      {@const idc = `reglage-${k.replace(/[^\w-]/g, '_')}`}
                      <label for={idc}>{k}</label>
                      {#if estSecret(k)}
                        <!-- Secret : toujours masqué (défini → « •••• », non défini ou illisible → vide). -->
                        <span class="secret">
                          <input id={idc} type={visibles.has(k) ? 'text' : 'password'} autocomplete="new-password" spellcheck="false" value={String(v ?? '')}
                            title={r.lues[k] === SECRET_MASQUE ? 'Secret défini : laisser « •••• » pour le garder' : 'Secret non défini : saisir la valeur'}
                            onfocus={(e) => { if (e.currentTarget.value === SECRET_MASQUE) e.currentTarget.select(); }}
                            oninput={(e) => (r.saisies[k] = e.currentTarget.value)} data-secret="1" />
                          <button type="button" class="mini oeil" aria-pressed={visibles.has(k)} aria-controls={idc}
                            aria-label={visibles.has(k) ? `Masquer la saisie de ${k}` : `Afficher la saisie de ${k}`}
                            title={visibles.has(k) ? 'Masquer la saisie' : 'Afficher la saisie (la valeur enregistrée n\'est jamais renvoyée)'}
                            onclick={() => basculerVisible(k)} data-testid="oeil-{k}"><Icone nom={visibles.has(k) ? 'oeil-barre' : 'oeil'} /></button>
                        </span>
                      {:else if k in r.json}
                        <textarea id={idc} rows="3" bind:value={r.json[k]}></textarea>
                      {:else if typeof r.lues[k] === 'boolean'}
                        <input id={idc} type="checkbox" checked={!!v} onchange={(e) => (r.saisies[k] = e.currentTarget.checked)} />
                      {:else if typeof r.lues[k] === 'number'}
                        <input id={idc} type="number" value={Number(v)} oninput={(e) => (r.saisies[k] = Number(e.currentTarget.value))} />
                      {:else}
                        <input id={idc} type="text" spellcheck="false" value={String(v ?? '')} oninput={(e) => (r.saisies[k] = e.currentTarget.value)} />
                      {/if}
                    {/each}
                    {#if r.erreur}<p class="erreur plein" role="alert">{r.erreur}</p>{/if}
                    {#if r.message}<p class="ok plein" role="status">{r.message}</p>{/if}
                    <div class="plein boutons">
                      <button type="button" onclick={() => (reglages = null)}>Fermer</button>
                      {#if Object.keys(r.lues).length}<button type="submit" class="principal">Enregistrer</button>{/if}
                    </div>
                  </form>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      {:else if scripts.chargement}
        <p class="discret">Lecture des scripts…</p>
      {/if}
    {/if}
    <!-- web:debut -->{/if}<!-- web:fin -->
  </div>

  <div class="pied">
    <button class="principal" onclick={() => fermer()} data-testid="fermer-gestion">Fermer</button>
  </div>
</dialog>

<style>
  .gestion { width: min(760px, calc(100vw - 32px)); max-height: calc(100vh - 32px); display: flex; flex-direction: column; gap: 10px; }
  .gestion:not([open]) { display: none; }
  h2 { margin: 0; }
  p { margin: 0; }
  .onglets { display: flex; gap: 4px; border-bottom: 1px solid var(--cr-bordure); padding-bottom: 6px; }
  .onglets button.actif { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); }
  .panneau { flex: 1; min-height: 0; overflow-y: auto; display: flex; flex-direction: column; gap: 8px; padding-right: 4px; }
  .python { display: flex; align-items: center; gap: 10px; justify-content: space-between; }
  .discret { color: var(--cr-texte-discret); }
  .petit { font-size: 12px; }
  .erreur { color: var(--cr-erreur); overflow-wrap: anywhere; }
  .ok { color: var(--cr-accent); }
  .avertissement { color: var(--cr-accent); font-size: 12px; overflow-wrap: anywhere; }
  .note { padding: 6px 8px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); font-size: 13px; }
  .case { display: inline-flex; align-items: center; gap: 6px; }
  .case input { accent-color: var(--cr-accent); }
  .liste { list-style: none; margin: 0; padding: 0; display: flex; flex-direction: column; gap: 6px; }
  .liste li { border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); padding: 8px 10px; display: flex; flex-direction: column; gap: 4px; }
  .liste li.inactif { opacity: 0.7; }
  .nom strong { overflow-wrap: anywhere; }
  .icone { width: 20px; height: 20px; object-fit: contain; }
  .hooks { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; }
  .hook { font-size: 11px; padding: 1px 7px; border: 1px solid var(--cr-accent); border-radius: 999px; }
  .actions { display: flex; gap: 6px; }
  .etat-actif { font-size: 11px; padding: 1px 7px; border: 1px solid var(--cr-bordure); border-radius: 999px; color: var(--cr-texte-discret); }
  .etat-actif.actif { border-color: var(--cr-accent); color: inherit; }
  .commandes summary { cursor: pointer; font-size: 12px; color: var(--cr-texte-discret); }
  .commandes .liste-commandes { margin-top: 4px; }
  .commandes .liste-commandes li { padding: 4px 8px; gap: 2px; }
  .libelle-commande { display: flex; flex-wrap: wrap; gap: 4px; align-items: center; }
  .discret-bouton { color: var(--cr-texte-discret); }
  .mini { padding: 2px 8px; font-size: 12px; }
  .journal-auto {
    min-height: 160px; max-height: 360px; overflow-y: auto; padding: 6px 8px; font-size: 12px; font-family: ui-monospace, Consolas, monospace;
    background: var(--cr-fond); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); white-space: pre-wrap; overflow-wrap: anywhere;
  }
  .reglages { display: grid; grid-template-columns: minmax(100px, max-content) minmax(0, 1fr); gap: 6px 10px; align-items: center; padding: 8px; background: var(--cr-fond); border-radius: var(--cr-rayon); }
  .reglages label { color: var(--cr-texte-discret); overflow-wrap: anywhere; }
  .secret { display: flex; gap: 4px; min-width: 0; }
  .secret input { flex: 1; min-width: 0; }
  .reglages input[type='password'], .reglages input[type='number'], .reglages textarea, .secret input {
    font: inherit; color: var(--cr-texte); background: var(--cr-fond-panneau); border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); padding: 5px 8px;
  }
  .reglages input[type='checkbox'] { justify-self: start; accent-color: var(--cr-accent); }
  .plein { grid-column: 1 / -1; }
  .boutons { display: flex; justify-content: flex-end; gap: 8px; }
  .pied { display: flex; justify-content: flex-end; }
  .changement { gap: 2px; }
  .nom-fichier { overflow-wrap: anywhere; font-family: ui-monospace, Consolas, monospace; font-size: 12px; }
  .etat { font-size: 11px; padding: 1px 7px; border: 1px solid var(--cr-bordure); border-radius: 999px; white-space: nowrap; }
  .etat.miseAJour, .etat.nouveau { border-color: var(--cr-accent); }
  .etat.modifie { border-color: var(--cr-erreur); color: var(--cr-erreur); }
  .etat.retire { color: var(--cr-texte-discret); }
  .chemin { overflow-wrap: anywhere; font-family: ui-monospace, Consolas, monospace; }
  .boutons { align-items: center; }
  button.principal { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
  button.principal:hover:not(:disabled) { background: var(--cr-accent); filter: brightness(1.1); }
  /* Contraste élevé de Windows (forced-colors) : l'état d'un fichier reste lisible par son cadre. */
  @media (forced-colors: active) {
    .etat { border: 1px solid CanvasText; forced-color-adjust: none; color: CanvasText; background: Canvas; }
    button.principal { background: Highlight; color: HighlightText; border-color: Highlight; }
  }
</style>
