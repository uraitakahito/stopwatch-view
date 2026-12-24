//! 偽の actions-stopwatch: 127.0.0.1 の空いた port で待ち受け、定義（model/actions-stopwatch/）の restJson1 の形の JSON を返す。
//! 返す行の名と字は、みな作り物（repo は `example/alpha`・`example/beta`）。
//!
//! - `GET /api/repos`・`GET /api/collector`・`GET /api/run-timelines`・`GET /api/runs/{runId}` だけに答える。
//! - 問いごとに、パスと query と `Host` を控える（[`Fake::calls`]）。`Host` が `127.0.0.1` でない問いは 403 で断る
//!   （本物と同じく、stopwatch-view が `Host: 127.0.0.1` で送るかを見る）。
//! - `run-timelines` は、[`Fake::rows`] の行を、query の `maxResults` ずつ、頁の印 `p<次の番号>` で返す。期間では絞らない。
//!   repo `example/missing` を名指すと 404。
//! - `runs/42` だけが在る（ほかは 404）。
//! - [`Fake::fail`] を立てると、どの問いにも 500 を返す。[`Fake::delay`] は、答える前に待つ長さ。
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{HeaderMap, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde_json::{Value, json};

/// 控えた問い 1 つ。
#[derive(Clone, Debug)]
pub struct Call {
    pub path: String,
    pub query: String,
    pub host: String,
}

#[derive(Default)]
struct Inner {
    calls: Mutex<Vec<Call>>,
    rows: Mutex<Vec<Value>>,
    fail: AtomicBool,
    delay: Mutex<Duration>,
}

/// 動いている偽の actions-stopwatch。
#[derive(Clone)]
pub struct Fake {
    /// 聞く先（`http://127.0.0.1:<port>`）。
    pub url: String,
    inner: Arc<Inner>,
}

impl Fake {
    /// 待ち受けを始める。`rows` は `run-timelines` が返す行。
    pub async fn start(rows: Vec<Value>) -> Self {
        let inner = Arc::new(Inner::default());
        *inner.rows.lock().unwrap() = rows;
        let app = Router::new()
            .route("/api/repos", get(repos))
            .route("/api/collector", get(collector))
            .route("/api/run-timelines", get(timelines))
            .route("/api/runs/{id}", get(run))
            .fallback(|| async { StatusCode::NOT_FOUND })
            .layer(axum::middleware::from_fn_with_state(
                Arc::clone(&inner),
                record,
            ))
            .with_state(Arc::clone(&inner));
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        Self { url, inner }
    }

    /// 控えた問い。
    pub fn calls(&self) -> Vec<Call> {
        self.inner.calls.lock().unwrap().clone()
    }

    /// パスが `path` の問いの数。
    pub fn count(&self, path: &str) -> usize {
        self.calls().iter().filter(|c| c.path == path).count()
    }

    pub fn fail(&self, on: bool) {
        self.inner.fail.store(on, Ordering::SeqCst);
    }

    pub fn delay(&self, wait: Duration) {
        *self.inner.delay.lock().unwrap() = wait;
    }
}

/// 問いを控え、`Host` を見て、決めた長さを待つ。落とす印が立っていれば 500。
async fn record(
    State(inner): State<Arc<Inner>>,
    uri: Uri,
    headers: HeaderMap,
    request: axum::extract::Request,
    next: axum::middleware::Next,
) -> Response {
    let host = headers
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_owned();
    inner.calls.lock().unwrap().push(Call {
        path: uri.path().to_owned(),
        query: uri.query().unwrap_or("").to_owned(),
        host: host.clone(),
    });
    let wait = *inner.delay.lock().unwrap();
    if !wait.is_zero() {
        tokio::time::sleep(wait).await;
    }
    if host != "127.0.0.1" {
        return error(StatusCode::FORBIDDEN, "Forbidden", "Host が違う");
    }
    if inner.fail.load(Ordering::SeqCst) {
        return error(
            StatusCode::INTERNAL_SERVER_ERROR,
            "InternalError",
            "中で失敗した",
        );
    }
    next.run(request).await
}

/// restJson1 の誤りの答え（header `X-Amzn-Errortype` に型の名、本文に `message`）。
fn error(status: StatusCode, kind: &'static str, message: &str) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::HeaderName::from_static("x-amzn-errortype"), kind),
        ],
        json!({ "message": message }).to_string(),
    )
        .into_response()
}

fn ok(body: Value) -> Response {
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}

async fn repos() -> Response {
    ok(json!({
        "repos": [
            { "name": "example/alpha", "recordedSince": "2026-11-20T00:00:00Z" },
            { "name": "example/beta", "recordedSince": "2026-11-21T00:00:00Z" },
            // 測っていない repo（記録が残っているだけ）。
            { "name": "example/gamma" },
        ]
    }))
}

async fn collector() -> Response {
    ok(json!({
        "state": "running",
        "since": "2026-12-01T00:00:00Z",
        "heartbeatAt": "2026-12-01T09:59:30Z",
        "repos": [
            { "name": "example/alpha", "listedAt": "2026-12-01T09:59:00Z", "nextAt": "2026-12-01T10:00:00Z", "failures": 0 },
            { "name": "example/beta", "listedAt": "2026-12-01T09:58:00Z", "nextAt": "2026-12-01T10:01:00Z", "failures": 2, "error": "一覧を取れない" },
        ]
    }))
}

