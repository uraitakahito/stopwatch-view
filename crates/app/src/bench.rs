//! 描く速さを測る入口（URL の `#bench=<数>`）。帯の画面（A）に似せた作り物の画面を、時の窓を動かし続けて描く。
//!
//! - [`Bench`]: 帯の数を決めて、帯（時刻・長さ・待ち・落ち）を初めに 1 度だけ作り、枚ごとに、窓の位置から形を並べる。
//!   帯は窓の幅で巡らせ、いつも決めた数の帯が見える。
//! - [`Pace`]: 枚の時刻（`performance.now()` のミリ秒）から、終わりの 2 秒の FPS と、枚の間の中ほど（p50）・遅い 5 分（p95）。
use std::collections::VecDeque;

use egui::{Rect, pos2, vec2};

use crate::scene::{Instance, Kind, Panel, Scene};
use crate::theme;

/// 帯を並べる行の数。
pub const LANES: usize = 40;

/// 窓が 1 巡りする長さ（秒）。
pub const LOOP_SECONDS: f64 = 60.0;

/// FPS を数える長さ（ミリ秒）。
const PACE_MS: f64 = 2000.0;

/// URL の `#` の後ろから、帯の数を読む（`bench=<数>`。`&` で区切った中の 1 つ）。
pub fn bars(hash: &str) -> Option<usize> {
    hash.trim_start_matches('#')
        .split('&')
        .find_map(|part| part.strip_prefix("bench="))
        .and_then(|n| n.parse().ok())
        .filter(|&n| n > 0)
}

/// 帯 1 本（時刻は窓の幅を 1 とした割合）。
#[derive(Clone, Copy, Debug)]
struct Bar {
    lane: usize,
    start: f32,
    length: f32,
    /// 前の待ちの長さ（無ければ 0）。
    wait: f32,
    failed: bool,
    /// 終わりに点を置くか。
    dot: bool,
}

/// 作り物の画面。
#[derive(Clone, Debug)]
pub struct Bench {
    bars: Vec<Bar>,
}

impl Bench {
    /// 帯 `count` 本（いつも同じ並び）。
    pub fn new(count: usize) -> Self {
        let mut seed = 0x2545_f491_u32;
        let mut next = move || {
            // xorshift（32 bit）。
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as f32 / u32::MAX as f32
        };
        let bars = (0..count)
            .map(|k| {
                let start = next();
                // 短い物が多く、ときどき長い（窓の 0.1〜3%）。
                let length = 0.001 + 0.029 * next().powi(3);
                let wait = if next() < 0.25 { 0.012 * next() } else { 0.0 };
                Bar {
                    lane: k % LANES,
                    start,
                    length,
                    wait,
                    failed: next() < 0.03,
                    dot: k % 12 == 0,
                }
            })
            .collect();
        Self { bars }
    }

    /// 帯の数。
    pub fn len(&self) -> usize {
        self.bars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.bars.is_empty()
    }

    /// 窓が `shift`（0〜1。1 で 1 巡り）だけ進んだ時の、画面 `screen` の板と形。
    pub fn scene(&self, screen: Rect, shift: f32) -> Scene {
        let mut scene = Scene::default();
        let (w, h) = (screen.width(), screen.height());
        let panel = |scene: &mut Scene, rect: Rect, round: f32| {
            scene.panels.push(Panel { rect, round });
        };
        // 上の段: 見方の 2 つの札と、絞りの 3 つの札。
        for k in 0..2 {
            panel(
                &mut scene,
                Rect::from_min_size(pos2(250.0 + 86.0 * k as f32, 18.0), vec2(80.0, 34.0)),
                17.0,
            );
        }
        for k in 0..3 {
            let x = w - 28.0 - 170.0 * (k + 1) as f32;
            panel(
                &mut scene,
                Rect::from_min_size(pos2(x, 20.0), vec2(160.0, 30.0)),
                15.0,
            );
        }
        // 4 つの数の板。
        let main = w - 48.0;
        for k in 0..4 {
            let cw = main / 4.0;
            panel(
                &mut scene,
                Rect::from_min_size(
                    pos2(24.0 + cw * k as f32 + 5.0, 72.0),
                    vec2(cw - 10.0, 74.0),
                ),
                14.0,
            );
        }
        // 帯の板と、下の 8 日の板。
        let tall = (h - 72.0 - 90.0 - 112.0).max(120.0);
        let lanes = Rect::from_min_size(pos2(24.0, 160.0), vec2(main, tall));
        panel(&mut scene, lanes, 20.0);
        panel(
            &mut scene,
            Rect::from_min_size(pos2(24.0, 160.0 + tall + 14.0), vec2(main, 78.0)),
            14.0,
        );

        let left = lanes.min.x + 150.0;
        let width = lanes.width() - 150.0 - 24.0;
        let top = lanes.min.y + 40.0;
        let room = lanes.height() - 64.0;
        // 時の目盛りの線。
        for k in 0..=6 {
            let x = left + width * k as f32 / 6.0;
            scene.instances.push(Instance::segment(
                pos2(x, top - 6.0),
                pos2(x, top + room),
                1.0,
                [1.0; 3],
                0.05,
                1.0,
            ));
        }
        let step = room / LANES as f32;
        let thick = (step * 0.6).clamp(3.0, 11.0);
        let at = |t: f32| left + width * t;
        for bar in &self.bars {
            let y = top + step * bar.lane as f32 + (step - thick) / 2.0;
            let start = (bar.start - shift).rem_euclid(1.0);
            if bar.wait > 0.0 {
                let from = (start - bar.wait).max(0.0);
                let rect = Rect::from_min_max(
                    pos2(at(from), y),
                    pos2(at(start).max(at(from) + thick), y + thick),
                );
                scene.instances.push(Instance::shape(
                    Kind::Wait,
                    rect,
                    thick / 2.0,
                    theme::WAIT,
                    1.0,
                    1.0,
                ));
            }
            // 短い帯も、太さより短くしない（潰れた楕円にしない）。
            let end = at((start + bar.length).min(1.0)).max(at(start) + thick);
            let rect = Rect::from_min_max(pos2(at(start), y), pos2(end, y + thick));
            let (kind, color, emit) = match bar.failed {
                true => (Kind::Fail, theme::FAIL, 1.3),
                false => (Kind::Bar, theme::RUN, 1.15),
            };
            scene
                .instances
                .push(Instance::shape(kind, rect, thick / 2.0, color, 1.0, emit));
            if bar.dot {
                let r = thick * 0.35;
                let dot = Rect::from_center_size(
                    pos2(end + r + 3.0, y + thick / 2.0),
                    vec2(2.0 * r, 2.0 * r),
                );
                scene
                    .instances
                    .push(Instance::shape(Kind::Dot, dot, r, theme::RUN, 1.0, 2.0));
            }
        }
        scene
    }
}

