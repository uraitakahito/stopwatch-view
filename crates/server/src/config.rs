//! 設定（環境変数）。起きる時に 1 度読み、形が違えば起きない。
//!
//! | 名 | 中身 | 既定 |
//! |---|---|---|
//! | `STOPWATCH_VIEW_LISTEN` | 待ち受ける所 | `127.0.0.1:8820` |
//! | `STOPWATCH_VIEW_UPSTREAM` | actions-stopwatch の API の聞く先。`http://<host>:<port>` の形 | `http://127.0.0.1:8809` |
//!
//! ここに無い名は読まない。空の値は、無いのと同じ。
//! 聞く先は、server だけが読む先（画面は読まず、CSP にも書かない）。今は起きた時の記録の行に出すだけで、まだ聞かない。

/// 待ち受ける所の既定。host の中からだけ届く所。
pub const DEFAULT_LISTEN: &str = "127.0.0.1:8820";

/// actions-stopwatch の API の聞く先の既定。
pub const DEFAULT_UPSTREAM: &str = "http://127.0.0.1:8809";

/// 読んだ設定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// 待ち受ける所（`STOPWATCH_VIEW_LISTEN`）。
    pub listen: String,
    /// actions-stopwatch の API の聞く先（`STOPWATCH_VIEW_UPSTREAM`）。
    pub upstream: Upstream,
}

/// actions-stopwatch の API の聞く先。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Upstream {
    /// つなぐ先（`<host>:<port>`）。
    pub authority: String,
}

impl Upstream {
    /// 聞く先の URL（記録に書く字）。
    pub fn url(&self) -> String {
        format!("http://{}", self.authority)
    }
}

impl Settings {
    /// 環境変数から読む。形が違えば、その訳。
    pub fn from_env() -> Result<Self, String> {
        Self::read(|name| std::env::var(name).ok())
    }

    /// 名から値を引く関数で読む（試験は環境変数を使わずに呼ぶ）。空の値は、無いのと同じ。
    pub fn read(get: impl Fn(&str) -> Option<String>) -> Result<Self, String> {
        let get = |name: &str| get(name).filter(|v| !v.is_empty());
        let upstream =
            get("STOPWATCH_VIEW_UPSTREAM").unwrap_or_else(|| DEFAULT_UPSTREAM.to_owned());
        let authority = parse_upstream(&upstream).ok_or_else(|| {
            format!(
                "STOPWATCH_VIEW_UPSTREAM は http://<host>:<port> の形で、host は英数字と . - だけ、port は 1〜65535（{upstream}）"
            )
        })?;
        Ok(Self {
            listen: get("STOPWATCH_VIEW_LISTEN").unwrap_or_else(|| DEFAULT_LISTEN.to_owned()),
            upstream: Upstream { authority },
        })
    }
}

/// 聞く先 `http://<host>:<port>` から、つなぐ先（`<host>:<port>`）を取り出す。後ろの `/` 1 つは受ける。
/// パス・`?`・`#`・利用者の名（`user@`）・`https://` は受けない。
fn parse_upstream(url: &str) -> Option<String> {
    let rest = url.strip_prefix("http://")?;
    let authority = rest.strip_suffix('/').unwrap_or(rest);
    host_port(authority).then(|| authority.to_owned())
}

/// `<host>:<port>` の形か（host は英数字と `.`・`-`、port は 1〜65535）。
fn host_port(authority: &str) -> bool {
    let Some((host, port)) = authority.rsplit_once(':') else {
        return false;
    };
    let host_ok = !host.is_empty()
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'));
    let port_ok =
        port.bytes().all(|b| b.is_ascii_digit()) && port.parse::<u16>().is_ok_and(|p| p > 0);
    host_ok && port_ok
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(pairs: &[(&str, &str)]) -> Result<Settings, String> {
        Settings::read(|name| {
            pairs
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_owned())
        })
    }

    #[test]
    fn 何も書かなければ既定() {
        let settings = read(&[]).unwrap();
        assert_eq!(settings.listen, "127.0.0.1:8820");
        assert_eq!(settings.upstream.authority, "127.0.0.1:8809");
        assert_eq!(settings.upstream.url(), "http://127.0.0.1:8809");
        assert_eq!(DEFAULT_LISTEN, "127.0.0.1:8820");
        assert_eq!(DEFAULT_UPSTREAM, "http://127.0.0.1:8809");
    }

    #[test]
    fn 書いた値を使い_空の値は無いのと同じ() {
        let settings = read(&[
            ("STOPWATCH_VIEW_LISTEN", "127.0.0.1:18820"),
            ("STOPWATCH_VIEW_UPSTREAM", "http://stopwatch.box:18809"),
        ])
        .unwrap();
        assert_eq!(settings.listen, "127.0.0.1:18820");
        assert_eq!(settings.upstream.authority, "stopwatch.box:18809");
        let empty = read(&[
            ("STOPWATCH_VIEW_LISTEN", ""),
            ("STOPWATCH_VIEW_UPSTREAM", ""),
        ])
        .unwrap();
        assert_eq!(empty, read(&[]).unwrap());
    }

    #[test]
    fn 聞く先の後ろの_slash_は_1_つだけ受ける() {
        let settings = read(&[("STOPWATCH_VIEW_UPSTREAM", "http://127.0.0.1:8809/")]).unwrap();
        assert_eq!(settings.upstream.authority, "127.0.0.1:8809");
    }

    #[test]
    fn 聞く先の形が違えば_字を添えて断る() {
        for url in [
            "127.0.0.1:8809",
            "https://127.0.0.1:8809",
            "http://127.0.0.1",
            "http://127.0.0.1:",
            "http://:8809",
            "http://127.0.0.1:0",
            "http://127.0.0.1:65536",
            "http://127.0.0.1:+80",
            "http://127.0.0.1:8809//",
            "http://127.0.0.1:8809/api",
            "http://127.0.0.1:8809?x=1",
            "http://127.0.0.1:8809#x",
            "http://user@127.0.0.1:8809",
            "http://[::1]:8809",
            "http://a b:8809",
        ] {
            assert_eq!(
                read(&[("STOPWATCH_VIEW_UPSTREAM", url)]).unwrap_err(),
                format!(
                    "STOPWATCH_VIEW_UPSTREAM は http://<host>:<port> の形で、host は英数字と . - だけ、port は 1〜65535（{url}）"
                ),
                "{url}"
            );
        }
    }
}
