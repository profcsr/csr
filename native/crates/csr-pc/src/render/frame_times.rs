//! csr: `LARP_FRAME_TIMES=<file>`: every time between two of the engine's pictures shown, in microseconds, in the order they happened,
//! one line for each of the log's frame lines (`<unix ms> <us> <us> ...`), appended. For benchmarks that need the frame-by-frame
//! distribution (true 1 % and 0.1 % lows) instead of the log's percentiles; the launcher's frame time reader scores it. Real pictures only:
//! the generated ones between them are not frames of the game's (G5), the log says their rate apart. Off unless set.
//!
//! Lineage: larp (`crates/larp-gpu/src/host.rs` `frame_times_out`, larp-amd picks155x), from tequila 827511da91 (recompdev/tequila),
//! GPL-3.0-or-later; its line format, so one reader serves both.

use std::io::Write;
use std::sync::{Mutex, OnceLock, PoisonError};

/// The file, opened at the first line (`None`: not asked for, or it could not be opened).
static OUT: OnceLock<Option<Mutex<std::fs::File>>> = OnceLock::new();

fn out() -> Option<&'static Mutex<std::fs::File>> {
    OUT.get_or_init(|| {
        let path = std::env::var_os("LARP_FRAME_TIMES").filter(|p| !p.is_empty())?;
        match std::fs::OpenOptions::new().create(true).append(true).open(&path) {
            Ok(file) => {
                tracing::info!("LARP_FRAME_TIMES: every time between two shown frames is written to {}", std::path::Path::new(&path).display());
                Some(Mutex::new(file))
            }
            Err(e) => {
                tracing::warn!("LARP_FRAME_TIMES: {} could not be opened ({e}); frame times are not written", std::path::Path::new(&path).display());
                None
            }
        }
    })
    .as_ref()
}

/// One line: written at `unix_ms`, the intervals `oldest_first`.
fn line(unix_ms: u128, oldest_first: &[u32]) -> String {
    let mut line = unix_ms.to_string();
    for us in oldest_first {
        line.push(' ');
        line.push_str(&us.to_string());
    }
    line.push('\n');
    line
}

/// The intervals since the last line, `newest_first` (as the frame history keeps them). Nothing without `LARP_FRAME_TIMES`.
pub(super) fn written(newest_first: impl Iterator<Item = u32>) {
    let Some(out) = out() else { return };
    let mut times: Vec<u32> = newest_first.collect();
    if times.is_empty() {
        return;
    }
    times.reverse();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis());
    let mut file = out.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = file.write_all(line(now, &times).as_bytes());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_the_time_then_every_interval_oldest_first() {
        assert_eq!(line(1_766_000_000_123, &[16_667, 33_334, 8]), "1766000000123 16667 33334 8\n");
        assert_eq!(line(5, &[]), "5\n");
    }
}
