//! A fake worker CLI. Copy it as `claude` or `codex` (plus `.exe` on Windows) into a temp
//! folder. Next to it, `<name>.fake.json` says what to do:
//!
//! ```json
//! { "fixture": "/path/to/output.jsonl", "exit_code": 0, "hang": false, "write_file": null,
//!   "stdin_mode": "all", "write_files": { "src/a.txt": "new text\n" }, "delete_files": [] }
//! ```
//!
//! With `"runs": [ {...}, {...} ]`, the n-th start also takes the keys of the n-th entry (the
//! last one repeats), and its record is kept in `<name>.record.<n>.json` as well.
//!
//! `write_file` is an absolute path (a file outside the worker's folder); `write_files` and
//! `delete_files` are relative to the working directory, like an agent editing its repo.
//!
//! `"stdin_mode": "codex_app_server"` plays a scripted `codex app-server`: it answers
//! `initialize`, `account/login/start`, `thread/start` and `turn/start`, prints the
//! fixture (the turn's notifications) after `turn/start`, and exits when stdin closes.
//! Its record then also lists the methods it got and the `thread/start` params; the API
//! key is recorded only as `"<key>"`. With `"approval": "COMMAND"`, it first asks to run
//! COMMAND (`item/commandExecution/requestApproval`), waits for the answer, records its
//! decision and sends `serverRequest/resolved`. `turn/steer` is answered and its text
//! recorded under `steers`.
//!
//! It writes `<name>.record.json` with its arguments, the names (not the values) of its
//! environment variables, its working directory and its stdin, then prints the fixture.

use std::io::{Read, Write};
use std::path::PathBuf;
use std::thread::sleep;
use std::time::Duration;

use serde_json::{Value, json};

fn main() {
    let exe = std::env::current_exe().unwrap_or_else(|_| PathBuf::from("fakecli"));
    let dir = exe.parent().map(PathBuf::from).unwrap_or_default();
    let name = exe
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("fakecli")
        .to_string();

    let mut config: Value = std::fs::read_to_string(dir.join(format!("{name}.fake.json")))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or(Value::Null);
    let run = next_run(&dir, &name, &mut config);

    if config.get("stdin_mode").and_then(Value::as_str) == Some("codex_app_server") {
        app_server(&dir, &name, &config);
        return;
    }

    // "first_line" acts like a session protocol (omp RPC): it answers after the first line
    // and exits only when stdin closes. Otherwise the whole stdin is read first.
    let first_line_mode = config.get("stdin_mode").and_then(Value::as_str) == Some("first_line");
    let mut stdin = String::new();
    if first_line_mode {
        let _ = std::io::stdin().read_line(&mut stdin);
    } else {
        let _ = std::io::stdin().read_to_string(&mut stdin);
    }
    let mut env_names: Vec<String> = std::env::vars_os()
        .filter_map(|(k, _)| k.into_string().ok())
        .collect();
    env_names.sort();
    let mut record = json!({
        "args": std::env::args().skip(1).collect::<Vec<_>>(),
        "env_names": env_names,
        "cwd": std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_default(),
        "stdin": stdin,
    });
    if let Some(paths) = config.get("record_paths").and_then(Value::as_array) {
        record["read"] = paths
            .iter()
            .filter_map(Value::as_str)
            .map(|p| json!(std::fs::read_to_string(p).ok()))
            .collect();
    }
    let _ = std::fs::write(dir.join(format!("{name}.record.json")), record.to_string());
    if let Some(n) = run {
        let _ = std::fs::write(
            dir.join(format!("{name}.record.{n}.json")),
            record.to_string(),
        );
    }

    // Optional misbehaviour: write a file in the working directory.
    if let Some(file) = config.get("write_file").and_then(Value::as_str) {
        let _ = std::fs::write(file, "changed\n");
    }
    if let Some(files) = config.get("write_files").and_then(Value::as_object) {
        for (rel, text) in files {
            let path = PathBuf::from(rel);
            if let Some(parent) = path.parent()
                && !parent.as_os_str().is_empty()
            {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&path, text.as_str().unwrap_or_default());
        }
    }
    if let Some(files) = config.get("delete_files").and_then(Value::as_array) {
        for rel in files.iter().filter_map(Value::as_str) {
            let _ = std::fs::remove_file(rel);
        }
    }

    if let Some(path) = config.get("fixture").and_then(Value::as_str)
        && let Ok(bytes) = std::fs::read(path)
    {
        let mut out = std::io::stdout().lock();
        let _ = out.write_all(&bytes);
        let _ = out.flush();
    }
    if let Some(names) = config.get("echo_env").and_then(Value::as_array) {
        let mut out = std::io::stdout().lock();
        for name in names.iter().filter_map(Value::as_str) {
            if let Ok(value) = std::env::var(name) {
                let _ = writeln!(out, "env {name}={value}");
                let _ = writeln!(std::io::stderr(), "env {name}={value}");
            }
        }
        let _ = out.flush();
        let _ = std::io::stderr().flush();
    }
    if first_line_mode {
        let mut rest = String::new();
        let _ = std::io::stdin().read_to_string(&mut rest);
    }
    if config.get("hang").and_then(Value::as_bool).unwrap_or(false) {
        loop {
            sleep(Duration::from_secs(1));
        }
    }
    let code = config.get("exit_code").and_then(Value::as_i64).unwrap_or(0);
    std::process::exit(i32::try_from(code).unwrap_or(1));
}

