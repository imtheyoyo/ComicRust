//! Routes HTTP, gardes (Host, Origin, CSRF), session, images, événements et fichiers statiques.

use crate::analyses::{self, Planificateur};
use crate::bac::Bac;
use crate::base_commune::{self, BaseCommune, Dependances};
use crate::commandes;
use crate::comptes::limite::{reseau, Limite};
use crate::comptes::sessions::{Sessions, Titulaire, DUREE};
use crate::comptes::{aleatoire_hexa, empreinte_jeton, Droits, Magasin, Utilisateur};
use crate::config::{Config, Delais};
use crate::flux::{Compteur, EcritureBornee};
use crate::profils::{avec_profil, Ouverture, Profil, Profils};
use crate::scripts::{self, ServiceScripts};
use crate::Erreur;
use axum::body::{Body, Bytes, HttpBody};
use axum::extract::{DefaultBodyLimit, Path, RawQuery, Request, State};
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{any, get, post};
use axum::{Extension, Router};
use comicrust_tauri::lecteur;
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::convert::Infallible;
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;
use tokio::sync::{broadcast, oneshot, Semaphore};
use tower_http::compression::CompressionLayer;
use tower_http::services::{ServeDir, ServeFile};

pub const COOKIE: &str = "comicrust_session";
/// Le front ne charge rien d'ailleurs. Styles en ligne : attributs `style` de l'interface et thèmes CSS. Images `data:` :
/// vignettes des scripts.
const CSP: &str = "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; \
                   font-src 'self'; connect-src 'self'; manifest-src 'self'; base-uri 'none'; form-action 'none'; \
                   object-src 'none'; frame-ancestors 'none'";
const CORPS_MAX: usize = 4 * 1024 * 1024;
/// Corps d'une requête sans session ni jeton (connexion, premier compte).
const CORPS_ANONYME_MAX: usize = 16 * 1024;
/// Flux d'événements par compte (un par onglet).
const FLUX_PAR_COMPTE: usize = 20;
/// Clé de limitation du code d'installation (jamais un identifiant valide).
const ESSAIS_INSTALLATION: &str = "#installation";
/// Dossiers partagés avec un compte.
const DOSSIERS_MAX: usize = 500;
const COMMANDES_SIMULTANEES: usize = 64;
/// Par compte, sessions et jetons MCP confondus : un compte ne prend pas la place des autres.
const COMMANDES_PAR_COMPTE: usize = 4;
/// Places réservées à la gestion des comptes (retirer un accès ne doit rien attendre).
const ADMINISTRATIONS_SIMULTANEES: usize = 4;
/// Commandes de scripts courtes : répondre à un script ou l'arrêter n'attend pas les autres commandes.
const SCRIPTS_COMMANDES: usize = 8;
const HACHAGES_SIMULTANES: usize = 2;
const ATTENTE_PLACE: Duration = Duration::from_secs(30);
const BATTEMENT: Duration = Duration::from_secs(15);
const DELAI_IMAGE: Duration = Duration::from_secs(90);

/// État partagé du serveur.
pub struct Serveur {
    pub config: Config,
    /// Racines déclarées ; chaque compte a son propre bac ([`Profil::bac`]).
    pub bac: Bac,
    pub magasin: Magasin,
    pub sessions: Sessions,
    pub profils: Profils,
    pub base: BaseCommune,
    pub scripts: Arc<ServiceScripts>,
    pub analyses: Planificateur,
    places_scripts: Arc<Semaphore>,
    limite: Limite,
    flux: Compteur<String>,
    /// Code exigé pour créer le premier compte ; `None` dès qu'un compte existe.
    installation: Mutex<Option<String>>,
    commandes: Arc<Semaphore>,
    par_compte: Mutex<HashMap<String, Weak<Semaphore>>>,
    administration: Arc<Semaphore>,
    /// Commandes `base_*` et `migration_*` qui attendent MySQL : un serveur muet ne bloque pas les comptes.
    essais_base: Arc<Semaphore>,
    base_commune: Arc<Semaphore>,
    hachages: Arc<Semaphore>,
}

impl Serveur {
    /// Prépare le dossier de données, le bac à sable et les comptes.
    pub fn nouveau(config: Config) -> Result<Arc<Serveur>, String> {
        std::fs::create_dir_all(&config.data).map_err(|e| format!("{} : {e}", config.data.display()))?;
        let data = config.data.canonicalize().map_err(|e| format!("{} : {e}", config.data.display()))?;
        let bac = Bac::nouveau(&config.bibliotheques, &config.extraction, &data)?;
        // Fichiers fournis par des tiers : pas de WebComic, pas de lien sortant des racines.
        comicrust_core::confinement::activer(
            config.bibliotheques.iter().cloned().chain(std::iter::once(config.extraction.clone())),
        );
        // Rapports et diagnostic au nom du serveur, thèmes livrés sans copie.
        comicrust_tauri::hote::definir(crate::NOM, env!("CARGO_PKG_VERSION"));
        let magasin = Magasin::ouvrir(data.join("comptes.json"))?;
        let base = BaseCommune::ouvrir(&data, &config)?;
        let service =
            ServiceScripts::nouveau(&config.scripts, &config.bibliotheques, &data, config.cle_fichier.as_deref());
        let retires = crate::migration::nettoyer_profils(&data);
        if retires > 0 {
            println!("Profils allégés : {retires} fichiers devenus inutiles supprimés (couvertures, thèmes livrés).");
        }
        let installation = (!magasin.configure()).then(nouveau_code);
        Ok(Arc::new(Serveur {
            bac,
            magasin,
            base,
            scripts: Arc::new(service),
            analyses: Planificateur::ouvrir(&data),
            places_scripts: Arc::new(Semaphore::new(SCRIPTS_COMMANDES)),
            sessions: Sessions::default(),
            profils: Profils::nouveaux(data),
            limite: Limite::default(),
            flux: Compteur::nouveau(FLUX_PAR_COMPTE),
            installation: Mutex::new(installation),
            commandes: Arc::new(Semaphore::new(COMMANDES_SIMULTANEES)),
            par_compte: Mutex::default(),
            administration: Arc::new(Semaphore::new(ADMINISTRATIONS_SIMULTANEES)),
            essais_base: Arc::new(Semaphore::new(ADMINISTRATIONS_SIMULTANEES)),
            base_commune: Arc::new(Semaphore::new(ADMINISTRATIONS_SIMULTANEES)),
            hachages: Arc::new(Semaphore::new(HACHAGES_SIMULTANES)),
            config,
        }))
    }

