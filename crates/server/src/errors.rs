//! 画面でない答えの誤りの形。
use axum::http::{HeaderName, StatusCode, header};
use axum::response::{IntoResponse, Response};

/// 断る訳の字（鍵と、差し込む数）。日本語の字は、鍵の字（[`ja`]）の `{{n}}` に数を入れた物。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    key: &'static str,
    n: Option<u64>,
}

impl Text {
    pub const fn new(key: &'static str) -> Self {
        Self { key, n: None }
    }

    /// 字の `{{n}}` に入れる数を付ける。
    pub const fn with_n(mut self, n: u64) -> Self {
        self.n = Some(n);
        self
    }
}

impl std::fmt::Display for Text {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let text = ja(self.key);
        match self.n {
            Some(n) => f.write_str(&text.replace("{{n}}", &n.to_string())),
            None => f.write_str(text),
        }
    }
}

/// 鍵の日本語の字（アクセス制御の層の鍵と、画面が読むパス（`api.rs`）の鍵）。
fn ja(key: &'static str) -> &'static str {
    match key {
        "errors.host" => "Host は 127.0.0.1 か localhost だけを受ける",
        "errors.origin" => "browser の中のページからは書けない",
        "errors.method" => "GET と HEAD だけを受ける",
        "errors.tooSlow.seconds" => "時間がかかりすぎた（{{n}} 秒）。少し待ってから送り直す",
        "errors.tooSlow.ms" => "時間がかかりすぎた（{{n}} ms）。少し待ってから送り直す",
        "errors.tooLarge" => "本文は {{n}} MiB まで",
        "errors.unreadableBody" => "本文を読めない",
        "errors.query.time" => "from と to は RFC 3339 の時刻で書く（例 2026-12-01T00:00:00Z）",
        "errors.query.order" => "from は to より前の時刻にする",
        "errors.query.window" => "期間（from から to まで）は {{n}} 日まで",
        "errors.query.repo" => "repo は <owner>/<name> の形で書く",
        "errors.query.offset" => {
            "offset は UTC から東への分の整数で、{{n}} 分まで（西は − を付ける）"
        }
        "errors.query.runId" => "run の id は 1 以上の整数",
        "errors.notFound.run" => "その id の run は actions-stopwatch に無い",
        "errors.notFound.repo" => "その repo の記録は actions-stopwatch に無い",
        "errors.upstream.unreachable" => {
            "actions-stopwatch に届かない。actions-stopwatch が動いているかを見る"
        }
        "errors.upstream.busy" => "actions-stopwatch が混んでいる。少し待ってから送り直す",
        "errors.upstream.status" => {
            "actions-stopwatch が誤りを返した（{{n}}）。少し待ってから送り直す"
        }
        "errors.upstream.unreadable" => "actions-stopwatch の答えを読めない",
        _ => key,
    }
}

/// アクセス制御の層と、画面が読むパスが返す誤りの答え。restJson1 の形にする:
/// header `X-Amzn-Errortype` に型の名（`kind`）、本文は JSON の `{"message":…,"code":…,"values":{…}}`。
/// `message` は日本語の字、`code` はその字の鍵、`values` は差し込む値。
pub fn reply(status: StatusCode, kind: &'static str, message: &Text) -> Response {
    let values = match message.n {
        Some(n) => serde_json::json!({ "n": n }),
        None => serde_json::json!({}),
    };
    (
        status,
        [
            (header::CONTENT_TYPE, "application/json"),
            (HeaderName::from_static("x-amzn-errortype"), kind),
        ],
        serde_json::json!({
            "message": message.to_string(),
            "code": message.key,
            "values": values,
        })
        .to_string(),
    )
        .into_response()
}
