//! Existence d'un fichier avec délai maximal (disque débranché, partage réseau qui ne répond
//! pas : `is_file` peut rester bloqué des dizaines de secondes, il ne doit pas figer l'appelant).
//!
//! Avant la v1.0.18, chaque appel lançait son propre fil. Les sondes passent désormais par un
//! petit groupe de fils **réutilisés** : un appel normal ne crée plus aucun fil. Le
//! comportement est le même : un fichier présent répond `true`, un chemin absent, un volume
//! qui ne répond pas dans le délai ou une impossibilité de lancer la sonde répondent `false`.
//! Un fil bloqué sur un volume injoignable n'en retient pas d'autres : si tous les fils sont
//! occupés, un nouveau est ajouté (jusqu'à [`FILS_MAX`] ; au-delà, un fil à usage unique
//! comme avant), donc un disque mort ne fait jamais passer un fichier sain pour manquant.
//! Les fils inactifs s'arrêtent d'eux-mêmes après [`INACTIF`].

use std::collections::VecDeque;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Sender};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Nombre maximal de fils de sonde conservés (au-delà : fil à usage unique, comme avant).
const FILS_MAX: usize = 16;
/// Durée d'inactivité après laquelle un fil de sonde s'arrête.
const INACTIF: Duration = Duration::from_secs(30);

/// Sonde : le chemin est-il un fichier ?
type Sonde = fn(&Path) -> bool;
/// Travail confié à un fil : chemin, sonde, canal de réponse.
type Travail = (PathBuf, Sonde, Sender<bool>);

/// État du groupe, sous un seul verrou : fils libres (en attente), fils au total et travaux
/// posés. Le verrou unique garantit qu'un fil qui expire ne laisse jamais un travail orphelin
/// (il y a toujours au plus autant de travaux posés que de fils libres).
#[derive(Default)]
struct Etat {
    libres: usize,
    total: usize,
    file: VecDeque<Travail>,
}

/// Groupe de fils de sonde.
pub(crate) struct Groupe {
    etat: Mutex<Etat>,
    reveil: Condvar,
    max: usize,
    inactif: Duration,
}

impl Groupe {
    pub(crate) fn nouveau(max: usize, inactif: Duration) -> Self {
        Groupe { etat: Mutex::default(), reveil: Condvar::new(), max, inactif }
    }

    /// Nombre de fils actuellement conservés.
    #[cfg(test)]
    fn fils(&self) -> usize {
        self.etat.lock().unwrap().total
    }

    /// Le chemin est-il un fichier, selon `sonde`, avec réponse en `delai` au plus ?
    pub(crate) fn existe(&'static self, chemin: PathBuf, delai: Duration, sonde: Sonde) -> bool {
        let (tx, rx) = channel();
        let ok = {
            let mut e = self.etat.lock().unwrap();
            if e.libres > 0 {
                e.libres -= 1;
                e.file.push_back((chemin, sonde, tx));
                self.reveil.notify_one();
                true
            } else if e.total < self.max {
                e.total += 1;
                let lance = std::thread::Builder::new()
                    .name("comicrust-fichier".into())
                    .spawn(move || self.boucle((chemin, sonde, tx)));
                if lance.is_err() {
                    e.total -= 1;
                }
                lance.is_ok()
            } else {
                // Tous les fils sont bloqués (volumes morts) : fil à usage unique, comme avant.
                std::thread::Builder::new()
                    .name("comicrust-fichier".into())
                    .spawn(move || {
                        let _ = tx.send(sonde(&chemin));
                    })
                    .is_ok()
            }
        };
        ok && rx.recv_timeout(delai).unwrap_or(false)
    }

    /// Vie d'un fil : exécute son premier travail, puis attend les suivants.
    fn boucle(&'static self, premier: Travail) {
        let mut travail = premier;
        loop {
            let (chemin, sonde, tx) = travail;
            let present = sonde(&chemin);
            let mut e = self.etat.lock().unwrap();
            // Libre **avant** de répondre : l'appel suivant, enchaîné aussitôt, trouve ce fil.
            e.libres += 1;
            let _ = tx.send(present);
            let limite = Instant::now() + self.inactif;
            travail = loop {
                if let Some(t) = e.file.pop_front() {
                    break t;
                }
                let reste = limite.saturating_duration_since(Instant::now());
                if reste.is_zero() {
                    // Inactif depuis trop longtemps (file vide, donc ce fil est bien libre).
                    e.libres -= 1;
                    e.total -= 1;
                    return;
                }
                e = self.reveil.wait_timeout(e, reste).unwrap().0;
            };
        }
    }
}

fn groupe() -> &'static Groupe {
    static G: OnceLock<Groupe> = OnceLock::new();
    G.get_or_init(|| Groupe::nouveau(FILS_MAX, INACTIF))
}

/// `is_file` avec délai maximal : `false` si le disque ne répond pas dans `delai`.
pub(crate) fn fichier_existe(chemin: PathBuf, delai: Duration) -> bool {
    groupe().existe(chemin, delai, |p| p.is_file())
}

