//! Fast-math options of the launcher, all off unless asked (each a picture risk, never a
//! default): which LLVM fast-math flags a program's f32 arithmetic is written with
//! ([`flags`]).
//!
//! - `LARP_FAST_FP=1` ([`super::fast_fp`]): flags `0x19` (unsafe algebra, nsz, arcp) on every
//!   program, outside the strict cones (`bitcode::Module::strict_fp_insts`).
//! - `LARP_FAST_FP=full`: flags `0x1f`, LLVM's `fast` (nnan and ninf too), the value vodka and
//!   tequila give their `FAST_FP` pass (`LARP_SHADER_OPT` bit 512, and `LARP_AMD_FAST_FP=1`,
//!   which forces it on Radeon), on every program. The compiler may then drop NaN and infinity
//!   tests, so a NaN or an infinity of one pixel can spread (vodka-rdna's issues #22, #23,
//!   #38: black patches on RX 6000 with this form, which is why vodka-rdna and ours keep
//!   `0x19` for `1`).
//! - `LARP_SHADER_FAST_FP_LIST` (off unless set; RDNA 2 hosts only): the same flags for a list
//!   of programs only. `rdna2`: vodka PR #3953's 54 programs ([`RDNA2_LIST`]) with `0x19`;
//!   `rdna2-full`: the same programs with `0x1f` (LLVM's `fast`: nnan and ninf too), the flags
//!   vodka gives them, under which the compiler may drop NaN and infinity tests (vodka-rdna's
//!   issues #22, #23, #38: black patches on RX 6000 with that form on every program); a list of
//!   16-digit hashes (`0x` optional, separated by commas or spaces): those programs with
//!   `0x19` (vodka's `LARP_AMD_FAST_FP_LIST`, to find the program of a NaN spot).
//!
//! Only the flags are taken from vodka. Its `FAST_FP` also lowers the f16 narrowing, max/min,
//! med3, frac and the trig turns without their exact forms, folds f32 algebra in the clean-up
//! and contracts multiply-adds; vodka #3953's measurement (an RX 6600: GPU -7.4 % per frame,
//! a53a7977fe762268 7.44 -> 5.35 ms) was taken with all of that and with its host multiply
//! for the legacy (0 x anything = 0) family, which are not here: what the flags alone give
//! on these programs is not measured (RGA over every program with `LARP_FAST_FP=1`: -0.3 %
//! instructions). Part of the translation: `LARP_SHADER_FAST_FP_LIST` is in
//! [`crate::SWITCHES`] and its value as this host takes it in [`super::jaxe92_key`].

use std::sync::OnceLock;

/// [`super::fast_fp`]'s flags: unsafe algebra (`0x1`), no signed zeros (`0x8`), allow
/// reciprocal (`0x10`). No nnan or ninf, so AMD's compiler keeps NaN and Inf guards.
pub(crate) const SAFE: u64 = 0x19;
/// LLVM 3.7's `fast`: [`SAFE`] and no NaNs (`0x2`), no infinities (`0x4`).
pub(crate) const FULL: u64 = 0x1f;

