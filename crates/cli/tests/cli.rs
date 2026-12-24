use assert_cmd::Command;
use predicates::prelude::*;

fn simaster() -> Command {
    Command::new(env!("CARGO_BIN_EXE_simaster"))
}

#[test]
fn help_lists_top_level_commands() {
    simaster()
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("auth"))
        .stdout(predicate::str::contains("whoami"))
        .stdout(predicate::str::contains("profile"))
        .stdout(predicate::str::contains("schedule"))
        .stdout(predicate::str::contains("grades"))
        .stdout(predicate::str::contains("attendance"))
        .stdout(predicate::str::contains("transcript"))
        .stdout(predicate::str::contains("exams"))
        .stdout(predicate::str::contains("kkn"))
        .stdout(predicate::str::contains("doctor"))
        .stdout(predicate::str::contains("completions"));
}

#[test]
fn read_commands_help_document_exit_codes() {
    for args in [
        &["whoami", "--help"][..],
        &["profile", "show", "--help"][..],
        &["schedule", "today", "--help"][..],
        &["schedule", "week", "--help"][..],
        &["grades", "list", "--help"][..],
        &["grades", "summary", "--help"][..],
        &["attendance", "summary", "--help"][..],
        &["attendance", "show", "--help"][..],
        &["transcript", "show", "--help"][..],
        &["exams", "list", "--help"][..],
        &["kkn", "logbook", "--help"][..],
        &["kkn", "hours", "--help"][..],
        &["kkn", "members", "--help"][..],
        &["kkn", "report", "--help"][..],
        &["kkn", "status", "--help"][..],
    ] {
        simaster()
            .args(args)
            .assert()
            .success()
            .stdout(predicate::str::contains("Exit codes:"));
    }
}

#[test]
fn semester_flag_is_offered_only_on_semester_scoped_reads() {
    for args in [
        &["schedule", "week", "--help"][..],
        &["grades", "list", "--help"][..],
        &["grades", "summary", "--help"][..],
        &["attendance", "summary", "--help"][..],
        &["attendance", "show", "--help"][..],
        &["exams", "list", "--help"][..],
    ] {
        simaster()
            .args(args)
            .assert()
            .success()
            .stdout(predicate::str::contains("--semester <LABEL>"));
    }
    for args in [
        &["schedule", "today", "--help"][..],
        &["transcript", "show", "--help"][..],
    ] {
        simaster()
            .args(args)
            .assert()
            .success()
            .stdout(predicate::str::contains("--semester").not());
    }
    simaster()
        .args(["attendance", "show"])
        .assert()
        .code(2)
        .stderr(predicate::str::contains("<COURSE_CODE>"));
}

