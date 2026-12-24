//! Extraction de pages d'un livre vers un dossier (v1.0.22).
//!
//! L'utilisateur choisit des pages (dans le lecteur ou dans l'onglet « Pages » des infos du
//! livre) et un dossier ; chaque page est écrite dans ce dossier telle qu'elle est dans le fichier
//! (octets d'origine, sans réencodage ni rotation). Seuls les formats « document » (PDF, DjVu),
//! qui n'ont pas d'image à extraire, sont rendus puis enregistrés en PNG.
//!
//! Règles de sécurité de l'écriture :
//! - aucun fichier existant n'est jamais écrasé : en cas de nom déjà pris, le nom reçoit un
//!   suffixe (` (2)`, ` (3)`…) ;
//! - le nom écrit ne contient que le dernier élément du nom de l'entrée de l'archive (jamais de
//!   `..` ni de séparateur), sans caractère interdit sous Windows ;
//! - le livre n'est jamais modifié : il est ouvert en lecture seule.
//!
//! La version Docker range en plus les pages dans un sous-dossier au nom du livre
//! ([`extraire_par_livre`]) ; l'application Windows écrit dans le dossier choisi.
//!
//! La logique ([`extraire`]) ne dépend ni de Tauri ni de la fenêtre : elle est testée avec des
//! dossiers d'images. La commande IPC `extraire_pages` (`commandes/lecteur.rs`) n'est qu'une enveloppe.

use crate::liberation;
use comicrust_core::confinement::Perimetre;
use comicrust_core::edit::files::{check_file_name, sanitize_file_name};
use comicrust_core::providers::FolderProvider;
use comicrust_core::{open_book_patiently, BookFormat, PageProvider};
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// Attente maximale de la fin d'une écriture du fichier par ComicRack ou par ComicRust.
const DELAI_FICHIER: Duration = Duration::from_secs(25);
/// Attente maximale de l'ouverture du livre (fichier réécrit par un autre programme, disque réseau).
const DELAI_OUVERTURE: Duration = Duration::from_secs(20);
/// Nombre maximal de variantes d'un nom déjà pris (` (2)` … ` (999)`).
const VARIANTES_MAX: usize = 999;
/// Longueur maximale, en octets, du nom d'un dossier de livre (255 sur les disques Linux courants, moins
/// avec un dossier chiffré ; un nom court laisse aussi de la place au chemin complet sous Windows).
const NOM_LIVRE_MAX: usize = 150;
/// Octets de la fin du nom gardés quand il est abrégé : le numéro du tome y est souvent.
const NOM_LIVRE_FIN: usize = 45;
const HORS_PERIMETRE: &str = "fichier hors des dossiers autorisés";

/// Résultat d'une extraction, rendu tel quel au front.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RapportExtraction {
    /// Dossier de destination (chemin complet).
    pub dossier: String,
    /// Nombre de pages écrites.
    pub nb_extraites: usize,
    /// Noms des fichiers écrits, dans l'ordre des pages.
    pub fichiers: Vec<String>,
    /// Pages qui n'ont pas pu être extraites (numéro de page à partir de 1 et cause).
    pub erreurs: Vec<String>,
}

/// Ouvre le livre `fichier` en lecture seule et écrit dans `dossier` les images de rang `images`
/// (rang de l'image dans le fichier, dans l'ordre de lecture brut : `PageInfo::image`).
/// Le dossier est créé s'il n'existe pas. `perimetre` : ce que le compte peut lire (serveur web) ;
/// l'extraction s'arrête s'il est révoqué.
pub fn extraire_fichier(
    perimetre: &Perimetre,
    fichier: &str,
    images: &[usize],
    dossier: &str,
) -> Result<RapportExtraction, String> {
    let (_, mut livre) = ouvrir(perimetre, fichier)?;
    let dossier = Path::new(dossier.trim().trim_matches('"').trim());
    extraire_tant_que(livre.as_mut(), images, dossier, Creation::Directe, &|| !perimetre.est_revoque())
}

