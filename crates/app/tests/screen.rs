//! 画面（[`App`]）の試験。egui_kittest で、部品を名で引いて見る（絵の比べはしない）。
//!
//! 日本語の字は、試験の font に無いので、描けない字を許す（部品は名で引くので、字が描けなくても見られる）。
#![cfg(not(target_arch = "wasm32"))]

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use stopwatch_view_app::{App, WIP};

#[test]
fn 名と_作りかけの字を出す() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), App);
    harness.run();
    assert!(harness.query_by_label("stopwatch-view").is_some());
    assert!(harness.query_by_label(WIP).is_some());
}
