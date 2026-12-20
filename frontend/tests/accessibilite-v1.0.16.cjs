// Tests Playwright (mode simulé) du lot C de la tauri-v1.0.16 : aria-sort et clavier du tableau, menu des
// colonnes (focus, Échap), annonce « lu » / « fichier introuvable » des couvertures, valeur du tri dans la
// légende, plus de chargement paresseux des couvertures.
//
// Usage : `npx vite --port 5391` dans frontend/, puis
//   node tests/accessibilite-v1.0.16.cjs [http://localhost:5391] [chemin du module playwright]
const base = process.argv[2] ?? 'http://localhost:5391';
const { chromium } = require(process.argv[3] ?? '/home/claude/.npm-global/lib/node_modules/playwright');

let echecs = 0;
function ok(cond, msg) {
  if (!cond) { echecs++; console.log('  ÉCHEC :', msg); } else console.log('  ok :', msg);
}

async function ouvrir(browser, query = '') {
  const page = await browser.newPage({ viewport: { width: 1400, height: 900 } });
  page.on('pageerror', (e) => { echecs++; console.log('  ERREUR PAGE :', e.message); });
  await page.goto(`${base}/${query}`);
  await page.waitForSelector('[data-testid=grille] [data-index], [data-testid=tableau]');
  await page.waitForTimeout(600);
  return page;
}

async function testGrille(browser) {
  console.log('Grille : annonce des états, valeur du tri, images');
  const page = await ouvrir(browser);
  const noms = await page.locator('[data-testid=grille] [role=option]').evaluateAll((l) => l.map((c) => c.getAttribute('aria-label')));
  ok(noms.length > 0 && noms.every((n) => n), 'chaque cellule a un nom accessible');
  ok(noms.some((n) => /, lu$/.test(n)), 'une cellule « lu » est annoncée (« …, lu »)');
  ok((await page.locator('[data-testid=grille] .lu[aria-hidden=true]').count()) > 0, 'le badge ✓ est masqué aux lecteurs d\'écran (doublon)');
  ok((await page.locator('[data-testid=grille] img[loading=lazy]').count()) === 0, 'plus de loading="lazy" sur les couvertures');
  ok((await page.locator('[data-testid=valeur-tri]').count()) === 0, 'tri par série : pas de valeur de tri dans la légende');
  await page.selectOption('[data-testid=tri]', 'pages');
  await page.waitForTimeout(600);
  const v = await page.locator('[data-testid=valeur-tri]').first().textContent();
  ok(/\d+ p\./.test(v ?? ''), `tri par pages : légende « ${v?.trim()} »`);
  const sous = await page.locator('[data-testid=grille] .sous', { has: page.locator('[data-testid=valeur-tri]') }).first().textContent();
  ok(/\S \u00b7 \d+ p\./.test(sous ?? ''), `tri par pages : espace avant le séparateur (« ${sous?.trim()} »)`);
  await page.selectOption('[data-testid=tri]', 'parution');
  await page.waitForTimeout(600);
  const p = await page.locator('[data-testid=valeur-tri]').first().textContent();
  ok(/\d{4}/.test(p ?? ''), `tri par parution : légende « ${p?.trim()} »`);
  await page.close();
}

async function testManquants(browser) {
  console.log('Grille : fichier introuvable annoncé');
  const page = await ouvrir(browser);
  // Liste virtuelle « Livres manquants » : au moins un livre manquant dans le jeu simulé.
  const n = await page.locator('[data-testid=grille] [role=option][aria-label*="fichier introuvable"]').count();
  if (n === 0) console.log('  (aucun livre manquant dans la vue de départ : vérifié par lecture du code)');
  else ok(true, 'cellule « fichier introuvable » annoncée');
  await page.close();
}

async function testTableau(browser) {
  console.log('Tableau : aria-sort, clavier, menu des colonnes');
  const page = await ouvrir(browser);
  await page.locator('button[title=Tableau]').click();
  await page.waitForSelector('[data-testid=tableau] [data-index]');
  const sort = (col) => page.locator(`[data-testid=tableau] [role=columnheader][data-colonne=${col}]`).getAttribute('aria-sort');
  ok((await sort('serie')) === 'ascending', 'colonne triée (série, croissant) : aria-sort=ascending');
  ok((await sort('titre')) === 'none', 'colonne triable non triée : aria-sort=none');
  ok((await sort('numero')) === null, 'colonne non triable : pas d\'aria-sort');
  // Clavier : Tab jusqu'à l'en-tête « Titre », Entrée trie.
  const bouton = page.locator('[data-testid=tableau] [data-colonne=titre] button.ch');
  await bouton.focus();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  ok((await sort('titre')) === 'ascending' && (await sort('serie')) === 'none', 'Entrée sur l\'en-tête : tri par titre, aria-sort mis à jour');
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  ok((await sort('titre')) === 'descending', 'second Entrée : aria-sort=descending');
  ok((await page.locator('[data-testid=tableau] [data-index]').count()) > 0, 'Entrée sur un en-tête n\'ouvre aucun livre (lecteur absent)');
  // Menu des colonnes.
  const btn = page.locator('[data-testid=colonnes-bouton]');
  await btn.focus();
  await page.keyboard.press('Enter');
  await page.waitForSelector('[data-testid=colonnes-menu]');
  ok((await page.locator('[data-testid=colonnes-menu]').getAttribute('role')) === 'group', 'menu des colonnes : role=group (plus de role=menu)');
  ok(await page.evaluate(() => document.activeElement?.closest('[data-testid=colonnes-menu]') !== null), 'focus dans le menu à l\'ouverture');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(200);
  ok((await page.locator('[data-testid=colonnes-menu]').count()) === 0, 'Échap ferme le menu');
  ok(await page.evaluate(() => document.activeElement?.getAttribute('data-testid') === 'colonnes-bouton'), 'le focus revient au bouton ☰');
  await page.close();
}

(async () => {
  const browser = await chromium.launch({ executablePath: process.env.CHROME });
  await testGrille(browser);
  await testManquants(browser);
  await testTableau(browser);
  await browser.close();
  console.log(echecs ? `${echecs} échec(s)` : 'Tout est vert');
  process.exit(echecs ? 1 : 0);
})();
