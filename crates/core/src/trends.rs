//! 速さの移り: run の試みの行（[`RunRow`]）を、(repo, workflow, その地の日) ごとにまとめる純な計算。
//!
//! - 数えるのは、期間（`from` 以後、`to` より前）に始まり（`queuedAt`）、終わった（`finishedAt` の在る）試みだけ。
//!   走っている試みは、長さが決まらないので数えない。
//! - 日は、試みの始まりの時刻を、UTC から東へ `offset_minutes` 分ずらした地の日（日本の時刻なら 540）。
//! - run の秒は `queuedAt` から `finishedAt` まで（待ちを含む）、待ちの秒は待ちの区間の長さの和。
//! - 中央値と 90 % の値は、最も近い順位（nearest-rank）で決める: 小さい順に並べた n 個の値の、`ceil(p / 100 × n)` 番目
//!   （1 から数える）。間の値は作らない（中央値も、2 つの値の平均にしない）。だから、どの値も、どれかの試みの値そのもの。
//! - 落ちた数は、`conclusion` が `failure`・`timed_out`・`startup_failure` の試み。
//! - まとめ（[`TrendSummary`]）は、試みのある初めの日と終わりの日の、中央値の変わり（%）。どちらかの日の試みが
//!   [`MIN_RUNS_FOR_CHANGE`] より少ない・日が 1 つだけ・初めの日の値が 0 なら、変わりは無い（`null`）。
//! - job をまだ聞いていない試み（`jobsKnown` が `false`）は、試みの数と run の秒には入れ、待ちの数には入れない
//!   （待ちの秒が分からないので、0 として数えない）。待ちの変わりは、待ちの秒の分かる試みの数で上の決まりを当てる。
//!
//! 画面（移りの画面と、帯の画面の repo の行の線）が使う計算も、ここに置く:
//! - [`local_days`]: 期間の、その地の日の並び（図の横の目盛り）。[`day_bounds`]: その地の日の 00:00〜24:00。
//! - [`trend_window`]: 日数の札（[`TREND_DAYS`]）の、今に終わる期間。8 日を越える期間の終わりは 5 分の境に切る
//!   （server の長い推移の控えに当たるように）。
//!
//! 行をみな持たずに、頁を読むたびにまとめる時は [`TrendsBuilder`] を使う（[`trends`] は、その短い書き方）。
//! - [`busiest`]: (repo, workflow) を、期間の試みの数の多い順に。
//! - [`repo_days`]: repo ごとの、日の run の秒の中ほど（workflow をまとめる。[`weighted_median`]）。
//! - [`change_text`]: 変わり（%）の字（`▲ +12.3 %`・`▼ −8.0 %`・`—`）。[`nice_ceiling`]: 図の縦の上の端。
use std::collections::BTreeMap;

use time::{Date, Month, OffsetDateTime, UtcOffset};

use crate::api::{RunRow, TrendDay, TrendSummary};
use crate::timeline::{MAX_WINDOW_SECONDS, Window};

/// 変わり（%）を出すのに要る、その日の試みの数。
pub const MIN_RUNS_FOR_CHANGE: u32 = 5;

/// 日の境のずれ（UTC から東への分）の限り（UTC−14:00〜UTC+14:00）。
pub const MAX_OFFSET_MINUTES: i32 = 14 * 60;

/// 推移の日数の札（URL の `days=` の値）と、既定（`days=` が無い時）と、上限（server が受ける長さ）。
pub const TREND_DAYS: [i64; 4] = [7, 14, 30, 90];
pub const DEFAULT_TREND_DAYS: i64 = 7;
pub const MAX_TREND_DAYS: i64 = 90;

/// 8 日を越える推移の期間の終わりを切る境（秒）。
pub const LONG_TREND_STEP: i64 = 300;

/// その地の日の並びの上限（90 日の期間は、両端の欠けた日を含めて 91 日）。
pub const MAX_LOCAL_DAYS: usize = MAX_TREND_DAYS as usize + 2;

/// 今（`now`。UNIX の秒）に終わる `days` 日の推移の期間。8 日まで（帯の画面の窓の上限まで）は、今を分で切り捨てた時に終わる
/// （[`Window::latest`]。8 日の帯の行と同じ控えに当たる）。8 日を越えれば、今を [`LONG_TREND_STEP`] 秒の境に切り捨てた時に
/// 終わる。`days` は 1〜[`MAX_TREND_DAYS`] に収める。
pub fn trend_window(now: i64, days: i64) -> Window {
    let seconds = days.clamp(1, MAX_TREND_DAYS) * 86_400;
    if seconds <= MAX_WINDOW_SECONDS {
        return Window::latest(now, seconds);
    }
    let to = now.div_euclid(LONG_TREND_STEP) * LONG_TREND_STEP;
    Window {
        from: to - seconds,
        to,
    }
}

