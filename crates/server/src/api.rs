//! 画面が読むパス（答えの形は `stopwatch-view-core` の [`stopwatch_view_core::api`]）:
//!
//! | パス | 中身 | 読む actions-stopwatch の操作 |
//! |---|---|---|
//! | `GET /api/repos` | repo の一覧と、収集の今 | `ListRepos`・`GetCollectorState` |
//! | `GET /api/timelines?from=&to=&repo=` | 期間に重なる run の試み | `ListRunTimelines`（[`PAGE_SIZE`] ずつ、頁を終わりまで） |
//! | `GET /api/runs/{id}` | run 1 つの試みと job・step | `GetRun` |
//! | `GET /api/trends?from=&to=&repo=&offset=` | (repo, workflow, 日) ごとの速さの移り | `ListRunTimelines`（8 日までは `/api/timelines` と同じ控え） |
//!
//! - 期間は `from` 以後、`to` より前（RFC 3339 の時刻）。長さは [`MAX_WINDOW_DAYS`] 日まで（`/api/trends` は
//!   [`MAX_TREND_DAYS`] 日まで。長ければ 400）。
//! - 行は [`crate::Config::max_rows`] まで（超えれば、そこで切って `truncated: true`）。ただし 8 日を越える `/api/trends` は、
//!   行を持たずに頁を読むたびに日ごとにまとめるので、行の上限で切らない（[`MAX_TREND_PAGES`] 頁目を読んでも続きがあれば切る）。
//! - 答えは控える（`cache.rs`）。8 日を越える `/api/trends` は、まとめた答えを、期間・repo・`offset` ごとに
//!   [`crate::Config::long_trends_ttl`] の間控える。
//! - 誤り: 問いの形が違えば 400、名指した run・repo が無ければ 404、actions-stopwatch が誤りを返した・答えを読めなければ 502、
//!   actions-stopwatch に届かない・混んでいれば 503。形は、アクセス制御の層の断る答え（`errors.rs`）と同じ。
use std::collections::HashMap;
use std::sync::Arc;

use axum::Router;
use axum::extract::{Path, Query, State};
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use serde::Serialize;
use stopwatch_view_core::api::{
    AttemptDetail, Collector, JobRow, RepoItem, ReposAnswer, RunAnswer, RunRow, Span, StepRow,
    TimelinesAnswer, TrendsAnswer, total_seconds,
};
use stopwatch_view_core::trends::{MAX_OFFSET_MINUTES, MAX_TREND_DAYS, TrendsBuilder, trends};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::cache::Cache;
use crate::errors::{Text, reply};
use crate::upstream::{Failure, Stopwatch, utc};

/// 試みの欄（定義の `AttemptFields` と `SpanFields`）を持つ物（`RunTimeline`・`RunDetail`）から、行を作る。
/// 2 つの型は欄の名が同じで、共の trait を持たないので、macro で書く。`?` で [`Failure`] を返す fn の中で使う。
macro_rules! run_row {
    ($t:expr) => {{
        let t = $t;
        let waiting = spans(t.waiting())?;
        let running = spans(t.running())?;
        let queued_at = utc(t.started_at())?;
        let finished_at = t.ended_at().map(utc).transpose()?;
        RunRow {
            id: t.run_id(),
            attempt: count(t.attempt())?,
            repo: t.repo().to_owned(),
            workflow: t.workflow().to_owned(),
            run_number: t.run_number(),
            title: t.commit_title().map(str::to_owned),
            branch: t.branch().map(str::to_owned),
            event: t.event().to_owned(),
            status: t.status().to_owned(),
            conclusion: t.conclusion().map(str::to_owned),
            hit_time_limit: t.hit_time_limit(),
            queued_at,
            started_at: running.first().map(|s| s.start),
            finished_at,
            seen_at: utc(t.seen_at())?,
            jobs_known: t.jobs_known(),
            // job をまだ聞いていない間の区間は、空か前に聞いた時の物なので、待ちの秒を出さない（0 と読ませない）。
            wait_seconds: if t.jobs_known() {
                total_seconds(&waiting)
            } else {
                None
            },
            duration_seconds: finished_at.map(|f| (f - queued_at).whole_seconds()),
            waiting,
            running,
            url: t.url().to_owned(),
        }
    }};
}

