# -*- coding: utf-8 -*-
"""Tests de l'import des réglages de Library Organizer (losettingsx.dat) et du changement de
profil dans la fenêtre de configuration.

Lancer depuis la racine du dépôt :  python3 -m unittest discover -s tests-scripts -v

Trois niveaux :
- le moteur (``library_organizer_moteur``) : lecture d'un ``losettingsx.dat`` synthétique, valeurs
  propres à chaque profil, aller-retour export -> import ;
- le lien profil -> champs du formulaire (``valeurs_depuis_profil``) ;
- la fenêtre (``configurer``) jouée sans interface, avec un hôte factice qui se comporte comme
  l'interface : valeurs initiales = ``values`` du script, réponse = valeurs de tous les champs
  (éventuellement modifiées par l'utilisateur) + bouton cliqué.

Toutes les données sont fictives (fichier fabriqué ici, aucun réglage d'utilisateur).
"""

import copy
import os
import shutil
import sys
import tempfile
import unittest

ICI = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(ICI, "..", "scripts-exemples", "exemples"))
# Le module « comicrust » fourni aux scripts (seul ``ui`` et les fonctions de formulaire servent ici).
sys.path.insert(0, os.path.join(ICI, "..", "crates", "comicrust-core", "src", "scripting"))

import comicrust  # noqa: E402
import library_organizer as lib  # noqa: E402
import library_organizer_moteur as lo  # noqa: E402

# Trois profils volontairement différents sur tous les points testés. Le troisième n'a pas de
# dossier de base (cas d'un profil importé incomplet).
DAT = """\ufeff<?xml version="1.0" encoding="utf-8"?>
<Profiles LastUsed="Alpha">
  <Profile Name="Alpha" Version="2.1">
    <FolderTemplate>{&lt;publisher&gt;}\\{&lt;series&gt;}</FolderTemplate>
    <BaseFolder>C:\\Fictif\\Alpha</BaseFolder>
    <FileTemplate>{&lt;series&gt;}{ #&lt;number2&gt;}</FileTemplate>
    <EmptyFolder>Inconnu</EmptyFolder>
    <EmptyData><Item Name="ShadowSeries" Value="Sans serie" /></EmptyData>
    <Postfix />
    <Prefix><Item Name="Title" Value=" - " /></Prefix>
    <Seperator />
    <IllegalCharacters><Item Name="?" Value="" /><Item Name=":" Value=" - " /></IllegalCharacters>
    <Months><Item Name="1" Value="Janvier" /></Months>
    <TextBox />
    <UseFolder>true</UseFolder>
    <UseFileName>true</UseFileName>
    <ExcludeFolders><Item>C:\\Fictif\\Exclu</Item></ExcludeFolders>
    <DontAskWhenMultiOne>true</DontAskWhenMultiOne>
    <RemoveEmptyFolder>true</RemoveEmptyFolder>
    <ExcludedEmptyFolder />
    <MoveFileless>false</MoveFileless>
    <FilelessFormat>.jpg</FilelessFormat>
    <FailEmptyValues>false</FailEmptyValues>
    <MoveFailed>false</MoveFailed>
    <FailedFolder />
    <FailedFields />
    <Mode>Move</Mode>
    <CopyMode>true</CopyMode>
    <AutoSpaceFields>true</AutoSpaceFields>
    <ReplaceMultipleSpaces>true</ReplaceMultipleSpaces>
    <CopyReadPercentage>true</CopyReadPercentage>
    <ExcludeRules Operator="Any" ExcludeMode="Do not">
      <ExcludeRule Field="Series" Operator="contains" Value="regle-alpha" />
    </ExcludeRules>
  </Profile>
  <Profile Name="Beta" Version="2.1">
    <FolderTemplate>{&lt;year&gt;}\\{&lt;format&gt;}\\{&lt;series&gt;}</FolderTemplate>
    <BaseFolder>D:\\Fictif\\Beta</BaseFolder>
    <FileTemplate>{&lt;title&gt;}</FileTemplate>
    <EmptyFolder />
    <EmptyData />
    <Postfix><Item Name="Series" Value=")" /></Postfix>
    <Prefix><Item Name="Series" Value="(" /></Prefix>
    <Seperator />
    <IllegalCharacters><Item Name="?" Value="_" /></IllegalCharacters>
    <Months />
    <TextBox />
    <UseFolder>true</UseFolder>
    <UseFileName>false</UseFileName>
    <ExcludeFolders />
    <DontAskWhenMultiOne>false</DontAskWhenMultiOne>
    <RemoveEmptyFolder>false</RemoveEmptyFolder>
    <ExcludedEmptyFolder />
    <MoveFileless>false</MoveFileless>
    <FilelessFormat>.png</FilelessFormat>
    <FailEmptyValues>false</FailEmptyValues>
    <MoveFailed>false</MoveFailed>
    <FailedFolder />
    <FailedFields />
    <Mode>Simulate</Mode>
    <CopyMode>true</CopyMode>
    <AutoSpaceFields>false</AutoSpaceFields>
    <ReplaceMultipleSpaces>false</ReplaceMultipleSpaces>
    <CopyReadPercentage>false</CopyReadPercentage>
    <ExcludeRules Operator="All" ExcludeMode="Only">
      <ExcludeRule Field="Publisher" Operator="is" Value="editeur-beta" />
      <ExcludeRule Field="Series" Operator="is not" Value="serie-beta" />
    </ExcludeRules>
  </Profile>
  <Profile Name="Gamma" Version="2.1">
    <FolderTemplate>Vrac\\{&lt;series&gt;}</FolderTemplate>
    <BaseFolder />
    <FileTemplate>{&lt;number&gt;} {&lt;series&gt;}</FileTemplate>
    <EmptyFolder />
    <EmptyData />
    <Postfix />
    <Prefix />
    <Seperator />
    <IllegalCharacters />
    <Months />
    <TextBox />
    <UseFolder>true</UseFolder>
    <UseFileName>true</UseFileName>
    <ExcludeFolders />
    <DontAskWhenMultiOne>true</DontAskWhenMultiOne>
    <RemoveEmptyFolder>true</RemoveEmptyFolder>
    <ExcludedEmptyFolder />
    <MoveFileless>false</MoveFileless>
    <FilelessFormat>.jpg</FilelessFormat>
    <FailEmptyValues>true</FailEmptyValues>
    <MoveFailed>false</MoveFailed>
    <FailedFolder />
    <FailedFields><Item>Series</Item></FailedFields>
    <Mode>Move</Mode>
    <CopyMode>true</CopyMode>
    <AutoSpaceFields>true</AutoSpaceFields>
    <ReplaceMultipleSpaces>true</ReplaceMultipleSpaces>
    <CopyReadPercentage>true</CopyReadPercentage>
    <ExcludeRules Operator="Any" ExcludeMode="Do not" />
  </Profile>
</Profiles>
"""

