# release を出す

image は public で、だれでも取って中を見られます。**出すのは release の workflow（`.github/workflows/release.yml`）だけ**で、手元から `push` しません（手元の build には、commit していない file と、自分の home の path が入りえます）。stopwatch-view に CLI は無いので、release に付ける file もありません（許しの文は image の `/licenses` に入ります）。

1. `Cargo.toml` の `[workspace.package]` の `version` を上げ（`Cargo.lock` の `stopwatch-view`・`stopwatch-view-app`・`stopwatch-view-core` のバージョンも替わります。`cargo update -w --offline`）、`CHANGELOG.md` に `## <version>` の節を足す PR を merge します（tag は打ち直さないので、tag の前に替えます）。節には、actions-stopwatch の側に要る事（要るバージョンなど）と、動かし方（image・設定・container の名・口）が変われば書きます。
2. main のその commit に tag `v<version>` を打ち、tag を push します。
3. workflow の `check`（書き込みの権限が無い）が、tag が `Cargo.toml` の初めの `version = "…"` と合い CHANGELOG.md にその節があるか（`ci/check-release-version.sh`）・tag が main の上にあるか・image の中身の一覧・設定・秘密の走査（下の「image に入る物」）・動くか（`ci/smoke-image.sh`）を見ます。build の段の元の image は、CI と同じく `ci/pull-image.sh` で ECR Public から先に取ります（取りの量の上限で断られたら、mirror.gcr.io から同じ digest で取り、`--build-context` で build に渡します）。**1 つでも落ちれば、`push` は動かず、image は出ません。**
4. `push`（`packages: write` と、release を書くための `contents: write`）が、確かめたその image（作り直さない）を `ghcr.io/uraitakahito/stopwatch-view:v<version>` に置き、release に image の名・digest・CHANGELOG.md のそのバージョンの節・中身の一覧を書きます。置くのは、同じ tag が ghcr.io に無いと確かに分かった時だけです（`ci/check-image-absent.sh`）。もうあれば止め、あるか無いかを確かめられない時も、3 度試してから何も置かずに止めます。「在るか無いかを決められない」で落ちた時は、ghcr.io が戻ってから、落ちた job から流し直します（`gh run rerun <release の run の id> --failed`）。その後、job `latest` が、いちばん新しいバージョン（rc でなく、repo の `v<数>.<数>.<数>` の tag でバージョンがいちばん大きい物。置く直前に `ci/is-newest-release.sh` で判じる）なら、置いた image に名 `latest` も付け、取り直して同じ digest かを見ます（[セットアップと起動](run.md) の「起動する」が `latest` を取ります）。rc と、新しいバージョンの tag がもう在る時（前のバージョンの直しなど）は付けません。job `latest` が落ちても、バージョンの image と release はもう出ています。その job だけを流し直します（手元から `latest` を置きません）。
5. release の digest を書き留め、中身の一覧が「`stopwatch-view-server` と `licenses`（file 6 つ。下の「image に入る物」）だけ」であることを見ます（この時、image はもう public です。違っていたら、すぐ下の「機微な物が出てしまった時」をします）。
6. 同じ tag の push で、docs の workflow（`.github/workflows/docs.yml`）が本を GitHub Pages（https://uraitakahito.github.io/stopwatch-view/）に出します。出たのを見ます。
7. 動かしている所で、[セットアップと起動](run.md) の「バージョンを上げる」をします（初めのバージョンなら「起動する」）。取った image の digest が、5 で書き留めた digest と同じかを見ます。動かし方が変わったバージョンなら、[セットアップと起動](run.md) の頁も同じ PR で直してあるかを見ます。