/// 最も近い順位の `p` % の値。`sorted` は小さい順。空なら無い。`p` は 1〜100。
pub fn nearest_rank(sorted: &[i64], p: u32) -> Option<i64> {
    if sorted.is_empty() || p == 0 || p > 100 {
        return None;
    }
    let n = sorted.len();
    // ceil(p × n / 100)。p ≤ 100 なので、1〜n に収まる。
    let rank = (p as usize * n).div_ceil(100);
    sorted.get(rank.max(1) - 1).copied()
}

/// 落ちた試みか（`conclusion` が `failure`・`timed_out`・`startup_failure`）。
pub fn failed(conclusion: Option<&str>) -> bool {
    matches!(
        conclusion,
        Some("failure" | "timed_out" | "startup_failure")
    )
}

/// まとめる 1 つ（repo, workflow, 日）に入る値。
#[derive(Default)]
struct Bucket {
    durations: Vec<i64>,
    waits: Vec<i64>,
    failures: u32,
}

/// 行を、(repo, workflow, 日) ごとの数と、(repo, workflow) ごとのまとめにする。
/// `offset_minutes` は [`MAX_OFFSET_MINUTES`] の内（外なら、限りに寄せる）。
pub fn trends(
    rows: &[RunRow],
    from: OffsetDateTime,
    to: OffsetDateTime,
    offset_minutes: i32,
) -> (Vec<TrendDay>, Vec<TrendSummary>) {
    let mut builder = TrendsBuilder::new(from, to, offset_minutes);
    for row in rows {
        builder.add(row);
    }
    builder.finish()
}

/// 行を 1 つずつ受けて、(repo, workflow, 日) ごとに秒だけを残す物（行そのものは持たない。[`trends`] と同じ答え）。
pub struct TrendsBuilder {
    from: OffsetDateTime,
    to: OffsetDateTime,
    offset: UtcOffset,
    // 鍵の並び（repo・workflow・日）が、答えの並び。日は `YYYY-MM-DD` の字なので、字の順が日の順。
    buckets: BTreeMap<(String, String, String), Bucket>,
}

impl TrendsBuilder {
    /// `offset_minutes` は [`MAX_OFFSET_MINUTES`] の内（外なら、限りに寄せる）。
    pub fn new(from: OffsetDateTime, to: OffsetDateTime, offset_minutes: i32) -> Self {
        let minutes = offset_minutes.clamp(-MAX_OFFSET_MINUTES, MAX_OFFSET_MINUTES);
        Self {
            from,
            to,
            offset: UtcOffset::from_whole_seconds(minutes * 60).unwrap_or(UtcOffset::UTC),
            buckets: BTreeMap::new(),
        }
    }

    /// 行を 1 つ数える（期間の外に始まった・走っている・日を決められない試みは数えない）。
    pub fn add(&mut self, row: &RunRow) {
        if row.queued_at < self.from || row.queued_at >= self.to {
            return;
        }
        let Some(duration) = row.duration_seconds else {
            return;
        };
        // 移した日が時刻の範囲を出る行（9999 年の末など）は、日を決められないので数えない。
        let Some(day) = day_of(row.queued_at, self.offset) else {
            return;
        };
        let bucket = self
            .buckets
            .entry((row.repo.clone(), row.workflow.clone(), day))
            .or_default();
        bucket.durations.push(duration);
        // job をまだ聞いていない試みの待ちは分からない（0 として数えない）。
        if let Some(wait) = row.wait_seconds {
            bucket.waits.push(wait);
        }
        if failed(row.conclusion.as_deref()) {
            bucket.failures += 1;
        }
    }

    /// (repo, workflow, 日) ごとの数と、(repo, workflow) ごとのまとめ。
    pub fn finish(self) -> (Vec<TrendDay>, Vec<TrendSummary>) {
        finish(self.buckets)
    }
}

fn finish(
    buckets: BTreeMap<(String, String, String), Bucket>,
) -> (Vec<TrendDay>, Vec<TrendSummary>) {
    let days: Vec<TrendDay> = buckets
        .into_iter()
        .map(|((repo, workflow, day), mut bucket)| {
            bucket.durations.sort_unstable();
            bucket.waits.sort_unstable();
            // 1 つの日には、少なくとも 1 つの run の秒がある（空の日は作らない）。待ちの秒は無いことがある。
            let at = |values: &[i64], p| nearest_rank(values, p).unwrap_or(0);
            TrendDay {
                repo,
                workflow,
                day,
                count: u32::try_from(bucket.durations.len()).unwrap_or(u32::MAX),
                median_duration_seconds: at(&bucket.durations, 50),
                p90_duration_seconds: at(&bucket.durations, 90),
                wait_count: u32::try_from(bucket.waits.len()).unwrap_or(u32::MAX),
                median_wait_seconds: nearest_rank(&bucket.waits, 50),
                p90_wait_seconds: nearest_rank(&bucket.waits, 90),
                failures: bucket.failures,
            }
        })
        .collect();
    let summaries = summarize(&days);
    (days, summaries)
}

