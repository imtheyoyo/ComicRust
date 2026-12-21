# Recette ComicRust Tauri tauri-v1.0.24

| | |
|---|---|
| Version | tauri-v1.0.24 (traduction : Google Traduction gratuit, sans clé) |
| Paquet | `ComicRust-Tauri-tauri-v1.0.24-windows-x64.zip` (+ `ComicRust-Tauri-tauri-v1.0.24-symboles-pdb.zip`, à part) |
| SHA-256 | `1dbdd852336335b3bfd95f10242be0bb575cf1f27ed7d9698502b70a59974893` |
| Contenu | Troisième service de traduction « Google Traduction (gratuit, sans clé) » avec avertissement, débit limité et plafond par exécution |
| Origine | Demande de Yoyo du 21/12/2026 |

**Règle de passage :** tous les tests **[B]** (bloquants) doivent être OK. Un test **[M]** (majeur)
en échec est accepté seulement s'il est noté dans « Anomalies » avec un correctif prévu.
Les tests **[m]** (mineurs) n'empêchent pas le passage.

> Utiliser des livres de test, sans modifier les fichiers existants (aperçu sans appliquer, ou copie de quelques livres).
> Ce service n'a pas de clé : ces tests s'exécutent tous sans clé d'API. Le plugin Comic Vine demande votre clé Comic Vine.

---

## 0. Déjà vérifié automatiquement (pour information)

| Vérification | Où | Résultat |
|---|---|---|
| rustfmt, clippy `-D warnings` (deux configurations), `cargo test --all`, `cargo deny`, tests Python, `svelte-check`, `vite build` | local | OK |
| Client gratuit contre un faux serveur : adresse, formulaire encodé (accents, espaces), texte absent de l'adresse, segments recollés, langue détectée, 429 = panne passagère | local (`tests_traduction.rs`) | OK |
| Une ligne par requête, pause de 600 ms, ligne de plus de 4 500 caractères gardée, plafond de 30 000 caractères par exécution, aucune clé demandée, service enregistré dans les réglages | local (`tests_traduction.rs`) | OK |
| CI Windows + Ubuntu, build de la release Windows | CI | OK |

## 1. Mise à jour

- [x] **P-01 [B]** La mise à jour intégrée installe la 1.0.24 et l'application redémarre avec la bibliothèque intacte. *(vérifié par Claude sur la copie autonome : version 1.0.24, 61 livres)*

## 2. Réglages

- [x] **GR-01 [B]** Réglages, bloc « Traduction automatique » : la liste des services propose « Google Traduction (gratuit, sans clé) ». La choisir masque le champ de clé et affiche un avertissement (service non officiel, conditions d'utilisation de Google, débit limité). *(vérifié par Claude : trois options, pas de champ de clé, avertissement présent)*
- [x] **GR-02 [B]** Avec ce service : « Tester la connexion » est actif sans clé et affiche une phrase d'essai traduite en français. *(vérifié par Claude : phrase traduite par le vrai service)*
- [ ] **GR-03 [M]** Revenir à DeepL ou à Google avec clé : le champ de clé réapparaît, l'état « Clé enregistrée » de chaque service est conservé. Fermer et relancer ComicRust : le service choisi est conservé.

## 3. Traduction des textes des scripts

- [x] **GR-04 [B]** Option activée avec le service gratuit : lancer Comic Vine (ou un script d'essai qui écrit un Résumé en anglais) sur un livre de test. L'aperçu propose un Résumé **en français**. *(vérifié par Claude sur un livre de test avec le script d'essai, sans appliquer)*
- [x] **GR-05 [M]** Les lignes techniques d'un texte (adresse web, signature courte comme `Bedetheque.com - 21/12/2026`) restent inchangées ; seules les phrases sont traduites. *(vérifié par Claude : la signature reste inchangée)*
- [ ] **GR-06 [M]** Sur une dizaine de livres de test d'un coup : le script va jusqu'au bout, plus lentement qu'avec DeepL (environ une demi-seconde par phrase) ; si le service refuse (message « momentanément indisponible » ou limite atteinte), les textes d'origine sont gardés et le journal l'indique, sans blocage.
- [ ] **GR-07 [m]** « Annuler » pendant l'exécution : le script s'arrête en quelques secondes.
- [ ] **GR-08 [m]** Option désactivée : aucun texte n'est traduit, quel que soit le service choisi.

## 4. Non-régression

- [ ] **N-01 [B]** Traduction avec DeepL ou Google (clé), scripts sans option, extraction de pages, bibliothèque, listes, lecteur : fonctionnement inchangé.
- [ ] **N-02 [m]** Les autres blocs des Réglages s'ouvrent et s'enregistrent comme avant.

---

## Anomalies

*(à remplir pendant la recette)*

## Limites connues

- Le service gratuit n'est pas officiel : il peut changer ou bloquer sans préavis.
- Seule la traduction vers le français est gérée.
- La signature cryptographique des mises à jour reste en attente.

## Bilan

| Décision | |
|---|---|
| **GO / NO-GO** | GO prononcé par Yoyo le 21/12/2026 (les tests sur sa bibliothèque réelle restent à faire de son côté) |
