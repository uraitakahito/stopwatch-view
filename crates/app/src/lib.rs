//! stopwatch-view の画面（egui）。WebAssembly にして、server が配る。
//!
//! 今あるのは、時間の帯の画面（A）。速さの移りの画面（移り）と、run を開く板は、後の版で足す。
//! - [`App`]: 画面の状態。HTTP を持たない: 読む物を [`App::requests`] で出し、答えを [`App::answered`] で受ける（ブラウザでは
//!   `web` が読む）。今の時刻も外から渡す（[`App::set_now`]）。だから native の試験が、答えを渡して画面を見られる。
//!   字と部品は egui が描き、その下に描く板と形は [`Scene`] にして出す（[`App::scene`]）。
//! - [`timeline`] は、答えと窓と画面の大きさから、板・形・字・当たりを置く純な関数。決まりの数は芯
//!   （`stopwatch_view_core::timeline`）に在る。
//! - [`scene`] は、光の段が描く物（形・板・面）の、ただの値。
//! - [`light`] は、見た目「ガラスと光」の、GPU で描く段の並び（GPU で動かすのは wasm の時だけ）。
//! - [`bench`] は、描く速さを測る入口（URL の `#bench=<数>`）の、作り物の画面と、枚の時刻の数え。
//! - [`theme`] は、色と、egui の見た目の決まり。
//! - `web`（wasm の時だけ）: ブラウザの入口。JavaScript（`boot.js`）が呼ぶ `WebHandle`。
//!
//! 動きは、新しい run が出てくる時の 0.4 秒だけ（濃さ 0・0.35・0.75・1 と、輪）。動きを減らす設定
//! （`prefers-reduced-motion`）では、それも無い。ほかの間は止まっていて、描き直し続けない。
pub mod bench;
// GPU で動かす所（light/run.rs）は wasm の時だけ在り、native では段の表を試験だけが読む。
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod light;
pub mod scene;
pub mod theme;
pub mod timeline;
#[cfg(target_arch = "wasm32")]
mod web;

use std::collections::{BTreeSet, HashMap};

use egui::{Rect, RichText};
use stopwatch_view_core::api::{ReposAnswer, RunRow, TimelinesAnswer};
use stopwatch_view_core::timeline::{
    DEFAULT_WINDOW_SECONDS, MAX_WINDOW_SECONDS, Window, density, duration_text, next_long_wait,
    parse_rfc3339, rfc3339, times,
};

pub use scene::Scene;
use timeline::{Input, Layout, Text, layout, result_text};

/// 開いている間、`/api/timelines` を読み直す間（ミリ秒）。隠れた tab では読まない（ブラウザが描くのを止める）。
pub const POLL_MS: f64 = 15_000.0;

/// 8 日の帯と、repo の一覧（測る repo は増え減りする）を読み直す間（ミリ秒）。
pub const OVERVIEW_MS: f64 = 300_000.0;
pub const REPOS_MS: f64 = 300_000.0;

/// 新しい run が出てくる長さ（ミリ秒）。
pub const APPEAR_MS: f64 = 400.0;

/// 8 日の帯の区切りの数（1 時間ごと）。
const OVERVIEW_BINS: usize = 8 * 24;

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
}

/// 画面。
#[derive(Debug)]
pub struct App {
    window: Window,
    /// 窓が今に付いて動くか（窓を動かすと外れる）。
    live: bool,
    repo: Option<String>,
    selected: Option<i64>,
    /// 今（UNIX の時刻。ミリ秒）。
    now_ms: f64,
    /// その地の時刻の、UTC から東への秒。
    offset: i64,
    reduced_motion: bool,
    /// `/api/repos` の repo の名。
    listed: Vec<String>,
    answer: Option<TimelinesAnswer>,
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
    failure: Option<String>,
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
    /// 最後に描いた枚。
    layout: Layout,
}

impl Default for App {
    fn default() -> Self {
        Self::starting("", 0.0, 0)
    }
}

/// URL の `#` の引数（`view=timeline&repo=&from=&to=&run=`）。
fn params(hash: &str) -> HashMap<&str, &str> {
    hash.trim_start_matches('#')
        .split('&')
        .filter_map(|p| p.split_once('='))
        .collect()
}

/// repo の名の形（`<owner>/<name>`。英数字と `.`・`_`・`-`）。
fn repo_name(text: &str) -> bool {
    let ok = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    text.split_once('/').is_some_and(|(o, n)| ok(o) && ok(n))
}

