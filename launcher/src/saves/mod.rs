//! Save backups, export and import.
//!
//! Saves are copied byte for byte: their format is never touched. Exports
//! hold the saves under `<title id>/saves/<user>/<container>/...`, the same
//! layout as the program's data folder; an import is staged for the
//! program's next start.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::fsutil::{self, Entry, Stamp};

/// Automatic backups kept before the oldest is removed.
pub const KEEP_AUTO: usize = 5;
/// Backups taken before an import kept.
pub const KEEP_IMPORT: usize = 5;

const AUTO_PREFIX: &str = "saves-auto-";
/// The game keeps its own settings (picture, controls, sound) in a save
/// container of this name (`SettingsProfileSettings~<id>`): never shared,
/// and the player's own stays when an import replaces the saves (the native
/// program's save sharing does the same).
const SETTINGS: &str = "SettingsProfileSettings";
/// The parts of a player's data folder a shared save holds, as the native
/// program's menu exports them: `saves/...` and `storage/...` at the top.
pub const SHARE_PARTS: [&str; 2] = ["saves", "storage"];

fn is_settings_path(rel: &str) -> bool {
    rel.split(['/', '\\']).any(|p| p.starts_with(SETTINGS))
}
const IMPORT_PREFIX: &str = "saves-before-import-";

/// The folder name inside archives: `<title id>/saves`, as the saves sit
/// in the engine's data folder (`data\<title id>\saves`).
fn archive_prefix(saves: &Path) -> String {
    match saves.parent().and_then(Path::file_name) {
        Some(title) => format!("{}/saves", title.to_string_lossy()),
        None => "saves".to_string(),
    }
}

#[derive(Debug)]
pub enum SaveError {
    Io(io::Error),
    /// The archive or folder holds no saves in the expected layout.
    UnknownLayout,
    /// Nothing to export or back up.
    NoSaves,
}

impl From<io::Error> for SaveError {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

impl SaveError {
    pub fn message_key(&self) -> &'static str {
        match self {
            Self::Io(_) => "err.saves_io",
            Self::UnknownLayout => "err.unknown_layout",
            Self::NoSaves => "err.no_saves",
        }
    }
    pub fn detail(&self) -> Option<String> {
        match self {
            Self::Io(e) => Some(e.to_string()),
            _ => None,
        }
    }
}

/// True when the saves folder holds at least one file.
pub fn has_saves(saves: &Path) -> bool {
    fsutil::list_files(saves)
        .map(|f| !f.is_empty())
        .unwrap_or(false)
}

/// Number of save containers (`<user>/<container>` folders).
pub fn container_count(saves: &Path) -> usize {
    let Ok(users) = fs::read_dir(saves) else {
        return 0;
    };
    users
        .flatten()
        .filter(|u| u.path().is_dir())
        .map(|u| {
            fs::read_dir(u.path())
                .map(|c| c.flatten().filter(|c| c.path().is_dir()).count())
                .unwrap_or(0)
        })
        .sum()
}

/// Zips the saves into `dest`. Fails with `NoSaves` when there are none.
pub fn export(saves: &Path, dest: &Path) -> Result<usize, SaveError> {
    if !has_saves(saves) {
        return Err(SaveError::NoSaves);
    }
    Ok(fsutil::zip_dir(saves, dest, &archive_prefix(saves))?)
}

/// One player profile of the native program's `profiles.txt`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Player {
    pub id: String,
    pub name: String,
}

/// The native program's player profiles (`<title data>\\profiles.txt`, one a
/// line: id, colour, name, tab-separated), the first (`main`) always first.
/// Read only: the program's own picker adds, renames and deletes them.
pub fn players(title_data: &Path) -> Vec<Player> {
    let text = fs::read_to_string(title_data.join("profiles.txt")).unwrap_or_default();
    let mut out: Vec<Player> = Vec::new();
    for line in text.lines() {
        let mut parts = line.splitn(3, '\t');
        let (Some(id), Some(_), Some(name)) = (parts.next(), parts.next(), parts.next()) else {
            continue;
        };
        let id = id.trim();
        let name: String = name.chars().filter(|c| !c.is_control()).take(16).collect();
        let name = name.trim();
        if !crate::config::valid_player(id) || name.is_empty() || out.iter().any(|p| p.id == id) {
            continue;
        }
        out.push(Player {
            id: id.to_string(),
            name: name.to_string(),
        });
    }
    match out.iter().position(|p| p.id == crate::config::PLAYER_MAIN) {
        Some(0) => {}
        Some(at) => {
            let main = out.remove(at);
            out.insert(0, main);
        }
        None => out.insert(
            0,
            Player {
                id: crate::config::PLAYER_MAIN.to_string(),
                name: "Player 1".to_string(),
            },
        ),
    }
    out
}

