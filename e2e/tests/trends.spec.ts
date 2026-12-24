// 移りの画面: 上の札（帯／移り）を押す・URL の `#view=trends` で開くと、`/api/trends`（今に終わる 8 日）の (repo, workflow)
// ごとの札を出す。帯の画面の repo の行の右の線を押すと、その repo に絞った移りの画面へ替わり、URL の `#` に `repo=` を書く。
// 画面は canvas 1 枚なので、見るのは `document.body` の `data-view`・`data-cards`・`data-tab-probe`・`data-line-probe`・
// `data-line-repo` と、URL の `#`。札の数は、画面が読んだ `/api/trends` の答えの (repo, workflow) の数と比べる。
import { expect, test, type Page, type Response } from '@playwright/test';
import { body, collectProblems, openReady } from './helpers';

type Summary = { repo: string; workflow: string };

/** 画面が読む `/api/trends` の答えを待つ。 */
const trendsAnswer = (page: Page): Promise<Response> =>
  page.waitForResponse((r) => new URL(r.url()).pathname === '/api/trends' && r.status() === 200);

/** 答えの (repo, workflow) の数（`repo` を渡せば、その repo の物だけ）。 */
async function pairs(response: Response, repo?: string): Promise<number> {
  const answer = await response.json();
  // 日本の時刻（playwright.config.ts の timezoneId）の、UTC から東への分。
  expect(answer.offsetMinutes).toBe(540);
  const keys = new Set(
    (answer.summaries as Summary[]).filter((s) => repo === undefined || s.repo === repo).map((s) => `${s.repo} ${s.workflow}`),
  );
  return keys.size;
}

/** `data-` の欄の `x,y` を数に。 */
async function point(page: Page, name: string): Promise<[number, number]> {
  await expect(body(page)).toHaveAttribute(name, /^\d+,\d+$/);
  const [x, y] = ((await body(page).getAttribute(name)) ?? '').split(',').map(Number);
  return [x, y];
}

test('移りの札を押すと移りの画面になり、(repo, workflow) ごとの札を出す（URL の # は view=trends）', async ({ page }) => {
  const problems = collectProblems(page);
  const answered = trendsAnswer(page);
  await openReady(page);
  await expect(body(page)).toHaveAttribute('data-view', 'timeline');
  const expected = await pairs(await answered);
  // 見本は 6 つの repo の 23 の workflow（8 日のどの workflow にも、終わった run が在る）。
  expect(expected).toBeGreaterThan(9);
  const [x, y] = await point(page, 'data-tab-probe');
  await page.mouse.click(x, y);
  await expect(body(page)).toHaveAttribute('data-view', 'trends');
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-cards', String(expected));
  await expect.poll(() => new URL(page.url()).hash).toBe('#view=trends');
  expect(problems).toEqual([]);
});

test('#view=trends で開くと移りの画面を出す', async ({ page }) => {
  const problems = collectProblems(page);
  const answered = trendsAnswer(page);
  await openReady(page, '/#view=trends');
  await expect(body(page)).toHaveAttribute('data-view', 'trends');
  await expect(body(page)).toHaveAttribute('data-cards', String(await pairs(await answered)));
  expect(problems).toEqual([]);
});

test('帯の repo の行の線（→）を押すと、その repo に絞った移りの画面へ替わり、# に repo= を書く', async ({ page }) => {
  const problems = collectProblems(page);
  const answered = trendsAnswer(page);
  await openReady(page);
  const response = await answered;
  const [x, y] = await point(page, 'data-line-probe');
  const repo = (await body(page).getAttribute('data-line-repo')) ?? '';
  expect(repo).toMatch(/^example\/[a-z]+$/);
  await page.mouse.click(x, y);
  await expect(body(page)).toHaveAttribute('data-view', 'trends');
  await expect.poll(() => new URL(page.url()).hash).toBe(`#view=trends&repo=${repo}`);
  await expect(body(page)).toHaveAttribute('data-cards', String(await pairs(response, repo)));
  expect(problems).toEqual([]);
});
