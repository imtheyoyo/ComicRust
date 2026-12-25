# -*- coding: utf-8 -*-
"""Convertir en WebP (script d'exemple fourni avec ComicRust).

Convertit les pages des livres sélectionnés (CBZ) en WebP, ce qui réduit en général la taille
du fichier de 25 à 40 %. Le travail est fait par ``convertir_webp_moteur.py`` ; voir son en-tête
pour le détail (ordre des pages, ``ComicInfo.xml``, « ne jamais grossir », remplacement atomique).

Pages déjà en WebP : si au moins un livre sélectionné en contient, la confirmation devient un
formulaire qui indique combien de livres et de pages sont concernés et demande s'il faut les
**conserver telles quelles** (par défaut : octets identiques, seules les autres pages sont
converties) ou les **recompresser** (perte de qualité supplémentaire en mode avec perte ; l'original
est gardé si le résultat n'est pas plus léger). Un livre dont toutes les pages sont déjà en WebP,
en mode « conserver », est ignoré (« déjà en WebP ») : le fichier n'est pas touché. Sans interface
(aucune question possible), les pages WebP sont conservées.

Réglages (bouton « Réglages » du script) : qualité (80), sans perte, taille maximale du plus grand
côté en pixels (0 = ne pas réduire), garder l'original dans un sous-dossier.

Différence avec les autres scripts : **le fichier est réécrit tout de suite**, sans l'aperçu de
ComicRust (un script ne peut pas demander une conversion). Le script demande donc une confirmation
avant de commencer. La fiche du livre (taille du fichier, nombre de pages, liste des pages) est
mise à jour par la prochaine analyse des dossiers (la taille du fichier ayant changé).

Refus : bibliothèque ComicRack liée en lecture seule ; CBR / CB7 / CBT (convertir d'abord en CBZ
avec la commande de ComicRust) ; Pillow absent (non fourni : voir ``docs/scripts.md``).
"""

import os

import comicrust
from comicrust import ui

import convertir_webp_moteur as moteur

# Valeurs du choix « Pages déjà en WebP » du formulaire de confirmation.
CONSERVER, RECOMPRESSER = "conserver", "recompresser"
DEFAUTS = {"qualite": 80, "sans_perte": False, "taille_max": 0, "sauvegarde": False}


def _reglage(nom):
    v = comicrust.settings().get(nom)
    return DEFAUTS[nom] if v is None else v


def _entier(texte, defaut, mini, maxi):
    try:
        return max(mini, min(maxi, int(str(texte).strip())))
    except (TypeError, ValueError):
        return defaut


#@Name Convertir en WebP : réglages
#@Group Convertir en WebP
#@Menu Réglages…
#@Hook ConfigScript
#@Key convertir-webp-reglages
#@Description Qualité, mode sans perte, taille maximale et sauvegarde de l'original.
def reglages():
    s = comicrust.settings()
    s["qualite"] = _entier(comicrust.ask("Qualité WebP (1 à 100, 80 conseillé) :", str(_reglage("qualite"))),
                           80, 1, 100)
    s["sans_perte"] = comicrust.ask_choice(
        "Mode de compression :", ["avec perte (plus léger)", "sans perte (plus lourd, identique)"],
        "sans perte (plus lourd, identique)" if _reglage("sans_perte") else "avec perte (plus léger)"
    ).startswith("sans")
    s["taille_max"] = _entier(comicrust.ask(
        "Taille maximale du plus grand côté, en pixels (0 = ne pas réduire les pages) :",
        str(_reglage("taille_max"))), 0, 0, 20000)
    s["sauvegarde"] = comicrust.confirm(
        "Garder l'original dans le sous-dossier « %s » à côté du fichier ?" % moteur.SOUS_DOSSIER_DEFAUT,
        bool(_reglage("sauvegarde")))
    s.save()


def _taille(n):
    return "%.1f Mo" % (n / 1048576.0)


