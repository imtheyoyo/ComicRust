//! Tests du lecteur : CBZ généré ici, ordre / pages supprimées / rotation de la fiche,
//! avancement (autonome et lié à ComicRack), cache borné, jeton inconnu, délais.

use super::*;
use crate::biblio::{Biblio, ChoixPremierDemarrage};
use crate::reglages::Mode;
use comicrust_core::db::ComicDatabase;
use comicrust_core::library::{LibraryBook, PageList};
use image::GenericImageView;
use std::io::Write;

/// CBZ de `n` pages PNG opaques de tailles différentes : image i = (100 + 10·i) × 300.
fn cbz_tailles(chemin: &Path, n: usize) {
    let mut w = zip::ZipWriter::new(std::fs::File::create(chemin).unwrap());
    for i in 0..n {
        w.start_file(format!("{:02}.png", i + 1), zip::write::SimpleFileOptions::default()).unwrap();
        let img = image::RgbaImage::from_pixel(100 + 10 * i as u32, 300, image::Rgba([20 * i as u8, 80, 160, 255]));
        let mut png = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        w.write_all(&png).unwrap();
    }
    w.finish().unwrap();
}

/// Sert une page et attend la réponse.
fn servir(l: &Lecteur, jeton: &str, index: usize, largeur: Option<u32>) -> ReponsePage {
    let (tx, rx) = mpsc::channel();
    l.servir(jeton, index, largeur, move |r| tx.send(r).unwrap());
    rx.recv_timeout(Duration::from_secs(30)).expect("réponse attendue")
}

/// Linux : attend la fin des lectures en cours (préchargement) puis vérifie qu'aucun descripteur
/// ne reste ouvert sur `f` (`/proc/self/fd`). Un fournisseur qui garderait le fichier ouvert ne
/// redescendrait jamais à zéro. Le cache doit aussi être stable (plus de préchargement).
#[cfg(target_os = "linux")]
pub(crate) fn attendre_aucun_descripteur(l: &Lecteur, f: &Path) {
    use comicrust_core::providers::on_demand::open_descriptors;
    let debut = Instant::now();
    let mut stable = 0;
    let mut avant = l.etat_cache();
    while stable < 5 {
        assert!(debut.elapsed() < Duration::from_secs(10), "descripteur resté ouvert sur {}", f.display());
        std::thread::sleep(Duration::from_millis(40));
        let maintenant = l.etat_cache();
        stable = if open_descriptors(f) == 0 && maintenant == avant { stable + 1 } else { 0 };
        avant = maintenant;
    }
    assert_eq!(open_descriptors(f), 0);
}

fn taille(r: &ReponsePage) -> (u32, u32) {
    assert_eq!(r.statut, 200, "{}", String::from_utf8_lossy(&r.octets));
    let img = image::load_from_memory(&r.octets).unwrap();
    (img.width(), img.height())
}

/// Bibliothèque autonome contenant un livre (fiche donnée) ; renvoie (biblio, lecteur).
fn autonome_avec(data: &Path, livre: LibraryBook) -> (Biblio, Lecteur) {
    let b = Biblio::nouvelle(data.to_path_buf());
    b.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    let cfg = b.store_autonome().unwrap();
    Store::open_existing(&cfg).unwrap().upsert(&[livre]).unwrap();
    b.ouvrir().unwrap();
    let l = Lecteur::nouveau(data.to_path_buf(), b.clone());
    (b, l)
}

/// Fiche : image 3 en tête, image 1 supprimée, image 2 tournée de 90°.
fn fiche(id: &str, fichier: &Path) -> LibraryBook {
    let mut liste = pages::full_list(&[], 4);
    pages::move_to_start(&mut liste, &[3]);
    pages::set_type(&mut liste, &[1], "Deleted");
    pages::set_rotation(&mut liste, &[2], "Rotate90");
    LibraryBook {
        id: id.into(),
        file: Some(fichier.to_string_lossy().into()),
        series: Some("Thalor".into()),
        number: Some("1".into()),
        page_count: Some(4),
        pages: PageList { page: liste.into() },
        ..Default::default()
    }
}

#[test]
fn uri_et_url_de_base() {
    assert_eq!(analyser_uri("/abc123/4", Some("l=1200")), Some(("abc123".into(), 4, Some(1200).into())));
    assert_eq!(analyser_uri("/abc123/0", None), Some(("abc123".into(), 0, None.into())));
    assert_eq!(analyser_uri("abc/2/", Some("x=1&l=99999")), Some(("abc".into(), 2, Some(16384).into())));
    assert_eq!(analyser_uri("/abc/2", Some("l=0")), Some(("abc".into(), 2, None.into())));
    assert_eq!(analyser_uri("/abc/2", Some("l=850.4")), Some(("abc".into(), 2, Some(850).into())));
    // Préchargement du front : `p=1` (la largeur, seule clé du cache, est inchangée).
    let pre = ParametresPage { largeur: Some(2048), prechargement: true };
    assert_eq!(analyser_uri("/abc/7", Some("l=2048&p=1")), Some(("abc".into(), 7, pre)));
    assert_eq!(analyser_uri("/abc/7", Some("p=1&l=2048&t=2")), Some(("abc".into(), 7, pre)));
    assert_eq!(analyser_uri("/abc/7", Some("l=2048&p=0")), Some(("abc".into(), 7, Some(2048).into())));
    assert_eq!(analyser_uri("/abc", None), None);
    assert_eq!(analyser_uri("/abc/x", None), None);
    assert_eq!(analyser_uri("/a.b/1", None), None, "jeton alphanumérique seulement");
    assert_eq!(analyser_uri("/abc/1/2", None), None);
    // La forme de l'adresse vient du service (plus d'un `cfg!(windows)` dans le lecteur) : les
    // deux formes Tauri et une base HTTP sont vérifiées sur toutes les plateformes.
    let d = std::env::temp_dir();
    let avec = |urls: crate::urls::BaseUrlImages| Lecteur::nouveau(d.clone(), Biblio::avec_urls(d.clone(), urls));
    assert_eq!(avec(crate::urls::BaseUrlImages::tauri(true)).url_base("j1"), "http://cr-page.localhost/j1");
    assert_eq!(avec(crate::urls::BaseUrlImages::tauri(false)).url_base("j1"), "cr-page://localhost/j1");
    assert_eq!(avec(crate::urls::BaseUrlImages::http("/api/c", "/api/page/")).url_base("j1"), "/api/page/j1");
    // Défaut (application Tauri) : comportement historique selon la plateforme.
    let defaut = Lecteur::nouveau(d.clone(), Biblio::nouvelle(d.clone())).url_base("j1");
    assert_eq!(defaut, if cfg!(windows) { "http://cr-page.localhost/j1" } else { "cr-page://localhost/j1" });
}

