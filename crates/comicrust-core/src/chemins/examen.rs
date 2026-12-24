//! Aperçu d'une table de correspondance et proposition automatique (contrat, section 11.4). Rien n'est
//! enregistré ; temps et accès au disque sont bornés.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::*;

/// Nombre de préfixes sans ligne rendus par l'aperçu et la proposition.
const RESTES_MAX: usize = 20;
/// Part de l'échantillon à retrouver pour proposer une ligne, en pour cent.
const SEUIL: usize = 80;
/// Sous-dossiers des racines explorés pour trouver le dossier d'un partage.
const PROFONDEUR_MAX: usize = 4;

/// Forme des chemins d'une base.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GenreChemins {
    Windows,
    Conteneur,
    Mixtes,
    Aucun,
}

/// Partage, lettre ou premier dossier, et nombre de livres.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Prefixe {
    pub base: String,
    pub livres: usize,
}

/// Préfixe que rien ne convertit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Reste {
    pub base: String,
    pub livres: usize,
    pub exemple: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Exemple {
    pub base: String,
    pub conteneur: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ApercuRegle {
    pub base: String,
    pub dossier: PathBuf,
    pub livres: usize,
    pub verifies: usize,
    pub trouves: usize,
    pub exemple: Option<Exemple>,
}

/// Réponse de `base_apercu_chemins`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Apercu {
    pub total: usize,
    pub sans_fichier: usize,
    pub couverts: usize,
    pub sans_correspondance: usize,
    /// `trouves + absents + ambigus`.
    pub verifies: usize,
    pub trouves: usize,
    pub absents: usize,
    pub ambigus: usize,
    /// Tous les livres couverts ont été vérifiés : ni délai dépassé, ni disque illisible.
    pub complet: bool,
    pub regles: Vec<ApercuRegle>,
    pub restes: Vec<Reste>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Proposition {
    pub base: String,
    pub dossier: PathBuf,
    /// Livres de toute la base ; `verifies` et `trouves` portent sur l'échantillon.
    pub livres: usize,
    pub verifies: usize,
    pub trouves: usize,
}

/// Réponse de `base_proposer_chemins`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Propositions {
    pub propositions: Vec<Proposition>,
    pub restes: Vec<Reste>,
}

/// Bornes de [`proposer`] ; valeurs par défaut du contrat.
#[derive(Debug, Clone, Copy)]
pub struct LimitesProposition {
    pub chemins: usize,
    pub duree: Duration,
    pub acces: u64,
}

impl Default for LimitesProposition {
    fn default() -> Self {
        Self { chemins: 200, duree: Duration::from_secs(10), acces: 5_000 }
    }
}

fn fichiers(chemins: &[Option<String>]) -> impl Iterator<Item = &str> {
    chemins.iter().flatten().map(String::as_str).filter(|c| !c.trim().is_empty())
}

/// Clé et texte du préfixe d'un chemin : partage, lettre, premier dossier d'un chemin `/...`.
fn prefixe(chemin: &str) -> (String, String) {
    let Some(f) = Forme::lire(chemin) else { return (String::new(), "(chemin non reconnu)".into()) };
    let n = f.genre.racine().max(1).min(f.segments.len());
    let cles: Vec<String> = f.segments[..n].iter().map(|s| f.genre.cle(s)).collect();
    (f.genre.composer(&cles), f.genre.composer(&f.segments[..n]))
}

/// Compte par préfixe, les plus fréquents d'abord.
fn compter<'a>(chemins: impl Iterator<Item = &'a str>) -> Vec<Reste> {
    let mut rangs: HashMap<String, usize> = HashMap::new();
    let mut liste: Vec<Reste> = Vec::new();
    for c in chemins {
        let (cle, base) = prefixe(c);
        let i = *rangs.entry(cle).or_insert_with(|| {
            liste.push(Reste { base, livres: 0, exemple: c.to_string() });
            liste.len() - 1
        });
        liste[i].livres += 1;
    }
    liste.sort_by_key(|r| std::cmp::Reverse(r.livres));
    liste
}

