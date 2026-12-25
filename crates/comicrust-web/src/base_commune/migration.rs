//! Copie d'une bibliothèque vers une autre (`docs/docker/API.md`, section 11.7), au-dessus de
//! [`comicrust_core::store::copie`], qui garantit que la source n'est jamais modifiée et qu'une copie inachevée
//! n'est jamais prise pour une base.
//!
//! Une seule migration par serveur. Elle tourne dans son fil, indépendant de la page qui l'a lancée. Son état est
//! dans `<data>/serveur/migration.json` (`0600`, mot de passe chiffré), écrit à chaque étape : après un arrêt du
//! serveur elle est « interrompue » et ne reprend que sur ordre.
//!
//! L'avancement de lecture n'est jamais écrit dans une base commune : à la bascule, il va dans
//! `lecture-commune.db` du compte, ou dans sa base personnelle.

use super::*;
use comicrust_core::library::LibraryBook;
use comicrust_core::store::copie::{Avancement, Chemins, Demande, ErreurCopie, Etape as EtapeCopie, SiNonVide, Suivi};
use comicrust_core::store::new_book_id;
use comicrust_tauri::lecture_compte::{Lecture, LectureCompte};
use comicrust_tauri::reglages::{self, Mode as ModeBiblio};
use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

/// 5 événements par seconde au plus.
const PERIODE: Duration = Duration::from_millis(200);
/// Attente de la fin du lot en cours à l'arrêt du serveur.
const DELAI_ARRET: Duration = Duration::from_secs(8);
const AVANCEMENT_MANQUE: &str = "l'avancement de lecture n'a pas été repris";
const NOM_PERSONNELLE: &str = "Bibliothèque personnelle";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Etape {
    Lecture,
    Copie,
    Verification,
    /// Copie sûre : il reste à basculer.
    Verifiee,
    Terminee,
    /// Panne, coupure ou arrêt du serveur.
    Interrompue,
    Annulee,
    Echec,
}

