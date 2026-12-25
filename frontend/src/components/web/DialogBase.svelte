<script lang="ts">
  // Bibliothèque commune du serveur, réservée aux administrateurs (docs/docker/API.md, sections 11.2 et
  // 11.4) : connexion, correspondance des partages, copie de ComicDb.xml, droits. Les chemins sont vérifiés
  // et chiffrés avant tout enregistrement. Toutes les règles sont appliquées par le serveur.
  import { onMount, tick } from 'svelte';
  import Icone from '../Icone.svelte';
  import { mysqlVide, versParametres, type ValeursMysql } from '../FormulaireMysql.svelte';
  import ConnexionMysql from './ConnexionMysql.svelte';
  import ReglageBase from './ReglageBase.svelte';
  import ResumeChemins from './ResumeChemins.svelte';
  import TableCorrespondances from './TableCorrespondances.svelte';
  import { choisirFichier, FILTRE_XML } from '../../lib/dialogue';
  import { fermerModale, modale } from '../../lib/modale';
  import { baseCompte } from '../../lib/web/baseCompte.svelte';
  import {
    apercuChemins, compter, controlerComicdb, dateHeure, definirBase, lireBase, proposerChemins, relireBaseCompte, retirerBase, testerBase,
    type ApercuChemins, type BaseServeur, type CibleBase, type ConnexionProposee, type ControleComicdb, type Correspondance, type ResultatTest, type Reste,
  } from '../../lib/web/baseCommune';
  import { fenetres } from '../../lib/web/fenetres.svelte';
  import { prendreFocus } from '../../lib/web/focus';
  import { texteErreur, type ErreurHttp } from '../../lib/web/http';

  interface Props {
    onfermer: () => void;
  }
  let { onfermer }: Props = $props();
  const surChemins = fenetres.base === 'chemins';

  let dialogue = $state<HTMLDialogElement>();
  let base = $state.raw<BaseServeur | null>(null);
  let erreur = $state('');
  let message = $state('');
  /** Un autre administrateur a enregistré entre-temps. */
  let conflit = $state(false);
  let occupe = $state<'' | 'lecture' | 'test' | 'proposition' | 'verification' | 'enregistrement'>('');

  // ── Formulaire ──
  let cible = $state<CibleBase>('comicrack');
  let valeurs = $state<ValeursMysql>(mysqlVide());
  let lignes = $state<Correspondance[]>([]);
  let comicdb = $state<string | null>(null);
  /** Copie choisie mais pas encore enregistrée : date et nombre de listes, ou raison du refus. */
  let controle = $state.raw<ControleComicdb | string | null>(null);
  let ecriture = $state(false);
  let ouverte = $state(false);
  let demandeEcriture = $state(false);
  /** Cases à cocher avant d'autoriser l'écriture. */
  let sauvegardeFaite = $state(false);
  let effetCompris = $state(false);
  let droitsAffiches = $state(false);
  let ecritureAnnulee = $state(false);
  let retraitDemande = $state(false);

  let test = $state.raw<{ clef: string; resultat: ResultatTest } | null>(null);
  let apercu = $state.raw<{ clef: string; resultat: ApercuChemins } | null>(null);
  let restes = $state.raw<Reste[]>([]);
  let proposition = $state('');

  const serveurDe = () => `${cible}|${valeurs.serveur.trim().toLowerCase()}|${valeurs.port.trim()}|${valeurs.base.trim()}`;
  const clefConnexion = $derived(`${serveurDe()}|${valeurs.utilisateur.trim()}|${valeurs.motDePasse}`);
  const clefChemins = $derived(`${clefConnexion}|${JSON.stringify(lignes.map((l) => [l.base.trim(), l.dossier]))}`);
  const clefOptions = $derived(JSON.stringify([comicdb, ecriture, ouverte]));
  let enregistre = $state.raw({ connexion: '', chemins: '', options: '', serveur: '' });

  const connexionChangee = $derived(!base?.configuree || clefConnexion !== enregistre.connexion);
  const cheminsChanges = $derived(clefChemins !== enregistre.chemins);
  const modifie = $derived(!!base && (clefChemins !== enregistre.chemins || clefOptions !== enregistre.options));
  /** Mot de passe gardé par le serveur : même serveur, même port, même utilisateur. */
  const memorise = $derived(
    base?.motDePasse === 'saisi' && !!base.connexion?.motDePasseDefini && base.connexion.serveur === valeurs.serveur.trim()
      && String(base.connexion.port) === valeurs.port.trim() && base.connexion.utilisateur === valeurs.utilisateur.trim(),
  );
  /** Ce que MySQL a répondu pour cette connexion : l'utilisateur peut-il modifier les fiches ? */
  const droitEcriture = $derived(test?.clef === clefConnexion ? test.resultat.ecriture : undefined);
  const testAJour = $derived(test?.clef === clefConnexion ? test.resultat : null);
  const apercuAJour = $derived(apercu?.clef === clefChemins ? apercu.resultat : null);
  /** Base de ComicRust encore vide : aucun chemin à vérifier. */
  const sansLivres = $derived(cible === 'autonome' && (connexionChangee ? !!testAJour && !testAJour.nbLivres : !base?.etat.nbLivres));
  const incompletes = $derived(lignes.some((l) => !l.base.trim() || !l.dossier));
  const aVerifier = $derived((connexionChangee && !testAJour) || (cheminsChanges && !sansLivres && !apercuAJour));
  /** Base de ComicRack testée comme base de ComicRust : rien n'y sera créé. */
  const testComicrack = $derived(cible === 'autonome' && testAJour?.schema === 'comicrack');
  const testRefuse = $derived(testAJour?.schema === 'recent' || testComicrack);

  function charger(b: BaseServeur) {
    base = b;
    cible = b.cible ?? 'comicrack';
    const s = b.connexion ?? (b.serveurImpose ? { ...b.serveurImpose, utilisateur: '', base: '' } : null);
    valeurs = s ? { serveur: s.serveur, port: String(s.port), utilisateur: s.utilisateur, base: s.base, motDePasse: '' } : mysqlVide();
    // Fichier secret déclaré après coup : le mot de passe n'est envoyé qu'à ce serveur.
    if (b.serveurImpose) valeurs = { ...valeurs, serveur: b.serveurImpose.serveur, port: String(b.serveurImpose.port) };
    lignes = b.correspondances.map(({ base, dossier }) => ({ base, dossier }));
    comicdb = b.comicdb?.chemin ?? null;
    ecriture = b.ecriture;
    ouverte = b.ouverteAuxComptes;
    demandeEcriture = ecritureAnnulee = retraitDemande = conflit = false;
    test = null;
    apercu = null;
    restes = [];
    proposition = '';
    enregistre = { connexion: clefConnexion, chemins: clefChemins, options: clefOptions, serveur: serveurDe() };
  }

  async function agir(quoi: typeof occupe, action: () => Promise<void>): Promise<boolean> {
    if (occupe) return false;
    occupe = quoi;
    erreur = message = '';
    try {
      await action();
      return true;
    } catch (e) {
      const x = e as ErreurHttp;
      conflit = quoi === 'enregistrement' && x.statut === 409;
      erreur = texteErreur(e);
      return false;
    } finally {
      occupe = '';
    }
  }

  const relire = () => agir('lecture', async () => charger(await lireBase()));

  function parametres() {
    const p = versParametres(valeurs, memorise || !!base?.serveurImpose);
    if (typeof p === 'string') throw p;
    if (base?.serveurImpose) delete p.motDePasse; // le serveur refuse un mot de passe en plus du fichier
    return p;
  }
  const connexionProposee = (): ConnexionProposee => (connexionChangee ? { cible, connexion: parametres() } : {});
  const propres = () => lignes.map((l) => ({ base: l.base.trim(), dossier: l.dossier }));

  async function faireTest() {
    const clef = clefConnexion;
    test = { clef, resultat: await testerBase(cible, parametres()) };
    if (!lignes.length) restes = test.resultat.prefixes.map((p) => ({ ...p, exemple: '' }));
  }
  /** Partages et dossiers rapprochés par le serveur ; les lignes déjà là ne changent pas. */
  async function faireProposition() {
    const r = await proposerChemins(connexionProposee());
    const connues = lignes.map((l) => l.base.trim().toLowerCase());
    const nouvelles = r.propositions.filter((p) => !connues.includes(p.base.toLowerCase()));
    lignes = [...lignes, ...nouvelles.map(({ base, dossier }) => ({ base, dossier }))];
    restes = r.restes;
    proposition = nouvelles.length ? `${compter(nouvelles.length, 'ligne')} ${nouvelles.length > 1 ? 'proposées' : 'proposée'} : vérifiez les dossiers avant d'enregistrer.`
      : r.propositions.length ? 'Aucune autre ligne à proposer : les partages reconnus sont déjà dans la table.'
      : 'Aucune nouvelle proposition : les fichiers de la base ne se retrouvent pas dans les dossiers du serveur. Choisissez les dossiers à la main.';
  }
  async function faireApercu() {
    if (incompletes) throw 'Complétez ou retirez les lignes sans partage ou sans dossier.';
    const clef = clefChemins;
    apercu = { clef, resultat: await apercuChemins(connexionProposee(), propres()) };
    proposition = '';
    restes = apercu.resultat.restes;
  }
  const faireSuite = async () => {
    if (connexionChangee && !testAJour) await faireTest();
    if (cible === 'comicrack' && !lignes.length && test?.resultat.chemins !== 'conteneur') await faireProposition();
  };

  const tester = () => agir('test', async () => {
    test = null;
    await faireTest();
    if (!lignes.length && cible === 'comicrack' && test!.resultat.chemins !== 'conteneur') await faireProposition();
  });
  const proposer = () => agir('proposition', faireProposition);

  /** Tout ce qui doit être su avant d'enregistrer, puis l'aperçu amené à l'écran. */
  async function verifier() {
    const ok = await agir('verification', async () => {
      await faireSuite();
      if (!sansLivres) await faireApercu();
    });
    await tick();
    const vue = (q: string) => dialogue?.querySelector(q);
    (ok ? vue('[data-testid="apercu-chemins"]') ?? vue('[data-testid="resultat-test"]') : vue('[role="alert"]'))?.scrollIntoView({ block: 'center' });
  }

  async function enregistrer() {
    const ok = await agir('enregistrement', async () => {
      const r = await definirBase({
        revision: base!.revision, cible, connexion: parametres(), correspondances: propres(), ouverteAuxComptes: ouverte,
        comicdb: cible === 'comicrack' ? comicdb : null,
        // Une base ComicRack ne s'écrit que sur confirmation ; celle de ComicRust est faite pour cela.
        ecriture: cible === 'autonome' || ecriture,
        ...(cible === 'comicrack' && ecriture ? { confirmerEcriture: true } : {}),
      });
      charger(r);
      message = `Enregistré.${r.etat.enLigne ? ` Bibliothèque commune en ligne : ${compter(r.etat.nbLivres ?? 0, 'livre')}.` : ''}`;
      await relireBaseCompte();
    });
    await tick();
    dialogue?.querySelector(ok ? '[data-testid="etat-base"]' : '[role="alert"]')?.scrollIntoView({ block: 'center' });
  }

  const retirer = () => agir('enregistrement', async () => {
    await retirerBase(base!.revision);
    charger(await lireBase());
    message = 'Connexion oubliée. La base, l\'avancement et les bibliothèques personnelles n\'ont pas changé.';
    await relireBaseCompte();
  });

  async function choisirComicdb() {
    const c = await choisirFichier({ titre: 'Copie de ComicDb.xml', cheminInitial: comicdb ?? lignes.find((l) => l.dossier)?.dossier, filtres: [FILTRE_XML] });
    if (!c) return;
    comicdb = c;
    controle = null;
    try {
      const r = await controlerComicdb(c);
      if (comicdb === c) controle = r;
    } catch (e) {
      if (comicdb === c) controle = texteErreur(e);
    }
  }

  // Autre base : la permission d'écrire donnée pour l'ancienne ne vaut plus.
  $effect(() => {
    if (base && ecriture && cible === 'comicrack' && serveurDe() !== enregistre.serveur && !confirmePour.includes(serveurDe())) {
      ecriture = false;
      ecritureAnnulee = true;
    }
  });
  let confirmePour: string[] = [];
  /** « Lecture et écriture » n'est coché qu'une fois confirmé. */
  function demanderEcriture(form: HTMLFormElement) {
    form.querySelector<HTMLInputElement>('[data-testid="lecture-seule"]')!.checked = true;
    ecritureAnnulee = sauvegardeFaite = effetCompris = droitsAffiches = false;
    demandeEcriture = true;
    if (!droitEcriture) void agir('test', faireTest); // les droits se lisent sans rien écrire
  }
  function accepterEcriture() {
    confirmePour = [serveurDe()];
    ecriture = true;
    demandeEcriture = ecritureAnnulee = false;
  }

  /** Droits juste suffisants (docs/docker/API.md, section 11.11). */
  const droitsSql = $derived.by(() => {
    const u = `'${valeurs.utilisateur.trim() || 'utilisateur'}'@'adresse-du-serveur'`;
    const b = valeurs.base.trim() || 'comicrack';
    return `GRANT SELECT, UPDATE (data, update_counter)\n  ON \`${b}\`.comics TO ${u};\nGRANT SELECT, UPDATE (update_counter)\n  ON \`${b}\`.changes TO ${u};`;
  });

  onMount(async () => {
    await relire();
    if (surChemins && base?.configuree) await verifier();
  });

  function fermer() {
    fermerModale(dialogue);
    onfermer();
  }
  const enLecture = $derived(!base && !erreur);
  const moiCommune = $derived(baseCompte.commune);
