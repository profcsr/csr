//! "Verify files": SHA-256 of the engine and the DLLs beside it, checked
//! against `third_party.json` (shipped beside `csr.exe`).
//!
//! Manifest schema:
//! ```json
//! { "schema": 1,
//!   "files": [ { "name": "amd_fidelityfx_loader_dx12.dll", "version": "…",
//!                "url": "https://…", "sha256": "<64 hex digits or empty>" } ] }
//! ```
//! An empty `sha256` means "known file, hash not pinned yet". This module
//! only reads local files: it never downloads anything.

use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use serde::Deserialize;
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Manifest {
    #[serde(default)]
    pub schema: u32,
    #[serde(default)]
    pub files: Vec<ManifestEntry>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ManifestEntry {
    pub name: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub sha256: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }

    /// Reads the manifest; a missing file is an empty manifest.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text).map_err(|e| e.to_string()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e.to_string()),
        }
    }

    fn find(&self, name: &str) -> Option<&ManifestEntry> {
        self.files
            .iter()
            .find(|e| e.name.eq_ignore_ascii_case(name))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// The hash matches the manifest.
    Match,
    /// The hash differs from the manifest.
    Mismatch,
    /// Listed, but without a pinned hash.
    NotPinned,
    /// Not in the manifest.
    Unlisted,
    /// Listed but the file is not there.
    Missing,
    /// The file could not be read.
    Unreadable(String),
    /// Made on this PC from the player's own game files (the native PC
    /// program): no hash can be pinned for it, its own is shown.
    MadeHere,
}

#[derive(Clone, Debug)]
pub struct Row {
    pub name: String,
    pub sha256: Option<String>,
    pub status: Status,
    pub version: String,
    pub url: String,
}

/// SHA-256 of a file as lowercase hex.
pub fn sha256_file(path: &Path) -> io::Result<String> {
    let mut f = File::open(path)?;
    let mut h = Sha256::new();
    let mut buf = vec![0u8; 1 << 16];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Ok(h.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

/// The program's files: the PC program (made on this PC, so only its
/// hash is shown), every `*.dll` beside it, and the shipped tools beside it
/// (`extra`, each that is there).
pub fn verify_native(program: &Path, extra: &[PathBuf], manifest: &Manifest) -> Vec<Row> {
    let extra: Vec<PathBuf> = extra.iter().filter(|p| p.is_file()).cloned().collect();
    verify_with(program, true, &extra, manifest)
}

fn verify_with(
    engine_exe: &Path,
    made_here: bool,
    extra: &[PathBuf],
    manifest: &Manifest,
) -> Vec<Row> {
    let mut files: Vec<PathBuf> = vec![engine_exe.to_path_buf()];
    files.extend(extra.iter().cloned());
    if let Some(dir) = engine_exe.parent()
        && let Ok(rd) = std::fs::read_dir(dir)
    {
        let mut dlls: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("dll")))
            .collect();
        dlls.sort();
        files.extend(dlls);
    }
    let mut rows: Vec<Row> = files
        .iter()
        .enumerate()
        .map(|(i, path)| {
            let made_here = made_here && i == 0;
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            let entry = manifest.find(&name);
            let (sha256, status) = if !path.is_file() {
                (None, Status::Missing)
            } else {
                match sha256_file(path) {
                    Err(e) => (None, Status::Unreadable(e.to_string())),
                    Ok(hash) if made_here => (Some(hash), Status::MadeHere),
                    Ok(hash) => {
                        let status = match entry {
                            None => Status::Unlisted,
                            Some(e) if e.sha256.trim().is_empty() => Status::NotPinned,
                            Some(e) if e.sha256.trim().eq_ignore_ascii_case(&hash) => Status::Match,
                            Some(_) => Status::Mismatch,
                        };
                        (Some(hash), status)
                    }
                }
            };
            Row {
                version: entry.map(|e| e.version.clone()).unwrap_or_default(),
                url: entry.map(|e| e.url.clone()).unwrap_or_default(),
                name,
                sha256,
                status,
            }
        })
        .collect();
    // Listed files that are not present at all.
    for e in &manifest.files {
        if !rows.iter().any(|r| r.name.eq_ignore_ascii_case(&e.name)) {
            rows.push(Row {
                name: e.name.clone(),
                sha256: None,
                status: Status::Missing,
                version: e.version.clone(),
                url: e.url.clone(),
            });
        }
    }
    rows
}

