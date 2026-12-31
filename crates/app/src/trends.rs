//! 速さの移りの画面（移り）の置き方。`/api/trends` の答えと画面の大きさから、光の段が描く物（[`Scene`]）と、egui が上に描く
//! 字（[`Text`]）と、押す所を作る純な関数（[`place`]）。日の並び・並べる順・変わりの字・縦の上の端は芯
//! （[`stopwatch_view_core::trends`]）に在る。
//!
//! - 上の段: 帯の画面と同じ（[`top_bar`]。移りの札に下線）。期間の字は、repo の数と日数（[`Input::days`]）と初めと終わりの日
//!   （記録の初めが期間の初めより後なら「記録は MM-DD から」も）。幅の札の代わりに日数の札（7・14・30・90 日。[`span_chips`]）。
//! - 図の下の日の刻みは日ごと（31 日より多い期間は、終わりの日から 7 日ごと）。
//! - (repo, workflow) ごとにガラスの札 1 枚。期間の試みの数の多い順に、既定は上から [`TOP_CARDS`] 枚（幅が [`LAPTOP`] 点より
//!   広ければ 3 列、以下なら 2 列）。下の「ほか N 個 ▾」で、みなを出す。入りきらない段は、ホイールで 1 段ずつ送る。
//! - 札: repo の名（小さく）と workflow の file の名、大きな数（終わりの日の run の秒の中ほど）、その下に初めの日からの変わり
//!   （`▲ +12.3 %`。色だけで分けない）と「runner 待ち 9秒（中央値）」。図: 日ごとの run の秒の中ほどの線と点（試みが 5 つより
//!   少ない日は中抜きの点）、その後ろに遅い 1 割（p90）までの淡い面、runner 待ちの中央値の細い琥珀色の点線（縦は run の秒と同じ
//!   目盛り。run の秒は待ちを含むので、点線はふつう線より下に来る。右に「runner 待ち」）、
//!   下に日の目盛り（初めと終わりに `MM-DD`）と、落ちた試みの在る日の「×」。
//! - 点を押すと、その日（その地の 00:00〜24:00）を窓にして、その repo に絞った帯の画面へ。
//! - 札は、repo と workflow の絞りに合う物だけ（結果では絞らない。上の段の結果の札は淡い）。
//! - 下の行: 右に「ほか N 個 ▾」と送りの字（「1〜6 個目 / 9 個」）、左に図の見方。図の見方が右の字の手前に入らない狭い画面では、
//!   見方の区切り（` ・ `）で 2 行に折り、少し小さくする（[`legend_lines`]）。
use std::collections::{BTreeSet, HashMap};

use egui::{Align2, Pos2, Rect, pos2, vec2};
use stopwatch_view_core::api::{TrendDay, TrendSummary, TrendsAnswer};
use stopwatch_view_core::timeline::estimate_width;
use stopwatch_view_core::trends::{
    MIN_RUNS_FOR_CHANGE, TREND_DAYS, busiest, change_text, local_days, nice_ceiling,
};

use crate::View;
use crate::i18n::Lang;
use crate::scene::{Area, Instance, Kind, Panel, Scene};
use crate::theme;
use crate::timeline::{
    Bar, Chips, LAPTOP, PERIOD_X, Period, Text, clip_text, offset_text, span_chips, stamp, text,
    top_bar,
};

/// 既定で出す札の数（3 列なら 3 段）。
pub const TOP_CARDS: usize = 9;

/// 札の板の上の端と、下の説明の行の高さ（点）。
const TOP: f32 = 72.0;
const FOOT: f32 = 40.0;

/// 札の内の余白（点）。
const PAD: f32 = 20.0;
/// 下の行の図の見方の字の大きさ（1 行の時と、2 行に折った時）。
const LEGEND_SIZE: f32 = 11.0;
const LEGEND_WRAPPED_SIZE: f32 = 10.0;
/// 図の右の「runner 待ち」の札の字の大きさと、図の右の端から札までの間（点）。図の右に取る幅は、間と札の字の見積もりの幅
/// （[`estimate_width`]。言葉で幅が違う）。
const WAIT_LABEL_SIZE: f32 = 10.0;
const WAIT_LABEL_GAP: f32 = 6.0;

/// 変わりに色を付ける境（%）。これより小さい変わりは、控えめな字の色。
const CHANGE_COLOR: f64 = 10.0;

