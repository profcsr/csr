//! Reads the engine's `play.log`: the per-5-second frame statistics, GPU
//! device-removed errors, and shader preparation progress.
//!
//! The lines read look like:
//! `... larp_gpu::host: times between presents over 299 frames: shortest
//! 5.7 ms, median 16.7, 95th percentile 17.9, 99th 26.7, longest 50.6; ...`
//! `... larp_gpu::host: 59.4 fps, 16.8 ms/frame (...), 16 draws/frame; ...`
//!
//! The native program writes the same figures under `csr_gpu::host`, and
//! besides them the gates' line, frame generation's receipts and the
//! compile-only mode's progress ([`super::native::words`]).

use super::native::{self, Receipts};

/// One 5-second window of frame times.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Window {
    frames: u32,
    p99_ms: f32,
    longest_ms: f32,
}

/// What a session's log says about it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// Number of 5-second windows with frame statistics.
    pub windows: usize,
    pub frames: u64,
    /// Average frame rate over the windows (equal-length windows, so the
    /// mean of their rates is the session's rate).
    pub avg_fps: Option<f32>,
    /// 99th percentile frame time: the frame-weighted mean of each window's
    /// own 99th percentile. An approximation, as the log keeps no raw times.
    pub p99_ms: Option<f32>,
    /// `1000 / p99_ms`, the usual "1% low".
    pub low1_fps: Option<f32>,
    /// The single longest frame of the session.
    pub longest_ms: Option<f32>,
    /// The GPU device was removed or hung (DXGI 0x887A0005 / 0x887A0006).
    pub device_removed: bool,
    /// The engine panicked.
    pub panicked: bool,
    /// The first line that told of a crash, trimmed, for display.
    pub crash_line: Option<String>,
    /// The run's most card memory, said as the game ended: `(most MiB,
    /// budget then MiB, looks over the budget, looks)`.
    pub card_memory: Option<(u64, u64, u64, u64)>,
    /// What the program's crash report knows of the crash's place: its
    /// cause and what helps (its `known:` and `what helps:` lines).
    pub known: Option<(String, String)>,
    /// The native program wrote this log.
    pub native: bool,
    /// The gates since the start, from the last gates line: draws and
    /// dispatches left out (G1), structures used early (G2), waits done
    /// without (G3), dispatches cut (G4).
    pub gates: Option<[u64; 4]>,
    /// Frame generation's receipts, summed over the session.
    pub fg: Option<Receipts>,
    /// G6, said by the launcher (not the log): the start used the declared
    /// console preset with no picture-changing option.
    pub preset: Option<bool>,
    /// Windows' Developer Mode was on (the driver's shader cache may be off).
    pub developer_mode: bool,
    /// The native program's card line: whether the processor writes the
    /// card's memory in place (Resizable BAR / Smart Access Memory).
    pub card_writes: Option<bool>,
    /// The time the counted frames took, in seconds: each window's frames
    /// times its `ms/frame` (every frame of the session is in a window).
    pub seconds: Option<f64>,
}

impl Summary {
    pub fn crashed(&self) -> bool {
        self.device_removed || self.panicked
    }

    /// Every gate held for the whole session (`None`: no gates line).
    pub fn gates_held(&self) -> Option<bool> {
        self.all_gates().map(|g| g.iter().all(|n| *n == 0))
    }

    /// G1-G6 since the start (`None`: no gates line): the engine's four
    /// counts, G5 the presents shown with no receipt (frame generation not
    /// counted exactly), G6 1 when the start left the declared preset.
    pub fn all_gates(&self) -> Option<[u64; 6]> {
        let [g1, g2, g3, g4] = self.gates?;
        let g5 = self.fg.map_or(0, |f| f.no_receipt);
        let g6 = u64::from(self.preset == Some(false));
        Some([g1, g2, g3, g4, g5, g6])
    }

    /// The frame rate over every counted frame: all frames over all their
    /// time (not a mean of window rates).
    pub fn counted_fps(&self) -> Option<f64> {
        let secs = self.seconds.filter(|s| *s > 0.0)?;
        (self.frames > 0).then(|| self.frames as f64 / secs)
    }

