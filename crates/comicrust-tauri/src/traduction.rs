//! Traduction automatique en français des textes que les scripts écrivent dans les champs
//! Résumé, Notes, Critique et Informations de numérisation (version 1.0.23).
//!
//! Principe : l'hôte des scripts ([`crate::scripts::hote`]) passe chaque texte de ces champs à
//! [`Traduction::traduire`] **avant** de l'accepter. La traduction remplace le texte d'origine ;
//! elle se fait donc avant l'aperçu, avant toute écriture dans la base et avant l'écriture de
//! `ComicInfo.xml`. Rien n'est jamais traduit pendant une écriture : aucun verrou de la base
//! n'est tenu pendant l'attente du réseau.
//!
//! L'option est désactivée par défaut ([`crate::reglages::ReglagesTraduction`]). Le service est
//! au choix DeepL ou Google Cloud Translation, avec la clé d'API de l'utilisateur. La clé :
//! - est chiffrée dans les réglages (DPAPI, voir `comicrust_core::secret`) ;
//! - n'est jamais renvoyée à l'interface (seulement « une clé est enregistrée ») ;
//! - n'est jamais transmise au script Python (code tiers) ;
//! - n'est jamais écrite dans une adresse, un journal ni un message d'erreur.
//!
//! Les textes déjà en français ne sont pas envoyés (détection locale sommaire), les lignes
//! techniques (adresses, signatures de scraper) restent telles quelles, et l'exécution est
//! bornée (nombre de caractères, échecs consécutifs, arrêt demandé par l'utilisateur).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

/// Langue du programme : celle des textes traduits (interface figée en français).
pub const LANGUE_PROGRAMME: &str = "fr";

/// Caractères envoyés au service au plus, pour une exécution de script (garde-fou de coût).
pub const MAX_CARACTERES_PAR_EXECUTION: usize = 200_000;

/// Échecs de service consécutifs après lesquels la traduction s'arrête pour l'exécution.
pub const MAX_ECHECS_CONSECUTIFS: usize = 3;

/// Textes envoyés en une requête (DeepL : 50 au plus ; Google : 128 au plus).
const TEXTES_PAR_REQUETE: usize = 40;

/// Caractères envoyés en une requête (les deux services acceptent bien plus de 100 Ko).
const CARACTERES_PAR_REQUETE: usize = 20_000;

/// Service de traduction choisi par l'utilisateur.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Service {
    #[default]
    DeepL,
    /// Google Cloud Translation (API officielle, clé d'API).
    Google,
    /// Service web de translate.google.com, sans clé : non officiel, débit limité (v1.0.24).
    #[serde(rename = "gratuit")]
    GoogleGratuit,
}

impl Service {
    pub fn nom(self) -> &'static str {
        match self {
            Service::DeepL => "DeepL",
            Service::Google => "Google",
            Service::GoogleGratuit => "Google Traduction (gratuit)",
        }
    }

    /// Le service demande une clé d'API.
    pub fn demande_une_cle(self) -> bool {
        self != Service::GoogleGratuit
    }
}

/// Résultat du service pour une ligne : texte traduit et langue détectée (code du service).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LigneTraduite {
    pub texte: String,
    pub langue: Option<String>,
}

/// Échec d'un appel au service, classé pour décider de réessayer ou non.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErreurService {
    /// Clé refusée (403, 401 ou 400 sur la clé).
    Cle,
    /// Quota ou crédit épuisé (456, ou 403 « quota » de Google).
    Quota,
    /// Trop de requêtes (429) ou panne passagère (5xx) : un nouvel essai peut réussir.
    Passagere(String),
    /// Autre échec (réseau, réponse illisible…) : message sans clé.
    Autre(String),
}

impl std::fmt::Display for ErreurService {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ErreurService::Cle => f.write_str("clé d'API refusée par le service"),
            ErreurService::Quota => f.write_str("quota ou crédit du service épuisé"),
            ErreurService::Passagere(m) | ErreurService::Autre(m) => f.write_str(m),
        }
    }
}

/// Un service de traduction : traduit des lignes de texte brut vers [`LANGUE_PROGRAMME`].
/// Le résultat a exactement autant de lignes que l'entrée, dans le même ordre.
pub trait Client: Send + Sync {
    fn traduire(&self, lignes: &[String]) -> Result<Vec<LigneTraduite>, ErreurService>;

    /// Lignes envoyées au plus en une requête.
    fn lignes_par_requete(&self) -> usize {
        TEXTES_PAR_REQUETE
    }

    /// Caractères au plus pour une requête (une ligne plus longue n'est jamais envoyée).
    fn caracteres_par_requete(&self) -> usize {
        CARACTERES_PAR_REQUETE
    }

