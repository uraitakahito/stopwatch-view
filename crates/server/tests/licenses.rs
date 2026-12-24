//! 画面と一緒に配る物の許しの文: `GET /licenses/<名>`。
//! - 決めた名だけを、folder（image では `/licenses`）から読んで返す。ほかの名・path の形の名は 404。
//! - file が無い時（image の外）も 404。
//! - text は `text/plain`、Rust の std の HTML は `text/html` で、画面より狭い CSP を付ける。
//! - アクセス制御の層（Host の確かめ・nosniff）は、このパスにも効く。
// 試験の folder を、同期の道具で作って片付ける（clippy.toml の頭のとおり、試験の file の頭で断りを外す）。
#![allow(clippy::disallowed_methods)]

mod common;

use std::path::PathBuf;

use axum::Router;
use axum::http::{StatusCode, header};
use common::{get, send, with_host};

/// 試験ごとの folder（終わると消す）。
struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!(
            "stopwatch-view-licenses-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn put(&self, name: &str, body: &str) {
        std::fs::write(self.0.join(name), body).unwrap();
    }

    fn app(&self) -> Router {
        common::app_with(stopwatch_view::Config {
            licenses_dir: self.0.clone(),
            ..stopwatch_view::Config::default()
        })
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

#[tokio::test]
async fn 画面の_crate_の一覧を_text_で返す() {
    let dir = Dir::new("web");
    dir.put(
        "stopwatch-view-web.third-party.txt",
        "Third-party licenses\n",
    );
    let (status, headers, body) = send(
        &dir.app(),
        get("/licenses/stopwatch-view-web.third-party.txt"),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body, "Third-party licenses\n");
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/plain; charset=utf-8"
    );
    assert_eq!(
        headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
        "nosniff"
    );
    assert!(headers.get(header::CONTENT_SECURITY_POLICY).is_none());
}

#[tokio::test]
async fn std_の_html_は_画面より狭い_csp_で返す() {
    let dir = Dir::new("std");
    dir.put("rust-std-COPYRIGHT.html", "<!DOCTYPE html><p>std</p>");
    let (status, headers, body) = send(&dir.app(), get("/licenses/rust-std-COPYRIGHT.html")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "text/html; charset=utf-8"
    );
    // アクセス制御の層が、画面の CSP で上書きしない。
    assert_eq!(
        headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        stopwatch_view::LICENSES_HTML_CSP
    );
    assert_ne!(stopwatch_view::LICENSES_HTML_CSP, stopwatch_view::CSP);
    // 画面の HTML は、今までどおり画面の CSP。
    let (_, headers, _) = send(&dir.app(), get("/")).await;
    assert_eq!(
        headers.get(header::CONTENT_SECURITY_POLICY).unwrap(),
        stopwatch_view::CSP
    );
}

#[tokio::test]
async fn 決めた名のほかは_404() {
    let dir = Dir::new("other");
    // folder に在っても、決めた名でなければ返さない。
    dir.put("stopwatch-view-server.third-party.txt", "server");
    dir.put("musl-COPYRIGHT", "musl");
    for path in [
        "/licenses/stopwatch-view-server.third-party.txt",
        "/licenses/musl-COPYRIGHT",
        "/licenses/",
        "/licenses",
        "/licenses/..%2Fetc%2Fpasswd",
        "/licenses/%2E%2E%2Fstopwatch-view-web.third-party.txt",
    ] {
        let (status, _, body) = send(&dir.app(), get(path)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }
}

#[tokio::test]
async fn file_が無ければ_404() {
    let dir = Dir::new("empty");
    for name in [
        "stopwatch-view-web.third-party.txt",
        "rust-std-COPYRIGHT.html",
    ] {
        let (status, _, body) = send(&dir.app(), get(&format!("/licenses/{name}"))).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{name}: {body}");
    }
}

#[tokio::test]
async fn 守りの層が効く() {
    let dir = Dir::new("guard");
    dir.put(
        "stopwatch-view-web.third-party.txt",
        "Third-party licenses\n",
    );
    let (status, _, _) = send(
        &dir.app(),
        with_host(
            "GET",
            "/licenses/stopwatch-view-web.third-party.txt",
            "evil.example",
        ),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn 入口の_html_が_画面の一覧を指す() {
    let dir = Dir::new("index");
    let (_, _, html) = send(&dir.app(), get("/")).await;
    assert!(
        html.contains(
            "<link rel=\"license\" href=\"licenses/stopwatch-view-web.third-party.txt\">"
        ),
        "{html}"
    );
    assert!(
        html.contains("<a id=\"licenses\" href=\"licenses/stopwatch-view-web.third-party.txt\">"),
        "{html}"
    );
}
