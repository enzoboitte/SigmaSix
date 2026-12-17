import { test, expect } from '@playwright/test';

test.use({ channel: 'chrome', viewport: { width: 1440, height: 840 } });
test.beforeEach(async ({ page }) => {
  page.on('pageerror', (err) => {
    throw err;
  });
  await page.goto(process.env.BLUEPRINT_URL || 'http://127.0.0.1:5173/');
  await expect(page.locator('.block')).toHaveCount(8);
});

test('UI Editor, simulation et export', async ({ page: p }) => {
  await p.locator('.settings input[type=file]').setInputFiles({
    name: 'screen.yml',
    mimeType: 'text/yaml',
    buffer: Buffer.from(
      'Elements:\n  - Type: Panel\n    Children:\n      - Type: Label\n        Id: status\n        Text: Chrono\n',
    ),
  });
  await expect(p.locator('.settings code').last()).toHaveText('status');
  await p.getByText('Annonce', { exact: true }).click();
  await p.getByLabel("Type de l'action 1").selectOption('showText');
  await p.getByLabel('Message', { exact: true }).fill('Temps {roundTime}');
  await p.getByRole('combobox', { name: 'Cible' }).selectOption('all');
  await p.getByText('Simuler', { exact: true }).click();
  const load = p.getByText('Charger la partie');
  if (await load.isVisible()) await load.click();
  await p.getByText('+ Joueur', { exact: false }).click({ clickCount: 2 });
  await p.getByText('+30 s', { exact: true }).click();
  await p.getByText('+5 s', { exact: true }).click();
  await expect(p.locator('.hud')).toContainText('Temps 5');
  await p.getByText('Éliminer', { exact: true }).last().click();
  await expect(p.locator('.sim-panel')).toContainText('Victoire de J1');
  await p.locator('.tabs').getByText('YAML').click();
  await expect(p.locator('textarea')).toHaveValue(/screen.yml/);
  const download = p.waitForEvent('download');
  await p.getByText('Télécharger le .yml').click();
  const file = await download;
  await p.getByText('Graphe vierge').click();
  await p.locator('.tabs').getByText('YAML').click();
  await p.locator('.yaml-panel input[type=file]').setInputFiles(await file.path());
  await expect(p.locator('.block')).toHaveCount(8);
});

test('connexion, déplacement et annulation', async ({ page: p }) => {
  await p.getByText('Graphe vierge').click();
  await expect(p.locator('.block')).toHaveCount(2);
  const source = p.locator('.block .source').first();
  const target = p.locator('.block .target').first();
  await source.dragTo(target);
  await expect(p.locator('.react-flow__edge')).toHaveCount(1);
  const node = p.locator('.block').first();
  const a = await node.boundingBox();
  await p.mouse.move(a.x + 35, a.y + 20);
  await p.mouse.down();
  await p.mouse.move(a.x + 180, a.y + 60, { steps: 10 });
  await p.mouse.up();
  await expect.poll(async () => (await node.boundingBox()).x).toBeGreaterThan(a.x + 90);
  await p.getByTitle('Annuler', { exact: true }).click();
  await expect.poll(async () => (await node.boundingBox()).x).toBeCloseTo(a.x, 0);
});

test('le palier modifié dans le graphe est exporté et simulé', async ({ page: p }) => {
  await p.getByText('Palier de kills', { exact: true }).click();
  await p.getByLabel('Nombre de kills par palier').fill('2');
  await expect(p.locator('.block').getByText('Tous les 2 kills')).toBeVisible();
  await p.locator('.tabs').getByText('YAML').click();
  await expect(p.locator('textarea')).toHaveValue(/every: 2/);
  await p.getByText('Simuler', { exact: true }).click();
  for (let i = 0; i < 5; i++) await p.getByText('+ Joueur').click();
  await p.getByText('+30 s', { exact: true }).click();
  for (let i = 0; i < 4; i++)
    await p.locator('.sim-panel button:enabled').filter({ hasText: 'Éliminer' }).first().click();
  await expect(p.locator('.sim-panel')).toContainText('4 élim. · 20 pts');
});

test('manches et points de téléportation dans le YAML', async ({ page: p }) => {
  await p.getByLabel('Nombre de manches').fill('3');
  await p.getByText('Annonce', { exact: true }).click();
  await p.getByLabel("Type de l'action 1").selectOption('teleport');
  await p.getByLabel('Destination').selectOption('radius');
  await p.getByText('+ Ajouter un point').click();
  await p.getByLabel('X 2', { exact: true }).fill('-125');
  await p.getByLabel('Rayon', { exact: true }).fill('30');
  await p.locator('.tabs').getByText('YAML').click();
  await expect(p.locator('textarea')).toHaveValue(
    /rounds: 3[\s\S]*mode: radius[\s\S]*x: -125[\s\S]*radius: 30/,
  );
});

test('éditer les équipes et leurs départs, simuler un 2 contre 2', async ({ page: p }) => {
  await p.getByText('Arène 2 contre 2', { exact: true }).click();
  await p.getByLabel('Rouge X 1').fill('135');
  await p.getByLabel('Nom de l’équipe 1').fill('Corail');
  await p.getByText('Simuler', { exact: true }).click();
  const load = p.getByText('Charger la partie');
  if (await load.isVisible()) await load.click();
  const add = p.getByText('+ Joueur', { exact: false });
  for (let i = 0; i < 4; i++) await add.click();
  await expect(p.locator('.sim-panel')).toContainText('135, 150');
  const kill = p.getByText('Éliminer', { exact: true });
  await expect(kill.nth(2)).toBeDisabled();
  await kill.nth(1).click();
  await kill.nth(3).click();
  await expect(p.locator('.sim-panel')).toContainText('Victoire de Corail');
});

test('activer les équipes sur Battle royale et exporter les points', async ({ page: p }) => {
  await p.getByText('Activer les équipes').click();
  await p.getByText('+ Point de départ').first().click();
  await p.getByLabel('Rouge Y 2').fill('275');
  await p.locator('.tabs').getByText('YAML').click();
  await expect(p.locator('textarea')).toHaveValue(/event: teamSurvivor/);
  await expect(p.locator('textarea')).toHaveValue(/y: 275/);
});

test('relance configurée et arrivée tardive', async ({ page: p }) => {
  await p.getByLabel('Relance après la fin (s)').fill('5');
  await p.locator('.tabs').getByText('YAML').click();
  await expect(p.locator('textarea')).toHaveValue(/restart: 5/);
  await p.getByText('Simuler', { exact: true }).click();
  const load = p.getByText('Charger la partie');
  if (await load.isVisible()) await load.click();
  await p.getByText('+ Joueur', { exact: false }).click({ clickCount: 2 });
  await p.getByText('+30 s', { exact: true }).click();
  await p.getByText('+ Spectateur', { exact: false }).click();
  await expect(p.locator('.sim-panel')).toContainText('J3 · Spectateur');
  await p.getByText('Éliminer', { exact: true }).last().click();
  await expect(p.locator('.sim-panel')).toContainText('Retour au salon dans 5 s');
  await p.getByText('+5 s', { exact: true }).click();
  await expect(p.locator('.sim-panel')).toContainText('3/8 participants · 0 spectateurs');
});
