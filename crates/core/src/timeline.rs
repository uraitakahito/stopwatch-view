//! 時間の帯（画面 A）の純な計算。時刻は UNIX の秒（i64）、位置は画面の点（f32）で受け渡す。
//!
//! - 時の窓（[`Window`]）: 既定は、今を分で切り捨てた時に終わる 6 時間（幅の札 [`SPANS`] で 1 時間・24 時間・7 日にも）。長さは 1 分から 8 日まで。server に聞く期間は、
//!   見えている窓を分に広げ、8 日に切った物（[`Window::request`]。同じ分の間は、server の控えに当たる）。
//! - 段（[`lanes`]）: repo ごとに、run の試みの全体の区間（`queuedAt` から、`finishedAt` か今まで）を始まりの順に並べ、
//!   重ならない一番下の段に置く。段は [`MAX_LANES`] まで。それより上が要る試みは、段に置かない（`None`。画面は「+N」で数える）。
//! - 目盛り（[`ticks`]・[`marks`]）: 窓の長さと幅から、太い線の間を 1 分〜1 日から選び、細い線をその間に置く。
//!   刻みは、その地の時刻（UTC から東への秒）でそろえる。
//! - 長い待ちの札（[`merge_badges`]）: 同じ行で、前の札（まとめた札）の右の端より左に始まる札は 1 つにまとめる（数と、
//!   いちばん長い待ち）。札の幅は、画面が量った字の幅（量れない時は、字の数からの見積もり [`estimate_width`]）。
//!   まとめた札は、行の左右の端の内に、隣に重ねずに置く（[`fit_badges`]）。
//! - 長い待ちを順に見る（[`next_long_wait`]）: 前に選んだ物より後に始まった、次の長い待ち（終わりまで行けば初めに戻る）。
//! - 試みの時刻（[`times`]）と、窓の数（[`summarize`]）: 窓に始まった試みの数・待ちの遅い 1 割（p90。最も近い順位）・
//!   いちばん長い待ち・落ちた数・長い待ち（[`BADGE_SECONDS`] 以上）の試み。
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::api::RunRow;
use crate::trends::{failed, nearest_rank};

/// 1 つの行の段の数の上限。
pub const MAX_LANES: usize = 10;

/// 窓の長さの限り（秒）: 1 分から 8 日まで（server の期間の上限と同じ）。
pub const MIN_WINDOW_SECONDS: i64 = 60;
pub const MAX_WINDOW_SECONDS: i64 = 8 * DAY;

/// 既定の窓の長さ（6 時間）。
pub const DEFAULT_WINDOW_SECONDS: i64 = 6 * HOUR;

/// 幅の札（URL の `span=` の字と、窓の長さの秒）。押すと、今に終わるその長さの窓で、今に付いて動く。
pub const SPANS: [(&str, i64); 4] = [
    ("1h", HOUR),
    ("6h", 6 * HOUR),
    ("24h", DAY),
    ("7d", 7 * DAY),
];

/// 幅の札の秒の字（`24h`。札に無い長さは無い）。
pub fn span_code(seconds: i64) -> Option<&'static str> {
    SPANS.iter().find(|(_, s)| *s == seconds).map(|(c, _)| *c)
}

/// 幅の札の字の秒（札に無い字は無い）。
pub fn span_seconds(code: &str) -> Option<i64> {
    SPANS.iter().find(|(c, _)| *c == code).map(|(_, s)| *s)
}

/// 待ちの見せ方の境（秒）: 帯の太さより短い待ちに小さな印を付ける下限・行の地に淡い色を敷く下限・「!」の札を付ける下限。
pub const CAP_SECONDS: i64 = 8;
pub const WASH_SECONDS: i64 = 30;
pub const BADGE_SECONDS: i64 = 60;

const MINUTE: i64 = 60;
const HOUR: i64 = 60 * MINUTE;
const DAY: i64 = 24 * HOUR;

/// 時の窓（`from` 以後、`to` より前。UNIX の秒）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub from: i64,
    pub to: i64,
}

impl Window {
    /// 既定の窓: 今（`now`）を分で切り捨てた時に終わる 6 時間。
    pub fn latest(now: i64, seconds: i64) -> Self {
        let to = now.div_euclid(MINUTE) * MINUTE;
        Self {
            from: to - seconds.clamp(MIN_WINDOW_SECONDS, MAX_WINDOW_SECONDS),
            to,
        }
    }

    /// 長さ（秒）。
    pub fn seconds(&self) -> i64 {
        self.to - self.from
    }

