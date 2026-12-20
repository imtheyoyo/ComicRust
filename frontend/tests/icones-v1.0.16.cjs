// Tests Playwright (mode simulé) du lot D de la tauri-v1.0.16 : les emojis et symboles Unicode servant
// d'icônes sont remplacés par des SVG (composant Icone) : plus de pictogramme dans le texte des boutons
// de la barre d'outils, de la barre latérale et du menu Plus ; chaque <svg> d'icône est masqué aux
// lecteurs d'écran ou titré ; la couleur suit `currentColor` (donc le thème).
//
// Usage : `npx vite --port 5394` dans frontend/, puis
//   node tests/icones-v1.0.16.cjs [http://localhost:5394] [chemin du module playwright]
const base = process.argv[2] ?? 'http://localhost:5394';
const { chromium } = require(process.argv[3] ?? '/home/claude/.npm-global/lib/node_modules/playwright');

let echecs = 0;
function ok(cond, msg) {
  if (!cond) { echecs++; console.log('  ÉCHEC :', msg); } else console.log('  ok :', msg);
}

/** Pictogrammes qui ne doivent plus apparaître dans le texte des boutons. */
const PICTOGRAMMES = /[⚠✖✕★☆📋✏🔍⬆⬇✓✔📜➕➖📂📁◀▶📚⟳🔄▦🗑▼▲📄📖⚙☰⛶ℹ🔒⏹⏮🕘👁🙈⎘↺]/u;

async function ouvrir(browser) {
  const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
  page.on('pageerror', (e) => { echecs++; console.log('  ERREUR PAGE :', e.message); });
  await page.goto(`${base}/`);
  await page.waitForSelector('[data-testid=grille] [data-index], [data-testid=tableau]');
  await page.waitForTimeout(600);
  return page;
}

/** Textes (contenu rendu + nom accessible) de tous les boutons d'une zone. */
const textesBoutons = (page, zone) =>
  page.locator(`${zone} button`).evaluateAll((l) => l.map((b) => `${b.textContent} ${b.getAttribute('aria-label') ?? ''}`.trim()));

async function testTexte(browser) {
  console.log('Plus de pictogramme Unicode dans les boutons');
  const page = await ouvrir(browser);
  for (const [nom, zone] of [['barre d\'outils', 'header[role=toolbar]'], ['barre latérale', 'nav[aria-label="Navigation principale"]']]) {
    const t = await textesBoutons(page, zone);
    ok(t.length > 0, `${nom} : des boutons trouvés (${t.length})`);
    const mauvais = t.filter((x) => PICTOGRAMMES.test(x));
    ok(mauvais.length === 0, `${nom} : aucun pictogramme (${mauvais.join(' | ')})`);
  }
  await page.locator('[data-testid=menu-plus]').click();
  await page.waitForSelector('[data-testid=menu-contextuel]');
  const entrees = await textesBoutons(page, '[data-testid=menu-contextuel]');
  ok(entrees.length >= 3, `menu Plus : ${entrees.length} entrées`);
  ok(entrees.every((x) => !PICTOGRAMMES.test(x)), `menu Plus : aucun pictogramme (${entrees.join(' | ')})`);
  ok((await page.locator('[data-testid=menu-contextuel] svg[data-icone]').count()) >= 3, 'menu Plus : les entrées portent des icônes SVG');
  const nomPlus = await page.locator('[data-testid=menu-contextuel] [data-menu=lancer-scan]').count();
  if (nomPlus) {
    const nom = (await page.locator('[data-testid=menu-contextuel] [data-menu=lancer-scan]').innerText()).trim();
    ok(/^Lancer le scan/.test(nom), `nom accessible sans emoji : « ${nom} »`);
  }
  await page.keyboard.press('Escape');
  await page.close();
}

async function testAccessibilite(browser) {
  console.log('Chaque icône SVG est masquée ou titrée');
  const page = await ouvrir(browser);
  await page.locator('[data-testid=menu-plus]').click();
  await page.waitForSelector('[data-testid=menu-contextuel]');
  const svgs = await page.locator('svg[data-icone]').evaluateAll((l) => l.map((s) => ({
    nom: s.getAttribute('data-icone'),
    cache: s.getAttribute('aria-hidden') === 'true',
    titre: s.getAttribute('role') === 'img' && !!s.querySelector('title')?.textContent,
  })));
  ok(svgs.length > 10, `${svgs.length} icônes affichées`);
  const sans = svgs.filter((s) => !s.cache && !s.titre).map((s) => s.nom);
  ok(sans.length === 0, `toutes les icônes sont aria-hidden ou titrées (${sans.join(', ')})`);
  // Un bouton qui n'avait qu'un emoji garde un nom accessible.
  const muets = await page.locator('button').evaluateAll((l) => l
    .filter((b) => b.querySelector('svg[data-icone]') && !b.textContent.trim())
    .filter((b) => !(b.getAttribute('aria-label') || b.getAttribute('title')))
    .map((b) => b.outerHTML.slice(0, 80)));
  ok(muets.length === 0, `boutons à icône seule : tous nommés (${muets.join(' | ')})`);
  await page.close();
}

async function testCouleur(browser) {
  console.log('Les icônes suivent currentColor (donc le thème)');
  const page = await ouvrir(browser);
  const attrs = await page.locator('svg[data-icone]').evaluateAll((l) => l.map((s) => [s.getAttribute('stroke'), s.getAttribute('fill')]));
  ok(attrs.length > 0 && attrs.every(([s]) => s === 'currentColor'), 'stroke="currentColor" sur chaque icône');
  ok(attrs.every(([, f]) => f === 'none' || f === 'currentColor'), 'fill = none ou currentColor (aucune couleur en dur)');
  const svg = page.locator('nav[aria-label="Navigation principale"] svg[data-icone]').first();
  const avant = await svg.evaluate((s) => getComputedStyle(s).stroke);
  await page.addStyleTag({ content: 'nav[aria-label="Navigation principale"] button { color: rgb(200, 10, 30) !important; }' });
  const apres = await svg.evaluate((s) => getComputedStyle(s).stroke);
  ok(apres === 'rgb(200, 10, 30)' && apres !== avant, `couleur suivie (${avant} → ${apres})`);
  await page.close();
}

(async () => {
  const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME, args: ['--no-sandbox'] } : {});
  try {
    await testTexte(browser);
    await testAccessibilite(browser);
    await testCouleur(browser);
  } finally {
    await browser.close();
  }
  console.log(echecs ? `\n${echecs} ÉCHEC(S)` : '\nTout est passé.');
  process.exit(echecs ? 1 : 0);
})();
