//! `LARP_GI_DISOCCLUSION_FIX` (off unless asked): a better start for the pixels the title's
//! temporal pass of bounced light (`34fb51b8a0312e82`, CS_ScreenProbes_TemporalResolve) has no
//! history for. Not the console's picture: it changes what that pass stores.
//!
//! The pass, as the console runs it (0x04f4-0x11b4 of its code): a pixel whose reprojected
//! taps all fail (`wSum <= 0`, or its last place off the screen) keeps this frame's single raw
//! sample as its light (`diffOut = curDiff`) with a history of one frame, and needs about eight
//! frames to settle: the dark, speckled trail beside the player against pale surfaces while
//! the camera turns, and behind moving cars (vodka #2981, #462). The title's own design; the
//! translation reproduces it as it is.
//!
//! The fix is vodka #3801 by sanleesam (GPL-3.0, `shaders/replace/34fb51b8a0312e82.compute.hlsl`
//! there; reviewed by Kal0s-design and skuza-oss), carried over to the console code this
//! translator runs (no replacement shader): taps on a disc around the pixel, on the same
//! surface (depth plane, normal, surface class), give
//! - a pixel without history whose neighbours in front stand still in the world: the
//!   neighbours' converged light of the frame before (16 taps, each by its own motion vector),
//!   blended in as if nine frames had been seen there (diffuse, specular and the half-size
//!   colour);
//! - one uncovered by something that moves (or that was behind the camera): the average of
//!   the neighbours' light of this frame;
//! - a history of five frames or less: this frame's light averaged over 8 taps before the
//!   title's own blend.
//!
//! With the two points its review raised fixed here: a tap in front whose position in the
//! frame before has no meaning (`c.z` 0 or NaN, a distance NaN) counts as moving, never as
//! standing still; and a tap of another surface class is refused before it adds anything, on
//! both paths.
//!
//! How: the console code gets four jumps (each in place of one instruction, which the block
//! jumped to runs first or last) into GFX10 code added after its end ([`program`]); the
//! translation then treats it as the program's own. Only registers the program never names
//! are used (v100-v206, s77-s87, s96-s105); VCC is kept. Off, nothing changes: no code is
//! added and the program's key is as before (the added code is in [`super::by_hash`]'s key of
//! this program only when on).

use crate::gfx10::{Encoding, Instruction};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU8, Ordering};

/// The program's GFX10 code as stored: its length and FNV-1a ([`super::by_hash::code_key`]).
pub const LEN: usize = 7808;
const FNV: u64 = 0xe36f_ad00_adf6_e332;

/// The settings' value (`gi_disocclusion_fix`, F10), given before the first translation:
/// 0 none, 1 off, 2 on.
static ASKED: AtomicU8 = AtomicU8::new(0);

/// The F10 row's value, given at the start (`None`: its default, off). The variable wins over
/// it; a change after the first translation waits for the next start.
pub fn ask(on: Option<bool>) {
    ASKED.store(
        match on {
            None => 0,
            Some(false) => 1,
            Some(true) => 2,
        },
        Ordering::Relaxed,
    );
}

/// Whether the fix is on for this run: `LARP_GI_DISOCCLUSION_FIX` (`1`, `on`, `true`, `yes`;
/// anything else off), else the F10 row ([`ask`]). Read once.
pub fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| match std::env::var("LARP_GI_DISOCCLUSION_FIX") {
        Ok(v) => matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"),
        Err(_) => ASKED.load(Ordering::Relaxed) == 2,
    })
}

/// Whether `stored` (a program's GFX10 code as stored) is the program the fix is for.
pub fn applies(stored: &[u8]) -> bool {
    stored.len() == LEN && super::by_hash::code_key(stored) == FNV && hooks_match(stored)
}

/// The code the translation builds from, with the fix when on and `stored` is its program
/// (`code`: `stored` with the rules of [`super::by_hash`] already in it).
pub(crate) fn patch(stored: &[u8], code: &mut Vec<u8>) {
    if on() && applies(stored) {
        apply(code);
    }
}

/// What [`super::by_hash`] keys the program with when the fix is on: the added code.
pub(crate) fn key_words(stored: &[u8]) -> Option<&'static [u32]> {
    (on() && applies(stored)).then(|| program().as_slice())
}

/// `stored` with the fix, whatever the switch says (offline checks); `None` for any other
/// program.
pub fn patched(stored: &[u8]) -> Option<Vec<u8>> {
    applies(stored).then(|| {
        let mut code = stored.to_vec();
        apply(&mut code);
        code
    })
}

/// Any code of the program's length with the jumps and the added code, unchecked (offline
/// checks of the added code without the title's files); `None` for another length.
pub fn patched_unchecked(code: &[u8]) -> Option<Vec<u8>> {
    (code.len() == LEN).then(|| {
        let mut code = code.to_vec();
        apply(&mut code);
        code
    })
}

/// The instructions the jumps replace, in place, as [`applies`] expects them (offline checks).
pub fn replaced() -> Vec<(usize, Vec<u32>)> {
    HOOKS.iter().zip(hook_words()).map(|(&(at, _), w)| (at, w.clone())).collect()
}

fn apply(code: &mut Vec<u8>) {
    let words = program();
    let base = LEN;
    for (&(at, block), replaced) in HOOKS.iter().zip(hook_words()) {
        let to = base + 4 * entries()[block as usize];
        let jump = sopp_word("s_branch", branch_imm(at, to));
        code[at..at + 4].copy_from_slice(&jump.to_le_bytes());
        for k in (at + 4..at + 4 * replaced.len()).step_by(4) {
            code[k..k + 4].copy_from_slice(&S_NOP.to_le_bytes());
        }
    }
    code.truncate(base);
    for w in words {
        code.extend_from_slice(&w.to_le_bytes());
    }
}

const S_NOP: u32 = 0xBF80_0000;

/// The four blocks of the added code, by the place that jumps to each.
#[derive(Clone, Copy)]
enum Block {
    Young = 0,
    Fill = 1,
    Spec = 2,
    Half = 3,
}