    /// 窓の内の割合 `at`（0〜1）の所を動かさずに、長さを `1 / factor` 倍にする（1 分〜8 日に収める）。
    pub fn zoom(&self, factor: f64, at: f64) -> Self {
        let span = self.seconds() as f64;
        let wanted = (span / factor.max(1e-6)).round() as i64;
        let next = wanted.clamp(MIN_WINDOW_SECONDS, MAX_WINDOW_SECONDS);
        let at = at.clamp(0.0, 1.0);
        let anchor = self.from as f64 + span * at;
        let from = (anchor - next as f64 * at).round() as i64;
        Self {
            from,
            to: from + next,
        }
    }

    /// `seconds` 秒だけ後へ動かす（前へは負の値）。
    pub fn shift(&self, seconds: i64) -> Self {
        Self {
            from: self.from + seconds,
            to: self.to + seconds,
        }
    }

    /// 真ん中を `at` にする（長さは変えない）。
    pub fn centered(&self, at: i64) -> Self {
        let half = self.seconds() / 2;
        Self {
            from: at - half,
            to: at - half + self.seconds(),
        }
    }

    /// server に聞く期間: 窓を分の境に広げ、8 日より長ければ、終わりの側の 8 日に切る。
    pub fn request(&self) -> Self {
        let from = self.from.div_euclid(MINUTE) * MINUTE;
        let to = (self.to + MINUTE - 1).div_euclid(MINUTE) * MINUTE;
        Self {
            from: from.max(to - MAX_WINDOW_SECONDS),
            to,
        }
    }

    /// `other` を含むか。
    pub fn covers(&self, other: &Self) -> bool {
        self.from <= other.from && other.to <= self.to
    }
}

/// 区間（UNIX の秒の `[start, end)`）を、始まりの順に、重ならない一番下の段に置く。段は `max` まで。
/// 返すのは、渡した順の段の番号（置けなければ `None`）。長さ 0 の区間は、1 秒の長さと見る（同じ時刻の 2 つを重ねない）。
pub fn lanes(intervals: &[(i64, i64)], max: usize) -> Vec<Option<usize>> {
    let mut order: Vec<usize> = (0..intervals.len()).collect();
    order.sort_by_key(|&k| (intervals[k].0, k));
    // 段ごとの、置いた区間の終わり。
    let mut ends: Vec<i64> = Vec::new();
    let mut placed = vec![None; intervals.len()];
    for k in order {
        let (start, end) = intervals[k];
        let end = end.max(start + 1);
        let lane = match ends.iter().position(|&e| e <= start) {
            Some(lane) => lane,
            None if ends.len() < max => {
                ends.push(i64::MIN);
                ends.len() - 1
            }
            None => continue,
        };
        ends[lane] = end;
        placed[k] = Some(lane);
    }
    placed
}

/// 目盛りの刻み（秒）: 太い線（字を付ける）と細い線。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ticks {
    pub major: i64,
    pub minor: i64,
}

/// 太い線の刻みの候補（1 分〜1 日）と、その間の細い線。
const STEPS: [Ticks; 12] = [
    Ticks {
        major: MINUTE,
        minor: 10,
    },
    Ticks {
        major: 2 * MINUTE,
        minor: 30,
    },
    Ticks {
        major: 5 * MINUTE,
        minor: MINUTE,
    },
    Ticks {
        major: 10 * MINUTE,
        minor: 2 * MINUTE,
    },
    Ticks {
        major: 15 * MINUTE,
        minor: 5 * MINUTE,
    },
    Ticks {
        major: 30 * MINUTE,
        minor: 5 * MINUTE,
    },
    Ticks {
        major: HOUR,
        minor: 10 * MINUTE,
    },
    Ticks {
        major: 2 * HOUR,
        minor: 30 * MINUTE,
    },
    Ticks {
        major: 3 * HOUR,
        minor: HOUR,
    },
    Ticks {
        major: 6 * HOUR,
        minor: HOUR,
    },
    Ticks {
        major: 12 * HOUR,
        minor: 3 * HOUR,
    },
    Ticks {
        major: DAY,
        minor: 6 * HOUR,
    },
];

/// 窓の長さ `seconds` を幅 `width`（点）に描く時の刻み: 太い線の間が `gap` 点以上になる、いちばん細かい物（どれも足りなければ 1 日）。
pub fn ticks(seconds: i64, width: f32, gap: f32) -> Ticks {
    let per_second = width / seconds.max(1) as f32;
    STEPS
        .iter()
        .copied()
        .find(|t| t.major as f32 * per_second >= gap)
        .unwrap_or(STEPS[STEPS.len() - 1])
}