/// Comme [`extraire_fichier`], dans `<dossier>/<nom du livre>` (version Docker) ; le rapport donne le
/// dossier réel. `dossier` est canonique (il peut ne pas exister encore).
///
/// - Le nom ne dépend que de celui du fichier ([`nom_du_livre`]) : le même livre va toujours dans le même
///   dossier. Deux livres de même nom le partagent, sans rien écraser.
/// - `dossier` porte déjà ce nom : c'est celui du livre, il n'est pas imbriqué.
/// - `reserves` : dossiers qui ne sont jamais celui d'un livre, même s'ils en portent le nom (racine
///   d'extraction, espace d'un compte).
/// - Les dossiers sont créés avec la première page, sans suivre de lien, et retirés si aucune n'est écrite.
pub fn extraire_par_livre(
    perimetre: &Perimetre,
    fichier: &str,
    images: &[usize],
    dossier: &Path,
    reserves: &[PathBuf],
) -> Result<RapportExtraction, String> {
    if dossier.as_os_str().is_empty() {
        return Err("aucun dossier de destination".into());
    }
    let (chemin, mut livre) = ouvrir(perimetre, fichier)?;
    let cible = dossier_du_livre(&chemin, dossier, reserves);
    if cible == chemin {
        return Err("ce dossier est le livre lui-même : choisir un autre dossier".into());
    }
    if std::fs::symlink_metadata(&cible).is_ok_and(|m| !m.is_dir()) {
        return Err(format!("« {} » existe déjà et n'est pas un dossier", cible.display()));
    }
    let mut crees = Vec::new();
    let permis = || !perimetre.est_revoque();
    let r = extraire_tant_que(livre.as_mut(), images, &cible, Creation::AuBesoin(&mut crees), &permis);
    if r.is_err() {
        // `remove_dir` ne retire qu'un dossier vide.
        for d in crees.iter().rev() {
            let _ = std::fs::remove_dir(d);
        }
    }
    r
}

/// Dossier où ranger les pages du livre `chemin` quand l'utilisateur a choisi `dossier`.
fn dossier_du_livre(chemin: &Path, dossier: &Path, reserves: &[PathBuf]) -> PathBuf {
    // Sans tenir compte de la casse : le disque ou le partage réseau peut l'ignorer.
    // Chemins comparés élément par élément : `/` et `\` se valent sous Windows.
    let bas = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let reserve = |p: &Path| reserves.iter().any(|r| bas(r) == bas(p));
    let nom = nom_du_livre(chemin);
    if !reserve(dossier)
        && dossier.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase() == nom.to_lowercase())
    {
        return dossier.to_path_buf();
    }
    let cible = dossier.join(&nom);
    if reserve(&cible) {
        return dossier.join(format!("{nom} (livre)"));
    }
    cible
}

/// Nom de dossier tiré de celui du livre : sans extension (sauf pour un dossier d'images), valable sous
/// Windows, visible (pas de point initial), jamais vide.
fn nom_du_livre(chemin: &Path) -> String {
    let nom = if chemin.is_dir() { chemin.file_name() } else { chemin.file_stem() };
    let nom = nom.unwrap_or_default().to_string_lossy();
    // Le nettoyage peut allonger le nom (« : » donne « - » précédé d'une espace) : abrégé avant et après.
    let nom = sanitize_file_name(&abreger(&nom));
    let nom = sanitize_file_name(&abreger(nom.trim_start_matches(['.', ' '])));
    if nom.is_empty() {
        return "Livre".into();
    }
    // Nom réservé suivi d'un point (`CON.1`) : réservé aussi.
    if check_file_name(&nom).is_err() {
        return format!("_{nom}");
    }
    nom
}

