//! 絞り（上の段の札: repo・workflow・結果）。repo は server に聞く時に絞り（`/api/timelines?repo=`）、workflow と結果は画面が
//! 読んだ行から絞る（読み直さない）。移りの画面は、repo と workflow で札を絞る（結果では絞らない）。
//!
//! - [`Outcome`] は、結果の絞り（成功・失敗・取り消し・走っている）。失敗は、落ちた数と同じ `failure`・`timed_out`・
//!   `startup_failure`。走っているは、まだ終わっていない試み（待っている物も）。
//! - [`Filters::keeps`] は、行が、workflow と結果の絞りに合うか。
//! - [`counts`] は、一覧の選びごとの数（名の順）。
use std::collections::BTreeMap;

use stopwatch_view_core::api::RunRow;
use stopwatch_view_core::trends::failed;

/// 結果の絞り。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Outcome {
    Success,
    Failure,
    Cancelled,
    Running,
}

impl Outcome {
    /// 一覧に出す順。
    pub const ALL: [Self; 4] = [Self::Success, Self::Failure, Self::Cancelled, Self::Running];

    /// URL の `#` の `result=` の字。
    pub fn code(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::Failure => "failure",
            Self::Cancelled => "cancelled",
            Self::Running => "running",
        }
    }

    /// `result=` の字を読む。
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|o| o.code() == text)
    }

    /// 字の名（`locales/*/main.ftl`）。
    pub fn label(self) -> &'static str {
        match self {
            Self::Success => "result-success",
            Self::Failure => "result-failure",
            Self::Cancelled => "result-cancelled",
            Self::Running => "result-running",
        }
    }

    /// 試みの結果（`conclusion`。終わっていなければ無い）が、この絞りに合うか。
    pub fn keeps(self, conclusion: Option<&str>) -> bool {
        match self {
            Self::Success => conclusion == Some("success"),
            Self::Failure => failed(conclusion),
            Self::Cancelled => conclusion == Some("cancelled"),
            Self::Running => conclusion.is_none(),
        }
    }
}

/// 絞りの札。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Chip {
    Repo,
    Workflow,
    Result,
}

impl Chip {
    /// 上の段に並べる順（左から）。
    pub const ALL: [Self; 3] = [Self::Repo, Self::Workflow, Self::Result];

    /// `data-menu` の字。
    pub fn name(self) -> &'static str {
        match self {
            Self::Repo => "repo",
            Self::Workflow => "workflow",
            Self::Result => "result",
        }
    }
}

/// 画面が行から絞る物（workflow の file の path と、結果）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Filters {
    pub workflow: Option<String>,
    pub result: Option<Outcome>,
}

impl Filters {
    /// 行が絞りに合うか。
    pub fn keeps(&self, row: &RunRow) -> bool {
        self.workflow.as_ref().is_none_or(|w| &row.workflow == w)
            && self
                .result
                .is_none_or(|o| o.keeps(row.conclusion.as_deref()))
    }
}

/// workflow の file の path の形（英数字と `.`・`_`・`-`・`/`。空でない）。
pub fn workflow_name(text: &str) -> bool {
    !text.is_empty()
        && text
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'/'))
}

/// 一覧に出す、短い workflow の名（file の名）。
pub fn short(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

/// `keys` ごとの数（名の順）。
pub fn counts<K: Ord>(keys: impl IntoIterator<Item = K>) -> BTreeMap<K, usize> {
    let mut out = BTreeMap::new();
    for k in keys {
        *out.entry(k).or_insert(0) += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 結果の絞り() {
        assert!(Outcome::Success.keeps(Some("success")));
        for c in ["failure", "timed_out", "startup_failure"] {
            assert!(Outcome::Failure.keeps(Some(c)), "{c}");
        }
        assert!(!Outcome::Failure.keeps(Some("cancelled")));
        assert!(Outcome::Cancelled.keeps(Some("cancelled")));
        assert!(Outcome::Running.keeps(None));
        assert!(!Outcome::Running.keeps(Some("success")));
        for o in Outcome::ALL {
            assert_eq!(Outcome::parse(o.code()), Some(o));
        }
        assert_eq!(Outcome::parse("skipped"), None);
    }

    #[test]
    fn workflow_の名の形と数() {
        assert!(workflow_name(".github/workflows/build.yml"));
        assert!(workflow_name("dynamic/pages/pages-build-deployment"));
        assert!(!workflow_name(""));
        assert!(!workflow_name("a b"));
        assert!(!workflow_name("<x>"));
        assert_eq!(short(".github/workflows/build.yml"), "build.yml");
        let c = counts(["b", "a", "b"]);
        assert_eq!(c.into_iter().collect::<Vec<_>>(), vec![("a", 1), ("b", 2)]);
    }
}
