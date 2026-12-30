// 入口（/）を、本物の stopwatch-view-server を相手に、本物のブラウザで開く。見本の行は、actions-stopwatch の代わり
// （e2e/stub.mjs）が返す。画面は canvas 1 枚（egui）で DOM を持たないので、見るのは `document.body` の `data-` の欄と、
// canvas の写しと、console と、URL の `#`。
import { expect, test } from '@playwright/test';
import { SERVER, body, collectProblems, openReady, pngColors } from './helpers';

test('入口を開くと、今に終わる 6 時間を読んで帯を描く（console の誤りと CSP の違反は 0）', async ({ page }) => {
  const problems = collectProblems(page);
  const asked = page.waitForResponse((r) => {
    const url = new URL(r.url());
    // 8 日の帯の問いもあるので、6 時間の物を待つ。
    return url.pathname === '/api/timelines' && Date.parse(url.searchParams.get('to') ?? '') - Date.parse(url.searchParams.get('from') ?? '') === 6 * 3_600_000;
  });
  await openReady(page);
  await expect(page).toHaveTitle('stopwatch-view');
  const window = new URL((await asked).url()).searchParams;
  // 期間は分の境（server の控えに当たる）。
  expect(window.get('to')).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00Z$/);
  // 帯を描いた run は 0 より多い。
  await expect.poll(async () => Number(await body(page).getAttribute('data-drawn'))).toBeGreaterThan(50);
  expect(problems).toEqual([]);
});

test('#span=24h で開くと、今に終わる 24 時間を読む（# はそのまま）', async ({ page }) => {
  const problems = collectProblems(page);
  const asked = page.waitForResponse((r) => {
    const url = new URL(r.url());
    return url.pathname === '/api/timelines' && Date.parse(url.searchParams.get('to') ?? '') - Date.parse(url.searchParams.get('from') ?? '') === 24 * 3_600_000;
  });
  await openReady(page, '/#view=timeline&span=24h');
  const window = new URL((await asked).url()).searchParams;
  expect(window.get('to')).toMatch(/^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:00Z$/);
  await expect.poll(() => new URL(page.url()).hash).toBe('#view=timeline&span=24h');
  expect(problems).toEqual([]);
});

test('canvas に絵が描かれている（1 色の塗りつぶしではない）', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page);
  await expect(page.locator('canvas#screen')).toBeVisible();
  // 地・板・帯・字で、少なくとも 32 色は在る。描き終わるまでの間が在るので、届くまで取り直す。
  await expect.poll(async () => pngColors(await page.screenshot()).colors).toBeGreaterThanOrEqual(32);
  expect(problems).toEqual([]);
});

test('/healthz は、画面を埋め込んだ build（web=built）', async ({ request }) => {
  const health = await request.get(`${SERVER}/healthz`);
  expect(health.status()).toBe(200);
  expect(await health.json()).toMatchObject({ status: 'ok', web: 'built' });
});

test('run を押すと選び、URL の # に run= を書き、run の板を開く', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page);
  // 画面が書く、押すと必ずその run に当たる点（画面の点。canvas は左上が 0,0 で、画素の比は 1）。
  await expect(body(page)).toHaveAttribute('data-probe', /^\d+,\d+$/);
  const [x, y] = ((await body(page).getAttribute('data-probe')) ?? '').split(',').map(Number);
  const run = (await body(page).getAttribute('data-probe-run')) ?? '';
  expect(run).toMatch(/^\d+$/);
  await page.mouse.click(x, y);
  await expect(body(page)).toHaveAttribute('data-selected', run);
  await expect.poll(() => new URL(page.url()).hash).toBe(`#view=timeline&run=${run}`);
  // 押した後に指を動かさなくても、run を読んで job を出す（描き直しを待たない）。
  await expect(body(page)).toHaveAttribute('data-panel', 'ready');
  await expect.poll(async () => Number(await body(page).getAttribute('data-panel-jobs'))).toBeGreaterThanOrEqual(2);
  expect(problems).toEqual([]);
});
