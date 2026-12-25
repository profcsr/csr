//! The stubs' code, run as the title runs it, and the places. After Beer RR's tests (vodka v0.9.2 `crates/larp-hle/src/beer.rs`,
//! GPL-3.0-or-later).
use super::*;
use iced_x86::{Code as Op, Decoder, DecoderOptions, FlowControl, Instruction, Register, RflagsBits};

fn stubs() -> impl Iterator<Item = (&'static Site, Vec<u8>)> {
    SITES.iter().filter_map(|site| match site.change {
        Change::Stub(stub) => Some((site, stub(0x1_4000_0000))),
        Change::Data(_) => None,
    })
}

fn decoded(bytes: &[u8]) -> Vec<Instruction> {
    let all: Vec<_> = Decoder::with_ip(64, bytes, 0x1000, DecoderOptions::NONE).iter().collect();
    assert!(all.iter().all(|i| !i.is_invalid()), "{bytes:02x?}");
    assert_eq!(all.iter().map(|i| i.len()).sum::<usize>(), bytes.len());
    all
}

/// The instructions of a stub on one side of its branch, up to its return.
fn path(bytes: &[u8], off: bool) -> Vec<Instruction> {
    let all = decoded(bytes);
    let branch = all.iter().position(|i| i.flow_control() == FlowControl::ConditionalBranch).unwrap();
    assert_eq!(all[branch].code(), Op::Jrcxz_rel8_64);
    let aim = all.iter().position(|i| i.ip() == all[branch].near_branch_target()).expect("a whole instruction");
    let from = if off { aim } else { branch + 1 };
    let mut path = all[..=branch].to_vec();
    for i in &all[from..] {
        path.push(*i);
        if i.flow_control() == FlowControl::Return {
            return path;
        }
    }
    panic!("the path does not return: {bytes:02x?}");
}

#[test]
fn a_stub_uses_no_register_but_rcx_and_gives_that_one_back() {
    for (site, bytes) in stubs() {
        assert!(bytes.len() <= 64, "{}: a stub's room", site.name);
        for off in [false, true] {
            let path = path(&bytes, off);
            let stack: Vec<_> = path.iter().filter(|i| i.is_stack_instruction()).map(|i| i.code()).collect();
            if site.name == "spatial_store" {
                assert_eq!(stack, [Op::Retnq], "it sets ecx, as the title's instruction does");
            } else {
                assert_eq!(stack, [Op::Push_r64, Op::Pop_r64, Op::Retnq], "{}", site.name);
                assert_eq!(path[0].code(), Op::Push_r64);
                assert_eq!(path[path.len() - 2].code(), Op::Pop_r64);
            }
        }
        assert!((5..=19).contains(&site.stock.len()), "{}", site.name);
        let mut info = iced_x86::InstructionInfoFactory::new();
        for i in decoded(&bytes) {
            let stack = i.is_stack_instruction();
            for used in info.info(&i).used_registers() {
                let register = used.register().full_register();
                let write = !matches!(used.access(), iced_x86::OpAccess::Read | iced_x86::OpAccess::CondRead);
                assert!(!write || register == Register::RCX || (stack && register == Register::RSP), "{}: {i:?}", site.name);
            }
        }
    }
}

#[test]
fn the_flags_are_the_ones_the_title_reads_behind_each_site() {
    for (site, bytes) in stubs() {
        for off in [false, true] {
            let path = path(&bytes, off);
            let changed = path.iter().fold(0, |all, i| all | i.rflags_modified());
            match site.name {
                // The code behind goes by flags set ahead of these (`spatial_store`: the `jnz` at +0x1EED744).
                "upscale_store" | "spatial_store" => assert_eq!(changed, 0, "{}", site.name),
                // These set them, as the last thing they do.
                _ => {
                    let [.., set, _pop, _ret] = &path[..] else { panic!("{}", site.name) };
                    let needed = if site.name == "cut_each_frame" { RflagsBits::ZF } else { RflagsBits::CF };
                    assert_ne!(set.rflags_modified() & needed, 0, "{}: {set:?}", site.name);
                    assert_eq!(changed, set.rflags_modified(), "{}", site.name);
                }
            }
        }
    }
}

