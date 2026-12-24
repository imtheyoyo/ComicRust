/** Action Svelte : prend le focus à l'apparition (choix sûr d'une confirmation, titre d'une étape). L'attribut
 *  `autofocus` ne suffit pas : Svelte l'ignore quand un autre élément a déjà le focus. */
export function prendreFocus(noeud: HTMLElement): void {
  queueMicrotask(() => noeud.focus());
}
