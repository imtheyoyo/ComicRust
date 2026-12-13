# -*- coding: utf-8 -*-
"""Tests du moteur « Convertir en WebP » (images fictives générées par Pillow).

Lancer depuis la racine du dépôt :  python3 -m unittest discover -s tests-scripts -v
"""

import io
import os
import random
import shutil
import sys
import tempfile
import unittest
import zipfile
from unittest import mock

ICI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(ICI, "..", "scripts-exemples", "exemples"))

import convertir_webp_moteur as m  # noqa: E402

try:
    from PIL import Image
except ImportError:  # pragma: no cover
    Image = None

COMICINFO = ('<?xml version="1.0" encoding="utf-8"?>\n<ComicInfo xmlns:xsi="x"><Series>Test</Series><Pages>'
             '<Page Image="0" ImageSize="111" ImageWidth="10" ImageHeight="10" />'
             '<Page Image="1" ImageSize="222" ImageWidth="10" ImageHeight="10" />'
             '<Page Image="2" ImageSize="333" ImageWidth="10" ImageHeight="10" />'
             '</Pages></ComicInfo>').encode("utf-8")


def image(fmt, taille=(160, 120), bruit=False):
    im = Image.new("RGB", taille, (200, 30, 30))
    if bruit:  # image incompressible : le WebP ne sera pas plus léger
        rnd = random.Random(1)
        im.putdata([(rnd.randrange(256), rnd.randrange(256), rnd.randrange(256)) for _ in range(taille[0] * taille[1])])
    sortie = io.BytesIO()
    im.save(sortie, fmt, **({"quality": 95} if fmt == "JPEG" else {}))
    return sortie.getvalue()


@unittest.skipIf(Image is None, "Pillow absent")
class ConvertirWebp(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="webp-")
        self.addCleanup(shutil.rmtree, self.tmp, True)

    def cbz(self, entrees, nom="livre.cbz"):
        chemin = os.path.join(self.tmp, nom)
        with zipfile.ZipFile(chemin, "w") as z:
            for n, d in entrees:
                z.writestr(n, d)
        return chemin

    def standard(self):
        return self.cbz([("01.png", image("PNG")), ("02.jpg", image("JPEG")), ("03.png", image("PNG", (200, 100))),
                         ("ComicInfo.xml", COMICINFO), ("notes.txt", b"bonjour")])

    def lire(self, chemin):
        with zipfile.ZipFile(chemin) as z:
            return [(i.filename, z.read(i)) for i in z.infolist()]

    def test_extensions_ordre_et_non_images(self):
        c = self.standard()
        r = m.convertir_cbz(c, qualite=80)
        self.assertEqual(r["convertis"], 3)
        self.assertTrue(r["ecrit"])
        noms = [n for n, _ in self.lire(c)]
        self.assertEqual(noms, ["01.webp", "02.webp", "03.webp", "ComicInfo.xml", "notes.txt"])
        contenu = dict(self.lire(c))
        self.assertEqual(contenu["notes.txt"], b"bonjour")
        for n in noms[:3]:
            with Image.open(io.BytesIO(contenu[n])) as im:
                self.assertEqual(im.format, "WEBP")
        self.assertLess(r["apres"], r["avant"])

    def test_comicinfo_conserve_et_pages_coherentes(self):
        c = self.standard()
        m.convertir_cbz(c)
        contenu = dict(self.lire(c))
        info = contenu["ComicInfo.xml"].decode("utf-8")
        self.assertIn("<Series>Test</Series>", info)
        self.assertTrue(info.startswith('<?xml version="1.0" encoding="utf-8"?>\n<ComicInfo xmlns:xsi="x">'))
        self.assertIn('ImageSize="%d"' % len(contenu["01.webp"]), info)
        self.assertIn('ImageSize="%d"' % len(contenu["03.webp"]), info)
        self.assertIn('Image="2" ImageSize="%d" ImageWidth="200" ImageHeight="100"' % len(contenu["03.webp"]), info)

    def test_taille_maximale_met_a_jour_les_dimensions(self):
        c = self.standard()
        m.convertir_cbz(c, taille_max=50)
        contenu = dict(self.lire(c))
        with Image.open(io.BytesIO(contenu["03.webp"])) as im:
            self.assertEqual(max(im.size), 50)
        self.assertIn('ImageWidth="50" ImageHeight="25"', contenu["ComicInfo.xml"].decode("utf-8"))

    def test_pas_de_reconversion(self):
        c = self.standard()
        m.convertir_cbz(c)
        avant = self.lire(c)
        r = m.convertir_cbz(c)
        self.assertEqual((r["convertis"], r["deja_webp"], r["ecrit"]), (0, 3, False))
        self.assertEqual(self.lire(c), avant)

    def test_ne_grossit_pas(self):
        c = self.cbz([("a.png", image("PNG", (120, 120), bruit=True)), ("b.png", image("PNG"))])
        origine = dict(self.lire(c))["a.png"]
        r = m.convertir_cbz(c, sans_perte=True)
        contenu = dict(self.lire(c))
        if r["gardes"]:
            self.assertEqual(contenu["a.png"], origine)
        self.assertIn("b.webp", contenu)

    def test_original_intact_en_cas_d_erreur(self):
        c = self.standard()
        avant = open(c, "rb").read()
        with mock.patch.object(m.os, "replace", side_effect=OSError("disque plein")):
            with self.assertRaises(m.ConversionImpossible):
                m.convertir_cbz(c)
        self.assertEqual(open(c, "rb").read(), avant)
        self.assertEqual([f for f in os.listdir(self.tmp) if f.endswith(".tmp")], [])

    def test_archive_invalide_et_arret(self):
        faux = os.path.join(self.tmp, "faux.cbz")
        open(faux, "wb").write(b"pas un zip")
        with self.assertRaises(m.ConversionImpossible):
            m.convertir_cbz(faux)
        c = self.standard()
        avant = open(c, "rb").read()
        with self.assertRaises(m.ConversionImpossible):
            m.convertir_cbz(c, annule=lambda: True)
        self.assertEqual(open(c, "rb").read(), avant)

    def test_sauvegarde_de_l_original(self):
        c = self.standard()
        avant = open(c, "rb").read()
        r = m.convertir_cbz(c, sauvegarde="Originaux")
        self.assertEqual(open(r["sauvegarde"], "rb").read(), avant)
        self.assertEqual(os.path.dirname(r["sauvegarde"]), os.path.join(self.tmp, "Originaux"))

    def test_conflit_de_nom_garde_l_original(self):
        c = self.cbz([("01.png", image("PNG")), ("01.webp", image("PNG"))])
        r = m.convertir_cbz(c)
        self.assertEqual(sorted(n for n, _ in self.lire(c)), ["01.png", "01.webp"])
        self.assertEqual(r["convertis"], 0)

    def test_pillow_absent_message_clair(self):
        with mock.patch.dict(sys.modules, {"PIL": None}):
            with self.assertRaises(m.DependanceManquante) as ctx:
                m.charger_pillow()
        self.assertIn("pip install Pillow", str(ctx.exception))


if __name__ == "__main__":
    unittest.main()
