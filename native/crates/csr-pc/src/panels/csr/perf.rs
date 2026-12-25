//! F9 in csr's look (the larp performance panel, `larp-gpu` `overlay/perf.rs`): F9 goes through
//! small (one line: the rate, with frame generation the rate shown, the frame time and the 1 %
//! low), medium (this panel) and off; Shift+F9 goes back. The medium panel: the rate and the frame
//! time of the last second large (the rate frame generation presents at in brackets), a graph of
//! the last frames with the frame-time targets dashed, the last minute's 1 % and 0.1 % lows and
//! longest frame on one row, the CPU, its use and the card by name, the render and output sizes,
//! how busy the card is and what limits the rate, the process's and the PC's memory, the card's
//! memory by what it holds (at most 8 rows, the rest in one: build 152 "F9 pools cap"),
//! the pad's battery, the pipelines made and being made, and the gates' line.
//!
//! The engine's panels thread asks for it twice a second while it shows (`super::super::Panels`);
//! nothing here runs on the renderer's threads. Where the engine knows nothing of a figure the
//! row is left out, never guessed.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use super::super::Pane;
use super::super::figures::Figures;
use super::ui::{grid, text};
use super::{Band, Panel, Place, Row, Span, Tone};
use crate::render;

use csr_core::i18n;

/// The size F9 starts at (`CSR_PERF_OVERLAY`, else the larp name `LARP_PERF_OVERLAY`): 0 off,
/// 1 small, 2 medium; none when neither is set (the engine's own variable then counts).
pub(crate) fn start_size() -> Option<u8> {
    let said = std::env::var("CSR_PERF_OVERLAY").or_else(|_| std::env::var("LARP_PERF_OVERLAY")).ok()?;
    Some(match said.trim().to_ascii_lowercase().as_str() {
        "" | "0" | "off" => 0,
        "mini" | "small" | "simple" => 1,
        _ => 2,
    })
}

/// The size before `now` (Shift+F9): medium, small, off, medium again.
pub(crate) fn back(now: u8) -> u8 {
    (now + 2) % 3
}

/// The pad and its battery for the PAD row: `MAX` for no pad; else the percent in the low byte
/// (255: the pad does not say), the power above it (1 battery, 2 charging, 3 full, 4 wired), the
/// kind above that (1 Xbox, 2 PlayStation, 3 other) and 1 << 16 for a level XInput only guesses.
/// The medium panel sets it from `csr_input::battery` each time it is painted ([`set_pad`]).
static PAD_STATE: AtomicU32 = AtomicU32::new(u32::MAX);

pub(crate) fn set_pad(value: u32) {
    PAD_STATE.store(value, Ordering::Relaxed);
}

/// The PAD row's text and tone; `None` with no pad.
fn pad_line(v: u32) -> Option<(String, Tone)> {
    if v == u32::MAX {
        return None;
    }
    let kind = match (v >> 12) & 0xF {
        1 => "XBOX",
        2 => "PS",
        _ => "PAD",
    };
    let percent = v & 0xFF;
    let power = (v >> 8) & 0xF;
    let mut text = kind.to_owned();
    if percent <= 100 {
        text.push_str(&format!(" {}{percent}%", if v & 1 << 16 != 0 { "~" } else { "" }));
    }
    match power {
        2 => text.push_str(" CHG"),
        3 => text.push_str(" FULL"),
        4 => text.push_str(" WIRED"),
        _ => {}
    }
    let tone = match (percent, power) {
        (0..=15, 1) => Tone::Rgb([235, 96, 96]),
        (16..=30, 1) => Tone::Later,
        (_, 2..=4) => Tone::Rgb(GENERATED),
        _ => Tone::Value,
    };
    Some((text, tone))
}

/// Frame times (ms) of the 1 % low, the 0.1 % low and the longest frame: the mean of the
/// slowest hundredth and thousandth of the frames (at least one frame each); none under 100.
pub(crate) fn frame_lows(times: &[f32]) -> Option<[f32; 3]> {
    let count = times.len();
    if count < 100 {
        return None;
    }
    let mut samples = times.to_vec();
    let one = count.div_ceil(100);
    let tenth = count.div_ceil(1000);
    let descending = |a: &f32, b: &f32| b.total_cmp(a);
    samples.select_nth_unstable_by(one - 1, descending);
    let tail = &mut samples[..one];
    tail.sort_unstable_by(descending);
    Some([tail.iter().sum::<f32>() / one as f32, tail[..tenth].iter().sum::<f32>() / tenth as f32, tail[0]])
}

/// What holds the frame rate back: the cap when the rate is within 3 % of it, the card when it
/// was busy 90 % of the time or more, else the CPU side. `None` while the card's share is not
/// known.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Limit {
    Cap(u32),
    Gpu(f32),
    Game,
}

pub(super) fn limit(fps: f32, cap: u32, busy: Option<f32>) -> Option<Limit> {
    if cap > 0 && fps >= cap as f32 * 0.97 {
        return Some(Limit::Cap(cap));
    }
    let busy = busy?;
    Some(if busy >= 90.0 { Limit::Gpu(busy) } else { Limit::Game })
}

/// The integrity line's level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Green,
    Red,
}

