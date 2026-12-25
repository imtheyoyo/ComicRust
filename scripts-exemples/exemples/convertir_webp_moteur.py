# -*- coding: utf-8 -*-
"""Moteur de « Convertir en WebP » (script d'exemple fourni avec ComicRust).

Module pur Python, sans ``comicrust`` : testable seul. Le script ``convertir_webp.py`` en fait
un menu ; ce module ne connaît que des chemins de fichiers.

Ce que fait :func:`convertir_cbz` sur une archive CBZ (zip) :

- chaque page PNG / JPEG / BMP / TIFF est convertie en WebP (qualité réglable, ou sans perte),
  éventuellement réduite (taille maximale du plus grand côté) ;
- une page déjà en WebP est par défaut **recopiée sans modification** (octets identiques) ; avec
  ``recompresser_webp=True`` elle passe par la conversion comme les autres (et garde son original
  si le résultat n'est pas plus léger). :func:`analyser_webp` compte ces pages avant de décider ;
- un CBZ dont toutes les pages sont déjà en WebP, en mode « conserver », est ignoré sans être lu
  en entier ni réécrit (``ignore`` = « déjà en WebP ») ;
- un GIF (peut être animé), un format inconnu et toute
  entrée qui n'est pas une image (``ComicInfo.xml``, ``.nomedia``…) sont recopiés tels quels ;
- une page dont le WebP serait **plus lourd** que l'original garde son original ;
- l'ordre des entrées et leur nom sont gardés ; seule l'extension des pages converties devient
  ``.webp`` (sauf si une entrée du même nom existe déjà : la page reste alors telle quelle) ;
- ``ComicInfo.xml`` est recopié octet pour octet, sauf les attributs ``ImageSize``,
  ``ImageWidth`` et ``ImageHeight`` des éléments ``<Page>`` des pages converties, remis en accord
  avec les nouvelles images (la fiche des pages reste cohérente avec le fichier) ;
- nouvelle archive écrite à côté sous un nom temporaire, vérifiée, puis substituée
  atomiquement (``os.replace``) : **l'original n'est jamais perdu** en cas d'erreur ; une copie
  de l'original peut être gardée dans un sous-dossier de sauvegarde ;
- si rien n'est gagné (aucune page convertie), le fichier n'est pas réécrit.

Dépendance : Pillow avec la prise en charge de WebP (``DependanceManquante`` sinon).
"""

import io
import os
import re
import shutil
import stat
import tempfile
import zipfile

# Extensions converties. Le GIF est volontairement absent (animation possible).
EXTENSIONS_CONVERTIES = (".png", ".jpg", ".jpeg", ".bmp", ".tif", ".tiff")
# Toutes les extensions de pages (pour numéroter les pages comme ComicInfo.xml).
EXTENSIONS_PAGES = EXTENSIONS_CONVERTIES + (".gif", ".webp", ".avif", ".jxl")
SOUS_DOSSIER_DEFAUT = "Originaux-avant-WebP"
COMMANDE_PILLOW = 'py -3.13 -m pip install Pillow --target "<dossier de ComicRust>\\scripts\\lib"'


class DependanceManquante(Exception):
    """Pillow absent, ou compilé sans WebP."""


class ConversionImpossible(Exception):
    """Archive illisible ou non écrivable ; l'original est intact."""


def charger_pillow():
    """Renvoie le module ``PIL.Image`` ou lève :class:`DependanceManquante` (message clair)."""
    try:
        from PIL import Image, features
    except ImportError:
        if os.environ.get("COMICRUST_SCRIPTS_LIB"):  # version Docker : fourni par l'image
            raise DependanceManquante("Pillow manque dans cette image Docker de ComicRust : signalez-le.")
        raise DependanceManquante(
            "Pillow n'est pas installé. Il n'est pas fourni avec ComicRust : installez Python 3.13 "
            "pour Windows puis, dans une invite de commandes, exécutez :\n  %s\n(ou copiez le "
            "dossier « PIL » d'un Pillow pour Python 3.13 dans scripts\\lib)." % COMMANDE_PILLOW)
    if not features.check("webp"):
        if os.environ.get("COMICRUST_SCRIPTS_LIB"):
            raise DependanceManquante("Le Pillow employé ne sait pas écrire du WebP : retirez le vôtre du dossier "
                                      "« lib » des scripts, l'image Docker en fournit un.")
        raise DependanceManquante(
            "Cette version de Pillow ne sait pas écrire du WebP. Réinstallez-la avec :\n  %s" % COMMANDE_PILLOW)
    return Image


