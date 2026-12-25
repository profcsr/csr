//! What is known of a card that stopped answering: why, and with `HUSTLER_D3D12_DRED=1` the address it could not read, what lies there, and what
//! it was at. (`HUSTLER_D3D12_DRED=faults`: the address alone, which costs next to nothing.)
//!
//! The runtime then keeps the kinds of the commands of each list and how many of them the card has finished, but not whose they are. So each
//! piece of our work has a marker in front of it, and what the markers stand for is kept here: the n-th marker in what the runtime kept of a
//! list is the n-th name of ours. A list is recorded again while the card may still be at what it held before, and the runtime's record is
//! of that one: so the names of its last [`RECORDINGS`] recordings are kept, and those with as many names as the record has markers are told.
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Write;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Instant;

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::recorder::Open;

/// So many names are told of a list that stopped, from the last one before the commands the card was at.
const NAMES: usize = 40;

/// So many recordings of each list have their names kept (Macko's hustler-amd beta 2.1 keeps as many): the memory stays bounded, so many
/// times what one recording's names take, for each list of the pool.
const RECORDINGS: usize = 16;

/// The names of the markers of the last recordings of a list, the newest at the end.
type Recordings = VecDeque<Vec<String>>;

/// The names of the markers of each list, by the list's address, of its last [`RECORDINGS`] recordings.
static LISTS: Mutex<BTreeMap<usize, Recordings>> = Mutex::new(BTreeMap::new());

fn lists() -> MutexGuard<'static, BTreeMap<usize, Recordings>> {
    LISTS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether the runtime keeps the commands. (`super::card` switches it on, before there is a device.)
pub(crate) fn on() -> bool {
    kept()[1]
}

/// Whether it keeps what it can say of an address the card could not read.
pub(crate) fn watched() -> bool {
    kept()[0]
}

fn kept() -> [bool; 2] {
    static KEPT: OnceLock<[bool; 2]> = OnceLock::new();
    // (`0` and the other off words keep it off; after a loss the next start keeps it: `crate::system::safe_start`.)
    *KEPT.get_or_init(|| match crate::system::safe_start::dred_asked() {
        Some(what) => [true, what != "faults"],
        None if crate::system::safe_start::dred_after_loss() => [true, true],
        None => [false; 2],
    })
}

/// Gives a queue or list of ours a name, for what the runtime keeps of a card that stopped (and the debug layer's messages). Once, when it is
/// made: it costs nothing later.
pub(crate) fn name(object: &impl Interface, name: &str) {
    if let Ok(object) = object.cast::<ID3D12Object>() {
        // SAFETY: a live object; the text is copied.
        let _ = unsafe { object.SetName(&windows::core::HSTRING::from(name)) };
    }
}

/// What follows in the list is this.
pub(super) fn mark(open: &mut Open, name: String) {
    // (A text nobody reads, as the runtime wants one: two letters of 16 bits, the second its end.)
    const TEXT: [u16; 2] = [b'.' as u16, 0];
    // SAFETY: a list that is being recorded; the text is copied.
    unsafe { open.list.SetMarker(0, Some(TEXT.as_ptr().cast()), 4) };
    open.crumbs.push(name);
}

/// The list is about to run.
pub(super) fn sent(open: &mut Open) {
    if on() {
        keep(lists().entry(open.list.as_raw() as usize).or_default(), std::mem::take(&mut open.crumbs));
    }
}

/// `names` as the newest recording of a list, the oldest let go past [`RECORDINGS`].
fn keep(kept: &mut Recordings, names: Vec<String>) {
    if kept.len() == RECORDINGS {
        kept.pop_front();
    }
    kept.push_back(names);
}

