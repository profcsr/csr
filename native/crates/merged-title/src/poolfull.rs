//! A take from one of the title's element pools that comes back empty
//! instead of trapping.
//!
//! The take (title+0xC32580) pops the pool's lock-free free list and makes
//! an element in the slot. When the list is empty (head 0x1FFFE) or the
//! pool's storage was never made (its allocation came back null at boot),
//! it runs `int3` at title+0xC32642 and the process dies with
//! `0x80000003`. Its other way out, taken when the key it is asked for is
//! not known, returns 0, and every caller already checks for that: the
//! four calls (title+0x665418, +0x6655F4, +0x1BD8CCD, +0x549D228) test the
//! result before they touch it, and the one that hands it on
//! (title+0x1BD8C90) has a caller (+0x1BD8C2A) that tests it too. So the
//! trap is made a jump to that return, and the take is detoured to count
//! the empty returns that met a full or unbacked pool, said at the 1st,
//! 2nd, 4th, 8th and so on, with the pool's count and elements in use.
//!
//! On by default for the build it knows (`LARP_POOL_FULL_GUARD=0` leaves
//! the trap): it changes nothing but that crash into an empty take the
//! callers already handle, counted in the log. Nothing is placed unless
//! both sites hold the bytes this module names.
//!
//! Lineage: larp-more-better v0.8.1 (`apps/larp/src/poolfull.rs`,
//! 82a3657af3, by REA), GPL-3.0-or-later, with its tests; the table entry
//! (`larp_game::hooks::PoolFull`) is written in here.

use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

/// A function's entry, compared whole before it is detoured.
#[derive(Debug, Clone, Copy)]
struct Function {
    rva: usize,
    entry: &'static [u8],
    rip_relative: &'static [usize],
}

/// Bytes compared before they are changed.
#[derive(Debug, Clone, Copy)]
struct Load {
    rva: usize,
    old: &'static [u8],
    new: &'static [u8],
}

/// The pool take and its trap, and the pool's header (build 1.0.2.1).
#[derive(Debug, Clone, Copy)]
struct PoolFull {
    take: Function,
    trap: Load,
    pool: usize,
    storage_at: usize,
    count_at: usize,
    in_use_at: usize,
    head_at: usize,
    empty: u32,
}

/// `push r15, r14, rsi, rdi, rbp, rbx` at the take; at +0xC3263B `xor edi, edi; jmp` (the empty return) and the trap's `int3` at
/// +0xC32642, which becomes `jmp -9` to that return.
const TABLE: PoolFull = PoolFull {
    take: Function { rva: 0xC3_2580, entry: &[0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x55, 0x53], rip_relative: &[] },
    trap: Load {
        rva: 0xC3_263B,
        old: &[0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00, 0xCC, 0x31, 0xFF],
        new: &[0x31, 0xFF, 0xE9, 0xA6, 0x00, 0x00, 0x00, 0xEB, 0xF7, 0xCC],
    },
    pool: 0xA9E_C960,
    storage_at: 0x0,
    count_at: 0xC,
    in_use_at: 0x10,
    head_at: 0x20,
    empty: 0x1_FFFE,
};

struct At {
    base: usize,
    p: PoolFull,
}

static AT: OnceLock<At> = OnceLock::new();
static ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static EMPTY_TAKES: AtomicU64 = AtomicU64::new(0);

type Take = extern "system" fn(u32, usize, *const usize, usize, u32) -> usize;

/// The pool's header as the take reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Header {
    storage: usize,
    count: u32,
    in_use: u32,
    head: u32,
}

/// Why a take came back empty, when the pool is the reason.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Full { count: u32, in_use: u32 },
    Unbacked { count: u32 },
}

impl Why {
    fn of(h: Header, empty: u32) -> Option<Self> {
        if h.storage == 0 {
            Some(Self::Unbacked { count: h.count })
        } else if h.head == empty {
            Some(Self::Full { count: h.count, in_use: h.in_use })
        } else {
            None
        }
    }

    fn text(self) -> String {
        match self {
            Self::Full { count, in_use } => format!("every element taken ({in_use} in use of {count})"),
            Self::Unbacked { count } => format!("the pool's storage for {count} elements was never made"),
        }
    }
}

/// Whether the `n`th empty take (from 1) is said: 1, 2, 4, 8 and so on.
fn said(n: u64) -> bool {
    n.is_power_of_two()
}

