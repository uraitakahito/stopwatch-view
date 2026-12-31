//! stopwatch-view の画面（egui）。WebAssembly にして、server が配る。
//!
//! 見方は 2 つ: 時間の帯の画面（帯。選んだ run を開く板も）と、速さの移りの画面（移り）。上の札で替える（替える動きは無い）。
//! - [`App`]: 画面の状態。HTTP を持たない: 読む物を [`App::requests`] で出し、答えを [`App::answered`] で受ける（ブラウザでは
//!   `web` が読む）。今の時刻も外から渡す（[`App::set_now`]）。だから native の試験が、答えを渡して画面を見られる。
//!   字と部品は egui が描き、その下に描く板と形は [`Scene`] にして出す（[`App::scene`]）。
//! - [`timeline`] は、答えと窓と画面の大きさから、板・形・字・当たりを置く純な関数。決まりの数は芯
//!   （`stopwatch_view_core::timeline`）に在る。
//! - [`trends`] は、`/api/trends` の答えと画面の大きさから、移りの画面の札・図・字・押す所を置く純な関数。日の並び・並べる順・
//!   repo の日の中ほど（帯の画面の行の線）は芯（`stopwatch_view_core::trends`）に在る。
//! - [`run`] は、`/api/runs/{id}` の答えと画面の大きさから、run の板の形・字・押す所を置く純な関数。job と step の並びは芯
//!   （`stopwatch_view_core::run`）に在る。
//! - [`scene`] は、光の段が描く物（形・板・面）の、ただの値。
//! - [`light`] は、見た目「ガラスと光」の、GPU で描く段の並び（GPU で動かすのは wasm の時だけ）。
//! - [`bench`] は、描く速さを測る入口（URL の `#bench=<数>`）の、作り物の画面と、枚の時刻の数え。
//! - [`theme`] は、色と、egui の見た目の決まり。
//! - [`filter`] は、絞り（repo・workflow・結果）の決まり。[`hash`] は、URL の `#` を読む・書く純な関数。
//! - [`i18n`] は、字の言葉（日本語と英語。`locales/*/main.ftl`）。
//! - `web`（wasm の時だけ）: ブラウザの入口。JavaScript（`boot.js`）が呼ぶ `WebHandle`。
//!
//! 動きは、新しい run が出てくる時の 0.4 秒だけ（濃さ 0・0.35・0.75・1 と、輪）。動きを減らす設定
//! （`prefers-reduced-motion`）では、それも無く、egui の部品の動き（`animation_time`・送りの動き）も 0 にする。ほかの間は
//! 止まっていて、描き直し続けない（移りの画面には動きが無い）。
pub mod bench;
pub mod filter;
pub mod hash;
pub mod i18n;
// GPU で動かす所（light/run.rs）は wasm の時だけ在り、native では段の表を試験だけが読む。
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod light;
pub mod run;
pub mod scene;
pub mod theme;
pub mod timeline;
pub mod trends;
#[cfg(target_arch = "wasm32")]
mod web;

use std::collections::{BTreeSet, HashMap};

use egui::{Pos2, Rect, RichText};
use stopwatch_view_core::api::{
    ReposAnswer, RunAnswer, RunRow, TimelinesAnswer, TrendDay, TrendsAnswer,
};
use stopwatch_view_core::run::outdated;
use stopwatch_view_core::timeline::{
    DEFAULT_WINDOW_SECONDS, MAX_WINDOW_SECONDS, SPANS, Window, density, next_long_wait, rfc3339,
    times,
};
use stopwatch_view_core::trends::{
    DEFAULT_TREND_DAYS, TREND_DAYS, day_bounds, local_days, repo_days, trend_window,
};

use filter::{Chip, Filters, Outcome, counts, short};
use hash::Params;
use i18n::Lang;
pub use scene::Scene;
use timeline::{Bar, Chips, Input, Layout, Measure, Text, layout, result_text};

/// 開いている間、`/api/timelines` を読み直す間（ミリ秒）。隠れた tab では読まない（ブラウザが描くのを止める）。
pub const POLL_MS: f64 = 15_000.0;

/// 窓が [`SLOW_POLL_SECONDS`] 以上の時の、`/api/timelines` を読み直す間（ミリ秒）。長い窓では画面の 1 点が数分に当たり、15 秒では
/// 見た目が変わらないのに、上流から多くの頁を読み直すため。
pub const SLOW_POLL_MS: f64 = 60_000.0;
pub const SLOW_POLL_SECONDS: i64 = 24 * 60 * 60;

/// 8 日の帯と、repo の一覧（測る repo は増え減りする）を読み直す間（ミリ秒）。
pub const OVERVIEW_MS: f64 = 300_000.0;
pub const REPOS_MS: f64 = 300_000.0;

/// 移りの答え（移りの画面では選んだ日数、帯の画面では行の線のための 8 日）を読み直す間（ミリ秒）。読めなければ 15 秒後。
pub const TRENDS_MS: f64 = 300_000.0;

/// 移りの画面で、札の段を 1 段送るホイールの量（点）。
const ROW_SCROLL: f32 = 60.0;

/// 絞りの一覧の高さの上限（点。入りきらない選びは、一覧の中で送る）。
const MENU_HEIGHT: f32 = 420.0;

/// 新しい run が出てくる長さ（ミリ秒）。
pub const APPEAR_MS: f64 = 400.0;

/// 8 日の帯の区切りの数（1 時間ごと）。
const OVERVIEW_BINS: usize = 8 * 24;

/// 見方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// 時間の帯（帯）。
    #[default]
    Timeline,
    /// 速さの移り（移り）。
    Trends,
}

impl View {
    /// URL の `#` の `view=` の字（`data-view` も）。
    pub fn name(self) -> &'static str {
        match self {
            Self::Timeline => "timeline",
            Self::Trends => "trends",
        }
    }
}

/// 画面が server に読みに行く物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// `/api/repos`（行に出す repo の一覧）。
    Repos,
    /// `/api/timelines`（見えている窓）。
    Timelines {
        window: Window,
        repo: Option<String>,
    },
    /// `/api/timelines`（下の 8 日の帯）。
    Overview { window: Window },
    /// `/api/runs/{id}`（開いた run の板）。
    Run { id: i64 },
    /// `/api/trends`（移りの画面では選んだ日数（[`trend_window`]）、帯の画面では行の線のための今に終わる 8 日）。repo は絞らない
    /// （絞りは画面がする）。
    Trends { window: Window, offset_minutes: i32 },
}

impl Request {
    /// 読むパス（同じ源の server）。
    pub fn path(&self) -> String {
        let query = |window: &Window, repo: &Option<String>| {
            let mut q = format!(
                "from={}&to={}",
                rfc3339(window.from).unwrap_or_default(),
                rfc3339(window.to).unwrap_or_default()
            );
            if let Some(repo) = repo {
                q.push_str("&repo=");
                q.push_str(repo);
            }
            q
        };
        match self {
            Self::Repos => "/api/repos".to_owned(),
            Self::Timelines { window, repo } => format!("/api/timelines?{}", query(window, repo)),
            Self::Overview { window } => format!("/api/timelines?{}", query(window, &None)),
            Self::Run { id } => format!("/api/runs/{id}"),
            Self::Trends {
                window,
                offset_minutes,
            } => format!(
                "/api/trends?{}&offset={offset_minutes}",
                query(window, &None)
            ),
        }
    }
}

/// 画面の今の状態（ブラウザでは `document.body` の `data-` の欄に書く。ブラウザの試験が読む）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// `loading`・`ready`・`stale`（前の答えを出しているが、読み直せていない）・`error`。
    pub state: &'static str,
    /// 帯の板に描いた run の数。
    pub drawn: usize,
    /// 押すと必ずその run に当たる点（画面の点の `x,y`）と、その run の id。無ければ空。
    pub probe: String,
    pub probe_run: String,
    /// 選んだ run の id（無ければ空）。
    pub selected: String,
    /// 窓（`<from>/<to>`。RFC 3339）。
    pub window: String,
    /// run の板: 閉じていれば空、`loading`・`ready`・`error`。
    pub panel: &'static str,
    /// run の板に出している試みの job の数と、GitHub の画面（読めていなければ 0 と空）。
    pub panel_jobs: usize,
    pub panel_url: String,
    /// 見方（`timeline`・`trends`）。
    pub view: &'static str,
    /// 移りの画面の、絞りに合う札の数（帯の画面では 0）。
    pub cards: usize,
    /// 帯の画面の、初めの repo の行の線（押すと移りの画面へ）の点（`x,y`）と、その repo（無ければ空）。
    pub line_probe: String,
    pub line_repo: String,
    /// もう一方の見方の札の点（`x,y`）。
    pub tab_probe: String,
    /// 字の言葉（`ja`・`en`）。
    pub lang: &'static str,
    /// 帯の画面の、窓に始まった run の数（数の板の初めの値。絞りに合う物。移りの画面では 0）。
    pub runs: usize,
    /// workflow の絞りの札の点（`x,y`。押すと一覧を開く）と、開いている一覧（`repo`・`workflow`・`result`。閉じていれば空）。
    pub chip_probe: String,
    pub menu: &'static str,
}