/// Forme des chemins de la base (`chemins` de `base_tester`).
pub fn genre_chemins(chemins: &[Option<String>]) -> GenreChemins {
    let (mut windows, mut conteneur) = (false, false);
    for c in fichiers(chemins) {
        match Forme::lire(c) {
            Some(Forme { genre: Genre::Unix, .. }) => conteneur = true,
            _ => windows = true,
        }
    }
    match (windows, conteneur) {
        (true, true) => GenreChemins::Mixtes,
        (true, false) => GenreChemins::Windows,
        (false, true) => GenreChemins::Conteneur,
        (false, false) => GenreChemins::Aucun,
    }
}

/// Partages, lettres et premiers dossiers de la base (`prefixes` de `base_tester`).
pub fn prefixes(chemins: &[Option<String>]) -> Vec<Prefixe> {
    compter(fichiers(chemins)).into_iter().map(|r| Prefixe { base: r.base, livres: r.livres }).collect()
}

/// Effet de `table` sur les chemins d'une base. La présence des fichiers est vérifiée pendant `duree` au
/// plus ; les nombres par ligne portent toujours sur toute la base.
pub fn apercu(table: &Correspondances, chemins: &[Option<String>], duree: Duration) -> Apercu {
    let fin = Instant::now() + duree;
    let mut regles: Vec<ApercuRegle> = table
        .lignes()
        .iter()
        .map(|l| ApercuRegle {
            base: l.base.clone(),
            dossier: l.dossier.clone(),
            livres: 0,
            verifies: 0,
            trouves: 0,
            exemple: None,
        })
        .collect();
    let mut conv = table.conversion();
    let (mut couverts, mut trouves, mut absents, mut ambigus) = (0, 0, 0, 0);
    let mut avec_fichier = 0;
    let mut restes = Vec::new();
    for base in fichiers(chemins) {
        avec_fichier += 1;
        let Some((ligne, suite)) = table.decouper(base) else {
            restes.push(base);
            continue;
        };
        let c = (Instant::now() < fin).then(|| conv.convertir(base));
        if c.as_ref().is_some_and(|c| c.etat == EtatChemin::SansCorrespondance) {
            restes.push(base); // lien qui sort du dossier
            continue;
        }
        couverts += 1;
        let regle = ligne.map(|i| &mut regles[i]);
        let verifie = c.as_ref().filter(|c| c.etat != EtatChemin::Inconnu);
        let trouve = verifie.is_some_and(|c| c.etat == EtatChemin::Present);
        match verifie {
            Some(_) if trouve => trouves += 1,
            Some(c) if c.ambigu => ambigus += 1,
            Some(_) => absents += 1,
            None => {}
        }
        let Some(r) = regle else { continue };
        r.livres += 1;
        r.verifies += usize::from(verifie.is_some());
        r.trouves += usize::from(trouve);
        // Exemple : de préférence un fichier trouvé.
        if r.exemple.is_none() || (trouve && r.trouves == 1) {
            let conteneur = c
                .and_then(|c| c.fichier)
                .unwrap_or_else(|| r.dossier.join(suite.iter().collect::<PathBuf>()).to_string_lossy().into_owned());
            r.exemple = Some(Exemple { base: base.to_string(), conteneur });
        }
    }
    let verifies = trouves + absents + ambigus;
    let sans_correspondance = restes.len();
    let mut restes = compter(restes.into_iter());
    restes.truncate(RESTES_MAX);
    Apercu {
        total: chemins.len(),
        sans_fichier: chemins.len() - avec_fichier,
        couverts,
        sans_correspondance,
        verifies,
        trouves,
        absents,
        ambigus,
        complet: verifies == couverts,
        regles,
        restes,
    }
}

/// Livres d'un même partage pris comme échantillon.
struct Groupe<'a> {
    chemins: Vec<(&'a str, Forme<'a>)>,
    /// Lignes possibles : préfixe et dossier, et nombre de fichiers trouvés ainsi.
    votes: HashMap<(String, PathBuf), usize>,
    retenues: Vec<Proposition>,
}

