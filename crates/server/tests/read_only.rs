//! server は actions-stopwatch を読むだけ: 呼ぶ側の crate（`crates/actions-stopwatch-client/`）の操作のうち、読む物
//! （[`ALLOWED`]）のほかを、server の code（`src/` の下の `*.rs`）が呼んでいないかを、字で見る。
//!
//! 操作の名は、生成した crate の `src/operation/` の file の名（`put_repo.rs` など）から取る。だから、actions-stopwatch のバージョンを上げて
//! 書く操作が増えても、ここを書き換えずに当たる。見るのは、client の操作を作る呼び出し（`.put_repo(`）と、操作の module の
//! 名指し（`put_repo::`）。字で見るだけなので、別の名で包んだ呼び出しは見えない（そういう包みを書かない）。
// 試験の道具は同期で書く（clippy.toml の断りを外す）。
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};

/// server が呼んでよい操作（読むだけの物）。
const ALLOWED: [&str; 6] = [
    "get_health",
    "list_repos",
    "list_runs",
    "get_run",
    "list_run_timelines",
    "get_collector_state",
];

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// 生成した crate の操作の名（`src/operation/<名>.rs`）。
fn operations() -> Vec<String> {
    let dir =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../actions-stopwatch-client/src/operation");
    let mut names: Vec<String> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|e| e == "rs"))
        .map(|path| path.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// `text` の中の、呼んでよい操作のほかの呼び出しの行（`<行の番号>: <行>`）。
fn hits(text: &str, operations: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for name in operations.iter().filter(|n| !ALLOWED.contains(&n.as_str())) {
        for (n, line) in text.lines().enumerate() {
            if line.contains(&format!(".{name}(")) || line.contains(&format!("{name}::")) {
                found.push(format!("{}: {}", n + 1, line.trim()));
            }
        }
    }
    found
}

#[test]
fn server_は読む操作のほかを呼ばない() {
    let operations = operations();
    // 書く操作と、使わない読む操作が、ちゃんと名の一覧に在る（一覧の取り方が壊れていれば、何も見ずに通ってしまう）。
    for name in ["put_repo", "remove_repo", "list_collector_events"] {
        assert!(operations.contains(&name.to_owned()), "{operations:?}");
    }
    // 呼んでよい操作は、どれも在る名（名の書き違いで、許しが空振りしないため）。
    for name in ALLOWED {
        assert!(
            operations.contains(&name.to_owned()),
            "{name}: {operations:?}"
        );
    }
    let mut sources = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut sources,
    );
    assert!(sources.len() >= 5, "{sources:?}");
    let mut found = Vec::new();
    for path in &sources {
        let text = std::fs::read_to_string(path).unwrap();
        for hit in hits(&text, &operations) {
            found.push(format!("{}:{hit}", path.display()));
        }
    }
    assert!(
        found.is_empty(),
        "server が、読む操作のほかを呼んでいる:\n{}",
        found.join("\n")
    );
}

#[test]
fn 見張りは書く操作の呼び出しを当て_読む操作は当てない() {
    let operations = operations();
    for bad in [
        "self.client.put_repo().owner(\"example\").name(\"alpha\")",
        "        .remove_repo()",
        "use actions_stopwatch_client::operation::remove_repo::RemoveRepoOutput;",
        "let events = self.client.list_collector_events().send().await;",
    ] {
        assert_eq!(hits(bad, &operations).len(), 1, "{bad}");
    }
    for good in [
        "self.client.list_run_timelines().from(from)",
        "use actions_stopwatch_client::operation::get_run::GetRunOutput;",
        "// PutRepo・RemoveRepo は呼ばない",
    ] {
        assert!(hits(good, &operations).is_empty(), "{good}");
    }
}
