//! 画面の色と、egui の見た目の決まり（暗い地）。
use egui::Color32;

/// 地（光の段が描けるまでの間と、試験の時）。入口の style（`crates/server/web-src/app.css` の `background`）と同じ色。
pub const BG: Color32 = Color32::from_rgb(13, 16, 22);
/// 盤。
pub const PANEL: Color32 = Color32::from_rgb(20, 24, 32);
/// 控えめな字。
pub const MUTE: Color32 = Color32::from_rgb(138, 148, 166);
/// 字。
pub const FG: Color32 = Color32::from_rgb(226, 232, 242);
/// 待ちの字（長い待ちの札・待ちの数）と、落ちた字（「×」・落ちた数）。暗い地の上で読める明るさにする。
pub const AMBER: Color32 = Color32::from_rgb(255, 179, 90);
pub const RED: Color32 = Color32::from_rgb(255, 122, 134);
/// 通った字（run の板の結果）と、押せる字（「GitHub で開く」・「すべて」）。
pub const GREEN: Color32 = Color32::from_rgb(110, 231, 168);
pub const ACCENT: Color32 = Color32::from_rgb(110, 214, 255);

/// 絞りの一覧の板（egui が字の上に描くので、光の段のガラスは透かせない。下の字が読めない濃さの、暗いガラスの色）と、その縁。
pub const GLASS: Color32 = Color32::from_rgba_premultiplied(18, 22, 31, 242);
pub const EDGE: Color32 = Color32::from_rgba_premultiplied(60, 70, 88, 200);

/// 光の段で描く形の色（gamma の値。0〜1）: 動いた・待った・落ちた。
pub const RUN: [f32; 3] = [0.30, 0.85, 1.0];
pub const WAIT: [f32; 3] = [1.0, 0.70, 0.28];
pub const FAIL: [f32; 3] = [1.0, 0.33, 0.42];
/// 30 秒以上の待ちの、行の地の色（gamma の値）と濃さ。紺の地に混ぜても茶や灰に寄らないよう、待ちの色より青を抜いて濃くする
/// （帯は光るので、上で読める）。
pub const WASH: [f32; 4] = [1.0, 0.62, 0.05, 0.58];

/// 見た目を決める（起こす時に 1 度）。
pub fn apply(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Dark);
    ctx.all_styles_mut(|style| {
        let visuals = &mut style.visuals;
        visuals.panel_fill = PANEL;
        visuals.window_fill = PANEL;
        visuals.extreme_bg_color = BG;
        visuals.override_text_color = Some(FG);
    });
}
