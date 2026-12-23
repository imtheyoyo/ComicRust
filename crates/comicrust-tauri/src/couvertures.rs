//! Couvertures : miniatures JPEG gardées dans `data\couvertures\<id>.jpg`, produites à la
//! demande (protocole de ressources `cr-couv`, voir `app.rs`) par un petit groupe de fils.
//!
//! Logique reprise de `crates/comicrust/src/library/covers.rs` (dupliquée : décision du plan),
//! sans egui : on rend des octets JPEG, pas des textures. Le fichier d'archive n'est lu (souvent
//! sur un NAS) qu'une seule fois ; ensuite le cache disque suffit, même si le livre disparaît.

use comicrust_core::{open_book_patiently, providers::PageProvider};
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// Dossier des couvertures dans `data\`.
pub const DOSSIER_COUVERTURES: &str = "couvertures";
/// Hauteur maximale des miniatures (pixels).
pub const HAUTEUR_MINIATURE: u32 = 360;
/// Fils de travail : un NAS ne gagne rien à plus de lectures simultanées.
pub const FILS: usize = 4;

/// `data\couvertures`.
pub fn dossier(data: &Path) -> PathBuf {
    data.join(DOSSIER_COUVERTURES)
}

/// Nom de fichier sûr pour un identifiant (GUID en pratique) ; l'image 0 garde le nom court.
/// Même convention que la version egui.
pub fn nom_cache(id: &str, image: usize) -> String {
    let sur: String = id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '_' }).collect();
    if image == 0 {
        format!("{sur}.jpg")
    } else {
        format!("{sur}-p{image}.jpg")
    }
}

/// Fichier de ce cache ([`nom_cache`], temporaires et [`FICHIER_FORMAT`]) ?
pub fn est_nom_cache(nom: &str) -> bool {
    let Some((id, suite)) = nom.split_once(".jpg") else { return nom == FICHIER_FORMAT };
    let temporaire = |s: &str| {
        s.strip_prefix('.')
            .and_then(|s| s.strip_suffix(".tmp"))
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|o| o.is_ascii_digit()))
    };
    !id.is_empty()
        && id.bytes().all(|o| o.is_ascii_alphanumeric() || o == b'-' || o == b'_')
        && (suite.is_empty() || temporaire(suite))
}

/// Ouvre un livre (en attendant la fin d'une réécriture) ; erreur s'il n'a aucune page.
pub(crate) fn ouvrir_livre(fichier: &Path) -> Result<Box<dyn PageProvider>, String> {
    let livre = open_book_patiently(fichier, std::time::Duration::from_secs(20)).map_err(|e| e.to_string())?;
    if livre.pages().is_empty() {
        return Err("aucune page".into());
    }
    Ok(livre)
}

/// Image n°`image` du livre, réduite à [`HAUTEUR_MINIATURE`] pixels, en JPEG.
pub(crate) fn miniature_jpeg(livre: &mut dyn PageProvider, image: usize) -> Result<Vec<u8>, String> {
    let page = livre.render_page(image).map_err(|e| e.to_string())?;
    let (l, h) = page.dimensions();
    let hauteur = HAUTEUR_MINIATURE.min(h.max(1));
    let largeur = ((l as f32 * hauteur as f32 / h.max(1) as f32) as u32).max(1);
    let petite = image::imageops::thumbnail(&page, largeur, hauteur);
    let rgb = image::DynamicImage::ImageRgba8(petite).into_rgb8();
    let mut octets = Vec::new();
    rgb.write_to(&mut std::io::Cursor::new(&mut octets), image::ImageFormat::Jpeg).map_err(|e| e.to_string())?;
    Ok(octets)
}

static COMPTEUR_TMP: AtomicU64 = AtomicU64::new(0);

