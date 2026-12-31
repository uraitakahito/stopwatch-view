//! 画面（[`App`]）の試験。作り物の答えを渡し、egui_kittest で部品を名で引いて見る（絵の比べはしない）と、置き方
//! （[`layout`]）の形を数えて見る。
//!
//! 日本語の字は、試験の font に無いので、描けない字を許す（部品は名で引くので、字が描けなくても見られる）。
#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;

use egui::{Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use stopwatch_view_app::filter::Chip;
use stopwatch_view_app::i18n::Lang;
use stopwatch_view_app::run::Target;
use stopwatch_view_app::scene::Kind;
use stopwatch_view_app::theme;
use stopwatch_view_app::timeline::{
    BADGE_SIZE, Chips, Input, Layout, Measure, badge_width, layout,
};
use stopwatch_view_app::trends::{self as trends_screen, TOP_CARDS, legend_lines, ticks};
use stopwatch_view_app::{App, Request, View};
use stopwatch_view_core::api::{
    AttemptDetail, JobRow, RunAnswer, RunRow, Span, StepRow, TimelinesAnswer, TrendsAnswer,
};
use stopwatch_view_core::timeline::{Window, estimate_width};
use time::OffsetDateTime;

/// 今（2026-12-17T07:00:00Z。日本の時刻で 16:00）。
const NOW: i64 = 1_797_490_800;
const JST: i32 = 540;

fn at(t: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(t).unwrap()
}

/// `queued`（今からの秒。負は前）に始まり、`wait` 秒待って、`run` 秒動いた試み（`run` が無ければ走っている）。
fn row(
    id: i64,
    repo: &str,
    queued: i64,
    wait: i64,
    run: Option<i64>,
    conclusion: Option<&str>,
) -> RunRow {
    let q = NOW + queued;
    let started = q + wait;
    let finished = run.map(|r| started + r);
    RunRow {
        id,
        attempt: 1,
        repo: repo.to_owned(),
        workflow: ".github/workflows/build.yml".to_owned(),
        run_number: id,
        title: Some(format!("Add feature {id}")),
        branch: Some("main".to_owned()),
        event: "push".to_owned(),
        status: if run.is_some() {
            "completed"
        } else {
            "in_progress"
        }
        .to_owned(),
        conclusion: conclusion.map(str::to_owned),
        hit_time_limit: false,
        queued_at: at(q),
        started_at: Some(at(started)),
        finished_at: finished.map(at),
        seen_at: at(finished.unwrap_or(NOW)),
        waiting: vec![Span {
            start: at(q),
            end: Some(at(started)),
        }],
        running: vec![Span {
            start: at(started),
            end: finished.map(at),
        }],
        jobs_known: true,
        wait_seconds: Some(wait),
        duration_seconds: finished.map(|f| f - q),
        url: format!("https://github.com/{repo}/actions/runs/{id}"),
    }
}

const ALPHA: &str = "example/alpha";
const BETA: &str = "example/beta";

/// 作り物の答え: alpha に 21 本（うち 12 本は同じ時に重なる・3 本は近い長い待ち・落ちた 1 本・取り消し 1 本・走っている 1 本・
/// job を聞いていない 1 本）、beta に 3 本。
fn rows() -> Vec<RunRow> {
    let mut rows = Vec::new();
    // 3 時間前に 12 本が同時に重なる（段は 10 まで。2 本は「+2」）。
    for k in 0..12 {
        rows.push(row(
            100 + k,
            ALPHA,
            -3 * 3600 + k,
            4,
            Some(600),
            Some("success"),
        ));
    }
    // 2 時間前に、近い長い待ち 3 つ（まとめて 1 つの札）。
    rows.push(row(200, ALPHA, -2 * 3600, 75, Some(60), Some("success")));
    rows.push(row(
        201,
        ALPHA,
        -2 * 3600 + 30,
        158,
        Some(60),
        Some("failure"),
    ));
    rows.push(row(
        202,
        ALPHA,
        -2 * 3600 + 60,
        90,
        Some(60),
        Some("success"),
    ));
    // 離れた所に、1 つだけの長い待ち。
    rows.push(row(203, ALPHA, -3600, 61, Some(30), Some("cancelled")));
    // 30 秒の待ち（地に淡い色）と、10 秒の待ち（帯の太さより短いので、左に小さな印）。
    rows.push(row(204, ALPHA, -1800, 30, Some(20), Some("success")));
    rows.push(row(205, ALPHA, -1500, 10, Some(5), Some("success")));
    // 走っている run。
    rows.push(row(206, ALPHA, -300, 5, None, None));
    // job を聞いていない run（待ちを描かない）。
    let mut unknown = row(207, ALPHA, -900, 200, Some(60), Some("success"));
    unknown.jobs_known = false;
    unknown.wait_seconds = None;
    rows.push(unknown);
    // 短い run（点）。
    rows.push(row(208, ALPHA, -600, 1, Some(2), Some("success")));
    for k in 0..3 {
        rows.push(row(
            300 + k,
            BETA,
            -4 * 3600 + 600 * k,
            3,
            Some(40),
            Some("success"),
        ));
    }
    rows.sort_by_key(|r| r.queued_at);
    rows
}

fn answer(window: Window, rows: Vec<RunRow>) -> Vec<u8> {
    serde_json::to_vec(&TimelinesAnswer {
        from: at(window.from),
        to: at(window.to),
        runs: rows,
        truncated: false,
    })
    .unwrap()
}

/// 起こして、初めに求めた物に答えた画面。
fn loaded(hash: &str) -> App {
    let mut app = App::starting(hash, NOW as f64 * 1000.0, JST);
    for request in app.requests() {
        if let Request::Timelines { window, .. } = &request {
            app.answered(&request, 200, &answer(*window, rows()));
        }
    }
    app
}

fn harness(app: App, width: f32, height: f32) -> Harness<'static, App> {
    let mut harness = Harness::builder()
        .with_size(vec2(width, height))
        .allow_missing_glyphs()
        .build_ui_state(|ui, app: &mut App| app.ui(ui), app);
    harness.run();
    harness
}

fn click(harness: &mut Harness<'_, App>, pos: Pos2) {
    harness.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.run();
}

#[test]
fn 初めは_今に終わる_6_時間を読み_repo_と_8_日の帯も読む() {
    let mut app = App::starting("", NOW as f64 * 1000.0 + 25_000.0, JST);
    let requests = app.requests();
    let six = Window {
        from: NOW - 6 * 3600,
        to: NOW,
    };
    assert_eq!(
        requests,
        vec![
            Request::Repos,
            Request::Timelines {
                window: six,
                repo: None
            },
            Request::Overview {
                window: Window {
                    from: NOW - 8 * 86_400,
                    to: NOW
                }
            },
            Request::Trends {
                window: Window {
                    from: NOW - 8 * 86_400,
                    to: NOW
                },
                offset_minutes: JST
            },
        ]
    );
    assert_eq!(
        requests[1].path(),
        "/api/timelines?from=2026-12-17T01:00:00Z&to=2026-12-17T07:00:00Z"
    );
    // 読み終えるまで、同じ物は 2 度出さない。
    assert!(app.requests().is_empty());
    app.answered(&requests[1], 200, &answer(six, rows()));
    assert!(app.requests().is_empty());
    // 15 秒たったら、今に合わせて読み直す（同じ分なら、同じ期間）。
    app.set_now(NOW as f64 * 1000.0 + 40_000.0);
    assert_eq!(
        app.requests(),
        vec![Request::Timelines {
            window: six,
            repo: None
        }]
    );
}

#[test]
fn 読めなければ訳を出し_15_秒は読み直さない() {
    let mut app = App::starting("", NOW as f64 * 1000.0, JST);
    let request = app.requests().remove(1);
    app.answered(
        &request,
        503,
        r#"{"message":"actions-stopwatch に届きません"}"#.as_bytes(),
    );
    assert_eq!(app.status().state, "error");
    assert!(app.requests().is_empty());
    let harness = harness(app, 1600.0, 960.0);
    assert!(
        harness
            .query_by_label("読めません: actions-stopwatch に届きません")
            .is_some()
    );
}

#[test]
fn 上の段と_4_つの数と_repo_の行と_時刻の字を出す() {
    let harness = harness(loaded(""), 1600.0, 960.0);
    for label in [
        "stopwatch-view",
        "タイムライン",
        "推移",
        "2 repo ・ 12-17 10:00〜16:00（UTC+9）",
        "この 6 時間の run",
        // 窓に始まったのは 24 本。
        "24",
        "待ちの遅い 1 割（p90）",
        "いちばん長い待ち",
        "2分38秒",
        "長い待ち 4 本 →",
        "落ちた",
        "1 本",
        "alpha",
        "21 本",
        "beta",
        "3 本",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // 時刻の字は、帯の上と下に 1 つずつ（1 時間ごと）。
    assert_eq!(harness.query_all_by_label("13:00").count(), 2);
    let scene = harness.state().scene();
    // 板は、見方の札 2・幅の札 4・絞りの札 3・言葉の札・数の板 4・帯の板・8 日の帯。
    assert_eq!(scene.panels.len(), 16);
    // 見方の札は、14 点の字（タイムライン は 6 字、推移 は 2 字）が収まる幅で、期間の字（x 420）より前に終わる。
    let [timeline, trends] = harness.state().layout().bar.tabs;
    assert!(timeline.width() >= 6.0 * 14.0 && trends.width() >= 2.0 * 14.0);
    assert!(timeline.max.x < trends.min.x && trends.max.x < 420.0);
}

#[test]
fn 近い長い待ちの札は_1_つにまとめ_段に置けない_run_は_数で出す() {
    let harness = harness(loaded(""), 1600.0, 960.0);
    assert!(
        harness
            .query_by_label("! ×3 ・ いちばん長い 2分38秒")
            .is_some()
    );
    assert!(harness.query_by_label("! 1分01秒").is_some());
    assert!(harness.query_by_label("+2").is_some());
    // 落ちた run には「×」。
    assert_eq!(harness.query_all_by_label("×").count(), 1);
    assert_eq!(harness.state().layout().drawn, 24 - 2);
}

#[test]
fn 帯の形の決まり() {
    let rows = rows();
    let repos = vec![ALPHA.to_owned(), BETA.to_owned()];
    let appearing = HashMap::new();
    let lines = HashMap::new();
    let mut input = Input {
        rows: &rows,
        repos: &repos,
        window: Window {
            from: NOW - 6 * 3600,
            to: NOW,
        },
        now: NOW,
        offset: 9 * 3600,
        selected: None,
        appearing: &appearing,
        overview: None,
        truncated: false,
        loading: false,
        failure: None,
        stale_since: None,
        reserve: 0.0,
        chips: Chips::default(),
        live_span: None,
        lang: Lang::Ja,
        lines: &lines,
        measure: None,
    };
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
    let placed = layout(&input, screen);
    let of = |kind: Kind| {
        placed
            .scene
            .instances
            .iter()
            .filter(move |i| i.kind == kind as u8 as f32)
    };
    // 帯の太さは 11 点。2 秒の run も、太さより短くしない（丸い点）。
    let dot = placed
        .hits
        .iter()
        .find(|h| rows[h.row].id == 208)
        .unwrap()
        .rect
        .shrink(2.0);
    assert_eq!((dot.width(), dot.height()), (11.0, 11.0));
    // 6 時間の窓では、帯の太さ（11 点）は 172 秒ほど。それより短い待ちは縞にせず、8 秒以上なら左に小さな印
    // （幅 3 点。75・158・90・61・30・10 秒の 6 つ）。4 秒の待ちと、job を聞いていない run（200 秒）には付けない。
    assert_eq!(of(Kind::Wait).count(), 0);
    assert_eq!(of(Kind::Bar).filter(|i| i.rect[2] == 3.0).count(), 6);
    // 30 秒以上の待ちは、行の地に琥珀色（5 つ。2 時間前の重なる 3 つは 1 つにまとめるので、面は 3 つ）。
    assert_eq!(placed.scene.areas.len(), 3);
    assert!(placed.scene.areas.iter().all(|a| a.color == theme::WASH));
    // 時の線は、帯より先（下）に描く。
    let first_tube = placed
        .scene
        .instances
        .iter()
        .position(|i| i.kind == Kind::Bar as u8 as f32 && i.rect[3] == 11.0)
        .unwrap();
    let last_line = placed
        .scene
        .instances
        .iter()
        .rposition(|i| i.kind == Kind::Line as u8 as f32 && (i.alpha - 0.16).abs() < 1e-6)
        .unwrap();
    assert!(last_line < first_tube);
    // 札の幅は、字の幅の見積もり（13 点。日本語の字は 1 字 13 点、ASCII の字は 7.8 点）と余白 10 点: まとめた札は、
    // 1 つの札より広い。
    assert_eq!(badge_width(1, 158, Lang::Ja, None), 75.0);
    assert!(badge_width(3, 158, Lang::Ja, None) > 150.0);

    // 1 時間の窓では、太さは 29 秒ほど: 75・158・90 秒の待ちは縞（帯の前）。
    input.window = Window {
        from: NOW - 9000,
        to: NOW - 5400,
    };
    let zoomed = layout(&input, screen);
    let waits: Vec<usize> = zoomed
        .scene
        .instances
        .iter()
        .enumerate()
        .filter(|(_, i)| i.kind == Kind::Wait as u8 as f32)
        .map(|(k, _)| k)
        .collect();
    assert_eq!(waits.len(), 3);
    // 縞は、その run の管のすぐ後（上）に描く。
    for k in waits {
        assert_eq!(
            zoomed.scene.instances[k - 1].rect[1],
            zoomed.scene.instances[k].rect[1]
        );
    }
}

/// 帯の画面の置き方の入力（6 時間の窓、絞り・板・線は無し）。
fn timeline_input<'a>(
    rows: &'a [RunRow],
    repos: &'a [String],
    window: Window,
    appearing: &'a HashMap<(i64, u32), f32>,
    lines: &'a HashMap<String, Vec<Option<i64>>>,
) -> Input<'a> {
    Input {
        rows,
        repos,
        window,
        now: NOW,
        offset: 9 * 3600,
        selected: None,
        appearing,
        overview: None,
        truncated: false,
        loading: false,
        failure: None,
        stale_since: None,
        reserve: 0.0,
        chips: Chips::default(),
        live_span: None,
        lang: Lang::Ja,
        lines,
        measure: None,
    }
}

