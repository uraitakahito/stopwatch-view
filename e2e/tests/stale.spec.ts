// 1 度読めた後に読み直せなくなった時: 画面は前の答えを出したまま、`data-state` を `stale` にする（上の段に「読めていない
// （最後に読めたのは HH:MM）」の字）。actions-stopwatch の代わり（e2e/stub.mjs）を、試験の操り（POST /__control/down）で落とす。
import { expect, test } from '@playwright/test';
import { STUB, body, openReady } from './helpers';

test.afterEach(async ({ request }) => {
  const up = await request.post(`${STUB}/__control/up`);
  expect(up.status()).toBe(200);
  expect(up.headers()['connection']).toBe('close');
});

test('読めた後に読み直せなくなると、data-state を stale にし、帯は出したまま', async ({ page, request }) => {
  await openReady(page);
  await expect(body(page)).toHaveAttribute('data-probe', /^\d+,\d+$/);
  const drawn = Number(await body(page).getAttribute('data-drawn'));
  // 操りの答えは、つなぎを閉じる（down の約 6 秒後に up を同じつなぎで送ると、stub の Node が閉じるのと重なって
  // ECONNRESET になり、stub が落ちた振りのまま残った。e2e/stub.mjs）。
  const down = await request.post(`${STUB}/__control/down`);
  expect(down.status()).toBe(200);
  expect(down.headers()['connection']).toBe('close');
  // 帯を掴んで右へ 300 点動かす（1 時間ほど前へ）。読んでいない期間になるので、server（控えに無い）が actions-stopwatch に聞き、
  // 誤りが返る。
  const [x, y] = ((await body(page).getAttribute('data-probe')) ?? '').split(',').map(Number);
  await page.mouse.move(x, y);
  await page.mouse.down();
  await page.mouse.move(x + 300, y, { steps: 10 });
  await page.mouse.up();
  await expect(body(page)).toHaveAttribute('data-state', 'stale');
  expect(Number(await body(page).getAttribute('data-drawn'))).toBeGreaterThan(0);
  expect(drawn).toBeGreaterThan(0);
});
