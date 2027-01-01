# stopwatch-view

GitHub Actions の run と job が、runner をどれだけ待ち、どれだけ動いたかを、タイムラインと所要時間の推移で見せる画面。データは actions-stopwatch の API から読む。

A screen that shows how long GitHub Actions runs and jobs waited for a runner and how long they ran, as timelines and trends. It reads its data from the actions-stopwatch API.

## ドキュメント

<https://uraitakahito.github.io/stopwatch-view/>

- [セットアップと起動](https://uraitakahito.github.io/stopwatch-view/run.html)（release の image を、Docker・Podman・Apple Container などの container ランタイムで、host の `127.0.0.1:8820` だけに出して動かす）
- [画面](https://uraitakahito.github.io/stopwatch-view/screen.html)
- [API の仕様](https://uraitakahito.github.io/stopwatch-view/api.html)
- [release を出す](https://uraitakahito.github.io/stopwatch-view/release.html)
- [開発](https://uraitakahito.github.io/stopwatch-view/development.html)

バージョンごとに変えたことは [CHANGELOG.md](CHANGELOG.md)。

## License

[MIT](LICENSE)。release の image には、第三者の crate・Rust の std・musl libc の許しの文を `/licenses` に入れてある（画面と一緒に配る物の一覧は、server が `/licenses/` のパスでも返す）。
