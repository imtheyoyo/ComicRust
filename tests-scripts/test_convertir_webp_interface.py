# -*- coding: utf-8 -*-
"""Tests de l'interface « Convertir en WebP » avec un hôte ``comicrust`` factice.

Lancer depuis la racine du dépôt :  python3 -m unittest discover -s tests-scripts -v

Le module ``comicrust`` (fourni par ComicRust) est remplacé par un faux qui enregistre les
questions posées et renvoie des réponses programmées. Les CBZ sont fictifs et générés par Pillow.
"""

import importlib
import io
import os
import shutil
import sys
import tempfile
import types
import unittest
import zipfile
from unittest import mock

ICI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(ICI, "..", "scripts-exemples", "exemples"))

try:
    from PIL import Image
except ImportError:  # pragma: no cover
    Image = None


class HoteFactice(object):
    """Module ``comicrust`` factice : réponses programmées, appels enregistrés."""

    def __init__(self, interactif=True, reponse_form=("Convertir", {"webp": "conserver"}), confirme=True):
        self.interactif, self.reponse_form, self.confirme = interactif, reponse_form, confirme
        self.formulaires, self.confirmations, self.messages, self.journal = [], [], [], []
        self.reglages = {"qualite": 30}
        self.module = types.ModuleType("comicrust")
        m = self.module
        m.read_only_reason = lambda: None
        m.interactive = lambda: self.interactif
        m.settings = lambda: self.reglages
        m.cancelled = lambda: False
        m.progress = lambda *a, **k: None
        m.log = lambda texte, level="info": self.journal.append(texte)
        m.message = self.messages.append
        m.confirm = self._confirm
        m.form = self._form
        m.ui = types.SimpleNamespace(
            label=lambda texte, style=None: {"type": "label", "text": texte},
            separator=lambda: {"type": "separator"},
            radio=lambda key, label="", choices=(), default=None: {
                "type": "radio", "key": key, "choices": list(choices), "default": default})
        sys.modules["comicrust"] = m

    def _confirm(self, texte, defaut=False):
        self.confirmations.append(texte)
        return self.confirme

    def _form(self, titre, controles, **kw):
        self.formulaires.append((titre, controles, kw))
        return self.reponse_form


def octets(chemin):
    with open(chemin, "rb") as f:
        return f.read()


class LivreFactice(object):
    def __init__(self, fichier):
        self.file, self.id = fichier, fichier


def png():
    sortie = io.BytesIO()
    Image.new("RGB", (160, 120), (200, 30, 30)).save(sortie, "PNG")
    return sortie.getvalue()


def webp():
    sortie = io.BytesIO()
    im = Image.new("RGB", (160, 120))
    im.putdata([((x * 2) % 256, (y * 3) % 256, (x * y) % 256) for y in range(120) for x in range(160)])
    im.save(sortie, "WEBP", quality=100)
    return sortie.getvalue()