/// 画面に描く物の入力。
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    /// 移りの答え（[`Input::days`] の期間の物だけ。読み直している間は無い）。
    pub answer: Option<&'a TrendsAnswer>,
    /// 日数（日数の札の下線と、期間の字）。
    pub days: i64,
    /// 記録のいちばん早い初め（UNIX の秒）。期間の初めより後なら、期間の字に「記録は MM-DD から」を足す。
    pub since: Option<i64>,
    /// その地の時刻の、UTC から東への秒（日数の札の段を、答えの無い間も同じ字の幅で判じる）。
    pub offset: i64,
    /// 絞り（札は repo と workflow で絞る。結果は上の段の札に出すだけ）。
    pub chips: Chips<'a>,
    /// 字の言葉。
    pub lang: Lang,
    /// みなを出すか（でなければ、上から [`TOP_CARDS`] 枚）。
    pub expanded: bool,
    /// 上に出す段の番号（入りきらない時に、ホイールで送る）。
    pub first_row: usize,
    /// 読めなかった訳（答えが無い時に出す）。
    pub failure: Option<&'a str>,
}

/// 図の点 1 つ（押すと、その日の帯の画面へ）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub rect: Rect,
    /// 答えの `days` の番号。
    pub day: usize,
}

/// 置いた結果。
#[derive(Clone, Debug)]
pub struct Placed {
    pub scene: Scene,
    pub texts: Vec<Text>,
    pub bar: Bar,
    /// 札を並べる所（ホイールで段を送る）。
    pub grid: Rect,
    /// 絞りに合う札の数と、そのうち出す札（既定は上から [`TOP_CARDS`] 枚）の数と、描いた札の数。
    pub cards: usize,
    pub listed: usize,
    pub drawn: usize,
    /// 出す札の段の数と、入る段の数と、上に出した段の番号（送りすぎを戻した物）。
    pub rows: usize,
    pub visible_rows: usize,
    pub first_row: usize,
    /// 「ほか N 個 ▾」・「上から 9 個に戻す ▴」（札が [`TOP_CARDS`] 枚より多い時だけ）。
    pub more: Option<Rect>,
    pub points: Vec<Point>,
}

impl Placed {
    /// 点 `pos` の上の、図の点（答えの `days` の番号）。
    pub fn point(&self, pos: Pos2) -> Option<usize> {
        self.points
            .iter()
            .find(|p| p.rect.contains(pos))
            .map(|p| p.day)
    }
}

/// 図の下の日の刻みを置く日（期間の日の並びの番号）: 31 日までは日ごと、より多ければ終わりの日から 7 日ごと（90 日の期間
/// でも 13 本ほど）。
pub fn ticks(n: usize) -> Vec<usize> {
    let every = if n > 31 { 7 } else { 1 };
    (0..n)
        .filter(|s| (n - 1 - s).is_multiple_of(every))
        .collect()
}

/// 列の数: 幅が [`LAPTOP`] 点より広ければ 3、以下なら 2。
pub fn columns(width: f32) -> usize {
    if width > LAPTOP { 3 } else { 2 }
}