/// `v_mov_b32 v24, s41` (0x1114): the blend's limit of history, just before the blend of
/// diffuse light (0x1118-0x11b0) where this frame's light is v22, v21, v20 (red, green, blue).
const AT_YOUNG: usize = 0x1114;
/// `s_load_dwordx8 s[8:15], s[72:73], 0x100` (0x11d0): where every lane meets after the
/// reprojection, the diffuse light v22, v21, v20 and the history v36 about to be stored.
const AT_FILL: usize = 0x11d0;
/// `s_mov_b32 exec_lo, s21` (0x1630): the specular light, tone mapped (v15, v14, v13), after
/// the title's blend and before its inverse.
const AT_SPEC: usize = 0x1630;
/// `s_mov_b32 exec_lo, s9` (0x1c90): the half-size 6-5-5 colour (v0, v15, v1) after the
/// title's blend and before it is packed.
const AT_HALF: usize = 0x1c90;

static HOOK_WORDS: OnceLock<[Vec<u32>; 4]> = OnceLock::new();

fn hook_words() -> &'static [Vec<u32>; 4] {
    HOOK_WORDS.get_or_init(|| {
        let mut a = Asm::new(0);
        a.vop1("v_mov_b32", 24, S(41));
        let young = a.take();
        a.smem("s_load_dwordx8", 8, 72, 0x100);
        let fill = a.take();
        a.sop1("s_mov_b32", EXEC_LO, S(21));
        let spec = a.take();
        a.sop1("s_mov_b32", EXEC_LO, S(9));
        let half = a.take();
        [young, fill, spec, half]
    })
}

/// The four places, in the order of [`hook_words`].
const HOOKS: [(usize, Block); 4] =
    [(AT_YOUNG, Block::Young), (AT_FILL, Block::Fill), (AT_SPEC, Block::Spec), (AT_HALF, Block::Half)];

/// The instructions the jumps replace are where they were read: the program is the one.
fn hooks_match(stored: &[u8]) -> bool {
    HOOKS.iter().zip(hook_words()).all(|(&(at, _), words)| {
        words.iter().enumerate().all(|(k, &w)| {
            stored.get(at + 4 * k..at + 4 * k + 4).is_some_and(|b| b == w.to_le_bytes())
        })
    })
}

// ---- the added code -------------------------------------------------------------------------

static PROGRAM: OnceLock<(Vec<u32>, [usize; 4])> = OnceLock::new();

/// The added code, placed after the program's end (byte [`LEN`]).
pub fn program() -> &'static Vec<u32> {
    &built().0
}

fn entries() -> &'static [usize; 4] {
    &built().1
}

fn built() -> &'static (Vec<u32>, [usize; 4]) {
    PROGRAM.get_or_init(|| {
        let hooks = hook_words();
        let mut a = Asm::new(LEN);
        let mut entries = [0; 4];
        entries[Block::Young as usize] = a.here();
        young(&mut a, &hooks[0]);
        entries[Block::Fill as usize] = a.here();
        fill(&mut a, &hooks[1]);
        entries[Block::Spec as usize] = a.here();
        spec(&mut a, &hooks[2]);
        entries[Block::Half as usize] = a.here();
        half(&mut a, &hooks[3]);
        (a.finish(), entries)
    })
}

// The program's own registers the blocks read (0x0248-0x0460, 0x0d48-0x0d88, 0x14a4).
const PIX_X: u8 = 0; // v0, v1: the pixel (u32)
const POS: [u8; 3] = [18, 19, 14]; // the view-relative position
const NRM: [u8; 3] = [12, 13, 17]; // the normal
const LINZ: u8 = 10; // linear depth
const CLASS: u8 = 15; // the surface class (u32)
const PREV_UV: [u8; 2] = [6, 7]; // the reprojected place
const NO_WSUM: u8 = 40; // 1.0: no tap of history (inside the screen), else 0
const HIST: u8 = 37; // the history count of the taps (i32)
const EFF_HIST: u8 = 36; // the history count stored (i32)
const DIFF: [u8; 3] = [22, 21, 20]; // diffuse light, red green blue
const TONE_SCALE: u8 = 42; // the specular tone map's scale
const TM_SPEC: [u8; 3] = [15, 14, 13]; // tone-mapped specular, red green blue
const HALF_C: [u8; 3] = [0, 15, 1]; // half-size colour, 6-5-5 channels
// The program's descriptors and tables.
const TAB4: u8 = 4; // s[4:5]
const TAB5: u8 = 72; // s[72:73]
const CB_MAIN: u8 = 60; // s[60:63]
const CAM: u8 = 56; // s[56:59]
const PREV_EXP: u8 = 64; // s[64:67]
const EXPOSURE: u8 = 74; // s74: this frame's exposure
// Textures: (table, byte offset of the descriptor).
const T_DEPTH: (u8, u32) = (TAB4, 0xac0);
const T_MAT: (u8, u32) = (TAB4, 0x740);
const T_MV: (u8, u32) = (TAB4, 0x820);
const T_NORMAL: (u8, u32) = (TAB5, 0x40);
const T_DIFF: (u8, u32) = (TAB5, 0x1e0);
const T_PREV_DEPTH: (u8, u32) = (TAB5, 0x20);
const T_PREV_META: (u8, u32) = (TAB5, 0x80);
const T_PREV_DIFF: (u8, u32) = (TAB5, 0x120);
const T_PREV_SPEC: (u8, u32) = (TAB5, 0xa0);
const T_PREV_HALF: (u8, u32) = (TAB5, 0x140);
/// The previous view-projection's constants (rows 26-29 at 0x1a0).
const CB_PREV_VP: u32 = 0x360;

// Ours: scalar.
const SAVE_TAP: u8 = 77;
const SAVE_IN: u8 = 78;
const DESC: u8 = 80; // s[80:87]
const SAMP: u8 = 96; // s[96:99]
const SCR: u8 = 100; // s[100:103]
const SAVE_BLOCK: u8 = 104;
const SAVE_VCC: u8 = 105;
// Ours: vector.
const SCREEN: u8 = 100; // width, height, 1/width, 1/height
const LAST: u8 = 104; // width - 1, height - 1 (f32)
const CAM8: u8 = 106; // 4
const CAM24: u8 = 110; // 4
const CAM40: u8 = 114; // 3
const MV_SCALE: u8 = 117; // 2
const VP: u8 = 119; // r0.xyw r1.xyw r2.xyw r3.xyw (12)
const LAST_I: u8 = 131; // width - 1, height - 1 (i32)
const PIXF: u8 = 135; // 2
const ROT: u8 = 137; // radius cos, radius sin of the pixel's turn
const TOL: u8 = 139; // 0.012 linear depth
const FRONT: u8 = 140; // 0.97 linear depth
const ACC_DIFF: u8 = 141; // 3
const ACC_SPEC: u8 = 144; // 3
const ACC_HALF: u8 = 147; // 3
const ACC_W: u8 = 150;
const FRESH: u8 = 151; // 3
const FRESH_W: u8 = 154;
const STANDS: u8 = 155;
const MOVES: u8 = 156;
const T: u8 = 160; // temporaries v160-v199
const FILL_BLEND: u8 = 200;
const FILL_SPEC: u8 = 201; // 3
const FILL_HALF: u8 = 204; // 3