/// `ListRunTimelines` の 1 頁の数。
pub const PAGE_SIZE: i32 = 200;

/// 期間の長さの上限（日）。
pub const MAX_WINDOW_DAYS: i64 = 8;

/// 行の上限の既定。
pub const MAX_ROWS: usize = 20_000;

/// 8 日を越える `/api/trends` が読む頁の数の上限（[`PAGE_SIZE`] ずつで 20 万行。壊れた呼ぶ先でも止まるように）。
pub const MAX_TREND_PAGES: usize = 1000;

/// パスが共に使う物。
pub(crate) struct Api {
    stopwatch: Stopwatch,
    max_rows: usize,
    repos: Cache<ReposAnswer>,
    timelines: Cache<TimelinesAnswer>,
    runs: Cache<RunAnswer>,
    /// 8 日を越える `/api/trends` のまとめた答え。
    trends: Cache<TrendsAnswer>,
}

/// 画面が読むパス。
pub(crate) fn routes(config: &crate::Config) -> Router {
    let ttl = config.cache_ttl;
    let api = Arc::new(Api {
        stopwatch: Stopwatch::new(&config.upstream, config.upstream_timeout),
        max_rows: config.max_rows,
        repos: Cache::new(ttl),
        timelines: Cache::new(ttl),
        runs: Cache::new(ttl),
        trends: Cache::new(config.long_trends_ttl),
    });
    Router::new()
        .route("/api/repos", get(repos))
        .route("/api/timelines", get(timelines))
        .route("/api/runs/{id}", get(run))
        .route("/api/trends", get(trends_path))
        .with_state(api)
}

type Params = Query<HashMap<String, String>>;

/// `GET /api/repos`。
async fn repos(State(api): State<Arc<Api>>) -> Response {
    let answer = api
        .repos
        .get(String::new(), || async {
            let (repos, collector) =
                tokio::try_join!(api.stopwatch.repos(), api.stopwatch.collector())?;
            repos_answer(&repos, &collector)
        })
        .await;
    answer.map_or_else(|f| upstream_failed(f, None), |a| json(&*a))
}

/// `GET /api/timelines`。
async fn timelines(State(api): State<Arc<Api>>, Query(params): Params) -> Response {
    let window = match Window::read(&params, MAX_WINDOW_DAYS) {
        Ok(window) => window,
        Err(text) => return bad(text),
    };
    match api.read_timelines(&window).await {
        Ok(answer) => json(&*answer),
        Err(f) => upstream_failed(f, Some("errors.notFound.repo")),
    }
}

/// `GET /api/runs/{id}`。
/// id は 1 以上の数の字だけを受ける（`+1`・`01` などは、数にして字に戻すと同じにならないので断る）。
async fn run(State(api): State<Arc<Api>>, Path(text): Path<String>) -> Response {
    let Some(id) = text
        .parse::<i64>()
        .ok()
        .filter(|id| *id >= 1 && id.to_string() == text)
    else {
        return bad(Text::new("errors.query.runId"));
    };
    let answer = api
        .runs
        .get(id.to_string(), || async {
            let output = api.stopwatch.run(id).await?;
            let attempts = output
                .attempts()
                .iter()
                .map(attempt_detail)
                .collect::<Result<_, _>>()?;
            Ok(RunAnswer { id, attempts })
        })
        .await;
    answer.map_or_else(
        |f| upstream_failed(f, Some("errors.notFound.run")),
        |a| json(&*a),
    )
}

