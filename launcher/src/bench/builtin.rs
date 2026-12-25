//! The program's own fair benchmark (F10 > "Benchmark: Series S/X
//! profile"): the program starts it itself, so the launcher shows the way
//! to it and its last result.

use std::path::{Path, PathBuf};

/// The native program's fair benchmark: F10 > "Benchmark: Series S/X
/// profile" plays the advisor's route in a copy of the player's data
/// (`<the profile's folder's parent>\benchmark\<its name>`, the program's
/// `scene/bench.rs`; the player's own files are only read) and leaves its
/// result there. The program starts it itself, so the launcher shows the
/// way to it and its last result.
pub fn native_fair_file(player_data: &Path) -> Option<PathBuf> {
    Some(
        player_data
            .parent()?
            .join("benchmark")
            .join(player_data.file_name()?)
            .join("benchmark.txt"),
    )
}

/// A native fair run's result.
#[derive(Clone, Debug, PartialEq)]
pub struct NativeFair {
    /// `Series S` or `Series X`.
    pub console: String,
    pub fps: f64,
    /// 99 of 100 frames within this.
    pub p99_ms: f64,
    pub longest_ms: f64,
}

/// Its line: `# fair test, Series X: 41.5 fps, 99 of 100 frames within
/// 31.2 ms, the longest 48.0 ms` (`None` for a run that was cancelled or
/// had too few frames).
pub fn native_fair_of(text: &str) -> Option<NativeFair> {
    let line = text.lines().find_map(|l| l.strip_prefix("# fair test, "))?;
    let (console, rest) = line.split_once(": ")?;
    let number = |after: &str, unit: &str| -> Option<f64> {
        let at = rest.find(after)? + after.len();
        rest[at..].split(unit).next()?.trim().parse().ok()
    };
    Some(NativeFair {
        console: console.trim().to_string(),
        fps: rest.split(" fps").next()?.trim().parse().ok()?,
        p99_ms: number("within ", " ms")?,
        longest_ms: number("the longest ", " ms")?,
    })
}

/// The last native fair result of this player, with the file's time.
pub fn native_fair(player_data: &Path) -> Option<(NativeFair, std::time::SystemTime)> {
    let file = native_fair_file(player_data)?;
    let when = std::fs::metadata(&file).and_then(|m| m.modified()).ok()?;
    Some((native_fair_of(&std::fs::read_to_string(&file).ok()?)?, when))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    #[test]
    fn the_native_fair_result_is_read_from_its_copy() {
        let text = "# fair test, Series X: 41.5 fps, 99 of 100 frames within 31.2 ms, the longest 48.0 ms\n# workload: 3 stops\n";
        assert_eq!(
            native_fair_of(text),
            Some(NativeFair {
                console: "Series X".into(),
                fps: 41.5,
                p99_ms: 31.2,
                longest_ms: 48.0
            })
        );
        assert_eq!(native_fair_of("# cancelled\n"), None);
        let data = test_dir("native-fair").join("data").join("title");
        assert_eq!(
            native_fair_file(&data),
            Some(
                data.parent()
                    .unwrap()
                    .join("benchmark")
                    .join("title")
                    .join("benchmark.txt")
            )
        );
        let file = native_fair_file(&data).unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, text).unwrap();
        assert_eq!(native_fair(&data).unwrap().0.console, "Series X");
    }
}