ATTENDU = {
    "Alpha": {"dossier": "{<publisher>}\\{<series>}", "fichier": "{<series>}{ #<number2>}",
              "base": "C:\\Fictif\\Alpha", "mode": "Move"},
    "Beta": {"dossier": "{<year>}\\{<format>}\\{<series>}", "fichier": "{<title>}",
             "base": "D:\\Fictif\\Beta", "mode": "Simulate"},
    "Gamma": {"dossier": "Vrac\\{<series>}", "fichier": "{<number>} {<series>}",
              "base": "", "mode": "Move"},
}


def _profils_du_dat():
    return lo.lire_profils_xml(DAT.encode("utf-8"))


class Reglages(dict):
    """Réglages du script (``comicrust.settings()``) : dictionnaire qui se « sauve »."""

    def __init__(self):
        dict.__init__(self)
        self.sauvegardes = 0

    def save(self):
        self.sauvegardes += 1


def _noeuds(x, f):
    """Parcourt les contrôles du formulaire et appelle ``f`` pour ceux qui portent une valeur."""
    avec_valeur = {"text", "textarea", "secret", "checkbox", "number", "choice", "radio", "multichoice",
                   "list_edit", "table", "folder", "file"}
    if isinstance(x, dict):
        if x.get("key") and x.get("type") in avec_valeur:
            f(x)
        for v in x.values():
            _noeuds(v, f)
    elif isinstance(x, list):
        for v in x:
            _noeuds(v, f)