#@Name Convertir en WebP
#@Group Convertir en WebP
#@Menu Convertir en WebP
#@Hook Books
#@Key convertir-webp
#@Description Convertit les pages des livres sélectionnés (CBZ) en WebP et réécrit le fichier (original
#@Description jamais perdu en cas d'erreur ; option : copie de l'original). Pas d'aperçu : confirmation demandée.
def convertir_webp(books):
    # Bibliothèque ComicRack liée en lecture seule : aucun fichier ne doit être touché.
    # (Un ComicRust ancien ne donne pas l'information : on refuse plutôt que de risquer.)
    motif_api = getattr(comicrust, "read_only_reason", None)
    if motif_api is None:
        comicrust.message("Cette version de ComicRust ne permet pas de vérifier que la bibliothèque est "
                          "modifiable : mettez ComicRust à jour. Rien n'a été converti.")
        return {"converti": 0}
    motif = motif_api()
    if motif:
        comicrust.message("Bibliothèque en lecture seule : les fichiers ne sont pas modifiés (%s)." % motif)
        return {"converti": 0}
    try:
        moteur.charger_pillow()
    except moteur.DependanceManquante as ex:
        comicrust.message(str(ex))
        return {"converti": 0}

    cbz, autres = [], []
    for b in books:
        chemin = b.file
        if not chemin or not os.path.isfile(chemin):
            autres.append((b, "fichier introuvable"))
        elif chemin.lower().endswith(".cbz"):
            cbz.append(b)
        else:
            autres.append((b, "format %s non converti : convertissez d'abord le livre en CBZ "
                              "(commande « Convertir en CBZ » de ComicRust)" % os.path.splitext(chemin)[1].upper()))
    for b, raison in autres:
        comicrust.log("Ignoré : %s — %s" % (b.file or b.id, raison), level="warning")
    if not cbz:
        comicrust.message("Aucun CBZ à convertir.\n\n" + "\n".join("%s : %s" % (os.path.basename(b.file or "?"), r)
                                                                  for b, r in autres[:10]))
        return {"converti": 0}

    qualite, sans_perte = int(_reglage("qualite")), bool(_reglage("sans_perte"))
    taille_max, sauvegarde = int(_reglage("taille_max")), bool(_reglage("sauvegarde"))
    texte = ("Convertir %d livre(s) en WebP (%s%s) ?\n\nLes fichiers sont réécrits tout de suite, sans aperçu. %s"
             % (len(cbz), "sans perte" if sans_perte else "qualité %d" % qualite,
                ", réduit à %d px" % taille_max if taille_max else "",
                "L'original est gardé dans « %s »." % moteur.SOUS_DOSSIER_DEFAUT if sauvegarde
                else "Aucune copie de l'original n'est gardée (l'archive n'est remplacée qu'une fois la "
                     "nouvelle écrite et vérifiée)."))
    # Pages déjà en WebP : livres et pages concernés (simple lecture de la liste des entrées).
    livres_webp = pages_webp = 0
    for b in cbz:
        n_webp, _ = moteur.analyser_webp(b.file)
        if n_webp:
            livres_webp += 1
            pages_webp += n_webp
    recompresser = False
    if comicrust.interactive():
        if pages_webp:
            reponse = comicrust.form(
                "Convertir en WebP",
                [ui.label(texte),
                 ui.separator(),
                 ui.label("%d livre(s) sur %d contiennent déjà %d page(s) en WebP." % (livres_webp, len(cbz), pages_webp),
                          style="bold"),
                 ui.radio("webp", "Pages déjà en WebP", [
                     (CONSERVER, "Les conserver telles quelles (recommandé)"),
                     (RECOMPRESSER, "Les recompresser (peu utile en mode sans perte)" if sans_perte
                      else "Les recompresser (perte de qualité supplémentaire en mode avec perte)")],
                     default=CONSERVER)],
                buttons=("Convertir", "Annuler"), width=640)
            if reponse is None or reponse[0] != "Convertir":
                return {"converti": 0}
            recompresser = reponse[1].get("webp") == RECOMPRESSER
        elif not comicrust.confirm(texte, False):
            return {"converti": 0}

    avant = apres = nb = 0
    erreurs, deja = [], []
    for i, b in enumerate(cbz):
        if comicrust.cancelled():
            break
        comicrust.progress(i / float(len(cbz)), "Conversion en WebP", os.path.basename(b.file))
        try:
            r = moteur.convertir_cbz(b.file, qualite, sans_perte, taille_max,
                                     moteur.SOUS_DOSSIER_DEFAUT if sauvegarde else None, comicrust.cancelled,
                                     recompresser_webp=recompresser)
        except moteur.DependanceManquante as ex:
            comicrust.message(str(ex))
            break
        except moteur.ConversionImpossible as ex:
            erreurs.append((b.file, str(ex)))
            comicrust.log("Échec : %s — %s" % (b.file, ex), level="warning")
            continue
        if r["ignore"]:
            deja.append(b.file)
            comicrust.log("%s : %s, fichier inchangé" % (b.file, r["ignore"]))
            continue
        avant += r["avant"]
        apres += r["apres"]
        if r["ecrit"]:
            nb += 1
        comicrust.log("%s : %d page(s) converties dont %d recompressées, %d déjà en WebP conservées, "
                      "%d gardées telles quelles%s" % (
            b.file, r["convertis"], r["recompresses"], r["deja_webp"], r["gardes"] + r["ignores"],
            " (%s → %s)" % (_taille(r["avant"]), _taille(r["apres"])) if r["ecrit"] else " : fichier inchangé"))
    comicrust.progress(1.0, "Conversion en WebP")
    resume = "%d livre(s) converti(s) sur %d" % (nb, len(cbz))
    if nb:
        resume += " : %s → %s." % (_taille(avant), _taille(apres))
        if os.environ.get("COMICRUST_SCRIPTS_LIB"):  # version Docker
            resume += "\n\nLa taille et la date du fichier sont mises à jour dans la fiche dès la fin du script."
        else:
            resume += "\n\nLa fiche (taille, pages) sera mise à jour à la prochaine analyse des dossiers."
    if deja:
        resume += "\n\nIgnorés, déjà en WebP (%d) :\n" % len(deja)
        resume += "\n".join(os.path.basename(c) for c in deja[:10])
    if erreurs or autres:
        resume += "\n\nNon convertis (%d) :\n" % (len(erreurs) + len(autres))
        lignes = ["%s : %s" % (os.path.basename(c), m) for c, m in erreurs]
        lignes += ["%s : %s" % (os.path.basename(b.file or "?"), r) for b, r in autres]
        resume += "\n".join(lignes[:10])
    comicrust.message(resume)
    return {"converti": nb, "erreurs": len(erreurs), "ignores": len(autres), "deja_webp": len(deja)}
