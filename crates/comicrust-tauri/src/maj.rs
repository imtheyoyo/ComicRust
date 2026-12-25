//! Mise à jour intégrée de ComicRust-Tauri depuis les releases GitHub `tauri-v*`.
//!
//! Noyau **dupliqué** de la version egui (`crates/comicrust/src/update/mod.rs`, qui reste
//! inchangé), adapté à la version Tauri. Contrat IPC : `docs/tauri/ipc-maj.md`.
//!
//! 1. **Vérification** : liste des releases de `imtheyoyo/ComicRust` (API GitHub, `per_page=50`).
//!    Seules les releases dont le tag commence par `tauri-v` sont retenues : les releases de la
//!    version egui (`vX.Y.Z`) cohabitent dans le même dépôt (sinon `v0.10.7` paraîtrait plus
//!    récente que `0.7.3`). Brouillons ignorés, pré-releases acceptées (toutes les 0.x en sont).
//! 2. **Téléchargement** de `ComicRust-Tauri-{tag}-windows-x64.zip` (fichier `.part` dans
//!    `data\maj\`, renommé à la fin) et de son `.zip.sha256`, contrôle de l'empreinte.
//! 3. **Installation** : extraction (chemins relatifs uniquement, `../` refusé), le paquet doit
//!    contenir `ComicRust-Tauri.exe`. Windows interdit d'écraser un exe en cours d'exécution mais
//!    permet de le **renommer** : chaque fichier remplacé (les exe dont `comicrust-cli.exe`, `pdfium.dll`, les `.md`,
//!    `licences\`, `python\`) devient `nom.old`, noté dans `data\maj\anciens.txt` et supprimé au
//!    lancement suivant (seuls ceux-là). Tout ou rien : une erreur en cours de copie défait tout
//!    (anciens fichiers remis en place), la version installée reste entière. Aucun fichier du paquet n'est écrit sous `data\`
//!    (réglages, thèmes, profil WebView2) ; seul le manifeste des scripts livrés
//!    (`data\scripts-livres.txt`, partagé avec la mise à jour des scripts seuls, module
//!    `scripts_maj`) y est tenu à jour.
//!
//!    Dossier `scripts\` (scripts de l'utilisateur, exemples livrés dans `scripts\exemples\`),
//!    même logique que la version egui :
//!    - un fichier livré que l'utilisateur n'a pas modifié (empreinte notée dans
//!      `data\scripts-livres.txt`) est mis à jour normalement ;
//!    - un fichier existant **modifié** (ou inconnu) n'est jamais écrasé : la nouvelle version
//!      est posée à côté, `nom.py.nouveau` (extension non découverte comme script), et comptée
//!      dans le bilan (`scriptsNouveaux`) ;
//!    - un fichier livré puis supprimé par l'utilisateur n'est pas réinstallé ;
//!    - un nouveau fichier livré est ajouté.
//! 4. **Redémarrage** : le même exe est relancé avec les mêmes arguments (`--mcp=47803`…) et
//!    `--attendre-pid <pid>` : la nouvelle instance attend (60 s au plus) la fin de l'ancienne,
//!    qui libère le profil WebView2 et le port MCP.
//!
//! Variables d'environnement (recette, tests) :
//! - `COMICRUST_SIMULER_VERSION` (ex. `0.7.0`) : version comparée aux releases ;
//! - `COMICRUST_MAJ_URL` : remplace l'adresse de l'API GitHub (faux serveur de test).
//!
//! Le noyau (versions, choix de la release, empreintes, extraction, remplacement, nettoyage,
//! arguments de relance) compile sans la fonction `app` ; la partie réseau et l'état partagé
//! ([`Maj`]) demandent `ureq` (fonction `app`, et les tests).

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Dépôt GitHub (releases egui et Tauri mêlées).
pub const REPO: &str = "imtheyoyo/ComicRust";
/// Préfixe des tags des releases de la version Tauri.
pub const PREFIXE_TAG: &str = "tauri-v";
/// Exécutable obligatoire dans le paquet.
pub const EXE_PRINCIPAL: &str = "ComicRust-Tauri.exe";
/// Version en cours (celle de `comicrust-tauri`).
pub const VERSION_ACTUELLE: &str = env!("CARGO_PKG_VERSION");
/// Option interne passée à la nouvelle instance après une mise à jour.
pub const ARG_ATTENDRE_PID: &str = "--attendre-pid";
/// Attente maximale de la fin de l'ancienne instance (sa fermeture enregistre la lecture et
/// laisse finir les scripts : elle peut dépasser quelques secondes).
pub const DELAI_ATTENTE_PID: Duration = Duration::from_secs(60);
/// Sous-dossier de `data\` : téléchargements, extraction, liste des `.old`.
pub const DOSSIER_MAJ: &str = "maj";
/// Suffixe des fichiers remplacés.
const SUFFIXE_OLD: &str = ".old";
/// `.old` créés par la mise à jour (chemins relatifs au dossier de l'application, un par
/// ligne), dans `data\maj\` : seuls ceux-là sont supprimés au lancement suivant.
const LISTE_OLD: &str = "anciens.txt";
/// Nouvelle version d'un fichier de `scripts\` modifié par l'utilisateur, posée à côté
/// (`nom.py.nouveau` : pas découvert comme script, seuls les `.py` le sont).
pub const SUFFIXE_NOUVEAU: &str = ".nouveau";
/// Dossier des scripts (protégé : voir l'en-tête du module).
const DOSSIER_SCRIPTS: &str = "scripts";
/// Fichiers de `scripts\` livrés par ComicRust (`<sha256>\t<chemin relatif>`), dans `data\`.
pub const MANIFESTE_SCRIPTS: &str = "scripts-livres.txt";
/// Fichiers de `scripts\` relevés comme « livrés » au premier lancement sans manifeste (paquet
/// décompressé à la main, ou mis à jour par une version qui ne le tenait pas) : les exemples et
/// les fichiers d'accompagnement, jamais les scripts de l'utilisateur. Clés en minuscules
/// (comparaison insensible à la casse, comme Windows).
const SCRIPTS_LIVRES: [&str; 5] = [
    "scripts/exemples/",
    "scripts/readme.md",
    "scripts/lib/lisezmoi.txt",
    "scripts/licence-library-organizer.txt",
    "scripts/manifeste.json",
];

/// Adresse de l'API (`COMICRUST_MAJ_URL` pour un faux serveur de test).
pub fn url_api() -> String {
    std::env::var("COMICRUST_MAJ_URL")
        .ok()
        .map(|u| u.trim().to_string())
        .filter(|u| !u.is_empty())
        .unwrap_or_else(|| format!("https://api.github.com/repos/{REPO}/releases?per_page=50"))
}

/// Version comparée aux releases. Pour la recette, `COMICRUST_SIMULER_VERSION` (ex. `0.7.0`)
/// fait croire à une version plus ancienne, pour essayer l'installation complète.
pub fn version_comparee() -> String {
    std::env::var("COMICRUST_SIMULER_VERSION")
        .ok()
        .filter(|v| parse_version(v).is_some())
        .unwrap_or_else(|| VERSION_ACTUELLE.to_string())
}

/// L'installation n'est possible que sous Windows, dans la version livrée (front embarqué,
/// compilation optimisée) : jamais en développement, où l'exe est celui de `target\`.
pub fn installable() -> bool {
    cfg!(windows) && cfg!(feature = "custom-protocol") && !cfg!(debug_assertions)
}

// ─────────────────────────────── Releases ───────────────────────────────

/// Release retenue (adresses complètes, gardées côté Rust).
#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub tag: String,
    pub nom: String,
    /// Notes de version (markdown brut).
    pub notes: String,
    pub url_page: String,
    /// Zip Windows x64 : adresse et taille (absent si la release n'a pas de paquet).
    pub zip: Option<(String, u64)>,
    pub sha256_url: Option<String>,
}

impl Release {
    /// Vue envoyée au front (`release` de `StatutMaj`).
    pub fn infos(&self) -> InfosRelease {
        InfosRelease {
            tag: self.tag.clone(),
            nom: self.nom.clone(),
            notes: self.notes.clone(),
            url_page: self.url_page.clone(),
            taille: self.zip.as_ref().map_or(0, |(_, t)| *t),
            a_paquet: self.zip.is_some() && self.sha256_url.is_some(),
        }
    }
}

/// Nom du paquet Windows d'une release (`ComicRust-Tauri-tauri-v0.8.0-windows-x64.zip`).
pub fn nom_paquet(tag: &str) -> String {
    format!("ComicRust-Tauri-{tag}-windows-x64.zip")
}

