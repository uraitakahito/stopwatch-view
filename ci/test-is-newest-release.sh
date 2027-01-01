#!/usr/bin/env bash
# ci/is-newest-release.sh の試験。一時の git repo に tag を打ち、出る字と exit を見る。
# 期待と違えば、その場合を出して exit 1。CI の job `test` が流す。
# 使い方: ci/test-is-newest-release.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
script="$here/is-newest-release.sh"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
fail=0

git -C "$work" init -q
git -C "$work" -c core.hooksPath=/dev/null -c user.name=t -c user.email=t@example.invalid commit -q --allow-empty -m 1
for t in v0.9.0 v0.10.0 v0.10.1-rc.1 v0.8.5 v0.11.0-rc.1; do git -C "$work" tag "$t"; done

# $1 は場合の名、$2 は期待する出力（true・false。exit 1 を期待するなら NG）、$3 は tag。
expect() {
  local name=$1 want=$2 got
  got=$("$script" "$3" "$work" 2>&1) || got="NG（exit $?）"
  case "$want:$got" in
    NG:NG*) got=NG ;;
  esac
  if [ "$got" = "$want" ]; then
    echo "ok: ${name}（${got}）"
  else
    echo "NG: ${name}: ${got}（期待は ${want}）" >&2
    fail=1
  fi
}

expect "いちばん新しいバージョン（0.10.0 は 0.9.0 より新しい。字の順でなくバージョンの順）" true v0.10.0
expect "古いバージョン" false v0.9.0
expect "新しいバージョンの後に出した、前のバージョンの直し" false v0.8.5
expect "rc は付けない（バージョンが大きくても）" false v0.11.0-rc.1
expect "rc は付けない" false v0.10.1-rc.1
expect "repo に無い tag" NG v9.9.9
expect "tag が空" NG ""

if [ "$fail" -ne 0 ]; then
  echo "is-newest-release.sh の試験に落ちた" >&2
  exit 1
fi
echo "is-newest-release.sh の試験: 通った"
