//! `osign`: validate, format and migrate osign files.

use std::path::{Path, PathBuf};
use std::process::ExitCode;

use osign_core::{FileKind, codec, manifest, migrate, validate};

const USAGE: &str = "\
osign: validate, format and migrate osign files

Usage:
  osign validate <file>...                  check osign 0.2 and strict JSON Canvas 1.0 conformance
  osign fmt [--check] <file>...             rewrite pages and manifests in canonical form
  osign migrate <in.osign.json> [-o <out>] [--force]
                                            convert an osign 0.1 file to a 0.2 page
                                            (default output: <in>.canvas; `-o -` writes to stdout)
  osign --version

Exit status: 0 success, 1 a file failed (invalid, not canonical, unreadable), 2 usage error.
";

enum Failure {
    Usage(String),
    Files,
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let result = match args.first().map(String::as_str) {
        Some("validate") => validate_cmd(&args[1..]),
        Some("fmt") => fmt_cmd(&args[1..]),
        Some("migrate") => migrate_cmd(&args[1..]),
        Some("--version" | "-V") => {
            println!(
                "osign {} (format {})",
                env!("CARGO_PKG_VERSION"),
                osign_core::OSIGN_VERSION
            );
            Ok(())
        }
        Some("help" | "--help" | "-h") => {
            print!("{USAGE}");
            Ok(())
        }
        Some(other) => Err(Failure::Usage(format!("unknown command {other:?}"))),
        None => Err(Failure::Usage("missing command".into())),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(Failure::Files) => ExitCode::from(1),
        Err(Failure::Usage(msg)) => {
            eprintln!("osign: {msg}\n\n{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// Splits `args` into flags (checked against `allowed`) and file paths.
fn files<'a>(
    args: &'a [String],
    allowed: &[&str],
) -> Result<(Vec<&'a str>, Vec<&'a str>), Failure> {
    let mut flags = Vec::new();
    let mut paths = Vec::new();
    for a in args {
        if a.starts_with('-') && a != "-" {
            if !allowed.contains(&a.as_str()) {
                return Err(Failure::Usage(format!("unknown option {a:?}")));
            }
            flags.push(a.as_str());
        } else {
            paths.push(a.as_str());
        }
    }
    if paths.is_empty() {
        return Err(Failure::Usage("no files given".into()));
    }
    Ok((flags, paths))
}

fn read(path: &str) -> Result<Vec<u8>, String> {
    std::fs::read(path).map_err(|e| format!("{path}: {e}"))
}

fn validate_cmd(args: &[String]) -> Result<(), Failure> {
    let (_, paths) = files(args, &[])?;
    let mut failed = false;
    for path in paths {
        let bytes = match read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{e}");
                failed = true;
                continue;
            }
        };
        let report = validate(&bytes);
        for e in &report.errors {
            println!("{path}: error: {e}");
        }
        for r in &report.reconciliations {
            println!("{path}: note: {r}");
        }
        if report.is_valid() {
            let what = match report.kind {
                FileKind::Manifest => "document manifest",
                FileKind::PlainJsonCanvas => "plain JSON Canvas (no osign header)",
                _ => "osign page",
            };
            let canonical = match report.canonical {
                Some(false) => "; not canonical, run `osign fmt`",
                _ => "",
            };
            println!("{path}: ok ({what}{canonical})");
        }
        failed |= !report.is_valid();
    }
    if failed { Err(Failure::Files) } else { Ok(()) }
}

fn canonical_bytes(bytes: &[u8]) -> Result<String, osign_core::Error> {
    match osign_core::json::parse_strict(bytes) {
        Ok(v) if codec::is_manifest(&v) => manifest::canonicalize(bytes),
        _ => codec::canonicalize(bytes),
    }
}

fn fmt_cmd(args: &[String]) -> Result<(), Failure> {
    let (flags, paths) = files(args, &["--check"])?;
    let check = flags.contains(&"--check");
    let mut failed = false;
    for path in paths {
        let bytes = match read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("{e}");
                failed = true;
                continue;
            }
        };
        let out = match canonical_bytes(&bytes) {
            Ok(out) => out,
            Err(e) => {
                eprintln!("{path}: error: {e}");
                failed = true;
                continue;
            }
        };
        if out.as_bytes() == bytes {
            continue;
        }
        if check {
            println!("{path}: not canonical");
            failed = true;
        } else if let Err(e) = std::fs::write(path, out) {
            eprintln!("{path}: {e}");
            failed = true;
        } else {
            println!("{path}: formatted");
        }
    }
    if failed { Err(Failure::Files) } else { Ok(()) }
}

fn default_output(input: &str) -> PathBuf {
    let name = input
        .strip_suffix(".osign.json")
        .or_else(|| input.strip_suffix(".json"))
        .unwrap_or(input);
    PathBuf::from(format!("{name}.canvas"))
}

fn migrate_cmd(args: &[String]) -> Result<(), Failure> {
    let mut input = None;
    let mut output = None;
    let mut force = false;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "-o" => {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| Failure::Usage("-o needs a path".into()))?;
                if output.replace(v.as_str()).is_some() {
                    return Err(Failure::Usage("give one output path".into()));
                }
                i += 2;
                continue;
            }
            "--force" => force = true,
            a if a.starts_with('-') => return Err(Failure::Usage(format!("unknown option {a:?}"))),
            a => {
                if input.replace(a).is_some() {
                    return Err(Failure::Usage("give one input file".into()));
                }
            }
        }
        i += 1;
    }
    let input = input.ok_or_else(|| Failure::Usage("migrate needs an input file".into()))?;
    let bytes = read(input).map_err(|e| {
        eprintln!("{e}");
        Failure::Files
    })?;
    let out = migrate::migrate_bytes(&bytes).map_err(|e| {
        eprintln!("{input}: error: {e}");
        Failure::Files
    })?;
    if output == Some("-") {
        print!("{out}");
        return Ok(());
    }
    let path = output
        .map(PathBuf::from)
        .unwrap_or_else(|| default_output(input));
    if !force && Path::new(&path).exists() {
        eprintln!(
            "{}: already exists; pass --force to overwrite",
            path.display()
        );
        return Err(Failure::Files);
    }
    std::fs::write(&path, out).map_err(|e| {
        eprintln!("{}: {e}", path.display());
        Failure::Files
    })?;
    println!("wrote {}", path.display());
    Ok(())
}