    /// Code d'installation à afficher dans le journal, tant qu'aucun compte n'existe.
    pub fn code_installation(&self) -> Option<String> {
        self.installation.lock().unwrap_or_else(PoisonError::into_inner).clone()
    }

    /// Compte d'un cookie de session, si la session est toujours valable : compte ni supprimé ni
    /// recréé, mot de passe inchangé depuis la connexion.
    fn compte_de_session(&self, cookie: &str, prolonger: bool) -> Option<Utilisateur> {
        // Second essai : la session qui change son propre mot de passe est renouvelée avant que le
        // changement soit visible, mais la première lecture a pu précéder les deux.
        (0..2).find_map(|_| {
            let t = self.sessions.titulaire(cookie, prolonger)?;
            self.magasin.utilisateur(&t.identifiant).filter(|u| Titulaire::from(u) == t)
        })
    }

    /// Places d'une commande de ce compte.
    fn places_du_compte(&self, u: &Utilisateur) -> [Arc<Semaphore>; 2] {
        let mut g = self.par_compte.lock().unwrap_or_else(PoisonError::into_inner);
        let compte = g.get(&u.profil).and_then(Weak::upgrade).unwrap_or_else(|| {
            g.retain(|_, s| s.strong_count() > 0);
            let s = Arc::new(Semaphore::new(COMMANDES_PAR_COMPTE));
            g.insert(u.profil.clone(), Arc::downgrade(&s));
            s
        });
        [compte, self.commandes.clone()]
    }

