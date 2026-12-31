//! ブラウザの入口（wasm の時だけ）。JavaScript（`boot.js`）が [`WebHandle`] を作り、canvas を渡して起こす。
//!
//! 画面（[`App`]）を canvas に出し、その下に光の段（[`Light`]）で地・板・形を描く。ここは薄い層:
//! - 初めの条件を URL の `#` から決め、今の時刻・その地の時刻のずれ・ブラウザの言葉（`navigator.language`）・動きを減らす設定
//!   （`prefers-reduced-motion`。開いている間に替わっても渡す）を渡す。
//! - URL の `#` が替わったら（戻る・進む・手で書き替えた。`hashchange`）、画面を合わせる。
//! - 画面が求めた物（[`App::requests`]）を、同じ源の server から `ehttp`（fetch）で読み、答えを画面に渡す。tab が隠れている間は
//!   読まない（見えるようになったら描き直す）。
//! - 条件が替わったら、URL の `#` を書き替える。見方・絞り・run・言葉が替わった時は戻るの履歴を増やし（`pushState`）、窓だけが
//!   替わった時は増やさない（`replaceState`）。窓を掴んでいる間は書かない。
//! - 画面の今の状態を、`document.body` の `data-` の欄に書く（`data-state`・`data-drawn`・`data-probe`・`data-probe-run`・
//!   `data-selected`・`data-window`・`data-panel`・`data-panel-jobs`・`data-panel-url`・`data-view`・`data-cards`・
//!   `data-line-probe`・`data-line-repo`・`data-tab-probe`・`data-lang`・`data-runs`・`data-chip-probe`・`data-menu`。
//!   ブラウザの試験が読む）。
//! - run の板の「GitHub で開く」は、新しい tab で開く（`noopener`。開いた tab から、この画面に触らせない）。
//! - 起こしたら canvas に focus を置く（URL の `#…&run=` で板を開いた時も、Esc で閉じられる。egui は canvas の key だけを聞く）。
//! - 次に読む時（15 秒）と、新しい run が出てくる間（0.1 秒ごと）だけ描き直しを求める。ほかの間は止まっている。
//!
//! URL の `#bench=<数>` で起こすと、画面の代わりに、描く速さを測る作り物の画面（[`Bench`]）を、時の窓を動かし続けて描き、
//! 左上に測った値を出す。
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::*;

use crate::bench::{self, Bench, LOOP_SECONDS, Pace};
use crate::hash;
use crate::i18n::Lang;
use crate::light::Light;
use crate::{App, POLL_MS, Request, Status, theme};

/// 読んだ答えの置き場（読み終えた側が置き、描く側が取る）。状態の番号（届かなければ 0）と本文。
type Inbox = Arc<Mutex<Vec<(Request, u16, Vec<u8>)>>>;

/// 新しい run が出てくる間の、描き直しの間。
const APPEAR_TICK: Duration = Duration::from_millis(100);

/// JavaScript から起こす取っ手。
#[wasm_bindgen]
pub struct WebHandle {
    runner: eframe::WebRunner,
}

