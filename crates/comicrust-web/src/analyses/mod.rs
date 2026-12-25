//! Analyse périodique des dossiers (`docs/docker/API.md`, section 13), sans page ouverte ni session.
//!
//! - [`Planificateur`] : réglages et derniers résultats (`<data>/serveur/analyses.json`), choix du passage à faire ;
//! - [`passage`] : une analyse, de l'ouverture de la base à son bilan ;
//! - [`exclusions`] : une seule à la fois sur le serveur, qui cède la place aux demandes des comptes.
//!
//! Un seul fil ([`demarrer`]) appelle [`Planificateur::tour`] : il n'y a ni file, ni travail en attente ailleurs que dans
//! l'état de chaque bibliothèque. L'heure de la journée sert à savoir quand un passage est dû ; les délais (démarrage,
//! nouvel essai) se comptent sur une horloge qui ne recule pas.

pub mod exclusions;
pub mod passage;

use crate::base_commune::choix::{self, Choix};
use crate::base_commune::Source;
use crate::comptes::{Droits, Utilisateur};
use crate::http::Serveur;
use crate::profils::{Profil, Profils};
use crate::Erreur;
use comicrust_core::planification::{self, Rythme};
use comicrust_core::store::SQLITE_FILE_NAME;
use comicrust_tauri::reglages;
use exclusions::{Cle, Reservation};
use passage::{Echec, Passage, Resultat};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::{Duration, Instant};

/// Aucun passage juste après le démarrage : les disques se montent, les comptes ouvrent leur page.
const APRES_DEMARRAGE: Duration = Duration::from_secs(3 * 60);
/// Bibliothèque occupée, ou analyse qui a cédé la place.
const REMISE: Duration = Duration::from_secs(10 * 60);
/// Après un échec, le délai double à chaque fois jusqu'à cette limite.
const REMISE_MAX: Duration = Duration::from_secs(60 * 60);
/// Pas du fil.
const PAS: Duration = Duration::from_secs(15);

const EVENEMENT: &str = "analyse-auto-etat";
const COMMUNE: &str = "#commune";
const OCCUPEE: &str = "Une autre opération est en cours sur cette bibliothèque.";
const AUTRE_ANALYSE: &str = "Le serveur analyse une autre bibliothèque.";
const PANNE: &str = "La bibliothèque n'a pas pu être analysée : le serveur réessaiera.";

/// Commandes de session de ce module, jamais par MCP.
pub fn est_commande(nom: &str) -> bool {
    nom.starts_with("analyse_auto_")
}

/// Commandes de l'application qui arrêtent l'analyse automatique de leur bibliothèque : elles parcourent les mêmes
/// fichiers, ou changent ce qu'il faut analyser.
const PASSENT_DEVANT: &[&str] = &[
    "lancer_scan",
    "ajouter_dossier",
    "retirer_dossier",
    "verifier_manquants",
    "chercher_manquants",
    "appliquer_relocalisations",
    "retirer_livres",
    "annuler_derniere_action",
];
const SCRIPTS_DEVANT: &[&str] = &["script_lancer", "script_appliquer", "script_dossiers_vides"];
/// Commandes de la base commune qui changent de bibliothèque ou en copient une.
const BASE_DEVANT: &[&str] = &[
    "base_definir",
    "base_retirer",
    "migration_lancer",
    "migration_reprendre",
    "migration_basculer",
    "migration_oublier",
];

/// Réserve la bibliothèque du profil si la commande `nom` ne peut pas s'exécuter pendant une analyse automatique.
pub fn ceder<'a>(profils: &'a Profils, profil: &Profil, nom: &str) -> Result<Option<Reservation<'a>>, Erreur> {
    if !PASSENT_DEVANT.contains(&nom) && !SCRIPTS_DEVANT.contains(&nom) {
        return Ok(None);
    }
    profils.exclusions().reserver(Some(Profils::cle_analyse(profil))).exiger().map(Some)
}