    /// Exécute un travail bloquant dans un fil dédié, avec un nombre de places limité.
    async fn bloquant<T: Send + 'static>(
        self: &Arc<Self>,
        places: &[Arc<Semaphore>],
        travail: impl FnOnce(Arc<Serveur>) -> Result<T, Erreur> + Send + 'static,
    ) -> Result<T, Erreur> {
        // Dans l'ordre : attendre sa place de compte n'occupe pas de place commune.
        let prendre = async {
            let mut prises = Vec::new();
            for p in places {
                prises.push(p.clone().acquire_owned().await.ok()?);
            }
            Some(prises)
        };
        let place = tokio::time::timeout(ATTENTE_PLACE, prendre).await.ok().flatten().ok_or_else(|| Erreur {
            statut: 429,
            message: "Trop de requêtes.".into(),
            attendre: Some(5),
        })?;
        let serveur = self.clone();
        tokio::task::spawn_blocking(move || {
            let _place = place;
            travail(serveur)
        })
        .await
        .unwrap_or_else(|_| Err(Erreur::interne("erreur interne du serveur")))
    }

    /// Profil du compte (bloquant).
    pub fn profil(&self, u: &Utilisateur) -> Result<Arc<Profil>, Erreur> {
        self.profils.obtenir(&u.profil, || {
            let (admin, bac) = match self.magasin.droits(&u.profil)? {
                Droits::Tout => (true, self.bac.administrateur()),
                Droits::Dossiers(d) => (false, self.bac.pour_compte(&d, self.extraction_du_compte(u, &d))),
            };
            let source =
                Box::new(move |dossier: &std::path::Path| self.base.source_du_compte(dossier, &u.profil, admin));
            Some(Ouverture { bac, admin, scripts: self.scripts.clone(), source })
        })
    }

    /// Sous-dossier d'extraction d'un compte, créé si besoin. Un échec (volume absent) n'empêche pas
    /// d'ouvrir le profil : le compte ne peut pas extraire.
    fn extraction_du_compte(&self, u: &Utilisateur, dossiers: &[String]) -> Option<PathBuf> {
        if dossiers.is_empty() {
            return None;
        }
        self.magasin
            .dossier_extraction(&u.profil, &self.config.extraction)
            .inspect_err(|e| eprintln!("dossier d'extraction de {} indisponible : {e}", u.identifiant))
            .ok()
    }

    /// Dossiers partagés demandés, vérifiés : chemins canoniques, sans doublon ni sous-dossier d'un
    /// autre. `deja` : dossiers déjà partagés, acceptés tels quels (disque absent).
    fn dossiers_demandes(&self, args: &Value, deja: &[String]) -> Result<Vec<String>, Erreur> {
        let attendu = || Erreur::invalide("arguments invalides : « dossiers » (liste de chemins) attendu");
        let liste = args.get("dossiers").and_then(Value::as_array).ok_or_else(attendu)?;
        if liste.len() > DOSSIERS_MAX {
            return Err(Erreur::invalide(format!("Trop de dossiers : {DOSSIERS_MAX} au plus.")));
        }
        let mut dossiers = Vec::new();
        for d in liste {
            let d = d.as_str().ok_or_else(attendu)?;
            let connu = deja.iter().find(|x| *x == d).cloned();
            dossiers.push(connu.map_or_else(|| self.bac.verifier_partageable(d), Ok)?);
        }
        // Un dossier vient avant ce qu'il contient.
        dossiers.sort_by(|a, b| std::path::Path::new(a).cmp(std::path::Path::new(b)));
        let mut gardes: Vec<String> = Vec::new();
        for d in dossiers {
            if !gardes.iter().any(|g| std::path::Path::new(&d).starts_with(g)) {
                gardes.push(d);
            }
        }
        Ok(gardes)
    }

    /// `compte_definir_dossiers` : prend effet avant de répondre.
    fn definir_dossiers(&self, identifiant: &str, args: &Value) -> Result<(), Erreur> {
        let (profil, actuels) = self.magasin.compte_partage(identifiant)?;
        let dossiers = self.dossiers_demandes(args, &actuels)?;
        if dossiers == actuels {
            return Ok(());
        }
        self.profils.changer_droits(&profil, || self.magasin.definir_dossiers(&profil, dossiers))
    }

    /// Exécute une commande de l'application ou du serveur (hors comptes), pour l'API et MCP.
    pub async fn commande(self: &Arc<Self>, u: Utilisateur, nom: String, args: Value) -> Result<Value, Erreur> {
        let places = self.places_du_compte(&u);
        self.bloquant(&places, move |s| {
            avec_profil(
                || s.profil(&u),
                |profil| match nom.as_str() {
                    "capacites" => Ok(commandes::capacites(profil, &u, &s.base, &s.scripts)),
                    n if scripts::est_choix_de_chemin(n, &args) => {
                        Err(Erreur::refus("Choix réservé aux formulaires des scripts."))
                    }
                    "lister_repertoire" => commandes::lister_repertoire(&profil.bac, &args),
                    _ => commandes::executer(profil, &s, &nom, args),
                },
            )
        })
        .await
    }

    /// Commandes de scripts (session web d'un administrateur seulement).
    async fn commande_script(self: &Arc<Self>, u: Utilisateur, nom: String, args: Value) -> Result<Value, Erreur> {
        scripts::verifier_acces(&self.scripts, &u)?;
        let places =
            if scripts::longue(&nom) { self.places_du_compte(&u).to_vec() } else { vec![self.places_scripts.clone()] };
        self.bloquant(&places, move |s| {
            avec_profil(
                || s.profil(&u),
                |profil| {
                    let _analyse = analyses::ceder(&s.profils, profil, &nom)?;
                    scripts::executer(profil, &s, &nom, args)
                },
            )
        })
        .await
    }

    /// Commandes de la base commune (session web seulement).
    async fn commande_base(self: &Arc<Self>, u: Utilisateur, nom: String, args: Value) -> Result<Value, Erreur> {
        let chacun = nom == "base_choisir";
        if !chacun && !u.admin {
            return Err(Erreur::refus("Action réservée aux administrateurs."));
        }
        // Ni les places de l'administration, ni, pour les commandes qui changent quelque chose, celles des essais.
        let places = match nom.as_str() {
            "base_choisir" => self.places_du_compte(&u).to_vec(),
            "base_retirer" => vec![self.base_commune.clone()],
            n if n.starts_with("base_") || n == "migration_apercu" => vec![self.essais_base.clone()],
            _ => vec![self.base_commune.clone()],
        };
        self.bloquant(&places, move |s| {
            let _analyse = analyses::ceder_base(&s.profils, &nom)?;
            let d = Dependances::de(&s);
            s.base.executer(&d, &u, &nom, &args)
        })
        .await
    }

    /// Réglage et état de l'analyse automatique (session web seulement).
    async fn commande_analyse(self: &Arc<Self>, u: Utilisateur, nom: String, args: Value) -> Result<Value, Erreur> {
        self.bloquant(&self.places_du_compte(&u), move |s| s.analyses.executer(&s, &u, &nom, &args)).await
    }

    /// Commandes de comptes et de jetons (session web seulement).
    async fn commande_compte(
        self: &Arc<Self>,
        u: Utilisateur,
        cookie: String,
        adresse: IpAddr,
        nom: String,
        args: Value,
    ) -> Result<Value, Erreur> {
        // Refusé avant d'attendre une place : un compte ordinaire n'occupe pas celles de l'administration.
        let gestion = ["comptes_lister", "compte_creer", "compte_definir_dossiers", "compte_supprimer"];
        if gestion.contains(&nom.as_str()) && !u.admin {
            return Err(Erreur::refus("Action réservée aux administrateurs."));
        }
        let places = match nom.as_str() {
            "compte_creer" | "compte_changer_mot_de_passe" => vec![self.hachages.clone()],
            n if gestion.contains(&n) => vec![self.administration.clone()],
            _ => self.places_du_compte(&u).to_vec(),
        };
        self.bloquant(&places, move |s| {
            let texte = |n: &str| {
                args.get(n)
                    .and_then(Value::as_str)
                    .ok_or_else(|| Erreur::invalide(format!("arguments invalides : « {n} » (texte) manquant")))
            };
            let admin = || {
                if u.admin {
                    Ok(())
                } else {
                    Err(Erreur::refus("Action réservée aux administrateurs."))
                }
            };
            let cible = || texte("identifiant").map(|i| i.trim().to_ascii_lowercase());
            match nom.as_str() {
                "comptes_lister" => {
                    admin()?;
                    Ok(Value::Array(s.magasin.lister()))
                }
                "compte_creer" => {
                    admin()?;
                    let est_admin = args.get("admin").and_then(Value::as_bool).unwrap_or(false);
                    let dossiers = if est_admin {
                        if !args.get("dossiers").is_none_or(Value::is_null) {
                            return Err(Erreur::invalide("Un administrateur voit déjà tous les dossiers."));
                        }
                        None
                    } else {
                        let d = s.dossiers_demandes(&args, &[])?;
                        if d.is_empty() {
                            return Err(Erreur::invalide("Choisir au moins un dossier à partager avec ce compte."));
                        }
                        Some(d)
                    };
                    s.magasin.creer(texte("identifiant")?, texte("motDePasse")?, dossiers)?;
                    Ok(Value::Null)
                }
                "compte_definir_dossiers" => {
                    admin()?;
                    s.definir_dossiers(&cible()?, &args)?;
                    Ok(Value::Null)
                }
                "compte_supprimer" => {
                    admin()?;
                    let id = cible()?;
                    let supprime = s.magasin.supprimer(&id)?;
                    s.sessions.fermer_compte(&id);
                    s.profils.retirer(&id, &supprime.profil)?;
                    s.base.oublier_compte(&supprime.profil)?;
                    Ok(Value::Null)
                }
                "compte_changer_mot_de_passe" => {
                    let id = cible()?;
                    let soi = id == u.identifiant;
                    let mut verifie = None;
                    if soi {
                        let ancien = texte("ancienMotDePasse")?;
                        s.limite.tenter(adresse, &id).map_err(trop_d_essais)?;
                        verifie = s.magasin.authentifier(&id, ancien);
                        if verifie.is_none() {
                            return Err(Erreur::refus("Ancien mot de passe faux."));
                        }
                        s.limite.reussite(adresse, &id);
                    } else {
                        admin()?;
                    }
                    s.magasin.changer_mot_de_passe(&id, texte("motDePasse")?, verifie.as_ref(), |nouveau| {
                        if soi {
                            s.sessions.renouveler(&cookie, nouveau);
                        }
                    })?;
                    Ok(Value::Null)
                }
                "jetons_lister" => Ok(Value::Array(s.magasin.jetons(&u.identifiant))),
                "jeton_creer" => {
                    let (id, jeton) = s.magasin.creer_jeton(&u, texte("libelle")?)?;
                    Ok(json!({ "id": id, "jeton": jeton }))
                }
                "jeton_supprimer" => {
                    s.magasin.supprimer_jeton(&u.identifiant, texte("id")?)?;
                    Ok(Value::Null)
                }
                _ => Err(Erreur::nouvelle(404, "Commande inconnue.")),
            }
        })
        .await
    }

    /// Ferme proprement les profils (arrêt du conteneur).
    pub fn fermer(&self) {
        let analyse = self.profils.exclusions().fermer();
        self.base.arreter();
        self.profils.fermer_tout();
        if !analyse.attendre(Duration::from_secs(3)) {
            eprintln!("analyse automatique non terminée à l'arrêt du serveur");
        }
    }
}

