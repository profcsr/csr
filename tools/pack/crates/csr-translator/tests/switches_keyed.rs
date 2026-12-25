//! Every switch the translator's code reads (`std::env::var("LARP_...")`) is in
//! `csr_translator::SWITCHES` exactly once, which `csr-pack` puts in the pack's key, so that a pack
//! made without it is remade with it; but those read only by what no translation runs (the DXIL
//! validator's path, the test host and its debug layer, the rectangle stage made apart).

use std::path::Path;

/// Read, and not a translation's: the validator's path (`emit/validator.rs`, `emit/rayquery.rs`'s
/// test), the test host (`emit/host.rs`), the rectangle list stage (`emit/rect.rs`).
const NOT_A_TRANSLATION: &[&str] = &["LARP_DXIL", "LARP_D3D12_DEBUG", "LARP_WARP", "LARP_RECT_VS_MODES"];

fn read_in(dir: &Path, out: &mut Vec<(String, String)>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            read_in(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("buffer_tests.rs") {
            let text = std::fs::read_to_string(&path).unwrap();
            for (at, _) in text.match_indices("env::var") {
                let rest = &text[at..];
                let Some(open) = rest.find("(\"LARP_").filter(|&o| o < 12) else { continue };
                let name: String = rest[open + 2..].chars().take_while(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || *c == '_').collect();
                out.push((name, path.display().to_string()));
            }
        }
    }
}

#[test]
fn every_switch_the_translation_reads_is_keyed_once() {
    let mut read = Vec::new();
    read_in(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut read);
    assert!(read.len() > 20, "found the reads");
    let keyed = csr_translator::SWITCHES;
    let mut missing: Vec<String> = read
        .iter()
        .filter(|(name, _)| !keyed.contains(&name.as_str()) && !NOT_A_TRANSLATION.contains(&name.as_str()))
        .map(|(name, file)| format!("{name} ({file})"))
        .collect();
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "not in csr_translator::SWITCHES: {missing:?}");
    for name in keyed {
        assert_eq!(keyed.iter().filter(|k| *k == name).count(), 1, "{name} twice");
    }
}
