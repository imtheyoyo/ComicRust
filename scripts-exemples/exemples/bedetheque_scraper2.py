# -*- coding: utf-8 -*-
#
# Bedetheque Scraper 2 - Avril 2021- v 5.4 -> by kiwi13 & maforget
#
# Original work by Franck (c) - revised by Mizio66 (c)
#
# Thanks to atagal, Bert and Bruno for the thorough testing !
#
# You are free to modify, enhance (possibly) and distribute this file, but only if mentioning the (c) part
#
# (C)'2011 Franck (C)'2007-2017 cYo Soft & (C)'2008 DouglasBubbletrousers & (C)'2008 wadegiles & (C)'2010 cbanack & (C)'2017 Mizio66 & (C)'2021 kiwi13 & maforget
#
# Version d'origine : 6.08 (https://github.com/maforget/Bedetheque-Scrapper-2, script
# IronPython 2 / WinForms pour ComicRack).
#
# Portage en Python 3 pour ComicRust (https://github.com/imtheyoyo/ComicRust), 2026 :
# mêmes options, mêmes analyses des pages de bedetheque.com, mêmes fenêtres (réglages à
# onglets, choix de la série / de l'album / de l'édition, lien direct), au travers de l'API
# `comicrust` (formulaires, listes de choix avec vignettes, modifications montrées en
# aperçu avant application). Les mentions (c) ci-dessus sont conservées comme l'exige la
# licence de l'original.
"""Bedetheque Scraper 2 — portage Python 3 pour ComicRust.

Récupère sur https://www.bedetheque.com les informations des BD sélectionnées : série,
numéro, titre, scénaristes, dessinateurs, coloristes, lettreurs, encreurs, artistes de
couverture, éditeur, collection, format, ISBN, dépôt légal, évaluation, résumé (série et
album, info édition), genre, langue, état de parution, nombre d'albums, lien Web, notes.

Points d'entrée (comme l'original) :

- « Bedetheque Scraper 2 » (hooks ``Books`` et ``Editor``) : recherche par le nom de la
  série puis le numéro (``BD_start``) ; avec l'option « rescrape », relit les fiches à
  partir de leur lien Web ;
- « QuickScrape BD2 » (``Books``) : demande un lien bedetheque.com (série, album ou
  revue) pour chaque livre ;
- « Configurer BD2 » (``ConfigScript``, commande « Réglages… » du menu) : réglages à trois onglets
  (Préférences, Données, Logging), avec un bouton d'import du fichier ``App.Config`` de
  l'original (réglages de ComicRack) ;
- « Bedetheque Scraper 2 – tester le site » (``Library``) : lit un album de référence et
  sa série, rapport ✔/✖ par champ (``TesterBD2``).

Rien n'est écrit directement : les champs sont demandés à ComicRust, qui les montre en
aperçu (menu) ou remplit la fenêtre « Infos du livre » (hook ``Editor``).

Fichiers à côté du script, dans ``bd2/`` : ``BDTranslations.Config`` (textes français et
anglais de l'original, option « Langue du plugin »), ``bd2.png`` et ``bd2q.png`` (icônes),
``motifs.json`` (expressions d'analyse des pages, surchargeables par
``data\\bedetheque\\motifs.json`` : voir ``charger_motifs``). Une page lue sans ses éléments
essentiels est signalée une fois par exécution (``signaler_structure``).
Les journaux de l'original (``BD2_Rename_Log.txt``, ``BD2_Debug_Log.txt``) sont écrits dans
``data\\bedetheque\\`` à côté de ComicRust.exe (ou dans le dossier du réglage
``dossier_journaux``) ; leur contenu va aussi dans le journal du script de ComicRust.
Couvertures des fenêtres de choix : chargées pendant que la fenêtre est ouverte (survol
d'abord), gardées dans ``data\\bedetheque\\cache\\`` à côté de ComicRust.exe, quel que soit
``dossier_journaux`` (borné, voir ``CacheDisque``).

Réglages avancés (``comicrust.settings()``, sans interface) : ``url_base`` (autre adresse du
site, pour les essais ; aussi variable d'environnement ``COMICRUST_BEDETHEQUE_URL``),
``dossier_journaux``.
"""

import datetime
import hashlib
import html
import http.cookiejar
import json
import math
import os
import re
import ssl
import time
import traceback
import urllib.error
import urllib.parse
import urllib.request
import xml.etree.ElementTree as ET
from collections import OrderedDict

import comicrust
from comicrust import ui

VERSION = "6.08"
DOSSIER = os.path.dirname(os.path.abspath(__file__))
FICHIERS = os.path.join(DOSSIER, "bd2")
URL_SITE = "https://www.bedetheque.com"

# Réglages et valeurs par défaut : mêmes noms et mêmes valeurs que l'App.Config de
# l'original (LoadSetting) ; « CBStop » = AllowUserChoice ("0" ignorer, "1" demander,
# "2" demander avec fermeture automatique de la fenêtre de choix).
DEFAUTS = {
    "SHOWRENLOG": False, "SHOWDBGLOG": False, "DBGONOFF": False,
    "DBGLOGMAX": 10000, "RENLOGMAX": 10000, "LANGENFR": "FR", "TBTags": "",
    "CBCover": True, "CBStatus": True, "CBGenre": True, "CBNotes": True, "CBWeb": True,
    "ShortWebLink": False, "CBCount": True, "CBSynopsys": True, "CBImprint": True,
    "CBLetterer": True, "CBInker": True, "CBPrinted": True, "CBRating": True, "CBISBN": True,
    "CBLanguage": True, "CBEditor": True, "CBFormat": True, "CBColorist": True,
    "CBPenciller": True, "CBWriter": True, "CBSeries": True, "CBTitle": True,
    "CBDefault": False, "CBRescrape": False, "use_cloudscraper": False, "CBStop": "1",
    "ARTICLES": "Le,La,Les,L',The", "SUBPATT": " - - ", "COUNTOF": True, "CBCouverture": True,
    "COUNTFINIE": True, "TITLEIT": True, "TIMEOUT": "1000", "TIMEOUTS": "7", "TIMEPOPUP": "30",
    "FORMATARTICLES": True, "PopUpEditionForm": False, "SerieResumeEverywhere": True,
    "PadNumber": "0", "ONESHOTFORMAT": False, "AlwaysChooseSerie": False,
    "AcceptGenericArtists": False,
    # Ajout du portage : résumé de la série à défaut de résumé de l'album (activé par défaut).
    "SerieResumeSiAlbumVide": True,
    # Ajouts du portage (absents de l'original) : champs vides seulement ; fenêtres de choix
    # (hauteur des vignettes, couvertures des séries lues sur la page des premières séries).
    "ChampsVidesSeulement": False, "TailleVignettes": 150, "VignettesSeries": True, "NbVignettesSeries": 6,
    "url_base": "", "dossier_journaux": "",
}
TEXTES = {"LANGENFR", "TBTags", "ARTICLES", "SUBPATT", "TIMEOUT", "TIMEOUTS", "TIMEPOPUP", "PadNumber",
          "CBStop", "url_base", "dossier_journaux"}
ENTIERS = {"DBGLOGMAX", "RENLOGMAX", "TailleVignettes", "NbVignettesSeries"}
# Réglages du portage : jamais lus dans l'App.Config de l'original.
AJOUTS = {"SerieResumeSiAlbumVide", "ChampsVidesSeulement", "TailleVignettes", "VignettesSeries", "NbVignettesSeries", "url_base",
          "dossier_journaux"}

# Liste « Données » de l'onglet 2 : clé de la liste → (réglage, n° de texte), dans l'ordre
# de l'original (BDConfigForm._scrapedData).
DONNEES = [
    ("Series", "CBSeries", 71), ("Title", "CBTitle", 72), ("Writer", "CBWriter", 30),
    ("Penciller", "CBPenciller", 31), ("Colorist", "CBColorist", 33), ("Letterer", "CBLetterer", 38),
    ("Inker", "CBInker", 73), ("CoverArtist", "CBCouverture", 121), ("Publisher", "CBEditor", 78),
    ("Language", "CBLanguage", 79), ("Format", "CBFormat", 77), ("Rating", "CBRating", 81),
    ("Printed", "CBPrinted", 82), ("Imprint", "CBImprint", 83), ("Synopsys", "CBSynopsys", 84),
    ("Count", "CBCount", 85), ("Notes", "CBNotes", 86), ("SerieStatus", "CBStatus", 87),
    ("Web", "CBWeb", 88), ("Genre", "CBGenre", 89), ("Cover", "CBCover", 90), ("ISBN", "CBISBN", 80),
]

# En-têtes HTTP de BedethequeFetcher.py (le « daemon » de l'original, qui faisait les
# requêtes à la place d'IronPython : une requête directe était refusée par le site).
EN_TETES = [
    ("User-Agent", "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) "
                   "Chrome/124.0.0.0 Safari/537.36"),
    ("Accept", "text/html,application/xhtml+xml,application/xml;q=0.9,*/*;q=0.8"),
    ("Accept-Language", "en-US,en;q=0.5"),
    ("Connection", "keep-alive"),
    ("Upgrade-Insecure-Requests", "1"),
]
DELAI_RESEAU = 30

# Vignettes des fenêtres de choix (limites de comicrust.choose) : images chargées d'office
# au plus par fenêtre (les autres au survol), pause entre deux images téléchargées
# (serveur d'images du site ; une image du cache disque n'attend pas). Miniatures du site
# (cache/thb_couv) d'abord, la grande image seulement si la miniature manque : deux
# requêtes au plus par vignette (voir _vignette) ; une image absente du site (404) n'est
# plus redemandée pendant COUV_ABSENTE_JOURS jours (cache disque).
MAX_VIGNETTES = 24
MAX_IMAGE = 2 * 1024 * 1024
PAUSE_IMAGE = 0.4
# Couvertures des séries (et des albums sans couverture dans la page de la série) : lues
# sur leur page, **pendant** que la fenêtre de choix est ouverte, une page à la fois, avec
# au moins PAUSE_PAGE_SERIE secondes entre deux pages ; NbVignettesSeries pages d'office
# (12 au plus), les autres seulement si l'utilisateur survole la ligne.
MAX_PAGES_SERIES = 12
PAUSE_PAGE_SERIE = 1.0
# Cache disque des vignettes (data\bedetheque\cache\) : nombre de fichiers et taille au
# plus, jamais dépassés (les moins récemment utilisés sont supprimés avant d'écrire) ;
# adresses des couvertures des pages gardées COUV_JOURS jours (COUV_ABSENTE_JOURS si la
# page n'en avait pas, ou pour une image absente du site).
MAX_CACHE_FICHIERS = 800
MAX_CACHE_OCTETS = 120 * 1024 * 1024
MAX_CACHE_COUVERTURES = 5000
COUV_JOURS = 60
COUV_ABSENTE_JOURS = 7
# Accept des images : WebP, PNG, JPEG, GIF (pas d'AVIF, que ComicRust ne lit pas).
ACCEPT_IMAGES = "image/webp,image/png,image/jpeg,image/gif,image/*;q=0.8,*/*;q=0.5"


# Pages gardées en mémoire pendant une exécution, par sorte (nombre de pages au plus, les
# moins récemment lues partent) : pour N livres d'une même série, l'index par lettre, la
# recherche et la page de la série ne sont lus qu'une fois (au lieu de N), ce qui ménage le
# site (protection anti-robot) et accélère le traitement.
MEMOIRE_PAGES = (("lettre", re.compile(r"(?i)/bandes_dessinees_[^/]*\.html$"), 8),
                 ("recherche", re.compile(r"(?i)/search/tout\?"), 20),
                 ("serie", re.compile(r"(?i)/serie-[^/]*\.html$"), 4))


class MemoirePages:
    """Pages lues pendant l'exécution (voir MEMOIRE_PAGES) : LRU borné par sorte."""

    def __init__(self):
        self.pages = {sorte: OrderedDict() for sorte, _, _ in MEMOIRE_PAGES}

    @staticmethod
    def _sorte(url):
        for sorte, motif, taille in MEMOIRE_PAGES:
            if motif.search(url):
                return sorte, taille
        return None, 0

    def lire(self, url):
        sorte, _ = self._sorte(url)
        if sorte is None or url not in self.pages[sorte]:
            return None
        self.pages[sorte].move_to_end(url)
        return self.pages[sorte][url]

    def garder(self, url, page):
        sorte, taille = self._sorte(url)
        if sorte is None or not page:
            return
        d = self.pages[sorte]
        d[url] = page
        d.move_to_end(url)
        while len(d) > taille:
            d.popitem(last=False)


class _Etat:
    """Variables globales de l'original (dlgName, dlgNumber, RenameSeries, PickSeries…)."""

    def __init__(self):
        self.C = dict(DEFAUTS)
        self.mots = []
        self.base = URL_SITE
        self.web = None
        self.journaux = None
        self.dlgNumber = ""
        self.dlgName = ""
        self.dlgNameClean = ""
        self.dlgAltNumber = ""
        self.AlbumNumNum = False
        self.Shadow1 = False
        self.Shadow2 = False
        self.RenameSeries = False
        self.PickSeries = False
        self.PickSeriesLink = ""
        self.serie_rech_prev = None
        self.Serie_Resume = ""
        # Page de la série du livre déjà lue (son résumé est dans Serie_Resume) ; résumés des
        # séries lus pendant cette exécution (adresse normalisée → résumé, « » si aucun ou
        # page illisible : une série n'est demandée qu'une fois).
        self.serie_lue = False
        self.resumes_series = {}
        self.SkipAlbum = False
        self.bError = False
        self.nRenamed = 0
        self.nIgnored = 0
        self.images = {}
        self.pages = {}
        # Pages gardées en mémoire pendant l'exécution (MemoirePages) : index par lettre,
        # résultats de recherche, dernières pages de série.
        self.memoire = MemoirePages()
        self.cache = None
        # Dernière requête par sorte (« page », « image ») : pauses des vignettes.
        self.derniere = {}
        self.couverture = None
        self.fraction = 0.0
        self.detail = ""
        # Motifs en service (charger_motifs) et message « structure changée » déjà montré
        # pendant cette exécution.
        self.motifs = None
        self.alerte_structure = False


S = _Etat()


def C(nom):
    return S.C[nom]


# ---------------------------------------------------------------------------------------
# Expressions régulières d'analyse des pages (celles de l'original, version 6.08)
# ---------------------------------------------------------------------------------------
#
# Toutes les expressions qui lisent les pages du site sont réunies ici (MOTIFS_INTEGRES :
# nom → (motif, options, gabarit)) et dans le fichier livré ``bd2/motifs.json`` (mêmes
# motifs, vérifié par les tests). Au lancement (``charger_motifs``) : motifs intégrés, puis
# ceux de ``bd2/motifs.json``, puis ceux du fichier de l'utilisateur
# ``data\bedetheque\motifs.json`` (prioritaire, jamais touché par une mise à jour) ; un
# fichier absent, illisible ou d'une version incompatible est ignoré, un motif invalide
# garde la valeur précédente (avertissement dans le journal). Chaque motif devient une
# variable du module du même nom (``SERIE_GENRE``…) : expression compilée, ou texte pour un
# gabarit (motif avec « %s », complété au moment de la recherche, voir ``gabarit``).
#
# Options : I = IGNORECASE, M = MULTILINE, D = DOTALL.

I, M, D = re.IGNORECASE, re.MULTILINE, re.DOTALL
_OPTIONS = {"I": I, "M": M, "D": D}

# Version du fichier motifs.json comprise par ce script : « MAJEUR.MINEUR » ; un autre
# MAJEUR (autre structure du fichier) est refusé, le MINEUR est augmenté à chaque
# correction des motifs.
FORMAT_MOTIFS = 1
VERSION_MOTIFS_INTEGRES = "1.0"
FICHIER_MOTIFS = os.path.join(FICHIERS, "motifs.json")

