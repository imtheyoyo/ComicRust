//! Part de la bibliothèque dédiée à la surveillance de la base (module `surveillance`) : état de
//! connexion, instantané pour le sondage, application des modifications extérieures, signalement
//! des écritures de ComicRust. Sous-module de `biblio` : accès à son état interne.

use super::*;
use crate::surveillance::{ecrits_du_bilan, Connexion, EtatBase, SourceBase, MOTIF_HORS_LIGNE};
use comicrust_core::db::{Applied, Changes, WriteReport};

/// Pourquoi des modifications extérieures n'ont pas été appliquées.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Ecartees {
    /// Bibliothèque rechargée entre-temps : la base rechargée les contient déjà (ou le sondage
    /// suivant, sur un surveillant neuf, les trouvera).
    Rechargee,
    /// Analyse ou édition commencée pendant le sondage : le surveillant les a pourtant comptées
    /// comme vues ; il doit être reconstruit pour les retrouver.
    Occupee,
}

/// Ce que le sondage doit savoir de la bibliothèque, pris sous un seul verrou.
pub(crate) struct Instantane {
    pub generation: u64,
    pub source: SourceBiblio,
    pub base: Arc<ComicDatabase>,
    /// Analyse ou opération d'édition en cours : pas de sondage maintenant.
    pub occupe: bool,
}

impl Biblio {
    /// État de la connexion et écritures à signaler (partagé avec le fil de sondage).
    pub fn connexion(&self) -> &Connexion {
        &self.connexion
    }

    /// Raison pour laquelle la base ne peut pas être écrite parce qu'elle est injoignable
    /// (`None` : en ligne).
    pub fn motif_hors_ligne(&self) -> Option<String> {
        self.connexion.message_hors_ligne().map(|_| MOTIF_HORS_LIGNE.to_string())
    }

    /// Option « Suivre les modifications faites dans ComicRack » (réglage `analyse.suivreComicrack`,
    /// activée par défaut comme `auto_refresh` d'egui). Ne concerne que la base MySQL de
    /// ComicRack : la base de ComicRust est toujours surveillée.
    pub fn suivre_comicrack(&self) -> bool {
        // Base commune : toujours suivie, c'est la seule voie des modifications.
        self.commune.is_some()
            || reglages::lire_reglages_analyse(&self.data).map(|r| r.suivre_comicrack).unwrap_or(true)
    }

    /// État de la connexion, tel que `etat_base` et `base-etat` le donnent.
    pub fn etat_base(&self) -> EtatBase {
        let source = match self.source() {
            SourceBiblio::ComicrackMysql(_) => SourceBase::ComicrackMysql,
            SourceBiblio::Autonome(_) => SourceBase::Comicrust,
            SourceBiblio::ComicrackXml => SourceBase::ComicrackXml,
            // Base commune pas encore chargée (serveur MySQL arrêté).
            SourceBiblio::Aucune if self.commune().is_some_and(|c| c.est_comicrack()) => SourceBase::ComicrackMysql,
            SourceBiblio::Aucune if self.commune().is_some() => SourceBase::Comicrust,
            SourceBiblio::Aucune => SourceBase::Aucune,
        };
        let message = self.connexion.message_hors_ligne();
        EtatBase {
            source,
            surveillee: match source {
                SourceBase::ComicrackMysql => self.suivre_comicrack(),
                SourceBase::Comicrust => true,
                _ => false,
            },
            en_ligne: message.is_none(),
            message,
            essais: self.connexion.essais(),
        }
    }

    pub(crate) fn instantane_surveillance(&self) -> Option<Instantane> {
        let source = self.source();
        let g = self.verrou();
        Some(Instantane {
            generation: g.generation,
            source,
            base: g.base.clone()?,
            occupe: g.scan_en_cours || g.edition_en_cours,
        })
    }

    /// Applique des modifications faites hors de ComicRust (ComicRack, autre poste) à la
    /// bibliothèque affichée. Renvoie le bilan et les identifiants ajoutés ou modifiés, ou pourquoi
    /// rien n'a été appliqué ([`Ecartees`]).
    pub(crate) fn appliquer_changements(
        &self,
        generation: u64,
        mut ch: Changes,
    ) -> Result<(Applied, Vec<String>), Ecartees> {
        let (visibles, hors) = self.trier_fiches_avec(std::mem::take(&mut ch.updated), &ch.chemins);
        ch.updated = visibles;
        ch.chemins.retain(|id, _| !hors.contains(id));
        self.habiller(&mut ch.updated, &ch.chemins);
        let ids: Vec<String> = ch.updated.iter().map(|b| b.id.clone()).collect();
        self.degager_base();
        let (bilan, anciens) = {
            let mut g = self.verrou();
            if g.generation != generation {
                return Err(Ecartees::Rechargee);
            }
            if g.scan_en_cours || g.edition_en_cours {
                return Err(Ecartees::Occupee);
            }
            let sortis = Self::noter_masques(&mut g, &ch.updated, hors);
            let Some(base) = g.base.as_mut() else { return Err(Ecartees::Rechargee) };
            let base = Arc::make_mut(base);
            // Livres déjà présents : leur couverture a pu changer (fichier remplacé dans ComicRack).
            let anciens: Vec<(String, usize)> = ch
                .updated
                .iter()
                .filter(|b| base.get(&b.id).is_some())
                .map(|b| (b.id.clone(), b.front_cover_image()))
                .collect();
            let mut bilan = base.apply(ch);
            // Fichier déplacé hors des dossiers du compte : pour lui, le livre a disparu.
            bilan.removed += sortis;
            if bilan.added + bilan.modified + bilan.removed > 0 {
                g.contenu += 1;
                g.vue.clear();
            }
            (bilan, anciens)
        };
        for (id, image) in &anciens {
            self.oublier_couverture(id, *image);
        }
        Ok((bilan, ids))
    }

    /// Tests : marque la bibliothèque occupée (édition en cours) ou libre, sans garde.
    #[cfg(test)]
    pub(crate) fn occuper_pour_test(&self, occupee: bool) {
        self.verrou().edition_en_cours = occupee;
    }

    /// Signale à la surveillance les fiches écrites par ComicRust dans la base MySQL de ComicRack
    /// (elles ne seront pas prises pour des modifications faites dans ComicRack).
    pub fn signaler_rapport_comicrack(&self, rapport: &WriteReport) {
        if let Some(c) = &self.commune {
            // Compteur et chemin de la fiche écrite, pour une modification suivante faite avant le sondage. Celui-ci la
            // relit quand même, et réveille les autres comptes.
            self.degager_base();
            if let Some(base) = self.verrou().base.as_mut() {
                Arc::make_mut(base).noter_ecrites(rapport);
            }
            return c.source().noter_ecriture();
        }
        self.connexion.ecrit_mysql(ecrits_du_bilan(rapport));
    }

    /// Signale les fiches écrites dans la base de ComicRust (`compteur` : valeur renvoyée par
    /// l'écriture ; sans compteur, rien n'est signalé).
    pub fn signaler_ecriture_autonome(&self, ids: impl IntoIterator<Item = String>, compteur: Option<i64>) {
        // Base commune : l'écriture revient par le sondage, avec l'état du fichier, et réveille les autres comptes.
        if let Some(c) = &self.commune {
            return c.source().noter_ecriture();
        }
        if let Some(c) = compteur {
            self.connexion.ecrit_autonome(ids, c);
        }
    }
}