#[wasm_bindgen]
impl WebHandle {
    #[wasm_bindgen(constructor)]
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        // 誤りを、ブラウザの console に出す（2 度目の初めは、何もしない）。
        eframe::WebLogger::init(log::LevelFilter::Info).ok();
        Self {
            runner: eframe::WebRunner::new(),
        }
    }

    /// canvas に画面を出す。
    #[wasm_bindgen]
    pub async fn start(&self, canvas: web_sys::HtmlCanvasElement) -> Result<(), JsValue> {
        let window = web_sys::window().ok_or("no window")?;
        let hash = window.location().hash().unwrap_or_default();
        let bars = bench::bars(&hash);
        let target = canvas.clone();
        let focused = canvas.clone();
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    theme::apply(&cc.egui_ctx);
                    // eframe の wgpu は、描き手を取れなければ画面そのものを起こさない。だから wasm では、いつも在る。
                    // 字は、起こせない時に boot.js の「画面を起動できません: 」の後ろに出る（技術の字として英語で書く）。
                    let state = cc
                        .wgpu_render_state
                        .as_ref()
                        .ok_or("eframe did not provide a wgpu render state")?;
                    let light = Light::new(state);
                    log::info!("光の描き方: {}", light.plan_name());
                    watch_visibility(&window, cc.egui_ctx.clone());
                    // その地の時刻の、UTC から東への分（`getTimezoneOffset` は西への分）。
                    let offset = -web_sys::js_sys::Date::new_0().get_timezone_offset() as i32;
                    let mut app = App::starting(&hash, now_ms(), offset);
                    app.set_browser_lang(Lang::from_browser(
                        &window.navigator().language().unwrap_or_default(),
                    ));
                    let reduced = watch_reduced_motion(&window, cc.egui_ctx.clone());
                    app.set_reduced_motion(reduced.get());
                    Ok(Box::new(Shell {
                        written_hash: app.hash(),
                        app,
                        light,
                        inbox: Inbox::default(),
                        written: None,
                        arrived: watch_hash(&window, cc.egui_ctx.clone()),
                        reduced,
                        bench: bars.map(|n| Measure::new(n, window, target)),
                    }))
                }),
            )
            .await?;
        if let Err(error) = focused.focus() {
            log::warn!("canvas に focus を置けない: {error:?}");
        }
        Ok(())
    }
}

/// 今の時刻（UNIX の時刻。ミリ秒）。
fn now_ms() -> f64 {
    web_sys::js_sys::Date::now()
}

/// 動きを減らす設定か（替わったら、置き場の値を替えて描き直す）。
fn watch_reduced_motion(window: &web_sys::Window, ctx: egui::Context) -> Rc<Cell<bool>> {
    let Some(query) = window
        .match_media("(prefers-reduced-motion: reduce)")
        .ok()
        .flatten()
    else {
        return Rc::new(Cell::new(false));
    };
    let on = Rc::new(Cell::new(query.matches()));
    let (seen, read) = (on.clone(), query.clone());
    // 画面を閉じるまで聞くので、手放さない。
    let act = Closure::<dyn Fn()>::new(move || {
        seen.set(read.matches());
        ctx.request_repaint();
    })
    .into_js_value();
    if let Err(error) = query.add_event_listener_with_callback("change", act.unchecked_ref()) {
        log::warn!("動きを減らす設定の替わりを聞けない: {error:?}");
    }
    on
}

/// URL の `#` が替わったら（`hashchange`）、新しい `#` を置き場に置いて描き直す。
fn watch_hash(window: &web_sys::Window, ctx: egui::Context) -> Rc<RefCell<Option<String>>> {
    let arrived = Rc::new(RefCell::new(None));
    let (slot, location) = (arrived.clone(), window.location());
    let act = Closure::<dyn Fn()>::new(move || {
        *slot.borrow_mut() = Some(location.hash().unwrap_or_default());
        ctx.request_repaint();
    })
    .into_js_value();
    if let Err(error) = window.add_event_listener_with_callback("hashchange", act.unchecked_ref()) {
        log::warn!("URL の # の替わりを聞けない: {error:?}");
    }
    arrived
}

/// tab が見えるようになったら、描き直す（隠れている間に止めていた読み直しを、すぐする）。
fn watch_visibility(window: &web_sys::Window, ctx: egui::Context) {
    let Some(document) = window.document() else {
        return;
    };
    // 画面を閉じるまで聞くので、手放さない。
    let act = Closure::<dyn Fn()>::new(move || ctx.request_repaint()).into_js_value();
    if let Err(error) =
        document.add_event_listener_with_callback("visibilitychange", act.unchecked_ref())
    {
        log::warn!("tab の見え方を聞けない: {error:?}");
    }
}

/// tab が見えているか。
fn visible() -> bool {
    web_sys::window()
        .and_then(|w| w.document())
        .is_none_or(|d| d.visibility_state() == web_sys::VisibilityState::Visible)
}

/// 画面と、その下に描く光の段と、外につなぐ物と、測る入口。
struct Shell {
    app: App,
    light: Light,
    inbox: Inbox,
    /// `data-` の欄に書いてある状態と、URL に書いてある `#`。
    written: Option<Status>,
    written_hash: String,
    /// 替わった URL の `#`（まだ画面に渡していない物）と、動きを減らす設定。
    arrived: Rc<RefCell<Option<String>>>,
    reduced: Rc<Cell<bool>>,
    /// `#bench=<数>` で起こした時だけ在る。
    bench: Option<Measure>,
}

