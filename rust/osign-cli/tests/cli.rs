//! End-to-end checks of the `osign` binary.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn osign(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_osign"))
        .args(args)
        .output()
        .expect("runs")
}

fn corpus(rel: &str) -> String {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance")
        .join(rel)
        .to_string_lossy()
        .into_owned()
}

fn scratch(name: &str) -> PathBuf {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn validate_reports_success_and_failure_through_the_exit_status() {
    let ok = osign(&["validate", &corpus("migrate/hello-world.canvas")]);
    assert_eq!(ok.status.code(), Some(0), "{ok:?}");
    assert!(String::from_utf8_lossy(&ok.stdout).contains("ok (osign page)"));

    let bad = osign(&["validate", &corpus("invalid/version-newer-major.canvas")]);
    assert_eq!(bad.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&bad.stdout).contains("[version]"));

    let legacy = osign(&["validate", &corpus("migrate/hello-world.osign.json")]);
    assert_eq!(legacy.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&legacy.stdout).contains("osign migrate"));
}

#[test]
fn fmt_check_then_fmt_then_check_again() {
    let dir = scratch("fmt");
    let file = dir.join("page.canvas");
    std::fs::copy(corpus("valid/key-order.input.canvas"), &file).unwrap();
    let file = file.to_string_lossy().into_owned();
    assert_eq!(osign(&["fmt", "--check", &file]).status.code(), Some(1));
    assert_eq!(osign(&["fmt", &file]).status.code(), Some(0));
    assert_eq!(osign(&["fmt", "--check", &file]).status.code(), Some(0));
    assert_eq!(
        std::fs::read(&file).unwrap(),
        std::fs::read(corpus("valid/key-order.canvas")).unwrap()
    );
}

#[test]
fn migrate_writes_the_expected_file_and_refuses_to_overwrite() {
    let dir = scratch("migrate");
    let input = dir.join("rules.osign.json");
    std::fs::copy(corpus("migrate/rules.osign.json"), &input).unwrap();
    let input = input.to_string_lossy().into_owned();
    let first = osign(&["migrate", &input]);
    assert_eq!(first.status.code(), Some(0), "{first:?}");
    assert_eq!(
        std::fs::read(dir.join("rules.canvas")).unwrap(),
        std::fs::read(corpus("migrate/rules.canvas")).unwrap()
    );
    assert_eq!(osign(&["migrate", &input]).status.code(), Some(1));
    assert_eq!(
        osign(&["migrate", &input, "--force"]).status.code(),
        Some(0)
    );
    let stdout = osign(&["migrate", &input, "-o", "-"]);
    assert_eq!(
        stdout.stdout,
        std::fs::read(corpus("migrate/rules.canvas")).unwrap()
    );
}

#[test]
fn usage_errors_exit_with_2() {
    assert_eq!(osign(&[]).status.code(), Some(2));
    assert_eq!(osign(&["render", "x.canvas"]).status.code(), Some(2));
    assert_eq!(
        osign(&["fmt", "--write", "x.canvas"]).status.code(),
        Some(2)
    );
}