/// 枚の時刻の数え。
#[derive(Clone, Debug, Default)]
pub struct Pace {
    /// 終わりの [`PACE_MS`] の間の、枚の時刻（ミリ秒）。
    stamps: VecDeque<f64>,
}

impl Pace {
    /// 1 枚を描き始めた時刻を足す。
    pub fn tick(&mut self, now: f64) {
        self.stamps.push_back(now);
        while self.stamps.front().is_some_and(|&t| now - t > PACE_MS) {
            self.stamps.pop_front();
        }
    }

    /// 終わりの 2 秒の FPS（枚が 2 つより少なければ無い）。
    pub fn fps(&self) -> Option<f64> {
        let (first, last) = (self.stamps.front()?, self.stamps.back()?);
        let span = last - first;
        (self.stamps.len() > 1 && span > 0.0)
            .then(|| (self.stamps.len() - 1) as f64 * 1000.0 / span)
    }

    /// 枚の間（ミリ秒）の、割合 `q`（0〜1）の所の値。
    pub fn frame_ms(&self, q: f64) -> Option<f64> {
        let mut gaps: Vec<f64> = self
            .stamps
            .iter()
            .zip(self.stamps.iter().skip(1))
            .map(|(a, b)| b - a)
            .collect();
        if gaps.is_empty() {
            return None;
        }
        gaps.sort_by(f64::total_cmp);
        let k = ((gaps.len() - 1) as f64 * q).round() as usize;
        Some(gaps[k])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 帯の数は_url_の_bench_から読む() {
        assert_eq!(bars("#bench=5000"), Some(5000));
        assert_eq!(bars("#lang=ja&bench=20"), Some(20));
        assert_eq!(bars("#bench=0"), None);
        assert_eq!(bars("#bench=x"), None);
        assert_eq!(bars(""), None);
    }

    /// 窓をどこへ動かしても、帯は決めた数だけ描き、板は A の画面と同じ 11 枚。
    #[test]
    fn 帯は_いつも決めた数だけ描く() {
        let bench = Bench::new(5000);
        let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
        for shift in [0.0, 0.37, 0.99] {
            let scene = bench.scene(screen, shift);
            let tubes = scene
                .instances
                .iter()
                .filter(|i| i.kind == Kind::Bar as u8 as f32 || i.kind == Kind::Fail as u8 as f32)
                .count();
            assert_eq!(tubes, 5000);
            assert_eq!(scene.panels.len(), 11);
            let lanes = scene.panels[9].rect;
            assert!(
                scene
                    .instances
                    .iter()
                    .all(|i| lanes.expand(12.0).contains(pos2(i.rect[0], i.rect[1])))
            );
        }
    }

    #[test]
    fn fps_と枚の間は_終わりの_2_秒で数える() {
        let mut pace = Pace::default();
        for k in 0..300 {
            pace.tick(f64::from(k) * 10.0);
        }
        // 2 秒の間に 201 枚。
        assert!((pace.fps().unwrap() - 100.0).abs() < 1e-9);
        assert_eq!(pace.frame_ms(0.5), Some(10.0));
        pace.tick(3010.0);
        assert_eq!(pace.frame_ms(1.0), Some(20.0));
        assert_eq!(Pace::default().fps(), None);
    }
}