/// 画面 `screen` に置く。
pub fn place(input: &Input<'_>, screen: Rect) -> Placed {
    let (w, h) = (screen.width(), screen.height());
    let o = screen.min;
    let lang = input.lang;
    let (repo, workflow) = (input.chips.repo, input.chips.workflow);
    let mut scene = Scene::default();
    let mut texts = Vec::new();

    // 絞りに合う札を、期間の試みの数の多い順に。
    let (summaries, days): (&[TrendSummary], &[TrendDay]) =
        input.answer.map_or((&[], &[]), |a| (&a.summaries, &a.days));
    let order: Vec<usize> = busiest(summaries, days)
        .into_iter()
        .filter(|&k| {
            repo.is_none_or(|r| summaries[k].repo == r)
                && workflow.is_none_or(|w| summaries[k].workflow == w)
        })
        .collect();
    let slots: Vec<String> = input.answer.map_or_else(Vec::new, |a| {
        local_days(
            a.from.unix_timestamp(),
            a.to.unix_timestamp(),
            a.offset_minutes,
        )
    });

    // ---- 上の段 ----
    let base = match input.answer {
        Some(a) => {
            // 札は数の順なので、同じ repo が離れて並ぶ。
            let repos: BTreeSet<&str> = order.iter().map(|&k| summaries[k].repo.as_str()).collect();
            let short = |d: Option<&String>| d.and_then(|d| d.get(5..)).unwrap_or("").to_owned();
            lang.f(
                "trends-period",
                &[
                    ("repos", repos.len().into()),
                    ("days", input.days.into()),
                    ("from", short(slots.first()).into()),
                    ("to", short(slots.last()).into()),
                    (
                        "offset",
                        offset_text(i64::from(a.offset_minutes) * 60).into(),
                    ),
                ],
            )
        }
        None => lang.f("trends-period-empty", &[("days", input.days.into())]),
    };
    // 印: 期間の初めが記録の初めより前なら「記録は MM-DD から」、答えが行の上限で切られていれば、その印。
    let since_day = match (input.answer, input.since) {
        (Some(a), Some(since)) if since > a.from.unix_timestamp() => {
            let day = stamp(since, i64::from(a.offset_minutes) * 60);
            Some(day.get(..5).unwrap_or_default().to_owned())
        }
        _ => None,
    };
    let truncated = input.answer.is_some_and(|a| a.truncated);
    let truncate = |text: String| {
        if truncated {
            lang.f("with-truncated", &[("text", text.into())])
        } else {
            text
        }
    };
    let marks = |text: String| {
        truncate(match &since_day {
            Some(day) => lang.f(
                "with-since",
                &[("text", text.into()), ("day", day.clone().into())],
            ),
            None => text,
        })
    };
    // 日数の札の段は、答えの有り無しと日数に依らず、いちばん長い形（repo が 2 桁・日付の在る期間に「記録は MM-DD から」を
    // 足した字）の幅で判じる（読む間と読めた後で、押した札が段を移らない）。行の上限で切った印は、答えが切られている時だけ
    // 足す（帯の画面と同じ。段が移るのは、答えが切られた形に替わった時だけ）。
    let widest = truncate(
        lang.f(
            "with-since",
            &[
                (
                    "text",
                    lang.f(
                        "trends-period",
                        &[
                            ("repos", 99.into()),
                            ("days", 90.into()),
                            ("from", "00-00".into()),
                            ("to", "00-00".into()),
                            ("offset", offset_text(input.offset).into()),
                        ],
                    )
                    .into(),
                ),
                ("day", "00-00".into()),
            ],
        ),
    );
    let period_end = PERIOD_X + estimate_width(&widest, 13.0);
    let mut bar = top_bar(
        &mut scene,
        &mut texts,
        screen,
        View::Trends,
        Period {
            base,
            marks: &marks,
        },
        period_end,
        input.chips,
        lang,
    );
    span_chips(
        &mut scene,
        &mut texts,
        &mut bar,
        screen,
        period_end,
        TREND_DAYS.map(|d| d * 86_400),
        Some(input.days * 86_400),
        lang,
    );

    // ---- 札 ----
    let cols = columns(w);
    let grid = Rect::from_min_max(
        pos2(o.x + 24.0, o.y + TOP),
        pos2(o.x + w - 24.0, o.y + h - FOOT),
    );
    let visible_rows = if grid.height() >= 600.0 { 3 } else { 2 };
    let listed = if input.expanded {
        order.len()
    } else {
        order.len().min(TOP_CARDS)
    };
    let rows = listed.div_ceil(cols);
    let first_row = input.first_row.min(rows.saturating_sub(visible_rows));
    let cw = grid.width() / cols as f32;
    let ch = grid.height() / visible_rows as f32;
    // (repo, workflow) ごとの日（答えの `days` の番号）。
    let mut by_pair: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for (k, d) in days.iter().enumerate() {
        by_pair
            .entry((d.repo.as_str(), d.workflow.as_str()))
            .or_default()
            .push(k);
    }
    let mut points = Vec::new();
    let mut drawn = 0;
    for (i, &k) in order.iter().take(listed).enumerate() {
        let (row, col) = (i / cols, i % cols);
        if row < first_row || row >= first_row + visible_rows {
            continue;
        }
        let rect = Rect::from_min_size(
            pos2(
                grid.min.x + cw * col as f32 + 6.0,
                grid.min.y + ch * (row - first_row) as f32 + 6.0,
            ),
            vec2(cw - 12.0, ch - 12.0),
        );
        let s = &summaries[k];
        let mine = by_pair
            .get(&(s.repo.as_str(), s.workflow.as_str()))
            .map_or(&[][..], Vec::as_slice);
        card(
            &mut scene,
            &mut texts,
            &mut points,
            rect,
            s,
            days,
            mine,
            &slots,
            lang,
        );
        drawn += 1;
    }
    if order.is_empty() {
        let (message, color) = match (input.answer, input.failure) {
            (None, Some(why)) => (lang.f("failed", &[("why", why.into())]), theme::RED),
            (None, None) => (lang.t("loading"), theme::MUTE),
            (Some(_), _) => {
                let key = match (repo, workflow) {
                    (_, Some(_)) => "trends-none-workflow",
                    (Some(_), None) => "trends-none-repo",
                    (None, None) => "trends-none",
                };
                (lang.f(key, &[("days", input.days.into())]), theme::MUTE)
            }
        };
        texts.push(text(
            grid.center(),
            Align2::CENTER_CENTER,
            message,
            14.0,
            color,
        ));
    }

    // ---- 下の行: 右から「ほか N 個」・送りの字、左に図の見方（右の字の手前まで） ----
    let foot_y = o.y + h - FOOT / 2.0;
    let mut more = None;
    let mut right = o.x + w - 30.0;
    if order.len() > TOP_CARDS {
        let label = if input.expanded {
            lang.f("cards-less", &[("n", TOP_CARDS.into())])
        } else {
            lang.f("cards-more", &[("n", (order.len() - TOP_CARDS).into())])
        };
        let width = label.chars().count() as f32 * 11.0 + 24.0;
        let rect = Rect::from_min_max(
            pos2(right - width, foot_y - 14.0),
            pos2(right, foot_y + 14.0),
        );
        scene.panels.push(Panel { rect, round: 14.0 });
        texts.push(text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            12.0,
            theme::ACCENT,
        ));
        more = Some(rect);
        right = rect.min.x - 12.0;
    }
    if rows > visible_rows {
        let first = first_row * cols + 1;
        let last = ((first_row + visible_rows) * cols).min(listed);
        let label = lang.f(
            "cards-range",
            &[
                ("first", first.into()),
                ("last", last.into()),
                ("n", listed.into()),
            ],
        );
        let width = estimate_width(&label, 11.0);
        texts.push(text(
            pos2(right, foot_y),
            Align2::RIGHT_CENTER,
            label,
            11.0,
            theme::MUTE,
        ));
        right -= width + 24.0;
    }
    let left = o.x + 30.0;
    let (lines, size) = legend_lines(&lang.t("trends-legend"), right - left);
    let step = size + 3.0;
    let top = foot_y - step * lines.len().saturating_sub(1) as f32 / 2.0;
    for (i, line) in lines.into_iter().enumerate() {
        texts.push(text(
            pos2(left, top + step * i as f32),
            Align2::LEFT_CENTER,
            line,
            size,
            theme::MUTE,
        ));
    }

    Placed {
        scene,
        texts,
        bar,
        grid,
        cards: order.len(),
        listed,
        drawn,
        rows,
        visible_rows,
        first_row,
        more,
        points,
    }
}

