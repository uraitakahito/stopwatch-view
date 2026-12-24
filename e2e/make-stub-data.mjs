// 試験の見本の行（stub-data.json）を作る。決まった種の乱数で作るので、何度流しても同じ file になる（pnpm stub-data）。
// 作った file は repo に入れる。stub.mjs が読み、起きた時の「今」に合わせてずらして返す。
//
// 本物から取ったのは、数の形だけ（名と字は、みな作り物。repo は example/alpha〜example/zeta、workflow は build.yml など）:
//   - repo 6 つ・workflow 23・8 日・run の試み 2,100 ほど（67 % が 1 つの忙しい repo）
//   - 落ちた 20・取り消し 1・流し直し 7
//   - 待ち: 中ほど 6 秒・遅い 1 割 18 秒・遅い 1 分 59 秒・いちばん長い 15 分 08 秒・1 分を越える待ち 20。うち 15 は、6 つの repo の
//     run が同じ時に待った山（窓の終わりから 3 時間前。既定の 6 時間の窓に入る）
//   - run の長さ: 中ほど 31 秒・遅い 1 割 3 分 45 秒・遅い 1 分 8 分 46 秒・いちばん長い 40 分 32 秒
//   - 忙しい repo は、同じ時に 10〜13 本が重なる
//
// 時刻は、終わり（stub が起きた時の「今」）からの秒（負の値）。行の形（配列。短くするため）:
//   [workflow の番号, run の id, 試み, 通し番号, branch, event, status, conclusion, 始まり, 待ちの区間, 動いた区間, 終わり, job を聞いたか]
//   区間は [始まり, 終わり]（続いていれば終わりは null）。終わりが null の行は、走っている。
import { writeFileSync } from 'node:fs';

const DAY = 86_400;
const SPAN = 8 * DAY;

// mulberry32（32 bit の種の乱数）。
let seed = 0x5eed_2026;
const random = () => {
  seed = (seed + 0x6d2b79f5) | 0;
  let t = seed;
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
};
const pick = (list) => list[Math.floor(random() * list.length)];
const between = (a, b) => a + Math.floor(random() * (b - a + 1));

// 分位の点を、対数の間で結んで値にする（u は 0〜1）。
const quantile = (points, u) => {
  for (let k = 1; k < points.length; k++) {
    const [u0, v0] = points[k - 1];
    const [u1, v1] = points[k];
    if (u <= u1) {
      const f = (u - u0) / (u1 - u0);
      return Math.round(Math.exp(Math.log(v0) + (Math.log(v1) - Math.log(v0)) * f));
    }
  }
  return points[points.length - 1][1];
};
// 待ち（1 分を越える物は、後で決めて置く。ここでは 59 秒まで）と、run の長さ。
const WAIT = [[0, 1], [0.5, 6], [0.9, 17], [0.99, 59]];
// 長さは、待ちの後に動いた秒（run の秒は、待ちを足した物）。
const RUN = [[0, 4], [0.5, 19], [0.9, 215], [0.99, 520], [1, 1400]];

const repos = ['alpha', 'beta', 'gamma', 'delta', 'epsilon', 'zeta'].map((n) => `example/${n}`);
// repo ごとの workflow の file（23）と、1 つの push で走る workflow の数と、run の試みの目安。
const plan = [
  { files: ['build.yml', 'lint.yml', 'test.yml', 'docs.yml', 'e2e.yml', 'image.yml', 'deps.yml', 'audit.yml'], per: [2, 5], runs: 1407 },
  { files: ['build.yml', 'lint.yml', 'test.yml', 'release.yml'], per: [1, 3], runs: 250 },
  { files: ['build.yml', 'test.yml', 'docs.yml', 'pages.yml'], per: [1, 3], runs: 180 },
  { files: ['build.yml', 'lint.yml', 'check.yml'], per: [1, 2], runs: 120 },
  { files: ['build.yml', 'test.yml'], per: [1, 2], runs: 90 },
  { files: ['build.yml', 'lint.yml'], per: [1, 2], runs: 53 },
];
const workflows = [];
plan.forEach((p, r) => p.files.forEach((f) => workflows.push([r, `.github/workflows/${f}`])));