/// The line from the draws left out in the last counted second (G1: a draw whose pipeline is
/// not made yet is not drawn); `None` before the first count. The engine counts no G2-G4 yet,
/// and the line says so rather than calling them met.
fn integrity(g1: Option<u64>) -> (Level, &'static str) {
    match g1 {
        None => (Level::Green, "perf.integrity.why.waiting"),
        Some(0) => (Level::Green, "perf.integrity.why.g1_only"),
        Some(_) => (Level::Red, "perf.integrity.why.g1"),
    }
}

/// The graph's dashed lines: a frame's time at 30 fps always, at 60 fps when the cap is 60 or
/// more (or none), and at the cap's own when it is another; each as a height of the graph whose
/// top is `top` ms, the cap's in the panel's green and the others dim.
fn target_lines(cap: u32, top: f32) -> Vec<(u8, [u8; 3])> {
    const OTHER: [u8; 3] = [92, 104, 124];
    let mut rates = vec![30];
    if cap == 0 || cap >= 60 {
        rates.push(60);
    }
    if cap > 0 && !rates.contains(&cap) {
        rates.push(cap);
    }
    rates
        .into_iter()
        .map(|rate| {
            let ms = 1000.0 / rate as f32;
            ((ms / top * 255.0).clamp(0.0, 255.0) as u8, if rate == cap { GENERATED } else { OTHER })
        })
        .collect()
}

/// `text` kept to `room` characters: whole words, never a word cut through, else a hard cut
/// ending in `~`.
fn cut_at_word(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_owned();
    }
    let cut: String = text.chars().take(room).collect();
    if text.chars().nth(room) == Some(' ') {
        return cut.trim_end().to_owned();
    }
    match cut.rsplit_once(' ') {
        Some((head, _)) if !head.trim().is_empty() => head.trim_end().to_owned(),
        _ => cut.chars().take(room.saturating_sub(1)).chain(std::iter::once('~')).collect(),
    }
}

/// The resolution rows: the size the engine renders at with its share of the output's width,
/// and the output's size and range.
fn resolution_rows(render: Option<[u32; 2]>, output: [u32; 2], hdr: bool) -> Vec<(&'static str, String)> {
    let mut rows = Vec::new();
    if let Some(render) = render {
        let share = (render[0] * 100).checked_div(output[0]).map_or_else(String::new, |p| format!(" ({p}%)"));
        rows.push(("Render", format!("{}x{}{share}", render[0], render[1])));
    }
    rows.push(("Output", format!("{}x{} {}", output[0], output[1], if hdr { "HDR10" } else { "SDR" })));
    rows
}

/// The panel's width in characters with English labels: its values are laid against it, and
/// [`Panel::fit`] widens it when a translated label needs more.
const COLUMNS: u16 = 30;
/// The frames the graph has bars for at a panel `columns` wide.
fn graph(columns: u16) -> usize {
    usize::from(columns) * 4
}
/// The most pool rows the memory block has; the rest go into one "N more" row.
const POOL_ROWS_MOST: usize = 8;
/// A part with less than this on the card has no row of its own.
const ROW_LEAST: u64 = 64 << 20;
/// The rate frame generation presents at, the cap's line and what is well.
const GENERATED: [u8; 3] = [132, 204, 148];
const FREE: [u8; 3] = [112, 132, 162];
const OTHER: [u8; 3] = [136, 140, 150];
const UNNAMED: [u8; 3] = [84, 92, 110];

fn span(column: u16, text: impl Into<String>, tone: Tone) -> Span {
    Span { column, text: text.into(), tone }
}

/// A span that ends at the panel's right edge.
fn right(text: impl Into<String>, tone: Tone) -> Span {
    let text = text.into();
    span(COLUMNS.saturating_sub(i18n::display_width(&text) as u16), text, tone)
}

/// A row of a label at the left and its value at the right.
fn line(label: &str, value: impl Into<String>, tone: Tone) -> Row {
    Row { band: Band::Plain, spans: vec![span(0, label, Tone::Dim), right(value, tone)] }
}

/// `text` cut to the room a value has beside a label of `label` characters.
fn fit(text: &str, label: usize) -> String {
    let room = usize::from(COLUMNS).saturating_sub(label + 1);
    if text.chars().count() <= room { text.to_owned() } else { text.chars().take(room.saturating_sub(1)).chain(std::iter::once('~')).collect() }
}

/// The last minute's lows on one row: "1%", "0.1%" (as rates) and the longest frame (ms).
fn lows_row(lows: Option<[f32; 3]>) -> Row {
    let rate = |ms: f32| format!("{:.0}", 1000.0 / ms.max(0.001));
    let (a, b, c) = match lows {
        Some([one, tenth, longest]) => (rate(one), rate(tenth), format!("{longest:.0}ms")),
        None => ("-".to_owned(), "-".to_owned(), "-".to_owned()),
    };
    Row {
        band: Band::Plain,
        spans: vec![
            span(0, "1%", Tone::Dim),
            span(3, a, Tone::Value),
            span(9, "0.1%", Tone::Dim),
            span(14, b, Tone::Value),
            span(20, "max", Tone::Dim),
            right(c, Tone::Value),
        ],
    }
}