/// Zips a player's save to share it, in the native program's format: the
/// player data folder's `saves` and `storage` at the top of the zip, the
/// game's own settings container left out. The native program's menu
/// imports such a zip, and so does [`import`].
pub fn export_share(player_data: &Path, dest: &Path) -> Result<usize, SaveError> {
    if !has_saves(&player_data.join("saves")) {
        return Err(SaveError::NoSaves);
    }
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for part in SHARE_PARTS {
        let dir = player_data.join(part);
        if !dir.is_dir() {
            continue;
        }
        for rel in fsutil::list_files(&dir)? {
            let name = fsutil::zip_name(part, &rel);
            if !is_settings_path(&name) {
                entries.push((name, dir.join(rel)));
            }
        }
    }
    Ok(fsutil::zip_files(&entries, dest)?)
}

fn unique(dir: &Path, prefix: &str) -> PathBuf {
    let stamp = Stamp::now().file_stamp();
    let mut path = dir.join(format!("{prefix}{stamp}.zip"));
    let mut n = 2;
    while path.exists() {
        path = dir.join(format!("{prefix}{stamp}-{n}.zip"));
        n += 1;
    }
    path
}

/// Deletes the oldest `<prefix>*.zip` files beyond `keep`.
pub fn rotate(dir: &Path, prefix: &str, keep: usize) -> io::Result<()> {
    let mut found = list_backups(dir, prefix);
    while found.len() > keep {
        let oldest = found.remove(0);
        fs::remove_file(oldest)?;
    }
    Ok(())
}

/// Backups with this prefix, oldest first (names sort by time).
fn list_backups(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let name = p
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    name.starts_with(prefix) && name.ends_with(".zip")
                })
                .collect()
        })
        .unwrap_or_default();
    found.sort();
    found
}

/// Every backup in `backups\`, newest first.
pub fn all_backups(backups: &Path) -> Vec<PathBuf> {
    let mut all = list_backups(backups, AUTO_PREFIX);
    all.extend(list_backups(backups, IMPORT_PREFIX));
    all.sort_by_key(|p| std::cmp::Reverse(modified(p)));
    all
}

fn modified(p: &Path) -> std::time::SystemTime {
    fs::metadata(p)
        .and_then(|m| m.modified())
        .unwrap_or(std::time::UNIX_EPOCH)
}

/// Where the saves are inside a list of entries: the path before the
/// `<user>` folder, a 16-digit hex id followed by a container folder.
/// Accepted: nothing before it, or a path ending in `saves`.
fn saves_root(entries: &[Entry]) -> Option<String> {
    let mut best: Option<String> = None;
    for e in entries {
        let parts: Vec<&str> = e.name.split('/').collect();
        let Some(i) = parts
            .iter()
            .position(|p| p.len() == 16 && p.chars().all(|c| c.is_ascii_hexdigit()))
        else {
            continue;
        };
        if parts.len() - i < 3 {
            continue;
        }
        let before = &parts[..i];
        if !before.is_empty() && !before[before.len() - 1].eq_ignore_ascii_case("saves") {
            continue;
        }
        let prefix = before.join("/");
        // The shortest root wins, so a nested copy cannot hide the real one.
        if best.as_ref().is_none_or(|b| prefix.len() < b.len()) {
            best = Some(prefix);
        }
    }
    best
}

/// The save files found in an archive or folder, relative to the saves
/// folder. Files outside it (a settings.ini, a readme) are not taken.
pub fn save_files(entries: Vec<Entry>) -> Result<Vec<Entry>, SaveError> {
    let root = saves_root(&entries).ok_or(SaveError::UnknownLayout)?;
    let files: Vec<Entry> = entries
        .into_iter()
        .filter_map(|e| {
            let rel = if root.is_empty() {
                e.name.clone()
            } else {
                e.name.strip_prefix(&format!("{root}/"))?.to_string()
            };
            let first = rel.split('/').next()?;
            (first.len() == 16
                && first.chars().all(|c| c.is_ascii_hexdigit())
                && rel.split('/').count() >= 3)
                .then_some(Entry {
                    name: rel,
                    bytes: e.bytes,
                })
        })
        .collect();
    if files.is_empty() {
        return Err(SaveError::UnknownLayout);
    }
    Ok(files)
}

