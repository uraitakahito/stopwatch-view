//! stopwatch-view の server: GitHub Actions の run と job を見せる画面を配る所。
//!
//! 今あるのは: 設定（[`config`]）・アクセス制御の層（`guard.rs`）・`/healthz`・画面を配るパス（`/` と、その script・style・wasm・
//! tab の印。`web.rs`）・画面と一緒に配る物の許しの文（`/licenses/<名>`。`licenses.rs`）・画面が読むパス（`/api/…`。`api.rs`。
//! actions-stopwatch の API を読んで、画面の形にして返す。呼ぶ所は `upstream.rs`）。
//! data は持たない（読んだ答えを、memory の中に短い間だけ控える。`cache.rs`）。鍵も token も持たない。
mod api;
mod cache;
pub mod config;
mod errors;
mod guard;
mod licenses;
mod upstream;
mod web;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::extract::Path;
use axum::http::{HeaderMap, header};
use axum::middleware;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use tower_http::compression::CompressionLayer;

pub use crate::api::{MAX_ROWS, MAX_TREND_PAGES, MAX_WINDOW_DAYS, PAGE_SIZE};
pub use crate::licenses::{DEFAULT_DIR as DEFAULT_LICENSES_DIR, HTML_CSP as LICENSES_HTML_CSP};

/// 画面の応答に付ける Content-Security-Policy。script と style は、stopwatch-view 自身が配る file だけを許す。
/// 画面は WebAssembly で配るので、`'wasm-unsafe-eval'` で wasm を組んで動かすことだけを許す。
/// JavaScript の `eval`（`'unsafe-eval'`）と inline の script・style は許さない。
pub const CSP: &str = "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'";

/// 1 つの問い合わせにかけてよい長さ（下の 2 つのほかのパス）。過ぎれば 503 `Unavailable` で返す。
pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(5);

/// actions-stopwatch に 1 度だけ聞く画面のパス（`/api/repos`・`/api/runs/{id}`）にかけてよい長さ。
/// 1 回の問いを待つ長さ（[`UPSTREAM_TIMEOUT`]）より長くする。
pub const API_TIMEOUT: Duration = Duration::from_secs(10);

/// 頁を終わりまで読むパス（`/api/timelines`・`/api/trends`）にかけてよい長さ。行の上限（[`MAX_ROWS`]）まで読むと、
/// [`PAGE_SIZE`] ずつで 100 頁になる。
pub const PAGING_TIMEOUT: Duration = Duration::from_secs(60);

/// actions-stopwatch への 1 回の問いを待つ長さ（つなぐ・送る・答えを読み終えるまで）。actions-stopwatch は 5 秒で諦めて答えるので、
/// それより長くする。
pub const UPSTREAM_TIMEOUT: Duration = Duration::from_secs(8);

/// 読んだ答えを控えておく長さ。
pub const CACHE_TTL: Duration = Duration::from_secs(30);

/// 8 日を越える `/api/trends` のまとめた答えを控えておく長さ。画面は、その期間の終わりを 5 分の境に切って 5 分ごとに読むので、
/// 同じ 5 分の間に開いたほかの tab と、読めずに読み直した時が当たる。
pub const LONG_TRENDS_TTL: Duration = Duration::from_secs(300);

/// 本文の上限（axum の既定と同じ 2 MiB）。超えれば 413 `PayloadTooLarge` で返す。
pub const BODY_LIMIT: usize = 2 * 1024 * 1024;

