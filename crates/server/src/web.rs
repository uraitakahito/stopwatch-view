//! 画面を配るパス: `/`（HTML）・`/app.css`・`/boot.js`・`/favicon.svg`・`/stopwatch_view.js`・`/stopwatch_view_bg.wasm`。
//!
//! 配る file は、binary に埋め込む。HTML・CSS・起こす script・tab の印は `web-src/` の物。`stopwatch_view.js` と `stopwatch_view_bg.wasm` は、
//! 画面の crate を build した物（`ci/build-web.sh` が `web/` に置く）で、無ければ `build.rs` が代わりの物を用意する（[`KIND`]）。
//! どれも `Cache-Control: no-cache` と、中身の写し（SHA-256 の頭）の `ETag` を付け、`If-None-Match` が合えば 304 で返す
//! （ブラウザは毎回確かめ、変わっていなければ本文を取り直さない）。
use std::sync::LazyLock;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use sha2::{Digest, Sha256};

/// 埋め込んだ画面が、build した物（`built`）か、代わりの物（`placeholder`）か。`/healthz` の `web` の欄に出す。
pub(crate) const KIND: &str = env!("STOPWATCH_VIEW_WEB");

/// 配る file 1 つ。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Asset {
    /// パス（`/app.css` など）。
    pub(crate) path: &'static str,
    pub(crate) content_type: &'static str,
    pub(crate) body: &'static [u8],
}

/// 配る file。
pub(crate) const ASSETS: [Asset; 6] = [
    Asset {
        path: "/",
        content_type: "text/html; charset=utf-8",
        body: include_bytes!("../web-src/index.html"),
    },
    Asset {
        path: "/app.css",
        content_type: "text/css; charset=utf-8",
        body: include_bytes!("../web-src/app.css"),
    },
    Asset {
        path: "/boot.js",
        content_type: "text/javascript; charset=utf-8",
        body: include_bytes!("../web-src/boot.js"),
    },
    // tab の印。HTML が指す（無いと、ブラウザが `/favicon.ico` を取りに来て、console に 404 の誤りが出る）。
    Asset {
        path: "/favicon.svg",
        content_type: "image/svg+xml",
        body: include_bytes!("../web-src/favicon.svg"),
    },
    Asset {
        path: "/stopwatch_view.js",
        content_type: "text/javascript; charset=utf-8",
        body: include_bytes!(concat!(env!("OUT_DIR"), "/stopwatch_view.js")),
    },
    // ブラウザは、この型の答えだけを、読みながら組む（`WebAssembly.instantiateStreaming`）。
    Asset {
        path: "/stopwatch_view_bg.wasm",
        content_type: "application/wasm",
        body: include_bytes!(concat!(env!("OUT_DIR"), "/stopwatch_view_bg.wasm")),
    },
];

/// 配る file ごとの `ETag`（[`ASSETS`] と同じ並び。初めて要る時に 1 度だけ量る）。
static ETAGS: LazyLock<[HeaderValue; 6]> = LazyLock::new(|| {
    ASSETS.map(|asset| HeaderValue::from_str(&etag(asset.body)).expect("ETag は header に書ける字"))
});

/// 中身の写しの `ETag`（SHA-256 の頭の 8 byte を 16 進にし、`"` で囲んだ字）。
pub(crate) fn etag(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    let hex: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    format!("\"{hex}\"")
}

/// `If-None-Match` の値（`,` で並べた `ETag`。`*` はどれにも合う）が、`etag` に合うか。弱い印（`W/`）は外して比べる。
pub(crate) fn matches(if_none_match: &str, etag: &str) -> bool {
    if_none_match
        .split(',')
        .map(str::trim)
        .any(|sent| sent == "*" || sent.strip_prefix("W/").unwrap_or(sent) == etag)
}

/// [`ASSETS`] の `n` 番目を配る。`If-None-Match` が合えば 304（本文なし）。
pub(crate) async fn serve(n: usize, headers: HeaderMap) -> Response {
    let (asset, etag) = (ASSETS[n], ETAGS[n].clone());
    let marks = [
        (header::CACHE_CONTROL, HeaderValue::from_static("no-cache")),
        (header::ETAG, etag.clone()),
    ];
    let unchanged = headers
        .get(header::IF_NONE_MATCH)
        .and_then(|sent| sent.to_str().ok())
        .zip(etag.to_str().ok())
        .is_some_and(|(sent, etag)| matches(sent, etag));
    if unchanged {
        return (StatusCode::NOT_MODIFIED, marks).into_response();
    }
    (
        marks,
        [
            (
                header::CONTENT_TYPE,
                HeaderValue::from_static(asset.content_type),
            ),
            // 縮めて返す時は、縮める層がこの欄を外す。
            (header::CONTENT_LENGTH, HeaderValue::from(asset.body.len())),
        ],
        Body::from(Bytes::from_static(asset.body)),
    )
        .into_response()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn etag_は_中身の_sha_256_の頭の_16_字を_囲んだ字() {
        // SHA-256("") = e3b0c442 98fc1c14 …、SHA-256("abc") = ba7816bf 8f01cfea …
        assert_eq!(etag(b""), "\"e3b0c44298fc1c14\"");
        assert_eq!(etag(b"abc"), "\"ba7816bf8f01cfea\"");
    }

    #[test]
    fn if_none_match_の突き合わせ() {
        let etag = "\"ba7816bf8f01cfea\"";
        for sent in [
            "\"ba7816bf8f01cfea\"",
            "W/\"ba7816bf8f01cfea\"",
            "\"0000000000000000\", \"ba7816bf8f01cfea\"",
            "\"0000000000000000\",W/\"ba7816bf8f01cfea\"  ",
            "*",
        ] {
            assert!(matches(sent, etag), "{sent}");
        }
        for sent in [
            "",
            "\"0000000000000000\"",
            "ba7816bf8f01cfea",
            "\"ba7816bf\"",
            "\"ba7816bf8f01cfea",
        ] {
            assert!(!matches(sent, etag), "{sent}");
        }
    }
}
