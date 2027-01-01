//! build した画面（`web/stopwatch_view.js` と `web/stopwatch_view_bg.wasm`。`ci/build-web.sh` が置く）を、server に埋め込む支度。
//!
//! 2 つとも在れば、それを `OUT_DIR` に写す。無ければ、代わりの物（画面がまだ build されていないことを書いた小さな
//! JavaScript と、中身の無い wasm）を `OUT_DIR` に書く。だから `cargo test`・`cargo clippy` は、wasm の道具が無くても通る。
//! どちらを埋め込んだかは、環境変数 `STOPWATCH_VIEW_WEB`（`built`・`placeholder`）で server に渡す（`/healthz` の `web` の欄）。
// build の時に 1 度動く同期の道具（async の中ではないので、糸を塞いでも困らない）。
#![allow(clippy::disallowed_methods)]

use std::path::{Path, PathBuf};
use std::{env, fs};

/// 代わりの物に書く字。
const NOT_BUILT: &str = "画面はまだ build されていません（ci/build-web.sh を流す）";

fn main() {
    let web = Path::new(&env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR")).join("web");
    let out = PathBuf::from(env::var("OUT_DIR").expect("OUT_DIR"));
    let (js, wasm) = (
        web.join("stopwatch_view.js"),
        web.join("stopwatch_view_bg.wasm"),
    );
    let built = js.is_file() && wasm.is_file();

    // `web/` が出来た・変わった時に、埋め込む物を取り直す（`ci/build-web.sh` の後の build が、前の代わりの物を使い続けない）。
    // cargo は、名指した path が無いと、build のたびに「変わった」と見て、この crate を作り直す。だから `web/` が
    // まだ無い時は、crate の folder を見張る（`web/` が出来ると、変わったと分かる）。
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed=web-src");
    if web.is_dir() {
        println!("cargo:rerun-if-changed=web");
    } else {
        println!("cargo:rerun-if-changed=.");
    }
    if built {
        fs::copy(&js, out.join("stopwatch_view.js")).expect("stopwatch_view.js を写す");
        fs::copy(&wasm, out.join("stopwatch_view_bg.wasm")).expect("stopwatch_view_bg.wasm を写す");
    } else {
        fs::write(out.join("stopwatch_view.js"), placeholder_js())
            .expect("stopwatch_view.js を書く");
        fs::write(out.join("stopwatch_view_bg.wasm"), placeholder_wasm())
            .expect("stopwatch_view_bg.wasm を書く");
    }
    println!(
        "cargo:rustc-env=STOPWATCH_VIEW_WEB={}",
        if built { "built" } else { "placeholder" }
    );
}

/// 代わりの JavaScript。`boot.js` が呼ぶ形（既定の `init` と `WebHandle`）だけを持ち、呼ばれたら訳を投げる。
fn placeholder_js() -> String {
    format!(
        "// {NOT_BUILT}。\n\
         // これは、build した画面の代わりに、server に埋め込まれた物。\n\
         const message = '{NOT_BUILT}';\n\
         export default async function init() {{\n  throw new Error(message);\n}}\n\
         export class WebHandle {{\n  async start() {{\n    throw new Error(message);\n  }}\n}}\n"
    )
}

/// 代わりの wasm。頭（`\0asm` とバージョン）と、訳を書いた名付きの節（custom section）だけの、中身の無い module。
fn placeholder_wasm() -> Vec<u8> {
    let name = b"stopwatch-view";
    let mut section = leb128(name.len());
    section.extend_from_slice(name);
    section.extend_from_slice(NOT_BUILT.as_bytes());
    let mut wasm = b"\0asm\x01\0\0\0".to_vec();
    // 節の種類 0 は、名付きの節。
    wasm.push(0);
    wasm.extend(leb128(section.len()));
    wasm.extend(section);
    wasm
}

/// wasm の数の書き方（LEB128。符号なし）。
fn leb128(mut n: usize) -> Vec<u8> {
    let mut bytes = Vec::new();
    loop {
        // 下の 7 bit。
        let low = (n & 0x7f) as u8;
        n >>= 7;
        if n == 0 {
            bytes.push(low);
            return bytes;
        }
        bytes.push(low | 0x80);
    }
}