@unittest.skipIf(Image is None, "Pillow absent")
class InterfaceConvertirWebp(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="webp-ui-")
        self.addCleanup(shutil.rmtree, self.tmp, True)
        self.sauve = sys.modules.get("comicrust")
        self.addCleanup(self._restaurer)

    def _restaurer(self):
        sys.modules.pop("comicrust", None)
        if self.sauve is not None:
            sys.modules["comicrust"] = self.sauve
        sys.modules.pop("convertir_webp", None)

    def script(self, hote):
        sys.modules.pop("convertir_webp", None)
        return importlib.import_module("convertir_webp")

    def cbz(self, nom, entrees):
        chemin = os.path.join(self.tmp, nom)
        with zipfile.ZipFile(chemin, "w") as z:
            for n, d in entrees:
                z.writestr(n, d)
        return chemin

    def contenu(self, chemin):
        with zipfile.ZipFile(chemin) as z:
            return {i.filename: z.read(i) for i in z.infolist()}

    def livres(self):
        return {"melange": self.cbz("a.cbz", [("01.webp", webp()), ("02.png", png())]),
                "tout_webp": self.cbz("b.cbz", [("01.webp", webp()), ("02.webp", webp())]),
                "sans_webp": self.cbz("c.cbz", [("01.png", png())])}

    def test_sans_webp_simple_confirmation(self):
        hote = HoteFactice()
        script = self.script(hote)
        c = self.cbz("c.cbz", [("01.png", png()), ("02.png", png())])
        r = script.convertir_webp([LivreFactice(c)])
        self.assertEqual((hote.formulaires, len(hote.confirmations)), ([], 1))
        self.assertEqual(r["converti"], 1)

    def test_question_avec_nombre_de_livres_et_de_pages(self):
        hote = HoteFactice()
        script = self.script(hote)
        ch = self.livres()
        script.convertir_webp([LivreFactice(ch[k]) for k in ("melange", "tout_webp", "sans_webp")])
        self.assertEqual(len(hote.formulaires), 1)
        self.assertEqual(hote.confirmations, [])  # une seule fenêtre
        _, controles, kw = hote.formulaires[0]
        textes = " ".join(c.get("text", "") for c in controles)
        self.assertIn("2 livre(s) sur 3 contiennent déjà 3 page(s) en WebP", textes)
        radio = [c for c in controles if c["type"] == "radio"][0]
        self.assertEqual(radio["default"], "conserver")
        self.assertEqual([v for v, _ in radio["choices"]], ["conserver", "recompresser"])
        self.assertIn("recommandé", radio["choices"][0][1])

    def test_conserver_par_defaut_et_tout_webp_ignore(self):
        hote = HoteFactice()
        script = self.script(hote)
        ch = self.livres()
        webp_avant = self.contenu(ch["melange"])["01.webp"]
        tout_avant = octets(ch["tout_webp"])
        r = script.convertir_webp([LivreFactice(ch["melange"]), LivreFactice(ch["tout_webp"])])
        self.assertEqual((r["converti"], r["deja_webp"]), (1, 1))
        self.assertEqual(self.contenu(ch["melange"])["01.webp"], webp_avant)
        self.assertIn("02.webp", self.contenu(ch["melange"]))
        self.assertEqual(octets(ch["tout_webp"]), tout_avant)
        self.assertIn("déjà en WebP", hote.messages[-1])

    def test_recompresser_choisi(self):
        hote = HoteFactice(reponse_form=("Convertir", {"webp": "recompresser"}))
        script = self.script(hote)
        c = self.cbz("a.cbz", [("01.webp", webp()), ("02.png", png())])
        avant = self.contenu(c)["01.webp"]
        r = script.convertir_webp([LivreFactice(c)])
        self.assertEqual(r["converti"], 1)
        self.assertLess(len(self.contenu(c)["01.webp"]), len(avant))

    def test_annuler_ne_touche_a_rien(self):
        for reponse in (None, ("Annuler", {"webp": "recompresser"})):
            hote = HoteFactice(reponse_form=reponse)
            script = self.script(hote)
            c = self.cbz("a.cbz", [("01.webp", webp()), ("02.png", png())])
            avant = octets(c)
            self.assertEqual(script.convertir_webp([LivreFactice(c)])["converti"], 0)
            self.assertEqual(octets(c), avant)

    def test_sans_interface_les_webp_sont_conserves(self):
        hote = HoteFactice(interactif=False)
        script = self.script(hote)
        c = self.cbz("a.cbz", [("01.webp", webp()), ("02.png", png())])
        avant = self.contenu(c)["01.webp"]
        self.assertEqual(script.convertir_webp([LivreFactice(c)])["converti"], 1)
        self.assertEqual((hote.formulaires, hote.confirmations), ([], []))
        self.assertEqual(self.contenu(c)["01.webp"], avant)


if __name__ == "__main__":
    unittest.main()