const VCC_LO: u8 = 106;
const EXEC_LO: u8 = 126;
const NULL: u8 = 125;

const LUMA: [f32; 3] = [0.2125, 0.7154, 0.0721];

fn tv(k: u8) -> u8 {
    T + k
}

/// The 8 dwords of a texture's descriptor into s[80:87].
fn desc(a: &mut Asm, t: (u8, u32)) {
    a.smem("s_load_dwordx8", DESC, t.0, t.1);
}

/// The program's own sampler of motion vectors (0x0464-0x04ac) into s[96:99].
fn sampler(a: &mut Asm) {
    a.sopk("s_movk_i32", SAMP, 0x0092);
    a.sop1("s_mov_b32", SAMP + 1, L(0x00c0_0000));
    a.sop1("s_brev_b32", SAMP + 2, I(40));
    a.sop1("s_mov_b32", SAMP + 3, I(0));
}

/// Constants of the frame: screen, camera, motion-vector scale and (`history`) the previous
/// view-projection, into VGPRs.
fn constants(a: &mut Asm, history: bool) {
    a.smem("s_buffer_load_dwordx4", SCR, CB_MAIN, 0x10);
    for k in 0..4 {
        a.vop1("v_mov_b32", SCREEN + k, S(SCR + k));
    }
    a.vop2("v_add_f32", LAST, F(-1.0), SCREEN);
    a.vop2("v_add_f32", LAST + 1, F(-1.0), SCREEN + 1);
    a.vop1("v_cvt_i32_f32", LAST_I, V(LAST));
    a.vop1("v_cvt_i32_f32", LAST_I + 1, V(LAST + 1));
    a.smem("s_buffer_load_dwordx8", DESC, CAM, 0x8);
    for k in 0..8 {
        a.vop1("v_mov_b32", CAM8 + k, S(DESC + k));
    }
    a.smem("s_buffer_load_dwordx4", SCR, CAM, 0x28);
    for k in 0..3 {
        a.vop1("v_mov_b32", CAM40 + k, S(SCR + k));
    }
    a.smem("s_buffer_load_dwordx2", SCR, CAM, 0x4c);
    a.vop1("v_mov_b32", MV_SCALE, S(SCR));
    a.vop1("v_mov_b32", MV_SCALE + 1, S(SCR + 1));
    if history {
        a.smem("s_load_dwordx4", SCR, TAB5, CB_PREV_VP);
        for (half, off) in [(0u8, 0x1a0u32), (1, 0x1c0)] {
            a.smem("s_buffer_load_dwordx8", DESC, SCR, off);
            for row in 0..2u8 {
                for (k, comp) in [0u8, 1, 3].into_iter().enumerate() {
                    a.vop1("v_mov_b32", VP + 3 * (2 * half + row) + k as u8, S(DESC + 4 * row + comp));
                }
            }
        }
    }
}

/// The pixel's own: its place as floats, its turn of the disc, the depth tolerances, and the
/// sums at zero.
fn pixel(a: &mut Asm) {
    a.vop1("v_cvt_f32_u32", PIXF, V(PIX_X));
    a.vop1("v_cvt_f32_u32", PIXF + 1, V(PIX_X + 1));
    // turn = frac(52.9829189 frac(dot(pixel, (0.06711056, 0.00583715)))), in turns
    a.vop2("v_mul_f32", tv(0), F(0.067_110_56), PIXF);
    a.vop2("v_fmac_f32", tv(0), F(0.005_837_15), PIXF + 1);
    a.vop1("v_fract_f32", tv(0), V(tv(0)));
    a.vop2("v_mul_f32", tv(0), F(52.982_918_9), tv(0));
    a.vop1("v_fract_f32", tv(0), V(tv(0)));
    a.vop1("v_cos_f32", tv(1), V(tv(0)));
    a.vop1("v_sin_f32", tv(2), V(tv(0)));
    a.vop2("v_mul_f32", tv(3), F(0.026), SCREEN);
    a.vop2("v_mul_f32", ROT, V(tv(1)), tv(3));
    a.vop2("v_mul_f32", ROT + 1, V(tv(2)), tv(3));
    a.vop2("v_mul_f32", TOL, F(0.012), LINZ);
    a.vop2("v_mul_f32", FRONT, F(0.97), LINZ);
    for r in ACC_DIFF..=MOVES {
        a.vop1("v_mov_b32", r, I(0));
    }
}

