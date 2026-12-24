# はじめに

stopwatch-view は、GitHub Actions の run と job が、runner をどれだけ待ち、どれだけ動いたかを、時間の帯と速さの移りで見せる画面です。データは actions-stopwatch の API（読むだけ）から読みます。

作りかけです。今あるのは、画面を配るサーバーと、actions-stopwatch を読んで画面の形にして返す API（[画面が読む API](api.md)）と、時間の帯の画面（[画面](screen.md)）です。速さの移りの画面と、run を開く板は、これから足します。

- 画面は egui で書き、WebAssembly にしてブラウザで動かします。
- サーバー（`stopwatch-view-server`）は、画面の file を配り、`/healthz` に答えます。既定では `127.0.0.1` で待ち受け、host の中からだけ届きます。
- データは持ちません（読んだ答えを、memory に 30 秒だけ控えます）。鍵も token も持ちません。
- license は MIT です。