class HoteFactice(object):
    """Joue l'utilisateur devant la fenêtre. ``scenario`` : une action par formulaire ouvert,
    ``(bouton, {champ: valeur saisie})`` ou ``None`` (fenêtre fermée). ``formes`` garde les
    valeurs initiales de chaque formulaire ouvert (ce que l'utilisateur voit)."""

    def __init__(self, scenario):
        self.scenario = list(scenario)
        self.formes = []
        self.messages = []

    def form(self, title, controls, buttons=("OK", "Annuler"), values=None, message=None, **_kw):
        ctrls = comicrust._prepare_controls(list(controls), {})
        init = {}

        def f(c):
            init[c["key"]] = copy.deepcopy((values or {}).get(c["key"], c.get("default")))

        _noeuds(ctrls, f)
        self.formes.append({"titre": title, "valeurs": init, "message": message})
        action = self.scenario.pop(0)
        if action is None:
            return None
        bouton, saisies = action
        rep = copy.deepcopy(init)
        rep.update(saisies)
        return bouton, rep

    def vu(self, i, cle):
        return self.formes[i]["valeurs"].get(cle)


class FenetreConfiguration(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="lo-import-")
        self.dat = os.path.join(self.tmp, "losettingsx.dat")
        with open(self.dat, "wb") as f:
            f.write(DAT.encode("utf-8"))
        self.reglages = Reglages()
        self.sauve = (comicrust.settings, comicrust.form, comicrust.message, comicrust.log)
        comicrust.settings = lambda: self.reglages
        comicrust.message = lambda *a, **k: None
        comicrust.log = lambda *a, **k: None

    def tearDown(self):
        comicrust.settings, comicrust.form, comicrust.message, comicrust.log = self.sauve
        shutil.rmtree(self.tmp, ignore_errors=True)

    def jouer(self, scenario):
        """Ouvre la fenêtre de configuration (sans livre) avec ce scénario ; rend l'hôte."""
        hote = HoteFactice(scenario)
        hote_import = hote.form

        def form(titre, controls, **kw):
            # Le formulaire « Importer » : réponse directe (fichier choisi), sans valeurs d'écran.
            if titre.startswith("Importer"):
                return hote.scenario.pop(0)
            return hote_import(titre, controls, **kw)

        comicrust.form = form
        lib.comicrust.form = form
        lib.configurer([])
        self.assertEqual(hote.scenario, [], "scénario non consommé en entier")
        return hote

    def importer(self, remplacer=True):
        return ("importer_cr", {}), ("Importer", {"fichier": self.dat, "remplacer": remplacer})

    def assertAffiche(self, hote, i, nom):
        """Le formulaire n° ``i`` montre le profil ``nom`` dans tous les onglets."""
        att = ATTENDU[nom]
        self.assertEqual(hote.vu(i, "profil"), nom)
        self.assertEqual(hote.vu(i, "modele_dossier"), att["dossier"], "onglet Dossiers")
        self.assertEqual(hote.vu(i, "modele_fichier"), att["fichier"], "onglet Fichiers")
        self.assertEqual(hote.vu(i, "dossier_base"), att["base"], "vue d'ensemble")
        self.assertEqual(hote.vu(i, "mode"), att["mode"])

    # --- import puis sélection d'un autre profil, dans la même fenêtre ---
    def test_import_puis_afficher_un_autre_profil(self):
        hote = self.jouer([*self.importer(), ("changer", {"profil": "Beta"}),
                           ("changer", {"profil": "Gamma"}), ("changer", {"profil": "Alpha"}), None])
        self.assertAffiche(hote, 1, "Alpha")  # profil utilisé en dernier (LastUsed)
        self.assertAffiche(hote, 2, "Beta")
        self.assertAffiche(hote, 3, "Gamma")
        self.assertAffiche(hote, 4, "Alpha")
        # Les autres onglets suivent aussi : règles, options, jetons.
        self.assertEqual(hote.vu(2, "regles_mode"), "Only")
        self.assertEqual(hote.vu(2, "regles_operateur"), "All")
        self.assertEqual([r[3] for r in hote.vu(2, "regles")], ["editeur-beta", "serie-beta"])
        self.assertEqual([r[3] for r in hote.vu(1, "regles")], ["regle-alpha"])
        self.assertFalse(hote.vu(2, "espaces_multiples"))
        self.assertTrue(hote.vu(1, "espaces_multiples"))
        self.assertFalse(hote.vu(2, "multi_un"))
        self.assertEqual(hote.vu(1, "dossiers_exclus"), ["C:\\Fictif\\Exclu"])
        self.assertEqual(hote.vu(1, "nom_dossier_vide"), "Inconnu")
        self.assertEqual(hote.vu(3, "echec_vides"), True)
        self.assertEqual(hote.vu(3, "champs_echec"), ["Series"])

    # --- le bug signalé : on choisit dans la liste puis on clique un AUTRE bouton / OK ---
    def test_choix_dans_la_liste_puis_autre_bouton(self):
        # « Aperçu » sans passer par « Afficher ce profil » : le profil choisi doit s'afficher.
        hote = self.jouer([*self.importer(), ("apercu", {"profil": "Beta"}), None])
        self.assertAffiche(hote, 1, "Alpha")
        self.assertAffiche(hote, 2, "Beta")
        self.assertIn("Beta", hote.formes[2]["message"] or "")

    def test_choix_dans_la_liste_puis_ok_garde_les_deux_profils(self):
        hote = self.jouer([*self.importer(), ("OK", {"profil": "Beta", "modele_fichier": "{<series>} modifié"}),
                           ("OK", {})])
        self.assertAffiche(hote, 2, "Beta")
        enregistres = self.reglages["profils"]
        # Alpha garde ses réglages saisis (modifiés), Beta est inchangé et n'a pas reçu ceux d'Alpha.
        self.assertEqual(enregistres["Alpha"]["FileTemplate"], "{<series>} modifié")
        self.assertEqual(enregistres["Alpha"]["FolderTemplate"], ATTENDU["Alpha"]["dossier"])
        self.assertEqual(enregistres["Beta"]["FileTemplate"], ATTENDU["Beta"]["fichier"])
        self.assertEqual(enregistres["Beta"]["FolderTemplate"], ATTENDU["Beta"]["dossier"])

    def test_profil_incomplet_ne_bloque_pas_le_changement(self):
        # Gamma n'a pas de dossier de base : on doit pouvoir le quitter pour un autre profil.
        hote = self.jouer([*self.importer(), ("changer", {"profil": "Gamma"}),
                           ("changer", {"profil": "Beta"}), None])
        self.assertAffiche(hote, 2, "Gamma")
        self.assertAffiche(hote, 3, "Beta")
        self.assertIn("incomplet", hote.formes[3]["message"] or "")

    # --- avec et sans réouverture de la fenêtre ---
    def test_import_ok_puis_reouverture_puis_selection(self):
        self.jouer([*self.importer(), ("OK", {})])
        self.assertEqual(sorted(self.reglages["profils"]), ["Alpha", "Beta", "Gamma"])
        hote = self.jouer([("changer", {"profil": "Beta"}), ("changer", {"profil": "Gamma"}),
                           ("changer", {"profil": "Alpha"}), None])
        self.assertAffiche(hote, 0, "Alpha")
        self.assertAffiche(hote, 1, "Beta")
        self.assertAffiche(hote, 2, "Gamma")
        self.assertAffiche(hote, 3, "Alpha")

    def test_import_ajoute_sans_remplacer(self):
        hote = self.jouer([*self.importer(remplacer=False), ("changer", {"profil": "Beta"}), None])
        self.assertAffiche(hote, 2, "Beta")

    def test_import_puis_annuler_ne_change_rien(self):
        self.jouer([*self.importer(), None])
        self.assertNotIn("profils", self.reglages)


