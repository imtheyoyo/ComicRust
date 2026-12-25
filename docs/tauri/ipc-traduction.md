# Traduction automatique des textes des scripts (version 1.0.23)

Demande de Yoyo du 21/12/2026 : quand le plugin Comic Vine (ou un autre script) renvoie des informations
dans une autre langue que celle du programme (le français), ComicRust les traduit en français dans les champs
**Résumé, Notes, Critique et Informations de numérisation**. La traduction **remplace** le texte d'origine.
L'option est **désactivée par défaut** (Réglages, bloc « Traduction automatique »). Le service est au choix
**DeepL** ou **Google Cloud Translation**, avec la clé d'API de l'utilisateur.

Code : `T/traduction.rs` (clients, détection, découpage, budget), `T/reglages.rs` (`ReglagesTraduction`),
`T/commandes/traduction.rs` (commandes), `T/scripts/hote.rs` (`translate_field`), `C/scripting/runner.rs`
(point d'accroche), `F/components/DialogReglages.svelte`. Tests : `T/tests_traduction.rs`,
`T/tests_scripts.rs`, `C/scripting/tests.rs`. (`T` = `crates/comicrust-tauri/src`, `C` = `crates/comicrust-core/src`,
`F` = `frontend/src`.)

## Où la traduction a lieu

Le script Python tourne dans un processus séparé et envoie ses modifications par `changes`. L'hôte Rust
(`Session::changes`, `runner.rs`) les valide, puis passe chaque texte des quatre champs à
`ScriptHost::translate_field` **avant** de l'accepter. C'est le seul point commun aux trois chemins :
menu avec aperçu, automatismes au fil de l'eau et hook Editor (fenêtre Infos). Conséquences :
- l'aperçu montre déjà le texte français (la ligne peut être décochée) ;
- `ComicInfo.xml` est écrit depuis la fiche, donc avec la traduction ;
- aucun appel réseau ne se fait pendant une écriture : ni garde d'édition, ni transaction de la base ne sont tenues ;
- la saisie manuelle dans la fenêtre Infos n'est **jamais** traduite ;
- le script Python ne voit pas la clé et ne reçoit pas la traduction dans ses propres variables.

## Règles de traduction (`traduction.rs`)

- Texte déjà français (au moins 3 mots courants français, trois fois plus que de mots anglais) : jamais envoyé.
- Le texte est découpé **par ligne** ; seules les lignes qui contiennent une phrase (au moins 4 mots) et aucune
  adresse web sont envoyées. Les signatures techniques (« Bedetheque.com - date », « BD2 scraper vX ») restent telles quelles.
- Les lignes sont envoyées par lots (40 lignes ou 20 000 caractères au plus). Langue détectée par le service = français : la ligne est gardée.
- Cache par exécution : le même texte n'est payé qu'une fois.
- Garde-fous par exécution : 200 000 caractères au plus ; trois échecs consécutifs (ou une clé refusée, un quota épuisé)
  arrêtent la traduction ; deux nouveaux essais après un 429 ou une panne 5xx ; arrêt demandé = plus aucune requête.
  Chaque requête est limitée à 30 s.
- En cas d'échec, le **texte d'origine est gardé** et une ligne d'avertissement va au journal du script
  (jamais le texte ni la clé).
- Langue du programme : constante `LANGUE_PROGRAMME = "fr"` (l'interface n'est pas traduisible).

## Services

| Service | Adresse | Authentification | Corps |
|---|---|---|---|
| DeepL | `https://api.deepl.com/v2/translate` (clé finissant par `:fx` : `https://api-free.deepl.com`) | en-tête `Authorization: DeepL-Auth-Key <clé>` | `{"text":[…],"target_lang":"FR"}` → `translations[].text`, `detected_source_language` |
| Google | `https://translation.googleapis.com/language/translate/v2` | en-tête `x-goog-api-key: <clé>` | `{"q":[…],"target":"fr","format":"text"}` → `data.translations[].translatedText`, `detectedSourceLanguage` |

| Google gratuit (v1.0.24, `service: "gratuit"`) | `https://translate.googleapis.com/translate_a/single?client=gtx&sl=auto&tl=fr&dt=t` | aucune (service web, non officiel) | formulaire `q=<texte>` (le texte ne passe pas dans l'adresse) → `[[["trad","orig",…],…], null, "langue"]` |

Le service gratuit n'a aucune garantie : une ligne par requête, 600 ms au moins entre deux requêtes, 4 500 caractères au plus par
ligne (une ligne plus longue reste telle quelle), 30 000 caractères au plus par exécution ; un 429 est traité comme une panne
passagère (deux nouveaux essais). Un avertissement est affiché dans les Réglages. Il n'a pas de clé : `lire_reglages_traduction`
renvoie `service: "gratuit"` et les deux « définie » restent inchangés.

La clé n'est jamais dans l'adresse. Les messages d'erreur réseau en sont débarrassés.

## Réglages (`comicrust-tauri.json`, section `traduction`)

`actif` (absent = non), `service` (`deepl` par défaut, `google` ou `gratuit`), `cleDeepl`, `cleGoogle`.
Les clés sont **chiffrées** comme les mots de passe MySQL (`comicrust_core::secret`, DPAPI, liées au compte Windows) :
illisibles sur un autre PC (à ressaisir) ; hors Windows elles ne sont pas conservées. `Debug` les masque.
Les réglages sont relus à chaque exécution de script : l'option agit sans redémarrage.

## Commandes

| Commande | Arguments | Réponse |
|---|---|---|
| `lire_reglages_traduction` | — | `{ actif, service, deeplDefinie, googleDefinie }` (jamais de clé) |
| `enregistrer_reglages_traduction` | `reglages: { actif?, service? }`, `cleDeepl?: string`, `cleGoogle?: string` (absente = inchangée, `""` = effacée) | même forme que la lecture |
| `tester_traduction` | — | phrase d'essai traduite, ou message d'erreur (bouton « Tester la connexion ») |

Sur le serveur Docker (`docker-v0.5.0`) : mêmes commandes, clés chiffrées par le serveur (`clesChiffrees`), arrêt immédiat d'une traduction en cours ;
voir [API.md](../docker/API.md), section 12.10.

## Confidentialité et coûts

Les résumés, notes et critiques sont envoyés au service choisi. Les quotas et tarifs sont ceux du compte de l'utilisateur
chez DeepL ou Google ; le plafond de 200 000 caractères par exécution limite seulement les excès.