/// Comme [`ceder`], pour une commande de la base commune ou d'une migration : toutes les bibliothèques.
pub fn ceder_base<'a>(profils: &'a Profils, nom: &str) -> Result<Option<Reservation<'a>>, Erreur> {
    if !BASE_DEVANT.contains(&nom) {
        return Ok(None);
    }
    profils.exclusions().reserver(None).exiger().map(Some)
}

// ───────────────────────────── Réglage et état ─────────────────────────────

/// Choix proposés.
const FREQUENCES: [(&str, Rythme); 4] =
    [("jamais", Rythme::Jamais), ("1h", Rythme::Heures(1)), ("6h", Rythme::Heures(6)), ("12h", Rythme::Heures(12))];
const QUOTIDIENNE: &str = "quotidienne";

/// Réglage, dans la forme de l'API.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct Planification {
    frequence: String,
    heure: Option<String>,
}

impl Default for Planification {
    fn default() -> Self {
        Planification { frequence: "jamais".into(), heure: None }
    }
}

impl Planification {
    fn lire(v: Option<&Value>) -> Result<Self, Erreur> {
        let m = v.and_then(Value::as_object);
        let m = m.ok_or_else(|| Erreur::invalide("arguments invalides : « planification » (objet) attendu"))?;
        let frequence = m.get("frequence").and_then(Value::as_str).unwrap_or_default().to_string();
        let heure = if frequence == QUOTIDIENNE { m.get("heure").and_then(Value::as_str) } else { None };
        let p = Planification { heure: heure.map(str::to_string), frequence };
        match p.rythme() {
            Some(_) => Ok(p),
            None if p.frequence == QUOTIDIENNE => {
                Err(Erreur::invalide("arguments invalides : « heure » (de 00:00 à 23:59) attendue"))
            }
            None => Err(Erreur::invalide("arguments invalides : « frequence » inconnue")),
        }
    }

    /// `None` : illisible.
    fn rythme(&self) -> Option<Rythme> {
        if self.frequence != QUOTIDIENNE {
            return FREQUENCES.iter().find(|(n, _)| *n == self.frequence).map(|(_, r)| *r);
        }
        let h = self.heure.as_deref().filter(|h| {
            h.len() == 5 && h.bytes().enumerate().all(|(i, o)| if i == 2 { o == b':' } else { o.is_ascii_digit() })
        })?;
        let (heure, minute) = (h[..2].parse().ok()?, h[3..].parse().ok()?);
        (heure < 24 && minute < 60).then_some(Rythme::Quotidien { heure, minute })
    }

    fn jamais(&self) -> bool {
        self.rythme().unwrap_or_default() == Rythme::Jamais
    }
}

/// Ce qui est enregistré pour une bibliothèque.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Suivi {
    planification: Planification,
    /// Dernier passage complet, ou moment du réglage : le passage suivant se compte à partir de là.
    depuis: i64,
    /// Base commune concernée.
    #[serde(skip_serializing_if = "Option::is_none")]
    base: Option<String>,
    dernier: Option<Passage>,
}

#[derive(Default, Serialize, Deserialize)]
struct Fichier {
    #[serde(default)]
    bibliotheques: HashMap<String, Suivi>,
}

/// Nouvel essai, propre à cette exécution du serveur.
#[derive(Debug, Clone, Default)]
struct Essai {
    /// Pas avant (horloge qui ne recule pas), et pourquoi.
    remis: Option<(Duration, String)>,
    echecs: u32,
    /// Dernier problème écrit au journal : il ne l'est pas de nouveau tant qu'il dure.
    signale: Option<String>,
}

#[derive(Default)]
struct Etat {
    fichier: Fichier,
    essais: HashMap<String, Essai>,
}

fn nom_de(cle: &Cle) -> &str {
    match cle {
        Cle::Compte(c) => c,
        Cle::Commune => COMMUNE,
    }
}

