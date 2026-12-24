//! Fusion d'une bibliothèque ComicRack dans une base qui contient déjà des livres : dans une copie du fichier
//! SQLite, ou sur place dans MySQL. L'écriture est celle de [`Store::import_comicrack`] (relancée, elle ne
//! duplique rien) ; ici, la préparation des chemins et la vérification.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;

use super::lignes::{identifiant, Empreinte, Ligne, Table};
use super::source::{ligne_liste, Contenu, Convertisseur, Lecture, Remarques};
use super::{
    a_ete_lu, dossiers_convertis, point, rangs_lecture, valider_repere, Avancement, Chantier, Compte, Demande,
    Doublons, ErreurCopie, Etape, Nature, Rapport, Suivi,
};
use crate::library::LibraryBook;
use crate::scanner::path_key;
use crate::store::conn::Conn;
use crate::store::import::{plan_folders, read_list_rows, ComicRackSource, ImportOptions};
use crate::store::schema;
use crate::store::Store;

/// Colonnes que l'import peut garder de la base (fichier converti ou déplacé dans ComicRust).
const FICHIER: &[&str] = &["file", "file_size", "file_modified_time", "file_creation_time", "page_count", "pages"];

/// Ce que la base contenait, ou ce que ComicRack y apporte.
struct Fiche {
    /// Tout sauf le compteur, le fichier et l'avancement.
    fond: Empreinte,
    fichier: Empreinte,
    avancement: Empreinte,
    /// Clé de comparaison du chemin.
    cle: Option<String>,
}

struct Outils {
    table: Table,
    fichier: Vec<usize>,
    lecture: [usize; 4],
    rang_fichier: usize,
}

impl Outils {
    fn nouveau() -> Self {
        let table = Table::livres();
        Self {
            fichier: FICHIER.iter().map(|c| table.rang(c)).collect(),
            lecture: rangs_lecture(&table),
            rang_fichier: table.rang("file"),
            table,
        }
    }

    fn fiche(&self, l: &Ligne) -> Fiche {
        let t = &self.table;
        // « Manquant » n'est comparé nulle part : une analyse peut le changer à tout moment.
        let ignore = [super::lignes::COMPTEUR, t.rang("missing")];
        Fiche {
            fond: t
                .empreinte_de(l, |i| !ignore.contains(&i) && !self.fichier.contains(&i) && !self.lecture.contains(&i)),
            fichier: t.empreinte_de(l, |i| self.fichier.contains(&i)),
            avancement: t.empreinte_de(l, |i| self.lecture.contains(&i)),
            cle: l[self.rang_fichier].clone().into_text().map(|f| path_key(&f)),
        }
    }

    fn lire(&self, conn: &mut Conn, mut f: impl FnMut(String, Ligne)) -> Result<(), ErreurCopie> {
        let Some((lecteur, _)) = self.table.lecteur(conn)? else { return Ok(()) };
        lecteur.pages(conn, |lignes| {
            for mut l in lignes {
                self.table.canoniser(&mut l);
                f(identifiant(&l).to_ascii_lowercase(), l);
            }
            Ok(())
        })
    }
}

/// Dans la copie du fichier, qui porte le repère.
pub(super) fn dans_une_copie(
    d: &Demande,
    chantier: Chantier,
    source: &mut Lecture,
    suivi: &Suivi,
) -> Result<Rapport, ErreurCopie> {
    let Chantier { conn, repere, reprise, paquet, verrou } = chantier;
    let (mut rapport, conn) = fusionner(d, conn, source, suivi)?;
    let mut chantier = Chantier { conn, repere, reprise, paquet, verrou };
    rapport.a_basculer = true;
    if rapport.reussie {
        let etat = Contenu::lire(&mut chantier.conn)?.etat;
        valider_repere(&mut chantier, etat)?;
    }
    Ok(rapport)
}

/// Dans la base MySQL elle-même : elle reste utilisable pendant et après, même interrompue.
pub(super) fn sur_place(d: &Demande, conn: Conn, source: &mut Lecture, suivi: &Suivi) -> Result<Rapport, ErreurCopie> {
    Ok(fusionner(d, conn, source, suivi)?.0)
}