/// Code d'installation : 12 caractères sans ambiguïté (60 bits), en trois groupes.
fn nouveau_code() -> String {
    const ALPHABET: &[u8; 32] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    let alea = u128::from_str_radix(&aleatoire_hexa(16), 16).unwrap_or_default();
    let lettre = |i: usize| ALPHABET[(alea >> (5 * i)) as usize % 32] as char;
    (0..12).flat_map(|i| (i > 0 && i % 4 == 0).then_some('-').into_iter().chain([lettre(i)])).collect()
}

/// Empreinte d'un code, sans tenir compte de la casse, des espaces ni des tirets. Comparer des
/// empreintes ne révèle rien par la durée.
fn empreinte_code(code: &str) -> String {
    let net: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).map(|c| c.to_ascii_uppercase()).collect();
    empreinte_jeton(&net)
}

fn trop_d_essais(secondes: u64) -> Erreur {
    Erreur { statut: 429, message: format!("Trop d'essais : réessayer dans {secondes} s."), attendre: Some(secondes) }
}

impl IntoResponse for Erreur {
    fn into_response(self) -> Response {
        let statut = StatusCode::from_u16(self.statut).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut r = (statut, [(header::CONTENT_TYPE, "text/plain; charset=utf-8")], self.message).into_response();
        if let Some(s) = self.attendre {
            r.headers_mut().insert(header::RETRY_AFTER, HeaderValue::from(s));
        }
        r
    }
}

fn reponse_json(v: &Value) -> Response {
    ([(header::CONTENT_TYPE, "application/json")], v.to_string()).into_response()
}

fn corps_json(corps: &Bytes) -> Result<Value, Erreur> {
    if corps.is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_slice(corps).map_err(|e| Erreur::invalide(format!("corps JSON invalide : {e}")))
}

fn cookie_de(entetes: &HeaderMap) -> Option<String> {
    entetes
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|p| p.trim().strip_prefix(COOKIE)?.strip_prefix('=').map(str::to_string))
}