/// 窓の内（両端を含む）の、刻み `step` の時刻。その地の時刻（UTC から東へ `offset` 秒）で `step` の倍数になる所。
pub fn marks(window: Window, step: i64, offset: i64) -> Vec<i64> {
    let step = step.max(1);
    let first = (window.from + offset + step - 1).div_euclid(step) * step - offset;
    (0..)
        .map(|k| first + k * step)
        .take_while(|&t| t <= window.to)
        .collect()
}

/// 長い待ちの札 1 つ（まとめた物）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Badge {
    /// 札の左の位置（まとめた札の、いちばん左）。
    pub x: f32,
    /// まとめた数。
    pub count: usize,
    /// いちばん長い待ちの秒と、その札の、渡した並びの番号。
    pub longest: i64,
    pub index: usize,
}

/// 同じ行の札（位置と待ちの秒）を、左から見て、前の札（まとめた札）の右の端より左に始まる札を 1 つにまとめる。
/// `width` は、札（まとめた数と、いちばん長い待ちの秒）の幅（点）。札の右の端は、その札の `x` に幅を足した所。
pub fn merge_badges(items: &[(f32, i64)], width: impl Fn(usize, i64) -> f32) -> Vec<Badge> {
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&a, &b| items[a].0.total_cmp(&items[b].0).then(a.cmp(&b)));
    let mut badges: Vec<Badge> = Vec::new();
    for k in order {
        let (x, wait) = items[k];
        match badges.last_mut() {
            Some(badge) if x < badge.x + width(badge.count, badge.longest) => {
                badge.count += 1;
                if wait > badge.longest {
                    badge.longest = wait;
                    badge.index = k;
                }
            }
            _ => badges.push(Badge {
                x,
                count: 1,
                longest: wait,
                index: k,
            }),
        }
    }
    badges
}

/// まとめた札（[`merge_badges`] の結果。左から）を、`[left, right]` の内に、隣と `gap` 以上離して置き、札と左の位置を返す。
/// 右の端より出る札は左へ送り、送った札に前の札が近ければ、前の札も左へ送る。それで左の端より出るなら、左の 2 つの札を
/// 1 つにまとめて置き直す（1 つの札が行より広い時だけ、左の端に置いて右に出す）。`width` は [`merge_badges`] と同じ。
pub fn fit_badges(
    mut badges: Vec<Badge>,
    width: impl Fn(usize, i64) -> f32,
    left: f32,
    right: f32,
    gap: f32,
) -> Vec<(Badge, f32)> {
    loop {
        let mut xs = vec![0.0; badges.len()];
        let mut limit = right;
        for (k, badge) in badges.iter().enumerate().rev() {
            xs[k] = badge
                .x
                .max(left)
                .min(limit - width(badge.count, badge.longest));
            limit = xs[k] - gap;
        }
        if badges.len() < 2 || xs[0] >= left {
            if let Some(x) = xs.first_mut() {
                *x = x.max(left);
            }
            return badges.into_iter().zip(xs).collect();
        }
        let second = badges.remove(1);
        let first = &mut badges[0];
        first.count += second.count;
        if second.longest > first.longest {
            first.longest = second.longest;
            first.index = second.index;
        }
    }
}

/// 字 `text` を大きさ `size`（点）で描いた時の幅の見積もり: ASCII の字は大きさの 0.6 倍、ほかの字（日本語など）は 1 倍。
pub fn estimate_width(text: &str, size: f32) -> f32 {
    text.chars()
        .map(|c| if c.is_ascii() { 0.6 } else { 1.0 })
        .sum::<f32>()
        * size
}

/// 長い待ち（[`BADGE_SECONDS`] 以上）の試みを順に見る: `runs` は試みごとの（始まり・id・待ちの秒）。`after`（前に選んだ試みの
/// 始まりと id）より後に始まった物のうち、いちばん早い物の番号。後に無ければ（`after` が無ければ）、いちばん早い物に戻る。
/// 始まりが同じ試みは、id の順に並べる。長い待ちが無ければ無い。
pub fn next_long_wait(
    runs: &[(i64, i64, Option<i64>)],
    after: Option<(i64, i64)>,
) -> Option<usize> {
    let long = || {
        runs.iter()
            .enumerate()
            .filter(|(_, (_, _, wait))| wait.is_some_and(|w| w >= BADGE_SECONDS))
            .map(|(k, &(start, id, _))| ((start, id), k))
    };
    after
        .and_then(|after| long().filter(|(key, _)| *key > after).min())
        .or_else(|| long().min())
        .map(|(_, k)| k)
}