#[test]
fn cbz_hors_bibliotheque_pages_brutes_et_reduites() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Hors biblio.cbz");
    cbz_tailles(&f, 3);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&format!("\"{}\"", f.display())).unwrap();
    assert_eq!(o.id, None);
    assert_eq!(o.titre, "Hors biblio");
    assert_eq!(o.nb_pages, 3);
    assert_eq!(o.page_reprise, 0);
    assert_eq!(o.format, "eComic (ZIP)");
    assert_eq!(o.url_base, l.url_base(&o.jeton));
    assert_eq!(
        o.pages.iter().map(|p| (p.index, p.image, p.supprimee)).collect::<Vec<_>>(),
        [(0, 0, false), (1, 1, false), (2, 2, false)]
    );
    // Taille d'origine : PNG servi tel quel (aucun réencodage).
    let r = servir(&l, &o.jeton, 1, None);
    assert_eq!(r.mime, "image/png");
    assert_eq!(taille(&r), (110, 300));
    // Largeur maximale : réduite, JPEG (opaque).
    let r = servir(&l, &o.jeton, 2, Some(60));
    assert_eq!(r.mime, "image/jpeg");
    assert_eq!(taille(&r), (60, 150));
    // Plus large que l'image : servie telle quelle.
    assert_eq!(servir(&l, &o.jeton, 0, Some(500)).mime, "image/png");
    // Le fichier n'est pas gardé ouvert entre deux lectures (préchargement fini).
    #[cfg(target_os = "linux")]
    attendre_aucun_descripteur(&l, &f);
    // Index hors du livre, puis jeton inconnu après fermeture : 404.
    assert_eq!(servir(&l, &o.jeton, 3, None).statut, 404);
    assert!(l.url_page_base(&o.jeton).is_ok());
    l.fermer_livre(&o.jeton).unwrap();
    assert_eq!(servir(&l, &o.jeton, 0, None).statut, 404);
    assert!(l.url_page_base(&o.jeton).is_err());
    assert!(l.enregistrer_avancement(&o.jeton, 1, false).is_err());
    l.fermer_livre(&o.jeton).unwrap(); // deux fois : sans effet
    assert_eq!(l.etat_cache(), (0, 0), "pages du livre fermé retirées du cache");
    assert!(l.ouvrir_fichier(&d.path().join("absent.cbz").to_string_lossy()).is_err());
}

#[test]
fn jeton_inconnu_404() {
    let d = tempfile::tempdir().unwrap();
    let l = Lecteur::nouveau(d.path().to_path_buf(), Biblio::nouvelle(d.path().to_path_buf()));
    let r = servir(&l, "inconnu", 0, None);
    assert_eq!(r.statut, 404);
    assert!(String::from_utf8_lossy(&r.octets).contains("jeton inconnu"));
    assert!(l.ouvrir_livre("x").is_err(), "aucune bibliothèque ouverte");
}

#[test]
fn ordre_suppression_et_rotation_de_la_fiche() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Thalor 01.cbz");
    cbz_tailles(&f, 4);
    let (_b, l) = autonome_avec(&d.path().join("data"), fiche("livre-1", &f));
    let o = l.ouvrir_livre("livre-1").unwrap();
    assert_eq!(o.id.as_deref(), Some("livre-1"));
    assert_eq!(o.titre, "Thalor #1");
    // Liste complète dans l'ordre de la fiche : image 3 d'abord, image 1 supprimée, image 2 à
    // tourner de 90° (rotation laissée au front).
    assert_eq!(
        o.pages.iter().map(|p| (p.index, p.image, p.rotation, p.supprimee)).collect::<Vec<_>>(),
        [(0, 3, 0, false), (1, 0, 0, false), (2, 1, 0, true), (3, 2, 90, false)]
    );
    assert_eq!(o.nb_pages, 4);
    assert_eq!(taille(&servir(&l, &o.jeton, 0, None)), (130, 300), "image 3");
    assert_eq!(taille(&servir(&l, &o.jeton, 1, None)), (100, 300), "image 0");
    assert_eq!(taille(&servir(&l, &o.jeton, 2, None)), (110, 300), "page supprimée : servie quand même");
    let r = servir(&l, &o.jeton, 3, None);
    assert_eq!(r.mime, "image/png", "non tournée : octets d'origine");
    assert_eq!(taille(&r), (120, 300), "image 2");
    // Même fichier ouvert « hors bibliothèque » : la fiche est retrouvée par son chemin.
    let o2 = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    assert_eq!(o2.id.as_deref(), Some("livre-1"));
    assert_eq!(o2.pages.len(), 4);
}

#[test]
fn ordre_du_comicinfo_sans_fiche() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("ci.cbz");
    {
        let mut w = zip::ZipWriter::new(std::fs::File::create(&f).unwrap());
        w.start_file("ComicInfo.xml", zip::write::SimpleFileOptions::default()).unwrap();
        w.write_all(
            br#"<ComicInfo><Manga>YesAndRightToLeft</Manga><Pages><Page Image="1" Type="FrontCover" ImageWidth="110" ImageHeight="300"/><Page Image="0" Type="Deleted"/><Page Image="2" DoublePage="true"/></Pages></ComicInfo>"#,
        )
        .unwrap();
        for i in 0..3u32 {
            w.start_file(format!("{i}.png"), zip::write::SimpleFileOptions::default()).unwrap();
            let mut png = Vec::new();
            image::RgbaImage::from_pixel(100 + 10 * i, 300, image::Rgba([1, 2, 3, 255]))
                .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
                .unwrap();
            w.write_all(&png).unwrap();
        }
        w.finish().unwrap();
    }
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    assert!(o.manga);
    assert_eq!(o.pages.iter().map(|p| (p.image, p.supprimee)).collect::<Vec<_>>(), [(1, false), (0, true), (2, false)]);
    assert_eq!(o.pages[0].type_page.as_deref(), Some("FrontCover"));
    assert_eq!((o.pages[0].largeur, o.pages[0].hauteur, o.pages[0].double), (Some(110), Some(300), false));
    assert_eq!((o.pages[2].largeur, o.pages[2].double), (None, true));
    assert_eq!(o.pages[2].type_page, None);
}