    /// Pictures shown a second with frame generation, from its receipts:
    /// the counted rate times shown pictures per real one. `None` without
    /// generated pictures.
    pub fn shown_fps(&self) -> Option<f64> {
        let fg = self.fg.filter(|f| f.generated > 0 && f.real > 0)?;
        Some(self.counted_fps()? * (fg.real + fg.generated) as f64 / fg.real as f64)
    }

    /// What only the native program's console output has: a panic, and
    /// the crash report's known cause (its first).
    pub fn add_console(&mut self, text: &str) {
        let mut cause: Option<String> = None;
        for raw in text.lines() {
            let clean = strip_ansi(raw);
            if self.known.is_none() {
                let t = clean.trim();
                if let Some(c) = t.strip_prefix("known: ") {
                    cause = Some(c.trim().to_owned());
                } else if let (Some(help), Some(c)) = (t.strip_prefix("what helps: "), cause.take())
                {
                    self.known = Some((shorten(&c, 300), shorten(help.trim(), 300)));
                }
            }
            if clean.to_ascii_lowercase().contains("panicked at") {
                self.panicked = true;
                if self.crash_line.is_none() {
                    self.crash_line = Some(shorten(strip_prefix(&clean), 160));
                }
                return;
            }
        }
    }
}

const DEVICE_REMOVED: [&str; 7] = [
    native::words::DEVICE_GONE,
    "device removed",
    "device_removed",
    "0x887a0005",
    "0x887a0006",
    "device hung",
    "device instance has been suspended",
];

/// Parses a whole log.
pub fn summarize(text: &str) -> Summary {
    let mut windows: Vec<Window> = Vec::new();
    let mut fps: Vec<f32> = Vec::new();
    let mut seconds = 0.0f64;
    let mut s = Summary::default();
    for raw in text.lines() {
        let clean = strip_ansi(raw);
        let line = clean.as_str();
        if let Some(w) = parse_presents(line) {
            windows.push(w);
        } else if let Some((f, ms)) = parse_fps(line) {
            fps.push(f);
            // (The rate's line follows the times of its window.)
            if let (Some(ms), Some(w)) = (ms, windows.last()) {
                seconds += f64::from(w.frames) * f64::from(ms) / 1000.0;
            }
        } else if let Some((_, total, _)) = native::gates_of(line) {
            s.gates = Some(total);
        } else if let Some(r) = native::receipts_of(line) {
            s.fg.get_or_insert_with(Receipts::default).add(r);
        }
        if !s.native && native::words::HOSTS.iter().any(|h| line.contains(h)) {
            s.native = true;
        }
        if line.contains(native::words::DEVELOPER_MODE) {
            s.developer_mode = true;
        }
        if let Some(w) = crate::system::card_writes_of(line) {
            s.card_writes = Some(w);
        }
        if let Some(m) = native::card_memory_of(line) {
            s.card_memory = Some(m);
        }
        let lower = line.to_ascii_lowercase();
        let removed = DEVICE_REMOVED.iter().any(|m| lower.contains(m));
        let panicked = lower.contains("panicked at");
        if removed {
            s.device_removed = true;
        }
        if panicked {
            s.panicked = true;
        }
        if (removed || panicked) && s.crash_line.is_none() {
            s.crash_line = Some(shorten(strip_prefix(line), 160));
        }
    }
    s.windows = windows.len();
    if seconds > 0.0 {
        s.seconds = Some(seconds);
    }
    s.frames = windows.iter().map(|w| u64::from(w.frames)).sum();
    if !fps.is_empty() {
        s.avg_fps = Some(fps.iter().sum::<f32>() / fps.len() as f32);
    }
    if s.frames > 0 {
        let weighted: f64 = windows
            .iter()
            .map(|w| f64::from(w.p99_ms) * f64::from(w.frames))
            .sum();
        let p99 = (weighted / s.frames as f64) as f32;
        s.p99_ms = Some(p99);
        if p99 > 0.0 {
            s.low1_fps = Some(1000.0 / p99);
        }
        s.longest_ms = windows.iter().map(|w| w.longest_ms).reduce(f32::max);
    }
    s
}