class ChangementDeProfilAutomatique(FenetreConfiguration):
    """Hôte récent (``submit_on_change``) : choisir un profil le charge aussitôt, sans bouton."""

    def trouver(self, x, cle):
        trouves = []

        def parcourir(y):
            if isinstance(y, dict):
                if y.get("key") == cle:
                    trouves.append(y)
                for v in y.values():
                    parcourir(v)
            elif isinstance(y, list):
                for v in y:
                    parcourir(v)

        parcourir(x)
        return trouves

    def test_liste_des_profils_renvoie_le_formulaire_et_pas_de_bouton_afficher(self):
        vus = []

        def form(titre, controls, **kw):
            vus.append(comicrust._prepare_controls(list(controls), {}))
            return None

        lib.comicrust.form = form
        old = lib.CHANGEMENT_AUTO
        try:
            lib.CHANGEMENT_AUTO = True
            lib.configurer([])
            lib.CHANGEMENT_AUTO = False
            lib.configurer([])
        finally:
            lib.CHANGEMENT_AUTO = old
        liste, bouton = self.trouver(vus[0], "profil")[0], self.trouver(vus[0], "changer")
        self.assertTrue(liste.get("submit_on_change"))
        self.assertEqual(bouton, [], "plus de bouton « Afficher ce profil »")
        liste, bouton = self.trouver(vus[1], "profil")[0], self.trouver(vus[1], "changer")
        self.assertFalse(liste.get("submit_on_change"), "hôte ancien : comportement de la 1.0.12")
        self.assertEqual(len(bouton), 1)

    def test_choix_du_profil_charge_le_profil_sans_message(self):
        old = lib.CHANGEMENT_AUTO
        lib.CHANGEMENT_AUTO = True
        try:
            # Le bouton rendu par l'hôte est la clé de la liste : « profil ».
            hote = self.jouer([*self.importer(), ("profil", {"profil": "Beta"}),
                               ("profil", {"profil": "Gamma"}), ("profil", {"profil": "Alpha"}), None])
        finally:
            lib.CHANGEMENT_AUTO = old
        self.assertAffiche(hote, 2, "Beta")
        self.assertAffiche(hote, 3, "Gamma")
        self.assertAffiche(hote, 4, "Alpha")
        self.assertFalse(hote.formes[2]["message"], "aucun « refaites l'action » : le bouton est le choix")
        self.assertIn("incomplet", hote.formes[4]["message"] or "", "Gamma quitté : avertissement conservé")

    def test_profil_quitte_est_enregistre_tel_quel(self):
        self.jouer([*self.importer(), ("profil", {"profil": "Beta", "modele_fichier": "{<series>} saisi"}),
                    ("OK", {})])
        self.assertEqual(self.reglages["profils"]["Alpha"]["FileTemplate"], "{<series>} saisi")
        self.assertEqual(self.reglages["profils"]["Beta"]["FileTemplate"], ATTENDU["Beta"]["fichier"])


