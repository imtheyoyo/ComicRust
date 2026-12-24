// Fenêtres d'administration de la version web, demandées de n'importe où et affichées par
// `components/web/Racine.svelte`. Paquet web seulement.

class Fenetres {
  /** Réglage de la bibliothèque commune (`chemins` : ouvert avec la vérification des dossiers). */
  base = $state<false | 'tout' | 'chemins'>(false);
  migration = $state(false);
}

export const fenetres = new Fenetres();
