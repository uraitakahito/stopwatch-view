#!/usr/bin/env bash
# 字の見張り（ci/check-wording.sh）が、悪い例を「当たった」訳で落とすかを見る（当てなければ落とす）。
# 終了コードだけでなく、当たった file と行と NG の行が stderr に出ることまで見る（script が壊れて落ちただけ、を通さない）。
# 断る字は、この file にそのまま書かない（書くと、この file が見張りに当たる）。2 つに分けた字をつないで作る。
# 使い方: ci/test-check-wording.sh
set -euo pipefail
here=$(cd "$(dirname "$0")" && pwd)

fail() {
  echo "NG: $*" >&2
  exit 1
}

tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

# 悪い例 1 つ: 3 行目に字を置き、exit 1 で、stderr に「<file>:3:」と「NG: 」が出る。
expect_hit() {
  local file=$1 err status=0
  err=$("$here/check-wording.sh" "$file" 2>&1 >/dev/null) || status=$?
  [ "$status" -eq 1 ] || fail "$file: exit 1 でない（${status}）"
  grep -qF "$file:3:" <<<"$err" || fail "$file: 当たった file と行が出ない: $err"
  grep -q '^NG: ' <<<"$err" || fail "$file: NG の行が出ない: $err"
}
bad() {
  local name=$1 line=$2
  printf '# 見張りの試し\n\n%s\n' "$line" >"$tmp/$name"
  expect_hit "$tmp/$name"
}

n=0
for word in "ros""ter" "Cast""list" "PAGE""TRAY" "artifact""-shelf" "artifact""_shelf" "her""dr" "Light""board"; do
  n=$((n + 1))
  bad "name-$n.md" "この画面は ${word} と一緒に使う。"
done
bad mac.md "この Ma""c で動かす。"
bad home.rs "const HOME: &str = \"/Users/""someone/x\";"
bad machine.md "stopwatch-view を動かす機""械の負荷。"

# 空白を含む folder に置いた file も当てる（file の名を 1 つずつ渡せているか）。
mkdir "$tmp/with space"
cp "$tmp/mac.md" "$tmp/with space/bad.md"
expect_hit "$tmp/with space/bad.md"

# 当たらない file は exit 0。
printf '# 見張りの試し\n\nmacOS でも動く。形を機械で確かめる。actions-stopwatch を読む。\n' >"$tmp/good.md"
"$here/check-wording.sh" "$tmp/good.md" >/dev/null 2>&1 || fail "当たらない file で落ちた"

# 見る file が無ければ exit 1。
status=0
"$here/check-wording.sh" "$tmp/nothing-here" >/dev/null 2>&1 || status=$?
[ "$status" -eq 1 ] || fail "見る file が無いのに exit 1 でない（${status}）"

echo "ok: 字の見張りは、ほかの道具の名 ${n} つ・1 台を指す語・home の path・コンピューターを指す「機械」と空白のある path を当て、当たらない file を通す"