impl App {
    /// URL の `#`（`hash`）・今（UNIX の時刻。ミリ秒）・その地の時刻の、UTC から東への分で起こす。
    /// `from` と `to` が読めればその窓（1 分〜8 日に収める）、無ければ今に終わる 6 時間（今に付いて動く）。
    pub fn starting(hash: &str, now_ms: f64, offset_minutes: i32) -> Self {
        let p = params(hash);
        let now = (now_ms / 1000.0).floor() as i64;
        let given = match (
            p.get("from").and_then(|t| parse_rfc3339(t)),
            p.get("to").and_then(|t| parse_rfc3339(t)),
        ) {
            // 長さを 1 分〜8 日に収める（終わりは動かさない）。
            (Some(from), Some(to)) if from < to => Some(Window { from, to }.zoom(1.0, 1.0)),
            _ => None,
        };
        Self {
            window: given.unwrap_or_else(|| Window::latest(now, DEFAULT_WINDOW_SECONDS)),
            live: given.is_none(),
            repo: p
                .get("repo")
                .filter(|r| repo_name(r))
                .map(|r| (*r).to_owned()),
            selected: p.get("run").and_then(|r| r.parse().ok()),
            now_ms,
            offset: i64::from(offset_minutes) * 60,
            reduced_motion: false,
            listed: Vec::new(),
            answer: None,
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
            layout: Layout::default(),
        }
    }