#[test]
fn avancement_autonome_ecrit_dans_la_base_une_fois_par_seance() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("Thalor 01.cbz");
    cbz_tailles(&f, 4);
    let (b, l) = autonome_avec(&data, fiche("livre-1", &f));
    let o = l.ouvrir_livre("livre-1").unwrap();
    assert_eq!(o.page_reprise, 0);
    l.enregistrer_avancement(&o.jeton, 1, false).unwrap();
    // Mémoire locale tout de suite (numéros de page du livre ; fichier écrit en différé) ; base pas encore.
    assert_eq!(l.avancement_de(&f).map(|a| (a.page, a.page_max)), Some((1, 1)));
    let cfg = b.store_autonome().unwrap();
    let relire = || Store::open_existing(&cfg).unwrap().load(None).unwrap().get("livre-1").cloned().unwrap();
    assert_eq!(relire().current_page.unwrap_or(0), 0);
    l.enregistrer_avancement(&o.jeton, 99, false).unwrap(); // borné à la dernière page
    l.enregistrer_avancement(&o.jeton, 1, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    // Page courante 1 ; plus loin 3 (99 borné à la dernière page).
    let livre = relire();
    assert_eq!((livre.current_page, livre.last_page_read), (Some(1), Some(3)));
    // Fermeture du livre : l'avancement différé est écrit sur le disque.
    assert_eq!(crate::avancement::Memoire::nouvelle(data.clone()).lire(&f).map(|a| (a.page, a.page_max)), Some((1, 3)));
    assert!(livre.opened.is_some());
    assert_eq!(livre.read_percent(), Some(100));
    // Bibliothèque affichée à jour sans rechargement.
    let det = b.detail("livre-1").unwrap();
    assert_eq!(det.page_courante, Some(3));
    assert!(det.derniere_lecture.is_some());
    // Réouverture : reprise au rang 1.
    let o = l.ouvrir_livre("livre-1").unwrap();
    assert_eq!(o.page_reprise, 1);
    assert_eq!(o.page_reprise_comicrack, None, "base et mémoire locale d'accord");
    // « Terminé » : écrit tout de suite, une seule fois.
    l.enregistrer_avancement(&o.jeton, 0, true).unwrap();
    assert_eq!(relire().current_page, Some(0));
    l.enregistrer_avancement(&o.jeton, 2, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    assert_eq!(relire().current_page, Some(0), "déjà enregistrée pour cette séance");
    assert_eq!(relire().last_page_read, Some(3));
}

#[test]
fn mode_comicrack_lecture_seule_memoire_locale() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("Thalor 01.cbz");
    cbz_tailles(&f, 4);
    let mut livre = fiche("cr-1", &f);
    livre.current_page = Some(2); // ComicRack s'est arrêté sur la page supprimée → reprise à la 3
    let b = Biblio::nouvelle(data.clone());
    b.installer(Mode::Comicrack, ComicDatabase::from_books(vec![livre]), None);
    let l = Lecteur::nouveau(data.clone(), b.clone());
    let o = l.ouvrir_livre("cr-1").unwrap();
    assert_eq!((o.page_reprise, o.page_reprise_comicrack), (3, None), "page de ComicRack");
    l.enregistrer_avancement(&o.jeton, 1, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    // Rien d'écrit dans ComicRack : la fiche affichée est inchangée.
    assert_eq!(b.livre("cr-1").unwrap().current_page, Some(2));
    assert!(b.livre("cr-1").unwrap().opened.is_none());
    // Mémoire locale : page de ComicRust, différente de celle de ComicRack → les deux.
    let o = l.ouvrir_livre("cr-1").unwrap();
    assert_eq!((o.page_reprise, o.page_reprise_comicrack), (1, Some(3)));
    l.fermer_livre(&o.jeton).unwrap();
}

/// Relecture d'un livre lu (C-06) : notée dans `avancement.json` seulement, fiche ComicRack
/// intacte, détail « lu » + relecture ; finie quand la fin est revue.
#[test]
fn relecture_d_un_livre_lu_memorisee_sans_toucher_la_fiche() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("Thalor 01.cbz");
    cbz_tailles(&f, 4);
    let mut livre = fiche("cr-1", &f);
    livre.last_page_read = Some(3); // lu à 100 % dans ComicRack
    let b = Biblio::nouvelle(data.clone());
    b.installer(Mode::Comicrack, ComicDatabase::from_books(vec![livre]), None);
    let l = Lecteur::nouveau(data.clone(), b.clone());
    let memoire = || crate::avancement::Memoire::nouvelle(data.clone()).lire(&f).unwrap();
    let o = l.ouvrir_livre("cr-1").unwrap();
    l.enregistrer_avancement(&o.jeton, 0, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    assert!(memoire().relecture, "séance ouverte sur un livre lu : relecture");
    assert_eq!(b.livre("cr-1").unwrap().last_page_read, Some(3), "fiche ComicRack intacte");
    let mut det = b.detail("cr-1").unwrap();
    l.completer_detail(&mut det);
    assert!(det.lu);
    assert_eq!(det.relecture.map(|r| (r.page, r.total)), Some((1, 4)));
    // Relecture menée jusqu'au bout : plus de relecture en cours, même en revenant en arrière.
    let o = l.ouvrir_livre("cr-1").unwrap();
    l.enregistrer_avancement(&o.jeton, 99, true).unwrap();
    l.enregistrer_avancement(&o.jeton, 0, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    assert!(!memoire().relecture);
    let mut det = b.detail("cr-1").unwrap();
    l.completer_detail(&mut det);
    assert_eq!((det.lu, det.relecture), (true, None));
}

/// Première lecture (livre non lu) : jamais une relecture, même en revenant en arrière après
/// la fin.
#[test]
fn premiere_lecture_n_est_pas_une_relecture() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let f = d.path().join("Thalor 01.cbz");
    cbz_tailles(&f, 4);
    let b = Biblio::nouvelle(data.clone());
    b.installer(Mode::Comicrack, ComicDatabase::from_books(vec![fiche("cr-1", &f)]), None);
    let l = Lecteur::nouveau(data.clone(), b.clone());
    let o = l.ouvrir_livre("cr-1").unwrap();
    l.enregistrer_avancement(&o.jeton, 1, false).unwrap();
    l.enregistrer_avancement(&o.jeton, 99, true).unwrap();
    l.enregistrer_avancement(&o.jeton, 0, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    let a = crate::avancement::Memoire::nouvelle(data.clone()).lire(&f).unwrap();
    assert_eq!((a.page, a.relecture, a.pourcentage()), (0, false, Some(100)));
}

#[test]
fn cache_borne() {
    let page = |n: usize| Arc::new(PageServie { mime: "image/jpeg", octets: vec![0; n] });
    let cle = |i: usize| ("j".to_string(), i, None);
    let mut c = CachePages::nouveau(250, 3);
    c.inserer(cle(0), page(100));
    c.inserer(cle(1), page(100));
    assert!(c.prendre(&cle(0)).is_some()); // 0 devient la plus récente
    c.inserer(cle(2), page(100)); // 300 > 250 : la moins récente (1) part
    assert!(!c.contient(&cle(1)) && c.contient(&cle(0)) && c.contient(&cle(2)));
    assert_eq!(c.octets(), 200);
    c.inserer(cle(3), page(10));
    c.inserer(cle(4), page(10)); // 4 entrées > 3
    assert_eq!(c.len(), 3);
    c.inserer(cle(5), page(1000)); // seule au-delà du plafond : gardée seule
    assert_eq!((c.len(), c.octets()), (1, 1000));
    c.inserer(cle(5), page(20)); // remplacée
    assert_eq!((c.len(), c.octets()), (1, 20));
    c.inserer(("autre".into(), 0, None), page(5));
    c.purger("j");
    assert_eq!((c.len(), c.octets()), (1, 5));

    // Dans le lecteur : 8 pages servies, préchargement compris, jamais plus de 3 en cache.
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("long.cbz");
    cbz_tailles(&f, 8);
    let b = Biblio::nouvelle(d.path().to_path_buf());
    let l = Lecteur::avec_reglages(d.path().to_path_buf(), b, CachePages::nouveau(usize::MAX, 3), DELAI_PAGE);
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    for i in 0..8 {
        assert_eq!(servir(&l, &o.jeton, i, None).statut, 200);
        assert!(l.etat_cache().1 <= 3);
    }
}

#[test]
fn prechargement_des_pages_suivantes() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("livre.cbz");
    cbz_tailles(&f, 6);
    let l = Lecteur::nouveau(d.path().to_path_buf(), Biblio::nouvelle(d.path().to_path_buf()));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    // Miniature (bandeau) : aucun préchargement.
    servir(&l, &o.jeton, 3, Some(256));
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(l.etat_cache().1, 1, "une miniature ne précharge rien");
    servir(&l, &o.jeton, 1, Some(512));
    // Pages 2, 3, 4 et 0 préparées en arrière-plan (même largeur).
    let attendues = [2usize, 3, 4, 0];
    let debut = Instant::now();
    loop {
        let c = l.cache.lock().unwrap();
        if attendues.iter().all(|&i| c.contient(&(o.jeton.clone(), i, Some(512)))) {
            assert!(!c.contient(&(o.jeton.clone(), 5, Some(512))), "au-delà de ±N : pas préchargée");
            break;
        }
        drop(c);
        assert!(debut.elapsed() < Duration::from_secs(20), "préchargement attendu");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn veilleur_repond_504_apres_le_delai() {
    let attentes: Arc<Attentes> = Arc::default();
    lancer_veilleur(Arc::downgrade(&attentes));
    let (tx, rx) = mpsc::channel();
    let r = Reponse::nouvelle(move |p| tx.send(p.statut).unwrap());
    attentes.liste.lock().unwrap().push((Instant::now() + Duration::from_millis(50), r.clone()));
    attentes.cv.notify_one();
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(504));
    // Sans sondage : le veilleur dort jusqu'à l'échéance d'une requête arrivée pendant son sommeil.
    let (tx, rx) = mpsc::channel();
    let r2 = Reponse::nouvelle(move |p| tx.send(p.statut).unwrap());
    std::thread::sleep(Duration::from_millis(100));
    attentes.liste.lock().unwrap().push((Instant::now() + Duration::from_millis(80), r2));
    attentes.cv.notify_one();
    let debut = Instant::now();
    assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(504));
    assert!(debut.elapsed() < Duration::from_secs(2), "réveil à l'échéance, pas après VEILLE_MAX");
    // Une seule réponse : le fil du livre qui finit plus tard ne répond plus.
    assert!(!r.repondre(ReponsePage::erreur(200, "")));
}

#[test]
fn livre_reecrit_pendant_la_lecture_rouvert() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("livre.cbz");
    cbz_tailles(&f, 3);
    let l = Lecteur::nouveau(d.path().to_path_buf(), Biblio::nouvelle(d.path().to_path_buf()));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    assert_eq!(servir(&l, &o.jeton, 0, Some(1000)).statut, 200);
    // Infos écrites dans le CBZ (comme ComicRack) : le fichier change.
    std::thread::sleep(Duration::from_millis(1100)); // date de modification différente
    comicrust_core::writer::write_comic_info(&f, r#"<ComicBook Id="x"><Series>S</Series></ComicBook>"#).unwrap();
    assert_eq!(taille(&servir(&l, &o.jeton, 2, Some(999))), (120, 300));
}

#[test]
fn image_seule_ouvre_son_dossier() {
    let d = tempfile::tempdir().unwrap();
    for (i, n) in ["p1.png", "p2.png", "p10.png"].iter().enumerate() {
        image::RgbaImage::from_pixel(50 + i as u32, 80, image::Rgba([0, 0, 0, 255])).save(d.path().join(n)).unwrap();
    }
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&d.path().join("p2.png").to_string_lossy()).unwrap();
    assert_eq!(o.format, "Dossier d'images");
    assert_eq!(o.nb_pages, 3);
    assert_eq!(o.page_reprise, 1, "p2 après p1, avant p10 (ordre naturel)");
    assert_eq!(taille(&servir(&l, &o.jeton, 2, None)), (52, 80));
    // Le dossier lui-même.
    let o = l.ouvrir_fichier(&d.path().to_string_lossy()).unwrap();
    assert_eq!((o.nb_pages, o.page_reprise), (3, 0));
}

