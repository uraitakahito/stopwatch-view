// 画面のブラウザの試験の設定。actions-stopwatch の代わり（stub.mjs。見本の行は stub-data.json）と、同じ commit の
// stopwatch-view-server を、それぞれが自分で取った port（127.0.0.1:0）で起こして向ける。ほかのサービスは要らない。
//   STOPWATCH_VIEW_E2E_SERVER   起こす stopwatch-view-server の binary（既定は ../target/debug/stopwatch-view-server を cargo build してから）。
//                               画面を埋め込んだ物でなければならない（先に ci/build-web.sh を流す。tests/ready.setup.ts が /healthz で確かめる）
//   STOPWATCH_VIEW_E2E_CHANNEL  この環境に入っているブラウザを使う時の名（chrome など）。無ければ Playwright の Chromium
import { defineConfig } from '@playwright/test';

// port は、どちらも 127.0.0.1:0 で待ち受けて自分で取り、起きた行（listen=127.0.0.1:<port>）で知らせる。webServer の wait が
// その行から port を読み、環境変数（名は wait の組の名を大文字にした物）に置く。後に起こす server と、試験を流す worker は、
// その環境変数を読む（webServer は並びの順に 1 つずつ起き、worker はみな起きた後に起きる）。
// port の後に、空白か行の終わりが要る（届きかけの行の頭の数字だけを port と読まないため）。
const listening = (name: string) => ({ stdout: new RegExp(` listen=127\\.0\\.0\\.1:(?<${name}>[1-9][0-9]*)\\s`) });
const server = process.env.STOPWATCH_VIEW_E2E_SERVER;
const build = server
  ? `exec "${server}"`
  : 'cargo build --locked --bin stopwatch-view-server && exec ../target/debug/stopwatch-view-server';

export default defineConfig({
  testDir: 'tests',
  fullyParallel: false,
  workers: 1,
  // やり直さない（時々落ちる試験を隠さない）。
  retries: 0,
  forbidOnly: !!process.env.CI,
  outputDir: 'test-results',
  // 画面の印（data- の欄）を待つ長さ。CI の runner で wasm（8 MB 近い）を読んで起きるまでの余裕を取る。
  expect: { timeout: 15_000 },
  reporter: process.env.CI ? [['list'], ['html', { open: 'never', outputFolder: 'playwright-report' }]] : 'list',
  use: {
    // main の process で読む時は、まだ port が無い（使うのは、port を受けた後に起きる worker）。
    baseURL: `http://127.0.0.1:${process.env.STOPWATCH_VIEW_E2E_PORT}`,
    channel: process.env.STOPWATCH_VIEW_E2E_CHANNEL,
    timezoneId: 'Asia/Tokyo',
    locale: 'ja-JP',
    viewport: { width: 1600, height: 960 },
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
  },
  projects: [
    { name: 'ready', testMatch: /ready\.setup\.ts/ },
    { name: 'chromium', testMatch: /\.spec\.ts/, dependencies: ['ready'] },
  ],
  webServer: [
    {
      // actions-stopwatch の代わり。
      command: 'exec node stub.mjs',
      env: { STUB_LISTEN: '127.0.0.1:0' },
      wait: listening('stopwatch_view_e2e_stub_port'),
      timeout: 60_000,
      reuseExistingServer: false,
    },
    {
      // 代わりを読む stopwatch-view（baseURL）。聞く先の port は、起こす時の shell が読む。
      command: `export STOPWATCH_VIEW_UPSTREAM="http://127.0.0.1:$STOPWATCH_VIEW_E2E_STUB_PORT" && ${build}`,
      env: { STOPWATCH_VIEW_LISTEN: '127.0.0.1:0' },
      wait: listening('stopwatch_view_e2e_port'),
      // cargo build の分も待つ。
      timeout: 600_000,
      reuseExistingServer: false,
    },
  ],
});
