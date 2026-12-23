//! Cache de couvertures commun à plusieurs bibliothèques (serveur web : un compte = une bibliothèque).
//!
//! Une image est désignée par l'empreinte de ce qui la détermine, relevé ici sur le fichier réel :
//! chemin canonique, taille, date de modification, rang de l'image affichée et format du rendu.
//! L'identifiant du livre, sa fiche et sa rotation n'y sont pour rien (la rotation n'est pas appliquée
//! aux couvertures) : une entrée est la même pour tous les comptes, et aucun ne peut y mettre autre
//! chose que l'image de ce fichier.
//!
//! Ce module ne décide pas qui a le droit de voir un livre : l'appelant le vérifie **avant**.

use crate::couvertures::{miniature_jpeg, ouvrir_livre, DELAI_PRODUCTION, FORMAT_CACHE, HAUTEUR_MINIATURE};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// Bornes du cache. Une entrée supprimée se recalcule à la demande suivante.
#[derive(Debug, Clone, Copy)]
pub struct Limites {
    /// Taille totale ; au-delà, les entrées servies le moins récemment partent (jusqu'à 90 %).
    pub octets: u64,
    /// Durée sans être servie.
    pub age: Duration,
    /// Un ménage toutes les `periode` écritures.
    pub periode: usize,
}

impl Default for Limites {
    fn default() -> Self {
        Limites { octets: 2 << 30, age: Duration::from_secs(90 * 86_400), periode: 500 }
    }
}

/// Une entrée servie est redatée au plus une fois par jour (une lecture n'écrit pas à chaque fois).
const REDATER: Duration = Duration::from_secs(86_400);
/// Fichier temporaire abandonné (arrêt brutal).
const AGE_TEMPORAIRE: Duration = Duration::from_secs(3600);

/// Tout ce qui détermine l'image, relevé sur le disque.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Source {
    canonique: PathBuf,
    /// Taille et date du fichier ; pour un dossier d'images, celles de chaque fichier.
    etat: Vec<(String, u64, i128)>,
    image: usize,
}

fn taille_et_date(m: &std::fs::Metadata) -> (u64, i128) {
    let date = m.modified().unwrap_or(UNIX_EPOCH);
    let ns = match date.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_nanos() as i128,
        Err(e) => -(e.duration().as_nanos() as i128),
    };
    (m.len(), ns)
}

impl Source {
    fn de(fichier: &Path, image: usize) -> Result<Source, String> {
        let canonique = fichier.canonicalize().map_err(|e| format!("fichier inaccessible : {e}"))?;
        // Seconde garde : l'appelant a vérifié le chemin, mais un lien a pu changer depuis.
        if !comicrust_core::confinement::permis(&canonique) {
            return Err("fichier hors des dossiers autorisés".into());
        }
        let meta = std::fs::metadata(&canonique).map_err(|e| format!("fichier inaccessible : {e}"))?;
        let (taille, date) = taille_et_date(&meta);
        let mut etat = vec![(String::new(), taille, date)];
        if meta.is_dir() {
            // La date d'un dossier ne change pas quand une de ses images est réécrite.
            for e in std::fs::read_dir(&canonique).map_err(|e| e.to_string())?.flatten() {
                if let Ok(m) = e.metadata() {
                    let (taille, date) = taille_et_date(&m);
                    etat.push((e.file_name().to_string_lossy().into_owned(), taille, date));
                }
            }
            etat.sort();
        }
        Ok(Source { canonique, etat, image })
    }

    /// Nom de l'entrée (64 chiffres hexadécimaux).
    fn cle(&self) -> String {
        let mut h = Sha256::new();
        // Longueur avant chaque texte : deux sources différentes ne donnent pas les mêmes octets.
        let mut texte = |t: &[u8]| {
            h.update((t.len() as u64).to_le_bytes());
            h.update(t);
        };
        texte(format!("couverture {FORMAT_CACHE} {HAUTEUR_MINIATURE} {}", self.image).as_bytes());
        texte(self.canonique.as_os_str().as_encoded_bytes());
        for (nom, taille, date) in &self.etat {
            texte(nom.as_bytes());
            texte(&taille.to_le_bytes());
            texte(&date.to_le_bytes());
        }
        h.finalize().iter().map(|o| format!("{o:02x}")).collect()
    }
}

type Resultat = Result<Vec<u8>, String>;

/// Calcul en cours, attendu par tous ceux qui demandent la même image.
#[derive(Default)]
struct Production {
    resultat: Mutex<Option<Resultat>>,
    fini: Condvar,
}