// 人が手を動かしている時の塊（1〜3 時間）。終わりの 4 時間は、いつも 1 つある（既定の窓に行が在るように）。
const sessions = [[-4 * 3600, -900]];
while (sessions.length < 22) {
  const start = -SPAN + 3600 + Math.floor(random() * (SPAN - 6 * 3600));
  sessions.push([start, Math.min(start + between(3600, 3 * 3600), -900)]);
}

const rows = [];
let nextId = 70_000_000_000;
const numbers = workflows.map(() => 100);
const push = (r, at, count) => {
  const files = workflows.map((w, k) => [w, k]).filter(([w]) => w[0] === r);
  const chosen = [...files].sort(() => random() - 0.5).slice(0, count);
  const pr = random() < 0.4;
  for (const [, k] of chosen) {
    numbers[k] += 1;
    rows.push({
      wf: k,
      id: (nextId += between(3, 900)),
      attempt: 1,
      number: numbers[k],
      branch: pr ? `feature/${between(1, 40)}` : 'main',
      event: pr ? 'pull_request' : 'push',
      queued: at + between(0, 3),
      wait: quantile(WAIT, random() * 0.99),
      run: quantile(RUN, random()),
      conclusion: 'success',
    });
  }
};
plan.forEach((p, r) => {
  let made = 0;
  while (made < p.runs) {
    const [a, b] = pick(sessions);
    // 忙しい repo は、塊の中で、続けて push する（重なりが 10〜13 本になる）。
    const at = a + Math.floor(random() * Math.max(b - a, 1));
    const count = Math.min(between(...p.per), p.runs - made);
    push(r, at, count);
    if (r === 0 && random() < 0.1) push(r, at + between(20, 90), between(...p.per));
    made = rows.filter((x) => workflows[x.wf][0] === r).length;
  }
});
rows.sort((a, b) => a.queued - b.queued);

// 待ちの山: 窓の終わりから 3 時間前に、6 つの repo の 15 本が同じ時に待つ（1 分 10 秒〜2 分 38 秒）。
const burstAt = -3 * 3600;
const burstWaits = [158, 145, 132, 125, 118, 110, 104, 98, 92, 88, 84, 80, 77, 73, 70];
const burstRepos = [0, 0, 0, 0, 0, 0, 1, 1, 1, 2, 2, 3, 3, 4, 5];
burstRepos.forEach((r, k) => {
  const files = workflows.map((w, i) => [w, i]).filter(([w]) => w[0] === r);
  const [, wf] = files[k % files.length];
  numbers[wf] += 1;
  rows.push({
    wf,
    id: (nextId += between(3, 900)),
    attempt: 1,
    number: numbers[wf],
    branch: 'main',
    event: 'push',
    queued: burstAt + between(0, 40),
    wait: burstWaits[k],
    run: quantile(RUN, random() * 0.9),
    conclusion: 'success',
  });
});
rows.sort((a, b) => a.queued - b.queued);
const ordinary = () => {
  for (;;) {
    const row = pick(rows);
    if (row.wait < 60 && row.queued < -600 && row.attempt === 1 && Math.abs(row.queued - burstAt) > 3600) return row;
  }
};
// ほかの 1 分を越える待ち 5 つ（いちばん長いのは 15 分 08 秒）と、いちばん長い run（40 分 32 秒）。
for (const wait of [65, 95, 240, 410, 908]) ordinary().wait = wait;
const longest = ordinary();
longest.run = 2432 - 1 - longest.wait;
// 落ちた 20（うち 7 は流し直して、2 度目は通る）と、取り消し 1。
const failed = new Set();
while (failed.size < 20) failed.add(ordinary());
for (const row of failed) row.conclusion = pick(['failure', 'failure', 'failure', 'timed_out']);
ordinary().conclusion = 'cancelled';
for (const row of [...failed].slice(0, 7)) {
  rows.push({ ...row, attempt: 2, queued: Math.min(row.queued + row.wait + row.run + between(120, 1800), -600), wait: quantile(WAIT, random() * 0.9), conclusion: 'success' });
}
rows.sort((a, b) => a.queued - b.queued);