/// Nom du zip des symboles (PDB) publié à côté du paquet (`release-tauri.yml`), pour symboliser
/// les rapports de plantage. **Jamais** installé : la mise à jour ne choisit que l'asset dont le
/// nom est exactement [`nom_paquet`].
pub fn nom_symboles(tag: &str) -> String {
    format!("ComicRust-Tauri-{tag}-symboles-pdb.zip")
}

#[derive(Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    #[serde(default)]
    size: u64,
}

#[derive(Deserialize)]
struct GhRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    html_url: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

/// « tauri-v0.3.1 », « v0.3.1 » ou « 0.3.1 » → (0, 3, 1). Les suffixes (« -beta ») sont ignorés.
pub fn parse_version(s: &str) -> Option<(u64, u64, u64)> {
    let s = s.trim();
    let s = s.strip_prefix("tauri-").unwrap_or(s).trim_start_matches(['v', 'V']);
    let core = s.split(['-', '+']).next()?;
    let mut it = core.split('.').map(|p| p.parse::<u64>().ok());
    Some((it.next()??, it.next().flatten().unwrap_or(0), it.next().flatten().unwrap_or(0)))
}

/// Tag de release Tauri bien formé : « tauri-v » suivi de MAJ.MIN.CORR, puis éventuellement un
/// suffixe « -… » ou « +… » fait uniquement de lettres, chiffres et points (`-rc1`, `-beta.2`). Le
/// tag sert de nom de fichier et de dossier dans `data\maj\` : aucun `/`, `\` ni `..` possible.
pub fn tag_tauri_valide(tag: &str) -> bool {
    let Some(reste) = tag.strip_prefix(PREFIXE_TAG) else { return false };
    let (coeur, suffixe) = match reste.find(['-', '+']) {
        Some(i) => (&reste[..i], Some(&reste[i + 1..])),
        None => (reste, None),
    };
    let parties: Vec<&str> = coeur.split('.').collect();
    let coeur_ok = parties.len() == 3 && parties.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()));
    let suffixe_ok = suffixe
        .is_none_or(|s| !s.is_empty() && !s.contains("..") && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '.'));
    coeur_ok && suffixe_ok
}

pub fn is_newer(candidate: &str, current: &str) -> bool {
    match (parse_version(candidate), parse_version(current)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    }
}

/// Même version (tag ou numéro), pour la version ignorée par l'utilisateur.
pub fn meme_version(a: &str, b: &str) -> bool {
    match (parse_version(a), parse_version(b)) {
        (Some(x), Some(y)) => x == y,
        _ => a.trim().eq_ignore_ascii_case(b.trim()),
    }
}

/// Choisit, dans la réponse JSON de l'API GitHub, la release **Tauri** (`tauri-v*`) la plus
/// récente plus récente que `current` (brouillons ignorés, pré-releases acceptées).
pub fn pick_release(json: &str, current: &str) -> Result<Option<Release>, String> {
    let list: Vec<GhRelease> = serde_json::from_str(json).map_err(|e| format!("réponse GitHub illisible : {e}"))?;
    let best = list
        .into_iter()
        .filter(|r| !r.draft && tag_tauri_valide(&r.tag_name) && is_newer(&r.tag_name, current))
        .max_by_key(|r| {
            // À version égale, la finale (sans suffixe après « tauri-v ») l'emporte sur une rc.
            let finale = !r.tag_name.trim_start_matches(PREFIXE_TAG).contains(['-', '+']);
            (parse_version(&r.tag_name), finale)
        });
    Ok(best.map(|r| {
        let zip_name = nom_paquet(&r.tag_name);
        let zip = r.assets.iter().find(|a| a.name == zip_name).map(|a| (a.browser_download_url.clone(), a.size));
        let sha256_url =
            r.assets.iter().find(|a| a.name == format!("{zip_name}.sha256")).map(|a| a.browser_download_url.clone());
        Release {
            nom: r.name.clone().filter(|n| !n.trim().is_empty()).unwrap_or_else(|| r.tag_name.clone()),
            tag: r.tag_name,
            notes: r.body.unwrap_or_default(),
            url_page: r.html_url,
            zip,
            sha256_url,
        }
    }))
}

// ─────────────────────────────── Empreintes ───────────────────────────────

/// Empreinte attendue dans un fichier `.sha256` (« <hex>  <nom> »).
pub fn parse_sha256_file(text: &str) -> Option<String> {
    let h = text.trim_start_matches('\u{feff}').split_whitespace().next()?.to_ascii_lowercase();
    (h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit())).then_some(h)
}