#[test]
fn the_title_addresses_are_those_of_its_own_instructions() {
    for (site, at) in [("upscale_store", UPSCALE), ("cut_each_frame", HISTORY), ("no_screen_space", SCREEN_SPACE)] {
        let site = SITES.iter().find(|s| s.name == site).unwrap();
        let own = Decoder::with_ip(64, site.stock, site.rva as u64, DecoderOptions::NONE).decode();
        assert_eq!((own.len(), own.is_ip_rel_memory_operand()), (site.stock.len(), true), "{}", site.name);
        assert_eq!(own.ip_rel_memory_address(), at as u64, "{}", site.name);
    }
    let (rva, bytes) = SAMPLES_STORE;
    let store = Decoder::with_ip(64, bytes, rva as u64, DecoderOptions::NONE).decode();
    assert_eq!((store.code(), store.len(), store.op1_register()), (Op::Mov_rm32_r32, bytes.len(), Register::ECX));
    assert_eq!(store.ip_rel_memory_address(), SAMPLES as u64);
    assert!(SITES.iter().all(|s| s.rva + s.stock.len() <= rva || rva + bytes.len() <= s.rva), "left as it is");
}

#[test]
fn every_change_keeps_the_length_and_no_two_overlap() {
    for site in &SITES {
        if let Change::Data(new) = site.change {
            assert_eq!(site.stock.len(), new.len(), "{}", site.name);
            assert_ne!(site.stock, new, "{}", site.name);
        }
    }
    for (i, a) in SITES.iter().enumerate() {
        for b in &SITES[i + 1..] {
            assert!(a.rva + a.stock.len() <= b.rva || b.rva + b.stock.len() <= a.rva, "{} and {}", a.name, b.name);
        }
    }
    let names = |set: Set| set.sites().iter().map(|s| s.name).collect::<Vec<_>>();
    assert_eq!(names(Set::Filters), ["upscale_store", "spatial_store"]);
    assert_eq!(names(Set::Raw).len(), 7);
}

#[test]
fn another_build_is_left_as_it_is() {
    // SAFETY: no build of this hash, so nothing is read or written.
    let placed = unsafe { place("00", 0x1000, Set::Raw) };
    assert!(placed.is_err() && super::placed().is_none());
}

#[test]
fn a_site_that_fails_at_the_start_gives_every_one_before_it_back() {
    let size = SITES.len() * 0x20;
    let sites: Vec<Site> = SITES.iter().enumerate().map(|(i, s)| Site { name: s.name, rva: i * 0x20, stock: s.stock, change: Change::Data(&[]) }).collect();
    for fails in 0..=sites.len() {
        let bytes = Box::leak(vec![0u8; size.max(0x100)].into_boxed_slice());
        for site in &sites {
            bytes[site.rva..site.rva + site.stock.len()].copy_from_slice(site.stock);
        }
        let start = bytes.to_vec();
        let base = bytes.as_ptr() as usize;
        let count = std::cell::Cell::new(0);
        let all: Vec<&Site> = sites.iter().collect();
        // SAFETY: our own bytes, which nothing runs.
        let written = unsafe {
            write_all(base, &all, |target, site| {
                let at = count.replace(count.get() + 1);
                if at == fails {
                    return Err(crate::loader::DetourError::Protect(target));
                }
                crate::loader::patch(target, site.stock, &vec![0x90; site.stock.len()])
            })
        }
        .unwrap();
        // SAFETY: our own bytes.
        let now: Vec<u8> = (0..start.len()).map(|i| unsafe { ((base + i) as *const u8).read_volatile() }).collect();
        match sites.get(fails) {
            Some(site) => {
                assert_eq!(written.unwrap_err().0, site.name);
                assert_eq!(now, start);
            }
            None => assert!(written.is_ok() && now != start),
        }
    }
}

