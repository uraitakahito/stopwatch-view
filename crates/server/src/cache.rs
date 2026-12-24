//! 読んだ答えの控え（memory の中だけ。起こし直せば消える）。
//!
//! - 鍵は、パスごとの控え（[`Cache`] を 1 つずつ持つ）と、そろえた問いの字（[`crate::api`] が作る。時刻は Unix の ns、無い値は空の字）。
//! - 控えておく長さは [`crate::Config::cache_ttl`]（既定は 30 秒）。過ぎた物は、次に聞かれた時に読み直す。
//! - 同じ鍵の問いが同時に来たら、actions-stopwatch に聞くのは 1 つだけ。ほかは、その答えを待って使う（鍵ごとの tokio の Mutex）。
//!   聞けなかった時は控えない（待っていた問いは、続けて自分で聞く）。
//! - 過ぎた控えは、ほかの鍵を足す時に捨てる（だれも待っていない物だけ）。
use std::collections::HashMap;
use std::future::Future;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 鍵 1 つの控え（読んだ時刻と答え）。読んでいる間は、tokio の Mutex を握る。
type Slot<V> = Arc<tokio::sync::Mutex<Option<(Instant, Arc<V>)>>>;

/// パス 1 つの控え。
#[derive(Debug)]
pub(crate) struct Cache<V> {
    ttl: Duration,
    slots: Mutex<HashMap<String, Slot<V>>>,
}

impl<V> Cache<V> {
    pub(crate) fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            slots: Mutex::new(HashMap::new()),
        }
    }

    /// `key` の控えが新しければ、それを返す。無い・古ければ `read` で読み、控えて返す。読めなければ、控えずに訳を返す。
    pub(crate) async fn get<E, F, Fut>(&self, key: String, read: F) -> Result<Arc<V>, E>
    where
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<V, E>>,
    {
        let slot = {
            let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
            if !slots.contains_key(&key) {
                self.prune(&mut slots);
            }
            Arc::clone(slots.entry(key).or_default())
        };
        let mut held = slot.lock().await;
        if let Some((at, value)) = held.as_ref()
            && at.elapsed() < self.ttl
        {
            return Ok(Arc::clone(value));
        }
        let value = Arc::new(read().await?);
        *held = Some((Instant::now(), Arc::clone(&value)));
        Ok(value)
    }

    /// 過ぎた控えと空の控えのうち、だれも握っていない物を捨てる。
    fn prune(&self, slots: &mut HashMap<String, Slot<V>>) {
        slots.retain(|_, slot| {
            if Arc::strong_count(slot) > 1 {
                return true;
            }
            match slot.try_lock() {
                Ok(held) => held.as_ref().is_some_and(|(at, _)| at.elapsed() < self.ttl),
                Err(_) => true,
            }
        });
    }

    /// 控えている鍵の数（試験が、捨てたかを見る）。
    #[cfg(test)]
    fn len(&self) -> usize {
        self.slots.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    #[tokio::test]
    async fn 長さの内は控えを使い_過ぎたら読み直す() {
        let cache = Cache::new(Duration::from_millis(100));
        let reads = AtomicU32::new(0);
        let read = || async { Ok::<_, ()>(reads.fetch_add(1, Ordering::SeqCst)) };
        assert_eq!(*cache.get("a".to_owned(), read).await.unwrap(), 0);
        assert_eq!(*cache.get("a".to_owned(), read).await.unwrap(), 0);
        tokio::time::sleep(Duration::from_millis(150)).await;
        assert_eq!(*cache.get("a".to_owned(), read).await.unwrap(), 1);
        assert_eq!(reads.load(Ordering::SeqCst), 2);
    }

    #[tokio::test]
    async fn 読めなければ控えない() {
        let cache: Cache<u32> = Cache::new(Duration::from_secs(30));
        assert_eq!(
            cache.get("a".to_owned(), || async { Err("x") }).await,
            Err("x")
        );
        assert_eq!(
            *cache
                .get("a".to_owned(), || async { Ok::<_, &str>(7) })
                .await
                .unwrap(),
            7
        );
    }

    #[tokio::test]
    async fn 同時の同じ問いは_1_度だけ読む() {
        let cache = Arc::new(Cache::new(Duration::from_secs(30)));
        let reads = Arc::new(AtomicU32::new(0));
        let tasks: Vec<_> = (0..8)
            .map(|_| {
                let (cache, reads) = (Arc::clone(&cache), Arc::clone(&reads));
                tokio::spawn(async move {
                    cache
                        .get("a".to_owned(), || async {
                            tokio::time::sleep(Duration::from_millis(50)).await;
                            Ok::<_, ()>(reads.fetch_add(1, Ordering::SeqCst))
                        })
                        .await
                        .map(|v| *v)
                })
            })
            .collect();
        for task in tasks {
            assert_eq!(task.await.unwrap(), Ok(0));
        }
        assert_eq!(reads.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn 過ぎた控えはほかの鍵を足す時に捨てる() {
        let cache = Cache::new(Duration::from_millis(50));
        let one = || async { Ok::<_, ()>(1) };
        cache.get("a".to_owned(), one).await.unwrap();
        cache.get("b".to_owned(), one).await.unwrap();
        assert_eq!(cache.len(), 2);
        tokio::time::sleep(Duration::from_millis(80)).await;
        cache.get("c".to_owned(), one).await.unwrap();
        assert_eq!(cache.len(), 1);
    }
}
