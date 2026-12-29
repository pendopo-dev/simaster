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
        "--username",
        "mock.user",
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
        // Attendance reads the logbook to show which activities it would record.
        if args[1] == "attend" {
            assert_eq!(value["error"]["code"], "AUTH_REQUIRED");
            continue;
        }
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
        &["kkn", "attend", "--due", "--latitude", "-7.9"][..],
        &["kkn", "check-in", "--checkpoint", "123"][..],
        &["kkn", "check-in", "alice.mock", "--all"][..],
        &["kkn", "status", "alice.mock", "--all"][..],
        &[
            "kkn",
            "check-in",
            "--all",
            "--latitude",
            "-7.9",
            "--longitude",
            "110.2",
        ][..],
    ] {
        simaster().args(args).assert().code(2);
    }
}

#[cfg(target_os = "linux")]
#[test]
fn kkn_uses_saved_sites_and_account() {
    let home = tempfile::tempdir().unwrap();
    let dir = home.path().join("simaster");
    std::fs::create_dir_all(dir.join("sessions")).unwrap();
    let run = |args: &[&str]| {
        let output = simaster()
            .args(args)
            .arg("--json")
            .env("XDG_CONFIG_HOME", home.path())
            .output()
            .unwrap();
        let document = if output.status.success() {
            &output.stdout
        } else {
            &output.stderr
        };
        let value: serde_json::Value = serde_json::from_slice(document).unwrap();
        (output.status.code(), value)
    };

    let password_file = dir.join("sessions").join("password.json");
    std::fs::write(
        &password_file,
        r#"{"username":"alice.mock","password":"mock-password"}"#,
    )
    .unwrap();
    let (_, status) = run(&["auth", "status"]);
    assert_eq!(status["data"]["password_saved"], true);
    assert!(!status.to_string().contains("mock-password"));

    let (code, value) = run(&["kkn", "check-in", "--dry-run"]);
    assert_eq!(code, Some(1));
    assert_eq!(value["error"]["code"], "CONFIG");

    std::fs::write(
        dir.join("kkn.json"),
        r#"{
            "locations": {
                "desa_a": { "checkpoint": 111, "latitude": -7.93, "longitude": 110.27 },
                "desa_b": { "checkpoint": 222, "latitude": -7.95, "longitude": 110.30 }
            },
            "users": { "alice.mock": "desa_a", "bob.mock": "desa_b" }
        }"#,
    )
    .unwrap();
    let checkpoints = |args: &[&str]| {
        let (code, value) = run(args);
        assert_eq!(code, Some(0), "{value}");
        value["data"]["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["checkpoint"].as_u64().unwrap())
            .collect::<Vec<_>>()
    };
    // Nobody named means the operator alone, never the whole group.
    assert_eq!(checkpoints(&["kkn", "check-in", "--dry-run"]), [111]);
    assert_eq!(
        checkpoints(&["kkn", "check-in", "bob.mock", "bob.mock", "--dry-run"]),
        [222]
    );
    assert_eq!(
        checkpoints(&["kkn", "check-in", "--all", "--dry-run"]),
        [111, 222]
    );
    let (code, value) = run(&["kkn", "check-in", "unmapped.mock", "--dry-run"]);
    assert_eq!(code, Some(1));
    assert_eq!(value["error"]["code"], "INVALID_INPUT");

    std::fs::write(
        dir.join("sessions").join("web.json"),
        r#"{"username":"unmapped.mock","cookie":"mock-cookie"}"#,
    )
    .unwrap();
    let (code, value) = run(&["kkn", "attend", "--today", "--dry-run"]);
    assert_eq!(code, Some(1), "{value}");
    assert_eq!(value["error"]["code"], "INVALID_INPUT");

    let (_, logout) = run(&["auth", "logout"]);
    assert_eq!(logout["data"]["removed"], true);
    assert!(!password_file.exists());
}

