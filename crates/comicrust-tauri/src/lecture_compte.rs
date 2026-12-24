//! Avancement de lecture d'un compte sur la **base commune** du serveur (`<profil>/lecture-commune.db`).
//! Contrat : `docs/docker/API.md`, section 11.5.
//!
//! La base commune ne garde jamais ce qu'un compte lit. À chaque fiche lue dans la base, les quatre champs
//! de lecture (page courante, dernière page lue, date et nombre d'ouvertures) sont remplacés par ceux du
//! compte ([`LectureCompte::habiller`]) : filtres, tris, piles, listes et jauges suivent alors le compte.
//!
//! Un compte part de zéro, sauf l'administrateur qui **suit ComicRack** : il voit aussi ce qui est lu
//! dans ComicRack. Pour chaque livre, le dernier côté qui a changé donne la page courante et la date. Sa
//! ligne garde donc les valeurs de ComicRack vues à sa dernière lecture ici : si elles ont bougé depuis,
//! ComicRack a changé en dernier.
//!
//! SQLite seulement : fonctionne base commune arrêtée.

use comicrust_core::library::LibraryBook;
use rusqlite::{params, Connection};
use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

/// Fichier de l'avancement, dans le profil du compte.
pub const FICHIER: &str = "lecture-commune.db";

/// Les quatre champs de lecture d'une fiche.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Lecture {
    pub page: u32,
    /// Dernière page lue.
    pub derniere: u32,
    /// Date de la dernière ouverture (ISO 8601).
    pub ouvert: Option<String>,
    pub ouvertures: u32,
}

impl Lecture {
    pub fn de(b: &LibraryBook) -> Self {
        Lecture {
            page: b.current_page.unwrap_or(0),
            derniere: b.last_page_read.unwrap_or(0),
            // ComicRack écrit l'an 1 pour « jamais ouvert ».
            ouvert: b.opened.clone().filter(|d| !d.trim().is_empty() && !d.starts_with("0001-01-01")),
            ouvertures: b.open_count.unwrap_or(0),
        }
    }

    /// Remplace les champs de lecture de la fiche.
    pub fn poser(self, b: &mut LibraryBook) {
        b.current_page = (self.page > 0).then_some(self.page);
        b.last_page_read = (self.derniere > 0).then_some(self.derniere);
        b.opened = self.ouvert;
        b.open_count = (self.ouvertures > 0).then_some(self.ouvertures);
    }

    fn non_lu(&self) -> bool {
        self.page == 0 && self.derniere == 0
    }

    pub fn est_vide(&self) -> bool {
        *self == Lecture::default()
    }

    fn date(&self) -> Option<chrono::DateTime<chrono::FixedOffset>> {
        let d = self.ouvert.as_deref()?;
        let sans_fuseau = || Some(d.parse::<chrono::NaiveDateTime>().ok()?.and_utc().fixed_offset());
        chrono::DateTime::parse_from_rfc3339(d).ok().or_else(sans_fuseau)
    }

    /// Réunit deux avancements d'une même personne, comme l'import : la date la plus récente donne la page
    /// courante, la page la plus avancée est gardée.
    pub fn fusionner(&self, autre: &Lecture) -> Lecture {
        let recent = if autre.date() > self.date() || (self.ouvert.is_none() && self.non_lu()) { autre } else { self };
        Lecture {
            page: recent.page,
            derniere: self.derniere.max(autre.derniere),
            ouvert: recent.ouvert.clone(),
            ouvertures: self.ouvertures.max(autre.ouvertures),
        }
    }
}

/// Lecture faite ici, et ce que disait ComicRack à ce moment-là (compte qui le suit seulement).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ligne {
    pub lecture: Lecture,
    pub comicrack: Option<Lecture>,
}

