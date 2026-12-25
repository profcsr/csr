//! The switch registry (csr; larp's `larp-core` registry test, for the native workspace): every `HUSTLER_*`, `LARP_*` and `CSR_*` name the code
//! names in a string is a row of `docs/SWITCHES.md`, and every row is a name the code names. A port that adds a switch adds its row. The
//! engine's switches (and the build's own variables) go by `HUSTLER_*`.
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("..")
}

fn sources(at: &Path, found: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else { return };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n != "target") {
                sources(&path, found);
            }
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("merged-system/tests/switch_registry.rs") {
            found.push(path);
        }
    }
}

/// Every `"HUSTLER_..."` / `"LARP_..."` / `"CSR_..."` string in `text`.
fn names_in(text: &str) -> Vec<String> {
    let mut names = Vec::new();
    for prefix in ["\"HUSTLER_", "\"LARP_", "\"CSR_"] {
        let mut from = 0;
        while let Some(at) = text[from..].find(prefix) {
            let start = from + at + 1;
            let len = text[start..].find(|c: char| !(c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')).unwrap_or(0);
            if text[start + len..].starts_with('"') && len > prefix.len() - 1 {
                names.push(text[start..start + len].to_owned());
            }
            from = start + len.max(1);
        }
    }
    names
}

fn in_code() -> BTreeMap<String, PathBuf> {
    let mut files = Vec::new();
    for dir in ["crates", "apps"] {
        sources(&root().join(dir), &mut files);
    }
    files.sort();
    let mut names = BTreeMap::new();
    for file in files {
        let text = std::fs::read_to_string(&file).unwrap_or_default();
        for name in names_in(&text) {
            names.entry(name).or_insert_with(|| file.clone());
        }
    }
    names
}

fn documented() -> BTreeSet<String> {
    let doc = std::fs::read_to_string(root().join("docs").join("SWITCHES.md")).expect("docs/SWITCHES.md");
    doc.lines().filter_map(|l| l.strip_prefix("| `")).filter_map(|l| l.split('`').next()).map(str::to_owned).collect()
}

#[test]
fn every_switch_the_code_reads_is_documented_and_every_documented_one_is_read() {
    let code = in_code();
    let doc = documented();
    let missing: Vec<String> = code
        .iter()
        .filter(|(name, _)| !doc.contains(*name))
        .map(|(name, file)| {
            let file = file.strip_prefix(root()).unwrap_or(file).to_string_lossy().replace('\\', "/");
            format!("| `{name}` | ? | ? | `{file}` |")
        })
        .collect();
    let stale: Vec<&String> = doc.iter().filter(|name| !code.contains_key(*name)).collect();
    assert!(missing.is_empty() && stale.is_empty(), "docs/SWITCHES.md: add these rows\n{}\nand remove these: {stale:?}", missing.join("\n"));
}

#[test]
fn names_are_found_only_whole_and_quoted() {
    assert_eq!(names_in(r#"var("LARP_CORES") "HUSTLER_X_1" "LARP_" `LARP_NO` "HUSTLER_lower" "CSR_OVERLAY" "OTHER_Y""#), ["HUSTLER_X_1", "LARP_CORES", "CSR_OVERLAY"]);
}