/// `GET /api/trends`。
async fn trends_path(State(api): State<Arc<Api>>, Query(params): Params) -> Response {
    let window = match Window::read(&params, MAX_TREND_DAYS) {
        Ok(window) => window,
        Err(text) => return bad(text),
    };
    let offset = match params.get("offset").map(String::as_str) {
        None | Some("") => 0,
        Some(text) => match text.parse::<i32>() {
            // abs は i32::MIN で桁があふれるので、範囲で見る。
            Ok(n)
                if (-MAX_OFFSET_MINUTES..=MAX_OFFSET_MINUTES).contains(&n)
                    && n.to_string() == text =>
            {
                n
            }
            _ => {
                return bad(Text::new("errors.query.offset").with_n(MAX_OFFSET_MINUTES as u64));
            }
        },
    };
    if window.to - window.from > time::Duration::days(MAX_WINDOW_DAYS) {
        return api.read_long_trends(&window, offset).await.map_or_else(
            |f| upstream_failed(f, Some("errors.notFound.repo")),
            |a| json(&*a),
        );
    }
    match api.read_timelines(&window).await {
        Ok(rows) => {
            let (days, summaries) = trends(&rows.runs, window.from, window.to, offset);
            json(&TrendsAnswer {
                from: window.from,
                to: window.to,
                offset_minutes: offset,
                days,
                summaries,
                truncated: rows.truncated,
            })
        }
        Err(f) => upstream_failed(f, Some("errors.notFound.repo")),
    }
}

/// 期間と repo の絞り。
struct Window {
    from: OffsetDateTime,
    to: OffsetDateTime,
    repo: Option<String>,
}

impl Window {
    /// 問いの `from`・`to`・`repo` を読む（長さは `max_days` 日まで）。形が違えば、断る訳。
    fn read(params: &HashMap<String, String>, max_days: i64) -> Result<Self, Text> {
        let at = |name: &str| {
            params
                .get(name)
                .and_then(|text| OffsetDateTime::parse(text, &Rfc3339).ok())
                // UTC に移した先が時刻の範囲を出る字（9999-12-31T23:30:00-01:00 など）は、読めない時刻として断る
                // （to_offset は panic する。release は panic で process ごと止まる）。
                .and_then(|at| at.checked_to_offset(time::UtcOffset::UTC))
        };
        let (Some(from), Some(to)) = (at("from"), at("to")) else {
            return Err(Text::new("errors.query.time"));
        };
        if from >= to {
            return Err(Text::new("errors.query.order"));
        }
        if to - from > time::Duration::days(max_days) {
            return Err(Text::new("errors.query.window").with_n(max_days as u64));
        }
        let repo = match params.get("repo").map(String::as_str) {
            None | Some("") => None,
            Some(repo) if repo_name(repo) => Some(repo.to_owned()),
            Some(_) => return Err(Text::new("errors.query.repo")),
        };
        Ok(Self { from, to, repo })
    }

    /// 控えの鍵（時刻は Unix の ns、repo が無ければ空の字）。
    fn key(&self) -> String {
        format!(
            "{}:{}:{}",
            self.from.unix_timestamp_nanos(),
            self.to.unix_timestamp_nanos(),
            self.repo.as_deref().unwrap_or("")
        )
    }
}

/// repo の名の形（actions-stopwatch の定義の `RepoName`: `<owner>/<name>`）か。
fn repo_name(text: &str) -> bool {
    let Some((owner, name)) = text.split_once('/') else {
        return false;
    };
    let owner_ok = (1..=39).contains(&owner.len())
        && owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'));
    let name_ok = (1..=100).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    owner_ok && name_ok
}

impl Api {
    /// 8 日を越える期間の移り: 頁を終わりまで読み、行を持たずに、頁ごとに (repo, workflow, 日) へまとめる（控えを使う。鍵は
    /// 期間・repo・`offset`）。[`MAX_TREND_PAGES`] 頁目を読んでも続きがあれば、そこで切る（`truncated: true`）。
    async fn read_long_trends(
        &self,
        window: &Window,
        offset: i32,
    ) -> Result<Arc<TrendsAnswer>, Failure> {
        self.trends
            .get(format!("{}:{offset}", window.key()), || async {
                let mut builder = TrendsBuilder::new(window.from, window.to, offset);
                let mut next = None;
                let mut truncated = false;
                for page_number in 1.. {
                    let page = self
                        .stopwatch
                        .timelines_page(
                            window.from,
                            window.to,
                            window.repo.as_deref(),
                            PAGE_SIZE,
                            next.take(),
                        )
                        .await?;
                    for timeline in page.timelines() {
                        builder.add(&run_row!(timeline));
                    }
                    next = page.next_token().map(str::to_owned);
                    if next.is_none() {
                        break;
                    }
                    if page_number >= MAX_TREND_PAGES {
                        tracing::warn!(
                            upstream = "actions-stopwatch",
                            pages = page_number,
                            "移りの頁が上限に届いたので、そこで切った"
                        );
                        truncated = true;
                        break;
                    }
                }
                let (days, summaries) = builder.finish();
                Ok(TrendsAnswer {
                    from: window.from,
                    to: window.to,
                    offset_minutes: offset,
                    days,
                    summaries,
                    truncated,
                })
            })
            .await
    }