/// (secondes depuis 1970, temps écoulé depuis le démarrage).
pub type Horloge = Box<dyn Fn() -> (i64, Duration) + Send + Sync>;

/// Réglages et déroulement des analyses automatiques.
pub struct Planificateur {
    chemin: PathBuf,
    etat: Mutex<Etat>,
    horloge: Mutex<Horloge>,
}

fn iso(secondes: i64) -> Option<String> {
    planification::iso_locale(secondes)
}

fn secondes(d: Duration) -> i64 {
    d.as_secs() as i64
}

impl Planificateur {
    /// `data` : canonique, `data/serveur` existe.
    pub fn ouvrir(data: &Path) -> Planificateur {
        let chemin = data.join("serveur").join("analyses.json");
        let fichier = match std::fs::read(&chemin) {
            Ok(o) => serde_json::from_slice(&o).unwrap_or_else(|_| {
                let cote = chemin.with_extension("json.illisible");
                let _ = std::fs::rename(&chemin, &cote);
                eprintln!("analyse automatique : réglages illisibles, mis de côté dans {}.", cote.display());
                Fichier::default()
            }),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Fichier::default(),
            Err(e) => {
                eprintln!("analyse automatique : {} : {e}", chemin.display());
                Fichier::default()
            }
        };
        let debut = Instant::now();
        Planificateur {
            chemin,
            etat: Mutex::new(Etat { fichier, essais: HashMap::new() }),
            horloge: Mutex::new(Box::new(move || (planification::maintenant(), debut.elapsed()))),
        }
    }

    /// Remplace l'horloge (essais).
    pub fn regler_horloge(&self, h: Horloge) {
        *self.horloge.lock().unwrap_or_else(PoisonError::into_inner) = h;
    }

    fn heure(&self) -> (i64, Duration) {
        self.horloge.lock().unwrap_or_else(PoisonError::into_inner)()
    }

    fn verrou(&self) -> MutexGuard<'_, Etat> {
        self.etat.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ecrire(&self, f: &Fichier) -> Result<(), Erreur> {
        crate::base_commune::ecrire_prive(&self.chemin, f)
            .map_err(|e| Erreur::interne(format!("réglage de l'analyse automatique non enregistré : {e}")))
    }

    /// Réglage et résultat d'une bibliothèque ; une autre base commune que celle du réglage repart de zéro.
    fn suivi(&self, cle: &Cle, base: Option<&str>) -> Suivi {
        Self::suivi_de(&self.verrou(), cle, base)
    }

    fn suivi_de(e: &Etat, cle: &Cle, base: Option<&str>) -> Suivi {
        let s = e.fichier.bibliotheques.get(nom_de(cle)).cloned().unwrap_or_default();
        if s.base.as_deref() == base {
            s
        } else {
            Suivi { base: base.map(str::to_string), ..Suivi::default() }
        }
    }

    /// Change le suivi d'une bibliothèque et l'enregistre.
    fn modifier(&self, cle: &Cle, base: Option<&str>, f: impl FnOnce(&mut Suivi)) -> Result<(), Erreur> {
        let mut g = self.verrou();
        let mut suivi = Self::suivi_de(&g, cle, base);
        f(&mut suivi);
        let ancien = g.fichier.bibliotheques.insert(nom_de(cle).into(), suivi);
        let r = self.ecrire(&g.fichier);
        if r.is_err() {
            match ancien {
                Some(a) => g.fichier.bibliotheques.insert(nom_de(cle).into(), a),
                None => g.fichier.bibliotheques.remove(nom_de(cle)),
            };
        }
        r
    }

    // ───────────── Commandes ─────────────

    /// Commande de session (bloquant).
    pub fn executer(&self, s: &Arc<Serveur>, u: &Utilisateur, nom: &str, args: &Value) -> Result<Value, Erreur> {
        match nom {
            "analyse_auto_lire" => Ok(self.lire(s, u)),
            "analyse_auto_definir" => {
                self.definir(s, u, args.as_object().unwrap_or(&Map::new()))?;
                Ok(self.lire(s, u))
            }
            _ => Err(Erreur::nouvelle(404, format!("Commande inconnue : {nom}"))),
        }
    }