/// What a caller has in `rcx`.
const RCX: u64 = 0x5ee_d0ff_1234_5678;

/// Memory of ours laid out as the title's, as far as the stubs reach, and code to run them from.
struct Title {
    base: usize,
    code: usize,
}

impl Title {
    fn new() -> Self {
        use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_EXECUTE_READWRITE, PAGE_READWRITE, VirtualAlloc};
        // SAFETY: fresh memory of ours, kept for the test process: the pages the stubs address.
        unsafe {
            let base = VirtualAlloc(std::ptr::null(), 0x0700_0000, MEM_RESERVE, PAGE_READWRITE) as usize;
            assert_ne!(base, 0);
            for at in [UPSCALE, SCREEN_SPACE] {
                assert!(!VirtualAlloc((base + (at & !0xfff)) as *const _, 0x2000, MEM_COMMIT, PAGE_READWRITE).is_null());
            }
            let code = VirtualAlloc(std::ptr::null(), 0x1000, MEM_RESERVE | MEM_COMMIT, PAGE_EXECUTE_READWRITE) as usize;
            assert_ne!(code, 0);
            Self { base, code }
        }
    }

    /// Runs the stub of `name` as its site does, with the flags of comparing `a` with `b`, `held` in `xmm0` and `samples` at
    /// `[rbp+0x138]`. Gives `rcx`, which was [`RCX`], and what `seta`, `sete` and `setae` say behind it.
    fn run(&self, name: &str, (a, b): (u32, u32), held: f32, samples: u32) -> (u64, [bool; 3]) {
        let site = SITES.iter().find(|s| s.name == name).unwrap();
        let Change::Stub(stub) = site.change else { panic!() };
        let stub = stub(self.base);
        let mut frame = [0u8; 0x140];
        frame[0x138..0x13c].copy_from_slice(&samples.to_le_bytes());
        let (mut rcx, mut above, mut equal, mut not_below) = (RCX, 0u8, 0u8, 0u8);
        // SAFETY: the stub in an executable page of ours; it writes rcx and what it says, and returns.
        unsafe {
            std::ptr::copy_nonoverlapping(stub.as_ptr(), self.code as *mut u8, stub.len());
            std::arch::asm!(
                "push rbp",
                "mov rbp, {frame}",
                "cmp {a:e}, {b:e}",
                "call {code}",
                "seta {above}",
                "sete {equal}",
                "setae {not_below}",
                "pop rbp",
                frame = in(reg) frame.as_ptr(),
                a = in(reg) a,
                b = in(reg) b,
                code = in(reg) self.code,
                above = out(reg_byte) above,
                equal = out(reg_byte) equal,
                not_below = out(reg_byte) not_below,
                inout("rcx") rcx,
                in("xmm0") held,
            );
        }
        (rcx, [above, equal, not_below].map(|b| b != 0))
    }

    /// The title applies its settings, with a quality level of `samples`: through the stub, then by its own store.
    fn apply(&self, samples: u32) {
        let (rcx, _) = self.run("spatial_store", (1, 1), 0.0, samples);
        self.put(SAMPLES, rcx as u32);
    }

    fn put<T>(&self, at: usize, value: T) {
        // SAFETY: committed memory of ours.
        unsafe { ((self.base + at) as *mut T).write(value) }
    }
}

