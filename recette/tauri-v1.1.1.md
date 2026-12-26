# Recette ComicRust Tauri tauri-v1.1.1

| | |
|---|---|
| Version | tauri-v1.1.1 (corrective : déplacements de fichiers et annulation plus sûrs) |
| Paquet | `ComicRust-Tauri-tauri-v1.1.1-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.1.1-symboles-pdb.zip`, à part) |
| SHA-256 | `5f82405aa45060d2b666cb9bc71707c6b0c6c54ba045fcc0d8287205d5987f95` |
| Contenu | Corrections du code commun faites depuis la 1.1.0 pendant le travail Docker, plus quatre corrections propres à Windows ; aucune fonction nouvelle |
| Origine | Demande de Yoyo du 26/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> **Faire tous les tests de déplacement, d'annulation, d'écriture et de coupure sur des copies**, jamais sur les fichiers
> d'origine. Avant de mettre à jour, garder une copie du dossier de ComicRust (dossier `data` compris).

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (sans fonctionnalité, puis avec `app,mcp`), `cargo test --all` (dont MySQL et PDF), `cargo deny`, tests Python, `svelte-check`, `vite build` | local | OK |
| Comparaison de l'interface avec la 1.1.0 : aucun écart visible trouvé | local | OK |
| Mise à jour intégrée : le code publié de la 1.1.0, exécuté sur la vraie liste des versions, choisit bien le paquet Windows de la 1.1.1 malgré les versions Docker | local | OK |
| Relecture indépendante du code qui touche aux fichiers et à la base | local | OK |
| CI Windows et Ubuntu | CI | OK |
| Compilation et tests de la version publiée sous Windows | CI | OK |

## 1. Mise à jour

- [ ] **P-01 [B]** Depuis la 1.1.0, la mise à jour intégrée propose la 1.1.1 (et aucune version Docker), l'installe et redémarre. Bibliothèque, réglages, thème et scripts sont conservés.
- [ ] **P-02 [M]** « À propos » affiche 1.1.1 ; « Nouveautés… » affiche le texte de cette version.

## 2. Déplacements et annulation (sur des copies)

- [ ] **F-01 [B]** Renommer quelques livres dans le même dossier, puis « Annuler » : fichiers et bibliothèque reviennent ensemble à l'état de départ.
- [ ] **F-02 [B]** Déplacer des livres d'un disque vers un autre, ou vers un partage réseau : les fichiers arrivent complets et s'ouvrent, les originaux ont disparu, aucun fichier provisoire ne reste.
- [ ] **F-03 [B]** Refaire un déplacement comme en F-02 et cliquer sur « Annuler » **avant d'ouvrir les livres** : ils reviennent sur le premier disque et s'ouvrent.
- [ ] **F-04 [M]** Même essai que F-02 vers une clé USB exFAT, si vous en avez une.
- [ ] **F-05 [M]** Fermer ComicRust de force (Gestionnaire des tâches) pendant un gros déplacement, puis le rouvrir : chaque livre se trouve là où la bibliothèque l'indique, et s'ouvre.
- [ ] **F-06 [M]** Refaire F-05 en débranchant le disque ou le partage avant de rouvrir : l'ouverture n'est pas bloquée (environ 10 secondes d'attente au plus par disque ou partage absent). Rebrancher, rouvrir : les livres sont en ordre.

## 3. Bibliothèque liée à ComicRack

- [ ] **K-01 [B]** En lecture seule : la bibliothèque s'ouvre, et aucune modification de fiche ni aucun renommage n'est possible.
- [ ] **K-02 [B]** En lecture et écriture, sur un livre de test : modifier une fiche, vérifier dans ComicRack, puis « Annuler » et vérifier de nouveau.
- [ ] **K-03 [M]** En lecture et écriture, sur deux livres de test : appliquer un script, changer un des deux livres dans ComicRack, puis « Annuler » : rien n'est écrasé et le message nomme le livre concerné.
- [ ] **K-04 [M]** Une fiche modifiée dans ComicRack apparaît dans ComicRust sans redémarrer.
- [ ] **K-05 [M]** Changer le type d'une page d'un livre de test : les autres pages et leurs informations restent intactes dans ComicRack.

## 4. Non-régression

- [ ] **N-01 [B]** Démarrage, couvertures, listes, recherche et tri : comme en 1.1.0.
- [ ] **N-02 [B]** Lecture d'un CBZ, d'un CBR et d'un PDF : pages, zoom, double page, reprise à la dernière page lue.
- [ ] **N-03 [M]** Analyse d'un dossier et livres manquants : bilan correct, aucun livre présent déclaré manquant.
- [ ] **N-04 [M]** Mise à jour des scripts, puis Bedetheque sur un livre de test : recherche, choix, résultat appliqué.
- [ ] **N-05 [M]** Traduction : une clé Google fausse donne un message qui explique la cause. (Ne pas écrire de vraie clé dans ce rapport.)
- [ ] **N-06 [M]** Réglages, dossiers, menu Scripts et lecteur ont le même aspect qu'en 1.1.0.
- [ ] **N-07 [M]** Le pilotage MCP de la copie autonome fonctionne (état, liste des livres, ouverture d'un livre, capture d'écran).

---

## Anomalies

Aucune.

## Limites connues

- Ouvrir un livre dans le lecteur modifie sa fiche : une action faite avant sur ce livre ne peut plus être annulée (règle en place depuis la 1.0.27).
- Une réparation impossible après une coupure (disque toujours absent, bibliothèque repassée en lecture seule) reste en attente sans message à l'écran.
- Si la connexion à la base se coupe au moment exact où elle enregistre un déplacement, le livre peut paraître manquant jusqu'à la réouverture de ComicRust : rouvrir l'application avant de lancer une analyse.
- Après une coupure pendant une copie, un double du livre est gardé si ComicRust n'est pas certain de l'avoir créé lui-même.
- Un disque non monté dont le dossier vide est vu à travers un partage peut être pris pour un disque présent lors d'une réparation.
- Le renommage final d'une copie peut être refusé si un antivirus tient le fichier : l'original reste intact, il faut recommencer.
- L'annulation d'un gros lot déplacé dans la base ComicRack se fait livre par livre : elle peut être plus lente.
- Les nouveautés Docker (analyse automatique, dispositions « Étagères » et « Tableau dense » de la version web, extraction par livre) ne sont pas dans cette version.
- Retour à la 1.1.0 : possible d'après le code, non essayé. Garder la copie faite avant la mise à jour.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 26/12/2026 (20 tests OK sur 20, rapport : `recette/rapports/tauri-v1.1.1-2026-12-26.txt`) |