    /// Attente entre deux requêtes d'une même exécution (services au débit limité).
    fn pause_entre_requetes(&self) -> std::time::Duration {
        std::time::Duration::ZERO
    }

    /// Caractères traduits au plus par exécution de script (garde-fou de coût ou de débit).
    fn plafond_par_execution(&self) -> usize {
        MAX_CARACTERES_PAR_EXECUTION
    }
}

// ───────────────────────── Détection locale et découpage des textes ─────────────────────────

/// Mots très fréquents en français, absents (ou rares) en anglais.
const MOTS_FRANCAIS: &[&str] = &[
    "le", "la", "les", "un", "une", "des", "du", "de", "et", "est", "sont", "dans", "pour", "avec", "qui", "que", "au",
    "aux", "sur", "par", "son", "sa", "ses", "il", "elle", "ils", "elles", "mais", "ou", "où", "ce", "cette", "ces",
    "pas", "plus", "se", "en", "ne", "leur", "leurs", "nous", "vous", "été", "être", "a", "ont", "comme",
];

/// Mots très fréquents en anglais, absents (ou rares) en français.
const MOTS_ANGLAIS: &[&str] = &[
    "the", "and", "of", "to", "in", "is", "are", "was", "were", "with", "for", "that", "this", "his", "her", "their",
    "from", "by", "on", "as", "at", "an", "it", "its", "who", "which", "has", "have", "had", "he", "she", "they",
    "but", "not", "be", "been", "after", "when", "into",
];

fn mots(texte: &str) -> impl Iterator<Item = String> + '_ {
    texte.split(|c: char| !c.is_alphabetic() && c != '\'' && c != '’').filter(|m| !m.is_empty()).map(str::to_lowercase)
}

/// Vrai si le texte est manifestement déjà en français : au moins 3 mots français courants, et
/// nettement plus de mots français courants que de mots anglais courants. Sommaire mais prudent :
/// dans le doute (texte court, mélange), on laisse le service décider.
pub fn semble_francais(texte: &str) -> bool {
    let (mut fr, mut en) = (0usize, 0usize);
    for m in mots(texte) {
        if MOTS_FRANCAIS.contains(&m.as_str()) {
            fr += 1;
        }
        if MOTS_ANGLAIS.contains(&m.as_str()) {
            en += 1;
        }
    }
    fr >= 3 && fr >= en * 3
}

/// Une ligne mérite d'être traduite si elle contient une phrase (au moins 4 mots) et aucune
/// adresse web : les signatures techniques (« Bedetheque.com - 12/2026 », « BD2 scraper v1.0 »,
/// adresses, identifiants) restent donc telles quelles.
pub fn ligne_a_traduire(ligne: &str) -> bool {
    let l = ligne.to_lowercase();
    if l.contains("://") || l.contains("www.") {
        return false;
    }
    mots(ligne).filter(|m| m.chars().any(char::is_alphabetic)).count() >= 4
}

// ───────────────────────────────────── Traduction d'un texte ─────────────────────────────────────

/// Traducteur d'une exécution de script : client, cache, budget, arrêt.
pub struct Traduction {
    client: Arc<dyn Client>,
    /// Texte d'origine → traduction (un script « remplacer » qui repasse sur les mêmes livres
    /// ne repaie pas deux fois le même texte).
    cache: Mutex<HashMap<String, Option<String>>>,
    caracteres: AtomicUsize,
    echecs: AtomicUsize,
    /// Instant de la dernière requête (intervalle minimal des services au débit limité).
    derniere: Mutex<Option<std::time::Instant>>,
    /// Arrêt demandé par l'utilisateur : plus aucune requête n'est lancée.
    arret: Arc<AtomicBool>,
    /// Pause avant un nouvel essai (réduite dans les tests).
    pause_essai: std::time::Duration,
    /// Ne pas attendre la fin d'une requête quand l'arrêt est demandé (serveur web).
    arret_immediat: bool,
}

impl Traduction {
    pub fn new(client: Box<dyn Client>, arret: Arc<AtomicBool>) -> Self {
        Self {
            client: client.into(),
            cache: Mutex::default(),
            caracteres: AtomicUsize::new(0),
            echecs: AtomicUsize::new(0),
            derniere: Mutex::new(None),
            arret,
            pause_essai: std::time::Duration::from_secs(2),
            arret_immediat: false,
        }
    }

    /// L'arrêt demandé pendant une requête abandonne celle-ci tout de suite : sa réponse est ignorée.
    pub fn a_arret_immediat(mut self) -> Self {
        self.arret_immediat = true;
        self
    }

