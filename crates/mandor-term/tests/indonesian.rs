//! The texts of the terminal panel in Indonesian. A test binary of its own, with one
//! test: the language is global, so setting it would disturb tests beside it.

use mandor_adapters::HostEnv;
use mandor_core::{AuthMode, CliId, Lang, set_lang};
use mandor_term::{TermAgent, Terminal, plan};

#[test]
fn texts_are_indonesian_after_the_choice() {
    set_lang(Lang::Id);
    let dir = std::env::temp_dir();
    let host = HostEnv::from_pairs([("PATH", "")]);

    let opencode = TermAgent {
        cli: CliId::Opencode,
        auth: AuthMode::ApiKey,
        model: None,
        effort: None,
    };
    let err = plan(&opencode, &host, &dir, 80, 24, None).expect_err("opencode");
    assert!(err.contains("Claude Code dan Codex"), "{err}");
    let claude = TermAgent {
        cli: CliId::Claude,
        auth: AuthMode::ApiKey,
        model: None,
        effort: None,
    };
    let err = plan(&claude, &host, &dir, 80, 24, None).expect_err("no key");
    assert!(err.contains("Simpan di Pengaturan"), "{err}");

    let mut spec = any_spec();
    spec.cwd = dir.join("mandor-term-no-such-folder");
    let err = Terminal::spawn(&spec, |_| {}, |_| {}).expect_err("missing folder");
    assert!(err.ends_with("tidak ada"), "{err}");
}

/// A spec that never starts: its folder is checked first.
fn any_spec() -> mandor_term::TermSpec {
    mandor_term::TermSpec {
        program: "none".into(),
        args: vec![],
        cwd: std::env::temp_dir(),
        env: vec![],
        cols: 80,
        rows: 24,
    }
}