async fn timelines(
    State(inner): State<Arc<Inner>>,
    Query(params): Query<std::collections::HashMap<String, String>>,
) -> Response {
    for required in ["from", "to"] {
        if !params.contains_key(required) {
            return error(
                StatusCode::BAD_REQUEST,
                "ValidationException",
                "from と to が要る",
            );
        }
    }
    if params.get("repo").map(String::as_str) == Some("example/missing") {
        return error(StatusCode::NOT_FOUND, "NotFound", "その repo は無い");
    }
    let size: usize = params
        .get("maxResults")
        .and_then(|v| v.parse().ok())
        .unwrap_or(100);
    let start: usize = params
        .get("nextToken")
        .and_then(|v| v.strip_prefix('p'))
        .and_then(|v| v.parse().ok())
        .unwrap_or(0);
    let rows = inner.rows.lock().unwrap().clone();
    let end = (start + size).min(rows.len());
    let page: Vec<Value> = rows[start.min(end)..end].to_vec();
    let mut body = json!({ "timelines": page });
    if end < rows.len() {
        body["nextToken"] = json!(format!("p{end}"));
    }
    ok(body)
}

/// `GET /api/runs/42` の答え（試み 2 つ。2 つ目は走っている）。
const RUN_42: &str = r#"{
        "attempts": [
            {
                "repo": "example/alpha", "runId": 42, "attempt": 1, "runNumber": 12,
                "workflow": ".github/workflows/build.yml", "event": "push", "branch": "main",
                "commitTitle": "Add feature 12", "status": "completed", "conclusion": "failure",
                "url": "https://github.com/example/alpha/actions/runs/42",
                "startedAt": "2026-12-01T09:00:00Z", "endedAt": "2026-12-01T09:05:00Z",
                "hitTimeLimit": false, "jobsKnown": true, "seenAt": "2026-12-01T09:06:00Z",
                "waiting": [{ "start": "2026-12-01T09:00:00Z", "end": "2026-12-01T09:00:20Z" }],
                "running": [{ "start": "2026-12-01T09:00:20Z", "end": "2026-12-01T09:05:00Z" }],
                "jobs": [
                    {
                        "id": 501, "name": "compile", "status": "completed", "conclusion": "failure",
                        "carriedOver": false, "runner": "runner-1",
                        "waiting": { "start": "2026-12-01T09:00:00Z", "end": "2026-12-01T09:00:20Z" },
                        "running": { "start": "2026-12-01T09:00:20Z", "end": "2026-12-01T09:05:00Z" },
                        "steps": [
                            { "number": 1, "name": "Set up job", "status": "completed", "conclusion": "success",
                              "running": { "start": "2026-12-01T09:00:20Z", "end": "2026-12-01T09:00:25Z" } },
                            { "number": 2, "name": "Build", "status": "completed", "conclusion": "failure",
                              "running": { "start": "2026-12-01T09:00:25Z", "end": "2026-12-01T09:05:00Z" } },
                            { "number": 3, "name": "Upload", "status": "completed", "conclusion": "skipped" }
                        ]
                    }
                ]
            },
            {
                "repo": "example/alpha", "runId": 42, "attempt": 2, "runNumber": 12,
                "workflow": ".github/workflows/build.yml", "event": "push", "branch": "main",
                "commitTitle": "Add feature 12", "status": "in_progress",
                "url": "https://github.com/example/alpha/actions/runs/42/attempts/2",
                "startedAt": "2026-12-01T09:10:00Z",
                "hitTimeLimit": false, "jobsKnown": true, "seenAt": "2026-12-01T09:11:00Z",
                "waiting": [{ "start": "2026-12-01T09:10:00Z" }],
                "running": [],
                "jobs": [
                    {
                        "id": 502, "name": "compile", "status": "queued",
                        "carriedOver": false,
                        "waiting": { "start": "2026-12-01T09:10:00Z" },
                        "steps": []
                    }
                ]
            }
        ]
    }"#;

async fn run(Path(id): Path<String>) -> Response {
    if id != "42" {
        return error(StatusCode::NOT_FOUND, "NotFound", "その run は無い");
    }
    ok(serde_json::from_str(RUN_42).unwrap())
}

/// 作り物の行 `n` 個。`n` 番目の試みは、2026-12-01T00:00:00Z から `n` 分後に始まり、10 秒待って 50 秒動いて終わる。
/// repo は `example/alpha` と `example/beta` を交互に。
pub fn rows(n: usize) -> Vec<Value> {
    let base = time::macros::datetime!(2026-12-01 00:00:00 UTC);
    let at = |t: time::OffsetDateTime| {
        t.format(&time::format_description::well_known::Rfc3339)
            .unwrap()
    };
    (0..n)
        .map(|i| {
            let queued = base + time::Duration::minutes(i as i64);
            let started = queued + time::Duration::seconds(10);
            let ended = started + time::Duration::seconds(50);
            let repo = if i % 2 == 0 {
                "example/alpha"
            } else {
                "example/beta"
            };
            json!({
                "repo": repo, "runId": 1000 + i, "attempt": 1, "runNumber": i + 1,
                "workflow": ".github/workflows/build.yml", "event": "push", "branch": "main",
                "commitTitle": format!("Add feature {i}"), "status": "completed", "conclusion": "success",
                "url": format!("https://github.com/{repo}/actions/runs/{}", 1000 + i),
                "startedAt": at(queued), "endedAt": at(ended),
                "hitTimeLimit": false, "jobsKnown": true, "seenAt": at(ended),
                "waiting": [{ "start": at(queued), "end": at(started) }],
                "running": [{ "start": at(started), "end": at(ended) }],
            })
        })
        .collect()
}

/// だれも待ち受けていない port の聞く先（つながらない actions-stopwatch）。
pub async fn nowhere() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    drop(listener);
    url
}
