#!/usr/bin/env bash
# PR が変えた file が、みな文書（root の README.md と docs/ の下）かを判じる。CI の job `changes` が使い、`true` なら、
# 文書に関わらない重い job（web・image・advisories）を飛ばす。
#   - stdin に、変わった file の path を 1 行に 1 つ渡す（`git diff --no-renames --name-only` の出す形）。
#   - 行が 1 つ以上あり、どの行も `README.md` か、`docs/` の下の path なら `true`、そうでなければ `false` を出す（どちらも exit 0）。
#   - 行が 1 つも無い時と、空の行が在る時は `false`（分からない時は、飛ばさない側に倒す）。
# git は、ASCII でない字や改行を含む path を `"…"` で囲んで出す。囲まれた行は `docs/` で始まらないので `false` になる（同じく、飛ばさない側）。
# 試験は ci/test-docs-only.sh。
# 使い方: git diff --no-renames --name-only <base> <head> | ci/docs-only.sh
set -euo pipefail

# 入力は終わりまで読む（途中でやめると、渡す側の git が SIGPIPE で落ち、pipefail の下で呼ぶ側も落ちる）。
seen=0
only=1
while IFS= read -r path || [ -n "$path" ]; do
  seen=1
  case "$path" in
    README.md | docs/?*) ;;
    *) only=0 ;;
  esac
done
if [ "$seen" -eq 1 ] && [ "$only" -eq 1 ]; then echo true; else echo false; fi
