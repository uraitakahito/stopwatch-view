#!/usr/bin/env bash
# 画面（crates/app）を WebAssembly にして、server が埋め込む置き場（crates/server/web/。git は無視）に置く。
#   1. cargo build --release --locked --target wasm32-unknown-unknown -p stopwatch-view-app
#      （この build だけ、release の profile の strip を debuginfo にする。下の 3）
#   2. wasm-bindgen --target web --no-typescript --out-dir crates/server/web --out-name stopwatch_view <1 の wasm>
#      （名の節と、作った道具の節は落とす）→ crates/server/web/stopwatch_view.js と stopwatch_view_bg.wasm
# この後に server を build すると、この 2 つが埋め込まれる（無ければ、代わりの物。crates/server/build.rs）。
# 終わりに、出来た物の大きさ（byte と、gzip 後）を出す。wasm-opt は掛けない。
#
# wasm-bindgen の CLI は、Cargo.lock の crate の wasm-bindgen と同じバージョンでなければ動かない。だからバージョンは Cargo.lock から読み、
# そのバージョンの release の binary（https://github.com/wasm-bindgen/wasm-bindgen/releases）を、下の表の digest と突き合わせて
# 取る（~/.cache/stopwatch-view-wasm-bindgen/<バージョン>/<target>/ に置き、使うたびに digest を見る）。
# 表に無い「バージョン × target」は、取らずに止まる。依存のバージョンを上げて crate の wasm-bindgen が上がったら、表に足す（下の sha_for）。
# 環境変数 WASM_BINDGEN に CLI の path を渡すと、取りに行かずにそれを使う（バージョンが合わなければ止まる）。
#
# 取る target は、動かす環境の OS・CPU で選ぶ: macOS arm64 → aarch64-apple-darwin、Linux x86_64 → x86_64-unknown-linux-musl、
# Linux arm64 → aarch64-unknown-linux-gnu（libc が musl なら aarch64-unknown-linux-musl）。
# 要る物: cargo（rustup。wasm32-unknown-unknown の target は rust-toolchain.toml が入れる）・curl・tar・gzip・shasum か sha256sum。
# macOS の bash（3.2）でも動く書き方にする（変数のすぐ後ろに日本語の字が続く所は、`${名}` と書く）。
set -euo pipefail

# release の binary の digest（SHA-256）。並びは「バージョン-target」。
# 量った日: 2026-11-28。量り方: release の tar.gz を取って `shasum -a 256` で量り、release に並ぶ
# `<file>.sha256sum` の値と同じことを見た。
sha_for() {
  case "$1" in
    0.2.130-aarch64-apple-darwin) echo b90ddb9357f584b1af897d58ad77e4cce2b48fc17e2a967bc249a87f72809444 ;;
    0.2.130-x86_64-unknown-linux-musl) echo 9687f3bb551b9f66f37ed32a40d7913a00f7962db653054e56857bc306c3227f ;;
    0.2.130-aarch64-unknown-linux-gnu) echo cc8dd8e90aa9111758168d30c63a14b7f0276997d9d60d3e160a1fb5e7d3b919 ;;
    0.2.130-aarch64-unknown-linux-musl) echo 99ffc93ce80081b91632e2b539b782821a8f3439ab0fddc645287462b2f55d3d ;;
    *) return 1 ;;
  esac
}
# つなぎの一時の失敗は、少し待って送り直す。
CURL_RETRY=(--retry 5 --retry-connrefused --retry-delay 5 --connect-timeout 20)

root=$(cd "$(dirname "$0")/.." && pwd)
out="$root/crates/server/web"

ng() {
  echo "NG: $*" >&2
  exit 1
}
sha256() { if command -v sha256sum >/dev/null; then sha256sum "$1" | cut -d' ' -f1; else shasum -a 256 "$1" | cut -d' ' -f1; fi; }
[ "$#" -eq 0 ] || { echo "使い方: ci/build-web.sh（引数は無い。環境変数 WASM_BINDGEN で CLI を渡せる）" >&2; exit 2; }
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# 1. Cargo.lock の wasm-bindgen のバージョン（`name = "wasm-bindgen"` の次の行）。
version=$(awk '$0 == "name = \"wasm-bindgen\"" { getline; gsub(/version = |"/, ""); print; exit }' "$root/Cargo.lock")
[ -n "$version" ] || ng "Cargo.lock に wasm-bindgen のバージョンが見つからない"

