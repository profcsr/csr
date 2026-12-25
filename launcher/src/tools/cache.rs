//! Cache cleaner: sizes of the cache's parts; deletes only what the user
//! ticked. Parts the engine uses now are marked so the UI asks first.

use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

use crate::fsutil::dir_size;
use crate::paths::Layout;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CacheKind {
    /// In use by the current setup: deleting it means a long rebuild.
    Active,
    /// Compiled pipelines for an older build or driver.
    Old,
    /// A cache folder beside the launcher that the engine is not pointed at.
    Unused,
}

#[derive(Clone, Debug)]
pub struct CacheItem {
    pub path: PathBuf,
    /// Shown name, relative to the launcher folder.
    pub label: String,
    pub size: u64,
    pub kind: CacheKind,
}

/// Lists the cache's parts with their sizes (slow for big caches: run it
/// off the UI thread).
pub fn scan(layout: &Layout) -> Vec<CacheItem> {
    let mut items = Vec::new();
    let root = layout.root();
    let cache = layout.cache();
    let label = |p: &Path| {
        p.strip_prefix(root)
            .map(|r| r.display().to_string())
            .unwrap_or_else(|_| p.display().to_string())
    };

    for dir in subdirs(&cache) {
        let name = file_name(&dir);
        if name.eq_ignore_ascii_case("pipelines") {
            // One folder of compiled pipelines per build and driver; the
            // newest is the one in use. The pipeline lists beside them are
            // what lets a rebuild run unattended: never offered.
            let mut blobs: Vec<PathBuf> = subdirs(&dir)
                .into_iter()
                .filter(|d| file_name(d).to_ascii_lowercase().starts_with("blobs-"))
                .collect();
            blobs.sort_by_key(|d| fs::metadata(d).and_then(|m| m.modified()).ok());
            let newest = blobs.last().cloned();
            for b in blobs {
                let kind = if Some(&b) == newest.as_ref() {
                    CacheKind::Active
                } else {
                    CacheKind::Old
                };
                items.push(CacheItem {
                    label: label(&b),
                    size: dir_size(&b),
                    kind,
                    path: b,
                });
            }
        } else {
            items.push(CacheItem {
                label: label(&dir),
                size: dir_size(&dir),
                kind: CacheKind::Active,
                path: dir,
            });
        }
    }

    for dir in subdirs(root) {
        let name = file_name(&dir).to_ascii_lowercase();
        if name != "cache"
            && (name.starts_with("cache-")
                || name.starts_with("cache.")
                || name.starts_with("cache_"))
        {
            items.push(CacheItem {
                label: label(&dir),
                size: dir_size(&dir),
                kind: CacheKind::Unused,
                path: dir,
            });
        }
    }
    items
}

/// Deletes the given parts. Refuses anything outside the launcher folder
/// or the cache folder itself. Returns how many were removed.
pub fn delete(layout: &Layout, paths: &[PathBuf]) -> io::Result<usize> {
    let mut removed = 0;
    for p in paths {
        let escapes = p.components().any(|c| matches!(c, Component::ParentDir));
        if escapes || !p.starts_with(layout.root()) || p == &layout.cache() || p == layout.root() {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                "not a cache part",
            ));
        }
        if p.exists() {
            fs::remove_dir_all(p)?;
            removed += 1;
        }
    }
    Ok(removed)
}

fn subdirs(dir: &Path) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = fs::read_dir(dir)
        .map(|rd| {
            rd.flatten()
                .map(|e| e.path())
                .filter(|p| p.is_dir())
                .collect()
        })
        .unwrap_or_default();
    out.sort();
    out
}

fn file_name(p: &Path) -> String {
    p.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn scan_marks_parts_and_delete_is_fenced() {
        let dir = test_dir("cache-scan");
        let layout = Layout::at(&dir);
        let c = layout.cache();
        fs::create_dir_all(c.join("shaders")).unwrap();
        fs::write(c.join("shaders").join("a"), [0u8; 10]).unwrap();
        fs::create_dir_all(c.join("pipelines").join("blobs-windows-v1-old")).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        fs::create_dir_all(c.join("pipelines").join("blobs-windows-v1-new")).unwrap();
        fs::write(c.join("pipelines").join("created-pipelines.bin"), "list").unwrap();
        fs::create_dir_all(dir.join("cache-old")).unwrap();

        let items = scan(&layout);
        let kind = |end: &str| {
            items
                .iter()
                .find(|i| i.label.ends_with(end))
                .map(|i| i.kind)
        };
        assert_eq!(kind("shaders"), Some(CacheKind::Active));
        assert_eq!(kind("blobs-windows-v1-new"), Some(CacheKind::Active));
        assert_eq!(kind("blobs-windows-v1-old"), Some(CacheKind::Old));
        assert_eq!(kind("cache-old"), Some(CacheKind::Unused));
        assert_eq!(
            items
                .iter()
                .find(|i| i.label.ends_with("shaders"))
                .unwrap()
                .size,
            10
        );
        assert_eq!(items.len(), 4);

        assert!(delete(&layout, &[layout.cache()]).is_err());
        assert!(delete(&layout, &[std::env::temp_dir()]).is_err());
        let old = c.join("pipelines").join("blobs-windows-v1-old");
        assert_eq!(delete(&layout, std::slice::from_ref(&old)).unwrap(), 1);
        assert!(!old.exists());
        assert!(c.join("pipelines").join("created-pipelines.bin").exists());
    }
}