    /// Une requête. `None` : arrêt demandé avant la réponse.
    fn requete(&self, lot: &[String]) -> Option<Result<Vec<LigneTraduite>, ErreurService>> {
        if !self.arret_immediat {
            return Some(self.client.traduire(lot));
        }
        let (client, lot) = (self.client.clone(), lot.to_vec());
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let _ = tx.send(client.traduire(&lot));
        });
        loop {
            match rx.recv_timeout(std::time::Duration::from_millis(50)) {
                Ok(r) => return Some(r),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) if !self.arret.load(Ordering::SeqCst) => {}
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => return None,
                Err(_) => return Some(Err(ErreurService::Autre("erreur interne de la traduction".into()))),
            }
        }
    }

    #[cfg(test)]
    pub fn avec_pause(mut self, pause: std::time::Duration) -> Self {
        self.pause_essai = pause;
        self
    }

    /// Traduit `texte` en français. `Ok(None)` : rien à changer (déjà en français, aucune phrase à
    /// traduire, ou le service rend le même texte).
    pub fn traduire(&self, texte: &str) -> Result<Option<String>, String> {
        if semble_francais(texte) {
            return Ok(None);
        }
        if let Some(deja) = self.cache.lock().unwrap_or_else(|e| e.into_inner()).get(texte) {
            return Ok(deja.clone());
        }
        if self.echecs.load(Ordering::SeqCst) >= MAX_ECHECS_CONSECUTIFS {
            return Err(format!(
                "service de traduction abandonné pour cette exécution après {MAX_ECHECS_CONSECUTIFS} échecs"
            ));
        }
        let fin_de_ligne = if texte.contains("\r\n") { "\r\n" } else { "\n" };
        let lignes: Vec<&str> = texte.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l)).collect();
        let max_ligne = self.client.caracteres_par_requete();
        let rangs: Vec<usize> = (0..lignes.len())
            .filter(|&i| ligne_a_traduire(lignes[i]) && lignes[i].chars().count() <= max_ligne)
            .collect();
        if rangs.is_empty() {
            return Ok(None);
        }
        let envoyees: Vec<String> = rangs.iter().map(|&i| lignes[i].to_string()).collect();
        let total: usize = envoyees.iter().map(|l| l.chars().count()).sum();
        let plafond = self.client.plafond_par_execution();
        if self.caracteres.load(Ordering::SeqCst) + total > plafond {
            return Err(format!("limite de {plafond} caractères traduits par exécution atteinte"));
        }
        let traduites = self.envoyer(&envoyees)?;
        self.caracteres.fetch_add(total, Ordering::SeqCst);
        let mut sortie: Vec<String> = lignes.iter().map(|l| l.to_string()).collect();
        for (rang, t) in rangs.iter().zip(traduites) {
            // Ligne déjà en français d'après le service : gardée telle quelle.
            let francais = t.langue.as_deref().is_some_and(|l| l.to_lowercase().starts_with(LANGUE_PROGRAMME));
            if !francais && !t.texte.trim().is_empty() {
                sortie[*rang] = t.texte;
            }
        }
        let neuf = sortie.join(fin_de_ligne);
        let resultat = (neuf != texte).then_some(neuf);
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).insert(texte.to_string(), resultat.clone());
        Ok(resultat)
    }

    /// Envoie les lignes par lots ; réessaie deux fois une panne passagère.
    fn envoyer(&self, lignes: &[String]) -> Result<Vec<LigneTraduite>, String> {
        let mut resultat = Vec::with_capacity(lignes.len());
        let mut debut = 0;
        while debut < lignes.len() {
            let mut fin = debut;
            let mut taille = 0;
            while fin < lignes.len() && fin - debut < self.client.lignes_par_requete() {
                let n = lignes[fin].chars().count();
                if fin > debut && taille + n > self.client.caracteres_par_requete() {
                    break;
                }
                taille += n;
                fin += 1;
            }
            resultat.extend(self.lot(&lignes[debut..fin])?);
            debut = fin;
        }
        Ok(resultat)
    }

    /// Attend `duree` par petits pas, en s'arrêtant dès que l'arrêt est demandé.
    fn attendre(&self, duree: std::time::Duration) {
        let fin = std::time::Instant::now() + duree;
        while std::time::Instant::now() < fin && !self.arret.load(Ordering::SeqCst) {
            std::thread::sleep(std::time::Duration::from_millis(20).min(duree));
        }
    }

    /// Respecte l'intervalle minimal entre deux requêtes du service.
    fn respirer(&self) {
        let pause = self.client.pause_entre_requetes();
        if pause.is_zero() {
            return;
        }
        let derniere = *self.derniere.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(d) = derniere {
            self.attendre(pause.saturating_sub(d.elapsed()));
        }
        *self.derniere.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::time::Instant::now());
    }

    fn lot(&self, lot: &[String]) -> Result<Vec<LigneTraduite>, String> {
        let mut essai = 0;
        loop {
            if self.arret.load(Ordering::SeqCst) {
                return Err("arrêt demandé".into());
            }
            self.respirer();
            let Some(reponse) = self.requete(lot) else { return Err("arrêt demandé".into()) };
            match reponse {
                Ok(v) if v.len() == lot.len() => {
                    self.echecs.store(0, Ordering::SeqCst);
                    return Ok(v);
                }
                Ok(v) => {
                    self.echecs.fetch_add(1, Ordering::SeqCst);
                    return Err(format!("réponse inattendue du service ({} lignes pour {})", v.len(), lot.len()));
                }
                Err(ErreurService::Passagere(_)) if essai < 2 => {
                    essai += 1;
                    // Attente découpée pour rester réactif à l'arrêt.
                    self.attendre(self.pause_essai * essai);
                }
                Err(e) => {
                    // Clé ou quota : inutile de continuer pour cette exécution.
                    let definitif = matches!(e, ErreurService::Cle | ErreurService::Quota);
                    let n = if definitif { MAX_ECHECS_CONSECUTIFS } else { 1 };
                    self.echecs.fetch_add(n, Ordering::SeqCst);
                    return Err(e.to_string());
                }
            }
        }
    }
}