/// 図の見方（`legend`）を、見積もりの幅（[`estimate_width`]）で `max` に収まる行に分け、行と字の大きさを返す。[`LEGEND_SIZE`] で
/// 収まれば 1 行のまま。収まらなければ、[`LEGEND_WRAPPED_SIZE`] にして、見方の区切り（` ・ ` か ` · `）で、長い方の行がいちばん
/// 短くなる所で 2 行に折る（区切りは行の頭と終わりに残さない）。それでも入らない行（区切りが無ければ 1 行）は、終わりを「…」に
/// して切る（[`clip_text`]）。「…」も入らないほど狭ければ、置かない（行が無い）。
pub fn legend_lines(legend: &str, max: f32) -> (Vec<String>, f32) {
    if max < estimate_width("…", LEGEND_SIZE) {
        return (Vec::new(), LEGEND_SIZE);
    }
    if estimate_width(legend, LEGEND_SIZE) <= max {
        return (vec![legend.to_owned()], LEGEND_SIZE);
    }
    let Some(sep) = [" ・ ", " · "].into_iter().find(|sep| legend.contains(sep)) else {
        return (vec![clip_text(legend, LEGEND_SIZE, max)], LEGEND_SIZE);
    };
    let size = LEGEND_WRAPPED_SIZE;
    let items: Vec<&str> = legend.split(sep).collect();
    let (first, second) = (1..items.len())
        .map(|k| (items[..k].join(sep), items[k..].join(sep)))
        .min_by(|a, b| {
            let wider =
                |(x, y): &(String, String)| estimate_width(x, size).max(estimate_width(y, size));
            wider(a).total_cmp(&wider(b))
        })
        .expect("区切りが在るので 2 つ以上");
    (
        vec![clip_text(&first, size, max), clip_text(&second, size, max)],
        size,
    )
}

