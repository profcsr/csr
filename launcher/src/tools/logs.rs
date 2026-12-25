//! "Collect logs": a zip of `logs\*.log`, the launcher's own logs
//! (`launcher*.log`, see `launchlog`) and `csr.ini` with personal
//! details masked in the copies. Nothing is uploaded; the originals are
//! never changed.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fsutil::{self, Stamp};
use crate::paths::Layout;

/// Replaces personal strings (user name, profile path, PC name, chosen
/// folders) with placeholders, ignoring case.
#[derive(Clone, Debug, Default)]
pub struct Scrubber {
    /// `(text to hide, placeholder)`, longest first.
    secrets: Vec<(String, String)>,
}

impl Scrubber {
    /// From this PC's environment and the launcher's folders.
    pub fn from_env(extra: &[(PathBuf, &str)]) -> Self {
        let var = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
        let mut s = Self::default();
        for (path, label) in extra {
            s.add(&path.display().to_string(), label);
        }
        if let Some(p) = var("USERPROFILE") {
            s.add(&p, "<profile>");
        }
        for k in ["LOCALAPPDATA", "APPDATA", "TEMP", "TMP", "OneDrive"] {
            if let Some(p) = var(k) {
                s.add(&p, &format!("<{}>", k.to_ascii_lowercase()));
            }
        }
        if let Some(u) = var("USERNAME") {
            s.add(&u, "<user>");
        }
        if let Some(c) = var("COMPUTERNAME") {
            s.add(&c, "<pc>");
        }
        if let Some(d) = var("USERDOMAIN") {
            s.add(&d, "<domain>");
        }
        s
    }

    /// Adds a secret; paths are added in both slash styles. Very short
    /// values are skipped so common words are not mangled.
    pub fn add(&mut self, secret: &str, placeholder: &str) {
        let secret = secret.trim().trim_end_matches(['\\', '/']);
        if secret.chars().count() < 3 {
            return;
        }
        for form in [secret.to_string(), secret.replace('\\', "/")] {
            if !self
                .secrets
                .iter()
                .any(|(s, _)| s.eq_ignore_ascii_case(&form))
            {
                self.secrets.push((form, placeholder.to_string()));
            }
        }
        self.secrets
            .sort_by_key(|(s, _)| std::cmp::Reverse(s.len()));
    }

    /// The text with every secret and any `\Users\<name>` replaced.
    pub fn scrub(&self, text: &str) -> String {
        let mut out = text.to_string();
        for (secret, placeholder) in &self.secrets {
            out = replace_ignore_case(&out, secret, placeholder);
        }
        mask_user_folders(&out)
    }
}

/// Case-insensitive (ASCII) replace.
fn replace_ignore_case(text: &str, needle: &str, with: &str) -> String {
    if needle.is_empty() {
        return text.to_string();
    }
    let hay = text.to_ascii_lowercase();
    let low = needle.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(i) = hay[from..].find(&low) {
        let start = from + i;
        out.push_str(&text[last..start]);
        out.push_str(with);
        last = start + needle.len();
        from = last;
    }
    out.push_str(&text[last..]);
    out
}

/// `X:\Users\someone\...` becomes `X:\Users\<user>\...` (either slash).
fn mask_user_folders(text: &str) -> String {
    let lower = text.to_ascii_lowercase();
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    let mut from = 0;
    while let Some(i) = find_users(&lower[from..]) {
        let name_start = from + i;
        let name_end = text[name_start..]
            .find(['\\', '/', '"', '\'', ' ', '\n', '\r', ';', ',', ')'])
            .map(|j| name_start + j)
            .unwrap_or(text.len());
        out.push_str(&text[last..name_start]);
        let name = &text[name_start..name_end];
        if name.is_empty()
            || name.starts_with('<')
            || name.eq_ignore_ascii_case("public")
            || name.eq_ignore_ascii_case("default")
        {
            out.push_str(name);
        } else {
            out.push_str("<user>");
        }
        last = name_end;
        from = name_end.max(name_start + 1);
    }
    out.push_str(&text[last..]);
    out
}

/// Index just after the next `\users\` or `/users/`.
fn find_users(lower: &str) -> Option<usize> {
    let a = lower.find("\\users\\").map(|i| i + 7);
    let b = lower.find("/users/").map(|i| i + 7);
    match (a, b) {
        (Some(x), Some(y)) => Some(x.min(y)),
        (x, y) => x.or(y),
    }
}

/// Zips `logs\*.log` and `csr.ini`, scrubbed, into
/// `logs\csr-logs-<time>.zip`. Returns the zip's path.
pub fn collect(layout: &Layout, scrubber: &Scrubber) -> io::Result<PathBuf> {
    collect_with(layout, scrubber, &super::launchlog::files())
}