/// One tap of the disc (`i` of `taps`): what `look_nearby` of #3801 adds for it.
fn tap(a: &mut Asm, i: u32, taps: u32, history: bool) {
    let share = 1.0 / taps as f32;
    let r = ((i as f32 + 0.5) * share).sqrt();
    let angle = 2.399_963_2_f32 * i as f32;
    let (kx, ky) = (r * angle.cos(), r * angle.sin());
    let (qx, qy) = (tv(0), tv(1)); // the tap's place (f32)
    let q = tv(4); // v[164:165] its place (i32)
    let dq = tv(6);
    let (u, v) = (tv(7), tv(8)); // v[167:168]
    let zq = tv(9);
    let (nx, ny) = (tv(10), tv(11));
    let p = [tv(12), tv(13), tv(14)];
    let d = tv(15);
    let went = tv(17); // v[177:178]
    let tap_end = a.label();
    let in_end = a.label();

    // q = round(pixel + radius r (cos, sin)(turn + 2.39996323 i))
    a.vop2("v_mul_f32", qx, F(kx), ROT);
    a.vop2("v_fmac_f32", qx, F(-ky), ROT + 1);
    a.vop2("v_mul_f32", qy, F(kx), ROT + 1);
    a.vop2("v_fmac_f32", qy, F(ky), ROT);
    a.vop2("v_add_f32", qx, V(PIXF), qx);
    a.vop2("v_add_f32", qy, V(PIXF + 1), qy);
    a.vop1("v_rndne_f32", qx, V(qx));
    a.vop1("v_rndne_f32", qy, V(qy));
    a.vop1("v_cvt_i32_f32", q, V(qx));
    a.vop1("v_cvt_i32_f32", q + 1, V(qy));
    a.sop1("s_mov_b32", SAVE_TAP, S(EXEC_LO));
    // on the screen
    a.vopc("v_cmpx_le_f32", I(0), qx);
    a.vopc("v_cmpx_ge_f32", V(LAST), qx);
    a.vopc("v_cmpx_le_f32", I(0), qy);
    a.vopc("v_cmpx_ge_f32", V(LAST + 1), qy);
    a.branch("s_cbranch_execz", tap_end);
    // depth there, not the sky's
    desc(a, T_DEPTH);
    a.image_load(dq, q, 0x1);
    a.vopc("v_cmpx_neq_f32", I(0), dq);
    a.branch("s_cbranch_execz", tap_end);
    a.vop2("v_add_f32", u, F(0.5), qx);
    a.vop2("v_mul_f32", u, V(SCREEN + 2), u);
    a.vop2("v_add_f32", v, F(0.5), qy);
    a.vop2("v_mul_f32", v, V(SCREEN + 3), v);
    // zq = cam8.x / ((cam8.y + 1) - depth)
    a.vop2("v_add_f32", zq, F(1.0), CAM8 + 1);
    a.vop2("v_sub_f32", zq, V(zq), dq);
    a.vop1("v_rcp_f32", zq, V(zq));
    a.vop2("v_mul_f32", zq, V(CAM8), zq);
    a.vop3("v_fma_f32", nx, &[V(u), F(2.0), F(-1.0)], 0, 0, false);
    a.vop3("v_fma_f32", ny, &[V(v), F(-2.0), F(1.0)], 0, 0, false);
    // its position
    for (k, (ax, ay, c)) in [(CAM8 + 2, CAM8 + 3, CAM24), (CAM24 + 1, CAM24 + 2, CAM24 + 3), (CAM40, CAM40 + 1, CAM40 + 2)]
        .into_iter()
        .enumerate()
    {
        a.vop3("v_fma_f32", p[k], &[V(ay), V(ny), V(c)], 0, 0, false);
        a.vop2("v_fmac_f32", p[k], V(ax), nx);
        a.vop2("v_mul_f32", p[k], V(p[k]), zq);
    }
    // |dot(posq - pos, N)|
    let t = tv(16);
    a.vop2("v_sub_f32", d, V(p[0]), POS[0]);
    a.vop2("v_mul_f32", d, V(d), NRM[0]);
    for k in 1..3 {
        a.vop2("v_sub_f32", t, V(p[k]), POS[k]);
        a.vop2("v_fmac_f32", d, V(t), NRM[k]);
    }
    a.vop2("v_and_b32", d, L(0x7fff_ffff), d);
    if history {
        // where it was the frame before, by its motion vector
        sampler(a);
        desc(a, T_MV);
        a.image_sample_lz(went, u, 0x3);
        a.vop3("v_fma_f32", went, &[V(MV_SCALE), V(went), V(u)], 0, 0, false);
        a.vop3("v_fma_f32", went + 1, &[V(MV_SCALE + 1), V(went + 1), V(v)], 0, 0, false);
        // Off the surface and in front: does it stand still in the world, or move?
        let front_end = a.label();
        a.sop1("s_mov_b32", SAVE_IN, S(EXEC_LO));
        a.vopc("v_cmpx_nge_f32", V(TOL), d);
        a.vopc("v_cmpx_gt_f32", V(FRONT), zq);
        a.branch("s_cbranch_execz", front_end);
        let c = [tv(19), tv(20), tv(21)];
        for (k, comp) in c.into_iter().enumerate() {
            let k = k as u8;
            a.vop3("v_fma_f32", comp, &[V(p[0]), V(VP + k), V(VP + 9 + k)], 0, 0, false);
            a.vop2("v_fmac_f32", comp, V(p[1]), VP + 3 + k);
            a.vop2("v_fmac_f32", comp, V(p[2]), VP + 6 + k);
        }
        let (rcp, sx, sy, len) = (tv(22), tv(23), tv(24), tv(25));
        a.vop1("v_rcp_f32", rcp, V(c[2]));
        a.vop2("v_mul_f32", sx, V(c[0]), rcp);
        a.vop3("v_fma_f32", sx, &[V(sx), F(0.5), F(0.5)], 0, 0, false);
        a.vop2("v_mul_f32", sy, V(c[1]), rcp);
        a.vop3("v_fma_f32", sy, &[V(sy), F(-0.5), F(0.5)], 0, 0, false);
        a.vop2("v_sub_f32", sx, V(went), sx);
        a.vop2("v_sub_f32", sy, V(went + 1), sy);
        a.vop2("v_mul_f32", len, V(sx), sx);
        a.vop2("v_fmac_f32", len, V(sy), sy);
        // Stands still only when it was in front of the camera and within 0.002 of where it
        // is: 0, NaN and a NaN distance count as moving (#3801's review).
        a.vopc("v_cmp_lt_f32", I(0), c[2]);
        a.vop3c("v_cmp_ge_f32", SCR + 1, F(0.002 * 0.002), V(len));
        a.sop2("s_and_b32", VCC_LO, S(VCC_LO), S(SCR + 1));
        a.vop3("v_cndmask_b32", STANDS, &[V(STANDS), I(1), S(VCC_LO)], 0, 0, false);
        a.vop3("v_cndmask_b32", MOVES, &[I(1), V(MOVES), S(VCC_LO)], 0, 0, false);
        a.bind(front_end);
        a.sop1("s_mov_b32", EXEC_LO, S(SAVE_IN));
    }
    // On the surface: of the pixel's class (first, before it adds anything) and facing as it.
    a.sop1("s_mov_b32", SAVE_IN, S(EXEC_LO));
    a.vopc("v_cmpx_ge_f32", V(TOL), d);
    a.branch("s_cbranch_execz", in_end);
    let (m, id, low, flag, class) = (tv(26), tv(27), tv(28), tv(29), tv(30));
    desc(a, T_MAT);
    a.image_load(m, q, 0x2);
    a.vop2("v_and_b32", id, I(7), m);
    a.vop2("v_and_b32", low, I(3), m);
    a.vop2("v_and_b32", flag, I(64), m);
    a.vopc("v_cmp_eq_u32", I(3), id);
    a.vop3c("v_cmp_ne_u32", SCR + 1, I(0), V(flag));
    a.sop2("s_or_b32", VCC_LO, S(VCC_LO), S(SCR + 1));
    a.vop3("v_cndmask_b32", class, &[I(0), I(3), S(VCC_LO)], 0, 0, false);
    a.vopc("v_cmp_eq_u32", I(2), id);
    a.vop3("v_cndmask_b32", class, &[V(class), I(2), S(VCC_LO)], 0, 0, false);
    a.vopc("v_cmp_eq_u32", I(1), low);
    a.vop3("v_cndmask_b32", class, &[V(class), I(1), S(VCC_LO)], 0, 0, false);
    a.vopc("v_cmpx_eq_u32", V(class), CLASS);
    a.branch("s_cbranch_execz", in_end);
    // its normal (12+12-bit octahedral in 8-bit RGB), as the program decodes its own
    let n = [tv(31), tv(32), tv(33)];
    desc(a, T_NORMAL);
    a.image_load(n[0], q, 0x7);
    for k in 0..3 {
        a.vop2("v_mul_f32", n[k], F(255.0), n[k]);
        a.vop1("v_cvt_u32_f32", n[k], V(n[k]));
    }
    a.vop3("v_lshl_or_b32", n[0], &[V(n[1]), I(8), V(n[0])], 0, 0, false);
    a.vop3("v_lshl_or_b32", n[0], &[V(n[2]), I(16), V(n[0])], 0, 0, false);
    a.vop2("v_and_b32", n[1], L(0xfff), n[0]);
    a.vop3("v_bfe_u32", n[2], &[V(n[0]), I(12), I(12)], 0, 0, false);
    let (ex, ey, nz, tt, sel, inv, nd) = (n[1], n[2], tv(34), tv(35), tv(36), tv(37), tv(38));
    for e in [ex, ey] {
        a.vop1("v_cvt_f32_u32", e, V(e));
        a.vop3("v_fma_f32", e, &[L(0x3a00_0801), V(e), F(-1.0)], 0, 0, false);
    }
    a.vop3("v_sub_f32", nz, &[F(1.0), V(ex)], 0b10, 0, false);
    a.vop3("v_sub_f32", nz, &[V(nz), V(ey)], 0b10, 0, false);
    a.vop3("v_max_f32", tt, &[V(nz), V(nz)], 0, 0b11, true);
    for e in [ex, ey] {
        a.vopc("v_cmp_le_f32", I(0), e);
        a.vop3("v_cndmask_b32", sel, &[V(tt), V(tt), S(VCC_LO)], 0, 0b10, false);
        a.vop2("v_add_f32", e, V(sel), e);
    }
    a.vop2("v_mul_f32", inv, V(ex), ex);
    a.vop2("v_fmac_f32", inv, V(ey), ey);
    a.vop2("v_fmac_f32", inv, V(nz), nz);
    a.vop1("v_rsq_f32", inv, V(inv));
    a.vop2("v_mul_f32", nd, V(ex), NRM[0]);
    a.vop2("v_fmac_f32", nd, V(ey), NRM[1]);
    a.vop2("v_fmac_f32", nd, V(nz), NRM[2]);
    a.vop2("v_mul_f32", nd, V(nd), inv);
    a.vopc("v_cmpx_le_f32", F(0.85), nd);
    a.branch("s_cbranch_execz", in_end);
    // near = (1.15 - r) nd^2; this frame's light
    let near = tv(39);
    a.vop2("v_mul_f32", near, V(nd), nd);
    a.vop2("v_mul_f32", near, F(1.15 - r), near);
    let light = tv(26); // v[186:188]
    let ne = tv(29);
    desc(a, T_DIFF);
    a.image_load(light, q, 0x7);
    a.vop2("v_mul_f32", ne, S(EXPOSURE), near);
    for k in 0..3 {
        a.vop2("v_fmac_f32", FRESH + k, V(ne), light + k);
    }
    a.vop2("v_add_f32", FRESH_W, V(near), FRESH_W);
    if history {
        // the light it had converged to, where it was the frame before
        for k in 0..2 {
            a.vopc("v_cmpx_lt_f32", I(0), went + k);
            a.vopc("v_cmpx_gt_f32", F(1.0), went + k);
        }
        a.branch("s_cbranch_execz", in_end);
        let pq = tv(19); // v[179:180]
        for k in 0..2 {
            a.vop2("v_mul_f32", pq + k, V(SCREEN + k), went + k);
            a.vop1("v_cvt_i32_f32", pq + k, V(pq + k));
            a.vop2("v_min_i32", pq + k, V(pq + k), LAST_I + k);
        }
        let (pz, dz, lim) = (tv(21), tv(22), tv(23));
        desc(a, T_PREV_DEPTH);
        a.image_load(pz, pq, 0x1);
        a.vopc("v_cmpx_lg_f32", I(0), pz);
        a.vop3("v_sub_f32", dz, &[V(pz), V(zq)], 0b01, 0, false);
        a.vop2("v_and_b32", dz, L(0x7fff_ffff), dz);
        a.vop2("v_mul_f32", lim, F(0.05), zq);
        a.vopc("v_cmpx_ge_f32", V(lim), dz);
        a.branch("s_cbranch_execz", in_end);
        let (meta, seen) = (tv(24), tv(25));
        desc(a, T_PREV_META);
        a.image_load(meta, pq, 0x1);
        a.vop2("v_and_b32", seen, I(15), meta);
        a.vop2("v_lshrrev_b32", meta, I(6), meta);
        a.vopc("v_cmpx_eq_u32", V(meta), CLASS);
        a.vopc("v_cmpx_le_u32", I(3), seen);
        a.branch("s_cbranch_execz", in_end);
        let w = seen;
        a.vop1("v_cvt_f32_u32", w, V(seen));
        a.vop2("v_mul_f32", w, V(w), near);
        for (t, acc) in [(T_PREV_DIFF, ACC_DIFF), (T_PREV_SPEC, ACC_SPEC)] {
            desc(a, t);
            a.image_load(light, pq, 0x7);
            for k in 0..3 {
                a.vop2("v_fmac_f32", acc + k, V(w), light + k);
            }
        }
        a.vop2("v_lshrrev_b32", pq, I(1), pq);
        a.vop2("v_lshrrev_b32", pq + 1, I(1), pq + 1);
        let h = tv(26);
        let hc = [tv(27), tv(28), tv(29)];
        desc(a, T_PREV_HALF);
        a.image_load(h, pq, 0x1);
        a.vop2("v_and_b32", hc[0], I(63), h);
        a.vop3("v_bfe_u32", hc[1], &[V(h), I(6), I(5)], 0, 0, false);
        a.vop3("v_bfe_u32", hc[2], &[V(h), I(11), I(5)], 0, 0, false);
        for (k, scale) in [(0usize, 0x3c82_0821u32), (1, 0x3d04_2108), (2, 0x3d04_2108)] {
            a.vop1("v_cvt_f32_u32", hc[k], V(hc[k]));
            a.vop2("v_mul_f32", hc[k], L(scale), hc[k]);
            a.vop2("v_fmac_f32", ACC_HALF + k as u8, V(w), hc[k]);
        }
        a.vop2("v_add_f32", ACC_W, V(w), ACC_W);
    }
    a.bind(in_end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_IN));
    a.bind(tap_end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_TAP));
}

