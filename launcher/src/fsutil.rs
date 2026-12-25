//! Small filesystem helpers shared by saves and tools: zipping a folder,
//! safe extraction, sizes and timestamps.

use std::fs::{self, File};
use std::io::{self, BufWriter, Read, Write};
use std::path::{Component, Path, PathBuf};

use zip::write::SimpleFileOptions;

/// Every file under `dir`, as paths relative to it, sorted.
pub fn list_files(dir: &Path) -> io::Result<Vec<PathBuf>> {
    let mut out = Vec::new();
    walk(dir, Path::new(""), &mut out)?;
    out.sort();
    Ok(out)
}

fn walk(base: &Path, rel: &Path, out: &mut Vec<PathBuf>) -> io::Result<()> {
    for entry in fs::read_dir(base.join(rel))? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let child = rel.join(entry.file_name());
        if kind.is_dir() {
            walk(base, &child, out)?;
        } else if kind.is_file() {
            out.push(child);
        }
    }
    Ok(())
}

/// Total size in bytes of everything under `path` (0 when missing).
pub fn dir_size(path: &Path) -> u64 {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return 0;
    };
    if meta.is_file() {
        return meta.len();
    }
    if !meta.is_dir() {
        return 0;
    }
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries.flatten().map(|e| dir_size(&e.path())).sum()
}

/// Zip path for a relative file path: forward slashes, under `prefix`.
pub fn zip_name(prefix: &str, rel: &Path) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !prefix.is_empty() {
        parts.push(prefix.trim_matches('/').to_string());
    }
    for c in rel.components() {
        if let Component::Normal(s) = c {
            parts.push(s.to_string_lossy().into_owned());
        }
    }
    parts.join("/")
}

/// Zips every file under `src` into `dest`, each under `prefix/`.
/// Written to a temporary file first and renamed, so a failed run never
/// leaves a half-written archive behind. Returns the number of files.
pub fn zip_dir(src: &Path, dest: &Path, prefix: &str) -> io::Result<usize> {
    let files = list_files(src)?;
    let entries: Vec<(String, PathBuf)> = files
        .iter()
        .map(|rel| (zip_name(prefix, rel), src.join(rel)))
        .collect();
    zip_files(&entries, dest)
}

/// Zips `(name in archive, file on disk)` pairs into `dest` atomically.
pub fn zip_files(entries: &[(String, PathBuf)], dest: &Path) -> io::Result<usize> {
    let contents: io::Result<Vec<(String, Vec<u8>)>> = entries
        .iter()
        .map(|(name, path)| fs::read(path).map(|b| (name.clone(), b)))
        .collect();
    zip_bytes(&contents?, dest)
}

/// Writes `(name, bytes)` pairs into a new zip at `dest` atomically.
pub fn zip_bytes(entries: &[(String, Vec<u8>)], dest: &Path) -> io::Result<usize> {
    if let Some(parent) = dest.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = with_suffix(dest, ".partial");
    let result = (|| {
        let mut zip = zip::ZipWriter::new(BufWriter::new(File::create(&tmp)?));
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, bytes) in entries {
            zip.start_file(name.as_str(), opts)
                .map_err(io::Error::other)?;
            zip.write_all(bytes)?;
        }
        let mut inner = zip.finish().map_err(io::Error::other)?;
        inner.flush()?;
        inner.get_ref().sync_all()?;
        Ok(entries.len())
    })();
    match result {
        Ok(n) => {
            fs::rename(&tmp, dest)?;
            Ok(n)
        }
        Err(e) => {
            let _ = fs::remove_file(&tmp);
            Err(e)
        }
    }
}

/// A file read out of an archive or folder: its relative path (forward
/// slashes, already checked to stay inside its root) and bytes.
pub struct Entry {
    pub name: String,
    pub bytes: Vec<u8>,
}

/// Reads every file of a zip. Entries whose names would escape the target
/// folder ("zip slip") are refused.
pub fn read_zip(path: &Path) -> io::Result<Vec<Entry>> {
    let mut archive = zip::ZipArchive::new(File::open(path)?).map_err(io::Error::other)?;
    let mut out = Vec::new();
    for i in 0..archive.len() {
        let mut file = archive.by_index(i).map_err(io::Error::other)?;
        if file.is_dir() {
            continue;
        }
        let Some(safe) = file.enclosed_name() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unsafe path in archive",
            ));
        };
        let name = zip_name("", &safe);
        let mut bytes = Vec::with_capacity(file.size() as usize);
        file.read_to_end(&mut bytes)?;
        out.push(Entry { name, bytes });
    }
    Ok(out)
}

/// Reads every file under a folder as entries.
pub fn read_folder(dir: &Path) -> io::Result<Vec<Entry>> {
    list_files(dir)?
        .into_iter()
        .map(|rel| {
            Ok(Entry {
                name: zip_name("", &rel),
                bytes: fs::read(dir.join(&rel))?,
            })
        })
        .collect()
}

