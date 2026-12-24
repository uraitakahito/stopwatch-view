// 試験の道具。
import { expect, type Page } from '@playwright/test';
import { inflateSync } from 'node:zlib';

/** 見本の行を読む stopwatch-view（baseURL と同じ）。 */
export const SERVER = `http://127.0.0.1:${process.env.STOPWATCH_VIEW_E2E_PORT}`;

/** actions-stopwatch の代わり（e2e/stub.mjs）。 */
export const STUB = `http://127.0.0.1:${process.env.STOPWATCH_VIEW_E2E_STUB_PORT}`;

/** 見本の repo（e2e/stub-data.json。名は作り物）。 */
export const REPOS = ['example/alpha', 'example/beta', 'example/delta', 'example/epsilon', 'example/gamma', 'example/zeta'];

/** console の誤り・script の例外・CSP の違反を集める。警告は数えない。 */
export function collectProblems(page: Page): string[] {
  const problems: string[] = [];
  page.on('console', (message) => {
    if (message.type() === 'error') problems.push(`console: ${message.text()}`);
  });
  page.on('pageerror', (error) => problems.push(`pageerror: ${error.message}`));
  void page.addInitScript(() => {
    document.addEventListener('securitypolicyviolation', (e) => console.error(`csp: ${e.violatedDirective} ${e.blockedURI}`));
  });
  return problems;
}

/** `document.body` の `data-` の欄（画面が書く今の状態。crates/app/src/web.rs の write）。 */
export const body = (page: Page) => page.locator('body');

/** 入口（`url`）を開き、画面が行を出す（`data-state` が `ready`）まで待つ。 */
export async function openReady(page: Page, url = '/'): Promise<void> {
  await page.goto(url);
  await expect(body(page)).toHaveAttribute('data-state', 'ready');
}

/**
 * PNG（Playwright の写し。8 bit の RGB か RGBA・interlace なし）の色の数を数える。
 * 絵の比べはしない: 「1 色で塗りつぶした絵ではない」ことを見るためだけに使う。
 */
export function pngColors(png: Buffer): { width: number; height: number; colors: number } {
  expect(png.subarray(1, 4).toString('latin1'), 'PNG の頭').toBe('PNG');
  let width = 0;
  let height = 0;
  let channels = 0;
  const data: Buffer[] = [];
  for (let at = 8; at < png.length; ) {
    const length = png.readUInt32BE(at);
    const type = png.subarray(at + 4, at + 8).toString('latin1');
    const chunk = png.subarray(at + 8, at + 8 + length);
    if (type === 'IHDR') {
      width = chunk.readUInt32BE(0);
      height = chunk.readUInt32BE(4);
      // 色の深さ 8 bit・色の型 2（RGB）か 6（RGBA）・interlace なし。
      expect([chunk[8], chunk[12]], 'PNG の色の深さと interlace').toEqual([8, 0]);
      channels = { 2: 3, 6: 4 }[chunk[9]] ?? 0;
      expect(channels, `PNG の色の型（${chunk[9]}）`).toBeGreaterThan(0);
    }
    if (type === 'IDAT') data.push(chunk);
    at += 12 + length;
  }
  const packed = inflateSync(Buffer.concat(data));
  const stride = width * channels;
  const colors = new Set<number>();
  let above = Buffer.alloc(stride);
  for (let y = 0; y < height; y++) {
    const filter = packed[y * (stride + 1)];
    const row = Buffer.from(packed.subarray(y * (stride + 1) + 1, (y + 1) * (stride + 1)));
    // 行ごとの filter（0 なし・1 左・2 上・3 左と上の平均・4 Paeth）を戻す。
    for (let i = 0; i < stride; i++) {
      const left = i >= channels ? row[i - channels] : 0;
      const up = above[i];
      const corner = i >= channels ? above[i - channels] : 0;
      let predicted = 0;
      if (filter === 1) predicted = left;
      else if (filter === 2) predicted = up;
      else if (filter === 3) predicted = (left + up) >> 1;
      else if (filter === 4) {
        const p = left + up - corner;
        const [a, b, c] = [Math.abs(p - left), Math.abs(p - up), Math.abs(p - corner)];
        predicted = a <= b && a <= c ? left : b <= c ? up : corner;
      }
      row[i] = (row[i] + predicted) & 0xff;
    }
    for (let x = 0; x < stride; x += channels) colors.add((row[x] << 16) | (row[x + 1] << 8) | row[x + 2]);
    above = row;
  }
  return { width, height, colors: colors.size };
}
