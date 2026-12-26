//! The texts of this crate in Indonesian. A test binary of its own, with one test: the
//! language is global, so setting it would disturb tests that run beside it.

use mandor_core::policy::{POLICY_CHECKED_ON, PolicyCtx};
use mandor_core::project_file::ProjectFile;
use mandor_core::team::{self, Role};
use mandor_core::write::HoldReason;
use mandor_core::{Lang, Provider, ProviderApi, set_lang};

#[test]
fn texts_are_indonesian_after_the_choice() {
    set_lang(Lang::Id);

    assert_eq!(Role::Coder.label(), "Penulis kode");
    assert_eq!(team::mention_label("penulis2"), "penulis2");
    assert_eq!(team::mention_label("utama"), "utama");

    let mut tim = team::templates().remove(0).team;
    tim.name = String::new();
    let ctx = PolicyCtx {
        today: POLICY_CHECKED_ON,
        in_ci: false,
    };
    let issues = team::check_team(&tim, &[], ctx);
    assert!(
        issues.iter().any(|i| i.message == "Tim belum punya nama"),
        "{issues:?}"
    );
    // Both sets of names are understood in either language.
    assert_eq!(
        team::resolve_mention(&tim, "@main"),
        Some(team::Target::Main)
    );
    assert_eq!(team::templates()[4].name, "Semua API key");

    assert_eq!(
        HoldReason::AcceptFailed.explain(),
        "Cek accept gagal, jadi perubahannya ditahan"
    );
    let err = ProjectFile::parse("{\"mode\":\"yolo\"}").expect_err("unknown mode");
    assert!(err.contains("tidak dikenal"), "{err}");

    let http = Provider {
        id: "gw".into(),
        name: "Gateway".into(),
        api: ProviderApi::Anthropic,
        base_url: "http://a.example".into(),
    };
    let err = http.validate().expect_err("http needs localhost");
    assert_eq!(
        err.message,
        "alamat harus memakai https; http hanya untuk komputer ini (localhost, 127.x.x.x, [::1])"
    );
}
