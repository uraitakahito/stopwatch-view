# セットアップと起動

release の image を、container ランタイムで動かします。Docker でも、Podman でも、Apple Container（`container` CLI）でも動きます。host（stopwatch-view を動かす環境）の `127.0.0.1` だけに出し、LAN にもインターネットにも開きません。

| 物 | 値 |
|---|---|
| image | `ghcr.io/uraitakahito/stopwatch-view:latest`（いちばん新しいバージョン。バージョンごとの名 `ghcr.io/uraitakahito/stopwatch-view:v<version>` も在り、release に digest があります。CPU は arm64 だけで、amd64 の image は出していません） |
| container | `stopwatch-view`（`127.0.0.1:8820` → 中の 8820。メモリは 200 MiB（Apple Container で付けられる下限）、CPU は 1） |
| URL | host のブラウザから `http://127.0.0.1:8820/`（画面） |
| data | 無い（DB も volume も持たない。鍵も token も持たない） |
| 記録 | `docker logs stopwatch-view`（起動時の行・止める合図・断った要求の行・actions-stopwatch からデータを取得できなかった時の行） |

## container ランタイムごとの違い

下の命令は Docker の形で書いています。Podman では先頭の `docker` を `podman` に、Apple Container では `container` に替えます。Apple Container で、替えるだけでは済まない所は、次の 4 つです。

| すること | Docker・Podman | Apple Container |
|---|---|---|
| actions-stopwatch を名で引く | 自分で作った network に、両方の container をつなぐ | DNS の domain `box` を作る（domain の付かない名では届かない）。network の旗は要らない |
| release の digest と見比べる | `docker image inspect` の `RepoDigests` | `container image inspect` の `variants` |
| 動いている container の一覧 | `docker ps` | `container list` |
| host を再起動した後 | ランタイムを起動してから `docker start` | `container system start` を打ってから `container start` |

`.claude/roles/config.jsonc` の環境 `stopwatch-view` は Apple Container で動いています。触る時は、`container` の形で打ちます。

## 設定

設定は環境変数 2 つです。起動時に 1 度読み、形が違えば、訳を出して終了します。空の値は、書かないのと同じです。

| 名 | 中身 | 既定 |
|---|---|---|
| `STOPWATCH_VIEW_LISTEN` | 待ち受ける所。port を `0` にすると、空いた port を OS が選び、起動時の記録の行に出る | `127.0.0.1:8820`（image の中では `0.0.0.0:8820`。image の既定のままでよい） |
| `STOPWATCH_VIEW_UPSTREAM` | actions-stopwatch の API の接続先。`http://<host>:<port>` の形（host は英数字と `.`・`-`、port は 1〜65535。後ろの `/` 1 つは受ける。パス・`https://`・利用者の名は受けない）。画面が読むパス（[API の仕様](api.md)）が呼ばれた時に接続する（起動時には接続しない） | `http://127.0.0.1:8809`（container の外で動かす時だけ届く） |