/// The recordings of `kept` that can be the one the runtime's record `history` is of: those with as many names as it has markers, the newest
/// first, each with how many recordings before the last it was (0: the last), and two with the same names once.
fn of_history<'a>(kept: &'a Recordings, history: &[D3D12_AUTO_BREADCRUMB_OP]) -> Vec<(usize, &'a [String])> {
    let markers = history.iter().filter(|op| **op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER).count();
    let mut fit: Vec<(usize, &[String])> = Vec::new();
    for (back, names) in kept.iter().rev().enumerate().filter(|(_, names)| names.len() == markers) {
        if !fit.iter().any(|(_, seen)| *seen == &names[..]) {
            fit.push((back, names));
        }
    }
    fit
}

/// So many of the recordings that fit a record are told, the newest first.
const TOLD: usize = 3;

/// What the names of the recordings `kept` say of the record `history` the card was at command `done` of.
fn named_at(kept: &Recordings, history: &[D3D12_AUTO_BREADCRUMB_OP], done: usize) -> String {
    match &of_history(kept, history)[..] {
        [] => format!(
            " (none of its last {} recordings has as many names as the record has markers, {}): {}",
            kept.len(),
            history.iter().filter(|op| **op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER).count(),
            at(history, &[], done)
        ),
        [(0, names)] => format!(": {}", at(history, names, done)),
        fit => {
            let mut text = format!(" ({} of its last {} recordings fit, the newest first)", fit.len(), kept.len());
            for (back, names) in fit.iter().take(TOLD) {
                let _ = write!(text, ": {} {}", if *back == 0 { "the last:".to_owned() } else { format!("{back} before the last:") }, at(history, names, done));
            }
            text
        }
    }
}

/// So many of the pipelines that were set in a list for the first time are told of, the last first.
const FIRSTS: usize = 256;
static FIRST: Mutex<VecDeque<(Instant, String)>> = Mutex::new(VecDeque::new());

/// A pipeline state was set in a list for the first time: its programs. (What a card that stops at the first frame of something new ran for
/// the first time is the first suspect.) Only while the runtime keeps the commands.
pub(crate) fn first(programs: impl FnOnce() -> String) {
    if on() {
        let mut all = FIRST.lock().unwrap_or_else(PoisonError::into_inner);
        if all.len() == FIRSTS {
            all.pop_front();
        }
        all.push_back((Instant::now(), programs()));
    }
}

/// [`first`]'s, the last first, with how long before `now` each was.
fn firsts(now: Instant) -> String {
    let all = FIRST.lock().unwrap_or_else(PoisonError::into_inner);
    firsts_of(&all, now)
}

fn firsts_of(all: &VecDeque<(Instant, String)>, now: Instant) -> String {
    if all.is_empty() {
        return String::new();
    }
    let each: Vec<String> = all.iter().rev().map(|(when, what)| format!("[{} ms {what}]", now.saturating_duration_since(*when).as_millis())).collect();
    format!("; the last {} pipelines set for the first time, the last first: {}", each.len(), each.join(" "))
}

/// Who can say what lies at one of the card's addresses.
type Where = Box<dyn Fn(u64) -> Option<String> + Send + Sync>;
static WHERE: OnceLock<Where> = OnceLock::new();

/// `says` is asked what lies at the address a card could not read.
pub(crate) fn ask(says: Where) {
    let _ = WHERE.set(says);
}

/// All that is known of a device that is gone, for the end of a message.
pub(crate) fn told(device: &ID3D12Device) -> String {
    let mut text = String::new();
    // SAFETY: a plain query.
    if let Err(why) = unsafe { device.GetDeviceRemovedReason() } {
        let _ = write!(text, "; the card's device is gone: {why}");
    }
    if watched()
        && let Ok(kept) = device.cast::<ID3D12DeviceRemovedExtendedData2>()
    {
        // SAFETY: a plain query.
        let _ = write!(text, "; the runtime says the card {}", state_name(unsafe { kept.GetDeviceState() }));
    }
    if watched() {
        text += &fault(device);
    }
    if on() {
        text += &lists_of(device);
        text += &firsts(Instant::now());
    }
    text
}