/// SHA-256 d'un fichier, en hexadécimal minuscule.
pub fn sha256_of(path: &Path) -> std::io::Result<String> {
    let mut f = std::fs::File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

// ─────────────────────────────── Installation ───────────────────────────────

/// Nombre maximal d'entrées d'un paquet de mise à jour.
const EXTRACT_MAX_ENTREES: usize = 20_000;
/// Taille décompressée maximale d'un fichier du paquet (octets).
const EXTRACT_MAX_FICHIER: u64 = 1 << 30;
/// Taille décompressée maximale du paquet entier (octets).
const EXTRACT_MAX_TOTAL: u64 = 4 << 30;
/// Rapport maximal taille décompressée / taille compressée d'un fichier (au-delà d'une taille
/// minimale) : un fichier légitime (exe, DLL, scripts, images) reste très en deçà.
const EXTRACT_MAX_RATIO: u64 = 200;
/// En dessous de cette taille décompressée, le rapport n'est pas contrôlé (petits fichiers très redondants).
const EXTRACT_RATIO_A_PARTIR_DE: u64 = 4 << 20;

/// Chemin relatif sûr d'une entrée de zip, ou raison du refus. Les deux séparateurs (`/` et `\`)
/// sont admis ; refusés : chemin absolu ou UNC, lettre de lecteur ou flux alternatif (`:`),
/// composante `..`, nom vide ou octet nul, composante finissant par un point ou une espace
/// (Windows les supprime : `..␠` ou `x.` ne désigneraient pas ce qu'on croit).
fn chemin_entree_sur(nom: &str) -> Result<PathBuf, String> {
    if nom.is_empty() || nom.contains('\0') {
        return Err("nom d'entrée vide ou invalide".into());
    }
    if nom.starts_with(['/', '\\']) {
        return Err("chemin absolu".into());
    }
    if nom.contains(':') {
        return Err("lettre de lecteur ou flux alternatif".into());
    }
    let mut rel = PathBuf::new();
    for c in nom.split(['/', '\\']) {
        match c {
            "" | "." => {}
            ".." => return Err("composante « .. »".into()),
            c if c.ends_with(['.', ' ']) => return Err("composante finissant par un point ou une espace".into()),
            c => rel.push(c),
        }
    }
    if rel.as_os_str().is_empty() {
        return Err("chemin vide".into());
    }
    Ok(rel)
}

/// Extrait le zip dans `dest` (vidé d'abord). Le paquet vient du réseau : toute entrée douteuse
/// (chemin absolu ou sortant de `dest`, lien symbolique, taille ou rapport de compression
/// démesurés, trop d'entrées) fait échouer l'extraction **entière** ; `dest` est alors supprimé
/// (jamais de fichiers à moitié extraits). Les tailles annoncées par le zip ne sont pas crues :
/// la copie elle-même est plafonnée. Renvoie les fichiers extraits (relatifs à `dest`).
pub fn extract(zip_path: &Path, dest: &Path) -> Result<Vec<PathBuf>, String> {
    let mut zip = zip::ZipArchive::new(std::fs::File::open(zip_path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("zip invalide : {e}"))?;
    if zip.len() > EXTRACT_MAX_ENTREES {
        return Err(format!("paquet refusé : {} entrées (maximum {EXTRACT_MAX_ENTREES})", zip.len()));
    }
    let _ = std::fs::remove_dir_all(dest);
    let resultat = extraire_entrees(&mut zip, dest);
    if resultat.is_err() {
        let _ = std::fs::remove_dir_all(dest);
    }
    resultat
}

fn extraire_entrees(zip: &mut zip::ZipArchive<std::fs::File>, dest: &Path) -> Result<Vec<PathBuf>, String> {
    let mut files = Vec::new();
    let mut total: u64 = 0;
    for i in 0..zip.len() {
        let mut entry = zip.by_index(i).map_err(|e| format!("entrée {i} illisible : {e}"))?;
        let nom = entry.name().to_string();
        let refus = |raison: &str| format!("paquet refusé : entrée « {nom} » : {raison}");
        let rel = chemin_entree_sur(&nom).map_err(|r| refus(&r))?;
        // Lien symbolique (mode Unix S_IFLNK) : on ne les crée jamais.
        if entry.unix_mode().is_some_and(|m| m & 0o170000 == 0o120000) {
            return Err(refus("lien symbolique non admis"));
        }
        let out = dest.join(&rel);
        if entry.is_dir() {
            std::fs::create_dir_all(&out).map_err(|e| e.to_string())?;
            continue;
        }
        let (taille, compresse) = (entry.size(), entry.compressed_size());
        if taille > EXTRACT_MAX_FICHIER {
            return Err(refus("fichier décompressé trop volumineux"));
        }
        if taille >= EXTRACT_RATIO_A_PARTIR_DE && taille / compresse.max(1) > EXTRACT_MAX_RATIO {
            return Err(refus("rapport de compression suspect"));
        }
        if let Some(p) = out.parent() {
            std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
        }
        let mut f = std::fs::File::create(&out).map_err(|e| format!("{} : {e}", out.display()))?;
        // Plafond réel de la copie, quelle que soit la taille annoncée : un octet de plus que
        // la limite suffit à le constater.
        let reste = EXTRACT_MAX_TOTAL - total;
        let limite = EXTRACT_MAX_FICHIER.min(reste);
        let ecrit = std::io::copy(&mut (&mut entry).take(limite + 1), &mut f).map_err(|e| e.to_string())?;
        if ecrit > limite {
            return Err(refus(if limite == reste {
                "taille totale du paquet démesurée"
            } else {
                "fichier décompressé trop volumineux"
            }));
        }
        total += ecrit;
        files.push(rel);
    }
    Ok(files)
}

/// Vrai si le paquet extrait contient l'exe principal à sa racine.
pub fn contient_exe_principal(files: &[PathBuf]) -> bool {
    files.iter().any(|f| f.components().count() == 1 && f.to_string_lossy().eq_ignore_ascii_case(EXE_PRINCIPAL))
}

/// Bilan d'une installation (`bilan` de `StatutMaj`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bilan {
    /// Fichiers installés (remplacés ou nouveaux).
    pub remplaces: usize,
    /// Anciens fichiers renommés en `.old`, supprimés au prochain démarrage.
    pub restes_old: usize,
    /// Scripts modifiés par l'utilisateur gardés : nombre de `.nouveau` posés à côté.
    pub scripts_nouveaux: usize,
    /// Chemins (relatifs, séparateur `/`) des `.nouveau` posés, dans l'ordre du paquet.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub chemins_nouveaux: Vec<String>,
    /// Scripts livrés supprimés par l'utilisateur, non réinstallés (chemins relatifs, `/`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub scripts_non_reinstalles: Vec<String>,
}

fn dans_dossier(rel: &Path, dir: &str) -> bool {
    rel.components().next().is_some_and(|c| c.as_os_str().eq_ignore_ascii_case(dir))
}

// ─────────────────────────── Scripts livrés (manifeste) ───────────────────────────

/// Chemin relatif → texte avec `/` (tel qu'écrit dans le manifeste et le bilan).
pub(crate) fn texte_rel(rel: &Path) -> String {
    rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/")
}

/// Chemin relatif → clé de comparaison (`/`, minuscules : Windows ignore la casse).
pub(crate) fn cle_rel(rel: &Path) -> String {
    texte_rel(rel).to_lowercase()
}

/// Manifeste des scripts livrés : clé → (empreinte, chemin relatif tel qu'écrit).
pub(crate) type Manifeste = std::collections::BTreeMap<String, (String, String)>;

fn chemin_manifeste(app_dir: &Path) -> PathBuf {
    app_dir.join("data").join(MANIFESTE_SCRIPTS)
}

pub(crate) fn lire_manifeste(app_dir: &Path) -> Option<Manifeste> {
    let texte = std::fs::read_to_string(chemin_manifeste(app_dir)).ok()?;
    let mut m = Manifeste::new();
    for ligne in texte.lines() {
        if let Some((h, rel)) = ligne.split_once('\t') {
            m.insert(cle_rel(Path::new(rel)), (h.to_string(), rel.to_string()));
        }
    }
    Some(m)
}

pub(crate) fn ecrire_manifeste(app_dir: &Path, m: &Manifeste) -> Result<(), String> {
    let path = chemin_manifeste(app_dir);
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    let texte: String = m.values().map(|(h, rel)| format!("{h}\t{rel}\n")).collect();
    std::fs::write(&path, texte).map_err(|e| format!("{} : {e}", path.display()))
}

fn lister_fichiers(dir: &Path, out: &mut Vec<PathBuf>, profondeur: usize) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        match e.file_type() {
            Ok(t) if t.is_dir() && profondeur > 0 => lister_fichiers(&e.path(), out, profondeur - 1),
            Ok(t) if t.is_file() => out.push(e.path()),
            _ => {}
        }
    }
}

/// Premier lancement sans manifeste des scripts livrés : relève les fichiers livrés présents
/// (voir [`SCRIPTS_LIVRES`]) comme non modifiés et écrit `data\scripts-livres.txt`. Sans effet
/// si le manifeste existe déjà. Appelé au démarrage (après [`cleanup`]) et avant toute
/// installation.
///
/// Si le zip contenait le manifeste du lot de scripts (`scripts\manifeste.json`, depuis la 1.0.6),
/// seuls les fichiers dont l'empreinte correspond à ce manifeste (et le manifeste lui-même) sont
/// relevés comme livrés : un exemple déjà modifié n'est jamais pris pour un fichier d'origine.
pub fn assurer_manifeste_scripts(app_dir: &Path) {
    if chemin_manifeste(app_dir).exists() {
        return;
    }
    if let Some(m) = crate::scripts_maj::releve_depuis_manifeste_local(app_dir) {
        let _ = ecrire_manifeste(app_dir, &m);
        return;
    }
    let mut fichiers = Vec::new();
    lister_fichiers(&app_dir.join(DOSSIER_SCRIPTS), &mut fichiers, 8);
    let mut m = Manifeste::new();
    for f in fichiers {
        let Ok(rel) = f.strip_prefix(app_dir) else { continue };
        let cle = cle_rel(rel);
        let livre = SCRIPTS_LIVRES.iter().any(|d| if d.ends_with('/') { cle.starts_with(d) } else { cle == *d });
        let a_nous = cle.ends_with(SUFFIXE_NOUVEAU) || cle.ends_with(SUFFIXE_OLD) || cle.contains("/__pycache__/");
        if livre && !a_nous {
            if let Ok(h) = sha256_of(&f) {
                m.insert(cle, (h, texte_rel(rel)));
            }
        }
    }
    let _ = ecrire_manifeste(app_dir, &m);
}

/// `x.old`, ou `x.1.old`, `x.2.old`… : jamais un fichier existant (qui peut être à
/// l'utilisateur, ou une ancienne copie encore verrouillée).
fn free_old_name(dst: &Path) -> PathBuf {
    let base = dst.display().to_string();
    let first = PathBuf::from(format!("{base}{SUFFIXE_OLD}"));
    if !first.exists() {
        return first;
    }
    (1..).map(|i| PathBuf::from(format!("{base}.{i}{SUFFIXE_OLD}"))).find(|p| !p.exists()).expect("nom libre")
}

/// Ce qu'une installation a changé dans `app_dir`, pour pouvoir tout défaire.
enum Changement {
    /// `dst` remplacé : l'ancien fichier est en `old`.
    Remplace { dst: PathBuf, old: PathBuf },
    /// `dst` créé (n'existait pas).
    Cree(PathBuf),
    /// `.nouveau` posé à côté d'un script modifié par l'utilisateur.
    ACote(PathBuf),
}

