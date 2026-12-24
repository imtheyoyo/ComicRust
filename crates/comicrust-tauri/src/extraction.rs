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
//! La logique ([`extraire`]) ne dépend ni de Tauri ni de la fenêtre : elle est testée avec des
//! dossiers d'images. La commande IPC `extraire_pages` (`commandes/lecteur.rs`) n'est qu'une enveloppe.

use crate::liberation;
use comicrust_core::confinement::Perimetre;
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
    let mut livre: Box<dyn PageProvider> = if chemin.is_dir() {
        Box::new(FolderProvider::open(&chemin).map_err(|e| e.to_string())?)
    } else {
        open_book_patiently(&chemin, DELAI_OUVERTURE).map_err(|e| e.to_string())?
    };
    let dossier = Path::new(dossier.trim().trim_matches('"').trim());
    extraire_tant_que(livre.as_mut(), images, dossier, &|| !perimetre.est_revoque())
}

/// Extrait les images de rang `images` de `livre` dans `dossier`.
pub fn extraire(livre: &mut dyn PageProvider, images: &[usize], dossier: &Path) -> Result<RapportExtraction, String> {
    extraire_tant_que(livre, images, dossier, &|| true)
}

/// [`extraire`], arrêtée avant la page suivante dès que `permis` répond faux.
fn extraire_tant_que(
    livre: &mut dyn PageProvider,
    images: &[usize],
    dossier: &Path,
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
    std::fs::create_dir_all(dossier).map_err(|e| format!("dossier « {} » inutilisable : {e}", dossier.display()))?;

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
        match ecrire_sans_ecraser(dossier, &nom, &octets) {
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
}