/// The address the card could not read, what is there now, and what was there and went lately.
fn fault(device: &ID3D12Device) -> String {
    if let Ok(kept) = device.cast::<ID3D12DeviceRemovedExtendedData2>() {
        let mut found = D3D12_DRED_PAGE_FAULT_OUTPUT2::default();
        // SAFETY: as below; the structure of the size the call writes.
        unsafe {
            match kept.GetPageFaultAllocationOutput2(&mut found) {
                Ok(()) if found.PageFaultVA != 0 => {}
                Ok(()) => return "; no address it could not read".into(),
                Err(e) => return format!("; nothing of an address it could not read ({e})"),
            }
            let mut text = format!("; it could not read {:#x} (flags {:#x})", found.PageFaultVA, found.PageFaultFlags.0);
            if let Some(what) = WHERE.get().and_then(|says| says(found.PageFaultVA)) {
                let _ = write!(text, ": {what}");
            }
            for (what, mut node) in [("there now", found.pHeadExistingAllocationNode), ("gone lately", found.pHeadRecentFreedAllocationNode)] {
                let mut all = Vec::new();
                while let Some(n) = node.as_ref()
                    && all.len() < 12
                {
                    let name = if n.ObjectNameW.is_null() { "without a name".into() } else { n.ObjectNameW.to_string().unwrap_or_default() };
                    all.push(format!("{name} (kind {})", n.AllocationType.0));
                    node = n.pNext;
                }
                let _ = write!(text, "; {what}: {}", if all.is_empty() { "nothing".into() } else { all.join(", ") });
            }
            return text;
        }
    }
    let Ok(kept) = device.cast::<ID3D12DeviceRemovedExtendedData>() else { return "; the runtime keeps nothing".into() };
    // SAFETY: what the runtime kept is there as long as the device; the nodes are walked as they are linked, their names end with a nought.
    unsafe {
        let found = match kept.GetPageFaultAllocationOutput() {
            Ok(found) if found.PageFaultVA != 0 => found,
            Ok(_) => return "; no address it could not read".into(),
            Err(e) => return format!("; nothing of an address it could not read ({e})"),
        };
        let mut text = format!("; it could not read {:#x}", found.PageFaultVA);
        if let Some(what) = WHERE.get().and_then(|says| says(found.PageFaultVA)) {
            let _ = write!(text, ": {what}");
        }
        for (what, mut node) in [("there now", found.pHeadExistingAllocationNode), ("gone lately", found.pHeadRecentFreedAllocationNode)] {
            let mut all = Vec::new();
            while let Some(n) = node.as_ref()
                && all.len() < 12
            {
                let name = if n.ObjectNameW.is_null() { "without a name".into() } else { n.ObjectNameW.to_string().unwrap_or_default() };
                all.push(format!("{name} (kind {})", n.AllocationType.0));
                node = n.pNext;
            }
            let _ = write!(text, "; {what}: {}", if all.is_empty() { "nothing".into() } else { all.join(", ") });
        }
        text
    }
}

/// What the runtime kept of our lists the card did not finish.
fn lists_of(device: &ID3D12Device) -> String {
    let mut text = String::new();
    let Ok(kept) = device.cast::<ID3D12DeviceRemovedExtendedData>() else { return text };
    // SAFETY: what the runtime kept is there as long as the device; the nodes are walked as they are linked, each record has its count.
    unsafe {
        let Ok(crumbs) = kept.GetAutoBreadcrumbsOutput() else { return text };
        let lists = lists();
        let mut node = crumbs.pHeadAutoBreadcrumbNode;
        while let Some(n) = node.as_ref() {
            node = n.pNext;
            let done = n.pLastBreadcrumbValue.as_ref().map_or(0, |&d| d as usize);
            if done >= n.BreadcrumbCount as usize || n.pCommandHistory.is_null() {
                continue;
            }
            let history = std::slice::from_raw_parts(n.pCommandHistory, n.BreadcrumbCount as usize);
            let named = |w: windows::core::PCWSTR| if w.is_null() { String::new() } else { w.to_string().unwrap_or_default() };
            let (queue, list) = (named(n.pCommandQueueDebugNameW), named(n.pCommandListDebugNameW));
            match n.pCommandList.as_ref().and_then(|l| lists.get(&(l.as_raw() as usize))) {
                Some(kept) if done > 0 => {
                    let _ = write!(text, "; {} on {} stopped at command {done} of {}{}", or(&list, "a list of the PC renderer"), or(&queue, "a queue"), history.len(), named_at(kept, history, done));
                }
                // (A list whose markers are not ours: structures, copies, uploads, mappings, the screen's. What it was at, by the runtime's kinds.)
                _ => text += &unnamed(&queue, &list, history, done),
            }
        }
    }
    text
}