    fn definir(&self, s: &Arc<Serveur>, u: &Utilisateur, m: &Map<String, Value>) -> Result<(), Erreur> {
        let cle = match m.get("bibliotheque").and_then(Value::as_str) {
            Some("personnelle") => Cle::Compte(u.profil.clone()),
            Some("commune") if !u.admin => return Err(Erreur::refus("Action réservée aux administrateurs.")),
            Some("commune") => Cle::Commune,
            _ => {
                return Err(Erreur::invalide("arguments invalides : « bibliotheque » (personnelle ou commune) attendu"))
            }
        };
        let voulue = Planification::lire(m.get("planification"))?;
        let base = match disponibilite(s, &cle) {
            Ok(base) => base,
            // Rien à analyser en ce moment : un réglage gardé peut quand même être retiré.
            Err(_) if voulue.jamais() && cle == Cle::Commune => return Ok(()),
            Err(_) if voulue.jamais() => None,
            Err(motif) => return Err(Erreur::nouvelle(409, motif)),
        };
        if self.suivi(&cle, base.as_deref()).planification == voulue {
            return Ok(());
        }
        let jamais = voulue.jamais();
        let maintenant = self.heure().0;
        self.modifier(&cle, base.as_deref(), |x| {
            x.planification = voulue;
            x.depuis = maintenant;
        })?;
        self.verrou().essais.remove(nom_de(&cle));
        if jamais {
            // Arrête l'analyse en cours, sans l'attendre.
            drop(s.profils.exclusions().reserver(Some(cle.clone())));
        }
        self.annoncer(s, &cle);
        Ok(())
    }

    fn lire(&self, s: &Serveur, u: &Utilisateur) -> Value {
        let (maintenant, _) = self.heure();
        let commune = s.base.pour_analyse().filter(|c| u.admin || c.ouverte);
        json!({
            "fuseau": {
                "nom": std::env::var("TZ").ok().filter(|t| !t.trim().is_empty()),
                "maintenant": iso(maintenant),
            },
            "personnelle": self.vue(s, u, &Cle::Compte(u.profil.clone())),
            "commune": commune.map(|_| self.vue(s, u, &Cle::Commune)),
        })
    }

    /// Une bibliothèque telle que ce compte peut la voir.
    fn vue(&self, s: &Serveur, u: &Utilisateur, cle: &Cle) -> Value {
        let detaillee = u.admin || *cle != Cle::Commune;
        let dispo = disponibilite(s, cle);
        let base = dispo.as_ref().ok().and_then(Option::as_deref);
        let suivi = self.suivi(cle, base);
        let essai = self.verrou().essais.get(nom_de(cle)).cloned().unwrap_or_default();
        let en_cours = s.profils.exclusions().en_cours();
        let (maintenant, ecoule) = self.heure();
        let rythme = suivi.planification.rythme().unwrap_or_default();
        let du = rythme.suivant(suivi.depuis.min(maintenant)).filter(|_| dispo.is_ok());
        let pas_avant = |d: Duration| maintenant + secondes(d.saturating_sub(ecoule));
        let (etat, attente, prochain) = match (du, essai.remis) {
            _ if en_cours.as_ref() == Some(cle) => ("enCours", None, rythme.suivant(maintenant)),
            (None, _) => ("inactive", None, None),
            (Some(du), _) if du > maintenant => ("planifiee", None, Some(du)),
            (_, Some((quand, motif))) if quand > ecoule => ("attente", Some(motif), Some(pas_avant(quand))),
            (Some(_), _) if en_cours.is_some() => ("attente", Some(AUTRE_ANALYSE.into()), Some(maintenant)),
            (Some(_), _) => ("planifiee", None, Some(pas_avant(APRES_DEMARRAGE))),
        };
        let mut dernier = json!(suivi.dernier);
        if !detaillee {
            // Ni nombre, ni dossier : il ne voit peut-être qu'une partie de cette bibliothèque.
            dernier = suivi
                .dernier
                .map_or(Value::Null, |d| json!({ "debut": d.debut, "fin": d.fin, "dureeSecondes": d.duree_secondes }));
        } else if let Some(Droits::Dossiers(partages)) = s.magasin.droits(&u.profil) {
            // Un dossier qui n'est plus partagé n'est plus nommé.
            if let Some(l) = dernier.get_mut("dossiersSautes").and_then(Value::as_array_mut) {
                l.retain(|d| {
                    let d = Path::new(d["dossier"].as_str().unwrap_or_default());
                    partages.iter().any(|p| d.starts_with(p))
                });
            }
        }
        json!({
            "disponible": dispo.is_ok(),
            "motif": dispo.err(),
            "modifiable": detaillee,
            "detaillee": detaillee,
            "planification": suivi.planification,
            "etat": etat,
            "attente": attente,
            "prochain": prochain.and_then(iso),
            "dernier": dernier,
        })
    }

