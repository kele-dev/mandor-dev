//! The newest output of a task terminal, so that a window that attaches late or reloads sees
//! the screen again.

use std::sync::{Arc, Mutex};

/// How much output is kept.
pub const REPLAY_BYTES: usize = 256 * 1024;

/// Bracketed paste on and off. A screen switches it on once, so the trimmed part may hold the
/// only time it did.
const PASTE_ON: &str = "\x1b[?2004h";
const PASTE_OFF: &str = "\x1b[?2004l";

type Subscriber = Box<dyn FnMut(&str) + Send>;

#[derive(Default)]
struct State {
    kept: String,
    /// Bracketed paste was on where `kept` now starts.
    paste: bool,
    subscriber: Option<Subscriber>,
}

/// Kept output and whoever reads it now. One lock holds both, so what a late reader gets and
/// what follows have no gap and no repeat.
#[derive(Clone, Default)]
pub struct Replay(Arc<Mutex<State>>);

impl std::fmt::Debug for Replay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Replay")
    }
}

impl Replay {
    pub fn push(&self, text: &str) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        state.kept.push_str(text);
        if state.kept.len() > REPLAY_BYTES {
            let mut cut = state.kept.len() - REPLAY_BYTES;
            while !state.kept.is_char_boundary(cut) {
                cut += 1;
            }
            // The last switch that starts before the cut; one that the cut would break goes whole.
            let bytes = state.kept.as_bytes();
            let end = bytes.len().min(cut + PASTE_ON.len() - 1);
            let last = bytes[..end]
                .windows(PASTE_ON.len())
                .enumerate()
                .rfind(|(_, w)| *w == PASTE_ON.as_bytes() || *w == PASTE_OFF.as_bytes());
            if let Some((at, w)) = last {
                let on = w == PASTE_ON.as_bytes();
                cut = cut.max(at + PASTE_ON.len());
                state.paste = on;
            }
            state.kept.drain(..cut);
        }
        if let Some(subscriber) = &mut state.subscriber {
            subscriber(text);
        }
    }

    /// Takes the place of the subscriber before, after giving the new one what is kept.
    pub fn subscribe(&self, mut subscriber: impl FnMut(&str) + Send + 'static) {
        let Ok(mut state) = self.0.lock() else {
            return;
        };
        if state.paste {
            subscriber(PASTE_ON);
        }
        if !state.kept.is_empty() {
            subscriber(&state.kept);
        }
        state.subscriber = Some(Box::new(subscriber));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reader(replay: &Replay) -> Arc<Mutex<String>> {
        let seen = Arc::new(Mutex::new(String::new()));
        let into = seen.clone();
        replay.subscribe(move |s| into.lock().expect("lock").push_str(s));
        seen
    }

    #[test]
    fn a_late_reader_gets_each_piece_once_and_in_order() {
        let replay = Replay::default();
        let writer = replay.clone();
        let written = std::thread::spawn(move || {
            for i in 0..2000 {
                writer.push(&format!("{i};"));
            }
        });
        let seen = reader(&replay);
        written.join().expect("join");
        let all: String = (0..2000).map(|i| format!("{i};")).collect();
        assert_eq!(*seen.lock().expect("lock"), all);
    }

    #[test]
    fn bracketed_paste_outlives_the_trimmed_output() {
        let replay = Replay::default();
        let read = || reader(&replay).lock().expect("lock").clone();
        replay.push(PASTE_ON);
        replay.push(&"a".repeat(REPLAY_BYTES));
        assert_eq!(read(), format!("{PASTE_ON}{}", "a".repeat(REPLAY_BYTES)));

        replay.push(PASTE_OFF);
        replay.push(&"b".repeat(REPLAY_BYTES));
        assert_eq!(read(), "b".repeat(REPLAY_BYTES));

        // The cut falls inside the sequence, which arrived in two pieces.
        replay.push(&PASTE_ON[..3]);
        replay.push(&PASTE_ON[3..]);
        replay.push(&"c".repeat(REPLAY_BYTES - 4));
        assert_eq!(
            read(),
            format!("{PASTE_ON}{}", "c".repeat(REPLAY_BYTES - 4))
        );
    }

    #[test]
    fn only_the_newest_part_is_kept_and_a_new_reader_replaces_the_old() {
        let replay = Replay::default();
        replay.push("old");
        replay.push(&"é".repeat(REPLAY_BYTES));
        replay.push("end");
        let first = reader(&replay);
        {
            let kept = first.lock().expect("lock");
            assert!(kept.len() <= REPLAY_BYTES && kept.len() > REPLAY_BYTES - 4);
            assert!(kept.starts_with('é') && kept.ends_with("éend"));
        }
        let second = reader(&replay);
        replay.push("!");
        assert!(second.lock().expect("lock").ends_with("end!"));
        assert!(first.lock().expect("lock").ends_with("éend"));
    }
}
