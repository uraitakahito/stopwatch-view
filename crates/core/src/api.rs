//! server が画面に返す答えの形（`GET /api/repos`・`/api/timelines`・`/api/runs/{id}`・`/api/trends`）。
//!
//! - JSON の欄の名は camelCase。
//! - 時刻は RFC 3339 の字（UTC。`2026-12-01T00:00:00Z`）。無い時は `null`。
//! - 長さは、整数の秒（欄の名の終わりが `Seconds`）。GitHub の時刻は秒までなので、秒より細かくしない。
//! - 字の欄（`status`・`conclusion` など）は、actions-stopwatch の答えの字をそのまま渡す（GitHub の語。知らない語は `unknown`）。
//!
//! server が JSON にし、画面が同じ型で読む。
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;

/// 区間。`end` が無ければ、まだ続いている。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    #[serde(with = "time::serde::rfc3339")]
    pub start: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339::option")]
    pub end: Option<OffsetDateTime>,
}

impl Span {
    /// 長さの秒。続いている区間は無い。
    pub fn seconds(&self) -> Option<i64> {
        self.end.map(|end| (end - self.start).whole_seconds())
    }
}

/// 区間の長さの和の秒。続いている区間が 1 つでもあれば無い。
pub fn total_seconds(spans: &[Span]) -> Option<i64> {
    spans.iter().map(Span::seconds).sum()
}

// ---- GET /api/repos ----

/// `GET /api/repos` の答え。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReposAnswer {
    /// 記録のある repo を、名の順に。
    pub repos: Vec<RepoItem>,
    pub collector: Collector,
}

/// repo 1 つ。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RepoItem {
    /// `<owner>/<name>`。
    pub name: String,
    /// `/` の前。
    pub owner: String,
    /// 残す run の始まりの境（上流が repo を足した時を置き、初めの一覧が済むとその 1 日前に戻す）。測っていない repo（記録が
    /// 残っているだけ）では無い。
    #[serde(with = "time::serde::rfc3339::option")]
    pub recorded_since: Option<OffsetDateTime>,
    /// 測っている repo か（収集の一覧に在るか）。
    pub collected: bool,
    /// 最後に取り終わった run の一覧の、聞き始めの時刻。
    #[serde(with = "time::serde::rfc3339::option")]
    pub listed_at: Option<OffsetDateTime>,
    /// 次に聞く時刻。
    #[serde(with = "time::serde::rfc3339::option")]
    pub next_at: Option<OffsetDateTime>,
    /// 続けて取れなかった数（測っていない repo では 0）。
    pub failures: u32,
    /// 取れなかった訳（actions-stopwatch の字）。
    pub error: Option<String>,
}

/// 収集（actions-stopwatch が GitHub に聞き続ける所）の今。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Collector {
    /// `running`・`waiting`・`stopped`（actions-stopwatch の字）。
    pub state: String,
    /// `state` が `running` で、取れなかった repo が 1 つも無いか。
    pub ok: bool,
    /// この状態になった時刻。
    #[serde(with = "time::serde::rfc3339::option")]
    pub since: Option<OffsetDateTime>,
    /// 待っている・止まっている訳（actions-stopwatch の字。`call_limit`・`signal` など）。
    pub reason: Option<String>,
    /// 収集が最後に動いていた時刻。
    #[serde(with = "time::serde::rfc3339::option")]
    pub heartbeat_at: Option<OffsetDateTime>,
    /// また聞く時刻（待っている時だけ）。
    #[serde(with = "time::serde::rfc3339::option")]
    pub resumes_at: Option<OffsetDateTime>,
}

// ---- GET /api/timelines ----

/// `GET /api/timelines` の答え。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TimelinesAnswer {
    #[serde(with = "time::serde::rfc3339")]
    pub from: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub to: OffsetDateTime,
    /// 期間に少しでも重なる run の試みを、始まりの順に（repo はまたぐ）。
    pub runs: Vec<RunRow>,
    /// 行の上限で切ったか（`true` なら、期間の終わりの側の行が欠けている）。
    pub truncated: bool,
}