/// The pool rows (`parts`, largest first, each of [`ROW_LEAST`] or more) of at most `most`, and
/// what is left of them with the `small` ones as one row: "N more" when pools were cut off, else
/// "the smaller ones". (The full panel grew taller than a 1080-line screen; larp build 152.)
fn capped_pools(mut parts: Vec<(&str, u64, [u8; 3])>, small: u64, most: usize) -> (Vec<(&str, u64, [u8; 3])>, Option<(Option<usize>, u64)>) {
    if parts.len() > most {
        let rest = parts.split_off(most);
        let bytes = rest.iter().map(|p| p.1).sum::<u64>() + small;
        return (parts, Some((Some(rest.len()), bytes)));
    }
    (parts, (small > 0).then_some((None, small)))
}

fn gb(bytes: u64) -> f64 {
    bytes as f64 / f64::from(1u32 << 30)
}

/// A size as the pools' rows give it: GB with a decimal from 1 GB on, else MB.
fn size(bytes: u64) -> String {
    if bytes >= 1 << 30 { format!("{:.1} GB", gb(bytes)) } else { format!("{} MB", bytes >> 20) }
}

/// The card's memory by what it holds: a bar of the parts stacked, largest first, then the
/// memory no part names, on a scale whose width is the larger of `budget` and `used`, with a
/// mark at the budget; then a row for each part of [`ROW_LEAST`] or more (at most
/// [`POOL_ROWS_MOST`]), the rest together in one.
fn memory_rows(rows: &mut Vec<Row>, mut parts: Vec<(&str, u64, [u8; 3])>, named: u64, budget: u64, used: u64) {
    parts.sort_by_key(|&(_, bytes, _)| std::cmp::Reverse(bytes));
    let unnamed = used.saturating_sub(named);
    let scale = budget.max(used).max(named).max(1);
    let share = |bytes: u64| (u128::from(bytes) * u128::from(u16::MAX) / u128::from(scale)) as u16;
    let stacked = parts.iter().map(|&(_, bytes, c)| (share(bytes), c)).chain([(share(unnamed), UNNAMED)]).collect();
    rows.push(Row { band: Band::Meter { parts: stacked, mark: Some(share(budget)), thick: 4 }, spans: Vec::new() });
    if unnamed > 0 {
        let at = parts.iter().position(|p| p.1 < unnamed).unwrap_or(parts.len());
        parts.insert(at, (i18n::text("perf.unnamed_vram"), unnamed, UNNAMED));
    }
    let small: u64 = parts.iter().filter(|p| p.1 < ROW_LEAST).map(|p| p.1).sum();
    parts.retain(|p| p.1 >= ROW_LEAST);
    let (mut parts, rest) = capped_pools(parts, small, POOL_ROWS_MOST);
    let more;
    match rest {
        Some((Some(n), bytes)) => {
            more = i18n::format("perf.more_pools", &[&n]);
            parts.push((more.as_str(), bytes, OTHER));
        }
        Some((None, bytes)) => parts.push((i18n::text("perf.smaller_pools"), bytes, OTHER)),
        None => {}
    }
    for (name, bytes, c) in parts {
        let tone = if c == UNNAMED { Tone::Dim } else { Tone::Rgb(c) };
        rows.push(Row { band: Band::Plain, spans: vec![span(0, name, tone), right(size(bytes), Tone::Text)] });
    }
}

/// The CPU's brand string (CPUID 0x8000_0002..4), without the trademark marks and the words that
/// add nothing in a row.
fn cpu_name() -> &'static str {
    static NAME: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        #[cfg(target_arch = "x86_64")]
        {
            use std::arch::x86_64::__cpuid;
            #[allow(unused_unsafe)]
            // SAFETY: CPUID exists on every x86-64 CPU; leaf 0x8000_0000 says whether the brand leaves do.
            let max = unsafe { __cpuid(0x8000_0000) }.eax;
            if max >= 0x8000_0004 {
                let mut bytes = Vec::with_capacity(48);
                for leaf in 0x8000_0002u32..=0x8000_0004 {
                    #[allow(unused_unsafe)]
                    // SAFETY: as above, a leaf the CPU says it has.
                    let r = unsafe { __cpuid(leaf) };
                    for v in [r.eax, r.ebx, r.ecx, r.edx] {
                        bytes.extend_from_slice(&v.to_le_bytes());
                    }
                }
                let mut s = String::from_utf8_lossy(&bytes).replace('\0', "");
                for mark in ["(R)", "(TM)", "(tm)"] {
                    s = s.replace(mark, "");
                }
                for tail in [" with Radeon", " Processor", " CPU @"] {
                    if let Some(i) = s.find(tail) {
                        s.truncate(i);
                    }
                }
                return s.split_whitespace().filter(|w| !w.ends_with("-Core")).collect::<Vec<_>>().join(" ");
            }
        }
        "-".to_owned()
    })
}

/// This process's resident bytes, and the PC's physical memory in use and in all.
fn resident() -> Option<[u64; 3]> {
    use windows::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut own = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: questions about this process and the system; both structures say how large they are.
    unsafe {
        let mut all: MEMORYSTATUSEX = std::mem::zeroed();
        all.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        let known = K32GetProcessMemoryInfo(windows::Win32::Foundation::HANDLE(GetCurrentProcess()), &mut own, own.cb).as_bool() && GlobalMemoryStatusEx(&mut all) != 0;
        known.then(|| [own.WorkingSetSize as u64, all.ullTotalPhys - all.ullAvailPhys, all.ullTotalPhys])
    }
}