/// `d = lerp(d, fresh / weight, 0.85)` while the weight is above 1 (#3801's `fresh` start).
fn fresh_start(a: &mut Asm) {
    let end = a.label();
    a.sop1("s_mov_b32", SAVE_IN, S(EXEC_LO));
    a.vopc("v_cmpx_lt_f32", F(1.0), FRESH_W);
    a.branch("s_cbranch_execz", end);
    a.vop1("v_rcp_f32", tv(0), V(FRESH_W));
    for k in 0..3u8 {
        a.vop2("v_mul_f32", tv(1), V(FRESH + k), tv(0));
        a.vop2("v_sub_f32", tv(1), V(tv(1)), DIFF[k as usize]);
        a.vop2("v_fmac_f32", DIFF[k as usize], F(0.85), tv(1));
    }
    a.bind(end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_IN));
}

/// Hook 0x1114, inside the taps' branch (a lane with history, the blend next): a young
/// history (5 frames or less) starts from this frame's light averaged over 8 taps.
fn young(a: &mut Asm, replaced: &[u32]) {
    let end = a.label();
    a.sop1("s_mov_b32", SAVE_VCC, S(VCC_LO));
    a.sop1("s_mov_b32", SAVE_BLOCK, S(EXEC_LO));
    a.vopc("v_cmpx_gt_f32", F(0.5), NO_WSUM);
    a.vopc("v_cmpx_ge_i32", I(5), HIST);
    a.branch("s_cbranch_execz", end);
    constants(a, false);
    pixel(a);
    for i in 0..8 {
        tap(a, i, 8, false);
    }
    fresh_start(a);
    a.bind(end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_BLOCK));
    a.sop1("s_mov_b32", VCC_LO, S(SAVE_VCC));
    a.raw(replaced);
    a.jump_back(AT_YOUNG + 4 * replaced.len());
}

