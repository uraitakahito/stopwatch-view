//! 画面（[`App`]）の試験。作り物の答えを渡し、egui_kittest で部品を名で引いて見る（絵の比べはしない）と、置き方
//! （[`layout`]）の形を数えて見る。
//!
//! 日本語の字は、試験の font に無いので、描けない字を許す（部品は名で引くので、字が描けなくても見られる）。
#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;

use egui::{Pos2, Rect, pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use stopwatch_view_app::run::Target;
use stopwatch_view_app::scene::Kind;
use stopwatch_view_app::timeline::{Input, badge_width, layout};
use stopwatch_view_app::{App, Request};
use stopwatch_view_core::api::{
    AttemptDetail, JobRow, RunAnswer, RunRow, Span, StepRow, TimelinesAnswer,
};
use stopwatch_view_core::timeline::Window;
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
        "帯",
        "移り",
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
    // 板は、見方の札 2・絞りの札 3・数の板 4・帯の板・8 日の帯。
    assert_eq!(scene.panels.len(), 11);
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
    // 30 秒以上の待ちは、行の地に淡い色（5 つ）。
    assert_eq!(placed.scene.areas.len(), 5);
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
    // 札の幅は、字の幅の見積もり（11 点。日本語の字は 1 字 11 点）と余白: まとめた札は、1 つの札より広い。
    assert_eq!(badge_width(1, 158), 61.0);
    assert!(badge_width(3, 158) > 150.0);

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
    // 板は、帯の画面の 11 枚と、run の板・GitHub の札・試みの札 2 つ。
    assert_eq!(wide.state().scene().panels.len(), 11 + 4);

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
    assert_eq!(harness.state().scene().panels.len(), 11);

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
