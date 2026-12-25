//! csr: a script that reads or writes through an object that is gone, at two more places of the title's script interpreter (build
//! 1.0.2.1), ends the call the game made into it as a `return 0` instead of ending the game. On by default; `LARP_SCRIPT_CALL_END=0`
//! leaves the crash.
//!
//! The players' reports have the interpreter fault at `+0x3de5030` (a read of field 0x2c of a null object, in a story mission) and at
//! `+0x3de5f4f` (a write through one), each at the same scene every time, and each inside a call the game made into a script. The third
//! such place, `+0x3de5cea`, is upstream's [`crate::script_null`] (it answers the one method call 0 where the script tests the answer);
//! this module takes only the two others, so the two never act on one fault.
//!
//! Such a call now ends as a last `return 0` of its function does ([`end_call`]): the result 0 at the arguments' start, the thread's
//! stack, locals and frame as before the call, the title's thread-local call list as many entries shorter, the thread's state "returned",
//! and the interpreter's own exit. What the script had left to do in that call is not done, so a step of a scene or a mission may be
//! skipped; the run goes on. Where the thread's frames do not let the unwinding be checked but the call is the game's all the same, the
//! call ends as the interpreter ends a function that has returned ([`Ending::Returned`]).
//!
//! All or none: every byte of the interpreter, its caller and the game's call into it that this reads its layout from is compared when the
//! title is mapped, before anything of it runs ([`end_faulting_script_calls`]); one that differs (another build, another patch first)
//! leaves both places to crash. At a fault only a read or write of the null page, at one of the two instructions (their bytes and the
//! exit's compared again), with the frame's slots agreeing with a call the game made (the thread, its stack field, its state "running",
//! both return addresses), is ended; any other fault ends the run as before. Each place is said in the log at its 1st, 2nd, 4th, 8th...
//! time, and the counts once more as the game ends ([`log_counts`]).
//!
//! Lineage: Clancy v1.11.0 (`clancy-loader/src/script_vm.rs` and the layout in `hooks.rs`, its `CLANCY_SCRIPT_FAULT`), as carried by
//! SHADDER v12.0 (`larp-loader/src/script_vm.rs`, by shadder6), both GPL-3.0-or-later; the layout and the ending are theirs, with their
//! tests. csr narrows it to the two places (theirs takes any null-page fault in the interpreter's body) and compares the code once, at
//! start, because the scene hook detours the game's call into the interpreter later (`scene/natives.rs`, a tail jump that keeps the frame).

use crate::crash::diagnostic_read;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed};
use windows_sys::Win32::Foundation::EXCEPTION_ACCESS_VIOLATION;
use windows_sys::Win32::System::Diagnostics::Debug::{CONTEXT, EXCEPTION_RECORD};