#[test]
fn trop_de_livres_ouverts_le_plus_ancien_ferme() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("l.cbz");
    cbz_tailles(&f, 2);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let jetons: Vec<String> =
        (0..=SESSIONS_MAX).map(|_| l.ouvrir_fichier(&f.to_string_lossy()).unwrap().jeton).collect();
    assert!(l.url_page_base(&jetons[0]).is_err(), "le plus ancien est fermé");
    assert!(jetons[1..].iter().all(|j| l.url_page_base(j).is_ok()));
    l.fermer_tout();
    assert!(jetons.iter().all(|j| l.url_page_base(j).is_err()));
}

/// Les séances de vignettes (onglet Pages) n'évincent jamais la séance du lecteur ; un livre
/// ouvert dans le lecteur évince d'abord les séances de vignettes.
#[test]
fn vignettes_n_evincent_pas_le_lecteur() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("l.cbz");
    cbz_tailles(&f, 2);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let lecture = l.ouvrir_fichier(&f.to_string_lossy()).unwrap().jeton;
    std::thread::sleep(Duration::from_millis(5));
    let vignettes: Vec<String> = (0..SESSIONS_MAX + 2).map(|_| l.ouvrir_vignettes(&f).unwrap().jeton).collect();
    assert!(l.url_page_base(&lecture).is_ok(), "le livre du lecteur reste ouvert");
    assert!(l.url_page_base(vignettes.last().unwrap()).is_ok());
    // Nouveaux livres dans le lecteur : les vignettes partent avant la séance de lecture.
    let autres: Vec<String> = (0..2).map(|_| l.ouvrir_fichier(&f.to_string_lossy()).unwrap().jeton).collect();
    assert!(l.url_page_base(&lecture).is_ok(), "vignettes évincées d'abord");
    assert!(autres.iter().all(|j| l.url_page_base(j).is_ok()));
    l.fermer_tout();
}

