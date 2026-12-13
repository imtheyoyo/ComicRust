// Test Playwright (mode simulé) : « Écrire les infos dans le fichier » part en arrière-plan.
// La fenêtre se ferme au lancement, la pastille non modale montre « Écriture des infos : n/N »,
// l'interface reste utilisable (recherche), une 2e opération est refusée, le bilan arrive en toast
// (tout va bien) ou en pastille cliquable (livres ignorés / erreurs).
//
// Usage : `npx vite --port 5393` dans frontend/, puis
//   CHROME=/usr/bin/google-chrome node tests/ecriture-fond.cjs [http://localhost:5393] [chemin du module playwright]
const base = process.argv[2] ?? 'http://localhost:5393';
const { chromium } = require(process.argv[3] ?? '/home/claude/.npm-global/lib/node_modules/playwright');

(async () => {
  const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME } : {});
  let echecs = 0;
  const ok = (c, m) => { if (!c) { echecs++; console.log('  ÉCHEC :', m); } else console.log('  ok :', m); };
  const page = await browser.newPage({ viewport: { width: 1280, height: 800 } });
  page.on('pageerror', (e) => { echecs++; console.log('  ERREUR PAGE :', e.message); });
  await page.goto(`${base}/?n=150`);
  await page.waitForSelector('[data-testid=grille] [data-index]');
  await page.waitForTimeout(400);

  // Tout sélectionner (150 livres : au-delà du seuil, la confirmation est demandée) puis menu
  // contextuel ▸ « Écrire les infos dans les fichiers… ».
  const premier = page.locator('[data-testid=grille] [data-index="0"]');
  await premier.click();
  await page.keyboard.press('Control+a');
  const menu = async () => {
    const b = await premier.boundingBox();
    await page.mouse.click(b.x + 20, b.y + 20, { button: 'right' });
    await page.waitForSelector('[data-testid=menu-contextuel]').catch(async (e) => { await page.screenshot({ path: '/tmp/ef2.png' }); throw e; });
    await page.locator('[data-menu=ecritureInfos]').click();
    await page.waitForSelector('[data-testid=dialogue-operation]');
  };
  await menu();
  console.log('Lancement');
  await page.click('[data-testid=operation-lancer]');
  await page.waitForSelector('[data-testid=operation-confirmer]');
  ok(true, 'confirmation demandée au-delà du seuil');
  await page.click('[data-testid=operation-confirmer]');
  await page.waitForSelector('[data-testid=operation-fond]', { timeout: 3000 });
  ok((await page.locator('[data-testid=dialogue-operation]').count()) === 0, 'la fenêtre modale est fermée dès le lancement');
  const texte = await page.locator('[data-testid=operation-fond-texte]').innerText();
  ok(/Écriture des infos : \d+\/\d+/.test(texte), `pastille de progression (« ${texte} »)`);

  console.log('Interface utilisable pendant l\'écriture');
  ok((await page.locator('dialog[open]').count()) === 0, 'aucune fenêtre modale ouverte');
  await menu();
  await page.click('[data-testid=operation-lancer]');
  await page.click('[data-testid=operation-confirmer]').catch(() => {});
  const refus = await page.locator('dialog[open] .erreur').innerText({ timeout: 3000 }).catch(() => '');
  ok(refus.startsWith('Une opération sur les fichiers est déjà en cours'), `2e opération refusée (« ${refus} »)`);
  await page.click('dialog[open] button:has-text("Annuler")').catch(() => {});

  console.log('Fin : toast ou détail');
  await page.waitForSelector('[data-testid=operation-fond-fin]', { timeout: 15000 });
  ok((await page.locator('[data-testid=operation-fond]').count()) === 0, 'la pastille de progression disparaît');
  const fin = await page.locator('[data-testid=operation-fond-fin]').innerText();
  ok(/Infos écrites|erreur|ignoré/.test(fin), `message de fin (« ${fin.replace(/\s+/g, ' ')} »)`);
  if (await page.locator('[data-testid=operation-fond-detail]').count()) {
    await page.click('[data-testid=operation-fond-detail]');
    await page.waitForSelector('[data-testid=operation-fond-dialogue] [data-testid=bilan]');
    ok(true, 'le détail du bilan s\'ouvre en cliquant');
    await page.click('[data-testid=operation-fond-fermer]');
  }
  await browser.close();
  console.log(echecs ? `${echecs} échec(s)` : 'tout est bon');
  process.exit(echecs ? 1 : 0);
})();
