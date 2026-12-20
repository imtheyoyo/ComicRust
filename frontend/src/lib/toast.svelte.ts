// Messages passagers de l'interface (toasts) : une seule pile, en bas à droite, partagée par la vue
// Bibliothèque (erreurs d'action, retours brefs) et les autres composants. Les ERREURS restent
// affichées jusqu'à leur fermeture (bouton « Fermer ») ; les SUCCÈS / INFOS disparaissent seuls après
// quelques secondes. L'opération de fond (lib/operationFond.svelte.ts, PastilleOperation) garde sa
// propre pastille : elle s'empile au-dessus de celle-ci (voir App.svelte).

/** Durée d'affichage d'un message de succès ou d'information (ms). */
export const DUREE_INFO_MS = 4000;

export interface Toast {
  id: number;
  type: 'erreur' | 'info';
  texte: string;
  /** Clé de remplacement : un nouveau message de même clé prend la place du précédent. */
  cle?: string;
  /** Identifiant de test (`data-testid`) du message. */
  testid?: string;
}

interface OptionsToast {
  cle?: string;
  testid?: string;
  /** Durée d'affichage d'une information (ms) ; sans effet pour une erreur. */
  duree?: number;
}

class Toasts {
  liste = $state<Toast[]>([]);
  private suivant = 1;
  private minuteurs = new Map<number, ReturnType<typeof setTimeout>>();

  /** Erreur : reste affichée jusqu'à fermeture. */
  erreur(texte: string, options: OptionsToast = {}): number {
    return this.ajouter('erreur', texte, options);
  }

  /** Succès ou information : disparaît seule. */
  info(texte: string, options: OptionsToast = {}): number {
    return this.ajouter('info', texte, options);
  }

  private ajouter(type: Toast['type'], texte: string, o: OptionsToast): number {
    if (o.cle) this.retirerCle(o.cle);
    const id = this.suivant++;
    this.liste.push({ id, type, texte, cle: o.cle, testid: o.testid });
    if (type === 'info') this.minuteurs.set(id, setTimeout(() => this.fermer(id), o.duree ?? DUREE_INFO_MS));
    return id;
  }

  fermer(id: number): void {
    clearTimeout(this.minuteurs.get(id));
    this.minuteurs.delete(id);
    this.liste = this.liste.filter((t) => t.id !== id);
  }

  /** Retire le message portant cette clé (vue changée, nouvelle action : l'ancien message ne vaut plus). */
  retirerCle(cle: string): void {
    for (const t of this.liste.filter((x) => x.cle === cle)) this.fermer(t.id);
  }
}

export const toasts = new Toasts();
