<script lang="ts">
  // Aide du lecteur sur écran tactile (à la place des raccourcis du clavier, masqués par `mobile.css`).
  const GESTES: Array<[string, string]> = [
    ['Glisser à gauche ou à droite', 'Page suivante ou précédente (inversé en sens manga)'],
    ['Toucher un côté', 'Page suivante ou précédente'],
    ['Toucher le centre', 'Afficher ou masquer les commandes'],
    ['Pincer', 'Agrandir ou réduire'],
    ['Toucher deux fois', 'Agrandir à cet endroit, puis revenir à la page entière'],
    ['Glisser une page agrandie', 'Se déplacer dans la page, sans en changer'],
  ];
</script>

<dl class="gestes" data-testid="aide-gestes">
  {#each GESTES as [geste, effet] (geste)}<dt>{geste}</dt><dd>{effet}</dd>{/each}
</dl>

<style>
  dl { margin: 0; }
  dt { font-weight: 600; }
  dd { margin: 0 0 10px; color: var(--cr-texte-discret); }
</style>