/// 長い待ちの札が、どの帯（管・待ちの縞・小さな印・点）にも重ならず、帯の所の左右に収まり、13 点の字で、琥珀色の 1 点の
/// 縁の板を持つ。札の数を返す。
fn assert_badges_clear(placed: &Layout) -> usize {
    let bars: Vec<Rect> = placed
        .scene
        .instances
        .iter()
        .filter(|i| {
            [Kind::Bar, Kind::Wait, Kind::Fail, Kind::Dot]
                .iter()
                .any(|&k| i.kind == k as u8 as f32)
        })
        .map(|i| Rect::from_min_size(pos2(i.rect[0], i.rect[1]), vec2(i.rect[2], i.rect[3])))
        .filter(|r| placed.lanes.expand(8.0).contains(r.center()))
        .chain(placed.hits.iter().map(|h| h.rect))
        .collect();
    assert!(!bars.is_empty());
    let plates: Vec<Rect> = placed
        .texts
        .iter()
        .filter_map(|t| t.plate)
        .map(|p| p.rect)
        .collect();
    for (k, a) in plates.iter().enumerate() {
        for b in &plates[k + 1..] {
            assert!(!a.intersects(*b), "{a:?} {b:?}");
        }
    }
    let mut n = 0;
    for t in &placed.texts {
        let Some(plate) = t.plate else { continue };
        n += 1;
        assert_eq!(t.size, BADGE_SIZE);
        assert_eq!(BADGE_SIZE, 13.0);
        assert_eq!(plate.stroke.width, 1.0);
        assert_eq!(plate.stroke.color, theme::AMBER);
        assert!(plate.rect.min.x >= placed.lanes.min.x && plate.rect.max.x <= placed.lanes.max.x);
        assert!(plate.rect.contains(t.pos), "{}", t.text);
        for bar in &bars {
            assert!(
                !plate.rect.intersects(*bar),
                "{} {:?} {:?}",
                t.text,
                plate.rect,
                bar
            );
        }
    }
    n
}

/// 込んだ作り物の答え: 6 つの repo に、それぞれ 60 本（段の上限を越えて重なり、1〜15 分の長い待ちが多い）。
fn dense_rows() -> (Vec<RunRow>, Vec<String>) {
    let repos: Vec<String> = (0..6).map(|k| format!("example/r{k}")).collect();
    let mut rows = Vec::new();
    let mut seed: i64 = 7;
    let mut next = |m: i64| {
        seed = (seed * 1_103_515_245 + 12_345) % 2_147_483_648;
        (seed >> 8) % m
    };
    for (r, repo) in repos.iter().enumerate() {
        for k in 0..60 {
            let queued = -6 * 3600 + next(6 * 3600);
            let wait = match next(4) {
                0 => 60 + next(900),
                1 => 30 + next(30),
                _ => next(20),
            };
            let run = Some(20 + next(1200));
            let id = (r * 1000 + k) as i64;
            let conclusion = if k % 17 == 0 { "failure" } else { "success" };
            rows.push(row(id, repo, queued, wait, run, Some(conclusion)));
        }
    }
    rows.sort_by_key(|r| r.queued_at);
    (rows, repos)
}

#[test]
fn 長い待ちの札は_帯に重ねず_札の在る行の上の段に置く() {
    let (dense, repos) = dense_rows();
    let appearing = HashMap::new();
    let lines = HashMap::new();
    let six = Window {
        from: NOW - 6 * 3600,
        to: NOW,
    };
    let one = Window {
        from: NOW - 3 * 3600,
        to: NOW - 2 * 3600,
    };
    // 字の幅は、見積もりと、それより 2 割狭く量る作り物の両方で。
    let narrow = |text: &str, size: f32| estimate_width(text, size) * 0.8;
    for (window, measure) in [six, one]
        .into_iter()
        .flat_map(|w| [(w, None), (w, Some(Measure(&narrow)))])
    {
        for (w, h) in [(1600.0, 960.0), (1280.0, 800.0), (1000.0, 640.0)] {
            let input = Input {
                measure,
                ..timeline_input(&dense, &repos, window, &appearing, &lines)
            };
            let placed = layout(&input, Rect::from_min_size(Pos2::ZERO, vec2(w, h)));
            assert!(assert_badges_clear(&placed) > 10, "{w}x{h}");
        }
    }
    // 作り物の答え（alpha に札が 2 つ）でも。
    let small = rows();
    let repos = vec![ALPHA.to_owned(), BETA.to_owned()];
    let input = timeline_input(&small, &repos, six, &appearing, &lines);
    let placed = layout(&input, Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 960.0)));
    assert_eq!(assert_badges_clear(&placed), 2);
}

#[test]
fn 右の端で寄せた札も_前の札に重ねない() {
    // 窓の終わりの近くに、まとまらない 2 つの長い待ち（6 時間の窓の 1600 点では、札 1 つは 1,200 秒ほどの幅）。右の札は
    // 右の端より出るので左へ送り、前の札も、間を空けて左へ送る。
    let rows = vec![
        row(1, ALPHA, -1800, 61, Some(30), Some("success")),
        row(2, ALPHA, -400, 62, Some(30), Some("success")),
    ];
    let repos = vec![ALPHA.to_owned()];
    let (appearing, lines) = (HashMap::new(), HashMap::new());
    let window = Window {
        from: NOW - 6 * 3600,
        to: NOW,
    };
    let input = timeline_input(&rows, &repos, window, &appearing, &lines);
    let placed = layout(&input, Rect::from_min_size(Pos2::ZERO, vec2(1600.0, 960.0)));
    let plates: Vec<Rect> = placed
        .texts
        .iter()
        .filter_map(|t| t.plate)
        .map(|p| p.rect)
        .collect();
    assert_eq!(plates.len(), 2);
    assert_eq!(plates[1].max.x, placed.lanes.max.x);
    assert!(plates[0].max.x + 4.0 <= plates[1].min.x);
    assert_badges_clear(&placed);
}

/// ブラウザの試験の見本の行（`e2e/stub-data.json`。時刻は今からの秒）を、答えの行にする。
fn stub_rows() -> (Vec<RunRow>, Vec<String>) {
    let data: serde_json::Value =
        serde_json::from_str(include_str!("../../../e2e/stub-data.json")).unwrap();
    let repos: Vec<String> = data["repos"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r.as_str().unwrap().to_owned())
        .collect();
    let workflows = data["workflows"].as_array().unwrap();
    let time = |v: &serde_json::Value| v.as_i64().map(|t| at(NOW + t));
    let spans = |v: &serde_json::Value| -> Vec<Span> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|s| Span {
                start: time(&s[0]).unwrap(),
                end: time(&s[1]),
            })
            .collect()
    };
    let rows = data["rows"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| {
            let wf = &workflows[r[0].as_u64().unwrap() as usize];
            let repo = repos[wf[0].as_u64().unwrap() as usize].clone();
            let (queued, end) = (time(&r[8]).unwrap(), time(&r[11]));
            let running = spans(&r[10]);
            RunRow {
                id: r[1].as_i64().unwrap(),
                attempt: r[2].as_u64().unwrap() as u32,
                workflow: wf[1].as_str().unwrap().to_owned(),
                run_number: r[3].as_i64().unwrap(),
                title: None,
                branch: r[4].as_str().map(str::to_owned),
                event: r[5].as_str().unwrap().to_owned(),
                status: r[6].as_str().unwrap().to_owned(),
                conclusion: r[7].as_str().map(str::to_owned),
                hit_time_limit: false,
                queued_at: queued,
                started_at: running.first().map(|s| s.start),
                finished_at: end,
                seen_at: end.unwrap_or(at(NOW)),
                waiting: spans(&r[9]),
                running,
                jobs_known: r[12].as_i64() == Some(1),
                wait_seconds: None,
                duration_seconds: None,
                url: String::new(),
                repo,
            }
        })
        .collect();
    (rows, repos)
}

#[test]
fn ブラウザの試験の見本の行でも_長い待ちの札は帯に重ねない() {
    let (rows, repos) = stub_rows();
    let appearing = HashMap::new();
    let lines = HashMap::new();
    // 既定の 6 時間の窓（6 つの repo が同じ時に待った山が入る）と、その山の 1 時間。
    for window in [
        Window {
            from: NOW - 6 * 3600,
            to: NOW,
        },
        Window {
            from: NOW - 3 * 3600 - 1800,
            to: NOW - 3 * 3600 + 1800,
        },
    ] {
        for (w, h) in [(1600.0, 960.0), (1280.0, 800.0)] {
            let input = timeline_input(&rows, &repos, window, &appearing, &lines);
            let placed = layout(&input, Rect::from_min_size(Pos2::ZERO, vec2(w, h)));
            assert!(assert_badges_clear(&placed) >= 6, "{w}x{h}");
        }
    }
}

#[test]
fn run_を押すと選び_url_の_hash_に_run_を書く() {
    let mut harness = harness(loaded(""), 1600.0, 960.0);
    let (probe, id) = harness.state().layout().probe.unwrap();
    click(&mut harness, probe);
    assert_eq!(harness.state().selected(), Some(id));
    assert_eq!(harness.state().hash(), format!("#view=timeline&run={id}"));
    assert_eq!(harness.state().status().selected, id.to_string());
    // 選んだ run には輪。
    assert!(
        harness
            .state()
            .scene()
            .instances
            .iter()
            .any(|i| i.kind == Kind::Ring as u8 as f32 && i.alpha == 0.9 && i.rect[3] < 20.0)
    );
}

#[test]
fn 長い待ちの板を押すと_順に窓を寄せる() {
    let mut harness = harness(loaded(""), 1600.0, 960.0);
    let card = harness.state().layout().long_card.center();
    click(&mut harness, card);
    // 初めの長い待ち（2 時間前）を真ん中に寄せる。ただし、未来へは窓の 1 割（36 分）まで。
    let first = harness.state().window();
    assert_eq!(first.seconds(), 6 * 3600);
    assert_eq!(first.to, NOW + 2160);
    assert_eq!(harness.state().selected(), Some(200));
    // 窓を動かしたので、URL に窓を書く。
    assert_eq!(
        harness.state().hash(),
        "#view=timeline&from=2026-12-17T01:36:00Z&to=2026-12-17T07:36:00Z&run=200"
    );
    // 次からは、前に選んだ run より後に始まった長い待ち（窓を動かして窓の内の一覧が替わっても、飛ばさず、繰り返さない）。
    // run を選ぶと板が開き、数の板は狭まるので、押す所は毎回読み直す。
    for id in [201, 202, 203, 200, 201] {
        let card = harness.state().layout().long_card.center();
        click(&mut harness, card);
        assert_eq!(harness.state().selected(), Some(id));
    }
}

#[test]
fn url_の_hash_から窓と_repo_と_run_を読む() {
    let app = App::starting(
        "#view=timeline&repo=example/beta&from=2026-12-16T17:00:00Z&to=2026-12-16T19:00:00Z&run=301",
        NOW as f64 * 1000.0,
        JST,
    );
    assert_eq!(app.window().seconds(), 2 * 3600);
    assert_eq!(app.selected(), Some(301));
    assert_eq!(
        app.hash(),
        "#view=timeline&repo=example/beta&from=2026-12-16T17:00:00Z&to=2026-12-16T19:00:00Z&run=301"
    );
    // 形の違う repo は読まない。8 日より長い窓は、8 日に縮める。
    let app = App::starting(
        "#repo=a b&from=2026-12-01T00:00:00Z&to=2026-12-17T00:00:00Z",
        NOW as f64 * 1000.0,
        JST,
    );
    assert_eq!(app.window().seconds(), 8 * 86_400);
    assert!(!app.hash().contains("repo="));
}

