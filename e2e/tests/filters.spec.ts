// 絞り・URL の `#`・言葉: `#…&workflow=` で行と数の板を絞る・絞りの札で一覧を開き Esc で閉じる・`lang=en` で英語・
// 見方を替えると戻るの履歴が増え、`page.goBack()` で前の見方に戻る。画面は canvas 1 枚なので、見るのは `document.body` の
// `data-runs`（数の板の初めの値）・`data-chip-probe`・`data-menu`・`data-lang`・`data-view`・`data-tab-probe` と、URL の `#`。
import { expect, test, type Page } from '@playwright/test';
import { body, collectProblems, openReady } from './helpers';

const BUILD = '.github/workflows/build.yml';

/** 数の板の初めの値（窓に始まった run のうち、絞りに合う物）。 */
const runs = async (page: Page): Promise<number> => Number(await body(page).getAttribute('data-runs'));

/** `data-` の欄の `x,y` を数に。 */
async function point(page: Page, name: string): Promise<[number, number]> {
  await expect(body(page)).toHaveAttribute(name, /^\d+,\d+$/);
  const [x, y] = ((await body(page).getAttribute(name)) ?? '').split(',').map(Number);
  return [x, y];
}

test('# の workflow= で行と数の板を絞り、絞りの札で一覧を開いて Esc で閉じる', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page);
  await expect.poll(() => runs(page)).toBeGreaterThan(0);
  const all = await runs(page);
  // 同じ文書のまま `#` を替える（hashchange）。workflow と結果は、読んだ行から絞る（読み直さないことは、画面の試験が見る）。
  await page.evaluate((hash) => {
    location.hash = hash;
  }, `#view=timeline&workflow=${BUILD}`);
  await expect.poll(() => runs(page)).toBeLessThan(all);
  expect(await runs(page)).toBeGreaterThan(0);
  expect(new URL(page.url()).hash).toBe(`#view=timeline&workflow=${BUILD}`);
  // workflow の札を押すと一覧が開き、Esc で閉じる。
  const [x, y] = await point(page, 'data-chip-probe');
  await page.mouse.click(x, y);
  await expect(body(page)).toHaveAttribute('data-menu', 'workflow');
  await page.keyboard.press('Escape');
  await expect(body(page)).toHaveAttribute('data-menu', '');
  expect(problems).toEqual([]);
});

test('lang=en で英語、無ければブラウザの言葉（ja-JP）', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page, '/#view=timeline&lang=en');
  await expect(body(page)).toHaveAttribute('data-lang', 'en');
  await openReady(page, '/');
  await expect(body(page)).toHaveAttribute('data-lang', 'ja');
  expect(problems).toEqual([]);
});

test('見方を替えると戻るの履歴が増え、戻ると前の見方、進むと後の見方', async ({ page }) => {
  const problems = collectProblems(page);
  await openReady(page);
  await expect(body(page)).toHaveAttribute('data-view', 'timeline');
  const [x, y] = await point(page, 'data-tab-probe');
  await page.mouse.click(x, y);
  await expect(body(page)).toHaveAttribute('data-view', 'trends');
  await expect.poll(() => new URL(page.url()).hash).toBe('#view=trends');
  await page.goBack();
  await expect(body(page)).toHaveAttribute('data-view', 'timeline');
  await page.goForward();
  await expect(body(page)).toHaveAttribute('data-view', 'trends');
  expect(problems).toEqual([]);
});