/// The work between the barriers around command `done`, which may all have been under way: nothing there waits for another.
fn at(history: &[D3D12_AUTO_BREADCRUMB_OP], names: &[String], done: usize) -> String {
    let barrier = |op: &D3D12_AUTO_BREADCRUMB_OP| *op == D3D12_AUTO_BREADCRUMB_OP_RESOURCEBARRIER || *op == D3D12_AUTO_BREADCRUMB_OP_BARRIER;
    let marker = |op: &&D3D12_AUTO_BREADCRUMB_OP| **op == D3D12_AUTO_BREADCRUMB_OP_SETMARKER;
    let from = history[..done].iter().rposition(barrier).map_or(0, |b| b + 1);
    let to = history[done..].iter().position(barrier).map_or(history.len(), |b| (done + b).max(done + 1));
    // The marker in front of the first of them stands for it, wherever it is.
    let first = history[..from].iter().filter(marker).count().saturating_sub(1);
    let here = history[..=done].iter().filter(marker).count().saturating_sub(1);
    let last = history[..to].iter().filter(marker).count();
    let mut text = format!("commands {from} to {to} between barriers, it was at op {} of \"{}\"; there:", op_name(history[done]), names.get(here).map_or("?", |n| n));
    for (i, name) in names.iter().enumerate().take(last).skip(first.max(here.saturating_sub(NAMES / 2))).take(NAMES) {
        let _ = write!(text, " [{i}{} {name}]", if i == here { " HERE" } else { "" });
    }
    text
}

/// `name`, or `else` when there is none.
fn or<'a>(name: &'a str, other: &'a str) -> &'a str {
    if name.is_empty() { other } else { name }
}

/// What the runtime says of the card, in words.
fn state_name(state: D3D12_DRED_DEVICE_STATE) -> &'static str {
    match state {
        D3D12_DRED_DEVICE_STATE_HUNG => "hung (it stopped and did not go on)",
        D3D12_DRED_DEVICE_STATE_FAULT => "faulted",
        D3D12_DRED_DEVICE_STATE_PAGEFAULT => "faulted on a page (an address it could not read)",
        _ => "did not say how it stopped",
    }
}

/// A list that has no names of ours: the runtime's kinds of the commands around the one it was at.
fn unnamed(queue: &str, list: &str, history: &[D3D12_AUTO_BREADCRUMB_OP], done: usize) -> String {
    let around: Vec<String> = (done.saturating_sub(4)..(done + 5).min(history.len()))
        .map(|i| if i == done { format!("[HERE {}]", op_name(history[i])) } else { op_name(history[i]).to_owned() })
        .collect();
    format!("; {} on {} stopped at command {done} of {}: {}", or(list, "an unnamed list"), or(queue, "a queue"), history.len(), around.join(" "))
}