    fn annoncer(&self, s: &Serveur, cle: &Cle) {
        match cle {
            Cle::Compte(c) => s.profils.emettre(c, EVENEMENT, &json!({ "bibliotheque": "personnelle" })),
            Cle::Commune => {
                for u in s.magasin.comptes() {
                    if u.admin || choix::lire(&s.profils.dossier(&u.profil)) == Choix::Commune {
                        s.profils.emettre(&u.profil, EVENEMENT, &json!({ "bibliotheque": "commune" }));
                    }
                }
            }
        }
    }

    // ───────────── Passages ─────────────

    /// Fait les passages dus, l'un après l'autre, dans le fil appelant. Rend leur nombre, remises comprises.
    pub fn tour(&self, s: &Arc<Serveur>) -> usize {
        self.oublier_supprimes(s);
        let mut faits = HashSet::new();
        while let Some(cle) = self.a_faire(s, &faits) {
            self.passer(s, &cle);
            faits.insert(cle);
        }
        faits.len()
    }

    /// Passage dû depuis le plus longtemps, sauf `faits`.
    fn a_faire(&self, s: &Serveur, faits: &HashSet<Cle>) -> Option<Cle> {
        let (maintenant, ecoule) = self.heure();
        if ecoule < APRES_DEMARRAGE {
            return None;
        }
        let actives: Vec<Cle> = {
            let g = self.verrou();
            let l = g.fichier.bibliotheques.iter().filter(|(nom, x)| {
                !x.planification.jamais()
                    && !g.essais.get(*nom).and_then(|e| e.remis.as_ref()).is_some_and(|(quand, _)| *quand > ecoule)
            });
            l.map(|(nom, _)| if nom == COMMUNE { Cle::Commune } else { Cle::Compte(nom.clone()) }).collect()
        };
        let mut dus = Vec::new();
        for cle in actives.into_iter().filter(|c| !faits.contains(c)) {
            let Ok(base) = disponibilite(s, &cle) else { continue };
            let mut suivi = self.suivi(&cle, base.as_deref());
            if suivi.depuis > maintenant {
                // Horloge reculée : le compte repart de la nouvelle heure.
                suivi.depuis = maintenant;
                if let Err(e) = self.modifier(&cle, base.as_deref(), |x| x.depuis = maintenant) {
                    eprintln!("analyse automatique : {}", e.message);
                }
            }
            let du = suivi.planification.rythme().and_then(|r| r.suivant(suivi.depuis));
            if let Some(du) = du.filter(|d| *d <= maintenant) {
                dus.push((du, cle));
            }
        }
        dus.into_iter().min_by_key(|(du, _)| *du).map(|(_, cle)| cle)
    }