/// Utilisateur de la session portée par le cookie (et la valeur du cookie).
fn session(s: &Serveur, entetes: &HeaderMap) -> Result<(Utilisateur, String), Erreur> {
    cookie_de(entetes)
        .and_then(|c| Some((s.compte_de_session(&c, true)?, c)))
        .ok_or_else(|| Erreur::nouvelle(401, "Connexion requise."))
}

// ───────────── Gardes ─────────────

/// `hôte[:port]` normalisé (minuscules, port par défaut retiré).
fn autorite(hote: &str, https: bool) -> String {
    let h = hote.trim().to_ascii_lowercase();
    let defaut = if https { ":443" } else { ":80" };
    h.strip_suffix(defaut).map(str::to_string).unwrap_or(h)
}

fn sans_port(hote: &str) -> &str {
    if let Some(reste) = hote.strip_prefix('[') {
        return reste.split(']').next().unwrap_or("");
    }
    hote.rsplit_once(':').map_or(hote, |(h, _)| h)
}

fn est_boucle(hote: &str) -> bool {
    let h = sans_port(hote);
    h.eq_ignore_ascii_case("localhost") || h.parse::<IpAddr>().is_ok_and(|a| a.is_loopback())
}

/// Sans URL publique : seuls les noms qu'un site extérieur ne peut pas faire pointer ici
/// (parade au « DNS rebinding »).
fn hote_local(hote: &str) -> bool {
    let h = sans_port(hote).to_ascii_lowercase();
    !h.is_empty()
        && (h.parse::<IpAddr>().is_ok()
            || !h.contains('.')
            || [".local", ".lan", ".home.arpa", ".internal", ".home"].iter().any(|s| h.ends_with(s)))
}

/// Contrôle de `Host` et d'`Origin`.
pub fn origine_permise(url_publique: Option<&str>, hote: Option<&str>, origine: Option<&str>) -> bool {
    let Some(hote) = hote else { return false };
    let publique = url_publique.and_then(|u| {
        let (schema, reste) = u.split_once("://")?;
        let https = schema.eq_ignore_ascii_case("https");
        Some((https, autorite(reste.split('/').next().unwrap_or(""), https)))
    });
    let h = autorite(hote, publique.as_ref().is_some_and(|p| p.0));
    let hote_ok = match &publique {
        Some((_, a)) => h == *a || est_boucle(hote),
        None => hote_local(hote),
    };
    if !hote_ok {
        return false;
    }
    let Some(origine) = origine else { return true };
    let Some((schema, reste)) = origine.split_once("://") else { return false };
    let schema = schema.to_ascii_lowercase();
    if schema != "http" && schema != "https" {
        return false;
    }
    let https_origine = schema == "https";
    let o = autorite(reste, https_origine);
    match &publique {
        Some((https, a)) if o == *a => https_origine == *https,
        Some(_) => est_boucle(hote) && o == h && !https_origine,
        None => o == autorite(hote, https_origine),
    }
}

/// Reçoit le corps en entier, dans un délai et une taille bornés, avant tout traitement. Sans
/// session ni jeton valable, le corps d'une commande n'est même pas lu (la route répondra 401).
async fn recevoir_corps(s: &Serveur, requete: Request) -> Result<Request, Erreur> {
    if requete.body().is_end_stream() {
        return Ok(requete);
    }
    let (tete, corps) = requete.into_parts();
    let chemin = tete.uri.path();
    let reservee = chemin == "/mcp" || chemin.starts_with("/api/cmd/");
    let connu = match chemin {
        "/mcp" => crate::mcp::utilisateur(s, &tete.headers).is_some(),
        _ => session(s, &tete.headers).is_ok(),
    };
    if reservee && !connu {
        return Ok(Request::from_parts(tete, Body::empty()));
    }
    let max = if connu { CORPS_MAX } else { CORPS_ANONYME_MAX };
    match tokio::time::timeout(s.config.delais.corps, axum::body::to_bytes(corps, max)).await {
        Ok(Ok(octets)) => Ok(Request::from_parts(tete, Body::from(octets))),
        Ok(Err(_)) => Err(Erreur::nouvelle(413, "Requête interrompue ou trop volumineuse.")),
        Err(_) => Err(Erreur::nouvelle(408, "Requête reçue trop lentement.")),
    }
}

async fn gardes(State(s): State<Arc<Serveur>>, mut requete: Request, suite: Next) -> Response {
    let chemin = requete.uri().path();
    if chemin != "/sante" {
        let e = requete.headers();
        let lire = |n| e.get(n).map(|v: &HeaderValue| v.to_str().unwrap_or("\0"));
        let hote = lire(header::HOST).or_else(|| requete.uri().authority().map(|a| a.as_str()));
        if !origine_permise(s.config.url_publique.as_deref(), hote, lire(header::ORIGIN)) {
            return Erreur::refus("Requête refusée : hôte ou origine non autorisés (voir COMICRUST_URL_PUBLIQUE).")
                .into_response();
        }
        if requete.method() == Method::POST && chemin.starts_with("/api/") {
            let json = e
                .get(header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .is_some_and(|v| v.split(';').next().unwrap_or("").trim().eq_ignore_ascii_case("application/json"));
            if !json || e.get("x-comicrust").and_then(|v| v.to_str().ok()) != Some("1") {
                return Erreur::refus("Requête refusée (protection CSRF).").into_response();
            }
        }
    }
    let api = chemin.starts_with("/api/") || chemin == "/mcp";
    let image = chemin.starts_with("/api/couverture/") || chemin.starts_with("/api/page/");
    requete = match recevoir_corps(&s, requete).await {
        Ok(r) => r,
        Err(e) => return e.into_response(),
    };
    let mut r = suite.run(requete).await;
    let e = r.headers_mut();
    e.insert(header::X_CONTENT_TYPE_OPTIONS, HeaderValue::from_static("nosniff"));
    e.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    e.insert(header::REFERRER_POLICY, HeaderValue::from_static("no-referrer"));
    e.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(CSP));
    if api && !image {
        e.insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    }
    r
}