/// The outcome of an import.
#[derive(Debug)]
pub struct Imported {
    pub files: usize,
    /// The backup of the saves that were replaced (`None` if there were none).
    pub backup: Option<PathBuf>,
    /// Staged for the native program's next start (not in place yet).
    pub staged: bool,
}

/// Where an import waits for the native program's next start, in a player
/// profile's data folder (the program's `save_share.rs`: it zips the save it
/// replaces first, keeps the player's own settings container, and replaces
/// `storage` only when the import has one).
pub const PENDING: &str = "import-pending";

/// An import waits for the native program's next start.
pub fn staged(player_data: &Path) -> bool {
    player_data.join(PENDING).join("saves").is_dir()
}

/// Drops an import that waits (the saves stay as they are).
pub fn cancel_staged(player_data: &Path) -> io::Result<()> {
    match fs::remove_dir_all(player_data.join(PENDING)) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A name inside an archive as a safe relative path (no `..`, no drive).
fn safe_rel(name: &str) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for part in name.split(['/', '\\']) {
        if part.is_empty() || part == "." || part == ".." || part.contains(':') {
            return None;
        }
        out.push(part);
    }
    (!out.as_os_str().is_empty()).then_some(out)
}

/// A player profile's whole save (native program): `saves` and `storage`
/// at the top of the zip, the game's settings container kept (a backup is
/// the save as it was).
fn backup_player(
    player_data: &Path,
    backups: &Path,
    prefix: &str,
    keep: usize,
) -> Result<Option<PathBuf>, SaveError> {
    if !has_saves(&player_data.join("saves")) {
        return Ok(None);
    }
    let mut entries: Vec<(String, PathBuf)> = Vec::new();
    for part in SHARE_PARTS {
        let dir = player_data.join(part);
        if dir.is_dir() {
            for rel in fsutil::list_files(&dir)? {
                entries.push((fsutil::zip_name(part, &rel), dir.join(rel)));
            }
        }
    }
    fs::create_dir_all(backups)?;
    let dest = unique(backups, prefix);
    fsutil::zip_files(&entries, &dest)?;
    rotate(backups, prefix, keep)?;
    Ok(Some(dest))
}

/// The automatic pre-launch backup of a native player profile: its saves
/// and storage.
pub fn backup_auto_player(
    player_data: &Path,
    backups: &Path,
) -> Result<Option<PathBuf>, SaveError> {
    backup_player(player_data, backups, AUTO_PREFIX, KEEP_AUTO)
}

