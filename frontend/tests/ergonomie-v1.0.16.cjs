// Tests Playwright (mode simulé) de l'ergonomie de la fenêtre principale (tauri-v1.0.16, lot B) :
// barre d'outils allégée (menu « Plus »), filtres rapides, états vides actionnables, toasts,
// raccourcis (Échap, Maj+R, Maj+U), barre d'état sans région vive pour le compteur, poignée bornée
// au redimensionnement de la fenêtre.
//
// Usage : `npx vite --port 5391` dans frontend/, puis
//   node tests/ergonomie-v1.0.16.cjs [http://localhost:5391] [chemin du module playwright]
const base = process.argv[2] ?? 'http://localhost:5391';
const { chromium } = require(process.argv[3] ?? '/home/claude/.npm-global/lib/node_modules/playwright');

let echecs = 0;
function ok(cond, msg) {
  if (!cond) { echecs++; console.log('  ÉCHEC :', msg); } else console.log('  ok :', msg);
}

async function ouvrir(browser, query = '', taille = { width: 1400, height: 900 }, attendreGrille = true) {
  const page = await browser.newPage({ viewport: taille });
  page.on('pageerror', (e) => { echecs++; console.log('  ERREUR PAGE :', e.message); });
  await page.goto(`${base}/${query}`);
  await page.waitForSelector(attendreGrille ? '[data-testid=grille] [data-index]' : '[data-testid=compteur]');
  await page.waitForTimeout(500);
  return page;
}
const requetes = (page) => page.evaluate(() => globalThis.__comicrustSimule.requetes.map((q) => q.filtre ?? null));
const compteur = async (page) => (await page.locator('[data-testid=compteur]').innerText()).replace(/\s+/g, ' ');

async function testBarre(browser) {
  console.log('Barre d\'outils : menu « Plus »');
  const page = await ouvrir(browser);
  ok((await page.locator('[data-testid=recherche]').getAttribute('placeholder')) === 'Rechercher…', 'placeholder court');
  ok(/résumé/.test(await page.locator('[data-testid=recherche]').getAttribute('title')), 'aide complète en infobulle');
  for (const id of ['ouvrir-fichier', 'lancer-scan', 'menu-recents']) {
    ok((await page.locator(`header [data-testid=${id}]`).count()) === 0, `« ${id} » n'est plus sur la barre`);
  }
  ok((await page.locator('header [data-testid=menu-scripts]').count()) === 1, '« Scripts » reste sur la barre');
  const plus = page.locator('[data-testid=menu-plus]');
  ok((await plus.getAttribute('aria-expanded')) === 'false', 'Plus : aria-expanded=false');
  await plus.click();
  await page.waitForSelector('[data-testid=menu-contextuel]');
  ok((await plus.getAttribute('aria-expanded')) === 'true', 'Plus : aria-expanded=true ouvert');
  for (const id of ['ouvrir-fichier', 'recents', 'lancer-scan', 'relire']) {
    ok((await page.locator(`[data-testid=menu-contextuel] [data-menu=${id}]`).count()) === 1, `entrée « ${id} » dans Plus`);
  }
  await page.keyboard.press('Escape');
  ok((await page.locator('[data-testid=menu-contextuel]').count()) === 0, 'Échap referme le menu Plus');
  // Ouvrir un fichier : le dialogue de saisie du chemin s'ouvre.
  await plus.click();
  await page.locator('[data-testid=menu-contextuel] [data-menu=ouvrir-fichier]').click();
  await page.waitForSelector('[data-testid=dialogue-fichier][open]');
  ok(true, '« Ouvrir un fichier… » ouvre le dialogue');
  await page.keyboard.press('Escape');
  // Scripts en un clic : menu à sous-menus.
  await page.locator('[data-testid=menu-scripts]').click();
  await page.waitForSelector('[data-testid=menu-contextuel]');
  ok(true, '« Scripts » : menu ouvert en un clic');
  await page.close();
}

