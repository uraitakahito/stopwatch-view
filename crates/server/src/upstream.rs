//! 呼ぶ先（actions-stopwatch）。その定義（Smithy）から作った client（`crates/actions-stopwatch-client/`）で読む。
//!
//! 使う操作は、読む物だけ: `GetHealth`・`ListRepos`・`ListRuns`・`GetRun`・`ListRunTimelines`・`GetCollectorState`。
//! client には書く操作（`PutRepo`・`RemoveRepo`）と、使わない読む操作（`ListCollectorEvents`）も在るが、呼ばない
//! （`tests/read_only.rs` が `src/` の字を見て、ほかの操作の呼び出しがあれば落とす）。いま呼ぶのは `ListRepos`・`GetRun`・
//! `ListRunTimelines`・`GetCollectorState` の 4 つ。
//!
//! - HTTP の client は、TLS の無い HTTP/1.1（`aws-smithy-http-client` の hyper の作りの `build_http`）。呼ぶ先は `http://` だけ。
//!   接続は使い回さない（1 度ごとにつなぐ。古い接続で落ちて送り直す、が起きない）。
//! - 1 回の問いを待つ長さ（つなぐ・送る・答えを読み終えるまでの全部）は、作る時に渡す。送り直さない。
//! - actions-stopwatch は、`Host` が 127.0.0.1・localhost でない要求を断る。だから、つなぐ先がどこでも `Host: 127.0.0.1` で送る。
//!   browser から来た header は、何も渡さない。
//! - 聞けなかった時は、訳を記録（stdout）に 1 行残す。答えには、決まった字だけを出す（聞く先の URL と中の誤りの字は出さない）。
use std::time::Duration;

use actions_stopwatch_client::Client;
use actions_stopwatch_client::config::retry::RetryConfig;
use actions_stopwatch_client::config::timeout::TimeoutConfig;
use actions_stopwatch_client::config::{BehaviorVersion, Config};
use actions_stopwatch_client::error::{DisplayErrorContext, SdkError};
use actions_stopwatch_client::operation::get_collector_state::GetCollectorStateOutput;
use actions_stopwatch_client::operation::get_run::GetRunOutput;
use actions_stopwatch_client::operation::list_repos::ListReposOutput;
use actions_stopwatch_client::operation::list_run_timelines::ListRunTimelinesOutput;
use aws_smithy_types::DateTime;
use time::OffsetDateTime;

/// 聞けなかった訳（画面への答えの状態を決める物）。中の訳は、記録に書いてある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Failure {
    /// つながらない・答えが来ない（時間切れ）。
    Unreachable,
    /// actions-stopwatch が混んでいる（503）。
    Busy,
    /// 名指した物が無い（404）。
    NotFound,
    /// 2xx でない、ほかの答え（中の状態の code）。
    Status(u16),
    /// 答えを読めない（形が定義と違う など）。
    Unreadable,
}

/// actions-stopwatch の居場所と、呼ぶ client。
#[derive(Clone, Debug)]
pub(crate) struct Stopwatch {
    client: Client,
}

/// TLS の無い HTTP/1.1 の client（接続は使い回さない）。型は smithy の runtime の物。
fn http() -> actions_stopwatch_client::config::SharedHttpClient {
    aws_smithy_http_client::Builder::new()
        .pool_max_idle_per_host(0)
        .build_http()
}

/// 要求の `Host` を 127.0.0.1 にする（actions-stopwatch は、ほかの `Host` を断る）。
fn local_host(request: &mut actions_stopwatch_client::config::http::HttpRequest) {
    request.headers_mut().insert("host", "127.0.0.1");
}

impl Stopwatch {
    /// `api` は聞く先（`http://<host>:<port>`）、`timeout` は 1 回の問いを待つ長さ。
    pub(crate) fn new(api: &str, timeout: Duration) -> Self {
        let config = Config::builder()
            .behavior_version(BehaviorVersion::latest())
            .endpoint_url(api)
            .http_client(http())
            .retry_config(RetryConfig::disabled())
            .timeout_config(TimeoutConfig::builder().operation_timeout(timeout).build())
            .build();
        Self {
            client: Client::from_conf(config),
        }
    }