/// The header of the pool the title's global at `global` points at, or
/// `None` before the pool is made.
///
/// # Safety
/// `global` is a readable pointer-sized global, and a pool it points at has
/// the layout `p` gives.
unsafe fn header(global: usize, p: &PoolFull) -> Option<Header> {
    let pool = unsafe { (global as *const usize).read_volatile() };
    if pool == 0 {
        return None;
    }
    let u32_at = |offset: usize| unsafe { ((pool + offset) as *const u32).read_volatile() };
    Some(Header {
        storage: unsafe { ((pool + p.storage_at) as *const usize).read_volatile() },
        count: u32_at(p.count_at),
        in_use: u32_at(p.in_use_at),
        head: u32_at(p.head_at),
    })
}

fn note_empty() {
    let Some(at) = AT.get() else { return };
    let Some(h) = (unsafe { header(at.base + at.p.pool, &at.p) }) else { return };
    let Some(why) = Why::of(h, at.p.empty) else { return };
    let n = EMPTY_TAKES.fetch_add(1, Ordering::Relaxed) + 1;
    if said(n) {
        tracing::warn!(
            "pool full: a take from the title's pool (title+{:#x}) came back empty instead of trapping at title+{:#x}: {}; {n} so far (said at 1, 2, 4, 8, ...)",
            at.p.pool,
            at.p.trap.rva + 7,
            why.text(),
        );
    }
}

extern "system" fn take(kind: u32, source: usize, key: *const usize, flag: usize, extra: u32) -> usize {
    let original: Take = unsafe { std::mem::transmute(ORIGINAL.load(Ordering::Acquire)) };
    let got = original(kind, source, key, flag, extra);
    if got == 0 && !key.is_null() && unsafe { key.read() } != 0 {
        note_empty();
    }
    got
}

/// What was placed.
#[derive(Debug, PartialEq, Eq)]
enum Placed {
    Nothing(String),
    TrapOnly(String),
    TrapAndCount,
}

/// Compares both sites, publishes [`AT`], turns the trap, then detours the
/// take; a byte that differs places nothing, and a failed detour keeps the
/// turned trap (it stands alone) without the count.
fn place(
    take_bytes: &[u8],
    trap_bytes: &[u8],
    p: &PoolFull,
    publish: impl FnOnce(),
    turn_trap: impl FnOnce() -> Result<(), String>,
    detour_take: impl FnOnce() -> Result<(), String>,
) -> Placed {
    if take_bytes != p.take.entry {
        return Placed::Nothing(format!("title+{:#x} (the take) is not the code the table names", p.take.rva));
    }
    if trap_bytes != p.trap.old {
        return Placed::Nothing(format!("title+{:#x} (the trap) is not the code the table names", p.trap.rva));
    }
    publish();
    if let Err(e) = turn_trap() {
        return Placed::Nothing(format!("the trap at title+{:#x} not turned: {e}", p.trap.rva + 7));
    }
    match detour_take() {
        Ok(()) => Placed::TrapAndCount,
        Err(e) => Placed::TrapOnly(format!("the take at title+{:#x} not detoured: {e}", p.take.rva)),
    }
}

