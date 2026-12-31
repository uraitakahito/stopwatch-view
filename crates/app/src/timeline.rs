//! 時間の帯の画面（A）の置き方。答えの行・窓・今・画面の大きさから、光の段が描く物（[`Scene`]）と、egui が上に描く字
//! （[`Text`]）と、当たりの四角（[`Hit`]）を作る純な関数（[`layout`]）。egui の `Context` を使わないので、native の試験が
//! そのまま呼べる。決まりの数（段・目盛り・待ちの札・窓の数）は芯（[`stopwatch_view_core::timeline`]）に在る。
//!
//! - 上の段（[`top_bar`]。移りの画面と同じ）: 名・見方の札（タイムライン／推移。押して替える）・期間の字・絞りの札（repo・workflow・
//!   結果。押すと一覧を開く。絞っていれば、その値と「すべて」（押すと外す））・右の端に言葉の札（日本語 / English）。期間の字は、
//!   いちばん長い形が絞りの札の手前に入らない狭い画面では、2 段目の左（名の下）に小さく置く。
//! - 幅の札（[`span_chips`]。帯の画面では窓の長さの [`SPANS`]: 1 時間・6 時間・1 日・7 日。推移の画面では日数）: 絞りの札の左に
//!   置き、いちばん長い形の期間の字（帯の画面は日をまたぐ窓の物）に届く画面では、2 段目（1 段目の期間の字の左の端の下）に小さく置く（窓の長さを
//!   替えても段は替わらない）。今に付いて動く窓の長さと同じ札に下線。読めていない時の字は、2 段目の札の右に寄せる。
//! - 字はみな、言葉（[`Input::lang`]）の file から引く（[`crate::i18n`]）。
//! - 4 つの数の板: 窓の run の数・待ちの遅い 1 割（p90）・いちばん長い待ち（と、長い待ちの本数。押すと順に窓を寄せる）・落ちた数。
//! - 帯の板: repo ごとに 1 行。左に名と本数、右に段を重ねた帯。上と下に時刻の字、板の上・帯の下に時の線。
//!   移りの答え（[`Input::lines`]）が在れば、行の右の端に、その repo の日ごとの run の秒の中ほどの小さな線と「→」（押すと、
//!   その repo に絞った移りの画面へ）。
//! - 下の 8 日の帯: 1 時間ごとの run の数と、今の窓の囲み（掴んで窓を動かす）。
//! - 幅が [`LAPTOP`] 点以下なら、数の板を低くし、名の列を狭める。
//! - run の板を横に置く時は、数の板・帯の板・8 日の帯を、右に空ける幅（[`Input::reserve`]）だけ狭める。
use std::collections::HashMap;

use egui::{Align2, Color32, Pos2, Rect, Stroke, pos2, vec2};
use stopwatch_view_core::api::RunRow;
use stopwatch_view_core::timeline::{
    BADGE_SECONDS, CAP_SECONDS, MAX_LANES, SPANS, Summary, Times, WASH_SECONDS, Window, clusters,
    estimate_width, fit_badges, lanes, local, marks, merge_badges, summarize, ticks, times,
};
use stopwatch_view_core::trends::failed;

use crate::View;
use crate::filter::{Chip, Outcome, short};
use crate::i18n::Lang;
use crate::scene::{Area, Instance, Kind, Panel, Scene};
use crate::theme;

/// この幅（点）以下は、狭い画面の置き方。
pub const LAPTOP: f32 = 1300.0;

/// 長い待ちの札の字の大きさ（点）。札の幅は、この大きさの字の幅（[`Input::measure`]）に、前後の余白を足した物
/// （[`badge_width`]。まとめた札の右の端より左に始まる札は、まとめる）。札と札の間は [`BADGE_GAP`] 以上空ける。
pub const BADGE_SIZE: f32 = 13.0;
const BADGE_PAD: f32 = 10.0;
/// 札の板の高さと、札を置く段（札の在る行だけ、帯の段の塊のすぐ上に空ける）の高さ（点）。札は帯に重ねない。
const BADGE_HEIGHT: f32 = 18.0;
const BADGE_STRIP: f32 = 22.0;
const BADGE_GAP: f32 = 4.0;

/// 太い時の線の間の、いちばん狭い幅（点）。
const TICK_GAP: f32 = 120.0;

/// 帯の太さの上限（点）と、段の間に占める割合。
const BAR: f32 = 11.0;
const LANE_FILL: f32 = 0.6;

/// 段の間の上限（点。段の少ない行で、帯が離れすぎない）。
const MAX_PITCH: f32 = 24.0;

/// repo の行の右の端の線の列の幅・線の幅・線の高さの上限（点）。
const LINE_COLUMN: f32 = 150.0;
const LINE_WIDTH: f32 = 96.0;
const LINE_HEIGHT: f32 = 22.0;

/// 新しい run の、出てくる間の濃さ（0.4 秒を 4 つに分ける）と、輪の濃さ。
const FADE: [f32; 4] = [0.0, 0.35, 0.75, 1.0];
const HALO: [f32; 4] = [0.0, 0.7, 0.25, 0.0];

/// 字 1 つ（egui が描く）。
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub pos: Pos2,
    /// `pos` が字のどこか。
    pub align: Align2,
    pub text: String,
    pub size: f32,
    pub color: Color32,
    /// 字の後ろの板（長い待ちの札）。
    pub plate: Option<Plate>,
}

/// 字の後ろの板: 暗い地に、細い縁。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plate {
    /// 板の四角（幅は字の幅の見積もり。まとめと試験に使う。描く時の幅は、描いた字の幅に合わせる）。
    pub rect: Rect,
    pub fill: Color32,
    pub stroke: Stroke,
}

/// run の当たりの四角。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    /// 答えの行の番号。
    pub row: usize,
}

