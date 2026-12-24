//! アクセス制御の層。どのパス（入口・/healthz・/licenses/・無いパス）の前にも、外から順に掛ける（[`crate::app_with`]）:
//!
//! 1. [`stamp`]: どの答えにも型の推し量りを止める header などを付ける（断った答えにも付く）。
//! 2. [`guard`]: `Host`・`Origin`・method で断る。`HEAD` は `GET` と同じに答え、本文を捨てる。
//! 3. [`timeout`]: 答えの頭までに時間がかかりすぎれば 503（長さはパスごと。[`Timeouts`]）。
//! 4. [`limit`]: 本文を上限まで読む。超えれば 413。
//!
//! browser に画面を出す所なので、アクセス制御を自分の入口に持つ。
//! stopwatch-view は書くパスを持たないので、`GET`・`HEAD` のほかの method は、パスに届く前に断る。
//! 断る答えは [`reply`] の形。[`guard`] が断った要求は、記録に 1 行残す（問い合わせごとの行は出さない。
//! stopwatch-view は volume を持たず、記録は stdout だけなので）。
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, Method, StatusCode, header};
use axum::middleware::Next;
use axum::response::Response;
use http_body_util::{BodyExt, LengthLimitError, Limited};

use crate::BODY_LIMIT;
use crate::errors::{Text, reply};

/// host（stopwatch-view を動かす環境）の中からの、読む要求だけを受ける。
/// - `Host` が 127.0.0.1・localhost でなければ断る（外の site が名前を付け替えて届ける要求を防ぐ）。
/// - `GET`・`HEAD` のほかの要求に `Origin` が付いていれば 403（browser の中のページからは書かせない）。
/// - `GET`・`HEAD` のほかの要求は、`Origin` が無くても 405（書くパスは無い。本文も読まない）。
///
/// `HEAD` は `GET` にして通し、答えの本文を捨てる（状態と header は `GET` と同じ。縮めて流す答えでも）。
pub async fn guard(mut request: Request, next: Next) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|v| v.to_str().ok())
        .map(|v| v.rsplit_once(':').map_or(v, |(name, _port)| name));
    if !matches!(host, Some("127.0.0.1" | "localhost")) {
        refused("host", &request);
        return reply(
            StatusCode::FORBIDDEN,
            "Forbidden",
            &Text::new("errors.host"),
        );
    }
    if request.method() != Method::GET && request.method() != Method::HEAD {
        if request.headers().contains_key(header::ORIGIN) {
            refused("origin", &request);
            return reply(
                StatusCode::FORBIDDEN,
                "Forbidden",
                &Text::new("errors.origin"),
            );
        }
        refused("method", &request);
        let mut response = reply(
            StatusCode::METHOD_NOT_ALLOWED,
            "MethodNotAllowed",
            &Text::new("errors.method"),
        );
        response
            .headers_mut()
            .insert(header::ALLOW, HeaderValue::from_static("GET, HEAD"));
        return response;
    }
    let head = request.method() == Method::HEAD;
    if head {
        *request.method_mut() = Method::GET;
    }
    let response = next.run(request).await;
    if head {
        // 本文を捨てる前に、本文の大きさが決まっていれば Content-Length を付ける（GET と同じ header にする。
        // 付けずに捨てると、外の層が空の本文の 0 を付ける）。流す本文（大きさが決まらない物）は付けない。
        let (mut parts, body) = response.into_parts();
        if !parts.headers.contains_key(header::CONTENT_LENGTH)
            && let Some(len) = http_body::Body::size_hint(&body).exact()
        {
            parts
                .headers
                .insert(header::CONTENT_LENGTH, HeaderValue::from(len));
        }
        // 大きさが決まらない本文（gzip で縮めながら流す答え）は、大きさを言わない空の本文に替える
        // （大きさ 0 の本文に替えると、外の層が Content-Length: 0 を付け、GET の header と違ってしまう）。
        let empty = if parts.headers.contains_key(header::CONTENT_LENGTH) {
            Body::empty()
        } else {
            Body::new(Unsized)
        };
        Response::from_parts(parts, empty)
    } else {
        response
    }
}

/// 何も流さず、大きさも言わない本文（`HEAD` の答えで、流す本文の代わりに置く）。
struct Unsized;

