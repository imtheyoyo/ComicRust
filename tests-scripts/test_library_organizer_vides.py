# -*- coding: utf-8 -*-
"""Tests de la suppression du dossier de série vidé (Library Organizer).

Lancer depuis la racine du dépôt :  python3 -m unittest discover -s tests-scripts -v

Le moteur (``library_organizer_moteur``) est pur Python : on le teste sans ComicRust, sur de vrais
dossiers temporaires. Les données utilisées sont fictives.
"""

import os
import shutil
import sys
import tempfile
import unittest

ICI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(ICI, "..", "scripts-exemples", "exemples"))

import library_organizer_moteur as lo  # noqa: E402


class LivreFactice(object):
    """Livre minimal : seul ``get("ShadowSeries")`` est lu par le calcul des dossiers vides."""

    def __init__(self, serie):
        self.serie = serie

    def get(self, champ):
        return self.serie if champ == "ShadowSeries" else ""


class DossiersVidesDeSerie(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="lo-vides-")
        self.base = os.path.join(self.tmp, "Bibliotheque")
        os.makedirs(self.base)

    def tearDown(self):
        shutil.rmtree(self.tmp, ignore_errors=True)

    # --- outils ---
    def fichier(self, *morceaux):
        chemin = os.path.join(*morceaux)
        os.makedirs(os.path.dirname(chemin), exist_ok=True)
        with open(chemin, "wb") as f:
            f.write(b"x")
        return chemin

    def profil(self, serie_seule=True):
        p = lo.Profile()
        p.BaseFolder = self.base
        p.RemoveEmptyFolder = True
        p.EmptyFolderSeriesOnly = serie_seule
        return p

    def lot(self, profil, deplacements):
        """``deplacements`` : [(serie, ancien, nouveau)] ; simule l'application (les fichiers
        sont réellement déplacés) puis calcule les dossiers vides, comme ``executer``."""
        livres = []
        retirer = []
        for serie, ancien, nouveau in deplacements:
            livres.append((LivreFactice(serie), ancien, nouveau, "P"))
            retirer.append((os.path.dirname(ancien), profil))
        calcul = lo.dossiers_qui_seront_vides(livres, retirer)
        for _serie, ancien, nouveau in deplacements:  # application réelle, pour vérifier
            os.makedirs(os.path.dirname(nouveau), exist_ok=True)
            shutil.move(ancien, nouveau)
        return calcul

    # --- cas demandés ---
    def test_dossier_de_serie_vide_est_propose(self):
        a = self.fichier(self.base, "Blacksad", "a.cbz")
        b = self.fichier(self.base, "Blacksad", "b.cbz")
        dest = os.path.join(self.base, "Rangement")
        vides = self.lot(self.profil(), [("Blacksad", a, os.path.join(dest, "a.cbz")),
                                         ("Blacksad", b, os.path.join(dest, "b.cbz"))])
        self.assertEqual(vides, [os.path.join(self.base, "Blacksad")])
        # Supprimable comme le fait la commande (os.rmdir) : le dossier est réellement vide.
        os.rmdir(vides[0])

    def test_dossier_non_vide_conserve(self):
        a = self.fichier(self.base, "Blacksad", "a.cbz")
        self.fichier(self.base, "Blacksad", "reste.cbz")
        vides = self.lot(self.profil(), [("Blacksad", a, os.path.join(self.base, "Autre", "a.cbz"))])
        self.assertEqual(vides, [])

    def test_fichier_cache_ou_sous_dossier_garde_le_dossier(self):
        # Thumbs.db / desktop.ini ne sont pas ignorés : le dossier n'est pas vide.
        a = self.fichier(self.base, "Blacksad", "a.cbz")
        self.fichier(self.base, "Blacksad", "Thumbs.db")
        self.assertEqual(self.lot(self.profil(), [("Blacksad", a, os.path.join(self.base, "X", "a.cbz"))]), [])
        c = self.fichier(self.base, "Corto", "c.cbz")
        os.makedirs(os.path.join(self.base, "Corto", "Extras"))
        self.assertEqual(self.lot(self.profil(), [("Corto", c, os.path.join(self.base, "X", "c.cbz"))]), [])

    def test_dossier_parent_conserve(self):
        # Éditeur/Série : la série est vidée, l'éditeur (parent) devient vide aussi mais n'est
        # pas proposé en mode « dossier de série seulement ».
        a = self.fichier(self.base, "Editeur", "Blacksad", "a.cbz")
        dest = os.path.join(self.base, "Ailleurs", "a.cbz")
        vides = self.lot(self.profil(), [("Blacksad", a, dest)])
        self.assertEqual(vides, [os.path.join(self.base, "Editeur", "Blacksad")])
        # Option désactivée : comportement de l'original (remontée dans le dossier de base).
        a2 = self.fichier(self.base, "Editeur2", "Corto", "c.cbz")
        vides2 = self.lot(self.profil(serie_seule=False), [("Corto", a2, os.path.join(self.base, "Z", "c.cbz"))])
        self.assertEqual(vides2, [os.path.join(self.base, "Editeur2", "Corto"), os.path.join(self.base, "Editeur2")])

    def test_dossier_qui_n_est_pas_celui_de_la_serie_conserve(self):
        a = self.fichier(self.base, "Vrac", "a.cbz")
        self.assertEqual(self.lot(self.profil(), [("Blacksad", a, os.path.join(self.base, "B", "a.cbz"))]), [])
        # Série vide : jamais de correspondance.
        b = self.fichier(self.base, "Vrac2", "b.cbz")
        self.assertEqual(self.lot(self.profil(), [("", b, os.path.join(self.base, "B", "b.cbz"))]), [])

    def test_racine_de_la_bibliotheque_conservee(self):
        # Série dont le nom est celui du dossier de base : jamais proposé.
        base = os.path.join(self.tmp, "Blacksad")
        os.makedirs(base)
        a = self.fichier(base, "a.cbz")
        p = self.profil()
        p.BaseFolder = base
        self.assertEqual(self.lot(p, [("Blacksad", a, os.path.join(self.tmp, "Ailleurs", "a.cbz"))]), [])
        self.assertTrue(lo.est_racine(os.sep))

    def test_dossier_qui_recoit_un_livre_conserve(self):
        # Un livre d'une autre série est rangé dans le dossier source : il n'est pas vide.
        a = self.fichier(self.base, "Blacksad", "a.cbz")
        b = self.fichier(self.base, "Corto", "b.cbz")
        vides = self.lot(self.profil(), [("Blacksad", a, os.path.join(self.base, "Corto", "a.cbz")),
                                         ("Corto", b, os.path.join(self.base, "Blacksad", "b.cbz"))])
        self.assertEqual(vides, [])

    def test_lot_plusieurs_fichiers_plusieurs_destinations(self):
        a1 = self.fichier(self.base, "Blacksad", "1.cbz")
        a2 = self.fichier(self.base, "Blacksad", "2.cbz")
        c1 = self.fichier(self.base, "Corto Maltese", "1.cbz")
        r1 = self.fichier(self.base, "Vrac", "r.cbz")  # série « Rork » dans « Vrac » : conservé
        r2 = self.fichier(self.base, "Vrac", "reste.cbz")
        vides = self.lot(self.profil(), [
            ("Blacksad", a1, os.path.join(self.base, "Dargaud", "Blacksad", "1.cbz")),
            ("Blacksad", a2, os.path.join(self.base, "Dargaud", "Blacksad", "2.cbz")),
            ("Corto Maltese", c1, os.path.join(self.base, "Casterman", "Corto", "1.cbz")),
            ("Rork", r1, os.path.join(self.base, "Rork", "r.cbz")),
        ])
        self.assertEqual(sorted(vides), sorted([os.path.join(self.base, "Blacksad"),
                                                os.path.join(self.base, "Corto Maltese")]))
        self.assertTrue(os.path.isfile(r2))

    def test_nom_de_serie_avec_complement_et_accents(self):
        self.assertTrue(lo.est_dossier_de_serie("Blacksad (2000)", ["Blacksad"]))
        self.assertTrue(lo.est_dossier_de_serie("lucky luke", ["Lucky Luke"]))
        self.assertTrue(lo.est_dossier_de_serie("Les Schtroumpfs", ["Les Schtroumpfs"]))
        self.assertTrue(lo.est_dossier_de_serie("Cle - suite", ["Clé : suite"]))
        self.assertFalse(lo.est_dossier_de_serie("Blacksaddle", ["Blacksad"]))
        self.assertFalse(lo.est_dossier_de_serie("Blacksad", [""]))

    def test_profil_json_garde_l_option_et_l_export_original_non(self):
        p = self.profil(serie_seule=False)
        self.assertFalse(lo.Profile.from_json(p.to_json()).EmptyFolderSeriesOnly)
        self.assertTrue(lo.Profile.from_json({"Name": "P"}).EmptyFolderSeriesOnly)  # ancien réglage : activé
        self.assertNotIn("EmptyFolderSeriesOnly", lo.Profile._ORDRE)