/// アクセス制御の層・許しの文のパス・画面が読むパスの設定（既定は、それぞれの定数。試験は短くする・folder や聞く先を替える）。
#[derive(Clone, Debug)]
pub struct Config {
    /// 1 つの問い合わせにかけてよい長さ（既定は [`REQUEST_TIMEOUT`]）。
    pub timeout: Duration,
    /// `/api/repos`・`/api/runs/{id}` にかけてよい長さ（既定は [`API_TIMEOUT`]）。
    pub api_timeout: Duration,
    /// `/api/timelines`・`/api/trends` にかけてよい長さ（既定は [`PAGING_TIMEOUT`]）。
    pub paging_timeout: Duration,
    /// `/licenses/<名>` が読む folder（既定は [`DEFAULT_LICENSES_DIR`]。image の `/licenses`）。
    pub licenses_dir: PathBuf,
    /// actions-stopwatch の API の聞く先（`http://<host>:<port>`。既定は [`config::DEFAULT_UPSTREAM`]）。
    pub upstream: String,
    /// actions-stopwatch への 1 回の問いを待つ長さ（既定は [`UPSTREAM_TIMEOUT`]）。
    pub upstream_timeout: Duration,
    /// 読んだ答えを控えておく長さ（既定は [`CACHE_TTL`]）。
    pub cache_ttl: Duration,
    /// 8 日を越える `/api/trends` の答えを控えておく長さ（既定は [`LONG_TRENDS_TTL`]）。
    pub long_trends_ttl: Duration,
    /// `/api/timelines`・`/api/trends` が読む行の上限（既定は [`MAX_ROWS`]）。
    pub max_rows: usize,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            timeout: REQUEST_TIMEOUT,
            api_timeout: API_TIMEOUT,
            paging_timeout: PAGING_TIMEOUT,
            licenses_dir: PathBuf::from(DEFAULT_LICENSES_DIR),
            upstream: config::DEFAULT_UPSTREAM.to_owned(),
            upstream_timeout: UPSTREAM_TIMEOUT,
            cache_ttl: CACHE_TTL,
            long_trends_ttl: LONG_TRENDS_TTL,
            max_rows: MAX_ROWS,
        }
    }
}

/// 動かす Router。
pub fn app() -> Router {
    app_with(Config::default())
}

/// 動かす Router（設定を渡す）。
pub fn app_with(config: Config) -> Router {
    let timeouts = guard::Timeouts::new(config.timeout)
        .prefix("/api/timelines", config.paging_timeout)
        .prefix("/api/trends", config.paging_timeout)
        .prefix("/api/", config.api_timeout);
    let api = api::routes(&config);
    let licenses_dir = Arc::new(config.licenses_dir);
    let mut router = Router::new()
        .route("/healthz", get(healthz))
        .route(
            licenses::PATH,
            get(move |Path(name): Path<String>| async move {
                licenses::serve(&licenses_dir, &name).await
            }),
        )
        .merge(api);
    for (n, asset) in web::ASSETS.iter().enumerate() {
        router = router.route(
            asset.path,
            get(move |headers: HeaderMap| web::serve(n, headers)),
        );
    }
    router
        // 一番内に置く: パスの答え（画面の file・`/api/…` の JSON など）だけを、`Accept-Encoding: gzip` の問いに gzip で返す。
        // アクセス制御の層が断る答えは縮めない。`HEAD` の本文を捨てる層（guard）より内なので、`HEAD` の header は `GET` と同じ。
        .layer(CompressionLayer::new())
        .layer(middleware::from_fn(guard::limit))
        .layer(middleware::from_fn_with_state(timeouts, guard::timeout))
        .layer(middleware::from_fn(guard::guard))
        // 一番外に置く。guard が断った答えにも付く。
        .layer(middleware::from_fn(guard::stamp))
}

/// `GET /healthz`: stopwatch-view 自身が生きているか。actions-stopwatch には依らない。
async fn healthz() -> Response {
    let now = time::OffsetDateTime::now_utc()
        .format(&time::format_description::well_known::Rfc3339)
        .unwrap_or_default();
    let body = serde_json::json!({
        "status": "ok",
        "version": env!("CARGO_PKG_VERSION"),
        "now": now,
        // 埋め込んだ画面が、build した物（built）か、代わりの物（placeholder）か。
        "web": web::KIND,
    });
    (
        [(header::CONTENT_TYPE, "application/json")],
        body.to_string(),
    )
        .into_response()
}
