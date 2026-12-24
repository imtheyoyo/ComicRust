//! Fusion d'une bibliothèque ComicRack dans une base qui contient déjà des livres : dans une copie du fichier
//! SQLite, ou sur place dans MySQL.
//!
//! **Rien de ce qui est déjà là ne change** : un livre présent (même identifiant, sinon même fichier) garde son
//! identifiant, sa fiche et sa place dans les listes ; une liste présente reste telle quelle. Seuls les livres et
//! les listes inconnus sont ajoutés, et une liste ajoutée désigne le livre gardé. Seule exception, si l'avancement
//! est demandé : un livre jamais lu dans la base prend celui de ComicRack.
//!
//! Ce n'est pas la règle de [`Store::import_comicrack`] (application Windows), où la fiche de ComicRack l'emporte.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::lignes::{identifiant, Empreinte, Ligne, Table, COMPTEUR, LOT};
use super::source::{ligne_liste, Contenu, Convertisseur, Lecture, Remarques};
use super::{
    a_ete_lu, dossiers_convertis, point, rangs_lecture, valider_repere, Avancement, Chantier, Cible, Compte, Demande,
    Doublons, ErreurCopie, Etape, Nature, Rapport, Rapprochement, Suivi,
};
use crate::library::LibraryBook;
use crate::lists_edit::ListRow;
use crate::scanner::path_key;
use crate::store::conn::{Conn, Val};
use crate::store::import::{plan_folders, read_list_rows, rewrite_paths};
use crate::store::schema::{self, BOOKS};
use crate::store::Store;
use crate::Error;

/// Ce que la base contenait, ou ce qui doit s'y ajouter.
struct Fiche {
    compteur: Val,
    /// Tout sauf le compteur, l'avancement et « manquant », qu'une analyse peut changer à tout moment.
    fond: Empreinte,
    avancement: Empreinte,
    lu: bool,
    /// Clé de comparaison du chemin.
    cle: Option<String>,
}

struct Outils {
    table: Table,
    lecture: [usize; 4],
    rang_fichier: usize,
}

impl Outils {
    fn nouveau() -> Self {
        let table = Table::livres();
        Self { lecture: rangs_lecture(&table), rang_fichier: table.rang("file"), table }
    }

    fn fiche(&self, l: &Ligne) -> Fiche {
        let t = &self.table;
        let ignore = [COMPTEUR, t.rang("missing")];
        Fiche {
            compteur: l[COMPTEUR].clone(),
            fond: t.empreinte_de(l, |i| !ignore.contains(&i) && !self.lecture.contains(&i)),
            avancement: t.empreinte_de(l, |i| self.lecture.contains(&i)),
            lu: a_ete_lu(l, &self.lecture),
            cle: l[self.rang_fichier].clone().into_text().as_deref().and_then(cle_fichier),
        }
    }

    fn lire(&self, conn: &mut Conn, mut f: impl FnMut(String, Ligne)) -> Result<(), ErreurCopie> {
        let Some((lecteur, _)) = self.table.lecteur(conn)? else { return Ok(()) };
        lecteur.pages(conn, |lignes| {
            for mut l in lignes {
                self.table.canoniser(&mut l);
                f(identifiant(&l), l);
            }
            Ok(())
        })
    }
}

fn cle_fichier(f: &str) -> Option<String> {
    (!f.trim().is_empty()).then(|| path_key(f))
}

/// Livres de la base, par identifiant (minuscules) et par fichier.
#[derive(Default)]
struct Presents {
    ids: HashMap<String, String>,
    fichiers: HashMap<String, String>,
}

impl Presents {
    fn noter(&mut self, id: String, cle: Option<String>) {
        if let Some(c) = cle {
            self.fichiers.entry(c).or_insert_with(|| id.clone());
        }
        self.ids.insert(id.to_ascii_lowercase(), id);
    }

    /// Livre de la base qui est déjà `b`.
    fn garde(&self, b: &LibraryBook) -> Option<&String> {
        let par_fichier = || self.fichiers.get(&b.file.as_deref().and_then(cle_fichier)?);
        self.ids.get(&b.id.to_ascii_lowercase()).or_else(par_fichier)
    }
}