    fn oublier_supprimes(&self, s: &Serveur) {
        let comptes: HashSet<String> = s.magasin.comptes().into_iter().map(|u| u.profil).collect();
        let mut g = self.verrou();
        let avant = g.fichier.bibliotheques.len();
        g.fichier.bibliotheques.retain(|c, _| c == COMMUNE || comptes.contains(c));
        g.essais.retain(|c, _| c == COMMUNE || comptes.contains(c));
        if g.fichier.bibliotheques.len() != avant {
            if let Err(e) = self.ecrire(&g.fichier) {
                eprintln!("analyse automatique : {}", e.message);
            }
        }
    }

    fn passer(&self, s: &Arc<Serveur>, cle: &Cle) {
        let Ok(base) = disponibilite(s, cle) else { return };
        let (debut, chrono) = self.heure();
        let exclusions = s.profils.exclusions();
        let resultat = match exclusions.commencer(cle) {
            None => Err(Echec::Occupee(OCCUPEE.into())),
            // Contrôlé une fois la place prise : une demande qui arrive ensuite arrête l'analyse.
            Some(_) if est_occupee(s, cle) => Err(Echec::Occupee(OCCUPEE.into())),
            Some(travail) => {
                self.annoncer(s, cle);
                let essai = || passage::analyser(s, cle, &travail, debut);
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(essai))
                    .unwrap_or_else(|_| Err(Echec::Panne { detail: "l'analyse a planté".into() }))
            }
        };
        comicrust_core::db::rendre_memoire();
        let (fin, ecoule) = self.heure();
        self.noter(s, cle, base.as_deref(), resultat, (debut, chrono), (fin, ecoule));
        // Page ouverte : ses livres se mettent à jour sans attendre le prochain sondage de sa base.
        if let Cle::Compte(c) = cle {
            if let Some(p) = s.profils.ouvert(c) {
                p.services.surveillance.reessayer();
            }
        }
        self.annoncer(s, cle);
    }

    fn noter(
        &self,
        s: &Serveur,
        cle: &Cle,
        base: Option<&str>,
        resultat: Result<comicrust_core::scanner::ScanReport, Echec>,
        (debut, chrono): (i64, Duration),
        (fin, ecoule): (i64, Duration),
    ) {
        let qui = match cle {
            Cle::Commune => "bibliothèque commune".to_string(),
            Cle::Compte(c) => {
                let u = s.magasin.comptes().into_iter().find(|u| u.profil == *c);
                format!("bibliothèque de {}", u.map_or_else(|| "?".into(), |u| u.identifiant))
            }
        };
        let admin = *cle == Cle::Commune || matches!(s.magasin.droits(nom_de(cle)), Some(Droits::Tout));
        // Un passage fini compte ; sinon il est refait plus tard.
        let (mut p, fait, probleme, remise) = match resultat {
            Ok(r) => {
                let p = Passage::du_rapport(&r);
                let sautes: Vec<String> =
                    p.dossiers_sautes.iter().take(5).map(|d| format!("{:?} ({})", d.dossier, d.message)).collect();
                let probleme = (!sautes.is_empty()).then(|| {
                    let reste = r.skipped.len() - sautes.len();
                    let suite = if reste > 0 { format!(", et {reste} autres") } else { String::new() };
                    format!(
                        "dossiers sautés, aucun de leurs livres n'est marqué manquant : {}{suite}",
                        sautes.join(", ")
                    )
                });
                let cede = p.resultat == Resultat::Interrompue;
                let remise = cede.then(|| (REMISE, "L'analyse a laissé la place à une autre opération.".to_string()));
                (p, !cede, probleme, remise)
            }
            Err(Echec::Occupee(motif)) => {
                let mut g = self.verrou();
                g.essais.entry(nom_de(cle).into()).or_default().remis = Some((ecoule + REMISE, motif));
                return;
            }
            Err(Echec::SansObjet(motif)) => (Passage::echec(Some(motif)), true, None, None),
            Err(Echec::Panne { detail }) => {
                let echecs = self.verrou().essais.get(nom_de(cle)).map_or(0, |e| e.echecs);
                let delai = (REMISE * (1 << echecs.min(3))).min(REMISE_MAX);
                let message = if admin { detail.clone() } else { PANNE.to_string() };
                let attente = "La dernière analyse a échoué : le serveur va réessayer.".to_string();
                (Passage::echec(Some(message)), false, Some(detail), Some((delai, attente)))
            }
        };
        p.debut = iso(debut).unwrap_or_default();
        p.fin = iso(fin).unwrap_or_default();
        p.duree_secondes = ecoule.saturating_sub(chrono).as_secs();
        if p.a_change() {
            println!(
                "Analyse automatique, {qui} : {} ajoutés, {} mis à jour, {} déplacés, {} retrouvés, {} manquants en {} s.",
                p.ajoutes, p.mis_a_jour, p.deplaces, p.retrouves, p.manquants, p.duree_secondes
            );
        }
        let echec = p.resultat == Resultat::Echec && !fait;
        let rythme = self.suivi(cle, base).planification.rythme().unwrap_or_default();
        {
            let mut g = self.verrou();
            let e = g.essais.entry(nom_de(cle).into()).or_default();
            if let Some(m) = &probleme {
                if e.signale.as_ref() != Some(m) {
                    eprintln!("Analyse automatique, {qui} : {m}");
                }
            }
            // Une analyse interrompue n'a pas tout vu : le problème signalé dure peut-être encore.
            if probleme.is_some() || fait {
                e.signale = probleme;
            }
            e.echecs = if echec { e.echecs + 1 } else { 0 };
            e.remis = remise.map(|(delai, motif)| {
                let suivant = rythme.suivant(fin).map_or(delai, |t| Duration::from_secs((t - fin).max(0) as u64));
                (ecoule + delai.min(suivant), motif)
            });
        }
        let r = self.modifier(cle, base, |x| {
            x.dernier = Some(p);
            if fait {
                x.depuis = fin;
            }
        });
        if let Err(e) = r {
            eprintln!("analyse automatique : {}", e.message);
        }
    }
}

