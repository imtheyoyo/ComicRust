//! Garde-fou « disparition massive », commun à l'analyse des dossiers (`scanner`) et à la
//! vérification des livres manquants (`missing`).
//!
//! Un partage partiellement monté (branche mergerfs absente, disque d'un pool débranché,
//! Samba qui sert un point de montage vide) fait « disparaître » d'un coup une partie de la
//! bibliothèque. Les livres concernés ne doivent pas être marqués manquants (ni retirés
//! sans confirmation). La règle est appliquée **par groupe** :
//!
//! - le dossier surveillé lui-même (ou, à défaut, la racine du volume : `\\SERVEUR\partage`,
//!   `Z:\`, `/mnt/nas`) ;
//! - chacun de ses **sous-dossiers de premier niveau** (`…\BD\Marvel`) : une branche
//!   mergerfs absente vide souvent quelques dossiers entiers sans atteindre la moitié de
//!   la bibliothèque.
//!
//! Un groupe est bloqué si, d'un coup, **au moins [`MASS_MISSING_ABS`] livres** y
//! disparaissent, ou **au moins [`MASS_MISSING_MIN`] livres et plus de la moitié** de ceux
//! qui y étaient présents (voir [`is_mass_disappearance`]). Un livre est bloqué si l'un de
//! ses groupes l'est.

use std::collections::{HashMap, HashSet};

use crate::scanner::path_key;

/// Seuil relatif : au moins ce nombre de livres **et** plus de la moitié des livres
/// présents d'un groupe.
pub const MASS_MISSING_MIN: usize = 20;

/// Seuil absolu : à partir de ce nombre de livres disparus d'un coup sous un même groupe,
/// c'est bloqué quelle que soit la proportion (2 000 livres d'une branche mergerfs sur
/// 5 000, par exemple).
pub const MASS_MISSING_ABS: usize = 200;

/// Disparition massive ? `known` : livres présents avant (disparus compris) ; `gone` :
/// livres disparus.
pub fn is_mass_disappearance(known: usize, gone: usize) -> bool {
    gone >= MASS_MISSING_ABS || (gone >= MASS_MISSING_MIN && gone * 2 > known)
}

/// Analyse automatique du serveur, que personne ne regarde : au moins ce nombre de livres disparus…
pub const AUTO_MISSING_MIN: usize = 5;
/// … et au moins un livre sur ce nombre dans le groupe,
pub const AUTO_MISSING_SHARE: usize = 10;
/// … ou au moins ce nombre de livres, quelle que soit la proportion.
pub const AUTO_MISSING_ABS: usize = 50;

/// Éléments d'un chemin (séparateurs `\` et `/`, éléments vides ignorés).
fn components(path: &str) -> Vec<&str> {
    path.split(['\\', '/']).filter(|c| !c.is_empty()).collect()
}

/// Sous-dossier de premier niveau de `file` sous `root` (texte d'origine), s'il y en a un
/// (`None` : fichier directement dans `root`, ou hors de `root`).
fn first_level<'a>(root: &str, file: &'a str) -> Option<&'a str> {
    let n = components(root).len();
    let parts = components(file);
    // Au moins un dossier entre la racine et le fichier.
    (parts.len() > n + 1).then(|| parts[n])
}

/// Groupe bloqué (pour les messages).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MassBlock {
    /// Dossier (texte d'origine : `\\NAS\BD`, `\\NAS\BD\Marvel`).
    pub label: String,
    /// Livres présents avant.
    pub known: usize,
    /// Livres disparus.
    pub gone: usize,
}

#[derive(Debug, Default)]
struct Group {
    label: String,
    /// Racine du groupe (clé), pour ne pas répéter les sous-groupes d'une racine bloquée.
    root: String,
    known: usize,
    /// Disparus sans explication.
    gone: usize,
    /// Disparus dont un fichier nouveau a le nom et la taille (seuils stricts seulement).
    moved: usize,
    /// 0 : dossier surveillé ; 1 : sous-dossier direct ; au-delà, seuils stricts seulement.
    depth: usize,
}

/// Compteurs par groupe. `root` : dossier surveillé (ou racine du volume) qui contient le
/// fichier, tel qu'écrit ; `file` : chemin du fichier.
#[derive(Debug, Default)]
pub struct MassGuard {
    groups: HashMap<String, Group>,
    /// Seuils de l'analyse automatique ([`MassGuard::strict`]).
    strict: bool,
}

