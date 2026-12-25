//! What the starter knows of the title, read at run time from the title's own `MicrosoftGame.config` in its folder:
//! the executable's file name and the title id. Nothing of the kind is written in this source (csr is game-agnostic:
//! the csr game gate), and the starter works for whatever build the native program was made for, which checks the
//! executable's BLAKE3 itself (`csr-native pc-program`).
use std::path::{Path, PathBuf};

/// The title's manifest, in its folder.
pub const MANIFEST: &str = "MicrosoftGame.config";

#[derive(Debug)]
pub struct Title {
    /// The executable, in the title's folder.
    pub exe: PathBuf,
    /// The title id from the manifest (0 when it has none).
    pub id: u32,
}

/// The first `attribute="..."` inside the first `<element ...>` of `text`.
fn attribute<'a>(text: &'a str, element: &str, attribute: &str) -> Option<&'a str> {
    // (`<Executable ` and not `<ExecutableList>`.)
    let open = format!("<{element}");
    let at = text.match_indices(&open).map(|(at, _)| at).find(|&at| {
        text[at + open.len()..].starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>')
    })?;
    let rest = &text[at..];
    let tag = &rest[..rest.find('>')?];
    let key = format!("{attribute}=\"");
    let from = tag.find(&key)? + key.len();
    let len = tag[from..].find('"')?;
    Some(&tag[from..from + len])
}

/// The text of the first `<element>...</element>`.
fn element<'a>(text: &'a str, element: &str) -> Option<&'a str> {
    let open = format!("<{element}>");
    let from = text.find(&open)? + open.len();
    let len = text[from..].find(&format!("</{element}>"))?;
    Some(text[from..from + len].trim())
}

/// The title id, as hex in the manifest (with or without `0x`).
fn id(text: &str) -> u32 {
    element(text, "TitleId")
        .and_then(|t| {
            u32::from_str_radix(t.trim_start_matches("0x").trim_start_matches("0X"), 16).ok()
        })
        .unwrap_or(0)
}

/// Reads the manifest of the title in `folder`. `exe` may also be the executable itself.
pub fn find(path: &Path) -> Result<Title, String> {
    if path.is_file() {
        let folder = path.parent().ok_or("the executable has no folder")?;
        let text = std::fs::read_to_string(folder.join(MANIFEST)).unwrap_or_default();
        return Ok(Title {
            exe: path.to_owned(),
            id: id(&text),
        });
    }
    let file = path.join(MANIFEST);
    let text = std::fs::read_to_string(&file).map_err(|e| {
        format!(
            "{}: {e} (the title's folder has its manifest)",
            file.display()
        )
    })?;
    let name = attribute(&text, "Executable", "Name")
        .ok_or_else(|| format!("{}: no executable is named", file.display()))?;
    // (A name is a file name, never a path out of the folder.)
    if name.contains(['/', '\\', ':']) || name.starts_with('.') {
        return Err(format!(
            "{}: the executable's name is not a plain file name",
            file.display()
        ));
    }
    let exe = path.join(name);
    if !exe.is_file() {
        return Err(format!(
            "{}: the executable the manifest names is not there",
            path.display()
        ));
    }
    Ok(Title { exe, id: id(&text) })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"<?xml version="1.0"?><Game configVersion="1"><TitleId>1A2B3C4D</TitleId>
        <ExecutableList><Executable Name="example_title.exe" IsDevOnly="false" /></ExecutableList></Game>"#;

    #[test]
    fn reads_the_executable_and_the_id() {
        assert_eq!(
            attribute(SAMPLE, "Executable", "Name"),
            Some("example_title.exe")
        );
        assert_eq!(id(SAMPLE), 0x1A2B_3C4D);
        assert_eq!(id("<Game/>"), 0);
    }

    #[test]
    fn finds_it_in_a_folder_and_refuses_paths() {
        let d = std::env::temp_dir().join(format!("csr-starter-title-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(find(&d).is_err());
        std::fs::write(d.join(MANIFEST), SAMPLE).unwrap();
        assert!(find(&d).unwrap_err().contains("not there"));
        std::fs::write(d.join("example_title.exe"), b"MZ").unwrap();
        let t = find(&d).unwrap();
        assert_eq!(
            (t.exe.file_name().unwrap().to_str().unwrap(), t.id),
            ("example_title.exe", 0x1A2B_3C4D)
        );
        std::fs::write(
            d.join(MANIFEST),
            SAMPLE.replace("example_title.exe", "..\\x.exe"),
        )
        .unwrap();
        assert!(find(&d).unwrap_err().contains("plain file name"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
