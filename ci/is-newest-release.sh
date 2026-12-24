#!/usr/bin/env bash
# release の tag に、名 latest も付けてよいか（いちばん新しい版か）を出す。release の workflow が、置く時に使う。
#   - tag が `v<数>.<数>.<数>` の形（rc など `-` の付く版でない）で、
#   - repo の tag のうち、同じ形の物の中で版がいちばん大きい
# なら `true`、そうでなければ `false` を出す（どちらも exit 0）。前の版の直し（v0.31.1 を v0.32.0 の後に出すなど）で、latest を古い版へ戻さないため。
# tag が repo に無ければ exit 1。試験は ci/test-is-newest-release.sh。
# 使い方: ci/is-newest-release.sh <tag> [repo の folder（既定は今の folder）]
set -euo pipefail

tag=${1-}
root=${2:-.}
form='^v[0-9]+\.[0-9]+\.[0-9]+$'

git -C "$root" rev-parse -q --verify "refs/tags/$tag" >/dev/null || {
  echo "NG: tag「${tag}」が repo に無い" >&2
  exit 1
}
if ! [[ $tag =~ $form ]]; then
  echo false
  exit 0
fi
newest=$(git -C "$root" tag -l 'v*' | grep -E "$form" | sort -V | tail -1)
if [ "$tag" = "$newest" ]; then echo true; else echo false; fi
