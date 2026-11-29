# Contrat IPC : mise à jour des scripts d'exemple (`tauri-v1.0.6`)

Contrat entre le backend (`crates/comicrust-tauri`, module `scripts_maj`) et le front (`frontend/`,
`lib/scriptsMaj.svelte.ts`, onglet « Mises à jour » de `DialogScripts.svelte`, bandeau de
`BandeauMaj.svelte`). Mêmes règles que les autres contrats : commandes `invoke`, promesse rejetée avec un
**texte en français**, JSON en **camelCase**, **aucune logique métier côté front**. Fonctionnement vu de
l'utilisateur : `docs/scripts.md` (« Mettre à jour les scripts d'exemple seuls »).

## Commandes

- `scripts_maj_verifier() -> VerifScripts` (`async`, **lecture seule**, autorisée par `invoke` du serveur
  MCP) : télécharge le manifeste publié et classe les fichiers. Rejetée si GitHub est injoignable, si le
  manifeste est absent ou invalide (chemin douteux, format plus récent…) ou si la version minimale de
  l'application n'est pas atteinte (messages : voir « Messages d'erreur »).
- `scripts_maj_installer(chemins: string[]) -> ResultatMajScripts` (`async`) : installe les fichiers
  choisis du lot publié (manifeste relu, classement refait), tout ou rien, puis relit le dossier des
  scripts (comme `scripts_recharger`). Rejetée pendant une installation de ComicRust (`maj_installer`),
  pendant un script (menu, application de ses modifications, automatisme), pendant une autre installation
  de scripts, pour un chemin absent du lot publié ou retiré du lot, et pour toute erreur de
  téléchargement ou d'empreinte (« … : rien n'a été modifié »). Un chemin « à jour » est ignoré ; une
  liste sans fichier à installer rend un bilan vide. Pas d'événement : la réponse arrive à la fin.

## Types

```ts
type EtatFichierScript = 'aJour' | 'miseAJour' | 'nouveau' | 'modifie' | 'supprime' | 'retire';

type ChangementScript = {
  chemin: string;     // relatif à scripts\ (séparateur /)
  etat: EtatFichierScript;
  taille: number;     // taille publiée en octets (0 pour « retire »)
  coche: boolean;     // coché par défaut : miseAJour et nouveau
  nouvelleVersion: boolean; // version publiée ≠ version livrée à l'origine (voir « Classement »)
};

type VerifScripts = {
  versionLot: string;                 // lot publié, "AAAA.MM.JJ[.N]"
  versionLotInstallee: string | null; // scripts\manifeste.json (absent avant la 1.0.6)
  versionMinimale: string;            // version minimale de ComicRust demandée par le lot
  versionApplication: string;         // version comparée (COMICRUST_SIMULER_VERSION en recette)
  lotPlusAncien: boolean;             // lot publié < lot installé : changements vide
  aJour: number;                      // fichiers identiques (non listés)
  disponibles: number;                // changements cochés par défaut
  scriptsAJour: boolean;              // aucun changement avec nouvelleVersion : « Les scripts d'exemple sont à jour. »
  changements: ChangementScript[];    // tout sauf aJour ; tri : catégorie (ordre ci-dessus) puis chemin
};

type BilanScriptsMaj = {
  versionLot: string;
  installes: string[];        // chemins installés (remplacés ou ajoutés)
  sauvegardes: string[];      // fichiers modifiés localement sauvegardés avant remplacement
  dossierSauvegarde?: string; // data\sauvegardes\scripts\<AAAA-MM-JJ_HH-MM-SS>
};

type ResultatMajScripts = { bilan: BilanScriptsMaj; etat: EtatScripts }; // EtatScripts : ipc-scripts.md
```

## Classement