/// The native program's import: the saves AND storage of `source` (a zip or
/// a folder, in either format) are staged in `import-pending` of the player
/// profile; the program puts them in place at its next start, before the
/// title runs. The player's save and storage are backed up first; the
/// game's settings container never comes from an import. An import that
/// waited already is replaced.
pub fn import_native(
    source: &Path,
    player_data: &Path,
    backups: &Path,
) -> Result<Imported, SaveError> {
    let entries = if source.is_dir() {
        fsutil::read_folder(source)?
    } else {
        fsutil::read_zip(source)?
    };
    // `storage` sits beside the `saves` the save files were found in.
    let root = saves_root(&entries).ok_or(SaveError::UnknownLayout)?;
    let lower = root.to_ascii_lowercase();
    let storage = (lower == "saves" || lower.ends_with("/saves"))
        .then(|| format!("{}storage/", &lower[..lower.len() - "saves".len()]));
    let mut files: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    if let Some(prefix) = &storage {
        for e in &entries {
            let rel = e
                .name
                .get(prefix.len()..)
                .filter(|_| e.name.to_ascii_lowercase().starts_with(prefix.as_str()));
            if let Some(rel) = rel
                && !is_settings_path(rel)
                && let Some(rel) = safe_rel(rel)
            {
                files.push((Path::new("storage").join(rel), e.bytes.clone()));
            }
        }
    }
    let storage_files = files.len();
    for e in save_files(entries)? {
        if !is_settings_path(&e.name)
            && let Some(rel) = safe_rel(&e.name)
        {
            files.push((Path::new("saves").join(rel), e.bytes));
        }
    }
    if files.len() == storage_files {
        return Err(SaveError::UnknownLayout);
    }

    let backup = backup_player(player_data, backups, IMPORT_PREFIX, KEEP_IMPORT)?;

    fs::create_dir_all(player_data)?;
    let pending = player_data.join(PENDING);
    let next = fsutil::with_suffix(&pending, ".csr-new");
    let _ = fs::remove_dir_all(&next);
    let written = (|| -> io::Result<()> {
        for (rel, bytes) in &files {
            let path = next.join(rel);
            if let Some(dir) = path.parent() {
                fs::create_dir_all(dir)?;
            }
            fs::write(&path, bytes)?;
        }
        Ok(())
    })();
    if let Err(e) = written {
        let _ = fs::remove_dir_all(&next);
        return Err(e.into());
    }
    cancel_staged(player_data)?;
    if let Err(e) = fs::rename(&next, &pending) {
        let _ = fs::remove_dir_all(&next);
        return Err(e.into());
    }
    Ok(Imported {
        files: files.len(),
        backup,
        staged: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    /// A made-up title id.
    const TITLE: &str = "1A2B3C4D";

    #[test]
    fn archives_name_the_title_folder_the_saves_are_in() {
        assert_eq!(
            archive_prefix(&Path::new("data").join(TITLE).join("saves")),
            "1A2B3C4D/saves"
        );
        assert_eq!(archive_prefix(Path::new("saves")), "saves");
    }

    fn make_saves(saves: &Path, tag: &str) {
        let c = saves
            .join("0009000000000001")
            .join("00000000-0000-0000-0000-00001a2b3c4d");
        fs::create_dir_all(&c).unwrap();
        fs::write(c.join("slot0"), format!("save data {tag}")).unwrap();
        fs::write(c.join("slot1"), [0u8, 159, 146, 150, 255]).unwrap();
    }

    fn snapshot(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        fsutil::list_files(dir)
            .unwrap()
            .into_iter()
            .map(|rel| {
                let bytes = fs::read(dir.join(&rel)).unwrap();
                (rel, bytes)
            })
            .collect()
    }

    #[test]
    fn unknown_layouts_are_refused_and_nothing_changes() {
        let dir = test_dir("saves-unknown");
        let player = dir.join("mine").join(TITLE);
        make_saves(&player.join("saves"), "keep");
        let before = snapshot(&player);
        let junk = dir.join("junk");
        fs::create_dir_all(junk.join("photos")).unwrap();
        fs::write(junk.join("photos").join("a.jpg"), "jpg").unwrap();
        let err = import_native(&junk, &player, &dir.join("backups")).unwrap_err();
        assert!(matches!(err, SaveError::UnknownLayout));
        assert_eq!(snapshot(&player), before);
        assert!(!dir.join("backups").exists() && !staged(&player));

        // A zip that is not a zip.
        fs::write(dir.join("bad.zip"), "not a zip").unwrap();
        assert!(matches!(
            import_native(&dir.join("bad.zip"), &player, &dir.join("backups")),
            Err(SaveError::Io(_))
        ));
        assert_eq!(snapshot(&player), before);
    }

    #[test]
    fn a_shared_save_leaves_the_games_settings_out() {
        let dir = test_dir("saves-share");
        let player = dir.join("mine").join(TITLE);
        make_saves(&player.join("saves"), "S");
        let scid = player
            .join("saves")
            .join("0009000000000001")
            .join("00000000-0000-0000-0000-00001a2b3c4d");
        let settings = scid
            .join("SettingsProfileSettings~0123456789abcdef")
            .join("v1");
        fs::create_dir_all(&settings).unwrap();
        fs::write(settings.join("0"), "my settings").unwrap();
        fs::create_dir_all(player.join("storage")).unwrap();
        fs::write(player.join("storage").join("kept.bin"), "storage").unwrap();
        let zip = dir.join("share.zip");
        assert_eq!(export_share(&player, &zip).unwrap(), 3);
        let names: Vec<String> = fsutil::read_zip(&zip)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert!(
            names
                .iter()
                .all(|n| n.starts_with("saves/") || n.starts_with("storage/"))
        );
        assert!(!names.iter().any(|n| n.contains("SettingsProfileSettings")));

        assert!(matches!(
            export_share(&dir.join("none"), &dir.join("x.zip")),
            Err(SaveError::NoSaves)
        ));
    }

    #[test]
    fn a_native_import_stages_saves_and_storage_for_the_next_start() {
        let dir = test_dir("saves-native-import");
        let theirs = dir.join("theirs").join(TITLE);
        make_saves(&theirs.join("saves"), "T");
        let settings = theirs
            .join("saves")
            .join("0009000000000001")
            .join("00000000-0000-0000-0000-00001a2b3c4d")
            .join("SettingsProfileSettings~0123456789abcdef");
        fs::create_dir_all(&settings).unwrap();
        fs::write(settings.join("0"), "their settings").unwrap();
        fs::create_dir_all(theirs.join("storage").join("sub")).unwrap();
        fs::write(
            theirs.join("storage").join("sub").join("kept.bin"),
            "storage T",
        )
        .unwrap();
        let share = dir.join("share.zip");
        export_share(&theirs, &share).unwrap();

        // Mine: a save and storage of my own, both backed up first.
        let mine = dir.join("mine").join(TITLE);
        make_saves(&mine.join("saves"), "M");
        fs::create_dir_all(mine.join("storage")).unwrap();
        fs::write(mine.join("storage").join("mine.bin"), "storage M").unwrap();
        let saves_before = snapshot(&mine.join("saves"));
        let backups = dir.join("backups");
        let r = import_native(&share, &mine, &backups).unwrap();
        assert!(r.staged);
        assert_eq!(r.files, 3, "two save files and one of storage, no settings");
        assert_eq!(
            snapshot(&mine.join("saves")),
            saves_before,
            "in place only at the next start"
        );
        assert!(staged(&mine));
        let pending = mine.join(PENDING);
        assert_eq!(
            fs::read_to_string(pending.join("storage").join("sub").join("kept.bin")).unwrap(),
            "storage T"
        );
        assert!(
            !fsutil::list_files(&pending)
                .unwrap()
                .iter()
                .any(|p| p.to_string_lossy().contains("SettingsProfileSettings"))
        );
        // The backup holds my saves and storage, and imports back (staged again).
        let backup = r.backup.unwrap();
        let names: Vec<String> = fsutil::read_zip(&backup)
            .unwrap()
            .into_iter()
            .map(|e| e.name)
            .collect();
        assert!(names.iter().any(|n| n == "storage/mine.bin"), "{names:?}");
        let undo = import_native(&backup, &mine, &backups).unwrap();
        assert!(undo.staged);
        assert_eq!(
            fs::read_to_string(mine.join(PENDING).join("storage").join("mine.bin")).unwrap(),
            "storage M"
        );
        // A plain export (`<title>/saves/...`) stages its saves, without storage.
        let plain = dir.join("plain.zip");
        export(&theirs.join("saves"), &plain).unwrap();
        let r = import_native(&plain, &mine, &backups).unwrap();
        assert_eq!(r.files, 2);
        assert!(!mine.join(PENDING).join("storage").exists());
        cancel_staged(&mine).unwrap();
        assert!(!staged(&mine));
        cancel_staged(&mine).unwrap();
        // Nothing of a save: refused, nothing staged.
        let junk = dir.join("junk");
        fs::create_dir_all(junk.join("storage")).unwrap();
        fs::write(junk.join("storage").join("x"), "x").unwrap();
        assert!(matches!(
            import_native(&junk, &mine, &backups),
            Err(SaveError::UnknownLayout)
        ));
        assert!(!staged(&mine));
        assert!(safe_rel("a/../b").is_none() && safe_rel("c:/x").is_none());
        assert_eq!(safe_rel("a/b"), Some(Path::new("a").join("b")));
    }

    #[test]
    fn players_are_read_from_the_native_programs_list() {
        let dir = test_dir("saves-players");
        assert_eq!(players(&dir).len(), 1, "the first always exists");
        fs::write(
            dir.join("profiles.txt"),
            "p2\t1\tSister\nmain\t0\tMe\nbad id\t2\tX\np3\t2\t\np2\t1\tAgain\n",
        )
        .unwrap();
        let p = players(&dir);
        let ids: Vec<&str> = p.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(ids, ["main", "p2"]);
        assert_eq!(p[0].name, "Me");
    }

    #[test]
    fn auto_backups_rotate() {
        let dir = test_dir("saves-rotate");
        let player = dir.join("player");
        let backups = dir.join("backups");
        assert!(backup_auto_player(&player, &backups).unwrap().is_none());
        make_saves(&player.join("saves"), "R");
        for _ in 0..7 {
            backup_auto_player(&player, &backups).unwrap().unwrap();
        }
        assert_eq!(list_backups(&backups, AUTO_PREFIX).len(), KEEP_AUTO);
        assert_eq!(all_backups(&backups).len(), KEEP_AUTO);
        assert!(matches!(
            export(&dir.join("none"), &dir.join("x.zip")),
            Err(SaveError::NoSaves)
        ));
        assert_eq!(container_count(&player.join("saves")), 1);
    }
}