class SimulationNeSupprimeRien(unittest.TestCase):
    """En mode Simuler, le moteur repère les dossiers (pour le rapport) sans rien déplacer."""

    def test_simulation(self):
        tmp = tempfile.mkdtemp(prefix="lo-simul-")
        self.addCleanup(shutil.rmtree, tmp, True)
        base = os.path.join(tmp, "Biblio")
        os.makedirs(os.path.join(base, "Blacksad"))
        source = os.path.join(base, "Blacksad", "a.cbz")
        with open(source, "wb") as f:
            f.write(b"x")
        p = lo.Profile()
        p.BaseFolder = base
        p.Mode = lo.Mode.Simulate
        p.RemoveEmptyFolder = True
        livre = LivreFactice("Blacksad")
        nouveau = os.path.join(base, "Rangement", "a.cbz")
        # Ce que ``BookMover.move_book`` / ``_terminer`` enregistrent en mode Simuler.
        simules = [(livre, source, nouveau, "P")]
        retirer = [(os.path.dirname(source), p)]
        self.assertEqual(lo.dossiers_qui_seront_vides(simules, retirer), [os.path.join(base, "Blacksad")])
        # Rien n'a été touché.
        self.assertTrue(os.path.isfile(source))
        self.assertFalse(os.path.exists(os.path.join(base, "Rangement")))


if __name__ == "__main__":
    unittest.main()