/// 画面に描く物の入力。
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    /// 答えの行（窓の外の行も入っていてよい）。
    pub rows: &'a [RunRow],
    /// 行に出す repo（名の順）。
    pub repos: &'a [String],
    pub window: Window,
    /// 今（UNIX の秒）。
    pub now: i64,
    /// その地の時刻の、UTC から東への秒。
    pub offset: i64,
    pub selected: Option<i64>,
    /// 出てきている途中の run（(id, 試み) → 0〜1 の進み）。
    pub appearing: &'a HashMap<(i64, u32), f32>,
    /// 8 日の帯の期間と、1 時間ごとの数。
    pub overview: Option<(Window, &'a [u32])>,
    /// 答えを、行の上限で切ったか。
    pub truncated: bool,
    /// 読んでいる・読めなかった訳（答えが無い時に出す）。
    pub loading: bool,
    pub failure: Option<&'a str>,
    /// 前の答えは在るが、読み直せていない時の、最後に読めた時刻（UNIX の秒）。
    pub stale_since: Option<i64>,
    /// 右に空ける幅（点。run の板を横に置く時）。上の段は空けない。
    pub reserve: f32,
    /// 絞り（上の段の札に出す。行はもう絞ってある）。
    pub chips: Chips<'a>,
    /// 今に付いて動く窓の長さ（秒。動かした窓なら無い）。同じ長さの幅の札に下線を引く。
    pub live_span: Option<i64>,
    /// 字の言葉。
    pub lang: Lang,
    /// repo ごとの、日（期間の日の順）の run の秒の中ほど（その日に試みが無ければ無い）。空なら、行の右の端の線を描かない。
    pub lines: &'a HashMap<String, Vec<Option<i64>>>,
    /// 字の幅を量る物（長い待ちの札の幅）。画面は egui の font で量る。無ければ、字の数から見積もる（[`estimate_width`]）。
    pub measure: Option<Measure<'a>>,
}

/// 字と大きさ（点）から、描いた時の幅（点）を返す物。
#[derive(Clone, Copy)]
pub struct Measure<'a>(pub &'a dyn Fn(&str, f32) -> f32);

impl std::fmt::Debug for Measure<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Measure")
    }
}

/// 置いた結果。
#[derive(Clone, Debug)]
pub struct Layout {
    pub scene: Scene,
    pub texts: Vec<Text>,
    /// 後ろの物ほど上に描いた。
    pub hits: Vec<Hit>,
    /// 帯を描く所（x が時刻に当たる）。
    pub lanes: Rect,
    /// 帯の板（掴んで動かす・寄せる所）。
    pub panel: Rect,
    /// 8 日の帯の、数を描く所（x が時刻に当たる）と、その期間。
    pub overview: Rect,
    pub overview_window: Option<Window>,
    /// 長い待ちの数の板（押すと、順に窓を寄せる）。
    pub long_card: Rect,
    /// 上の段の押す所。
    pub bar: Bar,
    /// repo の行の右の端の線と「→」（押すと、その repo に絞った移りの画面へ）。
    pub lines: Vec<(Rect, String)>,
    pub summary: Summary,
    /// 帯の板に描いた run の数（段の上限で描かなかった物を除く）。
    pub drawn: usize,
    /// 押すと必ずその run に当たる点（その run の id）。ブラウザの試験が押す。
    pub probe: Option<(Pos2, i64)>,
}

impl Default for Layout {
    fn default() -> Self {
        Self {
            scene: Scene::default(),
            texts: Vec::new(),
            hits: Vec::new(),
            lanes: Rect::NOTHING,
            panel: Rect::NOTHING,
            overview: Rect::NOTHING,
            overview_window: None,
            long_card: Rect::NOTHING,
            bar: Bar::default(),
            lines: Vec::new(),
            summary: Summary::default(),
            drawn: 0,
            probe: None,
        }
    }
}

impl Layout {
    /// 点 `pos` の上の、いちばん上に描いた run の行の番号。
    pub fn hit(&self, pos: Pos2) -> Option<usize> {
        self.hits
            .iter()
            .rev()
            .find(|h| h.rect.contains(pos))
            .map(|h| h.row)
    }

    /// 帯の所の x を時刻（UNIX の秒）にする。
    pub fn time_at(&self, x: f32, window: Window) -> i64 {
        let at = ((x - self.lanes.min.x) / self.lanes.width().max(1.0)) as f64;
        window.from + (window.seconds() as f64 * at).round() as i64
    }
}

/// 上の段の押す所。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    /// 見方の札（タイムライン・推移）。
    pub tabs: [Rect; 2],
    /// 絞りの札（[`Chip::ALL`] の順。押すと一覧を開く）と、絞っている札の「すべて」（押すと絞りを外す）。
    pub chips: [Rect; 3],
    pub clear: [Option<Rect>; 3],
    /// 言葉の札（押すと、もう一方の言葉へ）。
    pub lang: Rect,
    /// 幅の札（帯の画面では [`SPANS`] の順の窓の長さ、移りの画面では日数の札）。
    pub spans: [Rect; 4],
}

impl Default for Bar {
    fn default() -> Self {
        Self {
            tabs: [Rect::NOTHING; 2],
            chips: [Rect::NOTHING; 3],
            clear: [None; 3],
            lang: Rect::NOTHING,
            spans: [Rect::NOTHING; 4],
        }
    }
}

/// 上の段の絞りの札に出す物。
#[derive(Clone, Copy, Debug, Default)]
pub struct Chips<'a> {
    pub repo: Option<&'a str>,
    /// workflow の file の path。
    pub workflow: Option<&'a str>,
    pub result: Option<Outcome>,
}

impl Chips<'_> {
    /// 札の値の字（絞っていなければ無い）。
    fn value(&self, chip: Chip, lang: Lang) -> Option<String> {
        match chip {
            Chip::Repo => self.repo.map(|r| short(r).to_owned()),
            Chip::Workflow => self.workflow.map(|w| short(w).to_owned()),
            Chip::Result => self.result.map(|o| lang.t(o.label())),
        }
    }
}

/// 言葉の札の字（言葉の名は、どちらの言葉の時も、その言葉で書く）。
const LANG_NAMES: [(Lang, &str); 2] = [(Lang::Ja, "日本語"), (Lang::En, "English")];