/// 描く速さを測る入口。
struct Measure {
    scene: Bench,
    pace: Pace,
    window: web_sys::Window,
    canvas: web_sys::HtmlCanvasElement,
    /// 測り始めの時刻（ミリ秒）。
    began: Option<f64>,
}

impl Measure {
    fn new(bars: usize, window: web_sys::Window, canvas: web_sys::HtmlCanvasElement) -> Self {
        Self {
            scene: Bench::new(bars),
            pace: Pace::default(),
            window,
            canvas,
            began: None,
        }
    }

    /// 今の時刻（`performance.now()`。ミリ秒）。
    fn now(&self) -> f64 {
        self.window.performance().map_or(0.0, |p| p.now())
    }

    /// 測った値の字: 描き方・画素の比・canvas の画素の数・FPS・枚の間の p50 と p95。
    fn readout(&self, plan: &str) -> String {
        let ms = |q| {
            self.pace
                .frame_ms(q)
                .map_or_else(|| "-".to_owned(), |ms| format!("{ms:.1}"))
        };
        let fps = self
            .pace
            .fps()
            .map_or_else(|| "-".to_owned(), |fps| format!("{fps:.1}"));
        format!(
            "{plan} ・ バー {} 本 ・ dpr {} ・ {}×{} px\n{fps} fps（2 秒の平均）・ 枚の間 p50 {} ms ・ p95 {} ms",
            self.scene.len(),
            self.window.device_pixel_ratio(),
            self.canvas.width(),
            self.canvas.height(),
            ms(0.5),
            ms(0.95),
        )
    }
}

impl Shell {
    /// 画面の 1 枚: 答えを渡し、求めた物を読み、描き、URL と `data-` の欄を書き、次に描く時を決める。
    fn timeline(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.app.set_now(now_ms());
        if let Some(hash) = self.arrived.borrow_mut().take() {
            self.app.apply_hash(&hash);
            // 合わせた後の `#` は、書き直さない（戻る・進むの履歴を、そのままにする）。
            self.written_hash = self.app.hash();
        }
        if self.reduced.get() != self.app.reduced_motion() {
            self.app.set_reduced_motion(self.reduced.get());
        }
        let answers = self
            .inbox
            .lock()
            .map(|mut inbox| std::mem::take(&mut *inbox))
            .unwrap_or_default();
        for (request, status, body) in answers {
            self.app.answered(&request, status, &body);
        }
        if visible() {
            for request in self.app.requests() {
                fetch(request, self.inbox.clone(), ctx.clone());
            }
        }
        // 描く間に選び替えた run も、すぐ読む。
        let more = self.app.show(ui);
        if visible() {
            for request in more {
                fetch(request, self.inbox.clone(), ctx.clone());
            }
        }
        if let Some(url) = self.app.take_open() {
            open_tab(&url);
        }
        let hash = self.app.hash();
        if hash != self.written_hash && !self.app.dragging() {
            rewrite(&hash, hash::pushes(&self.written_hash, &hash));
            self.written_hash = hash;
        }
        let status = self.app.status();
        if self.written.as_ref() != Some(&status) {
            write(&status);
            self.written = Some(status);
        }
        if self.app.animating() {
            ctx.request_repaint_after(APPEAR_TICK);
        } else {
            ctx.request_repaint_after(Duration::from_millis(POLL_MS as u64));
        }
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 光の段は、egui の部品と字のどれよりも下に描く（描く物が決まるのは部品を並べた後なので、先に置き場だけを取る）。
        let slot = ui.painter().add(egui::Shape::Noop);
        let screen = ui.ctx().viewport_rect();
        let shape = match &mut self.bench {
            None => {
                self.timeline(ui);
                self.light.draw(self.app.scene(), screen)
            }
            Some(measure) => {
                let now = measure.now();
                measure.pace.tick(now);
                let began = *measure.began.get_or_insert(now);
                let shift = ((now - began) / 1000.0 / LOOP_SECONDS).fract() as f32;
                let scene = measure.scene.scene(screen, shift);
                let text = measure.readout(self.light.plan_name());
                egui::Area::new(egui::Id::unique("bench"))
                    .fixed_pos(egui::pos2(12.0, 8.0))
                    .order(egui::Order::Foreground)
                    .show(ui.ctx(), |ui| {
                        // 折り返さない（値の並びが崩れない）。
                        ui.add(
                            egui::Label::new(
                                egui::RichText::new(text).monospace().color(theme::FG),
                            )
                            .wrap_mode(egui::TextWrapMode::Extend),
                        );
                    });
                // 測る間は、止まらずに描き続ける。
                ui.ctx().request_repaint();
                self.light.draw(&scene, screen)
            }
        };
        ui.painter().set(slot, shape);
    }
}