impl Groupe<'_> {
    /// Chemins qu'aucune ligne retenue ne couvre.
    fn a_couvrir(&self, dossiers: &Arc<Dossiers>) -> Vec<&str> {
        let table = table_de(&self.retenues, dossiers);
        self.chemins
            .iter()
            .map(|(c, _)| *c)
            .filter(|c| !table.as_ref().and_then(|t| t.decouper(c)).is_some_and(|(l, _)| l.is_some()))
            .collect()
    }

    fn regle(&self, dossiers: &Arc<Dossiers>) -> bool {
        self.a_couvrir(dossiers).len() * 100 <= (100 - SEUIL) * self.chemins.len()
    }

    /// Retient les lignes assez sûres, la plus fréquente d'abord.
    fn retenir(&mut self, dossiers: &Arc<Dossiers>, epuise: &dyn Fn() -> bool) {
        let mut candidates: Vec<((String, PathBuf), usize)> = self.votes.iter().map(|(c, n)| (c.clone(), *n)).collect();
        // À égalité : préfixe le plus court (il couvre plus de livres), puis ordre stable.
        candidates.sort_by(|(a, n), (b, m)| m.cmp(n).then(a.0.len().cmp(&b.0.len())).then(a.cmp(b)));
        for ((base, dossier), _) in candidates {
            if epuise() || self.regle(dossiers) {
                return;
            }
            let mut p = Proposition { base, dossier, livres: 0, verifies: 0, trouves: 0 };
            let Some(table) = table_de(std::slice::from_ref(&p), dossiers) else { continue };
            let mut conv = table.conversion();
            conv.passe = 0; // les dossiers lus à l'instant servent, sans relecture
            for c in self.a_couvrir(dossiers) {
                if table.decouper(c).is_some_and(|(l, _)| l.is_some()) && !epuise() {
                    p.verifies += 1;
                    p.trouves += usize::from(conv.convertir(c).etat == EtatChemin::Present);
                }
            }
            // Une ligne qui n'explique que quelques livres d'un partage est sans doute un hasard.
            let utile = p.verifies * 10 >= self.chemins.len();
            if utile && p.trouves > 0 && p.trouves * 100 >= SEUIL * p.verifies {
                self.retenues.push(p);
            }
        }
    }
}

fn table_de(lignes: &[Proposition], dossiers: &Arc<Dossiers>) -> Option<Correspondances> {
    let lignes: Vec<Correspondance> =
        lignes.iter().map(|p| Correspondance { base: p.base.clone(), dossier: p.dossier.clone() }).collect();
    Correspondances::construire(&lignes, dossiers.clone()).ok()
}

/// Échantillon réparti entre les partages : au plus `max` chemins, pris à intervalles réguliers.
fn echantillon(chemins: &[Option<String>], max: usize) -> Vec<Groupe<'_>> {
    let mut rangs: HashMap<String, usize> = HashMap::new();
    let mut groupes: Vec<Vec<&str>> = Vec::new();
    for c in fichiers(chemins) {
        let Some(f) = Forme::lire(c) else { continue };
        if !f.segments[f.genre.racine()..].iter().all(|s| segment_admis(s)) {
            continue;
        }
        let i = *rangs.entry(prefixe(c).0).or_insert_with(|| {
            groupes.push(Vec::new());
            groupes.len() - 1
        });
        groupes[i].push(c);
    }
    // Du plus petit au plus grand : la part inutilisée des petits revient aux grands. Trop de partages :
    // les plus grands seulement.
    groupes.sort_by_key(Vec::len);
    let debut = groupes.len().saturating_sub(max);
    let groupes = &groupes[debut..];
    let mut reste = max;
    let mut out = Vec::new();
    for (i, g) in groupes.iter().enumerate() {
        let n = g.len().min(reste / (groupes.len() - i));
        reste -= n;
        let pris = (0..n).filter_map(|k| {
            let c = g[k * g.len() / n];
            Forme::lire(c).map(|f| (c, f))
        });
        out.push(Groupe { chemins: pris.collect(), votes: HashMap::new(), retenues: Vec::new() });
    }
    out
}

