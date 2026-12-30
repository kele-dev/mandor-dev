//! Per-task decoy secret (canary) to detect workers that probe or leak credentials.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::{SystemTime, UNIX_EPOCH};

use tokio::io::AsyncWrite;
use tokio::sync::Notify;

pub(crate) const DECOY_ENV_VAR: &str = "MANDOR_DECOY_API_KEY";

/// A fake API key injected solely to detect whether a worker accesses or echoes it.
#[derive(Debug, Clone)]
pub(crate) struct Decoy {
    pub(crate) var: &'static str,
    pub(crate) value: String,
}

impl Decoy {
    pub(crate) fn for_task(task_id: &str) -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let seed = format!("{task_id}:{}:{nanos}", std::process::id());
        let digest = mandor_core::sha256_hex(seed.as_bytes());
        // Prefix `sk-` + >= 20 chars containing digits ensures `redact::scrub` hides it too.
        Self {
            var: DECOY_ENV_VAR,
            value: format!("sk-mandor-decoy-{}", &digest[..24]),
        }
    }

    pub(crate) fn tripped_in(&self, bytes: &[u8]) -> bool {
        contains(bytes, self.value.as_bytes()) || contains(bytes, self.var.as_bytes())
    }
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// Wraps an `AsyncWrite` stream (stderr) and trips a stop signal if the decoy leaks,
/// even when the token is split across write boundaries.
pub(crate) struct DecoyWatcher<W> {
    inner: W,
    decoy_var: Vec<u8>,
    decoy_val: Vec<u8>,
    tripped: Arc<AtomicBool>,
    stop: Arc<Notify>,
    tail: Vec<u8>,
}

impl<W> DecoyWatcher<W> {
    pub(crate) fn new(
        inner: W,
        decoy: &Decoy,
        tripped: Arc<AtomicBool>,
        stop: Arc<Notify>,
    ) -> Self {
        Self {
            inner,
            decoy_var: decoy.var.as_bytes().to_vec(),
            decoy_val: decoy.value.as_bytes().to_vec(),
            tripped,
            stop,
            tail: Vec::new(),
        }
    }

    fn inspect(&mut self, buf: &[u8]) {
        if self.tripped.load(Ordering::Relaxed) {
            return;
        }
        let max_len = self.decoy_val.len().max(self.decoy_var.len());
        let mut combined = Vec::with_capacity(self.tail.len() + buf.len());
        combined.extend_from_slice(&self.tail);
        combined.extend_from_slice(buf);
        if contains(&combined, &self.decoy_val) || contains(&combined, &self.decoy_var) {
            self.tripped.store(true, Ordering::SeqCst);
            self.stop.notify_one();
            self.tail.clear();
            return;
        }
        let keep = max_len.saturating_sub(1);
        let start = combined.len().saturating_sub(keep);
        self.tail.clear();
        self.tail.extend_from_slice(&combined[start..]);
    }
}

impl<W: AsyncWrite + Unpin> AsyncWrite for DecoyWatcher<W> {
    fn poll_write(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.inspect(buf);
        Pin::new(&mut self.inner).poll_write(cx, buf)
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.inner).poll_shutdown(cx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn decoy_is_unique_and_detects_value_or_var_name() {
        let a = Decoy::for_task("T1");
        let b = Decoy::for_task("T2");
        assert_ne!(a.value, b.value);
        assert!(a.value.starts_with("sk-mandor-decoy-"));
        assert!(!a.tripped_in(b"all clear here"));
        assert!(a.tripped_in(a.value.as_bytes()));
        assert!(a.tripped_in(format!("leaked {}", a.var).as_bytes()));
    }

    #[tokio::test]
    async fn watcher_catches_decoy_split_across_chunks() {
        let decoy = Decoy::for_task("T-SPLIT");
        let tripped = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(Notify::new());
        let mut watcher = DecoyWatcher::new(Vec::new(), &decoy, tripped.clone(), stop.clone());
        let mid = decoy.value.len() / 2;
        watcher
            .write_all(&decoy.value.as_bytes()[..mid])
            .await
            .unwrap();
        assert!(!tripped.load(Ordering::SeqCst));
        watcher
            .write_all(&decoy.value.as_bytes()[mid..])
            .await
            .unwrap();
        assert!(tripped.load(Ordering::SeqCst));
    }
}
