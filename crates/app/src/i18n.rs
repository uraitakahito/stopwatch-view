//! 画面の字の言葉（日本語と英語）。字は Fluent の file（`locales/<言葉>/main.ftl`）に置き、build の時に埋め込む。
//!
//! - [`Lang`] は、言葉。URL の `#` の `lang=`（[`Lang::parse`]）か、ブラウザの言葉（[`Lang::from_browser`]。`ja` で始まれば日本語、
//!   ほかは英語）で決める。
//! - [`Lang::t`]・[`Lang::f`] は、字の名から字を引く（引数は [`Lang::f`]）。無い名は、名をそのまま返す（試験が、どちらの file にも
//!   同じ名が在ることを見る）。
//! - [`Lang::duration`] は、長さの字（`1分14秒`・`1m 14s`）。秒・分・時の分け方は芯（[`duration_parts`]）。
//!
//! 字の中の引数の前後に、Fluent が既定で入れる向きの印（U+2068・U+2069）は入れない（egui は、それを描けない字として描く）。
use std::sync::OnceLock;

use fluent_bundle::concurrent::FluentBundle;
use fluent_bundle::{FluentArgs, FluentResource, FluentValue};
use stopwatch_view_core::timeline::{Duration, duration_parts};

/// 言葉。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Lang {
    #[default]
    Ja,
    En,
}

/// 埋め込む字の file。
const JA: &str = include_str!("../locales/ja/main.ftl");
const EN: &str = include_str!("../locales/en/main.ftl");

/// 言葉ごとの、字の束（初めて引いた時に 1 度作る）。
struct Bundles {
    ja: FluentBundle<FluentResource>,
    en: FluentBundle<FluentResource>,
}

fn bundle(code: &str, source: &str) -> FluentBundle<FluentResource> {
    let id = code.parse().expect("言葉の名");
    let mut bundle = FluentBundle::new_concurrent(vec![id]);
    bundle.set_use_isolating(false);
    // 埋め込む file の形の誤りは、試験（`どちらの_file_も読め_同じ名を持つ`）が見る。
    let resource = FluentResource::try_new(source.to_owned()).unwrap_or_else(|(r, _)| r);
    bundle.add_resource_overriding(resource);
    bundle
}

fn bundles() -> &'static Bundles {
    static BUNDLES: OnceLock<Bundles> = OnceLock::new();
    BUNDLES.get_or_init(|| Bundles {
        ja: bundle("ja", JA),
        en: bundle("en", EN),
    })
}

impl Lang {
    /// URL の `#` の `lang=` の字。
    pub fn code(self) -> &'static str {
        match self {
            Self::Ja => "ja",
            Self::En => "en",
        }
    }

    /// `lang=` の字を読む（`ja`・`en` のほかは無い）。
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "ja" => Some(Self::Ja),
            "en" => Some(Self::En),
            _ => None,
        }
    }

    /// ブラウザの言葉（`navigator.language`）: `ja` で始まれば日本語、ほかは英語。
    pub fn from_browser(tag: &str) -> Self {
        if tag.to_ascii_lowercase().starts_with("ja") {
            Self::Ja
        } else {
            Self::En
        }
    }

    /// もう一方の言葉。
    pub fn other(self) -> Self {
        match self {
            Self::Ja => Self::En,
            Self::En => Self::Ja,
        }
    }

    /// 名 `id` の字。
    pub fn t(self, id: &str) -> String {
        self.format(id, None)
    }

    /// 名 `id` の字（引数を埋める）。
    pub fn f<'a>(self, id: &str, args: &[(&str, FluentValue<'a>)]) -> String {
        let mut fluent = FluentArgs::new();
        for (name, value) in args {
            fluent.set(*name, value.clone());
        }
        self.format(id, Some(&fluent))
    }

    fn format(self, id: &str, args: Option<&FluentArgs<'_>>) -> String {
        let b = bundles();
        let bundle = match self {
            Self::Ja => &b.ja,
            Self::En => &b.en,
        };
        let Some(pattern) = bundle.get_message(id).and_then(|m| m.value()) else {
            return id.to_owned();
        };
        let mut errors = Vec::new();
        bundle
            .format_pattern(pattern, args, &mut errors)
            .into_owned()
    }

    /// 長さの字（`18秒`・`2分38秒`・`1時間05分`、`18s`・`2m 38s`・`1h 5m`）。負の値は 0 秒。
    pub fn duration(self, seconds: i64) -> String {
        let pad = |n: i64| format!("{n:02}");
        match duration_parts(seconds) {
            Duration::Seconds(s) => self.f("duration-s", &[("s", s.into())]),
            Duration::Minutes(m, s) => self.f(
                "duration-ms",
                &[("m", m.into()), ("s", s.into()), ("ss", pad(s).into())],
            ),
            Duration::Hours(h, m) => self.f(
                "duration-hm",
                &[("h", h.into()), ("m", m.into()), ("mm", pad(m).into())],
            ),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// file の中の、字の名（行の頭の `名 =`）。
    fn ids(source: &str) -> Vec<&str> {
        let mut ids: Vec<&str> = source
            .lines()
            .filter(|l| !l.starts_with([' ', '#', '*', '[']) && l.contains(" ="))
            .filter_map(|l| l.split_once(" =").map(|(id, _)| id.trim()))
            .collect();
        ids.sort_unstable();
        ids
    }

    #[test]
    fn どちらの_file_も読め_同じ名を持つ() {
        for source in [JA, EN] {
            if let Err((_, errors)) = FluentResource::try_new(source.to_owned()) {
                panic!("{errors:?}");
            }
        }
        assert_eq!(ids(JA), ids(EN));
        assert!(ids(JA).len() > 50);
    }

    #[test]
    fn 引数を埋め_向きの印を入れず_無い名は名を返す() {
        assert_eq!(
            Lang::Ja.f("failed", &[("why", "x".into())]),
            "読めません: x"
        );
        assert_eq!(
            Lang::En.f("failed", &[("why", "x".into())]),
            "Can't read: x"
        );
        assert_eq!(Lang::En.t("no-such-name"), "no-such-name");
    }

    #[test]
    fn 長さの字() {
        for (s, ja, en) in [
            (18, "18秒", "18s"),
            (74, "1分14秒", "1m 14s"),
            (908, "15分08秒", "15m 8s"),
            (2 * 3600 + 5 * 60 + 9, "2時間05分", "2h 5m"),
            (-3, "0秒", "0s"),
        ] {
            assert_eq!(Lang::Ja.duration(s), ja);
            assert_eq!(Lang::En.duration(s), en);
        }
    }

    #[test]
    fn 数の言い方は英語で単数と複数を分ける() {
        assert_eq!(Lang::En.f("runs-count", &[("n", 1.into())]), "1 run");
        assert_eq!(Lang::En.f("runs-count", &[("n", 3.into())]), "3 runs");
        assert_eq!(Lang::Ja.f("runs-count", &[("n", 3.into())]), "3 本");
    }

    #[test]
    fn 言葉はブラウザの言葉から決め_lang_の字を読む() {
        assert_eq!(Lang::from_browser("ja-JP"), Lang::Ja);
        assert_eq!(Lang::from_browser("JA"), Lang::Ja);
        assert_eq!(Lang::from_browser("en-US"), Lang::En);
        assert_eq!(Lang::from_browser("fr"), Lang::En);
        assert_eq!(Lang::from_browser(""), Lang::En);
        assert_eq!(Lang::parse("en"), Some(Lang::En));
        assert_eq!(Lang::parse("EN"), None);
        assert_eq!(Lang::Ja.other(), Lang::En);
    }
}