/// 上の段: 名・見方の札（`view` の札に下線）・期間の字（`period`）・絞りの札（左から repo・workflow・結果）・言葉の札。
/// 絞っている札は、その値と「すべて」（押すと外す）を出す。移りの画面では、結果の札を淡くする（移りは結果で絞らない）。
/// 期間の字は、いちばん長い形（`period_end` まで。呼ぶ側が測る）が絞りの札の手前に入れば 1 段目に置き、入らない狭い画面では
/// 2 段目の左（名の下）に置く（[`place_period`]）。
#[allow(clippy::too_many_arguments)]
pub(crate) fn top_bar(
    scene: &mut Scene,
    texts: &mut Vec<Text>,
    screen: Rect,
    view: View,
    period: Period<'_>,
    period_end: f32,
    chips: Chips<'_>,
    lang: Lang,
) -> Bar {
    let o = screen.min;
    let at = |x: f32, y: f32| pos2(o.x + x, o.y + y);
    let mut bar = Bar::default();
    texts.push(text(
        at(28.0, 35.0),
        Align2::LEFT_CENTER,
        stopwatch_view_core::NAME,
        20.0,
        theme::FG,
    ));
    // 見方の札の幅は、字の幅に合わせる（2 枚合わせて、期間の字の手前に収まる）。
    let mut tab_x = 230.0;
    for (k, (label, tab)) in [
        (lang.t("tab-timeline"), View::Timeline),
        (lang.t("tab-trends"), View::Trends),
    ]
    .into_iter()
    .enumerate()
    {
        let label_w = estimate_width(&label, 14.0);
        let rect = Rect::from_min_size(at(tab_x, 18.0), vec2(label_w + 24.0, 34.0));
        tab_x += rect.width() + 6.0;
        scene.panels.push(Panel { rect, round: 17.0 });
        let on = tab == view;
        if on {
            let line = Rect::from_min_size(rect.min + vec2(12.0, 30.0), vec2(label_w, 2.5));
            scene
                .instances
                .push(Instance::shape(Kind::Bar, line, 1.2, theme::RUN, 1.0, 1.6));
        }
        bar.tabs[k] = rect;
        let color = if on { theme::FG } else { theme::MUTE };
        texts.push(text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            14.0,
            color,
        ));
    }
    // 言葉の札（右の端）: 今の言葉を明るく。
    let mut cx = screen.width() - 28.0;
    let names: Vec<f32> = LANG_NAMES
        .iter()
        .map(|(_, n)| estimate_width(n, 12.0))
        .collect();
    let lang_w = names.iter().sum::<f32>() + 24.0 + 28.0 + 8.0;
    cx -= lang_w;
    bar.lang = Rect::from_min_size(at(cx, 20.0), vec2(lang_w - 8.0, 30.0));
    scene.panels.push(Panel {
        rect: bar.lang,
        round: 15.0,
    });
    let y = bar.lang.center().y;
    let mut x = bar.lang.min.x + 14.0;
    for (k, (l, name)) in LANG_NAMES.iter().enumerate() {
        if k > 0 {
            texts.push(text(
                pos2(x + 12.0, y),
                Align2::CENTER_CENTER,
                "/",
                12.0,
                theme::MUTE,
            ));
            x += 24.0;
        }
        let color = if *l == lang { theme::FG } else { theme::MUTE };
        texts.push(text(pos2(x, y), Align2::LEFT_CENTER, *name, 12.0, color));
        x += names[k];
    }
    cx -= 4.0;
    // 絞りの札（右から、結果・workflow・repo）。
    let all = lang.t("all");
    let all_w = estimate_width(&all, 12.0) + 20.0;
    for (k, chip) in Chip::ALL.into_iter().enumerate().rev() {
        let value = chips.value(chip, lang);
        let filtered = value.is_some();
        let key = match chip {
            Chip::Repo => "chip-repo",
            Chip::Workflow => "chip-workflow",
            Chip::Result => "chip-result",
        };
        let label = lang.f(
            key,
            &[("value", value.unwrap_or_else(|| all.clone()).into())],
        );
        let cw = estimate_width(&label, 12.0) + 28.0 + 8.0 + if filtered { all_w } else { 0.0 };
        cx -= cw;
        let rect = Rect::from_min_size(at(cx, 20.0), vec2(cw - 8.0, 30.0));
        scene.panels.push(Panel { rect, round: 15.0 });
        bar.chips[k] = rect;
        let faint = view == View::Trends && chip == Chip::Result;
        let color = match (faint, filtered) {
            (true, _) => theme::MUTE.gamma_multiply(0.5),
            (false, true) => theme::FG,
            (false, false) => theme::MUTE,
        };
        texts.push(text(
            pos2(rect.min.x + 14.0, rect.center().y),
            Align2::LEFT_CENTER,
            label,
            12.0,
            color,
        ));
        if filtered {
            texts.push(text(
                pos2(rect.max.x - 14.0, rect.center().y),
                Align2::RIGHT_CENTER,
                all.clone(),
                12.0,
                if faint {
                    theme::ACCENT.gamma_multiply(0.5)
                } else {
                    theme::ACCENT
                },
            ));
            bar.clear[k] = Some(Rect::from_min_max(
                pos2(rect.max.x - all_w - 4.0, rect.min.y),
                rect.max,
            ));
        }
        cx -= 4.0;
    }
    texts.push(place_period(
        o,
        period,
        period_end,
        bar.chips[0].min.x - o.x,
    ));
    bar
}

/// 期間の字の左の端（画面の左からの点。1 段目は見方の札の右、2 段目は幅の札の左の端）。
pub(crate) const PERIOD_X: f32 = 420.0;

/// 期間の字: 期間（`base`）と、それに印（行の上限で切った・記録の初め）を足す `marks`（印が無ければ、そのまま返す）。
/// 2 段目に入らない時に、印を残して期間の側を縮めるため、分けて渡す（[`place_period`]）。
pub(crate) struct Period<'a> {
    pub base: String,
    pub marks: &'a dyn Fn(String) -> String,
}

/// 期間の字を置く（`o` は画面の左上）。いちばん長い形の右の端 `period_end`（印も入れて呼ぶ側が測る）が、絞りの札の左の端
/// `chips_x` の 12 点手前までに入れば、1 段目の [`PERIOD_X`] から 13 点の字で。入らなければ（狭い画面）、2 段目の左（名の下）
/// から、2 段目の幅の札（[`PERIOD_X`] から）の 12 点手前までに、2 段目の札と同じ 11 点の字で置く。それより長い字は、印を残して
/// 期間の終わりを「…」で切り、印だけでも入らなければ、字の終わりを切る。段は、いちばん長い形で判じる（窓を替えても、字が段を
/// 移らない）。1 段目に入らない画面では幅の札も必ず 2 段目なので（[`span_chips`]）、2 段目の左は空いている。
fn place_period(o: Pos2, period: Period<'_>, period_end: f32, chips_x: f32) -> Text {
    let marks = period.marks;
    if period_end + 12.0 <= chips_x {
        return text(
            pos2(o.x + PERIOD_X, o.y + 35.0),
            Align2::LEFT_CENTER,
            marks(period.base),
            13.0,
            theme::MUTE,
        );
    }
    let (left, size) = (28.0, 11.0);
    let max = PERIOD_X - 12.0 - left;
    let fits = |s: &str| estimate_width(s, size) <= max;
    let full = marks(period.base.clone());
    let shown = if fits(&full) {
        full
    } else {
        // 期間の頭から、印を足しても入るいちばん長い所まで（入らなければ、期間は「…」だけ）。
        let chars: Vec<char> = period.base.chars().collect();
        (0..chars.len())
            .rev()
            .map(|n| marks(chars[..n].iter().collect::<String>() + "…"))
            .find(|s| fits(s))
            .unwrap_or_else(|| clip_text(&marks("…".to_owned()), size, max))
    };
    text(
        pos2(o.x + left, o.y + 60.0),
        Align2::LEFT_CENTER,
        shown,
        size,
        theme::MUTE,
    )
}