#[test]
fn contrat_json_en_camel_case() {
    let o = LivreOuvert {
        jeton: "j".into(),
        id: None,
        titre: "T".into(),
        fichier: "f".into(),
        format: "eComic (ZIP)".into(),
        nb_pages: 1,
        page_reprise: 0,
        page_reprise_comicrack: None,
        manga: false,
        url_base: "u".into(),
        pages: vec![PageInfo {
            index: 0,
            image: 0,
            largeur: None,
            hauteur: None,
            double: false,
            type_page: Some("FrontCover".into()),
            supprimee: false,
            rotation: 0,
        }],
    };
    let v = serde_json::to_value(&o).unwrap();
    assert_eq!(
        v,
        serde_json::json!({
            "jeton": "j", "titre": "T", "fichier": "f", "format": "eComic (ZIP)", "nbPages": 1,
            "pageReprise": 0, "manga": false, "urlBase": "u",
            "pages": [{"index": 0, "image": 0, "double": false, "type": "FrontCover",
                       "supprimee": false, "rotation": 0}]
        })
    );
}

#[test]
fn produire_page_tourne_et_reduit() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("l.cbz");
    cbz_tailles(&f, 3);
    let mut livre = comicrust_core::open_book(&f).unwrap();
    let p = produire_page(livre.as_mut(), 2, 90, None).unwrap();
    assert_eq!(p.mime, "image/jpeg");
    assert_eq!(image::load_from_memory(&p.octets).unwrap().dimensions(), (300, 120));
    let p = produire_page(livre.as_mut(), 2, 0, Some(60)).unwrap();
    assert_eq!(image::load_from_memory(&p.octets).unwrap().dimensions(), (60, 150));
    // Transparence gardée : PNG.
    let img = image::RgbaImage::from_pixel(40, 20, image::Rgba([0, 0, 0, 0]));
    assert_eq!(encoder(img, Some(20)).unwrap().mime, "image/png");
    assert!(produire_page(livre.as_mut(), 9, 0, None).is_err());
}

/// L'état géré par Tauri (`app.rs`, compilé seulement sous Windows en CI) doit être partageable.
#[test]
fn etat_tauri_partageable() {
    fn partageable<T: Send + Sync + Clone + 'static>() {}
    partageable::<Lecteur>();
    partageable::<Biblio>();
}

/// Recette tauri-v0.4.0 (os error 5 sous Windows) : livre affiché dans le lecteur **et** dans
/// l'onglet Pages ; avant l'écriture, le fichier est libéré (aucun descripteur, lectures
/// suspendues), écrit, puis les séances le rechargent.
#[test]
fn fichier_libere_pendant_l_ecriture_puis_recharge() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Libere.cbz");
    cbz_tailles(&f, 4);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    let v = l.ouvrir_vignettes(&f).unwrap();
    assert_eq!(v.noms.len(), 4);
    assert_eq!(v.url_base, l.url_base(&v.jeton));
    for i in 0..4 {
        assert_eq!(servir(&l, &v.jeton, i, Some(192)).statut, 200, "vignette {i}");
    }
    assert_eq!(servir(&l, &o.jeton, 1, Some(1000)).statut, 200);
    #[cfg(target_os = "linux")]
    attendre_aucun_descripteur(&l, &f);

    let garde = l.liberer(std::slice::from_ref(&f));
    assert!(crate::liberation::en_ecriture(&f));
    assert_eq!(l.etat_cache().1, 0, "pages du fichier oubliées");
    #[cfg(target_os = "linux")]
    assert_eq!(comicrust_core::providers::on_demand::open_descriptors(&f), 0);
    // Une page demandée pendant l'écriture attend (le fichier n'est pas ouvert).
    let (tx, rx) = mpsc::channel();
    l.servir(&o.jeton, 3, Some(1000), move |r| tx.send(r).unwrap());
    assert!(rx.recv_timeout(Duration::from_millis(300)).is_err(), "lecture suspendue pendant l'écriture");
    #[cfg(target_os = "linux")]
    assert_eq!(comicrust_core::providers::on_demand::open_descriptors(&f), 0);
    let ecrit =
        comicrust_core::writer::write_comic_info(&f, r#"<ComicBook Id="x"><Series>Libéré</Series></ComicBook>"#)
            .unwrap();
    assert_eq!(ecrit, comicrust_core::writer::Outcome::Written);
    drop(garde);
    // Écriture finie : la page attendue arrive, lue dans le fichier réécrit.
    let r = rx.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(taille(&r), (130, 300));
    assert_eq!(taille(&servir(&l, &v.jeton, 2, Some(192))).0, 120, "plus étroite que 192 : taille d'origine");
    assert!(!crate::liberation::en_ecriture(&f));
    #[cfg(target_os = "linux")]
    attendre_aucun_descripteur(&l, &f);
    // La séance de vignettes n'écrit aucun avancement.
    l.fermer_livre(&v.jeton).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
}

/// Revue étape 4 : une lecture commencée juste après la réservation du fichier (préchargement
/// ou page demandée entre `reserver` et l'envoi de `Liberer`) ne doit pas faire attendre
/// l'écriture jusqu'à `DELAI_LIBERATION` : le fil accuse réception pendant qu'il attend.
#[test]
fn lecture_en_attente_n_interbloque_pas_la_liberation() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Course.cbz");
    cbz_tailles(&f, 4);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    // Réservation seule (comme au tout début de `liberer`), puis une page demandée : le fil
    // se met à attendre la fin de l'écriture.
    let reservation = crate::liberation::reserver([f.as_path()]);
    let (tx, rx) = mpsc::channel();
    l.servir(&o.jeton, 2, Some(1000), move |r| tx.send(r).unwrap());
    std::thread::sleep(Duration::from_millis(200));
    let debut = Instant::now();
    let garde = l.liberer(std::slice::from_ref(&f));
    assert!(debut.elapsed() < Duration::from_secs(3), "libération bloquée {:?}", debut.elapsed());
    assert!(rx.recv_timeout(Duration::from_millis(100)).is_err(), "lecture toujours suspendue");
    drop(reservation);
    assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "suspendue tant que la garde vit");
    drop(garde);
    let r = rx.recv_timeout(Duration::from_secs(20)).unwrap();
    assert_eq!(taille(&r), (120, 300));
    l.fermer_livre(&o.jeton).unwrap();
}

