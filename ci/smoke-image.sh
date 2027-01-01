#!/usr/bin/env bash
# image が、空の image の中で起き、/healthz に答え（埋め込んだ画面が build した物で）、外の Host と browser からの書き込みを断り、
# 入口の HTML が CSP の決まりどおりに出て、画面の wasm が本物で、画面と一緒に配る物の許しの文が /licenses/ で読めて、
# 止める合図で自分から終わり、起こし直しても答えるかを見る。
# actions-stopwatch には、まだ聞かない（聞く先は設定で読むだけ）。
# 使い方: ci/smoke-image.sh <image>
# container の名は smoke-stopwatch-view で始める（動いている stopwatch-view の設定の守りの match（--name stopwatch-view など）に当てないため）。
# 手元で流す時は、名と port を SMOKE_NAME・SMOKE_PORT で替えられる（既定は smoke-stopwatch-view と 18820。
# 動いているサービスの port（8820）とは別の port にする）。
set -euo pipefail

usage='使い方: ci/smoke-image.sh <image>'
image=${1:?$usage}
if [ $# -ne 1 ]; then
  echo "$usage" >&2
  exit 2
fi
name=${SMOKE_NAME:-smoke-stopwatch-view}
port=${SMOKE_PORT:-18820}
url=http://127.0.0.1:$port
tmp=${RUNNER_TEMP:-/tmp}

ng() {
  echo "NG: $*" >&2
  exit 1
}
up() {
  for _ in $(seq 1 40); do
    if curl -fsS "$url/healthz"; then return; fi
    sleep 0.5
  done
  return 1
}
# 後片付け: container を消す（落ちた時は、消す前に log を出す）。
cleanup() {
  if docker inspect "$name" >/dev/null 2>&1; then docker logs "$name" || true; fi
  docker rm -f -v "$name" >/dev/null 2>&1 || true
}
trap cleanup EXIT

docker run -d --name "$name" -p "127.0.0.1:$port:8820" "$image"
up | tee "$tmp/healthz.json"
jq -e '.status == "ok" and (.version | length > 0) and (.now | length > 0)' "$tmp/healthz.json" >/dev/null
# 埋め込んだ画面が、build した物か（画面を作らずに build すると、代わりの物が埋め込まれ、ここが placeholder になる。その image は通さない）。
jq -e '.web == "built"' "$tmp/healthz.json" >/dev/null || ng "/healthz の web が built でない（画面が埋め込まれていない image）: $(cat "$tmp/healthz.json")"

# アクセス制御: 外の Host は 403・Origin の付いた書く要求は 403・Origin の無い書く要求は 405（stopwatch-view は書くパスを持たない）。
code() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
test "$(code -H 'Host: evil.example' "$url/healthz")" = 403
test "$(code -X POST -H 'Origin: https://evil.example' --data '{}' "$url/")" = 403
test "$(code -X POST --data '{}' "$url/")" = 405
# 断る答えは、restJson1 の形（header に型の名・本文は JSON の message）。
for header in 'Host: evil.example' 'Origin: https://evil.example'; do
  curl -s -D "$tmp/forbidden-head.txt" -o "$tmp/forbidden.json" -X POST -H "$header" --data '{}' "$url/"
  grep -qix 'x-amzn-errortype: forbidden' < <(tr -d '\r' <"$tmp/forbidden-head.txt")
  jq -e '.message | length > 0' "$tmp/forbidden.json" >/dev/null
done

# 入口: HTML で、CSP が付き（crates/server/src/lib.rs の CSP と同じ字）、inline の script と style が無い（script は src で読むだけ）。
csp="default-src 'none'; script-src 'self' 'wasm-unsafe-eval'; style-src 'self'; img-src 'self'; connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'self'"
curl -fsS -D "$tmp/head.txt" -o "$tmp/index.html" "$url/"
grep -qi '^content-type: text/html' < <(tr -d '\r' <"$tmp/head.txt")
grep -qixF "content-security-policy: $csp" < <(tr -d '\r' <"$tmp/head.txt") || ng "入口の CSP が決まりと違う"
grep -qix 'x-content-type-options: nosniff' < <(tr -d '\r' <"$tmp/head.txt")
grep -qi '<!doctype html>' "$tmp/index.html"
if grep -qiE '<style|style=' "$tmp/index.html"; then
  ng "入口に inline の style がある"
fi
test "$(grep -oiE '<script[^>]*>' "$tmp/index.html")" = '<script type="module" src="boot.js">' || ng "入口の script が、決まった 1 つでない"
grep -qF '<script type="module" src="boot.js"></script>' "$tmp/index.html" || ng "入口に中身のある（inline の）script がある"
grep -qF 'href="licenses/stopwatch-view-web.third-party.txt"' "$tmp/index.html" || ng "入口が許しの文の一覧を指していない"
test "$(code "$url/no/such")" = 404

# 画面の wasm: 型が application/wasm で、頭の 4 byte が wasm の印（\0asm）で、1 MB より大きい（代わりの物は 100 byte ほど）。
curl -fsS -D "$tmp/wasm-head.txt" -o "$tmp/stopwatch_view_bg.wasm" "$url/stopwatch_view_bg.wasm"
grep -qix 'content-type: application/wasm' < <(tr -d '\r' <"$tmp/wasm-head.txt")
grep -qix 'x-content-type-options: nosniff' < <(tr -d '\r' <"$tmp/wasm-head.txt")
magic=$(head -c 4 "$tmp/stopwatch_view_bg.wasm" | od -An -tx1 | tr -d ' \n')
test "$magic" = 0061736d || ng "/stopwatch_view_bg.wasm の頭が wasm の印でない（${magic}）"
size=$(wc -c <"$tmp/stopwatch_view_bg.wasm" | tr -d ' ')
test "$size" -gt 1048576 || ng "/stopwatch_view_bg.wasm が小さい（${size} byte。1 MB より大きいはず）"
# wasm を読む JavaScript: JavaScript の型で、代わりの物の字が無い。
curl -fsS -D "$tmp/js-head.txt" -o "$tmp/stopwatch_view.js" "$url/stopwatch_view.js"
grep -qi '^content-type: text/javascript' < <(tr -d '\r' <"$tmp/js-head.txt")
if grep -qF 'ci/build-web.sh' "$tmp/stopwatch_view.js"; then
  ng "/stopwatch_view.js が代わりの物"
fi

# 画面と一緒に配る物の許しの文（/licenses/<名>）: 画面の crate の一覧は text で、Rust の std の HTML は、画面より狭い CSP で返る。
# 決めた名のほか（server だけの一覧・musl の文・path の形）は 404。
licenses_csp="default-src 'none'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'"
curl -fsS -D "$tmp/lic-head.txt" -o "$tmp/web.third-party.txt" "$url/licenses/stopwatch-view-web.third-party.txt"
grep -qix 'content-type: text/plain; charset=utf-8' < <(tr -d '\r' <"$tmp/lic-head.txt") || ng "/licenses/stopwatch-view-web.third-party.txt の型が text/plain でない"
test "$(head -n 1 "$tmp/web.third-party.txt")" = "Third-party licenses" || ng "/licenses/stopwatch-view-web.third-party.txt の頭の行が違う"
grep -q '^  - egui' "$tmp/web.third-party.txt" || ng "/licenses/stopwatch-view-web.third-party.txt に画面の crate（egui）が無い"
curl -fsS -D "$tmp/std-head.txt" -o /dev/null "$url/licenses/rust-std-COPYRIGHT.html"
grep -qi '^content-type: text/html' < <(tr -d '\r' <"$tmp/std-head.txt") || ng "/licenses/rust-std-COPYRIGHT.html の型が text/html でない"
grep -qixF "content-security-policy: $licenses_csp" < <(tr -d '\r' <"$tmp/std-head.txt") || ng "/licenses/rust-std-COPYRIGHT.html の CSP が違う"
for lic in stopwatch-view-server.third-party.txt musl-COPYRIGHT ..%2Fstopwatch-view-server; do
  test "$(code "$url/licenses/$lic")" = 404 || ng "/licenses/$lic が 404 でない"
done

# 止める合図（SIGTERM）で、自分から終わるか（PID 1 は受け口が無いと合図を無視し、docker が 10 秒後に SIGKILL で落とす:
# 終わりの code が 137 になる）。起こし直しても答える。
docker stop "$name"
test "$(docker inspect -f '{{.State.ExitCode}}' "$name")" = 0 || ng "SIGTERM で 0 で終わらなかった"
docker start "$name"
up | tee "$tmp/healthz.json"
jq -e '.status == "ok" and .web == "built"' "$tmp/healthz.json" >/dev/null
# 起きた時の行に、バージョン・待ち受ける所・聞く先が出る（grep -q に pipe でつながない: grep が先に終わると、書く側が SIGPIPE で落ちる）。
logs=$(mktemp)
docker logs "$name" >"$logs" 2>&1
grep -q "stopwatch-view .* listen=0.0.0.0:8820 upstream=http://127.0.0.1:8809" "$logs" || ng "起きた時の行が無い"
grep -q 'signal SIGTERM' "$logs" || ng "SIGTERM を受けた行が無い"
rm -f "$logs"
echo "image は動く: ${image}"
