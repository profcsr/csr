//! The title in the game folder, as its own package manifest
//! (`MicrosoftGame.config`) describes it: the executable to run and the
//! title id that names the engine's data folder (`data\<title id>`).
//! Nothing here names a title: a folder is the game's when its manifest
//! names an executable that is there, and an install found on this PC is
//! offered when that executable is a build the engine knows (by hash).

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The package manifest's file name, beside the title's executable.
pub const MANIFEST: &str = "MicrosoftGame.config";

/// BLAKE3 of the executables the engine knows how to run (the engine's
/// `larp_game::KNOWN_BUILDS`).
pub const KNOWN_BUILDS: &[&str] =
    &["b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93"];

/// What the launcher reads from a manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    /// `Game/TitleId`, upper case (empty when it has none or it is not hex).
    pub title_id: String,
    /// The first `Game/ExecutableList/Executable`'s `Name` (empty if none).
    pub executable: String,
}

impl Manifest {
    pub fn parse(text: &str) -> Self {
        let text = strip_comments(text);
        let title_id = element_text(&text, "TitleId")
            .map(str::trim)
            .filter(|t| !t.is_empty() && t.len() <= 8 && t.chars().all(|c| c.is_ascii_hexdigit()))
            .map(|t| format!("{:0>8}", t.to_ascii_uppercase()))
            .unwrap_or_default();
        let executable = element_text(&text, "ExecutableList")
            .and_then(|list| tag_attribute(list, "Executable", "Name"))
            .unwrap_or_default();
        Self {
            title_id,
            executable,
        }
    }

    /// The manifest in `folder`, if there is one to read.
    pub fn read(folder: &Path) -> Option<Self> {
        std::fs::read_to_string(folder.join(MANIFEST))
            .ok()
            .map(|t| Self::parse(&t))
    }
}

/// Why a folder does not hold the game.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameError {
    /// No readable `MicrosoftGame.config`.
    NoManifest,
    /// The manifest names no executable (or not a plain file name).
    NoExecutable,
    /// The executable the manifest names is not in the folder.
    ExeMissing(String),
}

/// The executable the manifest in `folder` names, if it is there.
pub fn game_exe(folder: &Path) -> Result<PathBuf, GameError> {
    let manifest = Manifest::read(folder).ok_or(GameError::NoManifest)?;
    let name = manifest.executable;
    let plain = !name.is_empty()
        && name != ".."
        && Path::new(&name)
            .file_name()
            .is_some_and(|f| f == name.as_str());
    if !plain {
        return Err(GameError::NoExecutable);
    }
    let exe = folder.join(&name);
    if exe.is_file() {
        Ok(exe)
    } else {
        Err(GameError::ExeMissing(name))
    }
}

/// True when `folder` holds the game: a manifest whose executable is there.
pub fn is_game_folder(folder: &Path) -> bool {
    game_exe(folder).is_ok()
}

/// The title id the manifest in `folder` gives, cached per folder (the
/// window asks every frame).
pub fn title_id(folder: &Path) -> Option<String> {
    static CACHE: Mutex<Option<HashMap<PathBuf, Option<String>>>> = Mutex::new(None);
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let cache = cache.get_or_insert_with(HashMap::new);
    if let Some(id) = cache.get(folder) {
        return id.clone();
    }
    let id = Manifest::read(folder)
        .map(|m| m.title_id)
        .filter(|id| !id.is_empty() && id != "00000000");
    if id.is_some() {
        cache.insert(folder.to_path_buf(), id.clone());
    }
    id
}

/// The folder name under the engine's data folder for the title in
/// `folder`: its manifest's id; without one, the one title folder `data`
/// already holds (8 hex digits, not 00000000); else 00000000, the id the
/// engine keeps data under when it has none.
pub fn data_folder_name(folder: &Path, data: &Path) -> String {
    if let Some(id) = title_id(folder) {
        return id;
    }
    let mut found: Vec<String> = std::fs::read_dir(data)
        .map(|entries| {
            entries
                .flatten()
                .filter(|e| e.path().is_dir())
                .filter_map(|e| e.file_name().to_str().map(str::to_ascii_uppercase))
                .filter(|n| {
                    n.len() == 8 && n.chars().all(|c| c.is_ascii_hexdigit()) && n != "00000000"
                })
                .collect()
        })
        .unwrap_or_default();
    match (found.pop(), found.is_empty()) {
        (Some(one), true) => one,
        _ => "00000000".to_string(),
    }
}