/// Peut-on analyser cette bibliothèque ? Rend l'identité de la base commune, ou le motif à montrer.
fn disponibilite(s: &Serveur, cle: &Cle) -> Result<Option<String>, String> {
    match cle {
        Cle::Commune => {
            let Some(c) = s.base.pour_analyse() else {
                return Err("Aucune bibliothèque commune n'est réglée.".into());
            };
            let c = c.modifiable().ok_or(
                "Les dossiers de la bibliothèque commune sont gérés par ComicRack : c'est lui qui ajoute les livres.",
            )?;
            Ok(Some(c.identite))
        }
        Cle::Compte(profil) => {
            let dossier = s.profils.dossier(profil);
            match choix::lire(&dossier) {
                Choix::Personnelle(true) if dossier.join(SQLITE_FILE_NAME).is_file() => {
                    let sqlite = reglages::lire(&dossier)
                        .is_ok_and(|r| r.mode == Some(reglages::Mode::Autonome) && r.store_mysql.is_none());
                    if sqlite {
                        return Ok(None);
                    }
                    Err("Cette bibliothèque ne s'analyse pas sur ce serveur.".into())
                }
                Choix::Commune => {
                    Err("Ce compte utilise la bibliothèque commune : l'analyse automatique de sa bibliothèque \
                                       personnelle est suspendue."
                        .into())
                }
                _ => Err("La bibliothèque personnelle de ce compte n'est pas encore configurée.".into()),
            }
        }
    }
}

