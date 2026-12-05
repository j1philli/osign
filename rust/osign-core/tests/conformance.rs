//! Runs every case in the language-neutral conformance corpus
//! (`conformance/manifest.json`; format described in `conformance/README.md`).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use osign_core::{ErrorKind, codec, manifest, migrate, validate};
use serde_json::Value;

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance")
}

fn bytes(rel: &str) -> Vec<u8> {
    std::fs::read(root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn canonical(input: &[u8]) -> Result<String, osign_core::Error> {
    match osign_core::json::parse_strict(input) {
        Ok(v) if codec::is_manifest(&v) => manifest::canonicalize(input),
        _ => codec::canonicalize(input),
    }
}

fn str_field<'a>(case: &'a Value, key: &str) -> &'a str {
    case[key]
        .as_str()
        .unwrap_or_else(|| panic!("case {} has no {key}", case["id"]))
}

/// The expected output must itself be valid, canonical and free of
/// reconciliations: reading it back changes nothing.
fn check_fixed_point(rel: &str, failures: &mut Vec<String>) {
    let report = validate(&bytes(rel));
    if !report.is_valid() {
        failures.push(format!(
            "{rel}: expected output is invalid: {:?}",
            report.errors
        ));
    }
    if report.canonical != Some(true) {
        failures.push(format!("{rel}: expected output is not canonical"));
    }
    if !report.reconciliations.is_empty() {
        failures.push(format!(
            "{rel}: expected output reconciles: {:?}",
            report.reconciliations
        ));
    }
}

fn run(case: &Value, failures: &mut Vec<String>) {
    let id = str_field(case, "id");
    let input = bytes(str_field(case, "input"));
    match str_field(case, "kind") {
        "canonical" => {
            let report = validate(&input);
            if !report.is_valid() || report.canonical != Some(true) {
                failures.push(format!(
                    "{id}: not valid and canonical: {:?}",
                    report.errors
                ));
            }
            check_fixed_point(str_field(case, "input"), failures);
        }
        "format" => {
            let expected = bytes(str_field(case, "expected"));
            match canonical(&input) {
                Ok(out) if out.as_bytes() == expected => {}
                Ok(out) => failures.push(format!(
                    "{id}: canonical output differs from {}:\n{out}",
                    str_field(case, "expected")
                )),
                Err(e) => failures.push(format!("{id}: {e}")),
            }
            let report = validate(&input);
            let got: BTreeSet<&str> = report.errors.iter().map(|e| e.kind.as_str()).collect();
            let want: BTreeSet<&str> = case["errors"]
                .as_array()
                .map(|a| a.iter().map(|v| v.as_str().unwrap()).collect())
                .unwrap_or_default();
            if got != want {
                failures.push(format!("{id}: input errors {got:?}, expected {want:?}"));
            }
            let got: Vec<(String, String)> = report
                .reconciliations
                .iter()
                .map(|r| (r.kind_name().to_owned(), r.id().to_owned()))
                .collect();
            let want: Vec<(String, String)> = case["reconciliations"]
                .as_array()
                .expect("format cases list reconciliations")
                .iter()
                .map(|r| {
                    (
                        str_field(r, "kind").to_owned(),
                        str_field(r, "id").to_owned(),
                    )
                })
                .collect();
            let (mut got_sorted, mut want_sorted) = (got.clone(), want.clone());
            got_sorted.sort();
            want_sorted.sort();
            if got_sorted != want_sorted {
                failures.push(format!("{id}: reconciliations {got:?}, expected {want:?}"));
            }
            check_fixed_point(str_field(case, "expected"), failures);
        }
        "reject" => {
            let want = ErrorKind::from_name(str_field(case, "error"))
                .unwrap_or_else(|| panic!("{id}: unknown error category"));
            let report = validate(&input);
            if !report.has(want) {
                failures.push(format!(
                    "{id}: expected a {want} error, got {:?}",
                    report.errors
                ));
            }
            if report
                .errors
                .iter()
                .all(|e| e.kind == ErrorKind::JsonCanvas)
                && want != ErrorKind::JsonCanvas
            {
                failures.push(format!("{id}: only JSON Canvas violations were reported"));
            }
        }
        "migrate" => {
            let expected = bytes(str_field(case, "expected"));
            match migrate::migrate_bytes(&input) {
                Ok(out) if out.as_bytes() == expected => {}
                Ok(out) => failures.push(format!("{id}: migrated output differs:\n{out}")),
                Err(e) => failures.push(format!("{id}: {e}")),
            }
            check_fixed_point(str_field(case, "expected"), failures);
        }
        other => failures.push(format!("{id}: unknown case kind {other:?}")),
    }
}

#[test]
fn conformance_corpus() {
    let manifest: Value = serde_json::from_slice(&bytes("manifest.json")).unwrap();
    assert_eq!(manifest["format"], osign_core::OSIGN_VERSION);
    let cases = manifest["cases"].as_array().unwrap();
    let mut failures = Vec::new();
    let mut ids = BTreeSet::new();
    for case in cases {
        assert!(ids.insert(str_field(case, "id")), "duplicate case id");
        run(case, &mut failures);
    }
    assert!(
        failures.is_empty(),
        "{} of {} conformance cases failed:\n{}",
        failures.len(),
        cases.len(),
        failures.join("\n")
    );
}

#[test]
fn every_corpus_file_belongs_to_a_case() {
    let manifest: Value = serde_json::from_slice(&bytes("manifest.json")).unwrap();
    let mut used = BTreeSet::new();
    for case in manifest["cases"].as_array().unwrap() {
        for key in ["input", "expected"] {
            if let Some(p) = case[key].as_str() {
                used.insert(p.to_owned());
            }
        }
    }
    for dir in ["valid", "invalid", "migrate"] {
        for entry in std::fs::read_dir(root().join(dir)).unwrap() {
            let name = format!("{dir}/{}", entry.unwrap().file_name().to_string_lossy());
            assert!(used.contains(&name), "{name} is not used by any case");
        }
    }
}
