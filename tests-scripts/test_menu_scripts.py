# -*- coding: utf-8 -*-
"""Tests des en-têtes de menu des scripts d'exemple (ComicRust 1.0.14) : un sous-menu par script.

Lancer depuis la racine du dépôt :  python3 -m unittest discover -s tests-scripts -v

En-têtes ``#@Group`` (titre du script, identique pour toutes les fonctions d'un fichier) et
``#@Menu`` (libellé court de la commande dans le sous-menu). Un hôte plus ancien les ignore.
"""

import glob
import os
import re
import sys
import unittest

ICI = os.path.dirname(os.path.abspath(__file__))
EXEMPLES = os.path.join(ICI, "..", "scripts-exemples", "exemples")
sys.path.insert(0, EXEMPLES)
sys.path.insert(0, os.path.join(ICI, "..", "crates", "comicrust-core", "src", "scripting"))

import comicrust  # noqa: E402
import library_organizer as lib  # noqa: E402

# Modules moteur : pas des scripts (aucune fonction de menu).
MOTEURS = {"library_organizer_moteur.py", "convertir_webp_moteur.py"}


def lire_fonctions(chemin):
    """Fonctions de menu d'un fichier : liste de dictionnaires d'en-têtes, dans l'ordre.

    Un bloc d'en-têtes ``#@Clé valeur`` consécutifs se termine par un ``def`` ; ``#@Description``
    peut se répéter (lignes concaténées). Même règle que le lecteur de ComicRust.
    """
    fonctions, bloc = [], {}
    with open(chemin, encoding="utf-8") as f:
        for ligne in f:
            m = re.match(r"#@(\w+)[ \t]*(.*?)\s*$", ligne)
            if m:
                cle, valeur = m.groups()
                bloc[cle] = (bloc[cle] + " " + valeur) if cle == "Description" and cle in bloc else valeur
                continue
            m = re.match(r"def (\w+)\(", ligne)
            if m and bloc:
                bloc["def"] = m.group(1)
                fonctions.append(bloc)
            if m or not ligne.startswith("#"):
                bloc = {}
    return fonctions


def scripts():
    for chemin in sorted(glob.glob(os.path.join(EXEMPLES, "*.py"))):
        if os.path.basename(chemin) not in MOTEURS:
            yield os.path.basename(chemin), lire_fonctions(chemin)


class EnTetesGroupeMenu(unittest.TestCase):
    def test_chaque_script_a_un_groupe_coherent(self):
        for nom, fonctions in scripts():
            with self.subTest(script=nom):
                self.assertTrue(fonctions, "aucune fonction de menu")
                groupes = {f.get("Group") for f in fonctions}
                self.assertNotIn(None, groupes, "#@Group manquant sur une fonction")
                self.assertEqual(len(groupes), 1, "#@Group différents dans un même fichier : %s" % groupes)
                self.assertTrue(groupes.pop().strip())

    def test_chaque_fonction_a_un_libelle_court(self):
        for nom, fonctions in scripts():
            for f in fonctions:
                with self.subTest(script=nom, fonction=f["def"]):
                    self.assertTrue(f.get("Menu", "").strip(), "#@Menu manquant")
                    self.assertLessEqual(len(f["Menu"]), 40)

    def test_libelles_uniques_dans_un_groupe(self):
        for nom, fonctions in scripts():
            visibles = [f["Menu"] for f in fonctions if f.get("Hook") != "ConfigScript"]
            with self.subTest(script=nom):
                self.assertEqual(len(visibles), len(set(visibles)))

    def test_cles_uniques_dans_tous_les_scripts(self):
        cles = [f["Key"] for _, fs in scripts() for f in fs if "Key" in f]
        self.assertEqual(len(cles), len(set(cles)))


class LibraryOrganizerCommandes(unittest.TestCase):
    def test_commandes_du_sous_menu(self):
        fonctions = lire_fonctions(os.path.join(EXEMPLES, "library_organizer.py"))
        menu = [(f["Menu"], f["Hook"], f["Key"]) for f in fonctions]
        self.assertEqual(menu, [
            ("Ranger la sélection…", "Books", "library-organizer"),
            ("Ranger avec le dernier profil", "Books, Library", "library-organizer-quick"),
            ("Réglages…", "ConfigScript", "library-organizer-reglages"),
            ("Annuler le dernier rangement", "Library", "library-organizer-annuler"),
            ("Supprimer les dossiers vides", "Library", "library-organizer-dossiers-vides"),
        ])
        self.assertEqual({f["Group"] for f in fonctions}, {"Library Organizer"})

    def test_anciennes_commandes_supprimees(self):
        texte = open(os.path.join(EXEMPLES, "library_organizer.py"), encoding="utf-8").read()
        self.assertNotIn("library-organizer-bibliotheque", texte)
        self.assertNotIn("library-organizer-configurer", texte)
        self.assertFalse(hasattr(lib, "library_organizer_bibliotheque"))
        self.assertFalse(hasattr(lib, "configurer_library_organizer"))


class FonctionFusionnee(unittest.TestCase):
    def setUp(self):
        self.sauve = (lib.charger, lib.lancer, comicrust.message, comicrust.log)
        self.appels = []
        self.messages = []
        lib.charger = lambda: ({"P": type("P", (), {"BaseFolder": "C:\\Fictif"})()}, ["P"])
        lib.lancer = lambda books, profils, derniers: self.appels.append(list(books)) or {"ok": True}
        comicrust.message = lambda *a, **k: self.messages.append(a)
        comicrust.log = lambda *a, **k: None

    def tearDown(self):
        lib.charger, lib.lancer, comicrust.message, comicrust.log = self.sauve

    def test_liste_vide_ne_fait_rien(self):
        self.assertIsNone(lib.library_organizer_quick([]))
        self.assertEqual(self.appels, [])

    def test_liste_non_vide_lance_le_rangement(self):
        self.assertEqual(lib.library_organizer_quick(["livre-a", "livre-b"]), {"ok": True})
        self.assertEqual(self.appels, [["livre-a", "livre-b"]])

    def test_dossier_de_base_vide_avertit(self):
        lib.charger = lambda: ({"P": type("P", (), {"BaseFolder": ""})()}, ["P"])
        self.assertIsNone(lib.library_organizer_quick(["livre-a"]))
        self.assertEqual(self.appels, [])
        self.assertEqual(len(self.messages), 1)


class ReglagesMemeFenetre(unittest.TestCase):
    def test_reglages_ouvre_la_configuration_complete_avec_la_bibliotheque(self):
        vus = []
        sauve = (lib.configurer, getattr(comicrust, "library_books", None))
        lib.configurer = lambda books: vus.append(list(books))
        comicrust.library_books = lambda: ["a", "b"]
        try:
            lib.reglages()
        finally:
            lib.configurer, comicrust.library_books = sauve
        self.assertEqual(vus, [["a", "b"]])


if __name__ == "__main__":
    unittest.main()