impl Ligne {
    /// Avancement à montrer, `crack` étant l'état actuel de ComicRack.
    fn avec(&self, crack: &Lecture) -> Lecture {
        let ici = &self.lecture;
        // Ligne écrite avant de suivre ComicRack : seules les dates peuvent les départager.
        let comicrack_en_dernier = match &self.comicrack {
            Some(vu) => vu != crack,
            None => crack.date() > ici.date(),
        };
        let (dernier, autre) = if comicrack_en_dernier { (crack, ici) } else { (ici, crack) };
        Lecture {
            page: dernier.page,
            derniere: if dernier.non_lu() { 0 } else { dernier.derniere.max(autre.derniere) },
            ouvert: dernier.ouvert.clone().or_else(|| autre.ouvert.clone()),
            ouvertures: ici.ouvertures + crack.ouvertures,
        }
    }
}

/// Changement d'une ligne, pour « Annuler » (`avant` : `None`, livre jamais lu ici).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeltaLigne {
    pub id: String,
    pub avant: Option<Ligne>,
    pub apres: Option<Ligne>,
}

struct Interne {
    base: Connection,
    /// Identifiants en minuscules.
    lignes: HashMap<String, Ligne>,
    /// Compte qui suit ComicRack : avancement de ComicRack pour chaque livre lu là-bas.
    comicrack: HashMap<String, Lecture>,
}

/// Avancement d'un compte sur la base commune.
pub struct LectureCompte {
    interne: Mutex<Interne>,
    suit_comicrack: bool,
}

fn erreur(e: rusqlite::Error) -> String {
    format!("avancement de lecture ({FICHIER}) inaccessible : {e}")
}

fn cle(id: &str) -> String {
    id.trim().to_ascii_lowercase()
}

