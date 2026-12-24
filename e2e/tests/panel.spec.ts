// run の板: URL の `#…&run=<id>` で開くと、`/api/runs/{id}` を読んで板を出し、Esc で閉じて `#` から `run=` を外す。
// 画面は canvas 1 枚なので、見るのは `document.body` の `data-panel`・`data-panel-jobs`・`data-panel-url` と、URL の `#`。
import { expect, test } from '@playwright/test';
import { SERVER, body, collectProblems } from './helpers';

const HOUR = 3_600_000;

test('#…&run=<id> で開くと run の板を出し、Esc で閉じて # から run= を外す', async ({ page, request }) => {
  const problems = collectProblems(page);
  // 既定の 6 時間の窓の、終わった run（見本の job は、run の id で決まる 2〜6 個）。
  const to = new Date();
  const from = new Date(to.getTime() - 6 * HOUR);
  const runs = (await (await request.get(`${SERVER}/api/timelines?from=${from.toISOString()}&to=${to.toISOString()}`)).json()).runs;
  const row = runs.find((r: { jobsKnown: boolean; finishedAt: string | null }) => r.jobsKnown && r.finishedAt !== null);
  expect(row, '窓に終わった run が在る').toBeTruthy();
  const detail = await (await request.get(`${SERVER}/api/runs/${row.id}`)).json();
  const latest = detail.attempts.at(-1);
  expect(latest.jobs.length).toBeGreaterThanOrEqual(2);
  expect(latest.url).toMatch(new RegExp(`^https://github\\.com/${row.repo}/actions/runs/${row.id}(/attempts/\\d+)?$`));

  await page.goto(`/#view=timeline&run=${row.id}`);
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
  await expect(body(page)).toHaveAttribute('data-selected', String(row.id));
  await expect(body(page)).toHaveAttribute('data-panel', 'ready');
  await expect(body(page)).toHaveAttribute('data-panel-jobs', String(latest.jobs.length));
  // GitHub の札が出す（押すと新しい tab で開く）行き先は、終わりの試みの GitHub の画面。
  await expect(body(page)).toHaveAttribute('data-panel-url', latest.url);

  await page.keyboard.press('Escape');
  await expect(body(page)).toHaveAttribute('data-panel', '');
  await expect(body(page)).toHaveAttribute('data-selected', '');
  await expect.poll(() => new URL(page.url()).hash).toBe('#view=timeline');
  expect(problems).toEqual([]);
});