// 終わりの所: 走っている 2 本・待っている 1 本・job をまだ聞いていない 1 本（どれも忙しい repo）。
const lastRun = (k, queued, extra) => {
  numbers[k] += 1;
  rows.push({ wf: k, id: (nextId += between(3, 900)), attempt: 1, number: numbers[k], branch: 'main', event: 'push', queued, wait: 4, run: 60, conclusion: 'success', ...extra });
};
lastRun(0, -150, { open: 'running' });
lastRun(1, -70, { open: 'running' });
lastRun(2, -20, { open: 'waiting' });
lastRun(3, -200, { wait: 6, run: 160, unknown: true });

// 行の形に。区間は、待ち（始まりの 1 秒後から）・動いた区間。終わりの側の行は、窓の終わり（0）より前に収める。
const out = rows.map((x) => {
  const waitFrom = x.queued + 1;
  const runFrom = waitFrom + x.wait;
  if (x.open === 'waiting') {
    return [x.wf, x.id, x.attempt, x.number, x.branch, x.event, 'queued', null, x.queued, [[waitFrom, null]], [], null, 1];
  }
  if (x.open === 'running') {
    return [x.wf, x.id, x.attempt, x.number, x.branch, x.event, 'in_progress', null, x.queued, [[waitFrom, runFrom]], [[runFrom, null]], null, 1];
  }
  const end = Math.min(runFrom + x.run, -5);
  return [x.wf, x.id, x.attempt, x.number, x.branch, x.event, 'completed', x.conclusion, x.queued, x.unknown ? [] : [[waitFrom, runFrom]], x.unknown ? [] : [[runFrom, end]], end, x.unknown ? 0 : 1];
});

writeFileSync(
  new URL('./stub-data.json', import.meta.url),
  `${JSON.stringify({ repos, workflows, rows: out })}\n`,
);

// 作った数を出す（本物の形と比べる）。
const done = out.filter((r) => r[11] !== null);
const sorted = (xs) => [...xs].sort((a, b) => a - b);
const rank = (xs, p) => xs[Math.max(Math.ceil((p / 100) * xs.length), 1) - 1];
const waits = sorted(out.filter((r) => r[12]).map((r) => (r[9][0]?.[1] ?? 0) - (r[9][0]?.[0] ?? 0)));
const runs = sorted(done.map((r) => r[11] - r[8]));
const busy = out.filter((r) => workflows[r[0]][0] === 0);
let overlap = 0;
for (const r of busy) {
  const n = busy.filter((s) => s[8] <= r[8] && (s[11] ?? 0) > r[8]).length;
  overlap = Math.max(overlap, n);
}
console.log({
  rows: out.length,
  busyShare: (busy.length / out.length).toFixed(2),
  failures: out.filter((r) => ['failure', 'timed_out', 'startup_failure'].includes(r[7])).length,
  cancelled: out.filter((r) => r[7] === 'cancelled').length,
  reruns: out.filter((r) => r[2] > 1).length,
  wait: { p50: rank(waits, 50), p90: rank(waits, 90), p99: rank(waits, 99), max: waits.at(-1), over60: waits.filter((w) => w > 60).length },
  run: { p50: rank(runs, 50), p90: rank(runs, 90), p99: rank(runs, 99), max: runs.at(-1) },
  busyOverlap: overlap,
});