/// The runtime's name for a kind of command.
fn op_name(op: D3D12_AUTO_BREADCRUMB_OP) -> &'static str {
    match op {
        D3D12_AUTO_BREADCRUMB_OP_SETMARKER => "marker",
        D3D12_AUTO_BREADCRUMB_OP_BEGINEVENT => "begin-event",
        D3D12_AUTO_BREADCRUMB_OP_ENDEVENT => "end-event",
        D3D12_AUTO_BREADCRUMB_OP_DRAWINSTANCED => "draw",
        D3D12_AUTO_BREADCRUMB_OP_DRAWINDEXEDINSTANCED => "draw-indexed",
        D3D12_AUTO_BREADCRUMB_OP_EXECUTEINDIRECT => "execute-indirect",
        D3D12_AUTO_BREADCRUMB_OP_DISPATCH => "dispatch",
        D3D12_AUTO_BREADCRUMB_OP_DISPATCHMESH => "dispatch-mesh",
        D3D12_AUTO_BREADCRUMB_OP_DISPATCHRAYS => "dispatch-rays",
        D3D12_AUTO_BREADCRUMB_OP_COPYBUFFERREGION => "copy-buffer",
        D3D12_AUTO_BREADCRUMB_OP_COPYTEXTUREREGION => "copy-texture",
        D3D12_AUTO_BREADCRUMB_OP_COPYRESOURCE => "copy-resource",
        D3D12_AUTO_BREADCRUMB_OP_COPYTILES => "copy-tiles",
        D3D12_AUTO_BREADCRUMB_OP_RESOLVESUBRESOURCE => "resolve",
        D3D12_AUTO_BREADCRUMB_OP_RESOLVESUBRESOURCEREGION => "resolve-region",
        D3D12_AUTO_BREADCRUMB_OP_CLEARRENDERTARGETVIEW => "clear-target",
        D3D12_AUTO_BREADCRUMB_OP_CLEARUNORDEREDACCESSVIEW => "clear-uav",
        D3D12_AUTO_BREADCRUMB_OP_CLEARDEPTHSTENCILVIEW => "clear-depth",
        D3D12_AUTO_BREADCRUMB_OP_RESOURCEBARRIER => "resource-barrier",
        D3D12_AUTO_BREADCRUMB_OP_BARRIER => "barrier",
        D3D12_AUTO_BREADCRUMB_OP_EXECUTEBUNDLE => "bundle",
        D3D12_AUTO_BREADCRUMB_OP_PRESENT => "present",
        D3D12_AUTO_BREADCRUMB_OP_RESOLVEQUERYDATA => "resolve-queries",
        D3D12_AUTO_BREADCRUMB_OP_BEGINSUBMISSION => "begin-submission",
        D3D12_AUTO_BREADCRUMB_OP_ENDSUBMISSION => "end-submission",
        D3D12_AUTO_BREADCRUMB_OP_ATOMICCOPYBUFFERUINT | D3D12_AUTO_BREADCRUMB_OP_ATOMICCOPYBUFFERUINT64 => "atomic-copy",
        D3D12_AUTO_BREADCRUMB_OP_WRITEBUFFERIMMEDIATE => "write-immediate",
        D3D12_AUTO_BREADCRUMB_OP_BUILDRAYTRACINGACCELERATIONSTRUCTURE => "build-structure",
        D3D12_AUTO_BREADCRUMB_OP_EMITRAYTRACINGACCELERATIONSTRUCTUREPOSTBUILDINFO => "structure-info",
        D3D12_AUTO_BREADCRUMB_OP_COPYRAYTRACINGACCELERATIONSTRUCTURE => "copy-structure",
        D3D12_AUTO_BREADCRUMB_OP_SETPIPELINESTATE1 => "set-state",
        D3D12_AUTO_BREADCRUMB_OP_BEGIN_COMMAND_LIST => "begin-list",
        D3D12_AUTO_BREADCRUMB_OP_EXECUTEMETACOMMAND => "meta-command",
        _ => "other",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runtime's record may be of a recording before the last: the names told are those of the recordings with as many names as it has
    /// markers, the newest first, each once; no more than [`RECORDINGS`] are kept.
    #[test]
    fn the_names_are_those_of_the_recording_the_card_was_at() {
        const M: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_SETMARKER;
        const D: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_DISPATCH;
        let named = |names: &[&str]| names.iter().map(|n| n.to_string()).collect::<Vec<_>>();
        let mut kept = Recordings::new();
        for names in [&["a", "b"][..], &["c", "d"], &["c", "d"], &["rows"]] {
            keep(&mut kept, named(names));
        }
        let (cd, ab, rows) = (named(&["c", "d"]), named(&["a", "b"]), named(&["rows"]));
        assert_eq!(of_history(&kept, &[M, D, M, D]), [(1, &cd[..]), (3, &ab[..])]);
        assert_eq!(of_history(&kept, &[M, D]), [(0, &rows[..])]);
        assert!(of_history(&kept, &[D]).is_empty());
        // The last fits alone: told as before. Two fit: both, the newest first. None: the commands, without names.
        assert_eq!(named_at(&kept, &[M, D], 1), format!(": {}", at(&[M, D], &rows, 1)));
        let two = named_at(&kept, &[M, D, M, D], 3);
        assert!(two.starts_with(" (2 of its last 4 recordings fit, the newest first): 1 before the last:") && two.contains("of \"d\"") && two.contains("3 before the last:") && two.contains("of \"b\""), "{two}");
        assert!(named_at(&kept, &[M, M, M, D], 3).starts_with(" (none of its last 4 recordings has as many names as the record has markers, 3)"));
        for i in 0..2 * RECORDINGS {
            keep(&mut kept, vec![i.to_string()]);
        }
        assert_eq!(kept.len(), RECORDINGS);
        assert_eq!(kept.front().map(|n| n[0].as_str()), Some("16"), "the oldest are let go");
    }

    #[test]
    fn the_name_of_the_command_the_card_was_at_is_found() {
        const M: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_SETMARKER;
        const D: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_DISPATCH;
        const B: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_BARRIER;
        let names: Vec<String> = ["a", "b", "c", "d"].map(String::from).to_vec();
        let history = [M, D, B, M, D, M, D, D, B, M, D];
        // At the second dispatch of "c", which "b" may still run beside; the markers' own places count as what they stand for.
        for done in [6, 7] {
            let says = at(&history, &names, done);
            assert!(says.contains("commands 3 to 8") && says.contains("of \"c\"") && says.contains("[1 b] [2 HERE c]") && !says.contains(" d]"), "{says}");
        }
        assert!(at(&history, &names, 10).contains("[3 HERE d]"));
        // A barrier between a marker and its command: the name is still told.
        assert!(at(&[M, B, D, D], &names, 2).contains("[0 HERE a]"));
        assert!(at(&history, &names, 6).contains("at op dispatch of"));
    }

    #[test]
    fn a_list_without_our_names_is_told_by_its_kinds() {
        const E: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_EXECUTEINDIRECT;
        const C: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_COPYBUFFERREGION;
        const B: D3D12_AUTO_BREADCRUMB_OP = D3D12_AUTO_BREADCRUMB_OP_BARRIER;
        let history = [C, C, B, E, E, C, B, C, C, C, C];
        let says = unnamed("compute 2", "", &history, 4);
        assert!(says.contains("an unnamed list on compute 2 stopped at command 4 of 11"), "{says}");
        assert!(says.contains("copy-buffer copy-buffer barrier execute-indirect [HERE execute-indirect] copy-buffer barrier copy-buffer copy-buffer"), "{says}");
        assert!(unnamed("", "list 7", &history[..2], 0).ends_with("list 7 on a queue stopped at command 0 of 2: [HERE copy-buffer] copy-buffer"));
        assert_eq!(state_name(D3D12_DRED_DEVICE_STATE_HUNG), "hung (it stopped and did not go on)");
        assert_eq!(op_name(D3D12_AUTO_BREADCRUMB_OP(999)), "other");
    }

    #[test]
    fn the_pipelines_set_first_are_told_the_last_first() {
        let now = Instant::now();
        let all: VecDeque<_> = [(now - std::time::Duration::from_millis(30), "cs=1".to_owned()), (now, "vs=2 ps=3".to_owned())].into();
        assert_eq!(firsts_of(&all, now), "; the last 2 pipelines set for the first time, the last first: [0 ms vs=2 ps=3] [30 ms cs=1]");
        assert_eq!(firsts_of(&VecDeque::new(), now), "");
    }
}
