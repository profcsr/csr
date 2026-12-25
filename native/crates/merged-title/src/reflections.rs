//! The title's own filters of its traced reflections, which DLSS Ray Reconstruction (or AMD's FSR Ray Regeneration) takes the place of,
//! turned off and on again while the title runs. Placed by the renderer (`csr-pc` `render/rr.rs`) only when Ray Reconstruction is on at the
//! start, which only an NVIDIA card has, or FSR Ray Regeneration (`render/rayregen.rs`), which only an RX 9000 has: on every other card none of
//! this is in place.
//!
//! Two sets of the title's places:
//!
//! * [`Set::Filters`], with Ray Reconstruction: its reflections are not brought up from half size (`upscale_store`) and its spatial filter
//!   takes no samples (`spatial_store`).
//! * [`Set::Raw`] (`LARP_RR_RAW`, off by default: it changes the picture against the console's): all seven of Beer RR's places, so the
//!   title also traces every reflection on the full grid at each quality level (`grid_*`), takes none from the screen (`no_screen_space`)
//!   and keeps no history of its own (`cut_each_frame`), and Ray Reconstruction cleans all of it.
//!
//! The grids are data, changed once before the title runs, and stay so for the run (a grid already full, by the full-detail reflections
//! of the title's own Ultra level, is left as it is). The others are code: there the title calls a stub of ours that does what its own
//! instruction did, or what the reflections without its filters need, by one byte ([`STOCK`]). No code of the title's is written while it
//! runs, and a stub keeps every register and flag the title's code behind it reads. [`turn`], inside the title's frame reset, ahead of
//! the callbacks that apply its settings, sets the byte: so Ray Reconstruction given up, or turned off in the menu, has the title filter
//! its reflections itself again, and turned on again leaves them to it. Whether the title's own settings are in force is seen by the
//! samples of its spatial filter that one of those callbacks stores ([`SAMPLES`]) and the half-size flag ([`is_stock`]).
//!
//! Lineage: Beer RR's title half (Beer, larp-more-better v0.8.1), as vodka v0.9.2 carries it (`crates/larp-hle/src/beer.rs`: the seven
//! sites, the stubs and their tests, `turn_stock`, `is_stock`), all GPL-3.0-or-later. The two places of [`Set::Filters`] are also an earlier
//! fork's (`dlss/rr.rs`); the stub of `spatial_store` keeps the flags, which the title's `jnz` at +0x1EED744 reads.

use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicUsize, Ordering::*};

/// The supported build (BLAKE3 of its executable).
const BUILD: &str = crate::tables::BUILD;

struct Site {
    name: &'static str,
    rva: usize,
    stock: &'static [u8],
    change: Change,
}

enum Change {
    /// Other bytes, for the whole run. A site that already has them is left as it is.
    Data(&'static [u8]),
    /// A call of the stub this gives for the title at the base given: whole instructions, which no branch enters but at the first. The
    /// stub leaves every register as it was, but for the one the title's instruction sets.
    Stub(fn(usize) -> Vec<u8>),
}

const HALF_GRID: &[u8] = &[1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0];
const FULL_GRID: &[u8] = &[0; 12];

/// The places, in Beer's order.
const SITES: [Site; 7] = [
    // `seta [UPSCALE]`: the reflections are traced at the render size, not at half of it.
    Site { name: "upscale_store", rva: 0x015E_B674, stock: &[0x0f, 0x97, 0x05, 0xdd, 0x28, 0x56, 0x05], change: Change::Stub(upscale_stub) },
    // `mov ecx, [rbp+0x138]`: no spatial filter passes.
    Site { name: "spatial_store", rva: 0x01EE_D726, stock: &[0x8b, 0x8d, 0x38, 0x01, 0x00, 0x00], change: Change::Stub(spatial_stub) },
    // `cmp byte [HISTORY], 0`, ahead of the branch that keeps it: no history of the title's own.
    Site { name: "cut_each_frame", rva: 0x0022_AF02, stock: &[0x80, 0x3d, 0x2f, 0x31, 0x92, 0x06, 0x00], change: Change::Stub(cut_stub) },
    Site { name: "grid_low", rva: 0x06B4_D780, stock: HALF_GRID, change: Change::Data(FULL_GRID) },
    Site { name: "grid_medium", rva: 0x06B4_D880, stock: HALF_GRID, change: Change::Data(FULL_GRID) },
    Site { name: "grid_high", rva: 0x06B4_D980, stock: HALF_GRID, change: Change::Data(FULL_GRID) },
    // `vucomiss xmm0, [SCREEN_SPACE]`, ahead of `setae al`: every reflection is traced, none taken from the screen.
    Site {
        name: "no_screen_space",
        rva: 0x0359_2871,
        stock: &[0xc5, 0xf8, 0x2e, 0x05, 0x5f, 0x46, 0xa3, 0x02],
        change: Change::Stub(screen_space_stub),
    },
];

/// The places of a set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Set {
    /// `upscale_store` and `spatial_store`: the title's filters off, under Ray Reconstruction.
    Filters,
    /// All seven (`LARP_RR_RAW`).
    Raw,
}

