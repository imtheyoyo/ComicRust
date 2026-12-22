// En HTTP simple (réseau local, sans proxy), le navigateur n'offre pas `navigator.clipboard` :
// repli sur la copie par sélection pour `writeText`. La copie d'une image reste impossible.

async function copierParSelection(texte: string): Promise<void> {
  const zone = document.createElement('textarea');
  zone.value = texte;
  zone.setAttribute('readonly', '');
  zone.style.position = 'fixed';
  zone.style.opacity = '0';
  // Sous une fenêtre modale, le reste du document est inerte : le champ doit être dedans.
  const actif = document.activeElement as HTMLElement | null;
  (actif?.closest('dialog') ?? document.body).appendChild(zone);
  zone.select();
  const ok = document.execCommand('copy');
  zone.remove();
  actif?.focus({ preventScroll: true });
  if (!ok) throw new Error('presse-papiers indisponible (page servie en HTTP)');
}

export function installerPressePapiers(): void {
  if (navigator.clipboard) return;
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: copierParSelection } });
}
