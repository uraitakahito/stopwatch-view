# はじめに

stopwatch-view は、GitHub Actions の run と job が、runner をどれだけ待ち、どれだけ動いたかを、タイムラインと所要時間の推移で見せる画面です。データは actions-stopwatch の API（読むだけ）から読みます。

画面を配るサーバーと、actions-stopwatch を読んで画面の形にして返す API（[API の仕様](api.md)）と、タイムラインの画面・所要時間の推移の画面・run を開く板（[画面](screen.md)）があります。起動の手順は [セットアップと起動](run.md)、バージョンの出し方は [release を出す](release.md) にあります。

- 画面は egui で書き、WebAssembly にしてブラウザで動かします。
- サーバー（`stopwatch-view-server`）は、画面の file を配り、`/healthz` に応答します。既定では `127.0.0.1` で待ち受け、host の中からだけ届きます。
- データは持ちません（読んだレスポンスを、memory に 30 秒（8 日より長い推移は 5 分）だけキャッシュします）。鍵も token も持ちません。
- license は MIT です。
