# 開発

## 道具

Rust は `rustup` で入れる（Homebrew の `rust` は `rust-toolchain.toml` を読まない）。版は `rust-toolchain.toml` が決め、この repo の中で `cargo` を打つと、その版と、画面を WebAssembly にする時の target（`wasm32-unknown-unknown`）が入って使われる。

Rust の版を上げる時は、`Containerfile` の build の段の image（`rust:<版>-alpine`）の tag と digest も一緒に替える。この image は、Docker Hub でなく ECR Public（`public.ecr.aws/docker/library/rust`。Docker の公式の image の写し）から取る。digest は `docker buildx imagetools inspect public.ecr.aws/docker/library/rust:<版>-alpine` の `Digest`。

CI の job `advisories` の cargo-deny は、release の binary を版と checksum で固定して置く。上げる時は `.github/workflows/ci.yml` の `CARGO_DENY_VERSION` と `CARGO_DENY_SHA256` を一緒に替える（checksum は、[cargo-deny の release](https://github.com/EmbarkStudios/cargo-deny/releases) に付いている `…-x86_64-unknown-linux-musl.tar.gz.sha256` の値）。

依存の crate は、公開から 2 日たっていない版を新しく選ばない（`.cargo/config.toml`。`Cargo.lock` にある版は、そのまま使う）。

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
ci/test-pull-image.sh            # image の取りのやり直し（ci/pull-image.sh）の試験（偽の docker で打つ）
cargo deny --workspace check advisories licenses   # 依存の弱点と license（cargo-deny が要る。CI の job advisories）
ci/build-web.sh                  # 画面を WebAssembly にして、server が埋め込む置き場に置く
mdbook build docs                # この本を作る
shellcheck ci/*.sh               # ci/ の script の書き方
```

## 置き場所

| 所 | 中身 |
|---|---|
| `crates/server/` | server（package `stopwatch-view`・binary `stopwatch-view-server`）。`src/config.rs` 設定・`src/guard.rs` アクセス制御（パスごとの時間切れも）・`src/errors.rs` 断る答えの形と字・`src/lib.rs` パス（`/healthz` と、層の重ね方）と設定の既定・`src/web.rs` 画面を配るパス・`src/licenses.rs` 許しの文のパス（`/licenses/<名>`）・`src/api.rs` 画面が読むパス（`/api/…`。[画面が読む API](api.md)）・`src/upstream.rs` actions-stopwatch を呼ぶ所・`src/cache.rs` 読んだ答えの控え・`build.rs` build した画面（無ければ代わりの物）を埋め込む支度。試験の偽の actions-stopwatch は `tests/common/stopwatch.rs` |
| `crates/server/web-src/` | 画面の入口の HTML・style・起こす script・tab の印（`index.html`・`app.css`・`boot.js`・`favicon.svg`）。inline の script・style は書かない（CSP が断る） |
| `crates/server/web/` | build した画面（`stopwatch_view.js`・`stopwatch_view_bg.wasm`）。`ci/build-web.sh` が置く。**git には入れない** |
| `crates/app/` | 画面（package `stopwatch-view-app`。egui）。`src/lib.rs` 画面（`App`）・`src/theme.rs` 色・`src/web.rs` ブラウザの入口（wasm の時だけ）。native でも build・test でき（`tests/screen.rs` は egui_kittest で部品を名で引く）、eframe・wasm-bindgen は wasm の時だけの依存 |
| `crates/core/` | 芯（package `stopwatch-view-core`）。`src/api.rs` server が画面に返す答えの形（serde）・`src/trends.rs` 速さの移りの計算（純な関数）。画面を持たず、async でもない。server と画面の両方が使う（wasm でも build する。呼ぶ側の crate には依らない） |
| `crates/actions-stopwatch-client/` | actions-stopwatch を呼ぶ側の crate（package `actions_stopwatch_client`）。`model/` の定義から `ci/gen.sh` が作った物で、**手で直さない** |
| `model/` | actions-stopwatch の定義（Smithy）。`actions-stopwatch/` は actions-stopwatch の release の tag の `model/model/` をそのまま写した物、`smithy-build.json` は呼ぶ側の crate だけを作る設定、`smithy-lock.json` は生成器とその依存の jar の一覧（`ci/gen.sh --lock` が書く） |
| `ci/` | CI と手元で流す script（下の表） |
| `docs/` | この本（mdBook） |

## ci/ の script

| file | 中身 |
|---|---|
| `build-web.sh` | 画面を WebAssembly にして `crates/server/web/` に置く。wasm-bindgen の CLI は、`Cargo.lock` の版の release の binary を、表の digest と突き合わせて取る |
| `check-wording.sh`・`test-check-wording.sh` | 字の見張りと、その試験 |
| `docs-only.sh`・`test-docs-only.sh` | PR が文書（`README.md` と `docs/` の下）だけを変えたかの判じと、その試験 |
| `pull-image.sh`・`test-pull-image.sh` | `Containerfile` の元の image を、digest で先に取る（取り損ねたら、取りだけをやり直す）と、その試験 |
| `check-image.sh`・`check-licenses.sh`・`scan-binary.sh`・`image-contents.txt`・`strings-deny.txt`・`strings-allow.txt` | 出す image に入ってよい物だけが入っているか（中身の一覧・設定・許しの文の一覧・秘密の走査） |
| `smoke-image.sh` | image が空の image の中で起き、画面を配り、断るべき物を断り、止める合図で 0 で終わり、起こし直せるか |
| `gen.sh` | 定義（`model/`）から、呼ぶ側の crate（`crates/actions-stopwatch-client/`）を作り直す。`--check` は作り直して入れてある物と比べる。`--lock` は `model/smithy-lock.json` を作り直す |
| `check-model-copy.sh` | 定義の写し（`model/actions-stopwatch/`）が、`upstream.env` の tag の `model/model/` の file と同じか（GitHub から取って比べる） |
| `upstream.env` | 定義を写した actions-stopwatch の版と tag（`ACTIONS_STOPWATCH_VERSION`・`ACTIONS_STOPWATCH_TAG`） |

## CI が流す job

| job | 中身 |
|---|---|
| `changes` | PR が文書だけを変えたかを判じる。文書だけなら、`web`・`image`・`advisories` を飛ばす |
| `test` | fmt・clippy（native と wasm）・`cargo test`（と、呼ぶ側の crate の試験）・字の見張り・ci の script の試験 |
| `model` | 定義の写しが actions-stopwatch の tag の物と同じか（`ci/check-model-copy.sh`）と、定義から作り直した crate が入れてある物と同じか（`ci/gen.sh --check`） |
| `web` | 画面を build し、それを埋め込んだ server の試験を流す（`/healthz` の `web` が `built`） |
| `image` | arm64 の runner で `Containerfile` から image を作り、`ci/check-image.sh` と `ci/smoke-image.sh` で見る。元の image は `ci/pull-image.sh` で先に取る（ECR Public から。Docker Hub からは取らない） |
| `advisories` | cargo-deny で、依存の弱点と license を見る（PR ごとと、週に 1 度） |

この本は `docs.yml` が作る（PR と main では作れるかを見るだけ。release の tag と手動の起動で GitHub Pages に出す）。

## actions-stopwatch の定義

stopwatch-view は自分の定義を持たず、actions-stopwatch の定義（Smithy）から作った呼ぶ側の crate で、actions-stopwatch を読みます。

- 定義（`model/actions-stopwatch/`）は、actions-stopwatch の release の tag（`ci/upstream.env` の `ACTIONS_STOPWATCH_TAG`）の `model/model/` の file を、1 byte も変えずに写した物です。同じかは `ci/check-model-copy.sh` が、GitHub から tag の file を取って比べます（網に出るので、push の前の確かめには入れず、CI の job `model` に任せる）。
- 生成した crate（`crates/actions-stopwatch-client/`）は repo に入れ、**手で直さない**。workspace の member ですが、既定の命令（`default-members`）の外で、clippy は掛けません（server の crate が引くので `cargo clippy` も見ますが、`ci/gen.sh` が `lib.rs` の頭に `#![allow(clippy::all)]` を足します）。fmt は `ci/gen.sh` が `rust-toolchain.toml` の rustfmt で整えた物を、`cargo fmt --all --check` が見ます。
- `ci/gen.sh` は、作った crate の `Cargo.toml` の既定の features から TLS の client（`rustls`・`default-https-client`）を外し、`publish = false` を足します（呼ぶのは `http://` だけ。HTTP の client は server が渡す）。
- 生成器の版は `model/smithy-build.json`（Maven の物）と `ci/gen.sh`（Smithy の CLI と digest）に書きます。作り方は actions-stopwatch の `ci/gen.sh` と同じです（Smithy の CLI は版と digest を固めて取る・Maven の物は公開から 2 日たった物だけ・jar は `model/smithy-lock.json` の一覧と sha1 で取る）。`ci/gen.sh` が要る物: `curl`・`unzip`・`jq`・`shasum` か（`sha256sum` と `sha1sum`）・`rustfmt`。
- server が呼んでよい操作は、読む物だけです（[画面が読む API](api.md)）。

### actions-stopwatch の版を上げる時

1. `ci/upstream.env` の `ACTIONS_STOPWATCH_VERSION` と `ACTIONS_STOPWATCH_TAG` を替える。
2. その tag の `model/model/` の file を `model/actions-stopwatch/` に写す（`git -C <actions-stopwatch の repo> show <tag>:model/model/actions-stopwatch.smithy > model/actions-stopwatch/actions-stopwatch.smithy`。file が増えた・減った時は、それも合わせる）。`ci/check-model-copy.sh` で同じかを見る。
3. `ci/gen.sh` を流し、作り直した crate を、写した定義と同じ commit に入れる。actions-stopwatch の生成器の版（`model/smithy-build.json`）が替わっていれば、ここの `model/smithy-build.json` も合わせ、`ci/gen.sh --lock` で一覧を作り直す。
4. `cargo test --locked` を流し、PR を出す。動いている actions-stopwatch が、その版より古くないことも見る（新しい操作を呼ぶと、古い server は 404 を返す）。
