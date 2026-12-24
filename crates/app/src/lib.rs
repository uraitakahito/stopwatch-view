//! stopwatch-view の画面（egui）。WebAssembly にして、server が配る。
//!
//! 今は、暗い地に名と「作りかけ」の字を出すだけ（[`App`]）。actions-stopwatch を読む層と、時間の帯・速さの移りの画面は、
//! 後で足す。
//! - [`App`]: 画面。HTTP を持たない（読んだ答えは、後で外から渡す形にする）。
//! - [`theme`]: 色と、egui の見た目の決まり。
//! - `web`（wasm の時だけ）: ブラウザの入口。JavaScript（`boot.js`）が呼ぶ `WebHandle`。
pub mod theme;
#[cfg(target_arch = "wasm32")]
mod web;

/// 作りかけの間に出す字。
pub const WIP: &str = "作りかけ";

/// 画面。
#[derive(Debug, Default)]
pub struct App;

impl App {
    /// 画面を描く。
    pub fn ui(&mut self, ui: &mut egui::Ui) {
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG).inner_margin(16.0))
            .show(ui, |ui| {
                ui.heading(stopwatch_view_core::NAME);
                ui.label(egui::RichText::new(WIP).color(theme::MUTE));
            });
    }
}

// 試験（tests/）が使う。
#[cfg(all(test, not(target_arch = "wasm32")))]
use egui_kittest as _;
