//! URL の `#` の引数（`view=timeline&repo=&workflow=&result=&from=&to=&span=&run=&lang=`。移りの画面は `days=` も）を読む・書く
//! 純な関数。
//!
//! - [`parse`] は読む。読めない値（形の違う repo・workflow、知らない結果・言葉、読めない時刻、`from` が `to` より後）は、無い物と見る。
//! - [`format`] は書く。移りの画面では、窓（`from`・`to`）・幅（`span`）・`run` を書かない。窓が無ければ（今に付いて動く窓）、`from`・`to` を
//!   書かず、幅が既定の 6 時間でなければ `span` を書く（窓が在れば `span` は書かない。読む時も `from`・`to` が先）。移りの画面
//!   だけ、日数が既定の 7 日でなければ `days` を書く（帯の画面では書かない）。
//! - 値は、英数字と `-`・`.`・`_`・`~`・`/`・`:` のほかを、UTF-8 の byte ごとに `%XX` にして書き（[`encode`]）、読む時に戻す
//!   （[`decode`]。戻せない値は無い物と見る）。だから workflow の path に空白・`&`・`+`・日本語などが在っても、書いて読むと同じ。
//! - [`pushes`] は、書き替える時に、戻るの履歴を増やすか（見方・絞り・幅・run・言葉が替わった時。窓だけが替わった時は増やさない）。
//!   だから、幅の札を押した時と、札の幅から窓を動かした初めの 1 回（`span` が消える）は、履歴を増やす。
use stopwatch_view_core::timeline::{
    DEFAULT_WINDOW_SECONDS, parse_rfc3339, rfc3339, span_code, span_seconds,
};
use stopwatch_view_core::trends::{DEFAULT_TREND_DAYS, TREND_DAYS};

use crate::View;
use crate::filter::{Outcome, workflow_name};
use crate::i18n::Lang;

/// `#` の引数を読んだ物。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params {
    pub view: View,
    pub repo: Option<String>,
    /// workflow の file の path（`.github/workflows/build.yml`）。
    pub workflow: Option<String>,
    pub result: Option<Outcome>,
    /// 窓（UNIX の秒。初めが終わりより前）。
    pub window: Option<(i64, i64)>,
    /// 今に付いて動く窓の長さ（秒。幅の札の長さ [`stopwatch_view_core::timeline::SPANS`] のうち、既定の 6 時間でない物だけ）。
    /// 窓が在る時は見ない。
    pub span: Option<i64>,
    /// 移りの画面の日数（[`TREND_DAYS`] のうち、既定の 7 日でない物だけ）。
    pub days: Option<i64>,
    pub run: Option<i64>,
    pub lang: Option<Lang>,
}

/// repo の名の形（`<owner>/<name>`。英数字と `.`・`_`・`-`）。
pub fn repo_name(text: &str) -> bool {
    let ok = |s: &str| {
        !s.is_empty()
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    };
    text.split_once('/').is_some_and(|(o, n)| ok(o) && ok(n))
}