/// The interpreter's layout in build 1.0.2.1 (Clancy's `hooks::script`, checked against the build's code).
mod script {
    pub(super) const THREAD_SLOT: usize = 0x58;
    pub(super) const STACK_SLOT: usize = 0x70;
    pub(super) const R15_SLOT: usize = 0x510;
    pub(super) const RETURN_SLOT: usize = 0x518;
    pub(super) const CALLED_FROM: usize = 0x3de2054;
    pub(super) const WRAPPER_SLOT: usize = 0x588;
    pub(super) const WRAPPER_RETURN: usize = 0x5188f;
    pub(super) const STATE: usize = 0x10;
    pub(super) const RUNNING: u8 = 1;
    pub(super) const RETURNED: u8 = 2;
    pub(super) const FRAME: usize = 0x48;
    pub(super) const BASE_FRAME: usize = 0x50;
    pub(super) const LOCALS: usize = 0x70;
    pub(super) const STACK: usize = 0x90;
    pub(super) const FRAME_SIZE: usize = 0x38;
    pub(super) const FRAME_ARGUMENTS: usize = 0x10;
    pub(super) const FRAME_LOCALS: usize = 0x20;
    pub(super) const TLS_CALLS: usize = 0xb28;
    pub(super) const TLS_DEPTH: usize = 0xf30;
    pub(super) const TLS_OVERFLOW: usize = 0xf34;
    pub(super) const TLS_MAX_DEPTH: i32 = 0x80;
    /// The interpreter's exit: right after it sets the thread's state byte to 2 (`mov byte [rbp+0x10], 2`).
    pub(super) const EXIT: usize = 0x3de7d66;
    /// The code the layout is read from: the interpreter's entry, its frame's set-up, a return and its exit, the call list's pushes and
    /// pops, the game's call (`+0x3de1f10`) and the wrapper's call of it (`+0x51888`).
    pub(super) const CODE: &[(usize, &[u8])] = &[
        (0x3de256c, &[0x80, 0x79, 0x10, 0x01]),
        (0x3de25d0, &[0x4c, 0x8d, 0xad, 0x90, 0x00, 0x00, 0x00]),
        (0x3de25e1, &[0x48, 0x89, 0x6c, 0x24, 0x58, 0x4c, 0x89, 0x6c, 0x24, 0x70]),
        (
            0x3de6d1e,
            &[
                0x48, 0x8b, 0x45, 0x48, 0x48, 0x8b, 0x8d, 0x90, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x40, 0x10, 0x48, 0x8b, 0x49, 0xf8, 0x48, 0x89,
                0x08, 0x48, 0x8b, 0x45, 0x48, 0x48, 0x8b, 0x48, 0x10,
            ],
        ),
        (
            0x3de6d3c,
            &[
                0x48, 0x83, 0xc1, 0x08, 0x48, 0x89, 0x8d, 0x90, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x48, 0x20, 0x48, 0x89, 0x4d, 0x70, 0x48, 0x8d,
                0x48, 0xc8, 0x48, 0x3b, 0x45, 0x50, 0x48, 0x89, 0x4d, 0x48,
            ],
        ),
        (0x3de7c5e, &[0x65, 0x48, 0x8b, 0x04, 0x25, 0x58, 0x00, 0x00, 0x00, 0x48, 0x8b, 0x00, 0x48, 0x63, 0x80, 0x30, 0x0f, 0x00, 0x00]),
        (0x3de7ca2, &[0x48, 0xc7, 0x84, 0xc1, 0x28, 0x0b, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00]),
        (0x3de7cfd, &[0x8b, 0x80, 0x34, 0x0f, 0x00, 0x00]),
        EXIT_CODE[0],
        EXIT_CODE[1],
        (0x3de9bab, &[0xcc]),
        (0x3de1f10, &[0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x30]),
        (
            0x3de2021,
            &[0xe8, 0x6a, 0x03, 0x00, 0x00, 0x48, 0x8b, 0x46, 0x48, 0x48, 0x8b, 0x5e, 0x50, 0x48, 0x89, 0xf1, 0x48, 0x89, 0x46, 0x50],
        ),
        (0x3de204f, &[0xe8, 0xec, 0x04, 0x00, 0x00]),
        (0x3de205f, &[0x48, 0x8b, 0x86, 0x90, 0x00, 0x00, 0x00, 0x4c, 0x29, 0xf8, 0x74, 0x35, 0x80, 0x7e, 0x10, 0x02, 0x75, 0x2f]),
        (
            0x3de23c9,
            &[
                0x48, 0x8b, 0x83, 0x90, 0x00, 0x00, 0x00, 0x48, 0x89, 0x41, 0x10, 0x48, 0x8b, 0x43, 0x70, 0x48, 0x89, 0x41, 0x18, 0x48, 0x89,
                0x41, 0x20,
            ],
        ),
        (0x3de23ec, &[0x48, 0x83, 0x43, 0x70, 0x20]),
        (
            0x3de24a8,
            &[0x65, 0x48, 0x8b, 0x14, 0x25, 0x58, 0x00, 0x00, 0x00, 0x8d, 0x48, 0x01, 0x48, 0x8b, 0x12, 0x89, 0x8a, 0x30, 0x0f, 0x00, 0x00],
        ),
        (0x51872, &[0x8a, 0x5e, 0x10, 0xc6, 0x46, 0x10, 0x01]),
        (0x51888, &[0x41, 0xff, 0x92, 0x88, 0x00, 0x00, 0x00, 0x88, 0x5e, 0x10]),
    ];
    /// The state byte set to 2, the exit, and the interpreter's epilogue: compared again at each fault.
    pub(super) const EXIT_CODE: [(usize, &[u8]); 2] = [
        (0x3de7d5e, &[0xff, 0xc8, 0x89, 0x01, 0xc6, 0x45, 0x10, 0x02, 0xc5, 0xf8, 0x77, 0xe8, 0x92, 0x9d, 0x88, 0xfc]),
        (
            0x3de7d6e,
            &[
                0xc5, 0xf8, 0x28, 0xb4, 0x24, 0xc0, 0x04, 0x00, 0x00, 0x48, 0x81, 0xc4, 0xd8, 0x04, 0x00, 0x00, 0x5b, 0x5d, 0x5f, 0x5e, 0x41,
                0x5c, 0x41, 0x5d, 0x41, 0x5e, 0x41, 0x5f, 0xc3,
            ],
        ),
    ];
}