/// What the medium panel shows besides the frames, read on the panels' thread.
#[derive(Clone, Default)]
pub(crate) struct Facts {
    picture: [u32; 2],
    made: render::figures::Made,
    card: Option<[[u64; 2]; 2]>,
    kept: render::figures::Kept,
    pipelines: u64,
    resident: Option<[u64; 3]>,
    gpu: Option<String>,
    warp: String,
    g1: Option<u64>,
    /// Frame generation while it runs (`render::generate`).
    pub(crate) fg: Option<FgNow>,
}

/// Frame generation as F9 shows it (gate G5: the engine's pictures and the generated ones counted apart, the generated
/// ones never shown said): who makes the pictures, which way they are shown and how many each frame becomes; the last
/// second's pictures a second by the receipts of every present (the engine's own, the generated ones shown); and since it
/// began, generated pictures made or due and never shown and presents with no receipt; Intel's swap chain's pacing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct FgNow {
    pub(crate) generator: &'static str,
    pub(crate) way: &'static str,
    pub(crate) times: u32,
    /// The engine's pictures and the generated ones shown a second; none before a second's receipts.
    pub(crate) rates: Option<[f32; 2]>,
    pub(crate) dropped: u64,
    pub(crate) no_receipt: u64,
    /// Intel's swap chain's last 5 s: the longest time between presents (ms) and how many were over 50 ms.
    pub(crate) pacing: Option<(f32, u32)>,
}

/// The way's name as F9 says it.
fn way_name(way: &str) -> &'static str {
    i18n::text(match way {
        "AMD's swap chain" => "perf.fg.way.amd",
        "Intel's swap chain" => "perf.fg.way.intel",
        _ => "perf.fg.way.pacer",
    })
}

/// The frame generation rows (`fg`), under the head: who and how, the last second's split, what was lost, the pacing.
fn fg_rows(rows: &mut Vec<Row>, fg: &FgNow) {
    rows.push(line(i18n::text("perf.fg"), format!("{} {}x, {}", fg.generator, fg.times, way_name(fg.way)), Tone::Rgb(GENERATED)));
    let split = match fg.rates {
        Some([real, generated]) => format!("{real:.0} + {generated:.0} = {:.0}/s", real + generated),
        None => "-".to_owned(),
    };
    rows.push(line(i18n::text("perf.fg.split"), split, Tone::Value));
    let lost = fg.dropped + fg.no_receipt;
    let tone = if lost > 0 { Tone::Fixed } else { Tone::Value };
    rows.push(line(i18n::text("perf.fg.dropped"), i18n::format("perf.fg.dropped_value", &[&fg.dropped, &fg.no_receipt]), tone));
    if let Some((longest, over)) = fg.pacing {
        let tone = if over > 0 { Tone::Fixed } else { Tone::Value };
        rows.push(line(i18n::text("perf.fg.pacing"), i18n::format("perf.fg.pacing_value", &[&format!("{longest:.0}"), &over]), tone));
    }
}