/// 読めなかった訳（画面に出す時に、言葉の字にする）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Failure {
    /// 答えの形が違う。
    Shape,
    /// server に届かない。
    Unreachable,
    /// server が返した誤りの `message`（server の字のまま）。
    Message(String),
    /// server が 200 でない状態を、`message` なしで返した。
    Status(u16),
}

impl Failure {
    /// 画面に出す字。
    pub fn text(&self, lang: Lang) -> String {
        match self {
            Self::Shape => lang.t("error-shape"),
            Self::Unreachable => lang.t("error-unreachable"),
            Self::Message(m) => m.clone(),
            Self::Status(s) => lang.f("error-status", &[("status", (*s).into())]),
        }
    }
}

/// 絞りの一覧の選び 1 つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    /// 選ぶと絞る値（repo の名・workflow の file の path・結果の `result=` の字）。無ければ「すべて」（絞りを外す）。
    pub value: Option<String>,
    pub label: String,
    /// 数（帯の画面では、窓に始まった run のうち、ほかの絞りに合う物。移りの画面では、選んだ日数の試みの数）。
    pub count: Option<usize>,
}

/// 読んだ run（id ごとに、memory に控える）。
#[derive(Debug, Default)]
struct RunEntry {
    answer: Option<RunAnswer>,
    /// 答えが無い時の、読めなかった訳。
    failure: Option<Failure>,
    asking: bool,
    /// 最後に答えを受けた時刻（読めなかった時も。ミリ秒）。
    at: f64,
}

impl RunEntry {
    /// 読みに行くか（`now_ms` は今、`rows` は時間の帯の答えの、同じ run の行）。読んでいる間は行かない。まだ読んでいなければ
    /// すぐ。ほかは、前に答えを受けてから 15 秒たち、読めなかったか、控えた答えが古い（[`outdated`]）時。
    fn due(&self, now_ms: f64, rows: &[RunRow]) -> bool {
        if self.asking {
            return false;
        }
        let waited = now_ms - self.at >= POLL_MS;
        match &self.answer {
            None if self.failure.is_none() => true,
            None => waited,
            Some(answer) => waited && outdated(answer, rows),
        }
    }
}

/// 画面。
#[derive(Debug)]
pub struct App {
    view: View,
    window: Window,
    /// 窓が今に付いて動くか（窓を動かすと外れる）。
    live: bool,
    repo: Option<String>,
    /// 画面が行から絞る物（workflow と結果）。
    filters: Filters,
    selected: Option<i64>,
    /// ブラウザの言葉と、URL の `#` か言葉の札で選んだ言葉（選んでいれば、`#` に `lang=` を書く）。
    browser_lang: Lang,
    chosen_lang: Option<Lang>,
    /// 開いている絞りの一覧。
    menu: Option<Chip>,
    /// 今（UNIX の時刻。ミリ秒）。
    now_ms: f64,
    /// その地の時刻の、UTC から東への秒。
    offset: i64,
    reduced_motion: bool,
    /// egui の部品の動きを、どちらの設定に合わせたか（まだ合わせていなければ無い）。
    styled_motion: Option<bool>,
    /// `/api/repos` の repo の名と、いちばん早い `recordedSince`（UNIX の秒。記録はこれより前に無い）。
    listed: Vec<String>,
    recorded_since: Option<i64>,
    answer: Option<TimelinesAnswer>,
    /// 窓の答えの行のうち、workflow と結果の絞りに合う物（帯・数の板・重ねた中身は、これを使う）。
    shown: Vec<RunRow>,
    /// 8 日の帯の期間と、試みの始まり。
    overview: Option<(Window, Vec<u32>)>,
    /// 出てきている run と、出始めた時刻（ミリ秒）。
    born: HashMap<(i64, u32), f64>,
    /// これまでの答えの、いちばん新しい始まり（これより後に始まった run を、新しいと見る）。
    newest: Option<i64>,
    /// 読んでいる窓の問いを、今に付いて動く窓のまま出し、前の答えからも窓を動かしていないか（その答えの新しい run だけを
    /// 出てくるように描く。窓を動かした後の初めの答えは、`newest` を進めるだけ）。
    asking_live: bool,
    /// 窓の答えを、今に付いて動く窓で、窓を動かさずに読んだか。
    loaded_live: bool,
    failure: Option<Failure>,
    /// 読んでいる窓・読み終えた窓と、その時刻（ミリ秒）・次に読んでよい時刻（読めなかった時に待つ）。
    asking: Option<Window>,
    loaded: Option<Window>,
    loaded_at: f64,
    retry_at: f64,
    overview_asking: bool,
    overview_at: Option<f64>,
    /// repo の一覧を読んでいるか・最後に読めた時刻・次に読んでよい時刻（読めなかった時に待つ）。
    repos_asking: bool,
    repos_at: Option<f64>,
    repos_retry_at: f64,
    /// 窓を掴んで動かしている（その間は読まない）。
    dragging: bool,
    /// 長い待ちの数の板で、前に選んだ run の始まりと id（次は、それより後に始まった長い待ち）。
    long_after: Option<(i64, i64)>,
    /// 読んだ run（run の板）。
    runs: HashMap<i64, RunEntry>,
    /// run の板で選んだ試みの番号・job の id・step をみな出すか（run を選び直すと戻す）。
    attempt: Option<u32>,
    job: Option<i64>,
    all_steps: bool,
    /// run の板の「GitHub で開く」を押した時の行き先（ブラウザが新しい tab で開き、取り去る）。
    open: Option<String>,
    /// 移りの答えと読めた時刻（期間の長さごとに 1 つ。帯の画面の行の線の 8 日と、移りの画面の日数の物だけを残す。見方を
    /// 替えても、もう一方の答えを読み直すまで出しておける）・読めなかった期間の長さと訳と次に読んでよい時刻（その長さを
    /// 読む時だけ待ち、訳を出す。ほかの長さには持ち越さない）・読んでいるか。
    trends: Vec<(TrendsAnswer, f64)>,
    trends_failure: Option<(i64, Failure, f64)>,
    trends_asking: bool,
    /// 移りの画面の日数（[`TREND_DAYS`] の 1 つ。URL の `days=`）。
    trend_days: i64,
    /// 移りの画面で、札をみな出すか・上に出す段・まだ段を送っていないホイールの量。
    expanded: bool,
    first_row: usize,
    scrolled: f32,
    /// 最後に描いた枚: 帯の画面の置き方と、run の板と、移りの画面の置き方と、合わせた形。
    layout: Layout,
    panel: Option<run::Placed>,
    trends_layout: Option<trends::Placed>,
    scene: Scene,
}

impl Default for App {
    fn default() -> Self {
        Self::starting("", 0.0, 0)
    }
}

impl App {
    /// URL の `#`（`hash`。[`hash::parse`]）・今（UNIX の時刻。ミリ秒）・その地の時刻の、UTC から東への分で起こす。
    /// `view=trends` なら移りの画面、ほかは帯の画面。`from` と `to` が読めればその窓（1 分〜8 日に収める）、無ければ今に
    /// 終わる 6 時間（今に付いて動く）。言葉は `lang=`、無ければブラウザの言葉（[`App::set_browser_lang`]。既定は日本語）。
    pub fn starting(hash: &str, now_ms: f64, offset_minutes: i32) -> Self {
        let now = (now_ms / 1000.0).floor() as i64;
        let mut app = Self {
            view: View::Timeline,
            window: Window::latest(now, DEFAULT_WINDOW_SECONDS),
            live: true,
            repo: None,
            filters: Filters::default(),
            selected: None,
            browser_lang: Lang::Ja,
            chosen_lang: None,
            menu: None,
            now_ms,
            offset: i64::from(offset_minutes) * 60,
            reduced_motion: false,
            styled_motion: None,
            listed: Vec::new(),
            recorded_since: None,
            answer: None,
            shown: Vec::new(),
            overview: None,
            born: HashMap::new(),
            newest: None,
            asking_live: false,
            loaded_live: false,
            failure: None,
            asking: None,
            loaded: None,
            loaded_at: 0.0,
            retry_at: 0.0,
            overview_asking: false,
            overview_at: None,
            repos_asking: false,
            repos_at: None,
            repos_retry_at: 0.0,
            dragging: false,
            long_after: None,
            runs: HashMap::new(),
            attempt: None,
            job: None,
            all_steps: false,
            open: None,
            trends: Vec::new(),
            trends_failure: None,
            trends_asking: false,
            trend_days: DEFAULT_TREND_DAYS,
            expanded: false,
            first_row: 0,
            scrolled: 0.0,
            layout: Layout::default(),
            panel: None,
            trends_layout: None,
            scene: Scene::default(),
        };
        app.apply_hash(hash);
        app
    }