impl Production {
    fn attendre(&self, delai: Duration) -> Resultat {
        let g = self.resultat.lock().unwrap_or_else(PoisonError::into_inner);
        let (g, _) = self.fini.wait_timeout_while(g, delai, |r| r.is_none()).unwrap_or_else(PoisonError::into_inner);
        g.clone().unwrap_or_else(|| Err("délai dépassé".into()))
    }
}

/// Rend le résultat à ceux qui attendent, quoi qu'il arrive (panique d'un décodeur, fil non créé).
struct Fin {
    cache: Arc<CacheCommun>,
    cle: String,
    production: Arc<Production>,
    resultat: Resultat,
}

impl Fin {
    fn rendre(mut self, resultat: Resultat) {
        self.resultat = resultat;
        drop(self);
    }
}

impl Drop for Fin {
    fn drop(&mut self) {
        self.cache.verrou().remove(&self.cle);
        let r = std::mem::replace(&mut self.resultat, Err(String::new()));
        *self.production.resultat.lock().unwrap_or_else(PoisonError::into_inner) = Some(r);
        self.production.fini.notify_all();
    }
}

/// Voir la documentation du module.
pub struct CacheCommun {
    dossier: PathBuf,
    limites: Limites,
    en_cours: Mutex<HashMap<String, Arc<Production>>>,
    /// Images écrites depuis la création (périodicité du ménage).
    ecrites: AtomicUsize,
    menage_en_cours: AtomicBool,
    calculs: AtomicUsize,
}

impl CacheCommun {
    pub fn nouveau(dossier: PathBuf, limites: Limites) -> Arc<CacheCommun> {
        Arc::new(CacheCommun {
            dossier,
            limites,
            en_cours: Mutex::default(),
            ecrites: AtomicUsize::new(0),
            menage_en_cours: AtomicBool::new(false),
            calculs: AtomicUsize::new(0),
        })
    }

    pub fn dossier(&self) -> &Path {
        &self.dossier
    }

    /// Nombre d'images calculées (et non lues dans le cache) depuis la création.
    pub fn calculs(&self) -> usize {
        self.calculs.load(Ordering::Relaxed)
    }

    fn verrou(&self) -> MutexGuard<'_, HashMap<String, Arc<Production>>> {
        self.en_cours.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Entrée du cache pour l'image n°`image` du fichier, sans rien calculer.
    pub fn depuis_le_cache(&self, fichier: &Path, image: usize) -> Option<Vec<u8>> {
        self.lire(&Source::de(fichier, image).ok()?.cle())
    }

    fn lire(&self, cle: &str) -> Option<Vec<u8>> {
        let chemin = self.dossier.join(format!("{cle}.jpg"));
        let mut f = std::fs::File::open(&chemin).ok()?;
        let mut octets = Vec::new();
        f.read_to_end(&mut octets).ok()?;
        // Fichier incomplet (arrêt brutal de la machine) : recalculé et remplacé.
        if !(octets.starts_with(&[0xFF, 0xD8]) && octets.ends_with(&[0xFF, 0xD9])) {
            return None;
        }
        if f.metadata().is_ok_and(|m| age(&m) > REDATER) {
            // Date de la dernière lecture, pour le ménage.
            if let Ok(f) = std::fs::File::options().append(true).open(&chemin) {
                let _ = f.set_modified(SystemTime::now());
            }
        }
        Some(octets)
    }

    /// Image du cache, sinon calculée puis rangée. Attend au plus `delai` ; le calcul continue alors
    /// dans son fil. Des demandes simultanées de la même image attendent un seul calcul.
    pub fn obtenir(self: &Arc<Self>, fichier: &Path, image: usize, delai: Duration) -> Result<Vec<u8>, String> {
        let source = Source::de(fichier, image)?;
        let cle = source.cle();
        if let Some(octets) = self.lire(&cle) {
            return Ok(octets);
        }
        let (production, nouvelle) = {
            let mut g = self.verrou();
            match g.get(&cle) {
                Some(p) => (p.clone(), false),
                None => {
                    let p = Arc::new(Production::default());
                    g.insert(cle.clone(), p.clone());
                    (p, true)
                }
            }
        };
        if nouvelle {
            let fin = Fin {
                cache: self.clone(),
                cle,
                production: production.clone(),
                resultat: Err("production interrompue".into()),
            };
            let fichier = fichier.to_path_buf();
            // Fil non créé : la fermeture est détruite, `Fin` rend l'erreur.
            let _ = std::thread::Builder::new().name("comicrust-couv-commune".into()).spawn(move || {
                let resultat = fin.cache.calculer(&fichier, &source);
                fin.rendre(resultat);
            });
        }
        production.attendre(delai)
    }

