//! run の板（run 1 つを開いた所）の純な計算。時刻は UNIX の秒（i64）で受け渡す。
//!
//! - job の並び（[`job_order`]）: runner を待ち始めた時（無ければ動き出した時）の順。どちらも無い job は終わりに、id の順。
//! - 初めに step を出す job（[`longest_job`]）: いちばん長く動いた job（引き継いだだけの job は、ほかに無い時だけ）。
//! - step の並び（[`top_steps`]・[`step_order`]）: 長い順の上から n 個と、run の順（番号の順）。
//! - 控えた答えが古いか（[`outdated`]）: 終わっていない試み・job をまだ聞いていない試みが在る、または、時間の帯の行の方が
//!   試みが多いか、同じ試みを後に受け取っている（GitHub で流し直した）。
//! - 板の時の幅（[`scale`]）: 試みの始まりから、終わり（走っていれば今）まで。引き継いだだけの job は入れない
//!   （前の試みの時刻なので、入れると幅が前の試みまで延びる）。
use crate::api::{AttemptDetail, JobRow, RunAnswer, RunRow, StepRow};

/// job が動いた秒（動き出してから、終わりか今まで）。動き出していなければ無い。
pub fn job_seconds(job: &JobRow, now: i64) -> Option<i64> {
    let start = job.started_at?.unix_timestamp();
    let end = job.finished_at.map_or(now, |f| f.unix_timestamp());
    Some((end - start).max(0))
}

/// step が動いた秒。始まりか終わりが無ければ無い。
pub fn step_seconds(step: &StepRow) -> Option<i64> {
    Some(
        (step.finished_at? - step.started_at?)
            .whole_seconds()
            .max(0),
    )
}

/// job の始まり（runner を待ち始めた時。無ければ動き出した時）。
fn job_start(job: &JobRow) -> Option<i64> {
    job.queued_at.or(job.started_at).map(|t| t.unix_timestamp())
}

/// job を出す順の番号: 始まりの順（同じなら id の順）。始まりの無い job は終わりに、id の順。
pub fn job_order(jobs: &[JobRow]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..jobs.len()).collect();
    order.sort_by_key(|&k| {
        (
            job_start(&jobs[k]).is_none(),
            job_start(&jobs[k]),
            jobs[k].id,
        )
    });
    order
}

/// 初めに step を出す job の番号: いちばん長く動いた job（同じなら、出す順の早い物）。引き継いだだけの job は、ほかに
/// 動いた job が無い時だけ選ぶ。動いた job が 1 つも無ければ、出す順の初めの job。job が無ければ無い。
pub fn longest_job(jobs: &[JobRow], now: i64) -> Option<usize> {
    let order = job_order(jobs);
    let best = |carried: bool| {
        order
            .iter()
            .filter(|&&k| jobs[k].carried_over == carried)
            .filter_map(|&k| job_seconds(&jobs[k], now).map(|s| (s, k)))
            // 長い物。同じ長さなら、出す順の早い物（max_by_key は終わりの物を返すので、逆から見る）。
            .rev()
            .max_by_key(|(s, _)| *s)
            .map(|(_, k)| k)
    };
    best(false)
        .or_else(|| best(true))
        .or(order.first().copied())
}

/// 長い順の上から `n` 個の step の番号（同じ長さなら番号の順）。長さの分からない step は入れない。
pub fn top_steps(steps: &[StepRow], n: usize) -> Vec<usize> {
    let mut timed: Vec<(i64, u32, usize)> = steps
        .iter()
        .enumerate()
        .filter_map(|(k, s)| step_seconds(s).map(|d| (d, s.number, k)))
        .collect();
    timed.sort_by_key(|&(d, number, _)| (std::cmp::Reverse(d), number));
    timed.into_iter().take(n).map(|(_, _, k)| k).collect()
}

/// run の順（step の番号の順）の番号。
pub fn step_order(steps: &[StepRow]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..steps.len()).collect();
    order.sort_by_key(|&k| steps[k].number);
    order
}