Pour chaque fichier du lot publié, comparé au fichier de `scripts\` :

| État | Condition | Coché |
|---|---|---|
| `aJour` | même SHA-256 que la version publiée | — |
| `miseAJour` | empreinte locale = empreinte livrée (suivi `data\scripts-livres.txt`, sinon `scripts\manifeste.json`) | oui |
| `nouveau` | absent localement et jamais livré | oui |
| `modifie` | empreinte locale inconnue (modifié par l'utilisateur), ou dossier / lien à cet emplacement | non |
| `supprime` | absent localement mais noté comme livré | non |
| `retire` | livré (suivi ou manifeste local), encore présent, absent du lot publié : jamais modifié | — |

`nouvelleVersion` : toujours vrai pour `miseAJour` et `nouveau`, faux pour `retire`. Pour `modifie` et
`supprime`, il compare la version publiée à l'empreinte d'origine du fichier : celle du suivi
(`data\scripts-livres.txt`), sinon celle du manifeste local s'il décrit un autre lot que le lot publié
(après une installation, le manifeste local est le lot publié et ne dit plus rien de l'origine). Empreinte
d'origine inconnue : vrai, par prudence. `scriptsAJour` est vrai quand aucun changement n'a
`nouvelleVersion` : il ne reste que des fichiers seulement signalés (retirés du lot, exemples modifiés ou
supprimés dont la version publiée est celle d'origine) ; l'onglet affiche alors « Les scripts d'exemple
sont à jour. » au-dessus de ces fichiers.

## Manifeste (`scripts-exemples/manifeste.json`, copié dans `scripts\`)

```json
{
  "format": 1,
  "version": "2026.11.29",
  "versionMinimaleApplication": "1.0.5",
  "fichiers": [ { "chemin": "exemples/nettoyage.py", "sha256": "<64 hex minuscules>", "taille": 21400 } ]
}
```

- Le manifeste ne se liste pas lui-même ; `__pycache__`, `*.pyc` et fichiers parasites sont exclus.
- Validation (tout le manifeste est refusé sinon) : format ≤ 1, version du lot numérique, chemins relatifs
  à `/` sans `..`, `.`, composant vide, `\`, `:`, caractère interdit ou nom réservé de Windows, 8 niveaux
  et 200 caractères au plus, pas de doublon (casse ignorée) ni de fichier qui serait aussi un dossier ;
  20 Mio par fichier, 100 Mio et 2 000 fichiers au plus.
- Un test (`manifeste_du_depot_conforme_aux_fichiers`) vérifie qu'il correspond exactement aux fichiers ;
  régénération : `cargo test -p comicrust-tauri --lib regenerer_manifeste_scripts -- --ignored` (version
  du lot = date du jour). `.gitattributes` empêche toute conversion de fin de ligne de `scripts-exemples/`
  (checkout Windows de la CI et de la release : empreintes identiques).

## Messages d'erreur

En tête du message, une phrase compréhensible ; le détail technique éventuel reste entre parenthèses.

| Cas | Message |
|---|---|
| manifeste : code 404 | « Aucun lot de scripts publié à cette adresse (manifeste introuvable, code 404) » |
| manifeste : autre code HTTP | « GitHub a répondu une erreur (code N) : réessaie plus tard » |
| réseau, DNS, délai, coupure, TLS | « GitHub injoignable : vérifie la connexion (détail) » |
| fichier : taille ou empreinte ≠ manifeste | « « chemin » : le fichier téléchargé ne correspond pas au manifeste publié (taille différente / empreinte SHA-256 différente) : installation refusée par sécurité ; si une nouvelle version des scripts vient d'être publiée sur GitHub, son cache peut encore servir l'ancienne pendant quelques minutes : réessaie dans quelques minutes. Rien n'a été modifié. » |
| fichier : code 404 | « « chemin » : introuvable sur GitHub (code 404) alors que le manifeste publié l'annonce ; si une nouvelle version… réessaie dans quelques minutes. Rien n'a été modifié. » |

**Cache de raw.githubusercontent.com.** Les fichiers sont servis par un cache (Fastly,
`Cache-Control: max-age=300`) : juste après une publication, le manifeste et un fichier peuvent venir de
deux versions différentes pendant quelques minutes. Le refus est voulu (la taille et le SHA-256 protègent
l'installation). Le cache n'est pas contourné : vérifié le 29/11/2026, un paramètre de requête unique
(`?t=…`) et l'en-tête `Cache-Control: no-cache` (ou `Pragma: no-cache`) reçoivent la même réponse en
cache (`X-Cache: HIT`, même `Source-Age`). Seule une adresse figée par commit
(`…/ComicRust/<sha>/scripts-exemples/…`, obtenue par l'API GitHub) donnerait un lot cohérent : non retenu
(appel d'API supplémentaire, limité sans authentification).

## Source et garde-fous

- Adresse : `https://raw.githubusercontent.com/imtheyoyo/ComicRust/main/scripts-exemples/` ;
  `COMICRUST_SCRIPTS_URL` la remplace (recette, tests ; jamais montrée dans l'interface) : `https://…`
  ou adresse de la machine (`http://127.0.0.1:…`, `http://localhost:…`) seulement. Client HTTP de
  `maj` : certificats du système, redirections suivies à la main et **HTTPS seulement**, taille bornée.
- Installation : cibles vérifiées avant tout téléchargement (aucun lien symbolique entre `scripts\` et le
  fichier) ; téléchargement dans `data\maj-scripts\nouveaux\`, taille et SHA-256 contrôlés ; sauvegarde
  des fichiers `modifie` cochés ; puis remplacement (anciens fichiers déplacés dans
  `data\maj-scripts\anciens\` le temps de l'opération) ; à la moindre erreur, tout est défait (dossiers
  créés compris). Si un ancien fichier n'a pas pu être remis, il reste dans `data\maj-scripts\anciens\`,
  signalé, et l'installation suivante refuse de démarrer tant que ce dossier n'est pas vidé (jamais
  effacé automatiquement).
- Après succès : `scripts\manifeste.json` remplacé par le manifeste publié, empreintes des fichiers
  installés (et des fichiers livrés d'après l'ancien manifeste local) notées dans
  `data\scripts-livres.txt`, dossier de travail supprimé.

## Interface

- « Gérer les scripts… » ▸ onglet **Mises à jour** : bouton « Rechercher des mises à jour des scripts »,
  liste (catégorie, chemin, taille, case), avertissement sous chaque fichier modifié localement, bouton
  « Mettre à jour » (désactivé sans case cochée ou pendant un script), bilan (dossier de sauvegarde) et
  erreurs en `role="alert"`.
- Démarrage : si « Vérifier les mises à jour au démarrage » est coché (réglage de `maj`), le front appelle
  `scripts_maj_verifier` en silence ; s'il y a des mises à jour (`disponibles > 0`), un bandeau propose
  « Voir… » (ouvre l'onglet) ou « Plus tard ». Erreurs silencieuses.
- Mode simulé (`frontend/src/lib/simuleScriptsMaj.ts`) :
  `?scriptsMaj=ajour|vide|echec|introuvable|version|ancien|echecInstall`.
