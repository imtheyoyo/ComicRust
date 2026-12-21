# Recette ComicRust Tauri tauri-v1.0.25

| | |
|---|---|
| Version | tauri-v1.0.25 (correctifs des scripts Comic Vine et Bedetheque Scraper 2) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.25-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.25-symboles-pdb.zip`, à part) |
| SHA-256 | `4d332d72e2e05891007c33b5f3dfd3b47b1cffd72f0762fb10ba5796a66577b2` |
| Contenu | Comic Vine écrit série, numéro et volume ; Bedetheque gère un rang devant le nom de la série ; le test du site couvre la recherche |
| Origine | Retours de Yoyo du 21/12/2026 sur la 1.0.24 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Aperçu sans appliquer, ou copie de quelques livres de test : ne pas modifier les fichiers existants.
> Le plugin Comic Vine demande votre clé Comic Vine ; Bedetheque a besoin du réseau.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | OK |
| Comic Vine contre un faux serveur : série, numéro et volume écrits ; champs déjà remplis gardés ; série et numéro déduits du nom du fichier | local (`scripts_exemples.rs`) | à renseigner |
| Bedetheque : série « 088 - Inconnue » cherchée sous le nom « inconnue », jamais « 088 » ; test du site avec page de la lettre et recherche | local (`bedetheque.rs`) | à renseigner |
| CI Windows + Ubuntu, build de la release Windows | CI | OK |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.25 et l'application redémarre avec la bibliothèque intacte. *(vérifié par Claude sur la copie autonome : version 1.0.25, scripts mis à jour)*

## 2. Comic Vine

- [ ] **CV-01 [B]** « Infos depuis Comic Vine » sur un livre dont la série et le numéro sont vides (nom de fichier du type `Série 12 (2012).cbz`) : l'aperçu propose **Série**, **Numéro** et **Volume** (année de début de la série), avec les autres champs habituels.
- [ ] **CV-02 [B]** Sur un livre dont la série et le numéro sont déjà remplis : ils ne sont pas modifiés (mode « compléter »). Avec l'option « Remplacer » activée dans les réglages du script, ils sont proposés au remplacement.
- [ ] **CV-03 [m]** Le Volume proposé est l'année de début de la série Comic Vine (ex. 2012), pas le numéro de tome.

## 3. Bedetheque Scraper 2

- [ ] **BD-01 [B]** Livre dont la série est de la forme « 088 - Silver Surfer » (numéro 44) : la recherche porte sur « Silver Surfer » (le journal ne montre plus `RechTexte=088`), et plus de message « la page semble avoir changé de structure ».
- [ ] **BD-02 [M]** Une série sans rang (par exemple Blacksad) se recherche comme avant.
- [ ] **BD-03 [M]** « Bedetheque Scraper 2 – tester le site » : le rapport contient une section « Recherche de la série » avec deux lignes ✔ (page de la lettre, résultats de la recherche) et la conclusion « Tout est trouvé ».

## 4. Non-régression

- [ ] **N-01 [B]** Traduction automatique (trois services), scripts, extraction de pages, bibliothèque, listes, lecteur : fonctionnement inchangé.

---

## Anomalies

*(à remplir pendant la recette)*

## Limites connues

- Le Résumé de la série affiché par le test du site commence comme celui du tome 1 pour Blacksad : à confirmer par un coup d'œil sur la page du site (peut être normal).
- Le service gratuit de Google Traduction reste non officiel.
- La signature cryptographique des mises à jour reste en attente.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | *(à décider par Yoyo)* |