</script>

<dialog bind:this={dialogue} class="base-commune" use:modale={{ ouvrirAuMontage: true, fermer, peutFermer: () => !modifie && !occupe }} aria-labelledby="titre-base" data-testid="dialogue-base">
  <h2 id="titre-base">Bibliothèque commune du serveur</h2>
  <p class="discret intro">Une base MySQL lue par les comptes qui la choisissent. Chacun garde son avancement de lecture et ses réglages.</p>

  {#if erreur}
    <div class="bloc erreur" role="alert"><p>{erreur}</p>
      {#if conflit}<button type="button" onclick={() => void relire()}>Relire les réglages (abandonne ma saisie)</button>{/if}
      {#if !base}<button type="button" onclick={() => void relire()}>Réessayer</button>{/if}
    </div>
  {/if}
  {#if enLecture}<p role="status">Lecture des réglages…</p>{/if}

  {#if base}
    {#if base.configuree}
      <div class="bloc etat" class:hors={!base.etat.enLigne} data-testid="etat-base" role="status">
        <Icone nom={base.etat.enLigne ? 'coche' : 'avertissement'} />
        <div>
          {#if base.etat.enLigne}
            <p><strong>En ligne</strong>{base.etat.nbLivres !== undefined ? ` : ${compter(base.etat.nbLivres, 'livre')}` : ''}</p>
          {:else}
            <p><strong>Injoignable</strong>{base.etat.message ? ` : ${base.etat.message}` : ''}</p>
            <p class="discret">Les réglages sont gardés. Le serveur réessaie de lui-même, et n'ouvre jamais une autre bibliothèque à la place.</p>
          {/if}
          {#if base.motDePasse === 'absent' && !base.serveurImpose}<p class="alerte">Le mot de passe enregistré n'est plus lisible (clé perdue) : saisissez-le de nouveau.</p>{/if}
          {#if base.etat.illisibles}<p class="alerte">{compter(base.etat.illisibles, 'fiche')} illisible{base.etat.illisibles > 1 ? 's' : ''} dans la base, ignorée{base.etat.illisibles > 1 ? 's' : ''}.</p>{/if}
          {#if message}<p>{message}</p>{/if}
        </div>
      </div>
    {:else if message}<p class="bloc" role="status">{message}</p>{/if}

    <form id="form-base" onsubmit={(e) => { e.preventDefault(); void (aVerifier ? verifier() : enregistrer()); }}>
      <section aria-labelledby="t-connexion">
        <h3 id="t-connexion">Base MySQL</h3>
        <fieldset class="cartes" disabled={!!occupe}>
          <legend class="cache-legende">Genre de base</legend>
          <label class="carte" class:actif={cible === 'comicrack'}><input type="radio" name="cible" value="comicrack" bind:group={cible} />
            <span><strong>Celle de ComicRack</strong><small>La base existante. ComicRack continue de s'en servir.</small></span></label>
          <label class="carte" class:actif={cible === 'autonome'}><input type="radio" name="cible" value="autonome" bind:group={cible} />
            <span><strong>Celle de ComicRust</strong><small>Ses tables sont créées si elles n'existent pas. Les administrateurs la modifient.</small></span></label>
        </fieldset>
        <ConnexionMysql id="base-mysql" bind:valeurs serveur={base} {memorise} exempleBase={cible === 'comicrack' ? 'comicrack' : 'comicrust'} desactive={!!occupe} />
        <div class="ligne">
          <button type="button" onclick={() => void tester()} disabled={!!occupe} data-testid="tester-base">{occupe === 'test' ? 'Test…' : 'Tester la connexion'}</button>
          <span class="discret">N'écrit rien dans la base.</span>
        </div>
        {#if testAJour}
          <div class="bloc" class:hors={testRefuse} role="status" data-testid="resultat-test">
            <Icone nom={testRefuse ? 'avertissement' : 'coche'} />
            <div>
              <p><strong>{testRefuse ? 'Base refusée' : 'Connexion réussie'}</strong> : {testAJour.description} ({testAJour.version}){testAJour.nbLivres !== null ? `, ${compter(testAJour.nbLivres, 'livre')}` : ''}.</p>
              {#if testComicrack}
                <p>C'est la base de ComicRack. ComicRust n'y crée jamais ses tables : choisissez une autre base, vide, ou utilisez celle-ci telle quelle.</p>
                <p><button type="button" onclick={() => (cible = 'comicrack')} data-testid="choisir-comicrack">Choisir « Celle de ComicRack »</button></p>
              {:else if testRefuse}<p>Cette base a été créée par une version plus récente de ComicRust. Mettez d'abord le serveur à jour.</p>
              {:else if cible === 'autonome' && testAJour.schema !== 'present'}<p>{testAJour.schema === 'ancien' ? 'Ses tables seront complétées à l\'enregistrement.' : 'Ses tables seront créées à l\'enregistrement.'}</p>{/if}
            </div>
          </div>
        {/if}
      </section>

      <section aria-labelledby="t-chemins">
        <h3 id="t-chemins">Dossiers</h3>
        <p class="discret">ComicRack enregistre des chemins Windows, comme <code>\\SERVEUR\partage\Serie\a.cbz</code>. Chaque partage est relié ici à un dossier du serveur. La base n'est pas modifiée.</p>
        <div class="ligne">
          <button type="button" onclick={() => void proposer()} disabled={!!occupe || !valeurs.base.trim()} data-testid="proposer-chemins">{occupe === 'proposition' ? 'Recherche…' : 'Proposer automatiquement'}</button>
          <button type="button" onclick={() => void verifier()} disabled={!!occupe || !valeurs.base.trim()} data-testid="verifier-chemins">{occupe === 'verification' ? 'Vérification…' : 'Vérifier les chemins'}</button>
        </div>
        {#if proposition}<p class="info" role="status" data-testid="proposition">{proposition}</p>{/if}
        <TableCorrespondances bind:lignes apercu={apercuAJour} {restes} absents={base.correspondances.filter((c) => !c.present).map((c) => c.dossier)} desactive={!!occupe} />
        {#if apercuAJour}<ResumeChemins apercu={apercuAJour} />{/if}
      </section>

      {#if cible === 'comicrack'}
        <section aria-labelledby="t-listes">
          <h3 id="t-listes">Listes de ComicRack</h3>
          <p class="discret">Elles ne sont pas dans MySQL, mais dans le fichier <code>ComicDb.xml</code>. Déposez-en une copie dans un dossier du serveur, puis choisissez-la. Elle est relue quand vous la remplacez. Facultatif.</p>
          {#if comicdb}
            <div class="bloc" class:hors={base.comicdb?.chemin === comicdb && !base.comicdb.present} data-testid="comicdb">
              <Icone nom={base.comicdb?.chemin === comicdb && !base.comicdb.present ? 'avertissement' : 'fichier'} />
              <div><p><code>{comicdb}</code></p>
                {#if base.comicdb?.chemin !== comicdb}
                  {#if controle === null}<p class="discret" role="status">Lecture de la copie…</p>
                  {:else if typeof controle === 'string'}<p class="alerte" role="alert">{controle}</p>
                  {:else}<p>Copie du <strong>{dateHeure(controle.modifie)}</strong> : {compter(controle.listes, 'liste')}.</p>{/if}
                {:else if !base.comicdb.present}<p>Fichier introuvable. Les dernières listes lues restent affichées.</p>
                {:else}<p>Copie du <strong>{dateHeure(base.comicdb.modifie)}</strong>. <span class="discret">Les listes changées depuis dans ComicRack n'y sont pas.</span></p>{/if}
              </div>
            </div>
          {/if}
          <div class="ligne">
            <button type="button" onclick={() => void choisirComicdb()} disabled={!!occupe} data-testid="choisir-comicdb">{comicdb ? 'Choisir une autre copie…' : 'Choisir ComicDb.xml…'}</button>
            {#if comicdb}<button type="button" onclick={() => (comicdb = null)} disabled={!!occupe}>Ne pas l'utiliser</button>{/if}
          </div>
        </section>
      {/if}

      <section aria-labelledby="t-droits">
        <h3 id="t-droits">Droits</h3>
        {#if cible === 'comicrack' && !base.ecriturePossible}
          <p class="discret" data-testid="lecture-seule-imposee">Lecture seule : ComicRust n'écrit rien dans la base de ComicRack. Les fiches et les listes se modifient dans ComicRack.</p>
        {:else if cible === 'comicrack'}
          <fieldset class="cartes" disabled={!!occupe}>
            <legend class="cache-legende">Écriture dans la base de ComicRack</legend>
            <label class="carte" class:actif={!ecriture}><input type="radio" name="ecriture" checked={!ecriture} onchange={() => { ecriture = false; demandeEcriture = false; }} data-testid="lecture-seule" />
              <span><strong>Lecture seule</strong><small>Conseillé. ComicRust n'écrit rien dans la base.</small></span></label>
            <label class="carte" class:actif={ecriture}><input type="radio" name="ecriture" checked={ecriture} data-testid="lecture-ecriture"
              onchange={(e) => demanderEcriture(e.currentTarget.form!)} />
              <span><strong>Lecture et écriture des fiches</strong><small>Les administrateurs modifient les fiches, ici ou par un script. Rien d'autre n'est écrit : ni listes, ni avancement, ni livre ajouté ou retiré.</small></span></label>
          </fieldset>
          {#if ecriture && base.ecriture && !modifie}<p class="info" role="status" data-testid="ecriture-en-service">L'écriture est active : ComicRack voit les fiches modifiées ici.</p>{/if}
          {#if ecriture && droitEcriture?.possible === false}<p class="alerte" role="alert">{droitEcriture.motif ?? 'Cet utilisateur MySQL ne peut pas modifier les fiches.'}</p>{/if}
          {#if ecritureAnnulee}<p class="info" role="status">Autre base : le mode est revenu à « Lecture seule ». Confirmez de nouveau pour écrire dans celle-ci.</p>{/if}
          {#if demandeEcriture}
            <div class="bloc hors" role="alertdialog" aria-labelledby="t-ecriture" aria-describedby="d-ecriture" data-testid="confirmer-ecriture">
              <Icone nom="avertissement" />
              <div>
                <p id="t-ecriture"><strong>Autoriser ComicRust à écrire dans la base de ComicRack ?</strong></p>
                <p id="d-ecriture">Une fiche modifiée ici, ou par un script, remplace celle de ComicRack, qui verra le changement. « Annuler » ne suffit pas toujours à revenir en arrière. Une fiche changée entre-temps dans ComicRack n'est pas écrasée : elle est signalée.</p>
                <div class="droits" data-testid="droits-ecriture" role="status">
                  {#if occupe === 'test'}<p class="discret">Lecture des droits de l'utilisateur MySQL…</p>
                  {:else if droitEcriture?.possible}<p><Icone nom="coche" /> L'utilisateur MySQL peut modifier les fiches.</p>
                  {:else if droitEcriture}<p class="alerte">{droitEcriture.motif ?? 'L\'utilisateur MySQL ne peut pas modifier les fiches.'}</p>
                  {:else}{#if erreur}<p class="alerte">{erreur}</p>{/if}<p class="discret">Droits de l'utilisateur MySQL inconnus : <button type="button" onclick={() => void agir('test', faireTest)} disabled={!!occupe}>Vérifier</button></p>{/if}
                  {#if droitEcriture && !droitEcriture.possible}
                    <button type="button" aria-expanded={droitsAffiches} onclick={() => (droitsAffiches = !droitsAffiches)}>{droitsAffiches ? 'Masquer' : 'Voir'} les droits à donner</button>
                    {#if droitsAffiches}<p class="discret">À exécuter dans MySQL par son administrateur, avec l'adresse de ce serveur vue par MySQL :</p><pre data-testid="droits-sql">{droitsSql}</pre>{/if}
                  {/if}
                </div>
                <label class="case"><input type="checkbox" bind:checked={sauvegardeFaite} data-testid="sauvegarde-faite" /> <span>J'ai une sauvegarde récente de la base de ComicRack.</span></label>
                <label class="case"><input type="checkbox" bind:checked={effetCompris} data-testid="effet-compris" /> <span>Je comprends que ComicRack verra les fiches modifiées ici.</span></label>
                <div class="ligne">
                  <button type="button" use:prendreFocus onclick={() => (demandeEcriture = false)}>Garder la lecture seule</button>
                  <button type="button" class="danger" onclick={accepterEcriture} disabled={!sauvegardeFaite || !effetCompris || !droitEcriture?.possible || !!occupe} data-testid="accepter-ecriture">Autoriser l'écriture</button>
                </div>
                <p class="discret">Le choix ne prend effet qu'avec « Enregistrer ».</p>
              </div>
            </div>
          {/if}
        {:else}
          <p class="discret">Les administrateurs modifient les fiches et les listes, et lancent l'analyse. Les autres comptes consultent.</p>
        {/if}
        <label class="case"><input type="checkbox" bind:checked={ouverte} disabled={!!occupe} data-testid="ouverte-aux-comptes" />
          <span>Ouvrir aux comptes non administrateurs<small>Chacun la choisit dans ses réglages, la consulte sans la modifier, et n'y voit que les dossiers partagés avec lui.</small></span></label>
      </section>
    </form>

    {#if base.configuree}
      <section aria-labelledby="t-comptes">
        <h3 id="t-comptes">Comptes</h3>
        <ul class="comptes">
          {#each base.comptes as c (c.identifiant)}
            <li><span>{c.identifiant}</span><span class="discret">{c.source === 'commune' ? 'bibliothèque commune' : c.source === 'personnelle' ? 'bibliothèque personnelle' : 'pas encore choisi'}{c.suitComicrack ? ', avancement de ComicRack' : ''}</span></li>
          {/each}
        </ul>
        {#if !moiCommune && !modifie}<ReglageBase administration={false} onchange={fermer} />{/if}
      </section>
      <section class="ligne">
        <button type="button" onclick={() => { fermer(); fenetres.migration = true; }} disabled={!!occupe || modifie} data-testid="vers-migration">Migrer une bibliothèque…</button>
        {#if !retraitDemande}<button type="button" class="danger" onclick={() => (retraitDemande = true)} disabled={!!occupe} data-testid="oublier-base">Oublier cette base…</button>{/if}
      </section>
      {#if retraitDemande}
        <div class="bloc hors" role="alertdialog" aria-labelledby="t-retrait" data-testid="confirmer-oubli">
          <Icone nom="avertissement" />
          <div>
            <p id="t-retrait"><strong>Oublier la connexion à cette base ?</strong></p>
            <p>Les comptes qui l'utilisent devront choisir une bibliothèque. La base n'est pas touchée et leur avancement est gardé.</p>
            <div class="ligne">
              <button type="button" use:prendreFocus onclick={() => (retraitDemande = false)}>Garder</button>
              <button type="button" class="danger" onclick={() => void retirer()} data-testid="confirmer-oubli-oui">Oublier</button>
            </div>
          </div>
        </div>
      {/if}
    {:else}
      <section class="ligne"><button type="button" onclick={() => { fermer(); fenetres.migration = true; }} disabled={!!occupe || modifie}>Migrer une bibliothèque…</button></section>
    {/if}
  {/if}

  <div class="pied">
    {#if modifie}<span class="discret" role="status">Modifications non enregistrées</span>{/if}
    <button type="button" onclick={fermer} disabled={occupe === 'enregistrement'}>{modifie ? 'Annuler' : 'Fermer'}</button>
    {#if base}
      <button type="submit" form="form-base" class="primaire" disabled={!!occupe || !modifie || testRefuse || demandeEcriture || (ecriture && cible === 'comicrack' && droitEcriture?.possible === false)} data-testid="enregistrer-base">
        {occupe === 'enregistrement' ? 'Enregistrement…' : occupe === 'verification' ? 'Vérification…' : aVerifier ? 'Vérifier avant d\'enregistrer' : 'Enregistrer'}</button>
    {/if}
  </div>
</dialog>

<style>
  dialog { width: min(760px, calc(100vw - 32px)); max-height: calc(100vh - 32px); overflow-y: auto; }
  h3 { margin: 0; font-size: 15px; }
  p { margin: 0; }
  form { display: grid; gap: 0; }
  section { display: grid; gap: 10px; padding: 14px 0; border-top: 1px solid var(--cr-bordure); min-width: 0; }
  .intro { margin-bottom: 12px; }
  .ligne { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
  .bloc { display: flex; align-items: flex-start; gap: 8px; padding: 10px; margin-bottom: 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); background: var(--cr-fond); }
  section .bloc { margin-bottom: 0; }
  .bloc > div { display: grid; gap: 6px; min-width: 0; flex: 1; }
  .bloc > :global(svg) { flex: none; margin-top: 2px; color: var(--cr-succes); }
  .bloc.hors { border-color: var(--cr-avertissement); }
  .bloc.hors > :global(svg) { color: var(--cr-avertissement); }
  .bloc.erreur { flex-wrap: wrap; border-color: var(--cr-erreur); color: var(--cr-erreur); }
  .bloc.erreur p { flex: 1 1 100%; white-space: pre-wrap; overflow-wrap: anywhere; }
  .cache-legende { position: absolute; width: 1px; height: 1px; overflow: hidden; clip-path: inset(50%); }
  .cartes { display: flex; flex-wrap: wrap; gap: 8px; margin: 0; padding: 0; border: 0; }
  .carte { flex: 1 1 240px; display: flex; align-items: flex-start; gap: 10px; padding: 10px 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); cursor: pointer; }
  .carte:hover { background: var(--cr-fond-survol); }
  .carte.actif { border-color: var(--cr-accent); box-shadow: inset 0 0 0 1px var(--cr-accent); }
  .carte input, .case input { flex: none; margin-top: 3px; }
  .carte span, .case span { display: grid; gap: 2px; min-width: 0; }
  .case { display: flex; align-items: flex-start; gap: 8px; }
  small, .discret { color: var(--cr-texte-discret); }
  small { font-size: 12.5px; font-weight: 400; }
  .info, .alerte { color: var(--cr-avertissement); }
  code { overflow-wrap: anywhere; }
  .droits { display: grid; gap: 6px; justify-items: start; min-width: 0; }
  .droits pre { width: 100%; }
  pre { margin: 0; padding: 8px; overflow-x: auto; font-size: 12px; border: 1px solid var(--cr-bordure); border-radius: var(--cr-rayon); background: var(--cr-fond-panneau); user-select: all; }
  .comptes { list-style: none; margin: 0; padding: 0; display: grid; gap: 4px; }
  .comptes li { display: flex; flex-wrap: wrap; justify-content: space-between; gap: 2px 12px; }
  .pied {
    display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px; margin: 0 -20px -20px; padding: 10px 20px; z-index: 1;
    position: sticky; bottom: -20px; background: var(--cr-fond-panneau); border-top: 1px solid var(--cr-bordure);
  }
  .pied > .discret { flex: 1 1 160px; font-size: 12.5px; }
  @media (forced-colors: active) { .carte.actif { border: 3px solid Highlight; } }
</style>