impl Etape {
    fn active(self) -> bool {
        matches!(self, Etape::Lecture | Etape::Copie | Etape::Verification)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Nature {
    Copie,
    Import,
    Fusion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum GenreCible {
    Personnelle,
    Commune,
    Mysql,
}

/// Que faire de l'avancement qu'un compte a déjà sur la base commune.
#[derive(Clone, Copy)]
enum Regle {
    Fixer,
    /// La lecture la plus récente et la page la plus avancée.
    Reunir,
    /// Seulement les livres jamais lus ici.
    Completer,
}

/// Avancement à écrire pour un compte.
struct Report {
    compte: String,
    lectures: Vec<(String, Lecture)>,
    regle: Regle,
}

/// Bibliothèque d'un côté de la migration.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Cote {
    /// Celle du compte qui a lancé la migration.
    Personnelle,
    /// Base MySQL de ComicRust.
    Comicrust(ConnexionEnregistree),
    Comicrack {
        connexion: ConnexionEnregistree,
        comicdb: Option<PathBuf>,
    },
    Comicdb(PathBuf),
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Options {
    listes: bool,
    dossiers: bool,
    /// L'avancement de la source est celui du compte qui migre.
    moi: bool,
}

#[derive(Clone, Serialize, Deserialize)]
struct Travail {
    id: String,
    /// Compte (nom de profil) qui l'a lancée.
    compte: String,
    lancee_par: String,
    source: Cote,
    /// La source est la base commune réglée à ce moment-là.
    source_commune: bool,
    cible: Cote,
    genre_cible: GenreCible,
    nature: Nature,
    /// Chemins à mettre en forme du conteneur ; `None` : gardés tels quels.
    correspondances: Option<Vec<Correspondance>>,
    options: Options,
    etape: Etape,
    fait: usize,
    total: usize,
    source_texte: String,
    cible_texte: String,
    debut: String,
    fin: Option<String>,
    message: Option<String>,
    bilan: Option<Value>,
    /// Compte qui suivait ComicRack avant la bascule : il garde ce qu'il voyait.
    #[serde(default)]
    suiveur: Option<String>,
    /// Bibliothèque en service, avancement de lecture pas encore repris.
    #[serde(default)]
    avancement_manque: bool,
}

impl Travail {
    fn peut(&self) -> Vec<&'static str> {
        match self.etape {
            e if e.active() => vec!["annuler"],
            Etape::Verifiee => vec!["basculer", "reprendre", "oublier"],
            Etape::Terminee if self.avancement_manque => vec!["avancement", "oublier"],
            Etape::Terminee => vec!["oublier"],
            _ => vec!["reprendre", "oublier"],
        }
    }

    fn exiger(&self, action: &str) -> Result<(), Erreur> {
        if self.peut().contains(&action) {
            return Ok(());
        }
        Err(Erreur::nouvelle(409, "Cette action n'est pas possible à cette étape de la migration."))
    }

    fn json(&self) -> Value {
        json!({
            "id": self.id, "nature": self.nature, "etape": self.etape, "fait": self.fait, "total": self.total,
            "source": self.source_texte, "cible": self.cible_texte, "cibleGenre": self.genre_cible,
            "lanceePar": self.lancee_par, "debut": self.debut, "fin": self.fin, "message": self.message,
            "bilan": self.bilan, "peut": self.peut(),
        })
    }

    /// Lit ou remplace la base personnelle du compte.
    fn personnelle(&self) -> bool {
        matches!(self.source, Cote::Personnelle) || matches!(self.cible, Cote::Personnelle)
    }
}

pub(super) struct Migration {
    chemin: PathBuf,
    travail: Mutex<Option<Travail>>,
    /// Copie en cours.
    suivi: Mutex<Option<Arc<Suivi>>>,
    /// Effacer ce qui a été copié, une fois l'arrêt demandé effectif.
    effacer: AtomicBool,
    /// Le serveur s'arrête.
    arret: AtomicBool,
}

impl Migration {
    pub fn ouvrir(serveur: &Path) -> Migration {
        let chemin = serveur.join("migration.json");
        let mut travail: Option<Travail> = match std::fs::read(&chemin) {
            Ok(o) => serde_json::from_slice(&o).unwrap_or_else(|_| {
                let cote = chemin.with_extension("json.illisible");
                let _ = std::fs::rename(&chemin, &cote);
                eprintln!("migration : état illisible, mis de côté dans {}.", cote.display());
                None
            }),
            Err(_) => None,
        };
        if let Some(t) = travail.as_mut().filter(|t| t.etape.active()) {
            t.etape = Etape::Interrompue;
            t.message = Some("Le serveur s'est arrêté pendant la copie. Elle peut reprendre.".into());
            println!("Migration interrompue par l'arrêt précédent du serveur : à reprendre dans l'interface.");
        }
        let m = Migration {
            chemin,
            travail: Mutex::new(travail),
            suivi: Mutex::default(),
            effacer: AtomicBool::new(false),
            arret: AtomicBool::new(false),
        };
        m.ecrire().unwrap_or_else(|e| eprintln!("migration : {e}"));
        m
    }

    fn verrou(&self) -> MutexGuard<'_, Option<Travail>> {
        self.travail.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn suivi(&self) -> MutexGuard<'_, Option<Arc<Suivi>>> {
        self.suivi.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ecrire(&self) -> Result<(), String> {
        let g = self.verrou();
        let r = match &*g {
            Some(t) => ecrire_prive(&self.chemin, t),
            None => match std::fs::remove_file(&self.chemin) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        };
        r.map_err(|e| format!("état de la migration non enregistré : {e}"))
    }

    /// Connexions MySQL enregistrées, passées à `f` ; l'état est réécrit si l'une d'elles change (`f` rend vrai).
    pub(super) fn connexions(&self, mut f: impl FnMut(&mut ConnexionEnregistree) -> bool) {
        let mut change = false;
        if let Some(t) = self.verrou().as_mut() {
            for c in [&mut t.source, &mut t.cible] {
                if let Cote::Comicrust(c) | Cote::Comicrack { connexion: c, .. } = c {
                    change |= f(c);
                }
            }
        }
        if change {
            self.ecrire().unwrap_or_else(|e| eprintln!("migration : {e}"));
        }
    }

    /// `409` pendant une copie : le réglage de la base commune ne change pas dessous.
    pub fn refuser_pendant(&self) -> Result<(), Erreur> {
        if self.verrou().as_ref().is_some_and(|t| t.etape.active()) {
            return Err(Erreur::nouvelle(409, "Une migration est en cours : attendre sa fin ou l'arrêter."));
        }
        Ok(())
    }

    /// Change le travail `id`, l'enregistre et le rend. `None` : ce n'est plus lui.
    fn changer(&self, id: &str, f: impl FnOnce(&mut Travail)) -> Option<Travail> {
        let t = {
            let mut g = self.verrou();
            let t = g.as_mut().filter(|t| t.id == id)?;
            f(t);
            t.clone()
        };
        self.ecrire().unwrap_or_else(|e| eprintln!("migration : {e}"));
        Some(t)
    }

    fn demandee(&self, m: &Map<String, Value>) -> Result<Travail, Erreur> {
        let id = m.get("id").and_then(Value::as_str);
        let id = id.ok_or_else(|| Erreur::invalide("arguments invalides : « id » (texte) attendu"))?;
        let t = self.verrou().clone().filter(|t| t.id == id);
        t.ok_or_else(|| Erreur::nouvelle(409, "Cette migration n'est plus celle du serveur : relire son état."))
    }
}

fn erreur_copie(e: ErreurCopie) -> Erreur {
    match e {
        ErreurCopie::Invalide(m) => Erreur::invalide(m),
        ErreurCopie::Conflit(m) => Erreur::nouvelle(409, m),
        ErreurCopie::Base(m) => injoignable(m),
        ErreurCopie::Annulee => Erreur::nouvelle(409, e.to_string()),
    }
}

/// Avancement enregistré dans une base.
fn lectures_de(source: &copie::Source) -> Result<Vec<(String, Lecture)>, Erreur> {
    let mut toutes = Vec::new();
    copie::lire_avancement(source, |lot| {
        toutes.extend(lot.iter().map(|l| {
            let lecture = Lecture {
                page: l.page_courante.unwrap_or(0),
                derniere: l.derniere_page.unwrap_or(0),
                ouvert: l.ouvert.clone(),
                ouvertures: l.ouvertures.unwrap_or(0),
            };
            (l.id.clone(), lecture)
        }));
        Ok(())
    })
    .map_err(erreur_copie)?;
    Ok(toutes)
}

/// Ce que voit, base ComicRack ouverte, le compte qui en suit l'avancement.
fn vue_du_suiveur(profil: &Path, source: &copie::Source) -> Result<Vec<(String, Lecture)>, Erreur> {
    let compte = LectureCompte::ouvrir(profil, true).map_err(Erreur::interne)?;
    let mut fiches: Vec<LibraryBook> = lectures_de(source)?
        .into_iter()
        .map(|(id, l)| {
            let mut b = LibraryBook { id, ..Default::default() };
            l.poser(&mut b);
            b
        })
        .collect();
    compte.habiller(fiches.iter_mut());
    Ok(compte.toutes())
}

impl BaseCommune {
    /// La base personnelle de ce profil est-elle en cours de copie ?
    pub fn copie_personnelle(&self, profil: &Path) -> bool {
        let g = self.migration.verrou();
        let nom = profil.file_name().and_then(|n| n.to_str());
        g.as_ref().is_some_and(|t| t.etape.active() && t.personnelle() && nom == Some(&t.compte))
    }

    /// Arrêt du serveur : la copie s'arrête après le lot en cours ; elle pourra reprendre.
    pub fn arreter(&self) {
        self.migration.arret.store(true, Ordering::SeqCst);
        let Some(s) = self.migration.suivi().clone() else { return };
        s.annuler();
        let debut = Instant::now();
        while self.migration.suivi().is_some() && debut.elapsed() < DELAI_ARRET {
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    pub(super) fn migrer(
        &self,
        d: &Dependances,
        u: &Utilisateur,
        nom: &str,
        m: &Map<String, Value>,
    ) -> Result<Value, Erreur> {
        match nom {
            "migration_etat" => Ok(self.migration.verrou().as_ref().map_or(Value::Null, Travail::json)),
            "migration_apercu" => self.apercu_migration(d, u, m),
            "migration_lancer" => self.lancer(d, u, m),
            "migration_annuler" => {
                let effacer = booleen(m, "effacer")?;
                self.migration.demandee(m)?.exiger("annuler")?;
                self.migration.effacer.store(effacer, Ordering::SeqCst);
                if let Some(s) = &*self.migration.suivi() {
                    s.annuler();
                }
                Ok(Value::Null)
            }
            "migration_reprendre" => {
                let _travail = self.travailler();
                let t = self.migration.demandee(m)?;
                t.exiger("reprendre")?;
                self.demarrer(d, t)?;
                Ok(Value::Null)
            }
            "migration_oublier" => {
                let _travail = self.travailler();
                let t = self.migration.demandee(m)?;
                t.exiger("oublier")?;
                self.effacer_copie(d, &t)?;
                *self.migration.verrou() = None;
                self.migration.ecrire().map_err(Erreur::interne)?;
                self.diffuser(d, &Value::Null);
                Ok(Value::Null)
            }
            "migration_basculer" => {
                let _travail = self.travailler();
                let mut t = self.migration.demandee(m)?;
                t.exiger("basculer")?;
                let mut manque = None;
                match t.cible {
                    Cote::Personnelle if t.compte != u.profil => {
                        return Err(Erreur::refus(format!(
                            "Cette copie remplace la bibliothèque personnelle de {} : à basculer depuis ce compte.",
                            t.lancee_par
                        )));
                    }
                    Cote::Personnelle => self.basculer_personnelle(d, &t)?,
                    _ => {
                        let ouverte = m.get("ouverteAuxComptes").and_then(Value::as_bool);
                        manque = self.basculer_commune(d, &mut t, ouverte)?;
                    }
                }
                let fini = self.migration.changer(&t.id, |t| {
                    t.etape = Etape::Terminee;
                    t.fin = Some(maintenant());
                    t.avancement_manque = manque.is_some();
                    t.message = manque.map(|e| format!("Bibliothèque en service, mais {AVANCEMENT_MANQUE} : {e}"));
                });
                self.diffuser(d, &fini.map_or(Value::Null, |t| t.json()));
                Ok(Value::Null)
            }
            "migration_avancement" => {
                let _travail = self.travailler();
                let t = self.migration.demandee(m)?;
                t.exiger("avancement")?;
                self.reprendre_avancement(d, &t)?;
                let fini = self.migration.changer(&t.id, |t| {
                    t.avancement_manque = false;
                    t.message = None;
                });
                self.diffuser(d, &fini.map_or(Value::Null, |t| t.json()));
                Ok(Value::Null)
            }
            _ => Err(Erreur::nouvelle(404, format!("Commande inconnue : {nom}"))),
        }
    }

    fn diffuser(&self, d: &Dependances, etat: &Value) {
        for u in d.magasin.comptes().iter().filter(|u| u.admin) {
            d.profils.emettre(&u.profil, "migration-progression", etat);
        }
    }

    // ───────────── Demande ─────────────

    fn reglage_commun(&self) -> Result<Reglage, Erreur> {
        let r = self.verrou().fichier.reglage.clone();
        r.ok_or_else(|| Erreur::nouvelle(409, "Aucune base commune n'est réglée."))
    }

    /// Migration décrite par la demande, combinaison vérifiée.
    fn lire_demande(&self, d: &Dependances, u: &Utilisateur, m: &Map<String, Value>) -> Result<Travail, Erreur> {
        let cote = |nom: &str| {
            let o = m.get(nom).and_then(Value::as_object);
            let o = o.ok_or_else(|| Erreur::invalide(format!("arguments invalides : « {nom} » (objet) attendu")))?;
            Ok::<_, Erreur>((o, o.get("genre").and_then(Value::as_str).unwrap_or_default()))
        };
        let ((s, genre_source), (c, genre_cible)) = (cote("source")?, cote("cible")?);
        let connexion =
            |o: &Map<String, Value>| self.a_enregistrer(Saisie::lire(o.get("connexion").unwrap_or(&Value::Null))?);
        let comicdb = match s.get("comicdb") {
            None | Some(Value::Null) => None,
            Some(Value::String(t)) => Some(self.verifier_comicdb(d.bac, t)?),
            Some(_) => return Err(Erreur::invalide("arguments invalides : « comicdb » (chemin) attendu")),
        };
        let mut lignes_commune = Vec::new();
        let source = match genre_source {
            "personnelle" => {
                if !d.profils.dossier(&u.profil).join(SQLITE_FILE_NAME).is_file() {
                    return Err(Erreur::invalide("Ce compte n'a pas de bibliothèque personnelle."));
                }
                Cote::Personnelle
            }
            "commune" => {
                let r = self.reglage_commun()?;
                lignes_commune = r.correspondances;
                match r.cible {
                    CibleBase::Autonome => Cote::Comicrust(r.connexion),
                    CibleBase::Comicrack => Cote::Comicrack { connexion: r.connexion, comicdb: r.comicdb },
                }
            }
            "comicrack" => Cote::Comicrack { connexion: connexion(s)?, comicdb },
            "comicdb" => Cote::Comicdb(comicdb.ok_or_else(|| Erreur::invalide("Choisir le fichier ComicDb.xml."))?),
            _ => return Err(Erreur::invalide("arguments invalides : « source.genre » inconnu")),
        };
        let de_comicrack = matches!(source, Cote::Comicrack { .. } | Cote::Comicdb(_));
        let lignes = correspondances(m.get("correspondances").unwrap_or(&json!([])))?;
        let table = || {
            Correspondances::valider(&lignes, &self.bibliotheques, &lignes_commune)
                .map(|t| Some(t.lignes().to_vec()))
                .map_err(erreur_table)
        };
        let impossible = || Erreur::invalide("Cette migration n'est pas possible : choisir une autre destination.");
        let (cible, genre_cible, nature, correspondances) = match (genre_cible, &source) {
            ("mysql", Cote::Personnelle) => (Cote::Comicrust(connexion(c)?), GenreCible::Mysql, Nature::Copie, None),
            ("mysql", _) if de_comicrack => {
                (Cote::Comicrust(connexion(c)?), GenreCible::Mysql, Nature::Import, table()?)
            }
            ("personnelle", Cote::Comicrust(_)) => {
                (Cote::Personnelle, GenreCible::Personnelle, Nature::Copie, Some(lignes_commune.clone()))
            }
            ("personnelle", _) if de_comicrack => {
                (Cote::Personnelle, GenreCible::Personnelle, Nature::Import, table()?)
            }
            ("commune", _) if de_comicrack && genre_source != "commune" => {
                let r = self.reglage_commun()?;
                if r.cible != CibleBase::Autonome {
                    return Err(impossible());
                }
                // La table du réglage sert d'abord (voir `demande`), celle de la demande la complète.
                let table = Correspondances::valider(&lignes, &self.bibliotheques, &r.correspondances);
                let table = table.map_err(erreur_table)?.lignes().to_vec();
                (Cote::Comicrust(r.connexion), GenreCible::Commune, Nature::Fusion, Some(table))
            }
            _ => return Err(impossible()),
        };
        let o = m.get("options").and_then(Value::as_object);
        let option = |n: &str| o.and_then(|o| o.get(n)).and_then(Value::as_bool).unwrap_or(true);
        let moi = o.and_then(|o| o.get("avancement")).and_then(Value::as_str) == Some("moi");
        Ok(Travail {
            id: new_book_id(),
            compte: u.profil.clone(),
            lancee_par: u.identifiant.clone(),
            source,
            source_commune: genre_source == "commune",
            cible,
            genre_cible,
            nature,
            correspondances,
            options: Options { listes: option("listes"), dossiers: option("dossiers"), moi },
            etape: Etape::Lecture,
            fait: 0,
            total: 0,
            source_texte: String::new(),
            cible_texte: String::new(),
            debut: maintenant(),
            fin: None,
            message: None,
            bilan: None,
            suiveur: None,
            avancement_manque: false,
        })
    }

    /// Réglage de la commune qui reçoit un ajout. Une reprise ne vaut que si c'est toujours la même base.
    fn commune_visee(&self, t: &Travail) -> Result<Reglage, Erreur> {
        let r = self.reglage_commun()?;
        let base = |c: &ConnexionEnregistree| (c.serveur.clone(), c.port, c.base.clone());
        match &t.cible {
            Cote::Comicrust(c) if r.cible == CibleBase::Autonome && base(c) == base(&r.connexion) => Ok(r),
            _ => Err(Erreur::nouvelle(409, "La bibliothèque commune n'est plus la même : oublier cette migration.")),
        }
    }

    /// Demande au cœur. Le mot de passe est relu à chaque fois.
    fn demande(&self, d: &Dependances, t: &Travail) -> Result<Demande, Erreur> {
        let fichier = || d.profils.dossier(&t.compte).join(SQLITE_FILE_NAME);
        let config = |c: &ConnexionEnregistree| c.config(&self.secrets).map_err(injoignable);
        let source = match &t.source {
            Cote::Personnelle => copie::Source::Comicrust(StoreConfig::Sqlite(fichier())),
            Cote::Comicrust(c) => copie::Source::Comicrust(StoreConfig::MySql(config(c)?)),
            Cote::Comicrack { connexion, comicdb } => {
                copie::Source::ComicrackMysql { connexion: config(connexion)?, comicdb: comicdb.clone() }
            }
            Cote::Comicdb(f) => copie::Source::Comicdb(f.clone()),
        };
        let commune = if t.genre_cible == GenreCible::Commune { Some(self.commune_visee(t)?) } else { None };
        let cible = match &t.cible {
            Cote::Comicrust(c) => copie::Cible::MySql(en_ecriture(config(c)?, table_vide())),
            _ => copie::Cible::Fichier(fichier()),
        };
        let si_non_vide = match (t.genre_cible, t.nature) {
            (GenreCible::Mysql, _) => SiNonVide::Refuser,
            (GenreCible::Personnelle, Nature::Copie) => SiNonVide::Remplacer,
            _ => SiNonVide::Fusionner,
        };
        // Avancement propre au compte : écrit par le cœur seulement s'il vient de la base de ComicRack et va dans
        // la base personnelle. Dans les autres cas, voir la bascule.
        let avec = t.options.moi && matches!(t.cible, Cote::Personnelle) && !t.source_commune;
        let table = |l: &[Correspondance]| Correspondances::enregistrees(l).map_err(erreur_table);
        let chemins = match (&t.correspondances, commune) {
            (l, Some(r)) if !r.correspondances.is_empty() => Chemins::VersCommune {
                base: table(&r.correspondances)?,
                source: table(l.as_deref().unwrap_or_default())?,
            },
            (None, _) => Chemins::TelsQuels,
            (Some(l), _) => Chemins::VersConteneur(table(l)?),
        };
        Ok(Demande {
            id: t.id.clone(),
            source,
            cible,
            si_non_vide,
            avancement: if avec { Avancement::Avec } else { Avancement::Sans },
            chemins,
            listes: t.options.listes,
            dossiers: t.options.dossiers,
        })
    }

    /// Examine les deux côtés. `Err` dans le second élément : pourquoi la migration ne peut pas partir.
    #[allow(clippy::type_complexity)]
    fn examiner_demande(
        &self,
        d: &Dependances,
        t: &mut Travail,
    ) -> Result<(Demande, copie::ExamenSource, copie::ExamenCible, Result<(), String>), Erreur> {
        let demande = self.demande(d, t)?;
        // Rien n'est jamais créé dans la base de ComicRack, même vide de tables de ComicRust.
        let comicrack = match &demande.cible {
            copie::Cible::MySql(c) => db::est_comicrack(c).map_err(|e| injoignable(e.to_string()))?,
            copie::Cible::Fichier(_) => false,
        };
        let mut source = copie::examiner_source(&demande.source).map_err(erreur_copie)?;
        let mut cible = copie::examiner_cible(&demande.cible).map_err(erreur_copie)?;
        for (cote, description) in [(&t.source, &mut source.description), (&t.cible, &mut cible.description)] {
            if matches!(cote, Cote::Personnelle) {
                *description = NOM_PERSONNELLE.into();
            }
        }
        t.source_texte = source.description.clone();
        t.cible_texte = cible.description.clone();
        let refus = if comicrack {
            Err(db::BASE_DE_COMICRACK.into())
        } else if source.livres == 0 {
            Err("La bibliothèque d'origine ne contient aucun livre.".into())
        } else if cible.schema == EtatSchema::Recent {
            Err("La base de destination a été créée par une version plus récente de ComicRust.".into())
        } else if cible.migration.as_ref().is_some_and(|id| *id != t.id) {
            Err("La destination contient la copie inachevée d'une autre migration.".into())
        } else if demande.si_non_vide == SiNonVide::Refuser && !cible.vide {
            Err(format!(
                "La base de destination n'est pas vide ({} livres, {} listes, {} dossiers) : en choisir une autre.",
                cible.livres, cible.listes, cible.dossiers
            ))
        } else {
            Ok(())
        };
        Ok((demande, source, cible, refus))
    }

    fn apercu_migration(&self, d: &Dependances, u: &Utilisateur, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let mut t = self.lire_demande(d, u, m)?;
        let (demande, source, cible, refus) = self.examiner_demande(d, &mut t)?;
        let mut avertissements = Vec::new();
        if matches!(t.source, Cote::Comicrack { comicdb: None, .. }) {
            avertissements.push("Sans copie de ComicDb.xml, ni les listes ni les dossiers surveillés ne sont repris.");
        }
        if matches!(t.cible, Cote::Personnelle) && !cible.vide {
            avertissements.push(match t.nature {
                Nature::Copie => {
                    "La bibliothèque personnelle actuelle sera remplacée. Son fichier reste à côté, sous un autre nom."
                }
                _ => {
                    "Les livres s'ajoutent à une copie de la bibliothèque personnelle ; l'actuelle est gardée à part. \
                     Ceux qui y sont déjà ne changent pas."
                }
            });
        }
        // Ajout à une bibliothèque qui a déjà des livres : ce qui est nouveau, ce qui est déjà là.
        let ajout = if refus.is_ok() && demande.si_non_vide == SiNonVide::Fusionner {
            let r = copie::rapprocher(&demande, false).map_err(erreur_copie)?;
            Some(json!({ "ajoutes": r.ajoutes, "conserves": r.conserves }))
        } else {
            None
        };
        let chemins = match (&t.source, &t.correspondances) {
            (Cote::Comicrack { .. } | Cote::Comicdb(_), Some(lignes)) => {
                // Ajout : la table de la commune, complétée par celle de la demande.
                let mut lignes = lignes.clone();
                if t.genre_cible == GenreCible::Commune {
                    let siennes = self.commune_visee(&t)?.correspondances;
                    let connue =
                        |l: &Correspondance| siennes.iter().any(|s| s.base.to_lowercase() == l.base.to_lowercase());
                    lignes.retain(|l| !connue(l));
                    lignes.extend(siennes);
                }
                let table = Correspondances::enregistrees(&lignes).map_err(erreur_table)?;
                let chemins = copie::chemins_source(&demande.source).map_err(erreur_copie)?;
                Some(chemins::apercu(&table, &chemins, DELAI_APERCU))
            }
            _ => None,
        };
        Ok(json!({
            "source": source,
            "cible": { "description": cible.description, "livres": cible.livres, "listes": cible.listes,
                       "vide": cible.vide, "schema": cible.schema },
            "nature": t.nature,
            "chemins": chemins,
            "ajout": ajout,
            "bloque": refus.err(),
            "avertissements": avertissements,
        }))
    }

    // ───────────── Copie ─────────────

    fn lancer(&self, d: &Dependances, u: &Utilisateur, m: &Map<String, Value>) -> Result<Value, Erreur> {
        let libre = || match &*self.migration.verrou() {
            Some(t) if t.etape != Etape::Terminee => {
                Err(Erreur::nouvelle(409, "Une autre migration n'est pas terminée : la finir ou l'oublier d'abord."))
            }
            _ => Ok(()),
        };
        libre()?;
        let revision = self.verrou().fichier.revision;
        let mut t = self.lire_demande(d, u, m)?;
        if t.nature == Nature::Fusion && m.get("confirmerFusion") != Some(&Value::Bool(true)) {
            return Err(Erreur::invalide("La fusion modifie la bibliothèque commune : elle doit être confirmée."));
        }
        let (_, _, _, refus) = self.examiner_demande(d, &mut t)?;
        refus.map_err(|m| Erreur::nouvelle(409, m))?;
        // Les bases ont été examinées sans verrou : MySQL peut se taire.
        let _travail = self.travailler();
        libre()?;
        if (t.source_commune || t.genre_cible == GenreCible::Commune) && self.verrou().fichier.revision != revision {
            return Err(revision_depassee());
        }
        let id = t.id.clone();
        self.demarrer(d, t)?;
        Ok(json!({ "id": id }))
    }

    /// Lance ou reprend la copie dans son fil. L'appelant tient `travaux`.
    fn demarrer(&self, d: &Dependances, mut t: Travail) -> Result<(), Erreur> {
        if self.migration.arret.load(Ordering::SeqCst) {
            return Err(injoignable("Le serveur s'arrête."));
        }
        let demande = self.demande(d, &t)?;
        let precedent = self.migration.verrou().clone();
        (t.etape, t.fait, t.total, t.fin, t.message, t.bilan) = (Etape::Lecture, 0, 0, None, None, None);
        *self.migration.verrou() = Some(t.clone());
        // Dans cet ordre : à partir d'ici, rien de nouveau ne s'écrit dans la base personnelle.
        if t.personnelle() && d.profils.est_occupe(&t.compte) {
            *self.migration.verrou() = precedent;
            return Err(Erreur::nouvelle(
                409,
                "Une analyse ou une modification de la bibliothèque personnelle est en cours : attendre sa fin.",
            ));
        }
        self.migration.ecrire().map_err(Erreur::interne)?;
        self.migration.effacer.store(false, Ordering::SeqCst);
        let suivi = Arc::new(Suivi::default());
        *self.migration.suivi() = Some(suivi.clone());
        self.diffuser(d, &t.json());
        let serveur = d.serveur.clone();
        let lance = std::thread::Builder::new().name("comicrust-migration".into()).spawn(move || {
            let d = Dependances::de(&serveur);
            serveur.base.copier(&d, &t, &demande, &suivi);
            *serveur.base.migration.suivi() = None;
        });
        if let Err(e) = lance {
            *self.migration.suivi() = None;
            *self.migration.verrou() = precedent;
            let _ = self.migration.ecrire();
            return Err(Erreur::interne(format!("migration impossible à lancer : {e}")));
        }
        Ok(())
    }

    /// Corps du fil : copie, en annonçant l'avancement, puis note le résultat.
    fn copier(&self, d: &Dependances, t: &Travail, demande: &Demande, suivi: &Suivi) {
        let resultat = std::thread::scope(|s| {
            let travail = s.spawn(|| copie::copier(demande, suivi));
            let mut dernier = None;
            while !travail.is_finished() {
                let etape = match suivi.etape() {
                    EtapeCopie::Lecture => Etape::Lecture,
                    EtapeCopie::Copie => Etape::Copie,
                    EtapeCopie::Verification => Etape::Verification,
                };
                let (fait, total) = suivi.avancee();
                if dernier.replace((etape, fait, total)) != Some((etape, fait, total)) {
                    // En mémoire seulement : le fichier dit déjà qu'une copie est en cours.
                    let e = self.migration.verrou().as_mut().filter(|x| x.id == t.id).map(|x| {
                        (x.etape, x.fait, x.total) = (etape, fait, total);
                        x.json()
                    });
                    self.diffuser(d, &e.unwrap_or_default());
                }
                std::thread::sleep(PERIODE);
            }
            travail.join().unwrap_or_else(|_| Err(ErreurCopie::Base("erreur interne pendant la copie".into())))
        });
        let mut bilan = None;
        let (mut etape, mut message) = match resultat {
            Ok(r) => {
                let mut b = json!(r);
                if !t.options.moi {
                    b["lectures"] = json!(0);
                } else if t.source_commune && self.verrou().fichier.suit_comicrack.as_ref() != Some(&t.compte) {
                    // L'avancement du compte n'est pas dans la base commune.
                    let compte = LectureCompte::ouvrir(&d.profils.dossier(&t.compte), false);
                    b["lectures"] = json!(compte.map_or(0, |l| l.toutes().len()));
                }
                bilan = Some(b);
                match (r.reussie, r.a_basculer) {
                    (false, _) if t.nature == Nature::Fusion => (
                        Etape::Echec,
                        Some("Des livres n'ont pas été ajoutés comme prévu ; ceux qui étaient déjà là restent.".into()),
                    ),
                    (false, _) => (
                        Etape::Echec,
                        Some(
                            "La copie diffère de l'original : rien n'a été changé. La reprendre, ou l'oublier.".into(),
                        ),
                    ),
                    (true, true) => (Etape::Verifiee, None),
                    (true, false) => (Etape::Terminee, None),
                }
            }
            Err(ErreurCopie::Annulee) if self.migration.arret.load(Ordering::SeqCst) => {
                (Etape::Interrompue, Some("Le serveur s'est arrêté pendant la copie. Elle peut reprendre.".into()))
            }
            Err(ErreurCopie::Annulee) => (Etape::Annulee, None),
            Err(ErreurCopie::Base(m)) => (Etape::Interrompue, Some(m)),
            Err(e) => (Etape::Echec, Some(e.to_string())),
        };
        let mut manque = false;
        if etape == Etape::Terminee {
            match self.finir_fusion(d, t, demande) {
                Ok(n) => {
                    if let Some(b) = &mut bilan {
                        b["lectures"] = json!(n);
                    }
                }
                Err(e) => {
                    manque = true;
                    message = Some(format!("Livres ajoutés, mais {AVANCEMENT_MANQUE} : {}", e.message));
                }
            }
        }
        if etape == Etape::Annulee && self.migration.effacer.load(Ordering::SeqCst) {
            if let Err(e) = self.effacer_copie(d, t) {
                (etape, message) = (Etape::Interrompue, Some(format!("Copie non effacée : {}", e.message)));
            }
        }
        let fini = self.migration.changer(&t.id, |x| {
            (x.etape, x.message, x.bilan, x.avancement_manque) = (etape, message, bilan, manque);
            x.fin = Some(maintenant());
        });
        self.diffuser(d, &fini.map_or(Value::Null, |t| t.json()));
    }

    /// Retire ce que la copie a écrit. Sans effet pour une fusion, et si la destination n'est pas à elle.
    fn effacer_copie(&self, d: &Dependances, t: &Travail) -> Result<(), Erreur> {
        if t.nature == Nature::Fusion || t.etape == Etape::Terminee {
            return Ok(());
        }
        match copie::effacer(&self.demande(d, t)?.cible, &t.id) {
            Err(ErreurCopie::Conflit(_)) | Ok(()) => Ok(()),
            Err(e) => Err(erreur_copie(e)),
        }
    }

    // ───────────── Bascule et avancement ─────────────

    /// Donne au compte un avancement sur la base commune.
    fn donner_avancement(&self, d: &Dependances, r: &Report) -> Result<usize, Erreur> {
        let dossier = d.profils.dossier(&r.compte);
        let mut donnes = 0;
        let mut ecrire = || {
            // Un compte qui n'a encore rien ouvert n'a pas de dossier.
            std::fs::create_dir_all(&dossier).map_err(|e| Erreur::interne(e.to_string()))?;
            let l = LectureCompte::ouvrir(&dossier, false).map_err(Erreur::interne)?;
            let lectures = r.lectures.clone();
            donnes = match r.regle {
                Regle::Fixer => l.fixer(lectures),
                Regle::Reunir => l.importer(lectures),
                Regle::Completer => l.completer(lectures),
            }
            .map_err(Erreur::interne)?;
            Ok(())
        };
        if choix::lire(&dossier) == Choix::Commune {
            // Le profil ouvert garde cet avancement en mémoire : il est rouvert.
            d.profils.remplacer(&r.compte, ecrire)?;
        } else {
            ecrire()?;
        }
        Ok(donnes)
    }

    /// Avancements que cette migration doit porter dans la nouvelle base commune, lus dans l'ancienne
    /// bibliothèque. Peut être relancé après la bascule : l'ancienne n'est jamais modifiée.
    fn avancements_a_porter(&self, d: &Dependances, t: &Travail, demande: &Demande) -> Result<Vec<Report>, Erreur> {
        let mut reports = Vec::new();
        // Celui qui suivait ComicRack garde ce qu'il voyait ; les autres ont déjà le leur, par identifiant.
        if let Some(cle) = &t.suiveur {
            let lectures = vue_du_suiveur(&d.profils.dossier(cle), &demande.source)?;
            reports.push(Report { compte: cle.clone(), lectures, regle: Regle::Fixer });
        }
        if t.options.moi && !t.source_commune {
            let mut lectures = lectures_de(&demande.source)?;
            let mut regle = Regle::Reunir;
            if t.nature == Nature::Fusion {
                // Les livres déjà là gardent leur identifiant et l'avancement que le compte y avait.
                let ids = copie::rapprocher(demande, false).map_err(erreur_copie)?.ids;
                lectures.retain_mut(|(id, _)| ids.get(&id.to_ascii_lowercase()).map(|n| id.clone_from(n)).is_some());
                regle = Regle::Completer;
            }
            reports.push(Report { compte: t.compte.clone(), lectures, regle });
        }
        reports.retain(|r| !r.lectures.is_empty());
        Ok(reports)
    }

    fn porter(&self, d: &Dependances, reports: &[Report]) -> Result<usize, Erreur> {
        let mut donnes = 0;
        for r in reports {
            donnes += self.donner_avancement(d, r)?;
        }
        Ok(donnes)
    }

    fn finir_fusion(&self, d: &Dependances, t: &Travail, demande: &Demande) -> Result<usize, Erreur> {
        if let Some(s) = &self.verrou().source {
            s.noter_ecriture();
        }
        self.porter(d, &self.avancements_a_porter(d, t, demande)?)
    }

    /// `migration_avancement` : nouvel essai, quand la bibliothèque a changé mais pas l'avancement.
    fn reprendre_avancement(&self, d: &Dependances, t: &Travail) -> Result<(), Erreur> {
        let demande = self.demande(d, t)?;
        self.porter(d, &self.avancements_a_porter(d, t, &demande)?).map(drop)
    }

    /// La base copiée devient la base commune. Rend un avertissement si l'avancement n'a pas suivi : la
    /// bibliothèque a alors changé quand même.
    fn basculer_commune(
        &self,
        d: &Dependances,
        t: &mut Travail,
        ouverte: Option<bool>,
    ) -> Result<Option<String>, Erreur> {
        let Cote::Comicrust(connexion) = &t.cible else {
            return Err(Erreur::interne("destination inattendue"));
        };
        let connexion = connexion.clone();
        let demande = self.demande(d, t)?;
        let de_la_commune = t.source_commune && matches!(t.source, Cote::Comicrack { .. });
        // Bascule relancée après une coupure : la base commune a déjà changé, le compte noté avant reste le bon.
        let deja = self.verrou().fichier.reglage.as_ref().is_some_and(|r| r.connexion.meme_base(&connexion));
        if !deja {
            t.suiveur = self.verrou().fichier.suit_comicrack.clone().filter(|_| de_la_commune);
        }
        // Lu avant toute modification : un échec ici ne change rien.
        let reports = self.avancements_a_porter(d, t, &demande)?;
        // Enregistré avant la bascule, qui oublie qui suivait ComicRack.
        let suiveur = t.suiveur.clone();
        self.migration.changer(&t.id, |x| x.suiveur = suiveur);
        copie::basculer(&demande).map_err(erreur_copie)?;
        let vers_la_commune = t.genre_cible == GenreCible::Commune;
        self.modifier(|fichier, source| {
            let precedente = fichier.reglage.as_ref().is_some_and(|r| r.ouverte_aux_comptes);
            // La commune elle-même : sa table sert toujours à lire ses chemins.
            let siennes = fichier.reglage.as_ref().filter(|_| vers_la_commune).map(|r| r.correspondances.clone());
            let correspondances = siennes.unwrap_or_default();
            let table = Correspondances::enregistrees(&correspondances).map_err(erreur_table)?;
            let r = Reglage {
                cible: CibleBase::Autonome,
                connexion,
                comicdb: None,
                ecriture: false,
                ouverte_aux_comptes: ouverte.unwrap_or(precedente),
                correspondances,
            };
            *source = Some(self.source_de(r.clone(), table));
            fichier.revision += 1;
            fichier.reglage = Some(r);
            fichier.suit_comicrack = None;
            Ok(())
        })?;
        // La bibliothèque commune a changé : rien de ce qui suit ne doit empêcher les comptes de l'ouvrir.
        let porte = self.porter(d, &reports);
        if let Err(e) = self.remplacer_profils(d, |_| Ok(())) {
            eprintln!("bascule : profil non rouvert : {}", e.message);
        }
        Ok(porte.err().map(|e| e.message))
    }

    /// La copie devient la base personnelle du compte, qui l'utilise aussitôt.
    fn basculer_personnelle(&self, d: &Dependances, t: &Travail) -> Result<(), Erreur> {
        let demande = self.demande(d, t)?;
        let dossier = d.profils.dossier(&t.compte);
        let suit = self.verrou().fichier.suit_comicrack.as_deref() == Some(&t.compte);
        // La base personnelle doit être fermée partout : le profil est terminé avant.
        d.profils.remplacer(&t.compte, || {
            if t.options.moi && t.source_commune {
                let lectures = match &t.source {
                    Cote::Comicrack { .. } if suit => vue_du_suiveur(&dossier, &demande.source)?,
                    _ => LectureCompte::ouvrir(&dossier, false).map_err(Erreur::interne)?.toutes(),
                };
                self.ecrire_avancement(&dossier, t, &demande, lectures)?;
            }
            copie::basculer(&demande).map_err(erreur_copie)?;
            reglages::modifier(&dossier, |r| r.mode = Some(ModeBiblio::Autonome)).map_err(Erreur::interne)?;
            self.declarer(&t.compte, false)?;
            self.noter_personnelle(&dossier)
        })
    }

    /// Avancement du compte sur la base commune, porté dans la copie de sa base personnelle.
    fn ecrire_avancement(
        &self,
        dossier: &Path,
        t: &Travail,
        demande: &Demande,
        mut lectures: Vec<(String, Lecture)>,
    ) -> Result<(), Erreur> {
        let fichier = dossier.join(SQLITE_FILE_NAME);
        if t.nature == Nature::Import && fichier.is_file() {
            // Les livres déjà dans la base personnelle y gardent leur identifiant et leur avancement.
            let ids = copie::rapprocher(demande, true).map_err(erreur_copie)?.ids;
            lectures.retain_mut(|(id, _)| ids.get(&id.to_ascii_lowercase()).map(|n| id.clone_from(n)).is_some());
            let deja: HashSet<String> = lectures_de(&copie::Source::Comicrust(StoreConfig::Sqlite(fichier.clone())))?
                .into_iter()
                .map(|(id, _)| id.to_ascii_lowercase())
                .collect();
            lectures.retain(|(id, _)| !deja.contains(&id.to_ascii_lowercase()));
        }
        let lignes: Vec<copie::LectureLivre> = lectures
            .into_iter()
            .map(|(id, l)| copie::LectureLivre {
                id,
                page_courante: Some(l.page).filter(|n| *n > 0),
                derniere_page: Some(l.derniere).filter(|n| *n > 0),
                ouvert: l.ouvert,
                ouvertures: Some(l.ouvertures).filter(|n| *n > 0),
            })
            .collect();
        copie::ecrire_avancement(&fichier, &t.id, &lignes).map(drop).map_err(erreur_copie)
    }
}

fn maintenant() -> String {
    comicrust_core::scanner::now_iso()
}