/// `request` を読み、答えを `inbox` に置いて、描き直しを求める。
fn fetch(request: Request, inbox: Inbox, ctx: egui::Context) {
    let path = request.path();
    ehttp::fetch(ehttp::Request::get(&path), move |response| {
        let (status, body) = match response {
            Ok(response) => (response.status, response.bytes),
            Err(error) => {
                log::warn!("{path} を読めない: {error}");
                (0, Vec::new())
            }
        };
        if let Ok(mut inbox) = inbox.lock() {
            inbox.push((request, status, body));
        }
        ctx.request_repaint();
    });
}

/// `url` を新しい tab で開く（`noopener`・`noreferrer`）。
fn open_tab(url: &str) {
    let Some(window) = web_sys::window() else {
        return;
    };
    if let Err(error) =
        window.open_with_url_and_target_and_features(url, "_blank", "noopener,noreferrer")
    {
        log::warn!("{url} を開けない: {error:?}");
    }
}

/// URL の `#` から後ろを `hash` に書き替える。`push` なら戻るの履歴を増やし、でなければ今の履歴を替える。
fn rewrite(hash: &str, push: bool) {
    let Some(window) = web_sys::window() else {
        return;
    };
    let location = window.location();
    let url = format!(
        "{}{}{hash}",
        location.pathname().unwrap_or_default(),
        location.search().unwrap_or_default()
    );
    if let Err(error) = window.history().and_then(|history| {
        if push {
            history.push_state_with_url(&JsValue::NULL, "", Some(&url))
        } else {
            history.replace_state_with_url(&JsValue::NULL, "", Some(&url))
        }
    }) {
        log::warn!("URL の # を書けない: {error:?}");
    }
}

/// 今の状態を、`document.body` の `data-` の欄に書く。
fn write(status: &Status) {
    let Some(body) = web_sys::window()
        .and_then(|window| window.document())
        .and_then(|document| document.body())
    else {
        return;
    };
    let data = body.dataset();
    for (name, value) in [
        ("state", status.state.to_owned()),
        ("drawn", status.drawn.to_string()),
        ("probe", status.probe.clone()),
        // `probeRun` は、属性の名では `data-probe-run`。
        ("probeRun", status.probe_run.clone()),
        ("selected", status.selected.clone()),
        ("window", status.window.clone()),
        // `panelJobs`・`panelUrl` は、属性の名では `data-panel-jobs`・`data-panel-url`。
        ("panel", status.panel.to_owned()),
        ("panelJobs", status.panel_jobs.to_string()),
        ("panelUrl", status.panel_url.clone()),
        // `lineProbe`・`lineRepo`・`tabProbe` は、属性の名では `data-line-probe`・`data-line-repo`・`data-tab-probe`。
        ("view", status.view.to_owned()),
        ("cards", status.cards.to_string()),
        ("lineProbe", status.line_probe.clone()),
        ("lineRepo", status.line_repo.clone()),
        ("tabProbe", status.tab_probe.clone()),
        // `chipProbe` は、属性の名では `data-chip-probe`。
        ("lang", status.lang.to_owned()),
        ("runs", status.runs.to_string()),
        ("chipProbe", status.chip_probe.clone()),
        ("menu", status.menu.to_owned()),
    ] {
        if let Err(error) = data.set(name, &value) {
            log::warn!("data-{name} を書けない: {error:?}");
        }
    }
}