// ─────────────────────────────── Services DeepL et Google (réseau) ───────────────────────────────

#[cfg(any(test, feature = "reseau"))]
pub use reseau::*;

#[cfg(any(test, feature = "reseau"))]
mod reseau {
    use super::*;
    use serde_json::{json, Value};
    use std::time::Duration;

    const DELAI_CONNEXION: Duration = Duration::from_secs(10);
    const DELAI_REQUETE: Duration = Duration::from_secs(30);

    const URL_DEEPL: &str = "https://api.deepl.com";
    const URL_DEEPL_GRATUIT: &str = "https://api-free.deepl.com";
    const URL_GOOGLE: &str = "https://translation.googleapis.com";
    const URL_GOOGLE_GRATUIT: &str = "https://translate.googleapis.com";

    fn est_local(url: &str) -> bool {
        let reste = url.split_once("://").map_or(url, |(_, r)| r);
        let hote = reste.split(['/', '?']).next().unwrap_or("");
        let hote = hote.rsplit_once(':').map_or(hote, |(h, _)| h);
        matches!(hote, "127.0.0.1" | "localhost" | "[::1]")
    }

    fn agent(url: &str) -> ureq::Agent {
        let mut cfg = ureq::Agent::config_builder()
            .timeout_connect(Some(DELAI_CONNEXION))
            .timeout_global(Some(DELAI_REQUETE))
            .user_agent(concat!("ComicRust-Tauri/", env!("CARGO_PKG_VERSION")))
            // Magasin de certificats du système (antivirus ou proxy d'entreprise qui inspecte le HTTPS).
            .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            .max_redirects(0)
            // Le corps d'un refus en dit la raison ([`refus`]).
            .http_status_as_error(false);
        if est_local(url) {
            // Faux serveur des tests : jamais par un proxy.
            cfg = cfg.proxy(None);
        }
        cfg.build().into()
    }

