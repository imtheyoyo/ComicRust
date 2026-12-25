//! Base ComicRust commune (version Docker) : cadre de la connexion ([`crate::db::Cadre`]) appliqué au
//! [`Store`]. Contrat : `docs/docker/API.md`, 11.4 et 11.5.
//!
//! Avec une table de correspondance, tout ce que rend le `Store` a ses chemins en forme du conteneur, et tout
//! ce qu'il reçoit est attendu sous cette forme ; la base garde la sienne (`\\SERVEUR\partage\...`) :
//! - un fichier inchangé garde son texte d'origine au caractère près ;
//! - un livre sans correspondance est rendu avec son texte d'origine et l'état
//!   [`SansCorrespondance`](crate::chemins::EtatChemin::SansCorrespondance) ;
//! - `missing` reste la marque enregistrée dans la base, commune à tous ; l'état constaté sur le disque est
//!   dans [`ComicDatabase::chemin`](crate::db::ComicDatabase::chemin).
//!
//! Sans table (application Windows, SQLite), rien n'est converti et le disque n'est pas consulté.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use unicode_normalization::UnicodeNormalization;

use super::conn::{Conn, Engine, Val};
use super::schema::{BOOKS, FOLDERS};
use super::Store;
use crate::chemins::{CheminLivre, Conversion, Correspondances, EtatChemin};
use crate::db::LECTURE_SEULE;
use crate::library::LibraryBook;
use crate::Error;

/// Fiche non enregistrée : son chemin n'a pas de forme dans la base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RefusChemin {
    pub id: String,
    /// Forme du conteneur.
    pub fichier: String,
    pub motif: String,
}

/// Chemins déjà convertis (texte de la base → conteneur) dont le fichier est présent.
pub(super) type Memoire = HashMap<String, String>;

/// Conversion des chemins pendant une opération du `Store`. Sans table : ne fait rien.
#[derive(Default)]
pub(super) struct Passe {
    conv: Option<Conversion>,
    pub memoire: Memoire,
}

impl Passe {
    pub fn nouvelle(table: Option<&Correspondances>, memoire: Memoire) -> Self {
        Self { conv: table.map(Correspondances::conversion), memoire }
    }

    pub fn active(&self) -> bool {
        self.conv.is_some()
    }

    /// Texte de la base → conteneur (inchangé sans correspondance).
    pub fn lire_texte(&mut self, base: &str) -> String {
        let Some(conv) = &mut self.conv else { return base.to_string() };
        if let Some(c) = self.memoire.get(base) {
            return c.clone();
        }
        let c = conv.convertir(base);
        let present = c.etat == EtatChemin::Present;
        let fichier = c.fichier.unwrap_or_else(|| base.to_string());
        if present {
            self.memoire.insert(base.to_string(), fichier.clone());
        }
        fichier
    }

    /// Met la fiche en forme du conteneur.
    pub fn lire(&mut self, livre: &mut LibraryBook) -> Option<CheminLivre> {
        let manquant = livre.missing;
        let chemin = self.conv.as_mut()?.convertir_livre(livre);
        livre.missing = manquant;
        chemin
    }

    pub fn lire_tous(&mut self, livres: &mut [LibraryBook]) {
        if self.active() {
            livres.iter_mut().for_each(|b| drop(self.lire(b)));
        }
    }

    /// Le texte `base` désigne-t-il ce fichier du conteneur ? Un chemin lu disque non monté garde la casse de la
    /// base : il reste le même livre une fois le disque revenu.
    fn designe(&mut self, base: &str, fichier: &str) -> bool {
        if base == fichier {
            return true;
        }
        let ici = self.lire_texte(base);
        let cle = |s: &str| s.nfc().collect::<String>().to_lowercase();
        ici == fichier || (cle(&ici) == cle(fichier) && std::fs::symlink_metadata(fichier).is_err())
    }

    /// Texte à écrire pour `nouveau`, `actuel` étant celui de la base.
    pub(super) fn texte(&mut self, actuel: Option<&str>, nouveau: &str) -> Result<String, String> {
        if let Some(a) = actuel {
            if self.designe(a, nouveau) {
                return Ok(a.to_string());
            }
        }
        match &mut self.conv {
            Some(conv) => Ok(conv.texte_a_ecrire(None, nouveau)?.unwrap_or_else(|| nouveau.to_string())),
            None => Ok(nouveau.to_string()),
        }
    }

    /// Met des fiches en forme de la base, juste avant leur écriture (dans la transaction). Celles qui ne
    /// peuvent pas l'être sont rendues à part.
    pub fn en_base(
        &mut self,
        conn: &mut Conn,
        livres: Vec<LibraryBook>,
    ) -> Result<(Vec<LibraryBook>, Vec<RefusChemin>), Error> {
        if !self.active() {
            return Ok((livres, Vec::new()));
        }
        let ids: Vec<&str> = livres.iter().map(|b| b.id.as_str()).collect();
        let actuels = textes(conn, &ids)?;
        let (mut bons, mut refus) = (Vec::with_capacity(livres.len()), Vec::new());
        for mut b in livres {
            if let Some(f) = b.file.take() {
                match self.texte(actuels.get(&b.id.to_ascii_lowercase()).map(String::as_str), &f) {
                    Ok(t) => b.file = Some(t),
                    Err(motif) => {
                        refus.push(RefusChemin { id: b.id, fichier: f, motif });
                        continue;
                    }
                }
            }
            bons.push(b);
        }
        Ok((bons, refus))
    }