/// The medium panel from the frames of the last minute (`times`, oldest first), `numbers`
/// ([`Figures`], filled by the panels' thread) and `facts`.
fn medium(times: &[f32], numbers: &Figures, facts: &Facts) -> Panel {
    let recent: Vec<f32> = times[times.len().saturating_sub(graph(COLUMNS))..].to_vec();
    let mut head = Vec::new();
    let fps = numbers.frame.map(|ms| 1000.0 / ms.max(0.001));
    if let (Some(fps), Some(ms)) = (fps, numbers.frame) {
        let rate = format!("{fps:.0}");
        let mut after = rate.chars().count() as u16 * 2 + 1;
        head.push(span(0, rate, Tone::Heading));
        if let Some(shown) = numbers.shown {
            let shown = format!("({shown})");
            let width = shown.chars().count() as u16;
            head.push(span(after, shown, Tone::Rgb(GENERATED)));
            after += width + 1;
        }
        head.push(span(after, "fps", Tone::Dim));
        head.push(right(format!("{ms:.1} ms"), Tone::Value));
    } else {
        head.push(span(0, "-", Tone::Dim));
        head.push(span(3, "fps", Tone::Dim));
    }
    let mut rows = vec![Row { band: Band::Head, spans: head }];
    if !facts.warp.is_empty() {
        rows.push(Row { band: Band::Plain, spans: vec![span(0, fit(&facts.warp, 0), Tone::Value)] });
    }
    if let Some(fg) = &facts.fg {
        fg_rows(&mut rows, fg);
    }
    // The frames' times, a bar each, the top the longest (at least 50 ms); one more than half
    // again as long as the median is a hitch.
    let mut sorted = recent.clone();
    sorted.sort_by(f32::total_cmp);
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    let top = recent.iter().copied().fold(0.0f32, f32::max).max(50.0);
    let cap = render::frames::most().unwrap_or(0);
    let bars = recent.iter().map(|&ms| ((ms / top * 255.0).clamp(0.0, 255.0) as u8, if ms > 1.5 * median { Tone::Fixed } else { Tone::Value })).collect();
    rows.push(Row { band: Band::Bars(bars, target_lines(cap, top)), spans: Vec::new() });
    let target = if cap > 0 { cap } else { 30 };
    let frame_word = i18n::text("perf.legend.frame");
    rows.push(Row {
        band: Band::Plain,
        spans: vec![
            span(0, frame_word, Tone::Value),
            span(i18n::display_width(frame_word) as u16 + 2, i18n::text("perf.legend.hitch"), Tone::Fixed),
            right(i18n::format("perf.legend.target", &[&target]), Tone::Rgb(GENERATED)),
        ],
    });
    rows.push(lows_row(frame_lows(times)));
    rows.push(line("CPU", fit(cpu_name(), 3), Tone::Value));
    rows.push(line("CPU use", numbers.processor.map_or_else(|| "-".to_owned(), |[me, pc]| format!("csr {me:.0}%  PC {pc:.0}%")), Tone::Value));
    if let Some(gpu) = &facts.gpu {
        rows.push(line("GPU", cut_at_word(gpu, usize::from(COLUMNS).saturating_sub(4)), Tone::Value));
    }
    for (label, value) in resolution_rows(facts.made.upscaler.map(|(_, drawn)| drawn), facts.picture, facts.made.hdr) {
        rows.push(line(label, value, Tone::Value));
    }
    if let Some(busy) = numbers.card {
        rows.push(line("GPU use", format!("{busy:.0}%"), Tone::Value));
    }
    let (text, tone) = match fps.and_then(|fps| limit(fps, cap, numbers.card)) {
        Some(Limit::Cap(c)) => (i18n::format("perf.limit.cap", &[&c]), Tone::Rgb(GENERATED)),
        Some(Limit::Gpu(b)) => (i18n::format("perf.limit.gpu", &[&format!("{b:.0}")]), Tone::Value),
        Some(Limit::Game) => (i18n::text("perf.limit.game").to_owned(), Tone::Fixed),
        None => ("-".to_owned(), Tone::Dim),
    };
    rows.push(line(i18n::text("perf.limit"), text, tone));
    // The process's committed private memory (labelled Commit: in the PC's memory or not), then
    // what of it is resident and the PC's own.
    if let Some([commit, _]) = numbers.memory {
        rows.push(line("Commit", format!("{:.1} GB", gb(commit)), Tone::Value));
    }
    if let Some([own, used, total]) = facts.resident {
        rows.push(line("RAM", format!("csr {:.1}  PC {:.1}/{:.0} GB", gb(own), gb(used), gb(total)), Tone::Value));
    }
    if let Some([[used, budget], [shared, shared_budget]]) = facts.card {
        let over = |used: u64, budget: u64| if used > budget { Tone::Fixed } else { Tone::Value };
        rows.push(line("VRAM", format!("{:.1} / {:.1} GB", gb(used), gb(budget)), over(used, budget)));
        let k = &facts.kept;
        let mut parts: Vec<(&str, u64, [u8; 3])> = vec![("files' textures", k.files, [86, 156, 255]), ("drawn textures", k.drawn, [255, 146, 72]), ("buffers", k.buffers, [184, 124, 255])];
        parts.retain(|p| p.1 > 0);
        if k.free > 0 {
            parts.push((i18n::text("perf.heaps_free"), k.free, FREE));
        }
        let named = parts.iter().map(|p| p.1).sum();
        memory_rows(&mut rows, parts, named, budget, used);
        if shared >= 1 << 29 {
            rows.push(line(i18n::text("perf.shared"), format!("{:.1} / {:.1} GB", gb(shared), gb(shared_budget)), over(shared, shared_budget)));
        }
    }
    if let Some((text, tone)) = pad_line(PAD_STATE.load(Ordering::Relaxed)) {
        rows.push(line("PAD", text, tone));
    }
    rows.push(line(i18n::text("perf.pipelines"), facts.pipelines.to_string(), Tone::Value));
    if numbers.waiting > 0 {
        rows.push(line(i18n::text("perf.compiling"), numbers.waiting.to_string(), Tone::Fixed));
    }
    let (level, why) = integrity(facts.g1);
    let (word, tone) = match level {
        Level::Green => ("perf.integrity.ok", Tone::Rgb(GENERATED)),
        Level::Red => ("perf.integrity.fail", Tone::Rgb([235, 96, 96])),
    };
    let detail = facts.g1.map_or_else(|| "-".to_owned(), |g1| format!("G1 {g1}"));
    rows.push(line(i18n::text("perf.integrity"), format!("{}  {detail}", i18n::text(word)), tone));
    rows.push(Row { band: Band::Plain, spans: vec![span(0, fit(i18n::text(why), 0), Tone::Dim)] });
    Panel { columns: COLUMNS, rows }
}

/// What the small panel shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Snapshot {
    pub(crate) fps: f32,
    /// The rate the window shows at, while frame generation makes some.
    pub(crate) shown: Option<u32>,
    pub(crate) frame_ms: f32,
    pub(crate) low1_fps: Option<f32>,
}

/// F9 while it shows, kept on the panels' thread.
#[derive(Default)]
pub(crate) struct Perf {
    /// The widest the medium panel was made while it shows: it does not narrow again as a row
    /// comes and goes, which would move every value.
    columns: u16,
    /// The draws left out so far at the last count, and when; and the last second's.
    late: Option<(Instant, u64)>,
    g1: Option<u64>,
    /// What was painted last and how it came out.
    before: Option<(Painted, [u32; 2], u32, Arc<Pane>)>,
    /// Frame generation's counts at the last readings (the oldest about a second back), at its start, and as it stands.
    fg_counts: VecDeque<(Instant, render::generate::Figures)>,
    fg_began: Option<render::generate::Figures>,
    fg: Option<FgNow>,
}

