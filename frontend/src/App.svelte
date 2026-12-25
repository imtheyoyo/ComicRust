<script lang="ts">
  import { cibleDans } from './lib/cible';
  import { onMount, tick } from 'svelte';
  import DepotFichiers from './components/DepotFichiers.svelte';
  import DialogPlantage from './components/DialogPlantage.svelte';
  import { gererClavierFenetre, lecteurAffiche, suivrePleinEcran } from './lib/fenetre';
  import BarreLaterale, { type Section } from './components/BarreLaterale.svelte';
  import BandeauBase from './components/BandeauBase.svelte';
  import BandeauMaj from './components/BandeauMaj.svelte';
  import DialogMaj from './components/DialogMaj.svelte';
  import DialogDossiers from './components/DialogDossiers.svelte';
  import DialogReglages from './components/DialogReglages.svelte';
  import DialogAPropos from './components/DialogAPropos.svelte';
  import DialogTransfert from './components/DialogTransfert.svelte';
  import DialogScripts from './components/DialogScripts.svelte';
  import FenetreScript from './components/FenetreScript.svelte';
  import PremierDemarrage from './components/PremierDemarrage.svelte';
  import VueBibliotheque from './components/VueBibliotheque.svelte';
  import { dansTauri, ecouter, ouvrirBibliotheque, type BibliothequeModifiee, type EtatBiblio, messageErreur } from './lib/api';
  import { SuiviScan } from './lib/bibliotheque.svelte';
  import { connexion } from './lib/connexion.svelte';
  import { disponible, MODE_WEB, scriptsActifs } from './lib/web/cible';
  import { partages } from './lib/web/partages.svelte';
  import { baseCompte } from './lib/web/baseCompte.svelte';
  import { ecran } from './lib/web/ecran.svelte';
  import { disposition } from './lib/web/disposition.svelte';
  // web:debut
  import BarreNavigation from './components/web/BarreNavigation.svelte';
  import BarreIcones from './components/web/BarreIcones.svelte';
  import EnteteEtageres from './components/web/EnteteEtageres.svelte';
  import PanneauListes from './components/PanneauListes.svelte';
  import { taches } from './lib/web/taches.svelte';
  import AvisScript from './components/web/AvisScript.svelte';
  import { demarrerScriptsWeb, resynchroniserScripts } from './lib/web/scriptsWeb.svelte';
  // web:fin
  import { toasts } from './lib/toast.svelte';
  import { EtatListes } from './lib/listes.svelte';
  import { jauges } from './lib/jauges.svelte';
  import { historique } from './lib/historique.svelte';
  import { miseAJour } from './lib/maj.svelte';
  import { majScripts } from './lib/scriptsMaj.svelte';
  import { scripts } from './lib/scripts.svelte';
  import { ID_MANQUANTS, NOEUD_MANQUANTS, manquants } from './lib/manquants.svelte';
  import DialogManquants from './components/DialogManquants.svelte';
  import PastilleOperation from './components/PastilleOperation.svelte';
  import PileToasts from './components/PileToasts.svelte';
  import { chargerPreferences, enregistrerDerniereListe, enregistrerPreference, preferences, rouvrirDerniereListe } from './lib/prefs';
  import { appliquerTheme, messageTheme, themeMemorise } from './lib/theme';

  let etat = $state<EtatBiblio | null>(null);
  let erreur = $state('');
  /** Bibliothèque qui ne s'ouvre pas : l'assistant est affiché pour en choisir une autre. */
  let choisirAutre = $state(false);
  let section = $state<Section>('bibliotheque');
  let themeActif = $state('');
  /** Avertissement discret : le thème choisi n'a pas pu être appliqué (le démarrage continue). */
  let avertissementTheme = $state('');
  let nbLivres = $state(0);
  let rafraichir = $state(0);
  // Colonne des listes (barre latérale) : largeur réglable, mémorisée (section vue des préférences).
  const LISTES_DEFAUT = 250;
  const LISTES_MIN = 180;
  const LISTES_MAX = 500;
  let largeurListes = $state(LISTES_DEFAUT);
  const scan = new SuiviScan();
  /** Listes ComicRack (étape 5) : arbre partagé par le panneau et la vue. */
  const listes = new EtatListes();
  let dossiers = $state<DialogDossiers>();
  let reglages = $state<DialogReglages>();
  let transfert = $state<DialogTransfert>();
  let apropos = $state<DialogAPropos>();
  /** Assistant de configuration rejoué (Réglages ▸ « Changer de bibliothèque / de connexion… »). */
  let modifierBiblio = $state(false);
  /** Panneau des listes affiché (mémorisé : `vue.listesVisibles`). Masqué : barre latérale réduite. */
  let listesVisibles = $state(true);

  /** Attente maximale de l'arbre des listes avant d'afficher la vue (ms). */
  const ATTENTE_RESTAURATION_MS = 2500;

  /** Ouvre la bibliothèque enregistrée (démarrage, « Réessayer » après une erreur). */
  async function ouvrir() {
    erreur = '';
    choisirAutre = false;
    try {
      const ouverte = await ouvrirBibliotheque();
      if (!ouverte.premierDemarrage) {
        // Liste à rouvrir : la vue n'est affichée qu'après sa résolution, pour ne pas montrer (et
        // charger) d'abord la bibliothèque entière. Attente plafonnée : au-delà, la restauration se
        // fait quand même, un peu plus tard.
        const restauration = restaurerDerniereListe();
        if (rouvrirDerniereListe() && preferences().derniereListe) {
          await Promise.race([restauration, new Promise((r) => setTimeout(r, ATTENTE_RESTAURATION_MS))]);
        }
      }
      etat = ouverte;
      nbLivres = etat.nbLivres;
      if (!etat.premierDemarrage) {
        listes.demarrer();
        // Scripts (tauri-v0.9.0) : liste et écoute des événements, jamais bloquant.
        if (scriptsActifs()) void scripts.demarrer();
        // web:debut
        if (scriptsActifs()) void scripts.demarrer().then(demarrerScriptsWeb);
        // web:fin
        // Analyse des dossiers au démarrage (réglage « Analyse et suivi », activée par défaut).
        void scan.lancerAuto();
        void demarrerManquants(etat.mode);
      }
    } catch (e) {
      erreur = messageErreur(e);
    }
  }

  /** Nombre de changements de liste ou de section faits depuis le démarrage : la restauration de la
   *  dernière liste s'efface devant un choix fait par l'utilisateur pendant le chargement. */
  let navigations = 0;

  /** Démarrage : charge l'arbre des listes puis, si le réglage « Rouvrir la dernière liste au
   *  démarrage » est actif (par défaut), revient sur la dernière liste sélectionnée (dossier, liste de
   *  lecture, liste intelligente), quelle que soit la section ou le lecteur ouvert à la fermeture.
   *  Aucun livre n'est rouvert ; l'identifiant est comparé sans tenir compte de la casse. Jamais d'erreur : liste supprimée (identifiant inconnu : autre
   *  bibliothèque, liste effacée) = bibliothèque entière, et la mémoire est effacée (pas de boucle) ;
   *  arbre illisible ou indisponible = bibliothèque, la mémoire est gardée pour le prochain démarrage. */
  async function restaurerDerniereListe() {
    const avant = navigations;
    await listes.charger();
    if (!rouvrirDerniereListe()) return;
    const id = preferences().derniereListe;
    if (!id || navigations !== avant || !listes.arbre) return;
    const n = listes.retrouver(id); // sans tenir compte de la casse du GUID
    if (n) {
      listes.devoiler(n.id); // la ligne est visible dans l'arbre (dossiers parents dépliés)
      choisirListe(n.id);
      // web:debut
      disposition.accueil = true; // étagères : l'accueil d'abord, la liste reste prête dessous
      // web:fin
    } else if (!listes.arbre.etat.erreur) enregistrerDerniereListe(null);
  }

  onMount(() => {
    void (async () => {
      try {
        // Préférences d'affichage d'abord : le thème et le premier lister_livres en dépendent.
        const prefs = await chargerPreferences();
        if (typeof prefs.largeurListes === 'number') largeurListes = borneListes(prefs.largeurListes);
        if (typeof prefs.listesVisibles === 'boolean') listesVisibles = prefs.listesVisibles;
        // web:debut
        disposition.poser(prefs.disposition);
        taches.scan = scan;
        // web:fin
        // Un thème inutilisable ne doit jamais empêcher le démarrage : on garde les replis d'app.css.
        try {
          const voulu = themeMemorise();
          themeActif = await appliquerTheme(voulu);
          if (themeActif !== voulu) avertissementTheme = `Le thème « ${voulu} » est indisponible : le thème par défaut est affiché (votre choix est conservé).`;
        } catch (e) {
          avertissementTheme = `Thème non appliqué : ${messageTheme(e)} Les couleurs de secours sont utilisées ; corrigez le thème dans les Réglages.`;
        }
        await scan.demarrer(() => {
          rafraichir++;
          void manquants.rafraichir();
        });
        await connexion.demarrer();
        // Mise à jour : jamais bloquante (vérification automatique en arrière-plan, bandeau seul).
        // Scripts d'exemple : même réglage « Vérifier au démarrage », bandeau seul (rien n'est installé).
        // Version web : l'image Docker se met à jour hors de l'application.
        if (!MODE_WEB) {
          void miseAJour.demarrer().then(() => {
            if (miseAJour.etat?.verifierAuDemarrage) void majScripts.verifierAuDemarrage();
          });
        }
        await ouvrir();
      } catch (e) {
        erreur = messageErreur(e);
      }
    })();
    // État lisible par le pilotage MCP des tests (get_state, variante -mcp) : lecture seule.
    (window as unknown as { __comicrust_etat?: () => unknown }).__comicrust_etat = () => ({
      section,
      mode: etat?.mode ?? null,
      premierDemarrage: etat?.premierDemarrage ?? null,
      nbLivres,
      listeCourante: listes.courante,
      theme: themeActif,
      baseEnLigne: connexion.enLigne,
      erreur: erreur || null,
    });
    // Le backend choisit parfois la liste à afficher (liste créée, liste affichée supprimée).
    listes.surSelection = choisirListe;
    // Modification faite hors de ComicRust (ComicRack, autre poste) : les comptes des listes changent.
    let desabonnerBase: (() => void) | undefined;
    void ecouter<BibliothequeModifiee>('bibliotheque-modifiee', (m) => {
      if (m.origine === 'externe' || m.origine === 'manquants') void listes.charger();
    }).then((f) => (desabonnerBase = f));
    // Version web : flux d'événements revenu après une coupure, l'état est relu.
    let oublierReconnexion: (() => void) | undefined;
    let arreterPartages: (() => void) | undefined;
    let arreterBase: (() => void) | undefined;
    if (import.meta.env.MODE === 'web') {
      // Dossiers partagés modifiés par un administrateur : tout ce qui dépend des livres est relu
      // (le lecteur ferme de lui-même un livre devenu inaccessible).
      void import('./lib/web/suiviPartages').then(({ suivrePartages }) => {
        arreterPartages = suivrePartages(({ ajout }) => {
          scan.enCours = false; // analyse arrêtée par le serveur ; la prochaine progression le rétablit
          scan.arretDemande = false;
          // web:debut
          if (scriptsActifs()) void resynchroniserScripts();
          // web:fin
          rafraichir++;
          void listes.charger();
          void manquants.rafraichir();
          toasts.info(
            `Vos dossiers partagés ont changé.${ajout && baseCompte.analyse ? ' Lancez le scan pour ajouter les nouveaux livres.' : partages.aucun ? ' Aucun dossier ne vous est plus partagé.' : ''}`,
            { cle: 'partages', testid: 'info-partages', duree: 8000 },
          );
        });
      });
      // Bibliothèque du compte remplacée par le serveur (base commune réglée ou retirée), listes relues.
      baseCompte.surRemplacement = bibliothequeRemplacee;
      void import('./lib/web/suiviBase').then(({ suivreBase }) => {
        arreterBase = suivreBase(() => void listes.charger());
      });
      void import('./lib/web/http').then(({ surReconnexion }) => {
        oublierReconnexion = surReconnexion(() => {
          scan.enCours = false; // la prochaine progression le rétablit
          rafraichir++;
          void listes.charger();
          void manquants.rafraichir();
          void connexion.reessayer();
        });
      });
    }
    // Plein écran de la fenêtre suivi (F11 et Échap de la bibliothèque : lib/fenetre.ts).
    const arreterPleinEcran = suivrePleinEcran();
    return () => {
      arreterPleinEcran();
      desabonnerBase?.();
      oublierReconnexion?.();
      arreterPartages?.();
      arreterBase?.();
      scan.arreter();
      connexion.arreter();
      miseAJour.arreter();
      listes.arreter();
      jauges.arreter();
      scripts.arreter();
      manquants.arreter();
      historique.arreter();
    };
  });

  /** Largeur permise : bornes fixes, et jamais plus de 60 % de la fenêtre (le min l'emporte). */
  const borneListes = (l: number) =>
    Math.round(Math.min(Math.max(l, LISTES_MIN), Math.max(LISTES_MIN, Math.min(LISTES_MAX, window.innerWidth * 0.6))));

  /** Fenêtre redimensionnée : la colonne ne doit pas dépasser 60 % de la nouvelle largeur (la valeur
   *  enregistrée n'est pas touchée : seule une action de l'utilisateur la change). */
  function rebornerListes() {
    largeurListes = borneListes(largeurListes);
  }

  function fixerLargeurListes(l: number) {
    largeurListes = borneListes(l);
    enregistrerPreference({ largeurListes });
  }

  function debutRedimensionListes(e: PointerEvent) {
    if (e.button !== 0) return;
    const poignee = e.currentTarget as HTMLElement;
    // Le preventDefault() plus bas (pas de sélection de texte pendant le tirage) annule aussi la
    // prise de focus du clic : sans ce focus explicite, les flèches, Début et Fin allaient à
    // l'élément qui avait le focus avant (grille, arbre…) et la poignée ne réagissait pas (R-02).
    poignee.focus({ preventScroll: true });
    poignee.setPointerCapture(e.pointerId);
    const x0 = e.clientX;
    const l0 = largeurListes;
    const bouger = (m: PointerEvent) => fixerLargeurListes(l0 + m.clientX - x0);
    const finir = () => {
      poignee.removeEventListener('pointermove', bouger);
      poignee.removeEventListener('pointerup', finir);
      poignee.removeEventListener('pointercancel', finir);
    };
    poignee.addEventListener('pointermove', bouger);
    poignee.addEventListener('pointerup', finir);
    poignee.addEventListener('pointercancel', finir);
    e.preventDefault();
  }

  function clavierPoigneeListes(e: KeyboardEvent) {
    const pas = e.shiftKey ? 64 : 16;
    if (e.key === 'ArrowRight') fixerLargeurListes(largeurListes + pas);
    else if (e.key === 'ArrowLeft') fixerLargeurListes(largeurListes - pas);
    else if (e.key === 'Home') fixerLargeurListes(LISTES_MIN);
    else if (e.key === 'End') fixerLargeurListes(LISTES_MAX);
    else return;
    e.preventDefault();
  }

  /** Écouteurs posés par attachement (séparateur focalisable : composant interactif ARIA). */
  function ecouteursPoigneeListes(el: HTMLElement) {
    el.addEventListener('pointerdown', debutRedimensionListes);
    el.addEventListener('keydown', clavierPoigneeListes);
    const defaut = () => fixerLargeurListes(LISTES_DEFAUT);
    el.addEventListener('dblclick', defaut);
    return () => {
      el.removeEventListener('pointerdown', debutRedimensionListes);
      el.removeEventListener('keydown', clavierPoigneeListes);
      el.removeEventListener('dblclick', defaut);
    };
  }

  function basculerListes() {
    if (import.meta.env.MODE === 'web' && ecran.mobile) {
      ecran.listes = !ecran.listes; // cet appareil seulement : la préférence du compte ne change pas
      return;
    }
    // web:debut
    if (!disposition.classique) {
      disposition.listes = !disposition.listes; // cette page seulement
      return;
    }
    // web:fin
    listesVisibles = !listesVisibles;
    enregistrerPreference({ listesVisibles });
  }

  if (import.meta.env.MODE === 'web') {
    // Téléphone et tablette : affichage propre à l'appareil ; l'ordinateur retrouve la préférence du compte.
    // `etat` : les préférences viennent d'être lues.
    $effect.pre(() => {
      if (etat) listesVisibles = ecran.mobile ? ecran.telephone || ecran.listes : disposition.classique ? (preferences().listesVisibles ?? true) : disposition.listes;
    });
    $effect.pre(() => disposition.appliquer());
  }

  /** Ctrl+Maj+L (comme le bouton « 📂 Listes » d'egui) : pas dans une saisie ni sous une fenêtre ouverte. */
  function clavierListes(e: KeyboardEvent) {
    if (!(e.ctrlKey || e.metaKey) || !e.shiftKey || e.altKey || e.key.toLowerCase() !== 'l') return;
    if (lecteurAffiche() || modifierBiblio) return;
    if (cibleDans(e, 'input, textarea, select') || document.querySelector('dialog[open], [aria-modal="true"]')) return;
    e.preventDefault();
    basculerListes();
  }

  /** Assistant rejoué terminé : même rechargement que la fin d'un transfert (listes, vue, analyse). */
  function biblioChangee(e: EtatBiblio) {
    modifierBiblio = false;
    bibliothequeRouverte(e);
  }

  function pret(e: EtatBiblio) {
    erreur = '';
    choisirAutre = false;
    etat = e;
    nbLivres = e.nbLivres;
    void listes.charger();
    listes.demarrer();
    if (scriptsActifs()) void scripts.demarrer();
    // web:debut
    if (scriptsActifs()) void scripts.demarrer().then(demarrerScriptsWeb);
    // web:fin
    void scan.lancerAuto();
    void demarrerManquants(e.mode);
  }

  /** Livres manquants (lot L3) : suivi du compteur ; en mode ComicRack, vérification automatique à
   *  l'ouverture (la marque n'y est jamais écrite dans la base : elle vit en mémoire). En mode autonome,
   *  le scan des dossiers tient la base à jour. */
  async function demarrerManquants(mode: string) {
    manquants.surModification = () => void listes.charger();
    manquants.surRetour = () => choisirListe(null);
    // Annuler (Ctrl+Z, v1.0.27) : listes, jauges et compteur de manquants relus ; la vue des livres se
    // recharge d'elle-même (compteur `historique.annulations`).
    historique.surAnnulation = () => {
      void listes.charger();
      jauges.rafraichir();
      void manquants.rafraichir();
    };
    void historique.demarrer();
    // web:debut
    if (baseCompte.commune) return manquants.demarrer(false); // le serveur calcule lui-même les livres manquants
    // web:fin
    await manquants.demarrer(mode === 'comicrack');
  }

  /** Le backend a rouvert la bibliothèque (transfert terminé : bascule en autonome ou rechargement). */
  function bibliothequeRouverte(e: EtatBiblio) {
    etat = e;
    nbLivres = e.nbLivres;
    manquants.masquer();
    section = 'bibliotheque';
    listes.courante = null;
    enregistrerDerniereListe(null); // autre bibliothèque : l'ancienne liste n'y existe pas
    void listes.charger();
    rafraichir++;
    void scan.lancerAuto();
    void demarrerManquants(e.mode);
  }

  // web:debut
  /** Version web : autre bibliothèque (choix du compte, base commune réglée ou retirée par un administrateur).
   *  La liste affichée est gardée si elle existe encore. `ouverte` : déjà rouverte par le choix du compte. */
  async function bibliothequeRemplacee(ouverte?: EtatBiblio) {
    scan.enCours = scan.arretDemande = false; // travaux arrêtés par le serveur
    scan.resultat = scan.bilan = null;
    if (scriptsActifs()) void resynchroniserScripts(); // le serveur a pu arrêter un script
    try {
      const e = ouverte ?? await ouvrirBibliotheque();
      void connexion.demarrer();
      if (e.premierDemarrage) {
        choisirAutre = false;
        erreur = '';
        etat = e;
      } else if (!etat || etat.premierDemarrage || erreur) pret(e);
      else {
        etat = e;
        nbLivres = e.nbLivres;
        manquants.masquer();
        await listes.charger();
        rafraichir++;
        void scan.lancerAuto();
        void demarrerManquants(e.mode);
      }
      if (!ouverte && !e.premierDemarrage) toasts.info('La bibliothèque commune a changé : l\'affichage est à jour.', { cle: 'bibliotheque', testid: 'info-bibliotheque' });
    } catch (x) {
      erreur = messageErreur(x);
    }
  }
  // Base commune jamais chargée et injoignable : nouvel essai toutes les 30 s, comme le serveur.
  $effect(() => {
    if (!erreur || choisirAutre || !baseCompte.commune) return;
    const m = setInterval(() => void ouvrirBibliotheque().then((e) => bibliothequeRemplacee(e)).catch((x) => (erreur = messageErreur(x))), 30_000);
    return () => clearInterval(m);
  });
  // web:fin

  /** « Rechercher une mise à jour… » (Réglages) : fenêtre « Mise à jour » et recherche manuelle. */
  function rechercherMaj() {
    miseAJour.ouvrir();
    // Le backend décide : pendant une vérification automatique, la demande manuelle s'y rattache
    // (son résultat sera montré) ; seule une installation en cours est laissée tranquille.
    if (miseAJour.statut.etat !== 'installation') void miseAJour.verifier();
  }

  function choisirSection(s: Section) {
    // web:debut
    disposition.accueil = false;
    // web:fin
    manquants.masquer();
    navigations++;
    section = s;
    if (s !== 'listes') {
      listes.courante = null;
      enregistrerDerniereListe(null);
    }
  }

  function choisirListe(id: string | null) {
    // web:debut
    disposition.accueil = false;
    // web:fin
    navigations++;
    // Liste virtuelle « Livres manquants » : aucune liste de l'arbre n'est courante.
    if (id === ID_MANQUANTS) {
      manquants.afficher();
      listes.courante = null;
      section = 'listes';
      return;
    }
    manquants.masquer();
    listes.courante = id || null;
    section = id ? 'listes' : 'bibliotheque';
    // Mémorisée par identifiant stable (debounce et écriture côté backend : prefs.ts).
    enregistrerDerniereListe(id || null);
  }

  /** Fichier reçu de l'extérieur (argument, dépôt) : la vue qui porte le lecteur doit être affichée. */
  async function versBibliotheque() {
    if (section === 'bibliotheque' || listeAffichee) return;
    choisirSection('bibliotheque');
    await tick();
  }

  const listeAffichee = $derived(manquants.affiche ? NOEUD_MANQUANTS : section === 'listes' ? listes.noeud(listes.courante) ?? null : null);
