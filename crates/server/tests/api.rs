//! 画面が読むパス（`/api/repos`・`/api/timelines`・`/api/runs/{id}`・`/api/trends`）を、偽の actions-stopwatch
//! （`common/stopwatch.rs`）に向けて見る。
mod common;

use std::time::Duration;

use axum::Router;
use axum::http::StatusCode;
use common::stopwatch::{Fake, nowhere, rows};
use common::{get, refused, send};
use serde_json::Value;

/// 偽の actions-stopwatch に向けた Router。
fn app(upstream: &str, edit: impl FnOnce(&mut stopwatch_view::Config)) -> Router {
    let mut config = stopwatch_view::Config {
        upstream: upstream.to_owned(),
        ..stopwatch_view::Config::default()
    };
    edit(&mut config);
    common::app_with(config)
}

async fn ok_json(router: &Router, path: &str) -> Value {
    let (status, headers, body) = send(router, get(path)).await;
    assert_eq!(status, StatusCode::OK, "{path}: {body}");
    assert_eq!(
        headers.get("content-type").unwrap(),
        "application/json",
        "{path}"
    );
    serde_json::from_str(&body).unwrap_or_else(|e| panic!("{e}: {body}"))
}

const DAY: &str = "from=2026-12-01T00:00:00Z&to=2026-12-02T00:00:00Z";

#[tokio::test]
async fn repos_は_repo_の一覧と収集の今を合わせる() {
    let fake = Fake::start(Vec::new()).await;
    let json = ok_json(&app(&fake.url, |_| {}), "/api/repos").await;
    assert_eq!(
        json["repos"][0],
        serde_json::json!({
            "name": "example/alpha", "owner": "example", "recordedSince": "2026-11-20T00:00:00Z",
            "collected": true, "listedAt": "2026-12-01T09:59:00Z", "nextAt": "2026-12-01T10:00:00Z",
            "failures": 0, "error": null,
        })
    );
    assert_eq!(json["repos"][1]["failures"], 2);
    assert_eq!(json["repos"][1]["error"], "一覧を取れない");
    // 測っていない repo。
    assert_eq!(json["repos"][2]["collected"], false);
    assert_eq!(json["repos"][2]["recordedSince"], Value::Null);
    assert_eq!(
        json["collector"],
        serde_json::json!({
            "state": "running", "ok": false, "since": "2026-12-01T00:00:00Z", "reason": null,
            "heartbeatAt": "2026-12-01T09:59:30Z", "resumesAt": null,
        })
    );
    // actions-stopwatch には、どの問いも Host: 127.0.0.1 で送る。
    assert!(!fake.calls().is_empty());
    assert!(fake.calls().iter().all(|c| c.host == "127.0.0.1"));
}

#[tokio::test]
async fn timelines_は頁を終わりまで読んで並べる() {
    let fake = Fake::start(rows(450)).await;
    let json = ok_json(&app(&fake.url, |_| {}), &format!("/api/timelines?{DAY}")).await;
    let runs = json["runs"].as_array().unwrap();
    assert_eq!(runs.len(), 450);
    assert_eq!(json["truncated"], false);
    assert_eq!(json["from"], "2026-12-01T00:00:00Z");
    assert_eq!(json["to"], "2026-12-02T00:00:00Z");
    let ids: Vec<i64> = runs.iter().map(|r| r["id"].as_i64().unwrap()).collect();
    assert_eq!(ids, (1000..1450).collect::<Vec<_>>());
    // 200・200・50 の 3 頁。2 頁目からは、前の頁の印を付ける。
    let calls: Vec<_> = fake
        .calls()
        .into_iter()
        .filter(|c| c.path == "/api/run-timelines")
        .collect();
    assert_eq!(calls.len(), 3);
    assert!(calls.iter().all(|c| c.query.contains("maxResults=200")));
    assert!(!calls[0].query.contains("nextToken"));
    assert!(calls[1].query.contains("nextToken=p200"));
    assert!(calls[2].query.contains("nextToken=p400"));
    assert!(
        calls[0].query.contains("from=2026-12-01T00%3A00%3A00Z"),
        "{}",
        calls[0].query
    );
    // 行の形。
    assert_eq!(
        runs[1],
        serde_json::json!({
            "id": 1001, "attempt": 1, "repo": "example/beta", "workflow": ".github/workflows/build.yml",
            "runNumber": 2, "title": "Add feature 1", "branch": "main", "event": "push",
            "status": "completed", "conclusion": "success", "hitTimeLimit": false,
            "queuedAt": "2026-12-01T00:01:00Z", "startedAt": "2026-12-01T00:01:10Z",
            "finishedAt": "2026-12-01T00:02:00Z", "seenAt": "2026-12-01T00:02:00Z",
            "waiting": [{ "start": "2026-12-01T00:01:00Z", "end": "2026-12-01T00:01:10Z" }],
            "running": [{ "start": "2026-12-01T00:01:10Z", "end": "2026-12-01T00:02:00Z" }],
            "jobsKnown": true, "waitSeconds": 10, "durationSeconds": 60,
            "url": "https://github.com/example/beta/actions/runs/1001",
        })
    );
}

