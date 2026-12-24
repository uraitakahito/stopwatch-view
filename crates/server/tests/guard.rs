//! アクセス制御の層の振る舞い。どのパス（入口・/healthz・無いパス）の前でも効く。
//! - 断る答えは restJson1 の形（header `X-Amzn-Errortype` と、本文の JSON の `message`・`code`・`values`）。
//!   種類は `Forbidden`（403）・`MethodNotAllowed`（405）・`PayloadTooLarge`（413）・`Unavailable`（503）。
//! - Host と Origin・書く method・HEAD（GET と同じに答え、本文を捨てる）・本文の上限・時間切れ・どの答えにも付ける header。
mod common;

use std::collections::VecDeque;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::http::{Request, StatusCode, header};
use common::{Stalled, app, app_with, get, refused, send, with_host};
use serde_json::Value;

#[tokio::test]
async fn 外の_host_は_どの道でも_forbidden_の形で断る() {
    let app = app();
    for path in ["/healthz", "/", "/no/such"] {
        let (status, headers, body) = send(&app, with_host("GET", path, "evil.example")).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}: {body}");
        let (message, code) = refused(&headers, &body, "Forbidden");
        assert_eq!(
            message, "Host は 127.0.0.1 か localhost だけを受ける",
            "{path}"
        );
        assert_eq!(code, "errors.host", "{path}");
        // 断った答えにも、型の推し量りを止める header が付く（一番外）。
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff"
        );
    }
    // 名の頭や後ろが同じだけの Host も断る。
    for host in ["127.0.0.1.evil.example", "localhost.evil.example:8820"] {
        let (status, _, body) = send(&app, with_host("GET", "/healthz", host)).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{host}: {body}");
    }
    // Host の無い要求も断る。
    let request = Request::get("/healthz").body(Body::empty()).unwrap();
    let (status, headers, body) = send(&app, request).await;
    assert_eq!(status, StatusCode::FORBIDDEN, "{body}");
    refused(&headers, &body, "Forbidden");
}

#[tokio::test]
async fn localhost_と_127_0_0_1_は_port_を問わず受ける() {
    let app = app();
    for host in [
        "localhost:8820",
        "127.0.0.1:8820",
        "localhost:9999",
        "127.0.0.1",
        "localhost",
    ] {
        let (status, _, body) = send(&app, with_host("GET", "/healthz", host)).await;
        assert_eq!(status, StatusCode::OK, "{host}: {body}");
    }
}

fn write(method: &str, path: &str, origin: Option<&str>) -> Request<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(path)
        .header(header::HOST, "127.0.0.1:8820");
    if let Some(origin) = origin {
        request = request.header(header::ORIGIN, origin);
    }
    request.body(Body::empty()).unwrap()
}

#[tokio::test]
async fn origin_の付いた書く要求は_forbidden_の形で断り_読む要求は通す() {
    let app = app();
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        // 自分の origin からでも断る（stopwatch-view は書くパスを持たない）。
        for origin in ["http://127.0.0.1:8820", "http://evil.example", "null"] {
            let (status, headers, body) = send(&app, write(method, "/", Some(origin))).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {origin}: {body}");
            let (message, code) = refused(&headers, &body, "Forbidden");
            assert_eq!(message, "browser の中のページからは書けない");
            assert_eq!(code, "errors.origin");
        }
    }
    for method in ["GET", "HEAD"] {
        let request = write(method, "/healthz", Some("http://127.0.0.1:8820"));
        assert_eq!(send(&app, request).await.0, StatusCode::OK, "{method}");
    }
}

#[tokio::test]
async fn origin_の無い書く要求は_どの道でも_405_で断る() {
    let app = app();
    for method in ["POST", "PUT", "DELETE", "PATCH"] {
        for path in ["/", "/healthz", "/no/such"] {
            let (status, headers, body) = send(&app, write(method, path, None)).await;
            assert_eq!(
                status,
                StatusCode::METHOD_NOT_ALLOWED,
                "{method} {path}: {body}"
            );
            let (message, code) = refused(&headers, &body, "MethodNotAllowed");
            assert_eq!(message, "GET と HEAD だけを受ける");
            assert_eq!(code, "errors.method");
            assert_eq!(headers.get(header::ALLOW).unwrap(), "GET, HEAD");
        }
    }
}

#[tokio::test]
async fn 無い道は_404() {
    let app = app();
    for path in ["/no/such", "/healthz/", "/index.html"] {
        let (status, _, body) = send(&app, get(path)).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}: {body}");
    }
    // アクセス制御は、無いパスの前でも効く。
    let (status, _, _) = send(&app, with_host("GET", "/no/such", "evil.example")).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn head_は_get_と同じ状態と_header_で_本文なし() {
    let app = app();
    // 3 つ目は、本文に今の時刻（/healthz の now）が入るか。時刻の字は長さが替わりうるので、そのパスでは Content-Length が
    // 有ることだけを見て、同じ長さは時刻の無いパスで見る。
    for (path, content_type, timed) in [
        ("/healthz", "application/json", true),
        ("/", "text/html; charset=utf-8", false),
    ] {
        let (status, headers, body) = send(&app, with_host("HEAD", path, "127.0.0.1:8820")).await;
        assert_eq!(status, StatusCode::OK, "{path}: {body}");
        assert!(body.is_empty(), "{path}: {body}");
        let (_, get_headers, get_body) = send(&app, get(path)).await;
        assert!(!get_body.is_empty(), "{path}");
        if timed {
            assert!(headers.get(header::CONTENT_LENGTH).is_some(), "{path}");
        } else {
            assert_eq!(
                headers.get(header::CONTENT_LENGTH).unwrap(),
                &get_body.len().to_string(),
                "{path}"
            );
            assert_eq!(
                headers.get(header::CONTENT_LENGTH),
                get_headers.get(header::CONTENT_LENGTH),
                "{path}"
            );
        }
        assert_eq!(
            headers.get(header::CONTENT_TYPE).unwrap(),
            content_type,
            "{path}"
        );
    }
    // 無いパスの HEAD も、GET と同じ 404。
    for method in ["HEAD", "GET"] {
        let (status, _, _) = send(&app, with_host(method, "/no/such", "127.0.0.1:8820")).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{method}");
    }
}