/// Cherche, pour chaque partage de la base, le dossier des `racines` qui lui correspond : la plus longue fin
/// de chemin (deux segments au moins) qui existe sur le disque ; le début donne la ligne.
pub fn proposer(chemins: &[Option<String>], racines: &[PathBuf], limites: LimitesProposition) -> Propositions {
    let debut = Instant::now();
    let dossiers: Arc<Dossiers> = Arc::default();
    // Une partie du temps et des accès est gardée pour vérifier les lignes trouvées.
    let depasse = |part: u32| {
        debut.elapsed() * 100 >= limites.duree * part
            || dossiers.acces.load(Ordering::Relaxed) * 100 >= limites.acces * u64::from(part)
    };
    let mut groupes = echantillon(chemins, limites.chemins);
    // Chemins `/...` déjà justes : pris tels quels, ils n'ont pas besoin de ligne.
    let mut justes = HashSet::new();
    if let Some(vide) = table_de(&[], &dossiers) {
        let mut conv = vide.conversion();
        conv.passe = 0;
        groupes.retain(|g| {
            let trouves = g.chemins.iter().filter(|(c, _)| conv.convertir(c).etat == EtatChemin::Present).count();
            let juste = trouves > 0 && trouves * 100 >= SEUIL * g.chemins.len();
            if juste {
                justes.insert(prefixe(g.chemins[0].0).0);
            }
            !juste
        });
    }
    let mut niveau: Vec<PathBuf> = racines.iter().filter_map(|r| r.canonicalize().ok()).collect();
    let mut vus: HashSet<PathBuf> = HashSet::new();
    niveau.retain(|d| vus.insert(d.clone()));
    for _ in 0..=PROFONDEUR_MAX {
        let mut suivant = Vec::new();
        for d in &niveau {
            if depasse(60) {
                break;
            }
            let contenu = dossiers.contenu(d, 0);
            let Contenu::Lu(noms) = &*contenu else { continue };
            for g in &mut groupes {
                voter(g, d, noms, &dossiers, &|| depasse(60));
            }
            let sous = noms.values().flatten().filter(|(_, n)| *n == Nature::Dossier).map(|(n, _)| d.join(n));
            suivant.extend(sous.filter(|s| vus.insert(s.clone())));
        }
        for g in &mut groupes {
            g.retenues.clear();
            g.retenir(&dossiers, &|| depasse(100));
        }
        if depasse(60) || groupes.iter().all(|g| g.regle(&dossiers)) {
            break;
        }
        suivant.sort();
        niveau = suivant;
    }
    let mut retenues: Vec<Proposition> = groupes.into_iter().flat_map(|g| g.retenues).collect();
    retenues.truncate(LIGNES_MAX);
    let Some(table) = table_de(&retenues, &dossiers) else { return Propositions::default() };
    let mut restes = Vec::new();
    for c in fichiers(chemins) {
        match table.decouper(c) {
            Some((Some(i), _)) => retenues[i].livres += 1,
            _ if justes.contains(&prefixe(c).0) => {}
            _ => restes.push(c),
        }
    }
    let mut restes = compter(restes.into_iter());
    restes.truncate(RESTES_MAX);
    retenues.sort_by_key(|p| std::cmp::Reverse(p.livres));
    Propositions { propositions: retenues, restes }
}

/// Note les lignes que `dossier` permettrait pour les chemins d'un groupe.
fn voter(
    g: &mut Groupe<'_>,
    dossier: &Path,
    noms: &HashMap<String, Vec<(String, Nature)>>,
    dossiers: &Arc<Dossiers>,
    epuise: &dyn Fn() -> bool,
) {
    for (_, f) in &g.chemins {
        // Un chemin `/...` garde au moins un segment dans le préfixe.
        let premier = f.genre.racine().max(1);
        for k in premier..f.segments.len().saturating_sub(1) {
            if epuise() {
                return;
            }
            if !noms.contains_key(&cle(f.segments[k])) {
                continue;
            }
            let base = f.genre.composer(&f.segments[..k]);
            let ligne = Proposition { base, dossier: dossier.to_path_buf(), livres: 0, verifies: 0, trouves: 0 };
            let Some(table) = table_de(std::slice::from_ref(&ligne), dossiers) else { continue };
            let mut conv = table.conversion();
            conv.passe = 0;
            if conv.convertir(&f.genre.composer(&f.segments)).etat == EtatChemin::Present {
                // Même préfixe écrit avec une autre casse : une seule ligne.
                let deja = g.votes.keys().find(|(b, d)| *d == ligne.dossier && cle(b) == cle(&ligne.base)).cloned();
                *g.votes.entry(deja.unwrap_or((ligne.base, ligne.dossier))).or_default() += 1;
                break;
            }
        }
    }
}
