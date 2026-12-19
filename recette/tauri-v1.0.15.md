# Recette ComicRust Tauri tauri-v1.0.15

| | |
|---|---|
| Version | tauri-v1.0.15 (retrait du doublon « Configurer BD2 » de Bedetheque Scraper 2) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.15-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.15-symboles-pdb.zip`, à part) |
| SHA-256 | `210104aa458822dfe2836cda6fe3e8dfb637af72b0d3bc05983f8ade99241da5` |
| Contenu | Lot de scripts 2026.12.19.2 : la commande « Configurer BD2 » (hook Library) est retirée, « Réglages… » reste |
| Origine | Demande de Yoyo du 19/12/2026 ; [recette tauri-v1.0.14](tauri-v1.0.14.md) (GO le 19/12/2026) |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des fichiers et des listes de test, sans modifier les fichiers existants.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| CI Windows + Ubuntu, `cargo deny`, rustfmt, clippy `-D warnings`, `cargo test`, `svelte-check`, `vite build` | local + CI | ✅ |
| Tests Python des scripts (68) et découverte des scripts d'exemple sans avertissement | local | ✅ |

## 1. Mise à jour

- [ ] **P-01 [B]** La mise à jour intégrée installe la 1.0.15 et le lot de scripts 2026.12.19.2.

## 2. Bedetheque Scraper 2

- [ ] **BD-01 [B]** Menu « Scripts » ▸ « Bedetheque Scraper 2 » : plus de ligne « Configurer BD2 » ; « Réglages… » reste, en fin de sous-menu.
- [ ] **BD-02 [M]** « Réglages… » ouvre la fenêtre à trois onglets (Préférences, Données, Logging).
- [ ] **BD-03 [M]** « Gérer les scripts » : Bedetheque Scraper 2 affiche une commande de moins et son bouton « Réglages » fonctionne.

## 3. Non-régression

- [ ] **N-01 [M]** Menus Scripts (barre d'outils et clic droit), Library Organizer et « Gérer les scripts » inchangés.

## Limites connues (acceptées pour cette version)

- Mêmes limites que la [tauri-v1.0.14](tauri-v1.0.14.md), sauf le doublon « Configurer BD2 », retiré.

## Anomalies

| Test | Gravité | Constat | Correctif prévu |
|---|---|---|---|
| — | — | — | — |

## Bilan

| Catégorie | Total | OK | KO |
|---|---|---|---|
| [B] bloquants | 2 | | |
| [M] majeurs | 3 | | |

**Décision :** à prononcer (GO / NO-GO).