/// run の試み 1 つ（流し直した run は、試みごとに 1 行）。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunRow {
    /// GitHub の run の id（流し直しても変わらない）。
    pub id: i64,
    /// 試みの番号（1 から）。
    pub attempt: u32,
    /// `<owner>/<name>`。
    pub repo: String,
    /// workflow の file（`.github/workflows/ci.yml`）。actions-stopwatch は workflow の名を持たない。
    pub workflow: String,
    /// workflow ごとの run の通し番号。
    pub run_number: i64,
    /// commit の文の 1 行目。
    pub title: Option<String>,
    pub branch: Option<String>,
    /// run を起こした出来事（`push` など）。
    pub event: String,
    /// GitHub の `status`。
    pub status: String,
    /// GitHub の `conclusion`。終わっていなければ無い。
    pub conclusion: Option<String>,
    /// 時間の上限（`timeout-minutes`）で切られた job が在るか。
    pub hit_time_limit: bool,
    /// 試みの始まり（キューに入った時。actions-stopwatch の `startedAt`）。
    #[serde(with = "time::serde::rfc3339")]
    pub queued_at: OffsetDateTime,
    /// どれかの job が初めて動き出した時。まだ動いていなければ無い。
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    /// 終わった時（最後の job の終わり）。走っていれば無い。
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    /// GitHub から最後に受け取った時刻。走っている試みは、この時刻まで続いていたと分かっている。
    #[serde(with = "time::serde::rfc3339")]
    pub seen_at: OffsetDateTime,
    /// どれかの job が runner を待っていた区間（重なりは 1 つにまとめてある）。
    pub waiting: Vec<Span>,
    /// どれかの job が動いていた区間（重なりは 1 つにまとめてある）。
    pub running: Vec<Span>,
    /// actions-stopwatch が、この試みの job をもう聞いたか。`false` の間は、`waiting`・`running` が空か、前に聞いた時の物
    /// （collector が試みの終わりを見てから job を聞くまでの間）。
    pub jobs_known: bool,
    /// 待ちの秒（`waiting` の長さの和）。続いている区間がある時と、job をまだ聞いていない時（`jobsKnown` が `false`）は無い。
    pub wait_seconds: Option<i64>,
    /// run の秒（`queuedAt` から `finishedAt` まで）。走っていれば無い。
    pub duration_seconds: Option<i64>,
    /// GitHub の画面。
    pub url: String,
}

// ---- GET /api/runs/{id} ----

/// `GET /api/runs/{id}` の答え。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RunAnswer {
    pub id: i64,
    /// 試みをみな、番号の順に。
    pub attempts: Vec<AttemptDetail>,
}

/// 試み 1 つと、その job。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AttemptDetail {
    #[serde(flatten)]
    pub run: RunRow,
    pub jobs: Vec<JobRow>,
}

/// job 1 つ。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct JobRow {
    pub id: i64,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    /// この試みより前に終わっていて、引き継がれただけの job か。
    pub carried_over: bool,
    /// 付いた runner の名。
    pub runner: Option<String>,
    /// runner を待ち始めた時。飛ばされた job・引き継がれた job・承認待ちの job では無い。
    #[serde(with = "time::serde::rfc3339::option")]
    pub queued_at: Option<OffsetDateTime>,
    /// 動き出した時。動かなかった job では無い。
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    /// 動き終えた時。動いている・動かなかった job では無い。
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
    /// runner を待った秒。待ちの区間が無い・続いていれば無い。
    pub wait_seconds: Option<i64>,
    pub steps: Vec<StepRow>,
}

/// step 1 つ。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StepRow {
    /// job の中の番号（1 から）。
    pub number: u32,
    pub name: String,
    pub status: String,
    pub conclusion: Option<String>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub started_at: Option<OffsetDateTime>,
    #[serde(with = "time::serde::rfc3339::option")]
    pub finished_at: Option<OffsetDateTime>,
}

