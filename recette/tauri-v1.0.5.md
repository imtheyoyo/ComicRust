# Recette ComicRust Tauri tauri-v1.0.5

| | |
|---|---|
| Version | tauri-v1.0.5 (fiabilité et maintenance) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.5-windows-x64.zip` |
| SHA-256 | `8bca66dc81de3c17881ee4c9cecf98b837c38a39b498b45c4a57642c91317f09` |
| Contenu | CI unique Windows + Ubuntu avec MySQL, contrôle `cargo deny`, dépendances à jour, test de mise à jour fiabilisé (et course corrigée côté application), ancienne interface egui retirée de l'arbre |
| Origine | [recette tauri-v1.0.4](tauri-v1.0.4.md) : **GO** du 28/11/2026 ; GO de Yoyo du 28/11/2026 pour les lots « Fiabilité de la CI » et « Sécurité et maintenance » |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Version sans nouvelle fonction : la recette vérifie surtout que les ~120 dépendances mises à jour
> n'ont rien cassé. Recette déroulée par Claude via le MCP ; Yoyo pour l'installation et la
> vérification visuelle.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI unique (`ci.yml`) : Windows (front, clippy `app` et `mcp`, tests, exe, cli, variante MCP) et Ubuntu (fmt, clippy `app,mcp`, tests **avec MySQL réel**) | GitHub Actions | ✅ |
| `cargo deny check` : vulnérabilités, licences compatibles GPL, sources, doublons | local + CI | ✅ |
| Tests : 716 réussis, dont 23 tests MySQL réellement exécutés | local | ✅ |
| Test `verification_manuelle_rattachee_a_l_automatique` : 40/40 seul, 40/40 sous forte charge | local | ✅ |
| Front : `svelte-check`, `vite build` (Svelte 5.59, Vite 8.4) | local + CI | ✅ |
| Rustfmt, Clippy `-D warnings` dont la fenêtre (feature `app`) et la variante MCP | local + CI | ✅ |

## 1. Installation et mise à jour

- [ ] **P-01 [B]** Depuis la 1.0.4 : Réglages ▸ « Rechercher une mise à jour… » ; « Installer » puis « Redémarrer » → Version **1.0.5** dans le titre et dans « Aide et à propos » (deux copies). Noter : ……… / ………
- [ ] **MA-01 [B]** En 1.0.5, juste après le démarrage (pendant la vérification automatique) puis plus tard : Réglages ▸ « Rechercher une mise à jour… » affiche **« Tu as la dernière version »** en quelques secondes, jamais une roue sans fin ; répéter 3 fois.

## 2. Dépendances mises à jour

- [ ] **PDF-01 [B]** Ouvrir un livre **PDF** (couverture dans la grille, lecture de plusieurs pages, double page) : affichage correct (bibliothèque PDFium inchangée, liaison Rust restée en 0.9.4).
- [ ] **FM-01 [B]** Ouvrir un **CBZ**, un **CBR** et un **CB7** : couvertures et pages correctes (bibliothèques d'archives mises à jour).
- [ ] **FE-01 [M]** Fenêtre et interface (Tauri 2.12.7, Svelte 5.59) : plein écran (F11), glisser-déposer d'un fichier sur la fenêtre, menus contextuels, thème sombre puis clair, sans erreur.
- [ ] **SC-01 [M]** Scripts : « Bedetheque Scraper 2 – tester le site » donne « Tout est trouvé » ; un script du clic droit ▸ Scripts ▸ s'exécute et montre son aperçu.
- [ ] **CL-01 [m]** `comicrust-cli.exe info <un CBZ>` affiche le format, les métadonnées et les pages.
- [ ] **MC-01 [m]** `ComicRust-Tauri-mcp.exe` démarre et répond au pilotage MCP (fenêtres normales fermées).

## 3. Non-régression (abrégée)

- [ ] **N-01 [B]** Bibliothèque (grille, tableau, recherche `/`), listes (lecture, intelligente), édition d'une fiche, marquer lu / non lu : fonctionnement inchangé.
- [ ] **N-02 [B]** Copie liée à ComicRack en lecture seule : la bibliothèque s'ouvre, rien n'est modifiable (entrées grisées avec la raison).

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.4](tauri-v1.0.4.md).
- Dépendances non montées de version majeure (exceptions commentées dans `deny.toml`) : zip 2.x (avis RUSTSEC sur des fonctions non utilisées), quick-xml 0.37 (déni de service sur un XML forgé), libsqlite3-sys 0.38 (base forgée), chrono signalé non maintenu ; Tauri reste en 2.12 (la 2.13 est incompatible avec les greffons actuels) ; pdfium-render reste en 0.9.4 (la 0.9.6 exige une autre version de PDFium).
- Le code de l'ancienne interface egui n'est plus dans l'arbre : il reste dans la branche `egui-archive`.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| Lecteur (trouvé par Yoyo) | [M] | Miniatures du bas vides plusieurs secondes : la page affichée et les miniatures courantes sont servies en dernier (dernière demande d'abord) ; une miniature reste vide si le délai de 25 s expire | tauri-v1.0.6 |
| SC-01 | [m] | Album de référence de « tester le site » et exemples des scripts modifiés à tort par l'anonymisation (titres publics) | tauri-v1.0.6 |
| FM-01 | [m] | Ancien titre encore dessiné dans les images des échantillons de recette | tauri-v1.0.6 |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 6 | 6 | 0 |
| [M] majeurs | 2 | 2 | 0 |
| [m] mineurs | 2 | 2 | 0 |

Recette du 29/11/2026 ([rapport](rapports/tauri-v1.0.5-2026-11-29.txt)) par Claude via le MCP (CL-01 et glisser-déposer par Yoyo) : 10/10 OK, 3 anomalies corrigées en tauri-v1.0.6.

**Décision : GO** confirmé par Yoyo le 29/11/2026.