    /// URL の `#` に合わせる（開いた時と、戻る・進むなどで `#` が替わった時）。読めない値は無い物と見る。
    pub fn apply_hash(&mut self, hash: &str) {
        let p = hash::parse(hash);
        self.set_view(p.view);
        self.set_repo(p.repo);
        self.set_filters(Filters {
            workflow: p.workflow,
            result: p.result,
        });
        // 移りの画面の `#` は、窓と `run` を書かない（[`hash::format`]）。だから、移りの `#` に合わせる時は、帯の窓と選んだ run
        // をそのままにする（移りの履歴の間を戻る・進むで、動かした窓を今に戻さない）。
        if p.view == View::Timeline {
            match p.window {
                // 長さを 1 分〜8 日に収める（終わりは動かさない）。
                Some((from, to)) => {
                    let window = Window { from, to }.zoom(1.0, 1.0);
                    if self.live || window != self.window {
                        self.window = window;
                        self.live = false;
                        self.loaded_live = false;
                    }
                }
                // 窓が無ければ、今に終わる `span=` の長さ（無ければ 6 時間）で、今に付いて動く。
                None => {
                    let span = p.span.unwrap_or(DEFAULT_WINDOW_SECONDS);
                    if !self.live || self.window.seconds() != span {
                        self.set_span(span);
                    }
                }
            }
            self.select(p.run);
        } else {
            self.set_trend_days(p.days.unwrap_or(DEFAULT_TREND_DAYS));
        }
        self.chosen_lang = p.lang;
        self.menu = None;
    }

    /// ブラウザの言葉（`#` に `lang=` が無い時の言葉）。
    pub fn set_browser_lang(&mut self, lang: Lang) {
        self.browser_lang = lang;
    }

    /// 今の言葉。
    pub fn lang(&self) -> Lang {
        self.chosen_lang.unwrap_or(self.browser_lang)
    }

    /// workflow と結果の絞り。
    pub fn filters(&self) -> &Filters {
        &self.filters
    }

    /// 開いている絞りの一覧。
    pub fn menu(&self) -> Option<Chip> {
        self.menu
    }

    /// 今の見方。
    pub fn view(&self) -> View {
        self.view
    }

    /// 見方を替える（すぐに替える。動きは無い）。
    fn set_view(&mut self, view: View) {
        self.view = view;
    }

    /// 絞った repo。
    pub fn repo(&self) -> Option<&str> {
        self.repo.as_deref()
    }

    /// repo を絞る（無ければ外す）。替えたら、前の repo の窓の答えと、それから数えた物（絞った行・出てくる途中の run・
    /// 新しい run の境・長い待ちの巡り・読めなかった訳）を捨てて読み直し（読む間は「読んでいます…」を出し、前の答えを
    /// 数えない。読んだ答えでは、新しい run を動かさない）、移りの画面の段を初めに戻す。
    fn set_repo(&mut self, repo: Option<String>) {
        if repo == self.repo {
            return;
        }
        self.repo = repo;
        self.answer = None;
        self.shown.clear();
        self.born.clear();
        self.newest = None;
        self.long_after = None;
        self.failure = None;
        self.loaded = None;
        self.loaded_live = false;
        self.first_row = 0;
        self.scrolled = 0.0;
    }

    /// workflow と結果で絞る。読み直さない（読んだ行から絞る）。替えたら、長い待ちの巡りと、移りの画面の段を初めに戻す。
    pub fn set_filters(&mut self, filters: Filters) {
        if filters == self.filters {
            return;
        }
        self.filters = filters;
        self.refilter();
        self.long_after = None;
        self.first_row = 0;
        self.scrolled = 0.0;
    }

    /// 窓の答えの行を、workflow と結果で絞り直す。
    fn refilter(&mut self) {
        self.shown = self.answer.as_ref().map_or_else(Vec::new, |a| {
            a.runs
                .iter()
                .filter(|r| self.filters.keeps(r))
                .cloned()
                .collect()
        });
    }