impl LectureCompte {
    /// Ouvre ou crée le fichier du compte dans `profil`.
    pub fn ouvrir(profil: &Path, suit_comicrack: bool) -> Result<Self, String> {
        let base = Connection::open(profil.join(FICHIER)).map_err(erreur)?;
        base.busy_timeout(Duration::from_secs(10)).map_err(erreur)?;
        base.execute_batch(
            "CREATE TABLE IF NOT EXISTS lectures (
                id TEXT PRIMARY KEY NOT NULL,
                page INTEGER NOT NULL, derniere INTEGER NOT NULL, ouvert TEXT, ouvertures INTEGER NOT NULL,
                cr_page INTEGER, cr_derniere INTEGER, cr_ouvert TEXT, cr_ouvertures INTEGER
            ) WITHOUT ROWID;",
        )
        .map_err(erreur)?;
        let lignes = {
            let mut q = base
                .prepare(
                    "SELECT id, page, derniere, ouvert, ouvertures, cr_page, cr_derniere, cr_ouvert, cr_ouvertures \
                     FROM lectures",
                )
                .map_err(erreur)?;
            let lues = q.query_map([], |r| {
                let comicrack = match r.get::<_, Option<u32>>(5)? {
                    Some(page) => Some(Lecture {
                        page,
                        derniere: r.get::<_, Option<u32>>(6)?.unwrap_or(0),
                        ouvert: r.get(7)?,
                        ouvertures: r.get::<_, Option<u32>>(8)?.unwrap_or(0),
                    }),
                    None => None,
                };
                let lecture =
                    Lecture { page: r.get(1)?, derniere: r.get(2)?, ouvert: r.get(3)?, ouvertures: r.get(4)? };
                Ok((r.get::<_, String>(0)?, Ligne { lecture, comicrack }))
            });
            lues.and_then(Iterator::collect).map_err(erreur)?
        };
        Ok(LectureCompte { interne: Mutex::new(Interne { base, lignes, comicrack: HashMap::new() }), suit_comicrack })
    }

    pub fn suit_comicrack(&self) -> bool {
        self.suit_comicrack
    }

    fn verrou(&self) -> MutexGuard<'_, Interne> {
        self.interne.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Remplace l'avancement des fiches telles que **lues dans la base** par celui du compte.
    pub fn habiller<'a>(&self, fiches: impl IntoIterator<Item = &'a mut LibraryBook>) {
        let mut g = self.verrou();
        for b in fiches {
            let id = cle(&b.id);
            if self.suit_comicrack {
                let l = Lecture::de(b);
                if l.est_vide() {
                    g.comicrack.remove(&id);
                } else {
                    g.comicrack.insert(id.clone(), l);
                }
            }
            self.actuelle(&g, &id).poser(b);
        }
    }

    fn actuelle(&self, g: &Interne, id: &str) -> Lecture {
        let crack = g.comicrack.get(id).cloned().unwrap_or_default();
        match g.lignes.get(id) {
            None => crack, // vide si le compte ne suit pas ComicRack
            Some(l) if self.suit_comicrack => l.avec(&crack),
            Some(l) => l.lecture.clone(),
        }
    }

    /// Avancement du compte pour un livre.
    pub fn lire(&self, id: &str) -> Lecture {
        self.actuelle(&self.verrou(), &cle(id))
    }

    /// Avancement de tous les livres lus, tel que le compte le voit.
    pub fn toutes(&self) -> Vec<(String, Lecture)> {
        let g = self.verrou();
        let mut ids: Vec<&String> = g.lignes.keys().chain(g.comicrack.keys()).collect();
        ids.sort();
        ids.dedup();
        ids.into_iter().map(|id| (id.clone(), self.actuelle(&g, id))).collect()
    }

    /// Fin d'une séance de lecture : page courante, page la plus loin vue, date ; une ouverture de plus.
    pub fn noter(&self, id: &str, page: u32, vue: u32, ouvert: &str) -> Result<Lecture, String> {
        let mut g = self.verrou();
        let id = cle(id);
        let avant = self.actuelle(&g, &id);
        let ouvertures = g.lignes.get(&id).map_or(0, |l| l.lecture.ouvertures) + 1;
        let derniere = avant.derniere.max(vue).max(page);
        let lecture = Lecture { page, derniere, ouvert: Some(ouvert.to_string()), ouvertures };
        self.ecrire(&mut g, vec![(id.clone(), lecture)])?;
        Ok(self.actuelle(&g, &id))
    }

    /// « Marquer comme lu / non lu » : `(identifiant, page courante, dernière page lue)`. Ni la date ni le
    /// nombre d'ouvertures ne changent.
    pub fn marquer(&self, livres: &[(String, u32, u32)]) -> Result<Vec<DeltaLigne>, String> {
        let mut g = self.verrou();
        let nouvelles = livres
            .iter()
            .map(|(id, page, derniere)| {
                let id = cle(id);
                let ici = g.lignes.get(&id).map(|l| l.lecture.clone()).unwrap_or_default();
                let lecture = Lecture { page: *page, derniere: *derniere, ..ici };
                (id, lecture)
            })
            .collect();
        self.ecrire(&mut g, nouvelles)
    }

    /// Reprend l'avancement d'une autre bibliothèque du même compte. Renvoie le nombre de livres.
    pub fn importer(&self, lectures: Vec<(String, Lecture)>) -> Result<usize, String> {
        let mut g = self.verrou();
        let mut nouvelles = Vec::new();
        for (id, l) in lectures {
            let id = cle(&id);
            let actuelle = self.actuelle(&g, &id);
            let fusion = actuelle.fusionner(&l);
            if fusion != actuelle {
                nouvelles.push((id, fusion));
            }
        }
        self.ecrire(&mut g, nouvelles).map(|d| d.len())
    }

    /// Donne un avancement aux seuls livres que ce compte n'a jamais ni lus, ni marqués ici.
    pub fn completer(&self, lectures: Vec<(String, Lecture)>) -> Result<usize, String> {
        let mut g = self.verrou();
        let nouvelles = lectures
            .into_iter()
            .map(|(id, l)| (cle(&id), l))
            .filter(|(id, l)| !l.est_vide() && !g.lignes.contains_key(id))
            .collect();
        self.ecrire(&mut g, nouvelles).map(|d| d.len())
    }

    /// Fixe l'avancement de ces livres (migration : ce que le compte voyait dans l'ancienne base).
    pub fn fixer(&self, lectures: Vec<(String, Lecture)>) -> Result<usize, String> {
        let mut g = self.verrou();
        let nouvelles = lectures.into_iter().map(|(id, l)| (cle(&id), l)).collect();
        self.ecrire(&mut g, nouvelles).map(|d| d.len())
    }

    /// Remet les lignes d'avant. Faux, sans rien changer, si l'une d'elles a changé depuis.
    pub fn annuler(&self, deltas: &[DeltaLigne]) -> Result<bool, String> {
        let mut g = self.verrou();
        if deltas.iter().any(|d| g.lignes.get(&d.id) != d.apres.as_ref()) {
            return Ok(false);
        }
        let lignes = deltas.iter().map(|d| (d.id.clone(), d.avant.clone())).collect();
        Self::enregistrer(&mut g, lignes)?;
        Ok(true)
    }

    fn ecrire(&self, g: &mut Interne, lectures: Vec<(String, Lecture)>) -> Result<Vec<DeltaLigne>, String> {
        let mut deltas = Vec::with_capacity(lectures.len());
        for (id, lecture) in lectures {
            let comicrack = if self.suit_comicrack {
                Some(g.comicrack.get(&id).cloned().unwrap_or_default())
            } else {
                // Gardées telles quelles : le compte peut suivre ComicRack de nouveau plus tard.
                g.lignes.get(&id).and_then(|l| l.comicrack.clone())
            };
            let avant = g.lignes.get(&id).cloned();
            deltas.push(DeltaLigne { id, avant, apres: Some(Ligne { lecture, comicrack }) });
        }
        Self::enregistrer(g, deltas.iter().map(|d| (d.id.clone(), d.apres.clone())).collect())?;
        Ok(deltas)
    }

    /// Tout ou rien : la mémoire ne change qu'une fois le fichier écrit.
    fn enregistrer(g: &mut Interne, lignes: Vec<(String, Option<Ligne>)>) -> Result<(), String> {
        let tx = g.base.transaction().map_err(erreur)?;
        for (id, ligne) in &lignes {
            match ligne {
                Some(Ligne { lecture: l, comicrack: c }) => tx.execute(
                    "INSERT OR REPLACE INTO lectures VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
                    params![
                        id,
                        l.page,
                        l.derniere,
                        l.ouvert,
                        l.ouvertures,
                        c.as_ref().map(|c| c.page),
                        c.as_ref().map(|c| c.derniere),
                        c.as_ref().and_then(|c| c.ouvert.clone()),
                        c.as_ref().map(|c| c.ouvertures)
                    ],
                ),
                None => tx.execute("DELETE FROM lectures WHERE id = ?1", [id]),
            }
            .map_err(erreur)?;
        }
        tx.commit().map_err(erreur)?;
        for (id, ligne) in lignes {
            match ligne {
                Some(l) => drop(g.lignes.insert(id, l)),
                None => drop(g.lignes.remove(&id)),
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: &str = "AAAAAAAA-0000-0000-0000-000000000001";

    /// Fiche telle que ComicRack l'enregistre.
    fn fiche(page: u32, derniere: u32, ouvert: &str) -> LibraryBook {
        LibraryBook {
            id: L.into(),
            page_count: Some(30),
            current_page: Some(page),
            last_page_read: Some(derniere),
            opened: Some(ouvert.into()).filter(|o: &String| !o.is_empty()),
            open_count: Some(2),
            ..Default::default()
        }
    }

    fn vue(l: &LectureCompte, mut b: LibraryBook) -> (u32, u32, Option<String>) {
        l.habiller([&mut b]);
        (b.current_page.unwrap_or(0), b.last_page_read.unwrap_or(0), b.opened)
    }

    const LUNDI: &str = "2026-12-21T10:00:00+01:00";
    const MARDI: &str = "2026-12-22T10:00:00+01:00";
    const JEUDI: &str = "2026-12-24T10:00:00+01:00";

    #[test]
    fn un_compte_ordinaire_part_de_zero_et_garde_sa_lecture() {
        let t = tempfile::tempdir().unwrap();
        let l = LectureCompte::ouvrir(t.path(), false).unwrap();
        assert_eq!(vue(&l, fiche(12, 20, LUNDI)), (0, 0, None), "rien de ComicRack");
        l.noter(L, 5, 7, MARDI).unwrap();
        assert_eq!(vue(&l, fiche(12, 20, JEUDI)), (5, 7, Some(MARDI.into())));
        // Relu plus loin en arrière : la page la plus avancée reste.
        assert_eq!(l.noter(&L.to_lowercase(), 2, 2, JEUDI).unwrap().derniere, 7);
        drop(l);
        let l = LectureCompte::ouvrir(t.path(), false).unwrap();
        assert_eq!((l.lire(L).page, l.lire(L).ouvertures), (2, 2), "relu du disque");
    }

    #[test]
    fn le_dernier_cote_qui_a_change_l_emporte() {
        let t = tempfile::tempdir().unwrap();
        let l = LectureCompte::ouvrir(t.path(), true).unwrap();
        // Lu dans ComicRack, puis ici.
        assert_eq!(vue(&l, fiche(12, 20, LUNDI)), (12, 20, Some(LUNDI.into())));
        l.noter(L, 3, 3, MARDI).unwrap();
        assert_eq!(vue(&l, fiche(12, 20, LUNDI)), (3, 20, Some(MARDI.into())), "page d'ici, plus loin de ComicRack");
        // Puis de nouveau dans ComicRack.
        assert_eq!(vue(&l, fiche(22, 22, JEUDI)), (22, 22, Some(JEUDI.into())));
        // « Non lu » ici, puis relecture dans ComicRack.
        l.marquer(&[(L.into(), 0, 0)]).unwrap();
        assert_eq!(vue(&l, fiche(22, 22, JEUDI)).1, 0);
        assert_eq!(vue(&l, fiche(4, 22, JEUDI)).0, 4);
        // « Non lu » dans ComicRack.
        l.noter(L, 9, 9, JEUDI).unwrap();
        assert_eq!(vue(&l, fiche(0, 0, JEUDI)).1, 0);
        // Rouvert : la même chose est relue du disque, sans que ComicRack ait bougé.
        l.noter(L, 6, 6, JEUDI).unwrap();
        drop(l);
        let l = LectureCompte::ouvrir(t.path(), true).unwrap();
        assert_eq!(vue(&l, fiche(0, 0, JEUDI)), (6, 6, Some(JEUDI.into())));
    }

    #[test]
    fn annuler_et_importer() {
        let t = tempfile::tempdir().unwrap();
        let l = LectureCompte::ouvrir(t.path(), false).unwrap();
        l.noter(L, 5, 5, MARDI).unwrap();
        let d = l.marquer(&[(L.into(), 29, 29)]).unwrap();
        assert_eq!((l.lire(L).derniere, l.lire(L).ouvert), (29, Some(MARDI.into())), "date inchangée");
        assert!(l.annuler(&d).unwrap());
        assert_eq!(l.lire(L).derniere, 5);
        assert!(!l.annuler(&d).unwrap(), "déjà changé : refusé");

        let ancien = Lecture { page: 9, derniere: 9, ouvert: Some(LUNDI.into()), ouvertures: 4 };
        assert_eq!(l.importer(vec![(L.into(), ancien.clone())]).unwrap(), 1);
        let f = l.lire(L);
        assert_eq!((f.page, f.derniere, f.ouvert.as_deref()), (5, 9, Some(MARDI)));
        assert_eq!(l.importer(vec![(L.into(), ancien)]).unwrap(), 0, "relancé : rien de plus");
    }
}