class SuppressionDesDossiersVides(unittest.TestCase):
    """Rapport du rangement : la liste des dossiers vides est transmise à l'hôte (≥ 1.0.13)."""

    def setUp(self):
        self.tmp = tempfile.mkdtemp(prefix="lo-vides-hote-")
        self.sauve = (comicrust.settings, comicrust.log, comicrust.interactive, lib.SUPPRESSION_AUTO)
        self.appels = []
        comicrust.settings = lambda: {"dossier_journal": self.tmp}
        comicrust.log = lambda *a, **k: None
        comicrust.interactive = lambda: False
        comicrust.remove_empty_dirs_after_apply = lambda dirs: self.appels.append(list(dirs)) or len(dirs)

    def tearDown(self):
        comicrust.settings, comicrust.log, comicrust.interactive, lib.SUPPRESSION_AUTO = self.sauve
        del comicrust.remove_empty_dirs_after_apply
        shutil.rmtree(self.tmp, ignore_errors=True)

    def terminer(self, vides, simules=()):
        entete = []
        res = lib._terminer(lo.Logger(), "", entete, vides, [], False, {}, vides_simules=simules)
        return res, entete

    def test_hote_recent_recoit_la_liste_et_la_commande_reste_en_secours(self):
        lib.SUPPRESSION_AUTO = True
        res, entete = self.terminer(["/fictif/Serie A", "/fictif/Serie B"])
        self.assertEqual(self.appels, [["/fictif/Serie A", "/fictif/Serie B"]])
        self.assertIn("confirmer", entete[0])
        self.assertTrue(os.path.isfile(os.path.join(self.tmp, "dossiers_vides.txt")))

    def test_hote_ancien_garde_la_commande_separee(self):
        lib.SUPPRESSION_AUTO = False
        res, entete = self.terminer(["/fictif/Serie A"])
        self.assertEqual(self.appels, [])
        self.assertIn("lancez ensuite", entete[0])

    def test_simulation_ne_transmet_rien(self):
        lib.SUPPRESSION_AUTO = True
        res, entete = self.terminer([], simules=["/fictif/Serie A"])
        self.assertEqual(self.appels, [], "mode Simuler : rien n'est demandé à l'hôte")
        self.assertIn("rien n'est supprimé en simulation", entete[0])