    /// POST JSON ; renvoie le corps de la réponse. La clé voyage dans un en-tête, jamais dans
    /// l'adresse, et tout message d'erreur en est débarrassé.
    fn poster(url: &str, en_tete: (&str, &str), corps: &Value, cle: &str) -> Result<Value, ErreurService> {
        let nettoyer = |m: String| if cle.is_empty() { m } else { m.replace(cle, "***") };
        let r =
            agent(url).post(url).header(en_tete.0, en_tete.1).content_type("application/json").send(corps.to_string());
        let mut resp = match r {
            Ok(r) if r.status().as_u16() >= 400 => return Err(refus(r)),
            Ok(r) => r,
            Err(e) => return Err(ErreurService::Passagere(nettoyer(format!("service injoignable : {e}")))),
        };
        let texte = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| ErreurService::Passagere(nettoyer(format!("réponse interrompue : {e}"))))?;
        serde_json::from_str(&texte).map_err(|_| ErreurService::Autre("réponse du service illisible".into()))
    }

    /// Refus HTTP. Seules les raisons connues du corps servent : son texte n'est jamais montré.
    fn refus(mut r: ureq::http::Response<ureq::Body>) -> ErreurService {
        let code = r.status().as_u16();
        let corps = r.body_mut().with_config().limit(64 * 1024).read_to_string().unwrap_or_default();
        let v: Value = serde_json::from_str(&corps).unwrap_or(Value::Null);
        // Google : `error.errors[].reason`, `error.details[].reason`, `error.status`.
        let textes = |liste: &str| {
            let l = v.pointer(liste).and_then(Value::as_array).cloned().unwrap_or_default();
            l.iter().filter_map(|x| x.get("reason")?.as_str().map(str::to_string)).collect::<Vec<_>>()
        };
        let mut raisons = textes("/error/details");
        raisons.extend(textes("/error/errors"));
        raisons.extend(v.pointer("/error/status").and_then(Value::as_str).map(str::to_string));
        classer(code, &raisons)
    }

    fn classer(code: u16, raisons: &[String]) -> ErreurService {
        let a = |noms: &[&str]| raisons.iter().any(|r| noms.iter().any(|n| r.eq_ignore_ascii_case(n)));
        if a(&["API_KEY_INVALID", "keyInvalid"]) {
            return ErreurService::Cle;
        }
        if a(&["rateLimitExceeded", "userRateLimitExceeded", "RATE_LIMIT_EXCEEDED"]) {
            return ErreurService::Passagere(format!("trop de demandes en peu de temps (HTTP {code})"));
        }
        if a(&["dailyLimitExceeded", "quotaExceeded", "limitExceeded"]) {
            return ErreurService::Quota;
        }
        if a(&["SERVICE_DISABLED", "accessNotConfigured"]) {
            let m = "l'API Cloud Translation n'est pas activée dans le projet Google de cette clé : l'y activer";
            return ErreurService::Autre(m.into());
        }
        if a(&["BILLING_DISABLED", "billingDisabled", "billingNotEnabled"]) {
            let m = "la facturation n'est pas activée dans le projet Google de cette clé";
            return ErreurService::Autre(m.into());
        }
        if a(&[
            "API_KEY_SERVICE_BLOCKED",
            "API_KEY_HTTP_REFERRER_BLOCKED",
            "API_KEY_IP_ADDRESS_BLOCKED",
            "ipRefererBlocked",
        ]) {
            let m = "les restrictions de cette clé Google interdisent cet appel : les revoir dans la console Google";
            return ErreurService::Autre(m.into());
        }
        match code {
            401 | 403 => ErreurService::Cle,
            456 => ErreurService::Quota,
            429 | 500..=599 => ErreurService::Passagere(format!("service momentanément indisponible (HTTP {code})")),
            _ => ErreurService::Autre(format!("le service a refusé la demande (HTTP {code})")),
        }
    }

    /// DeepL : clé finissant par `:fx` = offre gratuite (autre serveur).
    pub struct DeepL {
        cle: String,
        url_base: String,
    }

    impl DeepL {
        pub fn new(cle: &str) -> Self {
            let url = if cle.trim().ends_with(":fx") { URL_DEEPL_GRATUIT } else { URL_DEEPL };
            Self { cle: cle.trim().to_string(), url_base: url.to_string() }
        }

        /// Serveur d'essai (tests).
        pub fn avec_url(cle: &str, url_base: &str) -> Self {
            Self { cle: cle.trim().to_string(), url_base: url_base.trim_end_matches('/').to_string() }
        }

        /// Serveur utilisé (offre gratuite ou payante, d'après la clé).
        pub fn url_base(&self) -> &str {
            &self.url_base
        }
    }

    impl Client for DeepL {
        fn traduire(&self, lignes: &[String]) -> Result<Vec<LigneTraduite>, ErreurService> {
            let url = format!("{}/v2/translate", self.url_base);
            let corps = json!({ "text": lignes, "target_lang": LANGUE_PROGRAMME.to_uppercase() });
            let v = poster(&url, ("Authorization", &format!("DeepL-Auth-Key {}", self.cle)), &corps, &self.cle)?;
            let liste = v.get("translations").and_then(Value::as_array);
            let liste = liste.ok_or_else(|| ErreurService::Autre("réponse DeepL inattendue".into()))?;
            Ok(liste
                .iter()
                .map(|t| LigneTraduite {
                    texte: t.get("text").and_then(Value::as_str).unwrap_or_default().to_string(),
                    langue: t.get("detected_source_language").and_then(Value::as_str).map(str::to_string),
                })
                .collect())
        }
    }

    /// Google Cloud Translation (API v2, clé d'API).
    pub struct Google {
        cle: String,
        url_base: String,
    }

    impl Google {
        pub fn new(cle: &str) -> Self {
            Self { cle: cle.trim().to_string(), url_base: URL_GOOGLE.to_string() }
        }

        /// Serveur d'essai (tests).
        pub fn avec_url(cle: &str, url_base: &str) -> Self {
            Self { cle: cle.trim().to_string(), url_base: url_base.trim_end_matches('/').to_string() }
        }
    }

    impl Client for Google {
        fn traduire(&self, lignes: &[String]) -> Result<Vec<LigneTraduite>, ErreurService> {
            let url = format!("{}/language/translate/v2", self.url_base);
            let corps = json!({ "q": lignes, "target": LANGUE_PROGRAMME, "format": "text" });
            let v = poster(&url, ("x-goog-api-key", &self.cle), &corps, &self.cle)?;
            let liste = v.pointer("/data/translations").and_then(Value::as_array);
            let liste = liste.ok_or_else(|| ErreurService::Autre("réponse Google inattendue".into()))?;
            Ok(liste
                .iter()
                .map(|t| LigneTraduite {
                    texte: t.get("translatedText").and_then(Value::as_str).unwrap_or_default().to_string(),
                    langue: t.get("detectedSourceLanguage").and_then(Value::as_str).map(str::to_string),
                })
                .collect())
        }
    }

    /// Service web de translate.google.com **sans clé** (v1.0.24) : point d'accès non officiel,
    /// utilisé par le site lui-même. Les conditions d'utilisation de Google n'autorisent pas
    /// l'accès automatisé hors de l'API payante, et le service peut changer ou bloquer sans
    /// préavis (erreur 429, blocage temporaire de l'adresse IP). D'où : une ligne par requête,
    /// au moins 600 ms entre deux requêtes, 30 000 caractères au plus par exécution.
    pub struct GoogleGratuit {
        url_base: String,
    }

    impl GoogleGratuit {
        pub fn new() -> Self {
            Self { url_base: URL_GOOGLE_GRATUIT.to_string() }
        }

        /// Serveur d'essai (tests).
        pub fn avec_url(url_base: &str) -> Self {
            Self { url_base: url_base.trim_end_matches('/').to_string() }
        }
    }

    impl Default for GoogleGratuit {
        fn default() -> Self {
            Self::new()
        }
    }

    /// Texte traduit et langue détectée d'une réponse du service web : `[[["trad","orig",…],…], null, "en", …]`.
    fn lire_reponse_gratuite(v: &Value) -> Option<LigneTraduite> {
        let segments = v.get(0)?.as_array()?;
        let texte: String = segments.iter().filter_map(|s| s.get(0)?.as_str()).collect();
        let langue = v.get(2).and_then(Value::as_str).map(str::to_string);
        Some(LigneTraduite { texte, langue })
    }

    impl Client for GoogleGratuit {
        fn traduire(&self, lignes: &[String]) -> Result<Vec<LigneTraduite>, ErreurService> {
            let mut sortie = Vec::with_capacity(lignes.len());
            for ligne in lignes {
                let url = format!(
                    "{}/translate_a/single?client=gtx&sl=auto&tl={LANGUE_PROGRAMME}&dt=t&ie=UTF-8&oe=UTF-8",
                    self.url_base
                );
                let v = poster_formulaire(&url, ligne)?;
                sortie.push(
                    lire_reponse_gratuite(&v).ok_or_else(|| ErreurService::Autre("réponse Google illisible".into()))?,
                );
            }
            Ok(sortie)
        }

        fn lignes_par_requete(&self) -> usize {
            1
        }

        fn caracteres_par_requete(&self) -> usize {
            4_500
        }

        fn pause_entre_requetes(&self) -> Duration {
            Duration::from_millis(600)
        }

        fn plafond_par_execution(&self) -> usize {
            30_000
        }
    }

    /// POST `q=<texte>` (formulaire) : le texte ne passe pas dans l'adresse.
    fn poster_formulaire(url: &str, texte: &str) -> Result<Value, ErreurService> {
        let corps = format!("q={}", encoder(texte));
        let r = agent(url).post(url).content_type("application/x-www-form-urlencoded;charset=UTF-8").send(corps);
        let mut resp = match r {
            Ok(r) if r.status().as_u16() >= 400 => return Err(refus(r)),
            Ok(r) => r,
            Err(e) => return Err(ErreurService::Passagere(format!("service injoignable : {e}"))),
        };
        let texte = resp
            .body_mut()
            .read_to_string()
            .map_err(|e| ErreurService::Passagere(format!("réponse interrompue : {e}")))?;
        serde_json::from_str(&texte).map_err(|_| ErreurService::Autre("réponse du service illisible".into()))
    }

    /// Encodage « pourcentage » d'un texte UTF-8 pour un formulaire.
    fn encoder(texte: &str) -> String {
        let mut s = String::with_capacity(texte.len() * 3);
        for b in texte.bytes() {
            match b {
                b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => s.push(b as char),
                _ => s.push_str(&format!("%{b:02X}")),
            }
        }
        s
    }

    /// Client du service choisi, avec la clé donnée (inutile pour le service gratuit) ; `Err` si
    /// le service demande une clé et qu'aucune n'est enregistrée.
    pub fn client(service: Service, cle: &str) -> Result<Box<dyn Client>, String> {
        client_a(service, cle, None)
    }

    /// Comme [`client`] ; `essai` : adresse d'un faux service (tests du serveur web).
    pub fn client_a(service: Service, cle: &str, essai: Option<&str>) -> Result<Box<dyn Client>, String> {
        if service.demande_une_cle() && cle.trim().is_empty() {
            return Err(format!("aucune clé d'API {} enregistrée", service.nom()));
        }
        Ok(match (service, essai) {
            (Service::DeepL, None) => Box::new(DeepL::new(cle)),
            (Service::Google, None) => Box::new(Google::new(cle)),
            (Service::GoogleGratuit, None) => Box::new(GoogleGratuit::new()),
            (Service::DeepL, Some(url)) => Box::new(DeepL::avec_url(cle, url)),
            (Service::Google, Some(url)) => Box::new(Google::avec_url(cle, url)),
            (Service::GoogleGratuit, Some(url)) => Box::new(GoogleGratuit::avec_url(url)),
        })
    }

    /// Phrase de test du bouton « Tester la connexion ».
    pub const PHRASE_TEST: &str = "The hero returns home after a long journey across the sea.";

    /// Traduit la phrase de test avec `client` : renvoie la traduction (jamais le texte d'origine
    /// inchangé : une phrase rendue identique est une erreur).
    pub fn tester(client: Box<dyn Client>) -> Result<String, String> {
        let t = Traduction::new(client, Arc::default());
        match t.traduire(PHRASE_TEST)? {
            Some(f) => Ok(f),
            None => Err("le service n'a pas traduit la phrase de test".into()),
        }
    }
}