/// Replaces a file's contents atomically: the bytes go to a temporary file
/// beside it and are flushed, the current file (if any) is copied to
/// `backup`, then the temporary file takes its place in one rename. Nothing
/// is written when the contents are already the same. Returns whether the
/// file changed.
pub fn write_atomic(path: &Path, bytes: &[u8], backup: Option<&Path>) -> io::Result<bool> {
    if let Ok(current) = fs::read(path)
        && current == bytes
    {
        return Ok(false);
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = with_suffix(path, ".csr-tmp");
    let written = (|| {
        let mut f = File::create(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()
    })();
    if let Err(e) = written {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Some(b) = backup
        && path.is_file()
        && let Err(e) = fs::copy(path, b)
    {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    fs::rename(&tmp, path)?;
    Ok(true)
}

/// `path` with `suffix` appended to its file name.
pub fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

/// Human-readable size, e.g. `1.4 GB`.
pub fn human_size(bytes: u64) -> String {
    const UNITS: [&str; 5] = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut unit = 0;
    while v >= 1024.0 && unit < UNITS.len() - 1 {
        v /= 1024.0;
        unit += 1;
    }
    if unit == 0 {
        format!("{bytes} B")
    } else {
        format!("{v:.1} {}", UNITS[unit])
    }
}

/// A calendar time, local to the PC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub year: u32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
}

impl Stamp {
    /// The current local time (UTC when the local time is unavailable).
    pub fn now() -> Self {
        local_now().unwrap_or_else(|| Self::from_unix(unix_now()))
    }

    /// Civil time from seconds since 1970 (UTC).
    pub fn from_unix(secs: u64) -> Self {
        let days = (secs / 86_400) as i64;
        let rem = secs % 86_400;
        // Howard Hinnant's days-to-civil algorithm.
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let y = yoe + era * 400;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let d = doy - (153 * mp + 2) / 5 + 1;
        let m = if mp < 10 { mp + 3 } else { mp - 9 };
        let y = if m <= 2 { y + 1 } else { y };
        Self {
            year: y as u32,
            month: m as u32,
            day: d as u32,
            hour: (rem / 3600) as u32,
            minute: (rem % 3600 / 60) as u32,
            second: (rem % 60) as u32,
        }
    }

    /// `2026-01-31_14-05-09`: sortable and safe in file names.
    pub fn file_stamp(&self) -> String {
        format!(
            "{:04}-{:02}-{:02}_{:02}-{:02}-{:02}",
            self.year, self.month, self.day, self.hour, self.minute, self.second
        )
    }

    /// `2026-01-31`.
    pub fn date(&self) -> String {
        format!("{:04}-{:02}-{:02}", self.year, self.month, self.day)
    }
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[cfg(windows)]
fn local_now() -> Option<Stamp> {
    // SAFETY: GetLocalTime only writes the returned struct.
    let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
    Some(Stamp {
        year: u32::from(t.wYear),
        month: u32::from(t.wMonth),
        day: u32::from(t.wDay),
        hour: u32::from(t.wHour),
        minute: u32::from(t.wMinute),
        second: u32::from(t.wSecond),
    })
}

#[cfg(not(windows))]
fn local_now() -> Option<Stamp> {
    None
}

/// A fresh, empty scratch folder for tests.
#[cfg(test)]
pub fn test_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir()
        .join("csr-tests")
        .join(format!("{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create test dir");
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_dates() {
        assert_eq!(Stamp::from_unix(0).file_stamp(), "1970-01-01_00-00-00");
        assert_eq!(Stamp::from_unix(951_782_400).date(), "2000-02-29");
        assert_eq!(
            Stamp::from_unix(1_798_675_200 + 3_725).file_stamp(),
            "2026-12-31_01-02-05"
        );
    }

    #[test]
    fn sizes() {
        assert_eq!(human_size(512), "512 B");
        assert_eq!(human_size(1536), "1.5 KB");
        assert_eq!(human_size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }

    #[test]
    fn atomic_writes_back_up_and_skip_same_content() {
        let dir = test_dir("write-atomic");
        let f = dir.join("a.ini");
        let bak = dir.join("a.ini.bak");
        assert!(write_atomic(&f, b"one", Some(&bak)).unwrap());
        assert!(!bak.exists(), "nothing to back up the first time");
        assert!(!write_atomic(&f, b"one", Some(&bak)).unwrap());
        assert!(write_atomic(&f, b"two", Some(&bak)).unwrap());
        assert_eq!(fs::read(&f).unwrap(), b"two");
        assert_eq!(fs::read(&bak).unwrap(), b"one");
        assert!(!with_suffix(&f, ".csr-tmp").exists());
    }

    #[test]
    fn zip_round_trip() {
        let dir = test_dir("zip-round-trip");
        let src = dir.join("src");
        fs::create_dir_all(src.join("a").join("b")).unwrap();
        fs::write(src.join("a").join("b").join("one.bin"), [1u8, 2, 3]).unwrap();
        fs::write(src.join("two.txt"), "hello").unwrap();
        let zip = dir.join("out.zip");
        assert_eq!(zip_dir(&src, &zip, "pre/fix").unwrap(), 2);
        let mut entries = read_zip(&zip).unwrap();
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        assert_eq!(entries[0].name, "pre/fix/a/b/one.bin");
        assert_eq!(entries[0].bytes, vec![1, 2, 3]);
        assert_eq!(entries[1].name, "pre/fix/two.txt");
        assert!(!with_suffix(&zip, ".partial").exists());
        assert_eq!(dir_size(&src), 8);
    }
}