#[derive(Clone, PartialEq)]
enum Painted {
    Small(Snapshot),
    Medium(Panel),
}

/// How large the panels are drawn: one at 1080 lines, times the player's panel scale.
fn scale_for(height: u32) -> f32 {
    (height as f32 / 1080.0).max(0.5) * crate::settings::panel_scale()
}

impl Perf {
    /// Frame generation read anew (the panels' thread, at each figures' turn): [`FgNow`] from `render::generate`'s
    /// receipts, none while it makes no pictures.
    pub(in crate::panels) fn frame_generation(&mut self, now: Instant) {
        let (running, counts) = render::generate::figures();
        let Some(running) = running else {
            (self.fg, self.fg_began) = (None, None);
            self.fg_counts.clear();
            return;
        };
        let began = *self.fg_began.get_or_insert(counts);
        self.fg_counts.push_back((now, counts));
        while self.fg_counts.len() > 2 && now.saturating_duration_since(self.fg_counts[1].0) >= Duration::from_secs(1) {
            self.fg_counts.pop_front();
        }
        let (then, was) = self.fg_counts[0];
        let seconds = now.saturating_duration_since(then).as_secs_f32();
        let rates = (seconds >= 0.4).then(|| {
            let a_second = |now: u64, was: u64| now.saturating_sub(was) as f32 / seconds;
            [a_second(counts.real, was.real), a_second(counts.shown_generated, was.shown_generated)]
        });
        let pacing = render::xefg::meter().map(|m| (m.longest_ms, m.over_50));
        self.fg = Some(fg_now(running, rates, counts, began, pacing));
    }

    /// The pictures shown a second with frame generation, by its receipts; none while it makes none or before a second's.
    pub(in crate::panels) fn shown(&self) -> Option<u32> {
        let [real, generated] = self.fg?.rates?;
        (real + generated > 0.0).then(|| (real + generated).round() as u32)
    }

    /// F9's panel for a picture of `picture`: medium (`all`) or small. None while the fonts are
    /// not read yet, or where it does not fit: the engine's own panel stands in.
    pub(in crate::panels) fn pane(&mut self, numbers: &Figures, all: bool, picture: [u32; 2], now: Instant) -> Option<Arc<Pane>> {
        let fonts = text::ready()?;
        let percent = (crate::settings::panel_scale() * 100.0).round() as u32;
        let times = render::frames::last_minute();
        let painted = if all {
            // The PAD row: the pad and its battery (looked at anew every five seconds at most).
            set_pad(csr_input::battery::now());
            let counted = render::figures::counted();
            match self.late {
                Some((at, late)) if now.saturating_duration_since(at) >= Duration::from_millis(950) => {
                    self.g1 = Some(counted.late.saturating_sub(late));
                    self.late = Some((now, counted.late));
                }
                None => self.late = Some((now, counted.late)),
                _ => {}
            }
            let facts = Facts {
                picture,
                made: render::figures::made(picture),
                card: render::figures::memory(),
                kept: render::figures::kept(),
                pipelines: counted.pipelines,
                resident: resident(),
                gpu: render::figures::card_name(),
                warp: render::warp::status(),
                g1: self.g1,
                fg: self.fg,
            };
            let least = self.columns.max(COLUMNS);
            let panel = medium(&times, numbers, &facts).fit(least);
            self.columns = panel.columns;
            Painted::Medium(panel)
        } else {
            self.columns = 0;
            let ms = numbers.frame?;
            let low1 = frame_lows(&times).map(|l| 1000.0 / l[0].max(0.001));
            Painted::Small(Snapshot { fps: 1000.0 / ms.max(0.001), shown: numbers.shown, frame_ms: ms, low1_fps: low1 })
        };
        if let Some((was, over, at, pane)) = &self.before
            && (was, over, at) == (&painted, &picture, &percent)
        {
            return Some(pane.clone());
        }
        let [width, height] = picture;
        let (w, h, pixels) = match &painted {
            Painted::Medium(panel) => {
                let k = grid::scale(panel, Place::Corner, (width, height), 0.75 * scale_for(height))?;
                grid::raster(panel, Place::Corner, k, fonts)
            }
            Painted::Small(s) => {
                let look = super::super::overlay::small_look();
                super::small::paint(s, height, scale_for(height), look, fonts)
            }
        };
        if w == 0 || h == 0 || w > width || h > height {
            return None;
        }
        let margin = (14 * height).div_ceil(941);
        let free = [width - w, height - h];
        let [right, bottom] = super::super::overlay::small_look().corner.unwrap_or([!crate::settings::panel_left(), false]);
        let edge = |far: bool, free: u32| if far { free.saturating_sub(margin) } else { margin.min(free) };
        let at = [edge(right, free[0]), edge(bottom, free[1])];
        let pane = Arc::new(Pane { at, size: [w, h], texels: super::texels(&pixels) });
        self.before = Some((painted, picture, percent, pane.clone()));
        Some(pane)
    }
}

