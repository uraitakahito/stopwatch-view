// actions-stopwatch の代わり（ブラウザの試験だけが使う）。定義（model/actions-stopwatch/）の restJson1 の形の JSON を、
// crates/server/tests/common/stopwatch.rs と同じ形で返す。行は stub-data.json（make-stub-data.mjs が作る。名と字は、みな作り物）で、
// 時刻は、起きた時の「今」からずらす（既定の 6 時間の窓に、いつも行が在る）。
//   STUB_LISTEN  待ち受ける所（既定は 127.0.0.1:0。取れた port を、起きた行 `listen=127.0.0.1:<port>` に出す）
// 答えるのは GET の /healthz・/api/repos・/api/collector・/api/run-timelines（from・to・repo・maxResults・nextToken）・
// /api/runs/{runId} だけ。run-timelines は、期間に少しでも重なる行を、始まりの順に、maxResults ずつ頁の印 p<次の番号> で返す。
// 走っている行の seenAt は、問われた時の今。runs/{runId} の job と step は、行と run の id から、その場で決まった形に作る（jobs）。
// 試験の操り: POST /__control/down で、/healthz のほかの問いに 500 を返すようにし、POST /__control/up で戻す（読み直せない時の
// 画面を見る。tests/stale.spec.ts）。
import { createServer } from 'node:http';
import { readFileSync } from 'node:fs';

const data = JSON.parse(readFileSync(new URL('./stub-data.json', import.meta.url), 'utf8'));
const base = Math.floor(Date.now() / 1000);
const at = (offset) => new Date((base + offset) * 1000).toISOString().replace('.000Z', 'Z');
const now = () => Math.floor(Date.now() / 1000) - base;
const span = ([start, end]) => (end === null ? { start: at(start) } : { start: at(start), end: at(end) });

/** 行 1 つを、restJson1 の RunTimeline の形に。 */
function timeline(row) {
  const [wf, id, attempt, number, branch, event, status, conclusion, queued, waiting, running, end, known] = row;
  const [r, workflow] = data.workflows[wf];
  const repo = data.repos[r];
  const item = {
    repo,
    runId: id,
    attempt,
    runNumber: number,
    workflow,
    event,
    branch,
    commitTitle: `Add feature ${number}`,
    status,
    url: `https://github.com/${repo}/actions/runs/${id}${attempt > 1 ? `/attempts/${attempt}` : ''}`,
    startedAt: at(queued),
    hitTimeLimit: conclusion === 'timed_out',
    jobsKnown: known === 1,
    seenAt: at(end ?? now()),
    waiting: waiting.map(span),
    running: running.map(span),
  };
  if (conclusion !== null) item.conclusion = conclusion;
  if (end !== null) item.endedAt = at(end);
  return item;
}

// job と step の名（作り物）。
const JOB_NAMES = ['build', 'test (ubuntu)', 'lint', 'docs', 'test (windows)', 'e2e'];
const STEP_NAMES = ['Set up job', 'Run actions/checkout', 'Install toolchain', 'Restore cache', 'Run cargo build', 'Run cargo test', 'Save cache', 'Complete job'];

/** run の id と番号から決まる 0〜1 の値（同じ run には、いつも同じ job を返す）。 */
const noise = (id, k) => {
  let t = (id % 2_147_483_647) ^ Math.imul(k + 1, 0x9e3779b1);
  t = Math.imul(t ^ (t >>> 15), t | 1);
  t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
  return ((t ^ (t >>> 14)) >>> 0) / 4_294_967_296;
};

/**
 * 試みの行 1 つの job（GetRun の Job の形）を、行の待ちと動いた区間から作る。job の数は run の id で決まる 2〜6 個。
 * 落ちた試みは 2 つ目の job が、取り消した試みは終わりの job が、その結果になる。走っている試みは終わりの job が動いている。
 * 2 度目からの試みは、初めの job を、1 度目の試み（`first`。無ければ無い）から引き継ぐ（1 度目に job が無ければ引き継がない）。
 * job を聞いていない行は、job が無い。
 */