/// 時刻の、その地の日（`YYYY-MM-DD`）。
/// 移した先が時刻の範囲を出れば無い。
fn day_of(at: OffsetDateTime, offset: UtcOffset) -> Option<String> {
    let date = at.checked_to_offset(offset)?.date();
    Some(format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    ))
}

/// (repo, workflow) ごとに、初めの日と終わりの日を比べる。`days` は repo・workflow・日の順。
fn summarize(days: &[TrendDay]) -> Vec<TrendSummary> {
    days.chunk_by(|a, b| a.repo == b.repo && a.workflow == b.workflow)
        .filter_map(|group| {
            let (first, latest) = (group.first()?, group.last()?);
            let comparable = group.len() > 1
                && first.count >= MIN_RUNS_FOR_CHANGE
                && latest.count >= MIN_RUNS_FOR_CHANGE;
            let change = |old: i64, new: i64| comparable.then(|| percent(old, new)).flatten();
            let waits_comparable = group.len() > 1
                && first.wait_count >= MIN_RUNS_FOR_CHANGE
                && latest.wait_count >= MIN_RUNS_FOR_CHANGE;
            Some(TrendSummary {
                repo: latest.repo.clone(),
                workflow: latest.workflow.clone(),
                first_day: first.day.clone(),
                latest_day: latest.day.clone(),
                latest_count: latest.count,
                latest_median_duration_seconds: latest.median_duration_seconds,
                latest_median_wait_seconds: latest.median_wait_seconds,
                duration_change_percent: change(
                    first.median_duration_seconds,
                    latest.median_duration_seconds,
                ),
                wait_change_percent: match (first.median_wait_seconds, latest.median_wait_seconds) {
                    (Some(old), Some(new)) if waits_comparable => percent(old, new),
                    _ => None,
                },
            })
        })
        .collect()
}

/// `old` から `new` への変わりの %（小数 1 桁に丸める）。`old` が 0 なら無い。
fn percent(old: i64, new: i64) -> Option<f64> {
    if old == 0 {
        return None;
    }
    let change = (new - old) as f64 / old as f64 * 100.0;
    Some((change * 10.0).round() / 10.0)
}

/// 期間（`from` 以後、`to` より前。UNIX の秒）の、その地の日（UTC から東へ `offset_minutes` 分）の並び: `from` の日から、
/// `to` の 1 秒前の日まで（8 日の期間は、ふつう両端の欠けた日を含めて 9 日）。多くとも [`MAX_LOCAL_DAYS`] 日。時刻が範囲を
/// 出れば、そこで止める。
pub fn local_days(from: i64, to: i64, offset_minutes: i32) -> Vec<String> {
    let minutes = offset_minutes.clamp(-MAX_OFFSET_MINUTES, MAX_OFFSET_MINUTES);
    let Ok(offset) = UtcOffset::from_whole_seconds(minutes * 60) else {
        return Vec::new();
    };
    let local = |t: i64| {
        OffsetDateTime::from_unix_timestamp(t)
            .ok()?
            .checked_to_offset(offset)
            .map(|t| t.date())
    };
    let (Some(first), Some(last)) = (local(from), local(to - 1)) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut date = first;
    while date <= last && out.len() < MAX_LOCAL_DAYS {
        out.push(date_text(date));
        let Some(next) = date.next_day() else {
            break;
        };
        date = next;
    }
    out
}

/// `YYYY-MM-DD`。
fn date_text(date: Date) -> String {
    format!(
        "{:04}-{:02}-{:02}",
        date.year(),
        u8::from(date.month()),
        date.day()
    )
}

