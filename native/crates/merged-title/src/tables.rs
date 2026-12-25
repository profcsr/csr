//! The sites larp's patches take from its game table (`crates/larp-game/src/hooks.rs`), for the one build they were checked on.
//! Every byte is compared again where a patch is placed.

/// The build every site here is of (BLAKE3 of its executable; upstream's `title::BUILD`).
pub const BUILD: &str = "b99f876b74d4a77f03af5f878223b27bd647b5c35a79d5decd9f716504239e93";

/// The render producer's 128-slot job ring (from funk-larp v2.2.0). The producer skips a barrier or a job when the ring is full; both check
/// sites hold the ring's lock in `rbx` and read the count again after the branch.
#[derive(Debug, Clone, Copy)]
pub struct PhaseQueue {
    /// The ring's lock and unlock functions (one argument, the lock, in `rcx`).
    pub lock: usize,
    pub unlock: usize,
    /// The ring's count (u32).
    pub queued: usize,
    /// Each check site: `mov eax, [queued]; cmp eax, 128; je skip`, compared whole.
    pub checks: [(usize, [u8; 17]); 2],
}

pub fn phase_queue(blake3_hex: &str) -> Option<PhaseQueue> {
    blake3_hex.eq_ignore_ascii_case(BUILD).then_some(PhaseQueue {
        lock: 0x4E9_B640,
        unlock: 0x4E9_B630,
        queued: 0x9C3_BE50,
        checks: [
            (0x43C_3B46, [0x8B, 0x05, 0x04, 0x83, 0x87, 0x05, 0x3D, 0x80, 0x00, 0x00, 0x00, 0x0F, 0x84, 0xAE, 0x00, 0x00, 0x00]),
            (0x43C_3C7C, [0x8B, 0x05, 0xCE, 0x81, 0x87, 0x05, 0x3D, 0x80, 0x00, 0x00, 0x00, 0x0F, 0x84, 0xA5, 0x03, 0x00, 0x00]),
        ],
    })
}

/// A function: its offset, its first whole instructions (five bytes or more), the offsets in those of RIP-relative displacements.
#[derive(Debug, Clone, Copy)]
pub struct Function {
    pub rva: usize,
    pub entry: &'static [u8],
    pub rip_relative: &'static [usize],
}

/// A job function replaced whole: where, its body's length to its `ret`, and FNV-1a (64-bit) of those bytes.
#[derive(Debug, Clone, Copy)]
pub struct NativeJob {
    pub function: Function,
    pub len: usize,
    pub fnv1a: u64,
}

/// The four job functions `native_jobs` replaces (RVAs and entries as PengVIn's table; bodies checked against the image's disassembly).
#[derive(Debug, Clone, Copy)]
pub struct NativeJobs {
    pub index_lookup: NativeJob,
    pub release_dependencies: NativeJob,
    pub recycle_buckets: NativeJob,
    pub sphere_select: NativeJob,
}

pub fn native_jobs(blake3_hex: &str) -> Option<NativeJobs> {
    blake3_hex.eq_ignore_ascii_case(BUILD).then_some(NativeJobs {
        // `push rsi`, `cmp dword [rcx+1Ch], 0`.
        index_lookup: NativeJob {
            function: Function { rva: 0x4_7DC0, entry: &[0x56, 0x83, 0x79, 0x1C, 0x00], rip_relative: &[] },
            len: 0xA1,
            fnv1a: 0xbd1b_7f67_0b71_ee6c,
        },
        // `movsx rax, dx`, `mov rdx, -220h`.
        release_dependencies: NativeJob {
            function: Function { rva: 0x4E5_3AD0, entry: &[0x48, 0x0F, 0xBF, 0xC2, 0x48, 0xC7, 0xC2, 0xE0, 0xFD, 0xFF, 0xFF], rip_relative: &[] },
            len: 0x14A,
            fnv1a: 0x4d73_464f_cd4a_537c,
        },
        // `push rsi`, `mov rax, [rcx+0F0010h]`.
        recycle_buckets: NativeJob {
            function: Function { rva: 0x55A_E100, entry: &[0x56, 0x48, 0x8B, 0x81, 0x10, 0x00, 0x0F, 0x00], rip_relative: &[] },
            len: 0x82,
            fnv1a: 0x0d09_123a_cd88_d51e,
        },
        // `push rsi`, `push rdi`, `sub rsp, 48h`.
        sphere_select: NativeJob {
            function: Function { rva: 0x54C_03E0, entry: &[0x56, 0x57, 0x48, 0x83, 0xEC, 0x48], rip_relative: &[] },
            len: 0x147,
            fnv1a: 0x245e_5781_0ed9_4c86,
        },
    })
}