#[tokio::test]
async fn timelines_は_repo_の絞りを渡す() {
    let fake = Fake::start(rows(3)).await;
    let router = app(&fake.url, |_| {});
    ok_json(&router, &format!("/api/timelines?{DAY}&repo=example/alpha")).await;
    assert!(
        fake.calls()
            .iter()
            .any(|c| c.query.contains("repo=example%2Falpha")),
        "{:?}",
        fake.calls()
    );
    // actions-stopwatch に無い repo は 404。
    let (status, headers, body) = send(
        &router,
        get(&format!("/api/timelines?{DAY}&repo=example/missing")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (message, code) = refused(&headers, &body, "NotFound");
    assert_eq!(code, "errors.notFound.repo");
    assert_eq!(message, "その repo の記録は actions-stopwatch に無い");
}

#[tokio::test]
async fn 期間は_timelines_が_8_日_trends_が_90_日まで_形の違う問いは_400() {
    let fake = Fake::start(rows(1)).await;
    let router = app(&fake.url, |_| {});
    ok_json(
        &router,
        "/api/timelines?from=2026-12-01T00:00:00Z&to=2026-12-09T00:00:00Z",
    )
    .await;
    // 長さの上限は、timelines が 8 日、trends が 90 日。
    for (path, query, message) in [
        (
            "/api/timelines",
            "from=2026-12-01T00:00:00Z&to=2026-12-09T00:00:01Z",
            "期間（from から to まで）は 8 日まで",
        ),
        (
            "/api/trends",
            "from=2026-09-01T00:00:00Z&to=2026-11-30T00:00:01Z",
            "期間（from から to まで）は 90 日まで",
        ),
    ] {
        let (status, headers, body) = send(&router, get(&format!("{path}?{query}"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{path}?{query}: {body}");
        let got = refused(&headers, &body, "ValidationException");
        assert_eq!(
            got,
            (message.to_owned(), "errors.query.window".to_owned()),
            "{path}?{query}"
        );
    }
    ok_json(
        &router,
        "/api/trends?from=2026-09-01T00:00:00Z&to=2026-11-30T00:00:00Z",
    )
    .await;
    for (query, code, message) in [
        (
            "to=2026-12-02T00:00:00Z",
            "errors.query.time",
            "from と to は RFC 3339 の時刻で書く（例 2026-12-01T00:00:00Z）",
        ),
        (
            "from=2026-12-01&to=2026-12-02",
            "errors.query.time",
            "from と to は RFC 3339 の時刻で書く（例 2026-12-01T00:00:00Z）",
        ),
        // UTC に移すと 10000 年になる時刻（読み取りは受けるが、移した先が範囲の外）。
        (
            "from=2026-12-01T00:00:00Z&to=9999-12-31T23:30:00-01:00",
            "errors.query.time",
            "from と to は RFC 3339 の時刻で書く（例 2026-12-01T00:00:00Z）",
        ),
        (
            "from=2026-12-02T00:00:00Z&to=2026-12-02T00:00:00Z",
            "errors.query.order",
            "from は to より前の時刻にする",
        ),
        (
            "from=2026-12-01T00:00:00Z&to=2026-12-02T00:00:00Z&repo=alpha",
            "errors.query.repo",
            "repo は <owner>/<name> の形で書く",
        ),
    ] {
        for path in ["/api/timelines", "/api/trends"] {
            let (status, headers, body) = send(&router, get(&format!("{path}?{query}"))).await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{path}?{query}: {body}");
            let got = refused(&headers, &body, "ValidationException");
            assert_eq!(got, (message.to_owned(), code.to_owned()), "{path}?{query}");
        }
    }
    // 時差の付いた時刻も受け、UTC にして返す。
    let json = ok_json(
        &router,
        "/api/timelines?from=2026-12-01T09:00:00%2B09:00&to=2026-12-02T09:00:00%2B09:00",
    )
    .await;
    assert_eq!(json["from"], "2026-12-01T00:00:00Z");
}

#[tokio::test]
async fn 行の上限を超えれば切って_truncated() {
    let fake = Fake::start(rows(450)).await;
    let router = app(&fake.url, |c| c.max_rows = 300);
    let json = ok_json(&router, &format!("/api/timelines?{DAY}")).await;
    assert_eq!(json["runs"].as_array().unwrap().len(), 300);
    assert_eq!(json["truncated"], true);
    // 2 頁で上限を超えたので、3 頁目は読まない。
    assert_eq!(fake.count("/api/run-timelines"), 2);
    let trends = ok_json(&router, &format!("/api/trends?{DAY}")).await;
    assert_eq!(trends["truncated"], true);

    // 上限ちょうどで頁が終われば、切っていない。
    let fake = Fake::start(rows(400)).await;
    let router = app(&fake.url, |c| c.max_rows = 400);
    let json = ok_json(&router, &format!("/api/timelines?{DAY}")).await;
    assert_eq!(json["runs"].as_array().unwrap().len(), 400);
    assert_eq!(json["truncated"], false);
}

#[tokio::test]
async fn _8_日を越える_trends_は行の上限で切らずに日ごとにまとめる() {
    let fake = Fake::start(rows(450)).await;
    let router = app(&fake.url, |c| c.max_rows = 300);
    let long = "from=2026-11-01T00:00:00Z&to=2026-12-02T00:00:00Z";
    let json = ok_json(&router, &format!("/api/trends?{long}&offset=0")).await;
    assert_eq!(json["truncated"], false);
    let days = json["days"].as_array().unwrap();
    let counted: u64 = days.iter().map(|d| d["count"].as_u64().unwrap()).sum();
    assert_eq!(counted, 450);
    assert_eq!(json["from"], "2026-11-01T00:00:00Z");
    // 頁は終わりまで（200 件ずつで 3 頁）。
    assert_eq!(fake.count("/api/run-timelines"), 3);
    // 8 日まで（同じ行の上限 300）なら、今のまま行の上限で切る。
    let short = ok_json(&router, &format!("/api/trends?{DAY}")).await;
    assert_eq!(short["truncated"], true);
}

#[tokio::test]
async fn _8_日を越える_trends_の控えは_offset_ごとに分け_長く持つ() {
    let fake = Fake::start(rows(20)).await;
    let router = app(&fake.url, |c| {
        c.cache_ttl = Duration::from_millis(50);
        c.long_trends_ttl = Duration::from_millis(400);
    });
    let long = "from=2026-11-01T00:00:00Z&to=2026-12-02T00:00:00Z";
    let jst = ok_json(&router, &format!("/api/trends?{long}&offset=540")).await;
    assert_eq!(fake.count("/api/run-timelines"), 1);
    // 時差が違えば、日の境が違うので、別に読む。
    let west = ok_json(&router, &format!("/api/trends?{long}&offset=-60")).await;
    assert_eq!(fake.count("/api/run-timelines"), 2);
    assert_ne!(jst["days"][0]["day"], west["days"][0]["day"]);
    // 行の控え（50 ms）より長く、長い推移の控え（400 ms）の内なら、読み直さない。
    tokio::time::sleep(Duration::from_millis(100)).await;
    ok_json(&router, &format!("/api/trends?{long}&offset=540")).await;
    assert_eq!(fake.count("/api/run-timelines"), 2);
    tokio::time::sleep(Duration::from_millis(400)).await;
    ok_json(&router, &format!("/api/trends?{long}&offset=540")).await;
    assert_eq!(fake.count("/api/run-timelines"), 3);
}

#[tokio::test]
async fn 控えの長さの内は_1_度だけ聞き_過ぎたら聞き直す() {
    let fake = Fake::start(rows(3)).await;
    let router = app(&fake.url, |c| c.cache_ttl = Duration::from_millis(300));
    ok_json(&router, "/api/repos").await;
    ok_json(&router, "/api/repos").await;
    assert_eq!(fake.count("/api/repos"), 1);
    assert_eq!(fake.count("/api/collector"), 1);
    // timelines と trends は、同じ期間なら同じ控えを使う。
    ok_json(&router, &format!("/api/timelines?{DAY}")).await;
    ok_json(&router, &format!("/api/trends?{DAY}&offset=540")).await;
    assert_eq!(fake.count("/api/run-timelines"), 1);
    // 期間が違えば、別の鍵。
    ok_json(
        &router,
        "/api/timelines?from=2026-12-01T00:00:00Z&to=2026-12-03T00:00:00Z",
    )
    .await;
    assert_eq!(fake.count("/api/run-timelines"), 2);
    tokio::time::sleep(Duration::from_millis(400)).await;
    ok_json(&router, "/api/repos").await;
    assert_eq!(fake.count("/api/repos"), 2);
}

#[tokio::test]
async fn 同時の同じ問いは_actions_stopwatch_に_1_度だけ聞く() {
    let fake = Fake::start(rows(3)).await;
    fake.delay(Duration::from_millis(100));
    let router = app(&fake.url, |_| {});
    let tasks: Vec<_> = (0..6)
        .map(|_| {
            let router = router.clone();
            tokio::spawn(async move { send(&router, get(&format!("/api/timelines?{DAY}"))).await })
        })
        .collect();
    for task in tasks {
        let (status, _, body) = task.await.unwrap();
        assert_eq!(status, StatusCode::OK, "{body}");
    }
    assert_eq!(fake.count("/api/run-timelines"), 1);
}

#[tokio::test]
async fn actions_stopwatch_に届かなければ_503() {
    let router = app(&nowhere().await, |_| {});
    for path in [
        "/api/repos".to_owned(),
        format!("/api/timelines?{DAY}"),
        format!("/api/trends?{DAY}"),
        "/api/runs/42".to_owned(),
    ] {
        let (status, headers, body) = send(&router, get(&path)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{path}: {body}");
        let (message, code) = refused(&headers, &body, "Unavailable");
        assert_eq!(code, "errors.upstream.unreachable", "{path}");
        assert_eq!(
            message,
            "actions-stopwatch に届かない。actions-stopwatch が動いているかを見る"
        );
    }
}

#[tokio::test]
async fn actions_stopwatch_が_500_を返せば_502_で_控えない() {
    let fake = Fake::start(rows(3)).await;
    fake.fail(true);
    let router = app(&fake.url, |_| {});
    for path in [
        "/api/repos".to_owned(),
        format!("/api/timelines?{DAY}"),
        "/api/runs/42".to_owned(),
    ] {
        let (status, headers, body) = send(&router, get(&path)).await;
        assert_eq!(status, StatusCode::BAD_GATEWAY, "{path}: {body}");
        let (message, code) = refused(&headers, &body, "BadGateway");
        assert_eq!(code, "errors.upstream.status", "{path}");
        assert_eq!(
            message,
            "actions-stopwatch が誤りを返した（500）。少し待ってから送り直す"
        );
        let json: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["values"]["n"], 500);
    }
    // 誤りは控えないので、直ればすぐ読める。
    fake.fail(false);
    ok_json(&router, "/api/repos").await;
}

#[tokio::test]
async fn 遅い_actions_stopwatch_は_1_回の問いの長さで切って_503() {
    let fake = Fake::start(rows(3)).await;
    fake.delay(Duration::from_millis(500));
    let router = app(&fake.url, |c| {
        c.upstream_timeout = Duration::from_millis(100)
    });
    let (status, headers, body) = send(&router, get("/api/repos")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    assert_eq!(
        refused(&headers, &body, "Unavailable").1,
        "errors.upstream.unreachable"
    );
}

#[tokio::test]
async fn run_の中身は試みと_job_と_step() {
    let fake = Fake::start(Vec::new()).await;
    let router = app(&fake.url, |_| {});
    let json = ok_json(&router, "/api/runs/42").await;
    assert_eq!(json["id"], 42);
    let attempts = json["attempts"].as_array().unwrap();
    assert_eq!(attempts.len(), 2);
    let first = &attempts[0];
    assert_eq!(first["attempt"], 1);
    assert_eq!(first["conclusion"], "failure");
    assert_eq!(
        first["url"],
        "https://github.com/example/alpha/actions/runs/42"
    );
    assert_eq!(first["durationSeconds"], 300);
    assert_eq!(first["waitSeconds"], 20);
    assert_eq!(
        first["jobs"][0],
        serde_json::json!({
            "id": 501, "name": "compile", "status": "completed", "conclusion": "failure",
            "carriedOver": false, "runner": "runner-1",
            "queuedAt": "2026-12-01T09:00:00Z", "startedAt": "2026-12-01T09:00:20Z",
            "finishedAt": "2026-12-01T09:05:00Z", "waitSeconds": 20,
            "steps": [
                { "number": 1, "name": "Set up job", "status": "completed", "conclusion": "success",
                  "startedAt": "2026-12-01T09:00:20Z", "finishedAt": "2026-12-01T09:00:25Z" },
                { "number": 2, "name": "Build", "status": "completed", "conclusion": "failure",
                  "startedAt": "2026-12-01T09:00:25Z", "finishedAt": "2026-12-01T09:05:00Z" },
                { "number": 3, "name": "Upload", "status": "completed", "conclusion": "skipped",
                  "startedAt": null, "finishedAt": null },
            ],
        })
    );
    // 走っている試み: 終わりも run の秒も無く、待っている job の待ちの秒も無い。
    let second = &attempts[1];
    assert_eq!(second["finishedAt"], Value::Null);
    assert_eq!(second["startedAt"], Value::Null);
    assert_eq!(second["durationSeconds"], Value::Null);
    assert_eq!(second["waitSeconds"], Value::Null);
    assert_eq!(second["jobs"][0]["queuedAt"], "2026-12-01T09:10:00Z");
    assert_eq!(second["jobs"][0]["waitSeconds"], Value::Null);
    assert_eq!(second["jobs"][0]["conclusion"], Value::Null);
}

#[tokio::test]
async fn 無い_run_は_404_形の違う_id_は_400() {
    let fake = Fake::start(Vec::new()).await;
    let router = app(&fake.url, |_| {});
    let (status, headers, body) = send(&router, get("/api/runs/7")).await;
    assert_eq!(status, StatusCode::NOT_FOUND, "{body}");
    let (message, code) = refused(&headers, &body, "NotFound");
    assert_eq!(code, "errors.notFound.run");
    assert_eq!(message, "その id の run は actions-stopwatch に無い");
    for id in ["0", "-1", "abc", "+42", "042", "99999999999999999999"] {
        let (status, headers, body) = send(&router, get(&format!("/api/runs/{id}"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{id}: {body}");
        assert_eq!(
            refused(&headers, &body, "ValidationException").1,
            "errors.query.runId"
        );
    }
    // 形の違う id は、actions-stopwatch に聞かない。
    assert_eq!(fake.calls().len(), 1);
}

#[tokio::test]
async fn trends_は日の境を_offset_でずらす() {
    // 行は 00:00 から 1 分ごと（rows）。UTC の 2026-12-01 00:00〜 の 20 行を、日本の時刻（+540）で見ると、みな 12-01 の 09:00〜。
    // −60 で見ると、みな 11-30 の 23:00〜。
    let fake = Fake::start(rows(20)).await;
    let router = app(&fake.url, |_| {});
    let json = ok_json(&router, &format!("/api/trends?{DAY}&offset=540")).await;
    assert_eq!(json["offsetMinutes"], 540);
    let days = json["days"].as_array().unwrap();
    assert_eq!(days.len(), 2);
    assert_eq!(
        days[0],
        serde_json::json!({
            "repo": "example/alpha", "workflow": ".github/workflows/build.yml", "day": "2026-12-01",
            "count": 10, "medianDurationSeconds": 60, "p90DurationSeconds": 60,
            "waitCount": 10, "medianWaitSeconds": 10, "p90WaitSeconds": 10, "failures": 0,
        })
    );
    assert_eq!(days[1]["repo"], "example/beta");
    let summaries = json["summaries"].as_array().unwrap();
    assert_eq!(summaries.len(), 2);
    // 日が 1 つだけなので、変わりは無い。
    assert_eq!(summaries[0]["durationChangePercent"], Value::Null);
    let west = ok_json(&router, &format!("/api/trends?{DAY}&offset=-60")).await;
    assert_eq!(west["days"][0]["day"], "2026-11-30");
    // 書かなければ 0（UTC）。
    let utc = ok_json(&router, &format!("/api/trends?{DAY}")).await;
    assert_eq!(utc["offsetMinutes"], 0);
    assert_eq!(utc["days"][0]["day"], "2026-12-01");
    // −2147483648 は、abs で桁があふれる値（範囲で見るので断る）。
    for offset in ["841", "-841", "abc", "1.5", "+540", "-2147483648"] {
        let (status, headers, body) =
            send(&router, get(&format!("/api/trends?{DAY}&offset={offset}"))).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{offset}: {body}");
        let (message, code) = refused(&headers, &body, "ValidationException");
        assert_eq!(code, "errors.query.offset");
        assert_eq!(
            message,
            "offset は UTC から東への分の整数で、840 分まで（西は − を付ける）"
        );
    }
}

#[tokio::test]
async fn job_をまだ聞いていない試みは待ちの秒を出さず_移りの待ちに数えない() {
    let mut rows = rows(2);
    for row in &mut rows {
        row["jobsKnown"] = Value::Bool(false);
        row["waiting"] = serde_json::json!([]);
        row["running"] = serde_json::json!([]);
    }
    let fake = Fake::start(rows).await;
    let router = app(&fake.url, |_| {});
    let json = ok_json(&router, &format!("/api/timelines?{DAY}")).await;
    let run = &json["runs"][0];
    assert_eq!(run["jobsKnown"], false);
    assert_eq!(run["waitSeconds"], Value::Null);
    assert_eq!(run["durationSeconds"], 60);
    let trends = ok_json(&router, &format!("/api/trends?{DAY}")).await;
    let day = &trends["days"][0];
    assert_eq!(day["count"], 1);
    assert_eq!(day["waitCount"], 0);
    assert_eq!(day["medianWaitSeconds"], Value::Null);
    assert_eq!(day["p90WaitSeconds"], Value::Null);
    assert_eq!(
        trends["summaries"][0]["latestMedianWaitSeconds"],
        Value::Null
    );
}

#[tokio::test]
async fn 頁を読むパスは長い時間切れ_ほかの_api_は短い時間切れ() {
    let fake = Fake::start(rows(3)).await;
    fake.delay(Duration::from_millis(300));
    let router = app(&fake.url, |c| {
        c.timeout = Duration::from_millis(50);
        c.api_timeout = Duration::from_millis(100);
        c.paging_timeout = Duration::from_secs(5);
    });
    ok_json(&router, &format!("/api/timelines?{DAY}")).await;
    let (status, headers, body) = send(&router, get("/api/runs/42")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
    let (message, code) = refused(&headers, &body, "Unavailable");
    assert_eq!(code, "errors.tooSlow.ms");
    assert_eq!(
        message,
        "時間がかかりすぎた（100 ms）。少し待ってから送り直す"
    );
}