// ───────────── Authentification ─────────────

async fn etat_initial(State(s): State<Arc<Serveur>>) -> Response {
    reponse_json(&json!({ "configure": s.magasin.configure(), "version": env!("CARGO_PKG_VERSION") }))
}

fn identifiants(corps: &Bytes) -> Result<(String, String), Erreur> {
    let v = corps_json(corps)?;
    let t = |n: &str| v.get(n).and_then(Value::as_str).map(str::to_string);
    t("identifiant").zip(t("motDePasse")).ok_or_else(|| Erreur::invalide("« identifiant » et « motDePasse » attendus"))
}

fn ouvrir_session(s: &Serveur, u: &Utilisateur) -> Response {
    let jeton = s.sessions.creer(u);
    let https = s.config.url_publique.as_deref().is_some_and(|u| u.to_ascii_lowercase().starts_with("https://"));
    let secure = if https { "; Secure" } else { "" };
    let cookie = format!("{COOKIE}={jeton}; HttpOnly; SameSite=Strict; Path=/; Max-Age={}{secure}", DUREE.as_secs());
    let mut r = reponse_json(&json!({ "utilisateur": u }));
    if let Ok(v) = HeaderValue::from_str(&cookie) {
        r.headers_mut().insert(header::SET_COOKIE, v);
    }
    r
}

async fn premier_compte(
    State(s): State<Arc<Serveur>>,
    Extension(pair): Extension<SocketAddr>,
    corps: Bytes,
) -> Result<Response, Erreur> {
    let (id, mdp) = identifiants(&corps)?;
    let Some(attendu) = s.code_installation() else {
        return Err(Erreur::nouvelle(409, "Un compte existe déjà."));
    };
    s.limite.tenter(pair.ip(), ESSAIS_INSTALLATION).map_err(trop_d_essais)?;
    let saisi = corps_json(&corps)?.get("codeInstallation").and_then(Value::as_str).unwrap_or_default().to_string();
    if empreinte_code(&saisi) != empreinte_code(&attendu) {
        return Err(Erreur::refus(
            "Code d'installation incorrect : il est affiché dans le journal du serveur (docker compose logs comicrust).",
        ));
    }
    s.limite.reussite(pair.ip(), ESSAIS_INSTALLATION);
    let places = [s.hachages.clone()];
    let u = s.bloquant(&places, move |s| s.magasin.premier_compte(&id, &mdp)).await?;
    s.installation.lock().unwrap_or_else(PoisonError::into_inner).take();
    Ok(ouvrir_session(&s, &u))
}

async fn connexion(
    State(s): State<Arc<Serveur>>,
    Extension(pair): Extension<SocketAddr>,
    corps: Bytes,
) -> Result<Response, Erreur> {
    let (id, mdp) = identifiants(&corps)?;
    s.limite.tenter(pair.ip(), &id).map_err(trop_d_essais)?;
    let places = [s.hachages.clone()];
    let essai = id.clone();
    let u = s
        .bloquant(&places, move |s| {
            s.magasin
                .authentifier(&essai, &mdp)
                .ok_or_else(|| Erreur::nouvelle(401, "Identifiant ou mot de passe incorrect."))
        })
        .await;
    match u {
        Ok(u) => {
            s.limite.reussite(pair.ip(), &id);
            Ok(ouvrir_session(&s, &u))
        }
        Err(e) => {
            if e.statut == 401 {
                eprintln!("connexion refusée depuis {}", pair.ip());
            }
            Err(e)
        }
    }
}

async fn deconnexion(State(s): State<Arc<Serveur>>, entetes: HeaderMap) -> Response {
    if let Some(c) = cookie_de(&entetes) {
        s.sessions.fermer(&c);
    }
    let cookie = format!("{COOKIE}=; HttpOnly; SameSite=Strict; Path=/; Max-Age=0");
    (StatusCode::NO_CONTENT, [(header::SET_COOKIE, cookie)]).into_response()
}

async fn session_courante(State(s): State<Arc<Serveur>>, entetes: HeaderMap) -> Result<Response, Erreur> {
    let (u, _) = session(&s, &entetes)?;
    let capacites = s.commande(u.clone(), "capacites".into(), Value::Null).await?;
    Ok(reponse_json(&json!({ "utilisateur": u, "capacites": capacites })))
}

// ───────────── Commandes ─────────────