    fn calculer(self: &Arc<Self>, fichier: &Path, source: &Source) -> Resultat {
        // Un calcul a pu finir entre la lecture du cache et l'inscription de celui-ci.
        if let Some(octets) = self.lire(&source.cle()) {
            return Ok(octets);
        }
        if !crate::liberation::attendre_libre(fichier, DELAI_PRODUCTION) {
            return Err("fichier en cours d'écriture".into());
        }
        let mut livre = ouvrir_livre(fichier)?;
        // Rang au-delà de la dernière page : même image que la dernière, donc même entrée (une fiche
        // aux rangs fantaisistes ne remplit pas le cache).
        let source = Source { image: source.image.min(livre.pages().len() - 1), ..source.clone() };
        if let Some(octets) = self.lire(&source.cle()) {
            return Ok(octets);
        }
        self.calculs.fetch_add(1, Ordering::Relaxed);
        let octets = miniature_jpeg(&mut *livre, source.image)?;
        // Fichier remplacé pendant la lecture : l'image ne correspond pas à la clé, elle n'est pas gardée.
        // Un échec d'écriture n'empêche pas de servir l'image.
        if Source::de(fichier, source.image)? == source && self.ecrire(&source.cle(), &octets).is_ok() {
            let n = self.ecrites.fetch_add(1, Ordering::Relaxed) + 1;
            if n.is_multiple_of(self.limites.periode.max(1)) {
                self.lancer_menage();
            }
        }
        Ok(octets)
    }

    /// Écrit sous un nom temporaire puis renomme : jamais d'image à moitié écrite.
    fn ecrire(&self, cle: &str, octets: &[u8]) -> std::io::Result<()> {
        static NUMERO: AtomicUsize = AtomicUsize::new(0);
        std::fs::create_dir_all(&self.dossier)?;
        let n = NUMERO.fetch_add(1, Ordering::Relaxed);
        let tmp = self.dossier.join(format!("{cle}.{}-{n}.tmp", std::process::id()));
        let ecriture =
            std::fs::write(&tmp, octets).and_then(|_| std::fs::rename(&tmp, self.dossier.join(format!("{cle}.jpg"))));
        if ecriture.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        ecriture
    }

    /// Lance un ménage dans un fil, sauf s'il y en a déjà un.
    pub fn lancer_menage(self: &Arc<Self>) {
        if self.menage_en_cours.swap(true, Ordering::AcqRel) {
            return;
        }
        let me = self.clone();
        let fil = std::thread::Builder::new().name("comicrust-couv-menage".into()).spawn(move || {
            me.menage();
            me.menage_en_cours.store(false, Ordering::Release);
        });
        if fil.is_err() {
            self.menage_en_cours.store(false, Ordering::Release);
        }
    }

    /// Supprime les entrées qui n'ont plus servi depuis longtemps, puis les plus anciennes si le cache
    /// dépasse sa taille. Seuls les fichiers de ce cache sont concernés. Renvoie le nombre supprimé.
    pub fn menage(&self) -> usize {
        let Ok(lecture) = std::fs::read_dir(&self.dossier) else { return 0 };
        let mut supprimes = 0;
        let mut supprimer = |p: &Path| {
            let ok = std::fs::remove_file(p).is_ok();
            supprimes += usize::from(ok);
            ok
        };
        let mut entrees = Vec::new();
        for e in lecture.flatten() {
            let Ok(nom) = e.file_name().into_string() else { continue };
            let Some((cle, suite)) = nom.split_once('.') else { continue };
            // `DirEntry::metadata` ne suit pas les liens.
            let Some(m) = e.metadata().ok().filter(|m| m.is_file() && est_cle(cle)) else { continue };
            if suite == "jpg" {
                if age(&m) > self.limites.age {
                    supprimer(&e.path());
                } else {
                    entrees.push((age(&m), m.len(), e.path()));
                }
            } else if suite.ends_with(".tmp") && age(&m) > AGE_TEMPORAIRE {
                supprimer(&e.path());
            }
        }
        let mut total: u64 = entrees.iter().map(|e| e.1).sum();
        if total > self.limites.octets {
            entrees.sort_by_key(|e| std::cmp::Reverse(e.0));
            for (_, taille, chemin) in entrees {
                if total <= self.limites.octets / 10 * 9 {
                    break;
                }
                if supprimer(&chemin) {
                    total -= taille;
                }
            }
        }
        supprimes
    }
}