# 2. wasm-bindgen の CLI。
if [ -n "${WASM_BINDGEN:-}" ]; then
  bindgen=$WASM_BINDGEN
  [ -x "$bindgen" ] || ng "WASM_BINDGEN（${bindgen}）を動かせない"
  got=$("$bindgen" --version)
  [ "$got" = "wasm-bindgen $version" ] || ng "WASM_BINDGEN（${bindgen}）のバージョンが、Cargo.lock の wasm-bindgen（${version}）と違う（${got}）"
else
  case "$(uname -s)-$(uname -m)" in
    Darwin-arm64) target=aarch64-apple-darwin ;;
    Linux-x86_64) target=x86_64-unknown-linux-musl ;;
    Linux-aarch64 | Linux-arm64)
      # libc を見分ける（alpine は musl）。
      if [ -e /etc/alpine-release ] || grep -qi musl < <(ldd --version 2>&1 || true); then
        target=aarch64-unknown-linux-musl
      else
        target=aarch64-unknown-linux-gnu
      fi
      ;;
    *) ng "この platform（$(uname -s) $(uname -m)）向けの wasm-bindgen を、この script は取れない。WASM_BINDGEN にバージョン $version の CLI の path を渡す" ;;
  esac
  want=$(sha_for "$version-$target") || ng "Cargo.lock の wasm-bindgen が $version に上がった。ci/build-web.sh の表に $version × $target の checksum を足す"
  cache="${XDG_CACHE_HOME:-$HOME/.cache}/stopwatch-view-wasm-bindgen/$version/$target"
  name="wasm-bindgen-$version-$target"
  tarball="$cache/$name.tar.gz"
  # cache に置いた物も、使うたびに digest を見る（合わなければ取り直す）。
  if [ ! -f "$tarball" ] || [ "$(sha256 "$tarball")" != "$want" ]; then
    mkdir -p "$cache"
    curl -fsSL "${CURL_RETRY[@]}" -o "$work/$name.tar.gz" "https://github.com/wasm-bindgen/wasm-bindgen/releases/download/$version/$name.tar.gz"
    got=$(sha256 "$work/$name.tar.gz")
    [ "$got" = "$want" ] || ng "取った $name.tar.gz が、表の digest と違う（${got}。$want のはず）。使わない"
    mv "$work/$name.tar.gz" "$tarball"
  fi
  mkdir "$work/cli"
  tar -xzf "$tarball" -C "$work/cli" "$name/wasm-bindgen"
  bindgen="$work/cli/$name/wasm-bindgen"
fi

# 3. 画面を wasm にする。release の profile は strip = true だが、それだと wasm の「使う機能」の節（target_features）まで
# 落ち、wasm-bindgen が、どの機能が有効かを読めない（そう警告する）。この build だけ、落とすのを debug の字に留め、
# 名の節は、次の wasm-bindgen に落とさせる。
cd "$root"
CARGO_PROFILE_RELEASE_STRIP=debuginfo cargo build --release --locked --target wasm32-unknown-unknown -p stopwatch-view-app
wasm="${CARGO_TARGET_DIR:-$root/target}/wasm32-unknown-unknown/release/stopwatch_view_app.wasm"
[ -f "$wasm" ] || ng "build した wasm が見つからない（${wasm}）"

# 4. JavaScript から読む形にして、置き場に置く（前の物は消す）。
rm -rf "$out"
mkdir -p "$out"
"$bindgen" --target web --no-typescript --remove-name-section --remove-producers-section \
  --out-dir "$out" --out-name stopwatch_view "$wasm"
for f in stopwatch_view.js stopwatch_view_bg.wasm; do
  [ -f "$out/$f" ] || ng "wasm-bindgen が $f を作らなかった"
done

# 5. 大きさ（server は、Accept-Encoding: gzip の問いに gzip で返す）。
for f in stopwatch_view_bg.wasm stopwatch_view.js; do
  bytes=$(wc -c <"$out/$f" | tr -d ' ')
  zipped=$(gzip -c "$out/$f" | wc -c | tr -d ' ')
  echo "$f: $bytes byte（gzip 後 $zipped byte）"
done
echo "ok: 画面を crates/server/web/ に置いた（wasm-bindgen ${version}）"
