//! The header `version` field and compatibility rules.
//!
//! `version` is a [Semantic Versioning 2.0.0](https://semver.org) string.
//! The *compatibility level* of a version is `MAJOR.MINOR` while `MAJOR` is 0,
//! and `MAJOR` from 1.0.0 on. A reader accepts exactly the levels it
//! implements: this crate implements level `0.2`, so it accepts `0.2.0`,
//! `0.2.7`, `0.2.0-draft` and `0.2.1+build.5`, and rejects `0.1.0`, `0.3.0`
//! and `1.0.0`.

use serde_json::Value;

use crate::error::{Error, ErrorKind, fail};

/// A parsed semantic version. Pre-release and build metadata are kept as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
    pub pre: Option<String>,
    pub build: Option<String>,
}

/// The compatibility levels this crate reads: `(major, minor)` pairs.
pub const SUPPORTED_LEVELS: &[(u64, u64)] = &[(0, 2)];

fn numeric(s: &str) -> Option<u64> {
    let ok =
        !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) && (s == "0" || !s.starts_with('0'));
    if ok { s.parse().ok() } else { None }
}

fn identifiers(s: &str, pre: bool) -> bool {
    s.split('.').all(|id| {
        !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            // Numeric pre-release identifiers must not have leading zeros.
            && !(pre && id.len() > 1 && id.starts_with('0') && id.bytes().all(|b| b.is_ascii_digit()))
    })
}

impl Version {
    /// Parses `MAJOR.MINOR.PATCH[-PRERELEASE][+BUILD]` per SemVer 2.0.0.
    pub fn parse(s: &str) -> Option<Version> {
        let (rest, build) = match s.split_once('+') {
            Some((r, b)) => (r, Some(b)),
            None => (s, None),
        };
        let (core, pre) = match rest.split_once('-') {
            Some((c, p)) => (c, Some(p)),
            None => (rest, None),
        };
        let mut parts = core.split('.');
        let major = numeric(parts.next()?)?;
        let minor = numeric(parts.next()?)?;
        let patch = numeric(parts.next()?)?;
        if parts.next().is_some()
            || pre.is_some_and(|p| !identifiers(p, true))
            || build.is_some_and(|b| !identifiers(b, false))
        {
            return None;
        }
        Some(Version {
            major,
            minor,
            patch,
            pre: pre.map(str::to_owned),
            build: build.map(str::to_owned),
        })
    }

    /// `(major, minor)` while major is 0, `(major, 0)` afterwards.
    pub fn level(&self) -> (u64, u64) {
        if self.major == 0 {
            (0, self.minor)
        } else {
            (self.major, 0)
        }
    }

    pub fn is_supported(&self) -> bool {
        SUPPORTED_LEVELS.contains(&self.level())
    }
}

/// Checks the `version` member of a header object at `path`.
pub fn check(version: Option<&Value>, path: &str) -> Result<Version, Error> {
    let path = format!("{path}.version");
    let Some(v) = version else {
        return fail(ErrorKind::Version, path, "required");
    };
    let Some(s) = v.as_str() else {
        return fail(ErrorKind::Version, path, "must be a string");
    };
    let Some(parsed) = Version::parse(s) else {
        return fail(
            ErrorKind::Version,
            path,
            format!("{s:?} is not a semantic version"),
        );
    };
    if !parsed.is_supported() {
        return fail(
            ErrorKind::Version,
            path,
            format!("osign {s} is not supported by this reader (it reads osign 0.2.x)"),
        );
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        for ok in [
            "0.2.0",
            "0.2.13",
            "0.2.0-draft",
            "0.2.0-rc.1+b.7",
            "0.2.1+x",
        ] {
            assert!(Version::parse(ok).unwrap().is_supported(), "{ok}");
        }
        for unsupported in ["0.1.0", "0.3.0", "1.0.0", "1.2.0", "2.0.0"] {
            assert!(
                !Version::parse(unsupported).unwrap().is_supported(),
                "{unsupported}"
            );
        }
        for bad in [
            "0.2", "v0.2.0", "0.02.0", "0.2.0-", "0.2.0-01", "0.2.0.1", "",
        ] {
            assert!(Version::parse(bad).is_none(), "{bad}");
        }
    }
}
