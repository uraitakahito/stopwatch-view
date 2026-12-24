//! run の板（帯で選んだ run を開いた所）の置き方。`/api/runs/{id}` の答えと画面の大きさから、光の段が描く物（[`Scene`]）と、
//! egui が上に描く字（[`Text`]）と、押す所（[`Hit`]）を作る純な関数（[`place`]）。job と step の並びと時の幅は芯
//! （[`stopwatch_view_core::run`]）に在る。
//!
//! - 置き場（[`frame`]）: 幅が [`LAPTOP`] 点より広ければ、右に幅の 3 割ほどの板を置き、帯の画面はその分だけ狭める
//!   （[`reserve`]）。[`LAPTOP`] 点以下なら、帯の画面の幅はそのままで、右から板を重ね、ほかを暗くする（[`cover`]）。
//! - 頭: repo・workflow の file・通し番号、題（commit の文の 1 行目）、branch・出来事・始まり、結果（落ちた試みは「×」）・
//!   待ち・長さ。試みが 2 つ以上なら、試みの札（既定は終わりの試み）。
//! - job: 1 つ 1 行。名・この試みの時の幅で描いた小さな帯（待ちは琥珀色の縞、動いた所は管。落ちた job は赤と「×」）・待ちと長さ。
//!   引き継いだだけの job は、帯の代わりに「前の試みから」と、淡い字で出す。始まりの順。押すと、その job の step を出す。
//! - step: 選んだ job（既定は、いちばん長く動いた job）の step を、長い順に上から 8 つ。「すべて」で、みなを run の順に。
//! - 下に「GitHub で開く ↗」の札と、行き先の URL（GitHub の印は使わない）。右上の「×」で閉じる。
use egui::{Align2, Color32, Pos2, Rect, pos2, vec2};
use stopwatch_view_core::api::{AttemptDetail, JobRow, RunAnswer, StepRow};
use stopwatch_view_core::run::{
    job_order, job_seconds, longest_job, scale, step_order, step_seconds, top_steps,
};
use stopwatch_view_core::timeline::{estimate_width, times};
use stopwatch_view_core::trends::failed;

use crate::i18n::Lang;
use crate::scene::{Instance, Kind, Panel, Scene};
use crate::theme;
use crate::timeline::{GREY, LAPTOP, Text, result_text, stamp, text};

/// 長い順に出す step の数（「すべて」を押すと、みな）。
pub const TOP_STEPS: usize = 8;

/// 重ねた板の後ろを暗くする濃さ。
const DIM: f32 = 0.5;

/// 板の内の余白・job の行の高さ・step の行の高さ・小さな帯の太さ（点）。
const PAD: f32 = 24.0;
const JOB_ROW: f32 = 26.0;
const STEP_ROW: f32 = 22.0;
const BAR: f32 = 12.0;

/// 時の目盛りの間の候補（秒）と、いちばん狭い間（点）。
const TICK_STEPS: [i64; 16] = [
    1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600, 7200, 10_800, 21_600,
];
const TICK_GAP: f32 = 56.0;

/// 板の中身。
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    Loading,
    /// 読めなかった訳。
    Failed(&'a str),
    Ready(&'a RunAnswer),
}

/// 板に描く物の入力。
#[derive(Clone, Copy, Debug)]
pub struct Input<'a> {
    pub content: Content<'a>,
    /// 選んだ試みの番号（無ければ終わりの試み）。
    pub attempt: Option<u32>,
    /// 選んだ job の id（無ければ、いちばん長く動いた job）。
    pub job: Option<i64>,
    /// step をみな、run の順に出すか（でなければ、長い順に上から [`TOP_STEPS`] 個）。
    pub all_steps: bool,
    /// 今（UNIX の秒）。
    pub now: i64,
    /// その地の時刻の、UTC から東への秒。
    pub offset: i64,
    /// 字の言葉。
    pub lang: Lang,
}

/// 押す所の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Close,
    GitHub,
    /// 試みの番号。
    Attempt(u32),
    /// job の id。
    Job(i64),
    /// 長い順と、すべての切り替え。
    Steps,
}

/// 押す所。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub rect: Rect,
    pub target: Target,
}

