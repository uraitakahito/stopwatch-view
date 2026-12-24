# 変えたこと

版ごとに、画面と、読む先（actions-stopwatch）の要る版と、動かし方（設定・image）が変わったかを書きます。release の workflow は、tag の版の節（`## <版>`）が無いと何も出しません（`ci/check-release-version.sh`）。

## 0.1.0

初めの版です（2026-12-25）。GitHub Actions の run と job が、runner をどれだけ待ち、どれだけ動いたかを、時間の帯と速さの移りで見せます。データは actions-stopwatch の API から読むだけで、データも鍵も token も持ちません。

- **画面: 時間の帯（帯）**: repo ごとに 1 行で、run の試みを始まりの順に重ならない段に置きます。初めの待ちは帯の前の斜めの縞（短い待ちは左の小さな琥珀色の印）、30 秒以上の待ちは行の地に淡い琥珀色、1 分以上の待ちは帯の上の「!」と長さの札（近い札は 1 つにまとめる）で示します。落ちた run は赤い帯と「×」、取り消しは灰色、走っている run は今まで延ばします。時刻の目盛りと時の線は、窓の長さと幅で 1 分〜1 日から選びます。上に 4 つの数の板（run の数・待ちの遅い 1 割・いちばん長い待ち・落ちた数）、下に今に終わる 8 日の 1 時間ごとの帯（押す・掴むと、その時刻へ窓を寄せる）を置きます。
- **画面: 読み直し**: 既定の窓は今に終わる 6 時間で、今に付いて動き、15 秒ごとに読み直します（tab が隠れている間は読まない）。読み直せない時は、前の答えを出したまま「読めていない（最後に読めたのは HH:MM）」を出します。ホイールとつまみで寄せ（1 分〜8 日）、掴んで動かせます。
- **画面: run の板**: 帯で run を押すと、ガラスの板を開き、その試みの job（待ちと動いた所の小さな帯）と、選んだ job の step（長い順）を出します。試みが 2 つ以上なら、試みを選べます。「GitHub で開く ↗」で、その試みの GitHub の画面を新しい tab で開きます。
- **画面: 速さの移り（移り）**: 今に終わる 8 日の、(repo, workflow) ごとの札です。日ごとの run の秒の中ほどの線、遅い 1 割（p90）までの面、待ちの中ほどの点線、落ちた日の「×」と、初めの日からの変わり（%。向きの印付き）を出します。帯の画面の repo の行の右にも、日ごとの中ほどの小さな線を出し、押すと、その repo に絞った移りに替わります。
- **画面: 絞り・URL・言葉・動き**: repo などで絞れます。見方・窓・絞り・選んだ run を URL の `#` に書き、その URL を開けば同じ画面になります。字は日本語と英語です。新しい run は短く出てきますが、ブラウザの「動きを減らす」設定（`prefers-reduced-motion`）では動かさずに出します。
- **server**: 画面の file を配り、読むだけの API を持ちます: `GET /healthz`（版と、埋め込んだ画面が build した物か）・`/api/repos`・`/api/timelines`・`/api/runs/{id}`・`/api/trends`（[画面が読む API](https://uraitakahito.github.io/stopwatch-view/api.html)）。読んだ答えは memory に 30 秒控えます。`Host` が `127.0.0.1`・`localhost` でない要求と、`GET`・`HEAD` のほかの要求は断ります。
- **動かし方**: image は `ghcr.io/uraitakahito/stopwatch-view:v0.1.0`（と `:latest`。arm64）。container の名は `stopwatch-view`、口は host の `127.0.0.1:8820` → 中の 8820 で、host の `127.0.0.1` だけに出します。設定は `STOPWATCH_VIEW_UPSTREAM`（actions-stopwatch の API の聞く先）。起こし方は本の「[動かす](https://uraitakahito.github.io/stopwatch-view/run.html)」。許しの文は image の `/licenses` に入っています。