def _extension(nom):
    return os.path.splitext(nom)[1].lower()


def _est_page(nom):
    return _extension(nom) in EXTENSIONS_PAGES and not nom.endswith("/")


def _cle_naturelle(nom):
    return [int(t) if t.isdigit() else t.casefold() for t in re.split(r"(\d+)", nom)]


def analyser_webp(source):
    """Compte les pages d'un CBZ : renvoie ``(pages_webp, pages)``. Lecture de la liste des
    entrées seulement (rien n'est décompressé). Archive illisible : ``(0, 0)``."""
    try:
        with zipfile.ZipFile(source) as z:
            pages = [i.filename for i in z.infolist() if not i.is_dir() and _est_page(i.filename)]
    except (OSError, zipfile.BadZipFile):
        return 0, 0
    return sum(1 for n in pages if _extension(n) == ".webp"), len(pages)


def convertir_image(octets, ext, Image, qualite=80, sans_perte=False, taille_max=0):
    """Convertit une image en WebP. Renvoie ``(webp, largeur, hauteur)`` ou ``None`` si l'image
    ne doit pas être convertie (animée, illisible)."""
    try:
        with Image.open(io.BytesIO(octets)) as im:
            if getattr(im, "n_frames", 1) > 1:
                return None
            im.load()
            profil = im.info.get("icc_profile")
            if im.mode in ("P", "PA"):
                im = im.convert("RGBA" if ("transparency" in im.info or im.mode == "PA") else "RGB")
            elif im.mode in ("LA", "La"):
                im = im.convert("RGBA")
            elif im.mode in ("1", "I", "I;16", "F", "CMYK", "YCbCr", "LAB", "HSV"):
                im = im.convert("RGB")
            if taille_max and max(im.size) > taille_max:
                rapport = taille_max / float(max(im.size))
                im = im.resize((max(1, round(im.width * rapport)), max(1, round(im.height * rapport))),
                               Image.LANCZOS)
            sortie = io.BytesIO()
            options = {"lossless": True} if sans_perte else {"quality": int(qualite)}
            if profil:
                options["icc_profile"] = profil
            im.save(sortie, "WEBP", method=4, **options)
            return sortie.getvalue(), im.width, im.height
    except Exception:  # image illisible : page recopiée telle quelle
        return None


def _maj_comicinfo(octets, pages):
    """Met à jour ``ImageSize`` / ``ImageWidth`` / ``ImageHeight`` des ``<Page>`` de
    ``ComicInfo.xml`` pour les pages converties. ``pages`` : {index: (taille, largeur, hauteur)}.
    Le reste du fichier est conservé tel quel ; sans correspondance, le fichier n'est pas touché."""
    if not pages:
        return octets
    bom = octets.startswith(b"\xef\xbb\xbf")
    try:
        texte = octets[3:].decode("utf-8") if bom else octets.decode("utf-8")
    except UnicodeDecodeError:
        return octets

    def attribut(balise, nom, valeur):
        motif = re.compile(r'(\b%s\s*=\s*)(["\'])[^"\']*\2' % nom)
        if motif.search(balise):
            return motif.sub(lambda m: "%s%s%s%s" % (m.group(1), m.group(2), valeur, m.group(2)), balise, count=1)
        return balise  # attribut absent : pas ajouté (on ne réécrit que ce qui existait)

    def balise_page(m):
        balise = m.group(0)
        idx = re.search(r'\bImage\s*=\s*["\'](\d+)["\']', balise)
        if not idx or int(idx.group(1)) not in pages:
            return balise
        taille, largeur, hauteur = pages[int(idx.group(1))]
        balise = attribut(balise, "ImageSize", taille)
        balise = attribut(balise, "ImageWidth", largeur)
        return attribut(balise, "ImageHeight", hauteur)

    neuf = re.sub(r"<Page\b[^>]*>", balise_page, texte)
    if neuf == texte:
        return octets
    return (b"\xef\xbb\xbf" if bom else b"") + neuf.encode("utf-8")