/// `is_dir` avec délai maximal, comme [`fichier_existe`].
pub(crate) fn dossier_existe(chemin: PathBuf, delai: Duration) -> bool {
    groupe().existe(chemin, delai, |p| p.is_dir())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Ancienne version (un fil par appel), gardée pour comparer.
    fn ancienne(chemin: PathBuf, delai: Duration) -> bool {
        let (tx, rx) = channel();
        let lance = std::thread::Builder::new().name("comicrust-fichier".into()).spawn(move || {
            let _ = tx.send(chemin.is_file());
        });
        lance.is_ok() && rx.recv_timeout(delai).unwrap_or(false)
    }

    fn groupe_de_test(max: usize, inactif: Duration) -> &'static Groupe {
        Box::leak(Box::new(Groupe::nouveau(max, inactif)))
    }

    #[test]
    fn meme_reponse_que_l_ancienne_version() {
        let dir = tempfile::tempdir().unwrap();
        let fichier = dir.path().join("a.cbz");
        std::fs::write(&fichier, b"x").unwrap();
        let cas = [fichier, dir.path().to_path_buf(), dir.path().join("absent.cbz"), PathBuf::new()];
        for c in cas {
            let d = Duration::from_secs(2);
            assert_eq!(fichier_existe(c.clone(), d), ancienne(c.clone(), d), "{}", c.display());
        }
        assert!(fichier_existe(dir.path().join("a.cbz"), Duration::from_secs(2)));
        assert!(!fichier_existe(dir.path().join("absent.cbz"), Duration::from_secs(2)));
    }

    #[test]
    fn appels_successifs_reutilisent_le_meme_fil() {
        let g = groupe_de_test(4, Duration::from_secs(30));
        for _ in 0..500 {
            assert!(g.existe(PathBuf::from("x"), Duration::from_secs(2), |_| true));
        }
        assert_eq!(g.fils(), 1, "un seul fil pour 500 appels séquentiels");
    }

    #[test]
    fn volume_injoignable_donne_manquant_sans_gener_les_autres() {
        // Sonde qui bloque 1,5 s sur les chemins « mort* » (volume réseau injoignable).
        let sonde: Sonde = |p| {
            if p.to_string_lossy().starts_with("mort") {
                std::thread::sleep(Duration::from_millis(1500));
                return true;
            }
            true
        };
        let g = groupe_de_test(3, Duration::from_secs(30));
        let t = Instant::now();
        // Plus de sondes bloquées que de fils : le délai joue, la réponse est `false`.
        let morts: Vec<_> = (0..6)
            .map(|i| {
                std::thread::spawn(move || {
                    g.existe(PathBuf::from(format!("mort{i}")), Duration::from_millis(200), sonde)
                })
            })
            .collect();
        std::thread::sleep(Duration::from_millis(50));
        // Pendant ce temps, un chemin sain répond tout de suite et `true`.
        let t_sain = Instant::now();
        assert!(
            g.existe(PathBuf::from("sain"), Duration::from_secs(1), sonde),
            "chemin sain jamais pris pour manquant"
        );
        assert!(t_sain.elapsed() < Duration::from_millis(500));
        for m in morts {
            assert!(!m.join().unwrap(), "volume injoignable : manquant");
        }
        assert!(t.elapsed() < Duration::from_millis(1400), "l'appelant n'attend pas le disque");
        assert!(g.fils() <= 3);
    }

    #[test]
    fn fil_inactif_s_arrete_puis_est_recree() {
        let g = groupe_de_test(4, Duration::from_millis(100));
        assert!(g.existe(PathBuf::from("x"), Duration::from_secs(1), |_| true));
        assert_eq!(g.fils(), 1);
        std::thread::sleep(Duration::from_millis(400));
        assert_eq!(g.fils(), 0);
        assert!(g.existe(PathBuf::from("x"), Duration::from_secs(1), |_| true));
    }

    #[test]
    fn appels_concurrents_et_expiration_sans_perte() {
        // Expiration très courte : course entre l'arrêt d'un fil et l'envoi d'un travail.
        let g = groupe_de_test(4, Duration::from_millis(1));
        let fils: Vec<_> = (0..8)
            .map(|_| {
                std::thread::spawn(move || {
                    (0..300).all(|_| {
                        std::thread::sleep(Duration::from_micros(700));
                        g.existe(PathBuf::from("x"), Duration::from_secs(5), |_| true)
                    })
                })
            })
            .collect();
        for f in fils {
            assert!(f.join().unwrap(), "aucun travail perdu");
        }
    }

    /// Mesure : `cargo test -p comicrust-tauri --lib fichier::tests::chrono -- --ignored --nocapture`.
    #[test]
    #[ignore = "mesure de durée"]
    fn chrono() {
        let dir = tempfile::tempdir().unwrap();
        let f = dir.path().join("a.cbz");
        std::fs::write(&f, b"x").unwrap();
        let d = Duration::from_secs(2);
        let t = Instant::now();
        for _ in 0..20_000 {
            assert!(ancienne(f.clone(), d));
        }
        let a = t.elapsed();
        let t = Instant::now();
        for _ in 0..20_000 {
            assert!(fichier_existe(f.clone(), d));
        }
        eprintln!("20 000 sondes : un fil par appel {a:?}, groupe de fils {:?}", t.elapsed());
    }
}
