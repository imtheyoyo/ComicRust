// Transport « web » (docs/docker/API.md) : commandes par `POST /api/cmd/<nom>`, événements par SSE
// (`GET /api/evenements`). Même forme que `invoke` / `listen` : résultat JSON, rejet avec le texte
// français de l'erreur. N'est chargé que par le paquet web.

import { capacites, disponible } from './cible';

const NON_DISPONIBLE = "Cette fonction n'est pas disponible dans la version Docker.";
const INJOIGNABLE = 'Serveur ComicRust injoignable : vérifiez le réseau, puis réessayez.';

/** Réponse HTTP en erreur. */
export interface ErreurHttp {
  statut: number;
  message: string;
  /** En-tête `Retry-After` (429), en secondes. */
  attente?: number;
}

/** Une session est ouverte : sa perte (401) renvoie à l'écran de connexion. */
let connecte = false;
let rechargement = false;

export function sessionOuverte(): void {
  connecte = true;
}

/** Session perdue ou fermée : on recharge la page, qui repart d'un état vierge (écran de connexion). */
export function quitter(): void {
  if (rechargement) return;
  connecte = false;
  rechargement = true;
  location.reload();
}

/** Développement seulement : `?simule` remplace le serveur (`simuleWeb.ts`), absent du paquet publié. */
const SIMULE = import.meta.env.DEV && new URLSearchParams(location.search).has('simule');

/** Appel brut. Rejette avec une `ErreurHttp` (statut 0 : serveur injoignable). */
export async function requete<T>(chemin: string, corps?: unknown): Promise<T> {
  if (SIMULE) return (await import('./simuleWeb')).requeteSimulee(chemin, corps) as Promise<T>;
  let reponse: Response;
  let texte: string;
  try {
    reponse = await fetch(chemin, corps === undefined
      ? { credentials: 'same-origin', cache: 'no-store' }
      : {
          method: 'POST',
          credentials: 'same-origin',
          headers: { 'Content-Type': 'application/json', 'X-ComicRust': '1' },
          body: JSON.stringify(corps),
        });
    texte = await reponse.text();
  } catch {
    throw { statut: 0, message: INJOIGNABLE } satisfies ErreurHttp;
  }
  if (!reponse.ok) {
    const attente = Number(reponse.headers.get('Retry-After'));
    throw {
      statut: reponse.status,
      message: texte.trim() || `Erreur ${reponse.status} du serveur.`,
      attente: Number.isFinite(attente) && attente > 0 ? attente : undefined,
    } satisfies ErreurHttp;
  }
  return (texte ? JSON.parse(texte) : null) as T;
}

/** Commande dont l'appelant veut connaître le statut : rejette avec une `ErreurHttp`. */
export async function commandeWeb<T>(commande: string, args?: object): Promise<T> {
  if (!disponible(commande)) throw { statut: 501, message: NON_DISPONIBLE } satisfies ErreurHttp;
  try {
    return await requete<T>(`/api/cmd/${encodeURIComponent(commande)}`, args ?? {});
  } catch (e) {
    if ((e as ErreurHttp).statut === 401 && connecte) quitter();
    throw e;
  }
}

/** Équivalent d'`invoke` : rejette avec le texte de l'erreur. */
export async function appelerWeb<T>(commande: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await commandeWeb<T>(commande, args);
  } catch (e) {
    throw texteErreur(e);
  }
}

/** Texte d'une erreur, quelle que soit sa forme. */
export const texteErreur = (e: unknown): string => (e as ErreurHttp | null)?.message ?? String(e);

// ───────────────────────────── Événements (SSE) ─────────────────────────────

type Rappel = (charge: unknown) => void;

const abonnes = new Map<string, Set<Rappel>>();
const ecoutes = new Map<string, (e: Event) => void>();
const reconnexions = new Set<() => void>();
let source: EventSource | null = null;
let ouverture: Promise<void> | null = null;
let coupee = false;

/** Attente maximale de l'ouverture du flux avant de rendre la main à l'abonné (ms). */
const ATTENTE_OUVERTURE_MS = 3000;
const DELAI_REPRISE_MS = 3000;

function brancher(nom: string): void {
  if (!source) return;
  const ancien = ecoutes.get(nom);
  if (ancien) source.removeEventListener(nom, ancien);
  const ecoute = (e: Event) => {
    let charge: unknown;
    try {
      charge = JSON.parse((e as MessageEvent<string>).data);
    } catch {
      console.warn(`événement ${nom} illisible`);
      return;
    }
    abonnes.get(nom)?.forEach((f) => f(charge));
  };
  ecoutes.set(nom, ecoute);
  source.addEventListener(nom, ecoute);
}

function ouvrirFlux(): Promise<void> {
  if (source) return ouverture ?? Promise.resolve();
  const flux = new EventSource('/api/evenements');
  source = flux;
  ecoutes.clear();
  for (const nom of abonnes.keys()) brancher(nom);
  ouverture = new Promise((resoudre) => {
    const delai = setTimeout(resoudre, ATTENTE_OUVERTURE_MS);
    flux.onopen = () => {
      clearTimeout(delai);
      resoudre();
      // Après une coupure, des événements ont pu être perdus : l'application relit l'état.
      if (coupee) {
        coupee = false;
        reconnexions.forEach((f) => f());
      }
    };
  });
  flux.onerror = () => {
    coupee = true;
    // Coupure simple : le navigateur se reconnecte seul. Flux refusé (401, 502…) : il abandonne.
    if (flux.readyState !== EventSource.CLOSED) return;
    source = null;
    setTimeout(() => {
      void requete('/api/session')
        .catch((e) => {
          if ((e as ErreurHttp).statut === 401 && connecte) quitter();
        })
        .finally(() => {
          if (!rechargement && capacites()) void ouvrirFlux();
        });
    }, DELAI_REPRISE_MS);
  };
  return ouverture;
}

/** Équivalent de `listen` : renvoie la fonction de désabonnement. */
export async function ecouterWeb(nom: string, rappel: Rappel): Promise<() => void> {
  let liste = abonnes.get(nom);
  if (!liste) abonnes.set(nom, (liste = new Set()));
  const nouveau = liste.size === 0 && !ecoutes.has(nom);
  liste.add(rappel);
  if (SIMULE) {
    if (nouveau) {
      ecoutes.set(nom, () => {});
      (await import('./simuleWeb')).ecouterWebSimule(nom, (c) => abonnes.get(nom)?.forEach((f) => f(c)));
    }
    return () => void abonnes.get(nom)?.delete(rappel);
  }
  const pret = ouvrirFlux();
  if (nouveau) brancher(nom);
  await pret;
  return () => void abonnes.get(nom)?.delete(rappel);
}

/** Transmet aux abonnés des événements gardés par le serveur, comme s'ils arrivaient (reprise d'un script). */
export function rejouerEvenements(liste: Array<{ nom: string; charge: unknown }>): void {
  for (const { nom, charge } of liste) abonnes.get(nom)?.forEach((f) => f(charge));
}

/** `rappel` est appelé quand le flux d'événements revient après une coupure. */
export function surReconnexion(rappel: () => void): () => void {
  reconnexions.add(rappel);
  return () => void reconnexions.delete(rappel);
}

if (SIMULE) Object.assign(globalThis, { __comicrustCouper: () => reconnexions.forEach((f) => f()) });

export async function deconnecter(): Promise<void> {
  try {
    await requete('/api/deconnexion', {});
  } finally {
    quitter();
  }
}