fn fusionner(d: &Demande, conn: Conn, source: &mut Lecture, suivi: &Suivi) -> Result<(Rapport, Conn), ErreurCopie> {
    let outils = Outils::nouveau();
    let mut conv = Convertisseur::nouveau(&d.chemins);
    let mut rem = Remarques::default();
    suivi.passer(Etape::Lecture, source.livres);

    // Fiches de ComicRack, chemins convertis.
    let mut livres: Vec<LibraryBook> = Vec::with_capacity(source.livres);
    let mut apport: HashMap<String, Fiche> = HashMap::with_capacity(source.livres);
    let (mut ecartees, mut sans, mut lectures) = (Vec::new(), 0, 0);
    source.livres_comicrack(
        |m| ecartees.push(m),
        |lot| {
            let n = lot.len();
            for mut b in lot {
                sans += usize::from(!conv.livre(&mut b));
                let l = ligne(&outils.table, &b);
                lectures += usize::from(a_ete_lu(&l, &outils.lecture));
                if d.avancement == Avancement::Sans {
                    (b.current_page, b.last_page_read, b.opened, b.open_count) = (None, None, None, None);
                }
                apport.insert(b.id.to_ascii_lowercase(), outils.fiche(&l));
                livres.push(b);
            }
            suivi.avancer(n)
        },
    )?;
    rem.ecarter(ecartees);
    source.conn = None;
    let listes = if d.listes { source.listes_comicrack(&mut rem.avertissements)? } else { Vec::new() };
    let dossiers = if d.dossiers { source.dossiers.clone() } else { Vec::new() };
    let dossiers = dossiers_convertis(&dossiers, &mut conv, &mut rem);
    if d.listes && source.sans_xml() {
        rem.avertissements.push("ComicDb.xml non fourni : ni listes ni dossiers copiés".into());
    }

    // Ce que la base contient déjà.
    let mut store = Store::brut(conn);
    let mut avant: HashMap<String, Fiche> = HashMap::new();
    outils.lire(&mut store.conn, |id, l| {
        avant.insert(id, outils.fiche(&l));
    })?;
    let listes_avant = store.list_rows()?.rows;
    point()?;

    // Dossiers d'abord : l'import ramène les chemins sous les dossiers surveillés.
    let existants = store.folders()?;
    let voulus: Vec<PathBuf> = dossiers.iter().map(PathBuf::from).collect();
    let nouveaux = plan_folders(&existants, voulus, &mut rem.avertissements);
    if !nouveaux.is_empty() {
        let tous: Vec<PathBuf> = existants.iter().chain(&nouveaux).cloned().collect();
        store.set_folders(&tous)?;
    }
    point()?;

    suivi.passer(Etape::Copie, livres.len());
    let src = ComicRackSource { books: livres, comicdb_xml: source.xml().map(str::to_string) };
    let options = ImportOptions { folders: false, lists: d.listes && src.comicdb_xml.is_some() };
    let r = store.import_comicrack(&src, &options, Some(&suivi.avance), Some(&suivi.annule))?;
    if r.cancelled {
        return Err(ErreurCopie::Annulee);
    }
    drop(src);
    point()?;
    let (ajoutes, remplaces, mis_a_jour) = (r.books_added, r.books_replaced, r.books_updated);
    let deplaces = r.files_kept + r.paths_rewritten;
    rem.avertissements.extend(r.warnings);

    // Vérification sur une connexion neuve.
    suivi.passer(Etape::Verification, avant.len() + ajoutes);
    let mut conn = match &d.cible {
        super::Cible::MySql(c) => super::mysql_lecture(c)?,
        super::Cible::Fichier(p) => super::sqlite_lecture(&super::provisoire(p))?,
    };
    super::source::figer(&mut conn)?;
    let total_source = apport.len();
    let (mut total, mut ecarts, mut autres_fichiers) = (0, Vec::new(), 0);
    let mut fichiers_source: HashSet<String> = apport.values().filter_map(|f| f.cle.clone()).collect();
    let mut doublons = Doublons::default();
    outils.lire(&mut conn, |id, l| {
        total += 1;
        suivi.avance.done.fetch_add(1, Ordering::Relaxed);
        doublons.noter(&l[outils.rang_fichier]);
        let f = outils.fiche(&l);
        let ancienne = avant.remove(&id);
        if let Some(a) = apport.remove(&id) {
            if a.fond != f.fond {
                ecarts.push(format!("{id} (contenu)"));
            }
            autres_fichiers += usize::from(a.fichier != f.fichier);
            fichiers_source.extend(f.cle);
        } else if let Some(a) = ancienne {
            if a.fond != f.fond || a.fichier != f.fichier || a.avancement != f.avancement {
                ecarts.push(format!("{id} (livre de la base modifié)"));
            }
        }
    })?;
    ecarts.extend(apport.into_keys().map(|id| format!("{id} (absent)")));
    // Livres de la base disparus : seulement ceux que l'import a remplacés (même fichier).
    for (id, _) in avant.iter().filter(|(_, f)| !f.cle.as_ref().is_some_and(|c| fichiers_source.contains(c))) {
        ecarts.push(format!("{id} (livre de la base disparu)"));
    }
    if autres_fichiers > deplaces {
        ecarts.push(format!("{autres_fichiers} fichiers différents, {deplaces} attendus"));
    }
    let livres = Compte { source: total_source, cible: total, differents: ecarts.len() };
    rem.citer("livres différents dans la cible", ecarts);

    let apres: HashMap<String, Ligne> =
        read_list_rows(&mut conn)?.into_iter().map(|r| (r.id.to_ascii_lowercase(), ligne_liste(r))).collect();
    let mut ecarts = Vec::new();
    let venues: HashSet<String> = listes.iter().map(|r| r.id.to_ascii_lowercase()).collect();
    let nb_listes = listes.len();
    for r in listes {
        let id = r.id.to_ascii_lowercase();
        if apres.get(&id) != Some(&ligne_liste(r)) {
            ecarts.push(id);
        }
    }
    for r in listes_avant.into_iter().filter(|r| !venues.contains(&r.id.to_ascii_lowercase())) {
        let id = r.id.to_ascii_lowercase();
        let l = ligne_liste(r);
        // Parent et rang peuvent changer : rangées après celles de ComicRack.
        if !apres.get(&id).is_some_and(|a| a[3..] == l[3..]) {
            ecarts.push(id);
        }
    }
    let compte_listes = Compte { source: nb_listes, cible: apres.len(), differents: ecarts.len() };
    rem.citer("listes différentes dans la cible", ecarts);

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
        dossiers: Compte { source: dossiers.len(), cible: presents.len(), differents: manquants },
        ajoutes,
        remplaces,
        mis_a_jour,
        ecartes: rem.ecartes,
        sans_correspondance: sans,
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