/// The two places: the instruction, whether the fault there is a write, and its bytes.
/// `mov edx, [rdx]` (a read of field 0x2c of a null object); `mov [rdx+r8+8], ecx` (a write through one).
const PLACES: [(usize, bool, &[u8]); 2] = [(0x3de5030, false, &[0x8b, 0x12]), (0x3de5f4f, true, &[0x42, 0x89, 0x4c, 0x02, 0x08])];

/// Addresses under this are no object: a null one plus a field's offset.
const NULL_PAGE_END: usize = 0x1_0000;

/// Frames of one call past which a thread is taken for something else.
const MOST_LEVELS: usize = 4096;

/// What [`call_end`] reads and [`end_call`] writes.
trait Memory {
    /// Fills `buf` from `at`, or says it cannot.
    fn read(&self, at: usize, buf: &mut [u8]) -> bool;
    /// Whether `len` bytes at `at` may be written.
    fn writable(&self, at: usize, len: usize) -> bool;
    /// Writes `bytes` at `at` (checked by [`Memory::writable`] first).
    fn write(&mut self, at: usize, bytes: &[u8]);

    fn word(&self, at: usize) -> Option<usize> {
        let mut b = [0u8; 8];
        self.read(at, &mut b).then(|| usize::from_le_bytes(b))
    }
    fn dword(&self, at: usize) -> Option<u32> {
        let mut b = [0u8; 4];
        self.read(at, &mut b).then(|| u32::from_le_bytes(b))
    }
    /// Whether every `(rva, bytes)` of `code` is at `base` as named.
    fn code_is(&self, base: usize, code: &[(usize, &[u8])]) -> bool {
        // No allocation: this runs in the exception handler too.
        let mut found = [0u8; 32];
        code.iter().all(|&(rva, want)| {
            found.get_mut(..want.len()).is_some_and(|found| base.checked_add(rva).is_some_and(|at| self.read(at, found)) && found == want)
        })
    }
}

/// The process's own memory: read through the kernel, written only where the address space's bookkeeping shows it read-write.
struct Live;

impl Memory for Live {
    fn read(&self, at: usize, buf: &mut [u8]) -> bool {
        at >= NULL_PAGE_END && diagnostic_read(at, buf)
    }
    fn writable(&self, at: usize, len: usize) -> bool {
        at >= NULL_PAGE_END && len > 0 && at.checked_add(len - 1).is_some_and(|last| writable(at) && writable(last))
    }
    fn write(&mut self, at: usize, bytes: &[u8]) {
        // SAFETY: checked writable by the caller; the title writes these fields from this thread too.
        unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), at as *mut u8, bytes.len()) };
    }
}

/// Whether the page of `address` is committed, read-write and no guard page.
fn writable(address: usize) -> bool {
    use windows_sys::Win32::System::Memory::{
        MEM_COMMIT, MEMORY_BASIC_INFORMATION, PAGE_EXECUTE_READWRITE, PAGE_GUARD, PAGE_READWRITE, VirtualQuery,
    };
    // SAFETY: a zeroed MEMORY_BASIC_INFORMATION is valid.
    let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: reads the address space's bookkeeping, not `address` itself.
    let n = unsafe { VirtualQuery(address as *const _, &mut info, size_of_val(&info)) };
    n != 0
        && info.State == MEM_COMMIT
        && info.Protect & PAGE_GUARD == 0
        && matches!(info.Protect & 0xff, PAGE_READWRITE | PAGE_EXECUTE_READWRITE)
}

/// A call the game made into a script, to be ended where the fault is.
#[derive(Debug, PartialEq, Eq)]
struct CallEnd {
    /// The script thread.
    thread: usize,
    /// The frame the game's call pushed (`thread+0x50`).
    base_frame: usize,
    /// Frames from it to the current one, both counted: what the thread-local call list took one each for.
    levels: usize,
    /// Where the result goes: the arguments' start, the caller's r15.
    result: usize,
    /// The thread's +0x70 before the base frame.
    locals: usize,
    /// Where the interpreter goes on: its exit.
    resume: usize,
}

/// How a fault's call ends: unwound by hand ([`end_call`]), or, where the frames do not let the unwinding be checked but the call is
/// the game's into the interpreter all the same, as the interpreter ends a function that has returned: the thread's state byte
/// "returned" and the interpreter's own exit, whose caller then puts the thread's stack back.
enum Ending {
    Unwound(CallEnd),
    Returned { thread: usize, resume: usize },
}