/// 置いた結果。
#[derive(Clone, Debug)]
pub struct Placed {
    /// 板。
    pub rect: Rect,
    /// 帯の画面に重ねたか（狭い画面）。
    pub overlay: bool,
    pub scene: Scene,
    pub texts: Vec<Text>,
    pub hits: Vec<Hit>,
    /// 出している試みの GitHub の画面（読めていなければ無い）。
    pub url: Option<String>,
    /// 出している試みの job の数。
    pub jobs: usize,
}

impl Placed {
    /// 点 `pos` の押す所。
    pub fn hit(&self, pos: Pos2) -> Option<Target> {
        self.hits
            .iter()
            .find(|h| h.rect.contains(pos))
            .map(|h| h.target)
    }
}

/// 画面 `screen` の板の置き場と、帯の画面に重ねるか。広い画面では右に幅の 3 割ほど、狭い画面では右から重ねる。
pub fn frame(screen: Rect) -> (Rect, bool) {
    let w = screen.width();
    let overlay = w <= LAPTOP;
    let pw = if overlay {
        (w * 0.42).clamp(360.0, 560.0)
    } else {
        (w * 0.3).clamp(440.0, 560.0)
    };
    let rect = Rect::from_min_max(
        pos2(screen.max.x - 24.0 - pw, screen.min.y + 72.0),
        pos2(screen.max.x - 24.0, screen.max.y - 24.0),
    );
    (rect, overlay)
}

/// 板を開いた時に、帯の画面が右に空ける幅（点）。重ねる時は 0。
pub fn reserve(screen: Rect) -> f32 {
    match frame(screen) {
        (_, true) => 0.0,
        (rect, false) => screen.max.x - rect.min.x - 24.0 + 12.0,
    }
}

/// 重ねた板の下の物を、板の左の端で切り、板のほかを暗くする（帯の画面の形の後に、板の形の前に呼ぶ）。
pub fn cover(scene: &mut Scene, screen: Rect, panel: Rect) {
    let edge = panel.min.x;
    scene.instances.retain_mut(|i| clip(i, edge));
    for area in &mut scene.areas {
        for p in &mut area.points {
            p.x = p.x.min(edge);
        }
    }
    for rect in [
        Rect::from_min_max(screen.min, pos2(edge, screen.max.y)),
        Rect::from_min_max(pos2(edge, screen.min.y), pos2(screen.max.x, panel.min.y)),
        Rect::from_min_max(pos2(edge, panel.max.y), screen.max),
    ] {
        // 光の強さ 0 の管は、黒い面になる。
        scene
            .instances
            .push(Instance::shape(Kind::Bar, rect, 0.0, [0.0; 3], DIM, 0.0));
    }
}

/// 形 1 つを、x が `edge` より左の所だけにする。みな右なら捨てる（`false`）。
fn clip(i: &mut Instance, edge: f32) -> bool {
    if i.kind == Kind::Line as u8 as f32 {
        if i.rect[0].min(i.rect[2]) >= edge {
            return false;
        }
        i.rect[0] = i.rect[0].min(edge);
        i.rect[2] = i.rect[2].min(edge);
        return true;
    }
    if i.rect[0] >= edge {
        return false;
    }
    if i.rect[0] + i.rect[2] > edge {
        i.rect[2] = edge - i.rect[0];
        i.round = i.round.min(i.rect[2] / 2.0);
    }
    true
}

/// 字を、幅 `width` 点に収まるように、終わりを「…」にして縮める（幅は [`estimate_width`] の見積もり）。
pub fn fit(full: &str, size: f32, width: f32) -> String {
    if estimate_width(full, size) <= width {
        return full.to_owned();
    }
    let mut out = String::new();
    for c in full.chars() {
        let next = format!("{out}{c}…");
        if estimate_width(&next, size) > width {
            break;
        }
        out.push(c);
    }
    out.push('…');
    out
}

/// 時の目盛りの字（`30秒`・`2分`・`1時間`、`30s`・`2m`・`1h`）。
fn tick_text(seconds: i64, lang: Lang) -> String {
    let (key, n) = if seconds % 3600 == 0 && seconds > 0 {
        ("tick-hours", seconds / 3600)
    } else if seconds % 60 == 0 {
        ("tick-minutes", seconds / 60)
    } else {
        ("tick-seconds", seconds)
    };
    lang.f(key, &[("n", n.into())])
}