#[test]
fn 幅の札を押すと_今に終わるその長さで今に付いて動き_url_に_span_を書く() {
    let mut harness = harness(loaded(""), 1600.0, 960.0);
    for label in ["1 時間", "6 時間", "1 日", "7 日"] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // 札は 1 段目で、期間の字より右・絞りの札より左。
    let bar = harness.state().layout().bar;
    let period = harness
        .query_by_label("2 repo ・ 12-17 10:00〜16:00（UTC+9）")
        .unwrap()
        .rect();
    // 画面の上の端（見方の札は上の端から 18 点）。harness の画面は余白の分だけずれる。
    let top = bar.tabs[0].min.y - 18.0;
    assert!(bar.spans.iter().all(|r| r.min.y == top + 20.0));
    assert!(bar.spans[0].min.x > period.max.x && bar.spans[3].max.x < bar.chips[0].min.x);
    // 6 時間の札に下線（今に付いて動く 6 時間）。
    assert_eq!(harness.state().hash(), "#view=timeline");
    click(&mut harness, bar.spans[2].center());
    let app = harness.state_mut();
    assert_eq!(
        app.window(),
        Window {
            from: NOW - 86_400,
            to: NOW
        }
    );
    assert_eq!(app.hash(), "#view=timeline&span=24h");
    // 24 時間以上の窓は、60 秒ごとに読み直す。
    assert_eq!(app.poll_ms(), 60_000.0);
    let mut app = loaded("#span=24h");
    assert_eq!(app.window().seconds(), 86_400);
    app.set_now((NOW + 40) as f64 * 1000.0);
    assert!(
        !app.requests()
            .iter()
            .any(|r| matches!(r, Request::Timelines { .. }))
    );
    app.set_now((NOW + 61) as f64 * 1000.0);
    assert!(
        app.requests()
            .iter()
            .any(|r| matches!(r, Request::Timelines { window, .. } if window.seconds() == 86_400 && window.to == NOW + 60))
    );
}

#[test]
fn url_の_span_で長さを読み_動かした窓から_span_の無い_hash_で_6_時間に戻る() {
    let mut app = App::starting("#view=timeline&span=7d", NOW as f64 * 1000.0, JST);
    assert_eq!(
        app.window(),
        Window {
            from: NOW - 7 * 86_400,
            to: NOW
        }
    );
    assert_eq!(app.hash(), "#view=timeline&span=7d");
    // `from`・`to` が在れば、`span` は見ない。
    app.apply_hash("#view=timeline&span=7d&from=2026-12-16T17:00:00Z&to=2026-12-16T19:00:00Z");
    assert_eq!(app.window().seconds(), 2 * 3600);
    assert!(!app.hash().contains("span="));
    // 戻るで `span=24h` の `#` に戻れば、今に終わる 24 時間。`span` の無い `#` なら 6 時間。
    app.apply_hash("#view=timeline&span=24h");
    assert_eq!(
        app.window(),
        Window {
            from: NOW - 86_400,
            to: NOW
        }
    );
    app.apply_hash("#view=timeline");
    assert_eq!(app.window().seconds(), 6 * 3600);
    // 札に無い長さは読まない（6 時間）。
    let app = App::starting("#span=3h", NOW as f64 * 1000.0, JST);
    assert_eq!(app.window().seconds(), 6 * 3600);
}

#[test]
fn 狭い画面では幅の札を_2_段目に置き_読めていない字を札の右に寄せる() {
    let mut app = loaded("");
    app.set_now((NOW + 15) as f64 * 1000.0);
    let request = app.requests().remove(0);
    app.answered(&request, 502, r#"{"message":"x"}"#.as_bytes());
    let harness = harness(app, 1000.0, 640.0);
    let bar = harness.state().layout().bar;
    let top = bar.tabs[0].min.y - 18.0;
    assert!(
        bar.spans
            .iter()
            .all(|r| r.min.y == top + 51.0 && r.max.y <= top + 72.0)
    );
    for k in 0..3 {
        assert!(bar.spans[k].max.x < bar.spans[k + 1].min.x);
    }
    // 1 段目の札（見方・絞り）と重ならない。
    for r in bar.spans {
        assert!(bar.tabs.iter().chain(&bar.chips).all(|o| !o.intersects(r)));
    }
    let stale = harness
        .query_by_label("読めていない（最後に読めたのは 16:00）")
        .unwrap()
        .rect();
    assert!(stale.min.x > bar.spans[3].max.x);
    // 字は、札の真ん中の高さに並ぶ。
    assert_eq!(stale.center().y, bar.spans[3].center().y);
    // 札は 2 段目でも押せる。
    let mut harness = harness;
    click(&mut harness, bar.spans[0].center());
    assert_eq!(harness.state().window().seconds(), 3600);
}

#[test]
fn 札の段は窓の長さで替わらず_英語の長い字でも_2_段目で重ならない() {
    // 日をまたがない 6 時間と、またぐ 1 日で、段が同じ（1520〜1566 点の幅でも、押した札が動かない）。
    for width in [1000.0, 1540.0, 1600.0] {
        let mut harness = harness(loaded(""), width, 960.0);
        let before = harness.state().layout().bar.spans;
        click(&mut harness, before[2].center());
        assert_eq!(harness.state().window().seconds(), 86_400);
        assert_eq!(harness.state().layout().bar.spans, before, "{width}");
    }
    let harness = harness(loaded("#lang=en"), 1000.0, 640.0);
    let bar = harness.state().layout().bar;
    for k in 0..3 {
        assert!(bar.spans[k].max.x < bar.spans[k + 1].min.x);
    }
    for r in bar.spans {
        assert!(bar.tabs.iter().chain(&bar.chips).all(|o| !o.intersects(r)));
    }
}

#[test]
fn 期間の字は_どの幅でも上の段の札に重ならず_狭い画面では_2_段目の左に置く() {
    // 帯と移りの画面、日本語と英語、repo で絞った時（絞りの札が広い）で。期間の字は、描いた字の所（accesskit）で見る。
    let cases = [
        ("", "2 repo ・ 12-17 10:00〜16:00（UTC+9）"),
        ("#lang=en", "2 repos · 12-17 10:00–16:00 (UTC+9)"),
        (
            "#repo=example/alpha",
            "1 repo ・ 12-17 10:00〜16:00（UTC+9）",
        ),
        ("#view=trends", "2 repo ・ 7 日（12-10〜12-17・UTC+9）"),
        (
            "#view=trends&lang=en",
            "2 repos · 7 days (12-10–12-17 · UTC+9)",
        ),
    ];
    for (hash, label) in cases {
        for width in [
            1000.0, 1100.0, 1200.0, 1300.0, 1400.0, 1600.0, 1700.0, 1920.0,
        ] {
            let at = format!("{hash} {width}");
            let harness = harness(loaded_all(hash), width, 960.0);
            let bar = match harness.state().view() {
                View::Timeline => harness.state().layout().bar,
                View::Trends => trends_layout(&harness).bar,
            };
            let period = harness.query_by_label(label).expect(&at).rect();
            let others = bar.tabs.iter().chain(&bar.chips).chain(&bar.spans);
            for r in others.chain([&bar.lang]) {
                assert!(!period.intersects(*r), "{at}: {period:?} {r:?}");
            }
            // 1 段目なら見方の札の右、2 段目なら名の下（見方の札の下の端より下）。
            let top = bar.tabs[0].min.y - 18.0;
            if period.center().y < top + 40.0 {
                assert!(period.min.x > bar.tabs[1].max.x, "{at}");
            } else {
                assert!(period.min.x < bar.tabs[0].min.x, "{at}");
                assert!(period.min.y >= bar.tabs[0].max.y - 1.0, "{at}");
            }
        }
    }
    // 1000 点の帯の画面は、2 段目の左。1600 点は 1 段目（替わらない）。
    let place = |width| {
        let harness = harness(loaded_all(""), width, 960.0);
        let label = "2 repo ・ 12-17 10:00〜16:00（UTC+9）";
        let period = harness.query_by_label(label).unwrap().rect();
        (period, harness.state().layout().bar)
    };
    let (narrow, bar) = place(1000.0);
    assert!(narrow.max.x < bar.spans[0].min.x && narrow.min.y > bar.chips[0].center().y);
    let (wide, bar) = place(1600.0);
    assert!(wide.min.x > bar.tabs[1].max.x && wide.center().y < bar.chips[0].max.y);
}

#[test]
fn 狭い画面で_2_段目に入らない長い期間の字は_終わりを切って幅の札に重ねない() {
    // 行の上限で切った印の付いた期間の字（日本語と英語）は、1000 点の 2 段目の左に入らない。
    let rows = rows();
    let repos = vec![ALPHA.to_owned(), BETA.to_owned()];
    let (appearing, lines) = (HashMap::new(), HashMap::new());
    let window = Window {
        from: NOW - 6 * 3600,
        to: NOW,
    };
    for lang in [Lang::Ja, Lang::En] {
        let input = Input {
            truncated: true,
            lang,
            ..timeline_input(&rows, &repos, window, &appearing, &lines)
        };
        let placed = layout(&input, Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 640.0)));
        // 印は残し、期間の終わりを「…」で切る。
        let mark = match lang {
            Lang::Ja => " ・ 行の上限で切った（終わりの側が欠けている）",
            Lang::En => " · cut at the row limit (the latest part is missing)",
        };
        let period = placed
            .texts
            .iter()
            .find(|t| t.text.starts_with("2 r") && t.text.ends_with(mark))
            .expect("期間の字");
        assert!(
            period.text.ends_with(&format!("…{mark}")),
            "{}",
            period.text
        );
        let right = period.pos.x + estimate_width(&period.text, period.size);
        assert!(right < placed.bar.spans[0].min.x, "{}", period.text);
        assert!(period.pos.x < placed.bar.tabs[0].min.x);
    }
}

#[test]
fn 推移の画面で行の上限で切った答えの期間の字も_どの幅でも上の段の札に重ならず_印を残す() {
    // 記録の初めと、行の上限で切った印の両方が付く答え（いちばん長い形）。字の所は見積もりの幅で見る。
    let mut answer = trends_answer_for(Window {
        from: NOW - 30 * 86_400,
        to: NOW,
    });
    answer.truncated = true;
    for (lang, mark) in [
        (Lang::Ja, "行の上限で切った"),
        (Lang::En, "cut at the row limit"),
    ] {
        for width in [
            1000.0, 1100.0, 1300.0, 1450.0, 1500.0, 1600.0, 1700.0, 1920.0,
        ] {
            let input = trends_screen::Input {
                answer: Some(&answer),
                days: 30,
                since: Some(NOW - 9 * 86_400),
                offset: i64::from(JST) * 60,
                chips: Chips::default(),
                lang,
                expanded: false,
                first_row: 0,
                failure: None,
            };
            let placed =
                trends_screen::place(&input, Rect::from_min_size(Pos2::ZERO, vec2(width, 960.0)));
            let period = placed
                .texts
                .iter()
                .find(|t| t.text.starts_with("2 r") || t.text.starts_with('…'))
                .expect("期間の字");
            let at = format!("{lang:?} {width}: {}", period.text);
            assert!(period.text.contains(mark), "{at}");
            let rect = Rect::from_min_size(
                period.pos - vec2(0.0, period.size * 0.6),
                vec2(estimate_width(&period.text, period.size), period.size * 1.2),
            );
            let bar = placed.bar;
            let others = bar.tabs.iter().chain(&bar.chips).chain(&bar.spans);
            for r in others.chain([&bar.lang]) {
                assert!(!rect.intersects(*r), "{at}: {rect:?} {r:?}");
            }
        }
    }
}