/// Shader preparation progress: `(queued, still being made)`, from the
/// engine's `queued=N` line and the latest `(N being made)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    pub queued: Option<u64>,
    pub remaining: Option<u64>,
    pub done: bool,
    /// The native program's share of the work done, in percent.
    pub percent: Option<f32>,
    /// The native program's `(compiled, of)` pipelines.
    pub made: Option<(u64, u64)>,
    /// The native compile-only run ended with pipelines not compiled.
    pub short: bool,
    /// The native program's `(there, wanted, cannot be)`: pipelines compiled
    /// before this run, of all it wants, and those that cannot be compiled.
    pub there: Option<(u64, u64, u64)>,
    /// A first start with no list of pipelines yet: only compute is compiled.
    pub first_start: bool,
}

impl Progress {
    /// Fraction done in 0..=1, when both numbers are known.
    pub fn fraction(&self) -> Option<f32> {
        if self.done {
            return Some(1.0);
        }
        if let Some(p) = self.percent {
            return Some((p / 100.0).clamp(0.0, 1.0));
        }
        let (q, r) = (self.queued?, self.remaining?);
        if q == 0 {
            return None;
        }
        Some((1.0 - r.min(q) as f32 / q as f32).clamp(0.0, 1.0))
    }

    /// Folds more log text into the progress.
    pub fn feed(&mut self, text: &str) {
        for raw in text.lines() {
            let clean = strip_ansi(raw);
            let line = clean.as_str();
            if line.contains("preload done") || line.contains(native::words::ALL_COMPILED) {
                self.done = true;
            } else if line.contains(native::words::NOT_ALL_COMPILED) {
                self.short = true;
            }
            if let Some((made, of, percent)) = native::progress_of(line) {
                self.made = Some((made, of));
                self.percent = Some(percent);
            }
            // (Said in the progress lines and in the last one.)
            if (line.contains(native::words::PROGRESS)
                || line.contains(native::words::ALL_COMPILED)
                || line.contains(native::words::NOT_ALL_COMPILED))
                && let Some(t) = native::there_of(line)
            {
                self.there = Some(t);
            }
            if line.contains(native::words::NO_LIST_YET) {
                self.first_start = true;
            }
            if line.contains("pipelines: those of")
                && let Some(q) = number_after(line, "queued=")
            {
                self.queued = Some(q as u64);
            }
            if let Some(idx) = line.find(" being made)") {
                let head = &line[..idx];
                let start = head.rfind('(').map(|i| i + 1).unwrap_or(0);
                if let Ok(n) = head[start..].trim().parse::<u64>() {
                    self.remaining = Some(n);
                }
            }
        }
    }
}

fn parse_presents(line: &str) -> Option<Window> {
    let rest =
        &line[line.find("times between presents over ")? + "times between presents over ".len()..];
    let frames = leading_number(rest)? as u32;
    Some(Window {
        frames,
        p99_ms: number_after(rest, "99th ")?,
        longest_ms: number_after(rest, "longest ")?,
    })
}

/// A window's rate line: its frame rate and, when it says so, its `ms/frame`.
fn parse_fps(line: &str) -> Option<(f32, Option<f32>)> {
    let host = std::iter::once("larp_gpu::host: ")
        .chain(native::words::HOSTS)
        .find(|h| line.contains(h))?;
    let rest = &line[line.find(host)? + host.len()..];
    let value = leading_number(rest)?;
    let after = rest.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.');
    let ms = after
        .strip_prefix(" fps,")?
        .split_once(" ms/frame")
        .and_then(|(n, _)| n.trim().parse().ok());
    Some((value, ms))
}