impl MassGuard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seuils bien plus bas, pour une analyse automatique ([`AUTO_MISSING_MIN`]…) ; un dossier surveillé qui perd
    /// tous ses livres est toujours bloqué. Une vraie suppression attend alors une analyse lancée à la main.
    ///
    /// Un dossier quelconque, à toute profondeur, est bloqué s'il perd d'un coup tous ses livres
    /// ([`AUTO_MISSING_MIN`] au moins) : une branche mergerfs contient souvent des séries entières.
    pub fn strict() -> Self {
        MassGuard { strict: true, ..Self::default() }
    }

    fn is_bad(&self, g: &Group) -> bool {
        if !self.strict {
            return is_mass_disappearance(g.known, g.gone);
        }
        let trop = |n: usize| {
            let tous = n >= g.known && (n >= AUTO_MISSING_MIN || (g.depth == 0 && n > 0));
            let part = n >= AUTO_MISSING_ABS || (n >= AUTO_MISSING_MIN && n * AUTO_MISSING_SHARE >= g.known);
            tous || (g.depth < 2 && part)
        };
        // Dossier renommé ou rangé ailleurs : la plupart de ses livres sont retrouvés. Une copie isolée ne suffit pas à
        // expliquer la disparition des autres.
        let tous = g.gone + g.moved;
        trop(g.gone) || (g.moved * 2 < tous && trop(tous))
    }

    /// Clés (et libellés) des groupes d'un fichier : la racine, puis son sous-dossier de
    /// premier niveau.
    ///
    /// Seuils stricts : tous les dossiers, de la racine à celui du fichier.
    fn keys(&self, root: &str, file: &str) -> Vec<(String, String)> {
        let rk = path_key(root);
        let mut out = vec![(rk.clone(), root.to_string())];
        if self.strict {
            let parts = components(file);
            let n = components(root).len();
            let mut label = root.trim_end_matches(['\\', '/']).to_string();
            for dir in parts.get(n..parts.len().saturating_sub(1)).unwrap_or_default() {
                label.push(if root.contains('\\') { '\\' } else { '/' });
                label.push_str(dir);
                out.push((path_key(&label), label.clone()));
            }
            return out;
        }
        if let Some(sub) = first_level(root, file) {
            let sep = if root.contains('\\') { '\\' } else { '/' };
            let label = format!("{}{sep}{sub}", root.trim_end_matches(['\\', '/']));
            out.push((format!("{}/{}", rk.trim_end_matches('/'), sub.to_lowercase()), label));
        }
        out
    }

    fn bump(&mut self, root: &str, file: &str, count: impl Fn(&mut Group)) {
        let rk = path_key(root);
        for (depth, (k, label)) in self.keys(root, file).into_iter().enumerate() {
            let g =
                self.groups.entry(k).or_insert_with(|| Group { label, root: rk.clone(), depth, ..Default::default() });
            count(g);
        }
    }

    /// Livre présent avant (disparu ou non) : à compter une fois par livre.
    pub fn add_known(&mut self, root: &str, file: &str) {
        self.bump(root, file, |g| g.known += 1);
    }

    /// Livre disparu (compté aussi par [`add_known`](Self::add_known)).
    pub fn add_gone(&mut self, root: &str, file: &str) {
        self.bump(root, file, |g| g.gone += 1);
    }

    /// Livre disparu, mais dont un fichier nouveau a le nom et la taille : déplacé, ou simple copie.
    pub fn add_moved(&mut self, root: &str, file: &str) {
        self.bump(root, file, |g| g.moved += 1);
    }

    /// Le livre `file` (sous `root`) est-il dans un groupe bloqué ?
    pub fn is_blocked(&self, root: &str, file: &str) -> bool {
        self.keys(root, file).iter().any(|(k, _)| self.groups.get(k).is_some_and(|g| self.is_bad(g)))
    }

    /// Groupes bloqués, triés ; les sous-dossiers d'une racine elle-même bloquée ne sont pas
    /// répétés.
    pub fn blocked(&self) -> Vec<MassBlock> {
        let blocked: HashSet<&str> =
            self.groups.iter().filter(|(_, g)| self.is_bad(g)).map(|(k, _)| k.as_str()).collect();
        // Le plus haut dossier bloqué suffit.
        let covered = |k: &str, g: &Group| {
            let mut k = k;
            while k != g.root {
                match k.rfind('/') {
                    Some(i) if i >= g.root.len() => k = &k[..i],
                    _ => return blocked.contains(g.root.as_str()),
                }
                if blocked.contains(k) {
                    return true;
                }
            }
            false
        };
        let mut out: Vec<(&String, MassBlock)> = self
            .groups
            .iter()
            .filter(|(k, g)| blocked.contains(k.as_str()) && !covered(k, g))
            .map(|(k, g)| (k, MassBlock { label: g.label.clone(), known: g.known, gone: g.gone + g.moved }))
            .collect();
        out.sort_by(|a, b| a.0.cmp(b.0));
        out.into_iter().map(|(_, b)| b).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seuils() {
        assert!(!is_mass_disappearance(40, 19));
        assert!(!is_mass_disappearance(40, 20), "la moitié pile : pas bloqué");
        assert!(is_mass_disappearance(40, 21));
        assert!(!is_mass_disappearance(5000, 199));
        assert!(is_mass_disappearance(5000, 200), "seuil absolu");
        assert!(is_mass_disappearance(5000, 2000));
    }

    /// Seuils de l'analyse automatique, sur les mêmes disparitions que ceux de l'analyse manuelle.
    #[test]
    fn seuils_automatiques() {
        // (connus et disparus du sous-dossier S, connus ailleurs, bloqué en automatique)
        for (connus, partis, ailleurs, attendu) in [
            (4, 4, 100, false),
            (5, 5, 100, true),
            (50, 5, 500, true),
            (51, 5, 500, false),
            (5000, 49, 0, false),
            (5000, 50, 0, true),
            (2, 2, 0, true),
            (2, 1, 0, false),
        ] {
            for strict in [false, true] {
                let mut g = if strict { MassGuard::strict() } else { MassGuard::new() };
                for i in 0..connus {
                    let f = format!("/bd/S/{i}.cbz");
                    g.add_known("/bd", &f);
                    if i < partis {
                        g.add_gone("/bd", &f);
                    }
                }
                for i in 0..ailleurs {
                    g.add_known("/bd", &format!("/bd/T/{i}.cbz"));
                }
                let bloque = g.is_blocked("/bd", "/bd/S/0.cbz");
                assert_eq!(bloque, strict && attendu, "{partis} sur {connus}, strict {strict}");
                assert_eq!(!g.blocked().is_empty(), bloque);
            }
        }
    }

    #[test]
    fn premier_niveau() {
        assert_eq!(first_level(r"\\NAS\BD", r"\\NAS\BD\Marvel\Thalor\01.cbz"), Some("Marvel"));
        assert_eq!(first_level(r"\\NAS\BD\", r"\\NAS\BD\a.cbz"), None);
        assert_eq!(first_level("/mnt/nas", "/mnt/nas/DC/b.cbz"), Some("DC"));
        assert_eq!(first_level(r"Z:\", r"Z:\Séries\x.cbz"), Some("Séries"));
    }

    /// Branche mergerfs absente : 2 000 livres sur 5 000 disparaissent, répartis dans des
    /// séries entières. Moins de la moitié du dossier : seul le seuil absolu (et les
    /// sous-dossiers vidés) le voient.
    #[test]
    fn branche_mergerfs_absente() {
        let root = r"\\NAS\BD";
        let mut g = MassGuard::new();
        for s in 0..50 {
            for i in 0..100 {
                let f = format!(r"\\NAS\BD\Série {s:02}\Tome {i:03}.cbz");
                g.add_known(root, &f);
                if s < 20 {
                    g.add_gone(root, &f);
                }
            }
        }
        assert!(g.is_blocked(root, r"\\NAS\BD\Série 00\Tome 000.cbz"));
        let b = g.blocked();
        assert_eq!(b.len(), 1, "la racine bloquée : ses sous-dossiers ne sont pas répétés ({b:?})");
        assert_eq!((b[0].label.as_str(), b[0].known, b[0].gone), (root, 5000, 2000));

        // Sous le seuil absolu au niveau de la racine, mais un dossier de premier niveau vidé.
        let mut g = MassGuard::new();
        for s in ["Marvel", "DC", "Franco-belge"] {
            for i in 0..60 {
                let f = format!("/srv/bd/{s}/Série {}/{i}.cbz", i % 6);
                g.add_known("/srv/bd", &f);
                if s == "Marvel" && i < 50 {
                    g.add_gone("/srv/bd", &f);
                }
            }
        }
        assert!(g.is_blocked("/srv/bd", "/srv/bd/Marvel/Série 0/0.cbz"));
        assert!(!g.is_blocked("/srv/bd", "/srv/bd/DC/Série 0/0.cbz"));
        assert_eq!(g.blocked(), [MassBlock { label: "/srv/bd/Marvel".into(), known: 60, gone: 50 }]);
    }
}