/// Octets JPEG de la couverture : depuis le cache disque, sinon lus dans l'archive `fichier`
/// (image n°`image`, réduite à [`HAUTEUR_MINIATURE`] pixels) puis mis en cache.
pub fn couverture_jpeg(cache: &Path, id: &str, fichier: Option<&Path>, image: usize) -> Result<Vec<u8>, String> {
    let chemin = cache.join(nom_cache(id, image));
    if let Ok(octets) = std::fs::read(&chemin) {
        if !octets.is_empty() {
            return Ok(octets);
        }
    }
    let fichier = fichier.ok_or("livre sans fichier")?;
    // Fichier en cours d'écriture (infos, pages, renommage) : attendre la fin plutôt que de
    // l'ouvrir pendant son remplacement (Windows : os error 5 côté écriture).
    if !crate::liberation::attendre_libre(fichier, DELAI_PRODUCTION) {
        return Err("fichier en cours d'écriture".into());
    }
    let mut livre = ouvrir_livre(fichier)?;
    let derniere = livre.pages().len() - 1;
    let octets = miniature_jpeg(&mut *livre, image.min(derniere))?;
    // Cache : écrit sous un nom temporaire puis renommé (jamais de JPEG à moitié écrit).
    // Un échec d'écriture n'empêche pas de servir l'image.
    if std::fs::create_dir_all(cache).is_ok() {
        let tmp = cache.join(format!("{}.{}.tmp", nom_cache(id, image), COMPTEUR_TMP.fetch_add(1, Ordering::Relaxed)));
        if std::fs::write(&tmp, &octets).is_ok() && std::fs::rename(&tmp, &chemin).is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
    }
    Ok(octets)
}

/// Une tâche reçoit `true` si elle a trop attendu (la requête a sans doute été abandonnée par
/// la WebView : elle répond sans travailler).
type Tache = Box<dyn FnOnce(bool) + Send>;

/// Attente au-delà de laquelle une tâche est jugée périmée.
pub const ATTENTE_MAX: Duration = Duration::from_secs(30);
/// Durée maximale de la production d'une couverture (archive sur un NAS qui ne répond plus).
pub const DELAI_PRODUCTION: Duration = Duration::from_secs(25);

#[derive(Default)]
struct File {
    /// Tâches courtes (lecture du cache disque) : prises avant les autres, et par un fil réservé.
    rapides: VecDeque<(Instant, Tache)>,
    taches: VecDeque<(Instant, Tache)>,
    fermee: bool,
}

/// Exécute une tâche en rattrapant sa panique : le fil de travail survit (sinon chaque panique
/// d'un décodeur retirerait définitivement un fil au pool).
fn executer_protege(depuis: Instant, tache: Tache) {
    let perime = depuis.elapsed() > ATTENTE_MAX;
    if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || tache(perime))).is_err() {
        eprintln!("ComicRust : panique dans une tâche des couvertures (rattrapée)");
    }
}

/// Groupe de fils qui exécutent des tâches, **les plus récentes d'abord** (ce qui vient
/// d'apparaître à l'écran passe devant ; ce qui a défilé hors de vue attend, puis est périmé).
///
/// Deux files : les tâches **rapides** ([`Pool::executer_rapide`] : lecture du petit JPEG en cache)
/// passent avant les productions (lecture d'une archive, parfois sur un NAS lent), et un fil leur
/// est réservé : une couverture déjà en cache s'affiche même quand tous les autres fils attendent
/// un NAS muet. Le fil de la WebView ne fait plus aucune lecture de disque.
pub struct Pool {
    partage: Arc<(Mutex<File>, Condvar)>,
}

impl Pool {
    /// `fils` fils de production (qui prennent aussi les tâches rapides), plus un fil réservé aux
    /// tâches rapides.
    pub fn nouveau(fils: usize) -> Self {
        let partage: Arc<(Mutex<File>, Condvar)> = Arc::default();
        for n in 0..=fils.max(1) {
            let partage = partage.clone();
            let rapide_seulement = n == 0;
            let nom = if rapide_seulement { "comicrust-couv-cache".to_string() } else { format!("comicrust-couv-{n}") };
            std::thread::Builder::new()
                .name(nom)
                .spawn(move || loop {
                    let (depuis, tache) = {
                        let (verrou, cv) = &*partage;
                        let mut f = verrou.lock().unwrap_or_else(|e| e.into_inner());
                        loop {
                            if f.fermee {
                                return;
                            }
                            if let Some(t) = f.rapides.pop_back() {
                                break t;
                            }
                            if !rapide_seulement {
                                if let Some(t) = f.taches.pop_back() {
                                    break t;
                                }
                            }
                            f = cv.wait(f).unwrap_or_else(|e| e.into_inner());
                        }
                    };
                    executer_protege(depuis, tache);
                })
                .expect("fil des couvertures");
        }
        Pool { partage }
    }

