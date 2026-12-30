//! Keeps resolved API keys out of worker output before it is stored or decoded.

use std::fs::File;
use std::io::{self, Write};
use std::path::Path;
use std::pin::Pin;
use std::task::{Context, Poll};

use mandor_adapters::HostEnv;
use tokio::io::AsyncWrite;

/// Short values would replace ordinary text, so they are left alone.
const MIN_SECRET: usize = 8;

/// Most bytes kept from one worker's stderr or output log.
pub(crate) const MAX_RUN_LOG_BYTES: u64 = 16 * 1024 * 1024;

/// Most bytes of one line that wait for its end.
const MAX_PENDING: usize = 1024 * 1024;

/// The values that must not appear in a run folder: the worker's key variables from the
/// host and the environment it was given.
pub(crate) fn secrets(host: &HostEnv, env: &[(String, String)], vars: &[&str]) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut push = |value: &str| {
        let bytes = value.as_bytes();
        if bytes.len() >= MIN_SECRET && !out.iter().any(|s| s.as_slice() == bytes) {
            out.push(bytes.to_vec());
        }
    };
    for name in vars {
        if let Some(v) = host.get(name) {
            push(v);
        }
    }
    for (k, v) in env {
        let up = k.to_ascii_uppercase();
        let looks = up.ends_with("_KEY")
            || up.ends_with("_KEYS")
            || up.contains("ACCESS_KEY")
            || up.contains("TOKEN")
            || up.contains("SECRET")
            || up.contains("PASSWORD")
            || up.contains("PASSWD")
            || up.contains("CREDENTIAL")
            || up.ends_with("_AUTH")
            || up.ends_with("_DSN")
            || up.ends_with("_PAT")
            || matches!(
                up.as_str(),
                "KUBECONFIG" | "SSH_AUTH_SOCK" | "DOCKER_AUTH_CONFIG"
            );
        if looks {
            push(v);
        }
    }
    // Longest first, so a short key cannot split a longer one.
    out.sort_by_key(|s| std::cmp::Reverse(s.len()));
    out
}

/// How the keys of well-known services begin, with the letters that follow at least.
const KEY_STARTS: [(&str, usize); 19] = [
    ("sk-ant-", 20),
    ("sk-proj-", 20),
    ("sk-or-", 20),
    ("sk-", 20),
    ("sk_live_", 16),
    ("rk_live_", 16),
    ("ghp_", 30),
    ("gho_", 30),
    ("ghu_", 30),
    ("ghs_", 30),
    ("github_pat_", 30),
    ("glpat-", 16),
    ("xoxb-", 16),
    ("xoxp-", 16),
    ("AIza", 30),
    ("AKIA", 16),
    ("ASIA", 16),
    ("hf_", 30),
    ("npm_", 30),
];

/// What looks like a key in a text that someone typed. Mandor may not know it from anywhere else.
pub(crate) fn typed_keys(text: &str) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = text
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        .filter(|word| {
            KEY_STARTS.iter().any(|(start, rest)| {
                word.strip_prefix(start)
                    // A name such as sk-learn-something-long has no digit.
                    .is_some_and(|w| w.len() >= *rest && w.bytes().any(|b| b.is_ascii_digit()))
            })
        })
        .map(|word| word.as_bytes().to_vec())
        .collect();
    out.sort_by_key(|s| std::cmp::Reverse(s.len()));
    out.dedup();
    out
}

/// `text` without the `secrets`; borrowed when it holds none.
pub(crate) fn hidden<'a>(text: &'a str, secrets: &[Vec<u8>]) -> std::borrow::Cow<'a, str> {
    let clean = redact(text.as_bytes(), secrets);
    if clean == text.as_bytes() {
        text.into()
    } else {
        String::from_utf8_lossy(&clean).into_owned().into()
    }
}

/// Like [`redact`], also hiding keys that match known service prefixes even if absent from `secrets`.
pub(crate) fn scrub(text: &[u8], secrets: &[Vec<u8>]) -> Vec<u8> {
    let found = typed_keys(&String::from_utf8_lossy(text));
    if found.is_empty() {
        return redact(text, secrets);
    }
    let mut combined = Vec::with_capacity(secrets.len() + found.len());
    combined.extend(secrets.iter().cloned());
    combined.extend(found);
    combined.sort_by_key(|s| std::cmp::Reverse(s.len()));
    combined.dedup();
    redact(text, &combined)
}

pub(crate) fn redact(text: &[u8], secrets: &[Vec<u8>]) -> Vec<u8> {
    if secrets.is_empty() {
        return text.to_vec();
    }
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    'outer: while i < text.len() {
        for secret in secrets {
            if text[i..].starts_with(secret) {
                out.extend_from_slice(b"[key]");
                i += secret.len();
                continue 'outer;
            }
        }
        out.push(text[i]);
        i += 1;
    }
    out
}