/// 結果の字と色（落ちた試みは「×」を前に。色だけで分けない）。
fn result_look(conclusion: Option<&str>, label: &str) -> (String, Color32) {
    if failed(conclusion) {
        (format!("× {label}"), theme::RED)
    } else {
        match conclusion {
            Some("success") => (label.to_owned(), theme::GREEN),
            Some(_) => (label.to_owned(), theme::MUTE),
            None => (label.to_owned(), theme::ACCENT),
        }
    }
}

/// 試みを選ぶ: 番号の物、無ければ終わりの物。
fn chosen(answer: &RunAnswer, attempt: Option<u32>) -> Option<&AttemptDetail> {
    attempt
        .and_then(|n| answer.attempts.iter().find(|a| a.run.attempt == n))
        .or(answer.attempts.last())
}

/// 板を置く。
pub fn place(input: &Input<'_>, screen: Rect) -> Placed {
    let (rect, overlay) = frame(screen);
    let lang = input.lang;
    let mut out = Placed {
        rect,
        overlay,
        scene: Scene::default(),
        texts: Vec::new(),
        hits: Vec::new(),
        url: None,
        jobs: 0,
    };
    out.scene.panels.push(Panel { rect, round: 20.0 });
    let close =
        Rect::from_center_size(pos2(rect.max.x - 28.0, rect.min.y + 30.0), vec2(32.0, 32.0));
    out.texts.push(text(
        close.center(),
        Align2::CENTER_CENTER,
        "×",
        20.0,
        theme::MUTE,
    ));
    out.hits.push(Hit {
        rect: close,
        target: Target::Close,
    });
    let answer = match input.content {
        Content::Ready(answer) => answer,
        Content::Loading => {
            out.texts.push(text(
                rect.center(),
                Align2::CENTER_CENTER,
                lang.t("loading"),
                14.0,
                theme::MUTE,
            ));
            return out;
        }
        Content::Failed(why) => {
            out.texts.push(text(
                rect.center(),
                Align2::CENTER_CENTER,
                fit(
                    &lang.f("failed", &[("why", why.into())]),
                    14.0,
                    rect.width() - 2.0 * PAD,
                ),
                14.0,
                theme::RED,
            ));
            return out;
        }
    };
    let Some(attempt) = chosen(answer, input.attempt) else {
        out.texts.push(text(
            rect.center(),
            Align2::CENTER_CENTER,
            lang.t("no-attempts"),
            14.0,
            theme::MUTE,
        ));
        return out;
    };
    let run = &attempt.run;
    out.url = Some(run.url.clone());
    out.jobs = attempt.jobs.len();
    let (px, pw) = (rect.min.x, rect.width());
    let inner = pw - 2.0 * PAD;
    let left = px + PAD;

    // ---- 頭 ----
    let file = run.workflow.rsplit('/').next().unwrap_or(&run.workflow);
    out.texts.push(text(
        pos2(left, rect.min.y + 30.0),
        Align2::LEFT_CENTER,
        fit(
            &format!("{} ・ {file} #{}", run.repo, run.run_number),
            12.0,
            inner - 40.0,
        ),
        12.0,
        theme::MUTE,
    ));
    out.texts.push(text(
        pos2(left, rect.min.y + 58.0),
        Align2::LEFT_CENTER,
        fit(
            &run.title.clone().unwrap_or_else(|| lang.t("no-title")),
            18.0,
            inner,
        ),
        18.0,
        theme::FG,
    ));
    let mut line = vec![run.branch.clone().unwrap_or_else(|| lang.t("no-branch"))];
    line.push(run.event.clone());
    line.push(stamp(run.queued_at.unix_timestamp(), input.offset));
    out.texts.push(text(
        pos2(left, rect.min.y + 84.0),
        Align2::LEFT_CENTER,
        fit(&line.join(" ・ "), 12.0, inner),
        12.0,
        theme::MUTE,
    ));
    let t = times(run, input.now);
    let wait = t
        .wait
        .map_or_else(|| lang.t("unknown"), |d| lang.duration(d));
    let length = match run.duration_seconds {
        Some(d) => lang.duration(d),
        None => lang.f(
            "still-running",
            &[("d", lang.duration(t.end - t.start).into())],
        ),
    };
    let (result, color) = result_look(run.conclusion.as_deref(), &result_text(run, lang));
    out.texts.push(text(
        pos2(left, rect.min.y + 108.0),
        Align2::LEFT_CENTER,
        lang.f(
            "run-head",
            &[
                ("result", result.into()),
                ("wait", wait.into()),
                ("length", length.into()),
            ],
        ),
        13.0,
        color,
    ));
    let mut y = rect.min.y + 128.0;

    // 試みの札（2 つ以上の時。幅に収まる、終わりの側の物）。
    if answer.attempts.len() > 1 {
        let chip = 72.0;
        let fits = ((inner + 6.0) / (chip + 6.0)).floor().max(1.0) as usize;
        let shown = &answer.attempts[answer.attempts.len().saturating_sub(fits)..];
        for (k, a) in shown.iter().enumerate() {
            let r = Rect::from_min_size(pos2(left + (chip + 6.0) * k as f32, y), vec2(chip, 28.0));
            out.scene.panels.push(Panel {
                rect: r,
                round: 14.0,
            });
            let on = a.run.attempt == run.attempt;
            if on {
                let line = Rect::from_min_size(r.min + vec2(18.0, 24.5), vec2(chip - 36.0, 2.0));
                out.scene.instances.push(Instance::shape(
                    Kind::Bar,
                    line,
                    1.0,
                    theme::RUN,
                    1.0,
                    1.6,
                ));
            }
            out.texts.push(text(
                r.center(),
                Align2::CENTER_CENTER,
                lang.f("attempt-nth", &[("n", a.run.attempt.into())]),
                12.0,
                if on { theme::FG } else { theme::MUTE },
            ));
            out.hits.push(Hit {
                rect: r,
                target: Target::Attempt(a.run.attempt),
            });
        }
        y += 40.0;
    }

    // ---- 板の下: GitHub の札 ----
    let button = Rect::from_min_size(pos2(left, rect.max.y - PAD - 52.0), vec2(inner, 52.0));
    out.scene.panels.push(Panel {
        rect: button,
        round: 12.0,
    });
    out.texts.push(text(
        button.min + vec2(18.0, 17.0),
        Align2::LEFT_CENTER,
        lang.t("open-github"),
        13.0,
        theme::ACCENT,
    ));
    let shown_url = run.url.trim_start_matches("https://");
    let url_size = (inner - 36.0) / estimate_width(shown_url, 1.0).max(1.0);
    out.texts.push(text(
        button.min + vec2(18.0, 37.0),
        Align2::LEFT_CENTER,
        shown_url,
        url_size.clamp(8.0, 11.0),
        theme::MUTE,
    ));
    out.hits.push(Hit {
        rect: button,
        target: Target::GitHub,
    });
    let bottom = button.min.y - 16.0;

    // ---- job ----
    let jobs = &attempt.jobs;
    let order = job_order(jobs);
    let pick = input
        .job
        .and_then(|id| jobs.iter().position(|j| j.id == id))
        .or_else(|| longest_job(jobs, input.now));
    let steps_of = pick.map_or(&[][..], |k| jobs[k].steps.as_slice());
    let step_rows = if input.all_steps {
        steps_of.len()
    } else {
        steps_of.len().min(TOP_STEPS)
    };
    // step の欄に要る高さ（頭と、少なくとも 3 行）を残し、job の行の数を決める。
    let steps_need = 34.0 + STEP_ROW * step_rows.clamp(1, 3) as f32;
    let jobs_room = bottom - y - 22.0 - 22.0 - steps_need;
    let job_cap = ((jobs_room / JOB_ROW).floor() as usize).max(3);
    let (job_shown, job_more) = if order.len() > job_cap {
        (job_cap - 1, order.len() - (job_cap - 1))
    } else {
        (order.len(), 0)
    };
    out.texts.push(text(
        pos2(left, y + 8.0),
        Align2::LEFT_CENTER,
        lang.f("jobs-head", &[("n", jobs.len().into())]),
        12.0,
        theme::MUTE,
    ));
    let name_w = (pw * 0.26).clamp(90.0, 150.0);
    let right_w = 118.0;
    let lx = left + name_w + 8.0;
    let lw = (inner - name_w - 8.0 - right_w - 8.0).max(20.0);
    let (from, to) = scale(attempt, input.now);
    let span = (to - from) as f32;
    let x_of = |t: i64| lx + lw * ((t - from) as f32 / span).clamp(0.0, 1.0);
    let rows_top = y + 22.0;
    let rows_h = JOB_ROW * (job_shown + usize::from(job_more > 0)) as f32;
    // 時の目盛り（job の行の上に淡い線、下に試みの始まりからの長さ）。
    let step = TICK_STEPS
        .into_iter()
        .find(|&s| lw * s as f32 / span >= TICK_GAP)
        .unwrap_or(21_600);
    let mut tick = 0;
    while tick <= to - from {
        let x = x_of(from + tick);
        out.scene.instances.push(Instance::segment(
            pos2(x, rows_top),
            pos2(x, rows_top + rows_h),
            1.0,
            [1.0; 3],
            0.06,
            1.0,
        ));
        out.texts.push(text(
            pos2(x, rows_top + rows_h + 10.0),
            Align2::CENTER_CENTER,
            tick_text(tick, lang),
            10.0,
            theme::MUTE,
        ));
        tick += step;
    }
    for (n, &k) in order.iter().take(job_shown).enumerate() {
        let job = &jobs[k];
        let ry = rows_top + JOB_ROW * n as f32;
        let row = Rect::from_min_size(pos2(left - 8.0, ry), vec2(inner + 16.0, JOB_ROW));
        if pick == Some(k) {
            out.scene.instances.push(Instance::shape(
                Kind::Bar,
                row.shrink2(vec2(0.0, 2.0)),
                6.0,
                theme::RUN,
                0.1,
                0.6,
            ));
        }
        out.hits.push(Hit {
            rect: row,
            target: Target::Job(job.id),
        });
        job_row(
            &mut out,
            job,
            input.now,
            ry,
            left,
            name_w,
            (lx, lw),
            &x_of,
            lang,
        );
    }
    if job_more > 0 {
        out.texts.push(text(
            pos2(left, rows_top + JOB_ROW * job_shown as f32 + JOB_ROW / 2.0),
            Align2::LEFT_CENTER,
            lang.f("more-items", &[("n", job_more.into())]),
            12.0,
            theme::MUTE,
        ));
    }

    // ---- step ----
    let sy = rows_top + rows_h + 34.0;
    let Some(k) = pick else {
        return out;
    };
    let job = &jobs[k];
    let how = lang.t(if input.all_steps {
        "steps-run-order"
    } else {
        "steps-longest"
    });
    out.texts.push(text(
        pos2(left, sy),
        Align2::LEFT_CENTER,
        fit(
            &lang.f(
                "steps-head",
                &[("job", job.name.as_str().into()), ("how", how.into())],
            ),
            12.0,
            inner - 80.0,
        ),
        12.0,
        theme::MUTE,
    ));
    if job.steps.is_empty() {
        out.texts.push(text(
            pos2(left, sy + 26.0),
            Align2::LEFT_CENTER,
            lang.t("no-steps"),
            12.0,
            theme::MUTE,
        ));
        return out;
    }
    let toggle = Rect::from_min_size(pos2(rect.max.x - PAD - 72.0, sy - 12.0), vec2(72.0, 24.0));
    out.texts.push(text(
        toggle.right_center() - vec2(4.0, 0.0),
        Align2::RIGHT_CENTER,
        lang.t(if input.all_steps {
            "steps-longest"
        } else {
            "all"
        }),
        12.0,
        theme::ACCENT,
    ));
    out.hits.push(Hit {
        rect: toggle,
        target: Target::Steps,
    });
    let list = if input.all_steps {
        step_order(&job.steps)
    } else {
        top_steps(&job.steps, TOP_STEPS)
    };
    let room = ((bottom - (sy + 16.0)) / STEP_ROW).floor().max(1.0) as usize;
    let (shown, more) = if list.len() > room {
        (room - 1, list.len() - (room - 1))
    } else {
        (list.len(), 0)
    };
    let longest = list
        .iter()
        .filter_map(|&s| step_seconds(&job.steps[s]))
        .max()
        .unwrap_or(0)
        .max(1);
    let bx = px + pw * 0.58;
    let bw_max = (rect.max.x - PAD - 64.0 - bx).max(20.0);
    for (n, &s) in list.iter().take(shown).enumerate() {
        let step = &job.steps[s];
        step_row(
            &mut out,
            step,
            sy + 16.0 + STEP_ROW * n as f32,
            left,
            (bx, bw_max),
            longest,
            pw,
            lang,
        );
    }
    if more > 0 {
        out.texts.push(text(
            pos2(left, sy + 16.0 + STEP_ROW * shown as f32 + STEP_ROW / 2.0),
            Align2::LEFT_CENTER,
            lang.f("more-items", &[("n", more.into())]),
            12.0,
            theme::MUTE,
        ));
    }
    out
}