/// [`collect`] with the launcher's log files given (`launcher/<name>`).
pub fn collect_with(
    layout: &Layout,
    scrubber: &Scrubber,
    launcher: &[PathBuf],
) -> io::Result<PathBuf> {
    let mut entries: Vec<(String, Vec<u8>)> = Vec::new();
    if let Ok(rd) = fs::read_dir(layout.logs()) {
        let mut logs: Vec<PathBuf> = rd
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_file() && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("log")))
            .collect();
        logs.sort();
        for p in logs {
            let text = String::from_utf8_lossy(&fs::read(&p)?).into_owned();
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default();
            entries.push((format!("logs/{name}"), scrubber.scrub(&text).into_bytes()));
        }
    }
    for p in launcher {
        // Already taken when the launcher's logs are its own folder's.
        if p.parent() == Some(layout.logs().as_path()) {
            continue;
        }
        let (Ok(bytes), Some(name)) = (fs::read(p), p.file_name()) else {
            continue;
        };
        let text = String::from_utf8_lossy(&bytes);
        let name = format!("launcher/{}", name.to_string_lossy());
        entries.push((name, scrubber.scrub(&text).into_bytes()));
    }
    if let Ok(text) = fs::read_to_string(layout.config_file()) {
        entries.push(("csr.ini".to_string(), scrubber.scrub(&text).into_bytes()));
    }
    if entries.is_empty() {
        return Err(io::Error::new(io::ErrorKind::NotFound, "no logs yet"));
    }
    let dest = layout
        .logs()
        .join(format!("csr-logs-{}.zip", Stamp::now().file_stamp()));
    fsutil::zip_bytes(&entries, &dest)?;
    Ok(dest)
}

/// The scrubber for this launcher: the PC's details plus its folders.
pub fn scrubber_for(layout: &Layout, game_dir: &str) -> Scrubber {
    let mut extra = vec![(layout.root().to_path_buf(), "<csr>")];
    if !game_dir.trim().is_empty() {
        extra.push((Path::new(game_dir.trim()).to_path_buf(), "<game>"));
    }
    Scrubber::from_env(&extra)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    fn sample() -> Scrubber {
        let mut s = Scrubber::default();
        s.add("Q:\\Users\\Jane.Doe", "<profile>");
        s.add("Jane.Doe", "<user>");
        s.add("JANES-RIG", "<pc>");
        s.add("Q:\\Stuff\\My Game", "<game>");
        s
    }

    #[test]
    fn scrubs_names_paths_and_pc() {
        let s = sample();
        let text = "cache at q:\\users\\jane.doe\\AppData\\Local\\larp; host JANES-RIG; user jane.doe\n\
                    game Q:/Stuff/My Game/example_title.exe\n\
                    other C:\\Users\\SomeoneElse\\x and /users/bob/y and C:\\Users\\Public\\z";
        let out = s.scrub(text);
        assert!(!out.to_ascii_lowercase().contains("jane"), "{out}");
        assert!(!out.contains("JANES-RIG"));
        assert!(
            !out.contains("SomeoneElse") && !out.contains("bob"),
            "{out}"
        );
        assert!(out.contains("<profile>\\AppData\\Local\\larp"), "{out}");
        assert!(out.contains("<game>/example_title.exe"), "{out}");
        assert!(out.contains("C:\\Users\\Public\\z"));
        assert!(out.contains("host <pc>"));
    }

    #[test]
    fn short_secrets_are_ignored() {
        let mut s = Scrubber::default();
        s.add("ab", "<x>");
        assert_eq!(s.scrub("abc ab"), "abc ab");
    }

    #[test]
    fn collect_zips_scrubbed_copies() {
        let dir = test_dir("collect-logs");
        let layout = Layout::at(&dir);
        fs::create_dir_all(layout.logs()).unwrap();
        fs::write(
            layout.logs().join("play.log"),
            "path Q:\\Users\\Jane.Doe\\x on JANES-RIG",
        )
        .unwrap();
        fs::write(layout.logs().join("notes.txt"), "not taken").unwrap();
        fs::write(layout.config_file(), "game_dir = Q:\\Stuff\\My Game\n").unwrap();
        let launcher = dir.join("launcher.log");
        fs::write(
            &launcher,
            "INFO csr::run: started Q:\\Stuff\\My Game\\x.exe\n",
        )
        .unwrap();
        let zip = collect_with(&layout, &sample(), &[launcher]).unwrap();
        let entries = fsutil::read_zip(&zip).unwrap();
        let names: Vec<&str> = entries.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["logs/play.log", "launcher/launcher.log", "csr.ini"]);
        let all: String = entries
            .iter()
            .map(|e| String::from_utf8_lossy(&e.bytes).into_owned())
            .collect();
        assert!(
            !all.contains("Jane") && !all.contains("JANES-RIG") && !all.contains("My Game"),
            "{all}"
        );
        // The original is untouched.
        assert!(
            fs::read_to_string(layout.logs().join("play.log"))
                .unwrap()
                .contains("Jane.Doe")
        );
    }
}
