//! ブラウザの入口（wasm の時だけ）。JavaScript（`boot.js`）が [`WebHandle`] を作り、canvas を渡して起こす。
//!
//! 画面（[`App`]）を canvas に出し、その下に光の段（[`Light`]）で地・板・形を描く。URL の `#bench=<数>` で起こすと、画面の
//! 代わりに、描く速さを測る作り物の画面（[`Bench`]）を、時の窓を動かし続けて描き、左上に測った値を出す。
use wasm_bindgen::prelude::*;

use crate::bench::{self, Bench, LOOP_SECONDS, Pace};
use crate::light::Light;
use crate::{App, theme};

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
        let bars = window.location().hash().ok().and_then(|h| bench::bars(&h));
        let target = canvas.clone();
        self.runner
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(move |cc| {
                    theme::apply(&cc.egui_ctx);
                    // eframe の wgpu は、描き手を取れなければ画面そのものを起こさない。だから wasm では、いつも在る。
                    // 字は、起こせない時に boot.js の「画面を起こせません: 」の後ろに出る（技術の字として英語で書く）。
                    let state = cc
                        .wgpu_render_state
                        .as_ref()
                        .ok_or("eframe did not provide a wgpu render state")?;
                    let light = Light::new(state);
                    log::info!("光の描き方: {}", light.plan_name());
                    Ok(Box::new(Shell {
                        app: App::default(),
                        light,
                        bench: bars.map(|n| Measure::new(n, window, target)),
                    }))
                }),
            )
            .await
    }
}

/// 画面と、その下に描く光の段と、測る入口。
struct Shell {
    app: App,
    light: Light,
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
            "{plan} ・ 帯 {} 本 ・ dpr {} ・ {}×{} px\n{fps} fps（2 秒の平均）・ 枚の間 p50 {} ms ・ p95 {} ms",
            self.scene.len(),
            self.window.device_pixel_ratio(),
            self.canvas.width(),
            self.canvas.height(),
            ms(0.5),
            ms(0.95),
        )
    }
}

impl eframe::App for Shell {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        // 光の段は、egui の部品と字のどれよりも下に描く（描く物が決まるのは部品を並べた後なので、先に置き場だけを取る）。
        let slot = ui.painter().add(egui::Shape::Noop);
        let screen = ui.ctx().viewport_rect();
        let shape = match &mut self.bench {
            None => {
                self.app.ui(ui);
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
