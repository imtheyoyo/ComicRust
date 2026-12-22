import { mount } from 'svelte';
import './app.css';
import App from './App.svelte';
import { installerDialogues } from './lib/dialogue';
import { installerErreursJs } from './lib/erreursJs';

// Erreurs JavaScript non rattrapées : notées dans data\plantage.txt (avant tout le reste).
installerErreursJs();

// Dialogues natifs (Ctrl+O, « Retrouver le fichier »…) : branchés seulement si un dialogue existe.
installerDialogues();

const cible = document.getElementById('app')!;

// Version web : connexion d'abord, puis l'application (`components/web/Racine.svelte`).
// Test écrit en toutes lettres : Vite retire alors la branche (et ses modules) de l'autre paquet.
if (import.meta.env.MODE === 'web') {
  void Promise.all([import('./components/web/Racine.svelte'), import('./lib/web/pressePapiers')]).then(([racine, presse]) => {
    presse.installerPressePapiers();
    mount(racine.default, { target: cible });
  });
} else {
  mount(App, { target: cible });
}
