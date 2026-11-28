# Recette ComicRust Tauri tauri-v1.0.4

| | |
|---|---|
| Version | tauri-v1.0.4 (correctif de la recherche de mise à jour) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.4-windows-x64.zip` |
| SHA-256 | `de6783aee2a7ac69eae3384d2254959cd9b87a4e4ce450bb218cc4a59927df02` |
| Contenu | « Rechercher une mise à jour » ne reste plus bloqué sur « Recherche… » |
| Origine | [recette tauri-v1.0.3](tauri-v1.0.3.md) : **GO** du 28/11/2026 ; anomalie trouvée par Yoyo |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Recette déroulée par Claude via le MCP ; Yoyo pour l'installation et la vérification visuelle.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| Test `fin_de_verification_automatique_emise` (fin de la vérification automatique toujours signalée) et tous les tests de mise à jour | `cargo test` | ✅ |
| Front : `svelte-check`, `vite build` | local | ✅ |
| Rustfmt, Clippy `-D warnings` dont la fenêtre (feature `app`) | local + CI | ✅ |

## 1. Installation et correctif

- [ ] **P-01 [B]** Depuis la 1.0.3 : Réglages ▸ « Rechercher une mise à jour… » (peut rester bloqué : c'est le bug corrigé ; utiliser alors le bandeau) ; « Installer » puis « Redémarrer » → Version **1.0.4** (deux copies). Noter : ……… / ………
- [ ] **MA-01 [B]** En 1.0.4, juste après le démarrage (pendant la vérification automatique) puis plus tard : Réglages ▸ « Rechercher une mise à jour… » affiche **« Tu as la dernière version »** en quelques secondes, jamais une roue sans fin ; répéter 3 fois, dans les deux copies.
- [ ] **MA-02 [M]** Bandeau de mise à jour : aucun bandeau quand on est à jour ; la case « Vérifier les mises à jour au démarrage » fonctionne toujours.

## 2. Non-régression (abrégée)

- [ ] **N-01 [B]** Bibliothèque, listes, lecteur et copie liée en lecture seule : fonctionnement inchangé (parcours rapide).

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.3](tauri-v1.0.3.md).

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| | | | |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 3 | 3 | 0 |
| [M] majeurs | 1 | 1 | 0 |
| [m] mineurs | 0 | 0 | 0 |

Recette du 28/11/2026 ([rapport](rapports/tauri-v1.0.4-2026-11-28.txt)) par Claude via le MCP (installation par Yoyo) : 4/4 OK.

**Décision : (en attente du GO explicite de Yoyo)**