/// Which of [`PLACES`] a fault at `rva` is, its kind (0 read, 1 write) and address agreeing; `None` for any other.
fn place(rva: usize, kind: usize, address: usize) -> Option<usize> {
    if address >= NULL_PAGE_END {
        return None;
    }
    PLACES.iter().position(|&(at, write, _)| at == rva && kind == usize::from(write))
}

/// The script thread, if the frame's slots at `rsp` agree (the thread, its stack field, running) with the two return addresses of a
/// call the game made into the interpreter of the image at `base`.
fn in_a_call(memory: &impl Memory, base: usize, rsp: usize) -> Option<usize> {
    let at = |offset: usize| rsp.checked_add(offset);
    let thread = memory.word(at(script::THREAD_SLOT)?)?;
    let mut state = [0u8];
    if thread < NULL_PAGE_END
        || memory.word(at(script::STACK_SLOT)?)? != thread.checked_add(script::STACK)?
        || !memory.read(thread.checked_add(script::STATE)?, &mut state)
        || state[0] != script::RUNNING
        || memory.word(at(script::RETURN_SLOT)?)? != base.checked_add(script::CALLED_FROM)?
        || memory.word(at(script::WRAPPER_SLOT)?)? != base.checked_add(script::WRAPPER_RETURN)?
    {
        return None;
    }
    Some(thread)
}

/// The call's ending by hand, where the thread's frames, its result slot and its fields let every part of it be checked.
fn unwound(memory: &impl Memory, base: usize, rsp: usize, thread: usize) -> Option<CallEnd> {
    let at = |offset: usize| rsp.checked_add(offset);
    let frame = memory.word(thread + script::FRAME)?;
    let base_frame = memory.word(thread + script::BASE_FRAME)?;
    let depth = frame.checked_sub(base_frame)?;
    let levels = depth / script::FRAME_SIZE + 1;
    if base_frame < NULL_PAGE_END || !depth.is_multiple_of(script::FRAME_SIZE) || levels > MOST_LEVELS {
        return None;
    }
    // The base frame's result slot is the caller's r15, where it takes the results from, under the stack's top.
    let result = memory.word(base_frame + script::FRAME_ARGUMENTS)?;
    let top = memory.word(thread + script::STACK)?;
    if result < NULL_PAGE_END || result != memory.word(at(script::R15_SLOT)?)? || result > top {
        return None;
    }
    let locals = memory.word(base_frame + script::FRAME_LOCALS)?;
    let fields = [script::FRAME, script::BASE_FRAME, script::LOCALS, script::STACK];
    if !memory.writable(result, 8) || !memory.writable(thread + script::STATE, 1) || !fields.iter().all(|&f| memory.writable(thread + f, 8)) {
        return None;
    }
    Some(CallEnd { thread, base_frame, levels, result, locals, resume: base.checked_add(script::EXIT)? })
}

/// How the call of a fault at one of [`PLACES`] ends, or `None` where the frame is not the game's call into the interpreter.
fn ending(memory: &impl Memory, base: usize, rsp: usize) -> Option<Ending> {
    let thread = in_a_call(memory, base, rsp)?;
    if let Some(end) = unwound(memory, base, rsp, thread) {
        return Some(Ending::Unwound(end));
    }
    if !memory.writable(thread.checked_add(script::STATE)?, 1) {
        return None;
    }
    Some(Ending::Returned { thread, resume: base.checked_add(script::EXIT)? })
}

/// Ends `end`'s call as a last `return 0` of its function does: the result 0 at the arguments' start and the stack just above it, the
/// thread's locals and frame as before the base frame, the thread-local call list `levels` shorter (`tls`: the title's block of this
/// thread, 0 for none), the thread's state byte 2. The caller then sets the thread's rip to `end.resume`.
fn end_call(end: &CallEnd, memory: &mut impl Memory, tls: usize) {
    let word = |v: usize| v.to_le_bytes();
    memory.write(end.result, &word(0));
    memory.write(end.thread + script::STACK, &word(end.result + 8));
    memory.write(end.thread + script::LOCALS, &word(end.locals));
    memory.write(end.thread + script::FRAME, &word(end.base_frame - script::FRAME_SIZE));
    if tls >= NULL_PAGE_END {
        pop_tls_calls(memory, tls, end.levels);
    }
    memory.write(end.thread + script::STATE, &[script::RETURNED]);
}