/// Sans la fonction `reseau` (et hors tests), le client HTTP (`ureq`) n'est pas compilé : la couche de
/// commandes neutre garde ses signatures, le test de connexion rend une erreur claire.
#[cfg(not(any(test, feature = "reseau")))]
pub use sans_reseau::*;

#[cfg(not(any(test, feature = "reseau")))]
mod sans_reseau {
    use super::*;

    /// Indisponible sans le client HTTP.
    pub fn client(_service: Service, _cle: &str) -> Result<Box<dyn Client>, String> {
        Err("la traduction automatique n'est pas disponible dans cette version".into())
    }

    /// Indisponible sans le client HTTP.
    pub fn client_a(service: Service, cle: &str, _essai: Option<&str>) -> Result<Box<dyn Client>, String> {
        client(service, cle)
    }

    /// Indisponible sans le client HTTP.
    pub fn tester(_client: Box<dyn Client>) -> Result<String, String> {
        Err("la traduction automatique n'est pas disponible dans cette version".into())
    }
}

// ─────────────────────────────────────────── Tests ───────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    /// Faux service : préfixe chaque ligne, compte les appels et les lignes reçues.
    struct Faux {
        appels: Arc<AtomicUsize>,
        lignes: Arc<Mutex<Vec<String>>>,
        langue: &'static str,
        pannes: Mutex<Vec<ErreurService>>,
    }

    impl Faux {
        fn new() -> (Self, Arc<AtomicUsize>, Arc<Mutex<Vec<String>>>) {
            let a = Arc::new(AtomicUsize::new(0));
            let l = Arc::new(Mutex::new(Vec::new()));
            (Self { appels: a.clone(), lignes: l.clone(), langue: "EN", pannes: Mutex::default() }, a, l)
        }
    }

    impl Client for Faux {
        fn traduire(&self, lignes: &[String]) -> Result<Vec<LigneTraduite>, ErreurService> {
            self.appels.fetch_add(1, Ordering::SeqCst);
            self.lignes.lock().unwrap().extend_from_slice(lignes);
            if let Some(e) = self.pannes.lock().unwrap().pop() {
                return Err(e);
            }
            Ok(lignes
                .iter()
                .map(|l| LigneTraduite { texte: format!("FR: {l}"), langue: Some(self.langue.into()) })
                .collect())
        }
    }

    fn traducteur(f: Faux) -> Traduction {
        Traduction::new(Box::new(f), Arc::default()).avec_pause(std::time::Duration::from_millis(1))
    }

    #[test]
    fn detection_du_francais() {
        assert!(semble_francais("Le héros revient dans son village et retrouve les amis de son enfance."));
        assert!(!semble_francais("The hero returns to his village and meets the friends of his childhood."));
        assert!(!semble_francais("Batman"), "texte trop court : on laisse le service décider");
        assert!(!semble_francais("Il était once upon a time, the story of a king and his sons who left."));
    }

    #[test]
    fn lignes_techniques_gardees() {
        assert!(!ligne_a_traduire("Bedetheque.com - 21/12/2026"));
        assert!(!ligne_a_traduire("BD2 scraper v1.0"));
        assert!(!ligne_a_traduire("See the full story at https://example.org/story and more words here"));
        assert!(ligne_a_traduire("The hero returns home after a long trip."));
    }

    #[test]
    fn traduit_ligne_par_ligne_en_gardant_la_structure() {
        let (faux, appels, recues) = Faux::new();
        let t = traducteur(faux);
        let texte = "The hero returns home after a long trip.\n\nBedetheque.com - 21/12/2026\r\nA second paragraph with more words.";
        let r = t.traduire(texte).unwrap().unwrap();
        // Les fins de ligne d'origine (ici « \n » car il y en a une seule forme dominante par texte) sont
        // reconstituées avec le même séparateur ; la ligne technique et la ligne vide sont intactes.
        assert!(r.contains("FR: The hero returns home after a long trip."), "{r}");
        assert!(r.contains("Bedetheque.com - 21/12/2026"), "{r}");
        assert!(!r.contains("FR: Bedetheque"), "{r}");
        assert_eq!(appels.load(Ordering::SeqCst), 1, "un seul appel pour tout le texte");
        assert_eq!(recues.lock().unwrap().len(), 2, "seules les deux phrases sont envoyées");
    }

    #[test]
    fn texte_francais_ou_sans_phrase_jamais_envoye() {
        let (faux, appels, _) = Faux::new();
        let t = traducteur(faux);
        assert_eq!(t.traduire("Le héros revient dans son village et retrouve les amis de son enfance.").unwrap(), None);
        assert_eq!(t.traduire("Scan par Bob").unwrap(), None);
        assert_eq!(appels.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn langue_detectee_francaise_laisse_la_ligne() {
        let (mut faux, _, _) = Faux::new();
        faux.langue = "FR";
        let t = traducteur(faux);
        assert_eq!(t.traduire("Hero come home after one long trip with friends.").unwrap(), None);
    }

    #[test]
    fn cache_un_seul_appel_pour_le_meme_texte() {
        let (faux, appels, _) = Faux::new();
        let t = traducteur(faux);
        let texte = "The hero returns home after a long trip.";
        let a = t.traduire(texte).unwrap();
        let b = t.traduire(texte).unwrap();
        assert_eq!(a, b);
        assert_eq!(appels.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn panne_passagere_reessayee() {
        let (faux, appels, _) = Faux::new();
        *faux.pannes.lock().unwrap() =
            vec![ErreurService::Passagere("429".into()), ErreurService::Passagere("503".into())];
        let t = traducteur(faux);
        assert!(t.traduire("The hero returns home after a long trip.").unwrap().is_some());
        assert_eq!(appels.load(Ordering::SeqCst), 3);
    }

    #[test]
    fn cle_refusee_arrete_la_traduction_de_l_execution() {
        let (faux, appels, _) = Faux::new();
        *faux.pannes.lock().unwrap() = vec![ErreurService::Cle];
        let t = traducteur(faux);
        let e = t.traduire("The hero returns home after a long trip.").unwrap_err();
        assert!(e.contains("clé"), "{e}");
        let e2 = t.traduire("Another sentence that has enough words inside.").unwrap_err();
        assert!(e2.contains("abandonné"), "{e2}");
        assert_eq!(appels.load(Ordering::SeqCst), 1, "plus aucun appel après le refus de la clé");
    }

    #[test]
    fn arret_demande_aucune_requete() {
        let (faux, appels, _) = Faux::new();
        let arret = Arc::new(AtomicBool::new(true));
        let t = Traduction::new(Box::new(faux), arret);
        assert!(t.traduire("The hero returns home after a long trip.").is_err());
        assert_eq!(appels.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn plafond_de_caracteres() {
        let (faux, appels, _) = Faux::new();
        let t = traducteur(faux);
        // Lignes de 10 000 caractères : 21 lignes dépassent le plafond de 200 000.
        let ligne = format!("{} end.", "word ".repeat(2_000));
        let long = vec![ligne; 21].join("\n");
        let e = t.traduire(&long).unwrap_err();
        assert!(e.contains("limite"), "{e}");
        assert_eq!(appels.load(Ordering::SeqCst), 0);
    }

    #[test]
    fn gros_texte_decoupe_en_lots() {
        let (faux, appels, recues) = Faux::new();
        let t = traducteur(faux);
        let texte: Vec<String> = (0..95).map(|i| format!("Line number {i} has enough words here.")).collect();
        let r = t.traduire(&texte.join("\n")).unwrap().unwrap();
        assert_eq!(appels.load(Ordering::SeqCst), 3, "40 + 40 + 15 lignes");
        assert_eq!(recues.lock().unwrap().len(), 95);
        assert_eq!(r.lines().count(), 95);
    }
}