/// Une opération demandée par un compte est-elle en cours sur cette bibliothèque ?
fn est_occupee(s: &Serveur, cle: &Cle) -> bool {
    let travaille = |p: &Profil| {
        p.services.biblio.est_occupee() || p.services.scripts.occupe() || p.services.manquants.est_occupe()
    };
    match cle {
        Cle::Compte(c) => {
            s.base.copie_personnelle(&s.profils.dossier(c)) || s.profils.ouvert(c).is_some_and(|p| travaille(&p))
        }
        Cle::Commune => {
            s.base.migration_en_cours()
                || s.magasin
                    .comptes()
                    .iter()
                    .filter_map(|u| s.profils.ouvert(&u.profil))
                    .any(|p| matches!(&*p.source(), Source::Commune { .. }) && travaille(&p))
        }
    }
}

/// `lancer_scan_auto` (ouverture de la page) pendant une analyse automatique de la même bibliothèque : rien à lancer.
pub fn deja_en_cours(profils: &Profils, profil: &Profil) -> bool {
    profils.exclusions().en_cours() == Some(Profils::cle_analyse(profil))
}

// ───────────────────────────── Fil ─────────────────────────────

/// Le fil appelant, et ceux qu'il crée, passent après tout le reste pour le processeur et le disque.
fn faible_priorite() {
    // SAFETY: appels système sans pointeur, sur le fil courant (0) ; un refus est sans conséquence.
    unsafe {
        libc::setpriority(libc::PRIO_PROCESS, 0, 19);
        #[cfg(target_os = "linux")]
        {
            /// `IOPRIO_WHO_PROCESS`, puis classe « au mieux », dernier rang.
            const FIL: libc::c_int = 1;
            const DERNIER: libc::c_int = (2 << 13) | 7;
            libc::syscall(libc::SYS_ioprio_set, FIL, 0, DERNIER);
        }
    }
}

/// Lance le fil des analyses automatiques. Il s'arrête avec le serveur.
pub fn demarrer(serveur: &Arc<Serveur>) {
    let serveur: Weak<Serveur> = Arc::downgrade(serveur);
    let lance = std::thread::Builder::new().name("comicrust-planif".into()).spawn(move || {
        faible_priorite();
        while let Some(s) = serveur.upgrade() {
            s.analyses.tour(&s);
            drop(s);
            std::thread::sleep(PAS);
        }
    });
    if let Err(e) = lance {
        eprintln!("analyse automatique impossible : {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planifications_acceptees() {
        let lire = |v: Value| Planification::lire(Some(&v)).ok().and_then(|p| p.rythme());
        assert_eq!(lire(json!({ "frequence": "jamais", "heure": "03:00" })), Some(Rythme::Jamais));
        assert_eq!(lire(json!({ "frequence": "6h" })), Some(Rythme::Heures(6)));
        let q = |h: &str| lire(json!({ "frequence": "quotidienne", "heure": h }));
        assert_eq!(q("23:59"), Some(Rythme::Quotidien { heure: 23, minute: 59 }));
        for h in ["24:00", "03:60", "3:30", "+3:30", "03h30", "é3:3", "03:3 ", ""] {
            assert_eq!(q(h), None, "{h}");
        }
        assert_eq!(lire(json!({ "frequence": "quotidienne" })), None);
        assert_eq!(lire(json!({ "frequence": "2h" })), None);
    }

    #[test]
    fn commandes_connues() {
        for nom in PASSENT_DEVANT {
            assert!(crate::commandes::autorisee(nom).is_some(), "{nom}");
        }
        for nom in SCRIPTS_DEVANT {
            assert!(crate::scripts::COMMANDES.contains(nom), "{nom}");
        }
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn priorite_transmise_aux_fils_crees() {
        let rang = || unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) };
        let avant = rang();
        let vu = std::thread::spawn(move || {
            faible_priorite();
            (rang(), std::thread::spawn(rang).join().unwrap())
        });
        assert_eq!(vu.join().unwrap(), (19, 19));
        assert_eq!(rang(), avant, "les autres fils ne changent pas");
    }
}
