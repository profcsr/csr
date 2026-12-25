//! `render.pack`, made from the player's own game files for the kind of card of this PC by our translator (`csr_pack`, as
//! `csr-pack.exe` makes it: the same programs, switches and defaults, and the same key). The same files and note as the classic
//! program's start and the launcher make, so either can go on from the other:
//!
//! - `render.pack` begins with [`TAG`]; beside it `render.pack.from` says `<BLAKE3 of the exe> <card kind> <VERSION> <bytes>`, and
//!   `render.pack.key` what it was made with (`csr_pack::key`: our translator's digest, its switches, the card);
//! - the work goes on in `making\render.pack-<VERSION>-<first 16 of the build>`, kept across stops, gone when the pack is whole;
//! - the pack gets its name only when it is whole (`render.pack.part` first).
//!
//! [`VERSION`] must follow the step version in the classic program's `making.rs` (CARRY-MERGED.md lists it): another number makes
//! every player's pack again.
use std::io::Read;
use std::path::{Path, PathBuf};

pub const FILE: &str = "render.pack";
pub const TAG: &[u8; 8] = b"HUSTLER2";
pub const VERSION: u32 = 4;
/// What the making takes on the disk at the most, and what is left alone beside it.
const ROOM: u64 = 2 << 30;
const SPARE: u64 = 1 << 30;
/// The programs that could not be made, each with its reason (only told: the pack is as good without it).
const MISSING: &str = "render.pack.missing.txt";

/// `<BLAKE3 hex of the exe> <card kind>`, the kind by maker and lanes (`amd-64`).
pub fn build(exe_blake3: &str, card: csr_pack::Card) -> String {
    format!("{exe_blake3} {}", crate::card::short(card))
}

fn note(folder: &Path) -> PathBuf {
    folder.join(format!("{FILE}.from"))
}

fn key_file(folder: &Path) -> PathBuf {
    folder.join(format!("{FILE}.key"))
}

fn work(folder: &Path, build: &str) -> PathBuf {
    folder.join("making").join(format!(
        "{FILE}-{VERSION}-{}",
        build.get(..16).unwrap_or(build)
    ))
}

/// The length of the file when it is a pack.
fn whole(file: &Path) -> Option<u64> {
    let mut head = [0; 8];
    let mut f = std::fs::File::open(file).ok()?;
    f.read_exact(&mut head).ok()?;
    (head == *TAG).then(|| f.metadata().ok().map(|m| m.len()))?
}

/// What the note of a pack of `bytes` says.
fn from(build: &str, bytes: u64) -> String {
    format!("{build} {VERSION} {bytes}")
}

/// The state of the pack in `folder` for `build`.
#[derive(Debug, PartialEq, Eq)]
pub enum State {
    Ready,
    Missing,
    /// Made for another game build, card kind or step version, or by another translator, its switches or card (`key`).
    Other(String),
    /// Put there by hand (no note, and no key or this one): counted as ready, as the classic program does.
    ByHand,
}

/// The state of the pack in `folder` for `build`, made with `key` (`csr_pack::key`).
pub fn state(folder: &Path, build: &str, key: &str) -> State {
    let Some(bytes) = whole(&folder.join(FILE)) else {
        return State::Missing;
    };
    let keyed = std::fs::read_to_string(key_file(folder)).ok().map(|k| k.trim().to_owned());
    let key_fits = keyed.as_deref() == Some(key.trim());
    let made_by = || keyed.clone().unwrap_or_else(|| "no render.pack.key".to_owned());
    match std::fs::read_to_string(note(folder)) {
        Err(_) if keyed.is_none() || key_fits => State::ByHand,
        Err(_) => State::Other(made_by()),
        Ok(n) if n.trim() == from(build, bytes) && key_fits => State::Ready,
        Ok(n) if n.trim() == from(build, bytes) => State::Other(made_by()),
        Ok(n) => State::Other(n.trim().to_owned()),
    }
}

fn free(folder: &Path) -> Option<u64> {
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::core::HSTRING;
    let mut free = 0u64;
    // SAFETY: a plain query with an out value of ours.
    unsafe {
        GetDiskFreeSpaceExW(
            &HSTRING::from(folder.as_os_str()),
            Some(&mut free),
            None,
            None,
        )
    }
    .ok()?;
    Some(free)
}

fn size(folder: &Path) -> u64 {
    let entries = std::fs::read_dir(folder).into_iter().flatten().flatten();
    entries
        .map(|e| {
            if e.path().is_dir() {
                size(&e.path())
            } else {
                e.metadata().map_or(0, |m| m.len())
            }
        })
        .sum()
}