/// Ce que ComicRack apporte, chemins convertis.
struct Apport {
    livres: Vec<LibraryBook>,
    sans_correspondance: usize,
    existants: Vec<PathBuf>,
    /// Dossiers surveillés à ajouter.
    nouveaux: Vec<PathBuf>,
    nb_dossiers: usize,
}

impl Apport {
    fn lire(
        d: &Demande,
        source: &mut Lecture,
        existants: Vec<PathBuf>,
        rem: &mut Remarques,
        mut suivre: impl FnMut(usize) -> Result<(), ErreurCopie>,
    ) -> Result<Self, ErreurCopie> {
        let mut conv = Convertisseur::nouveau(&d.chemins);
        let mut livres = Vec::with_capacity(source.livres);
        let (mut ecartees, mut sans) = (Vec::new(), 0);
        source.livres_comicrack(
            |m| ecartees.push(m),
            |lot| {
                let n = lot.len();
                for mut b in lot {
                    sans += usize::from(!conv.livre(&mut b));
                    livres.push(Cow::Owned(b));
                }
                suivre(n)
            },
        )?;
        rem.ecarter(ecartees);
        let dossiers = if d.dossiers { source.dossiers.clone() } else { Vec::new() };
        let dossiers = dossiers_convertis(&dossiers, &mut conv, rem);
        let voulus: Vec<PathBuf> = dossiers.iter().map(PathBuf::from).collect();
        let nouveaux = plan_folders(&existants, voulus, &mut rem.avertissements);
        // Un même dossier écrit autrement est ramené à sa forme surveillée : le livre déjà présent est reconnu.
        let surveilles: Vec<PathBuf> = existants.iter().chain(&nouveaux).cloned().collect();
        rewrite_paths(&mut livres, &surveilles, &mut rem.avertissements);
        let livres = livres.into_iter().map(Cow::into_owned).collect();
        Ok(Self { livres, sans_correspondance: sans, existants, nouveaux, nb_dossiers: dossiers.len() })
    }
}

/// Livres de ComicRack déjà dans la base, sans rien écrire. `copie` : dans la copie en attente de bascule, au
/// lieu de la base elle-même.
pub(super) fn rapprocher(d: &Demande, copie: bool) -> Result<Rapprochement, ErreurCopie> {
    let mut conn = match &d.cible {
        Cible::MySql(c) => super::mysql_lecture(c)?,
        Cible::Fichier(p) => {
            let p = if copie { super::provisoire(p) } else { p.clone() };
            if !p.exists() {
                let livres = Lecture::ouvrir(&d.source)?.livres;
                return Ok(Rapprochement { ajoutes: livres, ..Default::default() });
            }
            super::sqlite_lecture(&p)?
        }
    };
    let outils = Outils::nouveau();
    let mut presents = Presents::default();
    outils.lire(&mut conn, |id, l| {
        let cle = l[outils.rang_fichier].clone().into_text().as_deref().and_then(cle_fichier);
        presents.noter(id, cle);
    })?;
    let existants = Contenu::lire(&mut conn)?.dossiers.into_iter().map(PathBuf::from).collect();
    drop(conn);
    let mut source = Lecture::ouvrir(&d.source)?;
    let apport = Apport::lire(d, &mut source, existants, &mut Remarques::default(), |_| Ok(()))?;
    let mut r = Rapprochement::default();
    for b in &apport.livres {
        match presents.garde(b) {
            Some(id) => {
                r.conserves += 1;
                r.ids.insert(b.id.to_ascii_lowercase(), id.clone());
            }
            None => r.ajoutes += 1,
        }
    }
    Ok(r)
}

/// Dans la copie du fichier, qui porte le repère.
pub(super) fn dans_une_copie(
    d: &Demande,
    chantier: Chantier,
    source: &mut Lecture,
    suivi: &Suivi,
) -> Result<Rapport, ErreurCopie> {
    let Chantier { conn, repere, reprise, paquet, verrou } = chantier;
    let (mut rapport, conn) = fusionner(d, conn, paquet, source, suivi)?;
    let mut chantier = Chantier { conn, repere, reprise, paquet, verrou };
    rapport.a_basculer = true;
    if rapport.reussie {
        let etat = Contenu::lire(&mut chantier.conn)?.etat;
        valider_repere(&mut chantier, etat)?;
    }
    Ok(rapport)
}