- container の中の `127.0.0.1` は container 自身で、host の port には届きません。container で動かす時は、actions-stopwatch の container の名で `STOPWATCH_VIEW_UPSTREAM=http://actions-stopwatch.box:8809` と書きます。名で引くための用意（Docker・Podman では network `actions-stopwatch`、Apple Container では DNS の domain `box`）は、actions-stopwatch の「[container の名前と DNS](https://uraitakahito.github.io/actions-stopwatch/run.html#container-の名前と-dns)」にあります。
- actions-stopwatch は、`Host` が `127.0.0.1`・`localhost` でない要求を断ります。stopwatch-view は、送る `Host` をいつも `127.0.0.1` にするので、接続先に container の名を書いても断られません。

## 起動する

初めて作る時の 2 行です。もう `stopwatch-view` の container が在る時は打ちません（名と口がぶつかって止まります）。止まっているだけなら下の「停止と再起動」の `docker start`、バージョンを替えるなら「バージョンを上げる」です。上の「設定」の、名で引くための用意を先にします。

**Docker・Podman**: network `actions-stopwatch` が無いと、`docker run` は止まります。

```sh
docker image pull ghcr.io/uraitakahito/stopwatch-view:latest
docker run -d --name stopwatch-view --network actions-stopwatch -p 127.0.0.1:8820:8820 -m 200M --cpus 1 -e STOPWATCH_VIEW_UPSTREAM=http://actions-stopwatch.box:8809 ghcr.io/uraitakahito/stopwatch-view:latest
```

**Apple Container**: `container system start` の後に打ちます。

```sh
container image pull ghcr.io/uraitakahito/stopwatch-view:latest
container run -d --name stopwatch-view -p 127.0.0.1:8820:8820 -m 200M --cpus 1 -e STOPWATCH_VIEW_UPSTREAM=http://actions-stopwatch.box:8809 ghcr.io/uraitakahito/stopwatch-view:latest
```

`latest` は、いちばん新しいバージョン（rc でない）を指す名で、バージョンを出すたびに、release の workflow が終わった時に替わります。バージョンを決めて起動するなら、`latest` を `v<version>`（例 `v0.1.0`）に替えて打ちます。起動したバージョンは「確かめる」の 2 の `version` で見ます。

- actions-stopwatch より先に起動してもかまいません（その時には接続しないので、止まらずに動き、画面は読めるまで訳を出します）。

> [!WARNING]
> `-p` には必ず `127.0.0.1:` を書きます。`-p 8820:8820` と書くと LAN に開きます。
>
> 28.0.0 より前の Docker Engine では、`127.0.0.1:` を書いても、同じ LAN のほかの host から届くことがあります（[Docker の文書](https://docs.docker.com/engine/network/port-publishing/)）。28.0.0 以後を使います。

## 停止と再起動

```sh
docker stop stopwatch-view
docker start stopwatch-view
```

- host を再起動すると止まったままになります。container ランタイムを起動し（Apple Container なら `container system start` を打ち）、`docker start stopwatch-view` を打って、「確かめる」をします。

<!-- 前の見出し「版を上げる」へのリンク（出した release の文と、roster の設定に取り込んだ写しに在る）の着く所。消さない。 -->
<div id="版を上げる"></div>

## バージョンを上げる

新しいバージョンは、GitHub の [release](https://github.com/uraitakahito/stopwatch-view/releases) に出ます。data を持たないので、写しも移行も要りません。止めてから起動するまでの間は、画面が開けません。

1. 今のバージョンを見る: `curl -fsS http://127.0.0.1:8820/healthz` の `version`。
2. [CHANGELOG.md](https://github.com/uraitakahito/stopwatch-view/blob/main/CHANGELOG.md) の、今のバージョンより後から上げるバージョンまでの節を読みます。各節の「動かし方」の行に、そのバージョンに上げる時に替える物（image・設定・container の名・口）を書いてあります。替える物があれば、5 の命令をそれに合わせます。
3. image を取り、digest を見ます:

   ```sh
   docker image pull ghcr.io/uraitakahito/stopwatch-view:latest
   docker image inspect --format '{{json .RepoDigests}}' ghcr.io/uraitakahito/stopwatch-view:latest   # release の digest がこの中にあるか
   ```

   Apple Container では、digest は次の命令で見ます。release の digest は `variants` の中の `digest` に出ます（`container image list` に出る digest は、Apple Container が付ける別の値です）。

   ```sh
   container image inspect ghcr.io/uraitakahito/stopwatch-view:latest | grep -o '"digest" *: *"sha256:[0-9a-f]*"'   # release の digest がこの中にあるか
   ```

   release の digest が無ければ、その image は使いません。上げるバージョンを決めて取るなら、`latest` を `v<version>` に替えます（5 も同じ字にします）。
4. 止めて消します:

   ```sh
   docker stop stopwatch-view
   docker rm stopwatch-view
   ```

5. 新しいバージョンで、「起動する」の `docker run`（Apple Container なら `container run`）を打ちます（3 で `v<version>` を取ったなら、末尾の `latest` も同じ字に替えます）。
6. 「確かめる」の 1〜4 をします。2 の `version` が上げたバージョンなら、上がっています。
7. 開いたままのブラウザの画面を読み込み直します。

## 戻す

前のバージョンで、「バージョンを上げる」の 3〜7 をします（data を持たないので、戻す物はありません）。3 と 5 の `latest` は戻す先のバージョン `v<version>` に替えます（`latest` はいちばん新しいバージョンを指すので、前のバージョンになりません）。

## 確かめる

1. `docker ps`（Apple Container なら `container list`）に `stopwatch-view` が出る。
2. `curl -fsS http://127.0.0.1:8820/healthz` が `{"now":"…","status":"ok","version":"<version>","web":"built"}` の中身を返す（`version` が起動したバージョン。**`web` が `built`**: 埋め込んだ画面が build した物。`placeholder` なら、画面の入っていない image）。これは stopwatch-view 自身が生きているかで、actions-stopwatch には接続しません。
3. `lsof -nP -iTCP:8820 -sTCP:LISTEN` が `127.0.0.1:8820` だけを出す（`*:` で始まる行があれば LAN に開いている）。Linux の Docker のように、root の process が待ち受けるランタイムでは、頭に `sudo` を付ける（付けないと何も出ない）。
4. ブラウザで `http://127.0.0.1:8820/` を開き、タイムラインが出る（[画面](screen.md)）。読めない訳が出る時は、`docker logs stopwatch-view` を読みます。頭の行は `stopwatch-view <version> listen=0.0.0.0:8820 upstream=http://actions-stopwatch.box:8809` です。

## 決まり

- **出すのは host の `127.0.0.1` だけ**: `-p` には必ず `127.0.0.1:` を書きます（上の「起動する」の注意）。container の中では `0.0.0.0:8820` で待ち受けますが、外へ出すのは host の `127.0.0.1:8820` だけです。
- **公開する写しは、作り物のデータから**: 本・README・PR に載せる画面の写しは、ブラウザの試験の偽の actions-stopwatch（`e2e/stub.mjs`。repo・workflow・題の名はみな作り物）に向けた画面から撮ります。動かしている actions-stopwatch に向けた画面は、測っている repo の名や commit の題が出るので、公開する所に載せません。偽の actions-stopwatch は `cd e2e && STUB_LISTEN=127.0.0.1:18809 node stub.mjs` で起動し、下の「手元で試す」の命令に `STOPWATCH_VIEW_UPSTREAM=http://127.0.0.1:18809` を足して向けます。

## 手元で試す

手元で試す時は、port `18820` で起動します（`8820` は、動かしているサービスの port）。

```sh
ci/build-web.sh   # 画面を WebAssembly にして、サーバーが埋め込む置き場（crates/server/web/）に置く
STOPWATCH_VIEW_LISTEN=127.0.0.1:18820 cargo run --bin stopwatch-view-server
```

ブラウザで `http://127.0.0.1:18820/` を開くと、今に終わる 6 時間のタイムラインが出ます（[画面](screen.md)）。止めるのは Ctrl-C です。

`ci/build-web.sh` を流さずに起動すると、画面の代わりの物が埋め込まれ、ブラウザには「画面を起動できません」の字が出ます。`/healthz` の `web` フィールドで、どちらかが分かります（`built` か `placeholder`）。

```sh
curl -s http://127.0.0.1:18820/healthz
# {"now":"…","status":"ok","version":"0.1.0","web":"built"}
```

起動時の記録の行には、バージョン・待ち受ける所・接続先が出ます。

```text
stopwatch-view 0.1.0 listen=127.0.0.1:18820 upstream=http://127.0.0.1:8809
```