    /// Comme [`en_base`](Self::en_base), pour une écriture qui doit être entière.
    pub fn en_base_tout(&mut self, conn: &mut Conn, livres: Vec<LibraryBook>) -> Result<Vec<LibraryBook>, Error> {
        let (livres, refus) = self.en_base(conn, livres)?;
        match refus.first() {
            Some(r) => Err(refus_chemin(&r.fichier, &r.motif)),
            None => Ok(livres),
        }
    }

    /// Convertit d'avance, **hors** de la transaction, les chemins qu'elle devra comparer : le premier accès à
    /// un NAS peut être long, et la transaction bloque les autres écritures. `ids` : `None` pour tous.
    pub fn preparer(&mut self, conn: &mut Conn, ids: Option<&[&str]>) -> Result<(), Error> {
        if !self.active() {
            return Ok(());
        }
        let textes: Vec<String> = match ids {
            Some(ids) => textes(conn, ids)?.into_values().collect(),
            None => tous_les_textes(conn)?,
        };
        textes.iter().for_each(|t| drop(self.lire_texte(t)));
        Ok(())
    }

    /// Dossier surveillé, texte de la base → conteneur. `None` : sans correspondance.
    fn lire_dossier(&mut self, base: &str) -> Option<String> {
        let conv = self.conv.as_mut()?;
        dossier_par_sonde(base, |f| conv.convertir(f).fichier)
    }
}

fn refus_chemin(fichier: &str, motif: &str) -> Error {
    Error::Database(format!("{fichier} ne peut pas être enregistré dans la bibliothèque commune : {motif}"))
}

/// Convertit un dossier : une ligne ne convertit que ce qui est **sous** son dossier, d'où un nom ajouté puis
/// retiré.
pub(super) fn dossier_par_sonde(chemin: &str, convertir: impl FnOnce(&str) -> Option<String>) -> Option<String> {
    let sep = |c| c == '/' || c == '\\';
    let joint = if chemin.contains('\\') { '\\' } else { '/' };
    let sonde = convertir(&format!("{}{joint}_", chemin.trim_end_matches(sep)))?;
    let tete = &sonde[..sonde.rfind(sep)?];
    // Racine : `/` et `X:\` gardent leur séparateur.
    let racine = tete.is_empty() || tete.ends_with(':');
    Some(if racine { sonde[..=tete.len()].to_string() } else { tete.to_string() })
}

/// Colonne `file` de ces livres (clé : identifiant en minuscules).
pub(super) fn textes(conn: &mut Conn, ids: &[&str]) -> Result<HashMap<String, String>, Error> {
    let mut out = HashMap::new();
    for lot in ids.chunks(200) {
        let marques = vec!["?"; lot.len()].join(",");
        let valeurs: Vec<Val> = lot.iter().map(|i| Val::Text(i.to_string())).collect();
        conn.query_each(&format!("SELECT `id`, `file` FROM {BOOKS} WHERE `id` IN ({marques})"), &valeurs, |l| {
            let mut l = l.into_iter().map(Val::into_text);
            if let (Some(Some(id)), Some(Some(f))) = (l.next(), l.next()) {
                out.insert(id.to_ascii_lowercase(), f);
            }
            Ok(())
        })?;
    }
    Ok(out)
}

/// Colonne `file` de tous les livres.
pub(super) fn tous_les_textes(conn: &mut Conn) -> Result<Vec<String>, Error> {
    let mut out = Vec::new();
    conn.query_each(&format!("SELECT `file` FROM {BOOKS} WHERE `file` IS NOT NULL"), &[], |l| {
        out.extend(l.into_iter().next().and_then(Val::into_text));
        Ok(())
    })?;
    Ok(out)
}

/// Dossiers de la base, triés, sans doublon.
fn dossiers_bruts(conn: &mut Conn) -> Result<Vec<String>, Error> {
    let lignes = conn.query(&format!("SELECT `path` FROM {FOLDERS}"), &[])?;
    let mut d: Vec<String> = lignes.into_iter().filter_map(|l| l.into_iter().next()?.into_text()).collect();
    d.sort();
    d.dedup();
    Ok(d)
}

impl Store {
    /// `Store` sans cadre sur une connexion déjà ouverte.
    pub(super) fn brut(conn: Conn) -> Self {
        Store { conn, table: None, lecture_seule: false, memoire: None }
    }

    /// Transaction d'écriture. En lecture seule, refus lisible avant celui du serveur MySQL.
    pub(super) fn ecrire<T>(&mut self, f: impl FnOnce(&mut Conn) -> Result<T, Error>) -> Result<T, Error> {
        self.exiger_ecriture()?;
        self.conn.write_tx(f)
    }

    pub(super) fn exiger_ecriture(&self) -> Result<(), Error> {
        if self.lecture_seule {
            return Err(Error::Database(LECTURE_SEULE.into()));
        }
        Ok(())
    }

