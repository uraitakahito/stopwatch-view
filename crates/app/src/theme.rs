//! 画面の色と、egui の見た目の決まり（暗い地）。
use egui::Color32;

/// 地。入口の style（`crates/server/web-src/app.css` の `background`）と同じ色。
pub const BG: Color32 = Color32::from_rgb(13, 16, 22);
/// 盤。
pub const PANEL: Color32 = Color32::from_rgb(20, 24, 32);
/// 控えめな字。
pub const MUTE: Color32 = Color32::from_rgb(138, 148, 166);
/// 字。
pub const FG: Color32 = Color32::from_rgb(226, 232, 242);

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
