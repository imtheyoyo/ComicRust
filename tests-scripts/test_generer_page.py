# -*- coding: utf-8 -*-
"""Tests de la page de recette à cocher (`recette/outil/generer_page.py`).

Lancer depuis la racine du dépôt :  python3 -m unittest discover -s tests-scripts -v
"""

import json
import re
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RACINE = Path(__file__).resolve().parent.parent
OUTIL = RACINE / "recette" / "outil" / "generer_page.py"
sys.path.insert(0, str(OUTIL.parent))

import generer_page  # noqa: E402


class Etiquette(unittest.TestCase):
    def test_toutes_les_recettes_gardent_leur_etiquette(self):
        recettes = [p for p in (RACINE / "recette").glob("*.md") if p.name != "README.md"]
        self.assertTrue(any(p.stem.startswith("docker-") for p in recettes))
        for p in recettes:
            with self.subTest(p.name):
                self.assertEqual(generer_page.parse(p.read_text(encoding="utf-8"))["version"], p.stem)

    def test_rapport_copie_avec_l_etiquette_complete(self):
        with tempfile.TemporaryDirectory() as d:
            src, page = Path(d) / "r.md", Path(d) / "r.html"
            src.write_text("# Recette ComicRust Docker docker-v0.1.1\n\n## 1. Essai\n\n- [ ] **A-01 [B]** Texte.\n",
                           encoding="utf-8")
            subprocess.run([sys.executable, str(OUTIL), str(src), str(page)], check=True, capture_output=True)
            html = page.read_text(encoding="utf-8")
        donnees = json.loads(re.search(r"^.*?(\{\"title\".*\});?\s*$", html, re.M).group(1))
        self.assertEqual(donnees["version"], "docker-v0.1.1")
        self.assertIn('"Rapport de recette ComicRust " + DATA.version', html)
        self.assertIn("<title>Recette ComicRust docker-v0.1.1</title>", html)


if __name__ == "__main__":
    unittest.main()