impl http_body::Body for Unsized {
    type Data = axum::body::Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        self: std::pin::Pin<&mut Self>,
        _: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Option<Result<http_body::Frame<Self::Data>, Self::Error>>> {
        std::task::Poll::Ready(None)
    }
}

/// 断った要求を、記録に 1 行残す（訳・method・パス・`Host`・`Origin`）。問い合わせごとの行は出さないので、
/// 「画面が 403 になる」時に訳を引けるのは、この行だけ。
fn refused(reason: &str, request: &Request) {
    let header = |name| {
        request
            .headers()
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
    };
    tracing::info!(
        reason,
        method = %request.method(),
        path = %request.uri().path(),
        host = header(header::HOST),
        origin = header(header::ORIGIN),
        "refused"
    );
}

/// パスごとの時間切れ。名指したパスの頭（`/api/` など。先に足した物から見る）に当たらないパスは、既定の長さ（無いパスも）。
#[derive(Clone, Debug)]
pub struct Timeouts {
    default: Duration,
    prefixes: Arc<[(&'static str, Duration)]>,
}

impl Timeouts {
    /// どのパスも `default`。
    pub fn new(default: Duration) -> Self {
        Self {
            default,
            prefixes: Arc::from([]),
        }
    }

    /// 頭が `prefix` のパスを、`limit` にする。
    pub fn prefix(mut self, prefix: &'static str, limit: Duration) -> Self {
        self.prefixes = self
            .prefixes
            .iter()
            .copied()
            .chain([(prefix, limit)])
            .collect();
        self
    }

    fn of(&self, path: &str) -> Duration {
        self.prefixes
            .iter()
            .find(|(prefix, _)| path.starts_with(prefix))
            .map_or(self.default, |(_, limit)| *limit)
    }
}

/// そのパスの長さ（[`Timeouts`]）の内に答えの頭を返せなければ、503 で返す（待っている物は捨てる）。
pub async fn timeout(State(limits): State<Timeouts>, request: Request, next: Next) -> Response {
    let limit = limits.of(request.uri().path());
    match tokio::time::timeout(limit, next.run(request)).await {
        Ok(response) => response,
        Err(_) => reply(
            StatusCode::SERVICE_UNAVAILABLE,
            "Unavailable",
            &too_slow(limit),
        ),
    }
}

/// 時間切れの訳。長さは、秒で割り切れれば秒、ほかは ms（単位が違うので、鍵を分ける）。
fn too_slow(d: Duration) -> Text {
    if d.subsec_nanos() == 0 {
        Text::new("errors.tooSlow.seconds").with_n(d.as_secs())
    } else {
        Text::new("errors.tooSlow.ms").with_n(u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
    }
}

/// 本文を [`BODY_LIMIT`] まで読んでから通す。超えれば 413 で断る（`Content-Length` の有る無しを問わない）。
pub async fn limit(request: Request, next: Next) -> Response {
    let (parts, body) = request.into_parts();
    match Limited::new(body, BODY_LIMIT).collect().await {
        Ok(body) => {
            next.run(Request::from_parts(parts, Body::from(body.to_bytes())))
                .await
        }
        Err(e) if e.is::<LengthLimitError>() => reply(
            StatusCode::PAYLOAD_TOO_LARGE,
            "PayloadTooLarge",
            &Text::new("errors.tooLarge").with_n((BODY_LIMIT / (1024 * 1024)) as u64),
        ),
        // 送り手が途中で切った、など。読めない本文の型で返す。
        Err(e) => {
            tracing::info!(error = %e, "本文を読めない");
            reply(
                StatusCode::BAD_REQUEST,
                "SerializationException",
                &Text::new("errors.unreadableBody"),
            )
        }
    }
}

/// どの答えにも、型の推し量りを止める header と、referrer を送らせない header を付け、画面（HTML）の答えには CSP を付ける。
pub async fn stamp(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    let html = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("text/html"));
    // パスが自分の CSP を付けた答え（`/licenses/` が返す、外から来た HTML。より狭い）は、そのままにする。
    if html && !headers.contains_key(header::CONTENT_SECURITY_POLICY) {
        headers.insert(
            header::CONTENT_SECURITY_POLICY,
            HeaderValue::from_static(crate::CSP),
        );
    }
    response
}