/// `nom` en [`NOM_LIVRE_MAX`] octets au plus : début et fin, séparés par « … ».
fn abreger(nom: &str) -> String {
    if nom.len() <= NOM_LIVRE_MAX {
        return nom.to_string();
    }
    let mut debut = NOM_LIVRE_MAX - NOM_LIVRE_FIN - '…'.len_utf8();
    while !nom.is_char_boundary(debut) {
        debut -= 1;
    }
    let mut fin = nom.len() - NOM_LIVRE_FIN;
    while !nom.is_char_boundary(fin) {
        fin += 1;
    }
    format!("{}…{}", &nom[..debut], &nom[fin..])
}

/// Crée `dossier` (canonique) et ses parents absents, un par un, et les ajoute à `crees`. Refuse un lien
/// symbolique n'importe où sur le trajet.
fn creer_sans_lien(dossier: &Path, crees: &mut Vec<PathBuf>) -> Result<(), String> {
    let absent = |d: &Path| std::fs::symlink_metadata(d).is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound);
    let manquants: Vec<&Path> = dossier.ancestors().take_while(|d| absent(d)).collect();
    let existant = dossier.ancestors().nth(manquants.len()).unwrap_or(dossier);
    for d in std::iter::once(existant).chain(manquants.into_iter().rev()) {
        if d != existant {
            match std::fs::create_dir(d) {
                Ok(()) => crees.push(d.to_path_buf()),
                // Créé entre-temps par une autre extraction.
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(format!("dossier « {} » inutilisable : {e}", d.display())),
            }
        }
        if !Perimetre::est_dossier_en_place(d) {
            return Err(format!("dossier « {} » inutilisable : lien symbolique ou fichier", d.display()));
        }
    }
    Ok(())
}

/// Livre `fichier` ouvert en lecture seule, et son chemin.
fn ouvrir(perimetre: &Perimetre, fichier: &str) -> Result<(PathBuf, Box<dyn PageProvider>), String> {
    let chemin = PathBuf::from(fichier.trim().trim_matches('"').trim());
    if chemin.as_os_str().is_empty() {
        return Err("aucun fichier à extraire".into());
    }
    if !chemin.exists() {
        return Err(format!("fichier introuvable : {}", chemin.display()));
    }
    let chemin = perimetre.canonique(&chemin).ok_or(HORS_PERIMETRE)?;
    if !liberation::attendre_libre(&chemin, DELAI_FICHIER) {
        return Err("fichier en cours d'écriture : réessayer dans un instant".into());
    }
    let livre: Box<dyn PageProvider> = if chemin.is_dir() {
        Box::new(FolderProvider::open(&chemin).map_err(|e| e.to_string())?)
    } else {
        open_book_patiently(&chemin, DELAI_OUVERTURE).map_err(|e| e.to_string())?
    };
    Ok((chemin, livre))
}

/// Extrait les images de rang `images` de `livre` dans `dossier`.
pub fn extraire(livre: &mut dyn PageProvider, images: &[usize], dossier: &Path) -> Result<RapportExtraction, String> {
    extraire_tant_que(livre, images, dossier, Creation::Directe, &|| true)
}

/// Quand créer le dossier de destination.
enum Creation<'a> {
    /// Avant la première lecture, parents compris.
    Directe,
    /// Avec la première page écrite, par [`creer_sans_lien`] ; reçoit les dossiers créés.
    AuBesoin(&'a mut Vec<PathBuf>),
}