/// [`FgNow`] from what `render::generate` says: what runs, the last second's rates, the counts now and at its start.
fn fg_now(running: render::generate::Running, rates: Option<[f32; 2]>, now: render::generate::Figures, began: render::generate::Figures, pacing: Option<(f32, u32)>) -> FgNow {
    FgNow {
        generator: running.generator,
        way: running.way,
        times: running.times,
        rates,
        dropped: now.dropped_generated.saturating_sub(began.dropped_generated),
        no_receipt: now.no_receipt.saturating_sub(began.no_receipt),
        pacing,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn the_vram_parts_take_one_row_each_under_one_bar_at_most_eight() {
        const MB: u64 = 1 << 20;
        let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l", "m", "free"];
        let parts = names.iter().enumerate().map(|(i, &n)| (n, (100 + i as u64) * MB, [i as u8, 0, 0])).collect();
        let named: u64 = (0..14).map(|i| (100 + i) * MB).sum();
        let mut rows = Vec::new();
        // 14 parts and 200 MB nobody names: the bar, 8 rows and one "7 more" row.
        memory_rows(&mut rows, parts, named, 4096 * MB, named + 200 * MB);
        assert_eq!(rows.len(), 10);
        assert!(matches!(rows[0].band, Band::Meter { thick: 4, .. }));
        assert!(rows[1..].iter().all(|r| r.band == Band::Plain && r.spans.len() == 2));
        assert_eq!(rows[1].spans[1].text, "200 MB");
        let small = vec![("x", 10 * MB, [1, 1, 1]), ("y", 20 * MB, [2, 2, 2]), ("z", 300 * MB, [3, 3, 3])];
        let mut rows = Vec::new();
        memory_rows(&mut rows, small, 330 * MB, 1024 * MB, 330 * MB);
        assert_eq!(rows.len(), 3);
        assert_eq!(rows[2].spans[1].text, "30 MB");
    }

    #[test]
    fn pool_rows_are_capped_and_the_rest_go_in_one_row() {
        let parts: Vec<(&str, u64, [u8; 3])> = (0..10).map(|i| ("p", 100 - i, [0; 3])).collect();
        let (kept, rest) = capped_pools(parts.clone(), 5, 8);
        assert_eq!(kept.len(), 8);
        assert_eq!(rest, Some((Some(2), 92 + 91 + 5)));
        let (kept, rest) = capped_pools(parts[..3].to_vec(), 5, 8);
        assert_eq!((kept.len(), rest), (3, Some((None, 5))));
        assert_eq!(capped_pools(parts[..3].to_vec(), 0, 8).1, None);
    }

    #[test]
    fn the_three_lows_share_one_row_inside_the_panel() {
        let row = lows_row(Some([33.3, 40.0, 125.0]));
        let text: Vec<&str> = row.spans.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(text, ["1%", "30", "0.1%", "25", "max", "125ms"]);
        let ends: Vec<u16> = row.spans.iter().map(|s| s.column + i18n::display_width(&s.text) as u16).collect();
        assert!(*ends.last().unwrap() <= COLUMNS);
        assert!(row.spans.iter().zip(&ends).zip(row.spans.iter().skip(1)).all(|((_, &end), next)| end <= next.column));
        assert_eq!(lows_row(None).spans[1].text, "-");
    }

    #[test]
    fn frame_lows_match_the_sorted_tail_across_cutoffs_and_ties() {
        for n in [0usize, 99, 100, 101, 200, 999, 1000, 1001, 3600] {
            let mut times: Vec<_> = (0..n).map(|i| (i * 37 % 53 + 5) as f32).collect();
            let got = frame_lows(&times);
            if n < 100 {
                assert_eq!(got, None);
                continue;
            }
            times.sort_by(|a, b| b.total_cmp(a));
            let mean = |k: usize| times[..k].iter().sum::<f32>() / k as f32;
            assert_eq!(got, Some([mean(n.div_ceil(100)), mean(n.div_ceil(1000)), times[0]]));
        }
    }

    #[test]
    fn limit_says_cap_then_card_then_the_cpu_side() {
        assert_eq!(limit(29.5, 30, Some(50.0)), Some(Limit::Cap(30)));
        assert_eq!(limit(25.0, 30, Some(97.0)), Some(Limit::Gpu(97.0)));
        assert_eq!(limit(25.0, 0, None), None);
        assert_eq!(limit(25.0, 30, Some(60.0)), Some(Limit::Game));
    }

    #[test]
    fn integrity_counts_g1_and_says_the_rest_is_not_counted() {
        assert_eq!(integrity(None), (Level::Green, "perf.integrity.why.waiting"));
        assert_eq!(integrity(Some(0)), (Level::Green, "perf.integrity.why.g1_only"));
        assert_eq!(integrity(Some(3)).0, Level::Red);
    }

    #[test]
    fn targets_pads_names_and_sizes() {
        let at = |ms: f32| (ms / 50.0 * 255.0) as u8;
        assert_eq!(target_lines(30, 50.0), vec![(at(1000.0 / 30.0), GENERATED)]);
        assert_eq!(target_lines(60, 50.0).len(), 2);
        assert_eq!(target_lines(0, 50.0).len(), 2);
        assert!(pad_line(u32::MAX).is_none());
        assert_eq!(pad_line(65 | 1 << 8 | 1 << 12 | 1 << 16).map(|l| l.0).as_deref(), Some("XBOX ~65%"));
        assert_eq!(pad_line(55 | 2 << 8 | 2 << 12).map(|l| l.0).as_deref(), Some("PS 55% CHG"));
        assert_eq!(cut_at_word("NVIDIA GeForce RTX 4070 Ti SUPER", 26), "NVIDIA GeForce RTX 4070 Ti");
        assert_eq!(cut_at_word("Abcdefghijkl", 6), "Abcde~");
        assert_eq!(resolution_rows(Some([1280, 720]), [1920, 1080], false), vec![("Render", "1280x720 (66%)".to_owned()), ("Output", "1920x1080 SDR".to_owned())]);
        assert_eq!(resolution_rows(None, [2560, 1440], true), vec![("Output", "2560x1440 HDR10".to_owned())]);
        assert_eq!([back(0), back(1), back(2)], [2, 0, 1]);
    }

    /// XeSS 2x by Intel's swap chain: 30 of the engine's pictures and 29 generated ones shown in the last second, one lost.
    pub(crate) fn fg_sample() -> FgNow {
        FgNow { generator: "XeSS", way: "Intel's swap chain", times: 2, rates: Some([30.0, 29.0]), dropped: 1, no_receipt: 0, pacing: Some((41.0, 0)) }
    }

    #[test]
    fn frame_generation_has_its_rows_under_the_head() {
        let times = vec![33.3f32; 600];
        let numbers = Figures::of_frames(&times);
        let facts = Facts { picture: [1920, 1080], fg: Some(fg_sample()), ..Facts::default() };
        let panel = medium(&times, &numbers, &facts).fit(COLUMNS);
        let row = |i: usize| panel.rows[i].spans.iter().map(|s| s.text.clone()).collect::<Vec<_>>();
        assert_eq!(row(1), [i18n::text("perf.fg").to_owned(), format!("XeSS 2x, {}", i18n::text("perf.fg.way.intel"))]);
        assert_eq!(row(2)[1], "30 + 29 = 59/s");
        assert_eq!(row(3)[1], i18n::format("perf.fg.dropped_value", &[&1, &0]));
        assert_eq!(panel.rows[3].spans[1].tone, Tone::Fixed);
        assert!(row(4)[1].contains("41"));
        assert!(matches!(panel.rows[5].band, Band::Bars(..)));
        // Without frame generation none of them.
        let plain = medium(&times, &numbers, &Facts { picture: [1920, 1080], ..Facts::default() });
        assert!(matches!(plain.rows[1].band, Band::Bars(..)));
    }

    #[test]
    fn frame_generation_counts_what_was_lost_since_it_began() {
        use render::generate::Figures as Counts;
        let running = render::generate::Running { generator: "FSR", way: "AMD's swap chain", times: 2 };
        let began = Counts { dropped_generated: 5, no_receipt: 2, ..Counts::default() };
        let now = Counts { real: 900, shown_generated: 890, dropped_generated: 8, no_receipt: 2, ..Counts::default() };
        let fg = fg_now(running, Some([30.0, 30.0]), now, began, None);
        assert_eq!((fg.dropped, fg.no_receipt, fg.times, fg.generator), (3, 0, 2, "FSR"));
        let mut perf = Perf { fg: Some(fg), ..Perf::default() };
        assert_eq!(perf.shown(), Some(60));
        perf.fg = Some(FgNow { rates: None, ..fg });
        assert_eq!(perf.shown(), None);
    }

    #[test]
    fn the_medium_panel_has_its_rows_and_fits_its_width() {
        let times = vec![20.0f32; 600];
        let mut numbers = Figures::of_frames(&times);
        numbers.card = Some(97.0);
        numbers.processor = Some([40.0, 60.0]);
        numbers.memory = Some([6 << 30, 4 << 30]);
        let facts = Facts { picture: [1920, 1080], card: Some([[9 << 30, 10 << 30], [1 << 30, 8 << 30]]), g1: Some(0), ..Facts::default() };
        let panel = medium(&times, &numbers, &facts).fit(COLUMNS);
        let all: Vec<String> = panel.rows.iter().flat_map(|r| r.spans.iter().map(|s| s.text.clone())).collect();
        for said in ["50", "20.0 ms", "Output", "1920x1080 SDR", "97%", "VRAM", "9.0 / 10.0 GB", "1%"] {
            assert!(all.iter().any(|t| t == said), "{said}: {all:?}");
        }
        assert!(matches!(panel.rows[1].band, Band::Bars(..)));
        assert!(panel.columns >= COLUMNS);
    }
}

/// What the review pictures (`super::shots`) draw the medium panel from.
#[cfg(test)]
pub(crate) fn tests_facts(picture: [u32; 2]) -> Facts {
    Facts {
        picture,
        made: render::figures::Made { upscaler: Some(("FSR", [1280, 720])), hdr: false, reflex: 1, rays: true },
        card: Some([[9_200 << 20, 11_800 << 20], [700 << 20, 12 << 30]]),
        kept: render::figures::Kept { files: 4_100 << 20, free: 600 << 20, drawn: 2_300 << 20, buffers: 1_400 << 20 },
        pipelines: 74_512,
        resident: Some([6 << 30, 14 << 30, 24 << 30]),
        gpu: Some("AMD Radeon RX 6700 XT".into()),
        warp: String::new(),
        g1: Some(0),
        fg: None,
    }
}

#[cfg(test)]
pub(crate) fn tests_medium(times: &[f32], numbers: &Figures, facts: &Facts) -> Panel {
    medium(times, numbers, facts)
}
