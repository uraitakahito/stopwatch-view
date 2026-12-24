#!/usr/bin/env bash
# ci/docs-only.sh の試験。変わった file の path の並びを stdin に渡し、出る字と exit を見る。
# 期待と違えば、その場合を出して exit 1。CI の job `test` が流す。
# 使い方: ci/test-docs-only.sh
set -euo pipefail

here=$(cd "$(dirname "$0")" && pwd)
script="$here/docs-only.sh"
fail=0

# $1 は場合の名、$2 は期待する出力（true・false）、$3 は stdin に渡す字（printf の形。`\n` で行を分ける）。
expect() {
  local name=$1 want=$2 got
  # shellcheck disable=SC2059
  got=$(printf "$3" | "$script" 2>&1) || got="NG（exit $?）"
  if [ "$got" = "$want" ]; then
    echo "ok: ${name}（${got}）"
  else
    echo "NG: ${name}: ${got}（期待は ${want}）" >&2
    fail=1
  fi
}

expect "README.md だけ" true 'README.md\n'
expect "docs/ の下だけ（本のページ）" true 'docs/src/index.md\n'
expect "docs/ の下だけ（本の設定とページ）" true 'docs/book.toml\ndocs/src/run.md\ndocs/src/development.md\n'
expect "README.md と docs/ の下" true 'README.md\ndocs/src/index.md\n'
expect "終わりに改行の無い入力" true 'README.md\ndocs/src/run.md'
expect "文書と code" false 'README.md\ncrates/core/src/lib.rs\n'
expect "code が先、文書が後" false 'crates/core/src/lib.rs\ndocs/src/index.md\n'
expect "code だけ" false 'crates/app/src/lib.rs\n'
expect "変わった file が無い" false ''
expect "空の行が在る" false 'README.md\n\ndocs/src/index.md\n'
expect "root のほかの文書" false 'CHANGELOG.md\n'
expect "root でない README.md" false 'crates/app/README.md\n'
expect "README.md で始まる別の名" false 'README.md.orig\n'
expect "docs で始まる別の folder" false 'docs-old/index.md\n'
expect "docs という名の file" false 'docs\n'
expect "docs/ だけ（下の名が無い）" false 'docs/\n'
expect "docs/ の外の docs/（crates/app の下）" false 'crates/app/docs/index.md\n'
expect "workflow の file（本の workflow も）" false '.github/workflows/docs.yml\n'
expect "CI の script" false 'ci/docs-only.sh\n'
expect "依存の lock" false 'Cargo.lock\ndocs/src/index.md\n'
expect "git が囲んで出した path（ASCII でない字）" false '"docs/src/\\346\\227\\245.md"\n'
expect "前に空白の在る行" false ' docs/src/index.md\n'

# 行の多い入力で、code が初めに在る時も、終わりまで読んで exit 0（途中でやめて、渡す側を SIGPIPE で落とさない）。
many() {
  echo crates/core/src/lib.rs
  for i in $(seq 1 50000); do echo "docs/src/page-$i.md"; done
}
got=$(many | "$script" 2>&1) || got="NG（exit $?）"
if [ "$got" = false ]; then
  echo "ok: 行の多い入力（code が初め。pipefail の下で exit 0。${got}）"
else
  echo "NG: 行の多い入力（code が初め）: ${got}（期待は false）" >&2
  fail=1
fi

if [ "$fail" -ne 0 ]; then
  echo "docs-only.sh の試験に落ちた" >&2
  exit 1
fi
echo "docs-only.sh の試験: 通った"
