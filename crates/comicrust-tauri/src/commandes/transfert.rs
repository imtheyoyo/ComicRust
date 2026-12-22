//! Famille « transfert » : Transfert ComicRack vers ComicRust. Contrat : `docs/tauri/ipc-transfert.md`
//! (module `transfert`). Le mot de passe MySQL ne passe jamais ici.

#[cfg(feature = "app")]
use super::emetteur::Emetteur;
use super::macros::{commande, tranche};
use crate::transfert::{ApercuTransfert, DemandeTransfert, EvenementTransfert, ResumeTransfert, Transfert};

commande! {
    /// Ce que le transfert propose (source MySQL sans mot de passe, ComicDb.xml, destination).
    apercu_transfert(transfert: &Transfert; ) -> Result<ApercuTransfert, String>
    { famille: "transfert", ecrit: false, local: false, mode: async, chemins: [] }
    {
        Ok(transfert.apercu())
    }
}

commande! {
    /// Lance le transfert et rend le bilan à la fin ; progression par l'événement
    /// `transfert-progression`.
    lancer_transfert(emetteur: &Emetteur, transfert: &Transfert; demande: DemandeTransfert)
        -> Result<ResumeTransfert, String>
    { famille: "transfert", ecrit: true, local: false, mode: async, chemins: [] }
    {
        transfert.lancer(&demande, &*emetteur.sortie::<EvenementTransfert>())
    }
}

commande! {
    /// Arrête le transfert en cours (entre deux lots de livres).
    annuler_transfert(transfert: &Transfert; ) -> Result<(), String>
    { famille: "transfert", ecrit: false, local: false, mode: sync, chemins: [] }
    {
        transfert.annuler();
        Ok(())
    }
}

tranche!(apercu_transfert, lancer_transfert, annuler_transfert);
