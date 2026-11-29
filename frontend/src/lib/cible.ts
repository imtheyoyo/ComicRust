/**
 * Élément visé par un évènement, **sans supposer que la cible est un élément**.
 *
 * `e.target` n'est pas toujours un `Element` : un évènement envoyé à `document` ou à `window`
 * (`document.dispatchEvent(new KeyboardEvent('keydown', …))`, pilotage par le MCP, extension
 * d'accessibilité) a pour cible `document` ou `window`, qui n'ont ni `closest` ni `matches`.
 * Les gestionnaires passent donc par cette fonction au lieu de `(e.target as HTMLElement)`
 * (recette tauri-v1.0.7 : « e.target?.closest is not a function »). Un test statique Rust
 * (`tests_cible_evenement.rs`) interdit ces conversions ailleurs qu'ici.
 *
 * @param repliFocus cible qui n'est pas un élément (`document`, `window`) : `true` (clavier)
 *   renvoie l'élément qui a le focus, `false` (souris, pointeur) renvoie `null`.
 */
export function elementCible(e: Event, repliFocus = true): Element | null {
  const t = e.target;
  if (t instanceof Element) return t;
  // Nœud texte (sélection, glisser) : son élément parent.
  if (t instanceof Node && t.parentElement) return t.parentElement;
  if (!repliFocus || typeof document === 'undefined') return null;
  return document.activeElement;
}

/** La cible de l'évènement (ou, au clavier, l'élément focalisé) est dans `selecteur`. */
export function cibleDans(e: Event, selecteur: string, repliFocus = true): boolean {
  return !!elementCible(e, repliFocus)?.closest(selecteur);
}