async fn commande(
    State(s): State<Arc<Serveur>>,
    Extension(pair): Extension<SocketAddr>,
    Path(nom): Path<String>,
    entetes: HeaderMap,
    corps: Bytes,
) -> Result<Response, Erreur> {
    let (u, cookie) = session(&s, &entetes)?;
    let args = corps_json(&corps)?;
    let v = if commandes::COMMANDES_COMPTES.contains(&nom.as_str()) {
        s.commande_compte(u, cookie, pair.ip(), nom, args).await?
    } else if base_commune::est_commande(&nom) {
        s.commande_base(u, nom, args).await?
    } else if analyses::est_commande(&nom) {
        s.commande_analyse(u, nom, args).await?
    } else if scripts::est_commande(&nom) || scripts::est_choix_de_chemin(&nom, &args) {
        s.commande_script(u, nom, args).await?
    } else {
        s.commande(u, nom, args).await?
    };
    Ok(reponse_json(&v))
}

// ───────────── Événements ─────────────

/// Un flux par onglet : plusieurs abonnements d'une même session cohabitent.
async fn evenements(State(s): State<Arc<Serveur>>, entetes: HeaderMap) -> Result<Response, Erreur> {
    let (u, cookie) = session(&s, &entetes)?;
    let place = s.flux.prendre(u.profil.clone()).ok_or_else(|| Erreur {
        statut: 429,
        message: "Trop d'onglets ouverts pour ce compte.".into(),
        attendre: Some(30),
    })?;
    let places = s.places_du_compte(&u);
    let profil = s.bloquant(&places, move |s| s.profil(&u).inspect(|p| p.preparer())).await?;
    let rx = profil.evenements.subscribe();
    // L'abonnement ne garde pas le profil : sa suppression ferme le canal.
    drop(profil);
    let etat = (s, rx, cookie, true, place);
    let flux = futures_util::stream::unfold(etat, |(s, mut rx, cookie, debut, place)| async move {
        let evenement = if debut {
            Event::default().comment("ping")
        } else {
            loop {
                match tokio::time::timeout(BATTEMENT, rx.recv()).await {
                    // Émis avec d'anciens droits : jeté.
                    Ok(Ok(e)) if !e.est_valable() => continue,
                    Ok(Ok(e)) => break Event::default().event(e.nom).data(e.charge),
                    Ok(Err(broadcast::error::RecvError::Lagged(_))) => continue,
                    Ok(Err(broadcast::error::RecvError::Closed)) => return None,
                    Err(_) => break Event::default().comment("ping"),
                }
            }
        };
        // Session fermée (déconnexion, compte supprimé, mot de passe changé) : flux coupé.
        s.compte_de_session(&cookie, false)?;
        Some((Ok::<_, Infallible>(evenement), (s, rx, cookie, false, place)))
    });
    let mut r = Sse::new(flux).into_response();
    r.headers_mut().insert("x-accel-buffering", HeaderValue::from_static("no"));
    Ok(r)
}

// ───────────── Images ─────────────

fn reponse_image(statut: u16, mime: &'static str, octets: Vec<u8>) -> Response {
    let cache = if statut == 200 { "private, max-age=3600" } else { "no-store" };
    let mut r = Response::new(Body::from(octets));
    *r.status_mut() = StatusCode::from_u16(statut).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    r.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static(mime));
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static(cache));
    r
}

/// Image d'un compte. Compte restreint : le navigateur la redemande à chaque affichage (`no-cache`) et
/// reçoit `304` si elle n'a pas changé ; après un retrait d'accès, il ne peut donc plus la montrer.
fn image_du_compte(profil: &Profil, entetes: &HeaderMap, mime: &'static str, octets: Vec<u8>) -> Response {
    if !profil.bac.perimetre().est_restreint() {
        return reponse_image(200, mime, octets);
    }
    let empreinte: String = Sha256::digest(&octets).iter().take(16).map(|o| format!("{o:02x}")).collect();
    let etag = format!("\"{empreinte}\"");
    let connue = entetes
        .get_all(header::IF_NONE_MATCH)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(','))
        .any(|e| e.trim().trim_start_matches("W/") == etag);
    let mut r = if connue { reponse_image(304, mime, Vec::new()) } else { reponse_image(200, mime, octets) };
    r.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("private, no-cache"));
    if let Ok(v) = HeaderValue::from_str(&etag) {
        r.headers_mut().insert(header::ETAG, v);
    }
    r
}

async fn couverture(
    State(s): State<Arc<Serveur>>,
    Path(id): Path<String>,
    entetes: HeaderMap,
) -> Result<Response, Erreur> {
    let (u, _) = session(&s, &entetes)?;
    let places = s.places_du_compte(&u);
    let livre = id.clone();
    let profil = s
        .bloquant(&places, move |s| {
            avec_profil(
                || s.profil(&u),
                |profil| commandes::verifier_couverture(profil, &livre).map(|()| profil.clone()),
            )
        })
        .await?;
    let (tx, rx) = oneshot::channel();
    profil.services.biblio.servir(&id, move |jpeg| {
        let _ = tx.send(jpeg);
    });
    let image = tokio::time::timeout(DELAI_IMAGE, rx).await;
    Ok(match profil.valider(image)? {
        Ok(Ok(Some(jpeg))) => image_du_compte(&profil, &entetes, "image/jpeg", jpeg),
        Ok(_) => reponse_image(404, "image/jpeg", Vec::new()),
        Err(_) => reponse_image(504, "image/jpeg", Vec::new()),
    })
}

