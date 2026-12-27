//! The private core with the real herdr-core, in a temporary data folder. Runs only when the
//! runtime files are in `app/src-tauri/runtime/`; otherwise it says that it was skipped.
//! The guard stops the core of this data folder, also when a check fails; it never reaches
//! another session.
#![cfg(windows)]

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use mandor_term::{CoreHome, CoreRun, ViewEnd};
use tokio::time::sleep;

/// The runtime files the install folder of the test is made of, relative to both folders.
const RUNTIME_FILES: [&str; 3] = [
    "runtime/herdr-core.exe",
    "conpty.dll",
    "x64/OpenConsole.exe",
];

/// Stops the core of the data folder when the test ends, whether a check failed or not.
struct Guard<'a>(&'a CoreHome);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        if let Ok(rt) = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
        {
            let _ = rt.block_on(self.0.stop());
        }
    }
}

/// Waits until the output (in `buf`) holds `needle`.
async fn until(rx: &Receiver<String>, buf: &mut String, needle: &str) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while !buf.contains(needle) {
        assert!(
            Instant::now() < deadline,
            "no {needle:?} in the output: {buf:?}"
        );
        while let Ok(chunk) = rx.try_recv() {
            buf.push_str(&chunk);
        }
        sleep(Duration::from_millis(50)).await;
    }
}

/// Whether a file under `dir` holds `marker`.
fn holds(dir: &Path, marker: &[u8]) -> bool {
    let Ok(entries) = fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let path = entry.path();
        if path.is_dir() {
            holds(&path, marker)
        } else {
            fs::read(&path).is_ok_and(|bytes| bytes.windows(marker.len()).any(|w| w == marker))
        }
    })
}

#[test]
fn the_private_core_keeps_a_terminal_across_attaches() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../app/src-tauri/runtime");
    if !source.join("runtime/herdr-core.exe").is_file() {
        println!("skipped: the runtime files are not in app/src-tauri/runtime");
        return;
    }

    let data = tempfile::tempdir().expect("tmp");
    let install = tempfile::tempdir().expect("tmp");
    for rel in RUNTIME_FILES {
        let dst = install.path().join(rel);
        fs::create_dir_all(dst.parent().expect("parent")).expect("dir");
        fs::copy(source.join(rel), dst).expect("copy");
    }
    fs::write(install.path().join("mandor-terminal.exe"), b"dummy").expect("dummy");

    let home = CoreHome::new(data.path(), install.path());
    let _guard = Guard(&home);
    assert!(home.available());
    let bin = home.programs().expect("programs");
    let marker = format!("MARK{}", std::process::id());
    let state = home.dir().join("state");
    let manifest = env!("CARGO_MANIFEST_DIR");

    let rt = tokio::runtime::Runtime::new().expect("runtime");
    rt.block_on(async {
        let mut link = home.ensure().await.expect("start");
        assert!(!link.version.is_empty());

        let run = CoreRun {
            argv: vec!["cmd.exe".into(), "/D".into(), "/Q".into()],
            cwd: data.path().to_path_buf(),
            env: BTreeMap::from([(
                "PATH".to_string(),
                format!("X:\\mx-first;{}", std::env::var("PATH").unwrap_or_default()),
            )]),
            labels: BTreeMap::from([("test".to_string(), "core".to_string())]),
            cols: 200,
            rows: 50,
            colors: None,
        };
        let term = link.run(&run).await.expect("run");

        let (out_tx, out_rx) = channel::<String>();
        let (end_tx, end_rx) = channel::<ViewEnd>();
        let view = link
            .attach(
                &term.address,
                200,
                50,
                None,
                move |s: String| {
                    let _ = out_tx.send(s);
                },
                move |end: ViewEnd| {
                    let _ = end_tx.send(end);
                },
            )
            .await
            .expect("attach");
        let mut buf = String::new();
        view.write_input(format!("echo {marker}\r\n").as_bytes())
            .expect("input");
        until(&out_rx, &mut buf, &marker).await;
        assert!(
            !holds(&state, marker.as_bytes()),
            "the screen is on disk while it runs"
        );

        // The program gets its own environment: nothing of cargo, and PATH from the run comes first.
        view.write_input(b"echo ~%CARGO_MANIFEST_DIR%~\r\necho ~%PATH:~0,12%~\r\n")
            .expect("input");
        until(&out_rx, &mut buf, "~X:\\mx-first;~").await;
        assert!(
            !buf.contains(&format!("~{manifest}")),
            "cargo's variables reach the program"
        );

        // A viewer that closes its connection only detaches.
        drop(view);
        assert!(end_rx.try_recv().is_err());

        let link = home.ensure().await.expect("reconnect");
        let (out_tx, out_rx) = channel::<String>();
        let (end_tx, end_rx) = channel::<ViewEnd>();
        let view = link
            .attach(
                &term.address,
                200,
                50,
                None,
                move |s: String| {
                    let _ = out_tx.send(s);
                },
                move |end: ViewEnd| {
                    let _ = end_tx.send(end);
                },
            )
            .await
            .expect("attach again");
        let mut buf = String::new();
        until(&out_rx, &mut buf, &marker).await;

        view.write_input(b"exit 7\r\n").expect("input");
        let deadline = Instant::now() + Duration::from_secs(30);
        let end = loop {
            if let Ok(end) = end_rx.try_recv() {
                break end;
            }
            assert!(Instant::now() < deadline, "the program did not end");
            sleep(Duration::from_millis(50)).await;
        };
        assert_eq!(end, ViewEnd::Exited(Some(7)));
        sleep(Duration::from_secs(1)).await;
        assert!(
            !holds(&state, marker.as_bytes()),
            "the screen stayed on disk"
        );
        drop(view);

        home.stop().await.expect("stop");
    });

    assert!(!home.dir().join("pipe").exists(), "the pipe file stayed");
    for rel in [
        "herdr-core.exe",
        "conpty/conpty.dll",
        "conpty/x64/OpenConsole.exe",
        "mandor-terminal.exe",
    ] {
        let path = bin.join(rel);
        // A process needs some milliseconds to end after `server stop` has answered.
        let deadline = Instant::now() + Duration::from_secs(5);
        while OpenOptions::new().write(true).open(&path).is_err() {
            assert!(
                Instant::now() < deadline,
                "a program still runs: {}",
                path.display()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}