/// Défait les changements, du dernier au premier : fichiers créés supprimés, anciens fichiers remis
/// à leur place. Renvoie les `.old` qui n'ont pas pu être remis (ils ne sont **jamais** listés pour
/// suppression : c'est la seule copie de l'ancien fichier).
fn defaire(changements: Vec<Changement>) -> Vec<PathBuf> {
    let mut restes = Vec::new();
    for c in changements.into_iter().rev() {
        match c {
            Changement::Remplace { dst, old } => {
                let _ = std::fs::remove_file(&dst);
                if std::fs::rename(&old, &dst).is_err() {
                    restes.push(old);
                }
            }
            Changement::Cree(p) | Changement::ACote(p) => {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    restes
}

/// Copie les fichiers extraits dans `app_dir`, en renommant d'abord ceux qui existent
/// (`x.exe` → `x.exe.old`). Aucun fichier du paquet n'est écrit sous `data\` (seul le manifeste
/// `data\scripts-livres.txt` est mis à jour) ; `scripts\` est protégé (voir l'en-tête du module).
///
/// **Tout ou rien** : à la première erreur (fichier verrouillé, disque plein…), tous les
/// changements déjà faits sont défaits dans l'ordre inverse (anciens fichiers remis, nouveaux
/// supprimés) et le manifeste n'est pas modifié : jamais de mélange ancienne / nouvelle version.
/// Les `.old` ne sont notés dans `data\maj\anciens.txt` (supprimés au lancement suivant)
/// qu'après une installation complète.
pub fn apply(extracted: &Path, files: &[PathBuf], app_dir: &Path) -> Result<Bilan, String> {
    let mut bilan = Bilan::default();
    assurer_manifeste_scripts(app_dir);
    let mut manifeste = lire_manifeste(app_dir).unwrap_or_default();
    let mut changements: Vec<Changement> = Vec::new();
    let result = (|| -> Result<(), String> {
        for rel in files {
            if dans_dossier(rel, "data") {
                continue;
            }
            let src = extracted.join(rel);
            let dst = app_dir.join(rel);
            if let Some(p) = dst.parent() {
                std::fs::create_dir_all(p).map_err(|e| format!("{} : {e}", p.display()))?;
            }
            let cle = cle_rel(rel);
            let nouvelle_empreinte = if dans_dossier(rel, DOSSIER_SCRIPTS) {
                Some(sha256_of(&src).map_err(|e| format!("impossible de lire {} : {e}", rel.display()))?)
            } else {
                None
            };
            if let Some(nouvelle) = &nouvelle_empreinte {
                if dst.exists() {
                    let actuelle =
                        sha256_of(&dst).map_err(|e| format!("impossible de lire {} : {e}", rel.display()))?;
                    if &actuelle == nouvelle {
                        // Déjà identique : rien à copier, le fichier est (re)noté comme livré.
                        manifeste.insert(cle, (actuelle, texte_rel(rel)));
                        bilan.remplaces += 1;
                        continue;
                    }
                    if !manifeste.get(&cle).is_some_and(|(h, _)| *h == actuelle) {
                        // Modifié par l'utilisateur (ou fichier inconnu) : gardé, nouvelle version
                        // posée à côté (écrase un `.nouveau` d'une mise à jour précédente).
                        let a_cote = PathBuf::from(format!("{}{SUFFIXE_NOUVEAU}", dst.display()));
                        std::fs::copy(&src, &a_cote)
                            .map_err(|e| format!("impossible d'écrire {}{SUFFIXE_NOUVEAU} : {e}", rel.display()))?;
                        changements.push(Changement::ACote(a_cote));
                        bilan.scripts_nouveaux += 1;
                        bilan.chemins_nouveaux.push(format!("{}{SUFFIXE_NOUVEAU}", texte_rel(rel)));
                        continue;
                    }
                } else if manifeste.contains_key(&cle) {
                    // Livré par une version précédente puis supprimé par l'utilisateur.
                    bilan.scripts_non_reinstalles.push(texte_rel(rel));
                    continue;
                }
            }
            if dst.exists() {
                let old = free_old_name(&dst);
                std::fs::rename(&dst, &old).map_err(|e| {
                    format!(
                        "impossible de remplacer {} : le fichier est peut-être utilisé par un autre programme \
                         (antivirus, autre instance de ComicRust…). Fermez-le puis réessayez. Détail : {e}",
                        rel.display()
                    )
                })?;
                changements.push(Changement::Remplace { dst: dst.clone(), old });
            } else {
                changements.push(Changement::Cree(dst.clone()));
            }
            std::fs::copy(&src, &dst)
                .map_err(|e| format!("impossible d'écrire {} (dossier en lecture seule ?) : {e}", rel.display()))?;
            if let Some(h) = nouvelle_empreinte {
                manifeste.insert(cle, (h, texte_rel(rel)));
            }
            bilan.remplaces += 1;
        }
        Ok(())
    })();
    match result {
        Ok(()) => {
            let olds: Vec<PathBuf> = changements
                .iter()
                .filter_map(|c| match c {
                    Changement::Remplace { old, .. } => {
                        Some(old.strip_prefix(app_dir).map(Path::to_path_buf).unwrap_or_else(|_| old.clone()))
                    }
                    _ => None,
                })
                .collect();
            let _ = ecrire_manifeste(app_dir, &manifeste);
            record_olds(app_dir, &olds);
            bilan.restes_old = olds.len();
            Ok(bilan)
        }
        Err(e) => {
            let restes = defaire(changements);
            if restes.is_empty() {
                Err(format!("{e}. Mise à jour annulée : la version en place n'a pas été modifiée."))
            } else {
                let noms: Vec<String> = restes.iter().map(|p| p.display().to_string()).collect();
                Err(format!(
                    "{e}. Mise à jour annulée, mais certains anciens fichiers n'ont pas pu être remis en place \
                     (renommer à la main sans « .old ») : {}",
                    noms.join(", ")
                ))
            }
        }
    }
}

fn old_list_path(app_dir: &Path) -> PathBuf {
    app_dir.join("data").join(DOSSIER_MAJ).join(LISTE_OLD)
}

/// Ajoute des `.old` (relatifs à `app_dir`) à la liste de ceux à supprimer.
fn record_olds(app_dir: &Path, olds: &[PathBuf]) {
    if olds.is_empty() {
        return;
    }
    let path = old_list_path(app_dir);
    if let Some(p) = path.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    let mut text = std::fs::read_to_string(&path).unwrap_or_default();
    for o in olds {
        text.push_str(&o.to_string_lossy());
        text.push('\n');
    }
    let _ = std::fs::write(&path, text);
}

/// Nettoyage au démarrage (avant la création de la fenêtre) : supprime les `.old` listés
/// dans `data\maj\anciens.txt` (ceux encore verrouillés restent listés pour le lancement
/// suivant) et les téléchargements. Jamais un `.old` de l'utilisateur ; sans liste, seuls
/// les restes de téléchargement (`data\maj\`) sont supprimés.
pub fn cleanup(app_dir: &Path) {
    let list = old_list_path(app_dir);
    let mut left: Vec<PathBuf> = Vec::new();
    if let Ok(text) = std::fs::read_to_string(&list) {
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let rel = PathBuf::from(line);
            // Uniquement des `.old` relatifs, sans remontée ni `data\` (liste écrite par nous).
            let safe = rel.is_relative()
                && rel.components().all(|c| matches!(c, std::path::Component::Normal(_)))
                && !dans_dossier(&rel, "data")
                && line.ends_with(SUFFIXE_OLD);
            if !safe {
                continue;
            }
            let p = app_dir.join(&rel);
            if p.exists() && std::fs::remove_file(&p).is_err() {
                left.push(rel);
            }
        }
    }
    let _ = std::fs::remove_dir_all(app_dir.join("data").join(DOSSIER_MAJ));
    record_olds(app_dir, &left);
}

// ─────────────────────────────── Relance ───────────────────────────────

/// Retire `--attendre-pid <pid>` (ou `--attendre-pid=<pid>`) des arguments ; renvoie le pid
/// trouvé (le dernier) et les autres arguments, dans leur ordre.
pub fn retirer_attendre_pid(args: impl IntoIterator<Item = String>) -> (Option<u32>, Vec<String>) {
    let mut pid = None;
    let mut reste = Vec::new();
    let mut it = args.into_iter();
    while let Some(a) = it.next() {
        if a == ARG_ATTENDRE_PID {
            if let Some(v) = it.next() {
                pid = v.trim().parse().ok().or(pid);
            }
        } else if let Some(v) = a.strip_prefix(&format!("{ARG_ATTENDRE_PID}=")) {
            pid = v.trim().parse().ok().or(pid);
        } else {
            reste.push(a);
        }
    }
    (pid, reste)
}

/// Arguments de la nouvelle instance : ceux de l'instance en cours (sans un ancien
/// `--attendre-pid`), puis `--attendre-pid <pid>`.
pub fn arguments_relance(args: impl IntoIterator<Item = String>, pid: u32) -> Vec<String> {
    let (_, mut reste) = retirer_attendre_pid(args);
    reste.push(ARG_ATTENDRE_PID.to_string());
    reste.push(pid.to_string());
    reste
}

/// Exe à relancer : `exe`, sans un `.old` final (après le renommage, certains systèmes
/// rendent le nouveau nom de l'exe en cours).
pub fn exe_a_relancer(exe: &Path) -> PathBuf {
    let s = exe.display().to_string();
    match s.strip_suffix(SUFFIXE_OLD) {
        Some(base) if !base.is_empty() => PathBuf::from(base),
        _ => exe.to_path_buf(),
    }
}

/// Relance `exe` avec les arguments `args` (sans le nom du programme) et `--attendre-pid`.
pub fn relancer(exe: &Path, args: impl IntoIterator<Item = String>) -> Result<(), String> {
    std::process::Command::new(exe_a_relancer(exe))
        .args(arguments_relance(args, std::process::id()))
        .spawn()
        .map(drop)
        .map_err(|e| format!("impossible de relancer ComicRust : {e}"))
}

/// À appeler tout au début : si la ligne de commande contient `--attendre-pid <pid>`, attend
/// (au plus [`DELAI_ATTENTE_PID`]) la fin de ce processus. Renvoie `false` seulement si l'ancienne
/// instance tourne encore après le délai (l'application ne doit alors pas se considérer comme une
/// « deuxième instance » à renvoyer vers elle : elle est en train de se fermer).
pub fn traiter_attendre_pid() -> bool {
    let (pid, _) = retirer_attendre_pid(std::env::args().skip(1));
    match pid.filter(|p| *p != std::process::id()) {
        Some(pid) => attendre_fin_processus(pid, DELAI_ATTENTE_PID),
        None => true,
    }
}

/// Attend la fin du processus `pid` (au plus `delai`) ; vrai s'il est terminé (ou inconnu).
pub fn attendre_fin_processus(pid: u32, delai: Duration) -> bool {
    imp_attente::attendre(pid, delai)
}

#[cfg(all(windows, feature = "app"))]
mod imp_attente {
    use std::time::Duration;
    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
    use windows_sys::Win32::System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE};

    pub fn attendre(pid: u32, delai: Duration) -> bool {
        // SAFETY : appels Win32 sur un handle ouvert ici et refermé avant de sortir.
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                // Processus déjà terminé (ou inaccessible) : rien à attendre.
                return true;
            }
            let ms = u32::try_from(delai.as_millis()).unwrap_or(u32::MAX);
            let r = WaitForSingleObject(h, ms);
            CloseHandle(h);
            r != WAIT_TIMEOUT
        }
    }
}