impl Set {
    fn sites(self) -> &'static [Site] {
        match self {
            Set::Filters => &SITES[..2],
            Set::Raw => &SITES,
        }
    }
}

/// What `upscale_store` writes: whether half-size reflections are brought up to the full size.
const UPSCALE: usize = 0x06B4_DF58;
/// What the title compares at `cut_each_frame`.
const HISTORY: usize = 0x06B4_E038;
/// What the title compares at `no_screen_space`.
const SCREEN_SPACE: usize = 0x05FC_6ED8;

/// How many samples the title's spatial filter takes: what it stores of `spatial_store`'s `ecx`, at [`SAMPLES_STORE`]. Each of its quality
/// levels has some, and the reflections without its filters none.
const SAMPLES: usize = 0x06B4_E030;
/// `mov [SAMPLES], ecx`, which stays the title's own instruction.
const SAMPLES_STORE: (usize, &[u8]) = (0x01EE_D73E, &[0x89, 0x0d, 0xec, 0x08, 0xc6, 0x04]);

/// Whether the stubs do what the title's own instructions did (1) or leave its filters off (0).
static STOCK: AtomicU8 = AtomicU8::new(0);
/// What the title's own instruction would have left in [`UPSCALE`].
static UPSCALE_OWN: AtomicU8 = AtomicU8::new(1);

static BASE: AtomicUsize = AtomicUsize::new(0);
/// Which set is in place: 0 none, 1 [`Set::Filters`], 2 [`Set::Raw`].
static PLACED: AtomicU8 = AtomicU8::new(0);
static TOLD_GRID: AtomicBool = AtomicBool::new(false);

/// Machine code for a stub. It uses no register but `rcx`, which it keeps for the title unless the title's own instruction sets it, and
/// the flags only where it says so (`push`, `pop`, `mov`, `movzx` and `jrcxz` leave them alone).
#[derive(Default)]
struct Code(Vec<u8>);

impl Code {
    /// `mov rcx, at`
    fn at(mut self, at: usize) -> Self {
        self.0.extend_from_slice(&[0x48, 0xb9]);
        self.0.extend_from_slice(&(at as u64).to_le_bytes());
        self
    }

    fn at_byte(self, byte: &'static AtomicU8) -> Self {
        self.at(byte.as_ptr() as usize)
    }

    fn then(mut self, bytes: &[u8]) -> Self {
        self.0.extend_from_slice(bytes);
        self
    }

    /// `movzx ecx, byte [STOCK]` and `jrcxz` to `off`, else `stock`: a branch the flags survive. Each ends the stub.
    fn by_mode(self, stock: Code, off: Code) -> Vec<u8> {
        let over = i8::try_from(stock.0.len()).expect("a stub's branch is short") as u8;
        self.at_byte(&STOCK).then(&[0x0f, 0xb6, 0x09, 0xe3, over]).then(&stock.0).then(&off.0).0
    }
}