#[test]
fn format_json_and_jsonl_flags_work_and_conflict_with_json_shorthand() {
    let config_home = tempfile::tempdir().unwrap();

    simaster()
        .args(["doctor", "--json", "--format", "jsonl"])
        .assert()
        .code(2);

    let json_out = simaster()
        .args(["doctor", "--format", "json"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .output()
        .unwrap();
    assert!(json_out.status.success());
    let json_val: serde_json::Value = serde_json::from_slice(&json_out.stdout).unwrap();
    assert_eq!(json_val["schema_version"], 1);

    let stream_out = simaster()
        .args(["doctor", "--format", "jsonl"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .output()
        .unwrap();
    assert!(stream_out.status.success());
    let stream_text = String::from_utf8(stream_out.stdout).unwrap();
    assert_eq!(stream_text.lines().count(), 1);
    let stream_val: serde_json::Value =
        serde_json::from_str(stream_text.lines().next().unwrap()).unwrap();
    assert_eq!(stream_val["schema_version"], 1);
    assert_eq!(stream_val["data"]["auth"]["status"], "signed_out");

    let text_out = simaster()
        .args(["doctor", "--format", "text"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .output()
        .unwrap();
    assert!(text_out.status.success());
    assert!(
        String::from_utf8(text_out.stdout)
            .unwrap()
            .contains("simaster doctor")
    );

    // kkn report --kind must compose cleanly with --json and --format json without arg collision.
    for extra in [&["--json"][..], &["--format", "json"][..]] {
        let out = simaster()
            .args(["kkn", "report", "--kind", "html"])
            .args(extra)
            .env("XDG_CONFIG_HOME", config_home.path())
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(3), "{extra:?}: {out:?}");
        let err_val: serde_json::Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(err_val["error"]["code"], "AUTH_REQUIRED");
    }

    // Errors under --format jsonl are emitted as one compact JSON line on stderr.
    let err_out = simaster()
        .args(["auth", "login", "--no-input", "--format", "jsonl"])
        .env("XDG_CONFIG_HOME", config_home.path())
        .output()
        .unwrap();
    assert_eq!(err_out.status.code(), Some(1));
    assert!(err_out.stdout.is_empty());
    let err_text = String::from_utf8(err_out.stderr).unwrap();
    assert_eq!(err_text.lines().count(), 1);
    let err_val: serde_json::Value =
        serde_json::from_str(err_text.lines().next().unwrap()).unwrap();
    assert_eq!(err_val["error"]["code"], "INPUT_REQUIRED");
}

#[test]
fn no_input_refuses_every_prompt_site_with_typed_error() {
    let config_home = tempfile::tempdir().unwrap();
    let assert_input_required = |args: &[&str], extra_envs: &[(&str, &str)]| {
        let mut cmd = simaster();
        cmd.args(args)
            .args(["--no-input", "--json"])
            .env("XDG_CONFIG_HOME", config_home.path());
        for (k, v) in extra_envs {
            cmd.env(k, v);
        }
        let output = cmd.output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{args:?}: stdout must be empty");
        let value: serde_json::Value =
            serde_json::from_slice(&output.stderr).expect("stderr must be valid JSON");
        assert_eq!(
            value["error"]["code"], "INPUT_REQUIRED",
            "{args:?}: {value}"
        );
    };

    // Auth credential & username prompts.
    assert_input_required(&["auth", "login"], &[]);
    assert_input_required(&["auth", "login", "--password-stdin"], &[]);

    // Write confirmation prompts (KKN + EDOM).
    assert_input_required(
        &[
            "kkn",
            "entry",
            "edit",
            "1.2",
            "--title",
            "T",
            "--allow-write",
        ],
        &[],
    );
    assert_input_required(&["edom", "fill", "--rating", "baik", "--allow-write"], &[]);

    // KKN username & password prompts.
    assert_input_required(&["kkn", "check-in", "--dry-run"], &[]);
    assert_input_required(
        &["kkn", "status", "--username", "mock.user"],
        &[
            ("SIMASTER_CLIENT_ID", "mock-id"),
            ("SIMASTER_CLIENT_SECRET", "mock-secret"),
            ("SIMASTER_REDIRECT_URI", "https://example.invalid/cb"),
        ],
    );
}