def _comme(fd, modele):
    """Donne au fichier ou dossier ouvert ``fd`` les droits et le groupe de ``modele`` (``os.stat``). Par le
    descripteur : la version Docker rend ``os.chmod`` sur un chemin sans effet. Sans objet sous Windows."""
    if os.name == "nt":
        return
    try:
        os.fchown(fd, -1, modele.st_gid)
    except OSError:
        pass  # groupe dont le compte n'est pas membre : le groupe par défaut reste
    try:
        os.fchmod(fd, stat.S_IMODE(modele.st_mode) & 0o777)
    except OSError:
        pass  # partage réseau sans droits Unix


def _comme_chemin(chemin, modele):
    if os.name == "nt":
        return
    try:
        fd = os.open(chemin, os.O_RDONLY)
    except OSError:
        return
    try:
        _comme(fd, modele)
    finally:
        os.close(fd)


def _nom_libre(dossier, nom):
    base, ext = os.path.splitext(nom)
    chemin = os.path.join(dossier, nom)
    n = 2
    while os.path.exists(chemin):
        chemin = os.path.join(dossier, "%s (%d)%s" % (base, n, ext))
        n += 1
    return chemin


def convertir_cbz(source, qualite=80, sans_perte=False, taille_max=0, sauvegarde=None, annule=None,
                  recompresser_webp=False):
    """Convertit en WebP les pages du CBZ ``source`` (réécrit en place, atomiquement).

    ``sauvegarde`` : nom d'un sous-dossier (à côté du fichier) où garder l'original, ou ``None``.
    ``annule`` : fonction sans argument, vraie pour arrêter (l'original reste intact).
    ``recompresser_webp`` : ``False`` (défaut) recopie les pages déjà en WebP telles quelles ;
    ``True`` les convertit de nouveau (perte de qualité supplémentaire en mode avec perte).
    Renvoie un dictionnaire : ``convertis``, ``deja_webp`` (pages WebP recopiées sans modification), ``gardes`` (WebP plus lourd, gardés en
    format d'origine), ``ignores`` (illisibles, animés, conflit de nom), ``avant`` / ``apres``
    (octets), ``recompresses`` (pages déjà en WebP effectivement recompressées, comptées aussi dans
    ``convertis``), ``ignore`` (``"déjà en WebP"`` si le livre n'a que des pages WebP et qu'elles
    sont conservées, sinon ``None``), ``ecrit`` (le fichier a été réécrit), ``sauvegarde`` (chemin
    de la copie) ou ``None``.
    Lève :class:`DependanceManquante` ou :class:`ConversionImpossible`."""
    Image = charger_pillow()
    if not zipfile.is_zipfile(source):
        raise ConversionImpossible("« %s » n'est pas une archive CBZ (zip) valide." % os.path.basename(source))
    dossier = os.path.dirname(os.path.abspath(source))
    bilan = {"convertis": 0, "deja_webp": 0, "gardes": 0, "ignores": 0,
             "avant": os.path.getsize(source), "apres": os.path.getsize(source),
             "ecrit": False, "sauvegarde": None, "recompresses": 0, "ignore": None}
    webp, total = analyser_webp(source)
    if total and webp == total and not recompresser_webp:
        bilan["deja_webp"] = webp
        bilan["ignore"] = "déjà en WebP"
        return bilan  # rien à convertir : fichier intact, même pas relu en entier
    tmp = None
    try:
        with zipfile.ZipFile(source) as zin:
            infos = zin.infolist()
            noms_existants = {i.filename.casefold() for i in infos}
            pages = sorted((i.filename for i in infos if _est_page(i.filename)), key=_cle_naturelle)
            rang = {nom: n for n, nom in enumerate(pages)}
            # Entrées à écrire : (info d'origine, nouveau nom, octets).
            sortie = []
            maj_pages = {}
            for info in infos:
                if annule and annule():
                    raise ConversionImpossible("arrêté par l'utilisateur ; fichier d'origine intact")
                nom = info.filename
                donnees = None
                if info.is_dir():
                    sortie.append((info, nom, b""))
                    continue
                donnees = zin.read(info)
                ext = _extension(nom)
                if ext == ".webp" and not recompresser_webp:
                    bilan["deja_webp"] += 1
                elif ext in EXTENSIONS_CONVERTIES or ext == ".webp":
                    neuf = os.path.splitext(nom)[0] + ".webp"
                    # Un WebP recompressé garde son nom : pas de conflit possible avec lui-même.
                    conflit = ext != ".webp" and neuf.casefold() in noms_existants
                    res = None if conflit else convertir_image(
                        donnees, ext, Image, qualite, sans_perte, taille_max)
                    if res is None:
                        bilan["ignores"] += 1
                    elif len(res[0]) >= len(donnees):
                        bilan["gardes"] += 1  # ne pas grossir
                    else:
                        maj_pages[rang[nom]] = (len(res[0]), res[1], res[2])
                        sortie.append((info, neuf, res[0]))
                        bilan["convertis"] += 1
                        if ext == ".webp":
                            bilan["recompresses"] += 1
                        continue
                sortie.append((info, nom, donnees))
            if not bilan["convertis"]:
                return bilan  # rien à gagner : fichier non réécrit
            # Version Docker : préfixe propre à cette exécution, que le serveur nettoie si le script est tué.
            fd, tmp = tempfile.mkstemp(prefix=os.environ.get("COMICRUST_PROVISOIRE") or ".webp-", suffix=".tmp",
                                       dir=dossier)
            with os.fdopen(fd, "wb") as brut, zipfile.ZipFile(brut, "w") as zout:
                for info, nom, donnees in sortie:
                    if os.path.basename(nom).casefold() == "comicinfo.xml":
                        donnees = _maj_comicinfo(donnees, maj_pages)
                    neuf = zipfile.ZipInfo(nom, date_time=info.date_time)
                    neuf.external_attr = info.external_attr
                    neuf.compress_type = (zipfile.ZIP_STORED if _extension(nom) in (".webp", ".jpg", ".jpeg", ".png")
                                          else zipfile.ZIP_DEFLATED)
                    zout.writestr(neuf, donnees)
            # Sur le disque, avec les droits de l'original, avant de le remplacer (``mkstemp`` crée un fichier que
            # seul son propriétaire peut lire).
            with open(tmp, "rb+") as f:
                os.fsync(f.fileno())
                _comme(f.fileno(), os.stat(source))
        # Vérification de la nouvelle archive avant tout remplacement.
        with zipfile.ZipFile(tmp) as z:
            if z.testzip() is not None or len(z.namelist()) != len(sortie):
                raise ConversionImpossible("nouvelle archive invalide ; fichier d'origine intact")
        if sauvegarde:
            dossier_sauvegarde = os.path.join(dossier, sauvegarde)
            if not os.path.isdir(dossier_sauvegarde):
                os.makedirs(dossier_sauvegarde, exist_ok=True)
                _comme_chemin(dossier_sauvegarde, os.stat(dossier))
            copie = _nom_libre(dossier_sauvegarde, os.path.basename(source))
            shutil.copy2(source, copie)
            _comme_chemin(copie, os.stat(source))
            bilan["sauvegarde"] = copie
        os.replace(tmp, source)  # atomique : l'original est remplacé d'un coup
        tmp = None
        bilan["apres"] = os.path.getsize(source)
        bilan["ecrit"] = True
        return bilan
    except (DependanceManquante, ConversionImpossible):
        raise
    except (OSError, zipfile.BadZipFile, RuntimeError, NotImplementedError) as ex:
        raise ConversionImpossible("%s (fichier d'origine intact)" % ex)
    finally:
        if tmp and os.path.exists(tmp):
            try:
                os.remove(tmp)
            except OSError:
                pass