/// vodka PR #3953's list (`FAST_FP_LIST`, crates/csr-translator/src/emit/mod.rs there): the
/// programs whose loops its fast math shortened by about a third on gfx1032 (RGA 2.15,
/// RX 6600) and that showed no NaN or Inf spread in play on that one card.
pub(crate) const RDNA2_LIST: [u64; 54] = [
    0x052a2316a03b9ba1,
    0x0753e7f1ebeb1681,
    0x0926a680fc26dcba,
    0x0a5d4f9047b3dce4,
    0x0bb64e3e583c4899,
    0x0d0e7097e89fd890,
    0x17e736204a05a105,
    0x19c48e8df2525284,
    0x1cd9bc634417a981,
    0x1f7d589e25ac7ae7,
    0x26b8bbb2e7ae4dc6,
    0x2c3c2602cf51d780,
    0x2fe078146e7045ff,
    0x3b9d6c2ddaae83d8,
    0x43e24028d4a1faef,
    0x488b12f581b37bfc,
    0x4a55d212cc63c4ad,
    0x5002dc855d7c1bdd,
    0x511b165e8c6f13f1,
    0x59b1ba494f18c894,
    0x5a51983c7d66607b,
    0x5cf00dc39042edaf,
    0x5d31643ffcd84085,
    0x6336cb3769fc53d7,
    0x64ea0f3428db6a24,
    0x6539386abadf88c7,
    0x6f225b641c5b0708,
    0x776d835da5ffa646,
    0x78a7a69c077ecfdc,
    0x7a071f906f98311b,
    0x84eafa50504bc9ef,
    0x87df99711607dd60,
    0x89cc3adb9b3b587e,
    0x8bbcbda6008eaa37,
    0x8cb27ccf2d50c606,
    0x915ed81ea580a276,
    0x919bafe017d59512,
    0x9a6eb0b35e956927,
    0x9d4962b03185c07b,
    0xa47d0bb7c7e1e8ca,
    0xa5399b214713f180,
    0xa53a7977fe762268,
    0xa5dcdb5ab74beaeb,
    0xa9a0b814cd938ec0,
    0xab619d0b7b7684d2,
    0xb74ef432b1989b12,
    0xb80cd30e37e3fa05,
    0xba8d7e9186d13c60,
    0xbff8660bf8e29c26,
    0xccb2ef0f61223a15,
    0xd43289c11944a7a1,
    0xebd66fe3453f755d,
    0xf3c00fa863debb3b,
    0xfd46520032208bed,
];

/// What `LARP_SHADER_FAST_FP_LIST` asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Asked {
    /// Unset, empty, `0`/`off`/`false`, or a value read as nothing: no program.
    Off,
    /// `rdna2` ([`SAFE`]) or `rdna2-full` ([`FULL`]): the programs of [`RDNA2_LIST`].
    Rdna2 { flags: u64 },
    /// A list of hashes: those programs, with [`SAFE`].
    Named(Vec<u64>),
}

/// `LARP_SHADER_FAST_FP_LIST`'s value (case and spaces around it ignored).
pub(crate) fn parse(value: Option<&str>) -> Asked {
    let Some(value) = value.map(|v| v.trim().to_ascii_lowercase()) else {
        return Asked::Off;
    };
    match value.as_str() {
        "" | "0" | "off" | "false" | "no" => Asked::Off,
        "rdna2" | "1" | "on" | "true" => Asked::Rdna2 { flags: SAFE },
        "rdna2-full" => Asked::Rdna2 { flags: FULL },
        list => {
            let hashes = super::parse_hash_list(Some(list));
            if hashes.is_empty() { Asked::Off } else { Asked::Named(hashes) }
        }
    }
}

/// `LARP_SHADER_FAST_FP_LIST` as this process reads it once. (The translator does not log;
/// the run's environment, which the log of the run begins with, names it.)
pub(crate) fn asked() -> &'static Asked {
    static ASKED: OnceLock<Asked> = OnceLock::new();
    ASKED.get_or_init(|| parse(std::env::var("LARP_SHADER_FAST_FP_LIST").ok().as_deref()))
}

/// `LARP_FAST_FP=full` ([`FULL`] in place of [`SAFE`] for [`super::fast_fp`]), read once.
pub(crate) fn fast_fp_full() -> bool {
    static FULL_ASKED: OnceLock<bool> = OnceLock::new();
    *FULL_ASKED.get_or_init(|| std::env::var("LARP_FAST_FP").is_ok_and(|v| v.trim() == "full"))
}

/// `LARP_FAST_FP`'s flags: none off, [`FULL`] for `full`, else [`SAFE`].
fn global_flags(on: bool, full: bool) -> u64 {
    match (on, full) {
        (false, _) => 0,
        (true, true) => FULL,
        (true, false) => SAFE,
    }
}

/// Whether the host is the one the list is for: an AMD RDNA 2 card (as the device told).
fn host_rdna2() -> bool {
    super::lower::host_is_amd() && super::lower::host_amd_arch() == super::lower::AmdArch::Rdna2
}

/// The flags the list gives program `hash` (0: none), on an RDNA 2 host (`rdna2`) or not.
pub(crate) fn listed_flags(asked: &Asked, rdna2: bool, hash: u64) -> u64 {
    if !rdna2 || hash == 0 {
        return 0;
    }
    match asked {
        Asked::Off => 0,
        Asked::Rdna2 { flags } if RDNA2_LIST.contains(&hash) => *flags,
        Asked::Rdna2 { .. } => 0,
        Asked::Named(list) if list.contains(&hash) => SAFE,
        Asked::Named(_) => 0,
    }
}

