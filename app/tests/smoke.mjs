import assert from 'node:assert/strict';
import { chromium } from 'playwright';

const url = process.env.HI_APP_URL ?? 'http://127.0.0.1:4173';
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
await page.getByRole('button', { name: 'HI Chess — новая игра' }).waitFor();
await page.waitForFunction(
  (gameId) => fetch('/api/state', { cache: 'no-store' }).then((response) => response.json()).then((state) => state.game_id > gameId),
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
await page.waitForTimeout(4000);
const state = await page.evaluate(() => fetch('/api/state').then((response) => response.json()));
assert.equal(state.moves[0], 'e2e4');
assert.ok(state.moves.length >= 2);

await page.locator('.side-actions').getByRole('button', { name: 'Разбор', exact: true }).click();
await page.getByRole('dialog').waitFor();
assert.ok((await page.getByRole('dialog').innerText()).includes('Разбор партии'));
await page.getByRole('button', { name: 'Закрыть разбор' }).click();

const takebackResponse = await page.evaluate(() =>
  fetch('/api/takeback', { method: 'POST' }).then((response) => response.json()),
);
assert.equal(takebackResponse.moves.length, 0);

await page.getByRole('button', { name: 'Играть', exact: true }).click();
await page.getByRole('dialog', { name: 'Новая игра' }).waitFor();
await page.getByRole('button', { name: 'Закрыть настройки' }).click();

await page.setViewportSize({ width: 390, height: 844 });
const dimensions = await page.evaluate(() => ({
  viewport: window.innerWidth,
  content: document.documentElement.scrollWidth,
}));
assert.equal(dimensions.content, dimensions.viewport);
assert.deepEqual(errors, []);
await browser.close();
console.log('HI app smoke test passed');