    /// 期間に重なる試みを、頁を終わりまで読んで並べる（控えを使う）。行の上限を超えれば、そこで切る。
    async fn read_timelines(&self, window: &Window) -> Result<Arc<TimelinesAnswer>, Failure> {
        self.timelines
            .get(window.key(), || async {
                let mut runs = Vec::new();
                let mut next = None;
                let mut truncated = false;
                // 頁の印が終わらない答え（壊れた呼ぶ先）でも止まるよう、読む頁の数にも上限を置く。
                let max_pages = self.max_rows / PAGE_SIZE as usize + 2;
                for page_number in 1.. {
                    let page = self
                        .stopwatch
                        .timelines_page(
                            window.from,
                            window.to,
                            window.repo.as_deref(),
                            PAGE_SIZE,
                            next.take(),
                        )
                        .await?;
                    for timeline in page.timelines() {
                        runs.push(run_row!(timeline));
                    }
                    next = page.next_token().map(str::to_owned);
                    if runs.len() > self.max_rows || (runs.len() == self.max_rows && next.is_some())
                    {
                        runs.truncate(self.max_rows);
                        truncated = true;
                        break;
                    }
                    if next.is_none() {
                        break;
                    }
                    if page_number >= max_pages {
                        tracing::warn!(
                            upstream = "actions-stopwatch",
                            pages = page_number,
                            "頁が終わらないので、そこで切った"
                        );
                        truncated = true;
                        break;
                    }
                }
                Ok(TimelinesAnswer {
                    from: window.from,
                    to: window.to,
                    runs,
                    truncated,
                })
            })
            .await
    }
}

/// 区間の並び。
fn spans(list: &[actions_stopwatch_client::types::Span]) -> Result<Vec<Span>, Failure> {
    list.iter().map(span).collect()
}

fn span(s: &actions_stopwatch_client::types::Span) -> Result<Span, Failure> {
    Ok(Span {
        start: utc(s.start())?,
        end: s.end().map(utc).transpose()?,
    })
}

/// 数を、答えの形の数にする。範囲の外は、読めない答え。
fn count<T, U: TryFrom<T>>(n: T) -> Result<U, Failure> {
    U::try_from(n).map_err(|_| Failure::Unreadable)
}

/// `GetRun` の試み 1 つ。
fn attempt_detail(
    detail: &actions_stopwatch_client::types::RunDetail,
) -> Result<AttemptDetail, Failure> {
    let jobs = detail
        .jobs()
        .iter()
        .map(job_row)
        .collect::<Result<_, _>>()?;
    Ok(AttemptDetail {
        run: run_row!(detail),
        jobs,
    })
}

fn job_row(job: &actions_stopwatch_client::types::Job) -> Result<JobRow, Failure> {
    let waiting = job.waiting().map(span).transpose()?;
    let running = job.running().map(span).transpose()?;
    let steps = job
        .steps()
        .iter()
        .map(|step| {
            let running = step.running().map(span).transpose()?;
            Ok(StepRow {
                number: count(step.number())?,
                name: step.name().to_owned(),
                status: step.status().to_owned(),
                conclusion: step.conclusion().map(str::to_owned),
                started_at: running.as_ref().map(|s| s.start),
                finished_at: running.and_then(|s| s.end),
            })
        })
        .collect::<Result<_, Failure>>()?;
    Ok(JobRow {
        id: job.id(),
        name: job.name().to_owned(),
        status: job.status().to_owned(),
        conclusion: job.conclusion().map(str::to_owned),
        carried_over: job.carried_over(),
        runner: job.runner().map(str::to_owned),
        queued_at: waiting.as_ref().map(|s| s.start),
        started_at: running.as_ref().map(|s| s.start),
        finished_at: running.and_then(|s| s.end),
        wait_seconds: waiting.as_ref().and_then(Span::seconds),
        steps,
    })
}