/// Hook 0x11d0, where every lane meets: a pixel without history (reprojection on) starts
/// from its neighbours.
fn fill(a: &mut Asm, replaced: &[u32]) {
    let end = a.label();
    a.sop1("s_mov_b32", SAVE_VCC, S(VCC_LO));
    a.sop1("s_mov_b32", SAVE_BLOCK, S(EXEC_LO));
    for r in FILL_BLEND..FILL_HALF + 3 {
        a.vop1("v_mov_b32", r, I(0));
    }
    a.smem("s_buffer_load_dword", SCR, CB_MAIN, 0x20);
    a.sopc("s_cmp_eq_u32", S(SCR), I(0));
    a.branch("s_cbranch_scc1", end);
    // No history: off the screen the frame before (0x04f8-0x0538), or no tap of it (v40).
    let (x, y, h) = (tv(0), tv(1), tv(2));
    a.vop3("v_fma_f32", x, &[V(PREV_UV[0]), F(2.0), F(-1.0)], 0, 0, false);
    a.vop3("v_fma_f32", y, &[V(PREV_UV[1]), F(-2.0), F(1.0)], 0, 0, false);
    a.vop3c_abs("v_cmp_gt_f32", SCR + 1, F(1.0), V(x), 0b10);
    a.vop3c_abs("v_cmp_gt_f32", SCR + 2, F(1.0), V(y), 0b10);
    a.sop2("s_and_b32", SCR + 1, S(SCR + 1), S(SCR + 2));
    a.vop3("v_cndmask_b32", h, &[F(1.0), V(NO_WSUM), S(SCR + 1)], 0, 0, false);
    a.vopc("v_cmpx_le_f32", F(0.5), h);
    a.branch("s_cbranch_execz", end);
    constants(a, true);
    pixel(a);
    for i in 0..16 {
        tap(a, i, 16, true);
    }
    fresh_start(a);
    // Uncovered by what stands still: the converged light close by, as if nine frames had
    // been seen here.
    a.vopc("v_cmpx_ne_u32", I(0), STANDS);
    a.vopc("v_cmpx_eq_u32", I(0), MOVES);
    a.vopc("v_cmpx_lt_f32", F(4.0), ACC_W);
    a.branch("s_cbranch_execz", end);
    a.smem("s_buffer_load_dword", SCR, PREV_EXP, 0);
    let (k, inv) = (tv(0), tv(1));
    a.vop1("v_rcp_f32", inv, V(ACC_W));
    a.vop2("v_mul_f32", k, S(SCR), inv);
    for c in 0..3u8 {
        a.vop2("v_mul_f32", FILL_SPEC + c, V(ACC_SPEC + c), k);
        a.vop2("v_mul_f32", FILL_HALF + c, V(ACC_HALF + c), inv);
    }
    a.vop1("v_mov_b32", FILL_BLEND, F(0.9));
    let (from, sq, prev, cur) = (tv(2), tv(3), tv(4), tv(5));
    for c in 0..3usize {
        let dst = DIFF[c];
        a.vop2("v_mul_f32", from, V(ACC_DIFF + c as u8), k);
        // select(x > 1, sqrt(x), x) for both, lerp by 0.9, then back
        a.vop1("v_sqrt_f32", sq, V(from));
        a.vopc("v_cmp_lt_f32", F(1.0), from);
        a.vop2("v_cndmask_b32", prev, V(from), sq);
        a.vop1("v_sqrt_f32", sq, V(dst));
        a.vopc("v_cmp_lt_f32", F(1.0), dst);
        a.vop2("v_cndmask_b32", cur, V(dst), sq);
        a.vop2("v_sub_f32", prev, V(prev), cur);
        a.vop2("v_fmac_f32", cur, V(FILL_BLEND), prev);
        a.vop2("v_mul_f32", sq, V(cur), cur);
        a.vopc("v_cmp_lt_f32", F(1.0), cur);
        a.vop2("v_cndmask_b32", dst, V(cur), sq);
    }
    a.vop1("v_mov_b32", EFF_HIST, I(9));
    a.bind(end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_BLOCK));
    a.sop1("s_mov_b32", VCC_LO, S(SAVE_VCC));
    a.raw(replaced);
    a.jump_back(AT_FILL + 4 * replaced.len());
}

