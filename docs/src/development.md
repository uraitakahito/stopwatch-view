# 開発

## 道具

Rust は `rustup` で入れる（Homebrew の `rust` は `rust-toolchain.toml` を読まない）。バージョンは `rust-toolchain.toml` が決め、この repo の中で `cargo` を打つと、そのバージョンと、画面を WebAssembly にする時の target（`wasm32-unknown-unknown`）が入って使われる。

Rust のバージョンを上げる時は、`Containerfile` の build の段の image（`rust:<バージョン>-alpine`）の tag と digest も一緒に替える。この image は、Docker Hub でなく ECR Public（`public.ecr.aws/docker/library/rust`。Docker の公式の image の写し）から取る。ECR Public が、取り元の IP の取りの量の上限（login 無しは IP ごとに月 500 GB。GitHub の runner は IP を分け合うので、待っても直らない）で断った時だけ、CI と release は、同じ digest の物を mirror.gcr.io（`mirror.gcr.io/library/rust`。Google の Docker Hub の写し）から取り、`docker build --build-context` で `FROM` の名をそれに替える（`ci/pull-image.sh --contexts`）。digest は `docker buildx imagetools inspect public.ecr.aws/docker/library/rust:<バージョン>-alpine` の `Digest`。バージョンを上げたら、mirror.gcr.io にも同じ digest があるかを `docker buildx imagetools inspect mirror.gcr.io/library/rust:<バージョン>-alpine` で見る（無くても、ふだんの ECR Public の取りは変わらない。断られた時の予備が「在らない」で落ちるだけ）。

