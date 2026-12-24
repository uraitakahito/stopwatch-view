//! 画面と一緒に browser へ配る物の許しの文を返すパス: `GET /licenses/<名>`。
//!
//! 画面（wasm）には、第三者の crate（egui など。font を含む）と Rust の std の code が入る。それらの許しの文は、
//! image の build の段で作って `/licenses` に置いてある（`Containerfile`）。このパスは、その folder の file のうち、
//! 下の [`FILES`] の名だけを読んで返す（ほかの名は 404。名から path を組み立てない）。file が無い時（手元の
//! `cargo run` など、image の外）も 404。読むのは問いの来た時（binary に埋めない）。
use std::path::{Path, PathBuf};

use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// 読む folder の既定（image の中）。
pub const DEFAULT_DIR: &str = "/licenses";

/// パスの頭。
pub(crate) const PATH: &str = "/licenses/{name}";

/// `rust-std-COPYRIGHT.html` に付ける Content-Security-Policy。中身は外（Rust の toolchain）の HTML なので、
/// 画面の CSP（自分の script と wasm を許す）より狭くし、何も読ませない（inline の style も効かず、字だけの表示になる）。
pub const HTML_CSP: &str =
    "default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// 返す file 1 つ。
struct File {
    name: &'static str,
    content_type: &'static str,
    /// アクセス制御の層の既定の CSP（[`crate::CSP`]）に替えて付ける物。
    csp: Option<&'static str>,
}

/// 返す file。browser に届く物（画面の wasm に入る物）の許しの文だけ。server の binary だけに入る物の一覧
/// （`stopwatch-view-server.third-party.txt`）と musl の文は、image の `/licenses` にだけ置く。
const FILES: [File; 2] = [
    File {
        name: "stopwatch-view-web.third-party.txt",
        content_type: "text/plain; charset=utf-8",
        csp: None,
    },
    File {
        name: "rust-std-COPYRIGHT.html",
        content_type: "text/html; charset=utf-8",
        csp: Some(HTML_CSP),
    },
];

/// `GET /licenses/<名>`。
pub(crate) async fn serve(dir: &Path, name: &str) -> Response {
    let Some(file) = FILES.iter().find(|file| file.name == name) else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let path: PathBuf = dir.join(file.name);
    let Ok(body) = tokio::fs::read(&path).await else {
        return StatusCode::NOT_FOUND.into_response();
    };
    let mut response = (
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static(file.content_type),
            ),
            (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        ],
        body,
    )
        .into_response();
    if let Some(csp) = file.csp {
        response.headers_mut().insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(csp),
        );
    }
    response
}