/// C-05 (recettes tauri-v0.7.3 / v0.8.0) : A ouvert, page 5, fermé ; puis B ouvert, page 3,
/// fermé ; le Détail de A (resélectionné) doit montrer la page 5.
fn scenario_c05(b: &Biblio, l: &Lecteur, a: &str, bb: &str) -> crate::biblio::LivreDetail {
    let o = l.ouvrir_livre(a).unwrap();
    l.enregistrer_avancement(&o.jeton, 4, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    let mut det = b.detail(a).unwrap();
    l.completer_detail(&mut det);
    assert_eq!(det.page_lue, Some(5), "Détail de A juste après sa fermeture (C-06)");
    let o = l.ouvrir_livre(bb).unwrap();
    l.enregistrer_avancement(&o.jeton, 2, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    let mut det_b = b.detail(bb).unwrap();
    l.completer_detail(&mut det_b);
    assert_eq!(det_b.page_lue, Some(3), "Détail de B");
    let mut det = b.detail(a).unwrap();
    l.completer_detail(&mut det);
    det
}

fn fiche_simple(id: &str, fichier: &Path, pages: u32) -> LibraryBook {
    LibraryBook {
        id: id.into(),
        file: Some(fichier.to_string_lossy().into()),
        series: Some("Thalor".into()),
        number: Some(id.into()),
        page_count: Some(pages),
        ..Default::default()
    }
}

#[test]
fn c05_detail_du_premier_livre_apres_un_second_autonome() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let (fa, fb) = (d.path().join("A.cbz"), d.path().join("B.cbz"));
    cbz_tailles(&fa, 10);
    cbz_tailles(&fb, 10);
    let b = Biblio::nouvelle(data.clone());
    b.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    let cfg = b.store_autonome().unwrap();
    Store::open_existing(&cfg).unwrap().upsert(&[fiche_simple("a", &fa, 10), fiche_simple("b", &fb, 10)]).unwrap();
    b.ouvrir().unwrap();
    let l = Lecteur::nouveau(data.clone(), b.clone());
    let det = scenario_c05(&b, &l, "a", "b");
    assert_eq!((det.page_lue, det.progression), (Some(5), Some(50)));
}

/// C-05, cas réel : A lu jusqu'au bout se rouvre à sa **dernière page** (page mémorisée) ; le
/// lecteur n'envoie rien tant qu'il n'a pas quitté cette page (correctif du front) ; relu jusqu'à
/// la page 5 puis fermé, B lu, A resélectionné : « lu », relecture en cours page 5.
#[test]
fn c05_livre_lu_rouvert_a_sa_derniere_page_puis_relu() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let (fa, fb) = (d.path().join("A.cbz"), d.path().join("B.cbz"));
    cbz_tailles(&fa, 10);
    cbz_tailles(&fb, 10);
    let b = Biblio::nouvelle(data.clone());
    b.configurer(&ChoixPremierDemarrage { mode: Mode::Autonome, chemin_ini: None }).unwrap();
    let cfg = b.store_autonome().unwrap();
    Store::open_existing(&cfg).unwrap().upsert(&[fiche_simple("a", &fa, 10), fiche_simple("b", &fb, 10)]).unwrap();
    b.ouvrir().unwrap();
    let l = Lecteur::nouveau(data.clone(), b.clone());
    let o = l.ouvrir_livre("a").unwrap();
    l.enregistrer_avancement(&o.jeton, 9, true).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    // Réouverture : reprise à la dernière page (comme la version egui).
    let o = l.ouvrir_livre("a").unwrap();
    assert_eq!(o.page_reprise, 9);
    l.enregistrer_avancement(&o.jeton, 0, false).unwrap();
    l.enregistrer_avancement(&o.jeton, 4, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    let o = l.ouvrir_livre("b").unwrap();
    l.enregistrer_avancement(&o.jeton, 2, false).unwrap();
    l.fermer_livre(&o.jeton).unwrap();
    let mut det = b.detail("a").unwrap();
    l.completer_detail(&mut det);
    assert!(det.lu);
    assert_eq!(det.relecture.map(|r| (r.page, r.total)), Some((5, 10)));
}

#[test]
fn c05_detail_du_premier_livre_apres_un_second_comicrack() {
    let d = tempfile::tempdir().unwrap();
    let data = d.path().join("data");
    let (fa, fb) = (d.path().join("A.cbz"), d.path().join("B.cbz"));
    cbz_tailles(&fa, 10);
    cbz_tailles(&fb, 10);
    let b = Biblio::nouvelle(data.clone());
    b.installer(
        Mode::Comicrack,
        ComicDatabase::from_books(vec![fiche_simple("a", &fa, 10), fiche_simple("b", &fb, 10)]),
        None,
    );
    let l = Lecteur::nouveau(data.clone(), b.clone());
    let det = scenario_c05(&b, &l, "a", "b");
    assert_eq!((det.page_lue, det.progression), (Some(5), Some(50)));
}

#[test]
fn cors_limite_a_l_origine_de_l_application() {
    assert_eq!(origine_cors(Some("http://tauri.localhost")), Some("http://tauri.localhost"));
    assert_eq!(origine_cors(Some("tauri://localhost")), Some("tauri://localhost"));
    assert_eq!(origine_cors(Some("https://evil.example")), None);
    assert_eq!(origine_cors(Some("http://tauri.localhost.evil.example")), None);
    assert_eq!(origine_cors(Some("null")), None);
    assert_eq!(origine_cors(None), None);
    // Tests compilés en mode debug : le serveur Vite est admis (jamais dans la version livrée).
    assert_eq!(origine_cors(Some("http://localhost:5173")), Some("http://localhost:5173"));
}

/// Ordre de la file du fil : pages affichées (la dernière demandée d'abord), puis miniatures dans
/// l'ordre de leur demande.
#[test]
fn file_demandes_pages_affichees_puis_miniatures_dans_l_ordre() {
    assert!(est_miniature(Some(192)) && est_miniature(Some(256)) && est_miniature(Some(LARGEUR_MINIATURE)));
    assert!(!est_miniature(None) && !est_miniature(Some(LARGEUR_MINIATURE + 1)) && !est_miniature(Some(512)));
    let mut f = FileDemandes::nouvelle();
    f.ajouter(1, Some(1536), "grande 1");
    for i in 0..4 {
        f.ajouter(i, Some(256), ["mini 0", "mini 1", "mini 2", "mini 3"][i]);
    }
    f.ajouter(2, Some(1536), "grande 2");
    f.ajouter(4, Some(192), "vignette 4");
    f.ajouter(3, None, "origine 3");
    let mut ordre = Vec::new();
    while let Some((_, (_, _, r))) = f.suivante() {
        ordre.push(r);
    }
    assert!(f.is_empty());
    assert_eq!(ordre, ["origine 3", "grande 2", "grande 1", "mini 0", "mini 1", "mini 2", "mini 3", "vignette 4"]);
}

/// Recette tauri-v1.0.6 (« le préchargement passe devant la page affichée pendant une navigation
/// rapide ») : le fil produit la page 4 ; le front a demandé les préchargements autour d'elle
/// (5, 6, 7, 3), puis l'utilisateur est passé par la page 5 pour s'arrêter sur la 6, dont le front
/// précharge les voisines (7, 8, 9, 5). La page 6 sort la première ; puis ses préchargements, dans
/// l'ordre ; puis la page quittée 5 ; puis la miniature ; enfin les préchargements dépassés.
/// Avant le correctif, tout ce qui n'était pas une miniature passait « le dernier demandé d'abord » :
/// 5, 9, 8, 7, puis seulement la page 6.
#[test]
fn file_demandes_page_affichee_avant_prechargements_et_pages_quittees() {
    let pre = |l| ParametresPage { largeur: Some(l), prechargement: true };
    let mut f = FileDemandes::nouvelle();
    f.ajouter(4, Some(2048), "affichée 4");
    assert_eq!(f.suivante(), Some((Rang::Affichee, (4, Some(2048), "affichée 4"))));
    for (i, r) in [(5, "pré 5 (autour de 4)"), (6, "pré 6 (autour de 4)"), (7, "pré 7 (autour de 4)"), (3, "pré 3")]
    {
        f.ajouter(i, pre(2048), r);
    }
    f.ajouter(0, Some(256), "mini 0");
    f.ajouter(5, Some(2048), "affichée 5");
    f.ajouter(6, Some(2048), "affichée 6");
    for (i, r) in [(7, "pré 7"), (8, "pré 8"), (9, "pré 9"), (5, "pré 5")] {
        f.ajouter(i, pre(2048), r);
    }
    let mut ordre = Vec::new();
    while let Some((rang, (_, _, r))) = f.suivante() {
        ordre.push((rang, r));
    }
    use Rang::*;
    assert_eq!(
        ordre,
        [
            (Affichee, "affichée 6"),
            (Prechargement, "pré 7"),
            (Prechargement, "pré 8"),
            (Prechargement, "pré 9"),
            (Prechargement, "pré 5"),
            (Quittee, "affichée 5"),
            (Miniature, "mini 0"),
            (PrechargementDepasse, "pré 5 (autour de 4)"),
            (PrechargementDepasse, "pré 6 (autour de 4)"),
            (PrechargementDepasse, "pré 7 (autour de 4)"),
            (PrechargementDepasse, "pré 3"),
        ]
    );
    // Planche double (6-7) : la page 6 sortie en premier, la 7 (demandée juste avant) suit aussitôt,
    // devant les miniatures ; une page affichée servie du cache rend aussi les autres « quittées ».
    f.ajouter(1, Some(256), "mini 1");
    f.ajouter(7, Some(2048), "affichée 7");
    f.ajouter(6, Some(2048), "affichée 6");
    assert_eq!(f.suivante(), Some((Affichee, (6, Some(2048), "affichée 6"))));
    assert_eq!(f.suivante(), Some((Quittee, (7, Some(2048), "affichée 7"))));
    f.ajouter(8, Some(2048), "affichée 8");
    f.ajouter(9, pre(2048), "pré 9");
    f.affichee_servie_du_cache();
    assert_eq!(f.suivante(), Some((Quittee, (8, Some(2048), "affichée 8"))));
    assert_eq!(f.suivante(), Some((Miniature, (1, Some(256), "mini 1"))));
    assert_eq!(f.suivante(), Some((PrechargementDepasse, (9, Some(2048), "pré 9"))));
    assert!(f.is_empty());
}

/// Même cas de bout en bout, fil occupé par une écriture en cours (comme un NAS lent) : la page
/// affichée sort avant les préchargements du front (`p=1`) demandés après elle, avant la page
/// quittée et avant ceux, dépassés, demandés autour de l'ancienne page. Un préchargement remplit
/// le cache de la page affichée (même clé : `p=1` n'en fait pas partie).
#[test]
fn page_affichee_avant_les_prechargements_du_front() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Rapide.cbz");
    cbz_tailles(&f, 12);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    let (tx, rx) = mpsc::channel::<(usize, bool, u16)>();
    let demander = |index: usize, largeur: u32, prechargement: bool| {
        let tx = tx.clone();
        let p = ParametresPage { largeur: Some(largeur), prechargement };
        l.servir(&o.jeton, index, p, move |r| tx.send((index, prechargement, r.statut)).unwrap());
    };
    // Fil occupé : une miniature le bloque sur l'écriture réservée.
    let reservation = crate::liberation::reserver([f.as_path()]);
    demander(11, 256, false);
    std::thread::sleep(Duration::from_millis(200));
    // Préchargements autour de la page 0, puis navigation rapide 3 → 5, puis préchargements
    // autour de la page 5 (front sans attente du chargement de la page affichée).
    demander(1, 1024, true);
    demander(2, 1024, true);
    demander(0, 256, false);
    demander(3, 1024, false);
    demander(5, 1024, false);
    for i in [6, 7, 4] {
        demander(i, 1024, true);
    }
    std::thread::sleep(Duration::from_millis(200));
    drop(reservation);
    let ordre: Vec<(usize, bool)> = (0..9)
        .map(|_| {
            let (i, p, statut) = rx.recv_timeout(Duration::from_secs(20)).expect("réponse attendue");
            assert_eq!(statut, 200);
            (i, p)
        })
        .collect();
    assert_eq!(
        ordre,
        [(11, false), (5, false), (6, true), (7, true), (4, true), (3, false), (0, false), (1, true), (2, true)],
        "page affichée, ses préchargements, page quittée, miniature, préchargements dépassés"
    );
    // Page préchargée : la page affichée la trouve dans le cache (même clé).
    assert!(l.cache.lock().unwrap().contient(&(o.jeton.clone(), 6, Some(1024))));
    l.fermer_livre(&o.jeton).unwrap();
}