/// 控えた run の答え `answer` が古いか（読み直すか）。`rows` は、時間の帯の答えの、同じ run の行（試みごと）。
/// 古いのは: 終わっていない試みか、job をまだ聞いていない試みが在る時と、行に、答えに無い試みか、答えの同じ試みより後に
/// GitHub から受け取った（`seenAt` が新しい）試みが在る時。
pub fn outdated(answer: &RunAnswer, rows: &[RunRow]) -> bool {
    let open = answer
        .attempts
        .iter()
        .any(|a| a.run.finished_at.is_none() || !a.run.jobs_known);
    let newer = rows.iter().filter(|r| r.id == answer.id).any(|row| {
        answer
            .attempts
            .iter()
            .find(|a| a.run.attempt == row.attempt)
            .is_none_or(|a| row.seen_at > a.run.seen_at)
    });
    open || newer
}

/// 板の時の幅（`from`・`to`。UNIX の秒）: 試みの始まりと、この試みの job の始まりの早い方から、試みの終わりと job の終わり
/// （走っていれば今）の遅い方まで。引き継いだだけの job は入れない。長さは少なくとも 1 秒。
pub fn scale(attempt: &AttemptDetail, now: i64) -> (i64, i64) {
    let run = &attempt.run;
    let mut from = run.queued_at.unix_timestamp();
    let mut to = run.finished_at.map_or(now, |f| f.unix_timestamp());
    for job in attempt.jobs.iter().filter(|j| !j.carried_over) {
        if let Some(start) = job_start(job) {
            from = from.min(start);
        }
        if job.started_at.is_some() || job.queued_at.is_some() {
            to = to.max(job.finished_at.map_or(now, |f| f.unix_timestamp()));
        }
    }
    (from, to.max(from + 1))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::RunRow;
    use time::OffsetDateTime;

    const T: i64 = 1_796_000_000;

    fn at(t: i64) -> OffsetDateTime {
        OffsetDateTime::from_unix_timestamp(T + t).unwrap()
    }

    /// `queued`（T からの秒）に待ち始め、`wait` 秒待ち、`run` 秒動いた job（`run` が無ければ動いている）。
    fn job(id: i64, queued: Option<i64>, wait: i64, run: Option<i64>) -> JobRow {
        let started = queued.map(|q| q + wait);
        JobRow {
            id,
            name: format!("job {id}"),
            status: if run.is_some() {
                "completed"
            } else {
                "in_progress"
            }
            .to_owned(),
            conclusion: run.map(|_| "success".to_owned()),
            carried_over: false,
            runner: None,
            queued_at: queued.map(at),
            started_at: started.map(at),
            finished_at: started.zip(run).map(|(s, r)| at(s + r)),
            wait_seconds: queued.map(|_| wait),
            steps: Vec::new(),
        }
    }

    fn step(number: u32, start: Option<i64>, seconds: i64) -> StepRow {
        StepRow {
            number,
            name: format!("step {number}"),
            status: "completed".to_owned(),
            conclusion: Some("success".to_owned()),
            started_at: start.map(at),
            finished_at: start.map(|s| at(s + seconds)),
        }
    }

    #[test]
    fn job_は始まりの順_始まりの無い_job_は終わりに() {
        let jobs = vec![
            job(3, Some(20), 0, Some(5)),
            job(1, None, 0, None),
            job(2, Some(10), 0, Some(5)),
            job(4, Some(10), 0, Some(5)),
        ];
        assert_eq!(job_order(&jobs), vec![2, 3, 0, 1]);
    }

    #[test]
    fn 初めに出す_job_は_いちばん長く動いた物_引き継いだ_job_は後回し() {
        let mut jobs = vec![
            job(1, Some(0), 5, Some(60)),
            job(2, Some(0), 5, Some(300)),
            job(3, Some(0), 5, Some(300)),
            job(4, Some(0), 5, None),
        ];
        // 動いている job は、今までの長さ。同じ長さなら、出す順の早い物。
        assert_eq!(longest_job(&jobs, T + 100), Some(1));
        assert_eq!(longest_job(&jobs, T + 1000), Some(3));
        jobs[1].carried_over = true;
        jobs[2].carried_over = true;
        jobs.truncate(3);
        assert_eq!(longest_job(&jobs, T + 100), Some(0));
        jobs[0].carried_over = true;
        assert_eq!(longest_job(&jobs, T + 100), Some(1));
        // 動いた job が無ければ、初めの job。
        let mut waiting = vec![job(9, Some(5), 0, None), job(8, Some(0), 0, None)];
        for j in &mut waiting {
            j.started_at = None;
        }
        assert_eq!(longest_job(&waiting, T), Some(1));
        assert_eq!(longest_job(&[], T), None);
    }

    #[test]
    fn step_は長い順の上から_n_個と_run_の順() {
        let steps = vec![
            step(1, Some(0), 3),
            step(2, Some(3), 40),
            step(3, None, 0),
            step(4, Some(43), 40),
            step(5, Some(83), 7),
        ];
        assert_eq!(step_seconds(&steps[1]), Some(40));
        assert_eq!(step_seconds(&steps[2]), None);
        assert_eq!(top_steps(&steps, 3), vec![1, 3, 4]);
        assert_eq!(top_steps(&steps, 8), vec![1, 3, 4, 0]);
        let mut shuffled = steps.clone();
        shuffled.reverse();
        assert_eq!(step_order(&shuffled), vec![4, 3, 2, 1, 0]);
    }

    fn attempt(jobs: Vec<JobRow>, finished: Option<i64>) -> AttemptDetail {
        AttemptDetail {
            run: RunRow {
                id: 1,
                attempt: 2,
                repo: "example/alpha".to_owned(),
                workflow: ".github/workflows/build.yml".to_owned(),
                run_number: 7,
                title: None,
                branch: None,
                event: "push".to_owned(),
                status: "completed".to_owned(),
                conclusion: Some("success".to_owned()),
                hit_time_limit: false,
                queued_at: at(0),
                started_at: Some(at(5)),
                finished_at: finished.map(at),
                seen_at: at(100),
                waiting: Vec::new(),
                running: Vec::new(),
                jobs_known: true,
                wait_seconds: Some(5),
                duration_seconds: finished,
                url: "https://github.com/example/alpha/actions/runs/1/attempts/2".to_owned(),
            },
            jobs,
        }
    }

    #[test]
    fn 控えた答えは_終わっていない_job_を聞いていない_流し直した時に古い() {
        let done = attempt(vec![job(6, Some(2), 3, Some(90))], Some(95));
        let answer = RunAnswer {
            id: 1,
            attempts: vec![done.clone()],
        };
        let row = done.run.clone();
        assert!(!outdated(&answer, &[]));
        assert!(!outdated(&answer, std::slice::from_ref(&row)));
        // ほかの run の行は見ない。
        let mut other = row.clone();
        other.id = 2;
        other.attempt = 3;
        assert!(!outdated(&answer, &[other]));
        // 行の方が、試みが多い・同じ試みを後に受け取っている。
        let mut rerun = row.clone();
        rerun.attempt = 3;
        assert!(outdated(&answer, &[row.clone(), rerun]));
        let mut seen = row.clone();
        seen.seen_at = at(200);
        assert!(outdated(&answer, &[seen]));
        // 終わっていない試み・job をまだ聞いていない試み。
        let mut open = answer.clone();
        open.attempts[0].run.finished_at = None;
        assert!(outdated(&open, &[]));
        let mut unknown = answer.clone();
        unknown.attempts[0].run.jobs_known = false;
        assert!(outdated(&unknown, &[]));
    }

    #[test]
    fn 時の幅は試みの始まりから終わりまで_引き継いだ_job_は入れない() {
        let mut old = job(5, Some(-3600), 0, Some(60));
        old.carried_over = true;
        let done = attempt(vec![old.clone(), job(6, Some(2), 3, Some(90))], Some(95));
        assert_eq!(scale(&done, T + 500), (T, T + 95));
        // 走っている試みは今まで。
        let open = attempt(vec![old, job(6, Some(2), 3, None)], None);
        assert_eq!(scale(&open, T + 500), (T, T + 500));
        // 長さは少なくとも 1 秒。
        assert_eq!(scale(&attempt(Vec::new(), Some(0)), T), (T, T + 1));
    }
}