/// Dans la base MySQL elle-même : elle reste utilisable pendant et après, même interrompue.
pub(super) fn sur_place(
    d: &Demande,
    conn: Conn,
    paquet: usize,
    source: &mut Lecture,
    suivi: &Suivi,
) -> Result<Rapport, ErreurCopie> {
    Ok(fusionner(d, conn, paquet, source, suivi)?.0)
}

/// Remplace, dans une liste de lecture, les identifiants de ComicRack par ceux des livres gardés.
fn redesigner(xml: &str, gardes: &HashMap<String, String>) -> String {
    const DEBUT: &str = "<guid>";
    const FIN: &str = "</guid>";
    let mut sortie = String::with_capacity(xml.len());
    let mut vus: HashSet<String> = HashSet::new();
    let mut reste = xml;
    while let Some(i) = reste.find(DEBUT) {
        let Some(n) = reste[i..].find(FIN) else { break };
        let id = reste[i + DEBUT.len()..i + n].trim();
        sortie.push_str(&reste[..i]);
        let garde = gardes.get(&id.to_ascii_lowercase());
        // Deux fiches de ComicRack pour un même fichier : un seul livre ici, une seule place.
        if vus.insert(garde.map_or(id, String::as_str).to_ascii_lowercase()) || garde.is_none() {
            sortie.push_str(&format!("{DEBUT}{}{FIN}", garde.map_or(id, String::as_str)));
        }
        reste = &reste[i + n + FIN.len()..];
    }
    sortie.push_str(reste);
    sortie
}

/// Ajoute des listes après celles de leur dossier. Les identifiants déjà pris ne sont pas dans `listes`.
fn ajouter_listes(conn: &mut Conn, listes: &mut [ListRow], paquet: usize) -> Result<Vec<(String, String)>, Error> {
    let parent = |p: &Option<String>| p.as_ref().map(|p| p.to_ascii_lowercase());
    let mut suite: HashMap<Option<String>, i64> = HashMap::new();
    for r in read_list_rows(conn)? {
        let n = suite.entry(parent(&r.parent)).or_default();
        *n = (*n).max(r.position + 1);
    }
    for r in listes.iter_mut() {
        r.position += suite.get(&parent(&r.parent)).copied().unwrap_or(0);
    }
    let lignes: Vec<Ligne> = listes.iter().cloned().map(ligne_liste).collect();
    let mut refus = Vec::new();
    let table = Table::listes();
    for lot in lignes.chunks(LOT) {
        refus.extend(table.inserer(conn, lot, paquet)?);
    }
    schema::bump(conn, "lists_counter")?;
    Ok(refus)
}

