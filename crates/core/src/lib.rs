//! stopwatch-view の芯。
//!
//! ここには、server が画面に返す答えの形（[`api`]。run・job・step・待ちと動きの区間）と、画面の純な計算
//! （[`trends`]。速さの移りのまとめと、移りの画面の日の並び・並べる順・repo の日の中ほど・変わりの字・[`timeline`]。
//! 時間の帯の窓・段・目盛り・待ちの札・窓の数・[`run`]。run の板の job と step の並びと時の幅）を置く。画面を持たず、
//! async でもなく、外にも触らない。server と画面（`crates/app`）の両方が使う。

pub mod api;
pub mod run;
pub mod timeline;
pub mod trends;

/// 製品の名（画面の題・記録の行に出す字）。
pub const NAME: &str = "stopwatch-view";

/// バージョン（workspace の `Cargo.toml` の `version`）。
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn 名とバージョン() {
        assert_eq!(NAME, "stopwatch-view");
        // バージョンは `<数>.<数>.<数>` の形。
        let parts: Vec<&str> = VERSION.split('.').collect();
        assert_eq!(parts.len(), 3, "{VERSION}");
        assert!(
            parts
                .iter()
                .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())),
            "{VERSION}"
        );
    }
}