MOTIFS_INTEGRES = {
    "LAST_FIRST_NAMES": (r'(?P<name>[^,]*?), (?P<firstname>[^,]*?)$', ""),
    "SERIE_LIST_PATTERN": (r'<a\shref="%s/serie-([^<>"]*?)">.+?'
                           r'class="bdt-liste-libelle">.*?<b>(.+?)</b>.+?</a>', "ID", True),
    "SERIE_LIST_CHECK": (r'séries\strouvées.{40,80}?La\srecherche\srenvoie\splus\sde', "ID"),
    "RECHERCHE_AUCUN": (r'<h2>\s*0\s+s.ries?\s+trouv|aucun\w*\s+r.sultat', "I"),
    "SERIE_URL_PATTERN": (r'<a href="([^"]+?)">(?:(?!</a>).)+?'
                          r'<span class="bdt-liste-libelle"><b>%s</b></span>', "ID", True),
    "INFOS_ALBUMS": (r'<dl class="bdt-sheet">.+?</div>', "ID"),
    "SERIE_LANGUE": (r'<li[^<>]+?(?<="Langue de parution").+?class="bdt-sh-flag"[^<>]+?>([^<>]+?)<', "I"),
    "SERIE_GENRE": (r'class="bdt-tag bdt-sh-genre"[^<>]+?>([^<>]+?)<', "IMD"),
    "SERIE_RESUME": (r'class="bdt-sh-resume">([^<>]*?)<', "IMD"),
    "SERIE_STATUS": (r'class="bdt-sh-parution">([^<>]+?)<', "IMD"),
    "SERIE_NOTE": (r'<p\sclass="static">Note:\s<strong>\s(?P<note>[^<]*?)</strong>', "IMD"),
    "SERIE_COUNT": (r'title="Nombre de tomes de la série">(\d+)', "IMD"),
    "SERIE_COUNT_REAL": (r'class="bdt-box-albums-liste">(.+?)</ul>', "IMD"),
    "SERIE_COUNTOF": (r'class="bdt-box-albums-num"[^<>]+?>([^<>]+?)<span', "IMD"),
    "SERIE_HEADER2": (r'<h3(.+?)</p', "IMD"),
    "SERIE_QSERIE": (r'<h1>.+?<a href="[^<>]+/serie-[^\.]+\.html">([^"<>]+)</a>.*?</h1>', "IMD"),
    "SERIE_ALBUMS": (r'<li[^>]*>\s+?<a href="(?P<url>[^"]+?)" title="(?P<title>[^"]+?)">.+?'
                     r'class="bdt-box-albums-num"[^<>]+?>(?P<tome>[^<>]*?)<span class="bdt-numa">(?P<alt>'
                     r'[^<>]*?)<', "ID"),
    "SERIE_PREMIER": (r'class="bdt-edition-head">\s*<h3>\s*<a[^<>]+?href="([^"]+?)"', "ID"),
    "SERIE_RESUME_INTRO": (r'Tout sur la série.*?:\s?', ""),
    "ALBUM_EVAL": (r'ratingValue">(.*?)<', "IMD"),
    "ALBUM_MULTI_AUTHOR_NAMES": (r'">([^<>]*?)</', "IMD"),
    "ALBUM_SCENAR_MULTI_AUTHOR": (r'<dt>Sc.nario</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_STORYBOARD_MULTI_AUTHOR": (r'<dt>storyboard</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_DESSIN_MULTI_AUTHOR": (r'<dt>dessin</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_COLOR_MULTI_AUTHOR": (r'<dt>Couleurs</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_COUVERT_MULTI_AUTHOR": (r'<dt>Couverture</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_LETTRAGE_MULTI_AUTHOR": (r'<dt>Lettrage</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_INKER_MULTI_AUTHOR": (r'<dt>Encrage</dt>\s*<dd>(.+?)<dt>[^<>]+?</dt>', "IMD"),
    "ALBUM_DEPOT": (r'<dt>D.p.t L.gal</dt>\s+<dd>(?P<month>[\d|-]{0,2})/?(?P<year>[\d]{2,4})?', "IMD"),
    "ALBUM_ACHEVE": (r'<dt>Achev.*?\s:\s</dt>\s+<dd>(?P<month>[\d|-]{0,2})/?(?P<year>[\d]{2,4})?<', "IMD"),
    "ALBUM_EDITEUR": (r'<dt>.diteur</dt>\s+<dd>(.*?)</dd>', "IMD"),
    "ALBUM_COLLECTION": (r'<dt>Collection</dt><dd>(?:<a href.+?>)*([^><]+?)<', "IMD"),
    "ALBUM_TAILLE": (r'<dt>Format</dt>\s*<dd>(.*?)</dd>', "IMD"),
    "ALBUM_ISBN": (r'<dt>EAN/ISBN</dt>\s*<dd>(.*?)</dd>', "ID"),
    "ALBUM_PLANCHES": (r'<dt>Planches</dt>\s*<dd>(.*?)</dd>', "IMD"),
    "ALBUM_INFOEDITION": (r'<b>Info\s.*?dition</b>\s?(.*?)<', "IMD"),
    "ALBUM_TOME": (r'<h2 class="bdt-ah-sub">\s*([^<>]+?)<span class="bdt-numa">(.*?)</span>', "ID"),
    "ALBUM_EDITIONS": (r'<article class="bdt-edition bdt-edition--detail" id="ed-(?P<id>[^"]+)">.+?<h3>.+?'
                       r'<span class="bdt-numa">(?P<alt>[^\s<]+)*.+?</h3>.+?'
                       r'<a class="bdt-img bdt-ecov[^"]+"\shref="(?P<couv>[^"]+)".+?<dt>Titre</dt><dd><b>'
                       r'(?P<titre>[^<]+).+?<dt>Identifiant</dt>(?P<infos>.+?)</article>', "IMD"),
    "ALBUM_SERIE_ENTETE": (r'bdt-ah-top.+?<h1>.+?>([^"]+?)[<>]', "IMD"),
    "ALBUM_SERIE_ENCART": (r'<dt>S.rie</dt><dd><a[^>]+?>([^<]+?)</a>', "IMD"),
    "REVUE_LIST_PATTERN": (r'<a\shref="%s/revue-([^<>"]*?)">.+?'
                           r'class="bdt-liste-libelle">.*?<b>(.+?)</b>.+?</a>', "ID", True),
    "REVUE_LIST_EXISTS": (r'<h2>\d{1,3} revue\w?? trouvée\w??</h2>', "ID"),
    "REVUE_LIST_CHECK": (r'revues\strouvées.{40,80}?La\srecherche\srenvoie\splus\sde', "ID"),
    "REVUE_HEADER_PATTERN": (r'class="couv"(.{1,100}?couvertures"\shref="(https?.{1,150}?)">.{1,600}?'
                             r'class="titre".{1,100}?#(%s)\..+?class="autres".+?)</li>', "IMD", True),
    "REVUE_HEADER_PATTERN_ALT": (r'<a name="%s">.+?class="couv"(.{1,100}?couvertures"\shref="(https?.{1,150}?)">.+?'
                                 r'class="titre".{1,100}?#(.+?)\..+?class="autres".+?)</li>', "IMD", True),
    "REVUE_RESUME": (r'<em>Sommaire.*?</em>(.*?)</p', "IMD"),
    "REVUE_PLANCHES": (r'>Nb\sPages\s:\s??</label>(.*?)<', "IMD"),
    "REVUE_DEPOT": (r'<label>Parution\s:s??</label>(.*?)</', "IMD"),
    "REVUE_PERIOD": (r'<label>P.riodicit.\s:\s??</label>(.*?)</', "IMD"),
    "REVUE_EDITEUR": (r'<label>Editeur\s:\s?</label>(.*?)</', "IMD"),
    "REVUE_OPTIONS": (r'<option\svalue="(%s/revue-[^>]+?)">(.+?)</option>', "IMD", True),
    "REVUE_ANCRES": (r'<a name="(.+?)">.+?class="titre".{1,100}?#(.+?)\..+?', "IMD"),
    "REVUE_TITRE": (r'<h3 class="titre".+?</span>(.+?)</h3>', "IMD"),
    "IMG_SRC": (r'<img[^>]+?src="([^"]+?)"', "I"),
    "IMG_TAG": (r'<img\b[^>]*>', "I"),
    "IMG_ATTR": (r'\b(data-src|data-original|data-lazy-src|src)\s*=\s*"([^"]+)"', "I"),
    "IMG_PAS_COUV": (r'(?i)/flags/|^data:|\.svg(?:\?|$)|blank\.gif|spacer|pixel\.gif|/static\d*/', "I"),
    "IMG_CLASSE": (r'\bclass\s*=\s*"([^"]*)"', "I"),
    "IMG_CLASSE_PAS_COUV": (r'(?i)\b(?:flag|ico|icon|avatar|logo)\b', "I"),
    "LISTE_INFO": (r'class="bdt-liste-info"[^>]*>(.*?)</span>', "ID"),
    "LISTE_DRAPEAU": (r'/flags/([A-Za-z_-]+)\.(?:png|gif|jpg|svg)', "I"),
    "PAGE_OG_IMAGE": (r'<meta[^>]+property="og:image"[^>]+content="([^"]+)"', "I"),
    "PAGE_COUV": (r'<a[^>]+class="bdt-img bdt-ecov[^"]*"[^>]+href="([^"]+)"', "I"),
    "PAGE_TITRE": (r'<title>(.*?)</title>', "ID"),
    "PAGE_TITRE_FIN": (r'\s+-\s+BD, informations, cotes.*$', ""),
    "LIEN_ALBUM_PAGE": (r'href="[^"]*?-(\d+)\.html', "I"),
    "LIEN_COUV": (r'href="([^"]+?/(?:media/Couvertures|cache/thb_couv)/[^"]+)"', "I"),
    "INFO_DEPOT": (r'D.p.t\s+l.gal\s*:?\s*(?:<[^>]+>\s*)*((?:\d{1,2}|-)/\d{4}|\d{4})', "I"),
    "INFO_EDITEUR": (r'.diteur\s*:?\s*(?:<[^>]+>\s*)*([^<>]+?)\s*<', "I"),
}
# (motif, options) ou (motif, options, True) pour un gabarit → toujours trois valeurs.
MOTIFS_INTEGRES = {nom: (v[0], v[1], len(v) > 2 and bool(v[2])) for nom, v in MOTIFS_INTEGRES.items()}

# Album de référence de « Bedetheque Scraper 2 – tester le site » (et sa série) : Blacksad
# tome 1, album célèbre dont la fiche est complète et stable. Adresses relatives au site
# (``url_base`` respecté), modifiables dans motifs.json (« reference »).
REFERENCE_INTEGREE = {
    "album": "BD-Blacksad-Tome-1-Quelque-part-entre-les-ombres-15161.html",
    "serie": "serie-500-BD-Blacksad.html",
}

# Options des gabarits (compilés à chaque recherche) et motifs en service.
_OPTIONS_GABARITS = {}
_MOTIFS_ACTIFS = {}


def _options(texte):
    fl = 0
    for c in str(texte or "").upper():
        if c not in _OPTIONS:
            raise ValueError("option inconnue « %s » (I, M ou D)" % c)
        fl |= _OPTIONS[c]
    return fl


def _compiler(nom, motif, options, gabarit_=False):
    """Expression compilée (gabarit : complété par des « x » pour la vérification) ; lève
    ``re.error`` / ``ValueError`` / ``TypeError`` si le motif est invalide ou ne convient pas
    à son usage (groupes attendus par le script, nombre de « %s » d'un gabarit)."""
    ref_motif, _, ref_gab = MOTIFS_INTEGRES[nom]
    if bool(gabarit_) != bool(ref_gab):
        raise ValueError("« gabarit » doit valoir %s" % ("true" if ref_gab else "false"))
    if not isinstance(motif, str) or not motif:
        raise ValueError("motif vide")
    fl = _options(options)
    if ref_gab:
        n = ref_motif.count("%s")
        if motif.count("%s") != n:
            raise ValueError("le gabarit doit contenir %d « %%s »" % n)
        rx = re.compile(motif % (("x",) * n), fl)
        ref = re.compile(ref_motif % (("x",) * n), _options(MOTIFS_INTEGRES[nom][1]))
    else:
        rx = re.compile(motif, fl)
        ref = re.compile(ref_motif, _options(MOTIFS_INTEGRES[nom][1]))
    if rx.groups < ref.groups or not set(ref.groupindex) <= set(rx.groupindex):
        raise ValueError("groupes attendus : %d%s" % (ref.groups, "".join(" (?P<%s>…)" % g for g in ref.groupindex)))
    return rx


def _appliquer_motifs(motifs):
    """Variables du module (SERIE_GENRE…) d'après ``motifs`` (nom → (motif, options,
    gabarit)), déjà vérifiés."""
    for nom, (motif, options, gab) in motifs.items():
        if gab:
            globals()[nom] = motif
            _OPTIONS_GABARITS[nom] = _options(options)
        else:
            globals()[nom] = re.compile(motif, _options(options))
    _MOTIFS_ACTIFS.clear()
    _MOTIFS_ACTIFS.update(motifs)


def gabarit(nom, *valeurs):
    """Gabarit ``nom`` complété par ``valeurs`` (déjà échappées), compilé avec ses options."""
    return re.compile(globals()[nom] % valeurs, _OPTIONS_GABARITS[nom])


_appliquer_motifs(MOTIFS_INTEGRES)


def lire_fichier_motifs(chemin):
    """Contenu d'un fichier motifs.json : ``(données, None)`` ou ``(None, raison)`` (absent,
    illisible, pas un objet JSON, version incompatible)."""
    try:
        with open(chemin, encoding="utf-8-sig") as fic:
            data = json.load(fic)
    except FileNotFoundError:
        return None, "absent"
    except (OSError, ValueError) as e:
        return None, "illisible (%s)" % e
    if not isinstance(data, dict) or not isinstance(data.get("motifs", {}), dict):
        return None, "structure inattendue (objet avec « version » et « motifs » attendu)"
    version = str(data.get("version", ""))
    majeur = version.split(".")[0].strip()
    if not majeur.isdigit() or int(majeur) != FORMAT_MOTIFS:
        return None, "version « %s » incompatible (%d.x attendue)" % (version, FORMAT_MOTIFS)
    return data, None


def fichier_motifs_utilisateur():
    """``data\\bedetheque\\motifs.json`` à côté de ComicRust.exe (surcharge de l'utilisateur)."""
    return os.path.join(dossier_donnees(), "motifs.json")


def charger_motifs(avertir=None):
    """Motifs en service : intégrés, puis bd2/motifs.json, puis le fichier de l'utilisateur
    (prioritaire). Renvoie les informations montrées par le test du site : version, date,
    commentaire, sources, album de référence, avertissements. ``avertir(texte)`` reçoit
    chaque avertissement (journal)."""
    actifs = dict(MOTIFS_INTEGRES)
    info = {"version": VERSION_MOTIFS_INTEGRES, "date": "", "commentaire": "",
            "sources": [_t("motifs intégrés au script", "patterns built into the script")],
            "reference": dict(REFERENCE_INTEGREE), "avertissements": [], "corriges": []}

    def avertissement(texte):
        info["avertissements"].append(texte)
        if avertir:
            avertir(texte)

    fichiers = [(FICHIER_MOTIFS, "bd2/motifs.json")]
    try:
        utilisateur = fichier_motifs_utilisateur()
    except Exception:  # module comicrust sans __file__ (essais) : pas de surcharge
        utilisateur = None
    if utilisateur:
        fichiers.append((utilisateur, utilisateur))
    for i, (chemin, libelle) in enumerate(fichiers):
        data, raison = lire_fichier_motifs(chemin)
        if data is None:
            # Fichier de l'utilisateur absent : cas normal, rien à signaler.
            if not (i > 0 and raison == "absent"):
                avertissement("Motifs : %s %s, ignoré (motifs %s gardés)."
                              % (libelle, raison, "intégrés" if i == 0 else "précédents"))
            continue
        for nom, valeur in (data.get("motifs") or {}).items():
            if nom not in MOTIFS_INTEGRES:
                avertissement("Motifs : %s, motif inconnu « %s » ignoré." % (libelle, nom))
                continue
            try:
                if not isinstance(valeur, dict):
                    raise ValueError("objet {\"motif\": …, \"options\": …} attendu")
                motif, options, gab = valeur.get("motif"), valeur.get("options", ""), bool(valeur.get("gabarit"))
                _compiler(nom, motif, options, gab)
            except (re.error, ValueError, TypeError) as e:
                avertissement("Motifs : %s, motif « %s » invalide (%s) : valeur de secours gardée." % (libelle, nom, e))
                continue
            if (motif, options, gab) != actifs[nom]:
                info["corriges"].append(nom)
            actifs[nom] = (motif, options, gab)
        ref = data.get("reference")
        if isinstance(ref, dict):
            for cle in ("album", "serie"):
                if isinstance(ref.get(cle), str) and ref[cle].strip():
                    info["reference"][cle] = ref[cle].strip()
        info["version"] = str(data.get("version", ""))
        info["date"] = str(data.get("date", ""))
        info["commentaire"] = str(data.get("commentaire", ""))
        info["sources"].append(libelle)
    _appliquer_motifs(actifs)
    return info

# Langue de parution (2 premières lettres du libellé) → code ISO. L'original avait « du »
# pour le néerlandais : ComicRust n'accepte que les codes ISO, d'où « nl ».
LANGUES = {"Fr": "fr", "Al": "de", "An": "en", "It": "it", "Es": "es", "Ne": "nl", "Po": "pt", "Ja": "ja"}


# ---------------------------------------------------------------------------------------
# Traductions (BDTranslations.Config) et réglages
# ---------------------------------------------------------------------------------------

def Translate():
    """Textes T0001… de la langue choisie (LANGENFR), comme l'original."""
    chemin = os.path.join(FICHIERS, "BDTranslations.Config")
    racine = _lire_xml(chemin)
    langue = "EN" if str(C("LANGENFR")).upper() == "EN" else "FR"
    mots = []
    for i in range(1, 200):
        noeud = racine.find("T%04d/%s" % (i, langue))
        mots.append((noeud.text or "") if noeud is not None else "")
    return mots


def Trans(n):
    return S.mots[n - 1] if 0 < n <= len(S.mots) else ""


def _t(fr, en):
    """Texte ajouté par le portage (absent de BDTranslations.Config), dans la langue du
    plugin (LANGENFR), comme les textes de l'original."""
    return en if str(S.C.get("LANGENFR", "FR")).upper() == "EN" else fr


def _lire_xml(chemin):
    """Document XML de .NET : encodage déclaré parfois faux (« utf-16 » dans un fichier
    UTF-8 écrit par XmlTextWriter sur un StringWriter) : on lit le texte nous-mêmes."""
    with open(chemin, "rb") as fic:
        brut = fic.read()
    if brut.startswith(b"\xff\xfe") or brut.startswith(b"\xfe\xff"):
        texte = brut.decode("utf-16")
    else:
        texte = brut.decode("utf-8-sig", "replace")
    texte = re.sub(r"^\s*<\?xml[^>]*\?>", "", texte)
    return ET.fromstring(texte)


def _bool(v, defaut=False):
    if isinstance(v, bool):
        return v
    if v is None:
        return defaut
    if isinstance(v, (int, float)):
        return v != 0
    t = str(v).strip().lower()
    if t in ("1", "true", "vrai", "oui", "yes"):
        return True
    if t in ("0", "false", "faux", "non", "no", ""):
        return False
    return defaut


def _convertir(cle, v):
    """Valeur d'un réglage au type attendu (booléen, entier ou texte)."""
    defaut = DEFAUTS[cle]
    if cle in TEXTES:
        if v is None:
            return defaut
        if isinstance(v, float) and v.is_integer():
            v = int(v)
        return str(v)
    if cle in ENTIERS:
        try:
            return int(float(v))
        except (TypeError, ValueError):
            return defaut
    return _bool(v, defaut)


def dossier_donnees():
    """Dossier des journaux par défaut : ``data\\bedetheque`` à côté de ComicRust.exe (le
    module comicrust est dans ``data\\python``), comme ``data\\library_organizer`` :
    ComicRust reste portable et le dossier des scripts n'est pas encombré."""
    data = os.path.dirname(os.path.dirname(os.path.abspath(comicrust.__file__)))
    return os.path.join(data, "bedetheque")


def LoadSetting():
    """Réglages enregistrés (comicrust.settings()), avec les corrections de LoadSetting."""
    s = comicrust.settings()
    cfg = dict(DEFAUTS)
    for cle in DEFAUTS:
        if cle in s:
            cfg[cle] = _convertir(cle, s.get(cle))
    if cfg["CBStop"] not in ("0", "1", "2"):
        cfg["CBStop"] = "2"
    if cfg["ONESHOTFORMAT"] and cfg["CBFormat"]:
        cfg["CBFormat"] = False
    # Étiquettes faites seulement d'espaces (App.Config importé par la v0.10.1, qui gardait
    # l'indentation du fichier) : vides, comme dans l'original. Sinon les étiquettes des
    # livres auraient été effacées (texte blanc → champ vidé).
    if not str(cfg["TBTags"]).strip():
        cfg["TBTags"] = ""
    cfg["TailleVignettes"] = min(320, max(48, cfg["TailleVignettes"]))
    cfg["NbVignettesSeries"] = min(MAX_PAGES_SERIES, max(0, cfg["NbVignettesSeries"]))
    S.C = cfg
    base = cfg["url_base"] or os.environ.get("COMICRUST_BEDETHEQUE_URL") or URL_SITE
    S.base = base.strip().rstrip("/")
    dossier = (cfg["dossier_journaux"] or "").strip() or dossier_donnees()
    S.journaux = Journaux(dossier)
    try:
        S.mots = Translate()
    except (OSError, ET.ParseError) as e:
        comicrust.message("Fichier bd2/BDTranslations.Config manquant ou illisible (%s) : réinstallez le "
                          "script Bedetheque Scraper 2." % e)
        return False
    return True


def SaveSetting():
    s = comicrust.settings()
    for cle in DEFAUTS:
        s[cle] = S.C[cle]
    s.save()


def AllowUserChoice():
    """« CBStop » de l'original : False (ignorer) ou True (demander). La fermeture
    automatique de la fenêtre de choix (« 2 » dans l'original) est retirée de ComicRust
    (v0.10.3, demande de l'utilisateur) : « 2 » vaut « demander »."""
    return C("CBStop") in ("1", "2")


def lire_app_config(chemin):
    """Réglages lus dans l'App.Config de Bedetheque Scraper 2 pour ComicRack (dossier du
    script, par ex. %AppData%\\cYo\\ComicRack\\Scripts\\Bedetheque Scraper 2\\App.Config) :
    ``<configuration><CBCover>1</CBCover>…</configuration>``. Renvoie un dictionnaire des
    réglages reconnus (mêmes noms) ; corrections de LoadSetting appliquées."""
    racine = _lire_xml(chemin)
    if racine.tag != "configuration":
        raise ValueError("ce fichier n'est pas un App.Config de Bedetheque Scraper 2")
    lus = {}
    ancien_lien = False
    for noeud in racine:
        cle = noeud.tag
        if cle not in DEFAUTS or cle in AJOUTS:
            continue
        brut = "".join(noeud.itertext())
        # XmlDocument de .NET (PreserveWhitespace faux) : un contenu fait seulement
        # d'espaces et de retours à la ligne (« <TBTags>⏎  </TBTags> » écrit par l'indentation
        # d'AppSettings.Save) est lu vide ; un texte est gardé tel quel (SUBPATT « - - »).
        if not brut.strip():
            brut = ""
        texte = brut.strip() if cle not in ("SUBPATT", "ARTICLES", "TBTags") else brut
        if cle == "CBWeb" and texte == "2":  # compatibilité avec les anciennes versions
            ancien_lien = True
            continue
        if cle == "CBStop":
            if texte in ("0", "1", "2"):
                lus[cle] = texte
            continue
        lus[cle] = _convertir(cle, texte)
    if ancien_lien:
        lus["CBWeb"] = True
        lus["ShortWebLink"] = True
    if lus.get("ONESHOTFORMAT") and lus.get("CBFormat", True):
        lus["CBFormat"] = False
    if not lus:
        raise ValueError("aucun réglage de Bedetheque Scraper 2 dans ce fichier")
    return lus


# ---------------------------------------------------------------------------------------
# Journaux : rapport (BD2_Rename_Log.txt) et débogage (BD2_Debug_Log.txt)
# ---------------------------------------------------------------------------------------

class Journaux:
    def __init__(self, dossier):
        self.dossier = dossier
        self.rapport = os.path.join(dossier, "BD2_Rename_Log.txt")
        self.debug = os.path.join(dossier, "BD2_Debug_Log.txt")
        self.messages = []
        self.lignes_rapport = []

    def taille(self, chemin):
        try:
            return os.path.getsize(chemin)
        except OSError:
            return 0

    def vider(self, chemin):
        try:
            os.remove(chemin)
        except OSError:
            pass

    def ecrire(self, chemin, texte):
        try:
            os.makedirs(os.path.dirname(chemin), exist_ok=True)
            with open(chemin, "a", encoding="utf-8") as fic:
                fic.write(texte)
        except OSError as e:  # dossier en lecture seule : le journal du script suffit
            print("Journal %s non écrit : %s" % (os.path.basename(chemin), e))


def _maintenant():
    return datetime.datetime.now().strftime("%A %d %B %Y %H:%M:%S")


def log_BD(bdstr, bdstat, lTime):
    """Ligne du rapport (comme log_BD de l'original), aussi dans le journal du script."""
    cDT = _maintenant() + " > " if lTime == 1 else ""
    ligne = cDT + str(bdstr) + "   " + str(bdstat)
    S.journaux.lignes_rapport.append(ligne)
    S.journaux.ecrire(S.journaux.rapport, ligne + "\n")
    texte = (str(bdstr) + "   " + str(bdstat)).strip()
    if texte:
        comicrust.log(texte)


def debuglog(*args):
    message = " ".join(str(a) for a in args)
    if C("DBGONOFF"):
        print(message)
    S.journaux.messages.append(message)


def flush_debuglog():
    if S.journaux.messages:
        S.journaux.ecrire(S.journaux.debug, "\n\n" + _maintenant() + "\n" + "\n".join(S.journaux.messages) + "\n")
        del S.journaux.messages[:]


def debuglogOnError():
    """Trace de l'erreur en cours dans le journal de débogage ; renvoie le message."""
    S.bError = True
    cError = traceback.format_exc().strip().splitlines()[-1]
    S.journaux.ecrire(S.journaux.debug, "\n\n" + _maintenant() + "\n" + traceback.format_exc())
    comicrust.log("Erreur : " + cError, level="warning")
    return cError


def _version_motifs():
    m = S.motifs or {}
    return "%s%s" % (m.get("version", VERSION_MOTIFS_INTEGRES), " du " + m["date"] if m.get("date") else "")


def signaler_structure(sorte, url, manquants):
    """Page lue mais aucun des éléments essentiels trouvé (``sorte`` : « album », « série »,
    « recherche ») : le site a sans doute changé. Détail (adresse, éléments manquants,
    version des motifs) au journal de débogage à chaque fois ; message à l'utilisateur une
    seule fois par exécution. Rien d'autre n'est fait : seuls les champs trouvés sont
    appliqués, comme avant."""
    liste = ", ".join(manquants)
    essai = ("[" + S.dlgName + "] " + S.dlgNumber).strip() if S.dlgName else ""
    debuglog("STRUCTURE : page %s sans éléments essentiels — %s — non trouvés : %s — motifs %s%s"
             % (sorte, url, liste, _version_motifs(), " — album essayé : " + essai if essai else ""))
    comicrust.log("Bedetheque : page %s inattendue (%s non trouvés) : %s" % (sorte, liste, url), level="warning")
    if S.alerte_structure:
        return
    S.alerte_structure = True
    texte = _t("La page de Bedetheque semble avoir changé de structure (%s : %s non trouvés) : la recherche peut "
               "être incomplète. Signale-le avec l'album essayé.",
               "The Bedetheque page seems to have changed its structure (%s: %s not found): the search may be "
               "incomplete. Please report it with the album you tried.") % (sorte, liste)
    if essai:
        texte += "\n" + _t("Album essayé : ", "Album tried: ") + essai
    texte += "\n" + _t("Adresse : ", "Address: ") + url
    texte += "\n" + _t("Détails dans le journal de débogage (BD2_Debug_Log.txt) ; « Bedetheque Scraper 2 – tester le "
                       "site » vérifie chaque champ.", "Details in the debug log (BD2_Debug_Log.txt); « Bedetheque "
                       "Scraper 2 – tester le site » checks every field.")
    comicrust.message(texte)


# ---------------------------------------------------------------------------------------
# Accès au site
# ---------------------------------------------------------------------------------------

class NoContentError(Exception):
    pass


class SiteBloque(Exception):
    """Le site refuse les requêtes du script (protection anti-robot, 403 répétés)."""


# Essais d'une page refusée (403), avec de nouveaux cookies à chaque fois, avant de
# conclure que le site bloque le script.
REFUS_MAX = 3

# Python à installer sous Windows pour la commande pip proposée (cloudscraper et ses
# dépendances sont en Python pur : le module installé sert au Python de ComicRust).
PYTHON_CLOUDSCRAPER = "3.13"
URL_PYTHON = "https://www.python.org/downloads/"

# Messages déjà montrés pendant cette exécution (une seule fois chacun).
_SIGNALES = set()


def _une_fois(cle):
    """Vrai la première fois que ``cle`` est demandée pendant cette exécution."""
    if cle in _SIGNALES:
        return False
    _SIGNALES.add(cle)
    return True


# Page de protection anti-robot (Cloudflare…) à la place de la page demandée.
#
# Attention aux faux positifs (recette v0.10.6) : les pages ordinaires du site peuvent
# contenir des scripts Cloudflare (« /cdn-cgi/challenge-platform/scripts/jsd/main.js »
# ajouté par la détection des robots de Cloudflare, widget Turnstile des commentaires,
# formulaire de connexion avec « captcha »…). D'où deux niveaux :
# - réponse refusée (403, 429, 503) : n'importe quelle marque de défi suffit ;
# - réponse 200 : seulement une page de défi **complète** (titre « Just a moment... » ou
#   « Attention Required! | Cloudflare », formulaire « challenge-form », « cf_chl_opt »,
#   script de défi « /cdn-cgi/challenge-platform/h/… »), sans aucun élément de mise en page
#   du site (classes « bdt-… » des motifs, « bandeau », « liste-albums ») et courte.
# Une page du site sans les champs attendus relève de « structure changée »
# (signaler_structure), pas du blocage.

# Marques d'un défi dans une réponse refusée.
_MARQUES_DEFI_REFUS = ("cf-chl", "cf_chl", "challenge-platform", "/cdn-cgi/challenge", "challenge-form",
                       "cf-browser-verification", "cf-turnstile", "turnstile", "g-recaptcha", "h-captcha",
                       "hcaptcha", "captcha", "just a moment", "attention required", "cloudflare")
# Titres des pages de défi complètes (Cloudflare, en anglais et en français).
_TITRES_DEFI = re.compile(r"^(?:just a moment|un instant|attention required!? \| cloudflare|"
                          r"access denied \| [^|]+ used cloudflare)")
# Marques d'une page de défi complète, en dehors du titre. « challenge-platform » seulement
# pour le script du défi (« /h/… »), pas pour celui de détection (« /scripts/jsd/main.js »)
# que Cloudflare ajoute aux pages ordinaires.
_MARQUES_DEFI_COMPLET = re.compile(r"""id\s*=\s*["']challenge-form["']|cf_chl_opt|"""
                                   r"""/cdn-cgi/challenge-platform/h/|cf-browser-verification""")
# Éléments de mise en page du site (classes des motifs.json : bdt-sheet, bdt-liste-libelle,
# bdt-box-albums-liste…) : une page qui en contient est une page du site. Seulement dans
# les attributs class/id : une page de défi recopie l'adresse demandée (« serie-… »).
_MARQUES_SITE = re.compile(r"""(?:class|id)\s*=\s*["'][^"']*(?:bdt-|bandeau|liste-albums)""")
# Au-delà, une réponse 200 n'est jamais une page de défi (les pages du site sont longues).
_TAILLE_MAX_DEFI = 100000


def page_anti_robot(texte, code=200):
    """Vrai si ``texte`` (réponse de code HTTP ``code``) est une page de protection
    anti-robot (« Just a moment… », « Attention Required! | Cloudflare »…) et non une page
    du site. Voir les règles ci-dessus : les scripts Cloudflare ou le mot « captcha » d'une
    page ordinaire ne suffisent jamais."""
    if not texte:
        return False
    bas = texte[:200000].lower()
    if code in (403, 429, 503):
        return any(m in bas for m in _MARQUES_DEFI_REFUS)
    if len(texte) > _TAILLE_MAX_DEFI or _MARQUES_SITE.search(bas):
        return False
    t = re.search(r"<title[^>]*>(.*?)</title>", bas, re.S)
    titre = re.sub(r"\s+", " ", html.unescape(t.group(1))).strip() if t else ""
    return bool(_TITRES_DEFI.search(titre) or _MARQUES_DEFI_COMPLET.search(bas))


def _corps_erreur(e):
    """Texte de la réponse d'une erreur HTTP (page anti-robot servie en 403/503)."""
    try:
        if isinstance(e, urllib.error.HTTPError):
            return e.read(200000).decode("utf-8", "replace")
        rep = getattr(e, "response", None)
        return getattr(rep, "text", "") or ""
    except Exception:
        return ""


def sous_docker():
    """Version Docker de ComicRust ?"""
    return bool(os.environ.get("COMICRUST_SCRIPTS_LIB"))


def dossier_lib():
    """``scripts\\lib`` de ComicRust (ajouté à ``sys.path`` des scripts) : le module
    comicrust est dans ``<ComicRust>\\data\\python``. La version Docker donne ce dossier dans
    ``COMICRUST_SCRIPTS_LIB``."""
    if sous_docker():
        return os.environ["COMICRUST_SCRIPTS_LIB"]
    data = os.path.dirname(os.path.dirname(os.path.abspath(comicrust.__file__)))
    return os.path.join(os.path.dirname(data), "scripts", "lib")


def commande_cloudscraper():
    """Commande d'installation de cloudscraper (et de ses dépendances) dans scripts\\lib."""
    if sous_docker():
        return ('docker run --rm --user "PUID:PGID" -e HOME=/tmp -v "DOSSIER_SCRIPTS/lib:/lib-scripts" '
                "python:%s-slim pip install --target /lib-scripts cloudscraper" % PYTHON_CLOUDSCRAPER)
    return 'py -%s -m pip install cloudscraper --target "%s"' % (PYTHON_CLOUDSCRAPER, dossier_lib())


def _cloudscraper_installe():
    try:
        import importlib.util
        return importlib.util.find_spec("cloudscraper") is not None
    except Exception:
        return False


def signaler_blocage(avec_cloudscraper, detail):
    """Le site bloque le script : explication **une fois** par exécution (journal, et
    fenêtre si le script a une interface). Sans cloudscraper : proposition de l'installer
    (bouton pour copier la commande, bouton pour la page de téléchargement de Python)."""
    if not _une_fois("blocage"):
        return
    debuglog("Site bloqué : " + detail)
    if avec_cloudscraper:
        texte = _t("Le site Bédéthèque refuse les requêtes du script (%s), même avec cloudscraper. "
                   "Le site limite ou bloque les accès automatiques : réessayez plus tard (dans quelques "
                   "minutes ou quelques heures), avec moins de livres à la fois." % detail,
                   "The Bédéthèque site refuses the script's requests (%s), even with cloudscraper. "
                   "The site limits or blocks automated access: try again later (in a few minutes or "
                   "hours), with fewer books at a time." % detail)
        comicrust.log(texte, level="warning")
        comicrust.message(texte)
        return
    commande = commande_cloudscraper()
    if _cloudscraper_installe():
        etapes = _t("Le module cloudscraper est installé : cochez l'option « cloudscraper » dans "
                    "« Configurer BD2 », puis relancez.",
                    "The cloudscraper module is installed: tick the “cloudscraper” option in "
                    "“Configure BD2”, then run again.")
    elif sous_docker():
        etapes = _t("1. Sur le serveur Docker, exécutez, en remplaçant PUID, PGID et DOSSIER_SCRIPTS par les valeurs "
                    "de votre fichier .env :\n    %s\n"
                    "2. Cochez l'option « cloudscraper » dans « Configurer BD2 », puis relancez." % commande,
                    "1. On the Docker server, run this, replacing PUID, PGID and DOSSIER_SCRIPTS with the values "
                    "of your .env file:\n    %s\n"
                    "2. Tick the “cloudscraper” option in “Configure BD2”, then run again." % commande)
    else:
        etapes = _t("1. Installez Python %s pour Windows (python.org, « Windows installer (64-bit) »).\n"
                    "2. Dans une invite de commandes, exécutez :\n    %s\n"
                    "3. Cochez l'option « cloudscraper » dans « Configurer BD2 », puis relancez."
                    % (PYTHON_CLOUDSCRAPER, commande),
                    "1. Install Python %s for Windows (python.org, “Windows installer (64-bit)”).\n"
                    "2. In a command prompt, run:\n    %s\n"
                    "3. Tick the “cloudscraper” option in “Configure BD2”, then run again."
                    % (PYTHON_CLOUDSCRAPER, commande))
    texte = _t("Le site Bédéthèque bloque les requêtes du script (%s : protection anti-robot ou refus "
               "répétés). Le module « cloudscraper » permet souvent de passer cette protection."
               % detail,
               "The Bédéthèque site blocks the script's requests (%s: anti-bot protection or repeated "
               "refusals). The “cloudscraper” module can often get past this protection." % detail)
    comicrust.log(texte + "\n" + etapes, level="warning")
    copier = _t("Copier la commande", "Copy the command")
    ouvrir = _t("Télécharger Python…", "Download Python…")
    fermer = _t("Fermer", "Close")
    note = None
    for _ in range(20):  # garde-fou : chaque bouton ferme puis rouvre la fenêtre
        controles = [ui.label(texte), ui.separator(), ui.label(etapes)]
        if note:
            controles.append(ui.label(note, style="weak"))
        boutons = (copier, fermer) if sous_docker() else (copier, ouvrir, fermer)
        rep = comicrust.form(_t("Site bloqué — cloudscraper", "Site blocked — cloudscraper"), controles,
                             buttons=boutons, cancel=fermer, width=620)
        if rep is None or rep[0] == fermer:
            return
        if rep[0] == copier:
            ok = comicrust.clipboard_set(commande)
            note = _t("Commande copiée dans le presse-papiers.", "Command copied to the clipboard.") if ok \
                else _t("Copie impossible : sélectionnez la commande ci-dessus.", "Copy failed: select the command above.")
        elif rep[0] == ouvrir:
            ok = comicrust.open_url(URL_PYTHON)
            note = None if ok else _t("Ouvrez %s dans votre navigateur." % URL_PYTHON,
                                      "Open %s in your browser." % URL_PYTHON)


class Web:
    """Requêtes vers bedetheque.com : un seul « opener » avec ses cookies (le jeton
    csrf_cookie_bel est renouvelé si le site répond 403), mêmes en-têtes que
    BedethequeFetcher.py. Option « cloudscraper » : module ``cloudscraper`` à installer
    dans ``scripts\\lib`` (avec ses dépendances), comme le mode « --cloudscraper » du
    fetcher de l'original.

    Blocage : une page anti-robot (« Just a moment… », captcha…) ou ``REFUS_MAX`` refus
    (403) de suite pour une page malgré le renouvellement des cookies → :class:`SiteBloque`, expliqué une
    fois par exécution (:func:`signaler_blocage`) ; les pages suivantes ne sont plus
    demandées pendant cette exécution."""

    def __init__(self, base, cloudscraper):
        self.base = base
        self.accueil = False
        self.scraper = None
        self.bloque = None
        if cloudscraper:
            try:
                import cloudscraper as cs  # noqa: facultatif
                self.scraper = cs.create_scraper(browser={"browser": "chrome", "platform": "windows",
                                                          "desktop": True})
                self.scraper.headers.update({"Accept-Language": "fr-FR,fr;q=0.9,en;q=0.8"})
            except Exception as e:  # module absent : requêtes ordinaires
                if _une_fois("cloudscraper indisponible"):
                    comicrust.log("cloudscraper indisponible (%s) : requêtes ordinaires. Pour l'installer : %s "
                                  "(voir scripts.md)." % (e, commande_cloudscraper()), level="warning")
        self._nouvel_opener()

    def _bloquer(self, detail):
        """Le site bloque : plus de requêtes de pages pendant cette exécution."""
        self.bloque = detail
        signaler_blocage(self.scraper is not None, detail)
        raise SiteBloque(detail)

    def _refus(self, code, corps, essai):
        """Réponse refusée (403, 429, 503) au ``essai``-ième essai : blocage si c'est une
        page anti-robot ou le dernier essai d'un refus 403 ; sinon on réessaie (403) ou
        l'erreur suit son cours."""
        if page_anti_robot(corps, code):
            self._bloquer(_t("page anti-robot, HTTP %s" % code, "anti-bot page, HTTP %s" % code))
        if code == 403 and essai >= REFUS_MAX:
            self._bloquer(_t("%d refus HTTP 403 de suite malgré de nouveaux cookies" % essai,
                             "%d HTTP 403 refusals in a row despite new cookies" % essai))

    def _nouvel_opener(self):
        self.jar = http.cookiejar.CookieJar()
        self.opener = urllib.request.build_opener(
            urllib.request.HTTPCookieProcessor(self.jar),
            urllib.request.HTTPSHandler(context=ssl.create_default_context()))
        self.opener.addheaders = list(EN_TETES) + [("Referer", self.base + "/")]

    def _lire(self, url, referer=None):
        req = urllib.request.Request(url)
        if referer:
            req.add_header("Referer", referer)
        with self.opener.open(req, timeout=DELAI_RESEAU) as rep:
            charset = rep.headers.get_content_charset() or "utf-8"
            return rep.read().decode(charset, "replace")

    def page(self, url):
        """Texte HTML de ``url`` (exception en cas d'erreur ; :class:`SiteBloque` si le
        site bloque le script)."""
        if self.bloque:
            raise SiteBloque(self.bloque)
        texte = self._page(url)
        if page_anti_robot(texte):
            self._bloquer(_t("page anti-robot", "anti-bot page"))
        if not texte:
            raise NoContentError("aucun contenu")
        return texte

    def _page(self, url):
        recherche = "/search/tout" in url.lower()
        if self.scraper is not None:
            if recherche:
                self.scraper.get(self.base + "/", timeout=DELAI_RESEAU)
            for essai in range(1, REFUS_MAX + 1):
                r = self.scraper.get(url, headers={"Referer": self.base + "/"} if recherche else None,
                                     timeout=DELAI_RESEAU)
                if r.status_code not in (403, 429, 503):
                    break
                self._refus(r.status_code, r.text, essai)
                if r.status_code != 403:
                    break
            r.raise_for_status()
            return r.text
        referer = None
        if recherche and not self.accueil:
            # Comme le mode cloudscraper de l'original : page d'accueil d'abord (cookies).
            self.accueil = True
            try:
                self._lire(self.base + "/")
            except Exception as e:
                debuglog("Page d'accueil : " + str(e))
            referer = self.base + "/"
        for essai in range(1, REFUS_MAX + 1):
            try:
                return self._lire(url, referer)
            except urllib.error.HTTPError as e:
                if e.code not in (403, 429, 503):
                    raise
                self._refus(e.code, _corps_erreur(e), essai)
                if e.code != 403:
                    raise
            # Jeton refusé : nouveaux cookies et un nouvel essai.
            debuglog("403 sur %s : renouvellement des cookies (essai %d)" % (url, essai))
            self._nouvel_opener()
        raise SiteBloque("403")  # inatteignable : _refus bloque au dernier essai

    def octets(self, url, referer=None):
        """Image : en-têtes d'un navigateur qui affiche une image de la page (Referer du
        site : le serveur d'images peut refuser les images demandées hors du site)."""
        entetes = {"Accept": ACCEPT_IMAGES, "Referer": referer or self.base + "/", "Sec-Fetch-Dest": "image"}
        if self.scraper is not None:
            r = self.scraper.get(url, headers=entetes, timeout=DELAI_RESEAU)
            r.raise_for_status()
            return r.content[:MAX_IMAGE + 1]
        req = urllib.request.Request(url_fix(url), headers=entetes)
        with self.opener.open(req, timeout=DELAI_RESEAU) as rep:
            return rep.read(MAX_IMAGE + 1)


def url_fix(s):
    scheme, netloc, path, qs, anchor = urllib.parse.urlsplit(s)
    path = urllib.parse.quote(path, "%/:=&~#+$!,?;'@()*[]")
    # « % » gardé : la requête de recherche est déjà encodée (quote), elle ne doit pas
    # l'être deux fois (« %26 » → « %2526 »).
    qs = urllib.parse.quote_plus(qs, ":&=%")
    return urllib.parse.urlunsplit((scheme, netloc, path, qs, anchor))


def _sur_le_site(url):
    return url.lower().startswith(S.base.lower() + "/")


def _hote_site():
    return re.sub(r"^https?://", "", S.base, flags=re.I)


def _relatif(url):
    """Lien sans adresse du site : « www.bedetheque.com/BD--12.html » (liens Web
    raccourcis) → « BD--12.html » ; avec ou sans « http(s):// »."""
    u = url.strip()
    sans_schema = re.sub(r"(?i)^https?://", "", u)
    for prefixe in (_hote_site() + "/", "www.bedetheque.com/", "bedetheque.com/"):
        if sans_schema.lower().startswith(prefixe.lower()):
            return sans_schema[len(prefixe):]
    return u


def GetFullURL(url):
    if url:
        if S.base.lower() + "/" in url.lower():
            return url
        return S.base + "/" + _relatif(url).lstrip("/")
    return ""


def _read_url(url, bSingle, silencieux=False, garder=False):
    """Page du site (``url`` complète ou relative) ; '' en cas d'erreur (message affiché,
    comme l'original ; seulement noté au journal de débogage si ``silencieux``).

    ``garder`` : page gardée pour la prochaine demande de la même adresse (pages des séries
    lues pour leur couverture : la page de la série choisie n'est pas redemandée)."""
    page = ""
    if stop():
        debuglog("Cancelled from _read_url Start")
        return page
    if not bSingle and _sur_le_site(url):
        bSingle = True
    if bSingle:
        target_url = url_fix(url)
    else:
        target_url = url_fix(S.base + "/" + _relatif(url).lstrip("/"))
    if target_url in S.pages:
        debuglog("Page déjà lue : " + target_url)
        return S.pages[target_url] if garder else S.pages.pop(target_url)
    memorisee = S.memoire.lire(target_url)
    if memorisee is not None:
        debuglog("Page déjà lue pendant cette exécution : " + target_url)
        return memorisee
    debuglog("Final fetcher URL: " + target_url)
    try:
        page = S.web.page(target_url)
        if stop():
            debuglog("Cancelled from _read_url End")
            return ""
        S.memoire.garder(target_url, page)
        if garder:
            S.pages[target_url] = page
    except NoContentError as nce:
        debuglog("No content returned for URL: " + target_url + ": " + str(nce))
    except SiteBloque as e:
        # Déjà expliqué une fois (signaler_blocage) : seulement noté pour ce livre.
        debuglog("%s : site bloqué (%s)" % (target_url, e))
        log_BD("   [" + str(S.dlgName) + "] " + str(S.dlgNumber) + " -> ",
               _t("site bloqué (%s)" % e, "site blocked (%s)" % e), 1)
    except Exception as e:
        if silencieux:
            debuglog("%s : %s" % (target_url, _texte_erreur(e)))
            return ""
        debuglog(Trans(60))
        debuglog(Trans(61), e)
        cError = debuglogOnError()
        log_BD("   [" + str(S.dlgName) + "] " + str(S.dlgNumber) + " Alt.No " + str(S.dlgAltNumber) + " -> ",
               cError, 1)
        texte = Trans(97) + "\n" + Trans(98) + "%s\n%s" % (target_url, _texte_erreur(e))
        # Une seule fenêtre bloquante par exécution (réseau coupé : sinon deux ou trois par
        # livre) ; les erreurs suivantes vont au journal.
        if _une_fois("erreur de lecture"):
            comicrust.message(texte + "\n\n" + _t("Les erreurs suivantes de cette exécution sont seulement notées au "
                                                  "journal.", "Further errors in this run are only written to the log."))
        else:
            comicrust.log(texte.replace("\n", " "), level="warning")
    return page


def _texte_erreur(e):
    if isinstance(e, urllib.error.HTTPError):
        return "HTTP %d %s" % (e.code, e.reason)
    return "%s: %s" % (type(e).__name__, e)


def _url_image(url):
    """Adresse complète d'une image trouvée dans une page : entités HTML décodées, adresse
    sans schéma (« //www.bedetheque.com/… » : celui du site), relative (« /media/… »,
    « media/… ») ; None pour une image intégrée (« data: ») ou vide."""
    u = checkWebChar(url).strip()
    if not u or u.lower().startswith("data:"):
        return None
    if u.startswith("//"):
        hote, _, chemin = u[2:].partition("/")
        if hote.lower() in ("www.bedetheque.com", "bedetheque.com"):
            return S.base + "/" + chemin
        return S.base.split(":", 1)[0] + ":" + u
    if re.match(r"(?i)^https?://", u):
        return u
    return GetFullURL(u)


# Signatures des formats d'image lisibles par ComicRust (une page d'erreur HTML servie à
# la place d'une image n'est ni montrée ni gardée en cache).
def _est_image(d):
    return bool(d) and (d[:3] == b"\xff\xd8\xff" or d[:8] == b"\x89PNG\r\n\x1a\n" or d[:4] == b"GIF8"
                        or (d[:4] == b"RIFF" and d[8:12] == b"WEBP") or d[:2] == b"BM")


def _attendre(sorte, pause):
    """Pause avant une requête de vignette : au moins ``pause`` secondes depuis la
    précédente de la même sorte (pages, images) ; l'arrêt du script est guetté."""
    fin = S.derniere.get(sorte, 0.0) + pause
    while time.monotonic() < fin and not stop():
        time.sleep(min(0.05, max(0.0, fin - time.monotonic())))
    S.derniere[sorte] = time.monotonic()


class CacheDisque:
    """Cache des vignettes des fenêtres de choix, dans ``data\\bedetheque\\cache\\`` à côté
    de ComicRust.exe (jamais dans ``dossier_journaux`` : un dossier de journaux sur un
    partage ne reçoit pas des centaines d'images) : images téléchargées (``<empreinte
    SHA-1 de l'adresse>.img``), adresse de la couverture de chaque page de série ou d'album
    déjà lue et images absentes du site (404) (``couvertures.json``). Une série déjà
    proposée n'est donc plus relue, une image absente plus redemandée. Borné :
    MAX_CACHE_FICHIERS images et MAX_CACHE_OCTETS au plus, **jamais dépassés** (avant
    d'écrire une image, les moins récemment utilisées partent pour lui faire la place).
    Toute erreur disque est ignorée (cache vide)."""

    def __init__(self, dossier):
        self.dossier = dossier
        self.index_chemin = os.path.join(dossier, "couvertures.json")
        self.index = None
        self.modifie = False
        # (nombre de fichiers, octets) du dossier, tenu à jour après une purge.
        self.etat = None

    def _chemin(self, url):
        return os.path.join(self.dossier, hashlib.sha1(url.encode("utf-8")).hexdigest() + ".img")

    def image(self, url):
        chemin = self._chemin(url)
        try:
            with open(chemin, "rb") as f:
                d = f.read(MAX_IMAGE + 1)
            os.utime(chemin, None)  # utilisée : gardée plus longtemps
            return d if _est_image(d) and len(d) <= MAX_IMAGE else None
        except OSError:
            return None

    def garder_image(self, url, donnees):
        """Garde une image, après avoir fait la place (bornes jamais dépassées) ; rien si la
        place n'a pas pu être faite."""
        taille = len(donnees)
        if taille > MAX_CACHE_OCTETS:
            return
        if self.etat is None:
            self.purger()
        nb, octets = self.etat or (0, 0)
        if nb + 1 > MAX_CACHE_FICHIERS or octets + taille > MAX_CACHE_OCTETS:
            self.purger(place=taille)
            nb, octets = self.etat or (0, 0)
            if nb + 1 > MAX_CACHE_FICHIERS or octets + taille > MAX_CACHE_OCTETS:
                debuglog("Cache : plein (fichiers non supprimables), image non gardée")
                return
        try:
            os.makedirs(self.dossier, exist_ok=True)
            chemin = self._chemin(url)
            ancien = os.path.getsize(chemin) if os.path.exists(chemin) else None
            tmp = chemin + ".tmp"
            with open(tmp, "wb") as f:
                f.write(donnees)
            os.replace(tmp, chemin)
            if ancien is None:
                self.etat = (nb + 1, octets + taille)
            else:
                self.etat = (nb, octets - ancien + taille)
        except OSError as e:
            self.etat = None  # recompté à la prochaine écriture
            debuglog("Cache : %s" % e)

    def _index(self):
        if self.index is None:
            try:
                with open(self.index_chemin, encoding="utf-8") as f:
                    self.index = dict(json.load(f))
            except (OSError, ValueError, TypeError):
                self.index = {}
        return self.index

    def couverture(self, page):
        """``(connue, adresse ou None)`` de la couverture d'une page déjà lue."""
        e = self._index().get(page)
        if not isinstance(e, list) or len(e) != 2:
            return False, None
        img, quand = e
        jours = COUV_JOURS if img else COUV_ABSENTE_JOURS
        if not isinstance(quand, (int, float)) or time.time() - quand > jours * 86400:
            return False, None
        return True, img or None

    def absente(self, url):
        """Image ``url`` absente du site (404) il y a moins de COUV_ABSENTE_JOURS jours ?"""
        e = self._index().get("absente:" + url)
        return (isinstance(e, list) and len(e) == 2 and isinstance(e[1], (int, float))
                and time.time() - e[1] <= COUV_ABSENTE_JOURS * 86400)

    def garder_absence(self, url):
        self.garder_couverture("absente:" + url, None)
        self.enregistrer()

    def garder_couverture(self, page, img):
        idx = self._index()
        idx[page] = [img or "", int(time.time())]
        if len(idx) > MAX_CACHE_COUVERTURES:
            for k, _ in sorted(idx.items(), key=lambda kv: kv[1][1] if isinstance(kv[1], list) else 0)[
                    :len(idx) - MAX_CACHE_COUVERTURES]:
                del idx[k]
        self.modifie = True

    def enregistrer(self):
        if not self.modifie:
            return
        try:
            os.makedirs(self.dossier, exist_ok=True)
            tmp = self.index_chemin + ".tmp"
            with open(tmp, "w", encoding="utf-8") as f:
                json.dump(self.index, f, ensure_ascii=False)
            os.replace(tmp, self.index_chemin)
            self.modifie = False
        except OSError as e:
            debuglog("Cache : %s" % e)

    def purger(self, place=0):
        """Supprime les images les moins récemment utilisées au-delà des bornes ; avec
        ``place`` (taille d'une image à écrire), assez pour qu'elle tienne sans les dépasser.
        Tient ``etat`` à jour (fichiers non supprimables comptés)."""
        try:
            fichiers = []
            for n in os.listdir(self.dossier):
                if n.endswith(".img") or n.endswith(".tmp"):
                    c = os.path.join(self.dossier, n)
                    st = os.stat(c)
                    fichiers.append((st.st_mtime, st.st_size, c))
        except OSError:
            self.etat = (0, 0) if not os.path.isdir(self.dossier) else None
            return
        fichiers.sort()
        total = sum(f[1] for f in fichiers)
        nb = len(fichiers)
        max_nb = MAX_CACHE_FICHIERS - (1 if place else 0)
        max_octets = MAX_CACHE_OCTETS - place
        for _, taille, c in fichiers:
            if nb <= max_nb and total <= max_octets:
                break
            try:
                os.remove(c)
                nb -= 1
                total -= taille
            except OSError:
                pass
        self.etat = (nb, total)


def image(url, referer=None):
    """Octets d'une image (couverture) : mémoire, cache disque, sinon le site (pause
    PAUSE_IMAGE entre deux téléchargements) ; ``None`` en cas d'erreur, si trop grosse ou
    si ce n'est pas une image."""
    url = _url_image(url) if url else None
    if not url:
        return None
    if url in S.images:
        return S.images[url]
    if len(S.images) > 200:  # mémoire bornée sur une longue sélection
        S.images.clear()
    donnees = S.cache.image(url) if S.cache else None
    if donnees is None and S.cache and S.cache.absente(url):
        S.images[url] = None  # absente du site il y a peu : pas redemandée
        return None
    if donnees is None:
        _attendre("image", PAUSE_IMAGE)
        try:
            donnees = S.web.octets(url, referer)
            if not donnees or len(donnees) > MAX_IMAGE:
                debuglog("Image %s : trop grosse ou vide" % url)
                donnees = None
            elif not _est_image(donnees):
                debuglog("Image %s : pas une image lisible (JPEG, PNG, WebP, GIF, BMP)" % url)
                donnees = None
            elif S.cache:
                S.cache.garder_image(url, donnees)
        except Exception as e:
            debuglog("Image %s : %s" % (url, _texte_erreur(e)))
            if S.cache and _code_http(e) in (404, 410):
                S.cache.garder_absence(url)  # erreurs passagères : jamais gardées
    S.images[url] = donnees
    return donnees


def _code_http(e):
    """Code HTTP d'une erreur (urllib ou cloudscraper/requests), sinon None."""
    if isinstance(e, urllib.error.HTTPError):
        return e.code
    rep = getattr(e, "response", None)
    return getattr(rep, "status_code", None)


def _grande(url):
    """Couverture en grand d'une vignette du site (``/cache/thb_couv/Couv_1.jpg`` →
    ``/media/Couvertures/Couv_1.jpg``, l'adresse que donnent les pages d'album) ; None si
    l'adresse n'est pas une vignette."""
    if url and re.search(r"(?i)/cache/thb_couv/", url):
        return re.sub(r"(?i)/cache/thb_couv/", "/media/Couvertures/", url)
    return None


def _petite(url):
    """Miniature du site d'une couverture (``/media/Couvertures/Couv_1.jpg`` →
    ``/cache/thb_couv/Couv_1.jpg``, celles des listes d'albums du site : quelques Ko au
    lieu de quelques centaines) ; None si l'adresse n'est pas une couverture du site."""
    if url and re.search(r"(?i)/media/Couvertures/", url):
        return re.sub(r"(?i)/media/Couvertures/", "/cache/thb_couv/", url)
    return None


def _vignette(url):
    """Image d'une ligne de fenêtre de choix, **petite** pour ménager le site : la
    miniature du site (``cache/thb_couv``) d'abord, la couverture en grand
    (``media/Couvertures``) seulement si la miniature manque — deux requêtes au plus.
    Adresse qui n'est ni l'une ni l'autre (autre serveur) : elle seule."""
    if not url or stop():
        return None
    petite = _petite(url) or (url if _grande(url) else None)
    grande = _grande(url) or (url if _petite(url) else None)
    essais = [u for u in (petite, grande) if u] or [url]
    for u in essais:
        img = image(u)
        if img is not None or stop():
            return img
    return None


def _couverture_page(url, sorte):
    """Couverture d'une série (``sorte`` = SERIE) ou d'un album (ALBUM) d'après sa page :
    cache disque, sinon la page est lue (pause PAUSE_PAGE_SERIE entre deux pages, erreurs
    seulement notées au journal de débogage ; page gardée pour la suite si elle est
    choisie)."""
    if stop():
        return None
    connue, img = S.cache.couverture(url) if S.cache else (False, None)
    if not connue:
        if len(S.pages) > 3 * MAX_PAGES_SERIES:  # mémoire bornée sur une longue sélection
            S.pages.clear()
        _attendre("page", PAUSE_PAGE_SERIE)
        if stop():
            return None
        page = _read_url(url, True, silencieux=True, garder=True)
        if not page:
            return None  # erreur (peut-être passagère) : rien en cache
        img = _couverture_page_serie(page) if sorte == SERIE else _couverture_page_album(page)
        img = _url_image(img) if img else None
        if S.cache:
            S.cache.garder_couverture(url, img)
            S.cache.enregistrer()
    return _vignette(img) if img else None


def _images_choix(liste, formType):
    """Images d'une fenêtre de choix pour ``comicrust.choose`` : fonctions appelées pendant
    que la fenêtre est ouverte (elle s'ouvre tout de suite, les couvertures arrivent une à
    une, celle de la ligne survolée d'abord). Séries : page des NbVignettesSeries premières
    séries d'office, des autres au survol (revues : aucune). Albums : couverture trouvée
    dans la page de la série, sinon page de l'album au survol. Éditions : couverture de la
    page de l'album. None si aucune image possible."""
    images, auto_pages, auto_images = [], 0, 0
    for x in liste:
        img = x[3] if len(x) > 3 else None
        f = None
        if img:
            f = (lambda u=img: _vignette(u))
            auto_images += 1
            if auto_images > MAX_VIGNETTES:
                f = comicrust.on_demand(f)
        elif formType == SERIE and C("VignettesSeries") and x[0].lower().startswith("serie-"):
            url = GetFullURL(x[0]).lower().replace(".html", "__10000.html")
            f = (lambda u=url: _couverture_page(u, SERIE))
            auto_pages += 1
            if auto_pages > C("NbVignettesSeries"):
                f = comicrust.on_demand(f)
        elif formType == ALBUM and x[0] and ".html" in x[0].lower():
            f = comicrust.on_demand(lambda u=GetFullURL(x[0]).split("#")[0]: _couverture_page(u, ALBUM))
        images.append(f)
    return images if any(images) else None


def stop():
    return comicrust.cancelled()


# ---------------------------------------------------------------------------------------
# Outils de texte (portés de l'original)
# ---------------------------------------------------------------------------------------

_NOMBRE = re.compile(r"^\s*[-+]?(\d+\.?\d*|\.\d+)([eE][-+]?\d+)?\s*$")


def isnumeric(nNum):
    """Nombre fini (« 1e999 », trop grand pour un nombre réel, n'en est pas un)."""
    t = str(nNum or "")
    return bool(_NOMBRE.match(t)) and math.isfinite(float(t))


def isPositiveInt(value):
    try:
        return int(value) >= 0
    except (TypeError, ValueError):
        return False


def checkWebChar(strIn):
    strIn = str(strIn or "")
    strIn = strIn.replace("&lt;", "<").replace("&gt;", ">").replace("&amp;", "&").replace("&nbsp;", " ")
    strIn = strIn.replace("<br />", "").replace("&quot;", '"').replace("\x92", "'").replace("&#039;", "'")
    return html.unescape(strIn)


def checkRegExp(strIn):
    """Nom de série → motif : parenthèses remplacées par « . » (« (Les) »), & et " sous leur
    forme HTML, comme l'original ; les autres caractères spéciaux sont échappés (l'original
    plantait sur « ? » ou « + »)."""
    out = []
    for ch in strIn:
        if ch in "()":
            out.append(".")
        elif ch == "&":
            out.append("&amp;")
        elif ch == '"':
            out.append("&quot;")
        else:
            out.append(re.escape(ch))
    return "".join(out)


def strip_tags(texte):
    return re.sub(r"<[^<>]+?>", "", texte or "")


def remove_accents(raw_text):
    raw_text = re.sub("[àáâãäåÀÁÂÄÅÃ]", "a", raw_text)
    raw_text = re.sub("[èéêëÉÈÊË]", "e", raw_text)
    raw_text = re.sub("[çÇ]", "c", raw_text)
    raw_text = re.sub("[ìíîïÍÌÎÏ]", "i", raw_text)
    raw_text = re.sub("[òóôõöÓÒÔÖÕ]", "o", raw_text)
    raw_text = re.sub("[ùúûüÚÙÛÜ]", "u", raw_text)
    raw_text = re.sub("[œŒ]", "oe", raw_text)
    return raw_text


def if_else(condition, trueVal, falseVal):
    return trueVal if condition else falseVal


def _articles():
    # Articles saisis par l'utilisateur : échappés (« L(' » ne casse plus l'expression).
    return "|".join(re.escape(a) for a in str(C("ARTICLES")).split(",") if a != "") or "(?!)"


def sans_rang(s):
    """Retire un rang placé devant le nom de la série (« 088 - Silver Surfer » ou « 0088 - Silver
    Surfer » → « Silver Surfer »). Sans cela, la recherche coupait le nom au premier « - » et cherchait « 088 »."""
    return re.sub(r"^\s*#?(?:0\d+|\d{1,3})\s*[-–.]\s+(?=[^\d\s])", "", str(s or ""))


def cleanARTICLES(s):
    ns = re.search(r"^(" + _articles() + r")\s*(?<=['\s])((?=[^/\r\n\(:\,!]*(?:\s[-–]\s))[^-–\r\n]*|.[^/\r\n\(:\,!]*)",
                   s, re.IGNORECASE)
    if ns:
        s = ns.group(2).strip()
    ns2 = re.search(r"^[#]*(.(?=[^/\r\n\(:\,!]*(?:\s[-–]\s))[^-–\r\n]*|.[^/\r\n\(:\,!]*)", s, re.IGNORECASE)
    if ns2:
        s = ns2.group(1).strip()
    return s


def formatARTICLES(s):
    # L'original passait re.IGNORECASE en 4e argument de re.sub, c'est-à-dire comme nombre
    # maximal de remplacements (2) : la recherche des articles respecte donc la casse.
    ns = re.sub(r"^(" + _articles() + r")\s*(?<=['\s])((?=[^(]*(?:\s[-–:]\s))[^-–:\r\n]*|[^\(/\r\n]*)"
                r"(?![-–:/\(])\s*([^\r\n]*)", r"\2 (\1) \3", s, count=int(re.IGNORECASE))
    if ns:
        s = Capitalize(ns.strip())
    return s


def titlize(s, formatArticles=False):
    s = str(s or "")
    if formatArticles and C("FORMATARTICLES"):
        s = formatARTICLES(s)
    if C("TITLEIT"):
        NewString = ""
        Ucase = False
        for i in range(len(s.strip())):
            if Ucase or i == 0:
                NewString += s[i:i + 1].upper()
            else:
                NewString += s[i:i + 1]
            Ucase = not (s[i:i + 1]).isalnum() and s[i:i + 2].lower() != "'s"
        return NewString
    return s


def Capitalize(s):
    return s[0:1].upper() + s[1:]


def parseName(extractedName):
    name = extractedName.strip()
    if not C("AcceptGenericArtists") and re.match(r"&lt;", extractedName):
        return ""
    nameRegex = LAST_FIRST_NAMES.search(extractedName)
    if nameRegex:
        name = nameRegex.group("firstname") + " " + nameRegex.group("name")
    return checkWebChar(name).strip()


def getGenericBookArtists(patterns, book_info, label):
    """Artistes (scénario, dessin…) : noms des liens de la case ``<dd>`` du libellé."""
    result = ""
    artist_list = []
    for pattern in patterns:
        nameRegex = pattern.search(book_info, 0)
        if nameRegex:
            if "&lt;Indéterminé&gt;" in nameRegex.group(1):
                if C("AcceptGenericArtists"):
                    thisArtist = "<Indéterminé>"
                    if thisArtist not in artist_list:
                        artist_list.append(thisArtist)
            else:
                for artist_multi in ALBUM_MULTI_AUTHOR_NAMES.finditer(nameRegex.group(1)):
                    thisArtist = parseName(artist_multi.group(1).strip())
                    if thisArtist and thisArtist not in artist_list:
                        artist_list.append(thisArtist)
            result = ", ".join(artist_list)
    debuglog(label + ":", result)
    return result


# ---------------------------------------------------------------------------------------
# Fiche : état du livre pendant l'analyse, puis modifications demandées à ComicRust
# ---------------------------------------------------------------------------------------

_ENTIERS_FICHE = {"Count", "Year", "Month", "Day", "Volume", "AlternateCount", "PageCount"}
_REELS_FICHE = {"CommunityRating", "Rating"}
_OUI_NON = {"SeriesComplete", "BlackAndWhite"}
# Lus par l'original mais non modifiables dans ComicRust.
_NON_MODIFIABLES = {"PageCount"}


class Fiche:
    """Le ``book`` de l'original : on lit et on écrit les champs comme dans ComicRack
    (vide = "" ; -1 pour un nombre ; "Unknown" pour Oui/Non) ; les écritures sont notées
    puis demandées à ComicRust par :meth:`appliquer`."""

    def __init__(self, book):
        object.__setattr__(self, "book", book)
        object.__setattr__(self, "vals", book.to_dict())
        object.__setattr__(self, "modifs", {})

    @property
    def FilePath(self):
        return self.book.file or ""

    def __getattr__(self, nom):
        v = self.vals.get(nom)
        if v is None:
            if nom in _ENTIERS_FICHE:
                return -1
            if nom in _REELS_FICHE:
                return 0.0
            if nom in _OUI_NON:
                return "Unknown"
            if nom == "EnableProposed":
                return True
            return ""
        return v

    def __setattr__(self, nom, valeur):
        # « Ne remplacer que les champs vides » : un champ déjà rempli garde sa valeur, y
        # compris pour la suite de l'analyse (titre repris dans le résumé…).
        if C("ChampsVidesSeulement") and nom not in _NON_MODIFIABLES and not _vide(self.book.get(nom)):
            return
        self.vals[nom] = valeur
        self.modifs[nom] = valeur

    def appliquer(self, vides_seulement):
        """Demande à ComicRust les champs modifiés ; renvoie leur nombre."""
        n = 0
        for champ, v in self.modifs.items():
            if champ in _NON_MODIFIABLES:
                debuglog("%s non modifiable dans ComicRust (%s), ignoré" % (champ, v))
                continue
            val = _normaliser(champ, v)
            avant = self.book.get(champ)
            if vides_seulement and not _vide(avant):
                continue
            if _egal(avant, val):
                continue
            try:
                self.book.set(champ, val)
                n += 1
            except (AttributeError, ValueError) as e:
                debuglog("%s refusé : %s" % (champ, e))
        return n


def _normaliser(champ, v):
    if isinstance(v, str):
        v = v.strip()
        if v == "" or (champ in _OUI_NON and v == "Unknown"):
            return None
        return v
    if champ in _ENTIERS_FICHE and isinstance(v, (int, float)) and v < 0:
        return None
    if champ in _REELS_FICHE and isinstance(v, (int, float)) and not v:
        return None
    return v


def _vide(v):
    if v is None:
        return True
    if isinstance(v, str):
        return not v.strip()
    if isinstance(v, bool):
        return False
    if isinstance(v, (int, float)):
        return v < 0
    return False


def _egal(a, b):
    if a is None or b is None:
        return a is None and b is None
    if isinstance(a, (int, float)) and isinstance(b, (int, float)) and not isinstance(a, bool):
        return float(a) == float(b)
    return str(a) == str(b)


def write_book_notes(f):
    f.Notes = "Bedetheque.com - " + _maintenant() + "\n" + "BD2 scraper v" + VERSION


def _proposition(book):
    """Série et numéro « proposés » d'après le nom du fichier (ShadowSeries / ShadowNumber de
    ComicRack, approximation), sauf si l'utilisateur a désactivé les valeurs proposées."""
    if book.get("EnableProposed") is False or not book.file:
        return "", ""
    nom = os.path.splitext(os.path.basename(str(book.file).replace("\\", "/")))[0]
    reste = " ".join(re.sub(r"\s*[(\[][^)\]]*[)\]]", " ", nom).replace("_", " ").split())
    m = re.match(r"^(.+?)(?:\s*[-–]\s*|\s+)(?:(?:tome|t|n°|no\.?)\s*|#\s*)?(\d+(?:[.,]\d+)?)"
                 r"(?:\s*[-–:]\s*.+?)?\s*$", reste, re.IGNORECASE)
    if m:
        return sans_rang(m.group(1).strip(" -–")), m.group(2)
    return sans_rang(reste), ""


# ---------------------------------------------------------------------------------------
# Fenêtres de choix (SeriesForm de l'original)
# ---------------------------------------------------------------------------------------

SERIE, ALBUM, EDITION = 1, 2, 3


def _lien_court(lien):
    """Lien affiché dans une fenêtre de choix : sans l'adresse du site."""
    u = str(lien or "")
    if _sur_le_site(u):
        u = u[len(S.base) + 1:]
    return _relatif(u)


def _infos_edition(info):
    """Dépôt légal, éditeur et ISBN d'une édition (encart de la page de l'album), pour
    distinguer les éditions dans la fenêtre de choix."""
    def champ(regex):
        m = regex.search(info or "")
        return checkWebChar(strip_tags(m.group(1))).strip() if m else ""
    depot = ALBUM_DEPOT.search(info or "")
    depot = (depot.group(0).split("<dd>")[-1].strip() if depot else "")
    return depot, champ(ALBUM_EDITEUR), champ(ALBUM_ISBN)


def SeriesForm(serie, liste, formType):
    """Fenêtre de choix ; renvoie le rang choisi ou ``None`` (annulé ou délai expiré sans
    sélection). Avec le choix automatique (CBStop = "2"), la fenêtre se ferme toute seule
    après TIMEPOPUP secondes : pour une série, rien n'est choisi (comme l'original) ;
    pour un album ou une édition, la première ligne.

    Fiches avec couverture (comicrust.choose, présentation « cards ») : titre en gras puis
    les infos utiles au choix ; l'original n'avait qu'une liste de textes
    « (001) - titre (lien) »."""
    auto = False  # pas de choix automatique (v0.10.3)
    if formType == SERIE:
        titre = Trans(132) + serie
        colonnes = [_t("Série", "Series"), _t("Éditeur / pays", "Publisher / country"), _t("Résultat", "Result"),
                    _t("Lien", "Link")]
        lignes = [[x[1], x[4] if len(x) > 4 else "", x[2], _lien_court(x[0])] for x in liste]
        defaut = None
    elif formType == EDITION:
        titre = Trans(145) + serie
        colonnes = [_t("Titre", "Title"), _t("N°", "No."), _t("Dépôt légal", "Legal deposit"),
                    _t("Éditeur", "Publisher"), "ISBN", _t("Identifiant", "Id")]
        lignes = [[x[1].Title, " ".join(v for v in (x[1].N, x[1].A) if v)] + list(_infos_edition(x[1].Info)) + [x[1].ID]
                  for x in liste]
        defaut = 0
    else:
        titre = Trans(146) + serie
        colonnes = [_t("Titre", "Title"), _t("N°", "No."), _t("Parution", "Published"), _t("Éditeur", "Publisher"),
                    _t("Lien", "Link")]
        lignes = []
        for x in liste:
            d = x[4] if len(x) > 4 and isinstance(x[4], dict) else {}
            lignes.append([d.get("titre") or x[1], d.get("num", ""), d.get("parution", ""), d.get("editeur", ""),
                           _lien_court(x[0])])
        defaut = 0
    images = _images_choix(liste, formType)
    try:
        delai = int(C("TIMEPOPUP")) if auto else None
    except ValueError:
        delai = 30
    return comicrust.choose(titre, colonnes, lignes, images=images, default=defaut,
                            timeout=delai if delai and delai > 0 else None,
                            thumb_size=C("TailleVignettes"), layout="cards",
                            message=_t("Double-clic ou Entrée pour choisir, ↑/↓ pour changer de ligne ; Annuler "
                                       "pour ignorer ce livre.",
                                       "Double-click or Enter to pick, ↑/↓ to move; Cancel to skip this book."))


# ---------------------------------------------------------------------------------------
# Recherche de la série
# ---------------------------------------------------------------------------------------

def SetSerieId(f, serie, num, nBooksIn):
    if serie:
        letter = remove_accents(serie[0]) if re.match("[a-z]", remove_accents(serie[0]).lower()) else "0"
    else:
        return ""
    urlN = "/bandes_dessinees_" + letter + ".html"
    S.RenameSeries = False
    serieUrl = ""
    alt = if_else(S.dlgAltNumber == "", "", " AltNo. " + str(S.dlgAltNumber))
    try:
        debuglog("AlwaysChooseSerie: " + str(C("AlwaysChooseSerie")))
        if not C("AlwaysChooseSerie"):
            request = _read_url(urlN, False)
            if stop():
                return ""
            if request:
                nameRegex = gabarit("SERIE_URL_PATTERN", checkRegExp(serie.strip())).search(request)
                if nameRegex:
                    serieUrl = nameRegex.group(1)
                    if ".html" not in serieUrl:
                        serieUrl += ".html"
                    debuglog(Trans(23) + serieUrl)
                    return serieUrl

        serie_rech = remove_accents(serie.lower())
        if serie_rech == S.serie_rech_prev and S.PickSeries:
            S.RenameSeries = S.PickSeries
            return S.PickSeriesLink
        S.serie_rech_prev = serie_rech
        S.PickSeries = False

        ListSeries = []
        debuglog("Nom de Série pour recherche = " + S.dlgNameClean)
        # RechWhere : 0 = tout le site, 7 = toute la bédéthèque, 9 = revues, 10 = séries
        # Texte encodé (« & », « # », « + », lettres accentuées restantes) : collé tel quel,
        # « Tif & Tondu » cherchait « tif » et « Sillage #1 » perdait la suite de l'adresse.
        urlN = ("/search/tout?RechTexte=" + urllib.parse.quote(remove_accents(S.dlgNameClean.lower().strip()), safe="")
                + "&RechWhere=7")
        debuglog(Trans(113), _hote_site() + urlN)
        request = _read_url(urlN, False)
        if stop():
            return ""
        if SERIE_LIST_CHECK.search(request) or REVUE_LIST_CHECK.search(request):
            comicrust.message(Trans(2) + "\n" + Trans(114) + "[" + titlize(f.Series) + "] !")
            debuglog(Trans(114) + "[" + titlize(f.Series) + "] !")
            return ""

        i = 1
        for m in gabarit("SERIE_LIST_PATTERN", re.escape(S.base)).finditer(request):
            ListSeries.append(["serie-" + m.group(1), checkWebChar(strip_tags(m.group(2))), str(i).zfill(3),
                               _img(m.group(0)), _infos_resultat(m.group(0))])
            i += 1
        if REVUE_LIST_EXISTS.search(request):
            for m in gabarit("REVUE_LIST_PATTERN", re.escape(S.base)).finditer(request):
                ListSeries.append(["revue-" + m.group(1), checkWebChar(strip_tags(m.group(2))), str(i).zfill(3),
                                   _img(m.group(0)), _infos_resultat(m.group(0)) or "Revue"])
                i += 1
        ListSeries.sort(key=lambda x: x[2])
        if request and not ListSeries and not RECHERCHE_AUCUN.search(request):
            signaler_structure(_t("recherche", "search"), GetFullURL(urlN), [_t("résultats", "results")])

        def journal_choix(nom, lien):
            debuglog(Trans(24) + checkWebChar(serie) + "]")
            debuglog(Trans(111) + nom)
            log_BD("** [" + serie + "] " + num + alt + " - " + titlize(f.Title) + " (" + _hote_site() + serieUrl + ")",
                   Trans(25), 1)
            log_BD(Trans(111), "[" + nom + "] " + num + alt + " - " + titlize(f.Title) + " (" + _hote_site() + "\\" +
                   lien + ")", 1)

        if len(ListSeries) == 1 and not C("AlwaysChooseSerie"):
            journal_choix(ListSeries[0][1], ListSeries[0][0])
            S.RenameSeries = ListSeries[0][1]
            return ListSeries[0][0]

        if len(ListSeries) > 1 or (C("AlwaysChooseSerie") and len(ListSeries) >= 1):
            if AllowUserChoice() or nBooksIn == 1:
                lUnique = False
                nItem = 0
                for k, x in enumerate(ListSeries):
                    same = remove_accents(x[1].lower()) == remove_accents(S.dlgName.lower().strip())
                    if same:
                        lUnique = True
                        nItem = k
                    if same and re.search(r"\(.{4,}?\)", x[1].lower()):
                        lUnique = False
                    if C("AlwaysChooseSerie"):
                        lUnique = False
                if lUnique:
                    journal_choix(ListSeries[nItem][1], ListSeries[nItem][0])
                    S.RenameSeries = ListSeries[nItem][1]
                    return ListSeries[nItem][0]
                rang = SeriesForm(serie, ListSeries, SERIE)
                if rang is None:
                    debuglog(Trans(24) + checkWebChar(serie) + "]")
                    log_BD("** [" + serie + "] " + num + alt + " - " + titlize(f.Title), Trans(25), 1)
                    return ""
                NewLink, NewSeries = ListSeries[rang][0], ListSeries[rang][1]
                journal_choix(NewSeries, NewLink)
                S.RenameSeries = NewSeries
                S.PickSeries = NewSeries
                S.PickSeriesLink = NewLink
                return NewLink
            debuglog(Trans(142) + checkWebChar(serie) + "]")
            log_BD("** [" + serie + "] " + num + alt + " - " + titlize(f.Title), Trans(142), 1)
            return ""
    except Exception:
        cError = debuglogOnError()
        log_BD("** Error [" + serie + "] " + num + " - " + titlize(f.Title), cError, 1)
    return serieUrl


def _img(fragment):
    """Première image d'un morceau de page qui peut être une couverture (pas un drapeau,
    une icône ou une image de remplissage) ; adresse complète, ou None."""
    for balise in IMG_TAG.finditer(fragment or ""):
        tag = balise.group(0)
        classe = IMG_CLASSE.search(tag)
        if classe and IMG_CLASSE_PAS_COUV.search(classe.group(1)):
            continue
        attrs = {m.group(1).lower(): m.group(2) for m in IMG_ATTR.finditer(tag)}
        for nom in ("data-src", "data-original", "data-lazy-src", "src"):
            u = attrs.get(nom, "").strip()
            if u and not IMG_PAS_COUV.search(u):
                return checkWebChar(u)
    return None


def _infos_resultat(fragment):
    """Infos secondaires d'un résultat de recherche (éditeur… de « bdt-liste-info », pays
    d'après le drapeau), pour les fiches de la fenêtre de choix."""
    morceaux = [checkWebChar(strip_tags(m.group(1))).strip() for m in LISTE_INFO.finditer(fragment or "")]
    drapeau = LISTE_DRAPEAU.search(fragment or "")
    if drapeau:
        morceaux.append(drapeau.group(1).replace("_", " "))
    return " · ".join(x for x in morceaux if x)


def _couverture_page_album(page):
    """Couverture d'un album d'après sa page : celle de la première édition, sinon l'image
    de partage (og:image)."""
    m = PAGE_COUV.search(page or "")
    if m:
        return checkWebChar(m.group(1))
    m = PAGE_OG_IMAGE.search(page or "")
    return checkWebChar(m.group(1)) if m and not IMG_PAS_COUV.search(m.group(1)) else None


def _infos_albums(page, urls):
    """Couverture, dépôt légal et éditeur des albums ``urls`` d'une page de série, pour la
    fenêtre de choix de l'album : autour de chaque lien vers un album (numéro en fin
    d'adresse), jusqu'aux liens des albums voisins, l'image ou le lien de couverture
    nommé d'après l'album (« Couv_901.jpg »), sinon le plus proche, puis « Dépot légal »
    et « Editeur ». Rend {numéro: {"img", "parution",
    "editeur"}} (champs trouvés seulement)."""
    page = page or ""
    voulus = {}
    for u in urls:
        m = re.search(r"-(\d+)\.html", u or "")
        if m:
            voulus[m.group(1)] = True
    liens = [(m.start(), m.group(1)) for m in LIEN_ALBUM_PAGE.finditer(page) if m.group(1) in voulus]
    out = {}
    for k, (pos, n) in enumerate(liens):
        avant = [p for p, x in liens[:k] if x != n]
        apres = [p for p, x in liens[k + 1:] if x != n]
        debut = max(avant[-1] if avant else 0, pos - 4000)
        fin = min(apres[0] if apres else len(page), pos + 4000)
        bloc = page[debut:fin]
        d = out.setdefault(n, {})
        if "img" not in d:
            candidats = []
            for b in IMG_TAG.finditer(bloc):
                u = _img(b.group(0))
                if u:
                    candidats.append((abs(debut + b.start() - pos), u))
            for m in LIEN_COUV.finditer(bloc):
                candidats.append((abs(debut + m.start() - pos), checkWebChar(m.group(1))))
            # D'abord l'image nommée d'après l'album (« Couv_901.jpg »), puis les couvertures
            # (adresse « couv »), puis la plus proche du lien.
            candidats.sort(key=lambda c: (not re.search(r"(?i)\D%s\D" % n, c[1]),
                                          not re.search(r"(?i)couv", c[1]), c[0]))
            if candidats:
                d["img"] = candidats[0][1]
        suite = page[pos:fin]
        if "parution" not in d:
            m = INFO_DEPOT.search(suite)
            if m:
                d["parution"] = m.group(1)
        if "editeur" not in d:
            m = INFO_EDITEUR.search(suite)
            if m and checkWebChar(m.group(1)).strip():
                d["editeur"] = checkWebChar(m.group(1)).strip()
    return out


def _couverture_page_serie(page):
    """Couverture d'une série d'après sa page : celle du premier album de la liste (image
    dans la liste, sinon trouvée autour du lien du premier album), sinon celle de l'album
    affiché, sinon l'image de partage (og:image), sinon la première couverture de la page."""
    r = SERIE_ALBUMS.search(page or "")
    img = _img(r.group(0)) if r else None
    if not img and r:
        m = re.search(r"-(\d+)\.html", r.group("url"))
        img = _infos_albums(page, [r.group("url")]).get(m.group(1), {}).get("img") if m else None
    if not img:
        m = PAGE_COUV.search(page or "")
        img = checkWebChar(m.group(1)) if m else None
    if not img:
        m = PAGE_OG_IMAGE.search(page or "")
        img = checkWebChar(m.group(1)) if m and not IMG_PAS_COUV.search(m.group(1)) else None
    if not img:
        m = LIEN_COUV.search(page or "")
        img = checkWebChar(m.group(1)) if m else None
    return img


# ---------------------------------------------------------------------------------------
# Page de la série
# ---------------------------------------------------------------------------------------

def SetAlbumInformation(f, serieUrl, serie, num):
    albumUrl = parseSerieInfo(f, serieUrl, False)
    if stop():
        return False
    if albumUrl and "/revue-" not in serieUrl:
        debuglog(Trans(26), albumUrl)
        return bool(parseAlbumInfo(f, albumUrl, num))
    if "/revue-" in serieUrl:
        return bool(albumUrl)
    alt = if_else(S.dlgAltNumber == "", "", " AltNo." + str(S.dlgAltNumber))
    debuglog(Trans(26), Trans(25))
    debuglog(Trans(27) + serie + "] " + num + alt + "\n")
    log_BD("   [" + serie + "] " + num + alt + " - " + titlize(f.Title) + " (" + serieUrl + ")", Trans(28), 1)
    return False


def _resume_page_serie(page):
    """Résumé de la série d'après le texte de sa page ('' s'il n'y en a pas)."""
    nameRegex = SERIE_RESUME.search(checkWebChar(page.replace("\r\n", "")), 0)
    resume = strip_tags(nameRegex.group(1)).strip() if nameRegex else ""
    resume = SERIE_RESUME_INTRO.sub("", resume, count=2)
    return checkWebChar(resume).strip()


def _cle_serie(url):
    """Adresse normalisée d'une page de série (clé du cache des résumés)."""
    u = GetFullURL(url).split("#")[0].lower()
    return u.replace("__10000.html", ".html")


# Lien vers la série dans une page d'album : seulement dans l'entête de l'album (titre
# « <h1><a href="…/serie-59-BD-Blacksad.html"> ») ou, à défaut, l'encart « Série » : un lien de
# série ailleurs dans la page (menu, publicité, autre série) n'est jamais suivi.
LIEN_SERIE_ENTETE = re.compile(r'bdt-ah-top.{0,2000}?<h1>(.*?)</h1>', re.I | re.S)
LIEN_SERIE_ENCART = re.compile(r'<dt>S.rie</dt><dd>(.*?)</dd>', re.I | re.S)
LIEN_SERIE_HREF = re.compile(r'href="([^"]*?/?serie-\d+[^"]*?\.html)', re.I)


def _lien_serie_album(albumHTML):
    """Adresse de la page de la série d'après l'entête de l'album ('' si absente)."""
    for bloc in (LIEN_SERIE_ENTETE, LIEN_SERIE_ENCART):
        b = bloc.search(albumHTML)
        m = LIEN_SERIE_HREF.search(b.group(1)) if b else None
        if m:
            return checkWebChar(m.group(1))
    return ""


def _resume_serie_par_album(albumHTML):
    """Résumé de la série d'un album dont la page de série n'a pas été lue (lien direct) : page
    de la série suivie depuis le lien de la page de l'album. Une seule requête par série et par
    exécution (un échec ou l'absence de résumé sont aussi gardés) ; en cas d'erreur (réseau,
    site qui bloque) le livre est traité sans résumé de série, un avertissement est noté."""
    lien = _lien_serie_album(albumHTML)
    if not lien or stop():
        return ""
    cle = _cle_serie(lien)
    if cle in S.resumes_series:
        debuglog("Résumé de la série déjà lu : " + cle)
        return S.resumes_series[cle]
    url_serie = lien.split("#")[0]
    if "__10000.html" not in url_serie:
        url_serie = url_serie.lower().replace(".html", "__10000.html")
    page = _read_url(url_serie, False, silencieux=True)
    resume = _resume_page_serie(page) if page else ""
    if not stop():
        S.resumes_series[cle] = resume
    if not page and not stop():
        comicrust.log(_t("Résumé de la série non lu (page de la série indisponible) : %s" % lien,
                         "Series summary not read (series page unavailable): %s" % lien), level="warning")
    return resume


def parseSerieInfo(f, serieUrl, lDirect):
    debuglog("=" * 60)
    debuglog("parseSerieInfo", "a)", serieUrl, "b)", lDirect)
    debuglog("=" * 60)
    S.SkipAlbum = False
    albumURL = ""
    if stop():
        return False
    request = _read_url(serieUrl, lDirect)
    if stop():
        return False

    if "/revue-" in serieUrl:
        return _revue(f, serieUrl, lDirect, request)

    if not request:
        return ""
    albums = list(SERIE_ALBUMS.finditer(request))
    if not albums and not SERIE_PREMIER.search(request) and not ALBUM_EDITIONS.search(request):
        signaler_structure(_t("série", "series"), GetFullURL(serieUrl), [_t("liste des albums", "album list")])
    Entete = request
    S.serie_lue = True
    if S.RenameSeries and C("CBSeries"):
        f.Series = titlize(S.RenameSeries)

    # Série d'un lien direct (QuickScrape)
    if lDirect and C("CBSeries"):
        nameRegex = SERIE_QSERIE.search(Entete)
        if nameRegex:
            qserie = checkWebChar(nameRegex.group(1).strip())
            f.Series = titlize(qserie)
            debuglog(Trans(9), qserie)
        else:
            return ""

    if C("CBGenre"):
        nameRegex = SERIE_GENRE.search(Entete)
        genre = checkWebChar(nameRegex.group(1).strip()) if nameRegex else ""
        if genre != "":
            f.Genre = genre
            # Genre érotique : public « PG », comme l'original.
            if "rotique" in genre.lower():
                f.AgeRating = "PG"
        debuglog(Trans(51), f.Genre)

    if C("CBSynopsys"):
        S.Serie_Resume = _resume_page_serie(Entete)
        S.resumes_series[_cle_serie(serieUrl)] = S.Serie_Resume
        debuglog(if_else(S.Serie_Resume, Trans(52), Trans(53)))

    numero = str(S.dlgNumber or "").lower()
    if C("CBStatus"):
        nameRegex = SERIE_STATUS.search(Entete)
        fin = checkWebChar(nameRegex.group(1).strip()) if nameRegex else ""
        # L'original écrivait l'état suivi de Trans(25) (« non trouvé ») : « Série en cours   non
        # trouvé », trompeur. Le portage écrit « État de la série : Série en cours », et « non
        # trouvé » seulement si l'état est absent de la page.
        if fin:
            log_BD(_t("État de la série : ", "Series status: ") + fin, "", 1)
        else:
            log_BD(_t("État de la série :", "Series status:"), Trans(25).strip(), 1)
        debuglog("Parution: " + fin)
        if "finie" in fin or numero == "one shot":
            f.SeriesComplete = "Yes"
            SerieState = Trans(54)
        elif "one shot" in fin.lower() and numero != "one shot":
            f.SeriesComplete = "Yes"
            if C("ONESHOTFORMAT") and not C("CBFormat"):
                f.Format = "One Shot"
            SerieState = Trans(54)
        elif "cours" in fin:
            f.SeriesComplete = "No"
            SerieState = Trans(55)
        else:
            f.SeriesComplete = "Unknown"
            SerieState = Trans(56)
        debuglog(Trans(57) + SerieState + if_else(numero == "one shot", " (One Shot)", ""))

    if C("CBLanguage"):
        nameRegex = SERIE_LANGUE.search(Entete)
        if nameRegex:
            langue = nameRegex.group(1).strip()
            debuglog(Trans(36), langue[:2])
            if langue[:2] in LANGUES:
                f.LanguageISO = LANGUES[langue[:2]]

    if not C("CBDefault"):
        f.EnableProposed = False
        debuglog(Trans(136), "No")

    SerieInfoRegex = SERIE_HEADER2.search(request)
    if SerieInfoRegex:
        Entete2 = SerieInfoRegex.group(1)
        if C("CBCount") and not lDirect:
            count = 0
            cCountText = ""
            if C("COUNTFINIE") and f.SeriesComplete == "No":
                f.Count = -1
                cCountText = "---"
            elif not C("COUNTOF"):
                nameRegex = SERIE_COUNT.search(Entete2)
                if nameRegex and S.AlbumNumNum:
                    f.Count = int(checkWebChar(nameRegex.group(1)))
                    cCountText = str(f.Count)
                else:
                    f.Count = -1
                    cCountText = "---"
            else:
                nameRegex = SERIE_COUNT_REAL.search(request)
                if nameRegex:
                    for numof in SERIE_COUNTOF.finditer(nameRegex.group(1)):
                        valeur = numof.group(1).strip()
                        if isnumeric(valeur) and float(valeur) > count:
                            count = int(float(valeur))
                    if count > 0 and S.AlbumNumNum:
                        f.Count = count
                        cCountText = str(count)
                    elif not S.AlbumNumNum:
                        f.Count = -1
                else:
                    f.Count = -1
                    cCountText = "---"
            debuglog(Trans(59) + if_else(numero == "one shot", "1", cCountText))

    ListAlbum, ListAlbumAll = [], []
    infos = _infos_albums(request, [r.group("url") for r in albums])
    for i, r in enumerate(albums):
        n, a, url, title = r.group("tome"), r.group("alt"), r.group("url"), r.group("title")
        num = if_else(n, n, if_else(a, a, ""))
        m = re.search(r"-(\d+)\.html", url)
        d = dict(infos.get(m.group(1), {}) if m else {})
        d.update(titre=checkWebChar(title), num=(n or "") + (a or ""))
        item = [url, num + ". " + checkWebChar(title), str(i).zfill(3), _img(r.group(0)) or d.get("img"), d]
        ListAlbumAll.append(item)
        if S.dlgNumber != "" and num == S.dlgNumber and not lDirect:
            ListAlbum.append(item)
    if len(ListAlbum) == 0:
        ListAlbum = ListAlbumAll

    albumURL = AlbumChooser(ListAlbum)
    if not albumURL and not S.SkipAlbum:
        # Pas de liste d'albums à côté : sans doute un seul album, pris dans la page.
        r = SERIE_PREMIER.search(request)
        if r:
            albumURL = r.group(1)
            debuglog("---> Numéro n'existe pas dans la liste, choix du 1er item")
        else:
            return ""
    return albumURL


def AlbumChooser(ListAlbum):
    albumURL = ""
    debuglog("Nbr. d'item dans la Liste Album est de: " + str(len(ListAlbum)))
    if len(ListAlbum) > 1:
        if AllowUserChoice():
            rang = SeriesForm(str(S.dlgNumber), ListAlbum, ALBUM)
            if rang is None:
                albumURL = False
                S.SkipAlbum = True
                debuglog("---> Appuyer sur Cancel, ignorons ce livre")
            else:
                albumURL = ListAlbum[rang][0]
        else:
            albumURL = False
            S.SkipAlbum = True
            debuglog("---> Plus d'un item mais l'option pause scrape est désactivé")
    elif len(ListAlbum) == 1:
        albumURL = ListAlbum[0][0]
        debuglog("---> Seulement 1 item dans la liste")
    return albumURL


# ---------------------------------------------------------------------------------------
# Revues
# ---------------------------------------------------------------------------------------

def _revue(f, serieUrl, lDirect, request):
    ListAlbum = []
    options = gabarit("REVUE_OPTIONS", re.escape(S.base)).findall(request)
    if not options:
        for i, revueNum in enumerate(REVUE_ANCRES.findall(request), 1):
            full_url = (serieUrl if _sur_le_site(serieUrl) else S.base + "/" + serieUrl) + "#" + revueNum[0]
            ListAlbum.append([full_url, "Num: " + revueNum[1].strip(), str(i).zfill(5)])
    else:
        for i, albumPick in enumerate(options, 1):
            ListAlbum.append([albumPick[0], "Num: " + albumPick[1].strip(), str(i).zfill(5)])

    matched = next((x for x in ListAlbum if x[1] == "Num: " + str(S.dlgNumber)), None)
    if matched is not None and not lDirect:
        albumURL = matched[0]
    elif lDirect and "#" in serieUrl:
        albumURL = serieUrl
    else:
        albumURL = AlbumChooser(ListAlbum)
    if not albumURL:
        return ""
    request = _read_url(albumURL, False)
    ID = albumURL.split("#")[1] if "#" in albumURL else ""
    if ID:
        motif = gabarit("REVUE_HEADER_PATTERN_ALT", re.escape(ID))
    else:
        motif = gabarit("REVUE_HEADER_PATTERN", re.escape(str(S.dlgNumber)))
    SerieInfoRegex = motif.search(request)
    if SerieInfoRegex:
        return parseRevueInfo(f, SerieInfoRegex, albumURL)
    return ""


def parseRevueInfo(f, SerieInfoRegex, serieUrl):
    debuglog("=" * 60)
    debuglog("parseRevueInfo", "a)", serieUrl)
    debuglog("=" * 60)
    try:
        Entete = SerieInfoRegex.group(1)
        Numero = SerieInfoRegex.group(3)
        if C("CBSeries"):
            f.Series = titlize(S.RenameSeries) if S.RenameSeries else titlize(f.Series)
        if Numero:
            f.Number = Numero
            debuglog(Trans(115), f.Number)
        if C("CBTitle"):
            nameRegex = REVUE_TITRE.search(Entete)
            if nameRegex:
                f.Title = titlize(checkWebChar(nameRegex.group(1).strip()))
            debuglog(Trans(29), f.Title)
        if C("CBGenre"):
            f.Genre = "Revue"
            debuglog(Trans(51), f.Genre)
        if C("CBSynopsys"):
            nameRegex = REVUE_RESUME.search(Entete)
            resume = strip_tags(nameRegex.group(1)).strip() if nameRegex else ""
            f.Summary = checkWebChar(resume).strip()
            debuglog(if_else(resume, Trans(52), Trans(53)))
        if C("CBRating"):
            nameRegex = SERIE_NOTE.search(Entete)
            note = _reel(nameRegex.group("note")) if nameRegex else 0.0
            f.CommunityRating = note
            debuglog(Trans(58) + str(note))
        if C("CBCover"):
            S.couverture = SerieInfoRegex.group(2)
            debuglog(Trans(105), S.couverture)
        if C("CBPrinted"):
            nameRegex = REVUE_DEPOT.search(Entete, 0)
            date = nameRegex.group(1).strip() if nameRegex else "-"
            mois, annee = _entier(date[3:5]), _entier(date[6:10])
            if date != "-" and 1 <= mois <= 12:
                f.Month, f.Year = mois, annee
                debuglog(Trans(34), str(f.Month) + "/" + str(f.Year))
            else:
                f.Month, f.Year = -1, -1
        if C("CBEditor"):
            nameRegex = REVUE_EDITEUR.search(Entete, 0)
            f.Publisher = parseName(strip_tags(nameRegex.group(1))) if nameRegex else ""
            debuglog(Trans(35), f.Publisher)
        if not f.FilePath:
            nameRegex = REVUE_PLANCHES.search(Entete, 0)
            if nameRegex:
                debuglog(Trans(122), nameRegex.group(1).strip())
        if C("CBFormat"):
            nameRegex = REVUE_PERIOD.search(Entete, 0)
            if nameRegex:
                f.Format = nameRegex.group(1).strip()
                debuglog(Trans(131), nameRegex.group(1))
        if C("CBLanguage") and not f.LanguageISO:
            f.LanguageISO = "fr"
        if C("CBWeb") and not C("CBRescrape"):
            f.Web = serieUrl
            debuglog(Trans(123), f.Web)
        # Autres champs remis à zéro (comme l'original).
        f.SeriesComplete = "Unknown"
        f.BlackAndWhite = "Unknown"
        f.AlternateNumber = ""
        f.Tags = ""
        f.Writer = ""
        f.Penciller = ""
        f.CoverArtist = ""
        f.Letterer = ""
        f.Inker = ""
        f.ISBN = ""
        f.Imprint = ""
        f.CommunityRating = 0.0
        if C("CBNotes"):
            write_book_notes(f)
        return True
    except Exception:
        debuglogOnError()
        return False


def _entier(t, defaut=-1):
    try:
        return int(str(t).strip())
    except (TypeError, ValueError):
        return defaut


def _reel(t, defaut=0.0):
    try:
        return float(str(t).strip().replace(",", "."))
    except (TypeError, ValueError):
        return defaut


# ---------------------------------------------------------------------------------------
# Page de l'album
# ---------------------------------------------------------------------------------------

class AlbumInfo:
    def __init__(self, n, a, title, info, couv, url, bookId):
        self.Couv = couv
        self.N = n
        self.A = a
        self.Title = title
        self.Info = info
        self.URL = url
        self.ID = bookId


def _mois_annee(m):
    """Mois et année d'un dépôt légal (« 03/2000 ») ; (-1, -1) si absent ou « -/2000 »
    (comme l'original). Une année seule (« 2000 ») donne l'année sans mois : l'original
    lisait alors le mois 20, refusé par ComicRust."""
    if not m:
        return -1, -1
    mois, annee = m.group("month") or "", m.group("year") or ""
    if "/" not in m.string[m.start("month"):m.end()]:
        chiffres = mois + annee
        return (-1, int(chiffres)) if len(chiffres) == 4 and chiffres.isdigit() else (-1, -1)
    if mois in ("", "-", "--") or not annee:
        return -1, -1
    mois, annee = _entier(mois), _entier(annee)
    if not 1 <= mois <= 12:
        return -1, annee
    return mois, annee


def parseAlbumInfo(f, pageUrl, num, lDirect=False):
    debuglog("=" * 60)
    debuglog("parseAlbumInfo", "a)", pageUrl, "b)", num, "c)", lDirect)
    debuglog("=" * 60)
    AlbumBDThequeNum = ""
    if stop():
        return False
    albumHTML = _read_url(pageUrl, False)
    if stop():
        return False
    if not albumHTML:
        # Page introuvable : l'original comptait quand même le livre comme « traité ».
        log_BD("   " + pageUrl + " " + Trans(43), "", 1)
        return False
    info_album_regex = INFOS_ALBUMS.search(albumHTML)
    info_album = info_album_regex.group() if info_album_regex else ""

    cBDNumS = re.search(r"-(\d+).html", pageUrl)
    if cBDNumS:
        AlbumBDThequeNum = cBDNumS.group(1)
    elif "serie-" in pageUrl:
        m = re.search(r"serie.*?\.html\#(\d+)$", pageUrl)
        if m:
            AlbumBDThequeNum = m.group(1)

    try:
        ListAlbum = []
        pickedVar = None
        picked = False
        tome = ALBUM_TOME.search(albumHTML)
        t = if_else(tome.group(1).strip(), tome.group(1).strip(), checkWebChar(tome.group(2).strip())) if tome else ""
        for i, albumPick in enumerate(ALBUM_EDITIONS.finditer(albumHTML)):
            couv = albumPick.group("couv")
            title = checkWebChar(albumPick.group("titre").strip())
            nfo = albumPick.group("infos")
            altb = albumPick.group("alt")
            a = checkWebChar(altb.strip() if isnumeric(t) else altb.strip().replace(t, "", 1).strip()) if altb else ""
            bookId = albumPick.group("id").strip()
            url = pageUrl + "#reed" if i == 0 else pageUrl + "#" + bookId
            debuglog("Tome)", t, "Alt)", a, "Title)", title, "bookId)", bookId)
            ListAlbum.append([a, AlbumInfo(t, a, title, nfo, couv, url, bookId), str(i).zfill(3), couv])

        if len(ListAlbum) == 1:
            pickedVar = ListAlbum[0][1]
            debuglog("---> Seulement 1 item dans la liste")
        elif len(ListAlbum) > 1:
            for e in ListAlbum:
                # Édition dont le numéro alternatif est celui du livre : choisie d'office.
                if S.dlgAltNumber != "" and e[1].A == S.dlgAltNumber:
                    pickedVar = e[1]
                    picked = True
                    break
            if C("PopUpEditionForm"):
                picked = False
            if C("PopUpEditionForm") and AllowUserChoice() and not picked:
                rang = SeriesForm(str(num), ListAlbum, EDITION)
                if rang is None:
                    pickedVar = ListAlbum[0][1]
                    debuglog("---> Cancel appuyer, on choisi le premier")
                else:
                    pickedVar = ListAlbum[rang][1]
            elif not picked:
                pickedVar = ListAlbum[0][1]
                debuglog("---> Choix du 1er item")

        # Éléments essentiels de la page (titre, auteurs, éditeur) : aucun trouvé → le site a
        # sans doute changé (sauf page d'une série lue faute de liste d'albums).
        if "/serie-" not in pageUrl.lower():
            infos_ed = " ".join(e[1].Info for e in ListAlbum)
            essentiels = [
                (_t("titre", "title"), any(e[1].Title for e in ListAlbum)),
                (_t("auteurs", "authors"), any(rx.search(infos_ed) for rx in (
                    ALBUM_SCENAR_MULTI_AUTHOR, ALBUM_STORYBOARD_MULTI_AUTHOR, ALBUM_DESSIN_MULTI_AUTHOR))),
                (_t("éditeur", "publisher"), bool(ALBUM_EDITEUR.search(infos_ed))),
            ]
            if not any(ok for _, ok in essentiels):
                signaler_structure("album", GetFullURL(pageUrl), [nom for nom, _ in essentiels])
        if pickedVar is None:
            log_BD("   " + pageUrl + " " + Trans(43), "", 1)
            debuglog("Aucune édition reconnue dans la page")
            return False
        info = pickedVar.Info
        debuglog("Choisi #Alt: " + pickedVar.A + " // Titre: " + pickedVar.Title + " // ID: " + pickedVar.ID)
        S.couverture = pickedVar.Couv

        if S.RenameSeries:
            if C("CBSeries"):
                f.Series = titlize(S.RenameSeries)
        elif S.Shadow1 or f.Series != titlize(S.dlgName):
            if C("CBSeries"):
                f.Series = titlize(S.dlgName)
        if S.Shadow2:
            f.Number = S.dlgNumber

        if C("CBWeb") and not C("CBRescrape"):
            if not C("ShortWebLink"):
                f.Web = pickedVar.URL.replace("#reed", "")
            else:
                cBelid = re.search(r"-(\d+).html", pageUrl)
                if cBelid:
                    f.Web = _hote_site() + "/BD--" + cBelid.group(1) + ".html"
            debuglog(Trans(123), f.Web)

        qnum = pickedVar.N
        anum = pickedVar.A
        f.Number = anum if not qnum and anum else qnum
        f.AlternateNumber = S.dlgAltNumber if not qnum and anum else anum
        if C("PadNumber") != "0":
            if isPositiveInt(f.Number):
                f.Number = str(f.Number).zfill(_entier(C("PadNumber"), 0))
            if isPositiveInt(f.AlternateNumber):
                f.AlternateNumber = str(f.AlternateNumber).zfill(_entier(C("PadNumber"), 0))
        debuglog("Num: ", f.Number)
        debuglog("Alt: ", f.AlternateNumber)

        series = f.Series
        seriesFormat = ""
        nameRegex = ALBUM_SERIE_ENTETE.search(albumHTML)  # « Les 5 Terres » : entête
        nameRegex2 = ALBUM_SERIE_ENCART.search(info_album)  # « 5 Terres (Les) » : encart
        if nameRegex:
            series = checkWebChar(nameRegex.group(1).strip())
            seriesFormat = checkWebChar(nameRegex2.group(1).strip()) if nameRegex2 else series
            debuglog(Trans(9) + series + " // Formaté: " + seriesFormat)

        if C("CBTitle"):
            NewTitle = titlize(pickedVar.Title)
            if NewTitle.lower() == series.lower():
                NewTitle = ""
            f.Title = NewTitle
            debuglog(Trans(29), f.Title)

        if C("TBTags") == "DEL":
            f.Tags = ""
        elif C("TBTags") != "":
            f.Tags = C("TBTags")

        if C("CBWriter"):
            f.Writer = getGenericBookArtists([ALBUM_SCENAR_MULTI_AUTHOR, ALBUM_STORYBOARD_MULTI_AUTHOR], info, Trans(30))
        if C("CBPenciller"):
            f.Penciller = getGenericBookArtists([ALBUM_DESSIN_MULTI_AUTHOR], info, Trans(31))
        if C("CBColorist"):
            f.Colorist = getGenericBookArtists([ALBUM_COLOR_MULTI_AUTHOR], info, Trans(33))
            if "<N&B>" in f.Colorist:
                f.BlackAndWhite = "Yes"
            elif f.Colorist:
                f.BlackAndWhite = "No"
        if C("CBCouverture"):
            f.CoverArtist = getGenericBookArtists([ALBUM_COUVERT_MULTI_AUTHOR], info, Trans(121))
        if C("CBLetterer"):
            f.Letterer = getGenericBookArtists([ALBUM_LETTRAGE_MULTI_AUTHOR], info, Trans(38))
        if C("CBInker"):
            f.Inker = getGenericBookArtists([ALBUM_INKER_MULTI_AUTHOR], info, Trans(73))

        if C("CBPrinted"):
            f.Month, f.Year = _mois_annee(ALBUM_DEPOT.search(info, 0))
            if f.Month > 0:
                debuglog(Trans(34), str(f.Month) + "/" + str(f.Year))

        if C("CBEditor"):
            nameRegex = ALBUM_EDITEUR.search(info, 0)
            f.Publisher = parseName(strip_tags(nameRegex.group(1))).strip() if nameRegex else ""
            debuglog(Trans(35), f.Publisher)

        if C("CBISBN"):
            nameRegex = ALBUM_ISBN.search(info, 0)
            isbn = nameRegex.group(1) if nameRegex else ""
            f.ISBN = checkWebChar(strip_tags(isbn)).strip() if isbn != "</span>" else ""
            debuglog("ISBN: ", f.ISBN)

        # Évaluation de l'album : facultative.
        if C("CBRating"):
            nameRegex = ALBUM_EVAL.search(albumHTML, 0)
            if nameRegex:
                evaluation = _reel(nameRegex.group(1), -1.0)
                if 0.0 <= evaluation <= 5.0:
                    f.CommunityRating = evaluation
                    debuglog(Trans(39) + str(evaluation))

        # Achevé d'imprimer : facultatif, utilisé faute de dépôt légal.
        if C("CBPrinted"):
            nameRegex = ALBUM_ACHEVE.search(info, 0)
            if nameRegex and f.Month < 1:
                mois, annee = _mois_annee(nameRegex)
                if mois > 0:
                    f.Month, f.Year = mois, annee
                    debuglog(Trans(40), str(f.Month) + "/" + str(f.Year))

        # Collection : dans l'édition, sinon dans l'encart de l'album.
        if C("CBImprint"):
            nameRegex = ALBUM_COLLECTION.search(info_album, 0)
            nameRegex2 = ALBUM_COLLECTION.search(info, 0)
            if nameRegex or nameRegex2:
                f.Imprint = checkWebChar((nameRegex2 or nameRegex).group(1))
            else:
                f.Imprint = ""
            debuglog(Trans(41), f.Imprint)

        if C("CBFormat"):
            nameRegex = ALBUM_TAILLE.search(info, 0)
            f.Format = checkWebChar(strip_tags(nameRegex.group(1))).strip() if nameRegex else ""
            debuglog(Trans(42), f.Format)

        if C("CBSynopsys"):
            summary, resume = "", ""
            # Le résumé de la page est tronqué : on lit celui de « ajax/resume/album/<id> ».
            if AlbumBDThequeNum:
                resume = _read_url("ajax/resume/album/" + AlbumBDThequeNum, False)
            # Réponse blanche (espaces, saut de ligne) : album sans résumé.
            resume = strip_tags(checkWebChar(resume)).strip() if resume else ""
            if resume:
                PrintSerieResume = True if C("SerieResumeEverywhere") else f.Number == "1"
                titre = if_else(f.Title, ">" + f.Title + "< \n", "")
                if S.Serie_Resume and PrintSerieResume and remove_accents(S.Serie_Resume) != remove_accents(resume):
                    summary = S.Serie_Resume + if_else(resume, "\n\n" + titre + resume, "")
                elif resume:
                    summary = titre + resume
                    debuglog(Trans(100))
            else:
                debuglog(Trans(101))
                # Album sans résumé : celui de la série (ajout du portage), sans le marqueur
                # « >Titre< » : il décrit la série, comme en tête du résumé de l'original.
                if C("SerieResumeSiAlbumVide"):
                    serie_resume = S.Serie_Resume if S.serie_lue else _resume_serie_par_album(albumHTML)
                    if serie_resume:
                        summary = serie_resume
                        debuglog(_t("Album sans résumé : résumé de la série utilisé",
                                    "Album without summary: series summary used"))
            nameRegex = ALBUM_INFOEDITION.search(info, 0)
            if nameRegex and nameRegex.group(1) != " &nbsp;":
                infoedition = strip_tags(checkWebChar(nameRegex.group(1))).strip()
                if infoedition:
                    summary = if_else(summary != "", summary + "\n\n" + Trans(118) + infoedition, Trans(118) + infoedition)
                debuglog(Trans(118) + Trans(119))
            if summary:
                f.Summary = summary

        if C("CBSeries"):
            formatted = titlize(seriesFormat, False) if seriesFormat else titlize(series, True)
            f.Series = formatted if C("FORMATARTICLES") else titlize(series, False)
            debuglog(Trans(9), f.Series)

        if C("CBCover") and not f.FilePath and pickedVar.Couv:
            # ComicRack posait la couverture des fiches sans fichier ; ComicRust ne le permet
            # pas aux scripts : elle est seulement montrée dans la fenêtre d'avancement.
            debuglog(Trans(105), pickedVar.Couv)

        # Lien direct : pas de page de série lue, la langue n'est pas connue.
        if C("CBLanguage") and lDirect and not f.LanguageISO:
            f.LanguageISO = "fr"

        if not f.FilePath:
            nameRegex = ALBUM_PLANCHES.search(info, 0)
            if nameRegex:
                debuglog(Trans(122), nameRegex.group(1).strip())

        if C("CBNotes"):
            write_book_notes(f)
    except Exception:
        debuglogOnError()
        log_BD("   " + pageUrl + " " + Trans(43), "", 1)
        return False
    return True


# ---------------------------------------------------------------------------------------
# Traitement des livres
# ---------------------------------------------------------------------------------------

def _preparer(book, separateurs):
    """dlgName, dlgNumber, dlgAltNumber… du livre (début de WorkerThread / QuickScrape)."""
    S.Shadow1 = S.Shadow2 = False
    S.Serie_Resume = ""
    S.serie_lue = False
    S.couverture = None
    prop_serie, prop_num = None, None
    if book.number:
        S.dlgNumber = str(book.number)
    else:
        prop_serie, prop_num = _proposition(book)
        S.dlgNumber = prop_num
        S.Shadow2 = True
    if book.series:
        S.dlgName = titlize(sans_rang(book.series))
    else:
        if prop_serie is None:
            prop_serie, prop_num = _proposition(book)
        S.dlgName = prop_serie
        S.Shadow1 = True
    S.dlgAltNumber = str(book.alternate_number) if book.alternate_number else ""
    S.dlgNameClean = cleanARTICLES(S.dlgName)
    S.dlgName = formatARTICLES(S.dlgName)
    findCara = S.dlgName.find(C("SUBPATT")) if C("SUBPATT") else -1
    if findCara > 0:
        S.dlgName = S.dlgName[:findCara]

    albumNum = S.dlgNumber
    mPos = re.search(r"([" + separateurs + "])", S.dlgNumber)
    if not isnumeric(S.dlgNumber):
        S.AlbumNumNum = False
    elif not re.search(r"[" + separateurs + "]", S.dlgNumber):
        S.dlgNumber = str(int(float(S.dlgNumber)))
        albumNum = S.dlgNumber
        S.AlbumNumNum = True
    elif mPos:
        nPos = mPos.start(1)
        albumNum = S.dlgNumber[:nPos]
        S.dlgAltNumber = S.dlgNumber[nPos:]
        S.dlgNumber = albumNum
        S.AlbumNumNum = True
    return albumNum


def _libelle_livre(f):
    return ("[" + S.dlgName + "] " + S.dlgNumber + if_else(S.dlgAltNumber == "", "", " AltNo.[" + S.dlgAltNumber + "]")
            + " - " + titlize(f.Title))


def _initialiser():
    S.__init__()
    if not LoadSetting():
        return False
    S.motifs = charger_motifs(lambda t: (debuglog(t), comicrust.log(t, level="warning")))
    debuglog("Motifs : version %s (%s)" % (_version_motifs(), " + ".join(S.motifs["sources"])))
    S.web = Web(S.base, C("use_cloudscraper"))
    # Toujours à côté de ComicRust.exe, même si les journaux sont ailleurs (réglage
    # ``dossier_journaux``, par exemple sur un partage).
    S.cache = CacheDisque(os.path.join(dossier_donnees(), "cache"))
    S.cache.purger()
    return True


def _verifier_journaux():
    j = S.journaux
    if j.taille(j.rapport) > int(C("RENLOGMAX")):
        if comicrust.confirm(Trans(4) + " : " + Trans(3), True):
            j.vider(j.rapport)
    if j.taille(j.debug) > int(C("DBGLOGMAX")):
        if comicrust.confirm(Trans(6) + " : " + Trans(5), True):
            j.vider(j.debug)


def _avancement(i, n, f):
    texte = "[" + str(i + 1) + "/" + str(n) + "] : " + S.dlgName + " - " + S.dlgNumber + \
        if_else(S.dlgAltNumber == "", "", " AltNo.[" + S.dlgAltNumber + "]") + " - " + titlize(f.Title)
    S.fraction, S.detail = i / max(n, 1), texte
    comicrust.progress(S.fraction, Trans(62), detail=texte)


def _montrer_couverture():
    if S.couverture and C("CBCover"):
        img = image(S.couverture)
        if img:
            try:
                comicrust.progress(None, Trans(62), image=img)
            except ValueError:
                pass


def _bilan(nOrigBooks):
    """Fin du traitement (fenêtres de l'original)."""
    texte = Trans(17) + str(S.nRenamed) + ", " + Trans(18) + str(S.nIgnored) + " (" + Trans(108) + str(nOrigBooks) + ")"
    if S.bError and C("SHOWDBGLOG"):
        if comicrust.confirm(Trans(20) + "\n" + texte + "\n\n" + Trans(19), True):
            _montrer_texte(Trans(6), S.journaux.debug)
    elif C("SHOWRENLOG"):
        if comicrust.confirm(Trans(22) + "\n" + texte + "\n\n" + Trans(21), True):
            _montrer_texte(Trans(4), None)
    else:
        comicrust.message(Trans(22) + "\n" + texte)


def _montrer_texte(titre, chemin):
    """Affiche le rapport de ce traitement ou la fin du journal de débogage."""
    if chemin:
        try:
            with open(chemin, encoding="utf-8", errors="replace") as fic:
                texte = fic.read()[-60000:]
        except OSError:
            texte = ""
    else:
        texte = "\n".join(S.journaux.lignes_rapport)
    comicrust.form(titre, [ui.textarea("texte", "", texte, rows=20)], buttons=("OK",), cancel=None, width=760)


#@Name Bedetheque Scraper 2
#@Group Bedetheque Scraper 2
#@Menu Chercher sur Bedetheque
#@Hook Books, Editor
#@Key Bedetheque2
#@Image bd2/bd2.png
#@Description Cherche sur www.bedetheque.com les informations des BD sélectionnées (série, numéro,
#@Description titre, auteurs, éditeur, collection, dépôt légal, résumé…). Portage de Bedetheque Scraper 2
#@Description (Franck, Mizio66, kiwi13 & maforget) ; réglages : « Configurer BD2 ».
def BD_start(books):
    if not _initialiser():
        return None
    if not books:
        comicrust.message(Trans(2) + "\n" + Trans(1))
        return None
    _verifier_journaux()
    S.nRenamed = S.nIgnored = 0
    if C("CBRescrape"):
        if not comicrust.confirm(Trans(138) + "\n" + Trans(139), True):
            return None
    return WorkerThread(books)


def WorkerThread(books):
    S.bError = False
    TimeStart = time.monotonic()
    nOrigBooks = len(books)
    log_BD(Trans(7) + str(nOrigBooks) + Trans(8), "\n============ " + _maintenant() + " ===========", 0)
    debuglog("\n" + "=" * 25 + "- Begin! -" + "=" * 25 + "\n")
    nTIMEDOUT = 0
    nBooks = len(books)
    S.PickSeries = False
    S.serie_rech_prev = None
    try:
        maximum = int(C("TIMEOUT"))
    except ValueError:
        maximum = 1000
    try:
        pause = max(0, int(float(C("TIMEOUTS"))))
    except ValueError:
        pause = 7
    f = None
    try:
        for i, book in enumerate(books):
            TimeBookStart = time.monotonic()
            debuglog("v" * 60)
            if stop() or nTIMEDOUT == maximum:
                if stop():
                    debuglog("Cancelled from WorkerThread Start")
                break
            nTIMEDOUT += 1
            # Un livre qui provoque une erreur imprévue (page inattendue, valeur étrange) est
            # compté « ignoré » et noté au journal ; les livres suivants sont traités.
            try:
                f = Fiche(book)
                albumNum = _preparer(book, r".,\\/")
                _avancement(i, nBooks, f)

                RetAlb = False
                if C("CBRescrape"):
                    if f.Web:
                        RetAlb = _scrape_lien(f, f.Web)
                else:
                    alt = if_else(S.dlgAltNumber == "", "", "\tAltNo. = [" + S.dlgAltNumber + "]")
                    debuglog(Trans(9) + S.dlgName + "\tNo = [" + albumNum + "]" + alt)
                    debuglog(Trans(10), S.dlgName)
                    serieUrl = GetFullURL(SetSerieId(f, S.dlgName, albumNum, nBooks))
                    if stop():
                        debuglog("Cancelled from WorkerThread after SetSerieId return")
                        f.appliquer(C("ChampsVidesSeulement"))
                        break
                    if serieUrl:
                        if "/revue-" not in serieUrl:
                            serieUrl = serieUrl.lower().replace(".html", "__10000.html")
                        if S.AlbumNumNum:
                            debuglog(Trans(11), albumNum + "]", if_else(S.dlgAltNumber == "", "", " - AltNo.: " +
                                                                         S.dlgAltNumber))
                        else:
                            debuglog(Trans(12) + albumNum + "]", if_else(S.dlgAltNumber == "", "", " - AltNo. [" +
                                                                          S.dlgAltNumber + "]"))
                        RetAlb = SetAlbumInformation(f, serieUrl, S.dlgName, albumNum)
                        # SkipAlbum : « Annuler » (ou choix interdit) dans la fenêtre des albums.
                        if not S.SkipAlbum and not RetAlb and "/revue-" not in serieUrl and not stop():
                            # Pas de liste d'albums dans la page (ex. « Croisade (Seconde époque: Nomade) »).
                            RetAlb = parseAlbumInfo(f, serieUrl, albumNum)

                n = f.appliquer(C("ChampsVidesSeulement"))
                _montrer_couverture()
                if RetAlb:
                    S.nRenamed += 1
                    log_BD(_libelle_livre(f), Trans(13) + " (%d)" % n, 1)
                else:
                    S.nIgnored += 1
                    log_BD(_libelle_livre(f), Trans(14) + "\n", 1)
                debuglog(Trans(125), str(datetime.timedelta(seconds=int(time.monotonic() - TimeBookStart))) + "\n")
                debuglog("^" * 60)
            except Exception:
                cError = debuglogOnError()
                log_BD("   [" + str(S.dlgName) + "] " + str(S.dlgNumber), cError, 1)
                S.nIgnored += 1

            # Pause entre deux albums (TIMEOUTS secondes).
            if pause and nOrigBooks > S.nIgnored + S.nRenamed and i + 1 < nBooks:
                comicrust.progress((i + 1) / max(nBooks, 1), Trans(140).replace("%%", str(pause)))
                for _ in range(20 * pause):
                    time.sleep(0.05)
                    if stop():
                        break
            if stop():
                debuglog("Cancelled from WorkerThread End")
                break
    except Exception:
        cError = debuglogOnError()
        log_BD("   [" + str(S.dlgName) + "] " + str(S.dlgNumber), cError, 1)
    finally:
        comicrust.progress(1.0, Trans(16))
        log_BD("\n" + Trans(17) + str(S.nRenamed), "", 0)
        log_BD(Trans(18) + str(S.nIgnored), "", 0)
        log_BD("============= " + _maintenant() + " =============", "\n\n", 0)
        debuglog(Trans(124), str(datetime.timedelta(seconds=int(time.monotonic() - TimeStart))))
        debuglog("=" * 25 + "- End! -" + "=" * 25 + "\n")
        flush_debuglog()
    if not stop():
        _bilan(nOrigBooks)
    return {"traites": S.nRenamed, "ignores": S.nIgnored}


def _scrape_lien(f, lien):
    """Lien direct (QuickScrape, rescrape) : série, revue ou album."""
    serieUrl = lien
    RetVal = serieUrl
    if "/serie-" in serieUrl or "/revue-" in serieUrl:
        if "__10000.html" not in serieUrl and "/revue-" not in serieUrl:
            serieUrl = serieUrl.lower().replace(".html", "__10000.html")
        RetVal = parseSerieInfo(f, serieUrl, True)
    if RetVal and "/revue-" not in serieUrl:
        RetVal = parseAlbumInfo(f, RetVal, S.dlgNumber, True)
    log_BD("[" + serieUrl + "]", Trans(13) if RetVal else Trans(14) + "\n", 1)
    return bool(RetVal)


# Liens reconnus par QuickScrape (aperçu sous le champ) : mêmes distinctions que
# QuickScrapeBD2 de l'original (« /serie- », « /revue- », sinon page d'album), complets ou
# relatifs (« serie-59-BD-Blacksad.html »).
LIEN_SERIE = r"(?i)(^|/)serie-\d+[^/]*\.html(#.*)?$"
LIEN_REVUE = r"(?i)(^|/)revue-[^/]+\.html(#.*)?$"
LIEN_ALBUM = r"(?i)(^|/)BD-[^/]*-\d+\.html(#.*)?$"


def _lien_recherche(f):
    """Recherche de la série du livre sur le site (bouton « Chercher » de QuickScrape)."""
    nom = S.dlgNameClean or S.dlgName or (f.Series if f is not None else "") or ""
    return S.base + "/search/tout?RechTexte=" + urllib.parse.quote(remove_accents(nom.strip().lower())) + \
        "&RechWhere=0"


def _type_lien(lien):
    """« album », « serie », « revue » ou None d'après l'adresse (mêmes motifs que l'aperçu
    sous le champ)."""
    for nom, motif in (("album", LIEN_ALBUM), ("serie", LIEN_SERIE), ("revue", LIEN_REVUE)):
        if re.search(motif, lien.split("?")[0]):
            return nom
    return None


def _apercu_lien(lien):
    """Aperçu d'un lien collé dans QuickScrape : ``(titre, octets de la couverture ou None,
    erreur ou None)``. La page est lue une fois et gardée : le scrape qui suit ne la
    redemande pas (même adresse que _scrape_lien) ; couverture en miniature du site."""
    url = GetFullURL(lien.strip())
    sorte = _type_lien(url)
    if sorte == "serie" and "__10000.html" not in url:
        url = url.lower().replace(".html", "__10000.html")
    page = _read_url(url, True, silencieux=True, garder=True)
    if not page:
        return None, None, _t("Page introuvable ou illisible (détails dans le journal de débogage).",
                              "Page not found or unreadable (details in the debug log).")
    m = PAGE_TITRE.search(page)
    titre = checkWebChar(strip_tags(m.group(1))).strip() if m else ""
    titre = PAGE_TITRE_FIN.sub("", titre).strip()
    couv = None
    if sorte != "revue":
        img = _couverture_page_serie(page) if sorte == "serie" else _couverture_page_album(page)
        couv = _vignette(_url_image(img)) if img else None
    return titre or _lien_court(url), couv, None


def DirectScrape(f=None, i=0, n=1):
    """Fenêtre « Scrape directement un lien » (DirectScrape de l'original : un champ, OK,
    Annuler) : lien collé, '' (OK sans lien) ou None (Annuler). Le portage ajoute le livre
    concerné, le bouton « Coller », le type de lien reconnu, un aperçu (titre et
    couverture de la page du lien), un bouton qui ouvre la recherche de la série sur le
    site, deux options pour ce livre et des exemples de liens. Entrée = OK."""
    livre = S.dlgName or "?"
    if S.dlgNumber:
        livre += _t(" – n° ", " – #") + S.dlgNumber
    if S.dlgAltNumber:
        livre += " (" + S.dlgAltNumber + ")"
    if f is not None and f.Title:
        livre += " – " + titlize(f.Title)
    fichier = os.path.basename(str(f.FilePath).replace("\\", "/")) if f is not None and f.FilePath else ""
    livre_ctl = [ui.label(livre, style="bold")]
    if fichier:
        livre_ctl.append(ui.label(fichier, style="weak"))
    nom_recherche = (S.dlgNameClean or S.dlgName or "?").strip()
    valeurs = {"lien": "", "vides": bool(C("ChampsVidesSeulement")), "edition": bool(C("PopUpEditionForm"))}
    apercu = None  # (lien, titre, couverture, erreur)
    while True:
        lien_ctl = [
            ui.text("lien", "", "", placeholder=URL_SITE + "/BD-…-12345.html", paste=True,
                    hints=[(LIEN_ALBUM, _t("Lien d'un album : ses infos seront lues", "Book link: its info will be read")),
                           (LIEN_SERIE, _t("Lien d'une série : l'album sera choisi dans la liste de la série",
                                           "Series link: the book will be picked from the series list")),
                           (LIEN_REVUE, _t("Lien d'une revue", "Magazine link"))],
                    hint_none=_t("Lien non reconnu (ni album, ni série, ni revue) : il sera lu comme une page "
                                 "d'album.", "Unrecognised link (not a book, series or magazine): it will be read "
                                             "as a book page.")),
            ui.columns(
                [ui.button("apercu", _t("👁 Aperçu du lien", "👁 Preview link"),
                           help=_t("Lit la page du lien (une seule fois : le scrape la réutilise) et montre son "
                                   "titre et sa couverture.", "Reads the linked page (once: the scrape reuses it) "
                                   "and shows its title and cover."))],
                [ui.button("chercher", _t("🔎 Chercher « %s » sur le site", "🔎 Search “%s” on the site")
                           % nom_recherche,
                           help=_t("Ouvre la recherche dans le navigateur : copiez-y le lien de l'album, puis "
                                   "« Coller ».", "Opens the search in the browser: copy the book link there, "
                                   "then “Paste”."))],
            ),
        ]
        if apercu is not None and apercu[0] == valeurs.get("lien", "").strip():
            _, titre_a, couv_a, erreur_a = apercu
            if erreur_a:
                lien_ctl.append(ui.label("⚠ " + erreur_a, style="warning"))
            else:
                infos = [ui.label(titre_a, style="bold"),
                         ui.label(_lien_court(GetFullURL(apercu[0])), style="weak")]
                if couv_a is None:
                    infos.append(ui.label(_t("(pas de couverture)", "(no cover)"), style="weak"))
                    lien_ctl.extend(infos)
                else:
                    lien_ctl.append(ui.columns([ui.image(couv_a, max_width=110, max_height=150)], infos,
                                               widths=[120, None]))
        controles = [
            ui.group(_t("Livre %d sur %d", "Book %d of %d") % (i + 1, n), livre_ctl),
            ui.group(Trans(102), lien_ctl),
            ui.group(_t("Liens acceptés (complets ou sans « https://www.bedetheque.com/ »)",
                        "Accepted links (full or without “https://www.bedetheque.com/”)"), [
                ui.label(_t("Album : …/BD-Blacksad-Tome-1-Quelque-part-entre-les-ombres-21.html",
                            "Book: …/BD-Blacksad-Tome-1-Quelque-part-entre-les-ombres-21.html"), style="weak"),
                ui.label(_t("Série : …/serie-59-BD-Blacksad.html (l'album est ensuite choisi dans la liste)",
                            "Series: …/serie-59-BD-Blacksad.html (the book is then picked from the list)"),
                         style="weak"),
                ui.label(_t("Revue : …/revue-Spirou.html", "Magazine: …/revue-Spirou.html"), style="weak"),
            ]),
            ui.group(_t("Options pour ce passage", "Options for this run"), [
                ui.checkbox("vides", _t("Ne remplir que les champs vides", "Only fill empty fields")),
                ui.checkbox("edition", _t("Choisir l'édition dans une liste quand l'album en a plusieurs",
                                          "Pick the edition from a list when the book has several")),
            ]),
        ]
        r = comicrust.form(Trans(103), controles, buttons=(Trans(92), Trans(93)), values=valeurs, width=820,
                           message=_t("OK sans lien ou Annuler : arrêter (les livres déjà traités restent dans "
                                      "l'aperçu).", "OK without a link or Cancel: stop (books already done stay "
                                      "in the preview)."))
        if r is None:
            return None
        bouton, valeurs = r[0], dict(r[1])
        # Options : pour la suite de ce passage seulement (réglages enregistrés inchangés).
        S.C["ChampsVidesSeulement"] = bool(valeurs.get("vides"))
        S.C["PopUpEditionForm"] = bool(valeurs.get("edition"))
        if bouton == "chercher":
            comicrust.open_url(_lien_recherche(f))
            continue
        if bouton == "apercu":
            lien = (valeurs.get("lien") or "").strip()
            if lien:
                comicrust.progress(None, _t("Aperçu du lien…", "Previewing link…"), detail=_lien_court(lien))
                apercu = (lien,) + _apercu_lien(lien)
                comicrust.progress(S.fraction, Trans(62), detail=S.detail)
            continue
        return (valeurs.get("lien") or "").strip()


#@Name QuickScrape BD2
#@Group Bedetheque Scraper 2
#@Menu QuickScrape (lien direct)
#@Hook Books
#@Key QuickScrapeBD2
#@Image bd2/bd2q.png
#@Description Bedetheque Scraper 2 avec un lien direct : pour chaque livre, collez l'adresse de l'album
#@Description (ou de la série, de la revue) sur www.bedetheque.com.
def QuickScrapeBD2(books):
    if not _initialiser():
        return None
    S.RenameSeries = False
    if not books:
        comicrust.message(Trans(2) + "\n" + Trans(1))
        return None
    S.nRenamed = S.nIgnored = 0
    n = len(books)
    log_BD(Trans(7) + str(n) + Trans(8), "\n============ " + _maintenant() + " ===========", 0)
    try:
        for i, book in enumerate(books):
            if stop():
                break
            f = Fiche(book)
            _preparer(book, r".,\\/-")
            S.fraction = i / max(n, 1)
            S.detail = S.dlgName + if_else(S.dlgNumber != "", " - " + S.dlgNumber, " ") + \
                if_else(S.dlgAltNumber == "", "", " AltNo.[" + S.dlgAltNumber + "]") + " - " + titlize(f.Title)
            comicrust.progress(S.fraction, Trans(62), detail=S.detail)
            lien = DirectScrape(f, i, n)
            if not lien:
                break
            debuglog(Trans(104), lien)
            # Erreur imprévue sur ce lien : livre ignoré (journal), on passe au suivant.
            try:
                ok = _scrape_lien(f, GetFullURL(lien))
                f.appliquer(C("ChampsVidesSeulement"))
                _montrer_couverture()
            except Exception:
                cError = debuglogOnError()
                log_BD("   [" + lien + "]", cError, 1)
                ok = False
            if ok:
                S.nRenamed += 1
            else:
                S.nIgnored += 1
    except Exception:
        cError = debuglogOnError()
        log_BD("   [error]", cError, 1)
    finally:
        comicrust.progress(1.0, Trans(16))
        log_BD("\n" + Trans(17) + str(S.nRenamed), "", 0)
        log_BD(Trans(18) + str(S.nIgnored), "", 0)
        flush_debuglog()
    return {"traites": S.nRenamed, "ignores": S.nIgnored}


# ---------------------------------------------------------------------------------------
# Réglages (BDConfigForm)
# ---------------------------------------------------------------------------------------

def _valeurs_formulaire(cfg):
    v = {k: cfg[k] for k in DEFAUTS if k not in ("url_base", "dossier_journaux")}
    v["Donnees"] = [cle for cle, reglage, _ in DONNEES if cfg[reglage]]
    v["ChoixUtilisateur"] = "0" if cfg["CBStop"] == "0" else "1"
    v["ChoixAutoEdition"] = not cfg["PopUpEditionForm"]
    v["ResumePremierTome"] = not cfg["SerieResumeEverywhere"]
    for k in ("TIMEOUT", "TIMEOUTS", "TIMEPOPUP", "PadNumber"):
        v[k] = _entier(cfg[k], _entier(DEFAUTS[k]))
    v["RENLOGMAX"] = round(cfg["RENLOGMAX"] / (1024 * 1024), 2)
    v["DBGLOGMAX"] = round(cfg["DBGLOGMAX"] / (1024 * 1024), 2)
    return v


def _depuis_formulaire(v, cfg):
    """Réglages d'après les valeurs du formulaire (button_Click de l'original)."""
    out = dict(cfg)
    for k in ("SHOWRENLOG", "SHOWDBGLOG", "DBGONOFF", "ShortWebLink", "CBDefault", "CBRescrape",
              "use_cloudscraper", "COUNTOF", "COUNTFINIE", "TITLEIT", "FORMATARTICLES", "ONESHOTFORMAT",
              "AlwaysChooseSerie", "AcceptGenericArtists", "ChampsVidesSeulement", "SerieResumeSiAlbumVide"):
        out[k] = bool(v.get(k))
    out["LANGENFR"] = "EN" if v.get("LANGENFR") == "EN" else "FR"
    out["TBTags"] = str(v.get("TBTags") or "")
    out["ARTICLES"] = str(v.get("ARTICLES") or "")
    out["SUBPATT"] = str(v.get("SUBPATT") or "")
    coches = set(v.get("Donnees") or [])
    for cle, reglage, _ in DONNEES:
        out[reglage] = cle in coches
    out["CBFormat"] = "Format" in coches and not out["ONESHOTFORMAT"]
    if v.get("ChoixUtilisateur") == "1":
        # « 2 » (ancienne fermeture automatique) est gardé tel quel pour ComicRack, mais
        # n'a plus d'effet dans ComicRust : la fenêtre de choix attend toujours.
        out["CBStop"] = "2" if cfg.get("CBStop") == "2" else "1"
    else:
        out["CBStop"] = "0"
    out["PopUpEditionForm"] = not v.get("ChoixAutoEdition")
    out["SerieResumeEverywhere"] = not v.get("ResumePremierTome")

    def nombre(cle):
        try:
            return int(float(v.get(cle)))
        except (TypeError, ValueError):
            return -1

    def positif(cle, defaut):
        n = nombre(cle)
        return str(n) if n > 0 else defaut

    out["TIMEOUT"] = positif("TIMEOUT", "1000")
    out["TIMEOUTS"] = positif("TIMEOUTS", "7")
    out["TIMEPOPUP"] = positif("TIMEPOPUP", "30")
    out["PadNumber"] = str(nombre("PadNumber")) if nombre("PadNumber") >= 0 else "0"
    for k in ("RENLOGMAX", "DBGLOGMAX"):
        try:
            mo = float(v.get(k))
        except (TypeError, ValueError):
            continue
        # Valeur affichée inchangée : la taille exacte est gardée (20000 octets restent
        # 20000, au lieu de 0,02 Mo × 1 048 576 = 20971 comme dans l'original).
        if round(cfg[k] / (1024 * 1024), 2) != round(mo, 2):
            out[k] = int(mo * 1024 * 1024)
    def entier(cle):
        try:
            return int(float(v.get(cle)))
        except (TypeError, ValueError):
            return cfg[cle]

    out["TailleVignettes"] = min(320, max(48, entier("TailleVignettes")))
    out["VignettesSeries"] = bool(v.get("VignettesSeries"))
    out["NbVignettesSeries"] = min(MAX_PAGES_SERIES, max(1, entier("NbVignettesSeries")))
    return out


def BDConfigForm(valeurs):
    """Formulaire à trois onglets de l'original (Préférences, Données, Logging), mêmes
    options, regroupées en cadres titrés ; options du portage à part (« ComicRust »)."""
    en = S.C["LANGENFR"] == "EN"
    importer = "Import settings from ComicRack…" if en else "Importer les réglages de ComicRack…"
    vides = ("Only fill empty fields (ComicRust)" if en
             else "Ne remplacer que les champs vides (ajout ComicRust)")
    preferences = [
        ui.group(_t("Langue et noms", "Language and names"), [
            ui.radio("LANGENFR", Trans(112), [("FR", "Français"), ("EN", "English")], horizontal=True,
                     help=_t("Langue des fenêtres du script et du libellé « Info édition » ajouté au résumé.",
                             "Language of the script windows and of the “Edition info” label added to the "
                             "summary.")),
            ui.checkbox("FORMATARTICLES", Trans(144)),
            ui.text("ARTICLES", Trans(109), enabled_if="FORMATARTICLES"),
            ui.checkbox("TITLEIT", Trans(127)),
        ]),
        ui.group(Trans(141), [
            ui.radio("ChoixUtilisateur", "", [("0", Trans(45)), ("1", Trans(46))]),
            ui.checkbox("AlwaysChooseSerie", Trans(151)),
            ui.checkbox("ChoixAutoEdition", Trans(147)),
        ]),
        ui.group(_t("Traitement", "Processing"), [
            ui.number("TIMEOUTS", Trans(129), 7, min=1, max=999),
            ui.number("TIMEOUT", Trans(128), 1000, min=1, max=1000000),
            ui.checkbox("CBRescrape", Trans(137)),
            ui.checkbox("use_cloudscraper", Trans(152),
                        help=_t("Module « cloudscraper » (et ses dépendances) à copier dans scripts\\lib.",
                                "Copy the “cloudscraper” module (and its dependencies) into scripts\\lib.")),
        ]),
        ui.group(_t("Fenêtres de choix (ComicRust)", "Choice windows (ComicRust)"), [
            ui.number("TailleVignettes", _t("Hauteur des couvertures (pixels)", "Cover height (pixels)"), 150,
                      min=48, max=320, step=4,
                      help=_t("Aussi réglable dans la fenêtre de choix (curseur « Taille »).",
                              "Can also be changed in the choice window (“Size” slider).")),
            ui.checkbox("VignettesSeries", _t("Couvertures des séries : lire la page des premières séries proposées",
                                              "Series covers: read the page of the first proposed series"),
                        help=_t("Les résultats de recherche du site n'ont pas de couverture : la fenêtre s'ouvre "
                                "tout de suite et la page des premières séries est lue pendant ce temps (une page à "
                                "la fois, une seconde au moins entre deux pages ; les autres séries au survol). "
                                "Couvertures gardées dans data\\bedetheque\\cache : une série déjà vue n'est pas "
                                "relue.",
                                "The site's search results have no cover: the window opens at once and the page of "
                                "the first series is read meanwhile (one page at a time, at least one second "
                                "between pages; other series on hover). Covers are kept in data\\bedetheque\\cache: "
                                "a series already seen is not read again.")),
            ui.number("NbVignettesSeries", _t("Nombre de séries", "Number of series"), 6, min=1,
                      max=MAX_PAGES_SERIES, enabled_if="VignettesSeries"),
        ]),
    ]
    donnees = [
        ui.columns(
            [ui.multichoice("Donnees", _t("Champs à récupérer", "Fields to scrape"),
                            [(cle, Trans(n)) for cle, _, n in DONNEES], height=330)],
            [ui.label(_t("Options", "Options"), style="bold"),
             ui.checkbox("ONESHOTFORMAT", Trans(150)),
             ui.checkbox("CBDefault", Trans(136)),
             ui.checkbox("COUNTOF", Trans(110)),
             ui.checkbox("COUNTFINIE", Trans(126)),
             ui.checkbox("ResumePremierTome", Trans(149)),
             ui.checkbox("SerieResumeSiAlbumVide",
                         _t("Utiliser le résumé de la série si l'album n'en a pas (pour tous les tomes)",
                            "Use the series summary if the album has none (for every volume)"),
                         help=_t("Indépendant de « Résumé de la série sur le 1er tome seulement » : un album "
                                 "sans résumé reçoit celui de la série, quel que soit son tome.",
                                 "Independent of “Series' synopsis on 1st comic book only”: an album without a "
                                 "summary gets the series summary, whatever its volume.")),
             ui.checkbox("ShortWebLink", Trans(48)),
             ui.checkbox("AcceptGenericArtists", Trans(74)),
             ui.separator(),
             ui.checkbox("ChampsVidesSeulement", vides)],
        ),
        ui.group("", [
            ui.text("TBTags", Trans(91), help="« DEL » : vide les étiquettes" if not en else "“DEL”: clear tags",
                    placeholder=_t("vide = étiquettes inchangées ; DEL = les effacer",
                                   "empty = tags unchanged; DEL = clear them")),
            ui.text("SUBPATT", Trans(37)),
            ui.number("PadNumber", Trans(148), 0, min=0, max=9),
        ]),
    ]
    logging_ = [
        ui.group("", [
            ui.checkbox("SHOWRENLOG", Trans(66)),
            ui.checkbox("DBGONOFF", Trans(68)),
            ui.checkbox("SHOWDBGLOG", Trans(67)),
            ui.number("RENLOGMAX", Trans(70), 0.01, min=0.01, max=100, step=0.01, decimals=2),
            ui.number("DBGLOGMAX", Trans(69), 0.01, min=0.01, max=100, step=0.01, decimals=2),
        ]),
        ui.label("%s : %s" % ("Folder" if en else "Dossier", S.journaux.dossier), style="weak"),
    ]
    return comicrust.form("Bedetheque Scraper 2", [
        ui.tabs([(Trans(95), preferences), (Trans(96), donnees), (Trans(47), logging_)]),
        ui.button("importer", importer,
                  help=_t("App.Config du dossier du script dans ComicRack", "App.Config from the script folder in "
                                                                             "ComicRack")),
        ui.label("Version " + VERSION + " (c) 2021 kiwi13 & maforget — portage Python 3 pour ComicRust",
                 style="small"),
    ], buttons=(Trans(92), Trans(93)), values=valeurs, width=840, label_width=360)


def _demander_fichier():
    en = S.C["LANGENFR"] == "EN"
    r = comicrust.form("Bedetheque Scraper 2", [
        ui.label("App.Config of Bedetheque Scraper 2 for ComicRack (script folder, e.g. "
                 "%AppData%\\cYo\\ComicRack\\Scripts\\…)" if en else
                 "Fichier App.Config de Bedetheque Scraper 2 pour ComicRack (dossier du script, par ex. "
                 "%AppData%\\cYo\\ComicRack\\Scripts\\…)"),
        ui.file("fichier", "App.Config", "", filters=[("App.Config", ["config", "xml"])], required=True),
    ], buttons=(Trans(92), Trans(93)), width=640)
    if r is None:
        return None
    return (r[1].get("fichier") or "").strip() or None


def _configurer():
    S.__init__()
    if not LoadSetting():
        return None
    valeurs = _valeurs_formulaire(S.C)
    while True:
        r = BDConfigForm(valeurs)
        if r is None:
            return None
        bouton, v = r
        if bouton == "importer":
            # Reprend la saisie en cours, puis le contenu du fichier choisi.
            S.C = _depuis_formulaire(v, S.C)
            chemin = _demander_fichier()
            if chemin:
                try:
                    lus = lire_app_config(chemin)
                except (OSError, ET.ParseError, ValueError) as e:
                    comicrust.message("%s\n%s : %s" % (Trans(2), chemin, e))
                else:
                    S.C.update(lus)
                    S.mots = Translate()
                    comicrust.log("%d réglage(s) importé(s) de %s" % (len(lus), chemin))
            valeurs = _valeurs_formulaire(S.C)
            continue
        S.C = _depuis_formulaire(v, S.C)
        SaveSetting()
        return {k: S.C[k] for k in DEFAUTS}


#@Name Configurer BD2
#@Group Bedetheque Scraper 2
#@Menu Réglages…
#@Hook ConfigScript
#@Key Bedetheque2Config
#@Image bd2/bd2.png
#@Description Réglages de Bedetheque Scraper 2 (Préférences, Données, Logging), import des réglages de
#@Description ComicRack (App.Config).
def ConfigureBD2Quick():
    return _configurer()


# ---------------------------------------------------------------------------------------
# Test du site (« Bedetheque Scraper 2 – tester le site »)
# ---------------------------------------------------------------------------------------

def _court(v, n=70):
    v = " ".join(str(v).split())
    return v if len(v) <= n else v[:n - 1] + "…"


def _champs_album(page, url):
    """Champs de la page d'album de référence : liste de (libellé, valeur ou '')."""
    editions = list(ALBUM_EDITIONS.finditer(page))
    e = editions[0] if editions else None
    info = e.group("infos") if e else ""
    tome = ALBUM_TOME.search(page)
    numero = ((tome.group(1) or "").strip() or checkWebChar((tome.group(2) or "").strip())) if tome else ""
    entete = ALBUM_SERIE_ENTETE.search(page)
    editeur = ALBUM_EDITEUR.search(info)
    depot = _mois_annee(ALBUM_DEPOT.search(info))
    taille = ALBUM_TAILLE.search(info)
    isbn = ALBUM_ISBN.search(info)
    note = ALBUM_EVAL.search(page)
    return [
        (_t("Titre", "Title"), checkWebChar(e.group("titre").strip()) if e else ""),
        (_t("Série", "Series"), checkWebChar(entete.group(1).strip()) if entete else ""),
        (_t("Numéro", "Number"), numero),
        (_t("Scénariste", "Writer"),
         getGenericBookArtists([ALBUM_SCENAR_MULTI_AUTHOR, ALBUM_STORYBOARD_MULTI_AUTHOR], info, "Test")),
        (_t("Dessinateur", "Penciller"), getGenericBookArtists([ALBUM_DESSIN_MULTI_AUTHOR], info, "Test")),
        (_t("Coloriste", "Colorist"), getGenericBookArtists([ALBUM_COLOR_MULTI_AUTHOR], info, "Test")),
        (_t("Éditeur", "Publisher"), parseName(strip_tags(editeur.group(1))) if editeur else ""),
        (_t("Dépôt légal", "Legal deposit"),
         ("%02d/%d" % depot if depot[0] > 0 else str(depot[1])) if depot[1] > 0 else ""),
        (_t("Format", "Format"), checkWebChar(strip_tags(taille.group(1))).strip() if taille else ""),
        ("ISBN", checkWebChar(strip_tags(isbn.group(1))).strip() if isbn else ""),
        (_t("Évaluation", "Rating"), note.group(1).strip() if note else ""),
        (_t("Couverture", "Cover"), e.group("couv").strip() if e else ""),
    ]


def _champs_serie(page):
    """Champs de la page de la série de référence."""
    nom = SERIE_QSERIE.search(page)
    genre = SERIE_GENRE.search(page)
    parution = SERIE_STATUS.search(page)
    langue = SERIE_LANGUE.search(page)
    resume = SERIE_RESUME.search(checkWebChar(page.replace("\r\n", "")))
    albums = list(SERIE_ALBUMS.finditer(page))
    nombre = 0
    liste = SERIE_COUNT_REAL.search(page)
    for numof in SERIE_COUNTOF.finditer(liste.group(1) if liste else ""):
        v = numof.group(1).strip()
        if isnumeric(v):
            nombre = max(nombre, int(float(v)))
    return [
        (_t("Nom de la série", "Series name"), checkWebChar(nom.group(1).strip()) if nom else ""),
        (_t("Genre", "Genre"), checkWebChar(genre.group(1).strip()) if genre else ""),
        (_t("Parution", "Status"), checkWebChar(parution.group(1).strip()) if parution else ""),
        (_t("Langue", "Language"), langue.group(1).strip() if langue else ""),
        (_t("Résumé de la série", "Series summary"), strip_tags(resume.group(1)).strip() if resume else ""),
        (_t("Liste des albums", "Album list"),
         _t("%d albums (1er : %s)", "%d albums (1st: %s)") % (len(albums), checkWebChar(albums[0].group("title")))
         if albums else ""),
        (_t("Nombre d'albums", "Album count"), str(nombre) if nombre else ""),
    ]


def _pause_test(pause):
    """Pause entre deux pages du test : celle du script entre deux albums (TIMEOUTS)."""
    if pause <= 0:
        return
    comicrust.progress(None, Trans(140).replace("%%", str(pause)))
    for _ in range(20 * pause):
        time.sleep(0.05)
        if stop():
            break


def tester_site():
    """Lit l'album de référence (motifs.json, « reference »), son résumé et sa série ;
    renvoie ``(rapport, conclusion, manquants, illisibles)``."""
    try:
        pause = max(0, int(float(C("TIMEOUTS"))))
    except ValueError:
        pause = 7
    ref = S.motifs["reference"]
    ok, ko, absent = "✔", "✖", "⚠"
    # Champs souvent absents des pages (album sans coloriste ni résumé) : leur absence est
    # signalée sans conclure que le site a changé.
    facultatifs = {_t("Coloriste", "Colorist"), _t("Résumé de l'album", "Album summary")}
    lignes = [
        _t("Test du site Bedetheque — ", "Bedetheque site test — ") + _maintenant(),
        _t("Site : ", "Site: ") + S.base,
        _t("Motifs : version ", "Patterns: version ") + _version_motifs() + " (" + " + ".join(S.motifs["sources"]) + ")",
    ]
    if S.motifs.get("corriges"):
        lignes.append(_t("Motifs corrigés par les fichiers : ", "Patterns changed by the files: ")
                      + ", ".join(S.motifs["corriges"]))
    for a in S.motifs.get("avertissements") or []:
        lignes.append("! " + a)
    manquants, illisibles = [], []

    def section(titre, url, champs, erreur):
        lignes.append("")
        lignes.append(titre + " : " + url)
        if erreur:
            lignes.append("  " + ko + " " + _t("page non lue : ", "page not read: ") + erreur)
            illisibles.append(url)
        for libelle, valeur in champs:
            if valeur:
                lignes.append("  %s %s : %s" % (ok, libelle, _court(valeur)))
            elif libelle in facultatifs:
                lignes.append("  %s %s : %s" % (absent, libelle, _t("absent de la page (facultatif)",
                                                                    "not on the page (optional)")))
            else:
                lignes.append("  %s %s : %s" % (ko, libelle, _t("non trouvé", "not found")))
                manquants.append(libelle)

    def lire(url):
        page = _read_url(url, True, silencieux=True)
        return page, (None if page else _t("introuvable ou illisible (détails dans le journal de débogage)",
                                           "not found or unreadable (details in the debug log)"))

    # Album, puis son résumé (comme pendant la recherche, sans pause entre les deux).
    url_album = GetFullURL(ref["album"])
    comicrust.progress(0.1, _t("Lecture de l'album de référence…", "Reading the reference album…"), detail=url_album)
    page, erreur = lire(url_album)
    champs = _champs_album(page, url_album) if page else [(n, "") for n, _ in _champs_album("", url_album)]
    resume = ""
    m = re.search(r"-(\d+)\.html", url_album)
    if page and m and not stop():
        resume = strip_tags(checkWebChar(_read_url("ajax/resume/album/" + m.group(1), False, silencieux=True))).strip()
    champs.insert(-1, (_t("Résumé de l'album", "Album summary"), resume))
    section(_t("Album de référence", "Reference album"), url_album, champs, erreur)

    # Série : après la pause du script entre deux albums.
    url_serie = GetFullURL(ref["serie"])
    if "__10000.html" not in url_serie:
        url_serie = url_serie.lower().replace(".html", "__10000.html")
    if not stop():
        _pause_test(pause)
    if not stop():
        comicrust.progress(0.6, _t("Lecture de la série…", "Reading the series…"), detail=url_serie)
        page, erreur = lire(url_serie)
    else:
        page, erreur = "", _t("arrêté", "stopped")
    section(_t("Série", "Series"), url_serie, _champs_serie(page) if page else
            [(n, "") for n, _ in _champs_serie("")], erreur)

    # Recherche de la série par son nom : les deux chemins utilisés par le scraper (page de la
    # lettre, puis recherche du site), avec le nom de la série de référence.
    nom_serie = next((v for n, v in _champs_serie(page) if v and n == _t("Nom de la série", "Series name")), "") if page else ""
    if nom_serie and not stop():
        _pause_test(pause)
    if nom_serie and not stop():
        comicrust.progress(0.8, _t("Recherche de la série…", "Searching the series…"), detail=nom_serie)
        lettre = remove_accents(nom_serie[0]).lower()
        lettre = lettre if re.match("[a-z]", lettre) else "0"
        url_lettre = GetFullURL("/bandes_dessinees_" + lettre + ".html")
        page_l, err_l = lire(url_lettre)
        trouve_l = gabarit("SERIE_URL_PATTERN", checkRegExp(nom_serie)).search(page_l) if page_l else None
        _pause_test(pause)
        url_rech = GetFullURL("/search/tout?RechTexte=" + urllib.parse.quote(remove_accents(nom_serie.lower()), safe="")
                              + "&RechWhere=7")
        page_r, err_r = lire(url_rech) if not stop() else ("", _t("arrêté", "stopped"))
        resultats = [checkWebChar(strip_tags(m.group(2))) for m in
                     gabarit("SERIE_LIST_PATTERN", re.escape(S.base)).finditer(page_r)] if page_r else []
        lignes.append("")
        lignes.append(_t("Recherche de la série « %s »", "Search for the series “%s”") % nom_serie)
        for titre, url, err, valeur in (
                (_t("Page de la lettre", "Letter page"), url_lettre, err_l,
                 trouve_l.group(1) if trouve_l else ""),
                (_t("Résultats de la recherche", "Search results"), url_rech, err_r,
                 _t("%d série(s) : %s", "%d series: %s") % (len(resultats), ", ".join(resultats[:3])) if resultats else "")):
            lignes.append("  " + titre + " : " + url)
            if err:
                lignes.append("    " + ko + " " + _t("page non lue : ", "page not read: ") + err)
                illisibles.append(url)
            elif valeur:
                lignes.append("    %s %s" % (ok, _court(valeur)))
            else:
                lignes.append("    %s %s" % (ko, _t("non trouvé", "not found")))
                manquants.append(titre)

    lignes.append("")
    if illisibles:
        conclusion = _t("Le site n'a pas pu être lu (%d page(s)) : vérifie la connexion et l'adresse du site, puis "
                        "relance le test.", "The site could not be read (%d page(s)): check the connection and the "
                        "site address, then run the test again.") % len(illisibles)
    elif not manquants:
        conclusion = _t("Tout est trouvé : les motifs sont à jour.", "Everything was found: the patterns are up to date.")
    else:
        conclusion = _t("%d champ(s) ne sont plus trouvés : le site a changé. Signale-le avec ce rapport (ou corrige "
                        "data\\bedetheque\\motifs.json, voir scripts.md).",
                        "%d field(s) are no longer found: the site has changed. Report it with this report (or fix "
                        "data\\bedetheque\\motifs.json, see scripts.md).") % len(manquants)
    lignes.append(_t("Conclusion : ", "Conclusion: ") + conclusion)
    debuglog("Test du site :\n" + "\n".join(lignes))
    return "\n".join(lignes), conclusion, manquants, illisibles


#@Name Bedetheque Scraper 2 – tester le site
#@Group Bedetheque Scraper 2
#@Menu Tester le site
#@Hook Library
#@Key TesterBD2
#@Image bd2/bd2.png
#@Description Lit un album de référence (Blacksad tome 1, modifiable dans motifs.json) et sa série sur
#@Description www.bedetheque.com et vérifie que chaque champ est encore trouvé : rapport ✔/✖ à copier
#@Description pour signaler un changement du site. Ne modifie aucun livre.
def TesterBD2(books):
    if not _initialiser():
        return None
    try:
        rapport, conclusion, manquants, illisibles = tester_site()
    finally:
        comicrust.progress(1.0, Trans(16))
        flush_debuglog()
    if stop():
        return None
    copier = _t("Copier le rapport", "Copy the report")
    fermer = _t("Fermer", "Close")
    message = None
    while True:
        r = comicrust.form(_t("Tester Bedetheque", "Test Bedetheque"), [
            ui.label(conclusion),
            ui.textarea("rapport", "", rapport, rows=24),
        ], buttons=(copier, fermer), cancel=fermer, message=message, width=780)
        if r is None or r[0] != copier:
            break
        if comicrust.clipboard_set(rapport):
            message = _t("Rapport copié dans le presse-papiers.", "Report copied to the clipboard.")
        else:
            message = _t("Copie impossible : sélectionnez le texte du rapport.", "Copy failed: select the report text.")
    return {"trouves": not manquants and not illisibles, "manquants": manquants, "pages_non_lues": len(illisibles),
            "motifs": S.motifs["version"]}