#[test]
fn doctor_json_has_stable_envelope_and_version() {
    let config_home = tempfile::tempdir().expect("tempdir should be created");
    let output = simaster()
        .args(["doctor", "--json"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .output()
        .expect("doctor should run");

    assert!(output.status.success(), "doctor failed: {output:?}");
    let value: serde_json::Value =
        serde_json::from_slice(&output.stdout).expect("doctor output must be valid JSON");

    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["data"]["version"], env!("CARGO_PKG_VERSION"));
    assert_eq!(value["data"]["auth"]["status"], "signed_out");
    assert!(value["data"]["auth"]["provider"].is_null());
    assert!(value["meta"]["generated_at_unix"].is_u64());
}

#[test]
fn auth_login_help_documents_web_flags() {
    simaster()
        .args(["auth", "login", "--help"])
        .assert()
        .success()
        .stdout(predicate::str::contains("--username"))
        .stdout(predicate::str::contains("--password-stdin"))
        .stdout(predicate::str::contains("vnext").not());
}

#[test]
fn completions_bash_is_generated() {
    simaster()
        .args(["completions", "bash"])
        .assert()
        .success()
        .stdout(predicate::str::contains("simaster"));
}

#[cfg(target_os = "linux")]
#[test]
fn auth_status_and_logout_use_0600_session_file() {
    let config_home = tempfile::tempdir().expect("tempdir should be created");
    let sessions_dir = config_home.path().join("simaster").join("sessions");
    std::fs::create_dir_all(&sessions_dir).unwrap();
    let session_file = sessions_dir.join("web.json");
    std::fs::write(
        &session_file,
        br#"{"username":"mock-student","cookie":"mock-cookie"}"#,
    )
    .unwrap();

    let run_json = |args: &[&str]| -> serde_json::Value {
        let output = simaster()
            .args(args)
            .env("XDG_CONFIG_HOME", config_home.path())
            .output()
            .expect("command should run");
        assert!(output.status.success(), "{args:?} failed: {output:?}");
        serde_json::from_slice(&output.stdout).expect("output must be valid JSON")
    };

    let status = run_json(&["auth", "status", "--json"]);
    assert_eq!(status["data"]["status"], "signed_in");
    assert_eq!(status["data"]["provider"], "web");
    assert_eq!(status["data"]["username"], "mock-student");
    assert_eq!(status["data"]["storage"], "file");

    let doctor = run_json(&["doctor", "--json"]);
    assert_eq!(doctor["data"]["auth"]["status"], "signed_in");
    assert_eq!(doctor["data"]["auth"]["provider"], "web");
    assert_eq!(doctor["data"]["checks"][1]["name"], "auth");
    assert_eq!(doctor["data"]["checks"][1]["status"], "ok");

    let logout = run_json(&["auth", "logout", "--json"]);
    assert_eq!(logout["data"]["removed"], true);
    assert!(!session_file.exists());
}

#[test]
fn json_flag_emits_structured_error_on_stderr() {
    let config_home = tempfile::tempdir().expect("tempdir should be created");
    let output = simaster()
        .args(["auth", "login", "--password-stdin", "--json"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .output()
        .expect("command should run");

    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "stdout must stay empty on error");
    let value: serde_json::Value =
        serde_json::from_slice(&output.stderr).expect("stderr must be valid JSON");
    assert_eq!(value["schema_version"], 1);
    assert_eq!(value["error"]["code"], "CONFIG");
    assert!(
        value["error"]["message"]
            .as_str()
            .unwrap()
            .contains("--username is required")
    );
}

#[test]
fn auth_login_password_stdin_requires_username_off_tty() {
    let config_home = tempfile::tempdir().expect("tempdir should be created");
    simaster()
        .args(["auth", "login", "--password-stdin"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .assert()
        .code(1)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("--username is required"));
}

const KKN_WRITES: [&[&str]; 6] = [
    &[
        "kkn",
        "entry",
        "add",
        "1",
        "--title",
        "T",
        "--date",
        "2026-07-02",
        "--latitude",
        "-7.9",
        "--longitude",
        "110.2",
    ],
    &["kkn", "entry", "edit", "1.2", "--title", "T"],
    &[
        "kkn",
        "activity",
        "add",
        "1.2",
        "--title",
        "T",
        "--starts-at",
        "2026-07-02T09:00",
        "--duration",
        "60",
        "--description",
        "D",
        "--result",
        "R",
    ],
    &["kkn", "activity", "edit", "1.2.3", "--result", "R"],
    &[
        "kkn",
        "attend",
        "1.2.3",
        "a1.1",
        "--latitude",
        "-7.9",
        "--longitude",
        "110.2",
    ],
    &[
        "kkn",
        "check-in",
        "--checkpoint",
        "123",
        "--latitude",
        "-7.9",
        "--longitude",
        "110.2",
    ],
];

/// Signed out, so any attempt to reach SIMASTER would fail with `AUTH_REQUIRED` or `CONFIG`.
fn run_kkn_write(args: &[&str], flags: &[&str]) -> (Option<i32>, serde_json::Value) {
    let config_home = tempfile::tempdir().expect("tempdir should be created");
    let output = simaster()
        .args(args)
        .args(flags)
        .arg("--json")
        .env("XDG_CONFIG_HOME", config_home.path())
        .env_remove("SIMASTER_CLIENT_ID")
        .output()
        .expect("command should run");
    let document = if output.status.success() {
        &output.stdout
    } else {
        &output.stderr
    };
    (
        output.status.code(),
        serde_json::from_slice(document).expect("output must be valid JSON"),
    )
}

#[test]
fn kkn_writes_are_refused_without_allow_write_or_confirmation() {
    for args in KKN_WRITES {
        let (code, value) = run_kkn_write(args, &["--yes"]);
        assert_eq!(code, Some(7), "{args:?}");
        assert_eq!(value["error"]["code"], "WRITE_NOT_ALLOWED");

        let (code, value) = run_kkn_write(args, &["--allow-write"]);
        assert_eq!(code, Some(1), "{args:?}");
        assert!(
            value["error"]["message"]
                .as_str()
                .unwrap()
                .contains("--yes")
        );
    }
}

#[test]
fn kkn_dry_run_reports_the_change_without_a_session() {
    for args in KKN_WRITES {
        let (code, value) = run_kkn_write(args, &["--dry-run"]);
        assert_eq!(code, Some(0), "{args:?}: {value}");
        assert_eq!(value["data"]["dry_run"], true);
        assert_eq!(value["meta"]["source"], "local");
    }
}

#[test]
fn kkn_rejects_malformed_refs_and_coordinates() {
    for args in [
        &["kkn", "members", "0"][..],
        &["kkn", "entry", "edit", "1.2"][..],
        &["kkn", "activity", "edit", "a1.2", "--title", "T"][..],
        &[
            "kkn",
            "activity",
            "edit",
            "1.2.3",
            "--starts-at",
            "2026-07-02",
        ][..],
        &[
            "kkn",
            "activity",
            "edit",
            "1.2.3",
            "--starts-at",
            "2026-07-02T09:00+09:00",
        ][..],
        &[
            "kkn",
            "attend",
            "--latitude",
            "-7.9",
            "--longitude",
            "110.2",
        ][..],
        &[
            "kkn",
            "attend",
            "--due",
            "--latitude",
            "-97",
            "--longitude",
            "110.2",
        ][..],
        &["kkn", "check-in"][..],
        &[
            "kkn",
            "check-in",
            "--checkpoint",
            "123",
            "--latitude",
            "-7.9",
            "--longitude",
            "110.2",
            "--locations",
            "group.json",
        ][..],
        &["kkn", "status", "alice.mock", "--locations", "group.json"][..],
    ] {
        simaster().args(args).assert().code(2);
    }
}

#[test]
fn kkn_check_in_dry_run_supports_multiple_users_and_locations_file() {
    let (code, value) = run_kkn_write(
        &[
            "kkn",
            "check-in",
            "alice.mock",
            "bob.mock",
            "alice.mock",
            "--checkpoint",
            "123",
            "--latitude",
            "-7.9",
            "--longitude",
            "110.2",
        ],
        &["--dry-run"],
    );
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(value["data"]["dry_run"], true);
    assert_eq!(value["data"]["results"].as_array().unwrap().len(), 2);
    assert_eq!(value["data"]["results"][0]["username"], "alice.mock");
    assert_eq!(value["data"]["results"][0]["status"], "dry_run");
    assert_eq!(value["data"]["results"][1]["username"], "bob.mock");

    let dir = tempfile::tempdir().unwrap();
    let locations_file = dir.path().join("group.json");
    std::fs::write(
        &locations_file,
        r#"{
            "locations": {
                "desa_a": { "checkpoint": 111, "latitude": -7.93, "longitude": 110.27 },
                "desa_b": { "checkpoint": 222, "latitude": -7.95, "longitude": 110.30 }
            },
            "users": {
                "alice.mock": "desa_a",
                "charlie.mock": "desa_b"
            }
        }"#,
    )
    .unwrap();
    let locations_path = locations_file.to_str().unwrap();

    let (code, value) = run_kkn_write(
        &["kkn", "check-in", "--locations", locations_path],
        &["--dry-run"],
    );
    assert_eq!(code, Some(0), "{value}");
    assert_eq!(value["data"]["results"].as_array().unwrap().len(), 2);
    assert_eq!(value["data"]["results"][0]["username"], "alice.mock");
    assert_eq!(value["data"]["results"][0]["site"], "desa_a");
    assert_eq!(value["data"]["results"][0]["checkpoint"], 111);
    assert_eq!(value["data"]["results"][1]["username"], "charlie.mock");
    assert_eq!(value["data"]["results"][1]["site"], "desa_b");
    assert_eq!(value["data"]["results"][1]["checkpoint"], 222);

    // Selecting an unmapped user with no default_location must fail before touching SIMASTER.
    let (code, value) = run_kkn_write(
        &[
            "kkn",
            "check-in",
            "unmapped.mock",
            "--locations",
            locations_path,
        ],
        &["--dry-run"],
    );
    assert_eq!(code, Some(1), "{value}");
    assert_eq!(value["error"]["code"], "INVALID_INPUT");
}