/// 見積もりの幅（[`estimate_width`]）が `max` を越える字は、終わりを「…」にして `max` に収める。
pub(crate) fn clip_text(s: &str, size: f32, max: f32) -> String {
    if estimate_width(s, size) <= max {
        return s.to_owned();
    }
    let room = max - estimate_width("…", size);
    let mut used = 0.0;
    let mut out: String = s
        .chars()
        .take_while(|c| {
            used += estimate_width(c.encode_utf8(&mut [0; 4]), size);
            used <= room
        })
        .collect();
    out.push('…');
    out
}

/// 幅の札を置き（[`Bar::spans`]）、読めていない字の左の真ん中（画面の左上からの点）を返す。札は `seconds` の長さの字
/// （[`span_text`]）で、絞りの札の左に右へ寄せて並べ、期間の字のいちばん長い形（`period_end` まで。呼ぶ側が測る）に届くなら、
/// 2 段目（1 段目の期間の字の左の端の下）に小さく並べる。`on` と同じ長さの札に下線を引く。帯の画面（窓の長さ）と移りの画面（日数）が使う。
#[allow(clippy::too_many_arguments)]
pub(crate) fn span_chips(
    scene: &mut Scene,
    texts: &mut Vec<Text>,
    bar: &mut Bar,
    screen: Rect,
    period_end: f32,
    seconds: [i64; 4],
    on: Option<i64>,
    lang: Lang,
) -> (f32, f32) {
    let o = screen.min;
    let labels = seconds.map(|s| span_text(s, lang));
    let full: Vec<f32> = labels
        .iter()
        .map(|l| estimate_width(l, 12.0) + 24.0)
        .collect();
    let gap = 4.0;
    let total = full.iter().sum::<f32>() + gap * (full.len() - 1) as f32;
    let right = bar.chips[0].min.x - o.x - 12.0;
    let first_row = right - total >= period_end + 16.0;
    let (mut x, y, h, size) = if first_row {
        (right - total, 20.0, 30.0, 12.0)
    } else {
        (PERIOD_X, 51.0, 18.0, 11.0)
    };
    for (k, label) in labels.into_iter().enumerate() {
        let w = if first_row {
            full[k]
        } else {
            estimate_width(&label, size) + 16.0
        };
        let rect = Rect::from_min_size(pos2(o.x + x, o.y + y), vec2(w, h));
        scene.panels.push(Panel {
            rect,
            round: h / 2.0,
        });
        let chosen = on == Some(seconds[k]);
        if chosen {
            let line = Rect::from_min_size(
                pos2(rect.min.x + 8.0, rect.max.y - 4.0),
                vec2(w - 16.0, 2.0),
            );
            scene
                .instances
                .push(Instance::shape(Kind::Bar, line, 1.0, theme::RUN, 1.0, 1.6));
        }
        texts.push(text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            size,
            if chosen { theme::FG } else { theme::MUTE },
        ));
        bar.spans[k] = rect;
        x += w + gap;
    }
    // 1 段目なら、字は期間の字の下。2 段目なら、札の右に札の真ん中の高さで。
    if first_row {
        (PERIOD_X, 58.0)
    } else {
        (x + 8.0, y + h / 2.0)
    }
}

/// 色（gamma の値）の、取り消しの灰色。
pub(crate) const GREY: [f32; 3] = [0.55, 0.6, 0.68];

/// 札の板の色（暗い地。縁は琥珀色の 1 点）。
const BADGE_BACK: Color32 = Color32::from_rgba_premultiplied(8, 11, 18, 230);
const BADGE_EDGE: Stroke = Stroke {
    width: 1.0,
    color: theme::AMBER,
};

pub(crate) fn text(
    pos: Pos2,
    align: Align2,
    text: impl Into<String>,
    size: f32,
    color: Color32,
) -> Text {
    Text {
        pos,
        align,
        text: text.into(),
        size,
        color,
        plate: None,
    }
}

/// 窓の長さの字（`6 時間`・`45 分`・`2 日`・`1 時間 30 分`、`6 hours`・`45 minutes`・`2 days`・`1 h 30 min`）。
pub fn span_text(seconds: i64, lang: Lang) -> String {
    let m = (seconds + 30) / 60;
    match (m / 1440, m % 1440 / 60, m % 60) {
        (d, 0, 0) if d > 0 => lang.f("span-days", &[("d", d.into())]),
        (0, h, 0) if h > 0 => lang.f("span-hours", &[("h", h.into())]),
        (0, 0, m) => lang.f("span-minutes", &[("m", m.into())]),
        (d, h, m) => {
            let h = d * 24 + h;
            if m == 0 {
                lang.f("span-hours", &[("h", h.into())])
            } else {
                lang.f("span-hours-minutes", &[("h", h.into()), ("m", m.into())])
            }
        }
    }
}

/// その地の時刻の `MM-DD HH:MM`。
pub(crate) fn stamp(seconds: i64, offset: i64) -> String {
    local(seconds, offset).map_or_else(String::new, |(mo, d, h, mi)| {
        format!("{mo:02}-{d:02} {h:02}:{mi:02}")
    })
}

/// 時差の字（`UTC+9`・`UTC−3:30`・`UTC`）。
pub fn offset_text(offset: i64) -> String {
    let m = offset / 60;
    if m == 0 {
        return "UTC".to_owned();
    }
    let sign = if m > 0 { "+" } else { "−" };
    let (h, mm) = (m.abs() / 60, m.abs() % 60);
    if mm == 0 {
        format!("UTC{sign}{h}")
    } else {
        format!("UTC{sign}{h}:{mm:02}")
    }
}