    fn mettre(&self, rapide: bool, tache: Tache) {
        let (verrou, cv) = &*self.partage;
        let mut f = verrou.lock().unwrap_or_else(|e| e.into_inner());
        let file = if rapide { &mut f.rapides } else { &mut f.taches };
        file.push_back((Instant::now(), tache));
        // Tous réveillés : seul un fil de production peut prendre une tâche normale.
        cv.notify_all();
    }

    /// Met une tâche (production d'une couverture) en file.
    pub fn executer(&self, tache: impl FnOnce(bool) + Send + 'static) {
        self.mettre(false, Box::new(tache));
    }

    /// Met une tâche **courte** en file (lecture du cache disque) : prioritaire, fil réservé.
    pub fn executer_rapide(&self, tache: impl FnOnce(bool) + Send + 'static) {
        self.mettre(true, Box::new(tache));
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        let (verrou, cv) = &*self.partage;
        let mut f = verrou.lock().unwrap_or_else(|e| e.into_inner());
        f.fermee = true;
        cv.notify_all();
    }
}

/// Réponse à donner **exactement une fois** au protocole `cr-couv` : si la tâche qui la porte
/// panique ou est abandonnée sans répondre, la réponse `None` (404) part quand même à sa
/// destruction (sinon la WebView attendrait l'image indéfiniment).
pub struct ReponseUnique<F: FnOnce(Option<Vec<u8>>)>(Option<F>);

impl<F: FnOnce(Option<Vec<u8>>)> ReponseUnique<F> {
    pub fn nouvelle(f: F) -> Self {
        ReponseUnique(Some(f))
    }

    pub fn donner(mut self, octets: Option<Vec<u8>>) {
        if let Some(f) = self.0.take() {
            f(octets);
        }
    }
}

impl<F: FnOnce(Option<Vec<u8>>)> Drop for ReponseUnique<F> {
    fn drop(&mut self) {
        if let Some(f) = self.0.take() {
            f(None);
        }
    }
}

/// Comme [`couverture_jpeg`], mais rend la main après [`DELAI_PRODUCTION`] même si la lecture
/// est bloquée : le travail continue dans un fil détaché (il remplira le cache s'il aboutit).
pub fn couverture_avec_delai(
    cache: PathBuf,
    id: String,
    fichier: Option<PathBuf>,
    image: usize,
    delai: Duration,
) -> Result<Vec<u8>, String> {
    let (tx, rx) = mpsc::channel();
    std::thread::Builder::new()
        .name("comicrust-couv-lecture".into())
        .spawn(move || {
            let _ = tx.send(couverture_jpeg(&cache, &id, fichier.as_deref(), image));
        })
        .map_err(|e| e.to_string())?;
    rx.recv_timeout(delai).unwrap_or_else(|_| Err("délai dépassé".into()))
}

/// Cache disque seul (lecture rapide d'un petit fichier local) : `None` si absent.
pub fn depuis_le_cache(cache: &Path, id: &str, image: usize) -> Option<Vec<u8>> {
    std::fs::read(cache.join(nom_cache(id, image))).ok().filter(|o| !o.is_empty())
}

// ───────────────────────────── Format du cache ─────────────────────────────

/// Format du cache disque (`data\couvertures`). À augmenter quand l'image désignée par un nom de
/// cache ([`nom_cache`] : identifiant + rang d'image) peut changer. 2 (v1.0.2) : les pages sont
/// triées par valeur numérique (`img_2` avant `img_010`, comme ComicRack) ; l'image n°`i` d'un
/// livre n'est plus forcément la même qu'avant.
pub const FORMAT_CACHE: u32 = 2;
/// Fichier du format, dans le dossier du cache.
pub const FICHIER_FORMAT: &str = "format-cache.txt";

