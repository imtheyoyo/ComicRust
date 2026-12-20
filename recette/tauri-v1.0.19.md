# Recette ComicRust Tauri tauri-v1.0.19

| | |
|---|---|
| Version | tauri-v1.0.19 (fiabilité et sécurité) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.19-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.19-symboles-pdb.zip`, à part) |
| SHA-256 | `645ed7027d0e4322d2011b9e694c0efebf22479a8f6455d8a855516274a0b2a5` |
| Contenu | Fermeture de la connexion du surveillant de la base à la sortie (plus de `-wal` ni de `-shm` base fermée), écritures atomiques (cache d'index, avancement, journal), cache d'index reconstruit à chaque scan, valeurs proposées suivant le fichier déplacé, extraction des mises à jour durcie, panic de vérification rattrapé, CSP durcie, serveur MCP borné |
| Origine | Relecture du code du 20/12/2026 ; [recette tauri-v1.0.18](tauri-v1.0.18.md), anomalie PE-01 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.
> Les tests qui exigent ComicRack (copie liée) sont laissés à Yoyo.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu, `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | ✅ |
| Écriture atomique (remplacement, échec, nettoyage), cache d'index tronqué ou rempli de déchets, valeurs proposées après clone (le test échoue sans le correctif) | local | ✅ |
| Extraction : 13 chemins hostiles, lien symbolique, trop d'entrées, bombe de décompression, aucun résidu sur le disque ; panic de vérification (manuelle et automatique) | local | ✅ |
| CSP (5 directives lues dans `tauri.conf.json`), bornes HTTP et paramètres du serveur MCP, jeton | local | ✅ |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.19 (l'extraction durcie accepte le paquet légitime).

## 2. Fiabilité

- [x] **FI-01 [B]** Lancer un scan des dossiers : la bibliothèque se charge, les couvertures s'affichent, un second lancement du scan est plus rapide ou égal et ne perd aucun livre.
- [ ] **FI-02 [M]** Fermer ComicRust, tronquer le fichier de cache d'index du dossier `data\` (le vider), rouvrir : l'application démarre sans erreur et le scan le reconstruit.
- [ ] **FI-03 [M]** Déplacer un livre avec Library Organizer (mode réel sur un fichier de test), puis ouvrir sa fiche : le nom, la série et le numéro proposés correspondent au nouveau nom de fichier.
- [ ] **FI-04 [B]** Reprise de PE-01 de la 1.0.18 : lancer ComicRust (copie autonome), marquer un livre lu, puis fermer l'application : dans `data\`, `comicrust.db-wal` et `comicrust.db-shm` ont disparu, il ne reste que `comicrust.db` ; la réouverture retrouve les données.
- [ ] **FI-05 [M]** Marquer lu puis fermer et rouvrir ComicRust : l'avancement est conservé.

## 3. Sécurité

- [x] **SE-01 [M]** « Rechercher une mise à jour » : le message est normal (à jour, ou mise à jour proposée) ; aucune erreur d'extraction pour un paquet légitime.
- [x] **SE-02 [M]** Pilotage MCP (copie autonome) : les actions d'une session habituelle (captures, clics, saisie, attente) fonctionnent comme en 1.0.18.
- [x] **SE-03 [m]** Interface : aucun avertissement de politique de sécurité dans la console du navigateur intégré (`get_logs`).

## 4. Non-régression

- [x] **N-01 [B]** Bibliothèque, listes, filtres rapides, piles, lecteur, fiche d'informations, glisser-déposer : fonctionnement inchangé.
- [x] **N-02 [M]** Menus Scripts, Library Organizer et « Gérer les scripts » inchangés.
- [ ] **N-04 [M]** Copie liée à ComicRack : bibliothèque en lecture seule, chargement complet. *(Yoyo)*

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.18](tauri-v1.0.18.md).
- Pas de limite du nombre de connexions simultanées au serveur MCP.
- La signature cryptographique des mises à jour n'est pas traitée (choix de gestion de clés).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 4 | 3 (P-01, FI-01, N-01) ; FI-04 à valider par Yoyo | 0 |
| [M] majeurs | 8 | 3 (SE-01, SE-02, N-02) ; FI-02, FI-03, FI-05, N-04 restent à faire | 0 |
| [m] mineurs | 1 | 1 (SE-03) | 0 |

**Décision :** à prononcer (GO / NO-GO).