/// `ListRepos` と `GetCollectorState` の答えを合わせる。
fn repos_answer(
    repos: &actions_stopwatch_client::operation::list_repos::ListReposOutput,
    state: &actions_stopwatch_client::operation::get_collector_state::GetCollectorStateOutput,
) -> Result<ReposAnswer, Failure> {
    let optional = |at: Option<&aws_smithy_types::DateTime>| at.map(utc).transpose();
    let items = repos
        .repos()
        .iter()
        .map(|repo| {
            let listing = state.repos().iter().find(|l| l.name() == repo.name());
            Ok(RepoItem {
                name: repo.name().to_owned(),
                owner: repo
                    .name()
                    .split_once('/')
                    .map_or(repo.name(), |(owner, _)| owner)
                    .to_owned(),
                recorded_since: optional(repo.recorded_since())?,
                collected: listing.is_some(),
                listed_at: optional(listing.and_then(|l| l.listed_at()))?,
                next_at: optional(listing.and_then(|l| l.next_at()))?,
                failures: listing
                    .map(|l| count(l.failures()))
                    .transpose()?
                    .unwrap_or(0),
                error: listing.and_then(|l| l.error()).map(str::to_owned),
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let all_listed = state.repos().iter().all(|l| l.failures() == 0);
    Ok(ReposAnswer {
        repos: items,
        collector: Collector {
            state: state.state().to_owned(),
            ok: state.state() == "running" && all_listed,
            since: optional(state.since())?,
            reason: state.reason().map(str::to_owned),
            heartbeat_at: optional(state.heartbeat_at())?,
            resumes_at: optional(state.resumes_at())?,
        },
    })
}

/// JSON の答え。
fn json<T: Serialize>(value: &T) -> Response {
    match serde_json::to_string(value) {
        Ok(body) => ([(header::CONTENT_TYPE, "application/json")], body).into_response(),
        Err(e) => {
            tracing::error!(error = %e, "答えを JSON にできない");
            StatusCode::INTERNAL_SERVER_ERROR.into_response()
        }
    }
}

/// 問いの形が違う（400）。
fn bad(text: Text) -> Response {
    reply(StatusCode::BAD_REQUEST, "ValidationException", &text)
}

/// actions-stopwatch に聞けなかった時の答え。`not_found` は、404 を返された時の字の鍵（無ければ、ほかの誤りと同じ 502）。
fn upstream_failed(failure: Failure, not_found: Option<&'static str>) -> Response {
    match (failure, not_found) {
        (Failure::NotFound, Some(key)) => reply(StatusCode::NOT_FOUND, "NotFound", &Text::new(key)),
        (Failure::NotFound, None) => upstream_failed(Failure::Status(404), None),
        (Failure::Unreachable, _) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "Unavailable",
            &Text::new("errors.upstream.unreachable"),
        ),
        (Failure::Busy, _) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "Unavailable",
            &Text::new("errors.upstream.busy"),
        ),
        (Failure::Status(code), _) => reply(
            StatusCode::BAD_GATEWAY,
            "BadGateway",
            &Text::new("errors.upstream.status").with_n(u64::from(code)),
        ),
        (Failure::Unreadable, _) => reply(
            StatusCode::BAD_GATEWAY,
            "BadGateway",
            &Text::new("errors.upstream.unreadable"),
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repo_の名の形() {
        for ok in ["example/alpha", "a-b_c/x.y-z_1", "a/b"] {
            assert!(repo_name(ok), "{ok}");
        }
        let long_owner = format!("{}/x", "a".repeat(40));
        for ng in [
            "",
            "alpha",
            "/alpha",
            "example/",
            "example/alpha/x",
            "exa mple/alpha",
            "example/al%pha",
            long_owner.as_str(),
        ] {
            assert!(!repo_name(ng), "{ng}");
        }
    }
}