/// その地の日（`YYYY-MM-DD`。UTC から東へ `offset_minutes` 分）の 00:00 と、次の日の 00:00（UNIX の秒）。読めなければ無い。
pub fn day_bounds(day: &str, offset_minutes: i32) -> Option<(i64, i64)> {
    let mut parts = day.splitn(3, '-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u8 = parts.next()?.parse().ok()?;
    let date: u8 = parts.next()?.parse().ok()?;
    let date = Date::from_calendar_date(year, Month::try_from(month).ok()?, date).ok()?;
    let minutes = offset_minutes.clamp(-MAX_OFFSET_MINUTES, MAX_OFFSET_MINUTES);
    let start = date.midnight().assume_utc().unix_timestamp() - i64::from(minutes) * 60;
    Some((start, start + 86_400))
}

/// (repo, workflow) のまとめの番号を、期間の試みの数（日の `count` の和）の多い順に。数が同じなら、まとめの並び（repo・workflow
/// の順）のまま。
pub fn busiest(summaries: &[TrendSummary], days: &[TrendDay]) -> Vec<usize> {
    let mut counts: BTreeMap<(&str, &str), u64> = BTreeMap::new();
    for d in days {
        *counts
            .entry((d.repo.as_str(), d.workflow.as_str()))
            .or_default() += u64::from(d.count);
    }
    let mut order: Vec<usize> = (0..summaries.len()).collect();
    order.sort_by_key(|&k| {
        let s = &summaries[k];
        std::cmp::Reverse(
            counts
                .get(&(s.repo.as_str(), s.workflow.as_str()))
                .copied()
                .unwrap_or(0),
        )
    });
    order
}

/// 重みつきの中央値: 値と重み（試みの数）を、値の小さい順に並べ、重みを足していって、和の半分（`ceil(和 / 2)`）に初めて届く値。
/// [`nearest_rank`] の 50 % を、重みの数だけ同じ値が並んでいると見て当てた物（間の値は作らない）。重みの和が 0 なら無い。
pub fn weighted_median(values: &[(i64, u32)]) -> Option<i64> {
    let mut sorted: Vec<(i64, u32)> = values.to_vec();
    sorted.sort_unstable();
    let total: u64 = sorted.iter().map(|&(_, w)| u64::from(w)).sum();
    if total == 0 {
        return None;
    }
    let rank = total.div_ceil(2);
    let mut seen = 0;
    sorted.into_iter().find_map(|(v, w)| {
        seen += u64::from(w);
        (seen >= rank).then_some(v)
    })
}

/// repo ごとの、日の run の秒の中ほど（repo の名 → 日 → 秒）。repo のどの試みも 1 つに並べた中央値は、日の答えに無い（workflow
/// ごとの中央値だけが在る）ので、近い値として、その日の workflow ごとの中央値を、試みの数で重みづけた中央値
/// （[`weighted_median`]）にする。
pub fn repo_days(days: &[TrendDay]) -> BTreeMap<String, BTreeMap<String, i64>> {
    let mut groups: BTreeMap<(&str, &str), Vec<(i64, u32)>> = BTreeMap::new();
    for d in days {
        groups
            .entry((d.repo.as_str(), d.day.as_str()))
            .or_default()
            .push((d.median_duration_seconds, d.count));
    }
    let mut out: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for ((repo, day), values) in groups {
        if let Some(v) = weighted_median(&values) {
            out.entry(repo.to_owned())
                .or_default()
                .insert(day.to_owned(), v);
        }
    }
    out
}

/// 変わり（%）の字。増えた（遅くなった）なら `▲ +12.3 %`、減った（速くなった）なら `▼ −8.0 %`、0 なら `0.0 %`、無ければ `—`。
/// 色だけで分けないよう、向きの印を付ける。
pub fn change_text(percent: Option<f64>) -> String {
    match percent {
        None => "—".to_owned(),
        Some(p) if p > 0.0 => format!("▲ +{p:.1} %"),
        Some(p) if p < 0.0 => format!("▼ −{:.1} %", -p),
        Some(_) => "0.0 %".to_owned(),
    }
}

/// 図の縦の上の端: `value` 以上の、いちばん小さい 1・2・5 × 10 の冪（秒）。0 以下なら 1。
pub fn nice_ceiling(value: i64) -> i64 {
    let mut base: i64 = 1;
    loop {
        for step in [1, 2, 5] {
            let candidate = base.saturating_mul(step);
            if candidate >= value || candidate == i64::MAX {
                return candidate;
            }
        }
        base = base.saturating_mul(10);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Span;
    use time::Duration;
    use time::macros::datetime;

    /// 手で作る行: `queued` に始まり、`wait` 秒待って、`run` 秒動いて終わった試み（`run` が無ければ走っている）。
    fn row(
        repo: &str,
        workflow: &str,
        queued: OffsetDateTime,
        wait: i64,
        run: Option<i64>,
        conclusion: Option<&str>,
    ) -> RunRow {
        let started = queued + Duration::seconds(wait);
        let finished = run.map(|run| started + Duration::seconds(run));
        RunRow {
            id: 1,
            attempt: 1,
            repo: repo.to_owned(),
            workflow: workflow.to_owned(),
            run_number: 1,
            title: Some("Add feature 12".to_owned()),
            branch: Some("main".to_owned()),
            event: "push".to_owned(),
            status: if finished.is_some() {
                "completed"
            } else {
                "in_progress"
            }
            .to_owned(),
            conclusion: conclusion.map(str::to_owned),
            hit_time_limit: false,
            queued_at: queued,
            started_at: Some(started),
            finished_at: finished,
            seen_at: finished.unwrap_or(started),
            waiting: vec![Span {
                start: queued,
                end: Some(started),
            }],
            running: vec![Span {
                start: started,
                end: finished,
            }],
            jobs_known: true,
            wait_seconds: Some(wait),
            duration_seconds: finished.map(|f| (f - queued).whole_seconds()),
            url: "https://github.com/example/alpha/actions/runs/1".to_owned(),
        }
    }

    #[test]
    fn 最も近い順位() {
        // n = 10: 中央値は 5 番目、90 % は 9 番目。
        let ten: Vec<i64> = (1..=10).map(|v| v * 10).collect();
        assert_eq!(nearest_rank(&ten, 50), Some(50));
        assert_eq!(nearest_rank(&ten, 90), Some(90));
        assert_eq!(nearest_rank(&ten, 100), Some(100));
        assert_eq!(nearest_rank(&ten, 1), Some(10));
        // n = 4: 中央値は ceil(2) = 2 番目（平均の 25 にしない）、90 % は ceil(3.6) = 4 番目。
        assert_eq!(nearest_rank(&[10, 20, 30, 40], 50), Some(20));
        assert_eq!(nearest_rank(&[10, 20, 30, 40], 90), Some(40));
        // n = 5: 中央値は ceil(2.5) = 3 番目、90 % は ceil(4.5) = 5 番目。
        assert_eq!(nearest_rank(&[1, 2, 3, 4, 5], 50), Some(3));
        assert_eq!(nearest_rank(&[1, 2, 3, 4, 5], 90), Some(5));
        // n = 1 は、どの p もその値。
        assert_eq!(nearest_rank(&[7], 50), Some(7));
        assert_eq!(nearest_rank(&[7], 90), Some(7));
        assert_eq!(nearest_rank(&[], 50), None);
        assert_eq!(nearest_rank(&[1], 0), None);
        assert_eq!(nearest_rank(&[1], 101), None);
    }

    #[test]
    fn 日ごとの中央値と_90_パーセントと落ちた数() {
        let day = datetime!(2026-12-01 03:00:00 UTC);
        // 秒: run 60・120・180・240（待ち 10・20・30・40）。1 つは落ち、1 つは走っている（数えない）。
        let alpha =
            |wait, run, conclusion| row("example/alpha", "build.yml", day, wait, run, conclusion);
        let rows = vec![
            alpha(10, Some(50), Some("success")),
            alpha(20, Some(100), Some("failure")),
            alpha(40, Some(200), Some("success")),
            alpha(30, Some(150), Some("timed_out")),
            alpha(5, None, None),
        ];
        let (days, summaries) = trends(
            &rows,
            datetime!(2026-12-01 00:00:00 UTC),
            datetime!(2026-12-02 00:00:00 UTC),
            0,
        );
        assert_eq!(
            days,
            vec![TrendDay {
                repo: "example/alpha".to_owned(),
                workflow: "build.yml".to_owned(),
                day: "2026-12-01".to_owned(),
                count: 4,
                median_duration_seconds: 120,
                p90_duration_seconds: 240,
                wait_count: 4,
                median_wait_seconds: Some(20),
                p90_wait_seconds: Some(40),
                failures: 2,
            }]
        );
        // 日が 1 つだけなので、変わりは無い。
        assert_eq!(summaries.len(), 1);
        assert_eq!(summaries[0].first_day, "2026-12-01");
        assert_eq!(summaries[0].latest_day, "2026-12-01");
        assert_eq!(summaries[0].duration_change_percent, None);
        assert_eq!(summaries[0].wait_change_percent, None);
    }

    #[test]
    fn 日の境は_utc_から東への分で決める() {
        // UTC の 12-01 14:59 と 15:00。日本の時刻（+540）では 12-01 23:59 と 12-02 00:00。
        let rows = vec![
            row(
                "example/alpha",
                "build.yml",
                datetime!(2026-12-01 14:59:00 UTC),
                0,
                Some(60),
                Some("success"),
            ),
            row(
                "example/alpha",
                "build.yml",
                datetime!(2026-12-01 15:00:00 UTC),
                0,
                Some(60),
                Some("success"),
            ),
        ];
        let from = datetime!(2026-12-01 00:00:00 UTC);
        let to = datetime!(2026-12-03 00:00:00 UTC);
        let days_of = |offset| {
            trends(&rows, from, to, offset)
                .0
                .into_iter()
                .map(|d| (d.day, d.count))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            days_of(540),
            vec![("2026-12-01".to_owned(), 1), ("2026-12-02".to_owned(), 1)]
        );
        assert_eq!(days_of(0), vec![("2026-12-01".to_owned(), 2)]);
        // 西へのずれ（−300）では、UTC の 04:59 までが前の日。
        let west = vec![row(
            "example/alpha",
            "build.yml",
            datetime!(2026-12-02 04:59:00 UTC),
            0,
            Some(60),
            Some("success"),
        )];
        let (days, _) = trends(&west, from, to, -300);
        assert_eq!(days[0].day, "2026-12-01");
    }

    #[test]
    fn 期間の外に始まった試みは数えない() {
        let rows = vec![
            row(
                "example/alpha",
                "build.yml",
                datetime!(2026-11-30 23:59:59 UTC),
                0,
                Some(60),
                Some("success"),
            ),
            row(
                "example/alpha",
                "build.yml",
                datetime!(2026-12-02 00:00:00 UTC),
                0,
                Some(60),
                Some("success"),
            ),
        ];
        let (days, summaries) = trends(
            &rows,
            datetime!(2026-12-01 00:00:00 UTC),
            datetime!(2026-12-02 00:00:00 UTC),
            0,
        );
        assert!(days.is_empty());
        assert!(summaries.is_empty());
    }

    /// `day` に、run の秒が `seconds` の試みを並べる（待ちは run の秒の 10 分の 1）。
    fn runs_on(repo: &str, workflow: &str, day: OffsetDateTime, seconds: &[i64]) -> Vec<RunRow> {
        seconds
            .iter()
            .map(|s| {
                row(
                    repo,
                    workflow,
                    day,
                    s / 10,
                    Some(s - s / 10),
                    Some("success"),
                )
            })
            .collect()
    }

    #[test]
    fn まとめは初めの日と終わりの日の中央値の変わり_5_つより少ない日は無い() {
        let d1 = datetime!(2026-12-01 01:00:00 UTC);
        let d2 = datetime!(2026-12-02 01:00:00 UTC);
        let d3 = datetime!(2026-12-03 01:00:00 UTC);
        let mut rows = Vec::new();
        // build.yml: 初めの日は中央値 100 秒（待ち 10）、終わりの日は 150 秒（待ち 15）。どちらも 5 つ。間の日は 1 つ。
        rows.extend(runs_on(
            "example/alpha",
            "build.yml",
            d1,
            &[80, 90, 100, 110, 120],
        ));
        rows.extend(runs_on("example/alpha", "build.yml", d2, &[1000]));
        rows.extend(runs_on(
            "example/alpha",
            "build.yml",
            d3,
            &[130, 140, 150, 160, 170],
        ));
        // test.yml: 終わりの日が 4 つしかない。
        rows.extend(runs_on(
            "example/alpha",
            "test.yml",
            d1,
            &[60, 60, 60, 60, 60],
        ));
        rows.extend(runs_on("example/alpha", "test.yml", d3, &[30, 30, 30, 30]));
        // 別の repo: 初めの日が 4 つしかない。
        rows.extend(runs_on("example/beta", "build.yml", d1, &[60, 60, 60, 60]));
        rows.extend(runs_on(
            "example/beta",
            "build.yml",
            d3,
            &[90, 90, 90, 90, 90],
        ));
        let (days, summaries) = trends(
            &rows,
            datetime!(2026-12-01 00:00:00 UTC),
            datetime!(2026-12-04 00:00:00 UTC),
            0,
        );
        assert_eq!(days.len(), 7);
        let keys: Vec<(&str, &str)> = summaries
            .iter()
            .map(|s| (s.repo.as_str(), s.workflow.as_str()))
            .collect();
        assert_eq!(
            keys,
            vec![
                ("example/alpha", "build.yml"),
                ("example/alpha", "test.yml"),
                ("example/beta", "build.yml"),
            ]
        );
        let build = &summaries[0];
        assert_eq!(build.first_day, "2026-12-01");
        assert_eq!(build.latest_day, "2026-12-03");
        assert_eq!(build.latest_count, 5);
        assert_eq!(build.latest_median_duration_seconds, 150);
        assert_eq!(build.latest_median_wait_seconds, Some(15));
        assert_eq!(build.duration_change_percent, Some(50.0));
        assert_eq!(build.wait_change_percent, Some(50.0));
        assert_eq!(summaries[1].latest_count, 4);
        assert_eq!(summaries[1].duration_change_percent, None);
        assert_eq!(summaries[2].duration_change_percent, None);
        assert_eq!(summaries[2].wait_change_percent, None);
    }

    #[test]
    fn 変わりは小数_1_桁で_初めの値が_0_なら無い() {
        assert_eq!(percent(300, 400), Some(33.3));
        assert_eq!(percent(300, 200), Some(-33.3));
        assert_eq!(percent(0, 10), None);
    }

    #[test]
    fn job_をまだ聞いていない試みは数には入れ_待ちには入れない() {
        let day = datetime!(2026-12-01 00:00 UTC);
        let mut rows: Vec<RunRow> = (0..6)
            .map(|i| {
                row(
                    "example/alpha",
                    "build.yml",
                    day + Duration::minutes(i),
                    10,
                    Some(50),
                    Some("success"),
                )
            })
            .collect();
        for r in rows.iter_mut().take(2) {
            r.jobs_known = false;
            r.wait_seconds = None;
        }
        let (days, _) = trends(&rows, day, day + Duration::days(1), 0);
        assert_eq!(days[0].count, 6);
        assert_eq!(days[0].wait_count, 4);
        assert_eq!(days[0].median_wait_seconds, Some(10));
        // みな分からなければ、待ちの値は無い（0 にしない）。
        for r in &mut rows {
            r.jobs_known = false;
            r.wait_seconds = None;
        }
        let (days, summaries) = trends(&rows, day, day + Duration::days(1), 0);
        assert_eq!(days[0].wait_count, 0);
        assert_eq!(days[0].median_wait_seconds, None);
        assert_eq!(days[0].p90_wait_seconds, None);
        assert_eq!(summaries[0].latest_median_wait_seconds, None);
    }

    #[test]
    fn 日を移すと範囲を出る時刻は数えない() {
        let at = datetime!(9999-12-31 23:30 UTC);
        let rows = vec![row(
            "example/alpha",
            "build.yml",
            at,
            10,
            Some(50),
            Some("success"),
        )];
        let (days, _) = trends(
            &rows,
            at - Duration::hours(1),
            at + Duration::minutes(10),
            60,
        );
        assert!(days.is_empty());
    }

    fn day(repo: &str, workflow: &str, day: &str, count: u32, median: i64) -> TrendDay {
        TrendDay {
            repo: repo.to_owned(),
            workflow: workflow.to_owned(),
            day: day.to_owned(),
            count,
            median_duration_seconds: median,
            p90_duration_seconds: median * 2,
            wait_count: count,
            median_wait_seconds: Some(5),
            p90_wait_seconds: Some(10),
            failures: 0,
        }
    }

    #[test]
    fn 期間のその地の日の並び() {
        // UTC の 12-17 07:00 に終わる 8 日。日本の時刻（+540）では 12-09 16:00〜12-17 16:00 で、9 日にまたがる。
        let to = datetime!(2026-12-17 07:00 UTC).unix_timestamp();
        let from = to - 8 * 86_400;
        let days = local_days(from, to, 540);
        assert_eq!(days.len(), 9);
        assert_eq!(days[0], "2026-12-09");
        assert_eq!(days[8], "2026-12-17");
        // 日の境ちょうどに終われば、終わりの日は入らない（`to` より前）。
        let midnight = datetime!(2026-12-17 00:00 UTC).unix_timestamp();
        let days = local_days(midnight - 2 * 86_400, midnight, 0);
        assert_eq!(days, vec!["2026-12-15", "2026-12-16"]);
        // 月をまたぐ。
        let days = local_days(
            datetime!(2026-11-30 12:00 UTC).unix_timestamp(),
            datetime!(2026-12-01 12:00 UTC).unix_timestamp(),
            0,
        );
        assert_eq!(days, vec!["2026-11-30", "2026-12-01"]);
        assert!(local_days(i64::MAX - 10, i64::MAX, 0).is_empty());
    }

    #[test]
    fn 長い期間の日の並びは_91_日まで出す() {
        let to = datetime!(2026-12-17 07:00 UTC).unix_timestamp();
        let days = local_days(to - 90 * 86_400, to, 540);
        assert_eq!(days.len(), 91);
        assert_eq!(days[90], "2026-12-17");
        assert_eq!(local_days(to - 400 * 86_400, to, 0).len(), MAX_LOCAL_DAYS);
    }

    #[test]
    fn 推移の期間は_8_日までは分の境_越えれば_5_分の境に終わる() {
        let now = datetime!(2026-12-17 07:04:30 UTC).unix_timestamp();
        let minute = datetime!(2026-12-17 07:04 UTC).unix_timestamp();
        let five = datetime!(2026-12-17 07:00 UTC).unix_timestamp();
        assert_eq!(
            trend_window(now, 7),
            Window {
                from: minute - 7 * 86_400,
                to: minute
            }
        );
        assert_eq!(trend_window(now, 8).seconds(), 8 * 86_400);
        for days in [14, 30, 90] {
            assert_eq!(
                trend_window(now, days),
                Window {
                    from: five - days * 86_400,
                    to: five
                }
            );
        }
        // 上限より長い日数は、上限に収める。
        assert_eq!(trend_window(now, 400).seconds(), 90 * 86_400);
    }

    #[test]
    fn 行を_1_つずつ受けても_まとめて受けた時と同じ() {
        let from = datetime!(2026-12-10 00:00 UTC);
        let to = datetime!(2026-12-17 00:00 UTC);
        let rows: Vec<RunRow> = (0..40)
            .map(|k| {
                row(
                    if k % 3 == 0 { "example/a" } else { "example/b" },
                    ".github/workflows/ci.yml",
                    from + Duration::hours(k * 4),
                    k % 5,
                    Some(60 + k * 7),
                    Some(if k % 7 == 0 { "failure" } else { "success" }),
                )
            })
            .collect();
        let mut builder = TrendsBuilder::new(from, to, 540);
        for r in &rows {
            builder.add(r);
        }
        let (days, summaries) = builder.finish();
        assert!(!days.is_empty());
        let (want_days, want_summaries) = trends(&rows, from, to, 540);
        assert_eq!(days, want_days);
        assert_eq!(summaries, want_summaries);
    }

    #[test]
    fn その地の日の_00_時から_24_時() {
        // 日本の時刻の 12-17 は、UTC の 12-16 15:00 から 12-17 15:00。
        let (start, end) = day_bounds("2026-12-17", 540).unwrap();
        assert_eq!(start, datetime!(2026-12-16 15:00 UTC).unix_timestamp());
        assert_eq!(end - start, 86_400);
        let (start, _) = day_bounds("2026-12-17", -300).unwrap();
        assert_eq!(start, datetime!(2026-12-17 05:00 UTC).unix_timestamp());
        assert_eq!(day_bounds("2026-13-01", 0), None);
        assert_eq!(day_bounds("12-17", 0), None);
        assert_eq!(day_bounds("", 0), None);
    }

    #[test]
    fn 試みの数の多い順() {
        let days = vec![
            day("example/alpha", "build.yml", "2026-12-01", 3, 60),
            day("example/alpha", "build.yml", "2026-12-02", 3, 60),
            day("example/alpha", "lint.yml", "2026-12-01", 2, 10),
            day("example/beta", "build.yml", "2026-12-01", 9, 30),
            day("example/beta", "test.yml", "2026-12-01", 2, 30),
        ];
        // まとめは repo・workflow の順。
        let summaries = summarize(&days);
        let keys: Vec<(&str, &str)> = busiest(&summaries, &days)
            .into_iter()
            .map(|k| (summaries[k].repo.as_str(), summaries[k].workflow.as_str()))
            .collect();
        assert_eq!(
            keys,
            vec![
                ("example/beta", "build.yml"),
                ("example/alpha", "build.yml"),
                // 数が同じ（2）なら、repo・workflow の順のまま。
                ("example/alpha", "lint.yml"),
                ("example/beta", "test.yml"),
            ]
        );
    }

    #[test]
    fn 重みつきの中央値() {
        // 10 秒が 1 つ、100 秒が 3 つ: 4 つの 2 番目は 100。
        assert_eq!(weighted_median(&[(10, 1), (100, 3)]), Some(100));
        // 10 秒が 2 つ、100 秒が 2 つ: ceil(4 / 2) = 2 番目は 10（平均の 55 にしない。nearest_rank と同じ）。
        assert_eq!(weighted_median(&[(100, 2), (10, 2)]), Some(10));
        assert_eq!(nearest_rank(&[10, 10, 100, 100], 50), Some(10));
        // 重みの多い 1 つが決める。
        assert_eq!(weighted_median(&[(5, 1), (60, 9), (300, 1)]), Some(60));
        assert_eq!(weighted_median(&[(7, 1)]), Some(7));
        assert_eq!(weighted_median(&[(7, 0)]), None);
        assert_eq!(weighted_median(&[]), None);
    }

    #[test]
    fn repo_の日の中ほどは_workflow_の中央値を試みの数で重みづけた中央値() {
        let days = vec![
            // 12-01: build（60 秒）が 9 本、lint（10 秒）が 2 本 → 11 本の 6 番目は 60。
            day("example/alpha", "build.yml", "2026-12-01", 9, 60),
            day("example/alpha", "lint.yml", "2026-12-01", 2, 10),
            // 12-02: lint だけ。
            day("example/alpha", "lint.yml", "2026-12-02", 4, 12),
            day("example/beta", "build.yml", "2026-12-02", 1, 300),
        ];
        let repos = repo_days(&days);
        assert_eq!(repos.len(), 2);
        let alpha = &repos["example/alpha"];
        assert_eq!(alpha.get("2026-12-01"), Some(&60));
        assert_eq!(alpha.get("2026-12-02"), Some(&12));
        assert_eq!(repos["example/beta"].get("2026-12-01"), None);
        assert_eq!(repos["example/beta"].get("2026-12-02"), Some(&300));
    }

    #[test]
    fn 変わりの字は向きの印を付ける() {
        assert_eq!(change_text(Some(12.3)), "▲ +12.3 %");
        assert_eq!(change_text(Some(-8.0)), "▼ −8.0 %");
        assert_eq!(change_text(Some(0.0)), "0.0 %");
        assert_eq!(change_text(None), "—");
    }

    #[test]
    fn 図の縦の上の端は_1_2_5_の刻み() {
        assert_eq!(nice_ceiling(0), 1);
        assert_eq!(nice_ceiling(1), 1);
        assert_eq!(nice_ceiling(3), 5);
        assert_eq!(nice_ceiling(110), 200);
        assert_eq!(nice_ceiling(200), 200);
        assert_eq!(nice_ceiling(201), 500);
        assert_eq!(nice_ceiling(4000), 5000);
        assert_eq!(nice_ceiling(i64::MAX), i64::MAX);
    }
}
