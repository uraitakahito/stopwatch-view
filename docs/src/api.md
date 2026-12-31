# API の仕様

サーバーは、actions-stopwatch の API（`STOPWATCH_VIEW_UPSTREAM`。[セットアップと起動](run.md)）を読み、画面の形にして返すパスを 4 つ持ちます。どれも `GET`（と `HEAD`）だけで、アクセス制御の層（`Host` は `127.0.0.1` か `localhost` だけ）が前に掛かります。レスポンスの型は `crates/core/src/api.rs` に置き、サーバーと画面が同じ型を使います。

| パス | 中身 | 読む actions-stopwatch の操作 |
|---|---|---|
| `/api/repos` | repo の一覧と、収集の今 | `ListRepos`・`GetCollectorState` |
| `/api/timelines?from=&to=&repo=` | 期間に少しでも重なる run の試み | `ListRunTimelines` |
| `/api/runs/{id}` | run 1 つの試みと、その job・step | `GetRun` |
| `/api/trends?from=&to=&repo=&offset=` | (repo, workflow, 日) ごとの所要時間の推移 | `ListRunTimelines` |

actions-stopwatch は読むだけです。呼ぶ側の crate には repo を足す・外す操作（`PutRepo`・`RemoveRepo`）も在りますが、サーバーは呼びません（`crates/server/tests/read_only.rs` が、サーバーの code の字を見て、読む操作のほかの呼び出しがあれば落とします）。

## レスポンスの形式

- JSON のフィールド名は camelCase です。
- 時刻は RFC 3339 の字（UTC。`2026-12-01T00:00:00Z`）です。無い時は `null` です。
- 長さは整数の秒で、フィールド名の終わりが `Seconds` です（GitHub の時刻は秒までなので、秒より細かくしません）。
- `status`・`conclusion`・`event` などの字は、actions-stopwatch のレスポンスの字（GitHub の語）をそのまま渡します。
- workflow は file の path（`.github/workflows/build.yml`）です。actions-stopwatch は workflow の名を持ちません。

## `GET /api/repos`

`repos` は、記録のある repo を名の順に並べた物です。repo ごとに、名（`name`。`<owner>/<name>`）・`owner`・残す run の始まりの境（`recordedSince`。これより後に始まった run を残す。actions-stopwatch は、repo を足した時を置き、初めの一覧が済むとその 1 日前に戻す）・測っている repo か（`collected`）・最後に run の一覧を取った時（`listedAt`）・次に取得する時（`nextAt`）・続けて取れなかった数（`failures`）・その訳（`error`）を返します。

`collector` は収集の今です: `state`（`running`・`waiting`・`stopped`）・`ok`（`state` が `running` で、取れなかった repo が 1 つも無いか）・`since`・`reason`（待っている・止まっている訳）・`heartbeatAt`（最後に動いていた時）・`resumesAt`（取得を再開する時）。actions-stopwatch は、レスポンスに取得の間隔を持たないので、返しません（`nextAt` で次に取得する時が分かります）。

## `GET /api/timelines`

| 引数 | 中身 |
|---|---|
| `from`・`to` | 期間（`from` 以後、`to` より前）。RFC 3339 の時刻で、どちらも要る。時差の付いた時刻も受け、レスポンスでは UTC にする。長さは **8 日まで** |
| `repo` | この repo（`<owner>/<name>`）の物だけ。書かなければ、repo をまたぐ |

`runs` は、期間に少しでも重なる試み（流し直した run は、試みごとに 1 行）を、始まりの順に並べた物です。行ごとに: `id`（run の id）・`attempt`・`repo`・`workflow`・`runNumber`・`title`（commit の文の 1 行目）・`branch`・`event`・`status`・`conclusion`・`hitTimeLimit`・`queuedAt`（試みの始まり）・`startedAt`（どれかの job が初めて動き出した時）・`finishedAt`（走っていれば `null`）・`seenAt`（GitHub から最後に受け取った時）・`waiting` と `running`（待ちと実行の区間。job の重なりは 1 つにまとめてある）・`jobsKnown`（actions-stopwatch がこの試みの job をもう取得したか。`false` の間は、区間が空か前に取得した時の物）・`waitSeconds`（待ちの区間の和。`jobsKnown` が `false` の時と、続いている区間がある時は `null`）・`durationSeconds`（`queuedAt` から `finishedAt` まで）・`url`（GitHub の画面）。

サーバーは `ListRunTimelines` を 200 行ずつ、頁の終わりまで読んで並べます。行は **20 000 行まで**です。超えれば、そこで切って `truncated: true` を返します（期間の終わりの側の行が欠けます）。

## `GET /api/runs/{id}`

`id` は GitHub の run の id（1 以上の整数）です。`attempts` は、試みをみな番号の順に並べた物で、それぞれに `/api/timelines` の行と同じフィールドと、`jobs` が付きます。job ごとに: `id`・`name`・`status`・`conclusion`・`carriedOver`（前の試みから引き継いだだけの job か）・`runner`・`queuedAt`（runner を待ち始めた時）・`startedAt`・`finishedAt`・`waitSeconds`（runner を待った秒）・`steps`。step ごとに: `number`・`name`・`status`・`conclusion`・`startedAt`・`finishedAt`。