/// 位置の並び（小さい順でなくてよい）を、前との間が `gap` より狭い物どうしでまとめる。返すのは、まとまりごとの番号の並び（左から）。
pub fn clusters(xs: &[f32], gap: f32) -> Vec<Vec<usize>> {
    let mut order: Vec<usize> = (0..xs.len()).collect();
    order.sort_by(|&a, &b| xs[a].total_cmp(&xs[b]).then(a.cmp(&b)));
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut last = f32::NEG_INFINITY;
    for k in order {
        match groups.last_mut() {
            Some(group) if xs[k] - last < gap => group.push(k),
            _ => groups.push(vec![k]),
        }
        last = xs[k];
    }
    groups
}

/// 長さの分け方（字にするのは画面。言葉ごとに `18秒`・`2分38秒`・`1時間05分` か `18s`・`2m 38s`・`1h 5m`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Duration {
    /// 1 分より短い: 秒。
    Seconds(i64),
    /// 1 時間より短い: 分と秒。
    Minutes(i64, i64),
    /// ほか: 時と分（秒は捨てる）。
    Hours(i64, i64),
}

/// 長さ（秒）を、秒・分と秒・時と分に分ける。負の値は 0 秒。
pub fn duration_parts(seconds: i64) -> Duration {
    let s = seconds.max(0);
    if s < MINUTE {
        Duration::Seconds(s)
    } else if s < HOUR {
        Duration::Minutes(s / MINUTE, s % MINUTE)
    } else {
        Duration::Hours(s / HOUR, s % HOUR / MINUTE)
    }
}

/// 試み 1 つの、帯に描く時刻（UNIX の秒）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Times {
    /// 全体の区間（`queuedAt` から、`finishedAt` か今まで）。
    pub start: i64,
    pub end: i64,
    /// 終わっていない（帯は今まで延びる）。
    pub running: bool,
    /// 初めの待ち（`queuedAt` から、どれかの job が初めて動き出すか今まで）。job を聞いていない・待ちの区間が無い時は無い。
    pub front: Option<(i64, i64)>,
    /// 待ちの区間のみな（続いている区間は今まで）。job を聞いていなければ空。
    pub waits: Vec<(i64, i64)>,
    /// 待ちの秒（`waitSeconds`。続いている待ちは今まで数える）。job を聞いていなければ無い。
    pub wait: Option<i64>,
}

/// 試みの時刻。`now` は今（UNIX の秒）。
pub fn times(row: &RunRow, now: i64) -> Times {
    let start = row.queued_at.unix_timestamp();
    let end = row
        .finished_at
        .map_or(now, |f| f.unix_timestamp())
        .max(start);
    let known = row.jobs_known;
    let waits: Vec<(i64, i64)> = if known {
        row.waiting
            .iter()
            .map(|s| {
                let a = s.start.unix_timestamp();
                (a, s.end.map_or(now, |e| e.unix_timestamp()).max(a))
            })
            .collect()
    } else {
        Vec::new()
    };
    let front = (known && !waits.is_empty()).then(|| {
        let until = row.started_at.map_or(now, |s| s.unix_timestamp());
        (start, until.clamp(start, end))
    });
    let wait = match row.wait_seconds {
        Some(w) => Some(w),
        None if known => Some(waits.iter().map(|(a, b)| b - a).sum()),
        None => None,
    };
    Times {
        start,
        end,
        running: row.finished_at.is_none(),
        front: front.filter(|(a, b)| b > a),
        waits,
        wait,
    }
}

/// 窓の数（画面の 4 つの数の板）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// 窓に始まった試みの数。
    pub runs: usize,
    /// 待ちの遅い 1 割（p90。最も近い順位）と、いちばん長い待ち。待ちの分かる試みが無ければ無い。
    pub p90_wait: Option<i64>,
    pub max_wait: Option<i64>,
    /// 落ちた数（`failure`・`timed_out`・`startup_failure`）。
    pub failures: usize,
    /// 待ちが [`BADGE_SECONDS`] 以上の試みの、渡した並びの番号（始まりの順）。
    pub long_waits: Vec<usize>,
}

/// 窓 `window` に始まった試みの数。`now` は今（走っている試みの待ちを数える）。
pub fn summarize(rows: &[RunRow], window: Window, now: i64) -> Summary {
    let mut waits = Vec::new();
    let mut summary = Summary::default();
    let mut long: Vec<(i64, usize)> = Vec::new();
    for (k, row) in rows.iter().enumerate() {
        let t = times(row, now);
        if t.start < window.from || t.start >= window.to {
            continue;
        }
        summary.runs += 1;
        if failed(row.conclusion.as_deref()) {
            summary.failures += 1;
        }
        if let Some(wait) = t.wait {
            waits.push(wait);
            if wait >= BADGE_SECONDS {
                long.push((t.start, k));
            }
        }
    }
    waits.sort_unstable();
    summary.p90_wait = nearest_rank(&waits, 90);
    summary.max_wait = waits.last().copied();
    long.sort_unstable();
    summary.long_waits = long.into_iter().map(|(_, k)| k).collect();
    summary
}