fn fusionner(
    d: &Demande,
    conn: Conn,
    paquet: usize,
    source: &mut Lecture,
    suivi: &Suivi,
) -> Result<(Rapport, Conn), ErreurCopie> {
    let outils = Outils::nouveau();
    let mut rem = Remarques::default();
    let avec = d.avancement == Avancement::Avec;
    suivi.passer(Etape::Lecture, source.livres);

    // Ce que la base contient déjà.
    let mut store = Store::brut(conn);
    let mut avant: HashMap<String, Fiche> = HashMap::new();
    let mut presents = Presents::default();
    outils.lire(&mut store.conn, |id, l| {
        let f = outils.fiche(&l);
        presents.noter(id.clone(), f.cle.clone());
        avant.insert(id.to_ascii_lowercase(), f);
    })?;
    let listes_avant = store.list_rows()?.rows;
    let existants = store.folders()?;
    point()?;

    let apport = Apport::lire(d, source, existants, &mut rem, |n| suivi.avancer(n))?;
    source.conn = None;
    let mut listes = if d.listes { source.listes_comicrack(&mut rem.avertissements)? } else { Vec::new() };
    if d.listes && source.sans_xml() {
        rem.avertissements.push("ComicDb.xml non fourni : ni listes ni dossiers copiés".into());
    }
    let Apport { livres, sans_correspondance, existants, nouveaux, nb_dossiers } = apport;
    if !nouveaux.is_empty() {
        let tous: Vec<PathBuf> = existants.iter().chain(&nouveaux).cloned().collect();
        store.set_folders(&tous)?;
    }
    point()?;

    // Livres déjà là d'un côté, à ajouter de l'autre.
    let total_source = livres.len();
    let mut gardes: HashMap<String, String> = HashMap::new();
    let mut a_lire: Vec<(String, Ligne)> = Vec::new();
    let mut neufs: Vec<Ligne> = Vec::new();
    let (mut conserves, mut lectures) = (0, 0);
    for b in &livres {
        let mut l = ligne(&outils.table, b);
        let lu = a_ete_lu(&l, &outils.lecture);
        let Some(id) = presents.garde(b) else {
            if !avec {
                outils.lecture.iter().for_each(|&r| l[r] = Val::Null);
            }
            lectures += usize::from(lu);
            neufs.push(l);
            continue;
        };
        conserves += 1;
        gardes.insert(b.id.to_ascii_lowercase(), id.clone());
        let jamais_lu = avant.get_mut(&id.to_ascii_lowercase()).filter(|f| !f.lu);
        if let Some(f) = jamais_lu.filter(|_| lu && avec) {
            f.lu = true;
            f.avancement = outils.fiche(&l).avancement;
            lectures += 1;
            a_lire.push((id.clone(), l));
        }
    }
    drop(livres);

    suivi.passer(Etape::Copie, neufs.len() + a_lire.len());
    let mut attendus: HashMap<String, Fiche> = HashMap::with_capacity(neufs.len());
    let mut refus = Vec::new();
    for lot in neufs.chunks_mut(LOT) {
        refus.extend(store.ecrire(|conn| {
            let compteur = schema::bump(conn, "update_counter")?;
            lot.iter_mut().for_each(|l| l[COMPTEUR] = Val::Int(compteur));
            outils.table.inserer(conn, lot, paquet)
        })?);
        attendus.extend(lot.iter().map(|l| (identifiant(l).to_ascii_lowercase(), outils.fiche(l))));
        point()?;
        suivi.avancer(lot.len())?;
    }
    let ajoutes = neufs.len() - refus.len();
    drop(neufs);
    for lot in a_lire.chunks(LOT) {
        store.ecrire(|conn| {
            let compteur = schema::bump(conn, "update_counter")?;
            for (id, l) in lot {
                let mut valeurs: Vec<Val> = outils.lecture.iter().map(|&r| l[r].clone()).collect();
                valeurs.extend([Val::Int(compteur), Val::Text(id.clone())]);
                conn.exec(
                    &format!(
                        "UPDATE {BOOKS} SET {}, `update_counter` = ? WHERE `id` = ?",
                        super::COLONNES_LECTURE.map(|c| format!("`{c}` = ?")).join(", ")
                    ),
                    &valeurs,
                )?;
            }
            Ok(())
        })?;
        point()?;
        suivi.avancer(lot.len())?;
    }
    let changes: HashSet<String> = a_lire.into_iter().map(|(id, _)| id.to_ascii_lowercase()).collect();
    rem.citer("livres refusés par la base cible", refus.into_iter().map(|(id, m)| format!("{id} : {m}")).collect());

    let nb_listes = listes.len();
    let connues: HashSet<String> = listes_avant.iter().map(|r| r.id.to_ascii_lowercase()).collect();
    listes.retain(|r| !connues.contains(&r.id.to_ascii_lowercase()));
    if nb_listes > listes.len() {
        rem.avertissements
            .push(format!("{} listes déjà présentes, conservées telles quelles", nb_listes - listes.len()));
    }
    if !listes.is_empty() {
        for r in &mut listes {
            r.xml = redesigner(&r.xml, &gardes);
        }
        let refus = store.ecrire(|conn| ajouter_listes(conn, &mut listes, paquet))?;
        rem.citer(
            "listes refusées par la base cible",
            refus.into_iter().map(|(id, m)| format!("{id} : {m}")).collect(),
        );
    }
    point()?;

    // Vérification sur une connexion neuve.
    suivi.passer(Etape::Verification, avant.len() + ajoutes);
    let mut conn = match &d.cible {
        Cible::MySql(c) => super::mysql_lecture(c)?,
        Cible::Fichier(p) => super::sqlite_lecture(&super::provisoire(p))?,
    };
    super::source::figer(&mut conn)?;
    // Une base en service peut être modifiée par un autre administrateur : ce n'est pas un défaut de la copie.
    let en_service = matches!(d.cible, Cible::MySql(_));
    let mut ailleurs = 0;
    let (mut total, mut ecarts) = (0, Vec::new());
    let mut doublons = Doublons::default();
    outils.lire(&mut conn, |id, l| {
        total += 1;
        suivi.avance.done.fetch_add(1, Ordering::Relaxed);
        doublons.noter(&l[outils.rang_fichier]);
        let f = outils.fiche(&l);
        let cle = id.to_ascii_lowercase();
        let (attendu, quoi) = match (attendus.remove(&cle), avant.remove(&cle)) {
            (Some(a), _) => (a, "contenu"),
            (None, Some(a)) => (a, "livre de la base modifié"),
            (None, None) => return,
        };
        if (attendu.fond, attendu.avancement) == (f.fond, f.avancement) {
            return;
        }
        if en_service && attendu.compteur != f.compteur && !changes.contains(&cle) {
            ailleurs += 1;
        } else {
            ecarts.push(format!("{id} ({quoi})"));
        }
    })?;
    ecarts.extend(attendus.into_keys().map(|id| format!("{id} (absent)")));
    if en_service {
        ailleurs += avant.len();
    } else {
        ecarts.extend(avant.into_keys().map(|id| format!("{id} (livre de la base disparu)")));
    }
    let livres = Compte { source: total_source, cible: total, differents: ecarts.len() };
    rem.citer("livres différents dans la cible", ecarts);

    let apres: HashMap<String, Ligne> =
        read_list_rows(&mut conn)?.into_iter().map(|r| (r.id.to_ascii_lowercase(), ligne_liste(r))).collect();
    let mut ecarts = Vec::new();
    for (r, deja) in listes.into_iter().map(|r| (r, false)).chain(listes_avant.into_iter().map(|r| (r, true))) {
        let id = r.id.to_ascii_lowercase();
        if apres.get(&id) == Some(&ligne_liste(r)) {
            continue;
        }
        if deja && en_service {
            ailleurs += 1;
        } else {
            ecarts.push(id);
        }
    }
    let compte_listes = Compte { source: nb_listes, cible: apres.len(), differents: ecarts.len() };
    rem.citer("listes différentes dans la cible", ecarts);
    if ailleurs > 0 {
        rem.avertissements.push(format!("{ailleurs} livres ou listes modifiés par un autre compte pendant l'ajout"));
    }

    let presents = Contenu::lire(&mut conn)?.dossiers;
    let manquants =
        existants.iter().chain(&nouveaux).filter(|d| !presents.iter().any(|p| **p == *d.to_string_lossy())).count();
    point()?;
    let rapport = Rapport {
        nature: Nature::Fusion,
        reussie: livres.differents + compte_listes.differents + manquants == 0,
        a_basculer: false,
        source: d.source.describe(),
        cible: d.cible.describe(),
        livres,
        listes: compte_listes,
        dossiers: Compte { source: nb_dossiers, cible: presents.len(), differents: manquants },
        ajoutes,
        conserves,
        mis_a_jour: 0,
        ecartes: rem.ecartes,
        sans_correspondance,
        lectures,
        doublons: doublons.total(),
        avertissements: rem.avertissements,
    };
    Ok((rapport, store.conn))
}

fn ligne(table: &Table, b: &LibraryBook) -> Ligne {
    let mut l = Vec::new();
    schema::book_to_row(b, 0, &mut l);
    table.canoniser(&mut l);
    l
}
