# 画面の字（日本語）。英語の字は ../en/main.ftl に、同じ名で置く（どちらにも同じ名が在るかは、src/i18n.rs の試験が見る）。
# 引数（{ $名 }）は画面が埋める。長さ（{ $d } など）は、画面が言葉ごとに字にした物（duration-*）。

## 上の段

tab-timeline = タイムライン
tab-trends = 推移
chip-repo = repo: { $value }
chip-workflow = workflow: { $value }
chip-result = 結果: { $value }
all = すべて
clear-filter = 絞りを外す
result-timeline-only = 結果の絞りは、タイムラインだけに効く
# 絞りの一覧の選び 1 つ（名と、数）。
choice = { $label }（{ $n }）
timeline-period = { $repos } repo ・ { $from }〜{ $to }（{ $offset }）
with-truncated = { $text } ・ 行の上限で切った（終わりの側が欠けている）
with-since = { $text } ・ 記録は { $day } から
stale = 読めていない（最後に読めたのは { $time }）

## 窓の長さ

span-days = { $d } 日
span-hours = { $h } 時間
span-minutes = { $m } 分
span-hours-minutes = { $h } 時間 { $m } 分

## 4 つの数の板

kpi-runs = この { $span }の run
kpi-p90-wait = 待ちの遅い 1 割（p90）
kpi-max-wait = いちばん長い待ち
kpi-failures = 落ちた
runs-count = { $n } 本
long-waits-none = 長い待ち（1 分以上）は無い
long-waits = 長い待ち { $n } 本 →

## タイムライン

failed = 読めません: { $why }
loading = 読んでいます…
no-runs-window = この窓に run はありません
overview-label = 8 日（掴んで時の窓を動かす）
badge-one = ! { $longest }
badge-many = ! ×{ $n } ・ いちばん長い { $longest }
see-trends = この repo の所要時間の推移を見る

## 結果

result-success = 成功
result-failure = 失敗
result-timed-out = 時間切れ
result-startup-failure = 起こせず
result-cancelled = 取り消し
result-skipped = 飛ばした
result-finished = 終わった
result-queued = 待っている
result-running = 走っている
result-not-run = 動かなかった

## 重ねた中身と、run の板の頭

no-title = （題なし）
no-branch = （branch なし）
attempt-nth = { $n } 度目
unknown = 分からない
still-running = { $d }（続いている）
run-tooltip = 待ち { $wait } ・ 長さ { $length } ・ { $result }
run-head = { $result } ・ 待ち { $wait } ・ 長さ { $length }
day-tooltip-duration = 中央値 { $median } ・ 遅い 1 割 { $p90 }
day-tooltip-count = { $n } 本 ・ runner 待ちの中央値 { $wait } ・ 落ちた { $failures } 本
day-tooltip-open = 押すと、この日のタイムラインへ

## 所要時間の推移

trends-period = { $repos } repo ・ { $days } 日（{ $from }〜{ $to }・{ $offset }）
trends-period-empty = { $days } 日
trends-none = この { $days } 日に終わった run はありません
trends-none-repo = この repo には、この { $days } 日に終わった run がありません
trends-none-workflow = この workflow には、この { $days } 日に終わった run がありません
trends-legend = 線 = 日ごとの run の秒の中央値 ・ 面 = 遅い 1 割（p90）まで ・ 中抜きの点 = その日の run が 5 本より少ない ・ 点線 = runner 待ちの中央値 ・ × = 落ちた
cards-less = 上から { $n } 個に戻す ▴
cards-more = ほか { $n } 個 ▾
cards-range = { $first }〜{ $last } 個目 / { $n } 個（ホイールで送る）
change-since = { $change }（{ $since } 比）
median-wait = runner 待ち { $d }（中央値）
wait-label = runner 待ち

## run の板

no-attempts = 試みがありません
open-github = GitHub で開く ↗
jobs-head = job（{ $n }）
more-items = ほか { $n } 個
steps-head = { $job } の step（{ $how }）
steps-run-order = run の順
steps-longest = 長い順
no-steps = step はありません
carried-over = 前の試みから
wait-of = 待ち { $d }
tick-hours = { $n }時間
tick-minutes = { $n }分
tick-seconds = { $n }秒

## 長さ（{ $ss }・{ $mm } は 2 桁にそろえた秒・分）

duration-s = { $s }秒
duration-ms = { $m }分{ $ss }秒
duration-hm = { $h }時間{ $mm }分

## 読めない訳

error-shape = 答えの形が違う
error-unreachable = server に届かない
error-status = server が { $status } を返した