#[test]
fn 窓を掴んで動かした後に幅の札を押すと_今に付いて動く窓に戻り_url_から_from_to_を外す() {
    let mut harness = harness(loaded(""), 1600.0, 960.0);
    let lanes = harness.state().layout().lanes;
    let start = lanes.center();
    harness.event(egui::Event::PointerMoved(start));
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    for dx in [20.0, 60.0, 120.0] {
        harness.event(egui::Event::PointerMoved(start + vec2(dx, 0.0)));
        harness.run();
    }
    harness.event(egui::Event::PointerButton {
        pos: start + vec2(120.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    // 動かしたので、今に付いて動くのをやめ、`#` に窓を書く。
    assert_ne!(harness.state().window().to, NOW);
    assert!(harness.state().hash().contains("&from="));
    let bar = harness.state().layout().bar;
    click(&mut harness, bar.spans[1].center());
    assert_eq!(
        harness.state().window(),
        Window {
            from: NOW - 6 * 3600,
            to: NOW
        }
    );
    assert_eq!(harness.state().hash(), "#view=timeline");
}

#[test]
fn 狭い画面では_数の板を低くし_名の列を狭める() {
    let wide = harness(loaded(""), 1600.0, 960.0);
    let narrow = harness(loaded(""), 1280.0, 800.0);
    let name_x = |h: &Harness<'_, App>| h.query_by_label("alpha").unwrap().rect().min.x;
    assert_eq!(name_x(&wide), name_x(&narrow));
    let lanes = |h: &Harness<'_, App>| h.state().layout().lanes.min.x;
    assert_eq!(lanes(&wide) - lanes(&narrow), 30.0);
    let card = |h: &Harness<'_, App>| h.state().layout().long_card.height();
    assert_eq!((card(&wide), card(&narrow)), (74.0, 64.0));
}

#[test]
fn 新しい_run_は_出てくる間だけ動き_動きを減らす設定では_すぐに出す() {
    for reduced in [false, true] {
        let mut app = loaded("");
        app.set_reduced_motion(reduced);
        // 15 秒後に読み直すと、新しい run が 1 本増えている。
        app.set_now((NOW + 15) as f64 * 1000.0);
        let request = app.requests().remove(0);
        let mut more = rows();
        more.push(row(900, ALPHA, 10, 1, Some(3), Some("success")));
        app.answered(
            &request,
            200,
            &answer(
                Window {
                    from: NOW - 6 * 3600,
                    to: NOW,
                },
                more,
            ),
        );
        assert_eq!(app.appearing(), if reduced { 0 } else { 1 });
        app.set_now((NOW + 15) as f64 * 1000.0 + 500.0);
        assert!(!app.animating());
    }
}

#[test]
fn 窓を動かした後の答えでは_新しい_run_を動かさない() {
    let mut harness = harness(loaded(""), 1600.0, 960.0);
    // 長い待ちの板を押して、窓を 2 時間前の所へ動かす（今に付いて動くのをやめる）。
    let card = harness.state().layout().long_card.center();
    click(&mut harness, card);
    let app = harness.state_mut();
    app.set_now((NOW + 15) as f64 * 1000.0);
    let request = app
        .requests()
        .into_iter()
        .find(|r| matches!(r, Request::Timelines { .. }))
        .unwrap();
    let mut more = rows();
    more.push(row(900, ALPHA, 10, 1, Some(3), Some("success")));
    let window = app.window();
    app.answered(&request, 200, &answer(window, more));
    assert_eq!(app.appearing(), 0);
}

#[test]
fn 読み直せなければ_前の答えを出したまま_最後に読めた時刻を出す() {
    let mut app = loaded("");
    assert_eq!(app.status().state, "ready");
    app.set_now((NOW + 15) as f64 * 1000.0);
    let request = app.requests().remove(0);
    app.answered(
        &request,
        502,
        r#"{"message":"actions-stopwatch が誤りを返しました"}"#.as_bytes(),
    );
    assert_eq!(app.status().state, "stale");
    let harness = harness(app, 1600.0, 960.0);
    // 最後に読めたのは、起こした時（日本の時刻で 16:00）。帯は前の答えのまま。
    assert!(
        harness
            .query_by_label("読めていない（最後に読めたのは 16:00）")
            .is_some()
    );
    assert!(harness.query_by_label("alpha").is_some());
    assert!(harness.state().layout().drawn > 0);
}

#[test]
fn repo_の一覧は_読めなければ_15_秒後に_読めたら_5_分ごとに読み直す() {
    let mut app = App::starting("", NOW as f64 * 1000.0, JST);
    let repos = |app: &mut App| {
        app.requests()
            .into_iter()
            .filter(|r| *r == Request::Repos)
            .count()
    };
    assert_eq!(repos(&mut app), 1);
    // 読み終えるまでは、2 度出さない。
    assert_eq!(repos(&mut app), 0);
    app.answered(&Request::Repos, 0, b"");
    app.set_now((NOW + 14) as f64 * 1000.0);
    assert_eq!(repos(&mut app), 0);
    app.set_now((NOW + 15) as f64 * 1000.0);
    assert_eq!(repos(&mut app), 1);
    app.answered(
        &Request::Repos,
        200,
        br#"{"repos":[],"collector":{"state":"running","ok":true,"since":null,"reason":null,"heartbeatAt":null,"resumesAt":null}}"#,
    );
    app.set_now((NOW + 15 + 299) as f64 * 1000.0);
    assert_eq!(repos(&mut app), 0);
    app.set_now((NOW + 15 + 300) as f64 * 1000.0);
    assert_eq!(repos(&mut app), 1);
}

// ---- run の板 ----

/// job 1 つ: `queued`（今からの秒）に待ち始め、`wait` 秒待ち、`run` 秒動いた。step は `steps`（名と秒）を続けて動かす。
fn job(
    id: i64,
    name: &str,
    queued: i64,
    wait: i64,
    run: i64,
    conclusion: &str,
    steps: &[(&str, i64)],
) -> JobRow {
    let q = NOW + queued;
    let mut t = q + wait;
    let steps = steps
        .iter()
        .enumerate()
        .map(|(k, (name, seconds))| {
            let start = t;
            t += seconds;
            StepRow {
                number: k as u32 + 1,
                name: (*name).to_owned(),
                status: "completed".to_owned(),
                conclusion: Some("success".to_owned()),
                started_at: Some(at(start)),
                finished_at: Some(at(t)),
            }
        })
        .collect();
    JobRow {
        id,
        name: name.to_owned(),
        status: "completed".to_owned(),
        conclusion: Some(conclusion.to_owned()),
        carried_over: false,
        runner: Some("runner-1".to_owned()),
        queued_at: Some(at(q)),
        started_at: Some(at(q + wait)),
        finished_at: Some(at(q + wait + run)),
        wait_seconds: Some(wait),
        steps,
    }
}

/// 10 個の step（長い順の上から 8 つと、「すべて」を見る）。
const STEPS: [(&str, i64); 10] = [
    ("Set up job", 2),
    ("Run actions/checkout", 3),
    ("Install toolchain", 40),
    ("Restore cache", 9),
    ("Run cargo build", 120),
    ("Run cargo test", 200),
    ("Upload report", 4),
    ("Save cache", 6),
    ("Post Run actions/checkout", 1),
    ("Complete job", 1),
];

/// run 201 の答え: 1 度目は test (ubuntu) が落ち、2 度目は build と lint を引き継いで、test (ubuntu) を流し直して通った。
fn run_answer() -> RunAnswer {
    let first = row(201, ALPHA, -2 * 3600 + 30, 158, Some(60), Some("failure"));
    let mut second = row(201, ALPHA, -3000, 20, Some(400), Some("success"));
    second.attempt = 2;
    second.url = format!("{}/attempts/2", second.url);
    let build = job(11, "build", -2 * 3600 + 30, 158, 50, "success", &STEPS[..3]);
    let lint = job(12, "lint", -2 * 3600 + 30, 160, 20, "success", &[]);
    let mut carried = vec![build.clone(), lint.clone()];
    for j in &mut carried {
        j.carried_over = true;
    }
    RunAnswer {
        id: 201,
        attempts: vec![
            AttemptDetail {
                run: first,
                jobs: vec![
                    lint,
                    build,
                    job(
                        13,
                        "test (ubuntu)",
                        -2 * 3600 + 30,
                        158,
                        60,
                        "failure",
                        &STEPS[..4],
                    ),
                ],
            },
            AttemptDetail {
                run: second,
                jobs: [
                    carried,
                    vec![
                        job(14, "test (ubuntu)", -3000, 20, 395, "success", &STEPS),
                        job(15, "docs", -3000, 25, 90, "success", &STEPS[..2]),
                    ],
                ]
                .concat(),
            },
        ],
    }
}

/// `#…&run=201` で起こし、窓と run に答えた画面。
fn opened(width: f32, height: f32) -> Harness<'static, App> {
    let mut app = App::starting("#view=timeline&run=201", NOW as f64 * 1000.0, JST);
    for request in app.requests() {
        match &request {
            Request::Timelines { window, .. } => {
                app.answered(&request, 200, &answer(*window, rows()))
            }
            Request::Run { id } => {
                assert_eq!(request.path(), format!("/api/runs/{id}"));
                app.answered(&request, 200, &serde_json::to_vec(&run_answer()).unwrap());
            }
            _ => {}
        }
    }
    harness(app, width, height)
}

fn label_count(harness: &Harness<'_, App>, label: &str) -> usize {
    harness.query_all_by_label(label).count()
}

#[test]
fn run_の板は_読む間は字を出し_答えで頭と_job_と_step_と_github_の札を出す() {
    let mut app = App::starting("#view=timeline&run=201", NOW as f64 * 1000.0, JST);
    let requests = app.requests();
    assert!(requests.contains(&Request::Run { id: 201 }));
    for request in &requests {
        if let Request::Timelines { window, .. } = request {
            app.answered(request, 200, &answer(*window, rows()));
        }
    }
    // 読み終えるまで、2 度は読まない。
    assert!(!app.requests().contains(&Request::Run { id: 201 }));
    assert_eq!(app.status().panel, "loading");
    let mut harness = harness(app, 1600.0, 960.0);
    assert!(harness.query_by_label("読んでいます…").is_some());
    harness.state_mut().answered(
        &Request::Run { id: 201 },
        200,
        &serde_json::to_vec(&run_answer()).unwrap(),
    );
    harness.run();
    for label in [
        "example/alpha ・ build.yml #201",
        "Add feature 201",
        "main ・ push ・ 12-17 15:10",
        "成功 ・ 待ち 20秒 ・ 長さ 7分00秒",
        "1 度目",
        "2 度目",
        "job（4）",
        "build",
        "lint",
        "test (ubuntu)",
        "docs",
        "GitHub で開く ↗",
        "github.com/example/alpha/actions/runs/201/attempts/2",
        // 既定は、いちばん長く動いた job の step を、長い順に。
        "test (ubuntu) の step（長い順）",
        "Run cargo test",
        "3分20秒",
        "すべて",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // 引き継いだ job は、帯の代わりに「前の試みから」。
    assert_eq!(label_count(&harness, "前の試みから"), 2);
    // step は 10 個のうち、長い順の 8 つ（1 秒の 2 つは出さない）。
    assert_eq!(label_count(&harness, "Complete job"), 0);
    assert_eq!(label_count(&harness, "Set up job"), 1);
    let status = harness.state().status();
    assert_eq!(status.panel, "ready");
    assert_eq!(status.panel_jobs, 4);
    assert_eq!(
        status.panel_url,
        "https://github.com/example/alpha/actions/runs/201/attempts/2"
    );
    // 止まっている（描き直し続けない）。
    assert!(!harness.state().animating());
}

#[test]
fn 広い画面では帯の画面を狭め_狭い画面では重ねて後ろを暗くする() {
    let wide = opened(1600.0, 960.0);
    let panel = wide.state().panel().unwrap();
    assert!(!panel.overlay);
    assert!(wide.state().layout().panel.max.x < panel.rect.min.x);
    assert!((panel.rect.width() / 1600.0 - 0.3).abs() < 0.01);
    // 板は、帯の画面の 16 枚と、run の板・GitHub の札・試みの札 2 つ。
    assert_eq!(wide.state().scene().panels.len(), 16 + 4);

    let closed = harness(loaded(""), 1280.0, 800.0);
    let narrow = opened(1280.0, 800.0);
    let panel = narrow.state().panel().unwrap();
    assert!(panel.overlay);
    // 帯の画面の幅はそのまま。板の右の形は捨て、ほかを暗くする（光の強さ 0 の面 3 つ）。
    assert_eq!(narrow.state().layout().lanes, closed.state().layout().lanes);
    let dims = narrow
        .state()
        .scene()
        .instances
        .iter()
        .filter(|i| i.kind == Kind::Bar as u8 as f32 && i.emit == 0.0)
        .count();
    assert_eq!(dims, 3);
    let edge = panel.rect.min.x;
    let under = narrow.state().scene().instances.len() - panel.scene.instances.len();
    assert!(
        narrow.state().scene().instances[..under]
            .iter()
            .filter(|i| i.kind != Kind::Line as u8 as f32)
            .all(|i| i.rect[0] + i.rect[2] <= edge + 0.01 || i.emit == 0.0)
    );
}

#[test]
fn 選んだ_run_の帯には輪() {
    let harness = opened(1600.0, 960.0);
    assert!(
        harness
            .state()
            .scene()
            .instances
            .iter()
            .any(|i| i.kind == Kind::Ring as u8 as f32 && i.alpha == 0.9 && i.rect[3] < 20.0)
    );
}

#[test]
fn 試みと_job_と_すべてを押して替え_github_の札で行き先を出す() {
    let mut harness = opened(1600.0, 960.0);
    let target = |h: &Harness<'_, App>, t: Target| {
        h.state()
            .panel()
            .unwrap()
            .hits
            .iter()
            .find(|hit| hit.target == t)
            .unwrap()
            .rect
            .center()
    };
    // 「すべて」: step をみな、run の順に。
    let pos = target(&harness, Target::Steps);
    click(&mut harness, pos);
    assert!(
        harness
            .query_by_label("test (ubuntu) の step（run の順）")
            .is_some()
    );
    assert_eq!(label_count(&harness, "Complete job"), 1);
    assert!(harness.query_by_label("長い順").is_some());
    // job を押すと、その job の step。
    let pos = target(&harness, Target::Job(15));
    click(&mut harness, pos);
    assert!(harness.query_by_label("docs の step（run の順）").is_some());
    // GitHub の札: 行き先を出す（ブラウザが新しい tab で開く）。
    let pos = target(&harness, Target::GitHub);
    click(&mut harness, pos);
    assert_eq!(
        harness.state_mut().take_open().as_deref(),
        Some("https://github.com/example/alpha/actions/runs/201/attempts/2")
    );
    assert_eq!(harness.state_mut().take_open(), None);
    // 1 度目の試み: 落ちた結果には「×」、落ちた job の帯にも「×」。job は、いちばん長い物に戻る。
    let pos = target(&harness, Target::Attempt(1));
    click(&mut harness, pos);
    for label in [
        "× 失敗 ・ 待ち 2分38秒 ・ 長さ 3分38秒",
        "job（3）",
        "github.com/example/alpha/actions/runs/201",
        "test (ubuntu) の step（run の順）",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    assert_eq!(label_count(&harness, "前の試みから"), 0);
    assert_eq!(harness.state().status().panel_jobs, 3);
}

#[test]
fn 閉じる_と_esc_で板を閉じ_url_の_hash_から_run_を外す() {
    let mut harness = opened(1600.0, 960.0);
    let close = harness
        .state()
        .panel()
        .unwrap()
        .hits
        .iter()
        .find(|h| h.target == Target::Close)
        .unwrap()
        .rect
        .center();
    assert_eq!(harness.state().hash(), "#view=timeline&run=201");
    click(&mut harness, close);
    assert!(harness.state().panel().is_none());
    assert_eq!(harness.state().hash(), "#view=timeline");
    assert_eq!(harness.state().status().panel, "");
    // 帯の画面は、元の幅に戻る。
    assert_eq!(harness.state().scene().panels.len(), 16);

    let mut harness = opened(1280.0, 800.0);
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert!(harness.state().panel().is_none());
    assert_eq!(harness.state().selected(), None);
    assert_eq!(harness.state().hash(), "#view=timeline");
}

#[test]
fn 読んだ_run_は控え_読めなかった_run_は開き直すと読み直す() {
    let mut first = opened(1600.0, 960.0);
    first.key_press(egui::Key::Escape);
    first.run();
    // 押して選び直しても、終わった run は読み直さない。
    let app = first.state_mut();
    app.set_now((NOW + 1) as f64 * 1000.0);
    assert!(!app.requests().contains(&Request::Run { id: 201 }));
    // 開いていて 15 秒たっても、帯の行と食い違わない終わった run は読み直さない。
    let first = &mut first;
    let pos = first
        .state()
        .layout()
        .hits
        .iter()
        .find(|h| rows()[h.row].id == 201)
        .unwrap()
        .rect
        .center();
    click(first, pos);
    let app = first.state_mut();
    assert_eq!(app.selected(), Some(201));
    app.set_now((NOW + 20) as f64 * 1000.0);
    assert!(!app.requests().contains(&Request::Run { id: 201 }));

    let mut app = App::starting("#run=202", NOW as f64 * 1000.0, JST);
    let requests = app.requests();
    assert!(requests.contains(&Request::Run { id: 202 }));
    for request in &requests {
        if let Request::Timelines { window, .. } = request {
            app.answered(request, 200, &answer(*window, rows()));
        }
    }
    app.answered(
        &Request::Run { id: 202 },
        404,
        r#"{"message":"その run は actions-stopwatch にありません"}"#.as_bytes(),
    );
    assert_eq!(app.status().panel, "error");
    // 開いている間は、15 秒後に読み直す。
    app.set_now((NOW + 14) as f64 * 1000.0);
    assert!(!app.requests().contains(&Request::Run { id: 202 }));
    app.set_now((NOW + 15) as f64 * 1000.0);
    assert!(app.requests().contains(&Request::Run { id: 202 }));
    app.answered(
        &Request::Run { id: 202 },
        404,
        r#"{"message":"その run は actions-stopwatch にありません"}"#.as_bytes(),
    );
    let mut harness = harness(app, 1600.0, 960.0);
    assert!(
        harness
            .query_by_label("読めません: その run は actions-stopwatch にありません")
            .is_some()
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    // 閉じて、もう一度開くと、読み直す。
    let (probe, _) = harness.state().layout().probe.unwrap();
    click(&mut harness, probe);
    let selected = harness.state().selected().unwrap();
    let app = harness.state_mut();
    assert!(app.requests().contains(&Request::Run { id: selected }));
}

#[test]
fn run_を押すと_ほかに手を動かさなくても_描いた後に_run_を読みに行く() {
    // ブラウザの入口（web.rs）と同じく、描いた後に求めた物（App::show）を集める。
    let mut harness = Harness::builder()
        .with_size(vec2(1600.0, 960.0))
        .allow_missing_glyphs()
        .build_ui_state(
            |ui, state: &mut (App, Vec<Request>)| {
                let more = state.0.show(ui);
                state.1.extend(more);
            },
            (loaded(""), Vec::new()),
        );
    harness.run();
    harness.state_mut().1.clear();
    let (probe, id) = harness.state().0.layout().probe.unwrap();
    harness.event(egui::Event::PointerMoved(probe));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: probe,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    harness.step();
    assert_eq!(harness.state().0.selected(), Some(id));
    assert!(harness.state().1.contains(&Request::Run { id }));
    let mut answer = run_answer();
    answer.id = id;
    harness.state_mut().0.answered(
        &Request::Run { id },
        200,
        &serde_json::to_vec(&answer).unwrap(),
    );
    harness.run();
    assert_eq!(harness.state().0.status().panel_jobs, 4);
}

#[test]
fn 重ねた板の上では_ホイールと掴みと重ねた中身を下の帯の画面に渡さない() {
    let mut harness = opened(1280.0, 800.0);
    let window = harness.state().window();
    let panel = harness.state().panel().unwrap().rect;
    let inside = panel.center();
    harness.event(egui::Event::PointerMoved(inside));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(30.0, -120.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert_eq!(harness.state().window(), window);
    // 板の上で掴んで動かしても、窓は動かない。
    harness.event(egui::Event::PointerButton {
        pos: inside,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    for dx in [20.0, 60.0, 120.0] {
        harness.event(egui::Event::PointerMoved(inside + vec2(-dx, 0.0)));
        harness.run();
    }
    harness.event(egui::Event::PointerButton {
        pos: inside + vec2(-120.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    assert_eq!(harness.state().window(), window);
    assert_eq!(harness.state().selected(), Some(201));
    // 板の下に隠れた run に重ねても、その中身（題）を出さない。
    let rows = rows();
    let hidden = harness
        .state()
        .layout()
        .hits
        .iter()
        .find(|h| {
            panel.contains(h.rect.center())
                && harness.state().layout().hit(h.rect.center()) == Some(h.row)
        })
        .map(|h| (h.rect.center(), rows[h.row].title.clone().unwrap()))
        .unwrap();
    harness.event(egui::Event::PointerMoved(hidden.0));
    for _ in 0..5 {
        harness.step();
    }
    harness.run();
    assert!(harness.query_by_label(&hidden.1).is_none(), "{}", hidden.1);
}

// ---- 移り ----

/// 移りの答えの workflow: alpha に 8 つ、beta に 4 つ（12 枚。上から 9 枚の外に 3 枚）。数の多い順は、名の並びと逆。
const WORKFLOWS: [(&str, &str); 12] = [
    (ALPHA, "build.yml"),
    (ALPHA, "lint.yml"),
    (ALPHA, "test.yml"),
    (ALPHA, "docs.yml"),
    (ALPHA, "e2e.yml"),
    (ALPHA, "image.yml"),
    (ALPHA, "deps.yml"),
    (ALPHA, "audit.yml"),
    (BETA, "build.yml"),
    (BETA, "lint.yml"),
    (BETA, "test.yml"),
    (BETA, "release.yml"),
];

/// 移りの行（日本の時刻の 12-09〜12-17 の 9 日）。workflow ごとに、日に `6 + (12 − 番号)` 本（12-12 は 3 本、12-17（今日）は
/// 2 本。中抜きの点）。run の秒は 60 + 日 × 10 + 番号、12-14 に 1 本落ちる。今に終わる 8 日（帯の画面の行の線）は 9 日をみな、
/// 既定の 7 日（移りの画面）は 12-10〜12-17 の 8 日を数える。
fn trend_rows() -> Vec<RunRow> {
    let mut rows = Vec::new();
    let mut id = 10_000;
    // 日本の時刻の 12-09 17:00（期間の初めの 1 時間後）から 1 日ずつ。12-17 だけは 13:00（今の 3 時間前）。
    let start = |d: i64| {
        if d < 8 {
            NOW - 8 * 86_400 + 3600 + d * 86_400
        } else {
            NOW - 3 * 3600
        }
    };
    for (w, (repo, workflow)) in WORKFLOWS.iter().enumerate() {
        for d in 0..9i64 {
            let count = match d {
                3 => 3,
                8 => 2,
                _ => 6 + (WORKFLOWS.len() - w) as i64,
            };
            for k in 0..count {
                id += 1;
                let run = 60 + d * 10 + w as i64;
                let conclusion = if d == 5 && k == 0 {
                    "failure"
                } else {
                    "success"
                };
                let mut r = row(
                    id,
                    repo,
                    start(d) + k * 60 - NOW,
                    5 + d,
                    Some(run - 5 - d),
                    Some(conclusion),
                );
                r.workflow = format!(".github/workflows/{workflow}");
                rows.push(r);
            }
        }
    }
    rows
}

/// 移りの画面の既定（今に終わる 7 日）の答え。
fn trends_answer() -> TrendsAnswer {
    trends_answer_for(Window {
        from: NOW - 7 * 86_400,
        to: NOW,
    })
}

/// 期間 `window` の移りの答え（[`trend_rows`] を数える）。
fn trends_answer_for(window: Window) -> TrendsAnswer {
    let (from, to) = (window.from, window.to);
    let (days, summaries) =
        stopwatch_view_core::trends::trends(&trend_rows(), at(from), at(to), JST);
    TrendsAnswer {
        from: at(from),
        to: at(to),
        offset_minutes: JST,
        days,
        summaries,
        truncated: false,
    }
}

/// 起こして、初めに求めた窓と移りに答えた画面。
fn loaded_all(hash: &str) -> App {
    let mut app = App::starting(hash, NOW as f64 * 1000.0, JST);
    for request in app.requests() {
        match &request {
            Request::Timelines { window, .. } => {
                app.answered(&request, 200, &answer(*window, rows()))
            }
            Request::Trends { window, .. } => app.answered(
                &request,
                200,
                &serde_json::to_vec(&trends_answer_for(*window)).unwrap(),
            ),
            _ => {}
        }
    }
    app
}

/// 求めた移り（見方や日数を替えた後の物）に答え、描き直す。答えた移りの期間を返す。
fn answer_trends(harness: &mut Harness<'_, App>) -> Vec<Window> {
    let app = harness.state_mut();
    let mut windows = Vec::new();
    for request in app.requests() {
        if let Request::Trends { window, .. } = &request {
            windows.push(*window);
            app.answered(
                &request,
                200,
                &serde_json::to_vec(&trends_answer_for(*window)).unwrap(),
            );
        }
    }
    harness.run();
    windows
}

fn trends_layout<'a>(harness: &'a Harness<'_, App>) -> &'a trends_screen::Placed {
    harness.state().trends_layout().expect("移りの画面を描いた")
}

#[test]
fn 移りの答えは_開いた時に読み_5_分ごとに読み直し_読めなければ_15_秒後() {
    let mut app = App::starting("#view=trends", NOW as f64 * 1000.0, JST);
    let requests = app.requests();
    // 移りの画面では、窓・8 日の帯は読まない。移りは既定の 7 日。
    assert_eq!(
        requests,
        vec![
            Request::Repos,
            Request::Trends {
                window: Window {
                    from: NOW - 7 * 86_400,
                    to: NOW
                },
                offset_minutes: JST
            }
        ]
    );
    assert_eq!(
        requests[1].path(),
        "/api/trends?from=2026-12-10T07:00:00Z&to=2026-12-17T07:00:00Z&offset=540"
    );
    assert_eq!(app.status().state, "loading");
    app.answered(&requests[1], 0, b"");
    assert_eq!(app.status().state, "error");
    app.set_now((NOW + 14) as f64 * 1000.0);
    assert!(
        !app.requests()
            .iter()
            .any(|r| matches!(r, Request::Trends { .. }))
    );
    app.set_now((NOW + 15) as f64 * 1000.0);
    let again = app.requests();
    assert!(matches!(again[..], [Request::Trends { .. }]));
    app.answered(
        &again[0],
        200,
        &serde_json::to_vec(&trends_answer()).unwrap(),
    );
    assert_eq!(app.status().state, "ready");
    app.set_now((NOW + 15 + 299) as f64 * 1000.0);
    assert!(app.requests().is_empty());
    app.set_now((NOW + 15 + 300) as f64 * 1000.0);
    assert!(matches!(app.requests()[..], [Request::Trends { .. }]));
}

#[test]
fn 移りの札を押すと移りの画面になり_数の多い順に上から_9_枚の札を出す() {
    let mut harness = harness(loaded_all(""), 1600.0, 960.0);
    assert_eq!(harness.state().status().view, "timeline");
    let tab: Vec<f32> = harness
        .state()
        .status()
        .tab_probe
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    click(&mut harness, pos2(tab[0], tab[1]));
    assert_eq!(harness.state().view(), View::Trends);
    assert_eq!(harness.state().hash(), "#view=trends");
    // 帯の画面の行の線の 8 日の答えは出さず、7 日を読む。
    assert_eq!(harness.state().status().state, "loading");
    assert_eq!(
        answer_trends(&mut harness),
        vec![Window {
            from: NOW - 7 * 86_400,
            to: NOW
        }]
    );
    let status = harness.state().status();
    assert_eq!(
        (status.view, status.cards, status.state),
        ("trends", 12, "ready")
    );
    let placed = trends_layout(&harness);
    assert_eq!(
        (placed.listed, placed.drawn, placed.rows),
        (TOP_CARDS, 9, 3)
    );
    for label in [
        "2 repo ・ 7 日（12-10〜12-17・UTC+9）",
        // いちばん多いのは alpha の build.yml（日に 18 本）。終わりの日（12-17）の中ほどは 60 + 80 = 2分20秒。
        "2分20秒",
        "runner 待ち 13秒（中央値）",
        "ほか 3 個 ▾",
        "12-10",
        "12-17",
    ] {
        assert!(
            harness.query_all_by_label(label).next().is_some(),
            "{label}"
        );
    }
    // 変わり: 12-17 は 2 本なので、どの札も比べない。
    assert_eq!(harness.query_all_by_label("—").count(), 9);
    // build.yml は alpha と beta の 2 枚。上から 9 枚に入らない（数の少ない）beta の lint・test・release は無い。
    assert_eq!(harness.query_all_by_label("build.yml").count(), 2);
    assert!(harness.query_by_label("release.yml").is_none());
    // 板は、見方の札 2・日数の札 4・絞りの札 3・言葉の札・札 9・「ほか」の札 1。
    assert_eq!(harness.state().scene().panels.len(), 20);
}

#[test]
fn 札の図の決まり() {
    let answer = trends_answer();
    let input = trends_screen::Input {
        answer: Some(&answer),
        days: 7,
        since: None,
        offset: i64::from(JST) * 60,
        chips: Chips {
            repo: Some(ALPHA),
            ..Chips::default()
        },
        lang: Lang::Ja,
        expanded: false,
        first_row: 0,
        failure: None,
    };
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
    let placed = trends_screen::place(&input, screen);
    // alpha の 8 つ（上から 9 枚に入る）。3 列 × 3 段のうち、8 枚。
    assert_eq!((placed.cards, placed.drawn), (8, 8));
    assert!(placed.more.is_none());
    let of = |kind: Kind| {
        placed
            .scene
            .instances
            .iter()
            .filter(|i| i.kind == kind as u8 as f32)
            .count()
    };
    // 札ごとに、8 日の点: 試みが 5 つより少ない日（12-12 と 12-17）は中抜きの点、ほかは点。
    assert_eq!(of(Kind::Ring), 8 * 2);
    assert_eq!(of(Kind::Dot), 8 * 6);
    assert_eq!(placed.points.len(), 8 * 8);
    // 遅い 1 割までの面は、札ごとに 1 つ（8 日の上と下で 16 の点）。
    assert_eq!(placed.scene.areas.len(), 8);
    assert!(placed.scene.areas.iter().all(|a| a.points.len() == 16));
    // 落ちた日（12-14）の「×」は札ごとに 1 つ。
    assert_eq!(placed.texts.iter().filter(|t| t.text == "×").count(), 8);
    // 図の右の「runner 待ち」の札は札ごとに 1 つ。札の y は終わりの日の待ちの点線の端で、縦は run の秒と同じ目盛り: 初めと
    // 終わりの日の点（run の秒の中央値）から引いた目盛り（y = 下の端 − 秒 × 1 秒の高さ）に、終わりの日の待ちの中央値を当てた y。
    // 待ちだけの目盛りで描けば、ここから大きく外れる（作り物の待ち 13 秒は、待ちだけなら上の端 20 秒の 0.65 の高さ）。
    let labels: Vec<_> = placed
        .texts
        .iter()
        .filter(|t| t.text == "runner 待ち")
        .collect();
    assert_eq!(labels.len(), 8);
    for (card, label) in labels.iter().enumerate() {
        let (first, last) = (placed.points[card * 8], placed.points[card * 8 + 7]);
        let seconds = |p: &trends_screen::Point| answer.days[p.day].median_duration_seconds as f32;
        let (y1, y2) = (first.rect.center().y, last.rect.center().y);
        let per_second = (y1 - y2) / (seconds(&last) - seconds(&first));
        let bottom = y1 + per_second * seconds(&first);
        let wait = answer.days[last.day]
            .median_wait_seconds
            .expect("待ちの分かる日") as f32;
        let want = bottom - per_second * wait;
        assert!(
            (label.pos.y - want).abs() < 0.5,
            "{card}: {:?} want y {want}",
            label.pos
        );
        // run の秒は待ちを含むので、札は終わりの日の run の秒の点より下（y が大きい）。
        assert!(label.pos.y > y2, "{card}");
    }
    // 点の当たりは、その日の答え。
    let p = placed.points[0];
    assert_eq!(placed.point(p.rect.center()), Some(p.day));
    // 中ほどは右へ上がる（日ごとに 10 秒ずつ長い）: 点の y は、後の日ほど小さい。
    let ys: Vec<f32> = placed.points[..8]
        .iter()
        .map(|p| p.rect.center().y)
        .collect();
    assert!(ys.windows(2).all(|w| w[1] < w[0]), "{ys:?}");
}

#[test]
fn 変わりの字は向きの印と初めの日を出す() {
    let mut answer = trends_answer();
    answer.summaries[0].duration_change_percent = Some(12.3);
    answer.summaries[1].duration_change_percent = Some(-8.0);
    let input = trends_screen::Input {
        answer: Some(&answer),
        days: 7,
        since: None,
        offset: i64::from(JST) * 60,
        chips: Chips::default(),
        lang: Lang::Ja,
        expanded: true,
        first_row: 0,
        failure: None,
    };
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
    let placed = trends_screen::place(&input, screen);
    let has = |label: &str| placed.texts.iter().any(|t| t.text == label);
    assert!(has("▲ +12.3 %（12-10 比）"));
    assert!(has("▼ −8.0 %（12-10 比）"));
}

#[test]
fn 期間の字の_repo_の数は_離れて並ぶ札の_repo_を_1_つに数える() {
    let mut answer = trends_answer();
    // beta の build.yml をいちばん多くする（beta・alpha…・beta の順に並ぶ）。
    for d in answer
        .days
        .iter_mut()
        .filter(|d| d.repo == BETA && d.workflow.ends_with("build.yml"))
    {
        d.count = 1000;
    }
    let input = trends_screen::Input {
        answer: Some(&answer),
        days: 7,
        since: None,
        offset: i64::from(JST) * 60,
        chips: Chips::default(),
        lang: Lang::Ja,
        expanded: false,
        first_row: 0,
        failure: None,
    };
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
    let placed = trends_screen::place(&input, screen);
    assert!(
        placed
            .texts
            .iter()
            .any(|t| t.text == "2 repo ・ 7 日（12-10〜12-17・UTC+9）")
    );
}

#[test]
fn ほか_n_個で札をみな出し_ホイールで段を送る() {
    let mut harness = harness(loaded_all("#view=trends"), 1600.0, 960.0);
    let more = trends_layout(&harness).more.unwrap();
    click(&mut harness, more.center());
    let placed = trends_layout(&harness);
    assert_eq!((placed.listed, placed.rows, placed.drawn), (12, 4, 9));
    assert!(harness.query_by_label("上から 9 個に戻す ▴").is_some());
    assert!(
        harness
            .query_by_label("1〜9 個目 / 12 個（ホイールで送る）")
            .is_some()
    );
    // 下へ送ると 1 段（送りすぎても、終わりの段まで）。
    let grid = trends_layout(&harness).grid;
    harness.event(egui::Event::PointerMoved(grid.center()));
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -400.0),
        modifiers: egui::Modifiers::NONE,
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
    });
    harness.run();
    assert_eq!(trends_layout(&harness).first_row, 1);
    assert!(harness.query_by_label("release.yml").is_some());
    assert!(
        harness
            .query_by_label("4〜12 個目 / 12 個（ホイールで送る）")
            .is_some()
    );
}

#[test]
fn 推移の下の行の図の見方は_どの幅でも送りの字と_ほか_n_個の札に重ならず_狭い画面では_2_行に折る() {
    // 札 12 枚（「ほか 3 個」の札が出る）。2 列なら送りの字も出る。字の所は、描いた字の所（accesskit）で見る。
    for (hash, legend) in [
        ("#view=trends", "線 = "),
        ("#view=trends&lang=en", "line = "),
    ] {
        for expanded in [false, true] {
            for width in [
                1000.0, 1100.0, 1200.0, 1280.0, 1300.0, 1400.0, 1600.0, 1920.0,
            ] {
                let at = format!("{hash} {expanded} {width}");
                let mut harness = harness(loaded_all(hash), width, 960.0);
                if expanded {
                    let more = trends_layout(&harness).more.unwrap();
                    click(&mut harness, more.center());
                }
                let placed = trends_layout(&harness);
                let lines: Vec<_> = placed
                    .texts
                    .iter()
                    .filter(|t| t.pos.y > placed.grid.max.y && t.pos.x < width / 3.0)
                    .collect();
                assert!(
                    !lines.is_empty() && lines[0].text.starts_with(legend),
                    "{at}"
                );
                // 字は欠けない（切らない）。折れば 10 点。
                assert!(lines.iter().all(|t| !t.text.contains('…')), "{at}");
                let mut others: Vec<Rect> = placed.more.into_iter().collect();
                if placed.rows > placed.visible_rows {
                    let range = placed
                        .texts
                        .iter()
                        .find(|t| t.text.contains("個目") || t.text.contains(" of "))
                        .expect(&at);
                    others.push(harness.query_by_label(&range.text).expect(&at).rect());
                }
                assert!(!others.is_empty(), "{at}");
                for line in &lines {
                    let rect = harness.query_by_label(&line.text).expect(&at).rect();
                    assert!(
                        rect.min.y >= placed.grid.max.y && rect.max.y <= 960.0,
                        "{at}"
                    );
                    for r in &others {
                        assert!(!rect.intersects(*r), "{at}: {rect:?} {r:?}");
                    }
                }
                // 1000 点は 2 行、1920 点は 1 行。
                assert!(
                    lines
                        .iter()
                        .all(|t| t.size == if lines.len() == 2 { 10.0 } else { 11.0 }),
                    "{at}"
                );
                if width == 1000.0 {
                    assert_eq!(lines.len(), 2, "{at}");
                }
                if width == 1920.0 {
                    assert_eq!(lines.len(), 1, "{at}");
                }
            }
        }
    }
}

#[test]
fn 推移の図の右の_runner_待ちの札は_どの幅でも言葉でも札の板の内に収まる() {
    // 字の所は、描いた字の所（accesskit）で見る（幅の見積もりで測ると、作りの写しになる）。右に 8 点は残す: 札の板の
    // 角の丸み（16 点）の縦の内に字が来ても、丸みの縁に掛からないように（板の内の余白 PAD の 20 点よりは小さい）。
    for (hash, label) in [
        ("#view=trends", "runner 待ち"),
        ("#view=trends&lang=en", "runner wait"),
    ] {
        for width in [1000.0, 1300.0, 1301.0, 1920.0] {
            let at = format!("{hash} {width}");
            let harness = harness(loaded_all(hash), width, 960.0);
            let placed = trends_layout(&harness);
            let drawn: Vec<Rect> = harness
                .query_all_by_label(label)
                .map(|node| node.rect())
                .collect();
            assert_eq!(drawn.len(), placed.drawn, "{at}");
            for rect in drawn {
                let card = placed
                    .scene
                    .panels
                    .iter()
                    .find(|p| p.rect.contains(rect.left_center()))
                    .expect(&at);
                assert!(
                    rect.max.x <= card.rect.max.x - 8.0,
                    "{at}: {rect:?} {:?}",
                    card.rect
                );
            }
        }
    }
}

#[test]
fn 図の見方は_入らなければ区切りで_2_行に折り_それでも入らない行は終わりを切る() {
    let legend = "線 = 中ほど ・ 面 = p90 まで ・ 点線 = 待ちの中ほど";
    let lines = |legend: &str, max: f32| {
        let (lines, size) = legend_lines(legend, max);
        (
            lines
                .iter()
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" / "),
            size,
        )
    };
    assert_eq!(lines(legend, 1000.0), (legend.to_owned(), 11.0));
    // 折る時は 10 点にし、長い方の行がいちばん短くなる所で折る。区切りは行に残さない。
    assert_eq!(
        lines(legend, 200.0),
        (
            "線 = 中ほど ・ 面 = p90 まで / 点線 = 待ちの中ほど".to_owned(),
            10.0
        )
    );
    assert_eq!(
        lines("a = 1 · b = 2 · c = 345678", 90.0),
        ("a = 1 · b = 2 / c = 345678".to_owned(), 10.0)
    );
    let (clipped, size) = legend_lines(legend, 100.0);
    assert_eq!(clipped.len(), 2);
    assert!(clipped[0].ends_with('…') && clipped.iter().all(|l| estimate_width(l, size) <= 100.0));
    // 区切りが無ければ 1 行のまま切る。
    assert_eq!(
        lines("線 = 日ごとの中ほど", 66.0),
        ("線 = 日ご…".to_owned(), 11.0)
    );
    // 「…」も入らない幅（右の字が下の行をみな使う、ごく狭い画面）では置かない。
    assert!(legend_lines(legend, 5.0).0.is_empty());
    assert!(legend_lines(legend, -20.0).0.is_empty());
}

#[test]
fn 狭い画面では札を_2_列にする() {
    let harness = harness(loaded_all("#view=trends"), 1280.0, 800.0);
    let placed = trends_layout(&harness);
    // 2 列 × 3 段が入り、上から 9 枚は 5 段。
    assert_eq!((placed.drawn, placed.rows, placed.visible_rows), (6, 5, 3));
    assert!(
        harness
            .query_by_label("1〜6 個目 / 9 個（ホイールで送る）")
            .is_some()
    );
}

#[test]
fn 読む間と読めない時は字を出す() {
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
    let mut input = trends_screen::Input {
        answer: None,
        days: 7,
        since: None,
        offset: i64::from(JST) * 60,
        chips: Chips::default(),
        lang: Lang::Ja,
        expanded: false,
        first_row: 0,
        failure: None,
    };
    let has = |input: &trends_screen::Input<'_>, label: &str| {
        trends_screen::place(input, screen)
            .texts
            .iter()
            .any(|t| t.text == label)
    };
    assert!(has(&input, "読んでいます…"));
    input.failure = Some("server に届かない");
    assert!(has(&input, "読めません: server に届かない"));
    let answer = trends_answer();
    input.answer = Some(&answer);
    input.chips.repo = Some("example/none");
    assert!(has(
        &input,
        "この repo には、この 7 日に終わった run がありません"
    ));
}

#[test]
fn 帯の_repo_の行の線を押すと_その_repo_に絞った移りの画面へ_すべてで外す() {
    let mut harness = harness(loaded_all(""), 1600.0, 960.0);
    let lines = harness.state().layout().lines.clone();
    let repos: Vec<&str> = lines.iter().map(|(_, r)| r.as_str()).collect();
    assert_eq!(repos, vec![ALPHA, BETA]);
    // 線の列の分だけ、帯は狭い（移りの答えが無い時より 150 点）。
    let without = lanes_width_without_trends();
    assert_eq!(without - harness.state().layout().lanes.width(), 150.0);
    assert!(harness.query_all_by_label("→").count() >= 2);
    let status = harness.state().status();
    assert_eq!(status.line_repo, ALPHA);
    let p: Vec<f32> = status
        .line_probe
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    click(&mut harness, pos2(p[0], p[1]));
    assert_eq!(harness.state().view(), View::Trends);
    assert_eq!(harness.state().repo(), Some(ALPHA));
    assert_eq!(harness.state().hash(), "#view=trends&repo=example/alpha");
    answer_trends(&mut harness);
    assert_eq!(harness.state().status().cards, 8);
    assert!(harness.query_by_label("repo: alpha").is_some());
    assert!(
        harness
            .query_by_label("1 repo ・ 7 日（12-10〜12-17・UTC+9）")
            .is_some()
    );
    let all = trends_layout(&harness).bar.clear[0].unwrap();
    click(&mut harness, all.center());
    assert_eq!(harness.state().repo(), None);
    assert_eq!(harness.state().hash(), "#view=trends");
    assert_eq!(harness.state().status().cards, 12);
}

/// 移りの答えが無い時の、帯の幅。
fn lanes_width_without_trends() -> f32 {
    harness(loaded(""), 1600.0, 960.0)
        .state()
        .layout()
        .lanes
        .width()
}

#[test]
fn 札の点を押すと_その日を窓にして_その_repo_に絞った帯の画面へ() {
    let mut harness = harness(loaded_all("#view=trends"), 1600.0, 960.0);
    // いちばん多い alpha の build.yml の、12-13 の点（12-10 から 4 つ目）。
    let placed = trends_layout(&harness);
    let point = placed.points[3];
    click(&mut harness, point.rect.center());
    let app = harness.state();
    assert_eq!(app.view(), View::Timeline);
    assert_eq!(app.repo(), Some(ALPHA));
    // 日本の時刻の 12-13 00:00〜24:00（UTC の 12-12 15:00〜12-13 15:00）。
    assert_eq!(
        app.hash(),
        "#view=timeline&repo=example/alpha&from=2026-12-12T15:00:00Z&to=2026-12-13T15:00:00Z"
    );
    // 帯の画面に替わった枚から、帯を描く（移りの札は無い）。
    assert!(harness.query_by_label("この 1 日の run").is_some());
}

#[test]
fn repo_を替えたら窓を読み直し_読む間に替えた答えは捨てる() {
    let mut app = loaded_all("");
    // 15 秒たって窓を読み直す間に、行の線を押して repo を絞り、帯の画面に戻る。
    app.set_now((NOW + 15) as f64 * 1000.0);
    let stale = app
        .requests()
        .into_iter()
        .find(|r| matches!(r, Request::Timelines { .. }))
        .unwrap();
    let mut harness = harness(app, 1600.0, 960.0);
    let p: Vec<f32> = harness
        .state()
        .status()
        .line_probe
        .split(',')
        .map(|v| v.parse().unwrap())
        .collect();
    click(&mut harness, pos2(p[0], p[1]));
    let tab = trends_layout(&harness).bar.tabs[0];
    click(&mut harness, tab.center());
    let app = harness.state_mut();
    assert_eq!(app.view(), View::Timeline);
    // 絞る前の問いの答えは捨て、絞った repo で読み直す。
    if let Request::Timelines { window, .. } = &stale {
        app.answered(&stale, 200, &answer(*window, rows()));
    }
    let again = app.requests();
    assert!(again.iter().any(|r| matches!(
        r,
        Request::Timelines { repo: Some(repo), .. } if repo == ALPHA
    )));
}

#[test]
fn url_の_hash_の_view_trends_と_repo_を読む() {
    let app = App::starting("#view=trends&repo=example/beta", NOW as f64 * 1000.0, JST);
    assert_eq!(app.view(), View::Trends);
    assert_eq!(app.repo(), Some(BETA));
    assert_eq!(app.hash(), "#view=trends&repo=example/beta");
    let harness = harness(loaded_all("#view=trends&repo=example/beta"), 1600.0, 960.0);
    assert_eq!(harness.state().status().cards, 4);
    // 移りの画面には、描き直し続ける動きは無い。
    assert!(!harness.state().animating());
}

#[test]
fn 日数の札を押すと_その日数の期間を読み_url_に_days_を書き_帯に戻っても行の線を読み直さない() {
    let mut harness = harness(loaded_all(""), 1600.0, 960.0);
    let tab = harness.state().layout().bar.tabs[1];
    click(&mut harness, tab.center());
    answer_trends(&mut harness);
    assert_eq!(harness.state().trend_days(), 7);
    // 4 つの札は、絞りの札より左に並ぶ。段は、いちばん長い形の期間の字（「記録は MM-DD から」の付く物）で判じるので、
    // 1600 点の画面では期間の字の下の 2 段目。
    let bar = trends_layout(&harness).bar;
    let top = bar.tabs[0].min.y - 18.0;
    for (k, label) in ["7 日", "14 日", "30 日", "90 日"].into_iter().enumerate() {
        assert!(harness.query_by_label(label).is_some(), "{label}");
        assert_eq!(bar.spans[k].min.y, top + 51.0, "{label}");
        assert!(bar.spans[k].max.x < bar.chips[0].min.x, "{label}");
    }
    click(&mut harness, bar.spans[2].center());
    assert_eq!(harness.state().trend_days(), 30);
    assert_eq!(harness.state().hash(), "#view=trends&days=30");
    // 読む間は前の 7 日を出さない。期間の終わりは、今（NOW。5 分の境）。
    assert_eq!(harness.state().status().state, "loading");
    assert_eq!(
        answer_trends(&mut harness),
        vec![Window {
            from: NOW - 30 * 86_400,
            to: NOW
        }]
    );
    assert_eq!(harness.state().status().state, "ready");
    assert!(
        harness
            .query_by_label("2 repo ・ 30 日（11-17〜12-17・UTC+9）")
            .is_some()
    );
    // 30 日の期間は 31 の日（刻みは日ごと）。行は 12-09 からなので、札ごとの点は 9 つ（描いた札は 9 枚）。
    assert_eq!(ticks(31).len(), 31);
    assert_eq!(trends_layout(&harness).points.len(), 9 * 9);
    // 帯の画面に戻ると、まだ新しい 8 日の答えで行の線を出し、読み直さない。
    let tab = trends_layout(&harness).bar.tabs[0];
    click(&mut harness, tab.center());
    assert_eq!(harness.state().view(), View::Timeline);
    assert_eq!(harness.state().layout().lines.len(), 2);
    assert!(
        !harness
            .state_mut()
            .requests()
            .iter()
            .any(|r| matches!(r, Request::Trends { .. }))
    );
    // 移りの画面に戻っても、30 日の答えをそのまま出す。
    let tab = harness.state().layout().bar.tabs[1];
    click(&mut harness, tab.center());
    assert_eq!(harness.state().status().state, "ready");
    assert_eq!(harness.state().hash(), "#view=trends&days=30");
}

#[test]
fn 日数の札は_読む間と読めた後で段を移らない() {
    for width in [1280.0, 1440.0, 1600.0] {
        let mut harness = harness(loaded_all("#view=trends"), width, 960.0);
        let before = trends_layout(&harness).bar.spans;
        click(&mut harness, before[3].center());
        // 読む間（答えが無く、期間の字は「90 日」だけ）。
        assert_eq!(harness.state().status().state, "loading");
        assert_eq!(trends_layout(&harness).bar.spans, before, "{width} 読む間");
        answer_trends(&mut harness);
        assert_eq!(harness.state().status().state, "ready");
        assert_eq!(
            trends_layout(&harness).bar.spans,
            before,
            "{width} 読めた後"
        );
    }
}

#[test]
fn 読めなかった訳と待ちは_その長さの移りだけに出し_ほかの長さは待たずに読む() {
    // 帯の画面で 8 日が読めなかった直後に、移りの画面へ替える。
    let mut app = App::starting("", NOW as f64 * 1000.0, JST);
    let eight = app
        .requests()
        .into_iter()
        .find(|r| matches!(r, Request::Trends { .. }))
        .unwrap();
    app.answered(&eight, 502, br#"{"message":"x"}"#);
    app.apply_hash("#view=trends");
    // 7 日はまだ読んでいないので、8 日の訳は出さず、15 秒を待たずに 7 日を読む。
    assert_eq!(app.status().state, "loading");
    let week = app
        .requests()
        .into_iter()
        .find(|r| matches!(r, Request::Trends { .. }))
        .unwrap();
    assert_eq!(
        week,
        Request::Trends {
            window: Window {
                from: NOW - 7 * 86_400,
                to: NOW
            },
            offset_minutes: JST
        }
    );
    // 読む間に 30 日へ替えると、届いた 7 日の答えは捨て、30 日を読む。
    app.apply_hash("#view=trends&days=30");
    app.answered(&week, 200, &serde_json::to_vec(&trends_answer()).unwrap());
    app.apply_hash("#view=trends");
    assert_eq!(app.status().state, "loading");
    assert!(
        app.requests()
            .iter()
            .any(|r| matches!(r, Request::Trends { window, .. } if window.seconds() == 7 * 86_400))
    );
}

#[test]
fn url_の_days_で日数を読み_長い期間は_5_分の境に終わり_刻みを_7_日ごとにする() {
    // 今を 5 分の境の 2 分 30 秒後にする。
    let now = NOW + 150;
    let mut app = App::starting("#view=trends&days=90", now as f64 * 1000.0, JST);
    assert_eq!(app.trend_days(), 90);
    assert_eq!(app.hash(), "#view=trends&days=90");
    let requests = app.requests();
    let trends = requests
        .iter()
        .find(|r| matches!(r, Request::Trends { .. }))
        .unwrap();
    assert_eq!(
        trends.path(),
        "/api/trends?from=2026-09-18T07:00:00Z&to=2026-12-17T07:00:00Z&offset=540"
    );
    // 7 日は分の境（帯の窓と同じ）。
    app.apply_hash("#view=trends");
    assert_eq!(app.trend_days(), 7);
    let week = app
        .requests()
        .into_iter()
        .find(|r| matches!(r, Request::Trends { .. }));
    // 90 日を読んでいる間は、次の問いを出さない（答えてから 7 日を読む）。
    assert!(week.is_none());
    // 90 日が読めなくても、7 日の画面にはその訳を出さず、待たずに 7 日を読む。
    app.answered(trends, 0, b"");
    assert_eq!(app.status().state, "loading");
    assert!(
        app.requests()
            .iter()
            .any(|r| matches!(r, Request::Trends { window, .. } if window.seconds() == 7 * 86_400))
    );
    // 知らない日数は既定の 7 日。
    for hash in ["#view=trends&days=8", "#view=trends&days=abc"] {
        let app = App::starting(hash, now as f64 * 1000.0, JST);
        assert_eq!(
            (app.trend_days(), app.hash()),
            (7, "#view=trends".to_owned()),
            "{hash}"
        );
    }
    // 31 日より多い期間の刻みは、終わりの日から 7 日ごと。
    let marks = ticks(91);
    assert_eq!(marks.len(), 13);
    assert_eq!(marks.last(), Some(&90));
    assert!(marks.windows(2).all(|w| w[1] - w[0] == 7));
}

#[test]
fn 期間の初めが記録の初めより前なら_記録は_mm_dd_から_を足す() {
    let answer = trends_answer_for(Window {
        from: NOW - 30 * 86_400,
        to: NOW,
    });
    let mut input = trends_screen::Input {
        answer: Some(&answer),
        days: 30,
        since: Some(NOW - 9 * 86_400),
        offset: i64::from(JST) * 60,
        chips: Chips::default(),
        lang: Lang::Ja,
        expanded: false,
        first_row: 0,
        failure: None,
    };
    let screen = Rect::from_min_size(pos2(0.0, 0.0), vec2(1600.0, 960.0));
    let has = |input: &trends_screen::Input<'_>, label: &str| {
        trends_screen::place(input, screen)
            .texts
            .iter()
            .any(|t| t.text == label)
    };
    assert!(has(
        &input,
        "2 repo ・ 30 日（11-17〜12-17・UTC+9） ・ 記録は 12-08 から"
    ));
    // 記録の初めが期間の初めより前なら足さない。
    input.since = Some(NOW - 31 * 86_400);
    assert!(has(&input, "2 repo ・ 30 日（11-17〜12-17・UTC+9）"));
    input.lang = Lang::En;
    input.since = Some(NOW - 9 * 86_400);
    assert!(has(
        &input,
        "2 repos · 30 days (11-17–12-17 · UTC+9) · records from 12-08"
    ));
}

// ---- 絞り・URL の `#`・言葉・動きを減らす設定 ----

const LINT: &str = ".github/workflows/lint.yml";

/// beta の 3 本を lint.yml にした行（alpha の 21 本は build.yml）。
fn mixed_rows() -> Vec<RunRow> {
    let mut rows = rows();
    for r in rows.iter_mut().filter(|r| r.repo == BETA) {
        r.workflow = LINT.to_owned();
    }
    rows
}

/// 起こして、初めに求めた窓に `mixed_rows` で答え、移りにも答えた画面。
fn loaded_mixed(hash: &str) -> App {
    let mut app = App::starting(hash, NOW as f64 * 1000.0, JST);
    for request in app.requests() {
        match &request {
            Request::Timelines { window, .. } => {
                app.answered(&request, 200, &answer(*window, mixed_rows()))
            }
            Request::Trends { window, .. } => app.answered(
                &request,
                200,
                &serde_json::to_vec(&trends_answer_for(*window)).unwrap(),
            ),
            _ => {}
        }
    }
    app
}

#[test]
fn workflow_の札で一覧を開き_選ぶと読み直さずに行と数の板を絞り_url_の_hash_に書く() {
    let mut harness = harness(loaded_mixed(""), 1600.0, 960.0);
    let chip = harness.state().layout().bar.chips[1];
    click(&mut harness, chip.center());
    assert_eq!(harness.state().menu(), Some(Chip::Workflow));
    assert_eq!(harness.state().status().menu, "workflow");
    // 窓に始まった run の数。移りの答えの workflow（数は 0）も並べる。
    assert!(harness.query_by_label("build.yml（21）").is_some());
    assert!(harness.query_by_label("lint.yml（3）").is_some());
    assert!(harness.query_by_label("release.yml（0）").is_some());
    let choice = harness
        .query_by_label("lint.yml（3）")
        .unwrap()
        .rect()
        .center();
    click(&mut harness, choice);
    let app = harness.state_mut();
    assert_eq!(app.menu(), None);
    assert_eq!(app.filters().workflow.as_deref(), Some(LINT));
    assert_eq!(
        app.hash(),
        "#view=timeline&workflow=.github/workflows/lint.yml"
    );
    assert_eq!(app.status().runs, 3);
    assert_eq!(app.layout().drawn, 3);
    // 読み直さない（窓の答えは、まだ新しい）。
    assert!(
        !app.requests()
            .iter()
            .any(|r| matches!(r, Request::Timelines { .. }))
    );
    harness.run();
    assert!(harness.query_by_label("workflow: lint.yml").is_some());
    // 札の「すべて」で外す。
    let clear = harness.state().layout().bar.clear[1].unwrap();
    click(&mut harness, clear.center());
    assert_eq!(harness.state().filters().workflow, None);
    assert_eq!(harness.state().status().runs, 24);
}

#[test]
fn 結果の絞りは_url_の_hash_から読み_一覧の数は_workflow_の絞りに合う物() {
    let harness = harness(
        loaded_mixed("#view=timeline&workflow=.github/workflows/build.yml&result=failure"),
        1600.0,
        960.0,
    );
    let app = harness.state();
    assert_eq!(app.status().runs, 1);
    assert!(harness.query_by_label("結果: 失敗").is_some());
    let counts: Vec<(String, Option<usize>)> = app
        .choices(Chip::Result)
        .into_iter()
        .map(|c| (c.label, c.count))
        .collect();
    // alpha の 21 本: 成功 18・落ちた 1・取り消し 1・走っている 1。
    assert_eq!(
        counts,
        vec![
            ("すべて".to_owned(), None),
            ("成功".to_owned(), Some(18)),
            ("失敗".to_owned(), Some(1)),
            ("取り消し".to_owned(), Some(1)),
            ("走っている".to_owned(), Some(1)),
        ]
    );
}

#[test]
fn 一覧は_esc_と外を押すと閉じ_esc_は_run_の板を閉じない() {
    let mut harness = opened(1600.0, 960.0);
    let chip = harness.state().layout().bar.chips[2];
    click(&mut harness, chip.center());
    assert_eq!(harness.state().menu(), Some(Chip::Result));
    harness.key_press(egui::Key::Escape);
    harness.run();
    assert_eq!(harness.state().menu(), None);
    assert!(harness.state().selected().is_some());
    // 開き直して、外（帯の板の左の端）を押す。
    click(&mut harness, chip.center());
    assert_eq!(harness.state().menu(), Some(Chip::Result));
    let outside = harness.state().layout().panel.left_center() + vec2(4.0, 0.0);
    click(&mut harness, outside);
    assert_eq!(harness.state().menu(), None);
}

#[test]
fn repo_を替えたら_前の答えを捨てて読む間の字を出し_前の答えを数えない() {
    let mut harness = harness(loaded_mixed(""), 1600.0, 960.0);
    assert_eq!(harness.state().status().runs, 24);
    let chip = harness.state().layout().bar.chips[0];
    click(&mut harness, chip.center());
    // repo を絞っていない間は、repo の数も出す。
    assert!(harness.query_by_label("example/beta（3）").is_some());
    let choice = harness
        .query_by_label("example/beta（3）")
        .unwrap()
        .rect()
        .center();
    click(&mut harness, choice);
    let app = harness.state_mut();
    assert_eq!(app.repo(), Some(BETA));
    let status = app.status();
    assert_eq!(status.state, "loading");
    assert_eq!((status.runs, status.drawn), (0, 0));
    assert_eq!(app.layout().summary.long_waits.len(), 0);
    assert!(app.requests().iter().any(|r| matches!(
        r,
        Request::Timelines { repo: Some(repo), .. } if repo == BETA
    )));
    // 絞った間は、ほかの repo の行を読んでいないので、repo の数を出さない。
    assert!(app.choices(Chip::Repo).iter().all(|c| c.count.is_none()));
    harness.run();
    assert!(harness.query_by_label("読んでいます…").is_some());
    assert!(harness.query_by_label("21 本").is_none());
}

#[test]
fn 移りの画面は_workflow_で札を絞り_結果の札は一覧を開かない() {
    let mut harness = harness(
        loaded_all("#view=trends&workflow=.github/workflows/build.yml"),
        1600.0,
        960.0,
    );
    // build.yml は alpha と beta の 2 枚。
    assert_eq!(harness.state().status().cards, 2);
    let counts: Vec<(String, Option<usize>)> = harness
        .state()
        .choices(Chip::Repo)
        .into_iter()
        .map(|c| (c.label, c.count))
        .collect();
    assert_eq!(counts[1].0, ALPHA);
    assert!(counts[1].1.unwrap() > counts[2].1.unwrap());
    let chip = trends_layout(&harness).bar.chips[2];
    click(&mut harness, chip.center());
    assert_eq!(harness.state().menu(), None);
}

#[test]
fn url_の_hash_が替われば合わせ_戻ると前の窓と_run_に戻る() {
    let mut app = loaded("");
    let moved = "#view=timeline&repo=example/alpha&from=2026-12-16T17:00:00Z&to=2026-12-16T19:00:00Z&run=201";
    app.apply_hash(moved);
    assert_eq!(app.hash(), moved);
    assert_eq!(app.window().seconds(), 2 * 3600);
    app.apply_hash("#view=trends&repo=example/alpha&lang=en");
    assert_eq!(app.view(), View::Trends);
    assert_eq!(app.lang(), Lang::En);
    app.apply_hash(moved);
    assert_eq!((app.view(), app.selected()), (View::Timeline, Some(201)));
    assert_eq!(app.lang(), Lang::Ja);
    // `from`・`to` が無ければ、今に終わる 6 時間（今に付いて動く）。
    app.apply_hash("");
    assert_eq!(app.hash(), "#view=timeline");
    assert_eq!(app.window().to, NOW);
    assert_eq!(app.window().seconds(), 6 * 3600);
}

#[test]
fn 英語では字を英語の_file_から引く() {
    let mut harness = harness(loaded("#view=timeline&lang=en"), 1600.0, 960.0);
    assert_eq!(harness.state().status().lang, "en");
    for label in [
        "Timeline",
        "Trends",
        "2 repos · 12-17 10:00–16:00 (UTC+9)",
        "Runs in 6 hours",
        "Slowest 10% of waits (p90)",
        "Longest wait",
        "2m 38s",
        "4 long waits →",
        "Failed",
        "1 run",
        "21 runs",
        "repo: All",
        "workflow: All",
        "result: All",
        "日本語",
        "English",
        "! ×3 · longest 2m 38s",
        "8 days (drag to move the time window)",
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // 言葉の札で日本語へ（`#` に lang=ja を書く）。
    let toggle = harness.state().layout().bar.lang;
    click(&mut harness, toggle.center());
    assert_eq!(harness.state().lang(), Lang::Ja);
    assert_eq!(harness.state().hash(), "#view=timeline&lang=ja");
    assert!(harness.query_by_label("いちばん長い待ち").is_some());
}

#[test]
fn ブラウザの言葉は_lang_の無い時だけ使い_hash_に書かない() {
    let mut app = App::starting("", NOW as f64 * 1000.0, JST);
    app.set_browser_lang(Lang::En);
    assert_eq!(app.lang(), Lang::En);
    assert_eq!(app.hash(), "#view=timeline");
    let mut app = App::starting("#lang=ja", NOW as f64 * 1000.0, JST);
    app.set_browser_lang(Lang::En);
    assert_eq!(app.lang(), Lang::Ja);
}

#[test]
fn 動きを減らす設定では_出てくる途中の_run_も出し切り_egui_の動きも_0() {
    let mut app = loaded("");
    app.set_now((NOW + 15) as f64 * 1000.0);
    let request = app.requests().remove(0);
    let mut more = rows();
    more.push(row(900, ALPHA, 10, 1, Some(3), Some("success")));
    app.answered(
        &request,
        200,
        &answer(
            Window {
                from: NOW - 6 * 3600,
                to: NOW,
            },
            more,
        ),
    );
    assert_eq!(app.appearing(), 1);
    // 開いている間に設定が替わった。
    app.set_reduced_motion(true);
    assert!(!app.animating());
    let mut harness = harness(app, 1600.0, 960.0);
    assert_eq!(harness.ctx.global_style().animation_time, 0.0);
    assert!(
        !harness
            .state()
            .scene()
            .instances
            .iter()
            .any(|i| i.kind == Kind::Ring as u8 as f32 && i.alpha < 0.9)
    );
    harness.state_mut().set_reduced_motion(false);
    harness.run();
    assert!(harness.ctx.global_style().animation_time > 0.0);
}

#[test]
fn 移りの_hash_に戻っても_帯の動かした窓はそのまま() {
    let mut harness = harness(loaded_all(""), 1600.0, 960.0);
    // 長い待ちの板を押して窓を動かす。
    let card = harness.state().layout().long_card.center();
    click(&mut harness, card);
    let moved = harness.state().window();
    assert_ne!(moved.to, NOW);
    let selected = harness.state().selected();
    // 移りへ（履歴を増やす）、言葉を替える（履歴を増やす）、戻る（前の移りの `#`）。
    let tab = harness.state().layout().bar.tabs[1];
    click(&mut harness, tab.center());
    let trends_hash = harness.state().hash();
    assert_eq!(trends_hash, "#view=trends");
    let toggle = trends_layout(&harness).bar.lang;
    click(&mut harness, toggle.center());
    assert_eq!(harness.state().hash(), "#view=trends&lang=en");
    harness.state_mut().apply_hash(&trends_hash);
    harness.run();
    assert_eq!(harness.state().lang(), Lang::Ja);
    // 帯へ替えると、動かした窓と選んだ run のまま。
    let tab = trends_layout(&harness).bar.tabs[0];
    click(&mut harness, tab.center());
    assert_eq!(harness.state().view(), View::Timeline);
    assert_eq!(harness.state().window(), moved);
    assert_eq!(harness.state().selected(), selected);
}