/// Vide le cache s'il a été fait par un autre format (une seule fois, au premier lancement d'une
/// version qui change [`FORMAT_CACHE`]) : seuls les `.jpg` et `.tmp` du dossier sont supprimés,
/// puis le format est noté. Si un fichier ne peut pas être supprimé, le format n'est pas noté
/// (nouvel essai au lancement suivant). Renvoie le nombre de fichiers supprimés.
pub fn migrer_cache(cache: &Path) -> std::io::Result<usize> {
    let fichier_format = cache.join(FICHIER_FORMAT);
    if std::fs::read_to_string(&fichier_format).is_ok_and(|t| t.trim() == FORMAT_CACHE.to_string()) {
        return Ok(0);
    }
    let mut supprimes = 0;
    let mut erreur = None;
    if let Ok(lecture) = std::fs::read_dir(cache) {
        for e in lecture.flatten() {
            let chemin = e.path();
            let du_cache =
                chemin.extension().is_some_and(|x| x.eq_ignore_ascii_case("jpg") || x.eq_ignore_ascii_case("tmp"));
            if du_cache && chemin.is_file() {
                match std::fs::remove_file(&chemin) {
                    Ok(()) => supprimes += 1,
                    Err(err) => erreur = Some(err),
                }
            }
        }
    }
    if let Some(err) = erreur {
        return Err(err);
    }
    std::fs::create_dir_all(cache)?;
    std::fs::write(&fichier_format, format!("{FORMAT_CACHE}\n"))?;
    Ok(supprimes)
}