#[cfg(not(all(windows, feature = "app")))]
mod imp_attente {
    use std::time::{Duration, Instant};

    /// Hors Windows : sondage de `/proc/<pid>` (Linux) ; ailleurs, rien à attendre.
    pub fn attendre(pid: u32, delai: Duration) -> bool {
        let actif = || cfg!(target_os = "linux") && std::path::Path::new(&format!("/proc/{pid}")).exists();
        let debut = Instant::now();
        while actif() {
            if debut.elapsed() >= delai {
                return false;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        true
    }
}

// ─────────────────────────────── Pages des releases ───────────────────────────────

/// Seules adresses que `maj_ouvrir_page` accepte (page de release, liens des notes de version).
pub const PREFIXE_PAGE_AUTORISEE: &str = "https://github.com/imtheyoyo/ComicRust/";

/// Vérifie qu'une adresse peut être ouverte dans le navigateur : `https://github.com/imtheyoyo/ComicRust/…`
/// uniquement (préfixe exact, sensible à la casse), sans espace, caractère de contrôle ni caractère
/// interprétable par un interpréteur de commandes. Renvoie l'adresse nettoyée (espaces de bord retirés).
pub fn verifier_url_page(url: &str) -> Result<String, String> {
    let url = url.trim();
    let refus = || format!("adresse refusée : seules les pages {PREFIXE_PAGE_AUTORISEE}… peuvent être ouvertes");
    if !url.starts_with(PREFIXE_PAGE_AUTORISEE) || url.len() > 2048 {
        return Err(refus());
    }
    let interdit = |c: char| {
        c.is_whitespace()
            || c.is_control()
            || matches!(c, '"' | '\'' | '<' | '>' | '\\' | '^' | '`' | '|' | '{' | '}' | ',')
    };
    if url.chars().any(interdit) {
        return Err(refus());
    }
    Ok(url.to_string())
}

/// Ouvre une page autorisée (voir [`verifier_url_page`]) dans le navigateur par défaut. Sous
/// Windows, l'adresse est passée telle quelle à `explorer.exe` (aucun interpréteur de commandes,
/// donc rien à échapper) ; ailleurs, `xdg-open`.
pub fn ouvrir_page(url: &str) -> Result<(), String> {
    let url = verifier_url_page(url)?;
    let programme = if cfg!(windows) { "explorer" } else { "xdg-open" };
    std::process::Command::new(programme)
        .arg(&url)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(drop)
        .map_err(|e| format!("impossible d'ouvrir le navigateur : {e}"))
}

// ─────────────────────────────── Réglages et contrat IPC ───────────────────────────────

/// Changement demandé par `maj_regler` : champ absent = inchangé ; `versionIgnoree: null`
/// efface la version ignorée.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DemandeReglage {
    pub verifier_au_demarrage: Option<bool>,
    pub version_ignoree: Option<Option<String>>,
}

/// Lit les arguments de `maj_regler` depuis le JSON de l'appel (pour distinguer un champ
/// absent d'un `null`, ce que la désérialisation des arguments Tauri ne permet pas).
pub fn analyser_demande_reglage(v: &Value) -> Result<DemandeReglage, String> {
    let mut d = DemandeReglage::default();
    match v.get("verifierAuDemarrage") {
        None | Some(Value::Null) => {}
        Some(Value::Bool(b)) => d.verifier_au_demarrage = Some(*b),
        Some(_) => return Err("verifierAuDemarrage : booléen attendu".into()),
    }
    match v.get("versionIgnoree") {
        None => {}
        Some(Value::Null) => d.version_ignoree = Some(None),
        Some(Value::String(s)) if s.trim().is_empty() => d.version_ignoree = Some(None),
        Some(Value::String(s)) if s.len() <= 100 => d.version_ignoree = Some(Some(s.trim().to_string())),
        Some(_) => return Err("versionIgnoree : texte (tag de version) ou null attendu".into()),
    }
    Ok(d)
}

/// Statut de la mise à jour (`StatutMaj.etat`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum EtatStatut {
    #[default]
    Inactif,
    Verification,
    AJour,
    Disponible,
    Installation,
    Installee,
    Echec,
}

/// Release vue par le front.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InfosRelease {
    pub tag: String,
    pub nom: String,
    pub notes: String,
    pub url_page: String,
    /// Taille du zip en octets (0 sans paquet).
    pub taille: u64,
    /// Zip Windows et son `.sha256` présents : installation possible.
    pub a_paquet: bool,
}

/// `StatutMaj` du contrat (événement `maj://statut`, champ `statut` de `EtatMaj`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StatutMaj {
    pub etat: EtatStatut,
    pub manuel: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub release: Option<InfosRelease>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub erreur: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bilan: Option<Bilan>,
}

impl StatutMaj {
    /// Statut sans release, erreur ni bilan.
    pub fn simple(etat: EtatStatut, manuel: bool) -> Self {
        Self { etat, manuel, ..Default::default() }
    }
}

/// `EtatMaj` du contrat (réponse de `maj_etat` et `maj_regler`).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EtatMaj {
    pub version: String,
    pub version_comparee: String,
    pub verifier_au_demarrage: bool,
    pub version_ignoree: Option<String>,
    pub statut: StatutMaj,
    pub installable: bool,
}

/// Événements envoyés au front.
#[derive(Debug, Clone, PartialEq)]
pub enum EvenementMaj {
    Statut(StatutMaj),
    Progression {
        recu: u64,
        total: u64,
    },
    /// Fermeture demandée pendant l'installation : refusée pour l'instant, ComicRust se fermera
    /// à la fin de l'installation (`maj://fermeture-differee`).
    FermetureDifferee,
}

/// Réponse de `Maj::demander_fermeture` (fermeture de la fenêtre ou de l'application).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DemandeFermeture {
    /// Aucune installation en cours : la fermeture se fait normalement.
    Libre,
    /// Installation en cours : la fermeture est **empêchée** (une copie interrompue laisserait
    /// une installation incomplète) et l'application doit se fermer à la fin de l'installation,
    /// réussie ou non. `premiere` : première demande, celle qui lance l'attente de la fin
    /// (`Maj::attendre_fin_installation` puis fermeture) ; les suivantes n'en relancent pas.
    Differee { premiere: bool },
}

impl EvenementMaj {
    /// Nom de l'événement Tauri et sa charge JSON.
    pub fn pour_le_front(&self) -> (&'static str, Value) {
        match self {
            EvenementMaj::Statut(s) => ("maj://statut", serde_json::json!(s)),
            EvenementMaj::Progression { recu, total } => {
                ("maj://progression", serde_json::json!({ "recu": recu, "total": total }))
            }
            EvenementMaj::FermetureDifferee => ("maj://fermeture-differee", Value::Null),
        }
    }
}

// ─────────────────────────────── Réseau (fonction `app`, tests) ───────────────────────────────

#[cfg(any(test, feature = "reseau"))]
pub use reseau::*;

