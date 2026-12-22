//! Limitation des essais de mot de passe : par adresse, et par couple adresse / identifiant (un
//! poste ne peut donc pas verrouiller le compte vu d'un autre poste). Chaque essai est compté
//! **avant** la vérification (les essais simultanés ne passent pas) ; une réussite remet à zéro.

use std::collections::HashMap;
use std::net::{IpAddr, Ipv6Addr};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

const ESSAIS_COUPLE: u32 = 5;
const ESSAIS_ADRESSE: u32 = 20;
const ATTENTE_BASE: u64 = 5;
const ATTENTE_MAX: u64 = 900;
const OUBLI: Duration = Duration::from_secs(3600);
const ENTREES_MAX: usize = 10_000;

struct Etat {
    essais: u32,
    bloque_jusqu_a: Instant,
    dernier: Instant,
}

#[derive(Default)]
pub struct Limite(Mutex<HashMap<String, Etat>>);

/// Adresse regroupée : un abonné IPv6 dispose de tout son préfixe /64.
pub fn reseau(adresse: IpAddr) -> IpAddr {
    match adresse.to_canonical() {
        IpAddr::V6(a) => IpAddr::V6(Ipv6Addr::from_bits(a.to_bits() & !u128::from(u64::MAX))),
        v4 => v4,
    }
}

impl Limite {
    fn verrou(&self) -> MutexGuard<'_, HashMap<String, Etat>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn cles(adresse: IpAddr, identifiant: &str) -> [(String, u32); 2] {
        let adresse = reseau(adresse);
        let id: String = identifiant.trim().to_ascii_lowercase().chars().take(64).collect();
        [(format!("{adresse}"), ESSAIS_ADRESSE), (format!("{adresse} {id}"), ESSAIS_COUPLE)]
    }

    /// Compte un essai ; `Err(secondes)` s'il faut attendre.
    pub fn tenter(&self, adresse: IpAddr, identifiant: &str) -> Result<(), u64> {
        let maintenant = Instant::now();
        let mut g = self.verrou();
        if g.len() >= ENTREES_MAX {
            g.retain(|_, e| maintenant.duration_since(e.dernier) < OUBLI);
            if g.len() >= ENTREES_MAX {
                // Toujours pleine : le dixième le plus ancien s'en va, personne n'est refusé pour cela.
                let mut dates: Vec<Instant> = g.values().map(|e| e.dernier).collect();
                let (_, limite, _) = dates.select_nth_unstable(ENTREES_MAX / 10);
                let limite = *limite;
                g.retain(|_, e| e.dernier > limite);
            }
        }
        let cles = Self::cles(adresse, identifiant);
        // Déjà bloqué : l'essai n'est pas compté.
        for (cle, _) in &cles {
            if let Some(e) = g.get(cle) {
                if e.bloque_jusqu_a > maintenant {
                    return Err((e.bloque_jusqu_a - maintenant).as_secs() + 1);
                }
            }
        }
        for (cle, seuil) in cles {
            let e = g.entry(cle).or_insert(Etat { essais: 0, bloque_jusqu_a: maintenant, dernier: maintenant });
            if maintenant.duration_since(e.dernier) >= OUBLI {
                e.essais = 0;
            }
            e.essais += 1;
            e.dernier = maintenant;
            // Seuil atteint : cet essai est vérifié, les suivants attendent (délai croissant).
            if e.essais >= seuil {
                let n = (e.essais - seuil).min(16);
                e.bloque_jusqu_a = maintenant + Duration::from_secs((ATTENTE_BASE << n).min(ATTENTE_MAX));
            }
        }
        Ok(())
    }

    pub fn reussite(&self, adresse: IpAddr, identifiant: &str) {
        let mut g = self.verrou();
        for (cle, _) in Self::cles(adresse, identifiant) {
            g.remove(&cle);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bloque_apres_cinq_essais_sans_toucher_les_autres_postes() {
        let l = Limite::default();
        let a: IpAddr = "10.0.0.1".parse().unwrap();
        let b: IpAddr = "10.0.0.2".parse().unwrap();
        for _ in 0..5 {
            assert!(l.tenter(a, "x").is_ok());
        }
        assert!(l.tenter(a, "X ").unwrap_err() >= 1);
        assert!(l.tenter(b, "x").is_ok());
        l.reussite(a, "x");
        assert!(l.tenter(a, "x").is_ok());
    }

    #[test]
    fn ipv6_regroupee_par_64() {
        let l = Limite::default();
        for i in 0..5 {
            assert!(l.tenter(format!("2001:db8:1:2::{i}").parse().unwrap(), "x").is_ok());
        }
        assert!(l.tenter("2001:db8:1:2:ffff::1".parse().unwrap(), "x").is_err());
        assert!(l.tenter("2001:db8:1:3::1".parse().unwrap(), "x").is_ok());
        // IPv4 vue à travers une prise IPv6 : même adresse que l'IPv4.
        for _ in 0..5 {
            assert!(l.tenter("::ffff:10.0.0.9".parse().unwrap(), "x").is_ok());
        }
        assert!(l.tenter("10.0.0.9".parse().unwrap(), "x").is_err());
    }

    #[test]
    fn table_pleine_evince_les_plus_anciennes() {
        let l = Limite::default();
        for i in 0..20_000u32 {
            assert!(l.tenter(IpAddr::V4((0x0b00_0000 + i).into()), "x").is_ok(), "{i}");
        }
        assert!(l.verrou().len() <= ENTREES_MAX + 1);
    }
}