/// Turns the pool take's trap into its empty return and counts the empty takes, in the image at `base`, if it is the build this is for.
///
/// # Safety
/// The title of build `hash` is mapped at `base`, nothing of it runs yet, and every patch of upstream's is in place.
pub unsafe fn install(hash: &str, base: usize) {
    if crate::switch::asked("LARP_POOL_FULL_GUARD") == Some(false) {
        tracing::info!("pool full: a full pool's take still traps (LARP_POOL_FULL_GUARD=0)");
        return;
    }
    if !hash.to_ascii_lowercase().starts_with(crate::KNOWN_BUILD) {
        return;
    }
    let p = TABLE;
    // SAFETY: code of this exact image, read only.
    let take_bytes = unsafe { std::slice::from_raw_parts((base + p.take.rva) as *const u8, p.take.entry.len()) };
    let trap_bytes = unsafe { std::slice::from_raw_parts((base + p.trap.rva) as *const u8, p.trap.old.len()) };
    let placed = place(
        take_bytes,
        trap_bytes,
        &p,
        || {
            let _ = AT.set(At { base, p });
        },
        // SAFETY: the bytes were just compared; nothing of the title runs.
        || unsafe { csr_loader::patch(base + p.trap.rva, p.trap.old, p.trap.new) }.map_err(|e| e.to_string()),
        || {
            // SAFETY: as above; `detour` compares the entry again.
            unsafe { csr_loader::detour(base + p.take.rva, p.take.entry, p.take.rip_relative, take as *const () as usize, &ORIGINAL) }
                .map_err(|e| e.to_string())
        },
    );
    match placed {
        Placed::TrapAndCount => tracing::info!(
            "pool full: a full pool's take returns empty instead of trapping at title+{:#x}; empty takes are counted (LARP_POOL_FULL_GUARD)",
            p.trap.rva + 7
        ),
        Placed::TrapOnly(why) => tracing::warn!(
            "pool full: a full pool's take returns empty instead of trapping at title+{:#x}, but {why}; empty takes are not counted",
            p.trap.rva + 7
        ),
        Placed::Nothing(why) => tracing::warn!("pool full: {why}; a full pool's take still traps"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table() -> PoolFull {
        TABLE
    }

    #[test]
    fn the_turned_trap_jumps_back_to_the_empty_return() {
        let p = table();
        // `jmp rel8` at the trap (+7), two bytes long: back to the `xor edi, edi; jmp` at the start.
        assert_eq!(&p.trap.new[7..9], &[0xEB, 0xF7]);
        assert_eq!((p.trap.rva + 7 + 2).wrapping_add_signed(-9), p.trap.rva);
        assert_eq!(p.trap.old[..7], p.trap.new[..7]);
    }

    #[test]
    fn the_empty_takes_said_are_the_powers_of_two() {
        let said_at: Vec<u64> = (1..=100).filter(|&n| said(n)).collect();
        assert_eq!(said_at, [1, 2, 4, 8, 16, 32, 64]);
        assert!(!said(0));
    }

    #[test]
    fn why_tells_a_full_pool_from_an_unbacked_one() {
        let h = Header { storage: 0x1000, count: 8, in_use: 8, head: 0x1_FFFE };
        assert_eq!(Why::of(h, 0x1_FFFE), Some(Why::Full { count: 8, in_use: 8 }));
        assert_eq!(Why::of(Header { storage: 0, ..h }, 0x1_FFFE), Some(Why::Unbacked { count: 8 }));
        assert_eq!(Why::of(Header { head: 3, ..h }, 0x1_FFFE), None);
        assert!(Why::Full { count: 8, in_use: 8 }.text().contains("8 in use of 8"));
    }

    #[test]
    fn header_reads_the_pool_the_global_points_at() {
        let p = table();
        let mut pool = [0u64; 8];
        pool[0] = 0xABC0;
        pool[1] = 0x0000_0010_0000_0130;
        pool[2] = 7;
        pool[4] = 0x0004_0000_0001_FFFE;
        let global = pool.as_mut_ptr() as usize;
        let none = 0usize;
        let got = unsafe { header(&global as *const usize as usize, &p) };
        assert_eq!(got, Some(Header { storage: 0xABC0, count: 0x10, in_use: 7, head: 0x1_FFFE }));
        assert_eq!(unsafe { header(&none as *const usize as usize, &p) }, None);
    }

    #[test]
    fn retail_bytes_place_both_in_order_and_publish_first() {
        let p = table();
        let steps = std::cell::RefCell::new(Vec::new());
        let placed = place(
            p.take.entry,
            p.trap.old,
            &p,
            || steps.borrow_mut().push("publish"),
            || {
                steps.borrow_mut().push("trap");
                Ok(())
            },
            || {
                steps.borrow_mut().push("detour");
                Ok(())
            },
        );
        assert_eq!(placed, Placed::TrapAndCount);
        assert_eq!(*steps.borrow(), ["publish", "trap", "detour"]);
    }

    #[test]
    fn other_bytes_at_either_site_place_nothing() {
        let p = table();
        let mut take = p.take.entry.to_vec();
        take[0] ^= 1;
        let mut trap = p.trap.old.to_vec();
        trap[2] = 0x90;
        let already = p.trap.new;
        for (take_bytes, trap_bytes) in [(&take[..], p.trap.old), (p.take.entry, &trap[..]), (p.take.entry, already)] {
            let steps = std::cell::RefCell::new(Vec::<&str>::new());
            let placed = place(
                take_bytes,
                trap_bytes,
                &p,
                || steps.borrow_mut().push("publish"),
                || {
                    steps.borrow_mut().push("trap");
                    Ok(())
                },
                || {
                    steps.borrow_mut().push("detour");
                    Ok(())
                },
            );
            assert!(matches!(placed, Placed::Nothing(_)), "{placed:?}");
            assert!(steps.borrow().is_empty());
        }
    }

    #[test]
    fn a_failed_detour_keeps_the_turned_trap_and_a_failed_turn_stops_there() {
        let p = table();
        let placed = place(p.take.entry, p.trap.old, &p, || {}, || Ok(()), || Err("no room".into()));
        assert!(matches!(placed, Placed::TrapOnly(ref why) if why.contains("no room")), "{placed:?}");
        let detoured = std::cell::Cell::new(false);
        let placed = place(p.take.entry, p.trap.old, &p, || {}, || Err("protect".into()), || {
            detoured.set(true);
            Ok(())
        });
        assert!(matches!(placed, Placed::Nothing(ref why) if why.contains("protect")), "{placed:?}");
        assert!(!detoured.get());
    }

}
