#!/usr/bin/env bash
# 定義の写し（model/actions-stopwatch/）が、actions-stopwatch の release の tag（ci/upstream.env の ACTIONS_STOPWATCH_TAG）の
# model/model/ の file と、1 byte も違わないかを見る（CI の job model が流す）。
# 写しの file を 1 つずつ、GitHub の raw（https://raw.githubusercontent.com/uraitakahito/actions-stopwatch/<tag>/model/model/<名>）から取って比べる。
# tag の側の file の並びは、GitHub の API で読む（写しに無い file が tag に在れば、写し漏れとして落とす）。
# 違う・写しに無い・tag に無い file があれば、file の名を出して exit 1。網に出られない時も exit 1（黙って通さない）。
# 要る物: curl・jq・diff。
# 使い方: ci/check-model-copy.sh
# macOS の bash（3.2）でも動く書き方にする。
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
ng() {
  echo "NG: $*" >&2
  exit 1
}
# ci/upstream.env は、名=値 の行だけを読む（source しない）。
tag=$(sed -n 's/^ACTIONS_STOPWATCH_TAG=//p' "$root/ci/upstream.env")
version=$(sed -n 's/^ACTIONS_STOPWATCH_VERSION=//p' "$root/ci/upstream.env")
grep -Eqx 'v[0-9]+\.[0-9]+\.[0-9]+' <<<"$tag" || ng "ci/upstream.env の ACTIONS_STOPWATCH_TAG= の行を読めない（${tag}）"
[ "$tag" = "v$version" ] || ng "ci/upstream.env の ACTIONS_STOPWATCH_TAG（${tag}）と ACTIONS_STOPWATCH_VERSION（${version}）が合わない"

repo=uraitakahito/actions-stopwatch
raw="https://raw.githubusercontent.com/$repo/$tag/model/model"
copy="$root/model/actions-stopwatch"
# つなぎの一時の失敗は、少し待って送り直す（ci/gen.sh と同じ）。404 などの書き違いは早く落とす。
CURL_RETRY=(--retry 5 --retry-connrefused --retry-delay 5 --connect-timeout 20 --max-time 60)
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

# tag の model/model/ の file の並び。CI では GITHUB_TOKEN を付けて読む（認証の無い API の問いは、runner の IP ごとに数えられる）。
# token は命令の行に書かず、$work の中の file から -H @ で渡す（ps にも log にも出さない）。
auth=()
if [ "${GITHUB_ACTIONS:-}" = true ] && [ -n "${GITHUB_TOKEN:-}" ]; then
  (umask 077 && printf 'Authorization: Bearer %s\n' "$GITHUB_TOKEN" >"$work/auth")
  auth=(-H "@$work/auth")
fi
curl -fsSL "${CURL_RETRY[@]}" ${auth[@]+"${auth[@]}"} -H 'Accept: application/vnd.github+json' -o "$work/list.json" \
  "https://api.github.com/repos/$repo/contents/model/model?ref=$tag" ||
  ng "$repo の $tag の model/model/ の並びを読めない"
upstream=$(jq -r '.[] | select(.type == "file") | .name' "$work/list.json" | LC_ALL=C sort) ||
  ng "$repo の $tag の model/model/ の並びを JSON として読めない"
[ -n "$upstream" ] || ng "$repo の $tag の model/model/ に file が無い"
local_files=$(cd "$copy" && find . -type f | sed 's|^\./||' | LC_ALL=C sort)

bad=0
if [ "$upstream" != "$local_files" ]; then
  echo "file の並びが違う（< は ${tag}、> は model/actions-stopwatch/）:" >&2
  diff <(echo "$upstream") <(echo "$local_files") >&2 || true
  bad=1
fi
for f in $upstream; do
  [ -f "$copy/$f" ] || continue
  curl -fsSL "${CURL_RETRY[@]}" -o "$work/$f" "$raw/$f" || ng "$raw/$f を取れない"
  if cmp -s "$work/$f" "$copy/$f"; then
    echo "同じ: model/actions-stopwatch/${f}（$tag の model/model/${f}）"
  else
    diff "$work/$f" "$copy/$f" | head -20 >&2 || true
    echo "NG: model/actions-stopwatch/$f が $tag の model/model/$f と違う（上の行）。tag の file をそのまま写す" >&2
    bad=1
  fi
done
[ "$bad" = 0 ] || exit 1
echo "ok: model/actions-stopwatch/ は actions-stopwatch の $tag の model/model/ と同じ"