#[test]
fn 時間切れは_5_秒_本文の上限は_2_mib() {
    assert_eq!(stopwatch_view::REQUEST_TIMEOUT, Duration::from_secs(5));
    assert_eq!(stopwatch_view::BODY_LIMIT, 2 * 1024 * 1024);
    assert_eq!(
        stopwatch_view::Config::default().timeout,
        stopwatch_view::REQUEST_TIMEOUT
    );
}

/// 本文の付いた `GET`（書く method は、本文を読む前に 405 で断るので、本文の上限と時間切れは読む method で見る）。
fn get_with(body: Body) -> Request<Body> {
    Request::get("/healthz")
        .header(header::HOST, "127.0.0.1:8820")
        .body(body)
        .unwrap()
}

#[tokio::test]
async fn 上限までの本文は読み_超えた本文は_payload_too_large_の形で断る() {
    let app = app();
    let body = vec![b' '; stopwatch_view::BODY_LIMIT];
    let (status, _, answer) = send(&app, get_with(Body::from(body))).await;
    assert_eq!(status, StatusCode::OK, "{answer}");

    let body = vec![b' '; stopwatch_view::BODY_LIMIT + 1];
    let (status, headers, answer) = send(&app, get_with(Body::from(body))).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{answer}");
    let (message, code) = refused(&headers, &answer, "PayloadTooLarge");
    assert_eq!(message, "本文は 2 MiB まで");
    assert_eq!(code, "errors.tooLarge");
    let json: Value = serde_json::from_str(&answer).unwrap();
    assert_eq!(json["values"], serde_json::json!({"n": 2}));
}

/// 長さを前に言わない本文（chunked で送られた物と同じ）。
struct Chunks(VecDeque<Bytes>);

impl http_body::Body for Chunks {
    type Data = Bytes;
    type Error = std::convert::Infallible;

    fn poll_frame(
        mut self: Pin<&mut Self>,
        _: &mut Context<'_>,
    ) -> Poll<Option<Result<http_body::Frame<Bytes>, Self::Error>>> {
        Poll::Ready(self.0.pop_front().map(|b| Ok(http_body::Frame::data(b))))
    }
}

#[tokio::test]
async fn 長さを言わない本文も_上限を超えれば断る() {
    let body = Bytes::from(vec![b' '; stopwatch_view::BODY_LIMIT + 1]);
    let chunks = Chunks(
        (0..body.len())
            .step_by(64 * 1024)
            .map(|at| body.slice(at..(at + 64 * 1024).min(body.len())))
            .collect(),
    );
    let (status, headers, answer) = send(&app(), get_with(Body::new(chunks))).await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{answer}");
    refused(&headers, &answer, "PayloadTooLarge");
}

#[tokio::test]
async fn 時間切れを過ぎた問い合わせは_unavailable_の形で返す() {
    // 試験では時間切れを短くし、本文を 3 秒届かせない（その前に時間切れになる）。長さの字は、秒で割り切れれば秒、ほかは ms。
    for (timeout, word, code, n) in [
        (
            Duration::from_millis(200),
            "200 ms",
            "errors.tooSlow.ms",
            200,
        ),
        (Duration::from_secs(1), "1 秒", "errors.tooSlow.seconds", 1),
    ] {
        let app = app_with(stopwatch_view::Config {
            timeout,
            ..stopwatch_view::Config::default()
        });
        let started = Instant::now();
        let (status, headers, body) =
            send(&app, get_with(Stalled::body(Duration::from_secs(3)))).await;
        let took = started.elapsed();
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{body}");
        let (message, got) = refused(&headers, &body, "Unavailable");
        assert_eq!(
            message,
            format!("時間がかかりすぎた（{word}）。少し待ってから送り直す")
        );
        assert_eq!(got, code);
        let json: Value = serde_json::from_str(&body).unwrap();
        assert_eq!(json["values"], serde_json::json!({"n": n}));
        assert!(
            took >= timeout && took < Duration::from_millis(2500),
            "本文が届く（3 秒）より前に、時間切れで答える: {took:?}"
        );
    }
}

#[tokio::test]
async fn どの答えにも_nosniff_と_no_referrer_を付け_画面には_csp_を付ける() {
    let app = app();
    for (path, html) in [("/", true), ("/healthz", false), ("/no/such", false)] {
        let (_, headers, _) = send(&app, get(path)).await;
        assert_eq!(
            headers.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff",
            "{path}"
        );
        assert_eq!(
            headers.get(header::REFERRER_POLICY).unwrap(),
            "no-referrer",
            "{path}"
        );
        let csp = headers
            .get(header::CONTENT_SECURITY_POLICY)
            .map(|v| v.to_str().unwrap());
        if html {
            // wasm を動かすことだけを許す 'wasm-unsafe-eval' を持ち、JavaScript の eval を許す 'unsafe-eval' は無い。
            assert_eq!(
                csp,
                Some(
                    "default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"
                ),
                "{path}"
            );
            assert_eq!(csp, Some(stopwatch_view::CSP));
        } else {
            assert_eq!(csp, None, "{path}");
        }
    }
}
