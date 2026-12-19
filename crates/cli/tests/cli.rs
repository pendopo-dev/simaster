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