/// 値を `#` に書ける字にする（英数字と `-`・`.`・`_`・`~`・`/`・`:` のほかは、UTF-8 の byte ごとに `%XX`）。
pub fn encode(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~' | b'/' | b':') {
            out.push(char::from(b));
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// [`encode`] した値を戻す（`+` は `+` のまま）。`%` の後が 16 進の 2 字でない・UTF-8 でない値は無い。
pub fn decode(value: &str) -> Option<String> {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut k = 0;
    while k < bytes.len() {
        if bytes[k] == b'%' {
            let hex = std::str::from_utf8(bytes.get(k + 1..k + 3)?).ok()?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            k += 3;
        } else {
            out.push(bytes[k]);
            k += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// `hash`（`#` は在っても無くてもよい）を読む。値は戻してから確かめる。
pub fn parse(hash: &str) -> Params {
    let mut p = Params::default();
    let (mut from, mut to) = (None, None);
    for (key, value) in hash
        .trim_start_matches('#')
        .split('&')
        .filter_map(|p| p.split_once('='))
    {
        let Some(value) = decode(value) else {
            continue;
        };
        let value = value.as_str();
        match key {
            "view" if value == "trends" => p.view = View::Trends,
            "repo" if repo_name(value) => p.repo = Some(value.to_owned()),
            "workflow" if workflow_name(value) => p.workflow = Some(value.to_owned()),
            "result" => p.result = Outcome::parse(value),
            "from" => from = parse_rfc3339(value),
            "to" => to = parse_rfc3339(value),
            // 既定の 6 時間は、書かない時と同じ（無い）と読む。
            "span" => p.span = span_seconds(value).filter(|s| *s != DEFAULT_WINDOW_SECONDS),
            // 既定の 7 日は、書かない時と同じ（無い）と読む。
            "days" => {
                p.days = value.parse::<i64>().ok().filter(|d| {
                    TREND_DAYS.contains(d) && *d != DEFAULT_TREND_DAYS && d.to_string() == value
                });
            }
            "run" => p.run = value.parse().ok(),
            "lang" => p.lang = Lang::parse(value),
            _ => {}
        }
    }
    p.window = match (from, to) {
        (Some(from), Some(to)) if from < to => Some((from, to)),
        _ => None,
    };
    p
}

/// `#` から後ろを書く。
pub fn format(p: &Params) -> String {
    let mut hash = format!("#view={}", p.view.name());
    let mut put = |key: &str, value: &str| {
        hash.push('&');
        hash.push_str(key);
        hash.push('=');
        hash.push_str(&encode(value));
    };
    if let Some(repo) = &p.repo {
        put("repo", repo);
    }
    if let Some(workflow) = &p.workflow {
        put("workflow", workflow);
    }
    if let Some(result) = p.result {
        put("result", result.code());
    }
    if p.view == View::Timeline {
        if let Some((from, to)) = p.window
            && let (Some(from), Some(to)) = (rfc3339(from), rfc3339(to))
        {
            put("from", &from);
            put("to", &to);
        } else if let Some(code) = p
            .span
            .filter(|s| *s != DEFAULT_WINDOW_SECONDS)
            .and_then(span_code)
        {
            put("span", code);
        }
        if let Some(run) = p.run {
            put("run", &run.to_string());
        }
    } else if let Some(days) = p
        .days
        .filter(|d| TREND_DAYS.contains(d) && *d != DEFAULT_TREND_DAYS)
    {
        put("days", &days.to_string());
    }
    if let Some(lang) = p.lang {
        put("lang", lang.code());
    }
    hash
}

/// `old` から `new` へ書き替える時に、戻るの履歴を増やすか（窓のほかが替わった時）。
pub fn pushes(old: &str, new: &str) -> bool {
    let strip = |h: &str| Params {
        window: None,
        ..parse(h)
    };
    strip(old) != strip(new)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FROM: i64 = 1_797_465_600; // 2026-12-17T00:00:00Z

    #[test]
    fn 書いて読むと同じ() {
        let all = Params {
            view: View::Timeline,
            repo: Some("example/alpha".to_owned()),
            workflow: Some(".github/workflows/build.yml".to_owned()),
            result: Some(Outcome::Failure),
            window: Some((FROM, FROM + 3600)),
            span: None,
            days: None,
            run: Some(42),
            lang: Some(Lang::En),
        };
        let hash = format(&all);
        assert_eq!(
            hash,
            "#view=timeline&repo=example/alpha&workflow=.github/workflows/build.yml&result=failure\
             &from=2026-12-17T00:00:00Z&to=2026-12-17T01:00:00Z&run=42&lang=en"
        );
        assert_eq!(parse(&hash), all);
        for p in [
            Params::default(),
            Params {
                view: View::Trends,
                repo: Some("example/beta".to_owned()),
                lang: Some(Lang::Ja),
                ..Params::default()
            },
        ] {
            assert_eq!(parse(&format(&p)), p);
        }
        assert_eq!(format(&Params::default()), "#view=timeline");
    }

    #[test]
    fn 日数は札の日数だけを_移りの画面で書く() {
        for days in [14, 30, 90] {
            let p = Params {
                view: View::Trends,
                days: Some(days),
                ..Params::default()
            };
            let hash = format(&p);
            assert_eq!(hash, format!("#view=trends&days={days}"));
            assert_eq!(parse(&hash), p);
        }
        // 既定の 7 日は書かない。帯の画面では書かない。
        let week = Params {
            view: View::Trends,
            days: Some(7),
            ..Params::default()
        };
        assert_eq!(format(&week), "#view=trends");
        assert_eq!(parse("#view=trends&days=7").days, None);
        let timeline = Params {
            days: Some(30),
            ..Params::default()
        };
        assert_eq!(format(&timeline), "#view=timeline");
        // 札に無い日数・字は読まない。
        for bad in ["8", "31", "+30", "030", "30d", ""] {
            assert_eq!(
                parse(&format!("#view=trends&days={bad}")).days,
                None,
                "{bad}"
            );
        }
        // 日数が替われば履歴を増やす。
        assert!(pushes("#view=trends", "#view=trends&days=30"));
    }

    #[test]
    fn 幅は札の長さだけを_窓の無い帯の画面で書く() {
        for (code, seconds) in [("1h", 3600), ("24h", 86_400), ("7d", 7 * 86_400)] {
            let p = Params {
                span: Some(seconds),
                ..Params::default()
            };
            let hash = format(&p);
            assert_eq!(hash, format!("#view=timeline&span={code}"));
            assert_eq!(parse(&hash), p);
        }
        // 既定の 6 時間は書かない（読めば 6 時間）。
        let six = Params {
            span: Some(6 * 3600),
            ..Params::default()
        };
        assert_eq!(format(&six), "#view=timeline");
        assert_eq!(parse("#span=6h").span, None);
        // 窓が在れば幅は書かない。移りの画面でも書かない。
        let windowed = Params {
            window: Some((FROM, FROM + 60)),
            span: Some(86_400),
            ..Params::default()
        };
        assert!(!format(&windowed).contains("span"));
        let trends = Params {
            view: View::Trends,
            span: Some(86_400),
            ..Params::default()
        };
        assert_eq!(format(&trends), "#view=trends");
        // 札に無い長さ・字は読まない。
        for bad in ["2h", "24", "7D", "", "%32%34h"] {
            let want = (bad == "%32%34h").then_some(86_400);
            assert_eq!(parse(&format!("#span={bad}")).span, want, "{bad}");
        }
    }

    #[test]
    fn workflow_の_path_は字を_xx_にして書き_読むと同じ() {
        for (path, written) in [
            ("ci build.yml", "ci%20build.yml"),
            ("a&b.yml", "a%26b.yml"),
            ("日本.yml", "%E6%97%A5%E6%9C%AC.yml"),
            ("+x.yml", "%2Bx.yml"),
            ("a=b%.yml", "a%3Db%25.yml"),
        ] {
            let p = Params {
                workflow: Some(format!(".github/workflows/{path}")),
                ..Params::default()
            };
            let hash = format(&p);
            assert_eq!(
                hash,
                format!("#view=timeline&workflow=.github/workflows/{written}")
            );
            assert_eq!(parse(&hash), p, "{path}");
        }
        // ブラウザが日本語を %XX にしない時（手で書いた `#`）も読む。`+` は空白にしない。
        assert_eq!(
            parse("#workflow=日本 a+b.yml").workflow.as_deref(),
            Some("日本 a+b.yml")
        );
        // 戻せない値と、制御の字は読まない。
        for bad in ["%", "%4", "%zz", "%FF", "%0A", ""] {
            assert_eq!(parse(&format!("#workflow={bad}")).workflow, None, "{bad}");
        }
    }

    #[test]
    fn 移りの画面では窓と_run_を書かない() {
        let p = Params {
            view: View::Trends,
            window: Some((FROM, FROM + 60)),
            run: Some(1),
            workflow: Some(".github/workflows/lint.yml".to_owned()),
            ..Params::default()
        };
        assert_eq!(
            format(&p),
            "#view=trends&workflow=.github/workflows/lint.yml"
        );
    }

    #[test]
    fn 読めない値は無い物と見る() {
        let p = parse(
            "#view=list&repo=a b&workflow=%E3&result=skipped&from=きのう&to=2026-12-17T00:00:00Z\
             &run=x&lang=fr&other=1",
        );
        assert_eq!(p, Params::default());
        // 初めが終わりより後の窓も読まない。
        let p = parse("from=2026-12-17T01:00:00Z&to=2026-12-17T00:00:00Z");
        assert_eq!(p.window, None);
        assert_eq!(parse(""), Params::default());
        assert_eq!(parse("#"), Params::default());
    }

    #[test]
    fn 窓だけが替われば履歴を増やさず_ほかが替われば増やす() {
        let a = "#view=timeline&from=2026-12-17T00:00:00Z&to=2026-12-17T01:00:00Z";
        let b = "#view=timeline&from=2026-12-17T00:10:00Z&to=2026-12-17T01:10:00Z";
        assert!(!pushes(a, b));
        assert!(!pushes("#view=timeline", a));
        assert!(pushes(a, "#view=trends"));
        assert!(pushes("#view=timeline", "#view=timeline&run=1"));
        assert!(pushes("#view=timeline", "#view=timeline&result=success"));
        assert!(pushes("#view=timeline", "#view=timeline&lang=en"));
        assert!(!pushes("", "#view=timeline"));
        // 幅が替われば増やす（札を押した時と、札の幅から窓を動かした初めの 1 回）。
        assert!(pushes("#view=timeline", "#view=timeline&span=24h"));
        assert!(pushes("#view=timeline&span=24h", "#view=timeline&span=7d"));
        assert!(pushes("#view=timeline&span=24h", a));
        assert!(!pushes("#view=timeline&span=6h", "#view=timeline"));
    }
}
