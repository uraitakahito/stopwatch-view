// actions-stopwatch の代わり（ブラウザの試験だけが使う）。定義（model/actions-stopwatch/）の restJson1 の形の JSON を、
// crates/server/tests/common/stopwatch.rs と同じ形で返す。行は stub-data.json（make-stub-data.mjs が作る。名と字は、みな作り物）で、
// 時刻は、起きた時の「今」からずらす（既定の 6 時間の窓に、いつも行が在る）。
//   STUB_LISTEN  待ち受ける所（既定は 127.0.0.1:0。取れた port を、起きた行 `listen=127.0.0.1:<port>` に出す）
// 答えるのは GET の /healthz・/api/repos・/api/collector・/api/run-timelines（from・to・repo・maxResults・nextToken）・
// /api/runs/{runId} だけ。run-timelines は、期間に少しでも重なる行を、始まりの順に、maxResults ずつ頁の印 p<次の番号> で返す。
// 走っている行の seenAt は、問われた時の今。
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
    return send(response, 200, { down });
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
      attempts: attempts.map((row) => {
        const item = timeline(row);
        const job = { id: row[1] + 1, name: 'build', status: item.status, carriedOver: false, steps: [] };
        if (item.conclusion) job.conclusion = item.conclusion;
        if (item.waiting[0]) job.waiting = item.waiting[0];
        if (item.running[0]) job.running = item.running[0];
        if (item.running[0]) job.runner = 'runner-1';
        return { ...item, jobs: [job] };
      }),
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
