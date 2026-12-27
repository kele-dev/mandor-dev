//! The app's own texts in Indonesian. The language is global and the other tests of this
//! binary expect English, so the check starts the binary again and runs alone in it.

use mandor_core::policy::{POLICY_CHECKED_ON, PolicyCtx};
use mandor_core::{ApprovalKind, AuthMode, CliId, ErrorKind, Lang, MandorError, set_lang};
use mandor_term::TermAgent;

use crate::config::{AppConfig, ConfigWarning};
use crate::engine::{Counts, Phase, TaskInfo};
use crate::{
    commands, detect, engine, keys, mcp, notify, providers, rules, terminal, tray, updater,
};

const ALONE: &str = "MANDOR_TEST_INDONESIAN";

#[test]
fn texts_are_indonesian_after_the_choice() {
    if std::env::var_os(ALONE).is_none() {
        let out = std::process::Command::new(std::env::current_exe().expect("test binary"))
            .args([
                "indonesian::texts_are_indonesian_after_the_choice",
                "--exact",
            ])
            .env(ALONE, "1")
            .output()
            .expect("run the test binary");
        let text = String::from_utf8_lossy(&out.stdout);
        assert!(out.status.success(), "{text}");
        assert!(text.contains("1 passed"), "{text}");
        return;
    }
    set_lang(Lang::Id);

    // Tray.
    assert_eq!(tray::open_text(), "Buka Mandor");
    assert_eq!(tray::pause_text(), "Jeda antrean");
    assert_eq!(tray::quit_text(), "Keluar");
    assert_eq!(
        tray::count_text(Counts {
            running: 1,
            queued: 2,
            paused: false
        }),
        "1 tugas berjalan, 2 antre"
    );

    // Notifications.
    let info = TaskInfo {
        task_id: "t1".into(),
        project: "mandor".into(),
        team_id: "team".into(),
        agent: "penulis2".into(),
        cli: "claude".into(),
        cli_name: "Claude Code",
        auth: "api_key".into(),
        model: None,
        provider: None,
        kind: "edit".into(),
        goal: "x".into(),
        scope: vec![],
        apply: None,
        accept: None,
        phase: Phase::Running,
        result: None,
        origin: "app",
    };
    let notice = notify::approval(&info, ApprovalKind::Command);
    assert_eq!(notice.title, "Tugas butuh izinmu");
    assert_eq!(
        notice.line2,
        "@penulis2 · mandor · ingin menjalankan perintah"
    );
    let reminder = crate::reminder::Reminder {
        task_id: "t1".into(),
        project: "mandor".into(),
        goal: "x".into(),
        cli_name: "Claude Code",
        resets_unix: 0,
    };
    assert_eq!(
        notify::reset(&reminder).title,
        "Batas pemakaian sudah pulih"
    );

    // Update notices and the pipe's warning.
    assert!(updater::busy_error(2).starts_with("2 tugas masih berjalan"));
    let pipe = mcp::PipeState::default();
    pipe.fail("x".into());
    assert!(
        pipe.warning()
            .is_some_and(|w| w.starts_with("Tugas dari CLI utama"))
    );

    // Engine, commands, settings, keys, folder rules and detection.
    let error = MandorError::new(ErrorKind::Usage, "cannot undo: files changed");
    assert!(engine::explain_change_error(&error).starts_with("Undo tidak bisa"));
    assert!(commands::no_team_yet().starts_with("Folder ini belum punya Tim"));
    let mut config = AppConfig::default();
    assert_eq!(
        config.set_project_limits("/nope", None, Some(-1.0)),
        Err("Anggaran harus lebih dari 0 USD".to_string())
    );
    assert!(
        ConfigWarning::NoDataDir
            .text()
            .starts_with("Folder data Mandor")
    );
    assert_eq!(
        keys::save("ANTHROPIC_API_KEY", " "),
        Err("API key kosong".to_string())
    );
    assert_eq!(
        keys::check_provider_key("short"),
        Err("API key provider minimal 8 karakter".to_string())
    );
    let store = keys::MemoryKeys::default();
    assert_eq!(
        providers::delete_key(&AppConfig::default(), &store, "gone"),
        Err("Provider itu sudah tidak ada".to_string())
    );
    assert!(rules::refused_read_only().contains("(Baca saja)"));
    assert!(rules::refused_user_decides().contains("(Terapkan or Buang)"));
    let ctx = PolicyCtx {
        today: POLICY_CHECKED_ON,
        in_ci: true,
    };
    let mode = detect::mode_text(CliId::Codex, AuthMode::Subscription, false, &[], ctx);
    assert_eq!(
        mode.text.as_deref(),
        Some("Mati karena variabel CI menyala")
    );

    // Terminals.
    let team: mandor_core::team::Team = serde_json::from_value(serde_json::json!({
        "schema": mandor_core::team::TEAM_SCHEMA,
        "id": "t1",
        "name": "Web",
        "main": { "cli": "claude", "auth": "subscription" },
        "helpers": [{ "role": "reviewer", "cli": "claude", "auth": "api_key", "model": "m", "provider": "my-gw" }]
    }))
    .expect("the team JSON is valid");
    assert_eq!(
        terminal::agent_of(&team, "nobody").unwrap_err(),
        "Tim tidak punya agen nobody"
    );
    assert_eq!(
        terminal::agent_of(&team, "reviewer").unwrap_err(),
        "Agen dengan provider kustom belum bisa jalan di terminal"
    );
    let claude = TermAgent {
        cli: CliId::Claude,
        auth: AuthMode::Subscription,
        model: None,
    };
    let four = [("/w/Web", &claude); 4];
    assert_eq!(
        terminal::admit(four.iter().copied(), "/w/Web", &claude).unwrap_err(),
        "Folder ini sudah punya 4 terminal. Tutup salah satu dulu."
    );
    let codex = TermAgent {
        cli: CliId::Codex,
        auth: AuthMode::Subscription,
        model: None,
    };
    let running = [("/w/Tim", &codex)];
    assert_eq!(
        terminal::admit(running.iter().copied(), "/w/Web", &codex).unwrap_err(),
        "Terminal di Tim sudah memakai langganan Codex, dan login itu hanya untuk satu sekaligus. Tutup dulu atau pakai API key."
    );

    assert_eq!(terminal::closing_error(), "Mandor sedang ditutup.");
    assert_eq!(
        terminal::connecting_error(),
        "Terminal sedang menyambung lagi."
    );
    assert_eq!(
        terminal::silent_error(),
        "Terminal tidak menjawab. Coba lagi sebentar lagi."
    );
    assert_eq!(
        terminal::codex_unsure_error(),
        "Terminal yang masih jalan mungkin memakai langganan Codex, dan login itu hanya untuk satu sekaligus. Coba lagi sebentar lagi, atau pakai API key."
    );
    let colors = mandor_term::Colors {
        fg: "red".into(),
        bg: "#000000".into(),
        cursor: "#000000".into(),
    };
    assert_eq!(
        terminal::check_colors(&colors),
        Err("warna terminal bukan #rrggbb: red".to_string())
    );
    assert_eq!(
        updater::window_terminal_error(),
        "Ada terminal yang berakhir bersama Mandor. Tutup dulu, lalu perbarui."
    );

    // Settings that cannot be written change nothing, the language included.
    let mut config = AppConfig::default();
    config.settings.language = Lang::Id;
    let mut english = config.settings.clone();
    english.language = Lang::En;
    english.keep_in_tray = true;
    let failed = commands::store_settings(&mut config, english.clone(), |_| Err("x".into()));
    assert_eq!(failed, Err("x".to_string()));
    assert_eq!(config.settings.language, Lang::Id);
    assert!(!config.settings.keep_in_tray);
    assert_eq!(tray::quit_text(), "Keluar");
    assert_eq!(
        commands::store_settings(&mut config, english, |_| Ok(())),
        Ok(())
    );
    assert!(config.settings.keep_in_tray);
    assert_eq!(tray::quit_text(), "Quit");
}
