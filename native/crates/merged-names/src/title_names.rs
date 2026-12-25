//! csr: what the program knows of the title by name, read at run time from the title's own manifest (`MicrosoftGame.config`) in its
//! folder: its executable's file name, its title id (the name of the player's data folder and of its saves' service id) and the name it
//! shows. None of these is written in csr's source (csr is game-agnostic: the csr game gate). Which build the program is for is still
//! proven by the executable's BLAKE3 (`title::BUILD`): a manifest naming another executable fails there, never here.
//!
//! `init` once, as soon as the game's folder is known (`start.rs`, `Folders::find`); everything after asks [`get`] or the helpers.
use std::path::Path;
use std::sync::OnceLock;

/// The title's manifest, in its folder (Windows finds it in any letter case).
pub const MANIFEST: &str = "MicrosoftGame.config";
/// What a text says where the title's own name is not known (yet).
pub const UNNAMED: &str = "the game";

/// The title's names, as its manifest gives them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Names {
    /// The executable's file name (a plain file name, in the title's folder).
    pub exe: String,
    /// The title id.
    pub id: u32,
    /// The name it shows (the manifest's default display name; [`UNNAMED`] where it has none).
    pub display: String,
}

static NAMES: OnceLock<Names> = OnceLock::new();

/// The first `attribute="..."` inside the first `<element ...>` of `text` (`<Executable ` and not `<ExecutableList>`).
fn attribute<'a>(text: &'a str, element: &str, attribute: &str) -> Option<&'a str> {
    let open = format!("<{element}");
    let at = text
        .match_indices(&open)
        .map(|(at, _)| at)
        .find(|&at| text[at + open.len()..].starts_with(|c: char| c.is_whitespace() || c == '/' || c == '>'))?;
    let rest = &text[at..];
    let tag = &rest[..rest.find('>')?];
    let key = format!(" {attribute}=\"");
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

/// The names in a manifest's text; what is missing or wrong, said without naming the title.
pub fn parse(text: &str) -> Result<Names, String> {
    let exe = attribute(text, "Executable", "Name").ok_or("no executable is named")?;
    // (A name is a file name, never a path out of the folder.)
    if exe.is_empty() || exe.contains(['/', '\\', ':']) || exe.starts_with('.') {
        return Err("the executable's name is not a plain file name".into());
    }
    let id = element(text, "TitleId").ok_or("there is no title id")?;
    let id = u32::from_str_radix(id.trim_start_matches("0x").trim_start_matches("0X"), 16).map_err(|_| "the title id is not hex")?;
    let display = attribute(text, "ShellVisuals", "DefaultDisplayName").filter(|name| !name.trim().is_empty()).unwrap_or(UNNAMED);
    Ok(Names { exe: exe.to_owned(), id, display: display.trim().to_owned() })
}

/// Once, from the game's folder: reads its manifest. A second call gives what the first one read.
pub fn init(game_folder: &Path) -> Result<&'static Names, String> {
    if let Some(names) = NAMES.get() {
        return Ok(names);
    }
    let file = game_folder.join(MANIFEST);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("{}: {e} (the game's folder has its manifest)", file.display()))?;
    let names = parse(&text).map_err(|why| format!("{}: {why}", file.display()))?;
    Ok(set(names))
}

/// Sets the names where nothing has yet (tests, tools that know them otherwise); gives the ones in force.
pub fn set(names: Names) -> &'static Names {
    NAMES.get_or_init(|| names)
}

/// The names, once [`init`] has read them.
pub fn try_get() -> Option<&'static Names> {
    NAMES.get()
}

/// The names. Panics before [`init`]: the start reads them before anything that needs them.
pub fn get() -> &'static Names {
    try_get().expect("csr: the title's names are read at the start (merged_names::title_names::init)")
}

/// The executable's file name.
pub fn exe() -> &'static str {
    &get().exe
}

/// The title id.
pub fn id() -> u32 {
    get().id
}

/// The player's data folder's name for `id`: eight uppercase hex digits (the folder the saves have always been in).
pub fn id_folder_of(id: u32) -> String {
    format!("{id:08X}")
}

/// The player's data folder's name: [`id_folder_of`] the title id; None before [`init`].
pub fn id_folder() -> Option<String> {
    try_get().map(|names| id_folder_of(names.id))
}

/// The service config id the saves are kept under, for `id`.
pub fn scid_of(id: u32) -> String {
    format!("00000000-0000-0000-0000-0000{id:08x}")
}

/// The service config id of the title's saves.
pub fn scid() -> String {
    scid_of(id())
}

/// The name the title shows; [`UNNAMED`] before [`init`] or where its manifest has none.
pub fn display() -> &'static str {
    try_get().map_or(UNNAMED, |names| &names.display)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\u{feff}<?xml version=\"1.0\" encoding=\"utf-8\"?>\r\n<Game configVersion=\"1\"><TitleId>1A2B3C4D</TitleId>\r\n\
        <ShellVisuals DefaultDisplayName=\"Example Title\" PublisherDisplayName=\"Example\" />\r\n\
        <ExecutableList><Executable Name=\"example_title.exe\" Id=\"Ex\" OverrideDisplayName=\"Other\" IsDevOnly=\"false\" /></ExecutableList></Game>";

    #[test]
    fn reads_the_names() {
        let names = parse(SAMPLE).unwrap();
        assert_eq!(names, Names { exe: "example_title.exe".into(), id: 0x1A2B_3C4D, display: "Example Title".into() });
        // (`Name=` is the attribute, not the end of `OverrideDisplayName=` or `DisplayName=`.)
        assert_eq!(attribute(SAMPLE, "Executable", "DisplayName"), None);
        assert_eq!(parse(&SAMPLE.replace(" DefaultDisplayName=\"Example Title\"", "")).unwrap().display, UNNAMED);
        assert_eq!(parse(&SAMPLE.replace("1A2B3C4D", "0x1a2b3c4d")).unwrap().id, 0x1A2B_3C4D);
    }

    #[test]
    fn refuses_what_is_not_a_plain_name_or_id() {
        assert!(parse(&SAMPLE.replace("example_title.exe", "..\\x.exe")).unwrap_err().contains("plain file name"));
        assert!(parse(&SAMPLE.replace("example_title.exe", "C:x.exe")).is_err());
        assert!(parse(&SAMPLE.replace("1A2B3C4D", "nothex")).unwrap_err().contains("hex"));
        assert!(parse("<Game/>").is_err());
    }

    #[test]
    fn the_folder_and_service_id_keep_their_form() {
        // The data folder has always been 8 uppercase hex digits, the saves' service id lowercase: saves stay where they are.
        assert_eq!(id_folder_of(0x1A2B_3C4D), "1A2B3C4D");
        assert_eq!(id_folder_of(0xAB), "000000AB");
        assert_eq!(scid_of(0x1A2B_3C4D), "00000000-0000-0000-0000-00001a2b3c4d");
    }

    #[test]
    fn reads_a_folder_once() {
        let d = std::env::temp_dir().join(format!("csr-title-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        assert!(init(&d).unwrap_err().contains("manifest"));
        std::fs::write(d.join(MANIFEST), SAMPLE).unwrap();
        let names = init(&d).unwrap();
        assert_eq!((exe(), id(), display(), id_folder().as_deref()), ("example_title.exe", 0x1A2B_3C4D, "Example Title", Some("1A2B3C4D")));
        assert!(std::ptr::eq(names, set(Names { exe: "x.exe".into(), id: 1, display: "x".into() })));
        let _ = std::fs::remove_dir_all(&d);
    }
}