/// Recette tauri-v1.0.5 (miniatures vides) : le fil, occupé (ici par une écriture en cours qui le
/// fait attendre, comme un NAS lent), reçoit la page affichée puis les miniatures du bandeau ; une
/// fois libre, il sert la page affichée **avant** les miniatures, et les miniatures **dans l'ordre**
/// de leur demande (avant le correctif : miniatures de la dernière à la première, page affichée
/// en dernier).
#[test]
fn page_affichee_avant_les_miniatures_et_miniatures_dans_l_ordre() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Bandeau.cbz");
    cbz_tailles(&f, 8);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let o = l.ouvrir_fichier(&f.to_string_lossy()).unwrap();
    let (tx, rx) = mpsc::channel::<(usize, Option<u32>, u16)>();
    let demander = |index: usize, largeur: Option<u32>| {
        let tx = tx.clone();
        l.servir(&o.jeton, index, largeur, move |r| tx.send((index, largeur, r.statut)).unwrap());
    };
    // Fil occupé : une première miniature le bloque sur l'écriture réservée.
    let reservation = crate::liberation::reserver([f.as_path()]);
    demander(7, Some(256));
    std::thread::sleep(Duration::from_millis(200));
    // Ouverture du lecteur, bandeau visible : la page affichée, puis les miniatures 0 à 5.
    demander(2, Some(1536));
    for i in 0..6 {
        demander(i, Some(256));
    }
    std::thread::sleep(Duration::from_millis(200));
    drop(reservation);
    let ordre: Vec<(usize, Option<u32>)> = (0..8)
        .map(|_| {
            let (i, l, statut) = rx.recv_timeout(Duration::from_secs(20)).expect("réponse attendue");
            assert_eq!(statut, 200);
            (i, l)
        })
        .collect();
    let mut attendu = vec![(7, Some(256)), (2, Some(1536))];
    attendu.extend((0..6).map(|i| (i, Some(256))));
    assert_eq!(ordre, attendu, "page affichée d'abord, puis miniatures de gauche à droite");
    l.fermer_livre(&o.jeton).unwrap();
}