/// [`extraire`], arrêtée avant la page suivante dès que `permis` répond faux.
fn extraire_tant_que(
    livre: &mut dyn PageProvider,
    images: &[usize],
    dossier: &Path,
    mut creation: Creation,
    permis: &dyn Fn() -> bool,
) -> Result<RapportExtraction, String> {
    if dossier.as_os_str().is_empty() {
        return Err("aucun dossier de destination".into());
    }
    if dossier.exists() && !dossier.is_dir() {
        return Err(format!("« {} » n'est pas un dossier", dossier.display()));
    }
    // Rangs triés et sans doublon : l'ordre des fichiers écrits suit celui du livre.
    let rangs: BTreeSet<usize> = images.iter().copied().collect();
    if rangs.is_empty() {
        return Err("aucune page choisie".into());
    }
    let total = livre.pages().len();
    if let Some(&trop) = rangs.iter().find(|&&r| r >= total) {
        return Err(format!("page {} absente : le livre en compte {total}", trop.saturating_add(1)));
    }
    if matches!(creation, Creation::Directe) {
        std::fs::create_dir_all(dossier)
            .map_err(|e| format!("dossier « {} » inutilisable : {e}", dossier.display()))?;
    }

    let largeur = total.to_string().len().max(3);
    let document = matches!(livre.format(), BookFormat::Pdf | BookFormat::Djvu);
    let mut rapport = RapportExtraction {
        dossier: dossier.display().to_string(),
        nb_extraites: 0,
        fichiers: Vec::new(),
        erreurs: Vec::new(),
    };
    for rang in rangs {
        if !permis() {
            return Err(HORS_PERIMETRE.into());
        }
        let numero = rang + 1;
        let nom_entree = livre.pages().get(rang).cloned().unwrap_or_default();
        let octets = match lire_page(livre, rang, document) {
            Ok(o) => o,
            Err(e) => {
                rapport.erreurs.push(format!("page {numero} : {e}"));
                continue;
            }
        };
        let nom = nom_de_sortie(numero, largeur, &nom_entree, document);
        // Contrôlé à chaque page : le dossier peut être remplacé pendant une longue extraction.
        let pret = match &mut creation {
            Creation::Directe => Ok(()),
            Creation::AuBesoin(crees) => creer_sans_lien(dossier, crees),
        };
        match pret.and_then(|()| ecrire_sans_ecraser(dossier, &nom, &octets)) {
            Ok(ecrit) => {
                rapport.nb_extraites += 1;
                rapport.fichiers.push(ecrit);
            }
            Err(e) => {
                // Disque plein, droits refusés… : inutile d'essayer les pages suivantes.
                rapport.erreurs.push(format!("page {numero} : {e}"));
                break;
            }
        }
    }
    if rapport.nb_extraites == 0 {
        return Err(rapport.erreurs.first().cloned().unwrap_or_else(|| "aucune page extraite".into()));
    }
    Ok(rapport)
}

/// Octets à écrire pour l'image `rang` : ceux du fichier, ou un PNG pour un document rendu.
fn lire_page(livre: &mut dyn PageProvider, rang: usize, document: bool) -> Result<Vec<u8>, String> {
    if !document {
        return livre.read_page(rang).map_err(|e| e.to_string());
    }
    let img = livre.render_page(rang).map_err(|e| e.to_string())?;
    let mut octets = Vec::new();
    img.write_to(&mut std::io::Cursor::new(&mut octets), image::ImageFormat::Png).map_err(|e| e.to_string())?;
    Ok(octets)
}

/// Nom du fichier écrit : numéro de page sur `largeur` chiffres, puis nom d'origine nettoyé
/// (`012_page-12.jpg`). Pour un document rendu : `012.png`.
fn nom_de_sortie(numero: usize, largeur: usize, nom_entree: &str, document: bool) -> String {
    if document {
        return format!("{numero:0largeur$}.png");
    }
    let propre = nettoyer(nom_entree);
    if propre.is_empty() {
        format!("{numero:0largeur$}")
    } else {
        format!("{numero:0largeur$}_{propre}")
    }
}

/// Dernier élément du nom d'une entrée d'archive, sans caractère interdit sous Windows ni point
/// ou espace final (refusés par Windows), limité à 150 caractères.
fn nettoyer(nom_entree: &str) -> String {
    let dernier = nom_entree.rsplit(['/', '\\']).next().unwrap_or("");
    let mut s: String =
        dernier.chars().map(|c| if c.is_control() || "<>:\"|?*".contains(c) { '_' } else { c }).collect();
    s = s.trim_end_matches(['.', ' ']).trim_start().to_string();
    if s == ".." || s == "." {
        return String::new();
    }
    if s.chars().count() > 150 {
        // Garde l'extension : elle sert à ouvrir le fichier.
        let (base, ext) = match s.rfind('.') {
            Some(p) if s.len() - p <= 8 => (s[..p].to_string(), s[p..].to_string()),
            _ => (s.clone(), String::new()),
        };
        let base: String = base.chars().take(140).collect();
        s = format!("{base}{ext}");
    }
    s
}