/// CBZ d'une image unie, pour les tests.
#[cfg(test)]
pub(crate) fn cbz_de_test(chemin: &Path, couleur: [u8; 4], pages: usize, info: Option<&str>) {
    use std::io::Write;
    let mut w = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    if let Some(xml) = info {
        w.start_file("ComicInfo.xml", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(xml.as_bytes()).unwrap();
    }
    for i in 1..=pages {
        w.start_file(format!("{i:02}.png"), zip::write::SimpleFileOptions::default()).unwrap();
        let img = image::RgbaImage::from_pixel(600, 900, image::Rgba(couleur));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        w.write_all(&png).unwrap();
    }
    w.finish().unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ordre des pages changé (v1.0.2) : le cache des couvertures et vignettes est vidé une seule
    /// fois ; les autres fichiers du dossier sont gardés.
    #[test]
    fn cache_vide_une_seule_fois_au_changement_de_format() {
        let tmp = tempfile::tempdir().unwrap();
        let cache = tmp.path().join(DOSSIER_COUVERTURES);
        // Pas encore de cache : rien à supprimer, format noté.
        assert_eq!(migrer_cache(&cache).unwrap(), 0);
        assert_eq!(std::fs::read_to_string(cache.join(FICHIER_FORMAT)).unwrap().trim(), FORMAT_CACHE.to_string());
        // Cache d'une version précédente (sans fichier de format, ou format 1).
        for format in [None, Some("1\n")] {
            match format {
                Some(f) => std::fs::write(cache.join(FICHIER_FORMAT), f).unwrap(),
                None => std::fs::remove_file(cache.join(FICHIER_FORMAT)).unwrap(),
            }
            std::fs::write(cache.join(nom_cache("abc", 0)), b"ancienne").unwrap();
            std::fs::write(cache.join(nom_cache("abc", 3)), b"ancienne p3").unwrap();
            std::fs::write(cache.join("x.jpg.0.tmp"), b"").unwrap();
            std::fs::write(cache.join("autre.txt"), b"garde").unwrap();
            assert_eq!(migrer_cache(&cache).unwrap(), 3);
            assert!(!cache.join(nom_cache("abc", 0)).exists() && !cache.join(nom_cache("abc", 3)).exists());
            assert!(cache.join("autre.txt").exists(), "seuls les .jpg et .tmp sont supprimés");
        }
        // Lancements suivants : le cache produit par cette version est gardé.
        std::fs::write(cache.join(nom_cache("abc", 0)), b"nouvelle").unwrap();
        assert_eq!(migrer_cache(&cache).unwrap(), 0);
        assert_eq!(std::fs::read(cache.join(nom_cache("abc", 0))).unwrap(), b"nouvelle");
    }

    #[test]
    fn noms_du_cache_reconnus() {
        for nom in [&nom_cache("id/1", 0), &nom_cache("id/1", 7), "a.jpg.12.tmp", FICHIER_FORMAT] {
            assert!(est_nom_cache(nom), "{nom}");
        }
        for nom in ["photo été.jpg", ".jpg", "a.jpeg", "a.jpg.bak", "a.jpg.tmp", "a.b.jpg", "notes.txt"] {
            assert!(!est_nom_cache(nom), "{nom}");
        }
    }

    #[test]
    fn couverture_faite_une_fois_puis_lue_du_cache() {
        let d = tempfile::tempdir().unwrap();
        let livre = d.path().join("Thalor 01.cbz");
        cbz_de_test(&livre, [200, 30, 30, 255], 2, None);
        let cache = dossier(d.path());
        let jpeg = couverture_jpeg(&cache, "id/1", Some(&livre), 0).unwrap();
        assert_eq!(&jpeg[..2], [0xFF, 0xD8], "JPEG");
        let img = image::load_from_memory(&jpeg).unwrap();
        assert_eq!((img.width(), img.height()), (240, 360));
        assert!(cache.join("id_1.jpg").exists());
        // Le livre disparaît : la couverture vient du cache disque.
        std::fs::remove_file(&livre).unwrap();
        assert_eq!(couverture_jpeg(&cache, "id/1", Some(&livre), 0).unwrap(), jpeg);
        // Image au-delà du nombre de pages : la dernière sert (le livre est revenu).
        cbz_de_test(&livre, [10, 10, 200, 255], 2, None);
        assert!(couverture_jpeg(&cache, "id/1", Some(&livre), 7).is_ok());
        assert!(cache.join("id_1-p7.jpg").exists());
        // Ni cache ni fichier : erreur lisible.
        assert!(couverture_jpeg(&cache, "inconnu", Some(&d.path().join("absent.cbz")), 0).is_err());
        assert!(couverture_jpeg(&cache, "inconnu", None, 0).is_err());
    }

    #[test]
    fn le_pool_execute_les_taches() {
        let pool = Pool::nouveau(2);
        let (tx, rx) = mpsc::channel();
        for i in 0..10 {
            let tx = tx.clone();
            pool.executer(move |_perime| tx.send(i).unwrap());
        }
        let mut recus: Vec<i32> =
            (0..10).map(|_| rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap()).collect();
        recus.sort();
        assert_eq!(recus, (0..10).collect::<Vec<_>>());
    }

    #[test]
    fn une_panique_ne_tue_pas_le_fil_et_la_reponse_part_quand_meme() {
        let pool = Pool::nouveau(1);
        let (tx, rx) = mpsc::channel();
        let tx2 = tx.clone();
        pool.executer(move |_| {
            let r = ReponseUnique::nouvelle(move |o: Option<Vec<u8>>| tx2.send(o.is_some()).unwrap());
            if std::hint::black_box(true) {
                panic!("décodeur en panique (test)");
            }
            r.donner(Some(vec![1]));
        });
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(false), "404 malgré la panique");
        // Le seul fil de production a survécu : la tâche suivante s'exécute.
        pool.executer(move |_| tx.send(true).unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(true));
    }

    #[test]
    fn le_cache_reste_servi_quand_les_productions_sont_bloquees() {
        let pool = Pool::nouveau(1);
        let (libere, attente) = mpsc::channel::<()>();
        pool.executer(move |_| {
            let _ = attente.recv_timeout(Duration::from_secs(10)); // NAS muet
        });
        let (tx, rx) = mpsc::channel();
        pool.executer_rapide(move |_| tx.send("cache").unwrap());
        assert_eq!(rx.recv_timeout(Duration::from_secs(2)), Ok("cache"), "fil réservé aux lectures du cache");
        libere.send(()).unwrap();
    }
}