/// Takes `levels` off the thread-local call list as that many returns do: the top entry cleared, then the overflow count down if there
/// is one, else the depth. Stops at a depth of 0 (as the returns do) or one out of range.
fn pop_tls_calls(memory: &mut impl Memory, tls: usize, levels: usize) {
    for _ in 0..levels {
        let Some(depth) = memory.dword(tls + script::TLS_DEPTH).map(|d| d as i32) else {
            return;
        };
        if !(1..=script::TLS_MAX_DEPTH).contains(&depth) {
            return;
        }
        let entry = tls + script::TLS_CALLS + depth as usize * 8;
        let Some(overflow) = memory.dword(tls + script::TLS_OVERFLOW) else {
            return;
        };
        if !memory.writable(entry, 8) || !memory.writable(tls + script::TLS_DEPTH, 8) {
            return;
        }
        memory.write(entry, &0u64.to_le_bytes());
        if overflow != 0 {
            memory.write(tls + script::TLS_OVERFLOW, &(overflow - 1).to_le_bytes());
        } else {
            memory.write(tls + script::TLS_DEPTH, &((depth - 1) as u32).to_le_bytes());
        }
    }
}

/// The title's thread-local block of this thread (`gs:[0x58]`, then its index, which the title's code reads as 0), or 0.
fn tls_block() -> usize {
    let array: usize;
    // SAFETY: the thread's TLS array pointer, a plain load.
    unsafe { std::arch::asm!("mov {}, gs:[0x58]", out(reg) array, options(nostack, readonly, preserves_flags)) };
    let Some(index) = crate::tls::title_tls_index() else { return 0 };
    array.checked_add(index as usize * 8).and_then(|at| Live.word(at)).unwrap_or(0)
}