    /// 動きを減らす設定（`prefers-reduced-motion`。開いている間に替わっても受ける）。立っていれば、新しい run も、すぐに出し
    /// （出てくる途中の物も、すぐに出し切る）、egui の部品の動きも 0 にする（次に描く時）。
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.reduced_motion = on;
        if on {
            self.born.clear();
        }
    }

    /// 動きを減らす設定か。
    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// 今（UNIX の時刻。ミリ秒）。
    pub fn set_now(&mut self, now_ms: f64) {
        self.now_ms = now_ms;
        self.born
            .retain(|_, at| now_ms - *at < APPEAR_MS && now_ms >= *at);
    }

    fn now(&self) -> i64 {
        (self.now_ms / 1000.0).floor() as i64
    }

    /// 今の窓。
    pub fn window(&self) -> Window {
        self.window
    }

    /// 選んだ run の id（run の板を開いている run）。
    pub fn selected(&self) -> Option<i64> {
        self.selected
    }

    /// run を選ぶ（無ければ、run の板を閉じる）。選び直したら、板で選んだ試みと job を戻し、読めなかった run は忘れる
    /// （開き直すと読み直す）。
    fn select(&mut self, id: Option<i64>) {
        if id == self.selected {
            return;
        }
        self.selected = id;
        self.attempt = None;
        self.job = None;
        self.all_steps = false;
        self.runs.retain(|_, e| e.answer.is_some() || e.asking);
    }

    /// 「GitHub で開く」を押した時の行き先を取り去る（ブラウザが新しい tab で開く）。
    pub fn take_open(&mut self) -> Option<String> {
        self.open.take()
    }

    /// 今、読みに行く物（読み終えるまで、同じ物は 2 度出さない）。窓が今に付いて動くなら、先に窓を今に合わせる。
    pub fn requests(&mut self) -> Vec<Request> {
        let now = self.now();
        if self.live {
            self.window = Window::latest(now, self.window.seconds());
        }
        let mut out = Vec::new();
        if !self.repos_asking
            && self.now_ms >= self.repos_retry_at
            && self.repos_at.is_none_or(|at| self.now_ms - at >= REPOS_MS)
        {
            self.repos_asking = true;
            out.push(Request::Repos);
        }
        // 窓・8 日の帯・run の板は、帯の画面の時だけ読む。
        if self.view == View::Timeline {
            self.timeline_requests(&mut out);
        }
        // 今の見方の長さの答えが無ければ（見方か日数を替えた後も）、5 分を待たずに読む。
        let wanted = self.trends_window(now);
        let waiting = self
            .trends_failure
            .as_ref()
            .is_some_and(|(length, _, at)| *length == wanted.seconds() && self.now_ms < *at);
        if !self.trends_asking
            && !waiting
            && self
                .trends_entry()
                .is_none_or(|(_, at)| self.now_ms - at >= TRENDS_MS)
        {
            self.trends_asking = true;
            out.push(Request::Trends {
                window: wanted,
                offset_minutes: (self.offset / 60) as i32,
            });
        }
        out
    }

    /// 帯の画面が読む物: 窓・8 日の帯・run の板。
    fn timeline_requests(&mut self, out: &mut Vec<Request>) {
        let now = self.now();
        let want = self.window.request();
        let covered = self.loaded.is_some_and(|l| l.covers(&want));
        let stale = self.now_ms - self.loaded_at >= self.poll_ms();
        if self.asking.is_none()
            && !self.dragging
            && self.now_ms >= self.retry_at
            && (!covered || stale)
        {
            self.asking = Some(want);
            self.asking_live = self.live && (self.loaded_live || self.answer.is_none());
            out.push(Request::Timelines {
                window: want,
                repo: self.repo.clone(),
            });
        }
        if !self.overview_asking
            && self
                .overview_at
                .is_none_or(|at| self.now_ms - at >= OVERVIEW_MS)
        {
            self.overview_asking = true;
            out.push(Request::Overview {
                window: Window::latest(now, MAX_WINDOW_SECONDS),
            });
        }
        if let Some(id) = self.selected {
            // 絞りに合わない試みも、同じ run の行として見る。
            let all = self.answer.as_ref().map_or(&[][..], |a| a.runs.as_slice());
            let rows: Vec<RunRow> = all.iter().filter(|r| r.id == id).cloned().collect();
            let entry = self.runs.entry(id).or_default();
            if entry.due(self.now_ms, &rows) {
                entry.asking = true;
                out.push(Request::Run { id });
            }
        }
    }

    /// 読んだ答え（HTTP の状態の番号と本文。届かなければ状態は 0）を受ける。
    pub fn answered(&mut self, request: &Request, status: u16, body: &[u8]) {
        match request {
            Request::Repos => {
                self.repos_asking = false;
                match read::<ReposAnswer>(status, body) {
                    Ok(answer) => {
                        self.recorded_since = answer
                            .repos
                            .iter()
                            .filter_map(|r| r.recorded_since)
                            .map(|t| t.unix_timestamp())
                            .min();
                        self.listed = answer.repos.into_iter().map(|r| r.name).collect();
                        self.repos_at = Some(self.now_ms);
                    }
                    // 読めなければ、15 秒後に読み直す（それまでは、答えに在る repo だけを行に出す）。
                    Err(_) => self.repos_retry_at = self.now_ms + POLL_MS,
                }
            }
            Request::Timelines { window, repo } => {
                self.asking = None;
                // 読んでいる間に repo の絞りを替えた答えは捨てる（次の枚で読み直す）。
                if *repo != self.repo {
                    return;
                }
                match read::<TimelinesAnswer>(status, body) {
                    Ok(answer) => {
                        self.loaded = Some(*window);
                        self.loaded_at = self.now_ms;
                        self.retry_at = 0.0;
                        self.failure = None;
                        // 窓を動かした後に読んだ答えは、新しい run を出てくるように描かない。
                        let live = self.asking_live && self.live;
                        self.take(answer, live);
                        self.loaded_live = self.live;
                    }
                    Err(why) => {
                        self.retry_at = self.now_ms + POLL_MS;
                        self.failure = Some(why);
                    }
                }
            }
            Request::Overview { window } => {
                self.overview_asking = false;
                self.overview_at = Some(self.now_ms);
                if let Ok(answer) = read::<TimelinesAnswer>(status, body) {
                    let starts: Vec<i64> = answer
                        .runs
                        .iter()
                        .map(|r| r.queued_at.unix_timestamp())
                        .collect();
                    let counts = density(&starts, window.from, window.to, OVERVIEW_BINS);
                    self.overview = Some((*window, counts));
                }
            }
            Request::Run { id } => {
                let entry = self.runs.entry(*id).or_default();
                entry.asking = false;
                match read::<RunAnswer>(status, body) {
                    Ok(answer) => {
                        entry.answer = Some(answer);
                        entry.failure = None;
                        entry.at = self.now_ms;
                    }
                    // 前の答えが在れば、それを出したまま、15 秒後に読み直す。無ければ訳を出し、15 秒後に読み直す。
                    Err(_) if entry.answer.is_some() => entry.at = self.now_ms,
                    Err(why) => {
                        entry.failure = Some(why);
                        entry.at = self.now_ms;
                    }
                }
            }
            Request::Trends { window, .. } => {
                self.trends_asking = false;
                let length = window.seconds();
                match read::<TrendsAnswer>(status, body) {
                    Ok(answer) => {
                        if self
                            .trends_failure
                            .as_ref()
                            .is_some_and(|(l, ..)| *l == length)
                        {
                            self.trends_failure = None;
                        }
                        // 残すのは、行の線の 8 日と今の日数の長さだけ（読む間に日数を替えた前の日数の答えは捨てる）。
                        let seconds = |a: &TrendsAnswer| (a.to - a.from).whole_seconds();
                        let keep = [MAX_WINDOW_SECONDS, self.trend_days * 86_400];
                        self.trends
                            .retain(|(a, _)| seconds(a) != length && keep.contains(&seconds(a)));
                        if keep.contains(&length) {
                            self.trends.push((answer, self.now_ms));
                        }
                    }
                    // 前の答えが在れば、それを出したまま。どちらも 15 秒後に読み直す。
                    Err(why) => self.trends_failure = Some((length, why, self.now_ms + POLL_MS)),
                }
            }
        }
    }

    /// 窓の答えを置く。`live`（今に付いて動く窓の読み直し）なら、前の答えより後に始まった run を、新しい run として出す。
    fn take(&mut self, answer: TimelinesAnswer, live: bool) {
        let latest = answer
            .runs
            .iter()
            .map(|r| r.queued_at.unix_timestamp())
            .max();
        if let Some(newest) = self.newest
            && live
            && !self.reduced_motion
        {
            for row in &answer.runs {
                if row.queued_at.unix_timestamp() > newest {
                    self.born
                        .entry((row.id, row.attempt))
                        .or_insert(self.now_ms);
                }
            }
        }
        self.newest = self.newest.max(latest);
        self.answer = Some(answer);
        self.refilter();
    }

    /// 出てきている途中の run の数。
    pub fn appearing(&self) -> usize {
        self.born.len()
    }

    /// 新しい run が出てきている途中か（その間だけ、描き直しを求める）。
    pub fn animating(&self) -> bool {
        !self.born.is_empty()
    }

    /// 行に出す repo（`/api/repos` の物と、答えに在る物。名の順）。repo を絞っていれば、その 1 つ。
    fn repos(&self) -> Vec<String> {
        if let Some(repo) = &self.repo {
            return vec![repo.clone()];
        }
        let mut names: BTreeSet<String> = self.listed.iter().cloned().collect();
        if let Some(answer) = &self.answer {
            names.extend(answer.runs.iter().map(|r| r.repo.clone()));
        }
        names.into_iter().collect()
    }

    fn place(&self, ctx: &egui::Context, screen: Rect) -> Layout {
        let reserve = if self.selected.is_some() {
            run::reserve(screen)
        } else {
            0.0
        };
        let repos = self.repos();
        let appearing: HashMap<(i64, u32), f32> = self
            .born
            .iter()
            .map(|(k, at)| (*k, ((self.now_ms - at) / APPEAR_MS).clamp(0.0, 1.0) as f32))
            .collect();
        let lang = self.lang();
        let failure = self.failure.as_ref().map(|f| f.text(lang));
        let input = Input {
            rows: &self.shown,
            repos: &repos,
            window: self.window,
            now: self.now(),
            offset: self.offset,
            selected: self.selected,
            appearing: &appearing,
            overview: self
                .overview
                .as_ref()
                .map(|(w, counts)| (*w, counts.as_slice())),
            truncated: self.answer.as_ref().is_some_and(|a| a.truncated),
            loading: self.answer.is_none(),
            failure: failure.as_deref().filter(|_| self.answer.is_none()),
            stale_since: self
                .failure
                .as_ref()
                .filter(|_| self.answer.is_some())
                .map(|_| (self.loaded_at / 1000.0).floor() as i64),
            reserve,
            chips: self.chips(),
            live_span: self.live.then_some(self.window.seconds()),
            lang,
            lines: &self.lines(),
            measure: Some(Measure(&|text, size| {
                ctx.fonts_mut(|f| {
                    f.layout_no_wrap(text.to_owned(), egui::FontId::proportional(size), theme::FG)
                        .size()
                        .x
                })
            })),
        };
        layout(&input, screen)
    }

    /// 上の段の絞りの札に出す物。
    fn chips(&self) -> Chips<'_> {
        Chips {
            repo: self.repo.as_deref(),
            workflow: self.filters.workflow.as_deref(),
            result: self.filters.result,
        }
    }

    /// 今の見方で読む移りの期間: 移りの画面では選んだ日数（[`trend_window`]）、帯の画面では行の線のための今に終わる 8 日。
    fn trends_window(&self, now: i64) -> Window {
        match self.view {
            View::Trends => trend_window(now, self.trend_days),
            View::Timeline => Window::latest(now, MAX_WINDOW_SECONDS),
        }
    }

    /// 今の見方の長さの移りの答えと、読めた時刻（日数を替えた後、読むまでは無い）。
    fn trends_entry(&self) -> Option<(&TrendsAnswer, f64)> {
        let want = self.trends_window(0).seconds();
        self.trends
            .iter()
            .find(|(a, _)| (a.to - a.from).whole_seconds() == want)
            .map(|(a, at)| (a, *at))
    }

    /// 今の見方で出す移りの答え（[`App::trends_entry`]）。
    fn shown_trends(&self) -> Option<&TrendsAnswer> {
        self.trends_entry().map(|(a, _)| a)
    }

    /// 今の見方の長さの移りを読めなかった訳（ほかの長さの訳は出さない）。
    fn shown_failure(&self) -> Option<&Failure> {
        let want = self.trends_window(0).seconds();
        self.trends_failure
            .as_ref()
            .filter(|(length, ..)| *length == want)
            .map(|(_, why, _)| why)
    }

    /// 移りの画面の日数を替える（読み直しは [`App::requests`] が、答えの長さの違いで出す）。
    fn set_trend_days(&mut self, days: i64) {
        if days == self.trend_days {
            return;
        }
        self.trend_days = days;
        self.first_row = 0;
        self.scrolled = 0.0;
    }

    /// 移りの画面の日数。
    pub fn trend_days(&self) -> i64 {
        self.trend_days
    }

    /// repo ごとの、移りの答えの日の並びの、run の秒の中ほど（帯の画面の行の線。8 日の移りの答えが無ければ空）。
    fn lines(&self) -> HashMap<String, Vec<Option<i64>>> {
        let Some(answer) = self.shown_trends() else {
            return HashMap::new();
        };
        let slots = local_days(
            answer.from.unix_timestamp(),
            answer.to.unix_timestamp(),
            answer.offset_minutes,
        );
        repo_days(&answer.days)
            .into_iter()
            .map(|(repo, by_day)| {
                let values = slots.iter().map(|d| by_day.get(d).copied()).collect();
                (repo, values)
            })
            .collect()
    }

    /// 移りの画面を置く。
    fn place_trends(&self, screen: Rect) -> trends::Placed {
        let lang = self.lang();
        let failure = self.shown_failure().map(|f| f.text(lang));
        let input = trends::Input {
            answer: self.shown_trends(),
            days: self.trend_days,
            since: self.recorded_since,
            offset: self.offset,
            chips: self.chips(),
            lang,
            expanded: self.expanded,
            first_row: self.first_row,
            failure: failure.as_deref(),
        };
        trends::place(&input, screen)
    }

    /// 移りの画面の点（答えの `days` の番号）の日を窓にして、その repo に絞った帯の画面へ。
    fn open_day(&mut self, k: usize) {
        let Some(answer) = self.shown_trends() else {
            return;
        };
        let Some(day) = answer.days.get(k) else {
            return;
        };
        let Some((from, to)) = day_bounds(&day.day, answer.offset_minutes) else {
            return;
        };
        let repo = day.repo.clone();
        self.set_repo(Some(repo));
        self.window = Window { from, to };
        self.live = false;
        self.loaded_live = false;
        self.set_view(View::Timeline);
    }

    /// 上の段の札: 見方の札で見方を替え、絞りの札で一覧を開き（もう 1 度押すと閉じる）、札の「すべて」で絞りを外し、言葉の札で
    /// 言葉を替える。開いている一覧も、ここで出す（[`App::menu_ui`]）。
    fn bar_input(&mut self, ui: &mut egui::Ui, bar: &Bar) {
        let lang = self.lang();
        for (k, view) in [View::Timeline, View::Trends].into_iter().enumerate() {
            let tab = ui
                .interact(
                    bar.tabs[k],
                    egui::Id::unique(("tab", k)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if tab.clicked() {
                self.set_view(view);
                self.menu = None;
            }
        }
        for (k, chip) in Chip::ALL.into_iter().enumerate() {
            // 移りの画面は結果で絞らないので、結果の札は一覧を開かない。
            let inert = self.view == View::Trends && chip == Chip::Result;
            let response = ui.interact(
                bar.chips[k],
                egui::Id::unique(("chip", k)),
                egui::Sense::click(),
            );
            if inert {
                response.on_hover_text(lang.t("result-timeline-only"));
            } else if response
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                self.menu = if self.menu == Some(chip) {
                    None
                } else {
                    Some(chip)
                };
            }
            // 「すべて」は札の上に重ねて置くので、こちらが受ける。
            if let Some(rect) = bar.clear[k] {
                let clear = ui
                    .interact(rect, egui::Id::unique(("clear", k)), egui::Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(lang.t("clear-filter"));
                if clear.clicked() {
                    self.pick(chip, None);
                }
            }
        }
        // 幅の札（帯の画面では窓の長さ、移りの画面では日数）。
        for (k, (_, seconds)) in SPANS.into_iter().enumerate() {
            if bar.spans[k] == Rect::NOTHING {
                continue;
            }
            let span = ui
                .interact(
                    bar.spans[k],
                    egui::Id::unique(("span", k)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            if span.clicked() {
                match self.view {
                    View::Timeline => self.set_span(seconds),
                    View::Trends => self.set_trend_days(TREND_DAYS[k]),
                }
                self.menu = None;
            }
        }
        let toggle = ui
            .interact(bar.lang, egui::Id::unique("lang"), egui::Sense::click())
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if toggle.clicked() {
            self.chosen_lang = Some(lang.other());
        }
        self.menu_ui(ui, bar);
    }

    /// 絞りの札の値を替え（`None` は「すべて」）、一覧を閉じる。repo は読み直し、workflow と結果は読んだ行から絞る。
    fn pick(&mut self, chip: Chip, value: Option<String>) {
        match chip {
            Chip::Repo => self.set_repo(value),
            Chip::Workflow => self.set_filters(Filters {
                workflow: value,
                ..self.filters.clone()
            }),
            Chip::Result => self.set_filters(Filters {
                result: value.as_deref().and_then(Outcome::parse),
                ..self.filters.clone()
            }),
        }
        self.menu = None;
    }

    /// 開いている絞りの一覧（札の下の、egui が描く暗いガラスの板）: 選びを押すと絞り、Esc か一覧と札の外を押すと閉じる。
    fn menu_ui(&mut self, ui: &mut egui::Ui, bar: &Bar) {
        let Some(chip) = self.menu else {
            return;
        };
        let k = Chip::ALL.iter().position(|c| *c == chip).unwrap_or(0);
        let anchor = bar.chips[k];
        let lang = self.lang();
        let current = match chip {
            Chip::Repo => self.repo.clone(),
            Chip::Workflow => self.filters.workflow.clone(),
            Chip::Result => self.filters.result.map(|o| o.code().to_owned()),
        };
        let choices = self.choices(chip);
        let mut picked = None;
        let area = egui::Area::new(egui::Id::unique(("filter-menu", chip.name())))
            .order(egui::Order::Foreground)
            .fixed_pos(anchor.left_bottom() + egui::vec2(0.0, 6.0))
            .show(ui.ctx(), |ui| {
                egui::Frame::new()
                    .fill(theme::GLASS)
                    .stroke(egui::Stroke::new(1.0, theme::EDGE))
                    .corner_radius(12)
                    .inner_margin(8)
                    .show(ui, |ui| {
                        ui.set_min_width(anchor.width().max(180.0));
                        egui::ScrollArea::vertical()
                            .max_height(MENU_HEIGHT)
                            .show(ui, |ui| {
                                for c in &choices {
                                    let text = match c.count {
                                        Some(n) => lang.f(
                                            "choice",
                                            &[("label", c.label.as_str().into()), ("n", n.into())],
                                        ),
                                        None => c.label.clone(),
                                    };
                                    let on = c.value == current;
                                    let color = if on { theme::FG } else { theme::MUTE };
                                    let button = egui::Button::selectable(
                                        on,
                                        RichText::new(text).size(13.0).color(color),
                                    );
                                    if ui.add(button).clicked() {
                                        picked = Some(c.value.clone());
                                    }
                                }
                            });
                    });
            });
        if let Some(value) = picked {
            self.pick(chip, value);
            return;
        }
        let escape = ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        let outside = ui.input(|i| {
            i.pointer.any_pressed()
                && i.pointer
                    .interact_pos()
                    .is_some_and(|p| !area.response.rect.contains(p) && !anchor.contains(p))
        });
        if escape || outside {
            self.menu = None;
        }
    }

    /// 絞りの一覧の選び: 初めに「すべて」、後ろに名の順（結果は決まった順）。数は、帯の画面では、窓に始まった run のうち、
    /// ほかの絞りに合う物（repo を絞っている間は、ほかの repo の行を読んでいないので、repo の数を出さない）。移りの画面では、
    /// 選んだ日数の試みの数（repo と workflow の、ほかの絞りに合う物）。
    pub fn choices(&self, chip: Chip) -> Vec<Choice> {
        let lang = self.lang();
        let mut out = vec![Choice {
            value: None,
            label: lang.t("all"),
            count: None,
        }];
        let named = |names: BTreeSet<String>,
                     label: &dyn Fn(&str) -> String,
                     count: &dyn Fn(&str) -> Option<usize>| {
            names
                .into_iter()
                .map(|n| Choice {
                    label: label(&n),
                    count: count(&n),
                    value: Some(n),
                })
                .collect::<Vec<_>>()
        };
        match self.view {
            View::Timeline => {
                let now = self.now();
                let all = self.answer.as_ref().map_or(&[][..], |a| a.runs.as_slice());
                let started: Vec<&RunRow> = all
                    .iter()
                    .filter(|r| {
                        let t = times(r, now).start;
                        t >= self.window.from && t < self.window.to
                    })
                    .collect();
                let workflow_ok = |r: &RunRow| {
                    self.filters
                        .workflow
                        .as_ref()
                        .is_none_or(|w| &r.workflow == w)
                };
                let result_ok = |r: &RunRow| {
                    self.filters
                        .result
                        .is_none_or(|o| o.keeps(r.conclusion.as_deref()))
                };
                match chip {
                    Chip::Repo => {
                        let c = counts(
                            started
                                .iter()
                                .filter(|r| workflow_ok(r) && result_ok(r))
                                .map(|r| r.repo.as_str()),
                        );
                        let known = self.repo.is_none();
                        out.extend(named(self.all_repos(), &|n| n.to_owned(), &|n| {
                            known.then(|| c.get(n).copied().unwrap_or(0))
                        }));
                    }
                    Chip::Workflow => {
                        let c = counts(
                            started
                                .iter()
                                .filter(|r| result_ok(r))
                                .map(|r| r.workflow.as_str()),
                        );
                        let mut names: BTreeSet<String> =
                            all.iter().map(|r| r.workflow.clone()).collect();
                        names.extend(self.trend_workflows());
                        out.extend(named(names, &|n| short(n).to_owned(), &|n| {
                            Some(c.get(n).copied().unwrap_or(0))
                        }));
                    }
                    Chip::Result => {
                        let kept: Vec<&&RunRow> =
                            started.iter().filter(|r| workflow_ok(r)).collect();
                        out.extend(Outcome::ALL.into_iter().map(|o| {
                            Choice {
                                value: Some(o.code().to_owned()),
                                label: lang.t(o.label()),
                                count: Some(
                                    kept.iter()
                                        .filter(|r| o.keeps(r.conclusion.as_deref()))
                                        .count(),
                                ),
                            }
                        }));
                    }
                }
            }
            View::Trends => {
                let days = self.shown_trends().map_or(&[][..], |a| a.days.as_slice());
                let mut by: HashMap<&str, usize> = HashMap::new();
                for d in days {
                    let (key, ok) = match chip {
                        Chip::Repo => (
                            d.repo.as_str(),
                            self.filters
                                .workflow
                                .as_ref()
                                .is_none_or(|w| &d.workflow == w),
                        ),
                        _ => (
                            d.workflow.as_str(),
                            self.repo.as_ref().is_none_or(|r| &d.repo == r),
                        ),
                    };
                    if ok {
                        *by.entry(key).or_insert(0) += d.count as usize;
                    }
                }
                let count = |n: &str| Some(by.get(n).copied().unwrap_or(0));
                match chip {
                    Chip::Repo => out.extend(named(self.all_repos(), &|n| n.to_owned(), &count)),
                    Chip::Workflow => out.extend(named(
                        self.trend_workflows(),
                        &|n| short(n).to_owned(),
                        &count,
                    )),
                    // 移りの画面は結果で絞らない（一覧は開かない）。
                    Chip::Result => {}
                }
            }
        }
        out
    }

    /// 絞りの一覧に出す repo（`/api/repos` の物・窓の答えと移りの答えに在る物・絞った物）。
    fn all_repos(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<String> = self.listed.iter().cloned().collect();
        if let Some(answer) = &self.answer {
            names.extend(answer.runs.iter().map(|r| r.repo.clone()));
        }
        if let Some(trends) = self.shown_trends() {
            names.extend(trends.summaries.iter().map(|s| s.repo.clone()));
        }
        names.extend(self.repo.clone());
        names
    }

    /// 移りの答えの workflow（repo を絞っていれば、その repo の物）と、絞った workflow。
    fn trend_workflows(&self) -> BTreeSet<String> {
        let mut names: BTreeSet<String> = self.shown_trends().map_or_else(BTreeSet::new, |t| {
            t.summaries
                .iter()
                .filter(|s| self.repo.as_ref().is_none_or(|r| &s.repo == r))
                .map(|s| s.workflow.clone())
                .collect()
        });
        names.extend(self.filters.workflow.clone());
        names
    }

    /// run の板を置く（選んだ run が無ければ無い）。
    fn place_panel(&self, screen: Rect) -> Option<run::Placed> {
        let id = self.selected?;
        let entry = self.runs.get(&id);
        let lang = self.lang();
        let why = entry.and_then(|e| e.failure.as_ref()).map(|f| f.text(lang));
        let content = match (entry.and_then(|e| e.answer.as_ref()), why.as_deref()) {
            (Some(answer), _) => run::Content::Ready(answer),
            (None, Some(why)) => run::Content::Failed(why),
            (None, None) => run::Content::Loading,
        };
        let input = run::Input {
            content,
            attempt: self.attempt,
            job: self.job,
            all_steps: self.all_steps,
            now: self.now(),
            offset: self.offset,
            lang,
        };
        Some(run::place(&input, screen))
    }

    /// 窓を、今に終わる `seconds` の長さにし、今に付いて動かす（幅の札と、`#` の `span=`）。
    fn set_span(&mut self, seconds: i64) {
        self.window = Window::latest(self.now(), seconds);
        self.live = true;
        self.loaded_live = false;
    }

    /// `/api/timelines` を読み直す間（ミリ秒）: 窓が [`SLOW_POLL_SECONDS`] 以上なら [`SLOW_POLL_MS`]、ほかは [`POLL_MS`]。
    pub fn poll_ms(&self) -> f64 {
        if self.window.seconds() >= SLOW_POLL_SECONDS {
            SLOW_POLL_MS
        } else {
            POLL_MS
        }
    }

    /// 窓を手で動かした（今に付いて動くのをやめる。未来へは、窓の 1 割まで）。
    fn move_window(&mut self, next: Window) {
        let limit = self.now() + next.seconds() / 10;
        self.window = if next.to > limit {
            next.shift(limit - next.to)
        } else {
            next
        };
        self.live = false;
        self.loaded_live = false;
    }

    /// 画面を描き、その後に読みに行く物を返す（[`App::requests`]）。描く間に押して run・試み・job を選び替えた時も、
    /// 次に描く時（15 秒後のこともある）を待たずに読む。
    pub fn show(&mut self, ui: &mut egui::Ui) -> Vec<Request> {
        self.ui(ui);
        self.requests()
    }

    /// 画面を描く。地は塗らない（光の段が、egui の下に描く）。
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        if self.styled_motion != Some(self.reduced_motion) {
            let reduced = self.reduced_motion;
            ui.ctx().all_styles_mut(|style| {
                let normal = egui::Style::default();
                style.animation_time = if reduced { 0.0 } else { normal.animation_time };
                style.scroll_animation = if reduced {
                    egui::style::ScrollAnimation::none()
                } else {
                    normal.scroll_animation
                };
            });
            self.styled_motion = Some(reduced);
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| self.screen(ui));
    }

    /// 1 枚: 今の見方の部品で押す・掴むを受け、その後の見方を描く（見方を替えた枚も、替えた後の見方を描く）。
    fn screen(&mut self, ui: &mut egui::Ui) {
        let screen = ui.max_rect();
        match self.view {
            View::Timeline => {
                let kept = self.timeline_input(ui, screen);
                match self.view {
                    View::Timeline => self.draw_timeline(ui, screen, kept),
                    View::Trends => self.draw_trends(ui, screen, None),
                }
            }
            View::Trends => {
                let kept = self.trends_input(ui, screen);
                match self.view {
                    View::Trends => self.draw_trends(ui, screen, kept),
                    View::Timeline => self.draw_timeline(ui, screen, None),
                }
            }
        }
    }

    /// 移りの画面の、押す・送る: 上の段の札・「ほか N 個」・ホイールで段を送る・点を押してその日の帯へ・点に重ねて中身。
    /// 何も替わらなければ、置いた物を返す（描く時に置き直さない）。
    fn trends_input(&mut self, ui: &mut egui::Ui, screen: Rect) -> Option<trends::Placed> {
        let placed = self.place_trends(screen);
        let before = (
            self.view,
            self.repo.clone(),
            self.filters.clone(),
            self.lang(),
            self.expanded,
            placed.first_row,
        );
        self.first_row = placed.first_row;
        self.bar_input(ui, &placed.bar);
        if let Some(rect) = placed.more
            && ui
                .interact(rect, egui::Id::unique("more-cards"), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
        {
            self.expanded = !self.expanded;
            self.first_row = 0;
            self.scrolled = 0.0;
        }
        let grid = ui.interact(placed.grid, egui::Id::unique("cards"), egui::Sense::click());
        if grid.hovered() && placed.rows > placed.visible_rows {
            self.scrolled += ui.input(|i| i.smooth_scroll_delta.y);
            let last = placed.rows - placed.visible_rows;
            while self.scrolled <= -ROW_SCROLL {
                self.scrolled += ROW_SCROLL;
                self.first_row = (self.first_row + 1).min(last);
            }
            while self.scrolled >= ROW_SCROLL {
                self.scrolled -= ROW_SCROLL;
                self.first_row = self.first_row.saturating_sub(1);
            }
        }
        let hovered = grid.hover_pos().and_then(|pos| placed.point(pos));
        if hovered.is_some() {
            grid.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if grid.clicked()
            && let Some(k) = grid
                .interact_pointer_pos()
                .and_then(|pos| placed.point(pos))
        {
            self.open_day(k);
        }
        let after = (
            self.view,
            self.repo.clone(),
            self.filters.clone(),
            self.lang(),
            self.expanded,
            self.first_row,
        );
        if after != before {
            return None;
        }
        if let Some(day) = hovered.and_then(|k| self.shown_trends()?.days.get(k)) {
            let day = day.clone();
            let lang = self.lang();
            grid.on_hover_ui_at_pointer(|ui| day_tooltip(ui, &day, lang));
        }
        Some(placed)
    }

    /// 移りの画面を描く（`kept` が無ければ置き直す）。
    fn draw_trends(&mut self, ui: &mut egui::Ui, screen: Rect, kept: Option<trends::Placed>) {
        let placed = kept.unwrap_or_else(|| self.place_trends(screen));
        for t in &placed.texts {
            put(ui, t);
        }
        self.scene = placed.scene.clone();
        self.trends_layout = Some(placed);
    }

    /// 帯の画面の、押す・掴む。何も替わらなければ、置いた物を返す（描く時に置き直さない）。
    fn timeline_input(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
    ) -> Option<(Layout, Option<run::Placed>)> {
        let before = (
            self.window,
            self.selected,
            self.attempt,
            self.job,
            self.all_steps,
            self.runs.len(),
            self.view,
            self.repo.clone(),
            self.filters.clone(),
            self.lang(),
        );
        let placed = self.place(ui.ctx(), screen);
        let panel = self.place_panel(screen);
        // 重ねた run の板の上に指が在る間は、下の帯の画面に、寄せ・動かし・重ねた中身を渡さない。
        let pointer = ui.input(|i| i.pointer.hover_pos());
        let over_panel = panel
            .as_ref()
            .is_some_and(|p| p.overlay && pointer.is_some_and(|pos| p.rect.contains(pos)));

        // 帯の板: 掴んで動かす・ホイールとつまみで寄せる・押して選ぶ・重ねて中身を見る。
        let lanes = ui.interact(
            placed.panel,
            egui::Id::unique("lanes"),
            egui::Sense::click_and_drag(),
        );
        let span = self.window.seconds() as f32;
        let per_point = span / placed.lanes.width().max(1.0);
        if lanes.dragged() && !over_panel {
            let dx = lanes.drag_delta().x;
            if dx != 0.0 {
                self.move_window(self.window.shift((-dx * per_point).round() as i64));
            }
        }
        if lanes.hovered() && !over_panel {
            let (scroll, zoom) = ui.input(|i| (i.smooth_scroll_delta, i.zoom_delta()));
            let factor = f64::from(zoom) * f64::from(scroll.y * 0.003).exp();
            if let Some(pointer) = lanes.hover_pos() {
                let at = f64::from((pointer.x - placed.lanes.min.x) / placed.lanes.width());
                if (factor - 1.0).abs() > 1e-4 {
                    self.move_window(self.window.zoom(factor, at));
                }
            }
            if scroll.x != 0.0 {
                self.move_window(self.window.shift((-scroll.x * per_point).round() as i64));
            }
        }
        if lanes.clicked()
            && !over_panel
            && let Some(pos) = lanes.interact_pointer_pos()
        {
            let id = placed.hit(pos).map(|k| self.rows()[k].id);
            self.select(id);
        }
        // 下の 8 日の帯: 押した・掴んだ所を、窓の真ん中にする。
        let strip = ui.interact(
            placed.overview,
            egui::Id::unique("overview"),
            egui::Sense::click_and_drag(),
        );
        if (strip.dragged() || strip.clicked())
            && let (Some(pos), Some(range)) = (strip.interact_pointer_pos(), placed.overview_window)
        {
            let at = (pos.x - placed.overview.min.x) / placed.overview.width().max(1.0);
            let t = range.from + (range.seconds() as f32 * at.clamp(0.0, 1.0)) as i64;
            self.move_window(self.window.centered(t));
        }
        // 長い待ちの数の板: 押すたびに、読んである run の中の、前に選んだ物より後に始まった次の長い待ち（終わりまで行けば
        // 初めに戻る）へ窓を寄せ、その run を選ぶ（窓の内の一覧は窓を動かすと替わるので、番号でなく始まりで覚える）。
        let card = ui
            .interact(
                placed.long_card,
                egui::Id::unique("long-waits"),
                egui::Sense::click(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if card.clicked() {
            let now = self.now();
            let runs: Vec<(i64, i64, Option<i64>)> = self
                .rows()
                .iter()
                .map(|row| {
                    let t = times(row, now);
                    (t.start, row.id, t.wait)
                })
                .collect();
            if let Some(k) = next_long_wait(&runs, self.long_after) {
                let (start, id, _) = runs[k];
                self.long_after = Some((start, id));
                self.move_window(self.window.centered(start));
                self.select(Some(id));
            }
        }
        self.bar_input(ui, &placed.bar);
        // repo の行の右の端の線: 押すと、その repo に絞った移りの画面へ（帯の板より後に置くので、こちらが受ける）。
        for (k, (rect, repo)) in placed.lines.iter().enumerate() {
            let line = ui
                .interact(*rect, egui::Id::unique(("line", k)), egui::Sense::click())
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .on_hover_text(self.lang().t("see-trends"));
            if line.clicked() && !over_panel {
                self.set_repo(Some(repo.clone()));
                self.set_view(View::Trends);
            }
        }
        self.dragging = lanes.dragged() || strip.dragged();
        // run の板（帯の部品より後に置くので、重ねた時は板が上で受ける）: 押す所と、Esc で閉じる。
        if let Some(p) = &panel {
            // 掴む・ホイールも、板が受けて止める（重ねた時に、下の帯の画面へ抜けない）。
            let area = ui.interact(
                p.rect,
                egui::Id::unique("run-panel"),
                egui::Sense::click_and_drag(),
            );
            let target = area.hover_pos().and_then(|pos| p.hit(pos));
            if target.is_some() {
                area.ctx.set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if area.clicked()
                && let Some(target) = area.interact_pointer_pos().and_then(|pos| p.hit(pos))
            {
                match target {
                    run::Target::Close => self.select(None),
                    run::Target::GitHub => self.open = p.url.clone(),
                    run::Target::Attempt(n) => {
                        self.attempt = Some(n);
                        self.job = None;
                    }
                    run::Target::Job(id) => self.job = Some(id),
                    run::Target::Steps => self.all_steps = !self.all_steps,
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.select(None);
            }
        }

        let after = (
            self.window,
            self.selected,
            self.attempt,
            self.job,
            self.all_steps,
            self.runs.len(),
            self.view,
            self.repo.clone(),
            self.filters.clone(),
            self.lang(),
        );
        // 替わったら、描く時に置き直す（替わった後の見方で）。
        if after != before {
            return None;
        }
        if !over_panel
            && let Some(pos) = lanes.hover_pos()
            && let Some(k) = placed.hit(pos)
        {
            let row = self.rows()[k].clone();
            let (now, lang) = (self.now(), self.lang());
            lanes.on_hover_ui_at_pointer(|ui| tooltip(ui, &row, now, lang));
        }
        Some((placed, panel))
    }

    /// 帯の画面と run の板を描く（`kept` が無ければ置き直す）。
    fn draw_timeline(
        &mut self,
        ui: &mut egui::Ui,
        screen: Rect,
        kept: Option<(Layout, Option<run::Placed>)>,
    ) {
        let (placed, panel) =
            kept.unwrap_or_else(|| (self.place(ui.ctx(), screen), self.place_panel(screen)));
        let mut scene = placed.scene.clone();
        match &panel {
            // 重ねた板の下の字は、板の高さの所だけ板の左で切り、みな淡くする。
            Some(p) if p.overlay => {
                run::cover(&mut scene, screen, p.rect);
                let left = Rect::from_min_max(screen.min, egui::pos2(p.rect.min.x, screen.max.y));
                for t in &placed.texts {
                    let dim = Text {
                        color: t.color.gamma_multiply(0.45),
                        ..t.clone()
                    };
                    if (p.rect.min.y..=p.rect.max.y).contains(&t.pos.y) {
                        ui.scope(|ui| {
                            ui.set_clip_rect(left);
                            put(ui, &dim);
                        });
                    } else {
                        put(ui, &dim);
                    }
                }
            }
            _ => {
                for t in &placed.texts {
                    put(ui, t);
                }
            }
        }
        if let Some(p) = &panel {
            scene.instances.extend_from_slice(&p.scene.instances);
            scene.panels.extend_from_slice(&p.scene.panels);
            for t in &p.texts {
                put(ui, t);
            }
        }
        self.scene = scene;
        self.layout = placed;
        self.panel = panel;
    }

    /// 窓の答えの行のうち、絞りに合う物（帯の当たりの番号は、この並びの番号）。
    fn rows(&self) -> &[RunRow] {
        &self.shown
    }

    /// 最後に描いた枚の、egui の下に描く板と形（帯の画面と、run の板）。
    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// 最後に描いた枚の run の板（閉じていれば無い）。
    pub fn panel(&self) -> Option<&run::Placed> {
        self.panel.as_ref()
    }

    /// 最後に描いた枚の置き方。
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 最後に描いた枚の、移りの画面の置き方（まだ描いていなければ無い）。
    pub fn trends_layout(&self) -> Option<&trends::Placed> {
        self.trends_layout.as_ref()
    }

    /// 今の条件の URL の `#`（[`hash::format`]。今に付いて動く窓では `from`・`to` を書かず、長さが 6 時間でなければ `span` を
    /// 書く。移りの画面では窓・幅・`run` を書かない。言葉は、選んだ時だけ書く）。
    pub fn hash(&self) -> String {
        hash::format(&Params {
            view: self.view,
            repo: self.repo.clone(),
            workflow: self.filters.workflow.clone(),
            result: self.filters.result,
            window: (!self.live).then_some((self.window.from, self.window.to)),
            span: self.live.then_some(self.window.seconds()),
            days: Some(self.trend_days),
            run: self.selected,
            lang: self.chosen_lang,
        })
    }

    /// 窓を掴んでいる間か（URL の `#` は、離してから書く）。
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// 今の状態。
    pub fn status(&self) -> Status {
        let shown = match self.view {
            View::Timeline => (self.answer.is_some(), self.failure.is_some()),
            View::Trends => (
                self.shown_trends().is_some(),
                self.shown_failure().is_some(),
            ),
        };
        let state = match shown {
            (true, false) => "ready",
            (true, true) => "stale",
            (false, true) => "error",
            (false, false) => "loading",
        };
        let point = |p: Pos2| format!("{},{}", p.x.round(), p.y.round());
        let other = match self.view {
            View::Timeline => 1,
            View::Trends => 0,
        };
        let bar = match (&self.view, &self.trends_layout) {
            (View::Trends, Some(t)) => t.bar,
            _ => self.layout.bar,
        };
        let line = self
            .layout
            .lines
            .first()
            .filter(|_| self.view == View::Timeline);
        let (probe, probe_run) = self
            .layout
            .probe
            .map_or((String::new(), String::new()), |(p, id)| {
                (format!("{},{}", p.x.round(), p.y.round()), id.to_string())
            });
        Status {
            state,
            drawn: self.layout.drawn,
            probe,
            probe_run,
            selected: self.selected.map(|s| s.to_string()).unwrap_or_default(),
            window: format!(
                "{}/{}",
                rfc3339(self.window.from).unwrap_or_default(),
                rfc3339(self.window.to).unwrap_or_default()
            ),
            panel: match self.selected.map(|id| self.runs.get(&id)) {
                None => "",
                Some(Some(RunEntry {
                    answer: Some(_), ..
                })) => "ready",
                Some(Some(RunEntry {
                    failure: Some(_), ..
                })) => "error",
                Some(_) => "loading",
            },
            panel_jobs: self.panel.as_ref().map_or(0, |p| p.jobs),
            panel_url: self
                .panel
                .as_ref()
                .and_then(|p| p.url.clone())
                .unwrap_or_default(),
            view: self.view.name(),
            cards: match (&self.view, &self.trends_layout) {
                (View::Trends, Some(t)) => t.cards,
                _ => 0,
            },
            line_probe: line.map(|(r, _)| point(r.center())).unwrap_or_default(),
            line_repo: line.map(|(_, repo)| repo.clone()).unwrap_or_default(),
            tab_probe: if bar.tabs[other].is_positive() {
                point(bar.tabs[other].center())
            } else {
                String::new()
            },
            lang: self.lang().code(),
            runs: match self.view {
                View::Timeline => self.layout.summary.runs,
                View::Trends => 0,
            },
            chip_probe: if bar.chips[1].is_positive() {
                point(bar.chips[1].center())
            } else {
                String::new()
            },
            menu: self.menu.map_or("", Chip::name),
        }
    }
}

/// 答えを読む。読めなければ、画面に出す訳（server の誤りの `message` か、決まった訳）。
fn read<T: serde::de::DeserializeOwned>(status: u16, body: &[u8]) -> Result<T, Failure> {
    if status == 200 {
        return serde_json::from_slice(body).map_err(|_| Failure::Shape);
    }
    if status == 0 {
        return Err(Failure::Unreachable);
    }
    let message = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("message")?.as_str().map(str::to_owned));
    Err(message.map_or(Failure::Status(status), Failure::Message))
}

/// 字 1 つを、決めた所に置く（折り返さない。押せない）。
fn put(ui: &mut egui::Ui, t: &Text) {
    let font = egui::FontId::proportional(t.size);
    let galley = ui
        .painter()
        .layout_no_wrap(t.text.clone(), font.clone(), t.color);
    let rect = t.align.anchor_size(t.pos, galley.size());
    // 板の高さは置き方の四角のまま（札の段から出さない）。幅は、描いた字の幅に、左と同じ余白を右にも足した物。
    if let Some(plate) = t.plate {
        let pad = rect.min.x - plate.rect.min.x;
        let back = Rect::from_min_max(
            plate.rect.min,
            egui::pos2(rect.max.x + pad, plate.rect.max.y),
        );
        ui.painter().rect(
            back,
            4.0,
            plate.fill,
            plate.stroke,
            egui::StrokeKind::Inside,
        );
    }
    let rich = RichText::new(&t.text).font(font).color(t.color);
    ui.put(
        rect,
        egui::Label::new(rich)
            .selectable(false)
            .wrap_mode(egui::TextWrapMode::Extend),
    );
}

/// 移りの図の点の中身（重ねた時）: 日・試みの数・run の秒の中央値と遅い 1 割・runner 待ちの中央値・落ちた数。
fn day_tooltip(ui: &mut egui::Ui, day: &TrendDay, lang: Lang) {
    ui.label(RichText::new(format!("{} ・ {}", short(&day.workflow), day.day)).color(theme::MUTE));
    ui.label(lang.f(
        "day-tooltip-duration",
        &[
            ("median", lang.duration(day.median_duration_seconds).into()),
            ("p90", lang.duration(day.p90_duration_seconds).into()),
        ],
    ));
    let wait = day
        .median_wait_seconds
        .map_or_else(|| lang.t("unknown"), |d| lang.duration(d));
    ui.label(lang.f(
        "day-tooltip-count",
        &[
            ("n", day.count.into()),
            ("wait", wait.into()),
            ("failures", day.failures.into()),
        ],
    ));
    ui.label(RichText::new(lang.t("day-tooltip-open")).color(theme::MUTE));
}

/// run の中身（重ねた時）: workflow・題・branch・待ち・長さ・結果。
fn tooltip(ui: &mut egui::Ui, row: &RunRow, now: i64, lang: Lang) {
    let t = times(row, now);
    ui.label(
        RichText::new(format!("{} #{}", short(&row.workflow), row.run_number)).color(theme::MUTE),
    );
    ui.label(row.title.clone().unwrap_or_else(|| lang.t("no-title")));
    let mut line = row.branch.clone().unwrap_or_default();
    if row.attempt > 1 {
        line.push_str(" ・ ");
        line.push_str(&lang.f("attempt-nth", &[("n", row.attempt.into())]));
    }
    if !line.is_empty() {
        ui.label(RichText::new(line).color(theme::MUTE));
    }
    let wait = t
        .wait
        .map_or_else(|| lang.t("unknown"), |d| lang.duration(d));
    let length = match row.duration_seconds {
        Some(d) => lang.duration(d),
        None => lang.f(
            "still-running",
            &[("d", lang.duration(t.end - t.start).into())],
        ),
    };
    ui.label(lang.f(
        "run-tooltip",
        &[
            ("wait", wait.into()),
            ("length", length.into()),
            ("result", result_text(row, lang).into()),
        ],
    ));
}

// 試験（tests/）が使う。
#[cfg(all(test, not(target_arch = "wasm32")))]
use egui_kittest as _;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn run_は_まだ読んでいなければすぐ_読めなかったか古ければ_15_秒ごとに読む() {
        let mut entry = RunEntry::default();
        assert!(entry.due(0.0, &[]));
        entry.asking = true;
        assert!(!entry.due(0.0, &[]));
        // 読めなかった: 15 秒後に読み直す。
        entry.asking = false;
        entry.failure = Some(Failure::Unreachable);
        entry.at = 1000.0;
        assert!(!entry.due(1000.0 + POLL_MS - 1.0, &[]));
        assert!(entry.due(1000.0 + POLL_MS, &[]));
        // 読めた: 古くなければ読まない（古さの決まりは芯の `outdated`）。
        entry.failure = None;
        entry.answer = Some(RunAnswer {
            id: 1,
            attempts: Vec::new(),
        });
        assert!(!entry.due(1000.0 + POLL_MS, &[]));
    }
}