/// Hook 0x1630 (lanes with specular light): a filled pixel's tone-mapped specular light goes
/// 0.9 of the way to its neighbours' converged one (the title's own blend took none of it).
fn spec(a: &mut Asm, replaced: &[u32]) {
    let end = a.label();
    a.raw(replaced);
    a.sop1("s_mov_b32", SAVE_VCC, S(VCC_LO));
    a.sop1("s_mov_b32", SAVE_BLOCK, S(EXEC_LO));
    a.vopc("v_cmpx_lt_f32", I(0), FILL_BLEND);
    a.branch("s_cbranch_execz", end);
    let (l, tm) = (tv(0), tv(1));
    a.vop2("v_mul_f32", l, F(LUMA[1]), FILL_SPEC + 1);
    a.vop2("v_fmac_f32", l, F(LUMA[0]), FILL_SPEC);
    a.vop2("v_fmac_f32", l, F(LUMA[2]), FILL_SPEC + 2);
    a.vop3("v_fma_f32", l, &[V(l), V(TONE_SCALE), F(1.0)], 0, 0, false);
    a.vop1("v_rcp_f32", l, V(l));
    for c in 0..3usize {
        a.vop2("v_mul_f32", tm, V(FILL_SPEC + c as u8), l);
        a.vop2("v_sub_f32", tm, V(tm), TM_SPEC[c]);
        a.vop2("v_fmac_f32", TM_SPEC[c], V(FILL_BLEND), tm);
    }
    a.bind(end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_BLOCK));
    a.sop1("s_mov_b32", VCC_LO, S(SAVE_VCC));
    a.jump_back(AT_SPEC + 4 * replaced.len());
}

/// Hook 0x1c90 (even pixels): a filled pixel's half-size colour goes 0.9 of the way to its
/// neighbours' converged one.
fn half(a: &mut Asm, replaced: &[u32]) {
    let end = a.label();
    a.raw(replaced);
    a.sop1("s_mov_b32", SAVE_VCC, S(VCC_LO));
    a.sop1("s_mov_b32", SAVE_BLOCK, S(EXEC_LO));
    a.vopc("v_cmpx_lt_f32", I(0), FILL_BLEND);
    a.branch("s_cbranch_execz", end);
    let t = tv(0);
    for c in 0..3usize {
        a.vop2("v_sub_f32", t, V(FILL_HALF + c as u8), HALF_C[c]);
        a.vop2("v_fmac_f32", HALF_C[c], V(FILL_BLEND), t);
    }
    a.bind(end);
    a.sop1("s_mov_b32", EXEC_LO, S(SAVE_BLOCK));
    a.sop1("s_mov_b32", VCC_LO, S(SAVE_VCC));
    a.jump_back(AT_HALF + 4 * replaced.len());
}

// ---- a few GFX10 encodings ------------------------------------------------------------------

/// A source operand.
#[derive(Clone, Copy)]
enum Src {
    S(u8),
    V(u8),
    /// An inline integer, -16..=64.
    I(i32),
    /// A float: inline where GFX10 has it, else a literal.
    F(f32),
    /// A literal dword.
    L(u32),
}
use Src::{F, I, L, S, V};

impl Src {
    /// The 9-bit source code, and the literal it needs.
    fn code(self) -> (u32, Option<u32>) {
        match self {
            S(n) => (u32::from(n), None),
            V(n) => (256 + u32::from(n), None),
            I(n @ 0..=64) => (128 + n as u32, None),
            I(n @ -16..=-1) => ((192 - n) as u32, None),
            I(n) => (255, Some(n as u32)),
            F(x) => match x.to_bits() {
                0 => (128, None),
                0x3f00_0000 => (240, None),
                0xbf00_0000 => (241, None),
                0x3f80_0000 => (242, None),
                0xbf80_0000 => (243, None),
                0x4000_0000 => (244, None),
                0xc000_0000 => (245, None),
                0x4080_0000 => (246, None),
                0xc080_0000 => (247, None),
                b => (255, Some(b)),
            },
            L(b) => (255, Some(b)),
        }
    }
}

/// The opcode of `name` in `encoding` (VOP3: its VOP3 number, VOPC/VOP2/VOP1 ones at their
/// bases), as the decoder names them.
fn op(encoding: Encoding, name: &str) -> u32 {
    (0..1024u16)
        .find(|&opcode| Instruction { offset: 0, encoding, opcode, words: Vec::new() }.name() == Some(name))
        .map(u32::from)
        .unwrap_or_else(|| panic!("{name}: no {encoding:?} opcode"))
}

fn sopp_word(name: &str, imm: u16) -> u32 {
    0x17F << 23 | op(Encoding::Sopp, name) << 16 | u32::from(imm)
}

/// A branch's 16 bits at byte `at` to byte `to`.
fn branch_imm(at: usize, to: usize) -> u16 {
    let delta = (to as i64 - (at as i64 + 4)) / 4;
    i16::try_from(delta).expect("a branch within 128 KiB") as u16
}

#[derive(Clone, Copy)]
struct Label(usize);

/// Words with labels, placed at byte `base`.
struct Asm {
    base: usize,
    words: Vec<u32>,
    labels: Vec<Option<usize>>,
    /// (word index of a branch, label)
    fixups: Vec<(usize, Label)>,
}

impl Asm {
    fn new(base: usize) -> Self {
        Asm { base, words: Vec::new(), labels: Vec::new(), fixups: Vec::new() }
    }

    /// The words so far (no labels), and none after.
    fn take(&mut self) -> Vec<u32> {
        std::mem::take(&mut self.words)
    }

    fn here(&self) -> usize {
        self.words.len()
    }

    fn label(&mut self) -> Label {
        self.labels.push(None);
        Label(self.labels.len() - 1)
    }

    fn bind(&mut self, l: Label) {
        self.labels[l.0] = Some(self.words.len());
    }