CI の job `advisories` の cargo-deny は、release の binary をバージョンと checksum で固定して置く。上げる時は `.github/workflows/ci.yml` の `CARGO_DENY_VERSION` と `CARGO_DENY_SHA256` を一緒に替える（checksum は、[cargo-deny の release](https://github.com/EmbarkStudios/cargo-deny/releases) に付いている `…-x86_64-unknown-linux-musl.tar.gz.sha256` の値）。

依存の crate は、公開から 2 日たっていないバージョンを新しく選ばない（`.cargo/config.toml`。`Cargo.lock` にあるバージョンは、そのまま使う）。

```sh
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo clippy --locked --target wasm32-unknown-unknown -p stopwatch-view-app -- -D warnings   # wasm の時だけ build する code（ブラウザの入口）
cargo test --locked              # 画面（wasm）は build せず、代わりの物を埋め込んだ server で流す
cargo test --locked -p actions_stopwatch_client   # 定義から作った呼ぶ側の crate の、定義の例から作った試験
ci/gen.sh --check                # 定義（model/）から作り直した crate が、入れてある物と同じか（下の「actions-stopwatch の定義」）
ci/check-model-copy.sh           # 定義の写しが、actions-stopwatch の tag の物と同じか（網に出る）
ci/check-wording.sh              # repo の字に、1 台の環境や人の手元を指す言い方と、コンピューターを指す「機械」と、ほかの道具の名が無いか
ci/test-check-wording.sh         # 上の見張りが、悪い例を当てるか
ci/test-docs-only.sh             # PR が文書だけを変えたかの判じ（ci/docs-only.sh。CI の job changes が使う）の試験
ci/test-docs-build.sh --with-mdbook   # 本の作りの検査（ci/docs-build.sh）の試験（偽の mdbook と、本物の mdbook で欠けた本の写し）
ci/test-pull-image.sh            # image の取りのやり直し（ci/pull-image.sh）の試験（偽の docker で打つ）
cargo deny --workspace check advisories licenses   # 依存の弱点と license（cargo-deny が要る。CI の job advisories）
ci/build-web.sh                  # 画面を WebAssembly にして、server が埋め込む置き場に置く
(cd e2e && pnpm install --frozen-lockfile && pnpm test)   # 画面のブラウザの試験（下の「ブラウザの試験」。先に ci/build-web.sh）
ci/docs-build.sh                 # この本を作る（mdbook build docs。ERROR・WARN の行が出たら落とす）
shellcheck ci/*.sh               # ci/ の script の書き方
```

## 置き場所

| 所 | 中身 |
|---|---|
| `crates/server/` | server（package `stopwatch-view`・binary `stopwatch-view-server`）。`src/config.rs` 設定・`src/guard.rs` アクセス制御（パスごとのタイムアウトも）・`src/errors.rs` 要求を断る時のレスポンスの形式と字・`src/lib.rs` パス（`/healthz` と、層の重ね方）と設定の既定・`src/web.rs` 画面を配るパス・`src/licenses.rs` 許しの文のパス（`/licenses/<名>`）・`src/api.rs` 画面が読むパス（`/api/…`。[API の仕様](api.md)）・`src/upstream.rs` actions-stopwatch を呼ぶ所・`src/cache.rs` 読んだレスポンスのキャッシュ・`build.rs` build した画面（無ければ代わりの物）を埋め込む支度。試験の偽の actions-stopwatch は `tests/common/stopwatch.rs` |
| `crates/server/web-src/` | 画面の入口の HTML・style・画面を起動する script・tab の印（`index.html`・`app.css`・`boot.js`・`favicon.svg`）。inline の script・style は書かない（CSP が断る） |
| `crates/server/web/` | build した画面（`stopwatch_view.js`・`stopwatch_view_bg.wasm`）。`ci/build-web.sh` が置く。**git には入れない** |
| `crates/app/` | 画面（package `stopwatch-view-app`。egui）。`src/lib.rs` 画面（`App`。読む物を出し、レスポンスを受け取る）・`src/timeline.rs` タイムラインの置き方（レスポンスと窓と大きさから板・形・字・当たりを作る純な関数）・`src/scene.rs` 光の段が描く物（形・板・面）・`src/light.rs` 光の段の並び・`src/light/*.wgsl` 段の shader・`src/light/run.rs` 段を GPU で動かす所（wasm の時だけ）・`src/bench.rs` 描く速さを測る入口・`src/theme.rs` 色・`src/filter.rs` 絞り（repo・workflow・結果）・`src/hash.rs` URL の `#` を読む・書く純な関数・`src/i18n.rs` 字の言葉（`locales/ja/main.ftl`・`locales/en/main.ftl` を埋め込む。Fluent）・`src/web.rs` ブラウザの入口（wasm の時だけ。同じ源の server を `ehttp` で読む・URL の `#`・`data-` の欄）。native でも build・test でき（`tests/screen.rs` は egui_kittest で部品を名で引く）、eframe・wasm-bindgen・bytemuck・ehttp は wasm の時だけの依存 |
| `crates/core/` | 芯（package `stopwatch-view-core`）。`src/api.rs` server が画面に返すレスポンスの形式（serde）・`src/trends.rs` 所要時間の推移の計算・`src/timeline.rs` タイムラインの窓・段・目盛り・待ちの札・窓の数（どれも純な関数。決まりは [画面](screen.md)）。画面を持たず、async でもない。server と画面の両方が使う（wasm でも build する。呼ぶ側の crate には依らない） |
| `crates/actions-stopwatch-client/` | actions-stopwatch を呼ぶ側の crate（package `actions_stopwatch_client`）。`model/` の定義から `ci/gen.sh` が作った物で、**手で直さない** |
| `model/` | actions-stopwatch の定義（Smithy）。`actions-stopwatch/` は actions-stopwatch の release の tag の `model/model/` をそのまま写した物、`smithy-build.json` は呼ぶ側の crate だけを作る設定、`smithy-lock.json` は生成器とその依存の jar の一覧（`ci/gen.sh --lock` が書く） |
| `e2e/` | 画面のブラウザの試験（Playwright。下の「ブラウザの試験」）。`stub.mjs` 偽の actions-stopwatch・`make-stub-data.mjs` その見本の行（`stub-data.json`）を作る物・`tests/` 試験 |
| `ci/` | CI と手元で流す script（下の表） |
| `docs/` | この本（mdBook） |

## 光の段（描き手）

画面の地・ガラスの板・バーや点などの形は、egui の paint callback で、wgpu（WebGPU。無ければ WebGL2）に描く。字と部品は、egui が
その上に描く（字は光らせない）。段の並びは `crates/app/src/light.rs` に、ただの値で書き、native の試験（`cargo test`）が、naga で
どの shader も WebGPU の WGSL として正しく、WebGL2 の GLSL ES 300 にも変えられること・段の読み書きと shader の食い違いが無いこと・
4K の画面で自前の絵の量が決めた量に収まることなどを見る。

| 描き方 | 段 | 選ぶ時 |
|---|---|---|
| ガラスと光 | 地（半分の大きさ）→ 地のぼかし（横・縦を 3 度）→ 板（ぼかした地を透かす）→ 面 → 形 → 明るい所 → にじみのぼかし（半分で 2 度・4 分の 1 で 1 度）→ 合わせ（egui の枠へ） | 小数の絵（`Rgba16Float`）に描けて、混ぜて読めて、重ねて書ける時 |
| 光なし | 地 → 平らな半透明の板 → 面 → 形（どれも egui の枠へじかに） | 上のどれかができない時（WebGL2 で `EXT_color_buffer_float` の無い物など） |

描き方は起動時に 1 度決め、ブラウザの console に出す。描くのは、描く物か枠の大きさが替わった枚だけで、止まっている間は描き直さない。
自前の絵は canvas の画素の数（CSS の大きさに `devicePixelRatio` を掛けた物）で持つ。

描く速さは、URL の `#bench=<バーの数>`（例 `http://127.0.0.1:8820/#bench=5000`）で測る。タイムラインの画面に似せた作り物を、時の窓を動かし続けて
描き、左上に、描き方・`devicePixelRatio`・canvas の画素の数・終わりの 2 秒の FPS・枚の間（`performance.now()` の差）の p50 と p95 を
出す。GPU の無い環境（SwiftShader など）の値は、測りにならない。

## 重さの測り

2026-12-24 に、Apple M4（Metal。Chrome は ANGLE を通して描く）の、GPU を使う headless の Chrome で、描き方「ガラスと光」を、
`#bench=<バーの数>`（時の窓を毎枚動かし続ける）で測った値。

| 画素 | バー | fps（2 秒の平均） | 枚の間 p50 | p95 |
|---|---|---|---|---|
| 1600×942（dpr 2 と名乗るが、canvas は 1600×942 のまま） | 5000 | 59.4 | 16.9 ms | 21.9 ms |
| 3200×1902（dpr 2 の 1600 の画面と同じ画素の数） | 5000 | 60.1 | 17.0 ms | 21.0 ms |
| 3840×2142 | 5000 | 60.1 | 17.1 ms | 22.1 ms |
| 3200×1902 | 10000 | 60.1 | 16.8 ms | 21.0 ms |

- 60 fps は、画面の書き替えに合わせた上限。的は dpr 2 で 55 fps で、届いたので、ぼかしの段は減らしていない。
- 「光なし」の描き方は、URL で選べないので測っていない。
- Chrome の画面の大きさの見せかけ（device metrics の emulation）では、eframe が canvas の画素の数を増やさなかった。だから dpr 2 の
  画面は、同じ画素の数の canvas（3200×1902）で測った。

測り直す時:

1. 相手の actions-stopwatch か、e2e の作り物の相手（`e2e/stub.mjs`）に向けて server を起動する（[セットアップと起動](run.md)）。バーは作り物なので、
   読む行は要らない。
2. GPU を使うブラウザで `http://127.0.0.1:<port>/#bench=5000` を開く（手元で試す port は 18820。バーの数は `#bench=` の数）。
   canvas の画素の数は、窓の大きさと画素の比で決まる。
3. 2 秒ほど待ち、左上の字（描き方・`devicePixelRatio`・canvas の画素の数・fps・枚の間の p50 と p95）を読む。

## ブラウザの試験

`e2e/` は、画面を本物のブラウザ（Playwright の Chromium）で開く試験です。偽の actions-stopwatch（`e2e/stub.mjs`）と、同じ commit の `stopwatch-view-server` を、それぞれ `127.0.0.1:0` で起動し、起動時の行の `listen=` から port を読んで向けます（`e2e/playwright.config.ts`）。Node のバージョンは `e2e/.node-version`、依存は `e2e/pnpm-lock.yaml` のとおりで、公開から 2 日たっていないバージョンは入れません（`e2e/pnpm-workspace.yaml`）。

- 見る物: 開くと console のエラーと CSP の違反が無く、run のバーを描く・canvas が 1 色の塗りつぶしでない・`/healthz` の `web` が `built`・run を押すと URL の `#` に `run=` を書く・読めた後に actions-stopwatch の代わりが落ちる（`POST /__control/down`）と `data-state` が `stale` になる・`#` の `workflow=` で数の板の数が減る・絞りの札で一覧を開き Esc で閉じる・`lang=en` で英語（無ければブラウザの言葉）・見方を替えた後に戻ると前の見方。画面は canvas 1 枚なので、`document.body` の `data-` の欄（[画面](screen.md)）を読みます。
- 見本の行（`e2e/stub-data.json`）は、`e2e/make-stub-data.mjs` が決まった種の乱数で作り、repo に入れます（作り直すのは `cd e2e && pnpm stub-data`）。本物から取るのは数の形（repo・workflow・run の数・待ちと長さの分位・落ちた数・重なり）だけで、名と字はみな作り物です。時刻は終わりからの秒で持ち、`stub.mjs` が起動した時の今に合わせてずらします。
- 公開の文書・README・PR に載せる写しは、e2e の作り物の相手（`e2e/stub.mjs`）から撮る。本物の相手の repo の名を写さない。
- 起動する server は、既定では `cargo build` してから `target/debug/stopwatch-view-server` を使います。`STOPWATCH_VIEW_E2E_SERVER` で binary を、`STOPWATCH_VIEW_E2E_CHANNEL` で入っているブラウザ（`chrome` など）を指せます。Chromium は `pnpm exec playwright install --only-shell chromium` で入れます。

## ci/ の script

| file | 中身 |
|---|---|
| `build-web.sh` | 画面を WebAssembly にして `crates/server/web/` に置く。wasm-bindgen の CLI は、`Cargo.lock` のバージョンの release の binary を、表の digest と突き合わせて取る |
| `check-wording.sh`・`test-check-wording.sh` | 字の見張りと、その試験 |
| `docs-build.sh`・`test-docs-build.sh` | この本を `mdbook build docs` で作り、ERROR・WARN の行が出たら落とす（mdbook は `\{{#include …}}` の先が無くても exit 0 で終わる。SUMMARY.md の章の file が無い時は、`book.toml` の `create-missing = false` で mdbook が落ちる）と、その試験 |
| `docs-only.sh`・`test-docs-only.sh` | PR が文書（`README.md` と `docs/` の下）だけを変えたかの判じと、その試験 |
| `pull-image.sh`・`test-pull-image.sh` | `Containerfile` の元の image を、digest で先に取る（取り損ねたら、取りだけをやり直す。ECR Public が取りの量の上限で断ったら、`--contexts` の時は mirror.gcr.io から取る）と、その試験 |
| `check-image.sh`・`check-licenses.sh`・`scan-binary.sh`・`image-contents.txt`・`strings-deny.txt`・`strings-allow.txt` | 出す image に入ってよい物だけが入っているか（中身の一覧・設定・許しの文の一覧・秘密の走査） |
| `smoke-image.sh` | image が空の image の中で起動し、画面を配り、断るべき物を断り、止める合図で 0 で終わり、再起動できるか |
| `gen.sh` | 定義（`model/`）から、呼ぶ側の crate（`crates/actions-stopwatch-client/`）を作り直す。`--check` は作り直して入れてある物と比べる。`--lock` は `model/smithy-lock.json` を作り直す |
| `check-model-copy.sh` | 定義の写し（`model/actions-stopwatch/`）が、`upstream.env` の tag の `model/model/` の file と同じか（GitHub から取って比べる） |
| `upstream.env` | 定義を写した actions-stopwatch のバージョンと tag（`ACTIONS_STOPWATCH_VERSION`・`ACTIONS_STOPWATCH_TAG`） |
| `check-release-version.sh`・`test-check-release-version.sh` | tag のバージョンが、`Cargo.toml` のバージョンと `CHANGELOG.md` の節（`## <バージョン>`）と合うか（release の workflow が使う）と、その試験 |
| `is-newest-release.sh`・`test-is-newest-release.sh` | その tag が、rc でないバージョンのうちいちばん新しいか（`latest` を付けるかの判じ）と、その試験 |
| `check-image-absent.sh`・`test-check-image-absent.sh` | そのバージョンの image がまだ registry に無いか（同じバージョンを 2 度置かない）と、その試験 |

## CI が流す job

| job | 中身 |
|---|---|
| `changes` | PR が文書だけを変えたかを判じる。文書だけなら、`web`・`e2e`・`image`・`advisories` を飛ばす |
| `test` | fmt・clippy（native と wasm）・`cargo test`（と、呼ぶ側の crate の試験）・字の見張り・ci の script の試験 |
| `model` | 定義の写しが actions-stopwatch の tag の物と同じか（`ci/check-model-copy.sh`）と、定義から作り直した crate が入れてある物と同じか（`ci/gen.sh --check`） |
| `web` | 画面を build し、それを埋め込んだ server の試験を流す（`/healthz` の `web` が `built`） |
| `e2e` | arm64 の runner で、画面を build し、それを埋め込んだ server（debug）を、偽の actions-stopwatch（`e2e/stub.mjs`）に向けて起動し、Chromium で画面の試験を流す（落ちたら、報告と写しを残す） |
| `image` | arm64 の runner で `Containerfile` から image を作り、`ci/check-image.sh` と `ci/smoke-image.sh` で見る。元の image は `ci/pull-image.sh` で先に取る（ECR Public から。取りの量の上限で断られたら mirror.gcr.io から同じ digest で取り、`--build-context` で build に渡す。Docker Hub からは取らない） |
| `advisories` | cargo-deny で、依存の弱点と license を見る（PR ごとと、週に 1 度） |

release の tag（`v*`）では `release.yml` が image を置き、release を作る（手順は [release を出す](release.md)）。

この本は `docs.yml` が `ci/docs-build.sh` で作る（PR と main では作れるかと、欠けた本で落ちるかを見るだけ。release の tag と手動の起動で GitHub Pages に出す）。

## actions-stopwatch の定義

stopwatch-view は自分の定義を持たず、actions-stopwatch の定義（Smithy）から作った呼ぶ側の crate で、actions-stopwatch を読みます。

- 定義（`model/actions-stopwatch/`）は、actions-stopwatch の release の tag（`ci/upstream.env` の `ACTIONS_STOPWATCH_TAG`）の `model/model/` の file を、1 byte も変えずに写した物です。同じかは `ci/check-model-copy.sh` が、GitHub から tag の file を取って比べます（網に出るので、push の前の確かめには入れず、CI の job `model` に任せる）。
- 生成した crate（`crates/actions-stopwatch-client/`）は repo に入れ、**手で直さない**。workspace の member ですが、既定の命令（`default-members`）の外で、clippy は掛けません（server の crate が引くので `cargo clippy` も見ますが、`ci/gen.sh` が `lib.rs` の頭に `#![allow(clippy::all)]` を足します）。fmt は `ci/gen.sh` が `rust-toolchain.toml` の rustfmt で整えた物を、`cargo fmt --all --check` が見ます。
- `ci/gen.sh` は、作った crate の `Cargo.toml` の既定の features から TLS の client（`rustls`・`default-https-client`）を外し、`publish = false` を足します（呼ぶのは `http://` だけ。HTTP の client は server が渡す）。
- 生成器のバージョンは `model/smithy-build.json`（Maven の物）と `ci/gen.sh`（Smithy の CLI と digest）に書きます。作り方は actions-stopwatch の `ci/gen.sh` と同じです（Smithy の CLI はバージョンと digest を固めて取る・Maven の物は公開から 2 日たった物だけ・jar は `model/smithy-lock.json` の一覧と sha1 で取る）。`ci/gen.sh` が要る物: `curl`・`unzip`・`jq`・`shasum` か（`sha256sum` と `sha1sum`）・`rustfmt`。
- server が呼んでよい操作は、読む物だけです（[API の仕様](api.md)）。

### actions-stopwatch のバージョンを上げる時

1. `ci/upstream.env` の `ACTIONS_STOPWATCH_VERSION` と `ACTIONS_STOPWATCH_TAG` を替える。
2. その tag の `model/model/` の file を `model/actions-stopwatch/` に写す（`git -C <actions-stopwatch の repo> show <tag>:model/model/actions-stopwatch.smithy > model/actions-stopwatch/actions-stopwatch.smithy`。file が増えた・減った時は、それも合わせる）。`ci/check-model-copy.sh` で同じかを見る。
3. `ci/gen.sh` を流し、作り直した crate を、写した定義と同じ commit に入れる。actions-stopwatch の生成器のバージョン（`model/smithy-build.json`）が替わっていれば、ここの `model/smithy-build.json` も合わせ、`ci/gen.sh --lock` で一覧を作り直す。
4. `cargo test --locked` を流し、PR を出す。動いている actions-stopwatch が、そのバージョンより古くないことも見る（新しい操作を呼ぶと、古い server は 404 を返す）。
