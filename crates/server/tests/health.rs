//! `GET /healthz`: stopwatch-view 自身が生きているか。
mod common;

use axum::http::{StatusCode, header};
use common::{app, get, send};
use serde_json::Value;

#[tokio::test]
async fn healthz_は_ok_とバージョンと今の時刻と_画面の種類を_json_で返す() {
    let (status, headers, body) = send(&app(), get("/healthz")).await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(
        headers.get(header::CONTENT_TYPE).unwrap(),
        "application/json"
    );
    let json: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(json["status"], "ok");
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    let now = json["now"].as_str().unwrap();
    assert!(
        time::OffsetDateTime::parse(now, &time::format_description::well_known::Rfc3339).is_ok(),
        "{now}"
    );
    // 画面（wasm）が、build した物か、代わりの物か。
    let web = json["web"].as_str().unwrap_or_else(|| panic!("{body}"));
    assert!(web == "built" || web == "placeholder", "{web}");
    assert_eq!(json.as_object().unwrap().len(), 4, "{body}");
}
