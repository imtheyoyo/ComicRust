<script lang="ts">
  // Assistant de migration (docs/docker/API.md, section 11.7) : choix, vérifications, progression, résultat,
  // bascule. La migration tourne sur le serveur : fermer cette fenêtre ne l'arrête pas.
  import { onMount, tick, untrack } from 'svelte';
  import Icone from '../Icone.svelte';
  import { mysqlVide, versParametres, type ValeursMysql } from '../FormulaireMysql.svelte';
  import ConnexionMysql from './ConnexionMysql.svelte';
  import ResumeChemins from './ResumeChemins.svelte';
  import TableCorrespondances from './TableCorrespondances.svelte';
  import { choisirFichier, FILTRE_XML } from '../../lib/dialogue';
  import { fermerModale, modale } from '../../lib/modale';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import {
    annulerMigration, apercuMigration, basculerMigration, compter, dateHeure, lancerMigration, lireBase, nombre, oublierMigration, reprendreAvancement,
    proposerChemins, relireBaseCompte, reprendreMigration,
    type ActionMigration, type ApercuMigration, type BaseServeur, type CibleMigration, type Correspondance, type DemandeMigration, type EtapeMigration,
    type NatureMigration, type Reste, type SourceMigration,
  } from '../../lib/web/baseCommune';
  import { prendreFocus } from '../../lib/web/focus';
  import { texteErreur } from '../../lib/web/http';
  import { migration } from '../../lib/web/migration.svelte';

  interface Props {
    onfermer: () => void;
  }
  let { onfermer }: Props = $props();

  type GenreSource = SourceMigration['genre'];
  type GenreCible = CibleMigration['genre'];

  let dialogue = $state<HTMLDialogElement>();
  let base = $state.raw<BaseServeur | null>(null);
  let pret = $state(false);
  let erreur = $state('');
  let occupe = $state('');

  // ── Choix ──
  let genreSource = $state<GenreSource>('personnelle');
  let genreCible = $state<GenreCible>('mysql');
  let connexionSource = $state<ValeursMysql>(mysqlVide());
  let connexionCible = $state<ValeursMysql>(mysqlVide());
  let comicdb = $state<string | null>(null);
  let lignes = $state<Correspondance[]>([]);
  let restes = $state.raw<Reste[]>([]);
  let avecListes = $state(true);
  let avecDossiers = $state(true);
  let avancement = $state<'moi' | 'aucun'>('moi');
  let sauvegardeFaite = $state(false);
  let apercu = $state.raw<ApercuMigration | null>(null);
  let titre = $state<HTMLHeadingElement>();

  const communeGenre = $derived(base?.configuree ? base.cible : null);
  const sources = $derived<Array<{ id: GenreSource; nom: string; aide: string }>>([
    { id: 'personnelle', nom: 'Ma bibliothèque personnelle', aide: 'Celle de votre compte sur ce serveur.' },
    ...(communeGenre ? [{ id: 'commune' as const, nom: 'La bibliothèque commune', aide: communeGenre === 'comicrack' ? 'La base de ComicRack réglée sur ce serveur.' : 'La base de ComicRust réglée sur ce serveur.' }] : []),
    { id: 'comicrack', nom: 'Une base MySQL de ComicRack', aide: 'Livres et fiches, avec les listes si vous joignez une copie de ComicDb.xml.' },
    { id: 'comicdb', nom: 'Un fichier ComicDb.xml', aide: 'La bibliothèque de ComicRack quand elle n\'utilise pas MySQL.' },
  ]);
  /** Combinaisons admises (tableau du contrat). */
  const cibles = $derived.by<GenreCible[]>(() => {
    if (genreSource === 'personnelle') return ['mysql'];
    if (genreSource === 'commune') return communeGenre === 'autonome' ? ['personnelle'] : ['mysql', 'personnelle'];
    return ['mysql', 'personnelle', ...(communeGenre === 'autonome' ? ['commune' as const] : [])];
  });
  const NOMS_CIBLES: Record<GenreCible, { nom: string; aide: string }> = {
    mysql: { nom: 'Une nouvelle base MySQL de ComicRust', aide: 'Elle doit être vide. Après la bascule, elle devient la bibliothèque commune.' },
    personnelle: { nom: 'Ma bibliothèque personnelle', aide: 'Une copie est préparée à côté de l\'actuelle, qui est gardée.' },
    commune: { nom: 'La bibliothèque commune', aide: 'Seuls les livres nouveaux sont ajoutés ; ceux qui s\'y trouvent déjà ne changent pas.' },
  };
  $effect(() => {
    if (!sources.some((s) => s.id === genreSource)) genreSource = 'personnelle';
    if (!cibles.includes(genreCible)) genreCible = cibles[0];
  });
  const cheminsWindows = $derived(genreSource === 'comicrack' || genreSource === 'comicdb' || (genreSource === 'commune' && communeGenre === 'comicrack'));
  /** Un choix changé rend les vérifications caduques. */
  $effect(() => {
    void [genreSource, genreCible, JSON.stringify([connexionSource, connexionCible, lignes]), comicdb];
    untrack(() => { apercu = null; sauvegardeFaite = false; });
  });

  function parametres(v: ValeursMysql, ou: string) {
    const garde = base?.motDePasse === 'saisi' && base.connexion?.serveur === v.serveur.trim() && String(base.connexion.port) === v.port.trim() && base.connexion.utilisateur === v.utilisateur.trim();
    const p = versParametres(v, garde || !!base?.serveurImpose);
    if (typeof p === 'string') throw `${ou} : ${p}`;
    if (base?.serveurImpose) delete p.motDePasse;
    return p;
  }
  function demande(): DemandeMigration {
    let source: SourceMigration;
    if (genreSource === 'comicrack') source = { genre: 'comicrack', connexion: parametres(connexionSource, 'Base de ComicRack'), comicdb };
    else if (genreSource === 'comicdb') {
      if (!comicdb) throw 'Choisissez le fichier ComicDb.xml.';
      source = { genre: 'comicdb', comicdb };
    } else source = { genre: genreSource };
    const cible: CibleMigration = genreCible === 'mysql' ? { genre: 'mysql', connexion: parametres(connexionCible, 'Nouvelle base') } : { genre: genreCible };
    if (cheminsWindows && lignes.some((l) => !l.base.trim() || !l.dossier)) throw 'Complétez ou retirez les lignes sans partage ou sans dossier.';
    return { source, cible, correspondances: cheminsWindows ? lignes.map((l) => ({ base: l.base.trim(), dossier: l.dossier })) : [] };
  }

  async function agir(quoi: string, action: () => Promise<void>): Promise<boolean> {
    if (occupe) return false;
    occupe = quoi;
    erreur = '';
    try {
      await action();
      return true;
    } catch (e) {
      erreur = texteErreur(e);
      await tick();
      dialogue?.querySelector('[role="alert"]')?.scrollIntoView({ block: 'center' });
      return false;
    } finally {
      occupe = '';
    }
  }

  async function verifier() {
    const ok = await agir('verification', async () => {
      const a = await apercuMigration(demande());
      restes = a.chemins?.restes ?? [];
      apercu = a;
    });
    if (ok) await viserTitre();
  }
  const proposer = () => agir('proposition', async () => {
    const r = await proposerChemins(genreSource === 'comicrack' ? { cible: 'comicrack', connexion: parametres(connexionSource, 'Base de ComicRack') } : {});
    const connues = lignes.map((l) => l.base.trim().toLowerCase());
    lignes = [...lignes, ...r.propositions.filter((p) => !connues.includes(p.base.toLowerCase())).map(({ base, dossier }) => ({ base, dossier }))];
    restes = r.restes;
  });
  /** Nouvelle étape : le lecteur d'écran et le défilement repartent de son titre. */
  async function viserTitre() {
    await tick();
    titre?.focus();
    dialogue?.scrollTo({ top: 0 });
  }

  const lancer = async () => {
    const ok = await agir('lancement', async () => {
      await lancerMigration(demande(), { listes: avecListes, dossiers: avecDossiers, avancement }, apercu?.nature === 'fusion');
      connexionSource.motDePasse = connexionCible.motDePasse = '';
      await migration.relire();
    });
    if (ok) await viserTitre();
  };

  async function choisirComicdb() {
    const c = await choisirFichier({ titre: 'ComicDb.xml', cheminInitial: comicdb ?? base?.comicdb?.chemin, filtres: [FILTRE_XML] });
    if (c) comicdb = c;
  }

  // ── Migration lancée ──
  const etat = $derived(migration.etat);
  let annulation = $state(false);
  let bascule = $state(false);
  let basculee = $state(false);
  let ouvrirComptes = $state(false);
  const peut = (a: ActionMigration) => !!etat?.peut.includes(a);
  const versCommune = $derived(etat?.cibleGenre === 'mysql');

  const NATURES: Record<NatureMigration, string> = { copie: 'Copie exacte', import: 'Import depuis ComicRack', fusion: 'Ajout à la bibliothèque commune' };
  const TITRES: Record<EtapeMigration, string> = {
    lecture: 'Migration en cours', copie: 'Migration en cours', verification: 'Migration en cours', verifiee: 'Copie vérifiée',
    terminee: 'Migration terminée', interrompue: 'Migration interrompue', annulee: 'Migration annulée', echec: 'La migration a échoué',
  };
  const etapes: Array<{ id: EtapeMigration; nom: string }> = [
    { id: 'lecture', nom: 'Lecture de la source' }, { id: 'copie', nom: 'Copie' }, { id: 'verification', nom: 'Vérification' },
  ];
  const rang = $derived(etat ? etapes.findIndex((e) => e.id === etat.etape) : -1);
  const pourcent = $derived(etat && etat.total > 0 ? Math.min(100, Math.round((etat.fait / etat.total) * 100)) : 0);
  const differences = $derived(etat?.bilan ? etat.bilan.livres.differents + etat.bilan.listes.differents : 0);

  const commande = (quoi: string, f: (id: string) => Promise<unknown>) => agir(quoi, async () => {
    await f(etat!.id);
    annulation = bascule = false;
    await migration.relire();
  });
  const annuler = (effacer: boolean) => commande('annulation', (id) => annulerMigration(id, effacer));
  async function basculer() {
    const ok = await commande('bascule', (id) => basculerMigration(id, versCommune ? ouvrirComptes : undefined));
    if (!ok) return;
    basculee = true;
    await relireBaseCompte().catch(() => {});
    base = await lireBase().catch(() => base);
    await viserTitre();
  }
  async function oublier() {
    const ok = await commande('oubli', oublierMigration);
    if (!ok) return;
    basculee = false;
    apercu = null;
    await viserTitre();
  }

  // Étape finie pendant que la fenêtre est ouverte : son titre est annoncé.
  let precedente: EtapeMigration | undefined;
  $effect(() => {
    const e = etat?.etape;
    untrack(() => {
      if (precedente && e && e !== precedente && !etapes.some((x) => x.id === e)) void viserTitre();
      precedente = e;
    });
  });

  onMount(async () => {
    await agir('lecture', async () => {
      await migration.relire();
      if (migration.indisponible) return;
      base = await lireBase();
      lignes = base.correspondances.map(({ base, dossier }) => ({ base, dossier }));
      const s = base.serveurImpose;
      const depart = { ...mysqlVide(), ...(s ? { serveur: s.serveur, port: String(s.port) } : {}) };
      connexionSource = { ...depart };
      connexionCible = { ...depart };
      if (baseCompte.commune) genreSource = 'commune';
    });
    pret = true;
  });

  const saisie = $derived(!etat && !!(connexionCible.motDePasse || connexionSource.motDePasse || connexionCible.base || connexionSource.base || comicdb));
  function fermer() {
    fermerModale(dialogue);
    onfermer();
  }
