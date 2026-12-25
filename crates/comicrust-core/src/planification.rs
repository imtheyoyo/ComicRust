//! Quand refaire un travail périodique (serveur : analyse automatique des dossiers).
//!
//! Calculs seuls, sans horloge : l'appelant donne l'heure, en secondes depuis 1970. L'heure de la journée est celle du
//! fuseau local (`TZ`, ou celui du système), changements d'heure compris.

use chrono::{DateTime, Days, Local, LocalResult, NaiveDateTime, NaiveTime, SecondsFormat, TimeDelta, TimeZone};

/// Rythme choisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Rythme {
    #[default]
    Jamais,
    /// Toutes les `n` heures.
    Heures(u32),
    /// Chaque jour, à cette heure locale.
    Quotidien { heure: u32, minute: u32 },
}

impl Rythme {
    /// Prochain passage après `depuis` (dernier passage, ou moment du réglage). Peut être dans le passé : des passages
    /// manqués ne comptent alors que pour un, puisque le suivant se calcule depuis celui qui les rattrape.
    pub fn suivant(self, depuis: i64) -> Option<i64> {
        self.suivant_dans(&Local, depuis)
    }

    fn suivant_dans<Z: TimeZone>(self, fuseau: &Z, depuis: i64) -> Option<i64> {
        match self {
            Rythme::Jamais => None,
            Rythme::Heures(n) => Some(depuis + 3600 * i64::from(n.max(1))),
            Rythme::Quotidien { heure, minute } => {
                let heure = NaiveTime::from_hms_opt(heure, minute, 0)?;
                let jour = fuseau.timestamp_opt(depuis, 0).single()?.date_naive();
                (0..3)
                    .filter_map(|n| instant(fuseau, jour.checked_add_days(Days::new(n))?.and_time(heure)))
                    .find(|t| *t > depuis)
            }
        }
    }
}

/// Instant de cette heure locale. Heure sautée au passage à l'heure d'été : la première qui existe ensuite. Heure
/// répétée au retour à l'heure d'hiver : la première des deux.
fn instant<Z: TimeZone>(fuseau: &Z, locale: NaiveDateTime) -> Option<i64> {
    // Aucun changement d'heure ne saute plus d'une journée.
    (0..=24 * 60).find_map(|n| match fuseau.from_local_datetime(&(locale + TimeDelta::minutes(n))) {
        LocalResult::Single(t) => Some(t.timestamp()),
        // L'ordre rendu par `Local` n'est pas toujours chronologique.
        LocalResult::Ambiguous(a, b) => Some(a.timestamp().min(b.timestamp())),
        LocalResult::None => None,
    })
}

/// Secondes depuis 1970, maintenant.
pub fn maintenant() -> i64 {
    chrono::Utc::now().timestamp()
}

/// Date ISO 8601 en heure locale, avec son décalage (`2027-01-05T03:30:00+01:00`).
pub fn iso_locale(secondes: i64) -> Option<String> {
    let t: DateTime<Local> = Local.timestamp_opt(secondes, 0).single()?;
    Some(t.to_rfc3339_opts(SecondsFormat::Secs, false))
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::FixedOffset;

    fn secondes(iso: &str) -> i64 {
        DateTime::parse_from_rfc3339(iso).unwrap().timestamp()
    }

    #[test]
    fn rythmes() {
        let paris = FixedOffset::east_opt(3600).unwrap();
        let t = |r: Rythme, d: &str| r.suivant_dans(&paris, secondes(d));
        let q = Rythme::Quotidien { heure: 3, minute: 30 };
        assert_eq!(t(Rythme::Jamais, "2027-01-05T00:00:00+01:00"), None);
        assert_eq!(t(Rythme::Heures(6), "2027-01-05T20:00:00+01:00"), Some(secondes("2027-01-06T02:00:00+01:00")));
        assert_eq!(t(q, "2027-01-05T03:29:59+01:00"), Some(secondes("2027-01-05T03:30:00+01:00")));
        // Le passage de 3 h 30 n'est pas refait le même jour.
        assert_eq!(t(q, "2027-01-05T03:30:00+01:00"), Some(secondes("2027-01-06T03:30:00+01:00")));
        // 0 h 10 à Paris, encore la veille en temps universel.
        assert_eq!(t(q, "2027-01-04T23:10:00Z"), Some(secondes("2027-01-05T03:30:00+01:00")));
    }

    /// Relance ce test avec `TZ` : le fuseau vient de l'environnement, comme dans le conteneur.
    #[cfg(unix)]
    #[test]
    fn changements_d_heure_du_fuseau_tz() {
        const MARQUE: &str = "COMICRUST_ESSAI_FUSEAU";
        if std::env::var_os(MARQUE).is_none() {
            let nom = "planification::tests::changements_d_heure_du_fuseau_tz";
            let r = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", nom, "--nocapture"])
                .envs([("TZ", "Europe/Paris"), (MARQUE, "1")])
                .output()
                .unwrap();
            let texte = String::from_utf8_lossy(&r.stdout).into_owned() + &String::from_utf8_lossy(&r.stderr);
            assert!(r.status.success() && texte.contains("1 passed"), "{texte}");
            return;
        }
        let q = Rythme::Quotidien { heure: 2, minute: 30 };
        let t = |d: &str| iso_locale(q.suivant(secondes(d)).unwrap()).unwrap();
        // 28 mars 2027 : 2 h devient 3 h, 2 h 30 n'existe pas.
        assert_eq!(t("2027-03-27T12:00:00+01:00"), "2027-03-28T03:00:00+02:00");
        assert_eq!(t("2027-03-28T03:00:00+02:00"), "2027-03-29T02:30:00+02:00");
        // 31 octobre 2027 : 3 h redevient 2 h, 2 h 30 existe deux fois et ne compte qu'une.
        assert_eq!(t("2027-10-30T12:00:00+02:00"), "2027-10-31T02:30:00+02:00");
        assert_eq!(t("2027-10-31T02:30:00+02:00"), "2027-11-01T02:30:00+01:00");
        // Toutes les 6 heures : 6 vraies heures.
        assert_eq!(Rythme::Heures(6).suivant(0), Some(21600));
    }
}