/// 結果の字の名（`locales/*/main.ftl`）。
pub fn result_key(row: &RunRow) -> &'static str {
    match (row.conclusion.as_deref(), row.status.as_str()) {
        (Some("success"), _) => "result-success",
        (Some("failure"), _) => "result-failure",
        (Some("timed_out"), _) => "result-timed-out",
        (Some("startup_failure"), _) => "result-startup-failure",
        (Some("cancelled"), _) => "result-cancelled",
        (Some("skipped"), _) => "result-skipped",
        (Some(_), _) => "result-finished",
        (None, "queued" | "waiting" | "pending" | "requested") => "result-queued",
        (None, _) => "result-running",
    }
}

/// 結果の字。
pub fn result_text(row: &RunRow, lang: Lang) -> String {
    lang.t(result_key(row))
}

/// 読み直せていない時の字（`読めていない（最後に読めたのは 15:42）`。その地の時刻）。
pub fn stale_text(at: i64, offset: i64, lang: Lang) -> String {
    let time = local(at, offset).map_or_else(String::new, |(_, _, h, m)| format!("{h:02}:{m:02}"));
    lang.f("stale", &[("time", time.into())])
}

/// 長い待ちの札の幅（点）: 字の幅（`measure` で量る。無ければ見積もり）と、前後の余白。
pub fn badge_width(count: usize, longest: i64, lang: Lang, measure: Option<Measure<'_>>) -> f32 {
    let text = badge_text(count, longest, lang);
    measure.map_or_else(
        || estimate_width(&text, BADGE_SIZE),
        |m| (m.0)(&text, BADGE_SIZE),
    ) + BADGE_PAD
}

/// 長い待ちの札の字（`! 2分38秒`・`! ×3 ・ いちばん長い 2分38秒`）。
pub fn badge_text(count: usize, longest: i64, lang: Lang) -> String {
    let longest = lang.duration(longest);
    if count == 1 {
        lang.f("badge-one", &[("longest", longest.into())])
    } else {
        lang.f(
            "badge-many",
            &[("n", count.into()), ("longest", longest.into())],
        )
    }
}