async fn page(
    State(s): State<Arc<Serveur>>,
    Path((jeton, index)): Path<(String, String)>,
    RawQuery(requete): RawQuery,
    entetes: HeaderMap,
) -> Result<Response, Erreur> {
    let (u, _) = session(&s, &entetes)?;
    let Some((jeton, index, parametres)) = lecteur::analyser_uri(&format!("/{jeton}/{index}"), requete.as_deref())
    else {
        return Ok(reponse_image(404, "text/plain; charset=utf-8", b"adresse de page invalide".to_vec()));
    };
    let places = s.places_du_compte(&u);
    let profil = s.bloquant(&places, move |s| s.profil(&u)).await?;
    let (tx, rx) = oneshot::channel();
    // `servir` ne lit pas le disque : il répond du cache ou confie la page au fil du livre.
    profil.services.lecteur.servir(&jeton, index, parametres, move |p| {
        let _ = tx.send(p);
    });
    let image = tokio::time::timeout(DELAI_IMAGE, rx).await;
    Ok(match profil.valider(image)? {
        Ok(Ok(p)) if p.statut == 200 => image_du_compte(&profil, &entetes, p.mime, p.octets),
        Ok(Ok(p)) => reponse_image(p.statut, p.mime, p.octets),
        _ => reponse_image(504, "text/plain; charset=utf-8", b"page non disponible".to_vec()),
    })
}

/// Application complète.
pub fn routeur(serveur: Arc<Serveur>) -> Router {
    let dossier = serveur.config.statique.clone();
    let statiques = Router::new()
        .fallback_service(ServeDir::new(&dossier).fallback(ServeFile::new(dossier.join("index.html"))))
        .layer(CompressionLayer::new());
    Router::new()
        .route("/sante", get(|| async { "ok" }))
        .route("/api/etat-initial", get(etat_initial))
        .route("/api/premier-compte", post(premier_compte))
        .route("/api/connexion", post(connexion))
        .route("/api/deconnexion", post(deconnexion))
        .route("/api/session", get(session_courante))
        .route("/api/cmd/{nom}", post(commande))
        .route("/api/evenements", get(evenements))
        .route("/api/couverture/{id}", get(couverture))
        .route("/api/page/{jeton}/{index}", get(page))
        .route("/mcp", post(crate::mcp::traiter))
        .route("/api", any(inconnu))
        .route("/api/{*reste}", any(inconnu))
        .fallback_service(statiques)
        .layer(DefaultBodyLimit::max(CORPS_MAX))
        .layer(middleware::from_fn_with_state(serveur.clone(), gardes))
        .with_state(serveur)
}

async fn inconnu() -> Erreur {
    Erreur::nouvelle(404, "Adresse inconnue.")
}

// ───────────── Boucle d'acceptation ─────────────

const CONNEXIONS_MAX: usize = 512;
/// Par adresse (IPv6 : par /64). Un navigateur en ouvre 6 au plus ; la marge couvre plusieurs
/// navigateurs derrière une même adresse.
const CONNEXIONS_PAR_ADRESSE: usize = 128;
const DELAI_ENTETES: Duration = Duration::from_secs(20);

/// Sert jusqu'à ce que `arret` se termine.
pub async fn servir(
    ecoute: tokio::net::TcpListener,
    application: Router,
    delais: Delais,
    arret: impl std::future::Future<Output = ()>,
) {
    let par_adresse = Compteur::nouveau(CONNEXIONS_PAR_ADRESSE);
    let places = Arc::new(Semaphore::new(CONNEXIONS_MAX));
    tokio::pin!(arret);
    loop {
        let (flux, pair) = tokio::select! {
            _ = &mut arret => return,
            r = ecoute.accept() => match r {
                Ok(x) => x,
                Err(e) => {
                    eprintln!("connexion non acceptée : {e}");
                    tokio::time::sleep(Duration::from_millis(100)).await;
                    continue;
                }
            },
        };
        // Trop de connexions (au total ou depuis cette adresse) : la nouvelle est fermée.
        let Some(place_adresse) = par_adresse.prendre(reseau(pair.ip())) else { continue };
        let Ok(place) = places.clone().try_acquire_owned() else { continue };
        let application = application.clone().layer(Extension(pair));
        tokio::spawn(async move {
            let _places = (place, place_adresse);
            let flux = EcritureBornee::nouvelle(flux, delais.ecriture);
            let service = hyper_util::service::TowerToHyperService::new(application);
            let _ = hyper::server::conn::http1::Builder::new()
                .timer(hyper_util::rt::TokioTimer::new())
                .header_read_timeout(DELAI_ENTETES)
                .serve_connection(hyper_util::rt::TokioIo::new(flux), service)
                .await;
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hote_et_origine() {
        let sans = |h, o| origine_permise(None, Some(h), o);
        assert!(sans("192.168.1.2:8080", Some("http://192.168.1.2:8080")));
        assert!(sans("127.0.0.1:8080", None));
        assert!(sans("nas.local", None));
        assert!(sans("[::1]:8080", Some("http://[::1]:8080")));
        assert!(!sans("mechant.example.com", None));
        assert!(!sans("nas:8080", Some("http://autre:8080")));
        assert!(!sans("nas:8080", Some("null")));
        assert!(!origine_permise(None, None, None));
        let pu = |h, o| origine_permise(Some("https://bd.example.org"), Some(h), o);
        assert!(pu("bd.example.org", Some("https://bd.example.org")));
        assert!(pu("bd.example.org:443", None));
        assert!(!pu("bd.example.org", Some("http://bd.example.org")));
        assert!(!pu("192.168.1.2", None));
        assert!(pu("127.0.0.1:8080", None));
    }
}