const PUSH_RCX: u8 = 0x51;
const POP_RCX: u8 = 0x59;
const RET: u8 = 0xc3;

fn upscale_stub(base: usize) -> Vec<u8> {
    let store = |set: &[u8]| Code::default().at(base + UPSCALE).then(set).then(&[POP_RCX, RET]);
    // seta [UPSCALE_OWN]; then seta [UPSCALE], or mov byte [UPSCALE], 0
    Code::default().then(&[PUSH_RCX]).at_byte(&UPSCALE_OWN).then(&[0x0f, 0x97, 0x01]).by_mode(store(&[0x0f, 0x97, 0x01]), store(&[0xc6, 0x01, 0x00]))
}

fn spatial_stub(_: usize) -> Vec<u8> {
    // mov ecx, [rbp+0x138]. Off: rcx is the zero that was branched on.
    let own = Code::default().then(&[0x8b, 0x8d, 0x38, 0x01, 0x00, 0x00, RET]);
    Code::default().by_mode(own, Code::default().then(&[RET]))
}

fn cut_stub(base: usize) -> Vec<u8> {
    // cmp byte [HISTORY], 0. Off: cmp rsp, 0, which is never equal.
    Code::default().then(&[PUSH_RCX]).by_mode(
        Code::default().at(base + HISTORY).then(&[0x80, 0x39, 0x00, POP_RCX, RET]),
        Code::default().then(&[0x48, 0x83, 0xfc, 0x00, POP_RCX, RET]),
    )
}

fn screen_space_stub(base: usize) -> Vec<u8> {
    // vucomiss xmm0, [SCREEN_SPACE]. Off: stc, which is "below".
    Code::default().then(&[PUSH_RCX]).by_mode(
        Code::default().at(base + SCREEN_SPACE).then(&[0xc5, 0xf8, 0x2e, 0x01, POP_RCX, RET]),
        Code::default().then(&[0xf9, POP_RCX, RET]),
    )
}

fn upscale(base: usize) -> &'static AtomicU8 {
    // SAFETY: a byte of the mapped title, which stays mapped, that its own code writes and reads as one.
    unsafe { &*((base + UPSCALE) as *const AtomicU8) }
}

fn samples(base: usize) -> &'static AtomicU32 {
    // SAFETY: an aligned word of the mapped title, which its own code writes as one.
    unsafe { &*((base + SAMPLES) as *const AtomicU32) }
}

/// The set in place, if one is.
pub fn placed() -> Option<Set> {
    match PLACED.load(Acquire) {
        1 => Some(Set::Filters),
        2 => Some(Set::Raw),
        _ => None,
    }
}

/// Whether the stubs do what the title's own instructions did.
pub fn stock() -> bool {
    STOCK.load(SeqCst) == 1
}

/// The title filters its reflections itself (`stock`), or leaves them to Ray Reconstruction, from here on. Called inside its frame reset,
/// ahead of the callbacks that apply its settings; nothing without a set in place.
pub fn turn(stock: bool) {
    let base = BASE.load(Acquire);
    if base == 0 {
        return;
    }
    STOCK.store(u8::from(stock), SeqCst);
    upscale(base).store(if stock { UPSCALE_OWN.load(SeqCst) } else { 0 }, SeqCst);
}

/// Whether the title's own filter settings are in force: it applied them since [`turn`], with samples to filter with, and scales its
/// reflections as it would by itself. Only looks.
pub fn is_stock() -> bool {
    let base = BASE.load(Acquire);
    base != 0 && STOCK.load(SeqCst) == 1 && samples(base).load(SeqCst) > 0 && upscale(base).load(SeqCst) == UPSCALE_OWN.load(SeqCst)
}

/// Whether its filters are off as the stubs have them: no spatial samples, no half-size reflections brought up. Only looks.
pub fn is_off() -> bool {
    let base = BASE.load(Acquire);
    base != 0 && STOCK.load(SeqCst) == 0 && samples(base).load(SeqCst) == 0 && upscale(base).load(SeqCst) == 0
}