function jobs(row, first) {
  const [, id, attempt, , , , status, conclusion, , waiting, running, end, known] = row;
  if (known !== 1) return [];
  const count = 2 + Math.floor(noise(id, 0) * 5);
  const [waitFrom, waitTo] = waiting[0] ?? [row[8], row[8]];
  const runFrom = running[0]?.[0] ?? null;
  const last = end ?? now();
  // 1 度目の試みは attempt が 1 なので、ここで呼び返しても、また引き継ぎには来ない。
  const carried = attempt > 1 && first !== undefined && first[2] === 1 ? jobs(first)[0] : undefined;
  return JOB_NAMES.slice(0, count).map((name, k) => {
    if (k === 0 && carried !== undefined) return { ...carried, carriedOver: true };
    const job = { id: id * 10 + attempt * 100 + k, name, status, carriedOver: false, steps: [] };
    // まだ動いていない試み: みな、試みの待ちの初めから待っている。
    if (runFrom === null) {
      job.status = 'queued';
      job.waiting = span([waitFrom, null]);
      return job;
    }
    // 動き出しは試みが動き出した後（初めの job は、試みが動き出した時）。待ちは、試みの待ちの長さの半分〜同じだけ。
    const length = Math.max(last - runFrom, 1);
    const start = k === 0 ? runFrom : runFrom + Math.floor(length * 0.35 * noise(id, k + 20));
    const queued = k === 0 ? waitFrom : start - Math.round((waitTo - waitFrom) * (0.5 + 0.5 * noise(id, k + 10)));
    const open = end === null && k === count - 1;
    const finish = k === 0 || open ? last : Math.min(start + Math.max(Math.floor((last - start) * (0.3 + 0.7 * noise(id, k + 30))), 1), last);
    job.waiting = span([queued, start]);
    job.running = span([start, open ? null : finish]);
    job.runner = `runner-${k + 1}`;
    if (open) job.status = 'in_progress';
    else {
      job.status = 'completed';
      job.conclusion = conclusion === null ? 'success' : (conclusion === 'cancelled' && k === count - 1) || (conclusion !== 'success' && conclusion !== 'cancelled' && k === 1) ? conclusion : 'success';
    }
    // step は 3〜8 個。動いた区間を、決まった重みで分ける。
    const steps = 3 + Math.floor(noise(id, k + 40) * 6);
    const weights = Array.from({ length: steps }, (_, s) => 0.2 + noise(id, k * 16 + s + 50) ** 3 * 4);
    const total = weights.reduce((a, b) => a + b, 0);
    let at = start;
    job.steps = weights.map((w, s) => {
      const step = { number: s + 1, name: STEP_NAMES[Math.min(s, STEP_NAMES.length - 2)], status: 'completed', conclusion: 'success' };
      if (s === steps - 1) step.name = 'Complete job';
      const stop = s === steps - 1 ? (open ? null : finish) : at + Math.floor(((open ? last : finish) - start) * (w / total));
      step.running = span([at, stop]);
      if (stop === null) {
        step.status = 'in_progress';
        delete step.conclusion;
      }
      at = stop ?? at;
      return step;
    });
    if (job.conclusion && job.conclusion !== 'success') job.steps.at(-2).conclusion = job.conclusion === 'cancelled' ? 'cancelled' : 'failure';
    return job;
  });
}

function send(response, status, body, headers = {}) {
  response.writeHead(status, { 'content-type': 'application/json', ...headers });
  response.end(JSON.stringify(body));
}
const error = (response, status, kind, message) => send(response, status, { message }, { 'x-amzn-errortype': kind });

/** 落ちている振りをしているか（/__control/down・/__control/up）。 */
let down = false;

const server = createServer((request, response) => {
  const url = new URL(request.url ?? '/', 'http://127.0.0.1');
  if (request.method === 'POST' && (url.pathname === '/__control/down' || url.pathname === '/__control/up')) {
    down = url.pathname === '/__control/down';
    // 操りの答えでは、つなぎを閉じる（keep-alive にしない）。試験の client が、down の後に、Node の server が待つ間
    // （keepAliveTimeout 5 秒と keepAliveTimeoutBuffer 1 秒）の終わりに同じつなぎで up を送ると、server が閉じるのと
    // 重なって ECONNRESET になり、up が届かずに、後の試験がみな「落ちている振り」を読む。
    return send(response, 200, { down }, { connection: 'close' });
  }
  if (request.method !== 'GET') return error(response, 405, 'MethodNotAllowed', 'GET だけ');
  if (down && url.pathname !== '/healthz') return error(response, 500, 'InternalError', '落ちている振り');
  if (url.pathname === '/healthz') return send(response, 200, { status: 'ok', version: '0.0.0', now: at(now()) });
  if (url.pathname === '/api/repos') {
    // actions-stopwatch と同じく、名の順に。
    const names = [...data.repos].sort();
    return send(response, 200, { repos: names.map((name) => ({ name, recordedSince: at(-9 * 86_400) })) });
  }
  if (url.pathname === '/api/collector') {
    return send(response, 200, {
      state: 'running',
      since: at(-9 * 86_400),
      heartbeatAt: at(now()),
      repos: data.repos.map((name) => ({ name, listedAt: at(now() - 30), nextAt: at(now() + 30), failures: 0 })),
    });
  }
  if (url.pathname === '/api/run-timelines') {
    const from = Date.parse(url.searchParams.get('from') ?? '');
    const to = Date.parse(url.searchParams.get('to') ?? '');
    if (Number.isNaN(from) || Number.isNaN(to)) return error(response, 400, 'ValidationException', 'from と to が要る');
    const repo = url.searchParams.get('repo');
    if (repo !== null && !data.repos.includes(repo)) return error(response, 404, 'NotFound', 'その repo は無い');
    const [a, b] = [from / 1000 - base, to / 1000 - base];
    const rows = data.rows.filter((row) => {
      const end = row[11] ?? now();
      return row[8] < b && end > a && (repo === null || data.repos[data.workflows[row[0]][0]] === repo);
    });
    const size = Number(url.searchParams.get('maxResults') ?? 100);
    const start = Number((url.searchParams.get('nextToken') ?? 'p0').slice(1));
    const end = Math.min(start + size, rows.length);
    const body = { timelines: rows.slice(start, end).map(timeline) };
    if (end < rows.length) body.nextToken = `p${end}`;
    return send(response, 200, body);
  }
  const run = url.pathname.match(/^\/api\/runs\/([0-9]+)$/);
  if (run) {
    const attempts = data.rows.filter((row) => row[1] === Number(run[1]));
    if (attempts.length === 0) return error(response, 404, 'NotFound', 'その run は無い');
    return send(response, 200, {
      attempts: attempts.map((row) => ({ ...timeline(row), jobs: jobs(row, attempts.find((a) => a[2] === 1)) })),
    });
  }
  return error(response, 404, 'NotFound', '無いパス');
});

const [host, port] = (process.env.STUB_LISTEN || '127.0.0.1:0').split(':');
server.listen(Number(port), host, () => {
  const address = server.address();
  // 起きた行（playwright.config.ts が port を読む）。port の後に空白を置く。
  console.log(`stub listen=${address.address}:${address.port} rows=${data.rows.length}`);
});
