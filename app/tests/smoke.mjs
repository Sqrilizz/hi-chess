import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const url = process.env.HI_APP_URL ?? 'http://127.0.0.1:4173';
const statePollIntervalMs = 100;
const stateTimeoutMs = 60_000;

async function waitForState(predicate) {
  const deadline = Date.now() + stateTimeoutMs;
  while (Date.now() < deadline) {
    const state = await fetch(`${url}/api/state`, { cache: 'no-store' }).then((response) => response.json());
    if (predicate(state)) return state;
    await new Promise((resolve) => setTimeout(resolve, statePollIntervalMs));
  }
  throw new Error('Timed out waiting for HI app state');
}

const previousGameId = await fetch(`${url}/api/state`)
  .then((response) => response.json())
  .then((state) => state.game_id);
const browser = await chromium.launch({ headless: true });
const page = await browser.newPage({ viewport: { width: 1440, height: 1000 } });
const errors = [];
page.on('pageerror', (error) => errors.push(error.message));
page.on('console', (message) => {
  if (message.type() === 'error') errors.push(message.text());
});

await page.goto(url, { waitUntil: 'domcontentloaded' });
await page.getByRole('button', { name: 'HI Chess — new game' }).waitFor();
assert.equal(await page.evaluate(() => document.documentElement.dataset.theme), 'dark');
await page.waitForFunction(
  (gameId) => fetch('/api/state', { cache: 'no-store' }).then((response) => response.json()).then((state) => state.game_id > gameId),
  previousGameId,
);
await page.waitForFunction(
  (gameId) => Number(document.querySelector('.app-shell')?.dataset.gameId) > gameId,
  previousGameId,
);
await page.locator('.board-wrap').waitFor();

await page.locator('[data-square="e2"]').click();
await page.waitForFunction(() => document.querySelector('.board-wrap')?.dataset.selected === 'e2');
const destinationHighlight = await page
  .locator('[data-square="e4"] > div')
  .first()
  .evaluate((element) => getComputedStyle(element).backgroundImage);
assert.notEqual(destinationHighlight, 'none');
await page.locator('[data-square="e4"]').click();
const state = await waitForState((current) => current.moves.length >= 2 && !current.thinking);
assert.equal(state.moves[0], 'e2e4');
assert.ok(state.moves.length >= 2);

await page.locator('.side-actions').getByRole('button', { name: 'Review', exact: true }).click();
await page.getByRole('dialog').waitFor();
assert.ok((await page.getByRole('dialog').innerText()).includes('Game review'));
await page.getByRole('button', { name: 'Close review' }).click();

const takebackResponse = await page.evaluate(() =>
  fetch('/api/takeback', { method: 'POST' }).then((response) => response.json()),
);
assert.equal(takebackResponse.moves.length, 0);

await page.getByRole('button', { name: 'Play', exact: true }).click();
const setup = page.getByRole('dialog', { name: 'New game' });
await setup.waitFor();
await setup.getByRole('button', { name: 'AI vs AI', exact: true }).click();
await setup.getByLabel('White level').selectOption('1');
await setup.getByLabel('Black level').selectOption('1');
await setup.getByLabel('Delay between moves').selectOption('1500');
await setup.getByRole('button', { name: 'Play', exact: true }).click();
await waitForState((current) => current.mode === 'watch' && current.moves.length >= 2 && !current.thinking);
await page.getByRole('button', { name: 'Pause', exact: true }).click();
const watchState = await page.evaluate(() => fetch('/api/state').then((response) => response.json()));
assert.equal(watchState.mode, 'watch');
assert.equal(watchState.paused, true);
await page.getByRole('button', { name: 'Step', exact: true }).click();
await waitForState((current) => current.moves.length > watchState.moves.length && !current.thinking);

await page.evaluate(async () => {
  await fetch('/api/new', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({
      level: 1,
      model: 'models/hi-v3-mixed.bpk',
      player: 'white',
      player_name: 'Smoke Tester',
      base_ms: 300000,
      increment_ms: 0,
    }),
  });
  await fetch('/api/resign', { method: 'POST' });
});
await page.getByRole('button', { name: 'History', exact: true }).click();
const history = page.getByRole('dialog', { name: 'History' });
await history.waitFor();
await history.getByRole('button', { name: /Smoke Tester/ }).click();
await page.getByRole('dialog', { name: 'Game log' }).waitFor();
const logDialog = page.getByRole('dialog', { name: 'Game log' });
assert.ok((await logDialog.innerText()).includes('Smoke Tester'));
assert.ok((await logDialog.innerText()).includes('hi-v3-mixed.bpk'));
assert.ok((await logDialog.innerText()).includes('logs/'));
const downloadPromise = page.waitForEvent('download');
await logDialog.getByRole('button', { name: 'Download', exact: true }).click();
const download = await downloadPromise;
assert.match(download.suggestedFilename(), /^hi-.+\.json$/);
await page.getByRole('button', { name: 'Close history' }).click();

await page.setViewportSize({ width: 390, height: 844 });
const dimensions = await page.evaluate(() => ({
  viewport: window.innerWidth,
  content: document.documentElement.scrollWidth,
}));
assert.equal(dimensions.content, dimensions.viewport);
assert.deepEqual(errors, []);
await browser.close();
console.log('HI app smoke test passed');