    /// `ListRepos`（`GET /api/repos`）。
    pub(crate) async fn repos(&self) -> Result<ListReposOutput, Failure> {
        self.client
            .list_repos()
            .customize()
            .mutate_request(local_host)
            .send()
            .await
            .map_err(|e| failed("ListRepos", &e))
    }

    /// `GetCollectorState`（`GET /api/collector`）。
    pub(crate) async fn collector(&self) -> Result<GetCollectorStateOutput, Failure> {
        self.client
            .get_collector_state()
            .customize()
            .mutate_request(local_host)
            .send()
            .await
            .map_err(|e| failed("GetCollectorState", &e))
    }

    /// `GetRun`（`GET /api/runs/{runId}`）。
    pub(crate) async fn run(&self, id: i64) -> Result<GetRunOutput, Failure> {
        self.client
            .get_run()
            .run_id(id)
            .customize()
            .mutate_request(local_host)
            .send()
            .await
            .map_err(|e| failed("GetRun", &e))
    }

    /// `ListRunTimelines`（`GET /api/run-timelines`）の 1 頁。`next` は、前の答えの頁の印（中は読まず、そのまま返す）。
    pub(crate) async fn timelines_page(
        &self,
        from: OffsetDateTime,
        to: OffsetDateTime,
        repo: Option<&str>,
        max: i32,
        next: Option<String>,
    ) -> Result<ListRunTimelinesOutput, Failure> {
        self.client
            .list_run_timelines()
            .from(smithy_time(from))
            .to(smithy_time(to))
            .set_repo(repo.map(str::to_owned))
            .max_results(max)
            .set_next_token(next)
            .customize()
            .mutate_request(local_host)
            .send()
            .await
            .map_err(|e| failed("ListRunTimelines", &e))
    }
}

/// 聞けなかった時: 操作の名と訳を記録に 1 行残し、答えの状態を決める訳にする。
fn failed<E>(operation: &'static str, error: &SdkError<E>) -> Failure
where
    E: std::error::Error + 'static,
{
    let failure = match error {
        SdkError::DispatchFailure(_) | SdkError::TimeoutError(_) => Failure::Unreachable,
        SdkError::ServiceError(_) => match error.raw_response().map(|r| r.status().as_u16()) {
            Some(404) => Failure::NotFound,
            Some(503) => Failure::Busy,
            Some(code) => Failure::Status(code),
            None => Failure::Unreadable,
        },
        _ => Failure::Unreadable,
    };
    tracing::warn!(
        upstream = "actions-stopwatch",
        operation,
        error = %DisplayErrorContext(error),
        "呼ぶ先に聞けなかった"
    );
    failure
}

/// smithy の時刻にする。
fn smithy_time(at: OffsetDateTime) -> DateTime {
    DateTime::from_secs_and_nanos(at.unix_timestamp(), at.nanosecond())
}

/// smithy の時刻を、UTC の時刻にする。表せない時刻（年が ±9999 の外）は、読めない答え。
pub(crate) fn utc(at: &DateTime) -> Result<OffsetDateTime, Failure> {
    let nanos = i128::from(at.secs()) * 1_000_000_000 + i128::from(at.subsec_nanos());
    OffsetDateTime::from_unix_timestamp_nanos(nanos).map_err(|_| {
        tracing::warn!(
            upstream = "actions-stopwatch",
            "呼ぶ先の答えの時刻を表せない"
        );
        Failure::Unreadable
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 時刻は行って戻っても同じ() {
        let at = OffsetDateTime::from_unix_timestamp(1_797_465_600).unwrap();
        assert_eq!(utc(&smithy_time(at)).unwrap(), at);
        let fine = at + time::Duration::milliseconds(250);
        assert_eq!(utc(&smithy_time(fine)).unwrap(), fine);
    }
}