/// Écrit `octets` dans `dossier/nom`, ou dans `dossier/nom (2)` etc. si le nom est pris :
/// `create_new` garantit qu'aucun fichier existant n'est écrasé, même en cas de course.
fn ecrire_sans_ecraser(dossier: &Path, nom: &str, octets: &[u8]) -> Result<String, String> {
    for essai in 1..=VARIANTES_MAX {
        let candidat = if essai == 1 { nom.to_string() } else { variante(nom, essai) };
        match OpenOptions::new().write(true).create_new(true).open(dossier.join(&candidat)) {
            Ok(mut f) => {
                if let Err(e) = f.write_all(octets).and_then(|_| f.flush()) {
                    drop(f);
                    // Fichier partiel : mieux vaut ne rien laisser.
                    let _ = std::fs::remove_file(dossier.join(&candidat));
                    return Err(e.to_string());
                }
                return Ok(candidat);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e.to_string()),
        }
    }
    Err(format!("trop de fichiers nommés « {nom} » dans le dossier"))
}

/// `base (n).ext` à partir de `base.ext`.
fn variante(nom: &str, n: usize) -> String {
    match nom.rfind('.') {
        Some(p) if p > 0 && nom.len() - p <= 8 => format!("{} ({n}){}", &nom[..p], &nom[p..]),
        _ => format!("{nom} ({n})"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Dossier de `n` images factices (octets reconnaissables), nommées `p01.jpg`, `p02.jpg`…
    fn livre_factice(n: usize) -> (tempfile::TempDir, FolderProvider) {
        let d = tempfile::tempdir().unwrap();
        for i in 1..=n {
            std::fs::write(d.path().join(format!("p{i:02}.jpg")), format!("image-{i}")).unwrap();
        }
        let f = FolderProvider::open(d.path()).unwrap();
        (d, f)
    }

    #[test]
    fn extrait_les_pages_choisies_dans_l_ordre_du_livre() {
        let (_src, mut livre) = livre_factice(12);
        let dest = tempfile::tempdir().unwrap();
        // Ordre de la demande et doublon ignorés : 2, 5, 12 dans l'ordre du livre.
        let r = extraire(&mut livre, &[11, 1, 4, 1], dest.path()).unwrap();
        assert_eq!(r.nb_extraites, 3);
        assert_eq!(r.fichiers, vec!["002_p02.jpg", "005_p05.jpg", "012_p12.jpg"]);
        assert!(r.erreurs.is_empty());
        assert_eq!(std::fs::read(dest.path().join("005_p05.jpg")).unwrap(), b"image-5");
    }

    #[test]
    fn ne_remplace_jamais_un_fichier_existant() {
        let (_src, mut livre) = livre_factice(3);
        let dest = tempfile::tempdir().unwrap();
        std::fs::write(dest.path().join("001_p01.jpg"), "a conserver").unwrap();
        let r = extraire(&mut livre, &[0], dest.path()).unwrap();
        assert_eq!(r.fichiers, vec!["001_p01 (2).jpg"]);
        assert_eq!(std::fs::read(dest.path().join("001_p01.jpg")).unwrap(), b"a conserver");
        // Une seconde extraction passe à la variante suivante.
        let r = extraire(&mut livre, &[0], dest.path()).unwrap();
        assert_eq!(r.fichiers, vec!["001_p01 (3).jpg"]);
    }

    #[test]
    fn cree_le_dossier_de_destination() {
        let (_src, mut livre) = livre_factice(2);
        let dest = tempfile::tempdir().unwrap();
        let sous = dest.path().join("a").join("b");
        extraire(&mut livre, &[0, 1], &sous).unwrap();
        assert!(sous.join("001_p01.jpg").is_file());
    }

    #[test]
    fn refuse_ce_qui_n_a_pas_de_sens() {
        let (_src, mut livre) = livre_factice(2);
        let dest = tempfile::tempdir().unwrap();
        assert!(extraire(&mut livre, &[], dest.path()).unwrap_err().contains("aucune page"));
        assert!(extraire(&mut livre, &[2], dest.path()).unwrap_err().contains("page 3 absente"));
        // Rang maximal : pas de dépassement dans le message.
        assert!(extraire(&mut livre, &[usize::MAX], dest.path()).unwrap_err().contains("absente"));
        assert!(extraire(&mut livre, &[0], Path::new("")).is_err());
        let fichier = dest.path().join("x.txt");
        std::fs::write(&fichier, "x").unwrap();
        assert!(extraire(&mut livre, &[0], &fichier).unwrap_err().contains("n'est pas un dossier"));
        // Rien n'a été écrit dans le dossier pour ces refus.
        assert_eq!(std::fs::read_dir(dest.path()).unwrap().count(), 1);
    }

    #[test]
    fn nettoie_les_noms_d_entrees() {
        assert_eq!(nettoyer("Sous/dossier/page 01.jpg"), "page 01.jpg");
        assert_eq!(nettoyer("..\\..\\evil.jpg"), "evil.jpg");
        assert_eq!(nettoyer("a:b?c*.png"), "a_b_c_.png");
        assert_eq!(nettoyer(".."), "");
        assert_eq!(nettoyer("fin. "), "fin");
        let long = format!("{}.jpg", "x".repeat(300));
        let n = nettoyer(&long);
        assert!(n.chars().count() <= 150 && n.ends_with(".jpg"));
        assert_eq!(nom_de_sortie(7, 3, "../..", false), "007");
        assert_eq!(nom_de_sortie(7, 3, "x/p.jpg", false), "007_p.jpg");
        assert_eq!(nom_de_sortie(7, 4, "", true), "0007.png");
    }

    #[test]
    fn largeur_du_numero_suit_le_nombre_de_pages() {
        let (_src, mut livre) = livre_factice(3);
        // 3 pages : largeur minimale de 3 chiffres.
        let dest = tempfile::tempdir().unwrap();
        let r = extraire(&mut livre, &[2], dest.path()).unwrap();
        assert_eq!(r.fichiers, vec!["003_p03.jpg"]);
        assert_eq!(variante("a.jpg", 2), "a (2).jpg");
        assert_eq!(variante("sans_ext", 2), "sans_ext (2)");
        assert_eq!(variante(".cache", 2), ".cache (2)");
    }

    #[test]
    fn extrait_d_un_fichier_du_disque() {
        let (src, _livre) = livre_factice(4);
        let dest = tempfile::tempdir().unwrap();
        let r = extraire_fichier(
            &Perimetre::illimite(),
            &src.path().display().to_string(),
            &[0, 3],
            &dest.path().display().to_string(),
        )
        .unwrap();
        assert_eq!(r.nb_extraites, 2);
        assert!(extraire_fichier(
            &Perimetre::illimite(),
            "/chemin/inexistant/livre.cbz",
            &[0],
            &dest.path().display().to_string()
        )
        .unwrap_err()
        .contains("introuvable"));
        assert!(extraire_fichier(&Perimetre::illimite(), "", &[0], "x").is_err());
    }

    #[test]
    fn extrait_d_une_archive_cbz_avec_sous_dossiers() {
        use zip::write::SimpleFileOptions;
        let src = tempfile::tempdir().unwrap();
        let cbz = src.path().join("livre.cbz");
        let mut z = zip::ZipWriter::new(std::fs::File::create(&cbz).unwrap());
        for (nom, contenu) in [("Serie/p1.jpg", "un"), ("Serie/p2.jpg", "deux"), ("Serie/p3.jpg", "trois")] {
            z.start_file(nom, SimpleFileOptions::default()).unwrap();
            z.write_all(contenu.as_bytes()).unwrap();
        }
        z.finish().unwrap();
        let dest = tempfile::tempdir().unwrap();
        let r = extraire_fichier(
            &Perimetre::illimite(),
            &cbz.display().to_string(),
            &[0, 2],
            &dest.path().display().to_string(),
        )
        .unwrap();
        assert_eq!(r.fichiers, vec!["001_p1.jpg", "003_p3.jpg"]);
        assert_eq!(std::fs::read(dest.path().join("003_p3.jpg")).unwrap(), b"trois");
        // L'archive n'a pas été touchée.
        assert!(cbz.is_file());
    }

    fn cbz(chemin: &Path, contenu: &str) {
        let mut z = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
        z.start_file("p1.jpg", zip::write::SimpleFileOptions::default()).unwrap();
        z.write_all(contenu.as_bytes()).unwrap();
        z.finish().unwrap();
    }

    #[test]
    fn nom_du_dossier_d_un_livre() {
        let nom = |f: &str| nom_du_livre(&Path::new("/n/existe/pas").join(f));
        for (fichier, attendu) in [
            ("Thalor 01.cbz", "Thalor 01"),
            ("Thalor T. 1.cbz", "Thalor T. 1"),
            ("Été : l'album ?.cbr", "Été - l'album"),
            // Sous Windows, `\` sépare deux dossiers.
            ("a\\b|c.cbz", if cfg!(windows) { "b-c" } else { "a-b-c" }),
            ("fin. . .cbz", "fin"),
            ("  .caché.cbz", "caché"),
            (".cbz", "cbz"),
            ("???.cbz", "Livre"),
            ("....cbz", "Livre"),
            ("CON.cbz", "CON_"),
            (".aux.cbz", "aux_"),
            ("con.1.cbz", "_con.1__"),
            ("a\u{a0}.cbz", "a"),
        ] {
            assert_eq!(nom(fichier), attendu, "{fichier}");
        }
        // Longueur comptée en octets ; le numéro final reste, deux tomes ne se confondent pas.
        for lettre in ["x", "é", "漫", "🦀"] {
            let titre = lettre.repeat(400);
            let (un, deux) = (nom(&format!("{titre} 01.cbz")), nom(&format!("{titre} 02.cbz")));
            assert!(un.len() <= NOM_LIVRE_MAX && un.ends_with(" 01") && deux.ends_with(" 02"), "{un}");
            assert!(check_file_name(&un).is_ok(), "{un}");
        }
        assert!(nom(&format!("{}.cbz", ":".repeat(250))).len() <= NOM_LIVRE_MAX);
        // Un livre qui est un dossier n'a pas d'extension.
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("Dr. Bramel")).unwrap();
        assert_eq!(nom_du_livre(&d.path().join("Dr. Bramel")), "Dr. Bramel");
    }

    #[test]
    fn dossier_choisi_deja_celui_du_livre_ou_reserve() {
        let livre = Path::new("/bd/Lea.cbz");
        let reserves = [PathBuf::from("/ex"), PathBuf::from("/ex/lea")];
        let cible = |d: &str| dossier_du_livre(livre, Path::new(d), &reserves).display().to_string().replace('\\', "/");
        assert_eq!(cible("/ex/tri"), "/ex/tri/Lea");
        assert_eq!(cible("/ex/tri/lea"), "/ex/tri/lea");
        // L'espace d'un compte n'est pas le dossier du livre, ni choisi ni calculé.
        assert_eq!(cible("/ex/lea"), "/ex/lea/Lea");
        assert_eq!(cible("/ex"), "/ex/Lea (livre)");
    }

    #[test]
    fn range_par_livre_sans_ecraser_ni_laisser_de_dossier_vide() {
        let t = tempfile::tempdir().unwrap();
        let r = t.path().canonicalize().unwrap();
        for d in ["bd/A", "bd/B", "ex"] {
            std::fs::create_dir_all(r.join(d)).unwrap();
        }
        let (un, deux) = (r.join("bd/A/Album 01.cbz"), r.join("bd/B/Album 01.cbz"));
        cbz(&un, "un");
        cbz(&deux, "deux");
        let extraire = |f: &Path, images: &[usize], d: &Path| {
            extraire_par_livre(&Perimetre::illimite(), &f.display().to_string(), images, d, &[r.join("ex")])
        };
        let album = r.join("ex/tri/Album 01");
        // Échec : ni le dossier du livre, ni ses parents.
        assert!(extraire(&un, &[5], &r.join("ex/tri")).is_err());
        assert!(!r.join("ex/tri").exists());

        let x = extraire(&un, &[0], &r.join("ex/tri")).unwrap();
        assert_eq!((x.dossier.as_str(), x.fichiers), (album.to_str().unwrap(), vec!["001_p1.jpg".to_string()]));
        // Même livre, puis dossier du livre choisi lui-même, puis autre livre de même nom.
        for (f, d, attendu) in [
            (&un, r.join("ex/tri"), "001_p1 (2).jpg"),
            (&un, album.clone(), "001_p1 (3).jpg"),
            (&deux, r.join("ex/tri"), "001_p1 (4).jpg"),
        ] {
            let x = extraire(f, &[0], &d).unwrap();
            assert_eq!((x.dossier.as_str(), x.fichiers), (album.to_str().unwrap(), vec![attendu.to_string()]));
        }
        assert_eq!(std::fs::read(album.join("001_p1.jpg")).unwrap(), b"un");
        assert_eq!(std::fs::read(album.join("001_p1 (4).jpg")).unwrap(), b"deux");

        // Pages déjà extraites, rouvertes comme un livre : on n'écrit pas dans le livre lui-même.
        assert!(extraire(&album, &[0], &r.join("ex/tri")).unwrap_err().contains("livre lui-même"));
        assert_eq!(std::fs::read_dir(&album).unwrap().count(), 4);
        // Un fichier porte déjà ce nom.
        std::fs::write(r.join("ex/Album 01"), "x").unwrap();
        assert!(extraire(&un, &[0], &r.join("ex")).unwrap_err().contains("n'est pas un dossier"));
    }

    #[test]
    fn page_illisible_ne_laisse_pas_de_dossier() {
        let (src, livre) = livre_factice(1);
        drop(livre);
        let t = tempfile::tempdir().unwrap();
        let cible = t.path().canonicalize().unwrap().join("a/b");
        let mut livre = FolderProvider::open(src.path()).unwrap();
        std::fs::remove_file(src.path().join("p01.jpg")).unwrap();
        let mut crees = Vec::new();
        assert!(extraire_tant_que(&mut livre, &[0], &cible, Creation::AuBesoin(&mut crees), &|| true).is_err());
        assert!(crees.is_empty() && !t.path().join("a").exists());
    }

    #[cfg(unix)]
    #[test]
    fn aucun_lien_symbolique_suivi() {
        use std::os::unix::fs::symlink;
        let t = tempfile::tempdir().unwrap();
        let r = t.path().canonicalize().unwrap();
        for d in ["ex", "dehors"] {
            std::fs::create_dir(r.join(d)).unwrap();
        }
        let livre = r.join("Album.cbz");
        cbz(&livre, "un");
        symlink(r.join("dehors"), r.join("ex/Album")).unwrap();
        let x = extraire_par_livre(&Perimetre::illimite(), &livre.display().to_string(), &[0], &r.join("ex"), &[]);
        assert!(x.unwrap_err().contains("n'est pas un dossier"));
        // Lien apparu sur le trajet après la vérification du chemin.
        let mut crees = Vec::new();
        for d in ["ex/Album", "ex/Album/sous/dossier"] {
            assert!(creer_sans_lien(&r.join(d), &mut crees).is_err(), "{d}");
        }
        assert!(crees.is_empty());
        assert_eq!(std::fs::read_dir(r.join("dehors")).unwrap().count(), 0);
        creer_sans_lien(&r.join("ex/neuf/sous"), &mut crees).unwrap();
        assert_eq!(crees, [r.join("ex/neuf"), r.join("ex/neuf/sous")]);
    }
}