/// 画面 `screen` に置く。
pub fn layout(input: &Input<'_>, screen: Rect) -> Layout {
    let mut out = Layout::default();
    let (w, h) = (screen.width(), screen.height());
    let laptop = w <= LAPTOP;
    let o = screen.min;
    let at = |x: f32, y: f32| pos2(o.x + x, o.y + y);
    let window = input.window;
    out.summary = summarize(input.rows, window, input.now);

    // ---- 上の段 ----
    let local_from = stamp(window.from, input.offset);
    let local_to = stamp(window.to, input.offset);
    // 同じ日なら、終わりは時刻だけ。
    let to_text = if local_from.get(..5) == local_to.get(..5) {
        local_to.get(6..).unwrap_or_default().to_owned()
    } else {
        local_to.clone()
    };
    let lang = input.lang;
    let base_text = |to: &str| {
        lang.f(
            "timeline-period",
            &[
                ("repos", input.repos.len().into()),
                ("from", local_from.clone().into()),
                ("to", to.to_owned().into()),
                ("offset", offset_text(input.offset).into()),
            ],
        )
    };
    let with_marks = |text: String| {
        if input.truncated {
            lang.f("with-truncated", &[("text", text.into())])
        } else {
            text
        }
    };
    // 幅の札の段は、日をまたぐ形（いちばん長い形）の期間の字で判じる（窓の長さを替えても、札が段を移らない）。
    let period_end = PERIOD_X + estimate_width(&with_marks(base_text(&local_to)), 13.0);
    out.bar = top_bar(
        &mut out.scene,
        &mut out.texts,
        screen,
        View::Timeline,
        Period {
            base: base_text(&to_text),
            marks: &with_marks,
        },
        period_end,
        input.chips,
        lang,
    );
    let stale_at = span_chips(
        &mut out.scene,
        &mut out.texts,
        &mut out.bar,
        screen,
        period_end,
        SPANS.map(|(_, s)| s),
        input.live_span,
        lang,
    );
    if let Some(at_seconds) = input.stale_since {
        out.texts.push(text(
            at(stale_at.0, stale_at.1),
            Align2::LEFT_CENTER,
            stale_text(at_seconds, input.offset, lang),
            11.0,
            theme::AMBER,
        ));
    }

    // ---- 4 つの数の板 ----
    let main_w = w - 48.0 - input.reserve;
    let card_h = if laptop { 64.0 } else { 74.0 };
    let value_size = if laptop { 22.0 } else { 26.0 };
    let s = &out.summary;
    let wait_text = |v: Option<i64>| v.map_or_else(|| "—".to_owned(), |d| lang.duration(d));
    let cards = [
        (
            lang.f(
                "kpi-runs",
                &[("span", span_text(window.seconds(), lang).into())],
            ),
            s.runs.to_string(),
            theme::FG,
        ),
        (lang.t("kpi-p90-wait"), wait_text(s.p90_wait), theme::AMBER),
        (lang.t("kpi-max-wait"), wait_text(s.max_wait), theme::AMBER),
        (
            lang.t("kpi-failures"),
            lang.f("runs-count", &[("n", s.failures.into())]),
            theme::RED,
        ),
    ];
    let cw = main_w / 4.0;
    for (k, (label, value, color)) in cards.into_iter().enumerate() {
        let rect = Rect::from_min_size(
            at(24.0 + cw * k as f32 + 5.0, 72.0),
            vec2(cw - 10.0, card_h),
        );
        out.scene.panels.push(Panel { rect, round: 14.0 });
        out.texts.push(text(
            rect.min + vec2(19.0, 20.0),
            Align2::LEFT_CENTER,
            label,
            12.0,
            theme::MUTE,
        ));
        out.texts.push(text(
            rect.min + vec2(19.0, card_h - 26.0),
            Align2::LEFT_CENTER,
            value,
            value_size,
            color,
        ));
        if k == 2 {
            out.long_card = rect;
            let n = s.long_waits.len();
            let note = if n == 0 {
                lang.t("long-waits-none")
            } else {
                lang.f("long-waits", &[("n", n.into())])
            };
            let color = if n == 0 { theme::MUTE } else { theme::AMBER };
            out.texts.push(text(
                pos2(rect.max.x - 16.0, rect.max.y - 22.0),
                Align2::RIGHT_CENTER,
                note,
                12.0,
                color,
            ));
        }
    }

    // ---- 帯の板 ----
    let py = 72.0 + card_h + 14.0;
    let ph = (h - py - 90.0 - 22.0).max(160.0);
    let panel = Rect::from_min_size(at(24.0, py), vec2(main_w, ph));
    out.panel = panel;
    out.scene.panels.push(Panel {
        rect: panel,
        round: 20.0,
    });
    let name_col = if laptop { 120.0 } else { 150.0 };
    let lx = panel.min.x + name_col;
    let line_column = if input.lines.is_empty() {
        0.0
    } else {
        LINE_COLUMN
    };
    let lw = (panel.width() - name_col - 24.0 - line_column).max(10.0);
    let top = panel.min.y + 40.0;
    let avail = panel.height() - 64.0;
    out.lanes = Rect::from_min_size(pos2(lx, top), vec2(lw, avail));
    let span = window.seconds().max(1) as f32;
    let x_of = |t: i64| lx + lw * ((t - window.from) as f32 / span);
    let right = lx + lw;

    // 時の線（板の上・帯の下）と、上と下の時刻の字。
    let step = ticks(window.seconds(), lw, TICK_GAP);
    let majors = marks(window, step.major, input.offset);
    for t in marks(window, step.minor, input.offset) {
        if (t + input.offset).rem_euclid(step.major) == 0 {
            continue;
        }
        let x = x_of(t);
        out.scene.instances.push(Instance::segment(
            pos2(x, top - 4.0),
            pos2(x, top + avail + 4.0),
            1.0,
            [1.0; 3],
            0.07,
            1.0,
        ));
    }
    for &t in &majors {
        let x = x_of(t);
        out.scene.instances.push(Instance::segment(
            pos2(x, top - 6.0),
            pos2(x, top + avail + 6.0),
            1.0,
            [1.0; 3],
            0.16,
            1.0,
        ));
        let label = local(t, input.offset).map_or_else(String::new, |(mo, d, hh, mm)| {
            if step.major >= 86_400 || (hh, mm) == (0, 0) {
                format!("{mo:02}-{d:02}")
            } else {
                format!("{hh:02}:{mm:02}")
            }
        });
        for y in [top - 16.0, top + avail + 16.0] {
            out.texts.push(text(
                pos2(x, y),
                Align2::CENTER_CENTER,
                label.clone(),
                11.0,
                theme::MUTE,
            ));
        }
    }

    // 窓に重なる試みを、repo ごとに。
    let visible: Vec<(usize, Times)> = input
        .rows
        .iter()
        .enumerate()
        .map(|(k, row)| (k, times(row, input.now)))
        .filter(|(_, t)| t.end > window.from && t.start < window.to)
        .collect();
    let mut groups: HashMap<&str, Vec<usize>> = HashMap::new();
    for (v, (k, _)) in visible.iter().enumerate() {
        groups
            .entry(input.rows[*k].repo.as_str())
            .or_default()
            .push(v);
    }
    let placed: Vec<Vec<Option<usize>>> = input
        .repos
        .iter()
        .map(|repo| {
            let members = groups.get(repo.as_str()).map_or(&[][..], Vec::as_slice);
            let spans: Vec<(i64, i64)> = members
                .iter()
                .map(|&v| (visible[v].1.start, visible[v].1.end))
                .collect();
            lanes(&spans, MAX_LANES)
        })
        .collect();
    let used: Vec<usize> = placed
        .iter()
        .map(|p| p.iter().flatten().map(|l| l + 1).max().unwrap_or(0))
        .collect();
    let weights: Vec<f32> = used
        .iter()
        .map(|&n| {
            if n == 0 {
                1.0
            } else {
                n.clamp(2, MAX_LANES) as f32
            }
        })
        .collect();
    let total: f32 = weights.iter().sum::<f32>().max(1.0);
    // 長い待ちの札の在る行は、札の段の高さを先に取り、残りを段の数で分ける（札の無い行の段の間は狭めない）。
    let strips: Vec<f32> = input
        .repos
        .iter()
        .map(|repo| {
            let members = groups.get(repo.as_str()).map_or(&[][..], Vec::as_slice);
            let long = members
                .iter()
                .any(|&v| visible[v].1.wait.is_some_and(|w| w >= BADGE_SECONDS));
            if long { BADGE_STRIP } else { 0.0 }
        })
        .collect();
    let lanes_avail = (avail - strips.iter().sum::<f32>()).max(0.0);

    let mut ry = top;
    for (r, repo) in input.repos.iter().enumerate() {
        let members = groups.get(repo.as_str()).map_or(&[][..], Vec::as_slice);
        let strip = strips[r];
        let lh = strip + lanes_avail * weights[r] / total;
        let nl = weights[r];
        let pitch = ((lh - strip - 8.0) / nl).clamp(1.0, MAX_PITCH);
        let bh = (pitch * LANE_FILL).clamp(3.0, BAR);
        // 札の段と段の塊を合わせて、行の縦の真ん中に置く（札は、段の塊のすぐ上）。
        let block = pitch * nl;
        let strip_y = ry + (lh - strip - block) / 2.0;
        let y0 = strip_y + strip;
        let lane_y = |lane: usize| y0 + pitch * lane as f32 + (pitch - bh) / 2.0;
        let name = repo.rsplit('/').next().unwrap_or(repo);
        out.texts.push(text(
            pos2(panel.min.x + 22.0, ry + lh / 2.0 - 7.0),
            Align2::LEFT_CENTER,
            name,
            13.0,
            theme::FG,
        ));
        out.texts.push(text(
            pos2(panel.min.x + 22.0, ry + lh / 2.0 + 10.0),
            Align2::LEFT_CENTER,
            lang.f("runs-count", &[("n", members.len().into())]),
            10.0,
            theme::MUTE,
        ));

        if let Some(values) = input.lines.get(repo) {
            let rect = Rect::from_min_size(
                pos2(
                    panel.max.x - LINE_COLUMN + 12.0,
                    ry + (lh - LINE_HEIGHT.min(lh - 8.0).max(6.0)) / 2.0,
                ),
                vec2(LINE_WIDTH, LINE_HEIGHT.min(lh - 8.0).max(6.0)),
            );
            line(&mut out.scene, rect, values);
            let arrow = pos2(rect.max.x + 14.0, ry + lh / 2.0);
            out.texts
                .push(text(arrow, Align2::LEFT_CENTER, "→", 13.0, theme::ACCENT));
            let hit = Rect::from_min_max(
                pos2(rect.min.x - 4.0, ry + 2.0),
                pos2(panel.max.x - 8.0, ry + lh - 2.0),
            );
            out.lines.push((hit, repo.clone()));
        }

        let mut badges: Vec<(f32, i64)> = Vec::new();
        let mut washes: Vec<(f32, f32)> = Vec::new();
        let mut over: Vec<(f32, f32)> = Vec::new();
        for (m, &v) in members.iter().enumerate() {
            let (k, t) = (&visible[v].0, &visible[v].1);
            let row = &input.rows[*k];
            let lane = placed[r][m];
            let wait = t.wait.unwrap_or(0);
            // 30 秒以上の待ちは、行の地に、その間だけ琥珀色を敷く（段に置かない試みの物も。重なる間は後で 1 つにする）。
            if wait >= WASH_SECONDS {
                for &(a, b) in &t.waits {
                    let (xa, xb) = (x_of(a).max(lx), x_of(b).min(right));
                    if xb < lx || xa > right {
                        continue;
                    }
                    let mid = (xa + xb) / 2.0;
                    let half = ((xb - xa) / 2.0).max(4.0);
                    washes.push((mid - half, mid + half));
                }
            }
            let x_start = x_of(t.front.map_or(t.start, |f| f.0)).max(lx);
            let Some(lane) = lane else {
                over.push((x_of(t.start).max(lx), x_of(t.end).min(right)));
                if wait >= BADGE_SECONDS {
                    badges.push((x_start, wait));
                }
                continue;
            };
            let y = lane_y(lane);
            if wait >= BADGE_SECONDS {
                badges.push((x_start, wait));
            }
            let progress = input
                .appearing
                .get(&(row.id, row.attempt))
                .copied()
                .unwrap_or(1.0);
            let stage = ((progress * 4.0) as usize).min(3);
            let alpha = FADE[stage];
            // 帯の長さは、時間の幅と太さの大きい方（短い run は丸い点。どの倍率でも潰れた楕円にしない）。
            let x0 = x_of(t.start).max(lx).min(right - bh);
            let x1 = x_of(t.end).min(right);
            let width = (x1 - x0).max(bh);
            let tube = Rect::from_min_size(pos2(x0, y), vec2(width, bh));
            let (kind, color, emit) = if failed(row.conclusion.as_deref()) {
                (Kind::Fail, theme::FAIL, 1.3)
            } else if row.conclusion.as_deref() == Some("cancelled") {
                (Kind::Bar, GREY, 0.8)
            } else {
                (Kind::Bar, theme::RUN, 1.15)
            };
            out.scene
                .instances
                .push(Instance::shape(kind, tube, bh / 2.0, color, alpha, emit));
            // 待ち（job を聞いていない試みは描かない）: 帯の前に縞。太さより短ければ、8 秒以上の時だけ左に小さな印。
            if let Some((a, b)) = t.front {
                let (wa, wb) = (x_of(a).max(lx), x_of(b).min(right));
                if wb - wa >= bh {
                    let rect = Rect::from_min_max(pos2(wa, y), pos2(wb, y + bh));
                    out.scene.instances.push(Instance::shape(
                        Kind::Wait,
                        rect,
                        bh / 2.0,
                        theme::WAIT,
                        alpha,
                        1.0,
                    ));
                } else if b - a >= CAP_SECONDS {
                    let cap =
                        Rect::from_min_size(pos2(x0 - 2.0, y + bh * 0.15), vec2(3.0, bh * 0.7));
                    out.scene.instances.push(Instance::shape(
                        Kind::Bar,
                        cap,
                        1.5,
                        theme::WAIT,
                        alpha,
                        1.0,
                    ));
                }
            }
            // 走っている run は、今の端を少し明るく。
            if t.running {
                let r = bh * 0.35;
                let dot = Rect::from_center_size(
                    pos2(x0 + width - bh / 2.0, y + bh / 2.0),
                    vec2(2.0 * r, 2.0 * r),
                );
                out.scene.instances.push(Instance::shape(
                    Kind::Dot,
                    dot,
                    r,
                    theme::RUN,
                    alpha,
                    2.2,
                ));
            }
            if HALO[stage] > 0.0 {
                let ring = Rect::from_center_size(
                    pos2(x0 + width, y + bh / 2.0),
                    vec2(bh * 2.2, bh * 2.2),
                );
                out.scene.instances.push(Instance::shape(
                    Kind::Ring,
                    ring,
                    bh * 1.1,
                    theme::RUN,
                    HALO[stage],
                    1.2,
                ));
            }
            // 落ちた run には「×」（色だけで分けない）。
            if kind == Kind::Fail {
                out.texts.push(text(
                    pos2(x0 + width + 4.0, y + bh / 2.0),
                    Align2::LEFT_CENTER,
                    "×",
                    bh + 3.0,
                    theme::RED,
                ));
            }
            if input.selected == Some(row.id) {
                out.scene.instances.push(Instance::shape(
                    Kind::Ring,
                    tube.expand(3.0),
                    bh / 2.0 + 3.0,
                    [1.0; 3],
                    0.9,
                    1.0,
                ));
            }
            out.hits.push(Hit {
                rect: tube.expand(2.0),
                row: *k,
            });
            out.drawn += 1;
        }

        // 待ちの地: 重なる間を 1 つにして敷く（濃さが重なりの数で変わらない）。
        washes.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut joined: Vec<(f32, f32)> = Vec::new();
        for (a, b) in washes {
            match joined.last_mut() {
                Some(last) if a <= last.1 => last.1 = last.1.max(b),
                _ => joined.push((a, b)),
            }
        }
        for (a, b) in joined {
            wash(&mut out.scene, a, b, ry + 2.0, ry + lh - 2.0);
        }
        // 段に置けなかった試みの数を、その時の所の右に「+N」。
        let starts: Vec<f32> = over.iter().map(|o| o.0).collect();
        for group in clusters(&starts, 40.0) {
            let end = group.iter().map(|&g| over[g].1).fold(lx, f32::max);
            let x = (end + 6.0).min(right - 24.0);
            out.texts.push(text(
                pos2(x, lane_y(MAX_LANES - 1) + bh / 2.0),
                Align2::LEFT_CENTER,
                format!("+{}", group.len()),
                10.0,
                theme::FG,
            ));
        }
        // 1 分以上の待ちは、札の段に「!」と長さの札（待ちの始まりの x。まとめた札の右の端より左に始まる札は、1 つにまとめる）。
        // 右の端で寄せた札も、前の札に重ねない（[`fit_badges`]）。
        let width = |count, longest| badge_width(count, longest, lang, input.measure);
        let merged = merge_badges(&badges, width);
        for (badge, x) in fit_badges(merged, width, lx, right, BADGE_GAP) {
            let width = width(badge.count, badge.longest);
            let rect = Rect::from_min_size(
                pos2(x, strip_y + (BADGE_STRIP - BADGE_HEIGHT) / 2.0),
                vec2(width, BADGE_HEIGHT),
            );
            out.texts.push(Text {
                plate: Some(Plate {
                    rect,
                    fill: BADGE_BACK,
                    stroke: BADGE_EDGE,
                }),
                ..text(
                    pos2(x + BADGE_PAD / 2.0, rect.center().y),
                    Align2::LEFT_CENTER,
                    badge_text(badge.count, badge.longest, lang),
                    BADGE_SIZE,
                    theme::AMBER,
                )
            });
        }

        ry += lh;
        if r + 1 < input.repos.len() {
            out.scene.instances.push(Instance::segment(
                pos2(panel.min.x + 16.0, ry),
                pos2(panel.max.x - 16.0, ry),
                1.0,
                [1.0; 3],
                0.05,
                1.0,
            ));
        }
    }
    if input.repos.is_empty() || visible.is_empty() {
        let (message, color) = match (input.failure, input.loading) {
            (Some(why), _) => (lang.f("failed", &[("why", why.into())]), theme::RED),
            (None, true) => (lang.t("loading"), theme::MUTE),
            (None, false) => (lang.t("no-runs-window"), theme::MUTE),
        };
        out.texts.push(text(
            out.lanes.center(),
            Align2::CENTER_CENTER,
            message,
            14.0,
            color,
        ));
    }

    // 押すと必ずその run に当たる点（上に重なる run の無い、初めの物）。
    out.probe = out.hits.iter().find_map(|h| {
        let c = h.rect.center();
        (out.hit(c) == Some(h.row)).then(|| (c, input.rows[h.row].id))
    });

    // ---- 下の 8 日の帯 ----
    let oy = panel.max.y + 14.0;
    let strip = Rect::from_min_size(pos2(panel.min.x, oy), vec2(main_w, 78.0));
    out.scene.panels.push(Panel {
        rect: strip,
        round: 14.0,
    });
    out.texts.push(text(
        strip.min + vec2(20.0, 15.0),
        Align2::LEFT_CENTER,
        lang.t("overview-label"),
        11.0,
        theme::MUTE,
    ));
    let bars = Rect::from_min_max(strip.min + vec2(20.0, 28.0), strip.max - vec2(20.0, 6.0));
    out.overview = bars;
    if let Some((range, counts)) = input.overview {
        out.overview_window = Some(range);
        let ospan = range.seconds().max(1) as f32;
        let ox = |t: i64| bars.min.x + bars.width() * ((t - range.from) as f32 / ospan);
        let most = counts.iter().copied().max().unwrap_or(0).max(1) as f32;
        let bw = bars.width() / counts.len().max(1) as f32;
        let bin = range.seconds() / counts.len().max(1) as i64;
        for (k, &c) in counts.iter().enumerate() {
            if c == 0 {
                continue;
            }
            let t0 = range.from + bin * k as i64;
            let inside = t0 + bin > window.from && t0 < window.to;
            let bh = (bars.height() - 4.0) * c as f32 / most;
            let rect = Rect::from_min_size(
                pos2(bars.min.x + bw * k as f32, bars.max.y - bh),
                vec2((bw - 0.8).max(1.0), bh),
            );
            let (color, alpha, emit) = if inside {
                (theme::RUN, 1.0, 1.0)
            } else {
                ([0.5, 0.55, 0.65], 0.35, 0.6)
            };
            out.scene
                .instances
                .push(Instance::shape(Kind::Bar, rect, 0.0, color, alpha, emit));
        }
        let (a, b) = (
            ox(window.from).clamp(bars.min.x, bars.max.x),
            ox(window.to).clamp(bars.min.x, bars.max.x),
        );
        let mid = (a + b) / 2.0;
        let half = ((b - a) / 2.0).max(3.0);
        let frame = Rect::from_min_max(
            pos2(mid - half - 1.0, bars.min.y - 2.0),
            pos2(mid + half + 1.0, bars.max.y + 2.0),
        );
        out.scene.instances.push(Instance::shape(
            Kind::Ring,
            frame,
            5.0,
            theme::RUN,
            0.9,
            1.0,
        ));
    }
    out
}

