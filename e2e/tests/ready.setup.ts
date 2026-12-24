// ほかの試験より先に 1 度だけ: 起こした stopwatch-view-server が画面を埋め込んだ物か（/healthz）と、actions-stopwatch の代わり
// （e2e/stub.mjs）の見本の行が、server を通して読めるか（既定の 6 時間の窓に行が在り、移りの 8 日も読める）を確かめる。
import { expect, test as setup } from '@playwright/test';
import { REPOS, SERVER } from './helpers';

const HOUR = 3_600_000;

setup('画面を埋め込んだ stopwatch-view-server が起きていて、見本の行が読める', async ({ request }) => {
  const health = await request.get(`${SERVER}/healthz`);
  expect(health.status()).toBe(200);
  expect((await health.json()).web, 'stopwatch-view-server が画面を埋め込んでいる（先に ci/build-web.sh を流す）').toBe('built');

  const repos = await request.get(`${SERVER}/api/repos`);
  expect(repos.status()).toBe(200);
  expect((await repos.json()).repos.map((r: { name: string }) => r.name)).toEqual(REPOS);

  const to = new Date();
  const from = new Date(to.getTime() - 6 * HOUR);
  const answer = await request.get(`${SERVER}/api/timelines?from=${from.toISOString()}&to=${to.toISOString()}`);
  expect(answer.status()).toBe(200);
  const runs = (await answer.json()).runs;
  // 終わりの 4 時間には、いつも人の手が動いた塊と、6 つの repo の待ちの山（3 時間前）がある。
  expect(runs.length).toBeGreaterThan(50);
  expect(new Set(runs.map((r: { repo: string }) => r.repo)).size).toBe(6);

  // 移り: 今に終わる 8 日（見本の行は 8 日にわたる）を、日本の時刻の日でまとめて読める。
  const week = new Date(to.getTime() - 8 * 24 * HOUR);
  const trends = await request.get(`${SERVER}/api/trends?from=${week.toISOString()}&to=${to.toISOString()}&offset=540`);
  expect(trends.status()).toBe(200);
  const trend = await trends.json();
  expect(new Set(trend.days.map((d: { day: string }) => d.day)).size).toBeGreaterThanOrEqual(8);
  expect(new Set(trend.summaries.map((s: { repo: string }) => s.repo)).size).toBe(6);
});