/// True for an `https://` link, the only kind the UI opens.
pub fn is_safe_url(url: &str) -> bool {
    url.starts_with("https://") && !url.contains(char::is_whitespace)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn verifies_against_manifest() {
        let dir = test_dir("verify");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("csr.exe"), b"abc").unwrap();
        std::fs::write(bin.join("good.dll"), b"abc").unwrap();
        std::fs::write(bin.join("bad.dll"), b"abd").unwrap();
        std::fs::write(bin.join("loose.dll"), b"x").unwrap();
        std::fs::write(bin.join("open.dll"), b"x").unwrap();
        // SHA-256("abc").
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert_eq!(sha256_file(&bin.join("good.dll")).unwrap(), abc);
        let manifest = Manifest::parse(&format!(
            r#"{{ "schema": 1, "files": [
                {{ "name": "csr.exe", "version": "1", "url": "https://example.org/csr", "sha256": "{abc}" }},
                {{ "name": "GOOD.dll", "sha256": "{}" }},
                {{ "name": "bad.dll", "sha256": "{abc}" }},
                {{ "name": "open.dll", "sha256": "" }},
                {{ "name": "gone.dll", "sha256": "{abc}" }}
            ] }}"#,
            abc.to_uppercase()
        ))
        .unwrap();
        let rows = verify_native(&bin.join("csr.exe"), &[], &manifest);
        let status = |n: &str| rows.iter().find(|r| r.name == n).map(|r| r.status.clone());
        assert_eq!(status("csr.exe"), Some(Status::MadeHere));
        assert_eq!(status("good.dll"), Some(Status::Match));
        assert_eq!(status("bad.dll"), Some(Status::Mismatch));
        assert_eq!(status("loose.dll"), Some(Status::Unlisted));
        assert_eq!(status("open.dll"), Some(Status::NotPinned));
        assert_eq!(status("gone.dll"), Some(Status::Missing));
        assert_eq!(rows[0].url, "https://example.org/csr");
    }

    #[test]
    fn the_native_program_is_made_here_and_its_tools_are_checked() {
        let dir = test_dir("verify-native");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::write(bin.join("csr.exe"), b"mine").unwrap();
        std::fs::write(bin.join("csr_native.dll"), b"abc").unwrap();
        std::fs::write(bin.join("csr-starter.exe"), b"abc").unwrap();
        let abc = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let manifest = Manifest::parse(&format!(
            r#"{{ "schema": 1, "files": [
                {{ "name": "csr.exe", "sha256": "{abc}" }},
                {{ "name": "csr_native.dll", "sha256": "{abc}" }},
                {{ "name": "csr-starter.exe", "sha256": "{abc}" }}
            ] }}"#
        ))
        .unwrap();
        let extra = [bin.join("csr-starter.exe"), bin.join("csr-native.exe")];
        let rows = verify_native(&bin.join("csr.exe"), &extra, &manifest);
        let status = |n: &str| rows.iter().find(|r| r.name == n).map(|r| r.status.clone());
        assert_eq!(status("csr.exe"), Some(Status::MadeHere));
        assert!(rows[0].sha256.is_some());
        assert_eq!(status("csr_native.dll"), Some(Status::Match));
        assert_eq!(status("csr-starter.exe"), Some(Status::Match));
        assert_eq!(
            status("csr-native.exe"),
            None,
            "a tool that is not there is not listed"
        );
    }

    #[test]
    fn shipped_manifest_parses() {
        let text = include_str!("../../third_party.json");
        let m = Manifest::parse(text).unwrap();
        assert_eq!(m.schema, 1);
        assert!(!m.files.is_empty());
        assert!(m.files.iter().all(|f| is_safe_url(&f.url)));
    }

    #[test]
    fn missing_manifest_is_empty_and_urls_are_checked() {
        let dir = test_dir("verify-missing");
        assert_eq!(
            Manifest::load(&dir.join("none.json")).unwrap(),
            Manifest::default()
        );
        assert!(is_safe_url("https://github.com/x"));
        assert!(!is_safe_url("file:///c:/x"));
        assert!(!is_safe_url("https://x y"));
    }
}