/// `from` から `to` を `bins` 個に分けた、始まり（UNIX の秒）の数（8 日の帯の濃さ）。外の時刻は数えない。
pub fn density(starts: &[i64], from: i64, to: i64, bins: usize) -> Vec<u32> {
    let mut counts = vec![0; bins];
    let span = to - from;
    if bins == 0 || span <= 0 {
        return counts;
    }
    for &t in starts {
        if t < from || t >= to {
            continue;
        }
        let k = ((t - from) as i128 * bins as i128 / span as i128) as usize;
        counts[k.min(bins - 1)] += 1;
    }
    counts
}

/// UNIX の秒を、RFC 3339 の字（UTC。`2026-12-01T00:00:00Z`）にする。範囲の外なら無い。
pub fn rfc3339(seconds: i64) -> Option<String> {
    OffsetDateTime::from_unix_timestamp(seconds)
        .ok()?
        .format(&Rfc3339)
        .ok()
}

/// RFC 3339 の字を、UNIX の秒にする（時差の付いた字も受ける）。
pub fn parse_rfc3339(text: &str) -> Option<i64> {
    OffsetDateTime::parse(text, &Rfc3339)
        .ok()
        .map(|t| t.unix_timestamp())
}

/// その地の時刻の、月・日・時・分（UTC から東へ `offset` 秒）。範囲の外なら無い。
pub fn local(seconds: i64, offset: i64) -> Option<(u8, u8, u8, u8)> {
    let t = OffsetDateTime::from_unix_timestamp(seconds.checked_add(offset)?).ok()?;
    Some((u8::from(t.month()), t.day(), t.hour(), t.minute()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Span;
    use time::macros::datetime;

    #[test]
    fn 幅の札の字と秒は行き来でき_札に無い物は無い() {
        for (code, seconds) in SPANS {
            assert_eq!(span_code(seconds), Some(code));
            assert_eq!(span_seconds(code), Some(seconds));
            assert!((MIN_WINDOW_SECONDS..=MAX_WINDOW_SECONDS).contains(&seconds));
        }
        assert_eq!(span_seconds("6h"), Some(DEFAULT_WINDOW_SECONDS));
        assert_eq!(span_code(2 * HOUR), None);
        assert_eq!(span_seconds("2h"), None);
    }

    #[test]
    fn 段は_重ならない一番下に置き_上限より上は置かない() {
        // 0〜10 と 5〜15 は重なる。10〜20 は 0〜10 の段に入る（終わりと始まりが同じ時刻は重ならない）。12〜13 は、どちらとも重なる。
        let placed = lanes(&[(0, 10), (5, 15), (10, 20), (12, 13)], 10);
        assert_eq!(placed, vec![Some(0), Some(1), Some(0), Some(2)]);
        // 渡す順に依らず、始まりの順に置く。
        assert_eq!(lanes(&[(10, 20), (0, 10)], 10), vec![Some(0), Some(0)]);
        // 同時に 13 本: 10 本まで置き、3 本は置かない。後で空いた段には、また置く。
        let mut many: Vec<(i64, i64)> = (0..13).map(|k| (k, 100)).collect();
        many.push((100, 110));
        let placed = lanes(&many, MAX_LANES);
        assert_eq!(placed.iter().filter(|l| l.is_none()).count(), 3);
        assert!(placed[..10].iter().all(Option::is_some));
        assert_eq!(placed[13], Some(0));
        // 長さ 0 の 2 つは、同じ段に重ねない。
        assert_eq!(lanes(&[(5, 5), (5, 5)], 10), vec![Some(0), Some(1)]);
    }

    #[test]
    fn 目盛りは_窓の長さと幅で_1_分から_1_日まで選ぶ() {
        // 6 時間を 1378 点に: 30 分は 115 点で足りず、1 時間（230 点）。細い線は 10 分。
        assert_eq!(
            ticks(6 * HOUR, 1378.0, 120.0),
            Ticks {
                major: HOUR,
                minor: 10 * MINUTE
            }
        );
        // 8 日: 12 時間は 86 点で足りず、1 日。
        assert_eq!(ticks(8 * DAY, 1378.0, 120.0).major, DAY);
        // 1 分の窓: いちばん細かい 1 分（細い線は 10 秒）。
        assert_eq!(
            ticks(MINUTE, 1378.0, 120.0),
            Ticks {
                major: MINUTE,
                minor: 10
            }
        );
        // 2 時間を 1100 点に: 15 分は 137 点。
        assert_eq!(ticks(2 * HOUR, 1100.0, 120.0).major, 15 * MINUTE);
        // 幅がとても狭くても 1 日より粗くしない。
        assert_eq!(ticks(8 * DAY, 10.0, 120.0).major, DAY);
    }

    #[test]
    fn 刻みは_その地の時刻でそろえる() {
        let window = Window {
            from: 1_000,
            to: 1_000 + 3 * HOUR,
        };
        let utc = marks(window, HOUR, 0);
        assert_eq!(utc, vec![3_600, 7_200, 10_800]);
        // 日の刻みは、その地の 0 時（日本の時刻なら UTC の 15 時）。
        let day = marks(
            Window {
                from: 0,
                to: 2 * DAY,
            },
            DAY,
            9 * HOUR,
        );
        assert_eq!(day, vec![15 * HOUR, 15 * HOUR + DAY]);
        // 両端を含む。
        assert_eq!(marks(Window { from: 0, to: 120 }, 60, 0), vec![0, 60, 120]);
    }

    #[test]
    fn 札は_前の札の右の端より左に始まれば_1_つにまとめ_いちばん長い待ちを持つ() {
        // 札の幅を 100 点とすると、左から 10・60・100 は、10 の札の右の端（110）より左に始まるのでまとまり、300 は別。
        let fixed = |_: usize, _: i64| 100.0;
        let badges = merge_badges(&[(100.0, 90), (10.0, 158), (300.0, 61), (60.0, 75)], fixed);
        assert_eq!(
            badges,
            vec![
                Badge {
                    x: 10.0,
                    count: 3,
                    longest: 158,
                    index: 1
                },
                Badge {
                    x: 300.0,
                    count: 1,
                    longest: 61,
                    index: 2
                },
            ]
        );
        // ちょうど右の端に始まれば、まとめない。
        assert_eq!(merge_badges(&[(0.0, 60), (100.0, 60)], fixed).len(), 2);
        assert!(merge_badges(&[], fixed).is_empty());
    }

    #[test]
    fn まとめた札は広いので_その右の端より左に始まる札もまとめる() {
        // 1 つの札は 60 点、まとめた札は 150 点。0 と 50 はまとまり（150 点の札になる）、120 はその右の端（150）より左なので
        // まとめる（前の札との間だけを見ると 70 点離れていて、まとめた札に重なっていた）。400 は別。
        let width = |count: usize, _: i64| if count == 1 { 60.0 } else { 150.0 };
        let badges = merge_badges(&[(0.0, 90), (50.0, 158), (120.0, 70), (400.0, 61)], width);
        assert_eq!(
            badges,
            vec![
                Badge {
                    x: 0.0,
                    count: 3,
                    longest: 158,
                    index: 1
                },
                Badge {
                    x: 400.0,
                    count: 1,
                    longest: 61,
                    index: 3
                },
            ]
        );
        // 1 つだけの札の右の端（60）ちょうどに始まる札は、まとめない。
        assert_eq!(merge_badges(&[(0.0, 90), (60.0, 90)], width).len(), 2);
    }

    #[test]
    fn 札は_右の端より出れば左へ送り_前の札に重ねず_入らなければまとめる() {
        let fixed = |_: usize, _: i64| 100.0;
        let badge = |x: f32, longest: i64, index: usize| Badge {
            x,
            count: 1,
            longest,
            index,
        };
        // 行は 0〜500。右の端の近く（450）の札は 400 へ送り、そのために前の札（330）も 296 へ送る（間は 4 点）。
        let placed = fit_badges(
            vec![badge(0.0, 61, 0), badge(330.0, 90, 1), badge(450.0, 75, 2)],
            fixed,
            0.0,
            500.0,
            4.0,
        );
        let xs: Vec<f32> = placed.iter().map(|p| p.1).collect();
        assert_eq!(xs, vec![0.0, 296.0, 400.0]);
        // 行が 250 点しか無ければ、3 つ（と間）は入らないので、左の 2 つをまとめて、2 つの札にする。
        let placed = fit_badges(
            vec![badge(0.0, 61, 0), badge(120.0, 90, 1), badge(200.0, 75, 2)],
            fixed,
            0.0,
            250.0,
            4.0,
        );
        assert_eq!(placed.len(), 2);
        assert_eq!(
            placed[0].0,
            Badge {
                x: 0.0,
                count: 2,
                longest: 90,
                index: 1
            }
        );
        assert_eq!((placed[0].1, placed[1].1), (0.0, 150.0));
        // どの札も重ならず、行の内。
        for pair in placed.windows(2) {
            assert!(pair[0].1 + 100.0 + 4.0 <= pair[1].1);
        }
        // 1 つの札が行より広ければ、左の端に置く。
        assert_eq!(
            fit_badges(vec![badge(30.0, 61, 0)], fixed, 0.0, 80.0, 4.0)[0].1,
            0.0
        );
        assert!(fit_badges(Vec::new(), fixed, 0.0, 80.0, 4.0).is_empty());
    }

    #[test]
    fn 字の幅は_ascii_を_0_6_倍_ほかの字を_1_倍で見積もる() {
        assert_eq!(estimate_width("ab", 10.0), 12.0);
        assert_eq!(estimate_width("待ち", 10.0), 20.0);
        // ASCII 5 字（`!`・空白・2・3・8）と、ほかの字 2 字（分・秒）。
        assert!((estimate_width("! 2分38秒", 11.0) - 55.0).abs() < 1e-4);
    }

    #[test]
    fn 長い待ちは_前に選んだ物より後に始まった次の物を_終わりまで行けば初めから() {
        // （始まり・id・待ち）。長い待ちは 100（id 2）・100（id 5）・300・50。短い・分からない待ちは見ない。
        let runs = [
            (100, 5, Some(70)),
            (200, 3, Some(20)),
            (300, 4, Some(908)),
            (50, 1, Some(60)),
            (100, 2, Some(61)),
            (400, 6, None),
        ];
        assert_eq!(next_long_wait(&runs, None), Some(3));
        assert_eq!(next_long_wait(&runs, Some((50, 1))), Some(4));
        // 始まりが同じ試みは id の順。
        assert_eq!(next_long_wait(&runs, Some((100, 2))), Some(0));
        assert_eq!(next_long_wait(&runs, Some((100, 5))), Some(2));
        // 後に無ければ初めに戻る。選んだ物が今の行に無くても、その時刻より後から探す。
        assert_eq!(next_long_wait(&runs, Some((300, 4))), Some(3));
        assert_eq!(next_long_wait(&runs, Some((250, 99))), Some(2));
        assert_eq!(next_long_wait(&[(0, 1, Some(10))], None), None);
    }

    #[test]
    fn まとまりは_前との間で決める() {
        assert_eq!(
            clusters(&[50.0, 0.0, 30.0, 200.0], 40.0),
            vec![vec![1, 2, 0], vec![3]]
        );
    }

    #[test]
    fn 長さの分け方() {
        assert_eq!(duration_parts(18), Duration::Seconds(18));
        assert_eq!(duration_parts(158), Duration::Minutes(2, 38));
        assert_eq!(duration_parts(908), Duration::Minutes(15, 8));
        assert_eq!(
            duration_parts(2 * HOUR + 5 * MINUTE + 9),
            Duration::Hours(2, 5)
        );
        assert_eq!(duration_parts(-3), Duration::Seconds(0));
    }

    #[test]
    fn 窓は_分で切り捨てて_寄せ_動かし_聞く期間は分に広げて_8_日に切る() {
        let now = 1_000_000_030;
        let window = Window::latest(now, DEFAULT_WINDOW_SECONDS);
        assert_eq!(window.to, 1_000_000_020);
        assert_eq!(window.seconds(), 6 * HOUR);
        // 真ん中で 2 倍に寄せる: 長さは半分で、真ん中は動かない。
        let zoomed = window.zoom(2.0, 0.5);
        assert_eq!(zoomed.seconds(), 3 * HOUR);
        assert_eq!(zoomed.from + zoomed.to, window.from + window.to);
        // 左の端で寄せると、左の端は動かない。
        assert_eq!(window.zoom(2.0, 0.0).from, window.from);
        // 1 分より短く・8 日より長くはしない。
        assert_eq!(window.zoom(1e9, 0.5).seconds(), MIN_WINDOW_SECONDS);
        assert_eq!(window.zoom(1e-9, 0.5).seconds(), MAX_WINDOW_SECONDS);
        assert_eq!(window.shift(-60).to, window.to - 60);
        assert_eq!(
            window.centered(0),
            Window {
                from: -3 * HOUR,
                to: 3 * HOUR
            }
        );
        // 聞く期間は分の境に広げる。
        let odd = Window { from: 61, to: 179 };
        assert_eq!(odd.request(), Window { from: 60, to: 180 });
        assert!(odd.request().covers(&odd));
        // 分に広げて 8 日を越えたら、終わりの側の 8 日。
        let wide = Window {
            from: 30,
            to: 30 + MAX_WINDOW_SECONDS,
        };
        assert_eq!(wide.request().seconds(), MAX_WINDOW_SECONDS);
        assert_eq!(wide.request().to, 60 + MAX_WINDOW_SECONDS);
    }

    /// `queued` に始まり、`wait` 秒待って、`run` 秒動いた試み（`run` が無ければ走っている）。
    fn row(
        queued: OffsetDateTime,
        wait: i64,
        run: Option<i64>,
        conclusion: Option<&str>,
    ) -> RunRow {
        let started = queued + time::Duration::seconds(wait);
        let finished = run.map(|r| started + time::Duration::seconds(r));
        RunRow {
            id: 1,
            attempt: 1,
            repo: "example/alpha".to_owned(),
            workflow: ".github/workflows/build.yml".to_owned(),
            run_number: 1,
            title: Some("Add feature 12".to_owned()),
            branch: Some("main".to_owned()),
            event: "push".to_owned(),
            status: if run.is_some() {
                "completed"
            } else {
                "in_progress"
            }
            .to_owned(),
            conclusion: conclusion.map(str::to_owned),
            hit_time_limit: false,
            queued_at: queued,
            started_at: run.map(|_| started),
            finished_at: finished,
            seen_at: finished.unwrap_or(started),
            waiting: vec![Span {
                start: queued,
                end: run.map(|_| started),
            }],
            running: finished
                .map(|f| {
                    vec![Span {
                        start: started,
                        end: Some(f),
                    }]
                })
                .unwrap_or_default(),
            jobs_known: true,
            wait_seconds: run.map(|_| wait),
            duration_seconds: finished.map(|f| (f - queued).whole_seconds()),
            url: "https://github.com/example/alpha/actions/runs/1".to_owned(),
        }
    }

    #[test]
    fn 試みの時刻は_初めの待ちと_今まで延びる帯() {
        let at = datetime!(2026-12-01 00:00:00 UTC);
        let base = at.unix_timestamp();
        let done = times(&row(at, 20, Some(40), Some("success")), base + 1_000);
        assert_eq!(
            (done.start, done.end, done.running),
            (base, base + 60, false)
        );
        assert_eq!(done.front, Some((base, base + 20)));
        assert_eq!(done.wait, Some(20));
        // 待っている試み: 帯も待ちも今まで。
        let waiting = times(&row(at, 0, None, None), base + 90);
        assert_eq!((waiting.end, waiting.running), (base + 90, true));
        assert_eq!(waiting.front, Some((base, base + 90)));
        assert_eq!(waiting.wait, Some(90));
        // job を聞いていない試みは、待ちを描かず、数えない。
        let mut unknown = row(at, 20, Some(40), Some("success"));
        unknown.jobs_known = false;
        unknown.wait_seconds = None;
        let unknown = times(&unknown, base + 1_000);
        assert_eq!((unknown.front, unknown.wait), (None, None));
        assert!(unknown.waits.is_empty());
    }

    #[test]
    fn 窓の数は_窓に始まった試みで数える() {
        let at = datetime!(2026-12-01 00:00:00 UTC);
        let base = at.unix_timestamp();
        let minutes = |m: i64| at + time::Duration::minutes(m);
        let rows = vec![
            row(minutes(0), 5, Some(30), Some("success")),
            row(minutes(1), 158, Some(30), Some("failure")),
            row(minutes(2), 61, Some(30), Some("cancelled")),
            row(minutes(3), 10, Some(30), Some("timed_out")),
            // 窓の前に始まった試みは数えない。
            row(minutes(-30), 900, Some(30), Some("failure")),
        ];
        let window = Window {
            from: base,
            to: base + HOUR,
        };
        let summary = summarize(&rows, window, base + HOUR);
        assert_eq!(summary.runs, 4);
        assert_eq!(summary.failures, 2);
        // 待ちは 5・10・61・158: p90 は 4 番目の 158。
        assert_eq!(summary.p90_wait, Some(158));
        assert_eq!(summary.max_wait, Some(158));
        assert_eq!(summary.long_waits, vec![1, 2]);
        assert_eq!(summarize(&[], window, base), Summary::default());
    }

    #[test]
    fn 濃さは_始まりを等しい幅に分けて数える() {
        assert_eq!(density(&[0, 1, 5, 9, 10, -1], 0, 10, 2), vec![2, 2]);
        assert_eq!(density(&[0], 0, 0, 4), vec![0; 4]);
    }

    #[test]
    fn 時刻の字と_その地の時刻() {
        let t = datetime!(2026-12-16 17:40:00 UTC).unix_timestamp();
        assert_eq!(rfc3339(t).as_deref(), Some("2026-12-16T17:40:00Z"));
        assert_eq!(parse_rfc3339("2026-12-17T02:40:00+09:00"), Some(t));
        assert_eq!(parse_rfc3339("きのう"), None);
        assert_eq!(local(t, 9 * HOUR), Some((12, 17, 2, 40)));
    }
}
