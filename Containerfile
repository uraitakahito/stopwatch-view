# stopwatch-view の image。build の段で、画面（WebAssembly）と、それを埋め込んだ静的な binary と、許しの文の一覧を作り、
# 動かす段は空の image に binary 1 つと /licenses（配る時に添える許しの文。画面の分は server が /licenses/ のパスでも返す）だけを置く。
# server は crates/server（package stopwatch-view・binary stopwatch-view-server）。image の中の path は /stopwatch-view-server。
# data も鍵も持たない（volume も付けない）。
# build の段の Rust のバージョンは rust-toolchain.toml と合わせる（合わないと、build の中で別のバージョンを取りに行く）。
# image は、Docker の公式の image の写し（Amazon の ECR Public）から取る。Docker Hub は、CI の runner の共用の login が断られると、
# code と関わりなく build が落ちる。digest は Docker Hub の物と同じ。ECR Public が取りの量の上限で断った時は、CI が同じ digest を
# mirror.gcr.io から取って build に渡す（ci/pull-image.sh の --contexts）。上げ方は docs/src/development.md の「道具」。
FROM public.ecr.aws/docker/library/rust:1.100.0-alpine@sha256:8d0e82abfdf9a38071e07cabc5afba4ddbe077631a80e4e742a760c38beadc33 AS build
# bash と curl は ci/build-web.sh が使う（wasm-bindgen の CLI を取る）。tar・gzip・sha256sum・awk は、alpine に初めから在る物（busybox）で足りる。
RUN apk add --no-cache musl-dev bash curl
# cargo-about（第三者の許しの文の一覧を作る道具）の release の binary。digest を確かめてから置く。
# バージョンを上げる時は、バージョンと 2 つの digest（release の *.sha256 の字）を一緒に替える。
RUN set -eu; arch="$(uname -m)"; \
    case "$arch" in \
      aarch64) sum=eb4d9ff6ebd2518152a8308729431a04b3836e71d2bd5ead7aea69f91a71162e ;; \
      x86_64) sum=3ad1e94ea1e63d69d1961f4fb15ccbbe9575d906111f96d2cb4dce6df48f71b4 ;; \
      *) echo "cargo-about の digest が無い arch: $arch" >&2; exit 1 ;; \
    esac; \
    name="cargo-about-0.9.3-$arch-unknown-linux-musl"; \
    curl -fsSLo /tmp/cargo-about.tar.gz "https://github.com/EmbarkStudios/cargo-about/releases/download/0.9.3/$name.tar.gz"; \
    echo "$sum  /tmp/cargo-about.tar.gz" | sha256sum -c -; \
    tar -xzf /tmp/cargo-about.tar.gz -C /usr/local/bin --strip-components=1 "$name/cargo-about"; \
    rm /tmp/cargo-about.tar.gz
# 画面を WebAssembly にする時の target（rust-toolchain.toml にも書いてある）。この image の Rust は rustup で入れた物なので、
# rustup で足せる。cargo が初めて動く時に rustup が足すのを当てにせず、ここで名指して入れる。
RUN rustup target add wasm32-unknown-unknown
WORKDIR /src
COPY . .
# 画面（crates/app）を wasm にして、crates/server/web/ に置く。wasm-bindgen の CLI は、script の中の表の digest と
# 突き合わせて取る（alpine は musl なので、取るのは aarch64-unknown-linux-musl か x86_64-unknown-linux-musl の物）。
RUN ci/build-web.sh
# 上の画面を埋め込む（crates/server/build.rs）。画面が無いと代わりの物が埋め込まれるが、その image は
# ci/smoke-image.sh が通さない（/healthz の web が built であることを見る）。
RUN cargo build --release --locked -p stopwatch-view
# 許しの文: 第三者の crate の一覧（cargo-about。about.toml・about.hbs。server と画面の wasm の 2 つ）・Rust の std と
# その依存（toolchain が持つ COPYRIGHT-library.html）・static に入る musl libc（licenses/musl-COPYRIGHT）・
# LICENSE も authors も持たない crate の著作権の行（licenses/third-party-holders.txt）・stopwatch-view 自身の LICENSE。
# --frozen（offline）にするため、先に cargo fetch で全ての target の crate を取る。
RUN cargo fetch --locked && mkdir /licenses \
 && cargo about generate --frozen --fail -m crates/server/Cargo.toml \
      -o /licenses/stopwatch-view-server.third-party.txt about.hbs \
 && cargo about generate --frozen --fail -m crates/app/Cargo.toml --target wasm32-unknown-unknown \
      -o /licenses/stopwatch-view-web.third-party.txt about.hbs \
 && cp "$(rustc --print sysroot)/share/doc/rust/COPYRIGHT-library.html" /licenses/rust-std-COPYRIGHT.html \
 && cp licenses/musl-COPYRIGHT licenses/third-party-holders.txt /licenses/ \
 && cp LICENSE /licenses/stopwatch-view-LICENSE

FROM scratch
COPY --from=build /src/target/release/stopwatch-view-server /stopwatch-view-server
COPY --from=build /licenses /licenses
# container の中では、どの口でも待ち受ける（外へ出すのは、動かす時に host の 127.0.0.1 の port だけにする）。
# actions-stopwatch の聞く先（STOPWATCH_VIEW_UPSTREAM）は、動かす時に渡す。
ENV STOPWATCH_VIEW_LISTEN=0.0.0.0:8820
EXPOSE 8820
ENTRYPOINT ["/stopwatch-view-server"]