    fn raw(&mut self, words: &[u32]) {
        self.words.extend_from_slice(words);
    }

    fn branch(&mut self, name: &str, l: Label) {
        self.fixups.push((self.words.len(), l));
        self.words.push(sopp_word(name, 0));
    }

    /// `s_branch` to byte `to` of the program.
    fn jump_back(&mut self, to: usize) {
        let at = self.base + 4 * self.words.len();
        self.words.push(sopp_word("s_branch", branch_imm(at, to)));
    }

    fn finish(mut self) -> Vec<u32> {
        for (at, l) in std::mem::take(&mut self.fixups) {
            let to = self.labels[l.0].expect("a bound label");
            let imm = branch_imm(self.base + 4 * at, self.base + 4 * to);
            self.words[at] = self.words[at] & 0xFFFF_0000 | u32::from(imm);
        }
        self.words
    }

    fn push(&mut self, w: u32, lit: Option<u32>) {
        self.words.push(w);
        self.words.extend(lit);
    }

    fn scalar(s: Src) -> (u32, Option<u32>) {
        let (code, lit) = s.code();
        assert!(code < 256, "a VGPR in a scalar operand");
        (code, lit)
    }

    fn sop1(&mut self, name: &str, sdst: u8, s0: Src) {
        let (c0, lit) = Self::scalar(s0);
        self.push(0x17D << 23 | u32::from(sdst) << 16 | op(Encoding::Sop1, name) << 8 | c0, lit);
    }

    fn sop2(&mut self, name: &str, sdst: u8, s0: Src, s1: Src) {
        let ((c0, l0), (c1, l1)) = (Self::scalar(s0), Self::scalar(s1));
        assert!(l0.is_none() || l1.is_none(), "two literals");
        self.push(0b10 << 30 | op(Encoding::Sop2, name) << 23 | u32::from(sdst) << 16 | c1 << 8 | c0, l0.or(l1));
    }

    fn sopc(&mut self, name: &str, s0: Src, s1: Src) {
        let ((c0, l0), (c1, l1)) = (Self::scalar(s0), Self::scalar(s1));
        assert!(l0.is_none() || l1.is_none(), "two literals");
        self.push(0x17E << 23 | op(Encoding::Sopc, name) << 16 | c1 << 8 | c0, l0.or(l1));
    }

    fn sopk(&mut self, name: &str, sdst: u8, imm: u16) {
        self.push(0b1011 << 28 | op(Encoding::Sopk, name) << 23 | u32::from(sdst) << 16 | u32::from(imm), None);
    }

    /// An SMEM load at an immediate byte offset, no SGPR offset.
    fn smem(&mut self, name: &str, sdata: u8, sbase: u8, offset: u32) {
        assert!(offset < 1 << 20);
        let w0 = 0x3D << 26 | op(Encoding::Smem, name) << 18 | u32::from(sdata) << 6 | u32::from(sbase >> 1);
        self.words.push(w0);
        self.words.push(u32::from(NULL) << 25 | offset);
    }

    fn vop1(&mut self, name: &str, vdst: u8, s0: Src) {
        let (c0, lit) = s0.code();
        self.push(0x3F << 25 | u32::from(vdst) << 17 | op(Encoding::Vop1, name) << 9 | c0, lit);
    }

    fn vop2(&mut self, name: &str, vdst: u8, s0: Src, vsrc1: u8) {
        let (c0, lit) = s0.code();
        self.push(op(Encoding::Vop2, name) << 25 | u32::from(vdst) << 17 | u32::from(vsrc1) << 9 | c0, lit);
    }

    /// A compare into VCC (`v_cmp_*`) or EXEC (`v_cmpx_*`).
    fn vopc(&mut self, name: &str, s0: Src, vsrc1: u8) {
        let (c0, lit) = s0.code();
        self.push(0x3E << 25 | op(Encoding::Vopc, name) << 17 | u32::from(vsrc1) << 9 | c0, lit);
    }

    /// VOP3: `dst` a VGPR (or the SGPR of a compare), `abs` and `neg` by source bit.
    fn vop3(&mut self, name: &str, dst: u8, srcs: &[Src], abs: u8, neg: u8, clamp: bool) {
        let mut lit = None;
        let mut w1 = u32::from(neg) << 29;
        for (k, s) in srcs.iter().enumerate() {
            let (c, l) = s.code();
            if let Some(l) = l {
                assert!(lit.is_none_or(|x| x == l), "two literals");
                lit = Some(l);
            }
            w1 |= c << (9 * k);
        }
        let w0 = 0x35 << 26 | op(Encoding::Vop3, name) << 16 | u32::from(clamp) << 15 | u32::from(abs) << 8 | u32::from(dst);
        self.words.push(w0);
        self.push(w1, lit);
    }

    /// A compare into an SGPR (VOP3).
    fn vop3c(&mut self, name: &str, sdst: u8, s0: Src, s1: Src) {
        self.vop3(name, sdst, &[s0, s1], 0, 0, false);
    }

    fn vop3c_abs(&mut self, name: &str, sdst: u8, s0: Src, s1: Src, abs: u8) {
        self.vop3(name, sdst, &[s0, s1], abs, 0, false);
    }

    fn mimg(&mut self, name: &str, vdata: u8, vaddr: u8, ssamp: Option<u8>, dmask: u8, unorm: bool) {
        let opc = op(Encoding::Mimg, name);
        // 2D (dim 1), no NSA
        let w0 = 0x3C << 26 | (opc & 0x7F) << 18 | opc >> 7 | u32::from(unorm) << 12 | u32::from(dmask) << 8 | 1 << 3;
        let w1 = u32::from(vaddr) | u32::from(vdata) << 8 | u32::from(DESC >> 2) << 16 | u32::from(ssamp.unwrap_or(0) >> 2) << 21;
        self.words.push(w0);
        self.words.push(w1);
    }

    /// `image_load` of the texture in s[80:87] at the 2 integer coordinates v[q:q+1].
    fn image_load(&mut self, vdata: u8, q: u8, dmask: u8) {
        self.mimg("image_load", vdata, q, None, dmask, true);
    }

    /// `image_sample_lz` of the texture in s[80:87] with the sampler in s[96:99].
    fn image_sample_lz(&mut self, vdata: u8, uv: u8, dmask: u8) {
        self.mimg("image_sample_lz", vdata, uv, Some(SAMP), dmask, false);
    }
}