/// BLAKE3 of a file, hex.
pub fn file_hash(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hasher = blake3::Hasher::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
    }
    Ok(hasher.finalize().to_hex().to_string())
}

/// True when the executable is a build the engine knows.
pub fn is_known_build(exe: &Path) -> bool {
    file_hash(exe).is_ok_and(|h| KNOWN_BUILDS.iter().any(|k| k.eq_ignore_ascii_case(&h)))
}

/// Folders worth a look under `roots`: each root's subfolders, theirs, and
/// a `Content` folder in them (where store installs keep the package).
fn candidates(roots: &[PathBuf]) -> Vec<PathBuf> {
    let subdirs = |dir: &Path| -> Vec<PathBuf> {
        std::fs::read_dir(dir)
            .map(|entries| {
                entries
                    .flatten()
                    .map(|e| e.path())
                    .filter(|p| p.is_dir())
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut out = Vec::new();
    for root in roots {
        for one in subdirs(root) {
            out.push(one.join("Content"));
            for two in subdirs(&one) {
                out.push(two);
            }
            out.push(one);
        }
    }
    out
}

/// The game folders found under `roots` (see [`candidates`]) whose manifest
/// names an executable that `known` accepts.
pub fn find_in(roots: &[PathBuf], known: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = Vec::new();
    for dir in candidates(roots) {
        if let Ok(exe) = game_exe(&dir)
            && !found.contains(&dir)
            && known(&exe)
        {
            found.push(dir);
        }
    }
    found
}

/// The usual places on this PC: on every drive, the store's games folder
/// and a `Games` folder, and the folder above the launcher's.
pub fn likely_roots(launcher: &Path) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    for letter in b'C'..=b'Z' {
        let drive = PathBuf::from(format!("{}:\\", letter as char));
        if drive.is_dir() {
            roots.push(drive.join("XboxGames"));
            roots.push(drive.join("Games"));
        }
    }
    if let Some(parent) = launcher.parent() {
        roots.push(parent.to_path_buf());
    }
    roots.retain(|r| r.is_dir());
    roots
}

/// Installs of a known build on this PC (slow: hashes each candidate).
pub fn find_installs(launcher: &Path) -> Vec<PathBuf> {
    find_in(&likely_roots(launcher), is_known_build)
}

/// Only the text of the document outside `<!-- -->` comments.
fn strip_comments(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("<!--") {
        out.push_str(&rest[..at]);
        match rest[at..].find("-->") {
            Some(end) => rest = &rest[at + end + 3..],
            None => return out,
        }
    }
    out.push_str(rest);
    out
}

/// The text between `<name ...>` and `</name>` (the first such element).
fn element_text<'a>(text: &'a str, name: &str) -> Option<&'a str> {
    let mut from = 0;
    while let Some(at) = text[from..].find(&format!("<{name}")) {
        let start = from + at;
        let after = &text[start + 1 + name.len()..];
        let next = after.chars().next()?;
        if next == '>' || next.is_whitespace() {
            let open_end = start + 1 + name.len() + after.find('>')?;
            if text[..open_end].ends_with('/') {
                return Some("");
            }
            let body = &text[open_end + 1..];
            let close = body.find(&format!("</{name}>"))?;
            return Some(&body[..close]);
        }
        from = start + 1;
    }
    None
}

/// The value of `attr` in the first `<tag ...>` of `text`.
fn tag_attribute(text: &str, tag: &str, attr: &str) -> Option<String> {
    let mut from = 0;
    while let Some(at) = text[from..].find(&format!("<{tag}")) {
        let start = from + at + 1 + tag.len();
        if text[start..].starts_with(char::is_whitespace) {
            let end = start + text[start..].find('>')?;
            return attribute(text[start..end].trim_end_matches('/'), attr);
        }
        from = start;
    }
    None
}