/// The fast-math flags the f32 arithmetic of the program being translated on this thread is
/// written with: [`super::fast_fp`]'s ([`SAFE`], or [`FULL`] with `LARP_FAST_FP=full`), and
/// the list's for this program on this host; 0 (the console's arithmetic, as without any of
/// them) when nothing asks.
pub(crate) fn flags() -> u64 {
    let global = global_flags(super::fast_fp(), fast_fp_full());
    let asked = asked();
    let listed = if *asked == Asked::Off {
        0
    } else {
        listed_flags(asked, host_rdna2(), super::by_hash::current_hash())
    };
    global | listed
}

/// `LARP_SHADER_FAST_FP_LIST` as this host takes it, for [`super::jaxe92_key`]: `None` off or
/// on another host (where it translates nothing differently).
pub(crate) fn key() -> Option<&'static str> {
    match asked() {
        Asked::Off => None,
        _ if !host_rdna2() => None,
        Asked::Rdna2 { flags } if *flags == FULL => Some("LARP_SHADER_FAST_FP_LIST=rdna2-full"),
        Asked::Rdna2 { .. } => Some("LARP_SHADER_FAST_FP_LIST=rdna2"),
        Asked::Named(_) => Some("LARP_SHADER_FAST_FP_LIST=named"),
    }
}

#[test]
fn the_list_is_off_unless_asked() {
    assert_eq!(parse(None), Asked::Off);
    assert_eq!(parse(Some("")), Asked::Off);
    assert_eq!(parse(Some(" 0 ")), Asked::Off);
    assert_eq!(parse(Some("off")), Asked::Off);
    assert_eq!(parse(Some("nonsense")), Asked::Off);
    assert_eq!(parse(Some("rdna2")), Asked::Rdna2 { flags: SAFE });
    assert_eq!(parse(Some(" RDNA2 ")), Asked::Rdna2 { flags: SAFE });
    assert_eq!(parse(Some("rdna2-full")), Asked::Rdna2 { flags: FULL });
    assert_eq!(
        parse(Some("0xa53a7977fe762268, 7a071f906f98311b")),
        Asked::Named(vec![0xa53a7977fe762268, 0x7a071f906f98311b])
    );
}

#[test]
fn fast_fp_full_gives_llvm_fast_and_one_keeps_the_safe_flags() {
    assert_eq!(global_flags(false, false), 0);
    assert_eq!(global_flags(false, true), 0, "full is read only when the switch is on");
    assert_eq!(global_flags(true, false), 0x19);
    assert_eq!(global_flags(true, true), 0x1f);
}

#[test]
fn only_listed_programs_on_rdna2_take_flags() {
    let listed = 0xa53a7977fe762268;
    let other = 0x0123456789abcdef;
    let rdna2 = Asked::Rdna2 { flags: SAFE };
    assert_eq!(listed_flags(&rdna2, true, listed), SAFE);
    assert_eq!(listed_flags(&rdna2, true, other), 0, "a program outside the list");
    assert_eq!(listed_flags(&rdna2, false, listed), 0, "another host");
    assert_eq!(listed_flags(&rdna2, true, 0), 0, "outside a program");
    assert_eq!(listed_flags(&Asked::Rdna2 { flags: FULL }, true, listed), FULL);
    assert_eq!(listed_flags(&Asked::Off, true, listed), 0);
    let named = Asked::Named(vec![other]);
    assert_eq!(listed_flags(&named, true, other), SAFE);
    assert_eq!(listed_flags(&named, true, listed), 0);
    assert_eq!(listed_flags(&named, false, other), 0);
}

#[test]
fn the_rdna2_list_is_vodkas_54_distinct_programs() {
    let mut list = RDNA2_LIST.to_vec();
    list.sort_unstable();
    list.dedup();
    assert_eq!(list.len(), 54);
    assert!(!RDNA2_LIST.contains(&0));
    assert_eq!(SAFE & FULL, SAFE, "the full flags are a superset of the safe ones");
}