/// Removes terminal colour codes (`ESC [ ... letter`), which the engine
/// may write into its log.
pub(crate) fn strip_ansi(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        if c == '\u{1b}' {
            if chars.next() == Some('[') {
                for d in chars.by_ref() {
                    if d.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// The number right after the first `label` in `s`.
fn number_after(s: &str, label: &str) -> Option<f32> {
    leading_number(&s[s.find(label)? + label.len()..])
}

fn leading_number(s: &str) -> Option<f32> {
    let s = s.trim_start();
    let end = s
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(s.len());
    s[..end].parse().ok()
}

/// Drops the timestamp and level so a line reads well in the UI.
fn strip_prefix(line: &str) -> &str {
    for level in [" ERROR ", " WARN ", " INFO ", " DEBUG "] {
        if let Some(i) = line.find(level) {
            return line[i + level.len()..].trim();
        }
    }
    line.trim()
}

fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max).collect();
        out.push('…');
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = "\
2026-01-01T10:00:00.000000Z  INFO larp_gpu::host: times between presents over 299 frames: shortest 5.7 ms, median 16.7, 95th percentile 17.9, 99th 26.7, longest 50.6; change from one to the next: median 0.5 ms, 95th percentile 8.6, largest 38.9
2026-01-01T10:00:00.000100Z  INFO larp_gpu::host: 59.4 fps, 16.8 ms/frame (0.4 ms preparing: copies 0.0 ms 0.2 MB), 16 draws/frame; dropped per frame: 0 without a host pipeline (0 being made)
2026-01-01T10:00:05.000000Z  INFO larp_gpu::host: times between presents over 101 frames: shortest 6.0 ms, median 33.3, 95th percentile 40.0, 99th 80.0, longest 210.5; change from one to the next: median 0.5 ms, 95th percentile 8.6, largest 180.0
2026-01-01T10:00:05.000100Z  INFO larp_gpu::host: 20.2 fps, 49.5 ms/frame (0.4 ms preparing), 16 draws/frame; dropped per frame: 0 without a host pipeline (0 being made)
";

    #[test]
    fn summary_from_sample_lines() {
        let s = summarize(SAMPLE);
        assert_eq!(s.windows, 2);
        assert_eq!(s.frames, 400);
        assert!((s.avg_fps.unwrap() - 39.8).abs() < 0.01);
        // (26.7 * 299 + 80.0 * 101) / 400
        let p99 = (26.7 * 299.0 + 80.0 * 101.0) / 400.0;
        assert!((s.p99_ms.unwrap() - p99).abs() < 0.01);
        assert!((s.low1_fps.unwrap() - 1000.0 / p99).abs() < 0.01);
        assert_eq!(s.longest_ms, Some(210.5));
        assert!(!s.crashed());
        assert_eq!(s.crash_line, None);
        // Every counted frame over all their time: 400 frames in
        // 299 * 16.8 + 101 * 49.5 ms (not the mean of the two rates).
        let secs = (299.0 * 16.8 + 101.0 * 49.5) / 1000.0;
        assert!((s.seconds.unwrap() - secs).abs() < 1e-3);
        assert!((s.counted_fps().unwrap() - 400.0 / secs).abs() < 1e-3);
        assert_eq!(s.shown_fps(), None, "no frame generation");
    }

    #[test]
    fn coloured_lines_are_read() {
        let line = "2026-01-01T10:00:00Z \u{1b}[32m INFO\u{1b}[0m \u{1b}[2mlarp_gpu::host\u{1b}[0m\u{1b}[2m:\u{1b}[0m 30.0 fps, 33.3 ms/frame (x), 1 draws/frame";
        assert_eq!(summarize(line).avg_fps, Some(30.0));
        let removed = "2026-01-01T10:00:00Z \u{1b}[33m WARN\u{1b}[0m host buffers: no upload buffer \u{1b}[3merror\u{1b}[0m=The GPU device instance has been suspended.";
        assert!(summarize(removed).device_removed);
    }

    #[test]
    fn empty_log_has_no_numbers() {
        let s = summarize("nothing here\n");
        assert_eq!(s, Summary::default());
    }

    #[test]
    fn device_removed_is_detected() {
        for line in [
            "2026-01-01T10:00:00Z ERROR larp_gpu::host: present failed: 0x887A0006 (DXGI_ERROR_DEVICE_HUNG)",
            "2026-01-01T10:00:00Z ERROR larp_gpu::host: GetDeviceRemovedReason 0x887a0005",
            "2026-01-01T10:00:00Z ERROR larp_gpu: Device removed while recording",
        ] {
            let s = summarize(&format!("{SAMPLE}{line}\n"));
            assert!(s.device_removed, "{line}");
            assert!(s.crash_line.as_deref().unwrap().starts_with("larp_gpu"));
            assert_eq!(s.windows, 2);
        }
        let s = summarize("thread 'main' panicked at src/x.rs:1:1:\nboom\n");
        assert!(s.panicked && !s.device_removed);
    }

    const NATIVE: &str = "\
2026-12-24T10:00:00.000000Z  WARN csr_pc::render::driver: PC renderer: Windows Developer Mode is on: it lets programs turn the driver shader cache off
2026-12-24T10:00:05.000000Z  INFO csr_gpu::host: times between presents over 150 frames: shortest 30.0 ms, median 33.3, 95th percentile 34.0, 99th 40.0, longest 60.0
2026-12-24T10:00:05.000100Z  INFO csr_gpu::host: 30.0 fps, 33.3 ms/frame, 5123 draws/frame
2026-12-24T10:00:05.000200Z  INFO csr_pc::render::gates: runtime gates over 150 frames: G1 0, G2 0, G3 0, G4 0 (since the start G1 0, G2 0, G3 0, G4 0); G1 draws and dispatches left out 0
2026-12-24T10:00:05.000300Z  INFO csr_pc::render::fgskip: FGASSOC_SUMMARY presents=150 with_inputs=150 generated=150 not_generated=0 no_pass=0 submitted_after_present=0 overwritten=0 recorded=150 submitted=150 main=150 other_queue=0; shown: real=150 shown_generated=148 dropped_generated=2 no_receipt=0
2026-12-24T10:00:10.000000Z  INFO csr_pc::render::gates: runtime gates over 150 frames: G1 2, G2 0, G3 0, G4 0 (since the start G1 2, G2 0, G3 0, G4 0); G1 draws and dispatches left out 2
2026-12-24T10:00:10.000300Z  INFO csr_pc::render::fgskip: FGASSOC_SUMMARY presents=150 with_inputs=150 generated=150 not_generated=0 no_pass=0 submitted_after_present=0 overwritten=0 recorded=150 submitted=150 main=150 other_queue=0; shown: real=150 shown_generated=150 dropped_generated=0 no_receipt=1
";

    #[test]
    fn the_native_programs_log_is_read() {
        let s = summarize(NATIVE);
        assert!(s.native && s.developer_mode);
        assert_eq!((s.windows, s.frames, s.avg_fps), (1, 150, Some(30.0)));
        assert_eq!(s.gates, Some([2, 0, 0, 0]));
        assert_eq!(s.gates_held(), Some(false));
        let fg = s.fg.unwrap();
        assert_eq!(
            (fg.real, fg.generated, fg.dropped, fg.no_receipt),
            (300, 298, 2, 1)
        );
        let counted = 150.0 / (150.0 * 0.0333);
        assert!((s.counted_fps().unwrap() - counted).abs() < 1e-3);
        assert!((s.shown_fps().unwrap() - counted * 598.0 / 300.0).abs() < 1e-3);
        assert!(!s.crashed());
        let gone = format!(
            "{NATIVE}2026-12-24T10:00:11Z ERROR csr_pc::render::submit: PC renderer: the card's device is gone: nothing that was sent to it comes back\n"
        );
        let s = summarize(&gone);
        assert!(s.device_removed && s.crash_line.unwrap().contains("device is gone"));
        // A panic is only in the console output.
        let mut s = summarize(NATIVE);
        s.add_console("\u{1b}[31mthread 'main' panicked at crates\\x.rs:1:1:\u{1b}[0m\nboom\n");
        assert_eq!(s.known, None);
        assert!(s.panicked && s.crashed());
        // Larp's log has none of these.
        let l = summarize(SAMPLE);
        assert!(!l.native && l.gates.is_none() && l.fg.is_none() && !l.developer_mode);
    }

    #[test]
    fn the_runs_most_card_memory_is_read() {
        let s = summarize(
            "2026-12-25T10:00:00Z  INFO csr_pc::render::vram_peak: PC renderer: card memory at the most: 11500 MiB of a 11200 MiB budget (the least budget 10800 MiB), over the budget in 1 of 3 looks\n",
        );
        assert_eq!(s.card_memory, Some((11500, 11200, 1, 3)));
        assert_eq!(
            summarize("card memory at the most: 5 MiB\n").card_memory,
            None
        );
    }

    #[test]
    fn the_crash_reports_known_cause_is_read_from_the_console() {
        let mut s = Summary::default();
        s.add_console(
            "unhandled exception 0x80000003 at title+0x1330a44\n  rax 0x0\n  known: an archive file of the game is damaged\n  what helps: check the game's files\n  #0  title+0x1330a44\n  known: another\n  what helps: no\n",
        );
        assert_eq!(
            s.known,
            Some((
                "an archive file of the game is damaged".into(),
                "check the game's files".into()
            ))
        );
        // A "what helps" with no cause before it is none.
        let mut s = Summary::default();
        s.add_console("  what helps: x\n");
        assert_eq!(s.known, None);
    }

    #[test]
    fn native_compile_progress() {
        let mut p = Progress::default();
        p.feed("2026-12-24T10:00:00Z  INFO csr_pc::render::prepare: PC renderer: compiling before play: 300 of 1200 compiled in 0.5 minutes, 40 % of the work (1 ms expected, 1 on 10 threads), 0 of 1200 were there, 0 cannot be; kept");
        assert_eq!(p.made, Some((300, 1200)));
        assert!((p.fraction().unwrap() - 0.4).abs() < 1e-6);
        assert!(!p.done);
        p.feed("x INFO csr_pc::render::prepare: PC renderer: not every pipeline is compiled: 900 of 1200 compiled");
        assert!(p.short && !p.done);
        p.feed("x INFO csr_pc::render::prepare: PC renderer: every pipeline is compiled and there is nothing else to do: 1200 of 1200");
        assert!(p.done);
        assert_eq!(p.fraction(), Some(1.0));
        assert_eq!(p.there, Some((0, 1200, 0)));
        assert!(!p.first_start);
    }

    #[test]
    fn native_compile_counts_what_was_there() {
        let mut p = Progress::default();
        p.feed("2026-12-25T02:00:00Z  INFO csr_pc::render::prepare: PC renderer: compiling before play: 5 of 400 compiled in 0.2 minutes, 1 % of the work (10 ms expected, 9 on 10 threads), 69600 of 70000 were there, 2 cannot be; 69605 kept; the first that cannot be: x");
        assert_eq!(p.made, Some((5, 400)));
        assert_eq!(p.there, Some((69600, 70000, 2)));
        p.feed("x INFO csr_pc::render::prepare: PC renderer: no list of the engine's pipelines is there yet: the 900 of compute programs are compiled, which need none");
        p.feed("x INFO csr_pc::render::prepare: PC renderer: not every pipeline is compiled: 900 of 900 compiled in 1.0 minutes, 100 % of the work (1 ms expected, 1 on 10 threads), 0 of 900 were there, 0 cannot be; 900 kept");
        assert!(p.first_start && p.short && !p.done);
        assert_eq!(p.there, Some((0, 900, 0)));
    }

    #[test]
    fn preload_progress() {
        let mut p = Progress::default();
        assert_eq!(p.fraction(), None);
        p.feed("2026-01-01T00:00:00Z  INFO larp_gpu::pipeline::make: pipelines: those of the title's creations in earlier runs are queued catalog_bytes=1 listed=10 queued=40000 ms=2117");
        p.feed("2026-01-01T00:00:05Z  INFO larp_gpu::host: 30.0 fps, 33.3 ms/frame (8.6 ms preparing), 1 draws/frame; dropped per frame: 0 without a host pipeline (30000 being made), 0 indirect executions");
        assert_eq!(p.queued, Some(40000));
        assert_eq!(p.remaining, Some(30000));
        assert!((p.fraction().unwrap() - 0.25).abs() < 1e-6);
        p.feed("x INFO larp_gpu::pipeline::make: pipelines: preload done, leaving made=40000 blobs_not_written=0");
        assert_eq!(p.fraction(), Some(1.0));
    }
}