async function testFiltres(browser) {
  console.log('Filtres rapides');
  const page = await ouvrir(browser);
  const pressed = (id) => page.locator(`[data-testid=${id}]`).getAttribute('aria-pressed');
  ok((await pressed('filtre-tous')) === 'true', '« Tous » actif par défaut');
  const total = await compteur(page);
  await page.locator('[data-testid=filtre-non_lu]').click();
  await page.waitForTimeout(500);
  ok((await pressed('filtre-non_lu')) === 'true' && (await pressed('filtre-tous')) === 'false', '« Non lus » actif, exclusif');
  ok((await requetes(page)).includes('non_lu'), 'requête avec filtre non_lu');
  const nonLus = await compteur(page);
  ok(nonLus !== total && /filtré/.test(nonLus), `compteur filtré (« ${nonLus} »)`);
  // Clavier : Tab jusqu'à la puce, Entrée.
  await page.locator('[data-testid=filtre-lu]').focus();
  await page.keyboard.press('Enter');
  await page.waitForTimeout(500);
  ok((await pressed('filtre-lu')) === 'true', 'puce « Lus » activée au clavier');
  ok((await requetes(page)).includes('lu'), 'requête avec filtre lu');
  // Les trois filtres de lecture partagent la bibliothèque : somme = total.
  const nombre = async (f) => {
    await page.locator(`[data-testid=filtre-${f}]`).click();
    await page.waitForTimeout(400);
    return Number((await compteur(page)).match(/^([\d\s  ]+) livre/)?.[1].replace(/\D/g, ''));
  };
  const [nl, ec, l] = [await nombre('non_lu'), await nombre('en_cours'), await nombre('lu')];
  await page.locator('[data-testid=filtre-tous]').click();
  await page.waitForTimeout(400);
  const tous = Number((await compteur(page)).match(/^([\d\s  ]+) livre/)?.[1].replace(/\D/g, ''));
  ok(nl + ec + l === tous && nl > 0 && l > 0, `non lus ${nl} + en cours ${ec} + lus ${l} = ${tous}`);
  ok(!/filtré/.test(await compteur(page)), '« Tous » : plus de « (filtré) »');
  const q = await requetes(page);
  ok(q[q.length - 1] === null, '« Tous » : pas de champ filtre dans la requête');
  // « En cours » : aucun livre commencé dans la bibliothèque simulée → état vide avec bouton d'effacement.
  ok(ec === 0, 'aucun livre « en cours » dans le jeu simulé');
  await page.locator('[data-testid=filtre-en_cours]').click();
  await page.waitForSelector('[data-testid=etat-vide]');
  ok(/filtre/.test(await page.locator('[data-testid=etat-vide]').innerText()), 'filtre sans résultat : état vide');
  await page.locator('[data-testid=vide-effacer]').click();
  await page.waitForSelector('[data-testid=grille] [data-index]');
  ok((await pressed('filtre-tous')) === 'true', 'bouton « Effacer la recherche et le filtre » : retour à « Tous »');
  // Manquants : le filtre est transmis (le jeu simulé en contient ou non, la requête part dans tous les cas).
  await page.locator('[data-testid=filtre-manquant]').click();
  await page.waitForTimeout(400);
  ok((await requetes(page)).includes('manquant'), 'requête avec filtre manquant');
  await page.close();
}

async function testVides(browser) {
  console.log('États vides actionnables');
  let page = await ouvrir(browser);
  await page.locator('[data-testid=recherche]').fill('zzzintrouvablezzz');
  await page.waitForSelector('[data-testid=etat-vide]');
  ok(/recherche/.test(await page.locator('[data-testid=etat-vide]').innerText()), 'recherche sans résultat : message');
  await page.locator('[data-testid=vide-effacer]').click();
  await page.waitForSelector('[data-testid=grille] [data-index]');
  ok((await page.locator('[data-testid=recherche]').inputValue()) === '', 'recherche effacée (champ vidé)');
  await page.close();

  page = await ouvrir(browser, '?n=0', undefined, false);
  await page.waitForSelector('[data-testid=etat-vide]');
  ok((await page.locator('[data-testid=vide-ajouter-dossier]').count()) === 1 && (await page.locator('[data-testid=vide-lancer-scan]').count()) === 1,
    'bibliothèque vide : « Ajouter un dossier surveillé » et « Lancer le scan des dossiers »');
  ok((await page.locator('[data-testid=vide-effacer]').count()) === 0, 'bibliothèque vide : pas de bouton d\'effacement');
  await page.locator('[data-testid=vide-ajouter-dossier]').click();
  await page.waitForSelector('dialog[open]');
  ok(true, '« Ajouter un dossier surveillé » ouvre le dialogue Dossiers');
  await page.keyboard.press('Escape');
  await page.close();
}