/// Whether `LARP_SCRIPT_CALL_END` (its value) leaves the crash: an off word.
fn off(value: Option<&std::ffi::OsStr>) -> bool {
    value.is_some_and(|v| matches!(v.to_string_lossy().trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// Where the title is mapped, its code as [`script::CODE`] says; nought: both places are left to crash.
static TITLE: AtomicUsize = AtomicUsize::new(0);
/// The calls ended at each of [`PLACES`].
static ENDED: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];

/// Has such faults end their call in the title mapped at `base` (before any of it runs), if its code is the build's at every byte this
/// reads; whether it does.
fn end_faulting_script_calls(base: usize) -> bool {
    let on = !off(std::env::var_os("LARP_SCRIPT_CALL_END").as_deref()) && code_fits(&Live, base);
    TITLE.store(if on { base } else { 0 }, Relaxed);
    on
}

/// Every byte of [`script::CODE`] and [`PLACES`] at `base`.
fn code_fits(memory: &impl Memory, base: usize) -> bool {
    base != 0 && memory.code_is(base, script::CODE) && PLACES.iter().all(|&(rva, _, bytes)| memory.code_is(base, &[(rva, bytes)]))
}

/// For the crash handler: a fault at one of [`PLACES`] in a call the game made ends that call (`true`: go on at the interpreter's exit).
pub(crate) fn recover(record: &EXCEPTION_RECORD, ctx: &mut CONTEXT) -> bool {
    let base = TITLE.load(Relaxed);
    if base == 0 || record.ExceptionCode != EXCEPTION_ACCESS_VIOLATION || record.NumberParameters < 2 {
        return false;
    }
    let (kind, address) = (record.ExceptionInformation[0], record.ExceptionInformation[1]);
    let Some(rva) = (ctx.Rip as usize).checked_sub(base) else { return false };
    let Some(which) = place(rva, kind, address) else { return false };
    let (_, _, bytes) = PLACES[which];
    if !Live.code_is(base, &[(rva, bytes)]) || !Live.code_is(base, &script::EXIT_CODE) {
        return false;
    }
    let Some(ending) = ending(&Live, base, ctx.Rsp as usize) else {
        tracing::warn!("script: a fault at title+{rva:#x} (address {address:#x}) not in a call the game made into a script: left to crash");
        return false;
    };
    let (resume, levels, how) = match &ending {
        Ending::Unwound(end) => {
            end_call(end, &mut Live, tls_block());
            (end.resume, end.levels, "unwound")
        }
        Ending::Returned { thread, resume } => {
            Live.write(thread + script::STATE, &[script::RETURNED]);
            (*resume, 0, "as a returned function")
        }
    };
    ctx.Rip = resume as u64;
    let n = ENDED[which].fetch_add(1, Relaxed) + 1;
    if n.is_power_of_two() {
        let access = if kind == 1 { "wrote" } else { "read" };
        tracing::warn!(
            "script: a script {access} through an object that is gone (title+{rva:#x}, address {address:#x}) in a call the game made: \
             that call ended as a return of 0 ({how}, {levels} frames) and the game goes on; a step of a scene or mission may be skipped \
             ({n} so far; said at the 1st, 2nd, 4th... time; LARP_SCRIPT_CALL_END=0 leaves the crash)"
        );
    }
    true
}

/// Places this guard, the entity test's ([`crate::entity_guard`]) and the frame batch take's ([`crate::frame_batch_take`]) in the title mapped
/// at `base`, before any of it runs, and says whether each is on.
pub fn guard_faults(base: usize) {
    let calls = end_faulting_script_calls(base);
    let entities = crate::entity_guard::pass_unknown_models(base);
    let batches = crate::frame_batch_take::wait_for_contexts(base);
    let said = |on: bool, off: &'static str| if on { "on" } else { off };
    tracing::info!(
        "a script's fault through an object that is gone (title+0x3de5030, +0x3de5f4f): its call ends as a return of 0: {}; an entity of \
         an unknown model in the entity test (title+0x4aad563): no match: {}; a frame batch take on an empty pool (title+0x8f67e7): waits \
         for a context: {}",
        said(calls, "no (LARP_SCRIPT_CALL_END=0, or the code differs)"),
        said(entities, "no (LARP_ENTITY_GUARD=0, or the code differs)"),
        said(batches, "no (LARP_FRAME_BATCH_GUARD=0, or the code differs)")
    );
}

/// The faults these guards took over the whole run, once, as the game ends; nothing if there were none.
pub fn log_counts() {
    let [read, write] = [0, 1].map(|i| ENDED[i].load(Relaxed));
    let entities = crate::entity_guard::count();
    let (waited, broke) = crate::frame_batch_take::counts();
    if read + write + entities + waited + broke > 0 {
        tracing::warn!(
            "script and entity guards this run: {read} calls ended at title+0x3de5030, {write} at +0x3de5f4f; {entities} entities of an \
             unknown model passed; {waited} frame batch takes got a context back, {broke} did not (LARP_SCRIPT_CALL_END, LARP_ENTITY_GUARD, \
             LARP_FRAME_BATCH_GUARD)"
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memory of regions: the title's code where the interpreter's layout was read from, a script call's frame, its thread and its frames.
    struct Synthetic(Vec<(usize, Vec<u8>)>);

    impl Synthetic {
        /// The title's code at `base`, and the interpreter's frame at `rsp` in a call the game made into the script `thread`, `levels`
        /// frames deep, with a thread-local block at `tls` whose call list is `depth` long.
        fn of_a_call(base: usize, rsp: usize, thread: usize, levels: usize, tls: usize, depth: u32) -> Synthetic {
            let mut regions: Vec<(usize, Vec<u8>)> = script::CODE.iter().map(|&(rva, bytes)| (base + rva, bytes.to_vec())).collect();
            regions.extend(PLACES.iter().map(|&(rva, _, bytes)| (base + rva, bytes.to_vec())));
            let mut word = |at: usize, value: usize| regions.push((at, value.to_le_bytes().to_vec()));
            let (frames, stack) = (0x5000_0000, 0x6000_0000);
            word(rsp + script::THREAD_SLOT, thread);
            word(rsp + script::STACK_SLOT, thread + script::STACK);
            word(rsp + script::R15_SLOT, stack);
            // The interpreter's return into +0x3de1f10, and that one's into the wrapper.
            word(rsp + script::RETURN_SLOT, base + script::CALLED_FROM);
            word(rsp + script::WRAPPER_SLOT, base + script::WRAPPER_RETURN);
            word(thread + script::FRAME, frames + (levels - 1) * script::FRAME_SIZE);
            word(thread + script::BASE_FRAME, frames);
            word(thread + script::LOCALS, 0x7000_0400);
            word(thread + script::STACK, stack + 0x80);
            word(frames + script::FRAME_ARGUMENTS, stack);
            word(frames + script::FRAME_LOCALS, 0x7000_0000);
            word(stack, 0x1234);
            regions.push((thread + script::STATE, vec![script::RUNNING]));
            let mut list = vec![0u8; 0x1000];
            list[script::TLS_DEPTH..script::TLS_DEPTH + 4].copy_from_slice(&depth.to_le_bytes());
            for i in 1..=depth as usize {
                list[script::TLS_CALLS + i * 8..script::TLS_CALLS + i * 8 + 8].copy_from_slice(&[0xaa; 8]);
            }
            regions.push((tls, list));
            Synthetic(regions)
        }

        fn set(&mut self, at: usize, bytes: &[u8]) {
            self.0.retain(|(start, b)| at + bytes.len() <= *start || *start + b.len() <= at);
            self.0.push((at, bytes.to_vec()));
        }

        fn region(&self, at: usize, len: usize) -> Option<(usize, usize)> {
            self.0.iter().enumerate().find(|(_, (start, b))| at >= *start && at + len <= start + b.len()).map(|(i, (start, _))| (i, at - start))
        }
    }

    impl Memory for Synthetic {
        fn read(&self, at: usize, buf: &mut [u8]) -> bool {
            let Some((i, off)) = self.region(at, buf.len()) else {
                return false;
            };
            buf.copy_from_slice(&self.0[i].1[off..off + buf.len()]);
            true
        }
        fn writable(&self, at: usize, len: usize) -> bool {
            self.region(at, len).is_some()
        }
        fn write(&mut self, at: usize, bytes: &[u8]) {
            let (i, off) = self.region(at, bytes.len()).expect("written where it was checked");
            self.0[i].1[off..off + bytes.len()].copy_from_slice(bytes);
        }
    }

    // A player's report (RX 6650 XT): read 0x2c at +0x3de5030, with its rsp and the thread in rbp beside r13 = rbp + 0x90.
    const BASE: usize = 0x7ffe_3bc1_c000;
    const RSP: usize = 0xc3_1c5f_e420;
    const THREAD: usize = 0x9_35b8_d010;
    const TLS: usize = 0x1_0000_0000;

    fn end_of(memory: &Synthetic) -> Option<CallEnd> {
        let thread = in_a_call(memory, BASE, RSP)?;
        unwound(memory, BASE, RSP, thread)
    }

    #[test]
    fn only_the_two_places_with_their_access_count() {
        assert_eq!(place(0x3de5030, 0, 0x2c), Some(0));
        assert_eq!(place(0x3de5f4f, 1, 0x8), Some(1));
        // The other access, an execute fault, not the null page, upstream's place, another place of the body.
        assert_eq!(place(0x3de5030, 1, 0x2c), None);
        assert_eq!(place(0x3de5f4f, 0, 0x8), None);
        assert_eq!(place(0x3de5030, 8, 0x2c), None);
        assert_eq!(place(0x3de5030, 0, 0x1_0000), None);
        assert_eq!(place(0x3de5cea, 0, 0), None);
        assert_eq!(place(0x3de5031, 0, 0x2c), None);
    }

    #[test]
    fn the_code_is_compared_all_or_none() {
        let memory = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 1);
        assert!(code_fits(&memory, BASE));
        assert!(!code_fits(&memory, 0));
        let all = script::CODE.iter().copied().chain(PLACES.iter().map(|&(rva, _, b)| (rva, b)));
        for (rva, bytes) in all {
            for i in 0..bytes.len() {
                let mut changed = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 1);
                changed.set(BASE + rva + i, &[bytes[i] ^ 0xff]);
                assert!(!code_fits(&changed, BASE), "{rva:#x}+{i}");
            }
        }
    }

    #[test]
    fn a_null_object_in_a_call_the_game_made_ends_that_call() {
        let memory = Synthetic::of_a_call(BASE, RSP, THREAD, 3, TLS, 5);
        let end = CallEnd { thread: THREAD, base_frame: 0x5000_0000, levels: 3, result: 0x6000_0000, locals: 0x7000_0000, resume: BASE + script::EXIT };
        assert_eq!(end_of(&memory), Some(end));
    }

    #[test]
    fn a_call_whose_frames_do_not_check_ends_as_a_returned_function() {
        // The frame's slots and both return addresses as in every report, but the base frame's result slot is not the caller's r15.
        let mut memory = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 5);
        memory.set(RSP + script::R15_SLOT, &0x6000_0030usize.to_le_bytes());
        assert!(end_of(&memory).is_none());
        let Some(Ending::Returned { thread, resume }) = ending(&memory, BASE, RSP) else {
            panic!("no ending as a returned function");
        };
        assert_eq!((thread, resume), (THREAD, BASE + script::EXIT));
        // With frames that check, the unwinding by hand is the one taken.
        let full = Synthetic::of_a_call(BASE, RSP, THREAD, 3, TLS, 5);
        assert!(matches!(ending(&full, BASE, RSP), Some(Ending::Unwound(_))));
        // A frame that is not the game's call (another return address) ends the run as before.
        let mut other = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 5);
        other.set(RSP + script::WRAPPER_SLOT, &(BASE + 0x10).to_le_bytes());
        assert!(ending(&other, BASE, RSP).is_none());
    }

    #[test]
    fn the_call_ends_as_a_last_return_of_0_does() {
        let mut memory = Synthetic::of_a_call(BASE, RSP, THREAD, 3, TLS, 5);
        let end = end_of(&memory).unwrap();
        end_call(&end, &mut memory, TLS);
        assert_eq!(memory.word(0x6000_0000), Some(0), "the result");
        assert_eq!(memory.word(THREAD + script::STACK), Some(0x6000_0008), "the stack just above it");
        assert_eq!(memory.word(THREAD + script::LOCALS), Some(0x7000_0000), "the locals before the base frame");
        assert_eq!(memory.word(THREAD + script::FRAME), Some(0x5000_0000 - script::FRAME_SIZE), "the frame below it");
        let mut state = [0];
        assert!(memory.read(THREAD + script::STATE, &mut state) && state[0] == script::RETURNED);
        // Three frames: the call list five long goes to two, its three top entries cleared.
        assert_eq!(memory.dword(TLS + script::TLS_DEPTH), Some(2));
        for i in 1..=5 {
            let entry = memory.word(TLS + script::TLS_CALLS + i * 8).unwrap();
            assert_eq!(entry == 0, i > 2, "entry {i}");
        }
    }

    #[test]
    fn the_call_list_takes_its_overflow_down_first_and_stops_at_0() {
        let mut memory = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 0x80);
        memory.write(TLS + script::TLS_OVERFLOW, &2u32.to_le_bytes());
        pop_tls_calls(&mut memory, TLS, 3);
        assert_eq!(memory.dword(TLS + script::TLS_OVERFLOW), Some(0));
        assert_eq!(memory.dword(TLS + script::TLS_DEPTH), Some(0x7f));
        let mut memory = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 1);
        pop_tls_calls(&mut memory, TLS, 4);
        assert_eq!(memory.dword(TLS + script::TLS_DEPTH), Some(0));
    }

    #[test]
    fn any_other_frame_is_left_to_end_the_run() {
        let changed = |at: usize, bytes: &[u8]| {
            let mut memory = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 1);
            memory.set(at, bytes);
            end_of(&memory)
        };
        // A thread not running, a stack slot that is not its, a call the game did not make (other return addresses).
        assert!(changed(THREAD + script::STATE, &[script::RETURNED]).is_none());
        assert!(changed(RSP + script::STACK_SLOT, &(THREAD + 8).to_le_bytes()).is_none());
        assert!(changed(RSP + script::RETURN_SLOT, &(BASE + 0x3de2055).to_le_bytes()).is_none());
        assert!(changed(RSP + script::WRAPPER_SLOT, &(BASE + 0x1234).to_le_bytes()).is_none());
        // Frames that are not the call's: not whole frames above the base, below it, or a result slot that is not the caller's r15.
        assert!(changed(THREAD + script::FRAME, &(0x5000_0000usize + 8).to_le_bytes()).is_none());
        assert!(changed(THREAD + script::FRAME, &(0x5000_0000usize - 0x38).to_le_bytes()).is_none());
        assert!(changed(RSP + script::R15_SLOT, &0x6000_0008usize.to_le_bytes()).is_none());
        // The thread's fields must be writable.
        let mut memory = Synthetic::of_a_call(BASE, RSP, THREAD, 1, TLS, 1);
        memory.0.retain(|(start, _)| *start != THREAD + script::LOCALS);
        assert!(end_of(&memory).is_none());
    }

    #[test]
    fn the_layout_fits_the_checks() {
        // Every code check fits the 32 bytes the handler reads into.
        assert!(script::CODE.iter().chain(&script::EXIT_CODE).all(|(_, bytes)| !bytes.is_empty() && bytes.len() <= 32));
        assert!(PLACES.iter().all(|(_, _, bytes)| !bytes.is_empty() && bytes.len() <= 32));
        // The exit is right after the byte is set to 2, as the code checks have it.
        assert!(script::EXIT_CODE.iter().any(|&(rva, b)| rva + 8 == script::EXIT && b[4..8] == [0xc6, 0x45, 0x10, 0x02]));
        // Upstream's place is not one of these.
        assert!(PLACES.iter().all(|&(rva, ..)| rva != 0x3de5cea));
    }

    #[test]
    fn on_unless_an_off_word() {
        assert!(!off(None));
        assert!(!off(Some("1".as_ref())));
        assert!(off(Some("0".as_ref())));
        assert!(off(Some(" off ".as_ref())));
    }
}