- 出した tag は打ち直しません（digest が変わり、書き留めた値と合わなくなります）。直す時は、次のバージョンを出します。
- **rc**: tag に `-rc.` の付く物（`v<バージョン>-rc.<n>`。`Cargo.toml` のバージョンも `CHANGELOG.md` の節も `<バージョン>-rc.<n>`）は、GitHub の pre-release にします。作り方と確かめは、ほかの tag と同じです。
- image は `Containerfile` で作ります（build の段で、画面を WebAssembly にし（`ci/build-web.sh`）、それを埋め込んだ server の crate `crates/server`（package `stopwatch-view`）の binary `stopwatch-view-server` を作って、`/stopwatch-view-server` に置きます）。確かめは `ci/smoke-image.sh <image>`。
- **戻す時**: 前のバージョンの image で起動し直すだけです（data を持たないので、戻す物はありません。[セットアップと起動](run.md) の「戻す」）。
- **機微な物が出てしまった時**: GitHub の package の画面で、そのバージョンを消します。秘密なら、すぐ替えます（消しても、pull した人の手元には残る前提で動きます）。直して次のバージョンを出し、`ci/` の決まりに、同じ物を止める形を足します。
- **置いた時から public**: この repo は public で、image に repo を指す label を付けて置くので、package は初めの release から、だれでも pull できる見込みです。人が見られるのは、tag を打つ前だけです。だから、3 の確かめを push の前に置いてあり、決まりを緩める PR（`ci/` の file・`.dockerignore`・`Containerfile`）は、よく見てから merge します。

## GitHub の側で 1 度だけ要る設定

初めの release の前に、repo の設定を見ます（workflow の file だけでは決まらない物）。

| 設定 | 所 | 無いと |
|---|---|---|
| GitHub Pages を GitHub Actions から出す | Settings → Pages → Build and deployment → Source を「GitHub Actions」に | docs の workflow の job `deploy` が落ち、本が出ない |
| `github-pages` の環境に、tag `v*` からの deploy を許す | Settings → Environments → `github-pages` → Deployment branches and tags に、tag の決まり `v*` を足す | tag の push で動いた job `deploy` が、環境の決まりで断られる |
| ghcr.io の package が公開か | 初めの release の後に、repo の Packages → `stopwatch-view` → Package settings の visibility を見る。private なら public に替える | image の pull が、login の無い環境で断られる |

- release の workflow が要る権限（`packages: write`・`contents: write`）は、workflow の file が job ごとに書いています。repo の設定で足す物はありません。

## image に入る物

image は外に出す物なので、入ってよい物を決めてあり、CI（job `image` と release の `check`。どちらも `ci/check-image.sh`）が毎回確かめます。1 つでも違えば落ちます。

| 見る物 | 決まり | 書いてある所 |
|---|---|---|
| build の中に入る物 | 名指した source と、画面を build する script だけ | `.dockerignore` |
| image の file | binary 1 つ（`stopwatch-view-server`）と、許しの文の `/licenses`（file 6 つ）だけ。layer は 2 枚 | `ci/image-contents.txt` |
| 許しの文（`/licenses`） | 第三者の crate の一覧（server の `stopwatch-view-server.third-party.txt` と、画面の wasm の `stopwatch-view-web.third-party.txt`。cargo-about が build の段で `Cargo.lock` から作る）・Rust の std とその依存の `rust-std-COPYRIGHT.html`・static に入る musl libc の `musl-COPYRIGHT`・LICENSE の file も authors も持たない crate の著作権の行の `third-party-holders.txt`・stopwatch-view の `stopwatch-view-LICENSE` | `about.toml`・`about.hbs`・`licenses/`・`ci/check-licenses.sh` |
| 設定 | 環境変数は待ち受けの 1 つだけ（接続先は、動かす時に渡す）。label は `org.opencontainers.image.source`・`version`・`revision` だけ。開ける port は 8820 だけ | `ci/check-image.sh` の頭 |
| binary の中の字 | home の path・mail の形・秘密の鍵や token の頭が無い。gitleaks も掛ける（source にも） | `ci/scan-binary.sh`・`ci/strings-deny.txt`・`ci/strings-allow.txt` |
| 動くか | 空の image の中で起動し、`/healthz` の `web` が `built` で、断るべき物を断り、止める合図で終わって再起動できる | `ci/smoke-image.sh <image>` |

- build に秘密は要りません。`Containerfile` に `ARG` を書かず、`--build-arg`・`--secret` を使いません。label は、release の workflow が `--label` で付ける 3 つだけです。
- 出どころの記録（provenance・SBOM）は付けません。付ける時は、中身を見てからにします。
- 決まりを変える時（file を足す・通す字を足す）は、PR で見える形で上の file を直します。