async function testToasts(browser) {
  console.log('Toasts, raccourcis et barre d\'état');
  const page = await ouvrir(browser);
  const livre = page.locator('[data-testid=grille] [data-index="0"]');
  await livre.click();
  // Maj+U sur un livre non lu : « déjà » → info qui disparaît seule.
  await page.keyboard.press('Shift+U');
  await page.waitForSelector('[data-testid=info-lecture]');
  ok(/Déjà marqué comme non lu/.test(await page.locator('[data-testid=info-lecture]').innerText()), 'Maj+U : « Déjà marqué comme non lu »');
  ok((await page.locator('[data-testid=info-lecture]').getAttribute('role')) === 'status', 'information : role=status');
  ok((await page.locator('footer [data-testid=info-lecture]').count()) === 0, 'plus dans la barre d\'état');
  await page.waitForTimeout(4600);
  ok((await page.locator('[data-testid=info-lecture]').count()) === 0, 'information disparue seule (~4 s)');
  // Maj+R : marque lu ; Maj+U : remet non lu (nombre de « Lus » : +1 puis -1).
  const nbLus = async () => {
    await page.locator('[data-testid=filtre-lu]').click();
    await page.waitForTimeout(500);
    const n = Number((await compteur(page)).match(/^([\d\s  ]+) livre/)?.[1].replace(/\D/g, ''));
    await page.locator('[data-testid=filtre-tous]').click();
    await page.waitForTimeout(500);
    return n;
  };
  const avant = await nbLus();
  await livre.click();
  await page.keyboard.press('Shift+R');
  await page.waitForTimeout(800);
  const apresR = await nbLus();
  ok(apresR === avant + 1, `Maj+R : un livre de plus parmi les lus (${avant} → ${apresR})`);
  await livre.click();
  await page.keyboard.press('Shift+U');
  await page.waitForTimeout(800);
  ok((await nbLus()) === avant, 'Maj+U : le livre revient parmi les non lus');
  // Échap vide la sélection.
  await livre.click();
  ok(/sélection/.test(await compteur(page)), 'un livre est sélectionné');
  await page.keyboard.press('Escape');
  await page.waitForTimeout(150);
  ok(!/sélection/.test(await compteur(page)), 'Échap vide la sélection');
  // Compteur hors région vive.
  ok((await page.locator('footer[aria-live]').count()) === 0, 'barre d\'état : plus d\'aria-live sur le pied');
  ok((await page.locator('[aria-live] [data-testid=compteur]').count()) === 0, 'compteur hors de toute région vive');
  await page.close();

  // Erreur : reste jusqu'à fermeture (lecture seule ComicRack : Maj+R refusé).
  const p2 = await ouvrir(browser, '?mode=comicrack');
  await p2.locator('[data-testid=grille] [data-index="0"]').click();
  await p2.keyboard.press('Shift+R');
  await p2.waitForSelector('[data-testid=toast-erreur]');
  ok((await p2.locator('[data-testid=toast-erreur]').getAttribute('role')) === 'alert', 'erreur : role=alert');
  await p2.waitForTimeout(4800);
  ok((await p2.locator('[data-testid=toast-erreur]').count()) === 1, 'erreur toujours affichée après 4 s');
  await p2.locator('[data-testid=toast-erreur] [data-testid=toast-fermer]').click();
  ok((await p2.locator('[data-testid=toast-erreur]').count()) === 0, 'erreur fermée par le bouton « Fermer »');
  await p2.close();
}

async function testRedimension(browser) {
  console.log('Poignées bornées au redimensionnement de la fenêtre');
  const page = await ouvrir(browser, '', { width: 1600, height: 900 });
  const poignee = page.locator('[data-testid=poignee-details]');
  await poignee.focus();
  await page.keyboard.press('End');
  const large = Number(await poignee.getAttribute('aria-valuenow'));
  ok(large > 700, `panneau élargi à ${large}`);
  await page.setViewportSize({ width: 900, height: 900 });
  await page.waitForTimeout(300);
  const reduit = Number(await poignee.getAttribute('aria-valuenow'));
  ok(reduit <= 900 * 0.6 && reduit < large, `fenêtre rétrécie : panneau ramené à ${reduit} (≤ 60 % de 900)`);
  await page.close();
}

(async () => {
  const browser = await chromium.launch(process.env.CHROME ? { executablePath: process.env.CHROME, args: ['--no-sandbox'] } : {});
  try {
    await testBarre(browser);
    await testFiltres(browser);
    await testVides(browser);
    await testToasts(browser);
    await testRedimension(browser);
  } finally {
    await browser.close();
  }
  console.log(echecs ? `\n${echecs} ÉCHEC(S)` : '\nTout est passé.');
  process.exit(echecs ? 1 : 0);
})();