/// job の 1 行: 名・小さな帯・待ちと長さ。
#[allow(clippy::too_many_arguments)]
fn job_row(
    out: &mut Placed,
    job: &JobRow,
    now: i64,
    ry: f32,
    left: f32,
    name_w: f32,
    (lx, lw): (f32, f32),
    x_of: &impl Fn(i64) -> f32,
    lang: Lang,
) {
    let mid = ry + JOB_ROW / 2.0;
    let right = left + name_w + 8.0 + lw + 8.0 + 118.0;
    let carried = job.carried_over;
    out.texts.push(text(
        pos2(left, mid),
        Align2::LEFT_CENTER,
        fit(&job.name, 13.0, name_w),
        13.0,
        if carried { theme::MUTE } else { theme::FG },
    ));
    let length = job_seconds(job, now);
    let length_text = length.map_or_else(|| "—".to_owned(), |d| lang.duration(d));
    let length_w = estimate_width(&length_text, 11.0);
    out.texts.push(text(
        pos2(right, mid),
        Align2::RIGHT_CENTER,
        length_text,
        11.0,
        if carried {
            theme::MUTE.gamma_multiply(0.6)
        } else {
            theme::MUTE
        },
    ));
    if carried {
        out.texts.push(text(
            pos2(lx, mid),
            Align2::LEFT_CENTER,
            lang.t("carried-over"),
            11.0,
            theme::MUTE.gamma_multiply(0.6),
        ));
        return;
    }
    if let Some(w) = job.wait_seconds.filter(|&w| w > 0) {
        out.texts.push(text(
            pos2(right - length_w - 8.0, mid),
            Align2::RIGHT_CENTER,
            lang.f("wait-of", &[("d", lang.duration(w).into())]),
            11.0,
            if w >= 30 { theme::AMBER } else { theme::MUTE },
        ));
    }
    let y = mid - BAR / 2.0;
    let queued = job.queued_at.map(|t| t.unix_timestamp());
    let started = job.started_at.map(|t| t.unix_timestamp());
    let finished = job.finished_at.map(|t| t.unix_timestamp());
    if queued.is_none() && started.is_none() {
        out.texts.push(text(
            pos2(lx, mid),
            Align2::LEFT_CENTER,
            lang.t(result_key_job(job)),
            11.0,
            theme::MUTE,
        ));
        return;
    }
    // 待ち（runner を待ち始めてから、動き出すか今まで）。
    if let Some(q) = queued {
        let until = started.unwrap_or(now);
        let (a, b) = (x_of(q), x_of(until));
        if b - a >= 1.0 {
            let rect = Rect::from_min_max(pos2(a, y), pos2(b.max(a + BAR), y + BAR));
            out.scene.instances.push(Instance::shape(
                Kind::Wait,
                rect,
                BAR / 2.0,
                theme::WAIT,
                1.0,
                1.0,
            ));
        }
    }
    let Some(s) = started else {
        return;
    };
    let x0 = x_of(s).min(lx + lw - BAR);
    let x1 = x_of(finished.unwrap_or(now));
    let tube = Rect::from_min_size(pos2(x0, y), vec2((x1 - x0).max(BAR), BAR));
    let conclusion = job.conclusion.as_deref();
    let (kind, color, emit) = if failed(conclusion) {
        (Kind::Fail, theme::FAIL, 1.3)
    } else if matches!(conclusion, Some("cancelled" | "skipped")) {
        (Kind::Bar, GREY, 0.8)
    } else {
        (Kind::Bar, theme::RUN, 1.15)
    };
    out.scene
        .instances
        .push(Instance::shape(kind, tube, BAR / 2.0, color, 1.0, emit));
    if kind == Kind::Fail {
        out.texts.push(text(
            pos2(tube.max.x + 4.0, mid),
            Align2::LEFT_CENTER,
            "×",
            BAR + 3.0,
            theme::RED,
        ));
    }
}