</script>

<!-- F11, Échap (sortie du plein écran) et Ctrl+O hors lecteur ; phase de capture : avant les touches de la vue. -->
<svelte:window onkeydowncapture={gererClavierFenetre} onkeydown={clavierListes} onresize={rebornerListes} />
{#if erreur && choisirAutre}
  <PremierDemarrage onpret={pret} probleme={erreur} onretour={() => void ouvrir()} />
{:else if erreur}
  <div class="message" data-testid="erreur-ouverture">
    <p class="erreur" role="alert">{erreur}</p>
    <!-- web:debut -->
    {#if baseCompte.commune}
      <p role="status">{baseCompte.infos?.choix.includes('commune') ? 'Nouvel essai toutes les 30 secondes. Votre avancement de lecture est gardé.' : 'Vous pouvez utiliser votre bibliothèque personnelle.'}</p>
    {/if}
    <!-- web:fin -->
    <p class="boutons-erreur">
      <button type="button" onclick={() => void ouvrir()}>Réessayer</button>
      <button type="button" class="principal" onclick={() => (choisirAutre = true)} data-testid="choisir-bibliotheque">Choisir une autre bibliothèque…</button>
    </p>
  </div>
{:else if !etat}
  <p class="message">Ouverture de la bibliothèque…{dansTauri() || MODE_WEB ? '' : ' (mode simulé)'}</p>
{:else if etat.premierDemarrage}
  <PremierDemarrage onpret={pret} baseAbsente={etat.baseAbsente} />
{:else}
  <div class="cadre" inert={modifierBiblio}>
  {#if avertissementTheme}
    <div class="avis-theme" role="status" data-testid="avertissement-theme">
      <span>{avertissementTheme}</span>
      <button type="button" onclick={() => (avertissementTheme = '')} aria-label="Fermer l'avertissement">×</button>
    </div>
  {/if}
  <BandeauMaj />
  <BandeauBase />
  <!-- web:debut -->
  {#if disposition.etageres}
    <EnteteEtageres surListe={section === 'listes'} onbibliotheque={() => choisirSection('bibliotheque')} onlistes={basculerListes}
      ondossiers={() => dossiers?.ouvrir()} onreglages={() => void reglages?.ouvrir()} onaide={() => void apropos?.ouvrir()} />
  {/if}
  <!-- web:fin -->
  <div class="appli">
    <!-- web:debut -->
    {#if disposition.dense}
      <BarreIcones {nbLivres} surListe={section === 'listes'} onbibliotheque={() => choisirSection('bibliotheque')} onlistes={basculerListes}
        ondossiers={() => dossiers?.ouvrir()} onreglages={() => void reglages?.ouvrir()} onaide={() => void apropos?.ouvrir()} />
    {/if}
    {#if !disposition.classique}
      {#if listesVisibles}
        <aside class="listes-ancrees" aria-label="Listes" style:width="{largeurListes}px" data-testid="listes-ancrees"><PanneauListes {listes} onafficher={choisirListe} /></aside>
      {/if}
    {:else}
    <!-- web:fin -->
    <BarreLaterale
      {section}
      {nbLivres}
      mode={etat.mode}
      onsection={choisirSection}
      ondossiers={() => dossiers?.ouvrir()}
      onreglages={() => reglages?.ouvrir()}
      {listes}
      onliste={choisirListe}
      largeur={largeurListes}
      {listesVisibles}
      onbasculerlistes={basculerListes}
      onaide={() => void apropos?.ouvrir()}
    />
    <!-- web:debut -->{/if}<!-- web:fin -->
    {#if listesVisibles}
    <!-- svelte-ignore a11y_no_noninteractive_tabindex -->
    <div
      class="poignee-listes"
      role="separator"
      aria-orientation="vertical"
      aria-label="Largeur de la colonne des listes"
      aria-valuemin={LISTES_MIN}
      aria-valuemax={LISTES_MAX}
      aria-valuenow={largeurListes}
      tabindex="0"
      title="Tirer pour élargir ou réduire la colonne des listes (double-clic : largeur par défaut)"
      {@attach ecouteursPoigneeListes}
      data-testid="poignee-listes"
    ></div>
    {/if}
    {#if section === 'bibliotheque' || listeAffichee}
      <VueBibliotheque {scan} bind:nbLivres {rafraichir} {listes} liste={listeAffichee} mode={etat.mode} ondossiers={() => dossiers?.ouvrir()} />
    {:else if section === 'listes'}
      <main class="bientot">
        <h1>Listes</h1>
        <p>Choisis une liste dans le panneau de gauche.</p>
      </main>
    {/if}
  </div>
  <!-- web:debut -->
  {#if ecran.mobile}
    <BarreNavigation surListe={!!listeAffichee} onbibliotheque={() => choisirSection('bibliotheque')} ondossiers={() => dossiers?.ouvrir()}
      onreglages={() => void reglages?.ouvrir()} onaide={() => void apropos?.ouvrir()} />
  {/if}
  <!-- web:fin -->
  </div>
  {#if modifierBiblio}
    <!-- L'application reste en place dessous (annuler ne change rien) ; `inert` la rend inaccessible au clavier. -->
    <div class="superposition" role="dialog" aria-modal="true" aria-label="Changer de bibliothèque ou de connexion" data-testid="assistant-modification">
      <PremierDemarrage modification onpret={biblioChangee} onannuler={() => (modifierBiblio = false)} />
    </div>
  {/if}
  <DepotFichiers {listes} {scan} {versBibliotheque} />
  <DialogDossiers bind:this={dossiers} {scan} />
  <DialogReglages bind:this={reglages} {themeActif} mode={etat.mode} onTheme={(id) => (themeActif = id)} onecriture={() => void listes.charger()} ontransfert={disponible('lancer_transfert') ? () => void transfert?.ouvrir() : undefined} onmaj={MODE_WEB ? undefined : rechercherMaj} onassistant={() => (modifierBiblio = true)} />
  <DialogAPropos bind:this={apropos} />
  <DialogTransfert bind:this={transfert} onbibliotheque={bibliothequeRouverte} />
  <DialogManquants />
  <!-- Notifications en bas à droite : pastille de l'opération de fond au-dessus, messages passagers dessous. -->
  <div class="notifications">
    <PastilleOperation />
    <PileToasts />
  </div>
  <!-- web:debut --><AvisScript /><!-- web:fin -->
  {#if scripts.gestionOuverte}
    <DialogScripts />
  {/if}
  {#if scripts.execution}
    {#key scripts.execution}
      <FenetreScript execution={scripts.execution} />
    {/key}
  {/if}
{/if}
{#if miseAJour.fenetre}
  <DialogMaj />
{/if}
<!-- Rapport de plantage de la session précédente (data\plantage.txt) : montré dans tous les états. -->
{#if !MODE_WEB}
  <DialogPlantage />
{/if}

<style>
  .cadre { height: 100vh; display: flex; flex-direction: column; }
  .superposition { position: fixed; inset: 0; z-index: 50; overflow: auto; background: var(--cr-fond); }
  .avis-theme { display: flex; align-items: center; justify-content: space-between; gap: 8px; padding: 4px 12px; font-size: 12px; color: var(--cr-texte-discret); border-bottom: 1px solid var(--cr-bordure); }
  .avis-theme button { border: none; background: none; color: inherit; cursor: pointer; font-size: 16px; line-height: 1; }
  .notifications { position: fixed; right: 12px; bottom: 34px; z-index: 40; display: flex; flex-direction: column; align-items: flex-end; }
  .appli { flex: 1; min-height: 0; display: flex; }
  .poignee-listes { flex: none; width: 5px; margin-left: -5px; position: relative; z-index: 1; cursor: col-resize; touch-action: none; }
  .poignee-listes:hover, .poignee-listes:focus-visible { background: var(--cr-accent); outline: none; }
  .message { padding: 40px; text-align: center; color: var(--cr-texte-discret); }
  .erreur { color: var(--cr-erreur); white-space: pre-wrap; overflow-wrap: anywhere; }
  .boutons-erreur { display: flex; justify-content: center; gap: 8px; }
  .boutons-erreur .principal { background: var(--cr-accent); color: var(--cr-accent-texte); border-color: var(--cr-accent); font-weight: 600; }
  .bientot { flex: 1; display: grid; place-content: center; text-align: center; color: var(--cr-texte-discret); }
  .bientot h1 { color: var(--cr-texte); margin: 0 0 8px; }
</style>
