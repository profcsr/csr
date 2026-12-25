//! The digest of our translator: every file of `csr-translator`'s sources, by name and bytes, rules by hash included, so that any change of it
//! makes another pack key (`csr_pack::key`).
use std::path::{Path, PathBuf};

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(read) = std::fs::read_dir(dir) else { return };
    for e in read.flatten() {
        let path = e.path();
        if path.is_dir() {
            files(&path, out);
        } else if path.extension().is_some_and(|x| x == "rs") {
            out.push(path);
        }
    }
}

fn main() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("../csr-translator/src");
    println!("cargo:rerun-if-changed={}", src.display());
    let mut all = Vec::new();
    files(&src, &mut all);
    all.sort();
    let mut digest = blake3::Hasher::new();
    for path in &all {
        let name = path.strip_prefix(&src).expect("inside").to_string_lossy().replace('\\', "/");
        let bytes = std::fs::read(path).expect("a source").into_iter().filter(|&b| b != b'\r').collect::<Vec<u8>>();
        digest.update(&(name.len() as u64).to_le_bytes()).update(name.as_bytes());
        digest.update(&(bytes.len() as u64).to_le_bytes()).update(&bytes);
    }
    println!("cargo:rustc-env=CSR_TRANSLATOR_DIGEST={}", digest.finalize().to_hex());
    println!("cargo:rustc-env=CSR_TRANSLATOR_FILES={}", all.len());
}