/// Le front et le fil s'accordent sur ce qu'est une miniature : la largeur du bandeau
/// (`LARGEUR_MINIATURE` de `frontend/src/lib/lecteur.ts`) est sous le seuil du fil, et la plus
/// petite largeur d'une page affichée (multiple de 512) au-dessus.
#[test]
fn largeur_miniature_du_front_sous_le_seuil() {
    let ts = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/src/lib/lecteur.ts"))
        .unwrap();
    let front: u32 = ts
        .lines()
        .find_map(|l| l.trim().strip_prefix("export const LARGEUR_MINIATURE = "))
        .and_then(|v| v.trim_end_matches(';').trim().parse().ok())
        .expect("LARGEUR_MINIATURE dans frontend/src/lib/lecteur.ts");
    assert!(est_miniature(Some(front)), "miniature du bandeau ({front}) au-delà du seuil {LARGEUR_MINIATURE}");
    assert!(!est_miniature(Some(512)), "une page affichée (multiple de 512) n'est pas une miniature");
}

/// Recette tauri-v1.0.7 (ME-01) : une page terminée par le fil du livre **après** la fermeture
/// (lecture lente en cours, comme sur un NAS) ne doit pas revenir dans le cache. Le fil est
/// bloqué sur une page qui est un tube nommé (Linux) : la lecture n'aboutit que lorsque le test
/// y écrit, une fois le livre fermé.
#[cfg(target_os = "linux")]
#[test]
fn page_terminee_apres_la_fermeture_hors_du_cache() {
    let d = tempfile::tempdir().unwrap();
    let dossier = d.path().join("Album");
    std::fs::create_dir(&dossier).unwrap();
    let png = |i: u8| {
        let img = image::RgbaImage::from_pixel(40, 60, image::Rgba([i * 40, 80, 160, 255]));
        let mut v = Vec::new();
        img.write_to(&mut std::io::Cursor::new(&mut v), image::ImageFormat::Png).unwrap();
        v
    };
    for i in 0..3u8 {
        std::fs::write(dossier.join(format!("{:02}.png", i + 1)), png(i)).unwrap();
    }
    let l = Lecteur::avec_reglages(
        d.path().join("data"),
        Biblio::nouvelle(d.path().join("data")),
        CachePages::nouveau(CACHE_OCTETS, CACHE_ENTREES),
        Duration::from_secs(30),
    );
    let o = l.ouvrir_fichier(&dossier.to_string_lossy()).unwrap();
    assert_eq!(o.nb_pages, 3);
    // La page 2 devient un tube : sa lecture bloque le fil jusqu'à ce que le test y écrive.
    let tube = dossier.join("02.png");
    std::fs::remove_file(&tube).unwrap();
    let ok = std::process::Command::new("mkfifo").arg(&tube).status().unwrap();
    assert!(ok.success(), "mkfifo indisponible");
    let (tx, rx) = mpsc::channel();
    l.servir(&o.jeton, 1, None, move |r| tx.send(r.statut).unwrap());
    std::thread::sleep(Duration::from_millis(300));
    // Fermeture pendant la lecture, puis la lecture aboutit.
    l.fermer_livre(&o.jeton).unwrap();
    let octets = png(1);
    let ecrivain = std::thread::spawn(move || std::fs::write(&tube, octets).unwrap());
    let _ = rx.recv_timeout(Duration::from_secs(20)).expect("réponse attendue");
    ecrivain.join().unwrap();
    // Le fil a fini (préchargements éventuels compris) : laisse-lui le temps de s'arrêter.
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(l.etat_cache(), (0, 0), "page d'un livre fermé remise dans le cache");
}

/// Écriture des infos en arrière-plan : ouvrir un livre dont le fichier est en cours d'écriture
/// attend la fin de l'écriture de ce fichier (jamais de lecture d'un fichier à moitié écrit), puis
/// s'ouvre sur le fichier réécrit.
#[test]
fn ouverture_attend_la_fin_de_l_ecriture_du_fichier() {
    let d = tempfile::tempdir().unwrap();
    let f = d.path().join("Ecriture.cbz");
    cbz_tailles(&f, 3);
    let l = Lecteur::nouveau(d.path().join("data"), Biblio::nouvelle(d.path().join("data")));
    let reservation = crate::liberation::reserver([f.as_path()]);
    let (tx, rx) = mpsc::channel();
    let (l2, f2) = (l.clone(), f.clone());
    std::thread::spawn(move || tx.send(l2.ouvrir_fichier(&f2.to_string_lossy()).map(|o| o.jeton)).unwrap());
    assert!(rx.recv_timeout(Duration::from_millis(400)).is_err(), "l'ouverture attend l'écriture");
    comicrust_core::writer::write_comic_info(&f, r#"<ComicBook Id="x"><Series>Fini</Series></ComicBook>"#).unwrap();
    drop(reservation);
    let jeton = rx.recv_timeout(Duration::from_secs(20)).unwrap().expect("ouvert après l'écriture");
    l.fermer_livre(&jeton).unwrap();
}