    pub fn lecture_seule(&self) -> bool {
        self.lecture_seule
    }

    /// Conversion pour une opération. Pendant une analyse, les chemins déjà convertis resservent ; à rendre
    /// par [`rendre`](Self::rendre).
    pub(super) fn passe(&mut self) -> Passe {
        let memoire = self.memoire.as_mut().map(std::mem::take).unwrap_or_default();
        Passe::nouvelle(self.table.as_ref(), memoire)
    }

    pub(super) fn rendre(&mut self, passe: Passe) {
        if let Some(m) = &mut self.memoire {
            *m = passe.memoire;
        }
    }

    /// Ce chemin (forme du conteneur) pourra-t-il être enregistré ? À appeler avant de déplacer un fichier :
    /// `Err` en lecture seule, sans correspondance ou pour un nom interdit sous Windows.
    pub fn verifier_chemin(&mut self, fichier: &str) -> Result<(), Error> {
        self.exiger_ecriture()?;
        self.passe().texte(None, fichier).map(drop).map_err(|m| refus_chemin(fichier, &m))
    }

    /// Dossiers surveillés enregistrés dans la base commune mais qu'aucune correspondance ne couvre, en forme
    /// de la base (à ne montrer qu'à un administrateur). Vide sans table.
    pub fn dossiers_sans_correspondance(&mut self) -> Result<Vec<String>, Error> {
        if self.table.is_none() {
            return Ok(Vec::new());
        }
        let mut passe = self.passe();
        Ok(dossiers_bruts(&mut self.conn)?.into_iter().filter(|d| passe.lire_dossier(d).is_none()).collect())
    }

    /// [`Store::folders`] : dossiers convertis ; ceux sans correspondance sont omis.
    pub(super) fn dossiers_lus(&mut self) -> Result<Vec<PathBuf>, Error> {
        let bruts = dossiers_bruts(&mut self.conn)?;
        if self.table.is_none() {
            return Ok(bruts.into_iter().map(PathBuf::from).collect());
        }
        let mut passe = self.passe();
        let mut d: Vec<String> = bruts.iter().filter_map(|d| passe.lire_dossier(d)).collect();
        d.sort();
        d.dedup();
        Ok(d.into_iter().map(PathBuf::from).collect())
    }

    /// Textes à enregistrer pour ces dossiers (forme du conteneur) : ceux de la base sont gardés tels quels,
    /// même écrits de plusieurs façons, ainsi que ceux sans correspondance, invisibles d'ici.
    pub(super) fn dossiers_a_ecrire(&mut self, voulus: Vec<String>) -> Result<Vec<String>, Error> {
        if self.table.is_none() {
            return Ok(voulus);
        }
        let mut passe = self.passe();
        let mut out = Vec::new();
        let mut couverts = HashSet::new();
        for brut in dossiers_bruts(&mut self.conn)? {
            match passe.lire_dossier(&brut) {
                Some(d) if !voulus.contains(&d) => {}
                d => {
                    couverts.extend(d);
                    out.push(brut);
                }
            }
        }
        for v in voulus.into_iter().filter(|v| !couverts.contains(v)) {
            let mut motif = String::new();
            let texte = dossier_par_sonde(&v, |f| passe.texte(None, f).map_err(|m| motif = m).ok());
            out.push(texte.ok_or_else(|| refus_chemin(&v, &motif))?);
        }
        Ok(out)
    }

    /// Fiches que l'analyse peut suivre : le chemin d'un livre sans correspondance n'existe jamais ici, il
    /// serait pris pour un fichier déplacé.
    pub(super) fn suivis<'a>(&self, livres: &'a [LibraryBook]) -> std::borrow::Cow<'a, [LibraryBook]> {
        let ici = |b: &LibraryBook| b.file.as_deref().is_none_or(|f| f.starts_with('/'));
        if self.table.is_none() || livres.iter().all(ici) {
            return livres.into();
        }
        livres.iter().filter(|b| ici(b)).cloned().collect::<Vec<_>>().into()
    }
}

/// Condition « le fichier en base est encore celui que l'analyse a vu », pour un `UPDATE`.
pub(super) fn condition_fichier(passe: &mut Passe, actuel: Option<&String>, vu: &str) -> (String, Vec<Val>) {
    let texte = match actuel {
        _ if !passe.active() => vu,
        Some(a) if passe.designe(a, vu) => a,
        _ => return (" AND 1 = 0".into(), Vec::new()),
    };
    (" AND `file` = ?".into(), vec![Val::Text(texte.to_string())])
}

/// Instruction d'ajout d'un dossier surveillé, et nombre de fois où son chemin y figure.
pub(super) fn ajout_dossier(moteur: Engine) -> (String, usize) {
    match moteur {
        Engine::Sqlite => (format!("INSERT OR IGNORE INTO {FOLDERS} (`path`) VALUES (?)"), 1),
        Engine::MySql => (format!("INSERT IGNORE INTO {FOLDERS} (`path_hash`, `path`) VALUES (SHA2(?, 256), ?)"), 2),
    }
}
