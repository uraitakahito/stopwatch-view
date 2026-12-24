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
| `crates/server/` | server（package `stopwatch-view`・binary `stopwatch-view-server`）。`src/config.rs` 設定・`src/guard.rs` アクセス制御・`src/errors.rs` 断る答えの形・`src/lib.rs` パス（`/healthz` と、層の重ね方）・`src/web.rs` 画面を配るパス・`src/licenses.rs` 許しの文のパス（`/licenses/<名>`）・`build.rs` build した画面（無ければ代わりの物）を埋め込む支度 |
| `crates/server/web-src/` | 画面の入口の HTML・style・起こす script・tab の印（`index.html`・`app.css`・`boot.js`・`favicon.svg`）。inline の script・style は書かない（CSP が断る） |
| `crates/server/web/` | build した画面（`stopwatch_view.js`・`stopwatch_view_bg.wasm`）。`ci/build-web.sh` が置く。**git には入れない** |
| `crates/app/` | 画面（package `stopwatch-view-app`。egui）。`src/lib.rs` 画面（`App`）・`src/theme.rs` 色・`src/web.rs` ブラウザの入口（wasm の時だけ）。native でも build・test でき（`tests/screen.rs` は egui_kittest で部品を名で引く）、eframe・wasm-bindgen は wasm の時だけの依存 |
| `crates/core/` | 芯（package `stopwatch-view-core`）。actions-stopwatch の答えの形と、画面の純な計算を置く所。今は名と版だけ。画面を持たず、async でもない。server と画面の両方が使う |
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

## CI が流す job

| job | 中身 |
|---|---|
| `changes` | PR が文書だけを変えたかを判じる。文書だけなら、`web`・`image`・`advisories` を飛ばす |
| `test` | fmt・clippy（native と wasm）・`cargo test`・字の見張り・ci の script の試験 |
| `web` | 画面を build し、それを埋め込んだ server の試験を流す（`/healthz` の `web` が `built`） |
| `image` | arm64 の runner で `Containerfile` から image を作り、`ci/check-image.sh` と `ci/smoke-image.sh` で見る。元の image は `ci/pull-image.sh` で先に取る（ECR Public から。Docker Hub からは取らない） |
| `advisories` | cargo-deny で、依存の弱点と license を見る（PR ごとと、週に 1 度） |

この本は `docs.yml` が作る（PR と main では作れるかを見るだけ。release の tag と手動の起動で GitHub Pages に出す）。
