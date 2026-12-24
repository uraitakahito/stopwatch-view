# 動かす

今は、手元で試す動かし方だけを書きます。container で動かす手順は、v0.1.0 を出す時に足します（container の名は `stopwatch-view`、port は `8820`）。

## 設定

設定は環境変数 2 つです。形が違えば、訳を出して起きません。空の値は、書かないのと同じです。

| 名 | 中身 | 既定 |
|---|---|---|
| `STOPWATCH_VIEW_LISTEN` | 待ち受ける所。port を `0` にすると、空いた port を OS が選び、起きた時の記録の行に出る | `127.0.0.1:8820` |
| `STOPWATCH_VIEW_UPSTREAM` | actions-stopwatch の API の聞く先。`http://<host>:<port>` の形（host は英数字と `.`・`-`、port は 1〜65535。後ろの `/` 1 つは受ける。パス・`https://`・利用者の名は受けない）。画面が読むパス（[画面が読む API](api.md)）が問われた時に聞く（起きる時には聞かない） | `http://127.0.0.1:8809` |

## 手元で試す

手元で試す時は、port `18820` で起こします（`8820` は、動かしているサービスの port）。

```sh
ci/build-web.sh   # 画面を WebAssembly にして、サーバーが埋め込む置き場（crates/server/web/）に置く
STOPWATCH_VIEW_LISTEN=127.0.0.1:18820 cargo run --bin stopwatch-view-server
```

ブラウザで `http://127.0.0.1:18820/` を開くと、今に終わる 6 時間の時間の帯が出ます（[画面](screen.md)）。止めるのは Ctrl-C です。

`ci/build-web.sh` を流さずに起こすと、画面の代わりの物が埋め込まれ、ブラウザには「画面を起こせません」の字が出ます。`/healthz` の `web` の欄で、どちらかが分かります（`built` か `placeholder`）。

```sh
curl -s http://127.0.0.1:18820/healthz
# {"now":"…","status":"ok","version":"0.0.0","web":"built"}
```

起きた時の記録の行には、版・待ち受ける所・聞く先が出ます。

```text
stopwatch-view 0.0.0 listen=127.0.0.1:18820 upstream=http://127.0.0.1:8809
```