/// Makes the pack for `build` from the game in `game_folder`, unless it is ready. Prints how far it is
/// (`pack <done>/<total>`) for the launcher.
pub fn make(
    game_folder: &Path,
    folder: &Path,
    build: &str,
    card: csr_pack::Card,
    threads: usize,
) -> Result<String, String> {
    let key = csr_pack::key(card);
    if state(folder, build, &key) == State::Ready {
        return Ok("render.pack is ready".into());
    }
    let work = work(folder, build);
    let needs = ROOM.saturating_sub(size(&work)) + SPARE;
    if let Some(free) = free(folder).filter(|&f| f < needs) {
        return Err(format!(
            "making render.pack takes {} GiB on the disk of {}, and {} GiB are free",
            needs >> 30,
            folder.display(),
            free >> 30
        ));
    }
    // (What was begun for another build or version is of no use any more.)
    for other in std::fs::read_dir(folder.join("making"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| *p != work)
    {
        let _ = std::fs::remove_dir_all(other);
    }
    std::fs::create_dir_all(&work).map_err(|e| format!("{}: {e}", work.display()))?;
    let containers = csr_pack::of_game(game_folder, threads)
        .map_err(|e| format!("reading the game's shaders: {e}"))?;
    if containers.is_empty() {
        return Err("the game's files hold no shaders that can be read".into());
    }
    let said = std::cell::Cell::new(std::time::Instant::now() - std::time::Duration::from_secs(1));
    let tell = |done: u64, total: u64| {
        if done >= total || said.get().elapsed().as_millis() >= 500 {
            said.set(std::time::Instant::now());
            println!("pack {done}/{total}");
        }
    };
    let part = folder.join(format!("{FILE}.part"));
    let went = csr_pack::make(&containers, card, &work, &part, threads, &|_| Ok(()), &tell)?;
    let made: usize = went.made.iter().sum();
    if made == 0 {
        return Err(format!(
            "none of the game's {} shaders could be converted",
            containers.len()
        ));
    }
    let bytes = whole(&part).ok_or("what was made is not a pack")?;
    let to = folder.join(FILE);
    std::fs::File::options()
        .write(true)
        .open(&part)
        .and_then(|f| f.sync_all())
        .map_err(|e| format!("{}: {e}", part.display()))?;
    // (The old note and key go first: a pack without them counts as whole, which it is.)
    for old in [note(folder), key_file(folder)] {
        match std::fs::remove_file(&old) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
                return Err(format!("{}: {e}", old.display()));
            }
            _ => {}
        }
    }
    std::fs::rename(&part, &to).map_err(|e| format!("writing {}: {e}", to.display()))?;
    let _ = std::fs::remove_file(folder.join(format!("{FILE}.part.key")));
    std::fs::write(key_file(folder), &key).map_err(|e| format!("the key of the pack: {e}"))?;
    std::fs::write(note(folder), from(build, bytes))
        .map_err(|e| format!("the note of the pack: {e}"))?;
    let _ = std::fs::remove_dir_all(&work);
    let _ = std::fs::remove_dir(folder.join("making"));
    let mut text = format!(
        "{made} programs and {} halves of pairs made for {card}, {} not\n",
        went.joined,
        went.missing.len()
    );
    for m in &went.missing {
        text.push_str(&format!("{:016x} {:?}: {}\n", m.hash, m.stage, m.why));
    }
    let _ = std::fs::write(folder.join(MISSING), &text);
    Ok(text.lines().next().unwrap_or_default().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_note_keys_build_card_and_version() {
        let d = std::env::temp_dir().join(format!("csr-starter-pack-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let card: csr_pack::Card = "amd-64-rdna2".parse().unwrap();
        let amd = build("ab".repeat(32).as_str(), card);
        let nv = build("ab".repeat(32).as_str(), csr_pack::Card::NVIDIA);
        assert!(amd.ends_with(" amd-64"), "{amd}");
        let key = "csr-pack 1 amd-64-rdna2 translator 0123456789abcdef switches [] key 0123";
        assert_eq!(state(&d, &amd, key), State::Missing);
        std::fs::write(d.join(FILE), [&TAG[..], &[0; 8]].concat()).unwrap();
        assert_eq!(state(&d, &amd, key), State::ByHand);
        std::fs::write(note(&d), from(&amd, 16)).unwrap();
        assert!(matches!(state(&d, &amd, key), State::Other(_)), "a pack of another maker, without our key, is made again");
        std::fs::write(key_file(&d), format!("{key}\n")).unwrap();
        assert_eq!(state(&d, &amd, key), State::Ready);
        assert!(matches!(state(&d, &amd, "csr-pack 1 amd-64-rdna2 translator fedcba9876543210 switches [] key 3210"), State::Other(_)));
        assert!(matches!(state(&d, &nv, key), State::Other(_)));
        std::fs::remove_file(note(&d)).unwrap();
        assert_eq!(state(&d, &amd, key), State::ByHand);
        assert!(matches!(state(&d, &amd, "csr-pack 1 amd-64-rdna2 translator fedcba9876543210 switches [] key 3210"), State::Other(_)));
        std::fs::write(d.join(FILE), b"NOTAPACK").unwrap();
        assert_eq!(state(&d, &amd, key), State::Missing);
        assert!(work(&d, &amd).ends_with(format!("making/render.pack-{VERSION}-abababababababab")));
        let _ = std::fs::remove_dir_all(&d);
    }
}