class Moteur(unittest.TestCase):
    def test_trois_profils_gardent_leurs_valeurs(self):
        profils, derniers, erreurs = _profils_du_dat()
        self.assertEqual(erreurs, [])
        self.assertEqual(derniers, ["Alpha"])
        self.assertEqual(sorted(profils), ["Alpha", "Beta", "Gamma"])
        for nom, att in ATTENDU.items():
            p = profils[nom]
            self.assertEqual(p.FolderTemplate, att["dossier"])
            self.assertEqual(p.FileTemplate, att["fichier"])
            self.assertEqual(p.BaseFolder, att["base"])
            self.assertEqual(p.Mode, att["mode"])
        a, b, g = profils["Alpha"], profils["Beta"], profils["Gamma"]
        self.assertEqual((a.UseFileName, b.UseFileName), (True, False))
        self.assertEqual((a.ReplaceMultipleSpaces, b.ReplaceMultipleSpaces), (True, False))
        self.assertEqual(a.Prefix, {"Title": " - "})
        self.assertEqual((b.Prefix, b.Postfix), ({"Series": "("}, {"Series": ")"}))
        self.assertEqual(a.EmptyData, {"ShadowSeries": "Sans serie"})
        self.assertEqual((b.IllegalCharacters["?"], a.IllegalCharacters["?"]), ("_", ""))
        self.assertEqual((b.ExcludeMode, b.ExcludeOperator), ("Only", "All"))
        self.assertEqual([(r.field, r.operator, r.value) for r in b.ExcludeRules],
                         [("Publisher", "is", "editeur-beta"), ("Series", "is not", "serie-beta")])
        self.assertEqual([r.value for r in a.ExcludeRules], ["regle-alpha"])
        self.assertEqual(g.ExcludeRules, [])
        self.assertTrue(g.FailEmptyValues)
        # Les profils ne partagent aucun état modifiable.
        self.assertIsNot(a.Prefix, b.Prefix)
        self.assertIsNot(a.IllegalCharacters, g.IllegalCharacters)

    def test_valeurs_du_formulaire_par_profil(self):
        profils, _d, _e = _profils_du_dat()
        for nom, att in ATTENDU.items():
            v = lib.valeurs_depuis_profil(profils[nom])
            self.assertEqual(v["modele_dossier"], att["dossier"])
            self.assertEqual(v["modele_fichier"], att["fichier"])
            self.assertEqual(v["dossier_base"], att["base"])
            self.assertEqual(v["mode"], att["mode"])

    def test_aller_retour_export_import(self):
        profils, derniers, _e = _profils_du_dat()
        octets = lo.ecrire_profils_xml(profils, derniers)
        relus, derniers2, erreurs = lo.lire_profils_xml(octets)
        self.assertEqual(erreurs, [])
        self.assertEqual(derniers2, derniers)
        self.assertEqual(list(relus), list(profils))
        for nom in profils:
            self.assertEqual(relus[nom].to_json(), profils[nom].to_json(), nom)
        # Idempotent : un second export est identique au premier.
        self.assertEqual(lo.ecrire_profils_xml(relus, derniers2), octets)

    def test_aller_retour_profil_seul_et_json(self):
        profils, _d, _e = _profils_du_dat()
        for p in profils.values():
            relus, _d2, erreurs = lo.lire_profils_xml(lo.ecrire_profil_xml(p))
            self.assertEqual(erreurs, [])
            self.assertEqual(relus[p.Name].to_json(), p.to_json())
            self.assertEqual(lo.Profile.from_json(p.to_json()).to_json(), p.to_json())


if __name__ == "__main__":
    unittest.main()