/// repo の行の右の端の小さな線: 日の順の値（無い日は飛ばして、前後の在る日を結ぶ）を、`rect` の高さに、その repo の
/// いちばん大きい値を上の端にして描く。値が 1 つだけなら点。終わりの値に点。
fn line(scene: &mut Scene, rect: Rect, values: &[Option<i64>]) {
    let n = values.len();
    let most = values.iter().flatten().copied().max().unwrap_or(0).max(1) as f32;
    let points: Vec<Pos2> = values
        .iter()
        .enumerate()
        .filter_map(|(k, v)| {
            let x = if n > 1 {
                rect.min.x + rect.width() * k as f32 / (n - 1) as f32
            } else {
                rect.center().x
            };
            v.map(|v| pos2(x, rect.max.y - rect.height() * v as f32 / most))
        })
        .collect();
    for pair in points.windows(2) {
        scene.instances.push(Instance::segment(
            pair[0],
            pair[1],
            1.4,
            theme::RUN,
            0.9,
            1.0,
        ));
    }
    if let Some(&last) = points.last() {
        scene.instances.push(Instance::shape(
            Kind::Dot,
            Rect::from_center_size(last, vec2(4.0, 4.0)),
            2.0,
            theme::RUN,
            1.0,
            1.4,
        ));
    }
}

/// 行の地に、琥珀色を敷く（面。形より下に描く）。
fn wash(scene: &mut Scene, x0: f32, x1: f32, y0: f32, y1: f32) {
    scene.areas.push(Area {
        points: vec![pos2(x0, y0), pos2(x1, y0), pos2(x0, y1), pos2(x1, y1)],
        color: theme::WASH,
    });
}