## `GET /api/trends`

引数は `/api/timelines` と同じ物と、`offset`（日の境の、UTC から東への分。日本の時刻なら `540`。既定は `0`。−840〜840）です。ただし、期間の長さは **90 日まで**です。計算は `crates/core/src/trends.rs` の純な関数です。

- 8 日までの期間では、元の行は `/api/timelines` と同じ物（同じキャッシュ）です。行の上限（20 000 行）で切れば `truncated: true` です。
- 8 日より長い期間では、`ListRunTimelines` を 200 行ずつ頁の終わりまで読み、行を持たずに頁ごとに (repo, workflow, 日) へまとめます（行の上限で切りません。1000 頁目を読んでも続きがあれば、そこで切って `truncated: true`）。まとめた結果は、期間・repo・`offset` ごとに **5 分**キャッシュします。

- 数えるのは、期間に始まり（`queuedAt`）、終わった試みだけです。走っている試みは数えません。
- 日は、試みの始まりを `offset` 分ずらした地の日（`YYYY-MM-DD`）です。
- `days` は (repo, workflow, 日) ごとの: `count`（試みの数）・`medianDurationSeconds`・`p90DurationSeconds`（run の秒）・`waitCount`（待ちの秒の分かる試みの数。job をまだ取得していない試みは `count` に入り、ここには入らない）・`medianWaitSeconds`・`p90WaitSeconds`（待ちの秒。`waitCount` が 0 なら `null`）・`failures`（`conclusion` が `failure`・`timed_out`・`startup_failure` の数）。
- 中央値と 90 % の値は、**最も近い順位**（nearest-rank）で決めます: 小さい順に並べた n 個の値の、`ceil(p / 100 × n)` 番目（1 から数える）。間の値は作らず、中央値も 2 つの値の平均にしません（4 つの値 10・20・30・40 の中央値は 20、90 % は 40）。
- `summaries` は (repo, workflow) ごとの、試みのある初めの日（`firstDay`）と終わりの日（`latestDay`）の比べです: 終わりの日の `latestCount`・`latestMedianDurationSeconds`・`latestMedianWaitSeconds` と、初めの日からの中央値の変わり（`durationChangePercent`・`waitChangePercent`。% で小数 1 桁）。どちらかの日の試みが 5 つより少ない・日が 1 つだけ・初めの日の値が 0 なら、変わりは `null` です（待ちの変わりは、試みの数の代わりに `waitCount` で見ます）。
- `truncated` は、元の行を切ったか（8 日までは行の上限、より長ければ頁の上限）です。

## キャッシュ

読んだレスポンスは、memory の中に **30 秒**キャッシュします（サーバーを再起動すれば消えます）。鍵は、パスと、そろえた引数（時刻は UTC にした値）です。`/api/timelines` と 8 日までの `/api/trends` は、同じ期間と repo なら同じキャッシュを使います（8 日より長い `/api/trends` は、上のとおり 5 分）。同じ鍵の要求が同時に来たら、actions-stopwatch に要求を送るのは 1 つだけで、ほかはそのレスポンスを待ちます。取得できなかった時はキャッシュしません。

## タイムアウト

| パス | 長さ |
|---|---|
| `/api/timelines`・`/api/trends` | 60 秒（頁を終わりまで読むので長い） |
| `/api/repos`・`/api/runs/{id}` | 10 秒 |
| ほかのパス（画面の file・`/healthz` など） | 5 秒 |

actions-stopwatch への 1 回の要求は、8 秒まで待ちます（actions-stopwatch は 5 秒で諦めてレスポンスを返します）。送り直しはしません。

## エラー

エラーのレスポンスは、アクセス制御の層が要求を断る時のレスポンスと同じ形式です: header `X-Amzn-Errortype` に型の名、本文は `{"message": 日本語の字, "code": 字の鍵, "values": 差し込む値}`。

| 状態 | 型 | `code` | いつ |
|---|---|---|---|
| 400 | `ValidationException` | `errors.query.time`・`errors.query.order`・`errors.query.window`・`errors.query.repo`・`errors.query.offset`・`errors.query.runId` | 引数の形が違う（時刻でない・`from` が `to` より前でない・8 日（`/api/trends` は 90 日）より長い・repo の形が違う・`offset` が整数でないか ±840 の外・run の id が 1 以上の整数でない） |
| 404 | `NotFound` | `errors.notFound.run`・`errors.notFound.repo` | 名指した run・repo が actions-stopwatch に無い |
| 502 | `BadGateway` | `errors.upstream.status`（`values.n` に actions-stopwatch の状態の code）・`errors.upstream.unreadable` | actions-stopwatch がエラーを返した・レスポンスを読めない |
| 503 | `Unavailable` | `errors.upstream.unreachable`・`errors.upstream.busy`・`errors.tooSlow.seconds` | actions-stopwatch に届かない・レスポンスが来ない・混んでいる（503）・パスのタイムアウト |

actions-stopwatch からデータを取得できなかった時は、サーバーの記録（stdout）に、操作の名と訳を 1 行残します。レスポンスには、決まった字だけを出します。