/// One test for all that turns the byte: it is one for the process.
#[test]
fn the_stubs_leave_the_filters_off_until_turned_and_follow_each_turn() {
    let title = Title::new();
    let flags = |(a, b): (u32, u32)| [a > b, a == b, a >= b];
    let pairs = [(2, 1), (1, 1), (1, 2)];
    assert!(!is_stock() && !is_off(), "no title yet");
    turn(true);
    assert!(!stock(), "nothing to turn without a title");
    BASE.store(title.base, Release);

    title.put(HISTORY, 0u8);
    title.put(SCREEN_SPACE, 0.5f32);
    for pair in pairs {
        title.put(UPSCALE, 7u8);
        assert_eq!(title.run("upscale_store", pair, 0.0, 0), (RCX, flags(pair)));
        assert_eq!(upscale(title.base).load(Relaxed), 0, "traced at the full size whatever the title finds");
        assert_eq!(UPSCALE_OWN.load(Relaxed), u8::from(pair.0 > pair.1), "and what it found is kept");
        assert_eq!(title.run("spatial_store", pair, 0.0, 9), (0, flags(pair)));
    }
    title.apply(9);
    assert_eq!(samples(title.base).load(Relaxed), 0, "no spatial filter");
    assert!(is_off());
    let (rcx, set) = title.run("cut_each_frame", (1, 1), 0.0, 0);
    assert!(rcx == RCX && !set[1], "the history is cut");
    let (rcx, set) = title.run("no_screen_space", (1, 1), 0.9, 0);
    assert!(rcx == RCX && !set[2], "nothing comes from the screen");
    assert!(!is_stock());

    // A quality change took "2 above 1" last while the filters were off.
    title.run("upscale_store", (2, 1), 0.0, 0);
    turn(true);
    assert!(stock());
    assert_eq!(upscale(title.base).load(Relaxed), 1, "as the title's own instruction left it");
    assert!(!is_stock() && !is_off(), "its settings are not applied yet");
    title.apply(0);
    assert!(!is_stock(), "a level without samples filters nothing, whatever ran");
    for pair in pairs {
        assert_eq!(title.run("upscale_store", pair, 0.0, 0), (RCX, flags(pair)));
        assert_eq!(upscale(title.base).load(Relaxed), u8::from(pair.0 > pair.1));
        assert_eq!(title.run("spatial_store", pair, 0.0, 9), (9, flags(pair)));
    }
    assert!(!is_stock(), "the stub ran, but the title has not stored what it gave");
    title.apply(4);
    assert!(is_stock());
    upscale(title.base).store(9, Relaxed);
    assert!(!is_stock(), "only looks");
    assert_eq!(upscale(title.base).load(Relaxed), 9);
    title.run("upscale_store", (2, 1), 0.0, 0);
    assert!(is_stock(), "the title put it right");
    for (value, equal) in [(0u8, true), (1, false)] {
        title.put(HISTORY, value);
        let (rcx, set) = title.run("cut_each_frame", (2, 1), 0.0, 0);
        assert_eq!((rcx, set[1]), (RCX, equal));
    }
    for (held, taken) in [(0.4f32, false), (0.5, true), (0.6, true)] {
        let (rcx, set) = title.run("no_screen_space", (1, 2), held, 0);
        assert_eq!((rcx, set[2]), (RCX, taken));
    }

    // Ray Reconstruction on again: off at once, and its settings without samples.
    turn(false);
    assert_eq!(upscale(title.base).load(Relaxed), 0);
    assert!(!is_off(), "the title's samples stand until it applies its settings");
    title.apply(4);
    assert!(is_off() && !is_stock());

    BASE.store(0, Release);
    STOCK.store(0, Relaxed);
    UPSCALE_OWN.store(1, Relaxed);
}

#[test]
fn every_stub_is_placed_over_its_site() {
    let title = Title::new();
    for (n, (site, bytes)) in stubs().enumerate() {
        let at = title.code + 0x800 + 32 * n;
        // SAFETY: a page of ours that nothing runs.
        unsafe {
            std::ptr::copy_nonoverlapping(site.stock.as_ptr(), at as *mut u8, site.stock.len());
            crate::loader::call_stub_then(at, site.stock, &bytes, &[]).unwrap_or_else(|e| panic!("{}: {e}", site.name));
            assert_eq!(*(at as *const u8), 0xe8, "{}", site.name);
        }
    }
}