/// Writes every site, `old` to `new` of the bytes there. On an error those before it are given their bytes back; an error of the result:
/// one of them could not be.
///
/// # Safety
/// `base` must be the mapped title of [`BUILD`], with nothing of it running.
unsafe fn write_all(
    base: usize,
    sites: &[&Site],
    write: impl Fn(usize, &Site) -> Result<(), crate::loader::DetourError>,
) -> Result<Result<(), (&'static str, String)>, String> {
    for (at, site) in sites.iter().enumerate() {
        if let Err(error) = write(base + site.rva, site) {
            for done in &sites[..at] {
                let target = base + done.rva;
                // SAFETY: the caller's mapped image, which holds the site.
                let there = unsafe { std::slice::from_raw_parts(target as *const u8, done.stock.len()) }.to_vec();
                // SAFETY: as above; nothing of the title runs.
                unsafe { crate::loader::patch(target, &there, done.stock) }.map_err(|error| format!("{} could not be given back: {error}", done.name))?;
            }
            return Ok(Err((site.name, error.to_string())));
        }
    }
    Ok(Ok(()))
}

/// Places `set` in the title at `base` (build `hash`), the stubs doing what Ray Reconstruction needs. Before the title's threads start.
/// An error says why nothing is in place (the title filters its reflections itself), or that a change that failed could not be taken back.
///
/// # Safety
/// The title of build `hash` is mapped at `base` and nothing of it runs yet.
pub unsafe fn place(hash: &str, base: usize, set: Set) -> Result<(), String> {
    if placed().is_some() {
        return Ok(());
    }
    if !hash.eq_ignore_ascii_case(BUILD) {
        return Err("not in the table for this build".into());
    }
    // SAFETY: the caller's mapped image, which holds every site.
    let found = |site: &Site| unsafe { std::slice::from_raw_parts((base + site.rva) as *const u8, site.stock.len()) };
    let already = |site: &Site| matches!(site.change, Change::Data(new) if found(site) == new);
    if let Some(site) = set.sites().iter().find(|site| found(site) != site.stock && !already(site)) {
        return Err(format!("{} at title+{:#x} is not the title's ({:02x?})", site.name, site.rva, found(site)));
    }
    let (store, stock) = SAMPLES_STORE;
    // SAFETY: as above.
    if unsafe { std::slice::from_raw_parts((base + store) as *const u8, stock.len()) } != stock {
        return Err(format!("the filter's samples at title+{store:#x} are not stored as the title does"));
    }
    let to_write: Vec<&Site> = set.sites().iter().filter(|site| !already(site)).collect();
    if to_write.len() < set.sites().len() && !TOLD_GRID.swap(true, Relaxed) {
        tracing::info!("reflections: the title's grids are full already, left as they are");
    }
    UPSCALE_OWN.store(upscale(base).load(Relaxed), Relaxed);
    STOCK.store(0, SeqCst);
    BASE.store(base, Release);
    // SAFETY: the caller's; the bytes there were just checked, and each stub is made for its site.
    let written = unsafe {
        write_all(base, &to_write, |target, site| match site.change {
            Change::Data(new) => crate::loader::patch(target, site.stock, new),
            Change::Stub(stub) => crate::loader::call_stub_then(target, site.stock, &stub(base), &[]),
        })
    };
    match written {
        Ok(Ok(())) => {
            PLACED.store(if set == Set::Raw { 2 } else { 1 }, Release);
            Ok(())
        }
        Ok(Err((name, error))) => {
            BASE.store(0, Release);
            Err(format!("{name} not placed: {error}"))
        }
        Err(error) => {
            // (What stands still follows the byte.)
            PLACED.store(if set == Set::Raw { 2 } else { 1 }, Release);
            Err(error)
        }
    }
}

#[cfg(test)]
#[path = "reflections_tests.rs"]
mod tests;