// ---- GET /api/trends ----

/// `GET /api/trends` の答え。計算は [`crate::trends`]。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendsAnswer {
    #[serde(with = "time::serde::rfc3339")]
    pub from: OffsetDateTime,
    #[serde(with = "time::serde::rfc3339")]
    pub to: OffsetDateTime,
    /// 日の境の、UTC から東への分（日本の時刻なら 540）。
    pub offset_minutes: i32,
    /// (repo, workflow, 日) ごとの数。repo・workflow・日の順。
    pub days: Vec<TrendDay>,
    /// (repo, workflow) ごとの、初めの日と終わりの日の比べ。repo・workflow の順。
    pub summaries: Vec<TrendSummary>,
    /// 元の行を、行の上限で切ったか（`/api/timelines` の `truncated` と同じ）。
    pub truncated: bool,
}

/// (repo, workflow, 日) 1 つ。数えるのは、その日に始まり、終わった試み。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendDay {
    pub repo: String,
    pub workflow: String,
    /// その地の日（`YYYY-MM-DD`）。
    pub day: String,
    /// 試みの数。
    pub count: u32,
    pub median_duration_seconds: i64,
    pub p90_duration_seconds: i64,
    /// 待ちの秒の分かる試みの数（job をまだ聞いていない試みは、`count` には入るが、ここと待ちの値には入らない）。
    pub wait_count: u32,
    /// 待ちの秒の中央値と 90 % の値。待ちの秒の分かる試みが無ければ無い。
    pub median_wait_seconds: Option<i64>,
    pub p90_wait_seconds: Option<i64>,
    /// 落ちた試みの数（`conclusion` が `failure`・`timed_out`・`startup_failure`）。
    pub failures: u32,
}

/// (repo, workflow) 1 つの、初めの日と終わりの日の比べ。
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TrendSummary {
    pub repo: String,
    pub workflow: String,
    /// 試みのある初めの日。
    pub first_day: String,
    /// 試みのある終わりの日。
    pub latest_day: String,
    /// 終わりの日の試みの数。
    pub latest_count: u32,
    pub latest_median_duration_seconds: i64,
    pub latest_median_wait_seconds: Option<i64>,
    /// 終わりの日の run の秒の中央値が、初めの日から何 % 変わったか（小数 1 桁）。
    /// どちらかの日の試みが 5 つより少ない・日が 1 つだけ・初めの日の値が 0 なら `null`。
    pub duration_change_percent: Option<f64>,
    /// 待ちの秒の中央値の、同じ比べ（数えるのは、待ちの秒の分かる試み（`waitCount`）の数）。
    pub wait_change_percent: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use time::macros::datetime;

    #[test]
    fn 区間の長さは秒で_続いている区間は無い() {
        let done = Span {
            start: datetime!(2026-12-01 00:00:00 UTC),
            end: Some(datetime!(2026-12-01 00:01:30 UTC)),
        };
        let open = Span {
            start: datetime!(2026-12-01 00:02:00 UTC),
            end: None,
        };
        assert_eq!(done.seconds(), Some(90));
        assert_eq!(open.seconds(), None);
        assert_eq!(total_seconds(&[done.clone(), done.clone()]), Some(180));
        assert_eq!(total_seconds(&[done, open]), None);
        assert_eq!(total_seconds(&[]), Some(0));
    }

    #[test]
    fn 時刻は_rfc_3339_の字で_欄は_camel_case() {
        let span = Span {
            start: datetime!(2026-12-01 00:00:00 UTC),
            end: None,
        };
        let json = serde_json::to_value(&span).unwrap();
        assert_eq!(
            json,
            serde_json::json!({"start": "2026-12-01T00:00:00Z", "end": null})
        );
        let back: Span = serde_json::from_value(json).unwrap();
        assert_eq!(back, span);
    }
}