/// 札 1 枚。`mine` は、この (repo, workflow) の日（`days` の番号。日の順）。`slots` は、期間の日の並び。
#[allow(clippy::too_many_arguments)]
fn card(
    scene: &mut Scene,
    texts: &mut Vec<Text>,
    points: &mut Vec<Point>,
    rect: Rect,
    s: &TrendSummary,
    days: &[TrendDay],
    mine: &[usize],
    slots: &[String],
    lang: Lang,
) {
    scene.panels.push(Panel { rect, round: 16.0 });
    let repo = s.repo.rsplit('/').next().unwrap_or(&s.repo);
    let workflow = s.workflow.rsplit('/').next().unwrap_or(&s.workflow);
    texts.push(text(
        rect.min + vec2(PAD, 22.0),
        Align2::LEFT_CENTER,
        repo,
        11.0,
        theme::MUTE,
    ));
    texts.push(text(
        rect.min + vec2(PAD, 44.0),
        Align2::LEFT_CENTER,
        workflow,
        15.0,
        theme::FG,
    ));
    let right = rect.max.x - PAD;
    texts.push(text(
        pos2(right, rect.min.y + 40.0),
        Align2::RIGHT_CENTER,
        lang.duration(s.latest_median_duration_seconds),
        24.0,
        theme::FG,
    ));
    let change = s.duration_change_percent;
    let color = match change {
        Some(p) if p >= CHANGE_COLOR => theme::RED,
        Some(p) if p <= -CHANGE_COLOR => theme::GREEN,
        _ => theme::MUTE,
    };
    let since = s.first_day.get(5..).unwrap_or_default();
    let change_line = match change {
        Some(_) => lang.f(
            "change-since",
            &[
                ("change", change_text(change).into()),
                ("since", since.into()),
            ],
        ),
        None => change_text(None),
    };
    texts.push(text(
        pos2(right, rect.min.y + 66.0),
        Align2::RIGHT_CENTER,
        change_line,
        11.0,
        color,
    ));
    texts.push(text(
        pos2(right, rect.min.y + 83.0),
        Align2::RIGHT_CENTER,
        lang.f(
            "median-wait",
            &[(
                "d",
                s.latest_median_wait_seconds
                    .map_or_else(|| "—".to_owned(), |d| lang.duration(d))
                    .into(),
            )],
        ),
        11.0,
        theme::MUTE,
    ));

    // ---- 図 ----
    let wait_label = lang.t("wait-label");
    let chart = Rect::from_min_max(
        pos2(rect.min.x + PAD, rect.min.y + 100.0),
        pos2(
            rect.max.x - PAD - WAIT_LABEL_GAP - estimate_width(&wait_label, WAIT_LABEL_SIZE),
            rect.max.y - 40.0,
        ),
    );
    if chart.height() < 12.0 || slots.is_empty() {
        return;
    }
    let n = slots.len();
    let x_of = |slot: usize| {
        if n > 1 {
            chart.min.x + chart.width() * slot as f32 / (n - 1) as f32
        } else {
            chart.center().x
        }
    };
    // 日の目盛り（下の線の上の小さな刻み）と、初めと終わりの日の字。
    for slot in ticks(n) {
        let x = x_of(slot);
        scene.instances.push(Instance::segment(
            pos2(x, chart.max.y + 2.0),
            pos2(x, chart.max.y + 6.0),
            1.0,
            [1.0; 3],
            0.25,
            1.0,
        ));
    }
    for (slot, align) in [(0, Align2::LEFT_CENTER), (n - 1, Align2::RIGHT_CENTER)] {
        let label = slots[slot].get(5..).unwrap_or_default();
        texts.push(text(
            pos2(x_of(slot), rect.max.y - 16.0),
            align,
            label,
            10.0,
            theme::MUTE,
        ));
    }
    // この札の日を、期間の日の並びの番号に。
    let index: HashMap<&str, usize> = slots
        .iter()
        .enumerate()
        .map(|(k, d)| (d.as_str(), k))
        .collect();
    let present: Vec<(usize, &TrendDay, usize)> = mine
        .iter()
        .filter_map(|&k| {
            index
                .get(days[k].day.as_str())
                .map(|&slot| (slot, &days[k], k))
        })
        .collect();
    let top = nice_ceiling(
        present
            .iter()
            .map(|(_, d, _)| {
                // 待ちの分からない試みの混じる日は、待ちの中央値が run の秒の中央値を越えうるので、上の端に入れる。
                d.p90_duration_seconds
                    .max(d.median_duration_seconds)
                    .max(d.median_wait_seconds.unwrap_or(0))
            })
            .max()
            .unwrap_or(0),
    ) as f32;
    let y_of = |v: i64| chart.max.y - chart.height() * (v as f32 / top).min(1.0);
    // 遅い 1 割（p90）から中ほどまでの面（点を、上・下・上・下… と並べた三角の帯）。
    let [r, g, b] = theme::RUN;
    if present.len() > 1 {
        scene.areas.push(Area {
            points: present
                .iter()
                .flat_map(|(slot, d, _)| {
                    let x = x_of(*slot);
                    [
                        pos2(x, y_of(d.p90_duration_seconds)),
                        pos2(x, y_of(d.median_duration_seconds)),
                    ]
                })
                .collect(),
            color: [r, g, b, 0.16],
        });
    }
    // runner 待ちの中央値の点線（縦は run の秒と同じ目盛り。run の秒は待ちを含むので、ふつう線より下に来る）。
    let waits: Vec<Pos2> = present
        .iter()
        .filter_map(|(slot, d, _)| d.median_wait_seconds.map(|v| pos2(x_of(*slot), y_of(v))))
        .collect();
    for pair in waits.windows(2) {
        dotted(scene, pair[0], pair[1]);
    }
    if let Some(&last) = waits.last() {
        if waits.len() == 1 {
            scene.instances.push(Instance::shape(
                Kind::Dot,
                Rect::from_center_size(last, vec2(3.0, 3.0)),
                1.5,
                theme::WAIT,
                0.9,
                1.0,
            ));
        }
        texts.push(text(
            pos2(chart.max.x + WAIT_LABEL_GAP, last.y),
            Align2::LEFT_CENTER,
            wait_label,
            WAIT_LABEL_SIZE,
            theme::AMBER,
        ));
    }
    // 中ほどの線と点（試みが 5 つより少ない日は中抜きの点）と、落ちた試みの在る日の「×」。
    let line: Vec<Pos2> = present
        .iter()
        .map(|(slot, d, _)| pos2(x_of(*slot), y_of(d.median_duration_seconds)))
        .collect();
    for pair in line.windows(2) {
        scene.instances.push(Instance::segment(
            pair[0],
            pair[1],
            1.6,
            theme::RUN,
            1.0,
            1.2,
        ));
    }
    for ((slot, d, k), &at) in present.iter().zip(&line) {
        let (kind, radius) = if d.count < MIN_RUNS_FOR_CHANGE {
            (Kind::Ring, 3.0)
        } else {
            (Kind::Dot, 3.5)
        };
        scene.instances.push(Instance::shape(
            kind,
            Rect::from_center_size(at, vec2(2.0 * radius, 2.0 * radius)),
            radius,
            theme::RUN,
            1.0,
            1.4,
        ));
        points.push(Point {
            rect: Rect::from_center_size(at, vec2(16.0, 16.0)),
            day: *k,
        });
        if d.failures > 0 {
            let mark = if d.failures == 1 {
                "×".to_owned()
            } else {
                format!("×{}", d.failures)
            };
            texts.push(text(
                pos2(x_of(*slot), chart.max.y + 15.0),
                Align2::CENTER_CENTER,
                mark,
                12.0,
                theme::RED,
            ));
        }
    }
}

/// `from` から `to` への、細い琥珀色の点線（3 点の線を、6 点ごとに）。
fn dotted(scene: &mut Scene, from: Pos2, to: Pos2) {
    let length = from.distance(to);
    let steps = (length / 6.0).floor() as usize;
    let dir = if length > 0.0 {
        (to - from) / length
    } else {
        vec2(0.0, 0.0)
    };
    for k in 0..steps.max(1) {
        let a = from + dir * (6.0 * k as f32);
        let b = from + dir * (6.0 * k as f32 + 3.0).min(length);
        scene
            .instances
            .push(Instance::segment(a, b, 1.2, theme::WAIT, 0.8, 1.0));
    }
}