#[cfg(any(test, feature = "reseau"))]
mod reseau {
    use super::*;
    use crate::reglages;
    use std::io::Write;
    use std::sync::{Arc, Condvar, Mutex, MutexGuard};
    use std::time::Instant;

    /// Intervalle minimal entre deux événements de progression (≤ 10 par seconde).
    const INTERVALLE_PROGRESSION: Duration = Duration::from_millis(100);

    /// Délais des petites requêtes (API, `.sha256`) : appel complet.
    const DELAI_REQUETE: Duration = Duration::from_secs(60);
    /// Délais de connexion et d'attente des en-têtes (tous les appels).
    const DELAI_CONNEXION: Duration = Duration::from_secs(30);
    const DELAI_EN_TETES: Duration = Duration::from_secs(60);
    /// Réception du paquet : ureq n'offre pas de délai « par bloc » (`recv_body` est un total).
    /// Le total est donc calculé d'après la taille annoncée, pour un débit plancher de 20 Ko/s
    /// (10 minutes au moins) : une connexion lente aboutit, une connexion morte finit par échouer.
    const DEBIT_PLANCHER: u64 = 20 * 1024;
    const DELAI_CORPS_MIN: Duration = Duration::from_secs(600);

    /// Délai total de réception d'un paquet de `taille` octets (voir [`DEBIT_PLANCHER`]).
    pub fn delai_corps(taille: u64) -> Duration {
        Duration::from_secs(taille / DEBIT_PLANCHER).max(DELAI_CORPS_MIN)
    }

    fn est_local(url: &str) -> bool {
        let reste = url.split_once("://").map_or(url, |(_, r)| r);
        let hote = reste.split(['/', '?']).next().unwrap_or("");
        let hote = hote.rsplit_once(':').map_or(hote, |(h, _)| h);
        matches!(hote, "127.0.0.1" | "localhost" | "[::1]")
    }

    /// `delai_corps` : `None` pour une petite requête (délai global [`DELAI_REQUETE`]), sinon délai
    /// total de réception du corps (paquet).
    fn agent(url: &str, delai_corps: Option<Duration>) -> ureq::Agent {
        let mut cfg = ureq::Agent::config_builder()
            .timeout_connect(Some(DELAI_CONNEXION))
            .timeout_recv_response(Some(DELAI_EN_TETES))
            .user_agent(concat!("ComicRust-Tauri/", env!("CARGO_PKG_VERSION")))
            // Certificats du système (magasin Windows) : fonctionne derrière un antivirus
            // ou un proxy d'entreprise qui inspecte le HTTPS.
            .tls_config(ureq::tls::TlsConfig::builder().root_certs(ureq::tls::RootCerts::PlatformVerifier).build())
            // Redirections suivies à la main (voir `get`).
            .max_redirects(0);
        cfg = match delai_corps {
            None => cfg.timeout_global(Some(DELAI_REQUETE)),
            Some(d) => cfg.timeout_recv_body(Some(d)),
        };
        if est_local(url) {
            // Faux serveur de test sur la machine : jamais par un proxy.
            cfg = cfg.proxy(None);
        }
        cfg.build().into()
    }

    /// Adresse absolue d'une redirection (`Location` relative acceptée).
    fn suivre(base: &str, location: &str) -> String {
        if location.contains("://") {
            return location.to_string();
        }
        let (schema, reste) = base.split_once("://").unwrap_or(("https", base));
        let hote = reste.split('/').next().unwrap_or("");
        if location.starts_with('/') {
            format!("{schema}://{hote}{location}")
        } else {
            let dossier = base.rsplit_once('/').map_or(base, |(d, _)| d);
            format!("{dossier}/{location}")
        }
    }

    /// Redirection acceptée : toujours vers `https://`, sauf entre deux adresses de la machine
    /// (faux serveur des tests). Jamais de repli en HTTP clair vers un hôte distant.
    pub fn redirection_permise(depuis: &str, vers: &str) -> bool {
        let https = vers.get(..8).is_some_and(|d| d.eq_ignore_ascii_case("https://"));
        https || (est_local(depuis) && est_local(vers))
    }

    /// GET qui suit les redirections sans lire le corps des réponses 302 : GitHub renvoie
    /// ses fichiers de release par une 302 vers release-assets.githubusercontent.com, et
    /// certains proxys tronquent ce corps vide, ce qui fait échouer la lecture.
    fn get(url: &str, delai_corps: Option<Duration>) -> Result<ureq::http::Response<ureq::Body>, String> {
        get_detaille(url, delai_corps).map_err(|e| e.to_string())
    }

    /// Cause d'un échec de téléchargement, pour un message adapté (mise à jour des scripts).
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ErreurReseau {
        /// Le serveur a répondu un code HTTP d'erreur (404, 500…).
        Statut(u16),
        /// Serveur injoignable : DNS, connexion refusée, délai dépassé, coupure, TLS… (détail technique).
        Injoignable(String),
        /// Réponse plus longue que la taille attendue (`max` octets) : refusée.
        TropGros(u64),
        /// Autre refus (redirection non HTTPS, trop de redirections…).
        Autre(String),
    }

