# Mémoire de WebView2 : mesure par MCP

Écart « mémoire WebView2 non mesurée » de `audit-parite.md` (complète `performances.md`, scénarios P1, P3,
P6 et P11). **Ce document décrit le protocole ; la mesure réelle se fait en recette**, sous Windows 11, par le
pilotage MCP (`ComicRust-Tauri-mcp.exe --mcp`, voir `MCP-tauri.md`).

## 1. Commande `diagnostic_memoire`
Lecture seule, sans argument ; dans la liste `invoke` du serveur MCP (`mcp/outils.rs`, `COMMANDES_LECTURE`).
Code : `src/memoire.rs` (logique testée sous Linux) et `src/commandes/diagnostic.rs`. Aucune dépendance ajoutée
(`cargo deny` inchangé) : sous Windows, deux fonctions de `windows-sys` déjà présent (`Win32_System_Diagnostics_ToolHelp`,
`Win32_System_ProcessStatus`).

```json
{
  "horodatage": "2026-11-29 10:00:00", "systeme": "windows x86_64", "mesureDisponible": true,
  "principal": { "pid": 1234, "nom": "ComicRust-Tauri-mcp.exe", "workingSet": 125829120, "octetsPrives": 83886080 },
  "enfants": [ { "pid": 2345, "nom": "msedgewebview2.exe", "workingSet": …, "octetsPrives": … }, … ],
  "workingSetEnfants": …, "octetsPrivesEnfants": …, "workingSetTotal": …, "octetsPrivesTotal": …,
  "nbLivres": 5012,
  "cachePages": { "entrees": 6, "octets": 31457280 },
  "couvertures": { "entrees": 5012, "octets": 187000000 }
}
```

- **principal** : le processus de ComicRust ; **enfants** : tous ses descendants (processus WebView2 :
  navigateur, rendu, GPU, réseau, utilitaires ; un script Python en cours apparaît aussi, sous son nom).
- **workingSet** : mémoire physique occupée (*working set*, colonne « Plage de travail » du Gestionnaire des
  tâches) ; **octetsPrives** : mémoire privée engagée (*private bytes*, `PrivateUsage`, colonne « Mémoire
  (plage de travail privée) » à peu près). Linux (tests) : `VmRSS` et `RssAnon`.
- Les **totaux** additionnent principal + enfants : c'est le chiffre à comparer aux seuils. Le *working set*
  compte plusieurs fois les pages partagées entre processus WebView2 : préférer `octetsPrivesTotal`.
- **cachePages** : pages du lecteur gardées en mémoire par le processus principal ; **couvertures** : fichiers
  du cache disque `data\couvertures` (sur disque, pas en mémoire : la WebView garde les images affichées dans
  son propre cache, compté dans les processus enfants).
- `mesureDisponible: false` (autre système, ou exécutable compilé sans la fonction `app`) : processus non mesurés.

Appel MCP : outil `invoke` avec `{ "command": "diagnostic_memoire" }`. Les octets se convertissent en Mo
(÷ 1 048 576).

## 2. Protocole (bibliothèque liée d'environ 5 000 livres)
Cadre de `performances.md` § 1 (machine, version de WebView2, démarrage à froid puis à chaud). Bibliothèque
**liée à ComicRack** de ~5 000 livres, cache des couvertures plein (une première passe de défilement faite
avant la mesure à chaud). Entre deux étapes, attendre 30 s sans toucher à rien (ramasse-miettes du moteur
JavaScript), puis appeler `diagnostic_memoire` **trois fois** à 5 s d'intervalle et garder la médiane.

| # | Moment | Action avant la mesure |
|---|---|---|
| M1 | **Au repos** | lancement, bibliothèque affichée (grille de couvertures, « Bibliothèque » sélectionnée), 30 s d'attente |
| M2 | **Après défilement complet de la grille** | faire défiler la grille de haut en bas puis de bas en haut (MCP : `scroll` répété, ou touche Fin puis Début), taille de couvertures par défaut |
| M3 | **Après ouverture de 3 livres** | ouvrir 3 livres (un CBZ local, un CBR sur le NAS, un PDF), tourner 20 pages dans chacun, les fermer, revenir à la bibliothèque |
| M4 | **Après 10 min** | laisser l'application ouverte 10 min sans action (surveillance de la base active) |

Relever pour chaque étape : `octetsPrivesTotal`, `workingSetTotal`, `principal.octetsPrives`,
`octetsPrivesEnfants`, le nombre et le nom des enfants, `cachePages.entrees`. Joindre le JSON brut de M1 et M4.

## 3. Seuils indicatifs (à confirmer par la première mesure)
| Mesure | Seuil indicatif | Si dépassé |
|---|---|---|
| M1 `octetsPrivesTotal` | < 400 Mo | comparer principal / enfants (`performances.md` § 4) |
| M2 − M1 | < 150 Mo | grille : couvertures gardées hors de la zone visible (virtualisation), tas JS |
| M3 − M1 | < 100 Mo, `cachePages.entrees` revenu à 0 après fermeture | cache des pages ou livres non libérés |
| M4 − M3 | < 5 % (palier, pas de pente) | fuite : répéter M2/M3 cinq fois, une croissance linéaire en est une |
| `principal.octetsPrives` | < 150 Mo pour 5 000 livres | bibliothèque en mémoire, vue en cache |

Ces seuils viennent de `performances.md` (P1, P3, P6, P11) ; ils seront ajustés après la première mesure
réelle, qui devient la référence de non-régression des versions suivantes.

## 4. Rapport
Tableau M1…M4 (Mo), machine, version de WebView2, nombre de livres, verdict par seuil. À coller dans la recette
de la version et à reporter dans `audit-parite.md` (ligne « Couvertures, performance »).