/// `name="value"` (or single quotes) in an element's attribute text.
fn attribute(attributes: &str, name: &str) -> Option<String> {
    let mut rest = attributes;
    while let Some(eq) = rest.find('=') {
        let key = rest[..eq].trim();
        let value = rest[eq + 1..].trim_start();
        let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
        let end = value[1..].find(quote)? + 1;
        if key == name {
            let raw = &value[1..end];
            return Some(
                [
                    ("&lt;", "<"),
                    ("&gt;", ">"),
                    ("&quot;", "\""),
                    ("&apos;", "'"),
                    ("&amp;", "&"),
                ]
                .iter()
                .fold(raw.to_string(), |t, (e, c)| t.replace(e, c)),
            );
        }
        rest = &value[end + 1..];
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    /// A made-up package: no real title's id, store id or executable.
    const FAKE: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>
<Game configVersion=\"1\">
  <!-- <TitleId>FFFFFFFF</TitleId> -->
  <TitleId>1a2b3c4d</TitleId>
  <StoreId>9TESTSTORE01</StoreId>
  <Identity Name=\"Example.Title\" Publisher=\"CN=Example\" Version=\"1.0.0.0\" />
  <ExecutableList>
    <Executable Name=\"example_title.exe\" Id=\"Game\" TargetDeviceFamily=\"Scarlett\" />
    <Executable Name=\"second.exe\" Id=\"Other\" />
  </ExecutableList>
</Game>";

    fn game(dir: &Path, exe: Option<&[u8]>) {
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(MANIFEST), FAKE).unwrap();
        if let Some(bytes) = exe {
            std::fs::write(dir.join("example_title.exe"), bytes).unwrap();
        }
    }

    #[test]
    fn the_manifest_gives_the_id_and_the_first_executable() {
        let m = Manifest::parse(FAKE);
        assert_eq!(m.title_id, "1A2B3C4D");
        assert_eq!(m.executable, "example_title.exe");
        assert_eq!(Manifest::parse("<Game/>"), Manifest::default());
        let short =
            Manifest::parse("<Game><TitleId>abc</TitleId><TitleIdExtra>1</TitleIdExtra></Game>");
        assert_eq!(short.title_id, "00000ABC");
        let bad = Manifest::parse("<Game><TitleId>not hex</TitleId></Game>");
        assert_eq!(bad.title_id, "");
    }

    #[test]
    fn a_folder_is_the_game_when_its_executable_is_there() {
        let dir = test_dir("title-folder");
        assert_eq!(game_exe(&dir), Err(GameError::NoManifest));
        game(&dir, None);
        assert_eq!(
            game_exe(&dir),
            Err(GameError::ExeMissing("example_title.exe".into()))
        );
        assert!(!is_game_folder(&dir));
        game(&dir, Some(b"MZ"));
        assert_eq!(game_exe(&dir), Ok(dir.join("example_title.exe")));
        assert!(is_game_folder(&dir));
        std::fs::write(
            dir.join(MANIFEST),
            "<Game><ExecutableList><Executable Name=\"..\\up.exe\"/></ExecutableList></Game>",
        )
        .unwrap();
        assert_eq!(game_exe(&dir), Err(GameError::NoExecutable));
    }

    #[test]
    fn the_data_folder_is_the_manifests_id_else_the_one_there() {
        let root = test_dir("title-data");
        let (with, without, data) = (root.join("with"), root.join("without"), root.join("data"));
        game(&with, Some(b"MZ"));
        std::fs::create_dir_all(&without).unwrap();
        assert_eq!(data_folder_name(&with, &data), "1A2B3C4D");
        assert_eq!(data_folder_name(&without, &data), "00000000");
        std::fs::create_dir_all(data.join("00000000")).unwrap();
        std::fs::create_dir_all(data.join("0badf00d")).unwrap();
        assert_eq!(data_folder_name(&without, &data), "0BADF00D");
        std::fs::create_dir_all(data.join("12345678")).unwrap();
        assert_eq!(data_folder_name(&without, &data), "00000000");
    }

    #[test]
    fn installs_are_found_by_their_executables_hash() {
        let root = test_dir("title-find");
        let store = root.join("XboxGames");
        let games = root.join("Games");
        game(
            &store.join("Some Title").join("Content"),
            Some(b"known build"),
        );
        game(&games.join("Unpacked").join("game"), Some(b"known build"));
        game(&games.join("Other"), Some(b"another build"));
        std::fs::create_dir_all(games.join("Empty")).unwrap();
        let known_hash = file_hash(&games.join("Other").join("example_title.exe")).unwrap();
        assert_eq!(known_hash.len(), 64);
        let known = |exe: &Path| std::fs::read(exe).is_ok_and(|b| b == b"known build");
        let mut found = find_in(&[store.clone(), games.clone()], known);
        found.sort();
        assert_eq!(
            found,
            vec![
                games.join("Unpacked").join("game"),
                store.join("Some Title").join("Content"),
            ]
        );
        assert!(!is_known_build(
            &games.join("Other").join("example_title.exe")
        ));
    }
}