/// With `runs` in the config, counts this start and applies its entry.
fn next_run(dir: &std::path::Path, name: &str, config: &mut Value) -> Option<usize> {
    let runs = config.get("runs")?.as_array()?.clone();
    let counter = dir.join(format!("{name}.count"));
    let n = std::fs::read_to_string(&counter)
        .ok()
        .and_then(|s| s.parse::<usize>().ok())
        .unwrap_or(0)
        + 1;
    let _ = std::fs::write(&counter, n.to_string());
    let entry = runs.get(n - 1).or_else(|| runs.last())?.as_object()?;
    let config = config.as_object_mut()?;
    for (key, value) in entry {
        config.insert(key.clone(), value.clone());
    }
    Some(n)
}

/// A scripted `codex app-server` session (see the module docs).
fn app_server(dir: &std::path::Path, name: &str, config: &Value) {
    let mut methods = Vec::new();
    let mut thread_params = Value::Null;
    let mut login_key_given = false;
    let mut decision = Value::Null;
    let mut steers = Vec::new();
    let approval = config
        .get("approval")
        .and_then(Value::as_str)
        .map(str::to_string);
    let mut out = std::io::stdout();
    let mut say = |v: Value| {
        let _ = writeln!(out, "{v}");
        let _ = out.flush();
    };
    for line in std::io::stdin().lines().map_while(Result::ok) {
        let Ok(msg) = serde_json::from_str::<Value>(&line) else {
            continue;
        };
        let method = msg
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let id = msg.get("id").cloned().unwrap_or(Value::Null);
        if method.is_empty() && id == json!("ap1") {
            // The answer to our approval request: the turn goes on.
            decision = msg["result"]["decision"].clone();
            say(json!({
                "method": "serverRequest/resolved",
                "params": { "threadId": "t-fake", "requestId": "ap1" },
            }));
            print_fixture(config, &mut say);
            continue;
        }
        if !method.is_empty() {
            methods.push(method.clone());
        }
        match method.as_str() {
            "initialize" => say(json!({ "id": id, "result": { "userAgent": "fake" } })),
            "account/login/start" => {
                login_key_given = msg["params"]["apiKey"]
                    .as_str()
                    .is_some_and(|k| !k.is_empty());
                say(json!({ "id": id, "result": { "type": "apiKey" } }));
            }
            "thread/start" => {
                thread_params = msg["params"].clone();
                say(json!({
                    "id": id,
                    "result": { "thread": { "id": "t-fake", "model": "gpt-fake" } },
                }));
            }
            "turn/steer" => {
                steers.push(msg["params"]["input"][0]["text"].clone());
                say(json!({ "id": id, "result": { "turnId": "u-fake" } }));
            }
            "turn/start" => {
                say(json!({
                    "id": id,
                    "result": { "turn": { "id": "u-fake", "status": "inProgress" } },
                }));
                match &approval {
                    Some(command) => say(json!({
                        "id": "ap1",
                        "method": "item/commandExecution/requestApproval",
                        "params": {
                            "threadId": "t-fake",
                            "turnId": "u-fake",
                            "itemId": "c9",
                            "command": command,
                            "cwd": ".",
                            "reason": "needs network",
                        },
                    })),
                    None => print_fixture(config, &mut say),
                }
            }
            _ => {}
        }
    }
    let mut env_names: Vec<String> = std::env::vars_os()
        .filter_map(|(k, _)| k.into_string().ok())
        .collect();
    env_names.sort();
    let record = json!({
        "args": std::env::args().skip(1).collect::<Vec<_>>(),
        "env_names": env_names,
        "codex_home": std::env::var("CODEX_HOME").ok(),
        "methods": methods,
        "thread_params": thread_params,
        "login_key": if login_key_given { "<key>" } else { "" },
        "decision": decision,
        "steers": steers,
    });
    let _ = std::fs::write(dir.join(format!("{name}.record.json")), record.to_string());
}

fn print_fixture(config: &Value, say: &mut impl FnMut(Value)) {
    if let Some(path) = config.get("fixture").and_then(Value::as_str)
        && let Ok(text) = std::fs::read_to_string(path)
    {
        for l in text.lines() {
            say(serde_json::from_str(l).unwrap_or(Value::Null));
        }
    }
}