/// 動かなかった job の字の名。
fn result_key_job(job: &JobRow) -> &'static str {
    match job.conclusion.as_deref() {
        Some("skipped") => "result-skipped",
        Some("cancelled") => "result-cancelled",
        Some(_) => "result-not-run",
        None => "result-queued",
    }
}

/// step の 1 行: 名・帯・長さ。
#[allow(clippy::too_many_arguments)]
fn step_row(
    out: &mut Placed,
    step: &StepRow,
    ry: f32,
    left: f32,
    (bx, bw_max): (f32, f32),
    longest: i64,
    pw: f32,
    lang: Lang,
) {
    let mid = ry + STEP_ROW / 2.0;
    let seconds = step_seconds(step);
    out.texts.push(text(
        pos2(left, mid),
        Align2::LEFT_CENTER,
        fit(&step.name, 12.0, pw * 0.52),
        12.0,
        if seconds.is_some() {
            theme::FG
        } else {
            theme::MUTE
        },
    ));
    let Some(d) = seconds else {
        out.texts.push(text(
            pos2(bx, mid),
            Align2::LEFT_CENTER,
            "—",
            11.0,
            theme::MUTE,
        ));
        return;
    };
    let h = 8.0;
    let width = (bw_max * d as f32 / longest as f32).max(h);
    let bar = Rect::from_min_size(pos2(bx, mid - h / 2.0), vec2(width, h));
    let (kind, color) = if failed(step.conclusion.as_deref()) {
        (Kind::Fail, theme::FAIL)
    } else {
        (Kind::Bar, theme::RUN)
    };
    out.scene
        .instances
        .push(Instance::shape(kind, bar, h / 2.0, color, 1.0, 0.95));
    let mut label = lang.duration(d);
    if kind == Kind::Fail {
        label = format!("× {label}");
    }
    out.texts.push(text(
        pos2(bar.max.x + 8.0, mid),
        Align2::LEFT_CENTER,
        label,
        11.0,
        if kind == Kind::Fail {
            theme::RED
        } else {
            theme::MUTE
        },
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 長い字は終わりを縮める() {
        assert_eq!(fit("build", 10.0, 100.0), "build");
        let short = fit("Run actions/setup-node with a long name", 10.0, 60.0);
        assert!(short.ends_with('…'), "{short}");
        assert!(estimate_width(&short, 10.0) <= 60.0, "{short}");
    }

    #[test]
    fn 目盛りの字() {
        assert_eq!(tick_text(0, Lang::Ja), "0分");
        assert_eq!(tick_text(30, Lang::Ja), "30秒");
        assert_eq!(tick_text(120, Lang::Ja), "2分");
        assert_eq!(tick_text(7200, Lang::Ja), "2時間");
        assert_eq!(tick_text(30, Lang::En), "30s");
        assert_eq!(tick_text(7200, Lang::En), "2h");
    }

    #[test]
    fn 重ねる時は_板の左で切り_右の物は捨てる() {
        let mut scene = Scene::default();
        let tube = |x: f32, w: f32| {
            Instance::shape(
                Kind::Bar,
                Rect::from_min_size(pos2(x, 10.0), vec2(w, 10.0)),
                5.0,
                theme::RUN,
                1.0,
                1.0,
            )
        };
        scene.instances.push(tube(10.0, 50.0));
        scene.instances.push(tube(90.0, 50.0));
        scene.instances.push(tube(120.0, 10.0));
        scene.instances.push(Instance::segment(
            pos2(0.0, 5.0),
            pos2(200.0, 5.0),
            1.0,
            [1.0; 3],
            0.1,
            1.0,
        ));
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(200.0, 100.0));
        let panel = Rect::from_min_max(pos2(100.0, 20.0), pos2(190.0, 90.0));
        cover(&mut scene, screen, panel);
        let rects: Vec<[f32; 4]> = scene.instances.iter().map(|i| i.rect).collect();
        assert_eq!(rects[0], [10.0, 10.0, 50.0, 10.0]);
        assert_eq!(rects[1], [90.0, 10.0, 10.0, 10.0]);
        assert_eq!(scene.instances[1].round, 5.0);
        assert_eq!(rects[2], [0.0, 5.0, 100.0, 5.0]);
        // 暗くする面 3 つ（板の左・上・下）。
        assert_eq!(rects.len(), 6);
        assert!(
            scene.instances[3..]
                .iter()
                .all(|i| i.alpha == DIM && i.emit == 0.0)
        );
    }
}