/// Writes worker stderr with keys replaced, holding back a partial line so a key split
/// across two reads is still caught.
pub(crate) struct RedactingFile {
    file: File,
    secrets: Vec<Vec<u8>>,
    pending: Vec<u8>,
    limit: u64,
    written: u64,
}

impl RedactingFile {
    pub(crate) fn create(path: &Path, secrets: Vec<Vec<u8>>, limit: u64) -> io::Result<Self> {
        Ok(Self {
            file: File::create(path)?,
            secrets,
            pending: Vec::new(),
            limit,
            written: 0,
        })
    }

    fn drain(&mut self, all: bool) -> io::Result<()> {
        let cut = if all {
            self.pending.len()
        } else {
            self.pending
                .iter()
                .rposition(|b| *b == b'\n')
                .map_or(0, |i| i + 1)
        };
        if cut == 0 {
            return Ok(());
        }
        let chunk: Vec<u8> = self.pending.drain(..cut).collect();
        let clean = scrub(&chunk, &self.secrets);
        let room = self.limit.saturating_sub(self.written) as usize;
        let take = clean.len().min(room);
        if take == 0 {
            return Ok(());
        }
        self.file.write_all(&clean[..take])?;
        self.written += take as u64;
        Ok(())
    }
}

impl AsyncWrite for RedactingFile {
    fn poll_write(
        mut self: Pin<&mut Self>,
        _cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<io::Result<usize>> {
        self.pending.extend_from_slice(buf);
        // A program that never ends its line must not fill the memory.
        let all = self.pending.len() > MAX_PENDING;
        Poll::Ready(self.drain(all).map(|()| buf.len()))
    }

    fn poll_flush(mut self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Poll::Ready(self.drain(true).and_then(|()| self.file.flush()))
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        self.as_mut().poll_flush(cx)
    }
}

impl Drop for RedactingFile {
    fn drop(&mut self) {
        let _ = self.drain(true);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::AsyncWriteExt;

    #[test]
    fn typed_keys_are_found_by_how_they_begin() {
        let anthropic = format!("sk-ant-api03-{}", "a1B2".repeat(10));
        let github = format!("ghp_{}", "x9".repeat(18));
        let text = format!(
            "pakai {anthropic}, lalu (\"{github}\"). Lihat sk-learn-pipeline-with-long-name"
        );
        let found = typed_keys(&text);
        assert_eq!(found, vec![anthropic.into_bytes(), github.into_bytes()]);
        assert_eq!(
            hidden(&text, &found),
            "pakai [key], lalu (\"[key]\"). Lihat sk-learn-pipeline-with-long-name"
        );
        assert!(typed_keys("sk-short1 AKIA1 task-1234567890123456789012345").is_empty());
    }

    #[test]
    fn redacts_keys_and_keeps_other_text() {
        let secrets = vec![b"sk-secret-123456".to_vec()];
        assert_eq!(redact(b"a sk-secret-123456 b", &secrets), b"a [key] b");
        assert_eq!(redact(b"nothing here", &secrets), b"nothing here");
    }

    #[tokio::test]
    async fn stderr_writer_redacts_a_key_split_across_writes() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stderr.log");
        let secrets = vec![b"sk-secret-123456".to_vec()];
        let mut file = RedactingFile::create(&path, secrets, MAX_RUN_LOG_BYTES).unwrap();
        file.write_all(b"start sk-sec").await.unwrap();
        file.write_all(b"ret-123456 end\nnext\n").await.unwrap();
        file.flush().await.unwrap();
        assert_eq!(
            std::fs::read(&path).unwrap(),
            b"start [key] end\nnext\n".to_vec()
        );
    }

    #[tokio::test]
    async fn stderr_writer_stops_at_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stderr.log");
        let mut file = RedactingFile::create(&path, vec![], 5).unwrap();
        file.write_all(b"abcdef\\n").await.unwrap();
        file.flush().await.unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"abcde");
    }

    #[tokio::test]
    async fn scrub_and_writer_redact_known_prefix_keys_without_trailing_newline() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("stderr.log");
        let typed = format!("sk-ant-api03-{}", "a1B2".repeat(10));
        let explicit = b"custom-secret-9999".to_vec();
        let raw = format!("err custom-secret-9999 and {typed}");
        let scrubbed = scrub(raw.as_bytes(), std::slice::from_ref(&explicit));
        assert_eq!(scrubbed, b"err [key] and [key]");
        {
            let mut file = RedactingFile::create(&path, vec![explicit], MAX_RUN_LOG_BYTES).unwrap();
            file.write_all(raw.as_bytes()).await.unwrap();
        }
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "err [key] and [key]"
        );
    }
}
