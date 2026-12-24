//! stopwatch-view の画面（egui）。WebAssembly にして、server が配る。
//!
//! 今は、光の地にガラスの板を 1 枚置き、名と「作りかけ」の字を出すだけ（[`App`]）。actions-stopwatch を読む層と、時間の帯・
//! 速さの移りの画面は、後で足す。
//! - [`App`]: 画面。HTTP を持たない（読んだ答えは、後で外から渡す形にする）。字と部品は egui が描き、その下に描く板と形は
//!   [`Scene`] にして出す（[`App::scene`]）。
//! - [`scene`] は、光の段が描く物（形・板・面）の、ただの値。
//! - [`light`] は、見た目「ガラスと光」の、GPU で描く段の並び（GPU で動かすのは wasm の時だけ）。
//! - [`bench`] は、描く速さを測る入口（URL の `#bench=<数>`）の、作り物の画面と、枚の時刻の数え。
//! - [`theme`] は、色と、egui の見た目の決まり。
//! - `web`（wasm の時だけ）: ブラウザの入口。JavaScript（`boot.js`）が呼ぶ `WebHandle`。
pub mod bench;
// GPU で動かす所（light/run.rs）は wasm の時だけ在り、native では段の表を試験だけが読む。
#[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
pub mod light;
pub mod scene;
pub mod theme;
#[cfg(target_arch = "wasm32")]
mod web;

pub use scene::Scene;
use scene::{Instance, Kind, Panel};

/// 作りかけの間に出す字。
pub const WIP: &str = "作りかけ";

/// 画面。
#[derive(Debug, Default)]
pub struct App {
    /// 最後に描いた枚の、板と形。
    scene: Scene,
}

impl App {
    /// 画面を描く。地は塗らない（光の段が、egui の下に描く）。
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        let mut scene = Scene::default();
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(24.0))
            .show(ui, |ui| {
                let card = egui::Frame::new()
                    .inner_margin(egui::Margin::symmetric(28, 22))
                    .show(ui, |ui| {
                        let title = ui.heading(stopwatch_view_core::NAME);
                        ui.add_space(6.0);
                        ui.label(egui::RichText::new(WIP).color(theme::MUTE));
                        title.rect
                    });
                scene.panels.push(Panel {
                    rect: card.response.rect,
                    round: 18.0,
                });
                // 名の下の、光る短い線。
                let title = card.inner;
                let line = egui::Rect::from_min_size(
                    egui::pos2(title.min.x, title.max.y + 3.0),
                    egui::vec2(48.0, 2.5),
                );
                scene
                    .instances
                    .push(Instance::shape(Kind::Bar, line, 1.2, theme::RUN, 1.0, 1.6));
            });
        self.scene = scene;
    }

    /// 最後に描いた枚の、egui の下に描く板と形。
    pub fn scene(&self) -> &Scene {
        &self.scene
    }
}

// 試験（tests/）が使う。
#[cfg(all(test, not(target_arch = "wasm32")))]
use egui_kittest as _;