fn est_cle(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|o| o.is_ascii_hexdigit())
}

fn age(m: &std::fs::Metadata) -> Duration {
    m.modified().ok().and_then(|d| SystemTime::now().duration_since(d).ok()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::couvertures::cbz_de_test;
    use std::io::Write;

    const DELAI: Duration = Duration::from_secs(20);

    fn cache(d: &Path, limites: Limites) -> Arc<CacheCommun> {
        CacheCommun::nouveau(d.join("commun"), limites)
    }

    fn entrees(c: &CacheCommun) -> Vec<PathBuf> {
        std::fs::read_dir(c.dossier()).map(|l| l.flatten().map(|e| e.path()).collect()).unwrap_or_default()
    }

    fn teinte(jpeg: &[u8]) -> [u8; 3] {
        image::load_from_memory(jpeg).unwrap().into_rgb8().get_pixel(5, 5).0
    }

    /// CBZ dont chaque page a sa couleur.
    fn cbz(chemin: &Path, couleurs: &[[u8; 3]]) {
        let mut w = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
        for (i, c) in couleurs.iter().enumerate() {
            w.start_file(format!("{i:02}.png"), zip::write::SimpleFileOptions::default()).unwrap();
            let mut png = std::io::Cursor::new(Vec::new());
            image::RgbImage::from_pixel(20, 30, image::Rgb(*c)).write_to(&mut png, image::ImageFormat::Png).unwrap();
            w.write_all(&png.into_inner()).unwrap();
        }
        w.finish().unwrap();
    }

    #[test]
    fn une_entree_par_fichier_et_par_image() {
        let d = tempfile::tempdir().unwrap();
        let c = cache(d.path(), Limites::default());
        let livre = d.path().join("a.cbz");
        cbz(&livre, &[[250, 0, 0], [0, 250, 0]]);
        let rouge = c.obtenir(&livre, 0, DELAI).unwrap();
        let vert = c.obtenir(&livre, 1, DELAI).unwrap();
        assert!(teinte(&rouge)[0] > 200 && teinte(&vert)[1] > 200);
        assert_eq!((c.calculs(), entrees(&c).len()), (2, 2));
        // Rangs trop grands : la dernière image, sans nouvelle entrée ni nouveau rendu.
        for rang in [2, 7, usize::MAX] {
            assert_eq!(c.obtenir(&livre, rang, DELAI).unwrap(), vert);
        }
        assert_eq!((c.calculs(), entrees(&c).len()), (2, 2));
        assert_eq!(c.depuis_le_cache(&livre, 0), Some(rouge));
        // Fichier remplacé : autre clé, sans attendre une analyse.
        cbz(&livre, &[[0, 0, 250], [0, 0, 250], [0, 0, 250]]);
        assert_eq!(c.depuis_le_cache(&livre, 0), None);
        assert!(teinte(&c.obtenir(&livre, 0, DELAI).unwrap())[2] > 200);
        // Fichier absent : rien, même si l'entrée existe encore.
        std::fs::remove_file(&livre).unwrap();
        assert!(c.depuis_le_cache(&livre, 0).is_none() && c.obtenir(&livre, 0, DELAI).is_err());
    }

    /// Un dossier d'images garde sa date quand une image est réécrite sur place.
    #[cfg(unix)]
    #[test]
    fn dossier_d_images_modifie() {
        let d = tempfile::tempdir().unwrap();
        let c = cache(d.path(), Limites::default());
        let livre = d.path().join("livre");
        std::fs::create_dir(&livre).unwrap();
        let page = |n: u32, c: [u8; 3]| {
            image::RgbImage::from_pixel(n, n, image::Rgb(c)).save(livre.join("1.png")).unwrap();
        };
        page(20, [250, 0, 0]);
        let date = std::fs::metadata(&livre).unwrap().modified().unwrap();
        assert!(teinte(&c.obtenir(&livre, 0, DELAI).unwrap())[0] > 200);
        page(21, [0, 250, 0]);
        assert_eq!(std::fs::metadata(&livre).unwrap().modified().unwrap(), date);
        assert!(teinte(&c.obtenir(&livre, 0, DELAI).unwrap())[1] > 200);
    }

    #[test]
    fn demandes_simultanees_un_seul_calcul() {
        let d = tempfile::tempdir().unwrap();
        let c = cache(d.path(), Limites::default());
        let livre = d.path().join("a.cbz");
        cbz_de_test(&livre, [10, 200, 10, 255], 1, None);
        let reservation = crate::liberation::reserver([livre.as_path()]);
        let fils: Vec<_> = (0..12)
            .map(|_| {
                let (c, livre) = (c.clone(), livre.clone());
                std::thread::spawn(move || c.obtenir(&livre, 0, DELAI).unwrap())
            })
            .collect();
        // Toutes les demandes attendent le même calcul, bloqué par la réservation.
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(c.verrou().len(), 1);
        drop(reservation);
        let images: Vec<_> = fils.into_iter().map(|f| f.join().unwrap()).collect();
        assert!(images.windows(2).all(|p| p[0] == p[1]));
        assert_eq!((c.calculs(), entrees(&c).len()), (1, 1), "une entrée, aucun fichier temporaire");
        assert!(c.verrou().is_empty());
    }

    #[test]
    fn echec_rendu_a_tous_et_nouvel_essai_possible() {
        let d = tempfile::tempdir().unwrap();
        let c = cache(d.path(), Limites::default());
        let livre = d.path().join("a.cbz");
        std::fs::write(&livre, b"pas une archive").unwrap();
        assert!(c.obtenir(&livre, 0, DELAI).is_err());
        assert!(c.verrou().is_empty() && entrees(&c).is_empty());
        cbz_de_test(&livre, [1, 2, 3, 255], 1, None);
        assert!(c.obtenir(&livre, 0, DELAI).is_ok());
        // Entrée abîmée : recalculée et réparée, jamais servie.
        let entree = entrees(&c).pop().unwrap();
        for abime in [&b""[..], &[0xFF, 0xD8, 0, 0]] {
            std::fs::write(&entree, abime).unwrap();
            let octets = c.obtenir(&livre, 0, DELAI).unwrap();
            assert_eq!(std::fs::read(&entree).unwrap(), octets);
        }
    }

    #[test]
    fn menage_par_age_puis_par_taille() {
        let d = tempfile::tempdir().unwrap();
        let jour = Duration::from_secs(86_400);
        let c = cache(d.path(), Limites { octets: 100, age: 30 * jour, periode: 1000 });
        std::fs::create_dir_all(c.dossier()).unwrap();
        let poser = |nom: &str, taille: usize, age: Duration| {
            let p = c.dossier().join(nom);
            std::fs::write(&p, vec![0u8; taille]).unwrap();
            std::fs::File::options().append(true).open(&p).unwrap().set_modified(SystemTime::now() - age).unwrap();
        };
        let cle = |c: char| c.to_string().repeat(64);
        poser(&format!("{}.jpg", cle('a')), 40, 40 * jour); // trop vieille
        poser(&format!("{}.jpg", cle('b')), 40, 3 * jour); // la moins récemment servie
        poser(&format!("{}.jpg", cle('c')), 40, 2 * jour);
        poser(&format!("{}.jpg", cle('d')), 40, jour);
        poser(&format!("{}.1-0.tmp", cle('e')), 5, jour); // abandonné
        poser(&format!("{}.1-1.tmp", cle('f')), 5, Duration::ZERO); // écriture en cours
        poser("notes.txt", 500, 400 * jour); // pas à ce cache
        assert_eq!(c.menage(), 3);
        let mut restes: Vec<String> =
            entrees(&c).iter().map(|p| p.file_name().unwrap().to_string_lossy().chars().take(2).collect()).collect();
        restes.sort();
        assert_eq!(restes, ["cc", "dd", "ff", "no"]);
        assert_eq!(c.menage(), 0);
    }

    /// Une entrée ancienne mais servie est redatée : le ménage la garde.
    #[test]
    fn une_entree_servie_est_gardee() {
        let d = tempfile::tempdir().unwrap();
        let c = cache(d.path(), Limites::default());
        let livre = d.path().join("a.cbz");
        cbz_de_test(&livre, [1, 2, 3, 255], 1, None);
        c.obtenir(&livre, 0, DELAI).unwrap();
        let vieillir = || {
            let vieux = SystemTime::now() - Duration::from_secs(200 * 86_400);
            let f = std::fs::File::options().append(true).open(entrees(&c).pop().unwrap()).unwrap();
            f.set_modified(vieux).unwrap();
        };
        vieillir();
        assert!(c.depuis_le_cache(&livre, 0).is_some());
        assert_eq!(c.menage(), 0);
        vieillir();
        assert_eq!(c.menage(), 1);
        assert!(c.obtenir(&livre, 0, DELAI).is_ok(), "recalculée");
    }
}