    /// 動きを減らす設定（`prefers-reduced-motion`）。立っていれば、新しい run も、すぐに出す。
    pub fn set_reduced_motion(&mut self, on: bool) {
        self.reduced_motion = on;
        if on {
            self.born.clear();
        }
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

    /// 選んだ run の id。
    pub fn selected(&self) -> Option<i64> {
        self.selected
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
        let want = self.window.request();
        let covered = self.loaded.is_some_and(|l| l.covers(&want));
        let stale = self.now_ms - self.loaded_at >= POLL_MS;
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
        out
    }

    /// 読んだ答え（HTTP の状態の番号と本文。届かなければ状態は 0）を受ける。
    pub fn answered(&mut self, request: &Request, status: u16, body: &[u8]) {
        match request {
            Request::Repos => {
                self.repos_asking = false;
                match read::<ReposAnswer>(status, body) {
                    Ok(answer) => {
                        self.listed = answer.repos.into_iter().map(|r| r.name).collect();
                        self.repos_at = Some(self.now_ms);
                    }
                    // 読めなければ、15 秒後に読み直す（それまでは、答えに在る repo だけを行に出す）。
                    Err(_) => self.repos_retry_at = self.now_ms + POLL_MS,
                }
            }
            Request::Timelines { window, .. } => {
                self.asking = None;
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

    fn place(&self, screen: Rect) -> Layout {
        let repos = self.repos();
        let appearing: HashMap<(i64, u32), f32> = self
            .born
            .iter()
            .map(|(k, at)| (*k, ((self.now_ms - at) / APPEAR_MS).clamp(0.0, 1.0) as f32))
            .collect();
        let rows: &[RunRow] = self.answer.as_ref().map_or(&[], |a| &a.runs);
        let input = Input {
            rows,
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
            failure: self.failure.as_deref().filter(|_| self.answer.is_none()),
            stale_since: self
                .failure
                .as_ref()
                .filter(|_| self.answer.is_some())
                .map(|_| (self.loaded_at / 1000.0).floor() as i64),
        };
        layout(&input, screen)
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

    /// 画面を描く。地は塗らない（光の段が、egui の下に描く）。
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new())
            .show(ui, |ui| self.screen(ui));
    }

    fn screen(&mut self, ui: &mut egui::Ui) {
        let screen = ui.max_rect();
        let before = (self.window, self.selected);
        let mut placed = self.place(screen);

        // 帯の板: 掴んで動かす・ホイールとつまみで寄せる・押して選ぶ・重ねて中身を見る。
        let lanes = ui.interact(
            placed.panel,
            egui::Id::unique("lanes"),
            egui::Sense::click_and_drag(),
        );
        let span = self.window.seconds() as f32;
        let per_point = span / placed.lanes.width().max(1.0);
        if lanes.dragged() {
            let dx = lanes.drag_delta().x;
            if dx != 0.0 {
                self.move_window(self.window.shift((-dx * per_point).round() as i64));
            }
        }
        if lanes.hovered() {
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
            && let Some(pos) = lanes.interact_pointer_pos()
        {
            self.selected = placed.hit(pos).map(|k| self.rows()[k].id);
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
                self.selected = Some(id);
            }
        }
        ui.interact(
            placed.next_tab,
            egui::Id::unique("next-tab"),
            egui::Sense::hover(),
        )
        .on_hover_text("次の版");
        self.dragging = lanes.dragged() || strip.dragged();

        if (self.window, self.selected) != before {
            placed = self.place(screen);
        } else if let Some(pos) = lanes.hover_pos()
            && let Some(k) = placed.hit(pos)
        {
            let row = self.rows()[k].clone();
            let now = self.now();
            lanes.on_hover_ui_at_pointer(|ui| tooltip(ui, &row, now));
        }
        for t in &placed.texts {
            put(ui, t);
        }
        self.layout = placed;
    }

    fn rows(&self) -> &[RunRow] {
        self.answer.as_ref().map_or(&[], |a| &a.runs)
    }

    /// 最後に描いた枚の、egui の下に描く板と形。
    pub fn scene(&self) -> &Scene {
        &self.layout.scene
    }

    /// 最後に描いた枚の置き方。
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    /// 今の条件の URL の `#`（`#view=timeline&repo=&from=&to=&run=`。今に付いて動く窓では、`from`・`to` を書かない）。
    pub fn hash(&self) -> String {
        let mut hash = "#view=timeline".to_owned();
        if let Some(repo) = &self.repo {
            hash.push_str(&format!("&repo={repo}"));
        }
        if !self.live
            && let (Some(from), Some(to)) = (rfc3339(self.window.from), rfc3339(self.window.to))
        {
            hash.push_str(&format!("&from={from}&to={to}"));
        }
        if let Some(run) = self.selected {
            hash.push_str(&format!("&run={run}"));
        }
        hash
    }

    /// 窓を掴んでいる間か（URL の `#` は、離してから書く）。
    pub fn dragging(&self) -> bool {
        self.dragging
    }

    /// 今の状態。
    pub fn status(&self) -> Status {
        let state = match (&self.answer, &self.failure) {
            (Some(_), None) => "ready",
            (Some(_), Some(_)) => "stale",
            (None, Some(_)) => "error",
            (None, None) => "loading",
        };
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
        }
    }
}

/// 答えを読む。読めなければ、画面に出す訳（server の誤りの `message` か、決まった字）。
fn read<T: serde::de::DeserializeOwned>(status: u16, body: &[u8]) -> Result<T, String> {
    if status == 200 {
        return serde_json::from_slice(body).map_err(|_| "答えの形が違う".to_owned());
    }
    if status == 0 {
        return Err("server に届かない".to_owned());
    }
    let message = serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("message")?.as_str().map(str::to_owned));
    Err(message.unwrap_or_else(|| format!("server が {status} を返した")))
}

/// 字 1 つを、決めた所に置く（折り返さない。押せない）。
fn put(ui: &mut egui::Ui, t: &Text) {
    let font = egui::FontId::proportional(t.size);
    let galley = ui
        .painter()
        .layout_no_wrap(t.text.clone(), font.clone(), t.color);
    let rect = t.align.anchor_size(t.pos, galley.size());
    let mut rich = RichText::new(&t.text).font(font).color(t.color);
    if let Some(back) = t.back {
        rich = rich.background_color(back);
    }
    ui.put(
        rect,
        egui::Label::new(rich)
            .selectable(false)
            .wrap_mode(egui::TextWrapMode::Extend),
    );
}

/// run の中身（重ねた時）: workflow・題・branch・待ち・長さ・結果。
fn tooltip(ui: &mut egui::Ui, row: &RunRow, now: i64) {
    let t = times(row, now);
    let workflow = row.workflow.rsplit('/').next().unwrap_or(&row.workflow);
    ui.label(RichText::new(format!("{workflow} #{}", row.run_number)).color(theme::MUTE));
    ui.label(row.title.as_deref().unwrap_or("（題なし）"));
    let mut line = row.branch.clone().unwrap_or_default();
    if row.attempt > 1 {
        line.push_str(&format!(" ・ {} 度目", row.attempt));
    }
    if !line.is_empty() {
        ui.label(RichText::new(line).color(theme::MUTE));
    }
    let wait = t
        .wait
        .map_or_else(|| "分からない".to_owned(), duration_text);
    let length = match row.duration_seconds {
        Some(d) => duration_text(d),
        None => format!("{}（続いている）", duration_text(t.end - t.start)),
    };
    ui.label(format!(
        "待ち {wait} ・ 長さ {length} ・ {}",
        result_text(row)
    ));
}

// 試験（tests/）が使う。
#[cfg(all(test, not(target_arch = "wasm32")))]
use egui_kittest as _;