</script>

{#snippet intacte()}
  <p class="intacte" data-testid="origine-intacte"><Icone nom="cadenas" /> <span>La bibliothèque d'origine n'est ni modifiée, ni supprimée.</span></p>
{/snippet}

<dialog bind:this={dialogue} use:modale={{ ouvrirAuMontage: true, fermer, peutFermer: () => !occupe && !saisie }} aria-labelledby="titre-migration" data-testid="dialogue-migration">
  <h2 id="titre-migration" tabindex="-1" bind:this={titre}>
    {basculee ? 'Nouvelle bibliothèque en service' : etat ? TITRES[etat.etape] : apercu ? 'Vérifications avant la migration' : 'Migrer une bibliothèque'}</h2>

  {#if erreur}<p class="bloc erreur" role="alert">{erreur}</p>{/if}

  {#if migration.indisponible}
    <p>{migration.indisponible}</p>
  {:else if !pret}
    <p role="status">Lecture…</p>
  {:else if etat}
    <!-- ───── Progression et résultat ───── -->
    <dl class="trajet">
      <div><dt>De</dt><dd>{etat.source}</dd></div>
      <div><dt>Vers</dt><dd>{etat.cible}</dd></div>
      <div><dt>Nature</dt><dd>{NATURES[etat.nature]}</dd></div>
      <div><dt>Commencée</dt><dd>{dateHeure(etat.debut)}{etat.fin ? `, finie ${dateHeure(etat.fin)}` : ''}</dd></div>
    </dl>
    {#if migration.active}
      <ol class="etapes" data-testid="etapes">
        {#each etapes as e, i (e.id)}
          <li class:faite={i < rang} class:courante={i === rang} aria-current={i === rang ? 'step' : undefined}>
            {#if i < rang}<Icone nom="coche" titre="Fait" />{:else}<span class="rond" aria-hidden="true">{i + 1}</span>{/if} {e.nom}</li>
        {/each}
      </ol>
      <div class="barre-progression" role="progressbar" aria-label={etapes[rang]?.nom} aria-valuemin="0" aria-valuemax="100" aria-valuenow={pourcent}><div style:width="{pourcent}%"></div></div>
      <p class="discret" data-testid="avancement-migration">{nombre(etat.fait)} sur {nombre(etat.total)} ({pourcent} %)</p>
      <p>Vous pouvez fermer cette fenêtre : la migration continue sur le serveur.</p>
      {@render intacte()}
      {#if annulation}
        <div class="bloc hors" role="alertdialog" aria-labelledby="t-annuler" data-testid="confirmer-annulation">
          <p id="t-annuler"><strong>Arrêter la migration ?</strong></p>
          <p>{etat.nature === 'fusion' ? 'Les livres déjà ajoutés restent dans la bibliothèque commune. Relancer la migration la termine sans doublon.'
            : 'Gardez la copie commencée pour reprendre plus tard, ou effacez-la. Seul ce que cette migration a écrit est effacé.'}</p>
          <div class="ligne">
            <button type="button" use:prendreFocus onclick={() => (annulation = false)}>Continuer la migration</button>
            <button type="button" disabled={!!occupe} onclick={() => void annuler(false)} data-testid="annuler-garder">{etat.nature === 'fusion' ? 'Arrêter' : 'Arrêter et garder la copie'}</button>
            {#if etat.nature !== 'fusion'}<button type="button" class="danger" disabled={!!occupe} onclick={() => void annuler(true)} data-testid="annuler-effacer">Arrêter et effacer la copie</button>{/if}
          </div>
        </div>
      {/if}
    {:else}
      {#if etat.message}<p class="bloc" class:erreur={etat.etape === 'echec'} class:hors={etat.etape === 'interrompue' || peut('avancement')} data-testid="message-migration">{etat.message}</p>{/if}
      {#if basculee}
        <p>{versCommune ? 'La nouvelle base est maintenant la bibliothèque commune du serveur.' : 'La nouvelle bibliothèque a remplacé l\'ancienne, qui est gardée.'}</p>
        {#if versCommune && !baseCompte.commune}<p>Votre compte utilise encore sa bibliothèque personnelle. Pour en changer : Réglages, puis « Changer de bibliothèque ».</p>{/if}
      {:else if etat.etape === 'verifiee'}
        <p>Tout est copié et contrôlé. Rien ne change pour les comptes tant que vous n'avez pas basculé.</p>
      {:else if etat.etape === 'interrompue' || etat.etape === 'annulee' || etat.etape === 'echec'}
        <p>{peut('reprendre') ? 'Vous pouvez reprendre : la source est relue et ce qui est déjà copié n\'est pas refait.' : 'Rien n\'a été basculé.'}</p>
      {/if}
      {#if etat.bilan}
        {@const b = etat.bilan}
        <div class="defile">
          <table data-testid="bilan-migration">
            <thead><tr><th></th><th scope="col">Source</th><th scope="col">Copie</th><th scope="col">Différents</th></tr></thead>
            <tbody>
              <tr><th scope="row">Livres</th><td>{nombre(b.livres.source)}</td><td>{nombre(b.livres.cible)}</td><td class:alerte={b.livres.differents > 0}>{nombre(b.livres.differents)}</td></tr>
              <tr><th scope="row">Listes</th><td>{nombre(b.listes.source)}</td><td>{nombre(b.listes.cible)}</td><td class:alerte={b.listes.differents > 0}>{nombre(b.listes.differents)}</td></tr>
              <tr><th scope="row">Dossiers</th><td>{nombre(b.dossiers.source)}</td><td>{nombre(b.dossiers.cible)}</td><td>–</td></tr>
            </tbody>
          </table>
        </div>
        <p class="discret">{[
          b.ajoutes && compter(b.ajoutes, 'ajout'), b.conserves && `${compter(b.conserves, 'livre')} déjà ${b.conserves > 1 ? 'présents, conservés' : 'présent, conservé'}`, b.misAJour && `${nombre(b.misAJour)} mis à jour`,
          b.ecartes && `${nombre(b.ecartes)} écartés`, b.doublons && `${compter(b.doublons, 'doublon')} ${b.doublons > 1 ? 'évités' : 'évité'}`,
          b.lectures && `avancement de lecture repris pour ${compter(b.lectures, 'livre')}`,
          b.sansCorrespondance && `${compter(b.sansCorrespondance, 'livre')} sans correspondance`,
        ].filter(Boolean).join(', ')}</p>
        {#if differences > 0}<p class="alerte">{compter(differences, 'élément')} {differences > 1 ? 'diffèrent' : 'diffère'} : {etat.nature === 'fusion' && etat.cibleGenre === 'commune' ? 'relancez l\'ajout.' : 'la bascule n\'est pas possible.'}</p>{/if}
        {#if b.avertissements.length}<ul class="avertissements">{#each b.avertissements as a}<li>{a}</li>{/each}</ul>{/if}
      {/if}
      {@render intacte()}
      {#if bascule}
        <div class="bloc hors" role="alertdialog" aria-labelledby="t-bascule" data-testid="confirmer-bascule">
          <p id="t-bascule"><strong>Utiliser la nouvelle bibliothèque ?</strong></p>
          <p>{versCommune ? 'Elle devient la bibliothèque commune. L\'ancienne base commune, s\'il y en a une, reste telle quelle.' : 'Les livres ouverts sont fermés, leur avancement est enregistré. L\'ancienne bibliothèque est gardée.'}</p>
          {#if versCommune}<label class="case"><input type="checkbox" bind:checked={ouvrirComptes} /> Ouvrir aussi aux comptes non administrateurs</label>{/if}
          <div class="ligne">
            <button type="button" use:prendreFocus onclick={() => (bascule = false)}>Revenir</button>
            <button type="button" class="primaire" disabled={!!occupe} onclick={() => void basculer()} data-testid="basculer-oui">{occupe === 'bascule' ? 'Bascule…' : 'Basculer'}</button>
          </div>
        </div>
      {/if}
    {/if}
  {:else if apercu}
    <!-- ───── Vérifications préalables ───── -->
    {@const a = apercu}
    <div class="defile">
      <table data-testid="apercu-migration">
        <thead><tr><th></th><th scope="col">Livres</th><th scope="col">Listes</th></tr></thead>
        <tbody>
          <tr><th scope="row">Origine<small>{a.source.description}</small></th><td>{nombre(a.source.livres)}</td><td>{nombre(a.source.listes)}</td></tr>
          <tr><th scope="row">Destination<small>{a.cible.description}</small></th><td>{a.cible.vide ? 'vide' : nombre(a.cible.livres)}</td><td>{a.cible.vide ? 'vide' : nombre(a.cible.listes)}</td></tr>
        </tbody>
      </table>
    </div>
    {#if a.chemins}<ResumeChemins apercu={a.chemins} />
      {#if a.chemins.sansCorrespondance > 0}<p class="discret">Ils sont importés avec leur chemin d'origine. Pour les relier, revenez au choix et complétez les dossiers.</p>{/if}{/if}
    {#if a.ajout}<p data-testid="ajout-migration"><strong>{nombre(a.ajout.ajoutes)}</strong> à ajouter, <strong>{nombre(a.ajout.conserves)}</strong> déjà {a.ajout.conserves > 1 ? 'présents, conservés' : 'présent, conservé'} : fiche, listes et avancement ne changent pas.</p>{/if}
    {#if a.avertissements.length}<ul class="avertissements">{#each a.avertissements as x}<li>{x}</li>{/each}</ul>{/if}
    {#if a.bloque}<p class="bloc erreur" role="alert" data-testid="migration-bloquee">{a.bloque}</p>
    {:else}
      <fieldset disabled={!!occupe}>
        <legend>À reprendre avec les livres</legend>
        <label class="case"><input type="checkbox" bind:checked={avecListes} /> Les listes ({nombre(a.source.listes)})</label>
        <label class="case"><input type="checkbox" bind:checked={avecDossiers} /> Les dossiers surveillés ({nombre(a.source.dossiers)})</label>
        <label class="case"><input type="checkbox" checked={avancement === 'moi'} onchange={(e) => (avancement = e.currentTarget.checked ? 'moi' : 'aucun')} />
          <span>L'avancement de lecture, pour mon compte<small>Il reste propre à votre compte ; les autres gardent le leur.</small></span></label>
      </fieldset>
      {#if a.nature === 'fusion'}
        <div class="bloc hors" data-testid="avis-fusion">
          <p><strong>La bibliothèque commune sera modifiée.</strong> Les livres nouveaux y sont ajoutés au fur et à mesure, sans étape de bascule ni retour en arrière.</p>
          <label class="case"><input type="checkbox" bind:checked={sauvegardeFaite} data-testid="confirmer-fusion" /> J'ai une sauvegarde de cette base, je confirme</label>
        </div>
      {:else if genreSource === 'personnelle'}
        <p class="discret">Pendant la copie, votre bibliothèque personnelle ne se modifie pas. Vous pouvez continuer à lire.</p>
      {/if}
    {/if}
    {@render intacte()}
  {:else}
    <!-- ───── Choix ───── -->
    <p class="discret">Les livres, les fiches et les listes sont copiés, puis comparés à l'origine. Vous basculez ensuite, quand vous le décidez.</p>
    {@render intacte()}
    <form id="form-migration" onsubmit={(e) => { e.preventDefault(); void verifier(); }}>
      <fieldset disabled={!!occupe}>
        <legend>Copier depuis</legend>
        {#each sources as s (s.id)}
          <label class="carte" class:actif={genreSource === s.id}><input type="radio" name="source-migration" value={s.id} bind:group={genreSource} />
            <span><strong>{s.nom}</strong><small>{s.aide}</small></span></label>
        {/each}
      </fieldset>
      {#if genreSource === 'comicrack' && base}
        <div class="detail"><ConnexionMysql id="source-mysql" bind:valeurs={connexionSource} serveur={base} exempleBase="comicrack" desactive={!!occupe} /></div>
      {/if}
      {#if genreSource === 'comicrack' || genreSource === 'comicdb'}
        <div class="detail">
          <p>{genreSource === 'comicdb' ? 'Fichier de la bibliothèque' : 'Listes (facultatif)'} : {#if comicdb}<code>{comicdb}</code>{:else}<span class="discret">aucune copie de ComicDb.xml choisie</span>{/if}</p>
          <div class="ligne"><button type="button" onclick={() => void choisirComicdb()} disabled={!!occupe} data-testid="migration-comicdb">Choisir ComicDb.xml…</button>
            {#if comicdb}<button type="button" onclick={() => (comicdb = null)} disabled={!!occupe}>Ne pas l'utiliser</button>{/if}</div>
        </div>
      {/if}
      {#if cheminsWindows}
        <div class="detail">
          <p><strong>Dossiers</strong> <span class="discret">Reliez les partages de ComicRack aux dossiers du serveur.</span></p>
          {#if genreSource !== 'comicdb'}<div><button type="button" onclick={() => void proposer()} disabled={!!occupe}>{occupe === 'proposition' ? 'Recherche…' : 'Proposer automatiquement'}</button></div>{/if}
          <TableCorrespondances bind:lignes apercu={null} {restes} desactive={!!occupe} />
        </div>
      {/if}
      <fieldset disabled={!!occupe}>
        <legend>Vers</legend>
        {#each cibles as c (c)}
          <label class="carte" class:actif={genreCible === c}><input type="radio" name="cible-migration" value={c} bind:group={genreCible} />
            <span><strong>{NOMS_CIBLES[c].nom}</strong><small>{NOMS_CIBLES[c].aide}</small></span></label>
        {/each}
      </fieldset>
      {#if genreCible === 'mysql' && base}
        <div class="detail"><ConnexionMysql id="cible-mysql" bind:valeurs={connexionCible} serveur={base} exempleBase="comicrust" desactive={!!occupe} /></div>
      {/if}
    </form>
  {/if}

  <div class="pied">
    {#if etat}
      <button type="button" onclick={fermer} disabled={!!occupe}>Fermer</button>
      {#if peut('annuler') && !annulation}<button type="button" class="danger" onclick={() => (annulation = true)} disabled={!!occupe} data-testid="annuler-migration">Arrêter…</button>{/if}
      {#if peut('oublier')}<button type="button" onclick={() => void oublier()} disabled={!!occupe} data-testid="oublier-migration">{basculee || etat.etape === 'terminee' ? 'Terminer' : 'Oublier cette migration'}</button>{/if}
      {#if peut('reprendre')}<button type="button" class:primaire={!peut('basculer')} onclick={() => void commande('reprise', reprendreMigration)} disabled={!!occupe} data-testid="reprendre-migration">{peut('basculer') ? 'Copier de nouveau' : 'Reprendre'}</button>{/if}
      {#if peut('avancement')}<button type="button" class="primaire" onclick={() => void commande('avancement', reprendreAvancement)} disabled={!!occupe} data-testid="reprendre-avancement">Reprendre l'avancement de lecture</button>{/if}
      {#if peut('basculer') && !bascule}<button type="button" class="primaire" onclick={() => (bascule = true)} disabled={!!occupe} data-testid="basculer">Basculer…</button>{/if}
    {:else if apercu}
      <button type="button" onclick={() => { apercu = null; void viserTitre(); }} disabled={!!occupe}>Revenir au choix</button>
      <button type="button" class="primaire" onclick={() => void lancer()} disabled={!!occupe || !!apercu.bloque || (apercu.nature === 'fusion' && !sauvegardeFaite)} data-testid="lancer-migration">{occupe === 'lancement' ? 'Lancement…' : apercu.nature === 'fusion' ? 'Ajouter à la bibliothèque commune' : 'Lancer la copie'}</button>
    {:else}
      <button type="button" onclick={fermer} disabled={!!occupe}>{saisie ? 'Annuler' : 'Fermer'}</button>
      {#if pret && base}<button type="submit" form="form-migration" class="primaire" disabled={!!occupe} data-testid="verifier-migration">{occupe === 'verification' ? 'Vérification…' : 'Vérifier'}</button>{/if}
    {/if}
  </div>
</dialog>

<style>
  dialog { width: min(700px, calc(100vw - 32px)); max-height: calc(100vh - 32px); overflow-y: auto; }
  dialog[open] > :global(:not(.pied)) { margin-bottom: 12px; }
  h2:focus { outline: none; }
  p { margin: 0; }
  form { display: grid; gap: 14px; }
  fieldset { display: grid; gap: 8px; margin: 0; padding: 0; border: 0; min-width: 0; }
  legend { padding: 0; margin-bottom: 6px; font-weight: 600; }
  .carte { display: flex; align-items: flex-start; gap: 10px; padding: 8px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); cursor: pointer; }
  .carte:hover { background: var(--cr-fond-survol); }
  .carte.actif { border-color: var(--cr-accent); box-shadow: inset 0 0 0 1px var(--cr-accent); }
  .carte input, .case input { flex: none; margin-top: 3px; }
  .carte span, .case span { display: grid; gap: 2px; min-width: 0; }
  .case { display: flex; align-items: flex-start; gap: 8px; }
  .detail { display: grid; gap: 8px; min-width: 0; padding-left: 12px; border-left: 3px solid var(--cr-bordure); }
  .ligne { display: flex; flex-wrap: wrap; gap: 8px; }
  small, .discret { color: var(--cr-texte-discret); }
  small { font-size: 12.5px; font-weight: 400; }
  code { overflow-wrap: anywhere; }
  .intacte { display: flex; align-items: flex-start; gap: 8px; padding: 8px 10px; border: 1px solid var(--cr-succes); border-radius: var(--cr-rayon); }
  .intacte :global(svg) { flex: none; margin-top: 2px; color: var(--cr-succes); }
  .bloc { display: grid; gap: 8px; padding: 10px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); background: var(--cr-fond); overflow-wrap: anywhere; }
  .bloc.hors { border-color: var(--cr-avertissement); }
  .bloc.erreur { border-color: var(--cr-erreur); color: var(--cr-erreur); white-space: pre-wrap; }
  .alerte { color: var(--cr-avertissement); }
  .trajet { display: grid; gap: 4px; }
  .trajet div { display: flex; gap: 10px; }
  .trajet dt { flex: 0 0 84px; color: var(--cr-texte-discret); }
  .trajet dd { margin: 0; min-width: 0; overflow-wrap: anywhere; }
  .etapes { list-style: none; display: flex; flex-wrap: wrap; gap: 8px 20px; padding: 0; }
  .etapes li { display: flex; align-items: center; gap: 6px; color: var(--cr-texte-discret); }
  .etapes li.faite :global(svg) { color: var(--cr-succes); }
  .etapes li.courante { color: var(--cr-texte); font-weight: 600; }
  .rond { width: 22px; height: 22px; border: 1px solid currentColor; border-radius: 50%; display: grid; place-items: center; font-size: 12px; }
  .defile { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; }
  th, td { padding: 6px 8px; border-bottom: 1px solid var(--cr-bordure); text-align: right; font-variant-numeric: tabular-nums; }
  th:first-child { text-align: left; font-weight: 600; }
  thead th { color: var(--cr-texte-discret); font-weight: 400; }
  th small { display: block; overflow-wrap: anywhere; }
  .avertissements { padding-left: 20px; color: var(--cr-avertissement); }
  .pied {
    display: flex; flex-wrap: wrap; justify-content: flex-end; gap: 8px; margin: 0 -20px -20px; padding: 10px 20px; z-index: 1;
    position: sticky; bottom: -20px; background: var(--cr-fond-panneau); border-top: 1px solid var(--cr-bordure);
  }
  @media (forced-colors: active) { .carte.actif { border: 3px solid Highlight; } }
</style>