    impl std::fmt::Display for ErreurReseau {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            match self {
                ErreurReseau::Statut(code) => write!(f, "http status: {code}"),
                ErreurReseau::Injoignable(d) | ErreurReseau::Autre(d) => f.write_str(d),
                ErreurReseau::TropGros(max) => write!(f, "fichier plus gros que prévu (plus de {max} octets) : refusé"),
            }
        }
    }

    impl From<ureq::Error> for ErreurReseau {
        fn from(e: ureq::Error) -> Self {
            match e {
                ureq::Error::StatusCode(code) => ErreurReseau::Statut(code),
                ureq::Error::RedirectFailed
                | ureq::Error::TooManyRedirects
                | ureq::Error::RequireHttpsOnly(_)
                | ureq::Error::BadUri(_) => ErreurReseau::Autre(e.to_string()),
                // DNS, connexion, délais, coupure, TLS, proxy : le réseau ne permet pas d'atteindre le serveur.
                autre => ErreurReseau::Injoignable(autre.to_string()),
            }
        }
    }

    /// Comme `get`, avec la cause de l'échec.
    fn get_detaille(
        url: &str,
        delai_corps: Option<Duration>,
    ) -> Result<ureq::http::Response<ureq::Body>, ErreurReseau> {
        let mut url = url.to_string();
        for _ in 0..6 {
            let resp = agent(&url, delai_corps).get(&url).call()?;
            if !resp.status().is_redirection() {
                return Ok(resp);
            }
            let location = resp
                .headers()
                .get("location")
                .and_then(|v| v.to_str().ok())
                .ok_or_else(|| ErreurReseau::Autre("redirection sans adresse".into()))?;
            let suivante = suivre(&url, location);
            if !redirection_permise(&url, &suivante) {
                return Err(ErreurReseau::Autre(format!("redirection refusée (HTTPS obligatoire) : {suivante}")));
            }
            url = suivante;
        }
        Err(ErreurReseau::Autre("trop de redirections".into()))
    }

    /// Télécharge un petit fichier (scripts, manifeste) en mémoire : `max` octets au plus (au-delà,
    /// refus), redirections HTTPS seulement (voir [`redirection_permise`]). `delai_corps` : comme
    /// pour `get` (`None` : délai global d'une petite requête).
    pub fn telecharger_octets(url: &str, max: u64, delai_corps: Option<Duration>) -> Result<Vec<u8>, ErreurReseau> {
        let resp = get_detaille(url, delai_corps)?;
        let mut octets = Vec::new();
        resp.into_body()
            .into_reader()
            .take(max.saturating_add(1))
            .read_to_end(&mut octets)
            .map_err(|e| ErreurReseau::Injoignable(format!("téléchargement interrompu : {e}")))?;
        if octets.len() as u64 > max {
            return Err(ErreurReseau::TropGros(max));
        }
        Ok(octets)
    }

    fn lire_texte(url: &str) -> Result<String, String> {
        get(url, None)?.into_body().read_to_string().map_err(|e| e.to_string())
    }

    /// Interroge l'API (`url_api`) et choisit la release Tauri plus récente que `current`.
    pub fn chercher(url_api: &str, current: &str) -> Result<Option<Release>, String> {
        let json = lire_texte(url_api).map_err(|e| format!("GitHub injoignable : {e}"))?;
        pick_release(&json, current)
    }

    /// Télécharge `url` dans `dest` (via `dest.part`, renommé à la fin) ; `progression`
    /// reçoit le total d'octets reçus après chaque bloc.
    fn download(url: &str, taille: u64, dest: &Path, progression: &mut dyn FnMut(u64)) -> Result<(), String> {
        let resp = get(url, Some(delai_corps(taille))).map_err(|e| format!("téléchargement impossible : {e}"))?;
        let mut reader = resp.into_body().into_reader();
        let tmp = dest.with_extension("part");
        let mut out = std::fs::File::create(&tmp).map_err(|e| format!("{} : {e}", tmp.display()))?;
        let mut buf = vec![0u8; 1 << 16];
        let mut recu = 0u64;
        loop {
            let n = reader.read(&mut buf).map_err(|e| format!("téléchargement interrompu : {e}"))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
            recu += n as u64;
            progression(recu);
        }
        drop(out);
        std::fs::rename(&tmp, dest).map_err(|e| e.to_string())
    }

    /// Télécharge, vérifie et installe une release dans `app_dir` (travail dans `work`,
    /// normalement `data\maj`). `progression` reçoit les octets reçus du zip.
    pub fn installer_release(
        release: &Release,
        app_dir: &Path,
        work: &Path,
        progression: &mut dyn FnMut(u64),
    ) -> Result<Bilan, String> {
        let (zip_url, taille) = release.zip.as_ref().ok_or("cette version n'a pas de paquet Windows")?;
        let sha_url = release.sha256_url.as_ref().ok_or("empreinte SHA-256 absente de la release")?;
        std::fs::create_dir_all(work).map_err(|e| format!("{} : {e}", work.display()))?;
        let expected = lire_texte(sha_url)
            .map_err(|e| format!("empreinte introuvable : {e}"))
            .and_then(|t| parse_sha256_file(&t).ok_or_else(|| "empreinte SHA-256 illisible".to_string()))?;
        let zip_path = work.join(format!("ComicRust-Tauri-{}.zip", release.tag));
        download(zip_url, *taille, &zip_path, progression)?;
        let actual = sha256_of(&zip_path).map_err(|e| e.to_string())?;
        if actual != expected {
            let _ = std::fs::remove_file(&zip_path);
            return Err(
                "le fichier téléchargé est corrompu (empreinte SHA-256 différente) : rien n'a été modifié".into()
            );
        }
        let extracted = work.join(&release.tag);
        let nettoyer = || {
            let _ = std::fs::remove_file(&zip_path);
            let _ = std::fs::remove_dir_all(&extracted);
        };
        let files = match extract(&zip_path, &extracted) {
            Ok(f) => f,
            Err(e) => {
                nettoyer();
                return Err(format!("{e} : rien n'a été modifié"));
            }
        };
        if !contient_exe_principal(&files) {
            nettoyer();
            return Err(format!("paquet inattendu ({EXE_PRINCIPAL} absent) : rien n'a été modifié"));
        }
        let res = apply(&extracted, &files, app_dir);
        // Le zip et sa copie extraite ne servent plus (la liste des `.old`, dans le même
        // dossier, sert au lancement suivant).
        nettoyer();
        res
    }

    // ─────────────────────────── État partagé (commandes IPC) ───────────────────────────

    /// Sortie des événements (vers `AppHandle::emit` dans l'application).
    pub type SortieMaj = Arc<dyn Fn(EvenementMaj) + Send + Sync>;

    struct Interne {
        statut: StatutMaj,
        /// Release de la dernière vérification (adresses complètes).
        release: Option<Release>,
        /// Fermeture demandée pendant l'installation (l'application se fermera à sa fin).
        fermeture_demandee: bool,
    }

    /// État de la mise à jour, partagé par les commandes IPC (géré par Tauri).
    #[derive(Clone)]
    pub struct Maj {
        interne: Arc<Mutex<Interne>>,
        /// Réveille `attendre_fin_installation` à chaque changement de statut.
        changement: Arc<Condvar>,
        data: PathBuf,
        app_dir: PathBuf,
        url_api: String,
        version_comparee: String,
        installable: bool,
        /// Exe lancé (relevé avant toute installation, qui le renomme en `.old`).
        exe: Option<PathBuf>,
        sortie: SortieMaj,
    }

    impl Maj {
        /// `data` : dossier `data\` ; `app_dir` : dossier de l'exe ; `installable` : voir
        /// [`installable`](super::installable).
        pub fn nouveau(data: PathBuf, app_dir: PathBuf, installable: bool, sortie: SortieMaj) -> Self {
            Self {
                interne: Arc::new(Mutex::new(Interne {
                    statut: StatutMaj::default(),
                    release: None,
                    fermeture_demandee: false,
                })),
                changement: Arc::new(Condvar::new()),
                data,
                app_dir,
                url_api: url_api(),
                version_comparee: version_comparee(),
                installable,
                exe: std::env::current_exe().ok(),
                sortie,
            }
        }

        /// Remplace l'adresse de l'API (tests).
        pub fn avec_url(mut self, url: impl Into<String>) -> Self {
            self.url_api = url.into();
            self
        }

        fn verrou(&self) -> MutexGuard<'_, Interne> {
            self.interne.lock().unwrap_or_else(|e| e.into_inner())
        }

        fn reglages(&self) -> reglages::ReglagesMaj {
            // Lecture tolérante : un fichier illisible donne les valeurs par défaut.
            reglages::lire(&self.data).map(|r| r.maj).unwrap_or_default()
        }

        /// Change le statut ; l'émet si `emettre`.
        fn poser(&self, statut: StatutMaj, emettre: bool) {
            self.verrou().statut = statut.clone();
            self.changement.notify_all();
            if emettre {
                (self.sortie)(EvenementMaj::Statut(statut));
            }
        }

        /// Statut courant.
        pub fn statut(&self) -> StatutMaj {
            self.verrou().statut.clone()
        }

        /// Vrai pendant le téléchargement et la copie des fichiers : la fermeture de l'application
        /// et le redémarrage sont alors refusés (une copie interrompue laisserait une installation
        /// incomplète).
        pub fn installation_en_cours(&self) -> bool {
            self.verrou().statut.etat == EtatStatut::Installation
        }

        /// Fermeture de la fenêtre principale ou de l'application demandée. Pendant une
        /// installation : la demande est retenue, le front prévenu (`maj://fermeture-differee` :
        /// « ComicRust se fermera à la fin ») et la fermeture doit être empêchée ; l'appelant
        /// lance, à la première demande, l'attente de la fin (`attendre_fin_installation`) puis
        /// ferme l'application. Sinon : [`DemandeFermeture::Libre`].
        pub fn demander_fermeture(&self) -> DemandeFermeture {
            let reponse = {
                let mut g = self.verrou();
                if g.statut.etat != EtatStatut::Installation {
                    return DemandeFermeture::Libre;
                }
                let premiere = !g.fermeture_demandee;
                g.fermeture_demandee = true;
                DemandeFermeture::Differee { premiere }
            };
            (self.sortie)(EvenementMaj::FermetureDifferee);
            reponse
        }

        /// Vrai si une fermeture a été demandée pendant l'installation en cours (ou finie).
        pub fn fermeture_demandee(&self) -> bool {
            self.verrou().fermeture_demandee
        }

        /// Attend la fin de l'installation en cours (réussie ou en échec) ; rend la main tout de
        /// suite sans installation.
        pub fn attendre_fin_installation(&self) {
            let mut g = self.verrou();
            while g.statut.etat == EtatStatut::Installation {
                g = self.changement.wait(g).unwrap_or_else(|e| e.into_inner());
            }
        }

        /// `maj_etat`.
        pub fn etat(&self) -> EtatMaj {
            let r = self.reglages();
            EtatMaj {
                version: VERSION_ACTUELLE.to_string(),
                version_comparee: self.version_comparee.clone(),
                verifier_au_demarrage: r.verifier_au_demarrage.unwrap_or(true),
                version_ignoree: r.version_ignoree,
                statut: self.statut(),
                installable: self.installable,
            }
        }

        /// `maj_regler` : enregistre les champs fournis ; renvoie l'état à jour.
        pub fn regler(&self, d: DemandeReglage) -> Result<EtatMaj, String> {
            if d.verifier_au_demarrage.is_some() || d.version_ignoree.is_some() {
                reglages::modifier(&self.data, |r| {
                    if let Some(v) = d.verifier_au_demarrage {
                        r.maj.verifier_au_demarrage = Some(v);
                    }
                    if let Some(v) = d.version_ignoree {
                        r.maj.version_ignoree = v;
                    }
                })?;
            }
            Ok(self.etat())
        }

        /// Vérification automatique au démarrage, si le réglage est actif (vrai par défaut).
        pub fn verifier_au_demarrage(&self) {
            if self.reglages().verifier_au_demarrage.unwrap_or(true) {
                self.verifier(false);
            }
        }

        /// `maj_verifier` : lance la vérification en arrière-plan et rend la main. Sans effet
        /// pendant une vérification ou une installation. Automatique (`manuel` faux) : seul
        /// `disponible` (version non ignorée) est montré ; « à jour » et les erreurs restent
        /// silencieux : la fin émet seulement le retour à `inactif`, pour qu'un front qui aurait
        /// lu `verification` entre-temps ne reste pas sur « Recherche… ».
        pub fn verifier(&self, manuel: bool) {
            {
                let mut g = self.verrou();
                let etat = g.statut.etat;
                match etat {
                    EtatStatut::Installation => return,
                    // Mise à jour déjà installée : on attend le redémarrage. Une nouvelle
                    // vérification (encore faite avec l'ancienne version) reproposerait la même
                    // release et ferait tout réinstaller. On réémet le statut pour le front.
                    EtatStatut::Installee => {
                        let statut = g.statut.clone();
                        drop(g);
                        (self.sortie)(EvenementMaj::Statut(statut));
                        return;
                    }
                    EtatStatut::Verification => {
                        // Une seule vérification à la fois : une demande manuelle reçue pendant une
                        // vérification automatique s'y rattache (son résultat sera montré).
                        if manuel && !g.statut.manuel {
                            g.statut.manuel = true;
                            // Émis verrou tenu : sinon le fil de vérification pouvait, entre la
                            // libération du verrou et cette émission, finir et émettre `aJour`
                            // avant ce `verification` ; le front restait alors sur « Recherche… ».
                            // (`sortie` ne fait qu'émettre un événement, sans rappeler `Maj`.)
                            (self.sortie)(EvenementMaj::Statut(StatutMaj::simple(EtatStatut::Verification, true)));
                        }
                        return;
                    }
                    _ => g.statut = StatutMaj::simple(EtatStatut::Verification, manuel),
                }
            }
            if manuel {
                (self.sortie)(EvenementMaj::Statut(StatutMaj::simple(EtatStatut::Verification, true)));
            }
            let (url, version) = (self.url_api.clone(), self.version_comparee.clone());
            self.lancer_verification(move || chercher(&url, &version));
        }

        /// Tests : met l'état en `verification` puis lance la vérification avec `source`.
        #[cfg(test)]
        pub(crate) fn verification_simulee<F>(&self, manuel: bool, source: F)
        where
            F: FnOnce() -> Result<Option<Release>, String> + Send + 'static,
        {
            self.verrou().statut = StatutMaj::simple(EtatStatut::Verification, manuel);
            self.lancer_verification(source);
        }

        /// Exécute `source` (la recherche de release) dans un fil dédié puis termine la vérification.
        /// Un panic de la recherche (réponse inattendue, bogue d'une dépendance…) est rattrapé et
        /// devient une erreur lisible : sans cela le fil mourait sans rien émettre et l'interface
        /// restait indéfiniment sur « Recherche… » (état `verification` jamais quitté).
        fn lancer_verification<F>(&self, source: F)
        where
            F: FnOnce() -> Result<Option<Release>, String> + Send + 'static,
        {
            let moi = self.clone();
            std::thread::spawn(move || {
                let resultat = std::panic::catch_unwind(std::panic::AssertUnwindSafe(source)).unwrap_or_else(|_| {
                    Err("la vérification des mises à jour a rencontré une erreur interne ; réessayer plus tard".into())
                });
                // `manuel` relu : une demande manuelle a pu se rattacher entre-temps.
                let manuel = {
                    let g = moi.verrou();
                    g.statut.etat == EtatStatut::Verification && g.statut.manuel
                };
                moi.fin_verification(resultat, manuel);
            });
        }

        fn fin_verification(&self, resultat: Result<Option<Release>, String>, manuel: bool) {
            match resultat {
                Ok(Some(rel)) => {
                    let ignoree = self.reglages().version_ignoree.is_some_and(|v| meme_version(&v, &rel.tag));
                    let infos = rel.infos();
                    self.verrou().release = Some(rel);
                    if manuel || !ignoree {
                        let statut = StatutMaj {
                            etat: EtatStatut::Disponible,
                            manuel,
                            release: Some(infos),
                            ..Default::default()
                        };
                        self.poser(statut, true);
                    } else {
                        // Fin silencieuse (version ignorée) : le retour à `inactif` est quand même
                        // émis, sinon un front qui a lu `verification` pendant la vérification
                        // automatique resterait bloqué sur « Recherche… » (bug de la 1.0.3).
                        self.poser(StatutMaj::default(), true);
                    }
                }
                Ok(None) if manuel => {
                    self.verrou().release = None;
                    self.poser(StatutMaj::simple(EtatStatut::AJour, true), true)
                }
                Err(e) if manuel => {
                    self.verrou().release = None;
                    self.poser(StatutMaj { erreur: Some(e), ..StatutMaj::simple(EtatStatut::Echec, true) }, true)
                }
                _ => {
                    // Automatique « à jour » ou en échec : rien à montrer, mais le retour à
                    // `inactif` est émis (voir ci-dessus) ; le front ne l'affiche pas.
                    self.verrou().release = None;
                    self.poser(StatutMaj::default(), true)
                }
            }
        }

        /// `maj_installer` : télécharge, vérifie et installe la release `tag` (celle de la
        /// dernière vérification) en arrière-plan ; progression et résultat par événements.
        pub fn installer(&self, tag: &str) -> Result<(), String> {
            if !self.installable {
                return Err("installation automatique indisponible ici (Windows et version livrée uniquement) : \
                            télécharger la nouvelle version depuis la page de la release"
                    .into());
            }
            let release = {
                let mut g = self.verrou();
                if matches!(g.statut.etat, EtatStatut::Verification | EtatStatut::Installation) {
                    return Err("une vérification ou une installation est déjà en cours".into());
                }
                if g.statut.etat == EtatStatut::Installee {
                    return Err("mise à jour déjà installée : redémarrer ComicRust".into());
                }
                let rel = g
                    .release
                    .clone()
                    .filter(|r| r.tag == tag)
                    .ok_or_else(|| format!("version {tag} inconnue : relancer la vérification"))?;
                if rel.zip.is_none() || rel.sha256_url.is_none() {
                    return Err("cette version n'a pas de paquet Windows (ou pas d'empreinte SHA-256)".into());
                }
                g.statut = StatutMaj {
                    etat: EtatStatut::Installation,
                    manuel: true,
                    release: Some(rel.infos()),
                    ..Default::default()
                };
                rel
            };
            (self.sortie)(EvenementMaj::Statut(self.statut()));
            let moi = self.clone();
            std::thread::spawn(move || {
                let total = release.zip.as_ref().map_or(0, |(_, t)| *t);
                let mut dernier: Option<Instant> = None;
                let mut recu_final = 0u64;
                let mut progression = |recu: u64| {
                    recu_final = recu;
                    if dernier.is_none_or(|t| t.elapsed() >= INTERVALLE_PROGRESSION) {
                        dernier = Some(Instant::now());
                        (moi.sortie)(EvenementMaj::Progression { recu, total: total.max(recu) });
                    }
                };
                let work = moi.app_dir.join("data").join(DOSSIER_MAJ);
                // Une panique ne doit jamais laisser le statut « installation » pour toujours :
                // la fermeture de l'application attend la fin de l'installation.
                let resultat = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    installer_release(&release, &moi.app_dir, &work, &mut progression)
                }))
                .unwrap_or_else(|_| Err("erreur interne pendant l'installation (voir data\\plantage.txt)".into()));
                // Dernier point de progression toujours envoyé (100 %).
                if recu_final > 0 {
                    (moi.sortie)(EvenementMaj::Progression { recu: recu_final, total: total.max(recu_final) });
                }
                let infos = Some(release.infos());
                let statut = match resultat {
                    Ok(bilan) => StatutMaj {
                        etat: EtatStatut::Installee,
                        manuel: true,
                        release: infos,
                        bilan: Some(bilan),
                        ..Default::default()
                    },
                    Err(e) => StatutMaj {
                        etat: EtatStatut::Echec,
                        manuel: true,
                        release: infos,
                        erreur: Some(e),
                        ..Default::default()
                    },
                };
                moi.poser(statut, true);
            });
            Ok(())
        }

        /// `maj_redemarrer` : relance l'exe (mêmes arguments, `--attendre-pid`). L'appelant
        /// ferme ensuite l'application.
        pub fn redemarrer(&self) -> Result<(), String> {
            if self.installation_en_cours() {
                return Err("installation en cours : attendre la fin avant de redémarrer".into());
            }
            let exe = match &self.exe {
                Some(e) => e.clone(),
                None => std::env::current_exe().map_err(|e| e.to_string())?,
            };
            relancer(&exe, std::env::args().skip(1))
        }
    }
}

#[cfg(test)]
#[path = "tests_maj.rs"]
mod tests;
