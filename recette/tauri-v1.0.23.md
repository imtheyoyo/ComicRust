# Recette ComicRust Tauri tauri-v1.0.23

| | |
|---|---|
| Version | tauri-v1.0.23 (traduction automatique des textes des scripts) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.23-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.23-symboles-pdb.zip`, à part) |
| SHA-256 | `89d86fe93675be978b3ebc70814053c5dc1bf842d1e77243e685e62c9a899ac1` |
| Contenu | Option Réglages « Traduction automatique » (désactivée par défaut), DeepL ou Google, clé d'API chiffrée, traduction en français des champs Résumé, Notes, Critique et Informations de numérisation écrits par les scripts, bouton « Tester la connexion » |
| Origine | Demande de Yoyo du 21/12/2026 (plugin Comic Vine) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des livres et des listes de test, sans modifier les fichiers existants (travailler sur une copie de quelques
> livres). Les tests marqués « clé » demandent votre clé d'API DeepL et/ou Google : ne la collez jamais dans le rapport.
> Les tests Comic Vine demandent aussi votre clé Comic Vine. Le plugin Comic Vine de cette version est le script
> d'exemple `comic_vine.py` de ComicRust ; les plugins IronPython de ComicRack ne sont pas pris en charge.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | ✅ |
| Clients DeepL et Google contre un faux serveur : forme des requêtes (adresse, en-tête d'authentification, corps), réponses, codes 403 / 456 / 429 / 5xx, erreur réseau sans la clé | local (`tests_traduction.rs`) | ✅ |
| Règles de traduction : texte français non envoyé, lignes techniques intactes, lots, cache, nouveaux essais, clé refusée, arrêt demandé, plafond de caractères | local (`traduction.rs`) | ✅ |
| Script de bout en bout : option désactivée = aucun appel ; activée = aperçu traduit puis application dans la base ; titre jamais traduit ; sans clé = texte gardé et avertissement ; clé absente de l'état renvoyé à l'interface, du journal et de l'affichage de débogage | local (`tests_scripts.rs`) | ✅ |
| Réglages : défauts, fusion, effacement, clé jamais écrite en clair, lecture tolérante | local (`tests_traduction.rs`) | ✅ |
| Permissions : les trois nouvelles commandes sont dans la liste, le gestionnaire, les capacités et les appels du front | local | ✅ |
| CI Windows + Ubuntu | CI | ✅ |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.23 et l'application redémarre avec la bibliothèque intacte. *(MCP : mise à jour intégrée 1.0.22 vers 1.0.23, 61 livres, aucune erreur JavaScript.)*

## 2. Réglages

- [x] **TR-01 [B]** Réglages : un bloc « Traduction automatique » est présent ; la case est **décochée** par défaut ; un avertissement indique que les textes sont envoyés au service choisi. *(MCP : bloc présent, case décochée, DeepL par défaut, avertissement de confidentialité affiché.)*
- [x] **TR-02 [B]** Choisir DeepL, saisir une clé et « Enregistrer la clé » : « Clé enregistrée » s'affiche et le champ se vide. Fermer puis rouvrir les Réglages : la clé n'est jamais réaffichée (seulement « Clé enregistrée »). *(MCP : clé de test saisie : « Clé enregistrée », champ vidé, clé absente du DOM et de la lecture renvoyée au front ; chiffrée (`dpapi:`) dans le fichier de réglages.)*
- [ ] **TR-03 [M]** Choisir Google : le bloc indique si une clé Google est enregistrée (indépendante de celle de DeepL). « Effacer la clé » la supprime sans toucher à l'autre. *(MCP : la clé Google reste « non définie » quand celle de DeepL l'est (service indépendant) ; l'effacement n'a pas été essayé service par service.)*
- [ ] **TR-04 [B]** Avec une **clé DeepL** valide : « Tester la connexion » affiche une phrase d'essai en français. *(clé)*
- [ ] **TR-05 [M]** Avec une **clé Google** valide : idem. *(clé)*
- [x] **TR-06 [M]** Avec une clé fausse : « Tester la connexion » affiche un message clair (clé refusée), sans afficher la clé. *(MCP : fausse clé : « clé d'API refusée par le service » (HTTP 403 du vrai serveur DeepL), clé absente du message.)*
- [ ] **TR-07 [m]** Fermer et relancer ComicRust : la case, le service et « Clé enregistrée » sont conservés. Ouvrir `data\comicrust-tauri.json` dans un éditeur : la clé n'apparaît pas en clair (elle commence par `dpapi:`).

## 3. Traduction des textes des scripts

Utiliser quelques livres de test de la bibliothèque et le script Comic Vine (clé Comic Vine enregistrée dans ses réglages).

- [x] **TR-08 [B]** Option **désactivée** : lancer Comic Vine sur un livre de test. Le Résumé proposé dans l'aperçu est dans la langue d'origine (anglais) : rien n'est traduit. *(MCP : option désactivée : le Résumé proposé reste en anglais.)*
- [ ] **TR-09 [B]** Option **activée** (DeepL, ou Google), même livre : l'aperçu propose un Résumé **en français**. Appliquer : la fiche du livre contient le résumé français. *(clé)*
- [ ] **TR-10 [M]** Même chose avec l'autre service. *(clé)*
- [ ] **TR-11 [M]** Un script qui écrit les Notes, la Critique ou les Informations de numérisation (par exemple un script d'essai de quelques lignes) : ces champs sont aussi traduits ; le **Titre**, la Série et les autres champs ne le sont jamais. *(clé)*
- [ ] **TR-12 [M]** Un texte déjà en français (résumé déjà traduit, ou saisi en français) n'est pas modifié ; relancer le script sur le livre déjà traduit ne casse pas le résultat.
- [ ] **TR-13 [M]** Lignes techniques : dans des Notes contenant une adresse web ou une signature courte (par exemple `Bedetheque.com - 21/12/2026`), cette ligne reste inchangée et seules les phrases sont traduites. *(clé)*
- [x] **TR-14 [M]** Option activée **sans clé** pour le service choisi : le script se termine, le texte d'origine est gardé et le journal du script indique « aucune clé d'API … ». *(MCP : sans clé Google : texte gardé, journal « aucune clé d'API Google enregistrée ».)*
- [x] **TR-15 [M]** Clé fausse avec l'option activée : le script se termine, les textes d'origine sont gardés, le journal indique que la clé est refusée puis que la traduction est abandonnée pour cette exécution (sans ralentir le lot), et la clé n'apparaît nulle part dans le journal. *(MCP : fausse clé DeepL : textes gardés ; journal « clé d'API refusée » puis « service de traduction abandonné pour cette exécution » ; clé absente du journal.)*
- [ ] **TR-16 [M]** Écrire les informations dans le fichier (`ComicInfo.xml`) sur une **copie** d'un livre : le Résumé du `ComicInfo.xml` est la version française. *(clé)*
- [ ] **TR-17 [m]** Lancer Comic Vine sur une dizaine de livres de test puis « Annuler » pendant l'exécution : le script s'arrête en quelques secondes et ComicRust reste réactif. *(clé)*
- [ ] **TR-18 [m]** La saisie manuelle d'un résumé en anglais dans la fenêtre Infos du livre n'est **pas** traduite.

## 4. Non-régression

- [ ] **N-01 [B]** Scripts (nettoyage, renommage, Comic Vine avec l'option désactivée), aperçu et application : fonctionnement inchangé.
- [ ] **N-02 [M]** Extraction de pages (1.0.22) : inchangée. Bibliothèque, listes, lecteur, fiche d'informations : inchangés.
- [ ] **N-03 [m]** Les autres blocs des Réglages (analyse et suivi, mise à jour) s'ouvrent et s'enregistrent comme avant.

---

## Anomalies

*(à remplir pendant la recette)*

## Limites connues

- Le plugin Comic Vine concerné est le script d'exemple `comic_vine.py` ; les plugins IronPython de ComicRack ne sont pas pris en charge.
- Seule la traduction vers le français est gérée.
- La clé d'API n'est conservée que sous Windows et sur le compte qui l'a saisie.
- La signature cryptographique des mises à jour reste en attente.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | **GO** prononcé par Yoyo le 21/12/2026 (les tests nécessitant une clé d'API restent à faire avec ses clés) |
