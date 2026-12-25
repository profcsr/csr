//! Clean-up of a finished module before it is written: the lowering emits
//! one instruction after another as the console code names them, and
//! nothing stands between it and the driver's compiler. Every pass here is
//! exact: the module computes the same values and has the same effects for
//! every input.
//!
//! - [`DEAD`]: instructions without an effect whose result nothing reads
//!   are left out (the lowering computes every dword of every register a
//!   console instruction writes; a guarded write reads the register's old
//!   value whether anything reads the new one or not).
//! - [`FOLD`]: integer arithmetic on constants is done here, and identities
//!   (`x + 0`, `x & -1`, a select between a value and itself, a cast there
//!   and back, a join of one value) give their operand. Float arithmetic is
//!   left alone: `x + 0.0` and `x * 1.0` are not `x` for every `x`.
//! - [`REUSE`]: an instruction without an effect whose operands are those
//!   of an earlier one that every path to it has run gives that one's
//!   result (a descriptor handle made again in each block, an index clamped
//!   again, a register read as a float again).
//! - [`FACTS`]: in the blocks only one side of a branch leads to, the
//!   branch's condition is that side's constant, and so is what the
//!   condition was made of (both terms of an `and` that held, the opposite
//!   comparison). The lowering branches on a lane's condition and then
//!   guards each instruction behind the branch with the same condition.
//! - [`LOADS`]: within a block, a read of the same place as an earlier read
//!   gives that one's result while no store, atomic, barrier or other call
//!   with an effect stands between them (another thread's unsynchronised
//!   store may fall between any two reads or before both: the title's code
//!   cannot tell which).
//! - [`FIXED`]: a read of a buffer the program cannot change gives the
//!   result of the same read in a block above it (one every path to it has
//!   run), as a value without an effect does: in a program that stores to
//!   no buffer, every buffer read; in any program, the reads of the host's
//!   own tables (the lists of view slots, the views' shifts and strides).
//!   The handles and bounds made from a slot so read are then one value
//!   for [`REUSE`]. A read whose first place is inside a branch or a loop
//!   stays there. Not by the view's kind alone: a program can hold a
//!   writable view of memory its read-only views lie in (one of the whole
//!   graphics heap, where its constants are).
//!
//! Which passes run is `emit::shader_opt()` (`LARP_SHADER_OPT`), part of
//! the translation and so of the shader cache's key.

use std::collections::HashMap;
use std::hash::{Hash, Hasher};

use super::{
    Attr, Bin, Cast, Const, Func, FxHashMap, FxHasher, Inst, MdDef, Module, Op, Term, Ty, TypeDef,
    V, for_each_operand, pred, successors,
};
use crate::emit::shader::{ROOT_CBV_SPACE, SLOT_MEMORY, SLOT_SHIFTS, SLOT_STRIDES, SLOT_TABLES, heap_view_slot};

/// Dead-code elimination.
pub const DEAD: u32 = 1;
/// Constants folded, identities removed.
pub const FOLD: u32 = 2;
/// One instruction for one value.
pub const REUSE: u32 = 4;
/// What a branch taken says about its condition.
pub const FACTS: u32 = 8;
/// One read for one place within a block, while nothing is stored.
pub const LOADS: u32 = 16;
/// One read for one place of a buffer the program cannot change, over the
/// blocks above it.
pub const FIXED: u32 = 64;
/// Not a pass over the module: the lowering of a first-lane read in a
/// wave64 program run as two host waves skips the exchange that asks which
/// half has a lane where every lane is in EXEC (`lower.rs`,
/// `v_readfirstlane_b32`).
pub const FIRST: u32 = 32;
/// The passes over the module.
pub const MODULE: u32 = DEAD | FOLD | REUSE | FACTS | LOADS | FIXED;
/// Every pass.
pub const ALL: u32 = MODULE | FIRST;

/// [`Module::simplify_cfg`] steps 1 and 2 (`LARP_SHADER_CFG_SIMPLIFY`, off by default): a
/// conditional branch whose two targets are one becomes a branch, and a block with one way in
/// from a branch joins the block before it.
pub const CFG_BRANCHES: u8 = 1;
/// [`Module::simplify_cfg`] step 3: jumps through empty, phi-free blocks go straight to where
/// those blocks go, and the blocks no jump reaches any more are dropped. Suspected of the
/// blocky sun rays on RDNA 2 (the volumetric light shaders keep such blocks), which reverted
/// larpcity #3758 here.
pub const CFG_TRAMPOLINES: u8 = 2;
/// Every step of [`Module::simplify_cfg`].
pub const CFG_ALL: u8 = CFG_BRANCHES | CFG_TRAMPOLINES;

/// Build 82's opt-in clean-up passes, each by a keyed switch of its own (`emit::opt_extra`),
/// none by a `LARP_SHADER_OPT` bit (upstream's, bogdy's and Edynu's numbers for them clash).
/// `Extra::default()`: none, the module exactly as without them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Extra {
    /// `LARP_SHADER_OPT_CLEAN`: [`CLEAN_SELECTS`], [`CLEAN_GUARDS`], [`CLEAN_BARRIERS`].
    pub clean: u8,
    /// `LARP_SHADER_OPT_LOADS`: [`LOADS_WIDE`], [`LOADS_READS`], [`LOADS_DOM`].
    pub loads: u8,
    /// `LARP_AMD_NEWER_FIXES` as it comes out on the host (on by default on AMD RDNA 3 and
    /// RDNA 4 only): branches on plain conditions ([`Module::branch_on_plain_conditions`],
    /// with [`FOLD`]), threaded "not found" joins ([`Module::thread`], with [`FACTS`]) and the
    /// skinning program's repeated test ([`Module::fold_ped_search`], with [`FACTS`]).
    pub newer_amd: bool,
    /// `LARP_AMD_PLAIN_BRANCHES` as it comes out on the host (on by default on every AMD
    /// host, build 131 after vodka #3969): branches on plain conditions
    /// ([`Module::branch_on_plain_conditions`], with [`FOLD`]) without the rest of
    /// [`Self::newer_amd`], in the loop and once more after it.
    pub plain_branches: bool,
    /// `LARP_SHADER_OPT_EDYNU`: [`EDYNU_JUMPS`], [`EDYNU_TAILS`].
    pub edynu: u8,
    /// `LARP_SHADER_LMB_OPT`: [`LMB_LEGACY`] (the module pass here; [`LMB_WHOLE`] is read by
    /// `by_hash`).
    pub lmb: u8,
    /// `LARP_SHADER_VALUE_PLACE` (on unless `=0`; compute programs only, `Shader::finish` clears
    /// it for other stages): position-free values placed once between their operands and their
    /// readers ([`Module::place_shared_values`], larpcity #6596), kept only where that makes at
    /// least [`VALUES_MIN_SHARE`] percent and [`VALUES_MIN_MERGED`] of the program's
    /// instructions one. Needs [`REUSE`].
    pub value_place: bool,
    /// `LARP_SHADER_DEDUP_QUAD_LANES` (off unless `1`): a read of another lane's value
    /// (`quadReadLaneAt`, `quadOp`, `waveReadLaneAt`) that a read of the same value and lane
    /// dominates within the same loops gives that read's result, after the lane index is made one
    /// value ([`Module::dedup_lane_reads`], `opt/lanes.rs`, tequila 960efe5db8). Needs [`REUSE`].
    pub dedup_lanes: bool,
    /// `LARP_SHADER_DEAD_CHAN_NARROW` (off unless `1`): a reader of one 16-bit half of a packed
    /// `or(low, high)` reads that half ([`Module::trim_packed_inputs`], `opt/packed.rs`), before
    /// the last [`DEAD`]; and [`LOADS_READS`]'s [`Module::narrow_raw_loads`] runs after that
    /// [`DEAD`] instead of before it (tequila 960efe5db8). Needs [`DEAD`].
    pub dead_chan_narrow: bool,
}

/// [`Extra::value_place`]: the least share of a program's instructions, in percent, that
/// placing its values must make one with another for the placement to be kept.
pub const VALUES_MIN_SHARE: usize = 20;

/// [`Extra::value_place`]: the least number of a program's instructions that placing its values
/// must make one with another for the placement to be kept. A calibration, not a property
/// (larpcity #6596): of the title's compute programs seven reach [`VALUES_MIN_SHARE`]. The one
/// above this number, CS_ScreenProbes_ActivateRays 39f0e9aeb156a61c (3,793 merged), spilled
/// registers to scratch memory on RDNA 2 and 3 and no longer does with its values placed. The
/// six below it (at most 2,156 merged) had no scratch memory; sharing their values saved
/// instructions, but the host's compiler then used more registers in each, not fewer.
pub const VALUES_MIN_MERGED: usize = 3000;

/// `LARP_SHADER_LMB_OPT=legacy`: a legacy multiply's zero test that can never hold is left
/// out ([`Module::lmb_legacy_guards`], after larp-more-better's FLM3 in its exact zero-sign
/// mode, with a prover of our own: `opt/lmb_guards.rs`). Needs [`FOLD`].
pub const LMB_LEGACY: u8 = 1;
/// `LARP_SHADER_LMB_OPT=whole`: larp-more-better's by-hash forms for console wave64 compute
/// programs on hosts of 32-lane waves (`by_hash/whole_lmb.rs`). Not a module pass.
pub const LMB_WHOLE: u8 = 2;
/// `LARP_SHADER_LMB_OPT=rcp`: the console's `v_rcp_f32` as an `arcp` divide on AMD RDNA 2
/// hosts (`emit::lmb_rcp_on`). Not a module pass.
pub const LMB_RCP: u8 = 4;
/// Every part of `LARP_SHADER_LMB_OPT`.
pub const LMB_ALL: u8 = LMB_LEGACY | LMB_WHOLE | LMB_RCP;

mod lanes;
mod lmb_guards;
mod packed;
// `LARP_ROAD_NORMAL_GRADIENTS` (a picture option, off by default): the road material's normals read with the gradients of their join
// (vodka 643a8c3c9f).
mod road;
pub(crate) use road::{ROAD_MATERIAL, road_on};
// `LARP_WIDEN_32_GROUPS` (a launcher option, off by default): one-wave compute groups run as host
// groups of two console groups (tequila 960efe5db8).
mod widen;
pub(crate) use widen::widen_32_groups;

/// `LARP_SHADER_OPT_CLEAN=selects`: nested selects of the guarded register writes collapse
/// ([`Module::simplify_select_trees`], victory-bogdy v2.4.0) and an i1 select over an
/// `and`/`or` of one of its arms factors into that `and`/`or` ([`Module::factor_select_i1`],
/// larpcity #5460). Needs [`FOLD`].
pub const CLEAN_SELECTS: u8 = 1;
/// `LARP_SHADER_OPT_CLEAN=guards`: the zero guard of a legacy multiply whose factor is an
/// integer converted to float, scaled by a positive normal constant, is dropped
/// ([`Module::fold_scaled_integer_guards`], victory-bogdy v2.4.0). Needs [`FOLD`] and [`DEAD`].
pub const CLEAN_GUARDS: u8 = 2;
/// `LARP_SHADER_OPT_CLEAN=barriers`: of two barriers in a block with no memory access between
/// them, the one the other's flags cover is dropped ([`Module::dedup_barriers`],
/// victory-bogdy v2.4.0). Needs [`DEAD`].
pub const CLEAN_BARRIERS: u8 = 4;
/// Every part of `LARP_SHADER_OPT_CLEAN`.
pub const CLEAN_ALL: u8 = CLEAN_SELECTS | CLEAN_GUARDS | CLEAN_BARRIERS;

/// `LARP_SHADER_OPT_LOADS` (`1`): adjacent scalar raw loads of host tables, the memory pages and
/// the heap's raw view become one vector load ([`Module::coalesce_raw_loads`], larpcity #5460).
/// Needs [`LOADS`].
pub const LOADS_WIDE: u8 = 1;
/// `LARP_SHADER_OPT_LOADS` (`1`): raw reads of consecutive dwords of any raw buffer become one
/// ([`Module::coalesce_raw_reads`]), and trailing unused lanes of a raw read are not read
/// ([`Module::narrow_raw_loads`]); victory-bogdy v2.4.0. Needs [`LOADS`] (the trim also [`DEAD`]).
pub const LOADS_READS: u8 = 2;
/// `LARP_SHADER_OPT_EDYNU=jumps` (Edynu/larp-amd-rdna, via Jarvis-69 6bc40a50d6): a block with
/// nothing in it but a jump is left out ([`Module::forward`]), before and after [`DEAD`], in
/// compute programs only (`Shader::finish` clears it for other stages, as the source's default
/// without its JUMPS_ALL bit).
pub const EDYNU_JUMPS: u8 = 1;
/// `LARP_SHADER_OPT_EDYNU=tails`: a join inside a loop that a branch's region is entered by from
/// the side (the console compiler's tail merging) is copied into each block that branches to
/// it ([`Module::tails`]), last, in programs of every stage.
pub const EDYNU_TAILS: u8 = 2;

/// `LARP_SHADER_OPT_LOADS=dom`: a raw SRV read gives the result of the same read in a block above
/// it when no path between them writes (victory-bogdy v2.4.0's DOM_LOADS, in [`Module::merge`]).
pub const LOADS_DOM: u8 = 4;

/// [`Module::heap_index_kinds`]: the index of a heap handle that is not marked non-uniform.
const UNIFORM_INDEX: u8 = 1;
/// [`Module::heap_index_kinds`]: the index of a heap handle marked non-uniform.
const NON_UNIFORM_INDEX: u8 = 2;

/// What the instructions a module writes use, of the features a shader
/// declares by flag (the validator's "flags must match usage").
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Usage {
    /// A wave or quad operation.
    pub wave_ops: bool,
    /// A 64-bit integer, as a result or an operand.
    pub int64: bool,
    /// A native 16-bit value (`half` or `i16`), as a result or an operand.
    pub native_low_precision: bool,
    /// A typed load of several components from a UAV.
    pub typed_uav_loads: bool,
    /// A handle from the view heap.
    pub heap_views: bool,
    /// A handle from the sampler heap.
    pub heap_samplers: bool,
    /// A 64-bit atomic.
    pub atomic64: bool,
    /// A 64-bit float, as a result or an operand.
    pub doubles: bool,
    /// A double extension (`dx.op.tertiary.f64`, the f64 `Fma`).
    pub double_ext: bool,
}

const EMPTY_SLOT: u32 = u32::MAX;

/// Per-instruction budget multiplier for intra-block backward walks in
/// [`Module::elide_masked_selects`]. Ties total work within any basic block
/// linearly to `blk.body.len()` so pathological interleaved predicate chains
/// (`c0..c(N-1), c0..c(N-1)`) cannot cause `O(N^2)` work.
const ELIDE_SELECT_WALK_BUDGET_PER_INST: usize = 32;
/// Minimum per-block walk budget so small blocks with a handful of selects are
/// never throttled.
const ELIDE_SELECT_MIN_BLOCK_BUDGET: usize = 64;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct ElideSelectStats {
    changed: bool,
    walk_steps: usize,
    resolve_steps: usize,
    budget_exhausted_blocks: usize,
}

/// Result of looking up (and inserting on miss) an instruction in [`InstSet`].
#[derive(Debug)]
enum Lookup {
    /// Identical earlier instruction already present in the set.
    Hit(V),
    /// Newly inserted with this hash (pass `(hash, inst_idx)` to [`InstSet::remove`]).
    Inserted(u64),
    /// Instruction kind is not value-numbered (Phi, Store, AtomicRmw, CmpXchg).
    Unkeyable,
}

/// Open-addressed hash set of instruction indices (`u32`) keyed by structural
/// value-numbering equality over `insts` and `types`, with backward-shift
/// deletion (zero tombstones, zero `Key`/`Vec<V>` heap allocations).
#[derive(Default)]
struct InstSet {
    slots: Vec<(u64, u32)>,
    len: usize,
}

#[inline]
fn inst_key_hash(insts: &[Inst], types: &[TypeDef], i: u32) -> Option<u64> {
    let inst = &insts[i as usize];
    let mut h = FxHasher::default();
    match &inst.op {
        Op::Bin(op, a, b) => {
            // Integer sums, products and bit operations whichever way round;
            // float ones as written (which NaN an operation of two NaNs gives
            // is the hardware's choice by operand).
            let commutes = matches!(op, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor)
                && matches!(types[inst.ty.0 as usize], TypeDef::Int(_));
            let (a, b) = if commutes && b < a { (*b, *a) } else { (*a, *b) };
            h.add(0);
            h.add(u64::from(*op as u8));
            a.hash(&mut h);
            b.hash(&mut h);
        }
        Op::Cast(op, v) => {
            h.add(1);
            h.add(u64::from(*op as u8));
            h.add(u64::from(inst.ty.0));
            v.hash(&mut h);
        }
        Op::Cmp(p, a, b) => {
            h.add(2);
            h.add(u64::from(*p));
            a.hash(&mut h);
            b.hash(&mut h);
        }
        Op::Select(c, t, f) => {
            h.add(3);
            c.hash(&mut h);
            t.hash(&mut h);
            f.hash(&mut h);
        }
        Op::Extract(a, n) => {
            h.add(4);
            a.hash(&mut h);
            h.add(u64::from(*n));
        }
        Op::Call(f, args) => {
            h.add(5);
            h.add(u64::from(*f));
            h.add(args.len() as u64);
            for a in args {
                a.hash(&mut h);
            }
        }
        Op::Gep(ty, p, idx) => {
            h.add(6);
            h.add(u64::from(ty.0));
            p.hash(&mut h);
            h.add(idx.len() as u64);
            for x in idx {
                x.hash(&mut h);
            }
        }
        Op::Load(p) => {
            h.add(7);
            p.hash(&mut h);
        }
        _ => return None,
    }
    Some(h.finish())
}

#[inline]
fn inst_key_eq(insts: &[Inst], types: &[TypeDef], a_idx: u32, b_idx: u32) -> bool {
    let ia = &insts[a_idx as usize];
    let ib = &insts[b_idx as usize];
    match (&ia.op, &ib.op) {
        (Op::Bin(op1, x1, y1), Op::Bin(op2, x2, y2)) => {
            if op1 != op2 {
                return false;
            }
            let c1 = matches!(op1, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor)
                && matches!(types[ia.ty.0 as usize], TypeDef::Int(_));
            let c2 = matches!(op2, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor)
                && matches!(types[ib.ty.0 as usize], TypeDef::Int(_));
            let (x1, y1) = if c1 && y1 < x1 { (*y1, *x1) } else { (*x1, *y1) };
            let (x2, y2) = if c2 && y2 < x2 { (*y2, *x2) } else { (*x2, *y2) };
            x1 == x2 && y1 == y2
        }
        (Op::Cast(op1, v1), Op::Cast(op2, v2)) => op1 == op2 && ia.ty == ib.ty && v1 == v2,
        (Op::Cmp(p1, x1, y1), Op::Cmp(p2, x2, y2)) => p1 == p2 && x1 == x2 && y1 == y2,
        (Op::Select(c1, t1, f1), Op::Select(c2, t2, f2)) => c1 == c2 && t1 == t2 && f1 == f2,
        (Op::Extract(x1, n1), Op::Extract(x2, n2)) => x1 == x2 && n1 == n2,
        (Op::Call(f1, args1), Op::Call(f2, args2)) => f1 == f2 && args1 == args2,
        (Op::Gep(ty1, p1, idx1), Op::Gep(ty2, p2, idx2)) => {
            ty1 == ty2 && p1 == p2 && idx1 == idx2
        }
        (Op::Load(p1), Op::Load(p2)) => p1 == p2,
        _ => false,
    }
}

impl InstSet {
    fn grow(&mut self) {
        let new_cap = (self.slots.len() * 2).max(16);
        let mask = new_cap - 1;
        let mut next = vec![(0u64, EMPTY_SLOT); new_cap];
        for &(h, cur) in &self.slots {
            if cur == EMPTY_SLOT {
                continue;
            }
            let mut idx = (h as usize) & mask;
            while next[idx].1 != EMPTY_SLOT {
                idx = (idx + 1) & mask;
            }
            next[idx] = (h, cur);
        }
        self.slots = next;
    }

    fn get_or_insert(&mut self, insts: &[Inst], types: &[TypeDef], i: u32) -> Lookup {
        let Some(hash) = inst_key_hash(insts, types, i) else {
            return Lookup::Unkeyable;
        };
        if !self.slots.is_empty() {
            let mask = self.slots.len() - 1;
            let mut idx = (hash as usize) & mask;
            loop {
                let (h, cur) = self.slots[idx];
                if cur == EMPTY_SLOT {
                    if (self.len + 1) * 10 < self.slots.len() * 7 {
                        self.slots[idx] = (hash, i);
                        self.len += 1;
                        return Lookup::Inserted(hash);
                    }
                    break;
                }
                if h == hash && inst_key_eq(insts, types, cur, i) {
                    return Lookup::Hit(V::Inst(cur));
                }
                idx = (idx + 1) & mask;
            }
        }
        self.grow();
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        while self.slots[idx].1 != EMPTY_SLOT {
            idx = (idx + 1) & mask;
        }
        self.slots[idx] = (hash, i);
        self.len += 1;
        Lookup::Inserted(hash)
    }

    fn remove(&mut self, hash: u64, i: u32) {
        if self.slots.is_empty() {
            return;
        }
        let mask = self.slots.len() - 1;
        let mut idx = (hash as usize) & mask;
        loop {
            let cur = self.slots[idx].1;
            debug_assert_ne!(cur, EMPTY_SLOT, "InstSet::remove of absent entry");
            if cur == EMPTY_SLOT {
                return;
            }
            if cur == i {
                break;
            }
            idx = (idx + 1) & mask;
        }
        let mut hole = idx;
        let mut next = (hole + 1) & mask;
        loop {
            let (h, cur) = self.slots[next];
            if cur == EMPTY_SLOT {
                break;
            }
            let ideal = (h as usize) & mask;
            let dist_hole = hole.wrapping_sub(ideal) & mask;
            let dist_next = next.wrapping_sub(ideal) & mask;
            if dist_hole < dist_next {
                self.slots[hole] = (h, cur);
                hole = next;
            }
            next = (next + 1) & mask;
        }
        self.slots[hole] = (0, EMPTY_SLOT);
        self.len -= 1;
    }

    #[inline]
    fn clear(&mut self) {
        if self.len > 0 {
            self.slots.fill((0, EMPTY_SLOT));
            self.len = 0;
        }
    }
}

/// Precomputed per-function flags for [`Module::merge`]'s [`FIXED`] pass so
/// instruction loops compare integer IDs instead of matching `dx.op.` strings.
struct FixedFuncs {
    buf_load: Vec<bool>,
    annotate: Option<u32>,
    binding: Option<u32>,
}

/// Precomputed per-function category for [`Module::usage`].
#[derive(Clone, Copy)]
enum UsageCall {
    Other,
    Wave,
    Heap,
    Atomic64,
    TypedLoad,
}

/// The blocks reached from the entry, each after the blocks that dominate
/// it, and each block's children in the dominator tree.
struct Tree {
    order: Vec<usize>,
    children: Vec<Vec<usize>>,
    /// Per block: the reached blocks that branch to it, once per edge.
    preds: Vec<Vec<usize>>,
    /// Per block: its immediate dominator (`usize::MAX` where not reached; the entry its own).
    idom: Vec<usize>,
    /// Per block: its depth in the dominator tree.
    depth: Vec<usize>,
}

/// The comparison that holds exactly when `p` does not (floats 0-15,
/// integers 32-41).
fn opposite(p: u8) -> u8 {
    match p {
        0..=15 => 15 - p,
        pred::EQ => pred::NE,
        pred::NE => pred::EQ,
        pred::IUGT => pred::IULE,
        pred::IULE => pred::IUGT,
        pred::IUGE => pred::IULT,
        pred::IULT => pred::IUGE,
        pred::SGT => pred::SLE,
        pred::SLE => pred::SGT,
        pred::SGE => pred::SLT,
        _ => pred::SGE,
    }
}

/// What holds in the block being walked: values that are a known bit there
/// (direct-indexed by instruction ID: `0 = unknown, 1 = false, 2 = true`), and
/// comparisons (by their operands) with a known outcome, backed by flat undo
/// stacks to avoid per-block heap allocations during the dominator-tree walk.
struct Facts {
    bits: Vec<u8>,
    bits_undo: Vec<u32>,
    compares: FxHashMap<(u8, V, V), bool>,
    compares_undo: Vec<(u8, V, V)>,
}

impl Facts {
    fn new(num_insts: usize) -> Self {
        Self {
            bits: vec![0; num_insts],
            bits_undo: Vec::new(),
            compares: FxHashMap::default(),
            compares_undo: Vec::new(),
        }
    }
}

fn mask(bits: u32) -> u64 {
    if bits >= 64 { !0 } else { (1 << bits) - 1 }
}

/// The answer of float predicate `p` (`pred::FALSE..=pred::TRUE`) for f32 constants of bits `x`
/// and `y`, when it is one answer whether or not the host flushes f32 denormals to a zero of
/// their sign; `None` where the two differ (a denormal against a zero or another denormal: IEEE
/// says `1e-45 == 0` is false, a flushing compare true). Bits 0-2 of a predicate: equal, greater,
/// less; bit 3: or unordered.
fn float_cmp_folds(p: u8, x: u32, y: u32) -> Option<bool> {
    let holds = |x: f32, y: f32| {
        if x.is_nan() || y.is_nan() {
            p & 8 != 0
        } else {
            (p & 1 != 0 && x == y) || (p & 2 != 0 && x > y) || (p & 4 != 0 && x < y)
        }
    };
    let flush = |b: u32| if b & 0x7F80_0000 == 0 { b & 0x8000_0000 } else { b };
    let ieee = holds(f32::from_bits(x), f32::from_bits(y));
    (ieee == holds(f32::from_bits(flush(x)), f32::from_bits(flush(y)))).then_some(ieee)
}

/// `x` of `bits` bits as a signed number.
fn signed(bits: u32, x: u64) -> i64 {
    if bits < 64 && x >> (bits - 1) & 1 != 0 {
        (x | !mask(bits)) as i64
    } else {
        x as i64
    }
}

/// What `v` stands for after the replacements so far.
fn resolve(repl: &[Option<V>], mut v: V) -> V {
    while let V::Inst(i) = v {
        match repl[i as usize] {
            Some(r) => v = r,
            None => break,
        }
    }
    v
}

/// Replaces every value `op` reads by `f` of it.
fn map_operands(op: &mut Op, mut f: impl FnMut(V) -> V) {
    match op {
        Op::Bin(_, a, b) | Op::Cmp(_, a, b) | Op::Store(a, b) | Op::AtomicRmw(_, a, b) => {
            *a = f(*a);
            *b = f(*b);
        }
        Op::Cast(_, v) | Op::Extract(v, _) | Op::Load(v) => *v = f(*v),
        Op::Select(a, b, c) | Op::CmpXchg(a, b, c) => {
            *a = f(*a);
            *b = f(*b);
            *c = f(*c);
        }
        Op::Call(_, args) => args.iter_mut().for_each(|a| *a = f(*a)),
        Op::Phi(inc) => inc.iter_mut().for_each(|x| x.0 = f(x.0)),
        Op::Gep(_, p, idx) => {
            *p = f(*p);
            idx.iter_mut().for_each(|i| *i = f(*i));
        }
    }
}

/// What a call does besides returning its result.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Effect {
    /// Nothing, and the result depends on the arguments alone for the whole
    /// run of the shader (arithmetic, handles, inputs, constant buffers,
    /// resource sizes).
    Pure,
    /// Nothing, but the result depends on memory a store may change
    /// (buffer and texture reads).
    Reads,
    /// Nothing, but the result depends on which lanes run the instruction
    /// (wave and quad operations).
    Lanes,
    /// Stores, atomics, barriers, outputs, discards: always kept.
    Writes,
}

pub(super) fn effect(f: &Func) -> Effect {
    let name = f.name.strip_prefix("dx.op.").unwrap_or(&f.name);
    match f.attr {
        Some(Attr::ReadNone) => Effect::Pure,
        // A shader cannot write a constant buffer or resize a resource.
        Some(Attr::ReadOnly)
            if name.starts_with("cbufferLoadLegacy") || name.starts_with("getDimensions") =>
        {
            Effect::Pure
        }
        Some(Attr::ReadOnly) if name.starts_with("wave") => Effect::Lanes,
        Some(Attr::ReadOnly) => Effect::Reads,
        // Declared with the attribute of calls that have effects, and have
        // none: they read the other lanes' values.
        _ if name.starts_with("wave") || name.starts_with("quad") => Effect::Lanes,
        _ => Effect::Writes,
    }
}

impl Module {
    /// Runs the clean-up passes named in `passes` ([`ALL`]: every one).
    #[cfg(test)]
    pub(crate) fn optimise(&mut self, passes: u32) {
        self.optimise_with(passes, crate::emit::cfg_simplify(), crate::emit::opt_extra());
    }

    /// [`Self::optimise`], with the steps of [`Self::simplify_cfg`] in `cfg`
    /// (0: none, the translation as without the pass).
    #[cfg(test)]
    pub(crate) fn optimise_cfg(&mut self, passes: u32, cfg: u8) {
        self.optimise_with(passes, cfg, Extra::default());
    }

    /// [`Self::optimise_cfg`], with the opt-in passes of `extra` (`Extra::default()`: none).
    pub(crate) fn optimise_with(&mut self, passes: u32, cfg: u8, extra: Extra) {
        self.optimise_placing(passes, cfg, extra, VALUES_MIN_MERGED);
    }

    /// [`Self::optimise_with`], with the least number of instructions [`Extra::value_place`]
    /// must merge to be kept ([`VALUES_MIN_MERGED`] outside tests).
    fn optimise_placing(&mut self, passes: u32, cfg: u8, extra: Extra, least_merged: usize) {
        if passes & (FOLD | REUSE | FACTS | LOADS | FIXED) != 0 {
            // Values merged in one round can make two joins the same in
            // the next (a loop's registers that only go round), and a
            // branch that goes one way leaves blocks with one way in.
            let mut ped_search = extra.newer_amd
                && passes & FACTS != 0
                && crate::emit::by_hash::current_hash() == PED_SEARCH_PROGRAM;
            for _ in 0..4 {
                let mut changed = false;
                if extra.clean & CLEAN_SELECTS != 0 && passes & FOLD != 0 {
                    changed |= self.factor_select_i1();
                }
                changed |= self.merge(passes, extra.loads & LOADS_DOM != 0);
                if extra.newer_amd && passes & FACTS != 0 {
                    changed |= self.thread();
                }
                if ped_search && self.fold_ped_search() {
                    ped_search = false;
                    changed = true;
                }
                if extra.loads & LOADS_WIDE != 0 && passes & LOADS != 0 {
                    changed |= self.coalesce_raw_loads();
                }
                if passes & FOLD != 0 {
                    if extra.clean & CLEAN_SELECTS != 0 {
                        changed |= self.simplify_select_trees();
                    }
                    changed |= self.elide_masked_selects();
                    changed |= self.retype_float_phis();
                    changed |= self.prune();
                    if extra.newer_amd || extra.plain_branches {
                        changed |= self.branch_on_plain_conditions();
                    }
                    if cfg != 0 {
                        // Dead ALU and unread phis dropped first, so dead
                        // diamonds become empty trampolines for `simplify_cfg`.
                        let reached = if passes & DEAD != 0 {
                            let effects = self.effects();
                            Some(self.drop_dead_insts(&effects))
                        } else {
                            None
                        };
                        changed |= self.simplify_cfg(reached, cfg);
                    }
                }
                if !changed {
                    break;
                }
            }
        }
        if extra.dedup_lanes && passes & REUSE != 0 && self.blocks.len() > 1 {
            // The lane index first: the lanes made of it in each block are then one value for
            // the merge, and the reads of them one key.
            if self.dedup_lane_indices() > 0 {
                self.merge(passes, extra.loads & LOADS_DOM != 0);
            }
            self.dedup_lane_reads();
        }
        if extra.value_place && self.blocks.len() > 1 {
            let effects = self.effects();
            self.place_shared_values(passes, &effects, least_merged, extra.loads & LOADS_DOM != 0);
        }
        if extra.lmb & LMB_LEGACY != 0 && passes & FOLD != 0 {
            self.lmb_legacy_guards();
        }
        if extra.clean & CLEAN_GUARDS != 0 && passes & (FOLD | DEAD) == (FOLD | DEAD) {
            self.fold_scaled_integer_guards();
        }
        if extra.loads & LOADS_READS != 0 && passes & LOADS != 0 {
            self.coalesce_raw_reads();
            // (with `dead_chan_narrow`: after the last dead-code pass, below)
            if passes & DEAD != 0 && !extra.dead_chan_narrow {
                self.narrow_raw_loads();
            }
        }
        if extra.edynu & EDYNU_JUMPS != 0 {
            self.forward();
        }
        // The merges and placements after the loop can leave a branch on a fresh negation
        // (vodka b58628c048): plain again before the dead code drops the `xor`.
        if extra.plain_branches && passes & FOLD != 0 {
            self.branch_on_plain_conditions();
        }
        if passes & DEAD != 0 {
            if extra.dead_chan_narrow {
                self.trim_packed_inputs();
            }
            self.drop_dead();
            // The lanes whose readers were dead are unread now too.
            if extra.dead_chan_narrow && extra.loads & LOADS_READS != 0 && passes & LOADS != 0 {
                self.narrow_raw_loads();
            }
            if extra.clean & CLEAN_BARRIERS != 0 {
                self.dedup_barriers();
            }
            // Blocks the dead code left empty are left out too (Edynu: bc6ca78d5425c179 145 to
            // 129 VGPRs on an RX 6900 XT, 39f0e9aeb156a61c the same).
            if extra.edynu & EDYNU_JUMPS != 0 {
                self.forward();
            }
        }
        // Last: on the blocks as they are written (a join's size, which blocks are empty).
        if extra.edynu & EDYNU_TAILS != 0 {
            self.tails();
        }
        // After every pass that moves or merges a value, so that the gradients stay at the join they are made in.
        if road_on() && passes & FOLD != 0 && crate::emit::by_hash::current_hash() == ROAD_MATERIAL {
            self.road_normal_gradients();
        }
    }

    /// Whether instruction `id` is a strictly pure, total, per-lane scalar op
    /// whose inactive-lane inputs can never trap, read/write memory, or leak
    /// across lanes/quads. Explicitly excludes quad derivatives (`83..=86`),
    /// wave/quad intrinsics, memory/texture/handle/barrier/atomic/discard ops,
    /// `Phi`, `Extract`, integer division/remainder, float-to-int casts, and
    /// non-constant or out-of-range shifts.
    fn is_pure_lane_scalar_op(&self, id: u32) -> bool {
        let inst = &self.insts[id as usize];
        let is_fp = matches!(self.types[inst.ty.0 as usize], TypeDef::Float | TypeDef::Double);
        match &inst.op {
            Op::Bin(op, _, b) => match op {
                Bin::Add | Bin::Sub | Bin::Mul | Bin::And | Bin::Or | Bin::Xor => true,
                Bin::UDiv | Bin::SDiv => is_fp,
                Bin::URem => false,
                Bin::Shl | Bin::LShr | Bin::AShr => self
                    .int_bits(inst.ty)
                    .is_some_and(|w| self.int_k(*b).is_some_and(|(_, k)| k < u64::from(w))),
            },
            Op::Cast(
                Cast::Bitcast
                | Cast::Trunc
                | Cast::ZExt
                | Cast::SExt
                | Cast::UiToFp
                | Cast::SiToFp,
                _,
            ) => true,
            Op::Cmp(..) | Op::Select(..) => true,
            Op::Call(f, args) => {
                let Some((_, code)) = args.first().and_then(|&a| self.int_k(a)) else {
                    return false;
                };
                match self.funcs[*f as usize].name.as_str() {
                    // Pure per-lane scalar unary float ops ONLY (FAbs=6 .. Round_z=29);
                    // strictly excludes DerivCoarse/Fine (83..=86). Enforce exact arity
                    // so every queued pure op visits at most 4 operands.
                    "dx.op.unary.f32" | "dx.op.unary.f16" => {
                        args.len() == 2 && (6..=29).contains(&code)
                    }
                    "dx.op.unaryBits.i32" => args.len() == 2 && (30..=34).contains(&code),
                    "dx.op.binary.f32" | "dx.op.binary.f16" | "dx.op.binary.i32" => {
                        args.len() == 3 && (35..=40).contains(&code)
                    }
                    "dx.op.tertiary.f32" | "dx.op.tertiary.f16" | "dx.op.tertiary.i32" => {
                        args.len() == 4 && (46..=53).contains(&code)
                    }
                    "dx.op.legacyF32ToF16" | "dx.op.legacyF16ToF32" => {
                        args.len() == 2 && matches!(code, 130 | 131)
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// Bit-exact intra-block backward elimination of predicated `select(c, t, f)`
    /// temporaries whose every reachable consumer lives in the same basic block
    /// and ignores the value whenever `c == false`.
    ///
    /// Confining propagation strictly to intra-block uses guarantees
    /// `delta cross-block live-in <= 0` (replacing `s = select(c, t, f)` with `t`
    /// inside `s`'s own block never adds any value to any block's `live-in` set,
    /// while killing dead `f` live ranges and collapsing chained predicated
    /// arithmetic directly).
    fn elide_masked_selects(&mut self) -> bool {
        self.elide_masked_selects_inner().changed
    }

    fn elide_masked_selects_inner(&mut self) -> ElideSelectStats {
        let mut stats = ElideSelectStats::default();
        if self.blocks.is_empty() || self.insts.is_empty() {
            return stats;
        }
        let reached = self.reached();
        let has_select = self.blocks.iter().enumerate().any(|(b, blk)| {
            reached[b]
                && blk
                    .body
                    .iter()
                    .any(|&id| matches!(self.insts[id as usize].op, Op::Select(V::Inst(_), _, _)))
        });
        if !has_select {
            return stats;
        }

        let n = self.insts.len();
        let mut total_uses = vec![0u32; n];
        let mut def_block = vec![usize::MAX; n];
        let mut pos_in_block = vec![u32::MAX; n];
        let mut is_pure = vec![false; n];
        // Flat instruction-indexed adjacency list for `i1` `and` predicate
        // children (`(child_id, next_edge)`), avoiding hash-map collision paths.
        let mut child_head = vec![EMPTY_SLOT; n];
        let mut child_tail = vec![EMPTY_SLOT; n];
        let mut child_edges: Vec<(u32, u32)> = Vec::new();
        let mut has_select_in_block = vec![false; self.blocks.len()];

        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &p in &blk.phis {
                def_block[p as usize] = b;
            }
            for (pos, &id) in blk.body.iter().enumerate() {
                def_block[id as usize] = b;
                pos_in_block[id as usize] = pos as u32;
                is_pure[id as usize] = self.is_pure_lane_scalar_op(id);
            }
        }

        let mut push_child = |parent: u32, child: u32| {
            let e = child_edges.len() as u32;
            child_edges.push((child, EMPTY_SLOT));
            let p = parent as usize;
            if child_head[p] == EMPTY_SLOT {
                child_head[p] = e;
            } else {
                child_edges[child_tail[p] as usize].1 = e;
            }
            child_tail[p] = e;
        };

        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            let mut bump = |v: V| {
                if let V::Inst(id) = v {
                    total_uses[id as usize] = total_uses[id as usize].saturating_add(1);
                }
            };
            for &p in &blk.phis {
                for_each_operand(&self.insts[p as usize].op, &mut bump);
            }
            for &id in &blk.body {
                let idx = id as usize;
                for_each_operand(&self.insts[idx].op, &mut bump);
                match self.insts[idx].op {
                    Op::Select(V::Inst(_), _, _) => {
                        has_select_in_block[b] = true;
                    }
                    Op::Bin(Bin::And, a, b_op) if self.int_bits(self.insts[idx].ty) == Some(1) => {
                        if let V::Inst(ai) = a {
                            push_child(ai, id);
                        }
                        if let V::Inst(bi) = b_op
                            && V::Inst(bi) != a
                        {
                            push_child(bi, id);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(Term::CondBr(c, ..)) = blk.term {
                bump(c);
            }
        }

        // Flat instruction-indexed per-block select grouping reused across blocks
        // via `blk_stamp` (strictly O(|block|) per block, zero hashing).
        let mut sel_gen = vec![0u32; n];
        let mut sel_head = vec![EMPTY_SLOT; n];
        let mut sel_tail = vec![EMPTY_SLOT; n];
        let mut sel_count = vec![0u32; n];
        let mut blk_stamp = 0u32;
        let mut blk_sel_nodes: Vec<(u32, u32)> = Vec::new();
        let mut blk_cond_order: Vec<u32> = Vec::new();

        let mut in_valid = vec![0u32; n];
        let mut rem_gen = vec![0u32; n];
        let mut rem_val = vec![0u32; n];
        let mut masked_gen = vec![0u32; n];
        let mut stamp = 0u32;
        let mut valid_cs: Vec<u32> = Vec::new();
        let mut bfs: Vec<(u32, u8)> = Vec::new();
        let mut queue: Vec<usize> = Vec::new();
        let mut replacements: Vec<Option<V>> = vec![None; n];
        let mut replaced_ids: Vec<u32> = Vec::new();

        for (blk_id, blk) in self.blocks.iter().enumerate() {
            if !reached[blk_id] || !has_select_in_block[blk_id] {
                continue;
            }
            blk_stamp = blk_stamp.wrapping_add(1);
            if blk_stamp == 0 {
                sel_gen.fill(0);
                blk_stamp = 1;
            }
            blk_sel_nodes.clear();
            blk_cond_order.clear();

            for &id in &blk.body {
                if let Op::Select(V::Inst(c), _, _) = self.insts[id as usize].op {
                    let ci = c as usize;
                    let node = blk_sel_nodes.len() as u32;
                    blk_sel_nodes.push((id, EMPTY_SLOT));
                    if sel_gen[ci] != blk_stamp {
                        sel_gen[ci] = blk_stamp;
                        sel_head[ci] = node;
                        sel_tail[ci] = node;
                        sel_count[ci] = 1;
                        blk_cond_order.push(c);
                    } else {
                        blk_sel_nodes[sel_tail[ci] as usize].1 = node;
                        sel_tail[ci] = node;
                        sel_count[ci] = sel_count[ci].saturating_add(1);
                    }
                }
            }

            let mut budget = blk
                .body
                .len()
                .saturating_mul(ELIDE_SELECT_WALK_BUDGET_PER_INST)
                .max(ELIDE_SELECT_MIN_BLOCK_BUDGET);
            let mut consume = || -> bool {
                if budget == 0 {
                    return false;
                }
                budget -= 1;
                stats.walk_steps += 1;
                true
            };

            for &c in &blk_cond_order {
                let ci = c as usize;
                let has_children = child_head[ci] != EMPTY_SLOT;
                if sel_count[ci] < 2 && !has_children {
                    continue;
                }
                stamp = stamp.wrapping_add(1);
                if stamp == 0 {
                    in_valid.fill(0);
                    rem_gen.fill(0);
                    masked_gen.fill(0);
                    stamp = 1;
                }
                valid_cs.clear();
                bfs.clear();
                bfs.push((c, 0));
                in_valid[ci] = stamp;
                valid_cs.push(c);
                let mut head = 0usize;
                let mut exhausted = false;
                while head < bfs.len() && valid_cs.len() < 64 {
                    let (cur, depth) = bfs[head];
                    head += 1;
                    if !consume() {
                        exhausted = true;
                        break;
                    }
                    if depth >= 4 {
                        continue;
                    }
                    let mut edge = child_head[cur as usize];
                    while edge != EMPTY_SLOT {
                        if valid_cs.len() >= 64 {
                            break;
                        }
                        if !consume() {
                            exhausted = true;
                            break;
                        }
                        let (k, next_edge) = child_edges[edge as usize];
                        if in_valid[k as usize] != stamp {
                            in_valid[k as usize] = stamp;
                            valid_cs.push(k);
                            bfs.push((k, depth + 1));
                        }
                        edge = next_edge;
                    }
                    if exhausted {
                        break;
                    }
                }
                if exhausted {
                    stats.budget_exhausted_blocks += 1;
                    break;
                }

                queue.clear();
                // Select lists are built in block-body order, so `first_sid` is
                // the earliest instruction in `blk_id` that can be rewritten for
                // `c`. Since non-phi operands in a basic block strictly precede
                // their users, walking before `min_pos` can never reach any
                // target select of `c`.
                let first_sid = blk_sel_nodes[sel_head[ci] as usize].0;
                let min_pos = pos_in_block[first_sid as usize];
                // Strict intra-block guard: only decrement uses of pure
                // instructions defined in `blk_id` at or after `min_pos`. Any
                // cross-block use is never decremented, so instructions with
                // cross-block uses (or defined outside `blk_id`) can never reach
                // `rem == 0` -> guarantees delta cross-block live-in <= 0.
                let dec_use = |op_id: usize,
                               def_block: &[usize],
                               pos_in_block: &[u32],
                               blk_id: usize,
                               min_pos: u32,
                               is_pure: &[bool],
                               total_uses: &[u32],
                               rem_gen: &mut [u32],
                               rem_val: &mut [u32],
                               masked_gen: &mut [u32],
                               queue: &mut Vec<usize>,
                               stamp: u32| {
                    let op_pos = pos_in_block[op_id];
                    if def_block[op_id] != blk_id
                        || op_pos < min_pos
                        || !is_pure[op_id]
                        || total_uses[op_id] == 0
                    {
                        return;
                    }
                    if rem_gen[op_id] != stamp {
                        rem_gen[op_id] = stamp;
                        rem_val[op_id] = total_uses[op_id];
                    }
                    if rem_val[op_id] > 0 {
                        rem_val[op_id] -= 1;
                        if rem_val[op_id] == 0 && masked_gen[op_id] != stamp {
                            masked_gen[op_id] = stamp;
                            if op_pos > min_pos {
                                queue.push(op_id);
                            }
                        }
                    }
                };

                // Seed direct `Select(uc, t, _)` mask sinks within `blk_id`
                // (each edge visited once). Only `Select` is a poison barrier in
                // LLVM IR (`select(false, poison, f) == f`), so `and i1 c, x` is
                // intentionally NOT treated as a mask sink.
                'seed: for &uc in &valid_cs {
                    let uci = uc as usize;
                    if sel_gen[uci] != blk_stamp {
                        continue;
                    }
                    let mut node = sel_head[uci];
                    while node != EMPTY_SLOT {
                        if !consume() {
                            exhausted = true;
                            break 'seed;
                        }
                        let (sid, next_node) = blk_sel_nodes[node as usize];
                        if let Op::Select(_, V::Inst(t_id), _) = self.insts[sid as usize].op {
                            dec_use(
                                t_id as usize,
                                &def_block,
                                &pos_in_block,
                                blk_id,
                                min_pos,
                                &is_pure,
                                &total_uses,
                                &mut rem_gen,
                                &mut rem_val,
                                &mut masked_gen,
                                &mut queue,
                                stamp,
                            );
                        }
                        node = next_node;
                    }
                }
                if exhausted {
                    stats.budget_exhausted_blocks += 1;
                    break;
                }

                // Propagate backward through strictly pure intra-block per-lane
                // scalar ops (each queued op has <= 4 operands).
                while let Some(u) = queue.pop() {
                    if !consume() {
                        exhausted = true;
                        break;
                    }
                    match &self.insts[u].op {
                        Op::Select(uc, _, uf)
                            if matches!(*uc, V::Inst(k) if in_valid[k as usize] == stamp) =>
                        {
                            if let V::Inst(k) = *uc {
                                dec_use(
                                    k as usize,
                                    &def_block,
                                    &pos_in_block,
                                    blk_id,
                                    min_pos,
                                    &is_pure,
                                    &total_uses,
                                    &mut rem_gen,
                                    &mut rem_val,
                                    &mut masked_gen,
                                    &mut queue,
                                    stamp,
                                );
                            }
                            if let V::Inst(fi) = *uf {
                                dec_use(
                                    fi as usize,
                                    &def_block,
                                    &pos_in_block,
                                    blk_id,
                                    min_pos,
                                    &is_pure,
                                    &total_uses,
                                    &mut rem_gen,
                                    &mut rem_val,
                                    &mut masked_gen,
                                    &mut queue,
                                    stamp,
                                );
                            }
                        }
                        op => {
                            for_each_operand(op, |v| {
                                if let V::Inst(op_id) = v {
                                    dec_use(
                                        op_id as usize,
                                        &def_block,
                                        &pos_in_block,
                                        blk_id,
                                        min_pos,
                                        &is_pure,
                                        &total_uses,
                                        &mut rem_gen,
                                        &mut rem_val,
                                        &mut masked_gen,
                                        &mut queue,
                                        stamp,
                                    );
                                }
                            });
                        }
                    }
                }
                if exhausted {
                    // Keep original operands for this predicate and the rest of the block.
                    stats.budget_exhausted_blocks += 1;
                    break;
                }

                // Commit replacements ONLY for `c`'s own selects (`sel_head[ci]`),
                // never for stronger descendant predicates in `valid_cs`.
                // `masked_gen[sid] == stamp` proves `sid` is unobservable when
                // `c == false`; since `sid` itself tests `c`, replacing `sid`
                // with its true arm is exact for both `c == true` and `c == false`.
                let mut node = sel_head[ci];
                while node != EMPTY_SLOT {
                    let (sid, next_node) = blk_sel_nodes[node as usize];
                    if masked_gen[sid as usize] == stamp
                        && let Op::Select(_, t, _) = self.insts[sid as usize].op
                        && replacements[sid as usize].is_none()
                    {
                        replacements[sid as usize] = Some(t);
                        replaced_ids.push(sid);
                    }
                    node = next_node;
                }
            }
        }

        if replaced_ids.is_empty() {
            return stats;
        }
        // Resolve each replacement chain once with path compression so every
        // operand rewrite below is a single O(1) array lookup (eliminates O(N^2)
        // prefix walks on chained replacements, including dead instructions).
        let mut resolved: Vec<Option<V>> = vec![None; n];
        let mut chain: Vec<u32> = Vec::new();
        for &start in &replaced_ids {
            if resolved[start as usize].is_some() {
                continue;
            }
            stamp = stamp.wrapping_add(1);
            if stamp == 0 {
                in_valid.fill(0);
                stamp = 1;
            }
            chain.clear();
            let mut cur = start;
            let target = loop {
                if let Some(done) = resolved[cur as usize] {
                    break done;
                }
                let Some(next) = replacements[cur as usize] else {
                    break V::Inst(cur);
                };
                if in_valid[cur as usize] == stamp {
                    // Defensive cycle break (SSA intra-block chains are acyclic).
                    break V::Inst(cur);
                }
                in_valid[cur as usize] = stamp;
                chain.push(cur);
                stats.resolve_steps += 1;
                match next {
                    V::Inst(nid) => cur = nid,
                    other => break other,
                }
            };
            for &id in &chain {
                resolved[id as usize] = Some(target);
            }
        }
        let resolve = |v: V| match v {
            V::Inst(id) => resolved[id as usize].unwrap_or(v),
            _ => v,
        };
        for blk in &self.blocks {
            for &p in &blk.phis {
                map_operands(&mut self.insts[p as usize].op, resolve);
            }
            for &id in &blk.body {
                map_operands(&mut self.insts[id as usize].op, resolve);
            }
        }
        for blk in &mut self.blocks {
            if let Some(Term::CondBr(c, ..)) = &mut blk.term {
                *c = resolve(*c);
            }
        }
        stats.changed = true;
        stats
    }

    /// Per function: what a call of it does.
    pub(super) fn effects(&self) -> Vec<Effect> {
        self.funcs.iter().map(effect).collect()
    }

    /// The blocks reached from the entry.
    pub(super) fn reached(&self) -> Vec<bool> {
        let mut seen = vec![false; self.blocks.len()];
        if self.blocks.is_empty() {
            return seen;
        }
        let mut stack = vec![0usize];
        seen[0] = true;
        while let Some(b) = stack.pop() {
            for &s in successors(self.blocks[b].term).iter() {
                if !seen[s] {
                    seen[s] = true;
                    stack.push(s);
                }
            }
        }
        seen
    }

    fn dominator_tree(&self) -> Tree {
        let n = self.blocks.len();
        let succs = |b: usize| successors(self.blocks[b].term);
        // Reverse postorder, as `write` lays the blocks out.
        let mut seen = vec![false; n];
        let mut post = Vec::new();
        let mut stack = vec![(0usize, 0usize)];
        seen[0] = true;
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            top.1 += 1;
            match succs(b).get(k) {
                Some(&s) if !seen[s] => {
                    seen[s] = true;
                    stack.push((s, 0));
                }
                Some(_) => {}
                None => {
                    post.push(b);
                    stack.pop();
                }
            }
        }
        post.reverse();
        let order = post;
        let mut number = vec![usize::MAX; n];
        for (k, &b) in order.iter().enumerate() {
            number[b] = k;
        }
        let mut preds = vec![Vec::new(); n];
        for &b in &order {
            for &s in succs(b).iter() {
                preds[s].push(b);
            }
        }
        // Immediate dominators (Cooper, Harvey and Kennedy's iteration).
        let mut idom = vec![usize::MAX; n];
        idom[0] = 0;
        let mut changed = true;
        while changed {
            changed = false;
            for &b in &order[1..] {
                let mut new = usize::MAX;
                for &p in &preds[b] {
                    if idom[p] == usize::MAX {
                        continue;
                    }
                    if new == usize::MAX {
                        new = p;
                        continue;
                    }
                    let (mut x, mut y) = (p, new);
                    while x != y {
                        while number[x] > number[y] {
                            x = idom[x];
                        }
                        while number[y] > number[x] {
                            y = idom[y];
                        }
                    }
                    new = x;
                }
                if idom[b] != new {
                    idom[b] = new;
                    changed = true;
                }
            }
        }
        let mut children = vec![Vec::new(); n];
        let mut depth = vec![0; n];
        for &b in &order[1..] {
            children[idom[b]].push(b);
            depth[b] = depth[idom[b]] + 1;
        }
        Tree {
            order,
            children,
            preds,
            idom,
            depth,
        }
    }

    /// Notes that `v` (an i1) is `holds` in the block being walked, and what
    /// follows from it for the values `v` was made of.
    fn learn(&self, v: V, holds: bool, facts: &mut Facts, depth: u32) {
        let V::Inst(i) = v else { return };
        if facts.bits[i as usize] != 0 {
            return;
        }
        facts.bits[i as usize] = if holds { 2 } else { 1 };
        facts.bits_undo.push(i);
        if depth == 0 {
            return;
        }
        match self.insts[i as usize].op {
            // Both terms of an `and` that holds hold; neither of an `or`
            // that does not.
            Op::Bin(Bin::And, a, b) if holds => {
                self.learn(a, true, facts, depth - 1);
                self.learn(b, true, facts, depth - 1);
            }
            Op::Bin(Bin::Or, a, b) if !holds => {
                self.learn(a, false, facts, depth - 1);
                self.learn(b, false, facts, depth - 1);
            }
            Op::Bin(Bin::Xor, a, b) => {
                let (x, k) = match (self.int_k(a), self.int_k(b)) {
                    (None, Some((1, k))) => (a, k),
                    (Some((1, k)), None) => (b, k),
                    _ => return,
                };
                self.learn(x, holds != (k != 0), facts, depth - 1);
            }
            // The opposite comparison of the same operands.
            Op::Cmp(p, a, b) => {
                let key = (opposite(p), a, b);
                if let std::collections::hash_map::Entry::Vacant(e) = facts.compares.entry(key) {
                    e.insert(!holds);
                    facts.compares_undo.push(key);
                }
            }
            _ => {}
        }
    }

    fn int_bits(&self, ty: Ty) -> Option<u32> {
        match self.types[ty.0 as usize] {
            TypeDef::Int(bits) => Some(bits),
            _ => None,
        }
    }

    /// Whether constant `v` (`from -> to`) can be bitcast without emitting an instruction.
    fn can_const_bitcast(&self, v: V, from: Ty, to: Ty) -> bool {
        let V::Const(c) = v else { return false };
        let Some(to_ty) = self.types.get(to.0 as usize) else {
            return false;
        };
        let to_float = matches!(to_ty, TypeDef::Float);
        match self.consts.get(c as usize).map(|(_, k)| k) {
            Some(Const::Int(bits)) if to_float && self.int_bits(from) == Some(32) => {
                let b32 = *bits as u32;
                !((b32 & 0x7fc0_0000) == 0x7f80_0000 && (b32 & 0x003f_ffff) != 0)
            }
            Some(Const::Float(_)) if self.int_bits(to) == Some(32) => true,
            Some(Const::Undef) => true,
            _ => false,
        }
    }

    /// Whether `v` (`from -> to`) can be reinterpreted without emitting a bitcast instruction.
    fn can_free_bitcast(&self, v: V, from: Ty, to: Ty) -> bool {
        if let V::Inst(j) = v
            && let Op::Cast(Cast::Bitcast, z) = self.insts[j as usize].op
            && self.type_of(z) == to
        {
            return true;
        }
        self.can_const_bitcast(v, from, to)
    }

    /// Constant bitcast `from -> to` without emitting an instruction,
    /// rejecting signaling-NaN integer bit patterns into `f32`.
    fn const_bitcast(&mut self, v: V, from: Ty, to: Ty) -> Option<V> {
        let V::Const(c) = v else { return None };
        let to_float = matches!(self.types.get(to.0 as usize)?, TypeDef::Float);
        match self.consts.get(c as usize)?.1 {
            Const::Int(bits) if to_float && self.int_bits(from) == Some(32) => {
                let b32 = bits as u32;
                if (b32 & 0x7fc0_0000) == 0x7f80_0000 && (b32 & 0x003f_ffff) != 0 {
                    return None;
                }
                Some(self.f32(b32))
            }
            Const::Float(bits) if self.int_bits(to) == Some(32) => {
                Some(self.int_const(to, i64::from(bits as i32)))
            }
            Const::Undef => Some(self.undef(to)),
            _ => None,
        }
    }

    /// Reinterprets `v` (`from -> to`) for free when `v` is an inverse bitcast
    /// from `to` or a bitcastable constant.
    fn free_bitcast(&mut self, v: V, from: Ty, to: Ty) -> Option<V> {
        if let V::Inst(j) = v
            && let Op::Cast(Cast::Bitcast, z) = self.insts[j as usize].op
            && self.type_of(z) == to
        {
            return Some(z);
        }
        self.const_bitcast(v, from, to)
    }

    /// An integer constant's width and value (the bits of that width).
    pub(crate) fn int_k(&self, v: V) -> Option<(u32, u64)> {
        let V::Const(i) = v else { return None };
        let (ty, Const::Int(x)) = &self.consts[i as usize] else {
            return None;
        };
        let bits = self.int_bits(*ty)?;
        Some((bits, *x as u64 & mask(bits)))
    }

    /// The constant `x` of the integer type `ty`, kept sign-extended as
    /// [`Module::i32`] and [`Module::bool`] keep theirs.
    fn k(&mut self, ty: Ty, bits: u32, x: u64) -> V {
        self.int_const(ty, signed(bits, x & mask(bits)))
    }

    /// The value instruction `i` is known to have without it, if any: a
    /// constant or an earlier value. May instead give `i` simpler operands
    /// (`changed` says so).
    fn simplify(&mut self, i: u32, changed: &mut bool) -> Option<V> {
        let ty = self.insts[i as usize].ty;
        match self.insts[i as usize].op {
            Op::Bin(op, a, b) => {
                // Floats: `x + 0.0`, `x * 1.0` and the like are not `x` for
                // every `x` (a negative zero, a signalling NaN).
                let bits = self.int_bits(ty)?;
                let (ka, kb) = (self.int_k(a).map(|k| k.1), self.int_k(b).map(|k| k.1));
                let all = mask(bits);
                if let (Some(x), Some(y)) = (ka, kb) {
                    // A shift by the width or more and a division by zero
                    // have no defined result: left as they are.
                    let amount = u32::try_from(y).ok().filter(|&y| y < bits);
                    let r = match op {
                        Bin::Add => x.wrapping_add(y),
                        Bin::Sub => x.wrapping_sub(y),
                        Bin::Mul => x.wrapping_mul(y),
                        Bin::And => x & y,
                        Bin::Or => x | y,
                        Bin::Xor => x ^ y,
                        Bin::Shl => x << amount?,
                        Bin::LShr => x >> amount?,
                        Bin::AShr => (signed(bits, x) >> amount?) as u64,
                        Bin::UDiv if y != 0 => x / y,
                        Bin::URem if y != 0 => x % y,
                        _ => return None,
                    };
                    return Some(self.k(ty, bits, r));
                }
                match (op, ka, kb) {
                    (
                        Bin::Add | Bin::Sub | Bin::Or | Bin::Xor | Bin::Shl | Bin::LShr | Bin::AShr,
                        _,
                        Some(0),
                    ) => Some(a),
                    (Bin::Add | Bin::Or | Bin::Xor, Some(0), _) => Some(b),
                    (Bin::Mul | Bin::UDiv, _, Some(1)) => Some(a),
                    (Bin::Mul, Some(1), _) => Some(b),
                    (Bin::Mul | Bin::And, _, Some(0)) => Some(b),
                    (Bin::Mul | Bin::And, Some(0), _) => Some(a),
                    (Bin::And, _, Some(m)) if m == all => Some(a),
                    (Bin::And, Some(m), _) if m == all => Some(b),
                    (Bin::Or, _, Some(m)) if m == all => Some(b),
                    (Bin::Or, Some(m), _) if m == all => Some(a),
                    (Bin::And | Bin::Or, _, _) if a == b => Some(a),
                    (Bin::LShr, _, Some(sh)) if sh > 0 && sh < u64::from(bits) => {
                        // Extracting the upper half of a packed pair `lo | (hi << 16)` where
                        // `lo` fits strictly in the lower `sh` bits gives `hi` directly when
                        // `hi` already fits in `bits - sh` bits.
                        let sh32 = sh as u32;
                        let fits_below = |v: V, width: u32| -> bool {
                            let limit = mask(width);
                            if let Some((_, k)) = self.int_k(v) {
                                return k <= limit;
                            }
                            let V::Inst(idx) = v else { return false };
                            match self.insts[idx as usize].op {
                                Op::Cast(Cast::ZExt, inner) => {
                                    self.int_bits(self.type_of(inner)).is_some_and(|w| w <= width)
                                }
                                Op::Bin(Bin::And, lhs, rhs) => {
                                    self.int_k(lhs).is_some_and(|(_, k)| k <= limit)
                                        || self.int_k(rhs).is_some_and(|(_, k)| k <= limit)
                                }
                                _ => false,
                            }
                        };
                        if let V::Inst(oi) = a
                            && let Op::Bin(Bin::Or, x, y) = self.insts[oi as usize].op
                        {
                            let check_pair = |lo: V, hi: V| -> Option<V> {
                                if !fits_below(lo, sh32) {
                                    return None;
                                }
                                let V::Inst(si) = hi else { return None };
                                let Op::Bin(Bin::Shl, val, s) = self.insts[si as usize].op else {
                                    return None;
                                };
                                (self.int_k(s).is_some_and(|(_, k)| k == sh)
                                    && fits_below(val, bits - sh32))
                                .then_some(val)
                            };
                            if let Some(v) = check_pair(x, y).or_else(|| check_pair(y, x)) {
                                return Some(v);
                            }
                        }
                        None
                    }
                    _ => None,
                }
            }
            Op::Cmp(p, a, b) if p <= pred::TRUE => {
                // Two float constants compare one way (`v_mul_legacy` asks
                // whether its constant factor is zero).
                let (V::Const(x), V::Const(y)) = (a, b) else {
                    return None;
                };
                let (Const::Float(x), Const::Float(y)) =
                    (&self.consts[x as usize].1, &self.consts[y as usize].1)
                else {
                    return None;
                };
                // Only where the answer is the same whether or not the host flushes f32
                // denormals ([`float_cmp_folds`]): our DXIL names no denormal mode, so the GPU's
                // compare (and the rest of the program) runs in the driver's.
                float_cmp_folds(p, *x, *y).map(|holds| self.bool(holds))
            }
            Op::Cmp(p, a, b) => {
                if !(pred::EQ..=pred::SLE).contains(&p) {
                    return None;
                }
                let holds = |x: u64, y: u64, bits: u32| {
                    let (sx, sy) = (signed(bits, x), signed(bits, y));
                    match p {
                        pred::EQ => x == y,
                        pred::NE => x != y,
                        pred::IUGT => x > y,
                        pred::IUGE => x >= y,
                        pred::IULT => x < y,
                        pred::IULE => x <= y,
                        pred::SGT => sx > sy,
                        pred::SGE => sx >= sy,
                        pred::SLT => sx < sy,
                        _ => sx <= sy,
                    }
                };
                if let (Some((bits, x)), Some((_, y))) = (self.int_k(a), self.int_k(b)) {
                    return Some(self.bool(holds(x, y, bits)));
                }
                if a == b {
                    return Some(self.bool(holds(0, 0, 32)));
                }
                // A bit widened and tested again is the bit.
                if p == pred::NE
                    && self.int_k(b).is_some_and(|k| k.1 == 0)
                    && let V::Inst(z) = a
                    && let Op::Cast(Cast::ZExt, x) = self.insts[z as usize].op
                    && self.type_of(x) == ty
                {
                    return Some(x);
                }
                None
            }
            Op::Select(c, mut t, mut f) => {
                if let Some((_, c)) = self.int_k(c) {
                    return Some(if c != 0 { t } else { f });
                }
                // Under the same condition an inner select is one of its
                // operands (two guarded writes of one register in a row).
                let mut inner = false;
                while let V::Inst(x) = t
                    && let Op::Select(c2, t2, _) = self.insts[x as usize].op
                    && c2 == c
                {
                    (t, inner) = (t2, true);
                }
                while let V::Inst(x) = f
                    && let Op::Select(c2, _, f2) = self.insts[x as usize].op
                    && c2 == c
                {
                    (f, inner) = (f2, true);
                }
                if t == f {
                    return Some(t);
                }
                if self.int_bits(ty) == Some(1)
                    && self.int_k(t).is_some_and(|k| k.1 == 1)
                    && self.int_k(f).is_some_and(|k| k.1 == 0)
                {
                    return Some(c);
                }
                if inner {
                    self.insts[i as usize].op = Op::Select(c, t, f);
                    *changed = true;
                }
                None
            }
            Op::Cast(op, x) => {
                let from = self.type_of(x);
                let through = match x {
                    V::Inst(y) => match self.insts[y as usize].op {
                        Op::Cast(op2, z) => Some((op2, z)),
                        _ => None,
                    },
                    _ => None,
                };
                match op {
                    Cast::Bitcast => {
                        if from == ty {
                            return Some(x);
                        }
                        // There and back: the bits are the same.
                        if let Some((Cast::Bitcast, z)) = through
                            && self.type_of(z) == ty
                        {
                            return Some(z);
                        }
                        let is_i32_f32_pair = (self.int_bits(from) == Some(32)
                            && self.types[ty.0 as usize] == TypeDef::Float)
                            || (self.types[from.0 as usize] == TypeDef::Float
                                && self.int_bits(ty) == Some(32));
                        if is_i32_f32_pair
                            && let V::Inst(s) = x
                            && let Op::Select(c, a, b) = self.insts[s as usize].op
                            && self.can_free_bitcast(a, from, ty)
                            && self.can_free_bitcast(b, from, ty)
                        {
                            let a2 = self.free_bitcast(a, from, ty).expect("pre-checked a");
                            let b2 = self.free_bitcast(b, from, ty).expect("pre-checked b");
                            self.insts[i as usize].op = Op::Select(c, a2, b2);
                            *changed = true;
                            return None;
                        }
                        self.const_bitcast(x, from, ty)
                    }
                    Cast::ZExt | Cast::SExt | Cast::Trunc => {
                        let to = self.int_bits(ty)?;
                        if let Some((bits, k)) = self.int_k(x) {
                            let k = if op == Cast::SExt {
                                signed(bits, k) as u64
                            } else {
                                k
                            };
                            return Some(self.k(ty, to, k));
                        }
                        // Widened and narrowed again.
                        if op == Cast::Trunc
                            && let Some((Cast::ZExt | Cast::SExt, z)) = through
                            && self.type_of(z) == ty
                        {
                            return Some(z);
                        }
                        // Truncating a packed pair `lo | (hi << k)` (with `k >= to`) or a value
                        // masked with all low `to` bits set preserves only `lo`.
                        if op == Cast::Trunc
                            && let V::Inst(y) = x
                        {
                            let to_mask = mask(to);
                            let inner = match self.insts[y as usize].op {
                                Op::Bin(Bin::And, v, m)
                                    if self.int_k(m).is_some_and(|(_, k)| k & to_mask == to_mask) =>
                                {
                                    Some(v)
                                }
                                Op::Bin(Bin::And, m, v)
                                    if self.int_k(m).is_some_and(|(_, k)| k & to_mask == to_mask) =>
                                {
                                    Some(v)
                                }
                                Op::Bin(Bin::Or, a, b) => {
                                    let high_only = |v: V| -> bool {
                                        let V::Inst(si) = v else { return false };
                                        let Op::Bin(Bin::Shl, _, s) = self.insts[si as usize].op else {
                                            return false;
                                        };
                                        self.int_k(s).is_some_and(|(_, k)| k >= u64::from(to))
                                    };
                                    if high_only(b) {
                                        Some(a)
                                    } else if high_only(a) {
                                        Some(b)
                                    } else {
                                        None
                                    }
                                }
                                _ => None,
                            };
                            if let Some(inner) = inner {
                                if let V::Inst(z) = inner
                                    && let Op::Cast(Cast::ZExt | Cast::SExt, src) = self.insts[z as usize].op
                                    && self.type_of(src) == ty
                                {
                                    return Some(src);
                                }
                                self.insts[i as usize].op = Op::Cast(Cast::Trunc, inner);
                                *changed = true;
                                return None;
                            }
                        }
                        None
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// What kind of instruction `i` is for merging.
    fn class(&self, effects: &[Effect], i: u32) -> Effect {
        match &self.insts[i as usize].op {
            Op::Bin(..)
            | Op::Cast(..)
            | Op::Cmp(..)
            | Op::Select(..)
            | Op::Extract(..)
            | Op::Gep(..) => Effect::Pure,
            Op::Load(p) => {
                // A constant table reads the same whatever is stored.
                let base = match *p {
                    V::Inst(g) => match &self.insts[g as usize].op {
                        Op::Gep(_, base, _) => *base,
                        _ => *p,
                    },
                    _ => *p,
                };
                match base {
                    V::Global(g) if self.globals[g as usize].init.is_some() => Effect::Pure,
                    _ => Effect::Reads,
                }
            }
            Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => Effect::Writes,
            Op::Phi(_) => Effect::Lanes,
            Op::Call(f, _) => effects[*f as usize],
        }
    }

    /// Whether the program holds a store to a buffer or an atomic (texture
    /// stores change no buffer).
    fn stores_to_buffers(&self) -> bool {
        let is_store: Vec<bool> = self
            .funcs
            .iter()
            .map(|f| {
                let name = f.name.strip_prefix("dx.op.").unwrap_or(&f.name);
                name.starts_with("bufferStore")
                    || name.starts_with("rawBufferStore")
                    || name.starts_with("atomic")
            })
            .collect();
        if !is_store.iter().any(|&s| s) {
            return false;
        }
        self.blocks.iter().flat_map(|blk| &blk.body).any(|&i| {
            matches!(self.insts[i as usize].op, Op::Call(f, _) if is_store[f as usize])
        })
    }

    fn fixed_funcs(&self) -> FixedFuncs {
        let mut buf_load = Vec::with_capacity(self.funcs.len());
        let mut annotate = None;
        let mut binding = None;
        for (idx, f) in self.funcs.iter().enumerate() {
            let name = f.name.as_str();
            let short = name.strip_prefix("dx.op.").unwrap_or(name);
            buf_load.push(short.starts_with("rawBufferLoad") || short.starts_with("bufferLoad"));
            if name == "dx.op.annotateHandle" {
                annotate = Some(idx as u32);
            } else if name == "dx.op.createHandleFromBinding" {
                binding = Some(idx as u32);
            }
        }
        FixedFuncs { buf_load, annotate, binding }
    }

    /// [`FIXED`]: whether `i` reads a buffer the program cannot change:
    /// any buffer read where the program stores to none (`every`), else a
    /// read of one of the host's own tables, which no view of the title's
    /// lies in.
    fn fixed_read(&self, i: u32, every: bool, ff: &FixedFuncs) -> bool {
        let call = |v: V, expected_fn: Option<u32>| -> Option<&[V]> {
            let target = expected_fn?;
            let V::Inst(a) = v else { return None };
            let Op::Call(f, args) = &self.insts[a as usize].op else {
                return None;
            };
            (*f == target).then_some(&args[..])
        };
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return false;
        };
        if !ff.buf_load[*f as usize] {
            return false;
        }
        if every {
            return true;
        }
        // The handle's binding: (first, last, space, class), class 0 an SRV.
        let binding = || -> Option<bool> {
            let annotated = call(*args.get(1)?, ff.annotate)?;
            let made = call(*annotated.get(1)?, ff.binding)?;
            let V::Const(bind) = *made.get(1)? else {
                return None;
            };
            let Const::Aggregate(fields) = &self.consts[bind as usize].1 else {
                return None;
            };
            let field = |n: usize| match self.consts[*fields.get(n)? as usize].1 {
                Const::Int(x) => Some(x as u64 & 0xffff_ffff),
                _ => None,
            };
            let tables = [SLOT_TABLES, SLOT_SHIFTS, SLOT_STRIDES].map(u64::from);
            Some(tables.contains(&field(0)?) && field(2)? == u64::from(ROOT_CBV_SPACE) && field(3)? == 0)
        };
        binding().unwrap_or(false)
    }

    /// Per instruction: how the handles `createHandleFromHeap` makes with it as their index
    /// take it, [`UNIFORM_INDEX`] and [`NON_UNIFORM_INDEX`] (0: none does).
    ///
    /// A buffer's size query gets a handle of its own with a non-uniform index (the lowering's
    /// `size_view_handle`: AMD's `amdxc64` crashes, null read at 0x8, when a `getDimensions`
    /// shares a uniform heap handle with the buffer's loads). Its index is computed apart from
    /// the loads' handle's, the same way: one value for both, after a merge of the two, crashes
    /// the same compiler again (22 compute programs of the title on an RX 9070 XT, 25.x
    /// drivers). [`Self::merge`] keeps two such indices apart.
    fn heap_index_kinds(&self) -> Vec<u8> {
        let mut kinds = vec![0u8; self.insts.len()];
        for inst in &self.insts {
            let Op::Call(f, args) = &inst.op else { continue };
            if !self.funcs[*f as usize].name.starts_with("dx.op.createHandleFromHeap") {
                continue;
            }
            // (opcode, index, samplerHeap, nonUniformIndex)
            let (Some(&V::Inst(index)), Some(&flag)) = (args.get(1), args.get(3)) else {
                continue;
            };
            kinds[index as usize] |= match self.int_k(flag) {
                Some((_, 0)) => UNIFORM_INDEX,
                _ => NON_UNIFORM_INDEX,
            };
        }
        kinds
    }

    /// [`FOLD`], [`REUSE`], [`FACTS`], [`LOADS`] and [`FIXED`]: one walk over the
    /// dominator tree. Returns whether anything changed.
    /// With `dom` ([`LOADS_DOM`]), a raw SRV read also gives the result of the same read in a
    /// block above it while no path between them writes ([`Self::memory_regions`]).
    fn merge(&mut self, passes: u32, dom: bool) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        let mut index_kinds = self.heap_index_kinds();
        // Two values that index handles of different kinds stay two (see
        // `heap_index_kinds`); a merge makes the kept one index both kinds.
        let kinds_apart = |kinds: &[u8], i: u32, first: V| {
            let V::Inst(f) = first else { return false };
            let (a, b) = (kinds[i as usize], kinds[f as usize]);
            a != 0 && b != 0 && a != b
        };
        // A value kept apart from the first of its key (by kind, above) is the
        // first of its own kind for that key: later equal values of that kind
        // merge into it rather than each staying apart. One map for `known`
        // (undone as the walk leaves a block, like `known`), one for the
        // block's reads and one for its joins (both cleared with theirs).
        let mut alt_known: FxHashMap<(u32, u8), u32> = FxHashMap::default();
        let mut alt_known_undo: Vec<(u32, u8)> = Vec::new();
        let mut alt_read: FxHashMap<(u32, u8), u32> = FxHashMap::default();
        let mut alt_joins: FxHashMap<(u32, u8), u32> = FxHashMap::default();
        let effects = self.effects();
        let tree = self.dominator_tree();
        let fixed = (passes & FIXED != 0).then(|| (!self.stores_to_buffers(), self.fixed_funcs()));
        let regions = dom.then(|| self.memory_regions(&tree, &effects));
        let mut dom_loads: FxHashMap<(usize, u32, Vec<V>), V> = FxHashMap::default();
        let mut dom_undo: Vec<(usize, u32, Vec<V>)> = Vec::new();
        let mut repl: Vec<Option<V>> = vec![None; self.insts.len()];
        let mut changed = false;
        // Joins of one value: until none is left (one gone can leave
        // another with one value).
        if passes & FOLD != 0 {
            let mut again = true;
            while again {
                again = false;
                for &b in &tree.order {
                    for &p in &self.blocks[b].phis {
                        if repl[p as usize].is_some() {
                            continue;
                        }
                        let Op::Phi(incoming) = &self.insts[p as usize].op else {
                            continue;
                        };
                        let mut one = None;
                        let mut same = true;
                        for &(v, _) in incoming {
                            let v = resolve(&repl, v);
                            if v == V::Inst(p) {
                                continue;
                            }
                            match one {
                                None => one = Some(v),
                                Some(o) if o == v => {}
                                Some(_) => same = false,
                            }
                        }
                        if let (true, Some(v)) = (same, one) {
                            // FOLD must preserve the same uniform/non-uniform distinction as REUSE
                            // (upstream #6121, 5a58cdce4c).
                            if kinds_apart(&index_kinds, p, v) {
                                continue;
                            }
                            if let V::Inst(i) = v {
                                // The phi may be the only source of this kind.
                                index_kinds[i as usize] |= index_kinds[p as usize];
                            }
                            repl[p as usize] = Some(v);
                            again = true;
                            changed = true;
                        }
                    }
                }
            }
        }
        // The values every path to the block being walked has computed
        // (those of the blocks above it in the tree, and its own so far).
        let mut known = InstSet::default();
        let mut known_undo: Vec<(u64, u32)> = Vec::new();
        // The reads of the block being walked since its last store.
        let mut read = InstSet::default();
        let mut facts = Facts::new(self.insts.len());
        let mut joins: FxHashMap<Vec<(usize, V)>, V> = FxHashMap::default();
        let (yes, no) = (self.bool(true), self.bool(false));
        enum Step {
            Enter(usize),
            Leave(usize, usize, usize, usize, usize),
        }
        let mut steps = vec![Step::Enter(0)];
        while let Some(step) = steps.pop() {
            let b = match step {
                Step::Enter(b) => b,
                Step::Leave(known_mark, bits_mark, cmp_mark, alt_mark, dom_mark) => {
                    for key in dom_undo.drain(dom_mark..) {
                        dom_loads.remove(&key);
                    }
                    for (hash, idx) in known_undo.drain(known_mark..) {
                        known.remove(hash, idx);
                    }
                    for key in alt_known_undo.drain(alt_mark..) {
                        alt_known.remove(&key);
                    }
                    for idx in facts.bits_undo.drain(bits_mark..) {
                        facts.bits[idx as usize] = 0;
                    }
                    for k in facts.compares_undo.drain(cmp_mark..) {
                        facts.compares.remove(&k);
                    }
                    continue;
                }
            };
            let known_mark = known_undo.len();
            let bits_mark = facts.bits_undo.len();
            let cmp_mark = facts.compares_undo.len();
            let alt_mark = alt_known_undo.len();
            let dom_mark = dom_undo.len();
            let mut region = regions.as_ref().map_or(0, |r| r[b]);
            // Reached from one block alone, by one side of its branch: the
            // condition is that side's, here and in every block below.
            if passes & FACTS != 0
                && let [p] = tree.preds[b][..]
                && let Some(Term::CondBr(c, t, f)) = self.blocks[p].term
                && t != f
            {
                self.learn(resolve(&repl, c), b == t, &mut facts, 8);
            }
            let has_bits = !facts.bits_undo.is_empty();
            let known_bit = |facts_bits: &[u8], v: V| match v {
                V::Inst(idx) => match facts_bits[idx as usize] {
                    2 => yes,
                    1 => no,
                    _ => v,
                },
                _ => v,
            };
            read.clear();
            alt_read.clear();
            // Two joins of the same values from the same blocks are one.
            if passes & REUSE != 0 && self.blocks[b].phis.len() > 1 {
                joins.clear();
                alt_joins.clear();
                for &p in &self.blocks[b].phis {
                    if repl[p as usize].is_some() {
                        continue;
                    }
                    let ty = self.insts[p as usize].ty;
                    let Op::Phi(incoming) = &self.insts[p as usize].op else {
                        continue;
                    };
                    let mut key: Vec<(usize, V)> = Vec::with_capacity(incoming.len() + 1);
                    for &(v, from) in incoming {
                        key.push((from, resolve(&repl, v)));
                    }
                    key.sort_unstable();
                    // The type too: an undefined value of one type is not
                    // that of another.
                    key.push((ty.0 as usize, V::Global(u32::MAX)));
                    match joins.get(&key) {
                        Some(&first) if !kinds_apart(&index_kinds, p, first) => {
                            if let V::Inst(f) = first {
                                index_kinds[f as usize] |= index_kinds[p as usize];
                            }
                            repl[p as usize] = Some(first);
                            changed = true;
                        }
                        Some(&first) => {
                            // Apart by kind: the first of this kind, if any.
                            let V::Inst(f) = first else { unreachable!() };
                            let slot = (f, index_kinds[p as usize]);
                            match alt_joins.get(&slot) {
                                Some(&r) => {
                                    repl[p as usize] = Some(V::Inst(r));
                                    changed = true;
                                }
                                None => {
                                    alt_joins.insert(slot, p);
                                }
                            }
                        }
                        None => {
                            joins.insert(key, V::Inst(p));
                        }
                    }
                }
            }
            let body = std::mem::take(&mut self.blocks[b].body);
            let mut kept = Vec::with_capacity(body.len());
            for i in body {
                map_operands(&mut self.insts[i as usize].op, |v| {
                    let v = resolve(&repl, v);
                    if !has_bits {
                        return v;
                    }
                    let bit = known_bit(&facts.bits, v);
                    changed |= bit != v;
                    bit
                });
                if !facts.compares.is_empty()
                    && let Op::Cmp(p, x, y) = self.insts[i as usize].op
                    && let Some(&holds) = facts.compares.get(&(p, x, y))
                {
                    repl[i as usize] = Some(if holds { yes } else { no });
                    changed = true;
                    continue;
                }
                if passes & FOLD != 0
                    && let Some(v) = self.simplify(i, &mut changed)
                {
                    repl[i as usize] = Some(v);
                    changed = true;
                    continue;
                }
                let class = self.class(&effects, i);
                let unchanging = match class {
                    Effect::Pure => passes & REUSE != 0,
                    Effect::Reads => fixed
                        .as_ref()
                        .is_some_and(|(every, ff)| self.fixed_read(i, *every, ff)),
                    _ => false,
                };
                if unchanging {
                    match known.get_or_insert(&self.insts, &self.types, i) {
                        Lookup::Hit(first) if !kinds_apart(&index_kinds, i, first) => {
                            if let V::Inst(f) = first {
                                index_kinds[f as usize] |= index_kinds[i as usize];
                            }
                            repl[i as usize] = Some(first);
                            changed = true;
                            continue;
                        }
                        Lookup::Hit(first) => {
                            // Apart by kind: the first of this kind, if any.
                            let V::Inst(f) = first else { unreachable!() };
                            let slot = (f, index_kinds[i as usize]);
                            if let Some(&r) = alt_known.get(&slot) {
                                repl[i as usize] = Some(V::Inst(r));
                                changed = true;
                                continue;
                            }
                            alt_known.insert(slot, i);
                            alt_known_undo.push(slot);
                        }
                        Lookup::Inserted(hash) => known_undo.push((hash, i)),
                        Lookup::Unkeyable => {}
                    }
                } else if regions.is_some()
                    && class == Effect::Reads
                    && self.raw_srv_load(i)
                    && let Op::Call(f, args) = &self.insts[i as usize].op
                {
                    let key = (region, *f, args.clone());
                    match dom_loads.get(&key) {
                        Some(&first) if !kinds_apart(&index_kinds, i, first) => {
                            if let V::Inst(f) = first {
                                index_kinds[f as usize] |= index_kinds[i as usize];
                            }
                            repl[i as usize] = Some(first);
                            changed = true;
                            continue;
                        }
                        Some(_) => {}
                        None => {
                            dom_loads.insert(key.clone(), V::Inst(i));
                            dom_undo.push(key);
                        }
                    }
                }
                // Reads of memory, and wave operations (the same lanes run
                // the whole block): the block's own earlier one.
                if passes & LOADS != 0
                    && matches!(class, Effect::Reads | Effect::Lanes)
                    && let Lookup::Hit(first) = read.get_or_insert(&self.insts, &self.types, i)
                {
                    if !kinds_apart(&index_kinds, i, first) {
                        if let V::Inst(f) = first {
                            index_kinds[f as usize] |= index_kinds[i as usize];
                        }
                        repl[i as usize] = Some(first);
                        changed = true;
                        continue;
                    }
                    // Apart by kind: the first of this kind, if any.
                    let V::Inst(f) = first else { unreachable!() };
                    let slot = (f, index_kinds[i as usize]);
                    if let Some(&r) = alt_read.get(&slot) {
                        repl[i as usize] = Some(V::Inst(r));
                        changed = true;
                        continue;
                    }
                    alt_read.insert(slot, i);
                }
                if class == Effect::Writes {
                    read.clear();
                    alt_read.clear();
                    region = self.blocks.len() + i as usize;
                }
                kept.push(i);
            }
            self.blocks[b].body = kept;
            if let Some(Term::CondBr(c, t, f)) = self.blocks[b].term {
                let c = resolve(&repl, c);
                let c = if has_bits { known_bit(&facts.bits, c) } else { c };
                self.blocks[b].term = Some(Term::CondBr(c, t, f));
            }
            steps.push(Step::Leave(known_mark, bits_mark, cmp_mark, alt_mark, dom_mark));
            for &c in tree.children[b].iter().rev() {
                steps.push(Step::Enter(c));
            }
        }
        if !changed {
            return false;
        }
        // Everything that read a replaced value reads its replacement
        // (joins read values from blocks walked after them).
        for blk in &mut self.blocks {
            blk.phis.retain(|&p| repl[p as usize].is_none());
            if let Some(Term::CondBr(c, t, f)) = blk.term {
                blk.term = Some(Term::CondBr(resolve(&repl, c), t, f));
            }
        }
        let (blocks, insts) = (&self.blocks, &mut self.insts);
        for blk in blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                map_operands(&mut insts[i as usize].op, |v| resolve(&repl, v));
            }
        }
        true
    }

    /// [`FOLD`]: a branch on a constant goes one way. The side not taken
    /// loses the branching block's values at its joins, and so do the joins
    /// of blocks that nothing reaches any more. Returns whether a branch
    /// changed.
    fn prune(&mut self) -> bool {
        let mut changed = false;
        for b in 0..self.blocks.len() {
            let Some(Term::CondBr(c, t, f)) = self.blocks[b].term else {
                continue;
            };
            // Both sides one block: two edges into it, left as they are.
            if t == f {
                continue;
            }
            let Some((_, k)) = self.int_k(c) else {
                continue;
            };
            let (taken, not) = if k != 0 { (t, f) } else { (f, t) };
            self.blocks[b].term = Some(Term::Br(taken));
            changed = true;
            for n in 0..self.blocks[not].phis.len() {
                let p = self.blocks[not].phis[n];
                if let Op::Phi(incoming) = &mut self.insts[p as usize].op {
                    incoming.retain(|&(_, from)| from != b);
                }
            }
        }
        if !changed {
            return false;
        }
        let reached = self.reached();
        let (blocks, insts) = (&self.blocks, &mut self.insts);
        for (_, blk) in blocks.iter().enumerate().filter(|(b, _)| reached[*b]) {
            for &p in &blk.phis {
                if let Op::Phi(incoming) = &mut insts[p as usize].op {
                    incoming.retain(|&(_, from)| reached[from]);
                }
            }
        }
        true
    }

    /// Whether instruction `i` must stay whatever reads it.
    fn has_effect(&self, effects: &[Effect], i: u32) -> bool {
        match &self.insts[i as usize].op {
            Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => true,
            Op::Call(f, _) => effects[*f as usize] == Effect::Writes,
            _ => false,
        }
    }

    /// [`DEAD`]: keeps the instructions with an effect, the branch
    /// conditions, and what they read, transitively; the rest leave their
    /// blocks. Blocks no branch reaches are emptied (they are not written).
    fn drop_dead(&mut self) {
        let effects = self.effects();
        self.drop_dead_insts(&effects);
        self.drop_unused_functions();
        self.drop_unused_tables();
    }

    /// Whether instruction `i` reads a ray query's state (`dx.op.rayQuery_State*`): a read
    /// without an effect, whatever attribute its declaration carries (larp-more-better's
    /// lowering declares them `nounwind`, which [`effect`] takes for a write), so one whose
    /// value nothing reads goes. From larp-more-better v0.7.0 (`reads_query_state`,
    /// GPL-3.0-or-later).
    fn reads_query_state(&self, i: u32) -> bool {
        matches!(&self.insts[i as usize].op, Op::Call(f, _)
            if self.funcs[*f as usize].name.starts_with("dx.op.rayQuery_State"))
    }

    /// [`Self::drop_dead`] but the functions and tables: returns which
    /// blocks the entry reaches.
    fn drop_dead_insts(&mut self, effects: &[Effect]) -> Vec<bool> {
        let reached = self.reached();
        let mut live = vec![false; self.insts.len()];
        let mut work: Vec<u32> = Vec::new();
        let mark = |live: &mut [bool], work: &mut Vec<u32>, v: V| {
            if let V::Inst(i) = v
                && !live[i as usize]
            {
                live[i as usize] = true;
                work.push(i);
            }
        };
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &i in &blk.body {
                if self.has_effect(effects, i) && !self.reads_query_state(i) {
                    mark(&mut live, &mut work, V::Inst(i));
                }
            }
            if let Some(Term::CondBr(c, ..)) = blk.term {
                mark(&mut live, &mut work, c);
            }
        }
        while let Some(i) = work.pop() {
            for_each_operand(&self.insts[i as usize].op, |v| {
                mark(&mut live, &mut work, v)
            });
        }
        for (b, blk) in self.blocks.iter_mut().enumerate() {
            if reached[b] {
                blk.body.retain(|&i| live[i as usize]);
                blk.phis.retain(|&i| live[i as usize]);
            } else {
                blk.body.clear();
                blk.phis.clear();
            }
        }
        reached
    }

    /// Simplifies the CFG in place by folding identical-target conditional
    /// branches (`CondBr(_, t, t)` -> `Br(t)`), threading empty phi-free
    /// trampolines into phi-free targets, and coalescing single-predecessor
    /// unconditional chains (`a: Br(b)` into `a`) (larpcity #3758). `mode`
    /// says which steps run ([`CFG_BRANCHES`]: steps 1 and 2,
    /// [`CFG_TRAMPOLINES`]: step 3; `LARP_SHADER_CFG_SIMPLIFY`).
    fn simplify_cfg(&mut self, reached: Option<Vec<bool>>, mode: u8) -> bool {
        let n = self.blocks.len();
        if n <= 1 {
            return false;
        }
        let mut reached = reached.unwrap_or_else(|| self.reached());
        let mut pred_count = vec![0usize; n];
        for b in 0..n {
            if !reached[b] {
                continue;
            }
            for &s in successors(self.blocks[b].term).iter() {
                pred_count[s] += 1;
            }
        }
        let resolve_opt = |repl: &[Option<V>], v: V| -> V {
            if repl.is_empty() { v } else { resolve(repl, v) }
        };
        let mut repl: Vec<Option<V>> = Vec::new();
        let mut phi_marks = vec![0u32; self.insts.len()];
        let mut phi_gen = 0u32;
        let mut any_changed = false;
        let mut any_phi_replaced = false;

        loop {
            let mut round = false;

            // 1. Fold `CondBr(_, t, t)` -> `Br(t)` when every phi in `t`
            // agrees on a single incoming value for `b`.
            for b in 0..n {
                if mode & CFG_BRANCHES == 0 {
                    break;
                }
                if !reached[b] {
                    continue;
                }
                let Some(Term::CondBr(_, t, f)) = self.blocks[b].term else {
                    continue;
                };
                if t != f {
                    continue;
                }
                let mut can_fold = true;
                for &p in &self.blocks[t].phis {
                    let Op::Phi(incoming) = &self.insts[p as usize].op else {
                        can_fold = false;
                        break;
                    };
                    let mut vals = incoming
                        .iter()
                        .filter(|&&(_, from)| from == b)
                        .map(|&(v, _)| resolve_opt(&repl, v));
                    if let Some(first) = vals.next()
                        && !vals.all(|v| v == first)
                    {
                        can_fold = false;
                        break;
                    }
                }
                if !can_fold {
                    continue;
                }
                for &p in &self.blocks[t].phis {
                    if let Op::Phi(incoming) = &mut self.insts[p as usize].op {
                        let mut kept_one = false;
                        incoming.retain(|&(_, from)| {
                            if from == b {
                                if kept_one {
                                    return false;
                                }
                                kept_one = true;
                            }
                            true
                        });
                    }
                }
                self.blocks[b].term = Some(Term::Br(t));
                pred_count[t] -= 1;
                round = true;
                any_changed = true;
            }

            // 2. Coalesce single-predecessor unconditional fallthrough `a -> b`.
            for a in 0..n {
                if mode & CFG_BRANCHES == 0 {
                    break;
                }
                if !reached[a] {
                    continue;
                }
                while let Some(Term::Br(b)) = self.blocks[a].term {
                    if b == 0 || b == a || pred_count[b] != 1 {
                        break;
                    }
                    let mut phi_vals: Vec<(u32, V)> = Vec::new();
                    let mut ok = true;
                    if !self.blocks[b].phis.is_empty() {
                        phi_gen += 1;
                        for &pid in &self.blocks[b].phis {
                            phi_marks[pid as usize] = phi_gen;
                        }
                    }
                    for &p in &self.blocks[b].phis {
                        let Op::Phi(incoming) = &self.insts[p as usize].op else {
                            ok = false;
                            break;
                        };
                        let mut from_a = incoming
                            .iter()
                            .filter(|&&(_, from)| from == a)
                            .map(|&(v, _)| resolve_opt(&repl, v));
                        let Some(first) = from_a.next() else {
                            ok = false;
                            break;
                        };
                        if !from_a.all(|v| v == first) {
                            ok = false;
                            break;
                        }
                        if let V::Inst(id) = first {
                            if phi_marks[id as usize] == phi_gen {
                                ok = false;
                                break;
                            }
                            #[cfg(debug_assertions)]
                            debug_assert!(
                                !self.blocks[b].body.contains(&id),
                                "coalesced block {b} phi references instruction {id} in its own body"
                            );
                        }
                        phi_vals.push((p, first));
                    }
                    if !ok {
                        break;
                    }
                    if !phi_vals.is_empty() && repl.is_empty() {
                        repl.resize(self.insts.len(), None);
                    }
                    for (p, v) in phi_vals {
                        repl[p as usize] = Some(v);
                        any_phi_replaced = true;
                    }
                    let b_body = std::mem::take(&mut self.blocks[b].body);
                    let b_term = self.blocks[b].term.take();
                    self.blocks[b].phis.clear();
                    self.blocks[a].body.extend(b_body);
                    self.blocks[a].term = b_term;
                    reached[b] = false;
                    pred_count[b] = 0;

                    let succs = successors(b_term);
                    for (idx, &s) in succs.iter().enumerate() {
                        if succs[..idx].contains(&s) {
                            continue;
                        }
                        for &q in &self.blocks[s].phis {
                            if let Op::Phi(incoming) = &mut self.insts[q as usize].op {
                                for (_, from) in incoming.iter_mut() {
                                    if *from == b {
                                        *from = a;
                                    }
                                }
                            }
                        }
                    }
                    round = true;
                    any_changed = true;
                }
            }

            // 3. Thread jumps through empty phi-free trampolines (`e: Br(t)` with
            //    phi-free `t != 0`): `CondBr` threading preserves critical-edge
            //    splitters (dedicated exits and preheaders), while `Br` threading
            //    may point multiple predecessors at a phi-free target (repaired by
            //    `single_latches()` before `write()`):
            //    - Fold dead diamonds (`CondBr(_, a, b)` where both arms reach the
            //      same phi-free target `t`) -> `Br(t)`.
            //    - Thread `Br(dst)` -> `Br(t)`.
            //    - Thread a `CondBr` arm only when it holds the unique entry chain
            //      to a single-predecessor `t`.
            if mode & CFG_TRAMPOLINES == 0 {
                if !round {
                    break;
                }
                continue;
            }
            let mut thread_next = vec![None; n];
            for e in 1..n {
                if reached[e]
                    && self.blocks[e].phis.is_empty()
                    && self.blocks[e].body.is_empty()
                    && let Some(Term::Br(t)) = self.blocks[e].term
                    && t != 0
                    && t != e
                    && self.blocks[t].phis.is_empty()
                {
                    thread_next[e] = Some(t);
                }
            }
            let mut state = vec![0u8; n];
            state[0] = 2;
            let mut dest: Vec<usize> = (0..n).collect();
            let mut stack: Vec<usize> = Vec::new();
            for start in 1..n {
                if state[start] != 0 || thread_next[start].is_none() {
                    state[start] = 2;
                    continue;
                }
                stack.clear();
                let mut cur = start;
                let final_dest = loop {
                    if state[cur] == 2 {
                        break dest[cur];
                    }
                    if state[cur] == 1 {
                        let cyc_start =
                            stack.iter().position(|&b| b == cur).expect("cycle node on stack");
                        let rep = stack[cyc_start..]
                            .iter()
                            .copied()
                            .min_by_key(|&b| (pred_count[b] <= 1, b))
                            .expect("non-empty cycle");
                        if let Some(old_next) = thread_next[rep].take() {
                            self.blocks[rep].term = Some(Term::Br(rep));
                            pred_count[old_next] -= 1;
                            pred_count[rep] += 1;
                            round = true;
                            any_changed = true;
                        }
                        break rep;
                    }
                    if let Some(nxt) = thread_next[cur] {
                        state[cur] = 1;
                        stack.push(cur);
                        cur = nxt;
                    } else {
                        state[cur] = 2;
                        dest[cur] = cur;
                        break cur;
                    }
                };
                for b in stack.drain(..) {
                    state[b] = 2;
                    dest[b] = final_dest;
                }
            }

            let can_single_thread = |arm: usize, target: usize, pred_count: &[usize]| -> bool {
                if arm == target || !reached[target] || pred_count[target] != 1 {
                    return false;
                }
                let mut cur = arm;
                let mut steps = 0usize;
                while cur != target {
                    if pred_count[cur] != 1 || steps >= n {
                        return false;
                    }
                    let Some(nxt) = thread_next[cur] else {
                        return false;
                    };
                    cur = nxt;
                    steps += 1;
                }
                true
            };

            // Phase 3A: rewrite non-trampoline predecessors first so trampolines keep
            // stable terminators until Phase 3B reaps dead ones.
            for p in 0..n {
                if !reached[p] || thread_next[p].is_some() {
                    continue;
                }
                match self.blocks[p].term {
                    Some(Term::Br(dst)) => {
                        let ta = dest[dst];
                        if ta != dst {
                            self.blocks[p].term = Some(Term::Br(ta));
                            pred_count[dst] -= 1;
                            pred_count[ta] += 1;
                            round = true;
                            any_changed = true;
                        }
                    }
                    Some(Term::CondBr(c, a, b)) => {
                        let (ta, tb) = (dest[a], dest[b]);
                        if ta == tb && self.blocks[ta].phis.is_empty() {
                            self.blocks[p].term = Some(Term::Br(ta));
                            pred_count[a] -= 1;
                            pred_count[b] -= 1;
                            pred_count[ta] += 1;
                            round = true;
                            any_changed = true;
                        } else if ta != tb {
                            let mut na = a;
                            let mut nb = b;
                            let mut term_changed = false;
                            if a != ta && can_single_thread(a, ta, &pred_count) {
                                na = ta;
                                pred_count[a] -= 1;
                                pred_count[ta] += 1;
                                term_changed = true;
                            }
                            if b != tb && can_single_thread(b, tb, &pred_count) {
                                nb = tb;
                                pred_count[b] -= 1;
                                pred_count[tb] += 1;
                                term_changed = true;
                            }
                            if term_changed {
                                self.blocks[p].term = Some(Term::CondBr(c, na, nb));
                                round = true;
                                any_changed = true;
                            }
                        }
                    }
                    _ => {}
                }
            }

            let reap_dead_trampolines = |blocks: &mut [super::Block],
                                         reached: &mut [bool],
                                         pred_count: &mut [usize],
                                         thread_next: &[Option<usize>],
                                         round: &mut bool,
                                         any_changed: &mut bool| {
                let mut dead_q = Vec::new();
                for e in 1..n {
                    if reached[e] && pred_count[e] == 0 && thread_next[e].is_some() {
                        dead_q.push(e);
                    }
                }
                let mut qi = 0;
                while qi < dead_q.len() {
                    let e = dead_q[qi];
                    qi += 1;
                    if !reached[e] {
                        continue;
                    }
                    if let Some(Term::Br(nxt)) = blocks[e].term {
                        reached[e] = false;
                        blocks[e].term = None;
                        pred_count[nxt] -= 1;
                        if reached[nxt] && pred_count[nxt] == 0 && thread_next[nxt].is_some() {
                            dead_q.push(nxt);
                        }
                        *round = true;
                        *any_changed = true;
                    }
                }
            };

            // Phase 3B: reap dead trampolines using live terminators.
            reap_dead_trampolines(
                &mut self.blocks,
                &mut reached,
                &mut pred_count,
                &thread_next,
                &mut round,
                &mut any_changed,
            );

            // Phase 3C: shorten any surviving trampoline chains (critical-edge splitters).
            for e in 1..n {
                if !reached[e] || thread_next[e].is_none() {
                    continue;
                }
                if let Some(Term::Br(dst)) = self.blocks[e].term {
                    let ta = dest[dst];
                    if ta != dst {
                        self.blocks[e].term = Some(Term::Br(ta));
                        pred_count[dst] -= 1;
                        pred_count[ta] += 1;
                        round = true;
                        any_changed = true;
                    }
                }
            }

            // Phase 3D: reap interior trampolines orphaned by Phase 3C.
            reap_dead_trampolines(
                &mut self.blocks,
                &mut reached,
                &mut pred_count,
                &thread_next,
                &mut round,
                &mut any_changed,
            );

            if !round {
                break;
            }
        }

        if any_phi_replaced {
            for b in 0..n {
                if !reached[b] {
                    continue;
                }
                if let Some(Term::CondBr(c, t, f)) = self.blocks[b].term {
                    self.blocks[b].term = Some(Term::CondBr(resolve(&repl, c), t, f));
                }
            }
            let (blocks, insts) = (&self.blocks, &mut self.insts);
            for (b, blk) in blocks.iter().enumerate() {
                if !reached[b] {
                    continue;
                }
                for &i in blk.phis.iter().chain(&blk.body) {
                    map_operands(&mut insts[i as usize].op, |v| resolve(&repl, v));
                }
            }
        }

        any_changed
    }

    /// Retypes `i32` PHI nodes whose only incoming edges and non-PHI uses are
    /// `bitcast f32 <-> i32` (or constant float bit patterns / peer candidates)
    /// directly to `f32`, eliminating loop-edge bitcasts.
    fn retype_float_phis(&mut self) -> bool {
        let Some(i32t) = self
            .types
            .iter()
            .position(|t| *t == TypeDef::Int(32))
            .map(|i| Ty(i as u32))
        else {
            return false;
        };
        let Some(f32t) = self
            .types
            .iter()
            .position(|t| *t == TypeDef::Float)
            .map(|i| Ty(i as u32))
        else {
            return false;
        };

        let n_insts = self.insts.len();
        let mut is_cand = vec![false; n_insts];
        let mut init_cands: Vec<u32> = Vec::new();
        for blk in &self.blocks {
            for &p in &blk.phis {
                if self.insts[p as usize].ty == i32t
                    && matches!(&self.insts[p as usize].op, Op::Phi(inc) if !inc.is_empty())
                {
                    is_cand[p as usize] = true;
                    init_cands.push(p);
                }
            }
        }
        if init_cands.is_empty() {
            return false;
        }

        let mut non_phi_users: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
        let mut phi_consumers: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
        let mut phi_inputs: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
        for blk in &self.blocks {
            for &p in &blk.phis {
                if let Op::Phi(inc) = &self.insts[p as usize].op {
                    for &(v, _) in inc {
                        if let V::Inst(src) = v
                            && is_cand[src as usize]
                        {
                            phi_consumers.entry(src).or_default().push(p);
                            if is_cand[p as usize] {
                                phi_inputs.entry(p).or_default().push(src);
                            }
                        }
                    }
                }
            }
            for &id in &blk.body {
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(src) = v
                        && is_cand[src as usize]
                    {
                        non_phi_users.entry(src).or_default().push(id);
                    }
                });
            }
        }

        let is_bitcast_f32_to_i32 = |m: &Self, v: V| -> Option<V> {
            let V::Inst(src) = v else { return None };
            match m.insts[src as usize].op {
                Op::Cast(Cast::Bitcast, f_val) if m.type_of(f_val) == f32t => Some(f_val),
                _ => None,
            }
        };
        let is_bitcast_i32_to_f32 = |m: &Self, uid: u32, pid: u32| -> bool {
            matches!(
                m.insts[uid as usize].op,
                Op::Cast(Cast::Bitcast, V::Inst(src)) if src == pid && m.insts[uid as usize].ty == f32t
            )
        };

        for &p in &init_cands {
            let ok = non_phi_users
                .get(&p)
                .is_none_or(|us| us.iter().all(|&u| is_bitcast_i32_to_f32(self, u, p)));
            if !ok {
                is_cand[p as usize] = false;
            }
        }

        let prune = |m: &Self, is_cand: &mut [bool]| {
            let mut work = std::collections::VecDeque::new();
            let mut in_q = vec![false; n_insts];
            for &p in &init_cands {
                if is_cand[p as usize] {
                    work.push_back(p);
                    in_q[p as usize] = true;
                }
            }
            while let Some(p) = work.pop_front() {
                in_q[p as usize] = false;
                if !is_cand[p as usize] {
                    continue;
                }
                let consumers_ok = phi_consumers
                    .get(&p)
                    .is_none_or(|qs| qs.iter().all(|&q| is_cand[q as usize]));
                let inputs_ok = consumers_ok
                    && match &m.insts[p as usize].op {
                        Op::Phi(inc) => inc.iter().all(|&(v, _)| match v {
                            V::Inst(src) => is_cand[src as usize] || is_bitcast_f32_to_i32(m, v).is_some(),
                            V::Const(c) => match m.consts[c as usize].1 {
                                Const::Int(bits) => {
                                    let b32 = bits as u32;
                                    !((b32 & 0x7fc0_0000) == 0x7f80_0000 && (b32 & 0x003f_ffff) != 0)
                                }
                                Const::Undef => true,
                                _ => false,
                            },
                            _ => false,
                        }),
                        _ => false,
                    };
                if !inputs_ok {
                    is_cand[p as usize] = false;
                    for &q in phi_consumers.get(&p).into_iter().flatten() {
                        if is_cand[q as usize] && !in_q[q as usize] {
                            in_q[q as usize] = true;
                            work.push_back(q);
                        }
                    }
                    for &src in phi_inputs.get(&p).into_iter().flatten() {
                        if is_cand[src as usize] && !in_q[src as usize] {
                            in_q[src as usize] = true;
                            work.push_back(src);
                        }
                    }
                }
            }
        };
        prune(self, &mut is_cand);

        let mut reaches_bitcast = vec![false; n_insts];
        let mut rq = std::collections::VecDeque::new();
        for &p in &init_cands {
            if is_cand[p as usize] && !non_phi_users.get(&p).is_none_or(Vec::is_empty) {
                reaches_bitcast[p as usize] = true;
                rq.push_back(p);
            }
        }
        while let Some(q) = rq.pop_front() {
            for &src in phi_inputs.get(&q).into_iter().flatten() {
                if is_cand[src as usize] && !reaches_bitcast[src as usize] {
                    reaches_bitcast[src as usize] = true;
                    rq.push_back(src);
                }
            }
        }
        for &p in &init_cands {
            is_cand[p as usize] &= reaches_bitcast[p as usize];
        }
        prune(self, &mut is_cand);

        let mut cand_list: Vec<u32> = init_cands
            .iter()
            .copied()
            .filter(|&p| is_cand[p as usize])
            .collect();
        if cand_list.is_empty() {
            return false;
        }
        cand_list.sort_unstable();

        let mut repl: Vec<Option<V>> = vec![None; n_insts];
        for &p in &cand_list {
            if let Some(users) = non_phi_users.get(&p) {
                for &u in users {
                    repl[u as usize] = Some(V::Inst(p));
                }
            }
        }
        let mut new_phis: Vec<(u32, Vec<(V, usize)>)> = Vec::with_capacity(cand_list.len());
        for &p in &cand_list {
            let Op::Phi(inc) = self.insts[p as usize].op.clone() else {
                continue;
            };
            let mut next_inc = Vec::with_capacity(inc.len());
            for (v, pred_blk) in inc {
                let mapped = match v {
                    V::Inst(src) if is_cand[src as usize] => V::Inst(src),
                    V::Inst(src) => match self.insts[src as usize].op {
                        Op::Cast(Cast::Bitcast, f_val) => resolve(&repl, f_val),
                        _ => unreachable!(),
                    },
                    V::Const(c) => match self.consts[c as usize].1 {
                        Const::Int(bits) => self.f32(bits as u32),
                        Const::Undef => self.undef(f32t),
                        _ => unreachable!(),
                    },
                    _ => unreachable!(),
                };
                next_inc.push((mapped, pred_blk));
            }
            new_phis.push((p, next_inc));
        }
        for (p, next_inc) in new_phis {
            self.insts[p as usize].ty = f32t;
            self.insts[p as usize].op = Op::Phi(next_inc);
        }
        for blk in &mut self.blocks {
            blk.body.retain(|&id| repl[id as usize].is_none());
            if let Some(Term::CondBr(c, t, f)) = blk.term {
                blk.term = Some(Term::CondBr(resolve(&repl, c), t, f));
            }
        }
        let (blocks, insts) = (&self.blocks, &mut self.insts);
        for blk in blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                map_operands(&mut insts[i as usize].op, |v| resolve(&repl, v));
            }
        }
        true
    }

    /// See [`Usage`]: over the blocks reached from the entry.
    pub(crate) fn usage(&self) -> Usage {
        let mut u = Usage::default();
        let reached = self.reached();
        let wide = |ty: Ty| self.types[ty.0 as usize] == TypeDef::Int(64);
        let low16 = |ty: Ty| matches!(self.types[ty.0 as usize], TypeDef::Half | TypeDef::Int(16));
        let double = |ty: Ty| self.types[ty.0 as usize] == TypeDef::Double;
        let mut call_kind = Vec::with_capacity(self.funcs.len());
        let mut annotate_id = None;
        for (idx, f) in self.funcs.iter().enumerate() {
            let full = f.name.as_str();
            if full == "dx.op.annotateHandle" {
                annotate_id = Some(idx as u32);
            }
            let name = full.strip_prefix("dx.op.").unwrap_or(full);
            let kind = if name.starts_with("wave") || name.starts_with("quad") {
                UsageCall::Wave
            } else if name == "createHandleFromHeap" {
                UsageCall::Heap
            } else if name.starts_with("atomic") && name.ends_with(".i64") {
                UsageCall::Atomic64
            } else if name.starts_with("textureLoad") || name.starts_with("bufferLoad") {
                UsageCall::TypedLoad
            } else {
                UsageCall::Other
            };
            call_kind.push(kind);
        }
        // The first field of a handle's annotation: its kind, with the UAV
        // bit; the second: the component type and count.
        let annotation = |h: V| -> Option<(i64, i64)> {
            let target = annotate_id?;
            let V::Inst(a) = h else { return None };
            let Op::Call(f, args) = &self.insts[a as usize].op else {
                return None;
            };
            if *f != target {
                return None;
            }
            let V::Const(props) = *args.get(2)? else {
                return None;
            };
            let Const::Aggregate(fields) = &self.consts[props as usize].1 else {
                return None;
            };
            match (
                &self.consts[fields[0] as usize].1,
                &self.consts[fields[1] as usize].1,
            ) {
                (Const::Int(kind), Const::Int(components)) => Some((*kind, *components)),
                _ => None,
            }
        };
        for (_, blk) in self.blocks.iter().enumerate().filter(|(b, _)| reached[*b]) {
            for &i in blk.phis.iter().chain(&blk.body) {
                let inst = &self.insts[i as usize];
                u.int64 |= wide(inst.ty);
                u.native_low_precision |= low16(inst.ty);
                u.doubles |= double(inst.ty);
                for_each_operand(&inst.op, |v| {
                    let vt = self.type_of(v);
                    u.int64 |= wide(vt);
                    u.native_low_precision |= low16(vt);
                    u.doubles |= double(vt);
                });
                let Op::Call(f, args) = &inst.op else {
                    continue;
                };
                u.double_ext |= self.funcs[*f as usize].name == "dx.op.tertiary.f64";
                match call_kind[*f as usize] {
                    UsageCall::Wave => u.wave_ops = true,
                    UsageCall::Heap => match args.get(2).and_then(|&s| self.int_k(s)) {
                        Some((_, 0)) => u.heap_views = true,
                        _ => u.heap_samplers = true,
                    },
                    UsageCall::Atomic64 => u.atomic64 = true,
                    UsageCall::TypedLoad => {
                        u.typed_uav_loads |= args.get(1).and_then(|&h| annotation(h)).is_none_or(
                            |(kind, components)| kind & 0x1000 != 0 && components >> 8 & 0xff > 1,
                        );
                    }
                    UsageCall::Other => {}
                }
            }
        }
        u
    }

    /// A constant table no remaining load reads leaves the module (the
    /// validator refuses an internal declaration nothing uses). Shared
    /// memory stays declared whether it is read or not.
    fn drop_unused_tables(&mut self) {
        let mut used: Vec<bool> = self.globals.iter().map(|g| g.init.is_none()).collect();
        if used.iter().all(|&u| u) {
            return;
        }
        for blk in &self.blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                for_each_operand(&self.insts[i as usize].op, |v| {
                    if let V::Global(g) = v {
                        used[g as usize] = true;
                    }
                });
            }
        }
        for md in &self.mds {
            if let MdDef::Value(_, V::Global(g)) = md {
                used[*g as usize] = true;
            }
        }
        if used.iter().all(|&u| u) {
            return;
        }
        let mut new = vec![u32::MAX; used.len()];
        for (next, (old, _)) in used.iter().enumerate().filter(|u| *u.1).enumerate() {
            new[old] = next as u32;
        }
        let mut old = 0;
        self.globals.retain(|_| {
            old += 1;
            used[old - 1]
        });
        let renumber = |v: V| match v {
            V::Global(g) if used[g as usize] => V::Global(new[g as usize]),
            v => v,
        };
        for inst in &mut self.insts {
            map_operands(&mut inst.op, renumber);
        }
        for md in &mut self.mds {
            if let MdDef::Value(_, v) = md {
                *v = renumber(*v);
            }
        }
    }

    /// Declarations no remaining call names leave the module (the validator
    /// refuses an external function nothing uses); the others keep their
    /// order, so `main` stays function 0.
    fn drop_unused_functions(&mut self) {
        let mut used: Vec<bool> = self.funcs.iter().map(|f| f.body).collect();
        for blk in &self.blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                if let Op::Call(f, _) = self.insts[i as usize].op {
                    used[f as usize] = true;
                }
            }
        }
        for md in &self.mds {
            if let MdDef::Value(_, V::Func(f)) = md {
                used[*f as usize] = true;
            }
        }
        if used.iter().all(|&u| u) {
            return;
        }
        let mut new = vec![u32::MAX; used.len()];
        for (next, (old, _)) in used.iter().enumerate().filter(|u| *u.1).enumerate() {
            new[old] = next as u32;
        }
        let mut old = 0;
        self.funcs.retain(|_| {
            old += 1;
            used[old - 1]
        });
        self.func_ids = self
            .funcs
            .iter()
            .enumerate()
            .map(|(i, f)| (f.name.clone(), i as u32))
            .collect();
        // Instructions that left their block keep a stale number: nothing
        // reads them again.
        for inst in &mut self.insts {
            if let Op::Call(f, _) = &mut inst.op
                && used[*f as usize]
            {
                *f = new[*f as usize];
            }
        }
        for md in &mut self.mds {
            if let MdDef::Value(_, V::Func(f)) = md {
                *f = new[*f as usize];
            }
        }
    }
}

/// Build 82's opt-in passes ([`Extra`]).
impl Module {
    /// Whether `v` is an undefined constant.
    fn is_undef(&self, v: V) -> bool {
        matches!(v, V::Const(i) if self.consts[i as usize].1 == Const::Undef)
    }

    /// Everything that reads a value replaced in `repl` reads its replacement; the replaced
    /// joins leave their blocks (victory-bogdy v2.4.0's `rewrite_values`).
    fn rewrite_values(&mut self, repl: &[Option<V>]) {
        for blk in &mut self.blocks {
            blk.phis.retain(|&p| repl[p as usize].is_none());
            if let Some(Term::CondBr(c, t, f)) = blk.term {
                blk.term = Some(Term::CondBr(resolve(repl, c), t, f));
            }
        }
        let (blocks, insts) = (&self.blocks, &mut self.insts);
        for blk in blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                map_operands(&mut insts[i as usize].op, |v| resolve(repl, v));
            }
        }
    }

    /// [`CLEAN_GUARDS`] (from victory-bogdy v2.4.0, `fold_scaled_integer_guards`, after
    /// Arkenoz's report #1065 of costly legacy zero guards in deferred shaders):
    /// `select(x == 0.0, +0.0, x * k)`, the lowering of `v_mul_legacy_f32` once FOLD has
    /// dropped the constant's own compare, is `x * k` when `x` is an integer converted to
    /// float and `k` a positive normal f32 constant. Exact: such an `x` is +0 or an integer of
    /// magnitude 1 or more (never -0, a denormal, an infinity or NaN), so at zero `+0 * k` is
    /// already +0, and elsewhere the select gave the product. (Under `LARP_FAST_FP`'s `nsz`
    /// the driver may treat that +0's sign as free, as for every other product there.)
    fn fold_scaled_integer_guards(&mut self) {
        let mut repl: Option<Vec<Option<V>>> = None;
        let is_plus_zero = |m: &Self, v: V| matches!(v, V::Const(i) if m.consts[i as usize].1 == Const::Float(0));
        for block in &self.blocks {
            for &id in &block.body {
                let Op::Select(V::Inst(test), zero, V::Inst(product)) = self.insts[id as usize].op else {
                    continue;
                };
                if !is_plus_zero(self, zero) {
                    continue;
                }
                let Op::Cmp(pred::OEQ, lhs, rhs) = self.insts[test as usize].op else {
                    continue;
                };
                let x = if is_plus_zero(self, rhs) {
                    lhs
                } else if is_plus_zero(self, lhs) {
                    rhs
                } else {
                    continue;
                };
                let V::Inst(convert) = x else { continue };
                if !matches!(self.insts[convert as usize].op, Op::Cast(Cast::UiToFp | Cast::SiToFp, _)) {
                    continue;
                }
                let Op::Bin(Bin::Mul, a, b) = self.insts[product as usize].op else {
                    continue;
                };
                let scale = if a == x {
                    b
                } else if b == x {
                    a
                } else {
                    continue;
                };
                if self.float_k(scale).is_some_and(|k| k > 0.0 && k.is_normal()) {
                    let n = self.insts.len();
                    repl.get_or_insert_with(|| vec![None; n])[id as usize] = Some(V::Inst(product));
                }
            }
        }
        if let Some(repl) = repl {
            self.rewrite_values(&repl);
        }
    }

    /// The flags of a `dx.op.barrier` call `i`.
    fn barrier_mode(&self, i: u32) -> Option<u32> {
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return None;
        };
        if self.funcs[*f as usize].name == "dx.op.barrier"
            && let Some(&mode) = args.get(1)
            && let Some((_, bits)) = self.int_k(mode)
        {
            return Some(bits as u32);
        }
        None
    }

    /// [`CLEAN_BARRIERS`] (from victory-bogdy v2.4.0, `dedup_barriers`): of two barriers in
    /// one block with no memory read or write, atomic or other call with an effect between
    /// them, the one whose flags the other's cover is dropped (the later one when both are
    /// equal). Exact: the same lanes run both; nothing between them touches memory, so the
    /// kept barrier orders and synchronises all the dropped one did.
    fn dedup_barriers(&mut self) {
        let effects = self.effects();
        for b in 0..self.blocks.len() {
            if self.blocks[b].body.len() < 2 {
                continue;
            }
            let body = std::mem::take(&mut self.blocks[b].body);
            let mut keep = vec![true; body.len()];
            let mut last: Option<(usize, u32)> = None;
            for (pos, &i) in body.iter().enumerate() {
                if let Some(mode) = self.barrier_mode(i) {
                    match last {
                        Some((_, prev)) if prev & mode == mode => keep[pos] = false,
                        Some((prev_pos, prev)) if prev & mode == prev => {
                            keep[prev_pos] = false;
                            last = Some((pos, mode));
                        }
                        _ => last = Some((pos, mode)),
                    }
                    continue;
                }
                let sync_break = match &self.insts[i as usize].op {
                    Op::Load(..) | Op::Store(..) | Op::AtomicRmw(..) | Op::CmpXchg(..) => true,
                    Op::Call(..) => matches!(self.class(&effects, i), Effect::Reads | Effect::Writes),
                    _ => false,
                };
                if sync_break {
                    last = None;
                }
            }
            let mut k = 0;
            self.blocks[b].body = body
                .into_iter()
                .filter(|_| {
                    k += 1;
                    keep[k - 1]
                })
                .collect();
        }
    }

    /// [`CLEAN_SELECTS`] (from larpcity #5460, xinsys, upstream eba0bf25c3): rewrites a
    /// single-use `select i1 (c, a, and(a, b))` into `and(a, or(c, b))` and
    /// `select i1 (c, or(a, b), a)` into `or(a, and(c, b))` in place, when the inner
    /// `and`/`or` is in the same block and `c` is defined before it, so [`FACTS`] can learn
    /// the terms. Exact: `c` true gives `a` both ways, `c` false `a & b` (`a | b`).
    fn factor_select_i1(&mut self) -> bool {
        let n_insts = self.insts.len();
        if self.blocks.is_empty() || n_insts == 0 {
            return false;
        }
        let reached = self.reached();
        let mut use_count = vec![0u32; n_insts];
        for blk in &self.blocks {
            for &id in blk.phis.iter().chain(&blk.body) {
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(src) = v {
                        use_count[src as usize] = use_count[src as usize].saturating_add(1);
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(c), ..)) = blk.term {
                use_count[c as usize] = use_count[c as usize].saturating_add(1);
            }
        }
        let mut def_block = vec![usize::MAX; n_insts];
        let mut def_pos = vec![0usize; n_insts];
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &p in &blk.phis {
                def_block[p as usize] = b;
                def_pos[p as usize] = 0;
            }
            for (k, &id) in blk.body.iter().enumerate() {
                def_block[id as usize] = b;
                def_pos[id as usize] = k + 1;
            }
        }
        let mut mutated = vec![false; n_insts];
        let mut changed = false;
        for b in 0..self.blocks.len() {
            if !reached[b] {
                continue;
            }
            let body_len = self.blocks[b].body.len();
            for idx in 0..body_len {
                let id = self.blocks[b].body[idx];
                let ty = self.insts[id as usize].ty;
                if mutated[id as usize] || self.int_bits(ty) != Some(1) {
                    continue;
                }
                let Op::Select(c, t, f) = self.insts[id as usize].op else {
                    continue;
                };
                if self.is_undef(c) || self.int_k(c).is_some() || self.is_undef(t) || self.is_undef(f) {
                    continue;
                }
                let c_doms_u = |u: u32| -> bool {
                    match c {
                        V::Inst(cid) => {
                            let cb = def_block[cid as usize];
                            if cb == usize::MAX {
                                false
                            } else if cb == b {
                                def_pos[cid as usize] < def_pos[u as usize]
                            } else {
                                true
                            }
                        }
                        _ => true,
                    }
                };
                // `select(c, a, u)` with single-use `u = and(a, b)`: `u = or(c, b)`, `and(a, u)`.
                if let V::Inst(u) = f
                    && u != id
                    && use_count[u as usize] == 1
                    && !mutated[u as usize]
                    && def_block[u as usize] == b
                    && self.insts[u as usize].ty == ty
                    && c_doms_u(u)
                    && let Op::Bin(Bin::And, x, y) = self.insts[u as usize].op
                {
                    let other = if x == t {
                        Some(y)
                    } else if y == t {
                        Some(x)
                    } else {
                        None
                    };
                    if let Some(other) = other
                        && !self.is_undef(other)
                    {
                        self.insts[u as usize].op = Op::Bin(Bin::Or, c, other);
                        self.insts[id as usize].op = Op::Bin(Bin::And, t, V::Inst(u));
                        mutated[u as usize] = true;
                        mutated[id as usize] = true;
                        changed = true;
                        continue;
                    }
                }
                // `select(c, u, a)` with single-use `u = or(a, b)`: `u = and(c, b)`, `or(a, u)`.
                if let V::Inst(u) = t
                    && u != id
                    && use_count[u as usize] == 1
                    && !mutated[u as usize]
                    && def_block[u as usize] == b
                    && self.insts[u as usize].ty == ty
                    && c_doms_u(u)
                    && let Op::Bin(Bin::Or, x, y) = self.insts[u as usize].op
                {
                    let other = if x == f {
                        Some(y)
                    } else if y == f {
                        Some(x)
                    } else {
                        None
                    };
                    if let Some(other) = other
                        && !self.is_undef(other)
                    {
                        self.insts[u as usize].op = Op::Bin(Bin::And, c, other);
                        self.insts[id as usize].op = Op::Bin(Bin::Or, f, V::Inst(u));
                        mutated[u as usize] = true;
                        mutated[id as usize] = true;
                        changed = true;
                    }
                }
            }
        }
        changed
    }

    /// [`CLEAN_SELECTS`] (from victory-bogdy v2.4.0, `simplify_select_trees`): nested selects
    /// collapse, and a select of two arms made by the same `select`/`and`/`or` with a shared
    /// operand factors that operation out:
    /// - `select(c1, select(c2, a, b), b)` -> `select(c1 & c2, a, b)`;
    /// - `select(c1, a, select(c2, a, b))` -> `select(c1 | c2, a, b)`;
    /// - `select(c1, or(c2, x), x)` (i1) -> `or(c1 & c2, x)`;
    /// - `select(c, op(k, a), op(k, b))` -> `op(k, select(c, a, b))` for `op` a select on one
    ///   condition, `and` or `or` (integers), when one arm has no other use.
    ///
    /// Exact: integer and boolean identities only; the instruction rewritten is the outer
    /// select alone (its operands stay for their other uses), the new ones go just before it.
    fn simplify_select_trees(&mut self) -> bool {
        let mut any_changed = false;
        let i1_ty = self.int(1);
        for _ in 0..4 {
            let reached = self.reached();
            let mut uses = vec![0u32; self.insts.len()];
            for (b, blk) in self.blocks.iter().enumerate() {
                if !reached[b] {
                    continue;
                }
                for &id in blk.phis.iter().chain(&blk.body) {
                    for_each_operand(&self.insts[id as usize].op, |v| {
                        if let V::Inst(u) = v {
                            uses[u as usize] += 1;
                        }
                    });
                }
                if let Some(Term::CondBr(V::Inst(u), _, _)) = blk.term {
                    uses[u as usize] += 1;
                }
            }
            let mut round_changed = false;
            for b in 0..self.blocks.len() {
                if !reached[b] || self.blocks[b].body.is_empty() {
                    continue;
                }
                let old_body = std::mem::take(&mut self.blocks[b].body);
                let mut new_body = Vec::with_capacity(old_body.len());
                for i in old_body {
                    let ty = self.insts[i as usize].ty;
                    if let Op::Select(c, t, f) = self.insts[i as usize].op {
                        if let V::Inst(ti) = t
                            && uses[ti as usize] == 1
                            && let Op::Select(c2, a, b_arm) = self.insts[ti as usize].op
                            && b_arm == f
                        {
                            let m_id = self.insts.len() as u32;
                            self.insts.push(Inst { ty: i1_ty, op: Op::Bin(Bin::And, c, c2) });
                            uses.push(1);
                            uses[ti as usize] = 0;
                            self.insts[i as usize].op = Op::Select(V::Inst(m_id), a, f);
                            new_body.push(m_id);
                            new_body.push(i);
                            round_changed = true;
                            continue;
                        }
                        if let V::Inst(fi) = f
                            && uses[fi as usize] == 1
                            && let Op::Select(c2, a, b_arm) = self.insts[fi as usize].op
                            && a == t
                        {
                            let m_id = self.insts.len() as u32;
                            self.insts.push(Inst { ty: i1_ty, op: Op::Bin(Bin::Or, c, c2) });
                            uses.push(1);
                            uses[fi as usize] = 0;
                            self.insts[i as usize].op = Op::Select(V::Inst(m_id), t, b_arm);
                            new_body.push(m_id);
                            new_body.push(i);
                            round_changed = true;
                            continue;
                        }
                        if ty == i1_ty
                            && let V::Inst(ti) = t
                            && uses[ti as usize] == 1
                            && let Op::Bin(Bin::Or, oa, ob) = self.insts[ti as usize].op
                            && (oa == f || ob == f)
                        {
                            let c2 = if oa == f { ob } else { oa };
                            let m_id = self.insts.len() as u32;
                            self.insts.push(Inst { ty: i1_ty, op: Op::Bin(Bin::And, c, c2) });
                            uses.push(1);
                            uses[ti as usize] = 0;
                            self.insts[i as usize].op = Op::Bin(Bin::Or, V::Inst(m_id), f);
                            new_body.push(m_id);
                            new_body.push(i);
                            round_changed = true;
                            continue;
                        }
                        if let (V::Inst(ti), V::Inst(fi)) = (t, f)
                            && ti != fi
                            && (uses[ti as usize] == 1 || uses[fi as usize] == 1)
                        {
                            let factored = match (
                                self.insts[ti as usize].op.clone(),
                                self.insts[fi as usize].op.clone(),
                            ) {
                                (Op::Select(d1, a1, b1), Op::Select(d2, a2, b2)) if d1 == d2 => {
                                    if a1 == a2 {
                                        Some((Op::Select(c, b1, b2), true, d1, a1))
                                    } else if b1 == b2 {
                                        Some((Op::Select(c, a1, a2), false, d1, b1))
                                    } else {
                                        None
                                    }
                                }
                                _ => None,
                            };
                            if let Some((inner_op, shared_true, d1, k)) = factored {
                                let s_id = self.insts.len() as u32;
                                self.insts.push(Inst { ty, op: inner_op });
                                uses.push(1);
                                uses[ti as usize] = uses[ti as usize].saturating_sub(1);
                                uses[fi as usize] = uses[fi as usize].saturating_sub(1);
                                self.insts[i as usize].op = if shared_true {
                                    Op::Select(d1, k, V::Inst(s_id))
                                } else {
                                    Op::Select(d1, V::Inst(s_id), k)
                                };
                                new_body.push(s_id);
                                new_body.push(i);
                                round_changed = true;
                                continue;
                            }
                            if self.int_bits(ty).is_some()
                                && let (Op::Bin(bop1, a1, b1), Op::Bin(bop2, a2, b2)) = (
                                    self.insts[ti as usize].op.clone(),
                                    self.insts[fi as usize].op.clone(),
                                )
                                && bop1 == bop2
                                && matches!(bop1, Bin::And | Bin::Or)
                            {
                                let shared = if a1 == a2 {
                                    Some((a1, b1, b2))
                                } else if a1 == b2 {
                                    Some((a1, b1, a2))
                                } else if b1 == a2 {
                                    Some((b1, a1, b2))
                                } else if b1 == b2 {
                                    Some((b1, a1, a2))
                                } else {
                                    None
                                };
                                if let Some((k, o1, o2)) = shared {
                                    let s_id = self.insts.len() as u32;
                                    self.insts.push(Inst { ty, op: Op::Select(c, o1, o2) });
                                    uses.push(1);
                                    uses[ti as usize] = uses[ti as usize].saturating_sub(1);
                                    uses[fi as usize] = uses[fi as usize].saturating_sub(1);
                                    self.insts[i as usize].op = Op::Bin(bop1, k, V::Inst(s_id));
                                    new_body.push(s_id);
                                    new_body.push(i);
                                    round_changed = true;
                                    continue;
                                }
                            }
                        }
                    }
                    new_body.push(i);
                }
                self.blocks[b].body = new_body;
            }
            if !round_changed {
                break;
            }
            any_changed = true;
        }
        any_changed
    }
}

/// [`Module::coalesce_raw_loads`]: a handle whose raw loads cannot straddle what a wider load
/// would read (larpcity #5460).
#[derive(Clone, Copy, PartialEq, Eq)]
enum CoalesceHandle {
    /// Host-managed fixed raw tables (`t252`, `t253`, `t255`): non-straddling.
    HostTable,
    /// `SLOT_MEMORY` (`t254`, 64 KiB pages) or a direct `heap_view_slot()` heap raw SRV:
    /// coalesce strictly inside one 16-byte-aligned granule.
    AlignedGranule16,
}

/// A raw byte-address read [`Module::coalesce_raw_reads`] may widen (victory-bogdy v2.4.0).
struct RawRead {
    inst: u32,
    func: u32,
    handle: V,
    align: V,
    terms: Vec<V>,
    offset: u32,
    width: u32,
}

/// Build 82's raw-load passes ([`LOADS_WIDE`], [`LOADS_READS`], [`LOADS_DOM`]).
impl Module {
    /// Whether `f` with `args` is `dx.op.binary.i32` `UMin` (opcode 40): its two operands.
    fn umin_args(&self, f: u32, args: &[V]) -> Option<(V, V)> {
        (args.len() == 3
            && self.int_k(args[0]) == Some((32, 40))
            && self.funcs[f as usize].name == "dx.op.binary.i32")
            .then(|| (args[1], args[2]))
    }

    /// A sound upper bound on the unsigned 32-bit value of `v` (`u32::MAX` when unknown or at
    /// `depth` 0). larpcity #5460's `known_u32_max`.
    fn known_u32_max(&self, v: V, depth: u32) -> u32 {
        let mut visiting = Vec::new();
        self.known_u32_max_inner(v, depth, &mut visiting)
    }

    fn known_u32_max_inner(&self, v: V, depth: u32, visiting: &mut Vec<u32>) -> u32 {
        if let Some((bits, k)) = self.int_k(v) {
            return if bits <= 32 { k as u32 } else { u32::MAX };
        }
        if depth == 0 {
            return u32::MAX;
        }
        let V::Inst(idx) = v else {
            return u32::MAX;
        };
        let TypeDef::Int(bits) = self.types[self.insts[idx as usize].ty.0 as usize] else {
            return u32::MAX;
        };
        if bits > 32 {
            return u32::MAX;
        }
        let type_max = if bits < 32 { (1u32 << bits) - 1 } else { u32::MAX };
        let next = depth - 1;
        let bound = match &self.insts[idx as usize].op {
            Op::Cast(Cast::ZExt, x) => match self.types[self.type_of(*x).0 as usize] {
                TypeDef::Int(b) if b < 32 => self.known_u32_max_inner(*x, next, visiting).min((1u32 << b) - 1),
                TypeDef::Int(32) => self.known_u32_max_inner(*x, next, visiting),
                _ => type_max,
            },
            Op::Cast(Cast::Trunc, x) => self.known_u32_max_inner(*x, next, visiting),
            Op::Bin(Bin::And, x, y) => self
                .known_u32_max_inner(*x, next, visiting)
                .min(self.known_u32_max_inner(*y, next, visiting)),
            Op::Bin(Bin::LShr, x, y) => match self.int_k(*y) {
                Some((_, s)) if s < u64::from(bits) => {
                    self.known_u32_max_inner(*x, next, visiting).min(type_max) >> (s as u32)
                }
                Some(_) => type_max,
                None => self.known_u32_max_inner(*x, next, visiting),
            },
            Op::Bin(Bin::Shl, x, y) => match self.int_k(*y) {
                Some((_, s)) if s < u64::from(bits) => {
                    let shifted = u64::from(self.known_u32_max_inner(*x, next, visiting)) << s;
                    if shifted <= u64::from(type_max) {
                        shifted as u32
                    } else {
                        type_max & !((1u32 << (s as u32)) - 1)
                    }
                }
                _ => type_max,
            },
            Op::Bin(Bin::Add, x, y) => {
                let sum = u64::from(self.known_u32_max_inner(*x, next, visiting))
                    + u64::from(self.known_u32_max_inner(*y, next, visiting));
                if sum <= u64::from(type_max) { sum as u32 } else { type_max }
            }
            Op::Bin(Bin::Sub, x, y) => {
                if self.int_k(*y).is_some_and(|(_, k)| k == 0) {
                    self.known_u32_max_inner(*x, next, visiting)
                } else if self.int_k(*y).is_some_and(|(_, k)| k == 1)
                    && let V::Inst(sx) = *x
                    && let Op::Bin(Bin::Shl, one, w) = self.insts[sx as usize].op
                    && self.int_k(one).is_some_and(|(_, k)| k == 1)
                {
                    let mw = self.known_u32_max_inner(w, next, visiting);
                    if mw < bits { (1u32 << mw) - 1 } else { type_max }
                } else {
                    type_max
                }
            }
            Op::Bin(Bin::Mul, x, y) => {
                let prod = u64::from(self.known_u32_max_inner(*x, next, visiting))
                    * u64::from(self.known_u32_max_inner(*y, next, visiting));
                if prod <= u64::from(type_max) { prod as u32 } else { type_max }
            }
            Op::Bin(Bin::Or, x, y) => {
                let ma = self.known_u32_max_inner(*x, next, visiting);
                let mb = self.known_u32_max_inner(*y, next, visiting);
                if ma == 0 {
                    mb
                } else if mb == 0 {
                    ma
                } else {
                    u32::MAX >> (ma | mb).leading_zeros()
                }
            }
            Op::Bin(Bin::UDiv, x, y) => match self.int_k(*y) {
                Some((_, d)) if d > 0 && d <= u64::from(type_max) => {
                    self.known_u32_max_inner(*x, next, visiting) / (d as u32)
                }
                _ => type_max,
            },
            Op::Bin(Bin::URem, _, y) => match self.int_k(*y) {
                Some((_, d)) if d > 0 && d <= u64::from(type_max) => (d as u32) - 1,
                _ => type_max,
            },
            Op::Select(cond, x, y) => {
                if let Some((1, k)) = self.int_k(*cond) {
                    if k != 0 {
                        self.known_u32_max_inner(*x, next, visiting)
                    } else {
                        self.known_u32_max_inner(*y, next, visiting)
                    }
                } else if let V::Inst(ci) = *cond
                    && let Op::Cmp(p, ca, cb) = self.insts[ci as usize].op
                    && let Some((cb_bits, k)) = self.int_k(cb)
                    && cb_bits <= 32
                    && matches!(self.types[self.type_of(ca).0 as usize], TypeDef::Int(ab) if ab <= 32)
                    && self.known_u32_max_inner(ca, next, visiting) < k as u32
                {
                    match p {
                        pred::IUGE => self.known_u32_max_inner(*y, next, visiting),
                        pred::IULT => self.known_u32_max_inner(*x, next, visiting),
                        _ => self
                            .known_u32_max_inner(*x, next, visiting)
                            .max(self.known_u32_max_inner(*y, next, visiting)),
                    }
                } else {
                    self.known_u32_max_inner(*x, next, visiting)
                        .max(self.known_u32_max_inner(*y, next, visiting))
                }
            }
            Op::Phi(inc) => {
                if inc.is_empty() || visiting.contains(&idx) {
                    return type_max;
                }
                visiting.push(idx);
                let mut best = 0u32;
                for &(val, _) in inc {
                    best = best.max(self.known_u32_max_inner(val, next, visiting));
                    if best >= type_max {
                        break;
                    }
                }
                visiting.pop();
                best
            }
            Op::Call(f, args) => {
                let name = self.funcs[*f as usize].name.as_str();
                if name == "dx.op.binary.i32" && args.len() == 3 {
                    match self.int_value(args[0]) {
                        // UMin (40), UMax (39).
                        Some(40) => self
                            .known_u32_max_inner(args[1], next, visiting)
                            .min(self.known_u32_max_inner(args[2], next, visiting)),
                        Some(39) => self
                            .known_u32_max_inner(args[1], next, visiting)
                            .max(self.known_u32_max_inner(args[2], next, visiting)),
                        _ => type_max,
                    }
                } else if name == "dx.op.tertiary.i32" && args.len() == 4 && self.int_value(args[0]) == Some(52) {
                    // Ubfe (52; DXIL's table: 51 Ibfe, 52 Ubfe, 53 Bfi): an unsigned field of
                    // `width` bits. (Ibfe's field is signed: a set top bit makes it negative,
                    // so it has no bound below the type's.)
                    match self.int_k(args[1]) {
                        Some((_, 0)) => 0,
                        Some((_, w)) if w < 32 => (1u32 << (w as u32)) - 1,
                        _ => type_max,
                    }
                } else if name.starts_with("dx.op.flattenedThreadIdInGroup")
                    && args.first().and_then(|&a| self.int_value(a)) == Some(96)
                {
                    1023
                } else if name.starts_with("dx.op.threadIdInGroup")
                    && args.first().and_then(|&a| self.int_value(a)) == Some(95)
                {
                    1023
                } else if name == "dx.op.waveGetLaneIndex" && args.first().and_then(|&a| self.int_value(a)) == Some(111) {
                    127
                } else if name == "dx.op.unaryBits.i32" && args.len() == 2 && self.int_value(args[0]) == Some(31) {
                    // Countbits (31).
                    32
                } else {
                    type_max
                }
            }
            _ => type_max,
        };
        bound.min(type_max)
    }

    /// The power of two (1 to 16) every value of the integer `v` is provably a multiple of.
    /// larpcity #5460's `known_align`.
    fn known_align(&self, v: V, depth: u32) -> u32 {
        let mut visiting = Vec::new();
        self.known_align_inner(v, depth, &mut visiting)
    }

    fn known_align_inner(&self, v: V, depth: u32, visiting: &mut Vec<u32>) -> u32 {
        if let Some((_, k)) = self.int_k(v) {
            return if k == 0 { 16 } else { 1u32 << k.trailing_zeros().min(4) };
        }
        if depth == 0 {
            return 1;
        }
        let V::Inst(idx) = v else {
            return 1;
        };
        let next = depth - 1;
        match &self.insts[idx as usize].op {
            Op::Bin(Bin::Shl, x, y) => match self.int_k(*y) {
                Some((_, s)) => (self.known_align_inner(*x, next, visiting) << (s.min(4) as u32)).min(16),
                None => self.known_align_inner(*x, next, visiting),
            },
            Op::Bin(Bin::And, x, y) => self
                .known_align_inner(*x, next, visiting)
                .max(self.known_align_inner(*y, next, visiting)),
            Op::Bin(Bin::Add | Bin::Sub | Bin::Or | Bin::Xor, x, y) => self
                .known_align_inner(*x, next, visiting)
                .min(self.known_align_inner(*y, next, visiting)),
            Op::Bin(Bin::Mul, x, y) => {
                let a = self.known_align_inner(*x, next, visiting);
                let b = self.known_align_inner(*y, next, visiting);
                a.saturating_mul(b).min(16)
            }
            Op::Select(_, x, y) => self
                .known_align_inner(*x, next, visiting)
                .min(self.known_align_inner(*y, next, visiting)),
            Op::Phi(inc) => {
                if inc.is_empty() || visiting.contains(&idx) {
                    return 1;
                }
                visiting.push(idx);
                let mut best = 16u32;
                for &(val, _) in inc {
                    best = best.min(self.known_align_inner(val, next, visiting));
                    if best <= 1 {
                        break;
                    }
                }
                visiting.pop();
                best
            }
            Op::Call(f, args)
                if self.funcs[*f as usize].name == "dx.op.binary.i32"
                    && args.len() == 3
                    && matches!(self.int_value(args[0]), Some(39 | 40)) =>
            {
                self.known_align_inner(args[1], next, visiting)
                    .min(self.known_align_inner(args[2], next, visiting))
            }
            _ => 1,
        }
    }

    /// Classifies handles provably safe from straddling for same-block scalar
    /// `rawBufferLoad.i32(mask=1)` coalescing (larpcity #5460).
    fn coalesce_handle_kind(&self, h: V, ff: &FixedFuncs, heap_fn: Option<u32>) -> Option<CoalesceHandle> {
        let call = |v: V, expected_fn: Option<u32>| -> Option<&[V]> {
            let target = expected_fn?;
            let V::Inst(a) = v else { return None };
            let Op::Call(f, args) = &self.insts[a as usize].op else {
                return None;
            };
            (*f == target).then_some(&args[..])
        };
        let annotated = call(h, ff.annotate)?;
        let raw_h = *annotated.get(1)?;
        if let Some(made) = call(raw_h, ff.binding) {
            let V::Const(bind) = *made.get(1)? else {
                return None;
            };
            let Const::Aggregate(fields) = &self.consts[bind as usize].1 else {
                return None;
            };
            let field = |n: usize| match self.consts[*fields.get(n)? as usize].1 {
                Const::Int(x) => Some(x as u64 & 0xffff_ffff),
                _ => None,
            };
            if field(2)? != u64::from(ROOT_CBV_SPACE) || field(3)? != 0 {
                return None;
            }
            let slot = field(0)?;
            if slot == u64::from(SLOT_TABLES) || slot == u64::from(SLOT_SHIFTS) || slot == u64::from(SLOT_STRIDES) {
                return Some(CoalesceHandle::HostTable);
            }
            if slot == u64::from(SLOT_MEMORY) {
                return Some(CoalesceHandle::AlignedGranule16);
            }
            return None;
        }
        if let Some(made) = call(raw_h, heap_fn) {
            // The view heap (`sampler == false`), a raw SRV (`props0 == 11`, not a UAV).
            if self.int_k(*made.get(2)?) != Some((1, 0)) {
                return None;
            }
            let V::Const(props) = *annotated.get(2)? else {
                return None;
            };
            let Const::Aggregate(fields) = &self.consts[props as usize].1 else {
                return None;
            };
            let props0 = match self.consts[*fields.first()? as usize].1 {
                Const::Int(x) => x as u64 & 0xffff_ffff,
                _ => return None,
            };
            if props0 != 11 {
                return None;
            }
            let heap_slot = u64::from(heap_view_slot());
            let mut idx = *made.get(1)?;
            // The `UMin(idx, VIEW_LIMIT)` clamp `Shader::heap_handle` may put around it.
            if let V::Inst(u) = idx
                && let Op::Call(uf, uargs) = &self.insts[u as usize].op
                && let Some((a, b)) = self.umin_args(*uf, uargs)
            {
                if self.int_k(b).is_some_and(|(_, lim)| lim >= heap_slot) {
                    idx = a;
                } else if self.int_k(a).is_some_and(|(_, lim)| lim >= heap_slot) {
                    idx = b;
                }
            }
            if self.int_k(idx) == Some((32, heap_slot)) {
                return Some(CoalesceHandle::AlignedGranule16);
            }
        }
        None
    }

    /// A post-clamp byte offset as `(base, delta)`, through `Add` of a constant and `Or` of a
    /// constant below the base's provable alignment only (larpcity #5460). Ours also passes
    /// the `UMin(x, 0x7fff_ffc0)` `Shader::op` puts on every raw offset where `x` provably
    /// stays at or below the limit (the clamp is then `x`): upstream's FOLD folds such clamps
    /// away first (#5460's UMin folds), ours does not, and without it no two offsets here
    /// would share a base.
    fn decompose_raw_offset(&self, mut v: V) -> (Option<V>, u32) {
        let mut delta = 0u32;
        for _ in 0..8 {
            if let Some((32, k)) = self.int_k(v) {
                return (None, delta.wrapping_add(k as u32));
            }
            let V::Inst(idx) = v else {
                return (Some(v), delta);
            };
            if let Op::Call(f, args) = &self.insts[idx as usize].op
                && let Some((a, b)) = self.umin_args(*f, args)
            {
                let through = [(a, b), (b, a)].into_iter().find(|&(x, limit)| {
                    self.int_k(limit).is_some_and(|(_, k)| u64::from(self.known_u32_max(x, 12)) <= k)
                });
                match through {
                    Some((x, _)) => {
                        v = x;
                        continue;
                    }
                    None => return (Some(v), delta),
                }
            }
            match self.insts[idx as usize].op {
                Op::Bin(Bin::Add, a, b) => {
                    if let Some((32, k)) = self.int_k(b) {
                        delta = delta.wrapping_add(k as u32);
                        v = a;
                    } else if let Some((32, k)) = self.int_k(a) {
                        delta = delta.wrapping_add(k as u32);
                        v = b;
                    } else {
                        return (Some(v), delta);
                    }
                }
                Op::Bin(Bin::Or, a, b) => {
                    if let Some((32, k)) = self.int_k(b)
                        && (k as u32) < self.known_align(a, 12)
                    {
                        delta = delta.wrapping_add(k as u32);
                        v = a;
                        continue;
                    }
                    if let Some((32, k)) = self.int_k(a)
                        && (k as u32) < self.known_align(b, 12)
                    {
                        delta = delta.wrapping_add(k as u32);
                        v = b;
                        continue;
                    }
                    return (Some(v), delta);
                }
                _ => return (Some(v), delta),
            }
        }
        (Some(v), delta)
    }

    /// [`LOADS_WIDE`] (larpcity #5460, xinsys, upstream eba0bf25c3, `coalesce_raw_loads`):
    /// adjacent scalar `rawBufferLoad.i32(mask=1)` calls of one block, with no call with an
    /// effect between them, on one host table, the memory pages or the heap's raw view, at
    /// offsets 4 bytes apart from one base, become one 2-, 3- or 4-dword load at the first
    /// (the memory pages and heap view only within one 16-byte granule; never past
    /// 0x7fff_ffc0). Their `extractvalue 0` reads take the wide load's lanes. Exact: the
    /// same bytes, read with no store of this thread between.
    fn coalesce_raw_loads(&mut self) -> bool {
        let Some(raw_load_i32_fn) =
            self.funcs.iter().position(|f| f.name == "dx.op.rawBufferLoad.i32").map(|i| i as u32)
        else {
            return false;
        };
        let effects = self.effects();
        let ff = self.fixed_funcs();
        let heap_fn = self.funcs.iter().position(|f| f.name == "dx.op.createHandleFromHeap").map(|i| i as u32);
        let n_insts = self.insts.len();
        let mut unsafe_coalesce = vec![false; n_insts];
        let mut has_extract0 = vec![false; n_insts];
        for blk in &self.blocks {
            for &u in blk.phis.iter().chain(&blk.body) {
                match &self.insts[u as usize].op {
                    Op::Extract(V::Inst(src), 0) => has_extract0[*src as usize] = true,
                    Op::Extract(V::Inst(src), _) => unsafe_coalesce[*src as usize] = true,
                    op => for_each_operand(op, |v| {
                        if let V::Inst(src) = v {
                            unsafe_coalesce[src as usize] = true;
                        }
                    }),
                }
            }
            if let Some(Term::CondBr(V::Inst(src), ..)) = blk.term {
                unsafe_coalesce[src as usize] = true;
            }
        }
        const COALESCE_MAX_DIST: usize = 24;
        #[derive(Clone, Copy)]
        struct Cand {
            id: u32,
            pos: usize,
            handle: V,
            elem_off: V,
            off: V,
            base: Option<V>,
            delta: u32,
            orig_align: u32,
            kind: CoalesceHandle,
        }
        let reached = self.reached();
        let mut widened: Vec<(u32, u8, u32)> = Vec::new();
        let mut rewrites: Vec<Option<(u32, u32)>> = vec![None; n_insts];
        let mut seg: Vec<Cand> = Vec::new();
        let flush_seg = |m: &Self, seg: &mut Vec<Cand>, widened: &mut Vec<(u32, u8, u32)>, rewrites: &mut [Option<(u32, u32)>]| {
            if seg.len() < 2 {
                seg.clear();
                return;
            }
            let mut consumed = vec![false; seg.len()];
            for i in 0..seg.len() {
                if consumed[i] {
                    continue;
                }
                let c0 = seg[i];
                if m.known_u32_max(c0.off, 12) > 0x7fff_ffc0 {
                    continue;
                }
                if c0.kind == CoalesceHandle::AlignedGranule16 && c0.base.is_some_and(|b| m.known_align(b, 12) < 16) {
                    continue;
                }
                let mut lanes: [Vec<usize>; 3] = [Vec::new(), Vec::new(), Vec::new()];
                let mut n = 1usize;
                for k in 1..4usize {
                    if c0.kind == CoalesceHandle::AlignedGranule16 && (c0.delta % 16) + 4 * (k as u32 + 1) > 16 {
                        break;
                    }
                    let want_delta = c0.delta.wrapping_add(4 * (k as u32));
                    let mut found = false;
                    for j in (i + 1)..seg.len() {
                        if seg[j].pos - c0.pos > COALESCE_MAX_DIST {
                            break;
                        }
                        if !consumed[j]
                            && seg[j].handle == c0.handle
                            && seg[j].elem_off == c0.elem_off
                            && seg[j].base == c0.base
                            && seg[j].delta == want_delta
                        {
                            lanes[k - 1].push(j);
                            found = true;
                        }
                    }
                    if !found {
                        break;
                    }
                    n = k + 1;
                }
                if n >= 2 {
                    consumed[i] = true;
                    for k in 1..n {
                        for &j in &lanes[k - 1] {
                            consumed[j] = true;
                            rewrites[seg[j].id as usize] = Some((c0.id, k as u32));
                        }
                    }
                    let new_mask = (1u8 << n) - 1;
                    let prov_align = m.known_align(c0.off, 12).max(c0.orig_align);
                    let new_align = if prov_align >= 16 {
                        16
                    } else if prov_align >= 8 {
                        8
                    } else {
                        4
                    };
                    widened.push((c0.id, new_mask, new_align));
                }
            }
            seg.clear();
        };
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            seg.clear();
            for (pos, &id) in blk.body.iter().enumerate() {
                if self.class(&effects, id) == Effect::Writes {
                    flush_seg(self, &mut seg, &mut widened, &mut rewrites);
                    continue;
                }
                if unsafe_coalesce[id as usize] || !has_extract0[id as usize] {
                    continue;
                }
                let Op::Call(f, args) = &self.insts[id as usize].op else {
                    continue;
                };
                if *f != raw_load_i32_fn
                    || args.len() != 6
                    || self.int_k(args[0]) != Some((32, 139))
                    || !self.is_undef(args[3])
                    || self.int_k(args[4]) != Some((8, 1))
                {
                    continue;
                }
                let Some(kind) = self.coalesce_handle_kind(args[1], &ff, heap_fn) else {
                    continue;
                };
                let orig_align = self.int_k(args[5]).map_or(4, |(_, a)| a as u32);
                let (base, delta) = self.decompose_raw_offset(args[2]);
                seg.push(Cand {
                    id,
                    pos,
                    handle: args[1],
                    elem_off: args[3],
                    off: args[2],
                    base,
                    delta,
                    orig_align,
                    kind,
                });
            }
            flush_seg(self, &mut seg, &mut widened, &mut rewrites);
        }
        if widened.is_empty() {
            return false;
        }
        for (id, new_mask, new_align) in widened {
            let m_val = self.i8(new_mask);
            let a_val = self.i32(new_align);
            if let Op::Call(_, args) = &mut self.insts[id as usize].op {
                args[4] = m_val;
                args[5] = a_val;
            }
        }
        for blk in &mut self.blocks {
            blk.body.retain(|&id| rewrites[id as usize].is_none());
        }
        let (blocks, insts) = (&self.blocks, &mut self.insts);
        for blk in blocks {
            for &u in &blk.body {
                if let Op::Extract(V::Inst(src), 0) = insts[u as usize].op
                    && let Some((target, lane)) = rewrites[src as usize]
                {
                    insts[u as usize].op = Op::Extract(V::Inst(target), lane);
                }
            }
        }
        true
    }

    /// The byte address `at` as a sorted sum of terms and a constant `offset`, for
    /// [`Self::coalesce_raw_reads`]. victory-bogdy v2.4.0's `split_byte_address`, with its
    /// integer-range proofs (bogdy's INT_RANGE helpers, not ported) replaced by
    /// [`Self::known_u32_max`] and [`Self::known_align`]: a `UMin(x, k)` is `x` where `x`
    /// cannot pass `k`; an `add` is split where it cannot wrap; an `or` with a constant where
    /// the constant is below the other side's alignment.
    fn split_byte_address(&self, at: V, depth: u32, terms: &mut Vec<V>, offset: &mut u32) {
        if let Some((32, k)) = self.int_k(at) {
            *offset = offset.wrapping_add(k as u32);
            return;
        }
        if depth != 0
            && let V::Inst(i) = at
        {
            let next = depth - 1;
            match &self.insts[i as usize].op {
                Op::Call(f, args) => {
                    if let Some((a, b)) = self.umin_args(*f, args) {
                        for (x, limit) in [(a, b), (b, a)] {
                            if let Some((32, k)) = self.int_k(limit)
                                && u64::from(self.known_u32_max(x, 8)) <= k
                            {
                                return self.split_byte_address(x, next, terms, offset);
                            }
                        }
                    }
                }
                &Op::Bin(Bin::Add, a, b)
                    if u64::from(self.known_u32_max(a, 8)) + u64::from(self.known_u32_max(b, 8))
                        <= u64::from(u32::MAX) =>
                {
                    self.split_byte_address(a, next, terms, offset);
                    return self.split_byte_address(b, next, terms, offset);
                }
                &Op::Bin(Bin::Or, a, b) => {
                    for (base, literal) in [(a, b), (b, a)] {
                        if let Some((32, k)) = self.int_k(literal)
                            && k < u64::from(self.known_align(base, 6))
                        {
                            *offset = offset.wrapping_add(k as u32);
                            return self.split_byte_address(base, next, terms, offset);
                        }
                    }
                }
                _ => {}
            }
        }
        terms.push(at);
    }

    /// A raw byte-address read `v` (`rawBufferLoad.i32/f32`, no element offset, an alignment
    /// of 4 or more): its function, arguments and dword count.
    fn raw_read_args(&self, v: V) -> Option<(u32, &[V], u32)> {
        let V::Inst(i) = v else { return None };
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return None;
        };
        if !matches!(self.funcs[*f as usize].name.as_str(), "dx.op.rawBufferLoad.i32" | "dx.op.rawBufferLoad.f32") {
            return None;
        }
        let [_, _, at, element, mask, align] = args[..] else {
            return None;
        };
        // Raw, byte-addressed loads: structured ones have other bounds (the record's stride).
        if !self.is_undef(element) || self.is_undef(at) || !self.int_k(align).is_some_and(|(bits, k)| bits == 32 && k >= 4) {
            return None;
        }
        let width = match self.int_k(mask) {
            Some((8, 1)) => 1,
            Some((8, 3)) => 2,
            Some((8, 7)) => 3,
            Some((8, 15)) => 4,
            _ => return None,
        };
        Some((*f, args, width))
    }

    fn raw_read(&self, i: u32) -> Option<RawRead> {
        let (func, args, width) = self.raw_read_args(V::Inst(i))?;
        if width == 4 {
            return None;
        }
        let [_, handle, at, _, _, align] = args[..] else {
            unreachable!()
        };
        let mut terms = Vec::new();
        let mut offset = 0;
        self.split_byte_address(at, 6, &mut terms, &mut offset);
        terms.sort_unstable();
        if terms.is_empty() && offset % 4 != 0 {
            return None;
        }
        Some(RawRead { inst: i, func, handle, align, terms, offset, width })
    }

    /// [`LOADS_READS`] (victory-bogdy v2.4.0, `coalesce_raw_reads`): raw reads of one handle
    /// in one block at consecutive dwords (one sum of terms, constant offsets 4 bytes per
    /// dword apart), with no call with an effect between them, become the first one with a
    /// wider mask; the later ones' extracts take its lanes. A read used other than by an
    /// extract of its lanes (its status) stays. Exact: the same bytes, no store of this
    /// thread between.
    fn coalesce_raw_reads(&mut self) {
        let effects = self.effects();
        let mut unmergeable = vec![false; self.insts.len()];
        for blk in &self.blocks {
            for &i in blk.phis.iter().chain(&blk.body) {
                let op = &self.insts[i as usize].op;
                if let Op::Extract(v, lane @ 0..=3) = *op
                    && self.raw_read_args(v).is_some_and(|(_, _, width)| lane < width)
                {
                    continue;
                }
                for_each_operand(op, |v| {
                    if let V::Inst(i) = v {
                        unmergeable[i as usize] = true;
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(c), ..)) = blk.term {
                unmergeable[c as usize] = true;
            }
        }
        let mut lanes = vec![None; self.insts.len()];
        let mut pending = Vec::<RawRead>::with_capacity(4);
        let mut width = 0;
        for b in 0..self.blocks.len() {
            for n in 0..self.blocks[b].body.len() {
                let i = self.blocks[b].body[n];
                if let Some(read) = self.raw_read(i) {
                    if pending.first().is_some_and(|first| {
                        first.func != read.func
                            || first.handle != read.handle
                            || first.align != read.align
                            || first.terms != read.terms
                            || first.offset.checked_add(4 * width) != Some(read.offset)
                            || read.width + width > 4
                    }) || unmergeable[i as usize]
                    {
                        self.widen_raw_reads(&mut pending, &mut lanes);
                        width = 0;
                    }
                    if !unmergeable[i as usize] {
                        width += read.width;
                        pending.push(read);
                        if width == 4 {
                            self.widen_raw_reads(&mut pending, &mut lanes);
                            width = 0;
                        }
                    }
                } else if self.class(&effects, i) == Effect::Writes {
                    // Even a read-only view may alias a writable one: stop at writes and
                    // barriers rather than ask which.
                    self.widen_raw_reads(&mut pending, &mut lanes);
                    width = 0;
                }
            }
            self.widen_raw_reads(&mut pending, &mut lanes);
            width = 0;
        }
        if lanes.iter().all(Option::is_none) {
            return;
        }
        for blk in &mut self.blocks {
            blk.body.retain(|&i| lanes[i as usize].is_none());
            for &i in &blk.body {
                if let Op::Extract(V::Inst(r), lane) = &mut self.insts[i as usize].op
                    && let Some((first, component)) = lanes[*r as usize]
                {
                    *r = first;
                    *lane += component;
                }
            }
        }
    }

    fn widen_raw_reads(&mut self, pending: &mut Vec<RawRead>, lanes: &mut [Option<(u32, u32)>]) {
        if let [first, later @ ..] = pending.as_slice()
            && !later.is_empty()
        {
            let mut width = first.width;
            for read in later {
                lanes[read.inst as usize] = Some((first.inst, width));
                width += read.width;
            }
            let mask = self.i8((1 << width) - 1);
            let Op::Call(_, args) = &mut self.insts[first.inst as usize].op else {
                unreachable!()
            };
            args[4] = mask;
        }
        pending.clear();
    }

    /// [`LOADS_READS`] (victory-bogdy v2.4.0, `narrow_raw_loads`): a raw read whose lanes
    /// past the last one extracted are unused reads only up to that one. Leading lanes stay
    /// even when unused: read as one float at +72 instead of the third of three at +64, a
    /// luminance floor came back wrong on RTX 50 cards (bogdy, PR #142 by nuntax). Exact.
    fn narrow_raw_loads(&mut self) {
        let reached = self.reached();
        // A bit per lane extracted (0..=3); 0xFF: another use (the status, a join).
        let mut used_lanes = vec![0u8; self.insts.len()];
        for (b, blk) in self.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            for &p in &blk.phis {
                for_each_operand(&self.insts[p as usize].op, |v| {
                    if let V::Inst(src) = v {
                        used_lanes[src as usize] = 0xFF;
                    }
                });
            }
            for &id in &blk.body {
                if let Op::Extract(V::Inst(src), lane) = self.insts[id as usize].op {
                    if lane <= 3 {
                        if used_lanes[src as usize] != 0xFF {
                            used_lanes[src as usize] |= 1u8 << lane;
                        }
                    } else {
                        used_lanes[src as usize] = 0xFF;
                    }
                    continue;
                }
                for_each_operand(&self.insts[id as usize].op, |v| {
                    if let V::Inst(src) = v {
                        used_lanes[src as usize] = 0xFF;
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(src), _, _)) = blk.term {
                used_lanes[src as usize] = 0xFF;
            }
        }
        for b in 0..self.blocks.len() {
            if !reached[b] {
                continue;
            }
            for pos in 0..self.blocks[b].body.len() {
                let id = self.blocks[b].body[pos];
                let lanes = used_lanes[id as usize];
                if lanes == 0 || lanes == 0xFF {
                    continue;
                }
                let Some((_, _, orig_w)) = self.raw_read_args(V::Inst(id)) else {
                    continue;
                };
                let max_lane = 31 - u32::from(lanes).leading_zeros();
                if max_lane + 1 < orig_w {
                    let new_mask = self.i8(((1u32 << (max_lane + 1)) - 1) as u8);
                    if let Op::Call(_, args) = &mut self.insts[id as usize].op {
                        args[4] = new_mask;
                    }
                }
            }
        }
    }

    /// For [`LOADS_DOM`] (victory-bogdy v2.4.0, `memory_regions`): per block, the memory
    /// state it starts in. A block takes its predecessors' last write only when they all
    /// agree; a loop's header (an unvisited back edge) starts a region of its own, so a write
    /// anywhere on a branch or in a loop cuts reuse through the join. Block numbers and
    /// `blocks.len() + instruction` (a write) are the regions.
    fn memory_regions(&self, tree: &Tree, effects: &[Effect]) -> Vec<usize> {
        let n = self.blocks.len();
        let mut entry: Vec<usize> = (0..n).collect();
        let mut exit = vec![None; n];
        for &b in &tree.order {
            if let Some((&p, rest)) = tree.preds[b].split_first()
                && let Some(region) = exit[p]
                && rest.iter().all(|&p| exit[p] == Some(region))
            {
                entry[b] = region;
            }
            exit[b] = Some(
                self.blocks[b]
                    .body
                    .iter()
                    .rev()
                    .find(|&&i| self.class(effects, i) == Effect::Writes)
                    .map_or(entry[b], |&i| n + i as usize),
            );
        }
        entry
    }

    /// For [`LOADS_DOM`]: whether `i` is a raw read of a raw SRV (`annotateHandle` kind 11,
    /// no UAV flags).
    fn raw_srv_load(&self, i: u32) -> bool {
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return false;
        };
        if !self.funcs[*f as usize].name.starts_with("dx.op.rawBufferLoad.") {
            return false;
        }
        let Some(&V::Inst(handle)) = args.get(1) else {
            return false;
        };
        let Op::Call(annotate, a) = &self.insts[handle as usize].op else {
            return false;
        };
        if self.funcs[*annotate as usize].name != "dx.op.annotateHandle" {
            return false;
        }
        let Some(&V::Const(props)) = a.get(2) else {
            return false;
        };
        let Const::Aggregate(words) = &self.consts[props as usize].1 else {
            return false;
        };
        words.first().is_some_and(|&w| self.int_k(V::Const(w)) == Some((32, 11)))
    }
}

/// The skinning program whose repeated count test RDNA 3 takes the wrong way
/// ([`Module::fold_ped_search`]; LeagueRaINi, bogdy-amd #1026 / #1162).
const PED_SEARCH_PROGRAM: u64 = 0xdd24_ff46_af3a_e6ee;

impl Tree {
    /// The nearest block dominating both `a` and `b`.
    fn common(&self, mut a: usize, mut b: usize) -> usize {
        while a != b {
            if self.depth[a] >= self.depth[b] {
                a = self.idom[a];
            } else {
                b = self.idom[b];
            }
        }
        a
    }
}

/// Build 82's AMD RDNA 3/4 compiler workarounds ([`Extra::newer_amd`], `LARP_AMD_NEWER_FIXES`),
/// from victory-bogdy v2.4.0 (`opt/amd_branches.rs` and `thread`; adapted there from
/// iceboerg00/bogdy-amd 5414ec2, LeagueRaINi's bogdy-amd #1026 and hodenbaer's #1489).
impl Module {
    /// Whether `a` dominates `b` by the immediate dominators `idom`.
    fn dominates(idom: &[usize], a: usize, mut b: usize) -> bool {
        loop {
            if b == a {
                return true;
            }
            let p = idom[b];
            if p == b || p == usize::MAX {
                return false;
            }
            b = p;
        }
    }

    /// `x` where `v` is `xor x, true` (either way round).
    fn bool_not(&self, v: V) -> Option<V> {
        let V::Inst(xi) = v else { return None };
        let Op::Bin(Bin::Xor, x, y) = self.insts[xi as usize].op else {
            return None;
        };
        if self.int_k(y) == Some((1, 1)) {
            Some(x)
        } else if self.int_k(x) == Some((1, 1)) {
            Some(y)
        } else {
            None
        }
    }

    /// A branch on `xor c, true` branches on `c` with its targets exchanged (bogdy's
    /// `BOGDY_AMD_PLAIN_BRANCHES`): the shadow classifier 9991e29feaa26e3e lost direct sun on an
    /// RX 7800 XT when a branch consumed the negation; vodka #3969 (silverspell03) found the same
    /// miscompile in terrain tessellation chunk-eval programs on RDNA (black terrain, stretched
    /// ground) and takes it on every AMD program. Edges and the joins' predecessors stay as they
    /// were. Exact.
    fn branch_on_plain_conditions(&mut self) -> bool {
        let mut changed = false;
        for b in 0..self.blocks.len() {
            let Some(Term::CondBr(mut c, mut t, mut f)) = self.blocks[b].term else {
                continue;
            };
            if t == f {
                continue;
            }
            // (at most 64 negations a call: unreachable blocks can hold cyclic definitions,
            // vodka b58628c048)
            for _ in 0..64 {
                let Some(inner) = self.bool_not(c) else { break };
                c = inner;
                std::mem::swap(&mut t, &mut f);
                changed = true;
            }
            self.blocks[b].term = Some(Term::CondBr(c, t, f));
        }
        changed
    }

    /// [`FACTS`] helper (bogdy's `thread`, `BOGDY_AMD_THREAD_JOINS`): a test made again behind
    /// a join. The lowering joins a register's "not found" constant (`v_mov_b32 v, -1` ahead
    /// of a search the console code skips when a uniform test says so) with what the search
    /// found, asks whether the join is that constant, and the console code then makes the
    /// same test again on the "found" side. Every path to that second test has the first
    /// one's other outcome, but no branch dominates it, so [`FACTS`] cannot say so. AMD's
    /// compiler on RDNA 3 and 3.5 (RX 7900 XTX, 32.0.32029.2010) takes such a second branch
    /// the wrong way: the program stores nothing.
    ///
    /// A block of joins and at most a compare of one of them with an integer constant, its
    /// branch's condition, is passed by on each way in whose joined constant decides the
    /// branch: that way goes straight to the side taken. Only where it lets [`FACTS`] fold a
    /// test made again. Exact: the side taken has no joins, and the block's values are read
    /// nowhere but below its other side, which only the block leads to. Returns whether a way
    /// changed.
    fn thread(&mut self) -> bool {
        if self.blocks.len() < 2 {
            return false;
        }
        let tree = self.dominator_tree();
        let mut number = vec![usize::MAX; self.blocks.len()];
        for (k, &b) in tree.order.iter().enumerate() {
            number[b] = k;
        }
        let dominates = |a: usize, mut x: usize| loop {
            if x == a {
                return true;
            }
            if x == 0 || number[x] == usize::MAX {
                return false;
            }
            x = tree.idom[x];
        };
        // The branches as the tree was made (a way moved below changes them).
        let terms: Vec<Option<Term>> = self.blocks.iter().map(|blk| blk.term).collect();
        // What the single-way branches above `x` say there; none where a way changed in this
        // call (the tree is out of date there).
        let said = |x: usize, touched: &[bool]| {
            let mut held = Vec::new();
            let mut y = x;
            while number[y] != usize::MAX {
                if touched[y] {
                    return None;
                }
                if let [p] = tree.preds[y][..]
                    && let Some(Term::CondBr(c, t, f)) = terms[p]
                    && t != f
                {
                    if touched[p] {
                        return None;
                    }
                    held.push((c, y == t));
                }
                if y == 0 {
                    break;
                }
                y = tree.idom[y];
            }
            Some(held)
        };
        // The branching blocks by their condition, and the blocks that read each instruction
        // (a join reads at the end of the block its value comes from).
        let mut branches: FxHashMap<V, Vec<usize>> = FxHashMap::default();
        let mut readers: FxHashMap<u32, Vec<usize>> = FxHashMap::default();
        for &b in &tree.order {
            let blk = &self.blocks[b];
            for &i in &blk.phis {
                if let Op::Phi(incoming) = &self.insts[i as usize].op {
                    for &(v, from) in incoming {
                        if let V::Inst(x) = v {
                            readers.entry(x).or_default().push(from);
                        }
                    }
                }
            }
            for &i in &blk.body {
                for_each_operand(&self.insts[i as usize].op, |v| {
                    if let V::Inst(x) = v {
                        readers.entry(x).or_default().push(b);
                    }
                });
            }
            if let Some(Term::CondBr(c, t, f)) = blk.term
                && t != f
            {
                branches.entry(c).or_default().push(b);
                if let V::Inst(x) = c {
                    readers.entry(x).or_default().push(b);
                }
            }
        }
        let mut touched = vec![false; self.blocks.len()];
        let mut changed = false;
        for &b in &tree.order {
            let Some(Term::CondBr(V::Inst(ci), t, f)) = self.blocks[b].term else {
                continue;
            };
            if t == f || t == b || f == b || touched[b] || touched[t] || touched[f] {
                continue;
            }
            // The join the branch is decided by, and the compare that decides it.
            let phis = &self.blocks[b].phis;
            let (join, cmp) = match (&self.blocks[b].body[..], &self.insts[ci as usize].op) {
                ([], _) if phis.contains(&ci) => (ci, None),
                ([only], &Op::Cmp(p, x, y)) if *only == ci && (pred::EQ..=pred::SLE).contains(&p) => match (x, y) {
                    (V::Inst(j), k) if phis.contains(&j) && self.int_k(k).is_some() => (j, Some((p, k, false))),
                    (k, V::Inst(j)) if phis.contains(&j) && self.int_k(k).is_some() => (j, Some((p, k, true))),
                    _ => continue,
                },
                _ => continue,
            };
            let Op::Phi(incoming) = &self.insts[join as usize].op else {
                continue;
            };
            // The ways in whose constant decides the branch, all to one side.
            let mut moved: Vec<usize> = Vec::new();
            let mut sides = None;
            for &(v, from) in incoming {
                let Some((bits, x)) = self.int_k(v) else {
                    continue;
                };
                let holds = match cmp {
                    None => x != 0,
                    Some((p, k, swapped)) => {
                        let (_, y) = self.int_k(k).expect("a constant");
                        let (l, r) = if swapped { (y, x) } else { (x, y) };
                        let (sl, sr) = (signed(bits, l), signed(bits, r));
                        match p {
                            pred::EQ => l == r,
                            pred::NE => l != r,
                            pred::IUGT => l > r,
                            pred::IUGE => l >= r,
                            pred::IULT => l < r,
                            pred::IULE => l <= r,
                            pred::SGT => sl > sr,
                            pred::SGE => sl >= sr,
                            pred::SLT => sl < sr,
                            _ => sl <= sr,
                        }
                    }
                };
                let these = if holds { (t, f) } else { (f, t) };
                if from == b || touched[from] || *sides.get_or_insert(these) != these {
                    moved.clear();
                    break;
                }
                if !moved.contains(&from) {
                    moved.push(from);
                }
            }
            let Some((side, other)) = sides else { continue };
            let left: Vec<usize> = tree.preds[b].iter().copied().filter(|p| !moved.contains(p)).collect();
            if moved.is_empty() || left.is_empty() || !self.blocks[side].phis.is_empty() || tree.preds[other][..] != [b] {
                continue;
            }
            // Exact: the block's values are read only here and below the side not taken.
            let own = phis.iter().copied().chain(std::iter::once(ci));
            if !own.into_iter().all(|i| readers.get(&i).is_none_or(|rs| rs.iter().all(|&r| r == b || dominates(other, r)))) {
                continue;
            }
            // Worth it: a test the ways left all hold one way and the ways moved the other,
            // made again below the side not taken.
            let mut above = left[0];
            for &p in &left[1..] {
                let (mut x, mut y) = (above, p);
                while x != y {
                    while number[x] > number[y] {
                        x = tree.idom[x];
                    }
                    while number[y] > number[x] {
                        y = tree.idom[y];
                    }
                }
                above = x;
            }
            let Some(moved_said) = moved.iter().map(|&from| said(from, &touched)).collect::<Option<Vec<_>>>() else {
                continue;
            };
            let again = said(above, &touched).is_some_and(|held| {
                held.into_iter().any(|(c, holds)| {
                    moved_said.iter().all(|s| s.contains(&(c, !holds)))
                        && branches.get(&c).is_some_and(|bs| bs.iter().any(|&x| dominates(other, x)))
                })
            });
            if !again {
                continue;
            }
            for &from in &moved {
                let to = |s: usize| if s == b { side } else { s };
                self.blocks[from].term = match self.blocks[from].term {
                    Some(Term::Br(s)) => Some(Term::Br(to(s))),
                    Some(Term::CondBr(_, s1, s2)) if to(s1) == to(s2) => Some(Term::Br(to(s1))),
                    Some(Term::CondBr(c, s1, s2)) => Some(Term::CondBr(c, to(s1), to(s2))),
                    term => term,
                };
                touched[from] = true;
            }
            for k in 0..self.blocks[b].phis.len() {
                let p = self.blocks[b].phis[k];
                if let Op::Phi(incoming) = &mut self.insts[p as usize].op {
                    incoming.retain(|&(_, from)| !moved.contains(&from));
                }
            }
            touched[b] = true;
            touched[side] = true;
            touched[other] = true;
            changed = true;
        }
        changed
    }

    /// The skinning program [`PED_SEARCH_PROGRAM`] only (bogdy's `fold_ped_search`, adapted
    /// from hodenbaer's #1489, 44b30536): RDNA 3 can take the wrong side of a repeated count
    /// test after a record search (LeagueRaINi, bogdy-amd #1026, #1162). A record other than
    /// -1 proves the first search ran, so the repeated branch below the "found" side is
    /// folded to that outcome. The skip edge into the join stays (so [`REUSE`] cannot give the
    /// code after a divergent search loop a handle made inside it). Exact on that program's
    /// shape: every path to the repeated test went through the count test's non-empty side.
    fn fold_ped_search(&mut self) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        let tree = self.dominator_tree();
        let compare = |test: V, k: u32| {
            let V::Inst(i) = test else { return None };
            let Op::Cmp(op, a, b) = self.insts[i as usize].op else {
                return None;
            };
            if !matches!(op, pred::EQ | pred::NE) {
                return None;
            }
            let constant = Some((32, u64::from(k)));
            if self.int_k(a) == constant {
                Some((b, op == pred::EQ))
            } else if self.int_k(b) == constant {
                Some((a, op == pred::EQ))
            } else {
                None
            }
        };
        for &join in &tree.order {
            let Some(Term::CondBr(test, yes, no)) = self.blocks[join].term else {
                continue;
            };
            let Some((V::Inst(phi), equal)) = compare(test, u32::MAX) else {
                continue;
            };
            let found = if equal { no } else { yes };
            if yes == no || found == 0 || tree.preds[found][..] != [join] || !self.blocks[join].phis.contains(&phi) {
                continue;
            }
            let Op::Phi(incoming) = &self.insts[phi as usize].op else {
                continue;
            };
            let missing = |v| self.int_k(v) == Some((32, u64::from(u32::MAX)));
            if !incoming.iter().any(|&(v, _)| missing(v))
                || incoming.len() != tree.preds[join].len()
                || incoming.iter().any(|&(_, from)| !tree.preds[join].contains(&from))
                || tree.preds[join].iter().any(|p| !incoming.iter().any(|(_, from)| from == p))
            {
                continue;
            }
            // Every incoming edge that could give a record must be on the non-empty side of
            // the same count test: search its dominators.
            let Some(mut arm) = incoming
                .iter()
                .filter_map(|&(v, from)| (!missing(v)).then_some(from))
                .reduce(|a, b| tree.common(a, b))
            else {
                continue;
            };
            while arm != 0 {
                if let [first] = tree.preds[arm][..]
                    && Self::dominates(&tree.idom, first, join)
                    && !Self::dominates(&tree.idom, arm, join)
                    && let Some(Term::CondBr(c, t, f)) = self.blocks[first].term
                    && t != f
                    && let Some((V::Inst(_), empty)) = compare(c, 0)
                    && arm == (if empty { f } else { t })
                    && let Some((again, t, f)) = tree.order.iter().find_map(|&b| match self.blocks[b].term {
                        Some(Term::CondBr(test, t, f)) if test == c && t != f && Self::dominates(&tree.idom, found, b) => {
                            Some((b, t, f))
                        }
                        _ => None,
                    })
                {
                    let known = self.bool(!empty);
                    self.blocks[again].term = Some(Term::CondBr(known, t, f));
                    return true;
                }
                arm = tree.idom[arm];
            }
        }
        false
    }
}

// ---- build 82: Edynu's JUMPS and TAILS (`LARP_SHADER_OPT_EDYNU`) ----

/// A join [`Module::tails`] may copy into its predecessors.
#[derive(Debug)]
struct Tail {
    block: usize,
    /// Its joins, instructions and branch.
    lines: usize,
    /// The blocks that branch to it, each once, in reverse postorder.
    preds: Vec<usize>,
    /// Whether a block below it reads one of its values.
    read_below: bool,
}

/// How much bigger [`Module::tails`] may make a program: an eighth of its
/// joins, instructions and branches. 39f0e9aeb156a61c, the most copies of
/// any program measured, grew by 9.8%.
const TAILS_GROWTH: usize = 8;

/// At most this many joins are copied in one program (39f0e9aeb156a61c, the
/// most measured, 245); past it nothing is.
const TAILS_ROUNDS: usize = 1024;

/// Whether `k`, the opcode of a `dx.op` call, may not be copied apart: an
/// operation whose result depends on which lanes run it together (wave and
/// quad operations; derivatives, and the samples and level of detail that
/// take them implicitly: Sample, SampleBias, SampleCmp, CalculateLOD,
/// WriteSamplerFeedback(Bias), SampleCmpBias), a barrier, or a mesh
/// program's call made once (SetMeshOutputCounts, DispatchMesh).
fn shared_opcode(k: i64) -> bool {
    matches!(
        k,
        60 | 61 | 64 | 80 | 81 | 83..=86 | 110..=123 | 165..=168 | 173..=175 | 222 | 244..=246 | 255
    )
}

impl Module {
    /// [`EDYNU_JUMPS`]: a block with no joins and no instructions that only jumps
    /// on is left out. The blocks that branch to it branch to its target
    /// instead, and the target's joins take what they took from it from each
    /// of them. Left as it is: the entry, a block that jumps to itself, a
    /// block a branch reaches by both of its ways, and a block one of whose
    /// predecessors already reaches the target another way (the join would
    /// need one value for that predecessor where it has two).
    ///
    /// Exact: a value a join takes from the left-out block is defined in a
    /// block above it (or is a constant), and a block above it is above each
    /// block that branches to it.
    ///
    /// Why: AMD's D3D12 compiler (RDNA 2) keeps separate registers and merges
    /// for each path through such a block. Leaving them out, as DXC's
    /// `-simplifycfg` does, took 577248728544d74b from 96 to 48 VGPRs and
    /// 8cb27ccf2d50c606 from 160 to 96 (Edynu's `docs/amd-rdna2-performance-notes.md`).
    /// A loop left with several back edges gets one latch again afterwards
    /// ([`Module::single_latches`], before the module is written).
    fn forward(&mut self) -> bool {
        let n = self.blocks.len();
        let reached = self.reached();
        // Per block: the reached blocks that branch to it, once per edge.
        let mut preds: Vec<Vec<usize>> = vec![Vec::new(); n];
        for b in (0..n).filter(|&b| reached[b]) {
            for &s in successors(self.blocks[b].term).iter() {
                preds[s].push(b);
            }
        }
        let mut changed = false;
        for e in 1..n {
            let Some(Term::Br(t)) = self.blocks[e].term else {
                continue;
            };
            let empty = self.blocks[e].phis.is_empty() && self.blocks[e].body.is_empty();
            if !reached[e] || !empty || t == e || preds[e].is_empty() {
                continue;
            }
            let from = preds[e].clone();
            let twice = from.iter().enumerate().any(|(k, p)| from[..k].contains(p));
            if twice || from.iter().any(|p| preds[t].contains(p)) {
                continue;
            }
            for &p in &from {
                self.blocks[p].term = match self.blocks[p].term {
                    Some(Term::Br(_)) => Some(Term::Br(t)),
                    Some(Term::CondBr(c, a, b)) => {
                        Some(Term::CondBr(c, if a == e { t } else { a }, if b == e { t } else { b }))
                    }
                    other => other,
                };
            }
            for k in 0..self.blocks[t].phis.len() {
                let p = self.blocks[t].phis[k];
                if let Op::Phi(incoming) = &mut self.insts[p as usize].op
                    && let Some(at) = incoming.iter().position(|&(_, b)| b == e)
                {
                    let (v, _) = incoming.remove(at);
                    incoming.extend(from.iter().map(|&q| (v, q)));
                }
            }
            preds[t].retain(|&q| q != e);
            preds[t].extend(&from);
            preds[e].clear();
            changed = true;
        }
        changed
    }

    /// Whether instruction `i` must run once for the lanes of every path
    /// that reaches it ([`shared_opcode`], a call declared not to be
    /// duplicated, or a call of anything but a `dx.op`).
    fn shared(&self, i: u32) -> bool {
        let Op::Call(f, args) = &self.insts[i as usize].op else {
            return false;
        };
        let func = &self.funcs[*f as usize];
        let Some(name) = func.name.strip_prefix("dx.op.") else {
            return true;
        };
        func.attr == Some(Attr::NoDuplicate)
            || ["wave", "quad", "deriv", "barrier", "calculateLOD"]
                .iter()
                .any(|p| name.starts_with(p))
            || args.first().and_then(|&a| self.int_value(a)).is_none_or(shared_opcode)
    }

    /// [`EDYNU_TAILS`]: a block S inside a loop that a conditional branch's region
    /// (the blocks reached from the branch before its immediate
    /// post-dominator) holds, and that a block outside the region also
    /// branches to, is copied into each block that branches to it: one that
    /// only jumps to it gets the copy at its end, one that branches gets a
    /// new block on that edge. The copies' joins become the value each
    /// predecessor gave; S's successors join each copy's values instead of
    /// S's, and a block below S that read one of S's values reads the
    /// copies' values joined where paths from different copies meet
    /// ([`Module::join_copies`]). The smallest such block first, then again
    /// on the new graph, until none is left. Where that would grow the
    /// program by more than an eighth ([`TAILS_GROWTH`]) nothing is copied:
    /// a program left part way was worse than one left as it was
    /// (6832a9da15c2e584, whose copies cascade: 5,085 instructions and 32
    /// bytes of scratch to 26,363 and 4,016 at the budget). Returns how many
    /// blocks were copied.
    ///
    /// Only where S is in a loop, in the same innermost loop as every block
    /// that branches to it, and its successors are in that loop; it is not
    /// a loop's header or latch (nor the one block before an empty latch,
    /// which `write` folds the latch into); a value of it read below it is a
    /// number (a join of a handle or a structure is not DXIL); no call in it
    /// must run together for the lanes of different paths
    /// ([`Module::shared`]). Not in a graph with a loop of two entries.
    ///
    /// Exact: each path runs one copy of the same instructions in the same
    /// order as it ran S's, with the same operands, and a value read below
    /// S is the one its path's copy computed; nothing that depends on which
    /// lanes run together is copied; no loop's header, latch or exit
    /// changes, so the graph stays reducible with the same loops.
    ///
    /// Why: such joins come from the console compiler's tail merging (two
    /// arms of a switch on the light type share their tail while the third
    /// jumps past it). AMD's D3D12 compiler (RDNA 2) structurizes the
    /// region with a path id and a select whose unused input is never
    /// written on one path; in a loop that register stays live from the
    /// program's start and round the back edge. Copied, 5cf00dc39042edaf
    /// took 113 VGPRs instead of 193 and 39f0e9aeb156a61c 192 and no
    /// scratch instead of 256 and 2,912 bytes (Edynu's `docs/amd-rdna2-performance-notes.md`).
    /// The same outside loops, or at a loop's exits, made other programs
    /// worse.
    fn tails(&mut self) -> usize {
        let mut budget = None;
        // The module before the first copy, to go back to.
        let mut before: Option<(Vec<Inst>, Vec<super::Block>, usize)> = None;
        let mut copied = 0;
        loop {
            let (lines, candidates) = self.tail_candidates();
            if candidates.is_empty() {
                return copied;
            }
            let budget = *budget.get_or_insert(lines + lines / TAILS_GROWTH);
            let next = candidates
                .into_iter()
                .find(|c| lines + c.lines * (c.preds.len() - 1) <= budget)
                .filter(|_| copied < TAILS_ROUNDS);
            let Some(s) = next else {
                if let Some((insts, blocks, consts)) = before {
                    self.insts = insts;
                    self.blocks = blocks;
                    for c in self.consts.drain(consts..) {
                        self.const_ids.remove(&c);
                    }
                }
                return 0;
            };
            if before.is_none() {
                before = Some((self.insts.clone(), self.blocks.clone(), self.consts.len()));
            }
            self.copy_into_predecessors(&s);
            copied += 1;
        }
    }

    /// The program's size (joins, instructions and branches of the blocks
    /// reached), and the blocks [`Module::tails`] may copy, smallest first.
    fn tail_candidates(&self) -> (usize, Vec<Tail>) {
        const NONE: usize = usize::MAX;
        let n = self.blocks.len();
        if n == 0 {
            return (0, Vec::new());
        }
        let (rpo, preds, idom) = self.analyze();
        let succs = |b: usize| successors(self.blocks[b].term);
        let size = |b: usize| self.blocks[b].phis.len() + self.blocks[b].body.len() + 1;
        let lines = rpo.iter().map(|&b| size(b)).sum();
        let mut num = vec![NONE; n];
        for (k, &b) in rpo.iter().enumerate() {
            num[b] = k;
        }
        // Dominance as intervals of the dominator tree.
        let mut kids = vec![Vec::new(); n];
        for &b in &rpo[1..] {
            kids[idom[b]].push(b);
        }
        let (mut enter, mut leave) = (vec![0usize; n], vec![0usize; n]);
        let mut clock = 1;
        let mut stack = vec![(0usize, 0usize)];
        while let Some(top) = stack.last_mut() {
            let (b, k) = *top;
            if let Some(&c) = kids[b].get(k) {
                top.1 += 1;
                enter[c] = clock;
                clock += 1;
                stack.push((c, 0));
            } else {
                leave[b] = clock;
                clock += 1;
                stack.pop();
            }
        }
        let dominates = |a: usize, b: usize| enter[a] <= enter[b] && leave[b] <= leave[a];
        // Back edges. A retreating edge to a block that does not dominate
        // its source: a loop of two entries, left alone.
        let mut header = vec![false; n];
        let mut latch = vec![false; n];
        let mut latches = vec![Vec::new(); n];
        for &b in &rpo {
            for &s in succs(b).iter() {
                if dominates(s, b) {
                    header[s] = true;
                    latch[b] = true;
                    latches[s].push(b);
                } else if num[s] <= num[b] {
                    return (lines, Vec::new());
                }
            }
        }
        if !header.contains(&true) {
            return (lines, Vec::new());
        }
        // Natural loops, outer headers first: each block's innermost loop
        // (by its header) and each loop's enclosing one.
        let mut inner = vec![NONE; n];
        let mut outer = vec![NONE; n];
        let mut seen = vec![NONE; n];
        for &h in rpo.iter().filter(|&&h| header[h]) {
            outer[h] = inner[h];
            seen[h] = h;
            inner[h] = h;
            let mut stack = latches[h].clone();
            while let Some(x) = stack.pop() {
                if seen[x] != h {
                    seen[x] = h;
                    inner[x] = h;
                    stack.extend(&preds[x]);
                }
            }
        }
        let within = |x: usize, l: usize| {
            let mut c = inner[x];
            while c != NONE {
                if c == l {
                    return true;
                }
                c = outer[c];
            }
            false
        };
        // Immediate post-dominators: dominators of the reversed graph from a
        // block `n` every return goes to. `NONE` for a block no path leads
        // from to a return.
        let exit = n;
        let ends: Vec<usize> = rpo.iter().copied().filter(|&b| succs(b).is_empty()).collect();
        let mut back = Vec::new();
        let mut reached = vec![false; n + 1];
        reached[exit] = true;
        let mut stack = vec![(exit, 0usize)];
        while let Some(top) = stack.last_mut() {
            let (x, k) = *top;
            top.1 += 1;
            let next = if x == exit { ends.get(k) } else { preds[x].get(k) };
            match next {
                Some(&p) if !reached[p] => {
                    reached[p] = true;
                    stack.push((p, 0));
                }
                Some(_) => {}
                None => {
                    back.push(x);
                    stack.pop();
                }
            }
        }
        back.reverse();
        let mut rnum = vec![NONE; n + 1];
        for (k, &x) in back.iter().enumerate() {
            rnum[x] = k;
        }
        let mut ipdom = vec![NONE; n + 1];
        ipdom[exit] = exit;
        let mut changed = true;
        while changed {
            changed = false;
            for &b in &back[1..] {
                let s = succs(b);
                let to_exit = [exit];
                let outs: &[usize] = if s.is_empty() { &to_exit } else { &s };
                let mut new = NONE;
                for &p in outs {
                    if ipdom[p] == NONE {
                        continue;
                    }
                    new = if new == NONE {
                        p
                    } else {
                        let (mut x, mut y) = (p, new);
                        while x != y {
                            while rnum[x] > rnum[y] {
                                x = ipdom[x];
                            }
                            while rnum[y] > rnum[x] {
                                y = ipdom[y];
                            }
                        }
                        x
                    };
                }
                if new != ipdom[b] {
                    ipdom[b] = new;
                    changed = true;
                }
            }
        }
        // `write` folds an empty latch into its one predecessor: that block
        // is the latch as the driver sees it.
        let folded_latch = |s: usize, e: usize| {
            let k = &self.blocks[e];
            latch[e] && k.phis.is_empty() && k.body.is_empty() && preds[e] == [s]
        };
        let placed = |s: usize| {
            let l = inner[s];
            s != 0
                && l != NONE
                && !header[s]
                && !latch[s]
                && succs(s).iter().all(|&t| within(t, l) && !folded_latch(s, t))
                && preds[s].iter().all(|&p| inner[p] == l)
        };
        // Each branch's region: the blocks reached from its successors, not
        // by a back edge, before its immediate post-dominator (in the
        // branch's innermost loop). A block of it another block outside it
        // branches to is entered from the side.
        let mut region = vec![NONE; n];
        let mut checked = vec![false; n];
        let mut found = Vec::new();
        let mut members = Vec::new();
        let mut stack = Vec::new();
        for &b in &rpo {
            let Some(Term::CondBr(_, t, f)) = self.blocks[b].term else {
                continue;
            };
            let pd = ipdom[b];
            if t == f || inner[b] == NONE || pd == NONE || pd == exit || inner[pd] != inner[b] {
                continue;
            }
            members.clear();
            stack.clear();
            stack.extend([t, f].into_iter().filter(|&s| !dominates(s, b)));
            while let Some(x) = stack.pop() {
                if x == pd || x == b || region[x] == b {
                    continue;
                }
                region[x] = b;
                members.push(x);
                stack.extend(succs(x).iter().copied().filter(|&s| !dominates(s, x)));
            }
            for &x in &members {
                if !checked[x] && preds[x].iter().any(|&p| p != b && region[p] != b) {
                    checked[x] = true;
                    if placed(x) {
                        found.push(x);
                    }
                }
            }
        }
        if found.is_empty() {
            return (lines, Vec::new());
        }
        // Blocks a value of which is read anywhere but in the block itself or
        // by a successor's join on the edge from it, and cannot be joined
        // there (not a number), or is named by metadata.
        let mut def = vec![NONE; self.insts.len()];
        for &b in &rpo {
            for &i in self.blocks[b].phis.iter().chain(&self.blocks[b].body) {
                def[i as usize] = b;
            }
        }
        let defined = |v: V| match v {
            V::Inst(i) => Some(def[i as usize]).filter(|&d| d != NONE),
            _ => None,
        };
        let number = |v: V| self.joinable(self.type_of(v));
        let mut escapes = vec![false; n];
        let mut read_below = vec![false; n];
        for &u in &rpo {
            let blk = &self.blocks[u];
            for &p in &blk.phis {
                if let Op::Phi(incoming) = &self.insts[p as usize].op {
                    for &(v, from) in incoming {
                        if let Some(d) = defined(v)
                            && (from != d || d == u)
                        {
                            read_below[d] = true;
                            // (a join of its own value: a loop's header)
                            escapes[d] |= d == u || !number(v);
                        }
                    }
                }
            }
            for &i in &blk.body {
                for_each_operand(&self.insts[i as usize].op, |v| {
                    if let Some(d) = defined(v)
                        && d != u
                    {
                        read_below[d] = true;
                        escapes[d] |= !number(v);
                    }
                });
            }
            if let Some(Term::CondBr(c, ..)) = blk.term
                && let Some(d) = defined(c)
                && d != u
            {
                read_below[d] = true;
                escapes[d] |= !number(c);
            }
        }
        for md in &self.mds {
            if let MdDef::Value(_, v) = md
                && let Some(d) = defined(*v)
            {
                escapes[d] = true;
            }
        }
        found.retain(|&s| {
            let blk = &self.blocks[s];
            !escapes[s]
                && blk.phis.iter().all(|&p| {
                    matches!(&self.insts[p as usize].op,
                        Op::Phi(incoming) if preds[s].iter().all(|q| incoming.iter().any(|x| x.1 == *q)))
                })
                && !blk.body.iter().any(|&i| self.shared(i))
        });
        let mut out: Vec<Tail> = found
            .into_iter()
            .map(|s| {
                let mut from = Vec::new();
                for &p in &preds[s] {
                    if !from.contains(&p) {
                        from.push(p);
                    }
                }
                Tail {
                    block: s,
                    lines: size(s),
                    preds: from,
                    read_below: read_below[s],
                }
            })
            .collect();
        out.sort_by_key(|c| (c.lines, num[c.block]));
        (lines, out)
    }

    /// Copies block `s.block` into each of its predecessors ([`Module::tails`]);
    /// the block is left empty and nothing reaches it.
    fn copy_into_predecessors(&mut self, s: &Tail) {
        let b = s.block;
        let phis = std::mem::take(&mut self.blocks[b].phis);
        let body = std::mem::take(&mut self.blocks[b].body);
        let term = self.blocks[b].term;
        let mut copies: Vec<(usize, HashMap<u32, V>)> = Vec::with_capacity(s.preds.len());
        for &q in &s.preds {
            let mut map: HashMap<u32, V> = HashMap::new();
            for &p in &phis {
                if let Op::Phi(incoming) = &self.insts[p as usize].op
                    && let Some(&(v, _)) = incoming.iter().find(|x| x.1 == q)
                {
                    map.insert(p, v);
                }
            }
            let target = match self.blocks[q].term {
                Some(Term::Br(t)) if t == b => q,
                Some(Term::CondBr(c, t, f)) => {
                    let nb = self.new_block();
                    let to = |x: usize| if x == b { nb } else { x };
                    self.blocks[q].term = Some(Term::CondBr(c, to(t), to(f)));
                    nb
                }
                _ => unreachable!("a predecessor that does not branch to its successor"),
            };
            let mapped = |map: &HashMap<u32, V>, v: V| match v {
                V::Inst(i) => map.get(&i).copied().unwrap_or(v),
                _ => v,
            };
            for &i in &body {
                let mut op = self.insts[i as usize].op.clone();
                map_operands(&mut op, |v| mapped(&map, v));
                let ty = self.insts[i as usize].ty;
                let new = self.insts.len() as u32;
                self.insts.push(Inst { ty, op });
                self.blocks[target].body.push(new);
                map.insert(i, V::Inst(new));
            }
            self.blocks[target].term = match term {
                Some(Term::CondBr(c, t, f)) => Some(Term::CondBr(mapped(&map, c), t, f)),
                other => other,
            };
            copies.push((target, map));
        }
        let mut targets: Vec<usize> = successors(term).to_vec();
        targets.dedup();
        for t in targets {
            for k in 0..self.blocks[t].phis.len() {
                let p = self.blocks[t].phis[k] as usize;
                let Op::Phi(incoming) = &self.insts[p].op else {
                    continue;
                };
                let mut joined = Vec::with_capacity(incoming.len() + copies.len());
                for &(v, from) in incoming {
                    if from != b {
                        joined.push((v, from));
                        continue;
                    }
                    for (target, map) in &copies {
                        let v = match v {
                            V::Inst(i) => map.get(&i).copied().unwrap_or(v),
                            _ => v,
                        };
                        joined.push((v, *target));
                    }
                }
                self.insts[p].op = Op::Phi(joined);
            }
        }
        if s.read_below {
            let olds: Vec<u32> = phis.iter().chain(&body).copied().collect();
            self.join_copies(&olds, &copies);
        }
    }

    /// Whether a join of values of type `ty` is DXIL: a number, not a
    /// handle, a structure or a pointer.
    fn joinable(&self, ty: Ty) -> bool {
        matches!(self.types[ty.0 as usize], TypeDef::Int(_) | TypeDef::Float | TypeDef::Double)
    }

    /// After [`Module::copy_into_predecessors`]: the blocks below the copied
    /// block that read its values (`olds`) read the copies' values instead
    /// (`copies`: each copy's block and what each old value is there),
    /// joined at the start of each block two or more blocks branch to on the
    /// way back to the copies (as Braun et al. build SSA form). A join of
    /// one value (round an inner loop) is that value.
    fn join_copies(&mut self, olds: &[u32], copies: &[(usize, HashMap<u32, V>)]) {
        enum At {
            Join(u32, usize),
            Body(u32),
            Branch,
        }
        let index: HashMap<u32, usize> = olds.iter().enumerate().map(|(k, &i)| (i, k)).collect();
        let old = |v: V| match v {
            V::Inst(i) => index.get(&i).copied(),
            _ => None,
        };
        let (rpo, preds, _) = self.analyze();
        let mut reads: Vec<Vec<(usize, At)>> = (0..olds.len()).map(|_| Vec::new()).collect();
        for &u in &rpo {
            let blk = &self.blocks[u];
            for &p in &blk.phis {
                if let Op::Phi(incoming) = &self.insts[p as usize].op {
                    for (k, &(v, _)) in incoming.iter().enumerate() {
                        if let Some(o) = old(v) {
                            reads[o].push((u, At::Join(p, k)));
                        }
                    }
                }
            }
            for &i in &blk.body {
                for_each_operand(&self.insts[i as usize].op, |v| {
                    if let Some(o) = old(v) {
                        reads[o].push((u, At::Body(i)));
                    }
                });
            }
            if let Some(Term::CondBr(c, ..)) = blk.term
                && let Some(o) = old(c)
            {
                reads[o].push((u, At::Branch));
            }
        }
        let copy_at: HashMap<usize, usize> = copies.iter().enumerate().map(|(k, c)| (c.0, k)).collect();
        let n = self.blocks.len();
        for (o, uses) in reads.into_iter().enumerate() {
            if uses.is_empty() {
                continue;
            }
            let v = olds[o];
            let ty = self.insts[v as usize].ty;
            let undef = self.undef(ty);
            // The blocks the value is asked for at the start of, back from
            // each read to the copies; a join where two or more branch to it.
            let mut join: Vec<Option<u32>> = vec![None; n];
            let mut asked = vec![false; n];
            let mut work = Vec::new();
            for (u, at) in &uses {
                let from = match at {
                    At::Join(p, k) => match &self.insts[*p as usize].op {
                        Op::Phi(incoming) => incoming[*k].1,
                        _ => continue,
                    },
                    _ => {
                        work.push(*u);
                        continue;
                    }
                };
                if !copy_at.contains_key(&from) {
                    work.push(from);
                }
            }
            let mut joins = Vec::new();
            while let Some(x) = work.pop() {
                if std::mem::replace(&mut asked[x], true) {
                    continue;
                }
                let mut from = preds[x].clone();
                from.sort_unstable();
                from.dedup();
                if from.len() > 1 {
                    let V::Inst(j) = self.phi(x, ty) else { unreachable!() };
                    join[x] = Some(j);
                    joins.push(x);
                }
                work.extend(from.into_iter().filter(|p| !copy_at.contains_key(p)));
            }
            let copied = |k: usize| copies[k].1.get(&v).copied().unwrap_or(undef);
            let start = |mut x: usize| loop {
                if let Some(j) = join[x] {
                    return V::Inst(j);
                }
                let Some(&p) = preds[x].first() else { return undef };
                if let Some(&k) = copy_at.get(&p) {
                    return copied(k);
                }
                x = p;
            };
            let end = |p: usize| match copy_at.get(&p) {
                Some(&k) => copied(k),
                None => start(p),
            };
            for &x in &joins {
                let incoming = preds[x].iter().map(|&p| (end(p), p)).collect();
                self.insts[join[x].unwrap() as usize].op = Op::Phi(incoming);
            }
            // Joins of one value (and of themselves) give that value.
            let mut same: HashMap<u32, V> = HashMap::new();
            let through = |same: &HashMap<u32, V>, mut w: V| {
                while let V::Inst(i) = w
                    && let Some(&r) = same.get(&i)
                {
                    w = r;
                }
                w
            };
            let mut changed = true;
            while changed {
                changed = false;
                for &x in &joins {
                    let j = join[x].unwrap();
                    let Op::Phi(incoming) = &self.insts[j as usize].op else { continue };
                    if same.contains_key(&j) {
                        continue;
                    }
                    let (mut one, mut many) = (None, false);
                    for &(w, _) in incoming {
                        let w = through(&same, w);
                        if w == V::Inst(j) || one == Some(w) {
                            continue;
                        }
                        if one.is_some() {
                            many = true;
                            break;
                        }
                        one = Some(w);
                    }
                    if !many {
                        same.insert(j, one.unwrap_or(undef));
                        changed = true;
                    }
                }
            }
            for &x in &joins {
                let j = join[x].unwrap();
                if same.contains_key(&j) {
                    self.blocks[x].phis.retain(|&p| p != j);
                } else if let Op::Phi(incoming) = &mut self.insts[j as usize].op {
                    incoming.iter_mut().for_each(|e| e.0 = through(&same, e.0));
                }
            }
            for (u, at) in uses {
                match at {
                    At::Join(p, k) => {
                        let from = match &self.insts[p as usize].op {
                            Op::Phi(incoming) => incoming[k].1,
                            _ => continue,
                        };
                        let w = through(&same, end(from));
                        if let Op::Phi(incoming) = &mut self.insts[p as usize].op {
                            incoming[k].0 = w;
                        }
                    }
                    At::Body(i) => {
                        let w = through(&same, start(u));
                        map_operands(&mut self.insts[i as usize].op, |x| if x == V::Inst(v) { w } else { x });
                    }
                    At::Branch => {
                        if let Some(Term::CondBr(c, t, f)) = self.blocks[u].term
                            && c == V::Inst(v)
                        {
                            let w = through(&same, start(u));
                            self.blocks[u].term = Some(Term::CondBr(w, t, f));
                        }
                    }
                }
            }
        }
    }
}

/// [`Extra::value_place`] (`LARP_SHADER_VALUE_PLACE`): position-free values placed once
/// between their operands and their readers, in a compute program that repeats much of its
/// arithmetic in sibling branches (a cell index and its bounds tests, made again on each way
/// through a search tree). Ported from larpcity #6596 (conewaffler ea9161d1aa and 8b1c162b90,
/// vanya890 3717f0052e).
impl Module {
    /// Whether the `dx.op` call `name` (without its prefix) with `args` is per-lane math that
    /// gives the same value wherever it runs and cannot trap: `unary` 6..=30 (never the
    /// derivatives 83..=86), `binary` 35..=40 (the min and max), the bit, tertiary and
    /// quaternary math, the dot products and the 16-bit and double conversions. Any other or a
    /// non-constant opcode: no.
    fn is_speculatable_pure_call(&self, name: &str, args: &[V]) -> bool {
        let base = name.split('.').next().unwrap_or(name);
        let const_opcode = || match args.first() {
            Some(&V::Const(c)) => match self.consts.get(c as usize) {
                Some((_, Const::Int(op))) => Some(*op),
                _ => None,
            },
            _ => None,
        };
        match base {
            "unary" => matches!(const_opcode(), Some(6..=30)),
            "binary" => matches!(const_opcode(), Some(35..=40)),
            "unaryBits"
            | "tertiary"
            | "quaternary"
            | "isSpecialFloat"
            | "legacyF16ToF32"
            | "legacyF32ToF16"
            | "bitcastI16toF16"
            | "bitcastF16toI16"
            | "makeDouble"
            | "splitDouble"
            | "dot2AddHalf"
            | "dot2"
            | "dot3"
            | "dot4" => true,
            _ => false,
        }
    }

    /// Whether instruction `i` gives the same value wherever it runs and cannot trap there:
    /// arithmetic but integer division and remainder (a divisor a branch kept from zero would
    /// no longer be), compares, selects, field extracts, casts but a float to integer one (not
    /// defined out of range, so it stays behind the branch that guards it) and the math calls
    /// [`Self::is_speculatable_pure_call`] takes. No memory, no handle, no wave operation, no
    /// derivative. A shift by the width or more has no defined result but does not trap, and
    /// each reader reads it where it read it before.
    fn placeable(&self, effects: &[Effect], i: u32) -> bool {
        if self.class(effects, i) != Effect::Pure {
            return false;
        }
        match &self.insts[i as usize].op {
            Op::Bin(b, ..) => !matches!(b, Bin::UDiv | Bin::SDiv | Bin::URem),
            Op::Cast(c, _) => !matches!(c, Cast::FpToUi | Cast::FpToSi),
            Op::Cmp(..) | Op::Select(..) | Op::Extract(..) => true,
            Op::Call(f, args) => {
                let full = self.funcs[*f as usize].name.as_str();
                full.strip_prefix("dx.op.").is_some_and(|name| self.is_speculatable_pure_call(name, args))
            }
            _ => false,
        }
    }

    /// Whether the call of `f` reads each operand in the lane that runs it and in no other, so
    /// that an operand may be made in the call's own block: the math calls of
    /// [`Self::is_speculatable_pure_call`], the reads and writes of memory and of textures at a
    /// place or an explicit level, handles, ray queries, and the wave operations over the lanes
    /// that run the call. Any other call is taken to read other lanes: a read of a named lane
    /// or of the quad, a sample or a level of detail that takes derivatives, a derivative, and
    /// every call not named here.
    fn reads_own_lane(&self, f: u32, args: &[V]) -> bool {
        let Some(name) = self.funcs[f as usize].name.strip_prefix("dx.op.") else {
            return false;
        };
        if self.is_speculatable_pure_call(name, args) {
            return true;
        }
        let base = name.split('.').next().unwrap_or(name);
        matches!(
            base,
            "bufferLoad"
                | "bufferStore"
                | "rawBufferLoad"
                | "rawBufferStore"
                | "textureLoad"
                | "textureStore"
                | "textureGather"
                | "textureGatherCmp"
                | "sampleLevel"
                | "sampleGrad"
                | "sampleCmpLevelZero"
                | "sampleCmpLevel"
                | "getDimensions"
                | "cbufferLoadLegacy"
                | "createHandle"
                | "createHandleFromHeap"
                | "createHandleFromBinding"
                | "annotateHandle"
                | "atomicBinOp"
                | "atomicCompareExchange"
                | "waveReadLaneFirst"
                | "waveActiveOp"
                | "waveActiveBit"
                | "waveActiveAllEqual"
                | "waveActiveBallot"
                | "waveAllTrue"
                | "waveAnyTrue"
                | "waveAllOp"
                | "wavePrefixOp"
                | "allocateRayQuery"
                | "barrier"
        ) || base.starts_with("rayQuery_")
    }

    /// How many instructions have an effect or are read by one that has, transitively: what
    /// [`DEAD`] keeps. The module is left as it was.
    fn live_count(&mut self, effects: &[Effect]) -> usize {
        let saved = (self.insts.clone(), self.blocks.clone());
        self.drop_dead_insts(effects);
        let count = self.blocks.iter().map(|b| b.body.len()).sum();
        (self.insts, self.blocks) = saved;
        count
    }

    /// [`Extra::value_place`]: [`Self::place_values`] and the [`REUSE`] that follows it, kept
    /// only where they make at least [`VALUES_MIN_SHARE`] percent of the program's
    /// instructions one with another, and at least `least_merged` instructions
    /// ([`VALUES_MIN_MERGED`]). A program below the share repeats little across its branches:
    /// placing its values would move them over more blocks and share next to nothing. A
    /// program below the number is small enough for the host's registers as it is. Either is
    /// put back as it was (only instructions and blocks change up to there; the constants and
    /// types the walk asks for were made by the rounds before). `dom`: [`LOADS_DOM`] for the
    /// merge walks. Returns whether the module changed.
    fn place_shared_values(&mut self, passes: u32, effects: &[Effect], least_merged: usize, dom: bool) -> bool {
        if passes & REUSE == 0 {
            return false;
        }
        let before = self.live_count(effects);
        let saved = (self.insts.clone(), self.blocks.clone());
        let tables = (self.consts.len(), self.types.len());
        if !self.place_values(passes, effects) {
            return false;
        }
        // What came to stand below an equal instruction is that one.
        self.merge(passes & (REUSE | FIXED), false);
        let after = self.live_count(effects);
        let merged = before.saturating_sub(after);
        if merged < least_merged || merged * 100 < before * VALUES_MIN_SHARE {
            (self.insts, self.blocks) = saved;
            debug_assert_eq!(tables, (self.consts.len(), self.types.len()), "a put-back module made constants");
            return false;
        }
        // Kept: the whole merge walk once more, as in the rounds before. A select that now
        // stands under the branch that tests its condition folds there ([`FACTS`], [`FOLD`]),
        // and what it kept alive across the branches dies. Not before the share is known: these
        // make constants, and a module put back must have none it did not have.
        self.merge(passes, dom);
        true
    }

    /// Places every [`Self::placeable`] instruction once, between its operands and its
    /// readers. First up, to the block that makes the last of its operands (never into a loop
    /// it was not in): the same arithmetic made again in sibling branches then stands in one
    /// block, and [`REUSE`] makes it one value. Then down, to the lowest block that dominates
    /// every reader, or the one above that in the fewest loops (never into a loop the upper
    /// place was not in): a value one branch reads is made in that branch and crosses no other
    /// block. What a call reads does not go down unless the call is known to read its operands
    /// in its own lane alone ([`Self::reads_own_lane`]): a read of another lane
    /// (`waveReadLaneAt`, the quad reads) and a call that takes a derivative of its operand
    /// (`sample`, `sampleCmp`, `calculateLOD`, the derivatives) read it in lanes that may not
    /// run the reader's block, and those have the value only where every lane made it.
    ///
    /// Exact: only moves, of instructions whose value does not depend on where they run and
    /// that cannot trap; each stays below its operands and above its readers, so every reader
    /// gets the value it got. After C. Click, "Global code motion / global value numbering"
    /// (PLDI 1995). Returns whether anything moved.
    fn place_values(&mut self, passes: u32, effects: &[Effect]) -> bool {
        let n = self.blocks.len();
        let tree = self.dominator_tree();
        let depth = &tree.depth;
        // The lowest block that dominates both (reached blocks).
        let common = |mut a: usize, mut b: usize| {
            while a != b {
                if depth[a] >= depth[b] {
                    a = tree.idom[a];
                } else {
                    b = tree.idom[b];
                }
            }
            a
        };
        // Per block: the natural loops it is in, one bit each.
        let mut loops = vec![0u64; n];
        let mut count = 0u32;
        for &h in &tree.order {
            let mut stack: Vec<usize> =
                tree.preds[h].iter().copied().filter(|&p| Self::dominates(&tree.idom, h, p)).collect();
            if stack.is_empty() {
                continue;
            }
            if count == u64::BITS {
                return false;
            }
            let bit = 1u64 << count;
            count += 1;
            loops[h] |= bit;
            while let Some(b) = stack.pop() {
                if loops[b] & bit == 0 {
                    loops[b] |= bit;
                    stack.extend(&tree.preds[b]);
                }
            }
        }
        let placeable: Vec<bool> = (0..self.insts.len() as u32).map(|i| self.placeable(effects, i)).collect();
        let block_of = |m: &Self| {
            let mut def_block = vec![usize::MAX; m.insts.len()];
            for &b in &tree.order {
                for &i in m.blocks[b].phis.iter().chain(&m.blocks[b].body) {
                    def_block[i as usize] = b;
                }
            }
            def_block
        };
        // Up: to the block of the operand made last.
        let mut def_block = block_of(self);
        let mut changed = false;
        for &b in &tree.order[1..] {
            let body = std::mem::take(&mut self.blocks[b].body);
            let mut keep = Vec::with_capacity(body.len());
            for i in body {
                let mut target = None::<usize>;
                let mut ok = placeable[i as usize];
                if ok {
                    for_each_operand(&self.insts[i as usize].op, |v| {
                        if let V::Inst(d) = v {
                            let db = def_block[d as usize];
                            if db == usize::MAX {
                                ok = false;
                            } else if target.is_none_or(|t| depth[db] > depth[t]) {
                                target = Some(db);
                            }
                        }
                    });
                }
                match target {
                    Some(to) if ok && to != b && loops[to] & !loops[b] == 0 => {
                        def_block[i as usize] = to;
                        // After everything there: its operands, and what moved up before it.
                        self.blocks[to].body.push(i);
                        changed = true;
                    }
                    _ => keep.push(i),
                }
            }
            self.blocks[b].body = keep;
        }
        // Equal instructions that now stand in one block, or one above the other, are one.
        if changed {
            self.merge(passes & (REUSE | FIXED), false);
        }
        // Down: per instruction, the instructions that read it, and the blocks that read it at
        // their end (a branch, or a join of a block below).
        let mut def_block = block_of(self);
        let mut readers: Vec<Vec<u32>> = vec![Vec::new(); self.insts.len()];
        let mut ends: Vec<Vec<usize>> = vec![Vec::new(); self.insts.len()];
        let mut stays = vec![false; self.insts.len()];
        for &b in &tree.order {
            for &p in &self.blocks[b].phis {
                if let Op::Phi(incoming) = &self.insts[p as usize].op {
                    for &(v, from) in incoming {
                        if let V::Inst(d) = v {
                            ends[d as usize].push(from);
                        }
                    }
                }
            }
            for &i in &self.blocks[b].body {
                let across = matches!(&self.insts[i as usize].op, Op::Call(f, args)
                    if !self.reads_own_lane(*f, args));
                for_each_operand(&self.insts[i as usize].op, |v| {
                    if let V::Inst(d) = v {
                        readers[d as usize].push(i);
                        if across {
                            stays[d as usize] = true;
                        }
                    }
                });
            }
            if let Some(Term::CondBr(V::Inst(c), ..)) = self.blocks[b].term {
                ends[c as usize].push(b);
            }
        }
        // Blocks from the bottom, instructions from the end: a reader has its new place before
        // what it reads looks for its own.
        for &b in tree.order.iter().rev() {
            let body = std::mem::take(&mut self.blocks[b].body);
            let mut keep = Vec::with_capacity(body.len());
            for &i in body.iter().rev() {
                let mut low = None::<usize>;
                let mut ok = placeable[i as usize] && !stays[i as usize];
                if ok {
                    let read_in = readers[i as usize].iter().map(|&r| def_block[r as usize]);
                    for u in ends[i as usize].iter().copied().chain(read_in) {
                        if u == usize::MAX || tree.idom[u] == usize::MAX {
                            ok = false;
                            break;
                        }
                        low = Some(low.map_or(u, |l| common(l, u)));
                    }
                }
                let Some(low) = low.filter(|_| ok) else {
                    keep.push(i);
                    continue;
                };
                // From there up to the old place: the lowest block in the fewest loops.
                let (mut best, mut at) = (low, low);
                while at != b {
                    let up = tree.idom[at];
                    if up == at {
                        // The old place is not above the readers: it stays.
                        best = b;
                        break;
                    }
                    at = up;
                    if loops[at].count_ones() < loops[best].count_ones() {
                        best = at;
                    }
                }
                if best == b || loops[best] & !loops[b] != 0 {
                    keep.push(i);
                } else {
                    def_block[i as usize] = best;
                    // That block is done: the value goes first there, before its readers and
                    // before the readers that came down ahead of it.
                    self.blocks[best].body.insert(0, i);
                    changed = true;
                }
            }
            keep.reverse();
            self.blocks[b].body = keep;
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    #[derive(Debug, Clone, PartialEq, Eq, Hash)]
    enum RefKey {
        Bin(u8, V, V),
        Cast(u8, Ty, V),
        Cmp(u8, V, V),
        Select(V, V, V),
        Extract(V, u32),
        Call(u32, Vec<V>),
        Gep(Ty, V, Vec<V>),
        Load(V),
    }

    fn ref_key(insts: &[Inst], types: &[TypeDef], i: u32) -> Option<RefKey> {
        let inst = &insts[i as usize];
        Some(match &inst.op {
            Op::Bin(op, a, b) => {
                let commutes = matches!(op, Bin::Add | Bin::Mul | Bin::And | Bin::Or | Bin::Xor)
                    && matches!(types[inst.ty.0 as usize], TypeDef::Int(_));
                let (a, b) = if commutes && b < a { (*b, *a) } else { (*a, *b) };
                RefKey::Bin(*op as u8, a, b)
            }
            Op::Cast(op, v) => RefKey::Cast(*op as u8, inst.ty, *v),
            Op::Cmp(p, a, b) => RefKey::Cmp(*p, *a, *b),
            Op::Select(c, t, f) => RefKey::Select(*c, *t, *f),
            Op::Extract(a, n) => RefKey::Extract(*a, *n),
            Op::Call(f, args) => RefKey::Call(*f, args.clone()),
            Op::Gep(ty, p, idx) => RefKey::Gep(*ty, *p, idx.clone()),
            Op::Load(p) => RefKey::Load(*p),
            _ => return None,
        })
    }

    #[test]
    fn inst_set_backward_shift_matches_hashmap_across_stress_ops() {
        let types = vec![TypeDef::Int(32), TypeDef::Float, TypeDef::Int(1)];
        let (i32t, f32t, i1t) = (Ty(0), Ty(1), Ty(2));

        // Build a diverse pool of instructions covering all 8 keyable Op variants
        // (including commutative int vs non-commutative float Bin, duplicate Calls/Geps)
        // plus unkeyable Phi/Store.
        let mut insts = Vec::new();
        let vals = [V::Const(0), V::Const(1), V::Const(2), V::Const(3), V::Const(4), V::Const(5)];
        for round in 0..3 {
            for &a in &vals {
                for &b in &vals {
                    // Commutative int Add (reversed on round 1 -> must collide!)
                    let (x, y) = if round == 1 { (b, a) } else { (a, b) };
                    insts.push(Inst { ty: i32t, op: Op::Bin(Bin::Add, x, y) });
                    // Non-commutative float Add (reversed -> must NOT collide when a != b!)
                    insts.push(Inst { ty: f32t, op: Op::Bin(Bin::Add, x, y) });
                    // Non-commutative int Sub
                    insts.push(Inst { ty: i32t, op: Op::Bin(Bin::Sub, x, y) });
                }
            }
            for k in 0..16u32 {
                insts.push(Inst { ty: f32t, op: Op::Cast(Cast::Bitcast, vals[(k % 6) as usize]) });
                insts.push(Inst { ty: i1t, op: Op::Cmp(pred::EQ, vals[(k % 6) as usize], vals[((k + 1) % 6) as usize]) });
                insts.push(Inst { ty: i32t, op: Op::Select(vals[0], vals[(k % 6) as usize], vals[((k + 2) % 6) as usize]) });
                insts.push(Inst { ty: i32t, op: Op::Extract(vals[(k % 6) as usize], k % 4) });
                insts.push(Inst { ty: i32t, op: Op::Call(k % 3, vec![vals[0], vals[(k % 6) as usize], vals[((k + 3) % 6) as usize]]) });
                insts.push(Inst { ty: i32t, op: Op::Gep(i32t, V::Global(0), vec![vals[0], vals[(k % 6) as usize]]) });
                insts.push(Inst { ty: i32t, op: Op::Load(vals[(k % 6) as usize]) });
            }
            insts.push(Inst { ty: i32t, op: Op::Phi(vec![(vals[0], 0)]) });
            insts.push(Inst { ty: i32t, op: Op::Store(vals[0], vals[1]) });
        }

        let mut set = InstSet::default();
        let mut ref_map: HashMap<RefKey, V> = HashMap::new();
        let mut active: Vec<(u64, u32, RefKey)> = Vec::new();
        let mut rng = 0x9e37_79b9_7f4a_7c15u64;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        for step in 0..2_000 {
            let action = next() % 10;
            if action == 0 && !active.is_empty() && step % 37 == 0 {
                set.clear();
                ref_map.clear();
                active.clear();
                assert_eq!(set.len, 0);
            } else if action < 4 && !active.is_empty() {
                // Remove from arbitrary position to exercise backward-shift across wrap boundaries.
                let pos = (next() as usize) % active.len();
                let (hash, idx, key) = active.swap_remove(pos);
                set.remove(hash, idx);
                let removed = ref_map.remove(&key);
                assert_eq!(removed, Some(V::Inst(idx)));
                assert_eq!(set.len, ref_map.len());
            } else {
                let idx = (next() as usize % insts.len()) as u32;
                let rk = ref_key(&insts, &types, idx);
                match (set.get_or_insert(&insts, &types, idx), rk) {
                    (Lookup::Unkeyable, None) => {}
                    (Lookup::Hit(got), Some(key)) => {
                        assert_eq!(ref_map.get(&key).copied(), Some(got));
                    }
                    (Lookup::Inserted(hash), Some(key)) => {
                        assert!(ref_map.insert(key.clone(), V::Inst(idx)).is_none());
                        active.push((hash, idx, key));
                    }
                    other => panic!("InstSet/HashMap divergence at step {step}: {other:?}"),
                }
                assert_eq!(set.len, ref_map.len());
            }
        }
        // Drain everything in reverse (LIFO dominator-tree pattern).
        while let Some((hash, idx, key)) = active.pop() {
            set.remove(hash, idx);
            assert_eq!(ref_map.remove(&key), Some(V::Inst(idx)));
        }
        assert_eq!(set.len, 0);
        assert!(ref_map.is_empty());
    }

    fn build_random_module(seed: u64) -> Module {
        let mut rng = seed ^ 0x517c_c1b7_2722_0a95;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };

        let mut m = Module::default();
        let void = m.void();
        let i1t = m.int(1);
        let i8t = m.int(8);
        let i32t = m.int(32);
        let f32t = m.float();
        let bind_ty = m.named_struct("dx.types.ResBind", vec![i32t, i32t, i32t, i8t]);
        let props_ty = m.named_struct("dx.types.ResourceProperties", vec![i32t, i32t]);
        let ptr_i8 = m.ptr(i8t);
        let handle_ty = m.named_struct("dx.types.Handle", vec![ptr_i8]);
        let res_ret = m.named_struct("dx.types.ResRet.i32", vec![i32t, i32t, i32t, i32t, i32t]);

        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        let _main = m.function("main", main_ty, None, true);

        let f_bind_ty = m.func_ty(handle_ty, vec![i32t, bind_ty, i32t, i1t]);
        m.ptr(f_bind_ty);
        let f_bind = m.function("dx.op.createHandleFromBinding", f_bind_ty, Some(Attr::ReadNone), false);

        let f_ann_ty = m.func_ty(handle_ty, vec![i32t, handle_ty, props_ty]);
        m.ptr(f_ann_ty);
        let f_ann = m.function("dx.op.annotateHandle", f_ann_ty, Some(Attr::ReadNone), false);

        let f_load_ty = m.func_ty(res_ret, vec![i32t, handle_ty, i32t, i32t, i8t, i32t]);
        m.ptr(f_load_ty);
        let f_load = m.function("dx.op.rawBufferLoad.i32", f_load_ty, Some(Attr::ReadOnly), false);

        let f_store_ty = m.func_ty(void, vec![i32t, handle_ty, i32t, i32t, i32t, i32t, i32t, i32t, i8t, i32t]);
        m.ptr(f_store_ty);
        let f_store = m.function("dx.op.rawBufferStore.i32", f_store_ty, Some(Attr::NoUnwind), false);

        let f_bin_ty = m.func_ty(i32t, vec![i32t, i32t, i32t]);
        m.ptr(f_bin_ty);
        let f_bin = m.function("dx.op.binary.i32", f_bin_ty, Some(Attr::ReadNone), false);

        let f_wave_ty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(f_wave_ty);
        let f_wave = m.function("dx.op.waveReadLaneFirst.i32", f_wave_ty, Some(Attr::ReadOnly), false);

        // Unused function + unused constant table to exercise DEAD cleanup.
        let f_dead_ty = m.func_ty(i32t, vec![i32t]);
        m.ptr(f_dead_ty);
        let _f_dead = m.function("dx.op.unusedHelper", f_dead_ty, Some(Attr::ReadNone), false);
        let arr_ty = m.array(4, i32t);
        let c0 = m.i32(0);
        let c1 = m.i32(1);
        let c2 = m.i32(2);
        let c3 = m.i32(3);
        let tbl_init = m.aggregate(arr_ty, &[c0, c1, c2, c3]);
        let live_tbl = m.constant_global("live_tbl", tbl_init);
        let _dead_tbl = m.constant_global("dead_tbl", tbl_init);
        let lds = m.global("lds", arr_ty, 3);

        let b_entry = m.new_block();
        let b_then = m.new_block();
        let b_else = m.new_block();
        let b_join = m.new_block();
        let b_loop = m.new_block();
        let b_exit = m.new_block();

        let slot = m.i32(u32::from(SLOT_TABLES));
        let space = m.i32(ROOT_CBV_SPACE);
        let srv_cls = m.i8(0);
        let uav_cls = m.i8(1);
        let bind_srv = m.aggregate(bind_ty, &[slot, slot, space, srv_cls]);
        let bind_uav = m.aggregate(bind_ty, &[c1, c1, space, uav_cls]);
        let c11 = m.i32(11);
        let c16 = m.i32(16);
        let op_bind = m.i32(217);
        let op_ann = m.i32(216);
        let op_load = m.i32(139);
        let op_store = m.i32(140);
        let op_bin = m.i32(40);
        let op_wave = m.i32(118);
        let b_false = m.bool(false);
        let props = m.aggregate(props_ty, &[c11, c0]);
        let h_raw = m.call(b_entry, f_bind, vec![op_bind, bind_srv, slot, b_false]);
        let h_srv = m.call(b_entry, f_ann, vec![op_ann, h_raw, props]);
        let h_uav_raw = m.call(b_entry, f_bind, vec![op_bind, bind_uav, c1, b_false]);
        let h_uav = m.call(b_entry, f_ann, vec![op_ann, h_uav_raw, props]);

        let undef = m.undef(i32t);
        let mask15 = m.i8(15);
        let four = m.i32(4);
        let mut pool: Vec<V> = vec![c0, c1, c2, c3];

        // Entry: fixed loads, ALU, branch facts (And / Cmp).
        for k in 0..8 {
            let off = m.i32(((next() % 4) as u32) * 4);
            let r = m.call(b_entry, f_load, vec![op_load, h_srv, off, undef, mask15, four]);
            let v = m.extract(b_entry, r, (k % 4) as u32);
            pool.push(v);
        }
        let cmp_a = m.cmp(b_entry, pred::IULT, pool[4], pool[5]);
        let cmp_b = m.cmp(b_entry, pred::NE, pool[6], c0);
        let cond = m.bin(b_entry, Bin::And, cmp_a, cmp_b);
        m.terminate(b_entry, Term::CondBr(cond, b_then, b_else));

        // Both branches emit redundant ALU, opposite compares, selects, casts, GEPs, loads, waves.
        let mut branch_out = [c0; 2];
        for (bi, &blk) in [b_then, b_else].iter().enumerate() {
            let mut local = pool.clone();
            for _ in 0..24 {
                let a = local[next() as usize % local.len()];
                let b = local[next() as usize % local.len()];
                let v = match next() % 8 {
                    0 => m.bin(blk, Bin::Add, a, b),
                    1 => m.bin(blk, Bin::Xor, a, b),
                    2 => m.bin(blk, Bin::And, a, b),
                    3 => {
                        let f = m.cast(blk, Cast::Bitcast, a, f32t);
                        m.cast(blk, Cast::Bitcast, f, i32t)
                    }
                    4 => {
                        let c = m.cmp(blk, pred::IUGE, pool[4], pool[5]);
                        m.select(blk, c, a, b)
                    }
                    5 => {
                        let off = m.i32(((next() % 4) as u32) * 4);
                        let r = m.call(blk, f_load, vec![op_load, h_srv, off, undef, mask15, four]);
                        m.extract(blk, r, 0)
                    }
                    6 => m.call(blk, f_bin, vec![op_bin, a, b]),
                    _ => {
                        let p = m.element(blk, live_tbl, c1);
                        m.load(blk, p)
                    }
                };
                local.push(v);
            }
            let last_v = *local.last().unwrap();
            let w1 = m.call(blk, f_wave, vec![op_wave, last_v]);
            let w2 = m.call(blk, f_wave, vec![op_wave, last_v]);
            let sum = m.bin(blk, Bin::Add, w1, w2);
            if bi == 0 && seed.is_multiple_of(2) {
                let p = m.element(blk, lds, c0);
                m.store(blk, p, sum);
            }
            branch_out[bi] = sum;
            m.terminate(blk, Term::Br(b_join));
        }

        // Duplicate phis in join block -> REUSE deduplicates them.
        let p1 = m.phi(b_join, i32t);
        let p2 = m.phi(b_join, i32t);
        m.set_phi(p1, vec![(branch_out[0], b_then), (branch_out[1], b_else)]);
        m.set_phi(p2, vec![(branch_out[1], b_else), (branch_out[0], b_then)]);
        let joined = m.bin(b_join, Bin::Add, p1, p2);
        // Constant branch on some seeds to exercise prune().
        if seed.is_multiple_of(3) {
            let always = m.bool(true);
            m.terminate(b_join, Term::CondBr(always, b_loop, b_exit));
        } else {
            m.terminate(b_join, Term::Br(b_loop));
        }

        // Loop with induction phi + invariant table read.
        let l_phi = m.phi(b_loop, i32t);
        let inv_r = m.call(b_loop, f_load, vec![op_load, h_srv, c0, undef, mask15, four]);
        let inv_v = m.extract(b_loop, inv_r, 0);
        let l_next = m.bin(b_loop, Bin::Add, l_phi, inv_v);
        let l_cmp = m.cmp(b_loop, pred::IULT, l_next, c16);
        m.set_phi(l_phi, vec![(joined, b_join), (l_next, b_loop)]);
        m.terminate(b_loop, Term::CondBr(l_cmp, b_loop, b_exit));

        let exit_phi = m.phi(b_exit, i32t);
        if seed.is_multiple_of(3) {
            m.set_phi(exit_phi, vec![(joined, b_join), (l_next, b_loop)]);
        } else {
            m.set_phi(exit_phi, vec![(l_next, b_loop)]);
        }
        m.call(
            b_exit,
            f_store,
            vec![op_store, h_uav, c0, undef, exit_phi, exit_phi, exit_phi, exit_phi, mask15, four],
        );
        m.terminate(b_exit, Term::Ret);
        m
    }

    #[test]
    fn optimise_usage_and_write_are_deterministic_across_random_modules() {
        for seed in 0..50u64 {
            let mut m1 = build_random_module(seed);
            let mut m2 = build_random_module(seed);
            m1.optimise(ALL);
            m2.optimise(ALL);
            assert_eq!(m1.usage(), m2.usage());
            m1.single_latches();
            m2.single_latches();
            let b1 = m1.write();
            let b2 = m2.write();
            assert_eq!(b1, b2, "non-deterministic output on seed {seed}");
            assert!(b1.starts_with(b"BC\xC0\xDE"));
            // Unused helper function & unused constant table must be dropped.
            assert!(!m1.funcs.iter().any(|f| f.name == "dx.op.unusedHelper"));
            assert!(!m1.globals.iter().any(|g| g.name == "dead_tbl"));
        }
    }

    #[test]
    fn elide_masked_selects_and_strict_purity_guards() {
        use crate::emit::shader::Shader;

        // Build a shader with predicate `c` (and optional sub-condition `c2 = c & p`)
        // and return the surviving `Op::Select` count after `optimise(passes)`.
        let run_case = |passes: u32, case: u8| -> usize {
            let mut s = Shader::new(true);
            let i32t = s.t.i32;
            let f32t = s.t.f32;
            let b = s.entry;
            let k0 = s.m.i32(0);
            let k1 = s.m.i32(1);
            let k2 = s.m.i32(2);
            let k4 = s.m.i32(4);
            let m1 = s.m.i8(1);
            let h_in = s.root_srv_handle(0);
            let iu = s.m.undef(i32t);
            let fu = s.m.undef(f32t);
            let m15 = s.m.i8(15);
            let r = s.op(
                b,
                "rawBufferLoad.f32",
                Attr::ReadOnly,
                s.t.res_ret,
                139,
                &[h_in, k0, iu, m15, k4],
            );
            let x = s.m.extract(b, r, 0);
            let y = s.m.extract(b, r, 1);
            let old1 = s.m.extract(b, r, 2);
            let old2 = s.m.extract(b, r, 3);
            let xi = s.m.cast(b, Cast::Bitcast, x, i32t);
            let yi = s.m.cast(b, Cast::Bitcast, y, i32t);
            let old1i = s.m.cast(b, Cast::Bitcast, old1, i32t);
            let c = s.m.cmp(b, pred::NE, xi, k0);
            let p = s.m.cmp(b, pred::NE, yi, k1);
            let c2 = s.m.bin(b, Bin::And, c, p);
            let u = s.root_uav_handle(0);

            if case == 4 {
                // Negative 4: Phi consuming `s1` across blocks must not elide `s1`.
                let s1 = s.m.select(b, c, x, old1);
                let b_then = s.m.new_block();
                let b_else = s.m.new_block();
                let b_join = s.m.new_block();
                s.m.terminate(b, Term::CondBr(p, b_then, b_else));
                s.m.terminate(b_then, Term::Br(b_join));
                s.m.terminate(b_else, Term::Br(b_join));
                let ph = s.m.phi(b_join, f32t);
                s.m.set_phi(ph, vec![(s1, b_then), (y, b_else)]);
                let out = s.m.select(b_join, c, ph, old2);
                let _ = s.op(
                    b_join,
                    "rawBufferStore.f32",
                    Attr::NoUnwind,
                    s.t.void,
                    140,
                    &[u, k0, iu, out, fu, fu, fu, m1, k4],
                );
                s.m.terminate(b_join, Term::Ret);
                s.m.optimise(passes);
                return s
                    .m
                    .blocks
                    .iter()
                    .flat_map(|blk| &blk.body)
                    .filter(|&&id| matches!(s.m.insts[id as usize].op, Op::Select(..)))
                    .count();
            }

            let out = match case {
                // Positive 0: 3-step chain `s1 -> fadd -> s2 -> fmad -> s3`:
                // `s1` and `s2` are dead when `c == false`; only final `s3` survives.
                0 => {
                    let prod = s.m.bin(b, Bin::Mul, x, y);
                    let s1 = s.m.select(b, c, prod, old1);
                    let sum = s.m.bin(b, Bin::Add, s1, y);
                    let s2 = s.m.select(b, c, sum, old2);
                    let mad = s.op(b, "tertiary.f32", Attr::ReadNone, f32t, 46, &[s2, s1, x]);
                    s.m.select(b, c, mad, old1)
                }
                // Positive 1: Sub-condition `c2 = c & p` absorbs `s1 = select(c, ...)`.
                1 => {
                    let prod = s.m.bin(b, Bin::Mul, x, y);
                    let s1 = s.m.select(b, c, prod, old1);
                    let sum = s.m.bin(b, Bin::Add, s1, x);
                    s.m.select(b, c2, sum, old2)
                }
                // Negative 2: Boolean `and(c, fcmp(s1, y))` is NOT a poison barrier in LLVM IR
                // (`and(false, poison) == poison`), so `s1 = select(c, ...)` must be preserved.
                2 => {
                    let prod = s.m.bin(b, Bin::Mul, x, y);
                    let s1 = s.m.select(b, c, prod, old1);
                    let cmp = s.m.cmp(b, pred::OGT, s1, y);
                    let masked_cmp = s.m.bin(b, Bin::And, c, cmp);
                    s.m.select(b, masked_cmp, x, old2)
                }
                // Negative 3: Quad derivative `DerivCoarseX` (opcode 83) reads neighbor lanes -> keep `s1`.
                3 => {
                    let s1 = s.m.select(b, c, x, old1);
                    let ddx = s.op(b, "unary.f32", Attr::ReadNone, f32t, 83, &[s1]);
                    s.m.select(b, c, ddx, old2)
                }
                // Negative 5: `WaveReadLaneFirst` (opcode 118) reads cross-lane -> keep `s1`.
                5 => {
                    let s1 = s.m.select(b, c, xi, old1i);
                    let w1 = s.op(b, "waveReadLaneFirst.i32", Attr::ReadNone, i32t, 118, &[s1]);
                    let wf = s.m.cast(b, Cast::Bitcast, w1, f32t);
                    s.m.select(b, c, wf, old2)
                }
                // Negative 6: Memory load using `s1` as offset -> keep `s1`.
                6 => {
                    let s1 = s.m.select(b, c, xi, old1i);
                    let ld = s.op(
                        b,
                        "rawBufferLoad.f32",
                        Attr::ReadOnly,
                        s.t.res_ret,
                        139,
                        &[h_in, s1, iu, m1, k4],
                    );
                    let lv = s.m.extract(b, ld, 0);
                    s.m.select(b, c, lv, old2)
                }
                // Negative 7: `s1` used in false arm of unrelated select `select(p, sum, s1)` -> keep `s1`.
                7 => {
                    let prod = s.m.bin(b, Bin::Mul, x, y);
                    let s1 = s.m.select(b, c, prod, old1);
                    let sum = s.m.bin(b, Bin::Add, s1, y);
                    s.m.select(b, p, sum, s1)
                }
                // Negative 8: Integer `UDiv` (div-by-0 hazard) -> keep `s1`.
                8 => {
                    let nz = s.m.bin(b, Bin::Or, old1i, k2);
                    let s1 = s.m.select(b, c, xi, nz);
                    let q = s.m.bin(b, Bin::UDiv, yi, s1);
                    let qf = s.m.cast(b, Cast::Bitcast, q, f32t);
                    s.m.select(b, c, qf, old2)
                }
                // Negative 9: Non-constant shift amount (shift >= width poison hazard) -> keep `s1`.
                9 => {
                    let s1 = s.m.select(b, c, xi, k1);
                    let sh = s.m.bin(b, Bin::Shl, yi, s1);
                    let sf = s.m.cast(b, Cast::Bitcast, sh, f32t);
                    s.m.select(b, c, sf, old2)
                }
                // Negative 10: Float-to-int cast `FpToSi` (out-of-range poison hazard) -> keep `s1`.
                10 => {
                    let s1 = s.m.select(b, c, x, old1);
                    let ci = s.m.cast(b, Cast::FpToSi, s1, i32t);
                    let cf = s.m.cast(b, Cast::Bitcast, ci, f32t);
                    s.m.select(b, c, cf, old2)
                }
                // Negative 11: Stronger inner predicate `c2 = c & p` under weaker
                // outer `select(c, inner, old2)`. When `c=true, p=false`, `out`
                // observes `inner`'s false arm `old1`, so `inner` must NOT be
                // replaced with `x`.
                _ => {
                    let inner = s.m.select(b, c2, x, old1);
                    s.m.select(b, c, inner, old2)
                }
            };
            let _ = s.op(
                b,
                "rawBufferStore.f32",
                Attr::NoUnwind,
                s.t.void,
                140,
                &[u, k0, iu, out, fu, fu, fu, m1, k4],
            );
            s.m.terminate(b, Term::Ret);
            s.m.optimise(passes);
            s.m
                .blocks
                .iter()
                .flat_map(|blk| &blk.body)
                .filter(|&&id| matches!(s.m.insts[id as usize].op, Op::Select(..)))
                .count()
        };

        assert_eq!(run_case(FOLD | DEAD, 0), 1, "3-step chain must drop 2 inner masked selects");
        assert_eq!(run_case(FOLD | DEAD, 1), 1, "conjunction sub-condition c2 = c & p must drop inner select");
        assert_eq!(run_case(FOLD | DEAD, 2), 2, "boolean and(c, cmp(s1)) is not a poison barrier and must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 3), 2, "DerivCoarseX (quad cross-lane) must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 4), 2, "Phi across blocks must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 5), 2, "WaveReadLaneFirst must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 6), 2, "rawBufferLoad address must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 7), 2, "false-arm escape must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 8), 2, "integer UDiv must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 9), 2, "dynamic shift must preserve inner select");
        assert_eq!(run_case(FOLD | DEAD, 10), 2, "FpToSi must preserve inner select");
        assert_eq!(
            run_case(FOLD | DEAD, 11),
            2,
            "stronger inner select(c & p, x, old1) under weaker outer select(c, inner, old2) must be preserved"
        );
        assert_eq!(run_case(DEAD, 0), 3, "optimise without FOLD must leave masked selects untouched");
    }

    #[test]
    fn elide_masked_selects_linear_work_on_long_chains() {
        use crate::emit::shader::Shader;

        // 1) Interleaved 2N select chain (`c0..c(N-1), c0..c(N-1)`), where each
        //    select consumes the previous select on its true arm and only the
        //    final result escapes. Without a per-block walk budget, each of the
        //    N predicates walks >= N nodes back to its earlier select -> O(N^2).
        let run_interleaved = |n: usize| -> (ElideSelectStats, usize, Vec<u8>) {
            let mut s = Shader::new(true);
            let i32t = s.t.i32;
            let f32t = s.t.f32;
            let b = s.entry;
            let k0 = s.m.i32(0);
            let k4 = s.m.i32(4);
            let m1 = s.m.i8(1);
            let m15 = s.m.i8(15);
            let iu = s.m.undef(i32t);
            let fu = s.m.undef(f32t);
            let h_in = s.root_srv_handle(0);
            let u = s.root_uav_handle(0);
            let r = s.op(
                b,
                "rawBufferLoad.f32",
                Attr::ReadOnly,
                s.t.res_ret,
                139,
                &[h_in, k0, iu, m15, k4],
            );
            let mut cur = s.m.extract(b, r, 0);
            let fallback = s.m.extract(b, r, 1);
            let xf = s.m.extract(b, r, 2);
            let xi = s.m.cast(b, Cast::Bitcast, xf, i32t);

            let mut conds = Vec::with_capacity(n);
            for i in 0..n {
                let ki = s.m.i32(i as u32);
                conds.push(s.m.cmp(b, pred::NE, xi, ki));
            }
            let mut first_half = Vec::with_capacity(n);
            for &c in &conds {
                cur = s.m.select(b, c, cur, fallback);
                first_half.push(cur);
            }
            let mut second_half = Vec::with_capacity(n);
            for &c in &conds {
                cur = s.m.select(b, c, cur, fallback);
                second_half.push(cur);
            }
            let _ = s.op(
                b,
                "rawBufferStore.f32",
                Attr::NoUnwind,
                s.t.void,
                140,
                &[u, k0, iu, cur, fu, fu, fu, m1, k4],
            );
            s.m.terminate(b, Term::Ret);

            // Snapshot original operands of all selects so we verify that once
            // budget is exhausted at some predicate `k`, `first_half[k]` and
            // every subsequent predicate keep their original operands intact.
            let select_args = |m: &Module, id: usize| -> (V, V, V) {
                match m.insts[id].op {
                    Op::Select(c, t, f) => (c, t, f),
                    _ => unreachable!(),
                }
            };
            let first_ids: Vec<usize> = first_half
                .iter()
                .map(|&v| match v {
                    V::Inst(id) => id as usize,
                    _ => unreachable!(),
                })
                .collect();
            let orig_first: Vec<(V, V, V)> = first_ids
                .iter()
                .map(|&id| select_args(&s.m, id))
                .collect();
            let tail_snapshot: Vec<(usize, (V, V, V))> = second_half[n - 8..]
                .iter()
                .map(|&v| {
                    let V::Inst(id) = v else { unreachable!() };
                    (id as usize, select_args(&s.m, id as usize))
                })
                .collect();

            let stats = s.m.elide_masked_selects_inner();
            // Every predicate past the exhausted point must keep its select
            // unreplaced (so the next select in `first_half` still references
            // its original `t` operand) and the tail selects must stay intact.
            let mut saw_unreplaced = false;
            for idx in 0..n - 1 {
                let next_id = first_ids[idx + 1];
                let expected_t = first_half[idx];
                let next_still_uses_cur = select_args(&s.m, next_id).1 == expected_t;
                if next_still_uses_cur {
                    saw_unreplaced = true;
                } else {
                    assert!(
                        !saw_unreplaced,
                        "predicate {idx} after budget exhaustion must not be rewritten"
                    );
                }
            }
            assert!(saw_unreplaced, "exhausted chain must leave a suffix of selects unreplaced");
            for idx in (n - 8)..n {
                assert_eq!(
                    select_args(&s.m, first_ids[idx]), orig_first[idx],
                    "budget-exhausted first-half select {idx} must keep original operands"
                );
            }
            for &(id, orig_args) in &tail_snapshot {
                assert_eq!(
                    select_args(&s.m, id), orig_args,
                    "budget-exhausted second-half select must keep original operands"
                );
            }
            s.m.drop_dead();
            let remaining_selects = s
                .m
                .blocks
                .iter()
                .flat_map(|blk| &blk.body)
                .filter(|&&id| matches!(s.m.insts[id as usize].op, Op::Select(..)))
                .count();
            // Full pipeline must remain bounded and emit bitcode with valid magic.
            s.m.optimise(ALL);
            s.m.single_latches();
            let bc = s.m.write();
            (stats, remaining_selects, bc)
        };

        let (st_i128, rem_i128, _) = run_interleaved(128);
        let (st_i256, rem_i256, _) = run_interleaved(256);
        let (st_i512, rem_i512, bc_i512) = run_interleaved(512);
        assert_eq!(st_i128.budget_exhausted_blocks, 1, "N=128 interleaved chain must hit per-block walk budget");
        assert_eq!(st_i256.budget_exhausted_blocks, 1, "N=256 interleaved chain must hit per-block walk budget");
        assert_eq!(st_i512.budget_exhausted_blocks, 1, "N=512 interleaved chain must hit per-block walk budget");
        // Doubling N must scale walk_steps linearly (~2x), never quadratically (~4x).
        assert!(
            st_i256.walk_steps * 10 <= st_i128.walk_steps * 22,
            "interleaved walk_steps grew super-linearly from 128 to 256: {} -> {}",
            st_i128.walk_steps,
            st_i256.walk_steps,
        );
        assert!(
            st_i512.walk_steps * 10 <= st_i256.walk_steps * 22,
            "interleaved walk_steps grew super-linearly from 256 to 512: {} -> {}",
            st_i256.walk_steps,
            st_i512.walk_steps,
        );
        // When the walk budget is exhausted, remaining selects must stay intact.
        assert!(rem_i128 > 128 && rem_i256 > 256 && rem_i512 > 512);
        assert!(bc_i512.starts_with(b"BC\xC0\xDE"));

        // 2) Monotonically strengthening predicate chain (`c[i+1] = c[i] & p[i]`),
        //    where every select except the final sink is replaced in one round.
        //    Path-compressed resolution must take exactly 1 step per replacement
        //    (O(N), not O(N^2)) and collapse the entire chain to 1 sink select.
        let run_strengthening = |n: usize| -> (ElideSelectStats, usize, Vec<u8>) {
            let mut s = Shader::new(true);
            let i32t = s.t.i32;
            let f32t = s.t.f32;
            let b = s.entry;
            let k0 = s.m.i32(0);
            let k4 = s.m.i32(4);
            let m1 = s.m.i8(1);
            let m15 = s.m.i8(15);
            let iu = s.m.undef(i32t);
            let fu = s.m.undef(f32t);
            let h_in = s.root_srv_handle(0);
            let u = s.root_uav_handle(0);
            let r = s.op(
                b,
                "rawBufferLoad.f32",
                Attr::ReadOnly,
                s.t.res_ret,
                139,
                &[h_in, k0, iu, m15, k4],
            );
            let init = s.m.extract(b, r, 0);
            let fallback = s.m.extract(b, r, 1);
            let xf = s.m.extract(b, r, 2);
            let xi = s.m.cast(b, Cast::Bitcast, xf, i32t);

            let mut cond = s.m.cmp(b, pred::NE, xi, k0);
            let mut cur = s.m.select(b, cond, init, fallback);
            for i in 1..n {
                let ki = s.m.i32(i as u32);
                let p = s.m.cmp(b, pred::NE, xi, ki);
                cond = s.m.bin(b, Bin::And, cond, p);
                cur = s.m.select(b, cond, cur, fallback);
            }
            let _ = s.op(
                b,
                "rawBufferStore.f32",
                Attr::NoUnwind,
                s.t.void,
                140,
                &[u, k0, iu, cur, fu, fu, fu, m1, k4],
            );
            s.m.terminate(b, Term::Ret);

            let stats = s.m.elide_masked_selects_inner();
            s.m.drop_dead();
            let remaining_selects = s
                .m
                .blocks
                .iter()
                .flat_map(|blk| &blk.body)
                .filter(|&&id| matches!(s.m.insts[id as usize].op, Op::Select(..)))
                .count();
            // Final surviving select must read `init` directly on its true arm.
            let sink = s
                .m
                .blocks
                .iter()
                .rev()
                .flat_map(|blk| blk.body.iter().rev())
                .find_map(|&id| match s.m.insts[id as usize].op {
                    Op::Select(_, t, _) => Some(t),
                    _ => None,
                })
                .expect("final sink select must remain");
            assert_eq!(sink, init, "flattened replacement chain must point directly to initial value");
            s.m.single_latches();
            let bc = s.m.write();
            (stats, remaining_selects, bc)
        };

        let (st_s128, rem_s128, _) = run_strengthening(128);
        let (st_s256, rem_s256, _) = run_strengthening(256);
        let (st_s512, rem_s512, bc_s512) = run_strengthening(512);
        assert_eq!(rem_s128, 1);
        assert_eq!(rem_s256, 1);
        assert_eq!(rem_s512, 1);
        assert_eq!(st_s128.budget_exhausted_blocks, 0);
        assert_eq!(st_s256.budget_exhausted_blocks, 0);
        assert_eq!(st_s512.budget_exhausted_blocks, 0);
        // Each replacement entry is traversed at most once during path compression.
        assert_eq!(st_s128.resolve_steps, 127);
        assert_eq!(st_s256.resolve_steps, 255);
        assert_eq!(st_s512.resolve_steps, 511);
        assert!(
            st_s256.walk_steps * 10 <= st_s128.walk_steps * 22,
            "strengthening walk_steps grew super-linearly from 128 to 256: {} -> {}",
            st_s128.walk_steps,
            st_s256.walk_steps,
        );
        assert!(
            st_s512.walk_steps * 10 <= st_s256.walk_steps * 22,
            "strengthening walk_steps grew super-linearly from 256 to 512: {} -> {}",
            st_s256.walk_steps,
            st_s512.walk_steps,
        );
        assert!(bc_s512.starts_with(b"BC\xC0\xDE"));

        // 3) Multi-block chain with N entry-defined predicates and 1 select per
        //    block across N reachable blocks. With flat instruction-indexed
        //    per-block grouping (zero hashing), no hash-bucket collision path
        //    exists and no walks are even triggered.
        let run_multi_block = |n: usize| -> ElideSelectStats {
            let mut s = Shader::new(true);
            let i32t = s.t.i32;
            let f32t = s.t.f32;
            let entry = s.entry;
            let k0 = s.m.i32(0);
            let k4 = s.m.i32(4);
            let m1 = s.m.i8(1);
            let m15 = s.m.i8(15);
            let iu = s.m.undef(i32t);
            let fu = s.m.undef(f32t);
            let h_in = s.root_srv_handle(0);
            let u = s.root_uav_handle(0);
            let r = s.op(
                entry,
                "rawBufferLoad.f32",
                Attr::ReadOnly,
                s.t.res_ret,
                139,
                &[h_in, k0, iu, m15, k4],
            );
            let mut cur = s.m.extract(entry, r, 0);
            let fallback = s.m.extract(entry, r, 1);
            let xf = s.m.extract(entry, r, 2);
            let xi = s.m.cast(entry, Cast::Bitcast, xf, i32t);
            let mut conds = Vec::with_capacity(n);
            for i in 0..n {
                let ki = s.m.i32(i as u32);
                conds.push(s.m.cmp(entry, pred::NE, xi, ki));
            }
            let mut prev_blk = entry;
            for &c in &conds {
                let blk = s.m.new_block();
                s.m.terminate(prev_blk, Term::Br(blk));
                cur = s.m.select(blk, c, cur, fallback);
                prev_blk = blk;
            }
            let _ = s.op(
                prev_blk,
                "rawBufferStore.f32",
                Attr::NoUnwind,
                s.t.void,
                140,
                &[u, k0, iu, cur, fu, fu, fu, m1, k4],
            );
            s.m.terminate(prev_blk, Term::Ret);
            s.m.elide_masked_selects_inner()
        };
        let st_mb512 = run_multi_block(512);
        assert!(!st_mb512.changed);
        assert_eq!(st_mb512.walk_steps, 0);
        assert_eq!(st_mb512.resolve_steps, 0);
        assert_eq!(st_mb512.budget_exhausted_blocks, 0);
    }

    #[test]
    #[ignore = "release microbenchmark"]
    fn benchmark_bitcode_opt_and_write() {
        use std::hint::black_box;
        use std::time::Instant;

        // 1) Print combined digest of 50 seeded modules (for cross-branch bit-exact checks).
        let mut digest = blake3::Hasher::new();
        for seed in 0..50u64 {
            let mut m = build_random_module(seed);
            m.optimise(ALL);
            let u = m.usage();
            m.single_latches();
            let bytes = m.write();
            digest.update(&[
                u8::from(u.wave_ops),
                u8::from(u.int64),
                u8::from(u.typed_uav_loads),
                u8::from(u.heap_views),
                u8::from(u.heap_samplers),
                u8::from(u.atomic64),
            ]);
            digest.update(&(bytes.len() as u64).to_le_bytes());
            digest.update(&bytes);
        }
        println!("50-module blake3={}", digest.finalize().to_hex());

        // 2) Benchmark building + optimising + writing 2,000 complex modules.
        let t0 = Instant::now();
        let mut total_bytes = 0usize;
        for seed in 0..2_000u64 {
            let mut m = build_random_module(seed);
            m.optimise(ALL);
            let _ = black_box(m.usage());
            m.single_latches();
            total_bytes += black_box(m.write()).len();
        }
        let elapsed_mod = t0.elapsed();

        // 3) Benchmark large single-shader lowering + opt + write (200 shaders × 400 loop steps).
        let mut big_digest = blake3::Hasher::new();
        let t1 = Instant::now();
        let mut big_bytes = 0usize;
        for k in 0..200u32 {
            let mut s = crate::emit::shader::Shader::new(false);
            s.threads = Some([64, 1, 1]);
            let b = s.entry;
            let h_srv = s.root_srv_handle(0);
            let h_uav = s.root_uav_handle(1);
            let undef = s.m.undef(s.t.i32);
            let mask = s.m.i8(15);
            let four = s.m.i32(4);
            let mut acc = s.m.i32(k);
            for step in 0..400u32 {
                let off = s.m.i32((step % 32) * 4);
                let r = s.op(b, "rawBufferLoad.i32", Attr::ReadOnly, s.t.res_ret, 139, &[h_srv, off, undef, mask, four]);
                let v0 = s.m.extract(b, r, 0);
                let v1 = s.m.extract(b, r, 1);
                let m0 = s.op(b, "binary.i32", Attr::ReadNone, s.t.i32, 40, &[v0, v1]);
                let m1 = s.op(b, "binary.i32", Attr::ReadNone, s.t.i32, 40, &[v0, v1]);
                let sum = s.m.bin(b, Bin::Add, m0, m1);
                acc = s.m.bin(b, Bin::Xor, acc, sum);
            }
            let out_off = s.m.i32(0);
            s.op(b, "rawBufferStore.i32", Attr::NoUnwind, s.t.void, 140, &[h_uav, out_off, undef, acc, acc, acc, acc, mask, four]);
            s.m.terminate(b, Term::Ret);
            let dxil = black_box(s.finish());
            if k < 4 {
                big_digest.update(&dxil);
            }
            big_bytes += dxil.len();
        }
        let elapsed_big = t1.elapsed();
        println!("large-shader blake3={}", big_digest.finalize().to_hex());

        println!(
            "2000 complex modules (build+opt+usage+write): {:.2}ms ({total_bytes} bytes)",
            elapsed_mod.as_secs_f64() * 1e3
        );
        println!(
            "200 large shaders (Shader::op+opt+write+md5): {:.2}ms ({big_bytes} bytes)",
            elapsed_big.as_secs_f64() * 1e3
        );
    }

    /// Two equal indices, one for a handle marked non-uniform and one for a handle that is
    /// not (when `second_non_uniform` is false): the index arguments of the two handles after
    /// [`REUSE`].
    fn handle_indices(second_non_uniform: bool) -> (V, V) {
        let mut m = Module::default();
        let (i32t, void) = (m.int(32), m.void());
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let tid_ty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(tid_ty);
        let tid = m.function("dx.op.threadIdInGroup.i32", tid_ty, Some(Attr::ReadNone), false);
        let bool_t = m.int(1);
        let heap_ty = m.func_ty(i32t, vec![i32t, i32t, bool_t, bool_t]);
        m.ptr(heap_ty);
        let heap = m.function("dx.op.createHandleFromHeap", heap_ty, Some(Attr::ReadNone), false);
        let sink_ty = m.func_ty(void, vec![i32t, i32t, i32t]);
        m.ptr(sink_ty);
        let sink = m.function("dx.op.sink", sink_ty, Some(Attr::NoUnwind), false);
        let b = m.new_block();
        let (k95, k0, k1, k218) = (m.i32(95), m.i32(0), m.i32(1), m.i32(218));
        let (no, yes) = (m.bool(false), m.bool(true));
        let lane = m.call(b, tid, vec![k95, k0]);
        let a = m.bin(b, Bin::Add, lane, k1);
        let first = m.call(b, heap, vec![k218, a, no, yes]);
        let again = m.bin(b, Bin::Add, lane, k1);
        let flag = m.bool(second_non_uniform);
        let second = m.call(b, heap, vec![k218, again, no, flag]);
        m.call(b, sink, vec![k0, first, second]);
        m.terminate(b, Term::Ret);
        m.optimise(REUSE);
        let index = |m: &Module, h: V| {
            let V::Inst(i) = h else { panic!() };
            let Op::Call(_, args) = &m.insts[i as usize].op else { panic!() };
            args[1]
        };
        (index(&m, first), index(&m, second))
    }

    /// The index of each of three heap handles made from one value computed three times, the
    /// handles' non-uniform marks `flags`, after [`REUSE`].
    fn three_handle_indices(flags: [bool; 3]) -> [V; 3] {
        let mut m = Module::default();
        let (i32t, void) = (m.int(32), m.void());
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let tid_ty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(tid_ty);
        let tid = m.function("dx.op.threadIdInGroup.i32", tid_ty, Some(Attr::ReadNone), false);
        let bool_t = m.int(1);
        let heap_ty = m.func_ty(i32t, vec![i32t, i32t, bool_t, bool_t]);
        m.ptr(heap_ty);
        let heap = m.function("dx.op.createHandleFromHeap", heap_ty, Some(Attr::ReadNone), false);
        let sink_ty = m.func_ty(void, vec![i32t, i32t, i32t, i32t]);
        m.ptr(sink_ty);
        let sink = m.function("dx.op.sink", sink_ty, Some(Attr::NoUnwind), false);
        let b = m.new_block();
        let (k95, k0, k1, k218) = (m.i32(95), m.i32(0), m.i32(1), m.i32(218));
        let no = m.bool(false);
        let lane = m.call(b, tid, vec![k95, k0]);
        let mut handles = Vec::new();
        for flag in flags {
            let index = m.bin(b, Bin::Add, lane, k1);
            let flag = m.bool(flag);
            handles.push(m.call(b, heap, vec![k218, index, no, flag]));
        }
        m.call(b, sink, vec![k0, handles[0], handles[1], handles[2]]);
        m.terminate(b, Term::Ret);
        m.optimise(REUSE);
        let index = |m: &Module, h: V| {
            let V::Inst(i) = h else { panic!() };
            let Op::Call(_, args) = &m.insts[i as usize].op else { panic!() };
            args[1]
        };
        [index(&m, handles[0]), index(&m, handles[1]), index(&m, handles[2])]
    }

    #[test]
    fn indices_of_one_kind_still_merge_after_one_of_the_other_kind() {
        // Uniform, then two non-uniform: the two non-uniform indices are one value, apart from
        // the uniform one (not one value each).
        let [u, n1, n2] = three_handle_indices([false, true, true]);
        assert_ne!(u, n1);
        assert_eq!(n1, n2);
        // The other way round.
        let [n, u1, u2] = three_handle_indices([true, false, false]);
        assert_ne!(n, u1);
        assert_eq!(u1, u2);
        // All of one kind: one value.
        let [a, b, c] = three_handle_indices([true, true, true]);
        assert!(a == b && b == c);
    }

    #[test]
    fn the_index_of_a_non_uniform_heap_handle_is_kept_apart_from_an_equal_uniform_one() {
        // A size query's handle and the loads' handle of one buffer (amdxc64 crash).
        let (a, b) = handle_indices(false);
        assert_ne!(a, b);
        // Of one kind: merged as before.
        let (a, b) = handle_indices(true);
        assert_eq!(a, b);
    }

    /// A module with a `main` entry block and a reading and a writing `dx.op` call
    /// (the test helper of larpcity #3758, without its passes).
    struct Kit {
        m: Module,
        b: usize,
        reads: V,
        writes: V,
    }

    fn kit() -> Kit {
        let mut m = Module::default();
        let i32t = m.int(32);
        let void = m.void();
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(fty);
        let reads = m.function("dx.op.bufferLoad.i32", fty, Some(Attr::ReadOnly), false);
        let writes = m.function("dx.op.bufferStore.i32", fty, Some(Attr::NoUnwind), false);
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let b = m.new_block();
        Kit {
            m,
            b,
            reads,
            writes,
        }
    }

    #[test]
    fn retype_float_phis_eliminates_loop_bitcasts_preserves_bits_and_validates() {
        // 1. Unit IR: i32 PHI carrying Bitcast(f32 -> i32), -0.0, denormal, and qNaN retypes to f32.
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let (k0, k1, k_nzero, k_denorm, k_nan) = (
            k.m.i32(0),
            k.m.i32(1),
            k.m.i32(0x8000_0000),
            k.m.i32(0x0000_0001),
            k.m.i32(0x7fc0_0001),
        );
        let init_bits = k.m.call(k.b, k.reads, vec![k0, k0]);
        let pick_nan = k.m.cmp(k.b, pred::EQ, init_bits, k0);
        let pick_denorm = k.m.cmp(k.b, pred::EQ, init_bits, k1);
        let br_nan = k.m.new_block();
        let br_other = k.m.new_block();
        let br_denorm = k.m.new_block();
        let br_nzero = k.m.new_block();
        let head = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(pick_nan, br_nan, br_other));
        k.m.terminate(br_other, Term::CondBr(pick_denorm, br_denorm, br_nzero));
        k.m.terminate(br_nan, Term::Br(head));
        k.m.terminate(br_denorm, Term::Br(head));
        k.m.terminate(br_nzero, Term::Br(head));

        let idx = k.m.phi(head, i32t);
        let f_phi = k.m.phi(head, i32t);
        let f_val = k.m.cast(head, Cast::Bitcast, f_phi, f32t);
        let one_f = k.m.f32(1.0f32.to_bits());
        let f_next = k.m.bin(head, Bin::Add, f_val, one_f);
        let f_next_i = k.m.cast(head, Cast::Bitcast, f_next, i32t);
        let next_idx = k.m.bin(head, Bin::Add, idx, k1);
        let more = k.m.cmp(head, pred::IULT, next_idx, k1);
        k.m.terminate(head, Term::CondBr(more, head, exit));
        k.m.set_phi(
            idx,
            vec![(k0, br_nan), (k0, br_denorm), (k0, br_nzero), (next_idx, head)],
        );
        k.m.set_phi(
            f_phi,
            vec![
                (k_nan, br_nan),
                (k_denorm, br_denorm),
                (k_nzero, br_nzero),
                (f_next_i, head),
            ],
        );

        let f_exit = k.m.cast(exit, Cast::Bitcast, f_phi, f32t);
        let f_exit_scaled = k.m.bin(exit, Bin::Add, f_exit, one_f);
        let f_exit_int = k.m.cast(exit, Cast::FpToSi, f_exit_scaled, i32t);
        let out_mix = k.m.bin(exit, Bin::Add, f_exit_int, idx);
        k.m.call(exit, k.writes, vec![k0, out_mix]);
        k.m.terminate(exit, Term::Ret);

        k.m.optimise(FOLD | DEAD);
        let V::Inst(idx_id) = idx else { unreachable!() };
        let V::Inst(f_phi_id) = f_phi else { unreachable!() };
        assert_eq!(k.m.insts[idx_id as usize].ty, i32t, "integer induction phi stays i32");
        assert_eq!(k.m.insts[f_phi_id as usize].ty, f32t, "float loop phi must retype to f32");
        let Op::Phi(inc) = &k.m.insts[f_phi_id as usize].op else {
            panic!()
        };
        let has_bits = |bits: u32| {
            inc.iter().any(|&(v, _)| match v {
                V::Const(c) => matches!(k.m.consts[c as usize].1, Const::Float(b) if b == bits),
                _ => false,
            })
        };
        assert!(has_bits(0x7fc0_0001), "qNaN payload bit pattern must be preserved");
        assert!(has_bits(0x0000_0001), "denormal bit pattern must be preserved");
        assert!(has_bits(0x8000_0000), "-0.0 bit pattern must be preserved");
        assert!(inc.iter().any(|&(v, _)| v == f_next), "backedge must take f_next directly");

        // 2. Real Shader container validated by dxil.dll.
        let mut s = crate::emit::shader::Shader::new(false);
        s.threads = Some([1, 1, 1]);
        s.user_data = 1;
        let ud = s.user_data_handle();
        let (e, si32, sf32) = (s.entry, s.t.i32, s.t.f32);
        let cbuf_ret = s.m.named_struct("dx.types.CBufRet.f32", vec![sf32; 4]);
        let (sk0, sk1, sk4) = (s.m.i32(0), s.m.i32(1), s.m.i32(4));
        let seed_cb = s.op(e, "cbufferLoadLegacy.f32", Attr::ReadOnly, cbuf_ret, 59, &[ud, sk0]);
        let seed_f = s.m.extract(e, seed_cb, 0);
        let seed_f_i = s.m.cast(e, Cast::Bitcast, seed_f, si32);
        let head_b = s.m.new_block();
        let exit_b = s.m.new_block();
        s.m.terminate(e, Term::Br(head_b));
        let i_phi = s.m.phi(head_b, si32);
        let acc_i_phi = s.m.phi(head_b, si32);
        let acc_f = s.m.cast(head_b, Cast::Bitcast, acc_i_phi, sf32);
        let half_f = s.m.f32(0.5f32.to_bits());
        let acc_next_f = s.m.bin(head_b, Bin::Add, acc_f, half_f);
        let acc_next_i = s.m.cast(head_b, Cast::Bitcast, acc_next_f, si32);
        let i_next = s.m.bin(head_b, Bin::Add, i_phi, sk1);
        let cont = s.m.cmp(head_b, pred::IULT, i_next, sk4);
        s.m.terminate(head_b, Term::CondBr(cont, head_b, exit_b));
        s.m.set_phi(i_phi, vec![(sk0, e), (i_next, head_b)]);
        s.m.set_phi(acc_i_phi, vec![(seed_f_i, e), (acc_next_i, head_b)]);
        let final_f = s.m.cast(exit_b, Cast::Bitcast, acc_i_phi, sf32);
        let uav = s.heap_handle(exit_b, sk0, false, false, (11 | 0x1000, 0));
        let undef_f = s.m.undef(sf32);
        let undef = s.m.undef(si32);
        let mask1 = k_mask(&mut s.m);
        s.op(
            exit_b,
            "rawBufferStore.f32",
            Attr::NoUnwind,
            s.t.void,
            140,
            &[uav, sk0, undef, final_f, undef_f, undef_f, undef_f, mask1, sk4],
        );
        s.m.terminate(exit_b, Term::Ret);

        let V::Inst(acc_phi_id) = acc_i_phi else { unreachable!() };
        s.m.optimise(ALL);
        assert_eq!(s.m.insts[acc_phi_id as usize].ty, sf32);
        let mut dxil = s.finish();
        #[cfg(windows)]
        if let Some(path) = crate::emit::validator::Validator::default_path() {
            let mut v = crate::emit::validator::Validator::load(Some(&path))
                .expect("Windows SDK dxil.dll validator should load");
            v.validate(&mut dxil).unwrap();
        }
    }

    fn k_mask(m: &mut Module) -> V {
        m.i8(1)
    }

    #[test]
    fn retype_float_phis_rejects_signaling_nan_bits() {
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let (k0, k1, k_snan, k_inf) = (
            k.m.i32(0),
            k.m.i32(1),
            k.m.i32(0x7f80_0001),
            k.m.i32(0x7f80_0000),
        );
        let sel_in = k.m.call(k.b, k.reads, vec![k0, k0]);
        let cond = k.m.cmp(k.b, pred::EQ, sel_in, k0);
        let (br_a, br_b, head, exit) = (
            k.m.new_block(),
            k.m.new_block(),
            k.m.new_block(),
            k.m.new_block(),
        );
        k.m.terminate(k.b, Term::CondBr(cond, br_a, br_b));
        k.m.terminate(br_a, Term::Br(head));
        k.m.terminate(br_b, Term::Br(head));

        let idx = k.m.phi(head, i32t);
        let snan_phi = k.m.phi(head, i32t);
        let inf_phi = k.m.phi(head, i32t);
        let one_f = k.m.f32(1.0f32.to_bits());
        let snan_f = k.m.cast(head, Cast::Bitcast, snan_phi, f32t);
        let snan_next = k.m.bin(head, Bin::Add, snan_f, one_f);
        let snan_next_i = k.m.cast(head, Cast::Bitcast, snan_next, i32t);
        let inf_f = k.m.cast(head, Cast::Bitcast, inf_phi, f32t);
        let inf_next = k.m.bin(head, Bin::Add, inf_f, one_f);
        let inf_next_i = k.m.cast(head, Cast::Bitcast, inf_next, i32t);
        let next_idx = k.m.bin(head, Bin::Add, idx, k1);
        let more = k.m.cmp(head, pred::IULT, next_idx, k1);
        k.m.terminate(head, Term::CondBr(more, head, exit));
        k.m.set_phi(idx, vec![(k0, br_a), (k0, br_b), (next_idx, head)]);
        k.m.set_phi(
            snan_phi,
            vec![(k_snan, br_a), (k_inf, br_b), (snan_next_i, head)],
        );
        k.m.set_phi(
            inf_phi,
            vec![(k_inf, br_a), (k_inf, br_b), (inf_next_i, head)],
        );

        let snan_out = k.m.cast(exit, Cast::Bitcast, snan_phi, f32t);
        let inf_out = k.m.cast(exit, Cast::Bitcast, inf_phi, f32t);
        let sum_f = k.m.bin(exit, Bin::Add, snan_out, inf_out);
        let sum_i = k.m.cast(exit, Cast::FpToUi, sum_f, i32t);
        k.m.call(exit, k.writes, vec![k0, sum_i]);
        k.m.terminate(exit, Term::Ret);

        k.m.optimise(FOLD | DEAD);
        let V::Inst(snan_id) = snan_phi else { unreachable!() };
        let V::Inst(inf_id) = inf_phi else { unreachable!() };
        assert_eq!(k.m.insts[snan_id as usize].ty, i32t, "sNaN incoming phi must remain i32");
        assert_eq!(k.m.insts[inf_id as usize].ty, f32t, "Inf incoming phi may retype to f32");
        k.m.write();
    }

    #[test]
    fn retype_float_phis_prunes_candidates_feeding_unretyped_cyclic_i32_phi() {
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let init_bits = k.m.call(k.b, k.reads, vec![k0, k0]);
        let init_f = k.m.cast(k.b, Cast::Bitcast, init_bits, f32t);
        let init_i = k.m.cast(k.b, Cast::Bitcast, init_f, i32t);

        let loop1 = k.m.new_block();
        let loop2 = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::Br(loop1));

        let idx = k.m.phi(loop1, i32t);
        let p = k.m.phi(loop1, i32t);
        let s = k.m.phi(loop1, i32t);
        let p_f = k.m.cast(loop1, Cast::Bitcast, p, f32t);
        let one_f = k.m.f32(1.0f32.to_bits());
        let p_next_f = k.m.bin(loop1, Bin::Add, p_f, one_f);
        let p_next_i = k.m.cast(loop1, Cast::Bitcast, p_next_f, i32t);
        let next_idx = k.m.bin(loop1, Bin::Add, idx, k1);
        let more1 = k.m.cmp(loop1, pred::IULT, next_idx, k1);
        k.m.terminate(loop1, Term::CondBr(more1, loop1, loop2));
        k.m.set_phi(idx, vec![(k0, k.b), (next_idx, loop1)]);
        k.m.set_phi(p, vec![(init_i, k.b), (p_next_i, loop1)]);
        k.m.set_phi(s, vec![(init_i, k.b), (p, loop1)]);

        // Cyclic `i32` consumer PHI `q` never reaches a bitcast user, so it stays `i32`.
        // `p` feeds `q`, and `s` consumes `p`; both must be pruned so no dangling `f32`
        // edge enters `q` and no unresolved `s` input remains.
        let q = k.m.phi(loop2, i32t);
        let more2 = k.m.cmp(loop2, pred::IULT, init_bits, k1);
        k.m.set_phi(q, vec![(p, loop1), (q, loop2)]);
        k.m.terminate(loop2, Term::CondBr(more2, loop2, exit));

        let p_out = k.m.cast(exit, Cast::Bitcast, p, f32t);
        let s_out = k.m.cast(exit, Cast::Bitcast, s, f32t);
        let sum_f = k.m.bin(exit, Bin::Add, p_out, s_out);
        let sum_i = k.m.cast(exit, Cast::FpToSi, sum_f, i32t);
        k.m.call(exit, k.writes, vec![k0, sum_i]);
        k.m.terminate(exit, Term::Ret);

        assert!(!k.m.retype_float_phis());
        for phi_v in [p, s, q] {
            let V::Inst(id) = phi_v else { unreachable!() };
            let phi_ty = k.m.insts[id as usize].ty;
            assert_eq!(phi_ty, i32t, "PHI {id} must stay i32");
            let Op::Phi(inc) = &k.m.insts[id as usize].op else {
                panic!()
            };
            for &(v, _) in inc {
                assert_eq!(
                    k.m.type_of(v),
                    phi_ty,
                    "PHI {id} incoming {v:?} must match PHI type"
                );
            }
        }
        k.m.write();
    }

    #[test]
    fn retype_float_phis_rejects_negative_and_max_payload_snan() {
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let (k0, k1, one_f) = (k.m.i32(0), k.m.i32(1), k.m.f32(1.0f32.to_bits()));
        let (k_nsnan, k_msnan, k_qnan, k_ninf, k_ndenorm) = (
            k.m.i32(0xff80_0001),
            k.m.i32(0x7fbf_ffff),
            k.m.i32(0xffc0_0001),
            k.m.i32(0xff80_0000),
            k.m.i32(0x8000_0001),
        );
        let sel = k.m.call(k.b, k.reads, vec![k0, k0]);
        let c1 = k.m.cmp(k.b, pred::EQ, sel, k0);
        let b1 = k.m.new_block();
        let b2 = k.m.new_block();
        let head = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(c1, b1, b2));
        k.m.terminate(b1, Term::Br(head));
        k.m.terminate(b2, Term::Br(head));

        let idx = k.m.phi(head, i32t);
        let next_idx = k.m.bin(head, Bin::Add, idx, k1);
        let more = k.m.cmp(head, pred::IULT, next_idx, k1);
        k.m.set_phi(idx, vec![(k0, b1), (k0, b2), (next_idx, head)]);

        let make_loop_phi = |m: &mut Module, init_a: V, init_b: V| {
            let p = m.phi(head, i32t);
            let pf = m.cast(head, Cast::Bitcast, p, f32t);
            let next_f = m.bin(head, Bin::Add, pf, one_f);
            let next_i = m.cast(head, Cast::Bitcast, next_f, i32t);
            m.set_phi(p, vec![(init_a, b1), (init_b, b2), (next_i, head)]);
            (p, m.cast(exit, Cast::Bitcast, p, f32t))
        };

        let (p_nsnan, u_nsnan) = make_loop_phi(&mut k.m, k_nsnan, k_ninf);
        let (p_msnan, u_msnan) = make_loop_phi(&mut k.m, k_msnan, k_ninf);
        let (p_ok, u_ok) = make_loop_phi(&mut k.m, k_qnan, k_ninf);
        let (p_nd, u_nd) = make_loop_phi(&mut k.m, k_ndenorm, k_qnan);
        k.m.terminate(head, Term::CondBr(more, head, exit));

        let s1 = k.m.bin(exit, Bin::Add, u_nsnan, u_msnan);
        let s2 = k.m.bin(exit, Bin::Add, u_ok, u_nd);
        let sum = k.m.bin(exit, Bin::Add, s1, s2);
        let out_i = k.m.cast(exit, Cast::Bitcast, sum, i32t);
        k.m.call(exit, k.writes, vec![k0, out_i]);
        k.m.terminate(exit, Term::Ret);

        assert!(k.m.retype_float_phis());
        let ty_of = |v: V| -> Ty { k.m.type_of(v) };
        assert_eq!(ty_of(p_nsnan), i32t, "negative sNaN 0xff80_0001 must stay i32");
        assert_eq!(ty_of(p_msnan), i32t, "max-payload sNaN 0x7fbf_ffff must stay i32");
        assert_eq!(ty_of(p_ok), f32t, "0xffc0_0001 / 0xff80_0000 must retype to f32");
        assert_eq!(ty_of(p_nd), f32t, "0x8000_0001 / 0xffc0_0001 must retype to f32");

        let float_bits_in_phi = |phi: V| -> Vec<u32> {
            let V::Inst(id) = phi else { unreachable!() };
            let Op::Phi(inc) = &k.m.insts[id as usize].op else {
                panic!()
            };
            inc.iter()
                .filter_map(|&(v, _)| match v {
                    V::Const(c) => match k.m.consts[c as usize].1 {
                        Const::Float(b) => Some(b),
                        _ => None,
                    },
                    _ => None,
                })
                .collect()
        };
        assert_eq!(float_bits_in_phi(p_ok), vec![0xffc0_0001, 0xff80_0000]);
        assert_eq!(float_bits_in_phi(p_nd), vec![0x8000_0001, 0xffc0_0001]);
        k.m.write();
    }

    #[test]
    fn retype_float_phis_swapped_header_phis() {
        let mut results: Vec<[bool; 2]> = Vec::new();
        for p_first in [true, false] {
            let mut k = kit();
            let (i32t, f32t) = (k.m.int(32), k.m.float());
            let (k0, k1) = (k.m.i32(0), k.m.i32(1));
            let ra = k.m.call(k.b, k.reads, vec![k0, k0]);
            let rb = k.m.call(k.b, k.reads, vec![k0, k1]);
            let fa = k.m.cast(k.b, Cast::SiToFp, ra, f32t);
            let fb = k.m.cast(k.b, Cast::SiToFp, rb, f32t);
            let ba = k.m.cast(k.b, Cast::Bitcast, fa, i32t);
            let bb = k.m.cast(k.b, Cast::Bitcast, fb, i32t);
            let l = k.m.new_block();
            let exit = k.m.new_block();
            k.m.terminate(k.b, Term::Br(l));

            let (p, q) = if p_first {
                (k.m.phi(l, i32t), k.m.phi(l, i32t))
            } else {
                let q = k.m.phi(l, i32t);
                let p = k.m.phi(l, i32t);
                (p, q)
            };
            k.m.set_phi(p, vec![(ba, k.b), (q, l)]);
            k.m.set_phi(q, vec![(bb, k.b), (p, l)]);
            let pf = k.m.cast(l, Cast::Bitcast, p, f32t);
            let qf = k.m.cast(l, Cast::Bitcast, q, f32t);
            let cnt = k.m.call(l, k.reads, vec![k1, k0]);
            let cont = k.m.cmp(l, pred::NE, cnt, k0);
            k.m.terminate(l, Term::CondBr(cont, l, exit));
            let sum = k.m.bin(exit, Bin::Add, pf, qf);
            let sum_i = k.m.cast(exit, Cast::Bitcast, sum, i32t);
            k.m.call(exit, k.writes, vec![k0, sum_i]);
            k.m.terminate(exit, Term::Ret);

            assert!(k.m.retype_float_phis());
            for phi in [p, q] {
                let V::Inst(id) = phi else { unreachable!() };
                assert_eq!(k.m.insts[id as usize].ty, f32t);
                let Op::Phi(inc) = &k.m.insts[id as usize].op else {
                    panic!()
                };
                for &(v, _) in inc {
                    assert_eq!(k.m.type_of(v), f32t);
                }
            }
            k.m.write();
            results.push([k.m.type_of(p) == f32t, k.m.type_of(q) == f32t]);
        }
        assert_eq!(results[0], [true, true]);
        assert_eq!(results[0], results[1]);
    }

    #[test]
    fn retype_float_phis_duplicate_pred_entries_stay_identical() {
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let (k0, k_const, k_undef) = (k.m.i32(0), k.m.i32(0x3f80_0000), k.m.undef(i32t));
        let r = k.m.call(k.b, k.reads, vec![k0, k0]);
        let cond = k.m.cmp(k.b, pred::NE, r, k0);
        let h = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(cond, h, h));

        let p_const = k.m.phi(h, i32t);
        let p_undef = k.m.phi(h, i32t);
        k.m.set_phi(p_const, vec![(k_const, k.b), (k_const, k.b)]);
        k.m.set_phi(p_undef, vec![(k_undef, k.b), (k_undef, k.b)]);
        let f1 = k.m.cast(h, Cast::Bitcast, p_const, f32t);
        let f2 = k.m.cast(h, Cast::Bitcast, p_undef, f32t);
        let sum = k.m.bin(h, Bin::Add, f1, f2);
        let sum_i = k.m.cast(h, Cast::Bitcast, sum, i32t);
        k.m.call(h, k.writes, vec![k0, sum_i]);
        k.m.terminate(h, Term::Ret);

        assert!(k.m.retype_float_phis());
        for phi in [p_const, p_undef] {
            let V::Inst(id) = phi else { unreachable!() };
            assert_eq!(k.m.insts[id as usize].ty, f32t);
            let Op::Phi(inc) = &k.m.insts[id as usize].op else {
                panic!()
            };
            assert_eq!(inc.len(), 2);
            assert_eq!(inc[0], inc[1], "duplicate pred entries must stay identical V");
        }
        k.m.write();
    }

    #[test]
    fn retype_float_phis_idempotent_and_no_f32_type() {
        // 1. i32-only module (no float type registered) returns false cleanly.
        let mut k = kit();
        let i32t = k.m.int(32);
        let k0 = k.m.i32(0);
        let r = k.m.call(k.b, k.reads, vec![k0, k0]);
        let h = k.m.new_block();
        k.m.terminate(k.b, Term::Br(h));
        let p = k.m.phi(h, i32t);
        k.m.set_phi(p, vec![(r, k.b)]);
        k.m.call(h, k.writes, vec![k0, p]);
        k.m.terminate(h, Term::Ret);
        assert!(!k.m.retype_float_phis());
        k.m.write();

        // 2. Second call after retype returns false.
        let mut k2 = kit();
        let (i32t, f32t) = (k2.m.int(32), k2.m.float());
        let (k0, kf) = (k2.m.i32(0), k2.m.f32(1.0f32.to_bits()));
        let r = k2.m.call(k2.b, k2.reads, vec![k0, k0]);
        let rf = k2.m.cast(k2.b, Cast::SiToFp, r, f32t);
        let rbi = k2.m.cast(k2.b, Cast::Bitcast, rf, i32t);
        let br_f = k2.m.cmp(k2.b, pred::NE, r, k0);
        let (b1, b2, j) = (k2.m.new_block(), k2.m.new_block(), k2.m.new_block());
        k2.m.terminate(k2.b, Term::CondBr(br_f, b1, b2));
        k2.m.terminate(b1, Term::Br(j));
        k2.m.terminate(b2, Term::Br(j));
        let phi = k2.m.phi(j, i32t);
        let one_bits = k2.m.i32(0x3f80_0000);
        k2.m.set_phi(phi, vec![(rbi, b1), (one_bits, b2)]);
        let used = k2.m.cast(j, Cast::Bitcast, phi, f32t);
        let sum = k2.m.bin(j, Bin::Add, used, kf);
        let sum_i = k2.m.cast(j, Cast::Bitcast, sum, i32t);
        k2.m.call(j, k2.writes, vec![k0, sum_i]);
        k2.m.terminate(j, Term::Ret);
        assert!(k2.m.retype_float_phis());
        assert!(!k2.m.retype_float_phis(), "second retype call must return false");
        k2.m.write();
    }

    #[test]
    fn bitcast_select_fold() {
        // 1. Fold `bitcast(select(c, bc(fa), undef_i)) -> select(c, fa, undef_f)`.
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let k0 = k.m.i32(0);
        let r = k.m.call(k.b, k.reads, vec![k0, k0]);
        let cond = k.m.cmp(k.b, pred::NE, r, k0);
        let fa = k.m.cast(k.b, Cast::SiToFp, r, f32t);
        let bc_fa = k.m.cast(k.b, Cast::Bitcast, fa, i32t);
        let undef_i = k.m.undef(i32t);
        let sel = k.m.select(k.b, cond, bc_fa, undef_i);
        let bc_sel = k.m.cast(k.b, Cast::Bitcast, sel, f32t);
        let out_i = k.m.cast(k.b, Cast::FpToSi, bc_sel, i32t);
        k.m.call(k.b, k.writes, vec![k0, out_i]);
        k.m.terminate(k.b, Term::Ret);

        let V::Inst(sel_id) = bc_sel else { unreachable!() };
        k.m.optimise(FOLD | DEAD);
        assert!(matches!(
            k.m.insts[sel_id as usize].op,
            Op::Select(c, a, b) if c == cond && a == fa && matches!(b, V::Const(ci) if k.m.consts[ci as usize] == (f32t, Const::Undef))
        ));
        k.m.write();

        // 2. sNaN on second arm must refuse the fold WITHOUT leaking constants into `m.consts` from the first arm.
        let mut k2 = kit();
        let (i32t, f32t) = (k2.m.int(32), k2.m.float());
        let (k0, k_one_bits, k_snan) = (k2.m.i32(0), k2.m.i32(0x3f80_0000), k2.m.i32(0x7f80_0001));
        let r = k2.m.call(k2.b, k2.reads, vec![k0, k0]);
        let cond = k2.m.cmp(k2.b, pred::NE, r, k0);
        let sel = k2.m.select(k2.b, cond, k_one_bits, k_snan);
        let bc_sel = k2.m.cast(k2.b, Cast::Bitcast, sel, f32t);
        let out_i = k2.m.cast(k2.b, Cast::FpToSi, bc_sel, i32t);
        k2.m.call(k2.b, k2.writes, vec![k0, out_i]);
        k2.m.terminate(k2.b, Term::Ret);

        let consts_before = k2.m.consts.len();
        let mut changed = false;
        let V::Inst(bc_id) = bc_sel else { unreachable!() };
        assert_eq!(k2.m.simplify(bc_id, &mut changed), None);
        assert!(!changed, "sNaN second arm must not fold");
        assert_eq!(
            k2.m.consts.len(),
            consts_before,
            "failed select-bitcast fold must not leak first-arm f32 constant"
        );
    }

    /// Heap-handle `dx.op` functions and constants for the #6121 test.
    struct Heap {
        cb: V,
        clamp: V,
        heap: V,
        ann: V,
        op_cb: V,
        op_umin: V,
        op_heap: V,
        op_ann: V,
        props: V,
        no: V,
        yes: V,
    }

    fn heap_fns(m: &mut Module) -> Heap {
        let (i32t, i1t) = (m.int(32), m.int(1));
        let f3 = m.func_ty(i32t, vec![i32t, i32t, i32t]);
        m.ptr(f3);
        let fh = m.func_ty(i32t, vec![i32t, i32t, i1t, i1t]);
        m.ptr(fh);
        Heap {
            cb: m.function("dx.op.cbufferLoadLegacy.i32", f3, Some(Attr::ReadOnly), false),
            clamp: m.function("dx.op.binary.i32", f3, Some(Attr::ReadNone), false),
            heap: m.function("dx.op.createHandleFromHeap", fh, Some(Attr::ReadNone), false),
            ann: m.function("dx.op.annotateHandle", f3, Some(Attr::ReadNone), false),
            op_cb: m.i32(59),
            op_umin: m.i32(40),
            op_heap: m.i32(218),
            op_ann: m.i32(216),
            props: m.i32(1),
            no: m.bool(false),
            yes: m.bool(true),
        }
    }

    /// The FOLD pass must not collapse equal phis into one value when their heap handles
    /// use different index kinds. The first collapse also has to carry its kind to the
    /// replacement instruction so the second phi can see the conflict.
    fn folded_handle_indices(flags: [bool; 2]) -> (V, V, V) {
        let mut k = kit();
        let heap = heap_fns(&mut k.m);
        let (one, two) = (k.m.i32(1), k.m.i32(2));
        let x = k.m.call(k.b, k.reads, vec![one, one]);
        let y = k.m.call(k.b, k.reads, vec![two, two]);
        let cond = k.m.cmp(k.b, pred::IULT, x, y);
        let (then, other, join) = (k.m.new_block(), k.m.new_block(), k.m.new_block());
        k.m.terminate(k.b, Term::CondBr(cond, then, other));
        k.m.terminate(then, Term::Br(join));
        k.m.terminate(other, Term::Br(join));

        let i32t = k.m.int(32);
        let first = k.m.phi(join, i32t);
        k.m.set_phi(first, vec![(x, then), (x, other)]);
        let second = k.m.phi(join, i32t);
        k.m.set_phi(second, vec![(x, then), (x, other)]);

        let flag = |non_uniform| if non_uniform { heap.yes } else { heap.no };
        let first_handle = k.m.call(
            join,
            heap.heap,
            vec![heap.op_heap, first, heap.no, flag(flags[0])],
        );
        let second_handle = k.m.call(
            join,
            heap.heap,
            vec![heap.op_heap, second, heap.no, flag(flags[1])],
        );
        k.m.call(join, k.writes, vec![first_handle, one]);
        k.m.call(join, k.writes, vec![second_handle, two]);
        k.m.terminate(join, Term::Ret);
        k.m.optimise(FOLD);

        let index = |m: &Module, handle: V| {
            let V::Inst(i) = handle else { panic!() };
            let Op::Call(_, args) = &m.insts[i as usize].op else {
                panic!()
            };
            args[1]
        };
        (index(&k.m, first_handle), index(&k.m, second_handle), x)
    }

    #[test]
    fn fold_keeps_equal_heap_index_phis_apart_by_kind() {
        for flags in [[false, true], [true, false]] {
            let (a, b, x) = folded_handle_indices(flags);
            assert_ne!(a, b, "flags {flags:?}");
            assert_ne!(
                a == x,
                b == x,
                "exactly one mixed-kind phi should fold: {flags:?}"
            );
        }
        for flags in [[false, false], [true, true]] {
            let (a, b, x) = folded_handle_indices(flags);
            assert_eq!(a, b, "flags {flags:?}");
            assert_eq!(
                a, x,
                "same-kind phis should fold to their common input: {flags:?}"
            );
        }
    }

    fn stores(m: &Module, b: usize) -> Vec<Vec<V>> {
        m.blocks[b]
            .body
            .iter()
            .filter_map(|&i| match &m.insts[i as usize].op {
                Op::Call(g, args) if m.funcs[*g as usize].name.contains("Store") => {
                    Some(args.clone())
                }
                _ => None,
            })
            .collect()
    }

    #[test]
    fn simplify_cfg_coalesces_chains_dead_diamonds_and_unlocks_cross_block_loads() {
        // 1. Chain `entry -> b1 -> b2` with chained single-pred phis and duplicate
        //    shared loads after an LDS store: coalescing into `entry` unlocks
        //    within-block `LOADS` reuse across the former block boundary.
        let mut k = kit();
        let i32t = k.m.int(32);
        let arr = k.m.array(4, i32t);
        let lds = k.m.global("lds", arr, 3);
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let (b1, b2) = (k.m.new_block(), k.m.new_block());

        let ptr0 = k.m.element(k.b, lds, k0);
        let ld0 = k.m.load(k.b, ptr0);
        k.m.store(k.b, ptr0, ld0);
        k.m.terminate(k.b, Term::Br(b1));

        let p1 = k.m.phi(b1, i32t);
        k.m.set_phi(p1, vec![(ld0, k.b)]);
        let ld1 = k.m.load(b1, ptr0);
        k.m.terminate(b1, Term::Br(b2));

        let p2 = k.m.phi(b2, i32t);
        k.m.set_phi(p2, vec![(p1, b1)]);
        let ld2 = k.m.load(b2, ptr0);
        let sum = k.m.bin(b2, Bin::Add, p2, ld1);
        let sum2 = k.m.bin(b2, Bin::Add, sum, ld2);
        k.m.call(b2, k.writes, vec![sum2, k1]);
        k.m.terminate(b2, Term::Ret);

        k.m.optimise_cfg(FOLD | REUSE | LOADS | DEAD, CFG_ALL);
        let reached = k.m.reached();
        assert_eq!(reached.iter().filter(|&&r| r).count(), 1);
        assert!(matches!(k.m.blocks[k.b].term, Some(Term::Ret)));
        let load_count = k.m.blocks[k.b]
            .body
            .iter()
            .filter(|&&id| matches!(k.m.insts[id as usize].op, Op::Load(_)))
            .count();
        assert_eq!(load_count, 2, "cross-block duplicate LDS load after store must reuse");
        k.m.write();

        // 2. Empty dead diamond collapses completely into a single straight-line block.
        let mut m = Module::default();
        let i32t = m.int(32);
        let void = m.void();
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(fty);
        let reads = m.function("dx.op.bufferLoad.i32", fty, Some(Attr::ReadOnly), false);
        let writes = m.function("dx.op.bufferStore.i32", fty, Some(Attr::NoUnwind), false);
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let b = m.new_block();
        let (one, two) = (m.i32(1), m.i32(2));
        let x = m.call(b, reads, vec![one, one]);
        let y = m.call(b, reads, vec![two, two]);
        let c = m.cmp(b, pred::IULT, x, y);
        let (then, other, join) = (m.new_block(), m.new_block(), m.new_block());
        m.terminate(b, Term::CondBr(c, then, other));
        let _dead_then = m.bin(then, Bin::Add, x, y);
        let _dead_other = m.bin(other, Bin::Xor, x, y);
        m.terminate(then, Term::Br(join));
        m.terminate(other, Term::Br(join));
        let p = m.phi(join, i32t);
        m.set_phi(p, vec![(x, then), (x, other)]);
        m.call(join, writes, vec![p, y]);
        m.terminate(join, Term::Ret);
        m.optimise_cfg(ALL, CFG_ALL);
        assert_eq!(m.reached().iter().filter(|&&r| r).count(), 1);
        assert!(matches!(m.blocks[b].term, Some(Term::Ret)));
        assert_eq!(stores(&m, b), [[x, y]]);
        m.write();

        // 3. Negative controls: live loop header and degenerate dead phi cycle.
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1, k4) = (k.m.i32(0), k.m.i32(1), k.m.i32(4));
        let (head, pre, dead_cyc, exit) =
            (k.m.new_block(), k.m.new_block(), k.m.new_block(), k.m.new_block());
        k.m.terminate(k.b, Term::Br(head));
        let iv = k.m.phi(head, i32t);
        let next = k.m.bin(head, Bin::Add, iv, k1);
        let more = k.m.cmp(head, pred::IULT, next, k4);
        k.m.terminate(head, Term::CondBr(more, head, pre));
        k.m.set_phi(iv, vec![(k0, k.b), (next, head)]);
        k.m.call(pre, k.writes, vec![next, k0]);
        k.m.terminate(pre, Term::Br(dead_cyc));
        let ca = k.m.phi(dead_cyc, i32t);
        let cb = k.m.phi(dead_cyc, i32t);
        k.m.set_phi(ca, vec![(cb, pre)]);
        k.m.set_phi(cb, vec![(ca, pre)]);
        k.m.call(dead_cyc, k.writes, vec![next, k1]);
        k.m.terminate(dead_cyc, Term::Br(exit));
        k.m.terminate(exit, Term::Ret);
        // Without DEAD first, dead phi cycle prevents merging `dead_cyc` into `pre`.
        k.m.optimise_cfg(FOLD, CFG_ALL);
        assert!(matches!(k.m.blocks[pre].term, Some(Term::Br(t)) if t == dead_cyc));
        assert!(!k.m.blocks[dead_cyc].phis.is_empty());
        k.m.write();
        // With FULL passes, `drop_dead_insts` clears the dead cycle and coalesces cleanly.
        k.m.optimise_cfg(ALL, CFG_ALL);
        assert!(matches!(k.m.blocks[pre].term, Some(Term::Ret)));
        assert_eq!(stores(&k.m, pre), [[next, k0], [next, k1]]);
        k.m.write();
    }

    #[test]
    fn simplify_cfg_resolves_descending_block_phi_chain() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (one, two) = (k.m.i32(1), k.m.i32(2));
        let x_val = k.m.call(k.b, k.reads, vec![one, one]);
        let y_val = k.m.call(k.b, k.reads, vec![two, two]);
        let cond = k.m.cmp(k.b, pred::IULT, x_val, y_val);
        // Blocks in non-topological index order: chain `x(3) -> a(1) -> b(2)`.
        let a = k.m.new_block(); // 1
        let b = k.m.new_block(); // 2
        let x = k.m.new_block(); // 3
        let alt = k.m.new_block(); // 4
        k.m.terminate(k.b, Term::CondBr(cond, x, alt));
        k.m.call(alt, k.writes, vec![y_val, one]);
        k.m.terminate(alt, Term::Ret);

        // Allocate `p_b` before `p_a` so `p_b < p_a` in `insts`.
        let p_b = k.m.phi(b, i32t);
        let p_a = k.m.phi(a, i32t);
        k.m.set_phi(p_a, vec![(x_val, x)]);
        k.m.set_phi(p_b, vec![(p_a, a)]);

        k.m.terminate(x, Term::Br(a));
        k.m.terminate(a, Term::Br(b));
        k.m.call(b, k.writes, vec![p_b, two]);
        k.m.terminate(b, Term::Ret);

        k.m.optimise_cfg(FOLD | DEAD, CFG_ALL);
        let reached = k.m.reached();
        assert!(!reached[a] && !reached[b], "a and b must coalesce into x");
        assert!(reached[x]);
        assert!(matches!(k.m.blocks[x].term, Some(Term::Ret)));
        assert_eq!(stores(&k.m, x), [[x_val, two]]);
        k.m.write();
    }

    #[test]
    fn simplify_cfg_prune_then_coalesce_resolves_phi_via_repl() {
        // Exercises `prune()` -> `simplify_cfg` coalesce `repl` rewriting in one round.
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1, k2) = (k.m.i32(0), k.m.i32(1), k.m.i32(2));
        let v1 = k.m.call(k.b, k.reads, vec![k0, k0]);
        let v2 = k.m.call(k.b, k.reads, vec![k1, k1]);
        let true_k = k.m.bool(true);
        // Descending block indices: exit(3) -> alt(2) -> join `j`(1), dead `o`(4).
        let j = k.m.new_block(); // 1
        let alt = k.m.new_block(); // 2
        let exit = k.m.new_block(); // 3
        let o = k.m.new_block(); // 4
        k.m.terminate(k.b, Term::CondBr(true_k, j, o));
        k.m.terminate(o, Term::Br(j));

        let phi = k.m.phi(j, i32t);
        k.m.set_phi(phi, vec![(v1, k.b), (v2, o)]);
        let cond_in = k.m.call(k.b, k.reads, vec![k2, k2]);
        let c = k.m.cmp(j, pred::IULT, phi, cond_in);
        k.m.terminate(j, Term::CondBr(c, exit, alt));

        k.m.call(alt, k.writes, vec![phi, k2]);
        k.m.terminate(alt, Term::Br(exit));
        let succ_phi = k.m.phi(exit, i32t);
        k.m.set_phi(succ_phi, vec![(phi, j), (k0, alt)]);
        k.m.call(exit, k.writes, vec![succ_phi, k1]);
        k.m.terminate(exit, Term::Ret);

        // Run `prune` + `simplify_cfg` directly (no `merge` beforehand) so `repl` fires.
        assert!(k.m.prune());
        assert!(k.m.simplify_cfg(None, CFG_ALL));
        let reached = k.m.reached();
        assert!(!reached[j] && !reached[o], "j must coalesce into entry after prune");
        let Some(Term::CondBr(term_c, _, _)) = k.m.blocks[k.b].term else {
            panic!("expected CondBr in entry");
        };
        let &Op::Cmp(_, ca, _) = &k.m.insts[match term_c {
            V::Inst(id) => id as usize,
            _ => panic!("expected cmp inst as condition"),
        }]
        .op
        else {
            panic!("expected cmp op");
        };
        assert_eq!(ca, v1, "cmp operand must resolve through repl to v1");
        assert_eq!(stores(&k.m, alt), [[v1, k2]], "store operand must resolve to v1");
        let Op::Phi(inc) = &k.m.insts[match succ_phi {
            V::Inst(id) => id as usize,
            _ => panic!("expected phi inst"),
        }]
        .op
        else {
            panic!("expected phi");
        };
        assert_eq!(inc, &[(v1, k.b), (k0, alt)], "successor phi must rewrite operand and block");
        k.m.write();
    }

    #[test]
    fn simplify_cfg_condbr_same_target_agreeing_phis_folds() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1, k2) = (k.m.i32(0), k.m.i32(1), k.m.i32(2));
        let x = k.m.call(k.b, k.reads, vec![k0, k0]);
        let y = k.m.call(k.b, k.reads, vec![k1, k1]);
        let cond = k.m.cmp(k.b, pred::IULT, x, y);
        let b = k.m.new_block();
        let z = k.m.new_block();
        let t = k.m.new_block();
        let br_c = k.m.cmp(b, pred::IULT, y, k2);
        k.m.terminate(k.b, Term::CondBr(cond, b, z));
        k.m.terminate(b, Term::CondBr(br_c, t, t));
        k.m.terminate(z, Term::Br(t));
        let p = k.m.phi(t, i32t);
        k.m.set_phi(p, vec![(x, b), (x, b), (y, z)]);
        k.m.call(t, k.writes, vec![p, k0]);
        k.m.terminate(t, Term::Ret);

        assert!(k.m.simplify_cfg(None, CFG_ALL));
        assert!(matches!(k.m.blocks[b].term, Some(Term::Br(dst)) if dst == t));
        let Op::Phi(inc) = &k.m.insts[match p {
            V::Inst(id) => id as usize,
            _ => panic!("expected phi"),
        }]
        .op
        else {
            panic!("expected phi op");
        };
        assert_eq!(inc, &[(x, b), (y, z)]);
        k.m.write();
    }

    #[test]
    fn simplify_cfg_condbr_same_target_disagreeing_phis_kept() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let x = k.m.call(k.b, k.reads, vec![k0, k0]);
        let y = k.m.call(k.b, k.reads, vec![k1, k1]);
        let cond = k.m.cmp(k.b, pred::IULT, x, y);
        let b = k.m.new_block();
        let t = k.m.new_block();
        k.m.terminate(k.b, Term::Br(b));
        k.m.terminate(b, Term::CondBr(cond, t, t));
        let p = k.m.phi(t, i32t);
        k.m.set_phi(p, vec![(x, b), (y, b)]);
        k.m.call(t, k.writes, vec![p, k0]);
        k.m.terminate(t, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        assert!(matches!(k.m.blocks[k.b].term, Some(Term::CondBr(_, a, c)) if a == t && c == t));
        let Op::Phi(inc) = &k.m.insts[match p {
            V::Inst(id) => id as usize,
            _ => panic!("expected phi"),
        }]
        .op
        else {
            panic!("expected phi op");
        };
        assert_eq!(inc.len(), 2);
        k.m.write();
    }

    #[test]
    fn simplify_cfg_condbr_self_loop_same_target() {
        let mut k = kit();
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let x = k.m.call(k.b, k.reads, vec![k0, k0]);
        let cond = k.m.cmp(k.b, pred::IULT, x, k1);
        let b = k.m.new_block();
        k.m.terminate(k.b, Term::Br(b));
        k.m.call(b, k.writes, vec![x, k0]);
        k.m.terminate(b, Term::CondBr(cond, b, b));

        k.m.optimise_cfg(ALL, CFG_ALL);
        let reached = k.m.reached();
        assert!(reached[k.b] && reached[b], "loop entry k.b and self-loop b remain distinct");
        assert!(matches!(k.m.blocks[b].term, Some(Term::Br(dst)) if dst == b));
        k.m.write();
    }

    #[test]
    fn simplify_cfg_thread_into_existing_pred_target_phi_free() {
        let mut k = kit();
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let x = k.m.call(k.b, k.reads, vec![k0, k0]);
        let y = k.m.call(k.b, k.reads, vec![k1, k1]);
        let cond = k.m.cmp(k.b, pred::IULT, x, y);
        let e = k.m.new_block();
        let t = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(cond, e, t));
        k.m.terminate(e, Term::Br(t));
        k.m.call(t, k.writes, vec![x, k1]);
        k.m.terminate(t, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        let reached = k.m.reached();
        assert!(!reached[e] && !reached[t]);
        assert!(matches!(k.m.blocks[k.b].term, Some(Term::Ret)));
        assert_eq!(stores(&k.m, k.b), [[x, k1]]);
        k.m.write();
    }

    #[test]
    fn simplify_cfg_no_thread_into_phi_target() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let v1 = k.m.call(k.b, k.reads, vec![k0, k0]);
        let v2 = k.m.call(k.b, k.reads, vec![k1, k1]);
        let cond = k.m.cmp(k.b, pred::IULT, v1, v2);
        let e = k.m.new_block();
        let t = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(cond, e, t));
        k.m.terminate(e, Term::Br(t));
        let p = k.m.phi(t, i32t);
        k.m.set_phi(p, vec![(v1, e), (v2, k.b)]);
        k.m.call(t, k.writes, vec![p, k0]);
        k.m.terminate(t, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        let reached = k.m.reached();
        assert!(reached[e] && reached[t], "empty edge block e must stay for t's phi");
        assert!(matches!(k.m.blocks[k.b].term, Some(Term::CondBr(_, a, b)) if a == e && b == t));
        let Op::Phi(inc) = &k.m.insts[match p {
            V::Inst(id) => id as usize,
            _ => panic!("expected phi"),
        }]
        .op
        else {
            panic!("expected phi op");
        };
        assert_eq!(inc, &[(v1, e), (v2, k.b)]);
        k.m.write();
    }

    #[test]
    fn simplify_cfg_trampoline_cycle_terminates() {
        let mut k = kit();
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let x = k.m.call(k.b, k.reads, vec![k0, k0]);
        let cond = k.m.cmp(k.b, pred::IULT, x, k1);
        let e1 = k.m.new_block();
        let e2 = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(cond, e1, exit));
        k.m.terminate(e1, Term::Br(e2));
        k.m.terminate(e2, Term::Br(e1));
        k.m.call(exit, k.writes, vec![x, k0]);
        k.m.terminate(exit, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        let reached = k.m.reached();
        let live_empty: Vec<usize> = [e1, e2].into_iter().filter(|&b| reached[b]).collect();
        assert_eq!(live_empty.len(), 1, "cycle collapses to a single self-loop block");
        let rep = live_empty[0];
        assert!(matches!(k.m.blocks[rep].term, Some(Term::Br(dst)) if dst == rep));
        k.m.write();
    }

    #[test]
    fn simplify_cfg_trampoline_chain_descending_indices() {
        let mut k = kit();
        let (k0, k1, k2, k3, k4, k5) = (
            k.m.i32(0),
            k.m.i32(1),
            k.m.i32(2),
            k.m.i32(3),
            k.m.i32(4),
            k.m.i32(5),
        );
        let x = k.m.call(k.b, k.reads, vec![k0, k0]);
        let c0 = k.m.cmp(k.b, pred::IULT, x, k1);
        let c1 = k.m.cmp(k.b, pred::IULT, x, k2);
        let c2 = k.m.cmp(k.b, pred::IULT, x, k3);
        let c3 = k.m.cmp(k.b, pred::IULT, x, k4);
        let c4 = k.m.cmp(k.b, pred::IULT, x, k5);
        let e1 = k.m.new_block();
        let e2 = k.m.new_block();
        let e3 = k.m.new_block();
        let t = k.m.new_block();
        let p0 = k.m.new_block();
        let p1 = k.m.new_block();
        let p2 = k.m.new_block();
        let p3 = k.m.new_block();
        let p4 = k.m.new_block();
        // Every node in `e3 -> e2 -> e1 -> t` has `pred_count >= 2` (e3: 3, e2: 2, e1: 2, t: 2),
        // blocking Step 2 coalescing so Step 3 threads `p4`, folds `p0`/`p2`, and reaps `e3 -> e2 -> e1`.
        k.m.terminate(k.b, Term::CondBr(c0, p0, p1));
        k.m.call(p0, k.writes, vec![x, k0]);
        k.m.terminate(p0, Term::CondBr(c1, e3, e2));
        k.m.call(p1, k.writes, vec![x, k1]);
        k.m.terminate(p1, Term::CondBr(c2, p2, p3));
        k.m.call(p2, k.writes, vec![x, k2]);
        k.m.terminate(p2, Term::CondBr(c3, e3, e1));
        k.m.call(p3, k.writes, vec![x, k3]);
        k.m.terminate(p3, Term::CondBr(c4, p4, t));
        k.m.call(p4, k.writes, vec![x, k4]);
        k.m.terminate(p4, Term::Br(e3));
        k.m.terminate(e3, Term::Br(e2));
        k.m.terminate(e2, Term::Br(e1));
        k.m.terminate(e1, Term::Br(t));
        k.m.call(t, k.writes, vec![x, k0]);
        k.m.terminate(t, Term::Ret);

        assert!(k.m.simplify_cfg(None, CFG_ALL));
        let reached = k.m.reached();
        assert!(!reached[e3] && !reached[e2] && !reached[e1] && reached[t]);
        assert!(matches!(k.m.blocks[p0].term, Some(Term::Br(dst)) if dst == t));
        assert!(matches!(k.m.blocks[p2].term, Some(Term::Br(dst)) if dst == t));
        assert!(matches!(k.m.blocks[p4].term, Some(Term::Br(dst)) if dst == t));
        k.m.write();
    }

    #[test]
    fn simplify_cfg_coalesces_latch_into_header_self_loop() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1, k4) = (k.m.i32(0), k.m.i32(1), k.m.i32(4));
        let h = k.m.new_block();
        let l = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::Br(h));
        let iv = k.m.phi(h, i32t);
        k.m.terminate(h, Term::Br(l));
        let next = k.m.bin(l, Bin::Add, iv, k1);
        let c = k.m.cmp(l, pred::IULT, next, k4);
        k.m.terminate(l, Term::CondBr(c, h, exit));
        k.m.set_phi(iv, vec![(k0, k.b), (next, l)]);
        k.m.call(exit, k.writes, vec![next, k0]);
        k.m.terminate(exit, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        let reached = k.m.reached();
        assert!(reached[h] && !reached[l], "latch l must coalesce into h");
        let Op::Phi(inc) = &k.m.insts[match iv {
            V::Inst(id) => id as usize,
            _ => panic!("expected phi"),
        }]
        .op
        else {
            panic!("expected phi op");
        };
        assert_eq!(inc, &[(k0, k.b), (next, h)]);
        k.m.single_latches();
        k.m.write();
    }

    #[test]
    fn simplify_cfg_ignores_unreachable_preds_fold_only_and_dead() {
        for passes in [FOLD, ALL] {
            let mut k = kit();
            let i32t = k.m.int(32);
            let (k0, k1) = (k.m.i32(0), k.m.i32(1));
            let x = k.m.call(k.b, k.reads, vec![k0, k0]);
            let c = k.m.cmp(k.b, pred::IULT, x, k1);
            let b = k.m.new_block();
            let u1 = k.m.new_block();
            let u2 = k.m.new_block();
            k.m.terminate(k.b, Term::Br(b));
            let p = k.m.phi(b, i32t);
            k.m.set_phi(p, vec![(x, k.b)]);
            k.m.call(b, k.writes, vec![p, k0]);
            k.m.terminate(b, Term::Ret);
            // Unreachable cycle referencing `p` and branching into `b`.
            let bt = k.m.bool(true);
            let uc = k.m.bin(u1, Bin::Xor, c, bt);
            let _ = k.m.bin(u1, Bin::Add, p, k1);
            k.m.terminate(u1, Term::CondBr(uc, u2, b));
            k.m.terminate(u2, Term::Br(u1));

            k.m.optimise_cfg(passes, CFG_ALL);
            k.m.write();
        }
    }

    #[test]
    fn simplify_cfg_preserves_dedicated_loop_exit() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1, k4) = (k.m.i32(0), k.m.i32(1), k.m.i32(4));
        let init_v = k.m.call(k.b, k.reads, vec![k0, k0]);
        let init_c = k.m.cmp(k.b, pred::IULT, init_v, k4);
        let h = k.m.new_block();
        let exit_edge = k.m.new_block();
        let other_arm = k.m.new_block();
        let multi_exit = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(init_c, h, other_arm));
        let iv = k.m.phi(h, i32t);
        let next = k.m.bin(h, Bin::Add, iv, k1);
        let cont = k.m.cmp(h, pred::IULT, next, k4);
        k.m.terminate(h, Term::CondBr(cont, h, exit_edge));
        k.m.set_phi(iv, vec![(k0, k.b), (next, h)]);
        k.m.terminate(exit_edge, Term::Br(multi_exit));
        k.m.call(other_arm, k.writes, vec![init_v, k1]);
        k.m.terminate(other_arm, Term::Br(multi_exit));
        k.m.call(multi_exit, k.writes, vec![init_v, k0]);
        k.m.terminate(multi_exit, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        let reached = k.m.reached();
        assert!(reached[exit_edge], "dedicated loop exit edge must be preserved");
        assert!(matches!(k.m.blocks[h].term, Some(Term::CondBr(_, back, ex)) if back == h && ex == exit_edge));
        k.m.write();
    }

    #[test]
    fn simplify_cfg_no_shared_latch_created() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let (k0, k1, k4) = (k.m.i32(0), k.m.i32(1), k.m.i32(4));
        let h_out = k.m.new_block();
        let h_in = k.m.new_block();
        let l_out = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::Br(h_out));

        let iv_out = k.m.phi(h_out, i32t);
        let next_out = k.m.bin(h_out, Bin::Add, iv_out, k1);
        let cond_out = k.m.cmp(h_out, pred::IULT, next_out, k4);
        k.m.terminate(h_out, Term::CondBr(cond_out, h_in, exit));
        k.m.set_phi(iv_out, vec![(k0, k.b), (next_out, l_out)]);

        let iv_in = k.m.phi(h_in, i32t);
        let next_in = k.m.bin(h_in, Bin::Add, iv_in, k1);
        let cond_in = k.m.cmp(h_in, pred::IULT, next_in, k4);
        k.m.call(h_in, k.writes, vec![iv_in, iv_out]);
        k.m.terminate(h_in, Term::CondBr(cond_in, h_in, l_out));
        k.m.set_phi(iv_in, vec![(k0, h_out), (next_in, h_in)]);

        k.m.terminate(l_out, Term::Br(h_out));
        k.m.call(exit, k.writes, vec![next_out, k0]);
        k.m.terminate(exit, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        k.m.single_latches();
        let reached = k.m.reached();
        // Ensure no single block branches back to both h_out and h_in.
        for (b, blk) in k.m.blocks.iter().enumerate() {
            if !reached[b] {
                continue;
            }
            if let Some(Term::CondBr(_, t, f)) = blk.term {
                assert!(
                    !((t == h_in && f == h_out) || (t == h_out && f == h_in)),
                    "block {b} must not share a latch for both loops"
                );
            }
        }
        k.m.write();
    }

    #[test]
    fn optimise_final_dce_runs_after_last_cfg_change() {
        let mut k = kit();
        let (k0, k1) = (k.m.i32(0), k.m.i32(1));
        let dead_arg = k.m.call(k.b, k.reads, vec![k0, k0]);
        let cmp = k.m.cmp(k.b, pred::IULT, dead_arg, k1);
        let e1 = k.m.new_block();
        let e2 = k.m.new_block();
        let exit = k.m.new_block();
        k.m.terminate(k.b, Term::CondBr(cmp, e1, e2));
        k.m.terminate(e1, Term::Br(exit));
        k.m.terminate(e2, Term::Br(exit));
        k.m.call(exit, k.writes, vec![k0, k1]);
        k.m.terminate(exit, Term::Ret);

        k.m.optimise_cfg(ALL, CFG_ALL);
        assert!(matches!(k.m.blocks[k.b].term, Some(Term::Ret)));
        assert_eq!(stores(&k.m, k.b), [[k0, k1]]);
        assert!(
            !k.m.funcs.iter().any(|f| f.name == "dx.op.bufferLoad.i32"),
            "now-unused ReadOnly declaration must be dropped after final DCE"
        );
        k.m.write();
    }

    #[test]
    fn optimise_single_pass_flags_do_not_panic() {
        for flag in [DEAD, FOLD, FIRST, 0] {
            let mut m = build_random_module(7);
            m.optimise_cfg(flag, CFG_ALL);
            m.write();
        }
    }

    #[test]
    fn optimise_is_idempotent_with_cfg_simplification() {
        for seed in 0..30u64 {
            let mut m = build_random_module(seed);
            m.optimise_cfg(ALL, CFG_ALL);
            let b1 = m.write();
            m.optimise_cfg(ALL, CFG_ALL);
            let b2 = m.write();
            assert_eq!(b1, b2, "optimise(ALL) not idempotent on seed {seed}");
        }
    }

    #[test]
    fn loads_lanes_reuse_after_coalesce_but_not_across_join() {
        let build_wave_kit = || {
            let mut k = kit();
            let i1 = k.m.int(1);
            let i32t = k.m.int(32);
            let wty = k.m.func_ty(i1, vec![i32t, i1]);
            k.m.ptr(wty);
            let wave = k.m.function("waveAnyTrue.i1", wty, Some(Attr::ReadOnly), false);
            (k, wave)
        };
        let wave_calls = |m: &Module| -> usize {
            let reached = m.reached();
            m.blocks
                .iter()
                .enumerate()
                .filter(|&(b, _)| reached[b])
                .flat_map(|(_, blk)| blk.body.iter())
                .filter(|&&i| matches!(&m.insts[i as usize].op, Op::Call(f, _) if m.funcs[*f as usize].name == "waveAnyTrue.i1"))
                .count()
        };

        // 1. Coalesced `b -> b1` allows identical wave ops to merge within the combined block.
        let (mut k, wave) = build_wave_kit();
        let (k0, k1, op101) = (k.m.i32(0), k.m.i32(1), k.m.i32(101));
        let cond_src = k.m.call(k.b, k.reads, vec![k0, k0]);
        let bcond = k.m.cmp(k.b, pred::IULT, cond_src, k1);
        let w1 = k.m.call(k.b, wave, vec![op101, bcond]);
        let b1 = k.m.new_block();
        k.m.terminate(k.b, Term::Br(b1));
        let w2 = k.m.call(b1, wave, vec![op101, bcond]);
        let s1 = k.m.select(b1, w1, k1, k0);
        let s2 = k.m.select(b1, w2, k1, k0);
        let sum = k.m.bin(b1, Bin::Add, s1, s2);
        k.m.call(b1, k.writes, vec![sum, k0]);
        k.m.terminate(b1, Term::Ret);
        k.m.optimise_cfg(ALL, CFG_ALL);
        assert_eq!(wave_calls(&k.m), 1, "wave ops must reuse once b -> b1 coalesces");
        k.m.write();

        // 2. Across a non-empty diamond join, `join` cannot reuse `b`'s wave op.
        let (mut k, wave) = build_wave_kit();
        let (k0, k1, k2, op101) = (k.m.i32(0), k.m.i32(1), k.m.i32(2), k.m.i32(101));
        let cond_src = k.m.call(k.b, k.reads, vec![k0, k0]);
        let bcond = k.m.cmp(k.b, pred::IULT, cond_src, k1);
        let w_pre = k.m.call(k.b, wave, vec![op101, bcond]);
        let (bt, bf, join) = (k.m.new_block(), k.m.new_block(), k.m.new_block());
        k.m.terminate(k.b, Term::CondBr(bcond, bt, bf));
        k.m.call(bt, k.writes, vec![k1, k0]);
        k.m.terminate(bt, Term::Br(join));
        k.m.call(bf, k.writes, vec![k2, k0]);
        k.m.terminate(bf, Term::Br(join));
        let w_join = k.m.call(join, wave, vec![op101, bcond]);
        let s_pre = k.m.select(join, w_pre, k1, k0);
        let s_join = k.m.select(join, w_join, k1, k0);
        let sum = k.m.bin(join, Bin::Add, s_pre, s_join);
        k.m.call(join, k.writes, vec![sum, k1]);
        k.m.terminate(join, Term::Ret);
        k.m.optimise_cfg(ALL, CFG_ALL);
        assert_eq!(wave_calls(&k.m), 2, "wave op in join must not reuse pre-branch wave op");
        k.m.write();
    }

    // ---- build 82: opt-in passes (`Extra`) ----

    /// FNV-1a of what 300 random modules write after the clean-up with `extra`, over five pass
    /// sets (with and without the CFG steps).
    fn random_modules_hash(extra: Extra) -> u64 {
        let mut h: u64 = 0xcbf2_9ce4_8422_2325;
        for seed in 0..300u64 {
            for (passes, cfg) in [(ALL, 0u8), (MODULE, 0), (FOLD | DEAD, 0), (LOADS | DEAD | FACTS, 0), (ALL, CFG_ALL)] {
                let mut m = build_random_module(seed);
                m.optimise_with(passes, cfg, extra);
                m.single_latches();
                for b in m.write() {
                    h ^= u64::from(b);
                    h = h.wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
        h
    }

    /// Build 82's passes are a no-op while their switches are off: the random modules write
    /// byte for byte what picks81 (ba8fc79a33, `optimise_cfg`) wrote for them, hash
    /// `e2bdbed1c6408f85` (measured there with this same loop). A deliberate change of the
    /// writer or of a default pass moves it. With every switch on, the output does change (the
    /// corpus reaches the new passes).
    #[test]
    fn build82_passes_off_write_what_picks81_wrote() {
        assert_eq!(random_modules_hash(Extra::default()), 0xe2bd_bed1_c640_8f85);
        let all = Extra {
            clean: CLEAN_ALL,
            loads: LOADS_WIDE | LOADS_READS | LOADS_DOM,
            newer_amd: true,
            plain_branches: true,
            edynu: EDYNU_JUMPS | EDYNU_TAILS,
            lmb: 0,
            value_place: false,
            dedup_lanes: true,
            dead_chan_narrow: true,
        };
        assert_ne!(random_modules_hash(all), 0xe2bd_bed1_c640_8f85);
    }

    /// FOLD answers a compare of two float constants only where flushing f32 denormals cannot
    /// change it: a denormal against a zero (or another denormal) stays for the GPU to answer
    /// in its own float mode; a normal, an infinity or a NaN against anything folds as before.
    #[test]
    fn fold_leaves_float_compares_a_denormal_could_change() {
        let (dn, ndn, z, nz, one, nan) = (0x0000_0001, 0x8000_0001, 0, 0x8000_0000, 1.0f32.to_bits(), 0x7fc0_0000);
        let big_dn = 0x007f_ffff; // the largest denormal
        // (predicate, x, y, folded answer or None)
        let cases: &[(u8, u32, u32, Option<bool>)] = &[
            (pred::OEQ, dn, z, None),
            (pred::UEQ, dn, z, None),
            (pred::UNE, dn, z, None),
            (pred::OLT, z, dn, None),
            (pred::OGT, dn, z, None),
            (pred::OLE, dn, z, None),
            (pred::ULE, dn, z, None),
            (pred::OGE, z, dn, None),
            (pred::OLT, ndn, z, None),
            (pred::OEQ, dn, big_dn, None),
            (pred::OEQ, dn, nz, None),
            // the same either way
            (pred::OLE, z, dn, Some(true)),
            (pred::OGE, dn, z, Some(true)),
            (pred::OLT, dn, one, Some(true)),
            (pred::OGT, dn, one, Some(false)),
            (pred::OEQ, dn, dn, Some(true)),
            (pred::OEQ, z, nz, Some(true)),
            (pred::OEQ, one, z, Some(false)),
            (pred::ORD, dn, z, Some(true)),
            (pred::UNO, dn, z, Some(false)),
            (pred::OEQ, nan, z, Some(false)),
            (pred::UEQ, nan, dn, Some(true)),
            (pred::ULT, dn, nan, Some(true)),
            (pred::OLT, dn, nan, Some(false)),
        ];
        for &(p, x, y, want) in cases {
            assert_eq!(float_cmp_folds(p, x, y), want, "p {p} {x:08x} {y:08x}");
        }
        // Through FOLD: each compare picks a written word.
        let mut k = kit();
        let (k0, k1, at) = (k.m.i32(0), k.m.i32(1), k.m.i32(7));
        for &(p, x, y, _) in cases {
            let (x, y) = (k.m.f32(x), k.m.f32(y));
            let c = k.m.cmp(k.b, p, x, y);
            let s = k.m.select(k.b, c, k1, k0);
            k.m.call(k.b, k.writes, vec![s, at]);
        }
        k.m.terminate(k.b, Term::Ret);
        let mut m = k.m;
        m.optimise_with(FOLD | DEAD, 0, Extra::default());
        let written: Vec<V> = m
            .insts
            .iter()
            .filter_map(|i| match &i.op {
                Op::Call(_, args) if args.len() == 2 && m.int_k(args[1]).is_some_and(|k| k.1 == 7) => Some(args[0]),
                _ => None,
            })
            .collect();
        assert_eq!(written.len(), cases.len());
        for (&(p, x, y, want), &w) in cases.iter().zip(&written) {
            match want {
                Some(holds) => assert_eq!(m.int_k(w).map(|k| k.1), Some(u64::from(holds)), "p {p} {x:08x} {y:08x}"),
                None => assert!(
                    matches!(op_of(&m, w), Op::Select(c, ..) if matches!(op_of(&m, *c), Op::Cmp(q, ..) if *q == p)),
                    "p {p} {x:08x} {y:08x}: the compare stays"
                ),
            }
        }
    }

    fn op_of(m: &Module, v: V) -> &Op {
        let V::Inst(i) = v else { panic!("not an instruction") };
        &m.insts[i as usize].op
    }

    fn clean(bits: u8) -> Extra {
        Extra { clean: bits, ..Extra::default() }
    }

    /// larpcity #5460's `factor_select_i1` test (part 3 of
    /// `p4_3_select_i1_absorption_and_learn_common_conjunct`), run through `Extra`.
    #[test]
    fn factor_select_i1_rewrites_single_use_and_or_in_place_only() {
        let mut k3 = kit();
        let (p0, p1, p2, p3) = (k3.m.i32(0), k3.m.i32(1), k3.m.i32(2), k3.m.i32(3));
        let m0 = k3.m.call(k3.b, k3.reads, vec![p0, p0]);
        let m1 = k3.m.call(k3.b, k3.reads, vec![p0, p1]);
        let m2 = k3.m.call(k3.b, k3.reads, vec![p0, p2]);
        let m3 = k3.m.call(k3.b, k3.reads, vec![p0, p3]);
        let fa = k3.m.cmp(k3.b, pred::NE, m0, p0);
        let fb = k3.m.cmp(k3.b, pred::NE, m1, p0);
        let fc_early = k3.m.cmp(k3.b, pred::NE, m2, p0);
        let u_and = k3.m.bin(k3.b, Bin::And, fa, fb);
        let sel_and = k3.m.select(k3.b, fc_early, fa, u_and);
        let u_multi = k3.m.bin(k3.b, Bin::And, fa, fb);
        let sel_multi = k3.m.select(k3.b, fc_early, fa, u_multi);
        let u_late = k3.m.bin(k3.b, Bin::And, fa, fb);
        let fc_late = k3.m.cmp(k3.b, pred::NE, m3, p0);
        let sel_late = k3.m.select(k3.b, fc_late, fa, u_late);
        let w_u_multi = k3.m.select(k3.b, u_multi, p1, p0);
        let w_sel_multi = k3.m.select(k3.b, sel_multi, p1, p0);
        let w_sel_late = k3.m.select(k3.b, sel_late, p1, p0);
        k3.m.call(k3.b, k3.writes, vec![w_u_multi, w_sel_multi]);
        k3.m.call(k3.b, k3.writes, vec![w_sel_late, p0]);
        let bf_t = k3.m.new_block();
        let bf_f = k3.m.new_block();
        let bf2_t = k3.m.new_block();
        let bf2_f = k3.m.new_block();
        k3.m.terminate(k3.b, Term::CondBr(sel_and, bf_t, bf_f));
        let check_a_t = k3.m.select(bf_t, fa, p1, p0);
        k3.m.call(bf_t, k3.writes, vec![check_a_t, p0]);
        k3.m.terminate(bf_t, Term::Ret);
        let u_or = k3.m.bin(bf_f, Bin::Or, fa, fb);
        let sel_or = k3.m.select(bf_f, fc_early, u_or, fa);
        k3.m.terminate(bf_f, Term::CondBr(sel_or, bf2_t, bf2_f));
        k3.m.call(bf2_t, k3.writes, vec![p1, p0]);
        k3.m.terminate(bf2_t, Term::Ret);
        let check_a_f = k3.m.select(bf2_f, fa, p1, p2);
        k3.m.call(bf2_f, k3.writes, vec![check_a_f, p0]);
        k3.m.terminate(bf2_f, Term::Ret);

        let before = k3.m.insts.len();
        k3.m.optimise_with(FOLD | FACTS | DEAD, 0, clean(CLEAN_SELECTS));
        assert_eq!(k3.m.insts.len(), before, "factor_select_i1 must allocate zero instructions");
        assert!(matches!(op_of(&k3.m, u_and), Op::Bin(Bin::Or, x, y) if *x == fc_early && *y == fb));
        assert!(matches!(op_of(&k3.m, sel_and), Op::Bin(Bin::And, x, y) if *x == fa && *y == u_and));
        assert_eq!(stores(&k3.m, bf_t), [[p1, p0]], "factored And unlocks learn(a=true)");
        assert!(matches!(op_of(&k3.m, u_or), Op::Bin(Bin::And, x, y) if *x == fc_early && *y == fb));
        assert!(matches!(op_of(&k3.m, sel_or), Op::Bin(Bin::Or, x, y) if *x == fa && *y == u_or));
        assert_eq!(stores(&k3.m, bf2_f), [[p2, p0]], "factored Or unlocks learn(a=false)");
        assert!(matches!(op_of(&k3.m, u_multi), Op::Bin(Bin::And, x, y) if *x == fa && *y == fb));
        assert!(matches!(op_of(&k3.m, sel_multi), Op::Select(cc, tt, ff) if *cc == fc_early && *tt == fa && *ff == u_multi));
        assert!(matches!(op_of(&k3.m, u_late), Op::Bin(Bin::And, x, y) if *x == fa && *y == fb));
        assert!(matches!(op_of(&k3.m, sel_late), Op::Select(cc, tt, ff) if *cc == fc_late && *tt == fa && *ff == u_late));
        k3.m.write();
    }

    /// Evaluates the i32/i1 select and logic tree `v` for the inputs `env` (by instruction).
    fn eval_tree(m: &Module, v: V, env: &HashMap<u32, i64>) -> i64 {
        match v {
            V::Const(_) => {
                let (bits, x) = m.int_k(v).expect("an integer constant");
                if bits == 1 { x as i64 } else { x as i32 as i64 }
            }
            V::Inst(i) => {
                if let Some(&x) = env.get(&i) {
                    return x;
                }
                match m.insts[i as usize].op {
                    Op::Select(c, t, f) => {
                        if eval_tree(m, c, env) != 0 { eval_tree(m, t, env) } else { eval_tree(m, f, env) }
                    }
                    Op::Bin(Bin::And, a, b) => eval_tree(m, a, env) & eval_tree(m, b, env),
                    Op::Bin(Bin::Or, a, b) => eval_tree(m, a, env) | eval_tree(m, b, env),
                    ref op => panic!("unexpected {op:?}"),
                }
            }
            _ => panic!("unexpected value"),
        }
    }

    /// bogdy's `simplify_select_trees` shapes: the module, its stored values, the select of
    /// shape 3, the conditions and the three integer inputs.
    fn select_shapes() -> (Module, Vec<V>, V, Vec<u32>, Vec<u32>) {
        let mut k = kit();
        let p0 = k.m.i32(0);
        let one = k.m.i32(1);
        let ins: Vec<V> = (0..6)
            .map(|n| {
                let n = k.m.i32(n);
                k.m.call(k.b, k.reads, vec![p0, n])
            })
            .collect();
        let c: Vec<V> = (0..3).map(|n| k.m.cmp(k.b, pred::NE, ins[n], p0)).collect();
        let (a, b, x) = (ins[3], ins[4], ins[5]);
        // 1. select(c0, select(c1, a, b), b)
        let s1i = k.m.select(k.b, c[1], a, b);
        let s1 = k.m.select(k.b, c[0], s1i, b);
        // 2. select(c0, a, select(c1, a, b))
        let s2i = k.m.select(k.b, c[1], a, b);
        let s2 = k.m.select(k.b, c[0], a, s2i);
        // 3. select(c0, or(c1, c2), c2) on i1
        let s3i = k.m.bin(k.b, Bin::Or, c[1], c[2]);
        let s3 = k.m.select(k.b, c[0], s3i, c[2]);
        // 4. select(c0, select(c1, x, a), select(c1, x, b)); select(c0, and(x, a), and(b, x))
        let s4a = k.m.select(k.b, c[1], x, a);
        let s4b = k.m.select(k.b, c[1], x, b);
        let s4 = k.m.select(k.b, c[0], s4a, s4b);
        let s5a = k.m.bin(k.b, Bin::And, x, a);
        let s5b = k.m.bin(k.b, Bin::And, b, x);
        let s5 = k.m.select(k.b, c[0], s5a, s5b);
        let s3w = k.m.select(k.b, s3, one, p0);
        let outs = vec![s1, s2, s3w, s4, s5];
        for &o in &outs {
            k.m.call(k.b, k.writes, vec![o, p0]);
        }
        k.m.terminate(k.b, Term::Ret);
        let id = |v: &V| match v {
            V::Inst(i) => *i,
            _ => unreachable!(),
        };
        let conds = c.iter().map(id).collect();
        let inputs = ins[3..].iter().map(id).collect();
        (k.m, outs, s3, conds, inputs)
    }

    /// bogdy's `simplify_select_trees` shapes give the same value for every input, and no
    /// select is left with a select arm.
    #[test]
    fn simplify_select_trees_collapses_each_shape_exactly() {
        let (orig, outs, _, conds, inputs) = select_shapes();
        let (mut m, _, s3, _, _) = select_shapes();
        assert!(m.simplify_select_trees());
        assert!(matches!(op_of(&m, s3), Op::Bin(Bin::Or, ..)), "shape 3 is an or");
        for (n, &o) in outs.iter().enumerate() {
            if let Op::Select(_, t, f) = op_of(&m, o) {
                for arm in [*t, *f] {
                    let nested = matches!(arm, V::Inst(j) if matches!(m.insts[j as usize].op, Op::Select(..)));
                    assert!(!nested || n == 3, "shape {n} still nested");
                }
            }
        }
        for bits in 0..8u32 {
            for vals in [[5i64, 9, 12], [0, 3, 3], [-1, 6, 0]] {
                let mut env = HashMap::new();
                for (k, &c) in conds.iter().enumerate() {
                    env.insert(c, i64::from(bits >> k & 1));
                }
                for (k, &i) in inputs.iter().enumerate() {
                    env.insert(i, vals[k]);
                }
                for &o in &outs {
                    assert_eq!(eval_tree(&m, o, &env), eval_tree(&orig, o, &env), "bits {bits} vals {vals:?}");
                }
            }
        }
        m.write();
    }

    /// bogdy's legacy-multiply guard fold: the guard of an integer converted to float and
    /// scaled by a positive normal constant goes; a float of other origin, a negative or a
    /// denormal scale keep theirs; off, every guard stays.
    #[test]
    fn scaled_integer_guards_fold_only_for_converted_integers_and_positive_normal_scales() {
        let build = || {
            let mut k = kit();
            let p0 = k.m.i32(0);
            let f32t = k.m.float();
            let i32t = k.m.int(32);
            let zero = k.m.f32(0);
            let n = k.m.call(k.b, k.reads, vec![p0, p0]);
            let ui = k.m.cast(k.b, Cast::UiToFp, n, f32t);
            let si = k.m.cast(k.b, Cast::SiToFp, n, f32t);
            let raw = k.m.cast(k.b, Cast::Bitcast, n, f32t);
            let mut sels = Vec::new();
            for (a, scale) in [(ui, 0.5f32), (si, 255.0), (raw, 0.5), (ui, -2.0), (ui, f32::from_bits(1))] {
                let s = k.m.f32(scale.to_bits());
                let prod = k.m.bin(k.b, Bin::Mul, a, s);
                let z = k.m.cmp(k.b, pred::OEQ, a, zero);
                let sel = k.m.select(k.b, z, zero, prod);
                let bits = k.m.cast(k.b, Cast::Bitcast, sel, i32t);
                k.m.call(k.b, k.writes, vec![bits, p0]);
                sels.push((sel, prod, bits));
            }
            k.m.terminate(k.b, Term::Ret);
            (k.m, sels)
        };
        let cast_of = |m: &Module, bits: V| match op_of(m, bits) {
            Op::Cast(Cast::Bitcast, v) => *v,
            op => panic!("{op:?}"),
        };
        let (mut m, sels) = build();
        m.optimise_with(FOLD | DEAD, 0, clean(CLEAN_GUARDS));
        let folded: Vec<bool> = sels.iter().map(|&(_, prod, bits)| cast_of(&m, bits) == prod).collect();
        assert_eq!(folded, [true, true, false, false, false]);
        m.write();
        let (mut m, sels) = build();
        m.optimise_with(FOLD | DEAD, 0, Extra::default());
        assert!(sels.iter().all(|&(sel, _, bits)| cast_of(&m, bits) == sel), "off: every guard stays");
    }

    /// `LARP_SHADER_LMB_OPT=legacy`: a legacy multiply's zero test goes only where it can never
    /// hold. Stays: a factor that may be zero (a read), `a + 1.0` with `a` unbounded (larp-more-
    /// better's bound arithmetic takes it as at least 1e-18: `a = -1` makes it 0),
    /// `saturate(x)` (may be 0). (A denormal constant factor is FOLD's: two constants compare
    /// at once.)
    #[test]
    fn lmb_legacy_guards_go_only_where_the_zero_test_cannot_hold() {
        let build = || {
            let mut k = kit();
            let p0 = k.m.i32(0);
            let f32t = k.m.float();
            let i32t = k.m.int(32);
            let zero = k.m.f32(0);
            let n = k.m.call(k.b, k.reads, vec![p0, p0]);
            let x = k.m.cast(k.b, Cast::Bitcast, n, f32t);
            let n2 = k.m.call(k.b, k.reads, vec![p0, p0]);
            let y = k.m.cast(k.b, Cast::Bitcast, n2, f32t);
            let one = k.m.f32(1.0f32.to_bits());
            let k2 = k.m.f32(2.0f32.to_bits());
            // x * x + 2 (an FMad of a square and a positive normal): never zero
            let fmad_ty = k.m.func_ty(f32t, vec![i32t, f32t, f32t, f32t]);
            k.m.ptr(fmad_ty);
            let fmad = k.m.function("dx.op.tertiary.f32", fmad_ty, Some(Attr::ReadNone), false);
            let c46 = k.m.i32(46);
            let sq2 = k.m.call(k.b, fmad, vec![c46, x, x, k2]);
            let un_ty = k.m.func_ty(f32t, vec![i32t, f32t]);
            k.m.ptr(un_ty);
            let unary = k.m.function("dx.op.unary.f32", un_ty, Some(Attr::ReadNone), false);
            let c7 = k.m.i32(7);
            let sat = k.m.call(k.b, unary, vec![c7, x]);
            let c6 = k.m.i32(6);
            let abs_sq2 = k.m.call(k.b, unary, vec![c6, sq2]);
            let neg_sq2 = k.m.bin(k.b, Bin::Sub, zero, abs_sq2);
            let a_plus_1 = k.m.bin(k.b, Bin::Add, x, one);
            let mut sels = Vec::new();
            // (a, b, both tests): which tests stay
            for (a, b) in [(sq2, neg_sq2), (sq2, y), (a_plus_1, sq2), (sat, sq2)] {
                let prod = k.m.bin(k.b, Bin::Mul, a, b);
                let za = k.m.cmp(k.b, pred::OEQ, a, zero);
                let zb = k.m.cmp(k.b, pred::OEQ, b, zero);
                let z = k.m.bin(k.b, Bin::Or, za, zb);
                let sel = k.m.select(k.b, z, zero, prod);
                let bits = k.m.cast(k.b, Cast::Bitcast, sel, i32t);
                k.m.call(k.b, k.writes, vec![bits, p0]);
                sels.push((sel, prod, za, zb, bits));
            }
            k.m.terminate(k.b, Term::Ret);
            (k.m, sels)
        };
        let lmb = Extra { lmb: LMB_LEGACY, ..Extra::default() };
        let (mut m, sels) = build();
        m.optimise_with(FOLD | DEAD, 0, lmb);
        let form: Vec<&str> = sels
            .iter()
            .map(|&(_, prod, za, zb, bits)| {
                let Op::Cast(Cast::Bitcast, v) = *op_of(&m, bits) else { panic!() };
                if v == prod {
                    return "product";
                }
                match op_of(&m, v) {
                    Op::Select(c, _, _) if *c == za => "a test",
                    Op::Select(c, _, _) if *c == zb => "b test",
                    Op::Select(..) => "both",
                    op => panic!("{op:?}"),
                }
            })
            .collect();
        assert_eq!(form, ["product", "b test", "a test", "a test"]);
        m.write();
        let (mut m, sels) = build();
        m.optimise_with(FOLD | DEAD, 0, Extra::default());
        assert!(
            sels.iter().all(|&(sel, _, _, _, bits)| matches!(op_of(&m, bits), Op::Cast(_, v) if *v == sel)),
            "off: every guard stays"
        );
    }

    /// bogdy's barrier de-duplication: a barrier covered by its neighbour goes, one with a
    /// store or a read between stays, and off nothing goes.
    #[test]
    fn covered_back_to_back_barriers_go_and_memory_between_keeps_them() {
        let build = || {
            let mut k = kit();
            let i32t = k.m.int(32);
            let void = k.m.void();
            let bty = k.m.func_ty(void, vec![i32t, i32t]);
            k.m.ptr(bty);
            let barrier = k.m.function("dx.op.barrier", bty, Some(Attr::NoDuplicate), false);
            let (op, p0) = (k.m.i32(80), k.m.i32(0));
            let modes = [k.m.i32(9), k.m.i32(1), k.m.i32(3), k.m.i32(11)];
            // 9 then 1 (covered: goes); 3 after a read (stays); 11 covers the 3 before it
            // with nothing between (the 3 goes).
            k.m.call(k.b, barrier, vec![op, modes[0]]);
            let x = k.m.bin(k.b, Bin::Add, p0, p0);
            k.m.call(k.b, barrier, vec![op, modes[1]]);
            let r = k.m.call(k.b, k.reads, vec![x, p0]);
            k.m.call(k.b, barrier, vec![op, modes[2]]);
            k.m.call(k.b, barrier, vec![op, modes[3]]);
            k.m.call(k.b, k.writes, vec![r, p0]);
            k.m.terminate(k.b, Term::Ret);
            (k.m, k.b)
        };
        let modes = |m: &Module, b: usize| -> Vec<u32> {
            m.blocks[b].body.iter().filter_map(|&i| m.barrier_mode(i)).collect()
        };
        let (mut m, b) = build();
        m.optimise_with(ALL, 0, clean(CLEAN_BARRIERS));
        assert_eq!(modes(&m, b), [9, 11]);
        m.write();
        let (mut m, b) = build();
        m.optimise_with(ALL, 0, Extra::default());
        assert_eq!(modes(&m, b), [9, 1, 3, 11]);
    }

    fn raw(s: &mut crate::emit::shader::Shader, b: usize, handle: V, address: V, float: bool) -> V {
        let unused = s.m.undef(s.t.i32);
        let one = s.m.i8(1);
        let four = s.m.i32(4);
        let (name, ret) = if float {
            ("rawBufferLoad.f32", s.t.res_ret)
        } else {
            let i32t = s.t.i32;
            ("rawBufferLoad.i32", s.m.ty(TypeDef::Struct(Some("dx.types.ResRet.i32".into()), vec![i32t; 5])))
        };
        s.op(b, name, Attr::ReadOnly, ret, 139, &[handle, address, unused, one, four])
    }

    fn calls(m: &Module, b: usize, name: &str) -> Vec<V> {
        m.blocks[b]
            .body
            .iter()
            .copied()
            .filter(|&i| matches!(&m.insts[i as usize].op, Op::Call(f, _) if m.funcs[*f as usize].name == name))
            .map(V::Inst)
            .collect()
    }

    fn mask_of(m: &Module, v: V) -> Option<(u32, u64)> {
        match op_of(m, v) {
            Op::Call(_, args) => m.int_k(args[4]),
            _ => None,
        }
    }

    fn loads(bits: u8) -> Extra {
        Extra { loads: bits, ..Extra::default() }
    }

    /// bogdy's `coalesces_two_three_and_four_raw_dwords_with_original_extracts`.
    #[test]
    fn coalesces_two_three_and_four_raw_dwords_with_original_extracts() {
        use crate::emit::shader::Shader;
        for float in [false, true] {
            for width in 2..=4 {
                for on in [false, true] {
                    let mut s = Shader::new(false);
                    let b = s.entry;
                    let handle = s.root_srv_handle(3);
                    let ptr = s.m.global("offset", s.t.i32, 3);
                    let at = s.m.load(b, ptr);
                    let bound = s.m.i32(0xfffc);
                    let base = s.m.bin(b, Bin::And, at, bound);
                    let mut reads = Vec::new();
                    let mut extracts = Vec::new();
                    for n in 0..width {
                        let delta = s.m.i32(4 * n);
                        let at = if n == 0 { base } else { s.m.bin(b, Bin::Add, base, delta) };
                        let read = raw(&mut s, b, handle, at, float);
                        reads.push(read);
                        extracts.push(s.m.extract(b, read, 0));
                    }
                    s.m.terminate(b, Term::Ret);
                    s.m.optimise_with(LOADS, 0, loads(if on { LOADS_READS } else { 0 }));
                    let name = if float { "dx.op.rawBufferLoad.f32" } else { "dx.op.rawBufferLoad.i32" };
                    if !on {
                        assert_eq!(calls(&s.m, b, name), reads);
                        continue;
                    }
                    assert_eq!(calls(&s.m, b, name), [reads[0]]);
                    assert_eq!(mask_of(&s.m, reads[0]), Some((8, (1 << width) - 1)));
                    for (n, v) in extracts.into_iter().enumerate() {
                        assert!(matches!(op_of(&s.m, v), Op::Extract(r, lane) if *r == reads[0] && *lane == n as u32));
                    }
                }
            }
        }
    }

    /// bogdy's `raw_widening_accepts_or_offsets_only_when_they_cannot_overlap`.
    #[test]
    fn raw_widening_accepts_or_offsets_only_when_they_cannot_overlap() {
        use crate::emit::shader::Shader;
        for aligned in [false, true] {
            let mut s = Shader::new(false);
            let b = s.entry;
            let handle = s.root_srv_handle(3);
            let ptr = s.m.global("offset", s.t.i32, 3);
            let at = s.m.load(b, ptr);
            let bound = s.m.i32(if aligned { 0xfff0 } else { 0xfff8 });
            let base = s.m.bin(b, Bin::And, at, bound);
            let (four, eight, twelve) = (s.m.i32(4), s.m.i32(8), s.m.i32(12));
            let b4 = s.m.bin(b, Bin::Add, base, four);
            let b8 = s.m.bin(b, Bin::Or, eight, base);
            let b12 = s.m.bin(b, Bin::Or, base, twelve);
            let first = raw(&mut s, b, handle, base, false);
            let second = raw(&mut s, b, handle, b4, false);
            let third = raw(&mut s, b, handle, b8, false);
            let fourth = raw(&mut s, b, handle, b12, false);
            let value = s.m.extract(b, fourth, 0);
            s.m.terminate(b, Term::Ret);
            s.m.optimise_with(LOADS, 0, loads(LOADS_READS));
            let name = "dx.op.rawBufferLoad.i32";
            let (remaining, mask, read, lane) =
                if aligned { (vec![first], 15, first, 3) } else { (vec![first, third, fourth], 3, fourth, 0) };
            assert!(!remaining.contains(&second));
            assert_eq!(calls(&s.m, b, name), remaining);
            assert_eq!(mask_of(&s.m, first), Some((8, mask)));
            assert!(matches!(op_of(&s.m, value), Op::Extract(r, n) if (*r, *n) == (read, lane)));
        }
    }

    /// bogdy's `joins_adjacent_masked_reads_and_offsets_each_extract`, and the trailing-lane
    /// trim keeping leading lanes.
    #[test]
    fn joins_adjacent_masked_reads_and_trims_only_trailing_lanes() {
        use crate::emit::shader::Shader;
        let mut s = Shader::new(false);
        let b = s.entry;
        let handle = s.root_srv_handle(3);
        let zero = s.m.i32(0);
        let eight = s.m.i32(8);
        let mask2 = s.m.i8(3);
        let reads = [raw(&mut s, b, handle, zero, false), raw(&mut s, b, handle, eight, false)];
        let mut extracts = Vec::new();
        for read in reads {
            let V::Inst(i) = read else { unreachable!() };
            let Op::Call(_, args) = &mut s.m.insts[i as usize].op else { unreachable!() };
            args[4] = mask2;
            extracts.push(s.m.extract(b, read, 0));
            extracts.push(s.m.extract(b, read, 1));
        }
        s.m.terminate(b, Term::Ret);
        s.m.optimise_with(LOADS, 0, loads(LOADS_READS));
        let name = "dx.op.rawBufferLoad.i32";
        assert_eq!(calls(&s.m, b, name), [reads[0]]);
        assert_eq!(mask_of(&s.m, reads[0]), Some((8, 15)));
        for (lane, v) in extracts.into_iter().enumerate() {
            assert!(matches!(op_of(&s.m, v), Op::Extract(r, n) if *r == reads[0] && *n == lane as u32));
        }

        // Lane 1 of a 4-lane read used alone: lanes 2 and 3 go, lane 0 stays.
        let mut s = Shader::new(false);
        let b = s.entry;
        let handle = s.root_srv_handle(3);
        let zero = s.m.i32(0);
        let read = raw(&mut s, b, handle, zero, false);
        let mask4 = s.m.i8(15);
        let V::Inst(i) = read else { unreachable!() };
        let Op::Call(_, args) = &mut s.m.insts[i as usize].op else { unreachable!() };
        args[4] = mask4;
        let x = s.m.extract(b, read, 1);
        let ptr = s.m.global("out", s.t.i32, 3);
        s.m.store(b, ptr, x);
        s.m.terminate(b, Term::Ret);
        s.m.optimise_with(LOADS | DEAD, 0, loads(LOADS_READS));
        assert_eq!(mask_of(&s.m, read), Some((8, 3)));
    }

    /// larpcity #5460's `coalesce_raw_loads`: scalar reads of a host table at constant
    /// offsets 0, 4 and 8 become one 3-dword read; a store between them splits the run.
    #[test]
    fn host_table_scalar_loads_coalesce_until_a_store() {
        use crate::emit::shader::Shader;
        for store_between in [false, true] {
            let mut s = Shader::new(false);
            let b = s.entry;
            let handle = s.root_srv_handle(SLOT_TABLES);
            let ptr = s.m.global("out", s.t.i32, 3);
            let mut reads = Vec::new();
            let mut values = Vec::new();
            for n in 0..3u32 {
                let at = s.m.i32(4 * n);
                let r = raw(&mut s, b, handle, at, false);
                reads.push(r);
                let v = s.m.extract(b, r, 0);
                values.push(v);
                if store_between && n == 0 {
                    s.m.store(b, ptr, v);
                }
            }
            for &v in &values {
                s.m.store(b, ptr, v);
            }
            s.m.terminate(b, Term::Ret);
            s.m.optimise_with(FOLD | LOADS | DEAD, 0, loads(LOADS_WIDE));
            let name = "dx.op.rawBufferLoad.i32";
            if store_between {
                assert_eq!(calls(&s.m, b, name), [reads[0], reads[1]]);
                assert_eq!(mask_of(&s.m, reads[1]), Some((8, 3)));
            } else {
                assert_eq!(calls(&s.m, b, name), [reads[0]]);
                assert_eq!(mask_of(&s.m, reads[0]), Some((8, 7)));
                assert!(matches!(op_of(&s.m, values[2]), Op::Extract(r, 2) if *r == reads[0]));
            }
            s.m.write();
        }
    }

    /// bogdy's DOM_LOADS: a raw SRV read in a block below the same read is that read while no
    /// path between them writes; a write between, or the switch off, keeps both.
    #[test]
    fn dominated_raw_srv_reads_reuse_only_without_a_write_between() {
        use crate::emit::shader::Shader;
        for (dom, write) in [(true, false), (true, true), (false, false)] {
            let mut s = Shader::new(false);
            let entry = s.entry;
            let right = s.m.new_block();
            let left = s.m.new_block();
            let handle = s.root_srv_handle(3);
            let ptr = s.m.global("varying", s.t.i32, 3);
            let i = s.m.load(entry, ptr);
            let bound = s.m.i32(252);
            let at = s.m.bin(entry, Bin::And, i, bound);
            let zero = s.m.i32(0);
            let cond = s.m.cmp(entry, pred::NE, i, zero);
            let first = raw(&mut s, entry, handle, at, false);
            let x0 = s.m.extract(entry, first, 0);
            if write {
                s.m.store(entry, ptr, x0);
            }
            s.m.terminate(entry, Term::CondBr(cond, left, right));
            s.m.store(left, ptr, x0);
            s.m.terminate(left, Term::Ret);
            let again = raw(&mut s, right, handle, at, false);
            let x1 = s.m.extract(right, again, 0);
            s.m.store(right, ptr, x1);
            s.m.terminate(right, Term::Ret);
            s.m.optimise_with(LOADS | REUSE | DEAD, 0, loads(if dom { LOADS_DOM } else { 0 }));
            let name = "dx.op.rawBufferLoad.i32";
            if dom && !write {
                assert!(calls(&s.m, right, name).is_empty());
                assert!(matches!(op_of(&s.m, x1), Op::Extract(r, 0) if *r == first));
            } else {
                assert_eq!(calls(&s.m, right, name), [again]);
            }
            s.m.write();
        }
    }

    // ---- build 82: AMD RDNA 3/4 workarounds (bogdy v2.4.0 `amd_branches.rs` tests) ----

    /// The shape of dd24ff46af3ae6ee's two record searches, cut down: `count == 0` skips the
    /// first search with "not found" (-1), the join of that with what it found is asked
    /// whether it is -1, and the "found" side tests `count == 0` again (or, without
    /// `second_on_same_test`, another value). Returns the module and (skip, body, work, exit).
    fn searches(second_on_same_test: bool) -> (Module, [usize; 4]) {
        let mut m = Module::default();
        let i32t = m.int(32);
        let tid_ty = m.func_ty(i32t, vec![i32t, i32t]);
        let tid_fn = m.function("dx.op.threadId.i32", tid_ty, Some(Attr::ReadNone), false);
        let void_ty = m.void();
        let barrier_ty = m.func_ty(void_ty, vec![i32t, i32t]);
        let barrier_fn = m.function("dx.op.barrier", barrier_ty, Some(Attr::NoUnwind), false);
        let [entry, skip, search, join, body, skip2, work, exit] = [(); 8].map(|_| m.new_block());
        let (op_tid, op_bar, zero, one, seven, none) = (m.i32(93), m.i32(80), m.i32(0), m.i32(1), m.i32(7), m.i32(u32::MAX));
        let count = m.call(entry, tid_fn, vec![op_tid, zero]);
        let empty = m.cmp(entry, pred::EQ, count, zero);
        m.terminate(entry, Term::CondBr(empty, skip, search));
        m.terminate(skip, Term::Br(join));
        let found = m.bin(search, Bin::Add, count, one);
        m.terminate(search, Term::Br(join));
        let record = m.phi(join, i32t);
        m.set_phi(record, vec![(none, skip), (found, search)]);
        let some = m.cmp(join, pred::NE, none, record);
        m.terminate(join, Term::CondBr(some, body, exit));
        let again = if second_on_same_test { empty } else { m.cmp(body, pred::EQ, count, seven) };
        m.bin(body, Bin::Add, record, one);
        m.terminate(body, Term::CondBr(again, skip2, work));
        m.terminate(skip2, Term::Br(exit));
        m.call(work, barrier_fn, vec![op_bar, one]);
        m.terminate(work, Term::Br(exit));
        m.terminate(exit, Term::Ret);
        (m, [skip, body, work, exit])
    }

    /// `searches(second_on_same_test)` optimised as the skinning program, with or without
    /// `LARP_AMD_NEWER_FIXES` (and the CFG steps bogdy always runs).
    fn searched(second_on_same_test: bool, newer_amd: bool) -> (Module, [usize; 4]) {
        let (mut m, blocks) = searches(second_on_same_test);
        let _hash = crate::emit::by_hash::enter_hash(PED_SEARCH_PROGRAM);
        m.optimise_with(FOLD | FACTS, CFG_ALL, Extra { newer_amd, ..Extra::default() });
        (m, blocks)
    }

    /// bogdy's `fold_ped_search` alone (as its test ran, with `thread` off): the repeated test
    /// folds and the skip edge into the join stays. With `LARP_AMD_NEWER_FIXES` both run, as
    /// on bogdy's AMD hosts: `thread` takes the skip straight to the exit first, and the
    /// repeated test is folded all the same.
    #[test]
    fn a_test_made_again_behind_a_not_found_join_is_folded_with_newer_fixes() {
        let (mut m, [skip, body, work, _]) = searches(true);
        let Some(Term::Br(join)) = m.term(skip) else { unreachable!() };
        assert!(m.fold_ped_search());
        assert!(matches!(m.term(skip), Some(Term::Br(to)) if to == join), "the skip still joins the record search");
        assert!(matches!(m.term(body), Some(Term::CondBr(c, ..)) if m.int_k(c) == Some((1, 0))));
        m.optimise_with(FOLD | FACTS, CFG_ALL, Extra::default());
        assert!(!m.reached()[work] || matches!(m.term(body), Some(Term::Br(_))));

        let (m, [_, body, ..]) = searched(true, true);
        assert!(
            !matches!(m.term(body), Some(Term::CondBr(c, ..)) if m.int_k(c).is_none()),
            "the repeated test is folded"
        );
        m.write();
    }

    #[test]
    fn without_newer_fixes_the_test_made_again_stays() {
        let (m, [_, body, ..]) = searched(true, false);
        assert!(matches!(m.blocks[body].term, Some(Term::CondBr(..))));
    }

    #[test]
    fn a_not_found_join_without_a_test_made_again_is_left_alone() {
        let (m, [skip, body, ..]) = searched(false, true);
        let (unchanged, _) = searches(false);
        assert!(matches!(
            (m.blocks[skip].term, unchanged.blocks[skip].term),
            (Some(Term::Br(a)), Some(Term::Br(b))) if a == b
        ));
        assert!(matches!(m.blocks[body].term, Some(Term::CondBr(..))));
    }

    #[test]
    fn plain_branches_exchange_targets_and_keep_the_loop_phi() {
        let mut m = Module::default();
        let [entry, head, end] = [(); 3].map(|_| m.new_block());
        let i1 = m.int(1);
        let cond = m.phi(head, i1);
        let yes = m.bool(true);
        m.terminate(entry, Term::Br(head));
        let not = m.bin(head, Bin::Xor, yes, cond);
        m.set_phi(cond, vec![(yes, entry), (not, head)]);
        m.terminate(head, Term::CondBr(not, head, end));
        m.terminate(end, Term::Ret);
        assert!(m.branch_on_plain_conditions());
        assert!(matches!(m.term(head), Some(Term::CondBr(c, t, f)) if (c, t, f) == (cond, end, head)));
        assert!(!m.branch_on_plain_conditions());
        let V::Inst(p) = cond else { unreachable!() };
        assert!(matches!(&m.insts[p as usize].op, Op::Phi(inc) if inc.as_slice() == [(yes, entry), (not, head)]));
    }

    #[test]
    fn plain_branch_walk_ends_on_cyclic_negations() {
        // (an unreachable block can hold definitions that read each other)
        let mut m = Module::default();
        let [entry, dead, a, b] = [(); 4].map(|_| m.new_block());
        m.terminate(entry, Term::Ret);
        let i1 = m.int(1);
        let x = m.phi(dead, i1);
        let yes = m.bool(true);
        let y = m.bin(dead, Bin::Xor, x, yes);
        let z = m.bin(dead, Bin::Xor, y, yes);
        m.set_phi(x, vec![(z, dead)]);
        m.terminate(dead, Term::CondBr(z, a, b));
        m.terminate(a, Term::Ret);
        m.terminate(b, Term::Ret);
        // z -> y -> x (a phi): two negations, targets back as they were.
        assert!(m.branch_on_plain_conditions());
        assert!(matches!(m.term(dead), Some(Term::CondBr(c, t, f)) if (c, t, f) == (x, a, b)));
        // A cycle of negations only: at most 64 a call, then the call returns.
        let mut m = Module::default();
        let [entry, dead, a, b] = [(); 4].map(|_| m.new_block());
        m.terminate(entry, Term::Ret);
        let yes = m.bool(true);
        let first = m.bin(dead, Bin::Xor, yes, yes);
        let second = m.bin(dead, Bin::Xor, first, yes);
        let V::Inst(f) = first else { unreachable!() };
        m.insts[f as usize].op = Op::Bin(Bin::Xor, second, yes);
        m.terminate(dead, Term::CondBr(second, a, b));
        m.terminate(a, Term::Ret);
        m.terminate(b, Term::Ret);
        assert!(m.branch_on_plain_conditions());
    }

    #[test]
    fn plain_branches_alone_normalize_a_negated_branch_and_drop_its_xor() {
        for plain in [true, false] {
            let (mut m, _) = searches(true);
            let Some(Term::CondBr(c, t, f)) = m.term(0) else { unreachable!() };
            let yes = m.bool(true);
            let not = m.bin(0, Bin::Xor, c, yes);
            m.blocks[0].term = Some(Term::CondBr(not, t, f));
            m.optimise_with(FOLD | DEAD, 0, Extra { plain_branches: plain, ..Extra::default() });
            // The same edges, the condition plain: `t` where `c` is false, as before.
            let expected = if plain { (c, f, t) } else { (not, t, f) };
            assert!(matches!(m.term(0), Some(Term::CondBr(v, a, b)) if (v, a, b) == expected));
            let V::Inst(id) = not else { unreachable!() };
            assert_eq!(m.blocks[0].body.contains(&id), !plain);
        }
    }

    #[test]
    fn an_empty_search_that_can_still_supply_a_record_keeps_the_count_test() {
        let (mut m, [skip, body, ..]) = searches(true);
        let Some(Term::Br(join)) = m.term(skip) else { unreachable!() };
        let extra = m.new_block();
        let zero = m.i32(0);
        let one = m.i32(1);
        let Op::Phi(ref mut incoming) = m.insts[m.blocks[join].phis[0] as usize].op else { unreachable!() };
        incoming.push((one, extra));
        let gate = m.cmp(skip, pred::EQ, zero, one);
        m.blocks[skip].term = Some(Term::CondBr(gate, join, extra));
        m.terminate(extra, Term::Br(join));
        let Some(Term::CondBr(before, ..)) = m.term(body) else { unreachable!() };
        assert!(!m.fold_ped_search());
        assert!(matches!(m.term(body), Some(Term::CondBr(after, ..)) if after == before));
    }

    #[test]
    fn the_ped_search_fold_preserves_exit_phis_and_join_values_used_after_the_search() {
        let (mut m, [skip, _, _, exit]) = searches(true);
        let Some(Term::Br(join)) = m.term(skip) else { unreachable!() };
        let i32t = m.int(32);
        let z = m.i32(0);
        let p = m.phi(exit, i32t);
        let tree = m.dominator_tree();
        let expected: Vec<_> = tree.preds[exit].iter().map(|&from| (z, from)).collect();
        m.set_phi(p, expected.clone());
        let record = V::Inst(m.blocks[join].phis[0]);
        let one = m.i32(1);
        let sum = m.bin(exit, Bin::Add, record, one);
        assert!(m.fold_ped_search());
        assert!(matches!(m.term(skip), Some(Term::Br(b)) if b == join));
        let V::Inst(phi) = p else { unreachable!() };
        let Op::Phi(incoming) = &m.insts[phi as usize].op else { unreachable!() };
        assert_eq!(incoming, &expected);
        let V::Inst(add) = sum else { unreachable!() };
        assert!(matches!(m.insts[add as usize].op, Op::Bin(Bin::Add, v, _) if v == record));
    }

    /// [`Module::known_u32_max`] bounds DXIL's Ubfe (52) by its field's width and leaves Ibfe
    /// (51), whose field is signed, at the type's bound (the opcodes were taken the other way
    /// round before: DXIL 51 is Ibfe, 52 Ubfe).
    #[test]
    fn known_u32_max_bounds_ubfe_not_ibfe() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let fty = k.m.func_ty(i32t, vec![i32t, i32t, i32t, i32t]);
        k.m.ptr(fty);
        let bfe = k.m.function("dx.op.tertiary.i32", fty, Some(Attr::ReadNone), false);
        let ptr = k.m.global("varying", i32t, 3);
        let x = k.m.load(k.b, ptr);
        let (width, offset) = (k.m.i32(4), k.m.i32(3));
        let (ibfe, ubfe) = (k.m.i32(51), k.m.i32(52));
        let signed = k.m.call(k.b, bfe, vec![ibfe, width, offset, x]);
        let unsigned = k.m.call(k.b, bfe, vec![ubfe, width, offset, x]);
        assert_eq!(k.m.known_u32_max(unsigned, 8), 15);
        assert_eq!(k.m.known_u32_max(signed, 8), u32::MAX);
    }

    /// The tests' stand-in for larpcity #6596's `VALUES` pass bit: [`Extra::value_place`] here
    /// (not a `LARP_SHADER_OPT` bit; [`Module::optimise_vp`] takes it out of the passes).
    const VALUES: u32 = 1 << 31;

    impl Module {
        /// [`Module::optimise_placing`] with `passes` in larpcity's form: [`VALUES`] asks for the
        /// value placement, kept where it merges at least `least` instructions.
        fn optimise_vp(&mut self, passes: u32, least: usize) {
            let extra = Extra { value_place: passes & VALUES != 0, ..Extra::default() };
            self.optimise_placing(passes & !VALUES, 0, extra, least);
        }
    }

    /// The value placement at the least number outside tests changes none of the random
    /// modules (none merges 3,000 instructions): each is put back byte for byte.
    #[test]
    fn value_placement_puts_back_every_random_module() {
        let placed = Extra { value_place: true, ..Extra::default() };
        assert_eq!(random_modules_hash(placed), 0xe2bd_bed1_c640_8f85);
    }
    /// The block whose body holds `v` (`usize::MAX`: none).
    fn values_block_of(m: &Module, v: V) -> usize {
        let V::Inst(id) = v else { return usize::MAX };
        (0..m.blocks.len())
            .find(|&b| m.blocks[b].body.contains(&id))
            .unwrap_or(usize::MAX)
    }

    /// `m` after [`Module::place_values`] and the [`REUSE`] that follows
    /// it, whatever share of it they make one.
    fn values_placed(mut m: Module) -> Module {
        let effects = m.effects();
        m.place_values(REUSE, &effects);
        m.merge(REUSE, false);
        m.drop_dead_insts(&effects);
        m
    }

    /// Runs `m` from its entry with every load reading `input`, and gives
    /// what the stores wrote, in order. Integer code only; a value read
    /// before it is made and a division by zero panic.
    fn values_run(m: &Module, input: u32) -> Vec<u32> {
        let mut val: HashMap<u32, u32> = HashMap::new();
        let mut stored = Vec::new();
        let (mut at, mut from) = (0usize, usize::MAX);
        for _ in 0..10_000 {
            let get = |val: &HashMap<u32, u32>, v: V| match v {
                V::Inst(i) => *val
                    .get(&i)
                    .unwrap_or_else(|| panic!("%{i} read before it was made")),
                _ => m.int_value(v).expect("an integer constant") as u32,
            };
            let joined: Vec<(u32, u32)> = m.blocks[at]
                .phis
                .iter()
                .map(|&p| {
                    let Op::Phi(incoming) = &m.insts[p as usize].op else {
                        panic!("a join")
                    };
                    let way = incoming
                        .iter()
                        .find(|x| x.1 == from)
                        .expect("a value for the way in");
                    (p, get(&val, way.0))
                })
                .collect();
            val.extend(joined);
            for &i in &m.blocks[at].body {
                let r = match &m.insts[i as usize].op {
                    Op::Load(_) => input,
                    Op::Store(_, v) => {
                        stored.push(get(&val, *v));
                        continue;
                    }
                    Op::Bin(op, a, b) => {
                        let (a, b) = (get(&val, *a), get(&val, *b));
                        match op {
                            Bin::Add => a.wrapping_add(b),
                            Bin::Mul => a.wrapping_mul(b),
                            Bin::And => a & b,
                            Bin::Or => a | b,
                            Bin::Xor => a ^ b,
                            Bin::UDiv => a.checked_div(b).expect("a division by zero ran"),
                            other => panic!("not evaluated: {other:?}"),
                        }
                    }
                    Op::Cmp(p, a, b) => {
                        let (a, b) = (get(&val, *a), get(&val, *b));
                        u32::from(match *p {
                            pred::NE => a != b,
                            pred::EQ => a == b,
                            pred::IUGT => a > b,
                            pred::IULT => a < b,
                            other => panic!("predicate {other}"),
                        })
                    }
                    other => panic!("not evaluated: {other:?}"),
                };
                val.insert(i, r);
            }
            from = at;
            at = match m.blocks[at].term {
                Some(Term::Br(t)) => t,
                Some(Term::CondBr(c, t, f)) => {
                    if get(&val, c) != 0 {
                        t
                    } else {
                        f
                    }
                }
                _ => return stored,
            };
        }
        panic!("the module did not end");
    }

    struct ValuesTree {
        m: Module,
        /// `x + 1` in the two siblings.
        plus: [V; 2],
        /// The product of the loop's count one sibling alone reads.
        product: V,
        /// The division one sibling guards.
        quotient: V,
        /// What the latch makes of values from before the loop.
        before_loop: V,
        /// What the latch makes of the loop's count.
        in_loop: V,
        blocks: [usize; 7],
    }

    /// A search tree in a loop, as the console code has it. The entry reads
    /// `x`; the header counts `i` to 3; `test` makes a product of `i` that
    /// only `left` reads and branches on `x`'s low bit; `left` and `right`
    /// each make `x + 1` again (and `wide` more times a sum `x + 2`,
    /// `x + 3`, ... and its square, which they store), and `right`
    /// divides by `x` (it runs only where `x`
    /// is odd, so not zero); the latch stores what they joined plus a sum
    /// of `x` made in the loop; the exit stores `i`.
    fn values_tree(wide: u32) -> ValuesTree {
        let mut k = kit();
        let i32t = k.m.int(32);
        let ptr = k.m.global("varying", i32t, 3);
        let entry = k.b;
        let [header, test, left, right, latch, exit] = [(); 6].map(|()| k.m.new_block());
        let (zero, one, three, seven) = (k.m.i32(0), k.m.i32(1), k.m.i32(3), k.m.i32(7));
        let x = k.m.load(entry, ptr);
        k.m.terminate(entry, Term::Br(header));
        let i = k.m.phi(header, i32t);
        let more = k.m.cmp(header, pred::IULT, i, three);
        k.m.terminate(header, Term::CondBr(more, test, exit));
        let product = k.m.bin(test, Bin::Mul, i, seven);
        let low = k.m.bin(test, Bin::And, x, one);
        let odd = k.m.cmp(test, pred::NE, low, zero);
        k.m.terminate(test, Term::CondBr(odd, right, left));
        let side = |k: &mut Kit, b: usize| {
            let plus = k.m.bin(b, Bin::Add, x, one);
            for n in 0..wide {
                let step = k.m.i32(2 + n);
                let more = k.m.bin(b, Bin::Add, x, step);
                let twice = k.m.bin(b, Bin::Mul, more, more);
                k.m.store(b, ptr, twice);
            }
            plus
        };
        let plus_l = side(&mut k, left);
        let sum_l = k.m.bin(left, Bin::Add, plus_l, product);
        k.m.terminate(left, Term::Br(latch));
        let plus_r = side(&mut k, right);
        let quotient = k.m.bin(right, Bin::UDiv, seven, x);
        let sum_r = k.m.bin(right, Bin::Add, plus_r, quotient);
        k.m.terminate(right, Term::Br(latch));
        let joined = k.m.phi(latch, i32t);
        k.m.set_phi(joined, vec![(sum_l, left), (sum_r, right)]);
        let before_loop = k.m.bin(latch, Bin::Xor, x, three);
        let in_loop = k.m.bin(latch, Bin::Add, before_loop, i);
        let out = k.m.bin(latch, Bin::Add, joined, in_loop);
        k.m.store(latch, ptr, out);
        let next = k.m.bin(latch, Bin::Add, i, one);
        k.m.terminate(latch, Term::Br(header));
        k.m.set_phi(i, vec![(zero, entry), (next, latch)]);
        k.m.store(exit, ptr, i);
        k.m.terminate(exit, Term::Ret);
        ValuesTree {
            m: k.m,
            plus: [plus_l, plus_r],
            product,
            quotient,
            before_loop,
            in_loop,
            blocks: [entry, header, test, left, right, latch, exit],
        }
    }

    /// The `x + 1` both siblings make becomes one instruction above the
    /// loop its operand is outside of; the product one sibling reads goes
    /// down into it; a division stays behind its branch; what reads only
    /// values from before the loop is made before the loop and does not go
    /// back into it; what reads the loop's count stays in the loop.
    #[test]
    fn values_are_placed_once_between_their_operands_and_their_readers() {
        let t = values_tree(0);
        let [entry, _header, _test, left, right, latch, _exit] = t.blocks;
        let m = values_placed(t.m);
        let made: Vec<usize> = t
            .plus
            .iter()
            .map(|&v| values_block_of(&m, v))
            .filter(|&b| b != usize::MAX)
            .collect();
        assert_eq!(made, [entry], "one x + 1, above the loop");
        assert_eq!(
            values_block_of(&m, t.product),
            left,
            "read by one sibling: made there"
        );
        assert_eq!(
            values_block_of(&m, t.quotient),
            right,
            "a division stays behind its branch"
        );
        assert_eq!(
            values_block_of(&m, t.before_loop),
            entry,
            "not back into the loop"
        );
        assert_eq!(
            values_block_of(&m, t.in_loop),
            latch,
            "reads the loop's count"
        );
        m.write();
    }

    /// Placement is exact: for every input the stores write what they
    /// wrote without it. The division by `x` never runs where `x` is even
    /// (zero included), and no value is read before it is made.
    #[test]
    fn value_placement_stores_what_the_module_stored() {
        for wide in [0, 6] {
            let plain = values_tree(wide).m;
            let placed = values_placed(values_tree(wide).m);
            for input in (0..64).chain([u32::MAX, u32::MAX - 1, 0x8000_0000, 12345]) {
                let want = values_run(&plain, input);
                assert_eq!(
                    want.len(),
                    4 + 3 * wide as usize,
                    "three rounds and the exit"
                );
                assert_eq!(
                    values_run(&placed, input),
                    want,
                    "input {input}, wide {wide}"
                );
            }
        }
        // And through the whole pass, with every other pass and the merge
        // walk that follows a kept placement.
        let plain = values_tree(6).m;
        let mut kept = values_tree(6).m;
        kept.optimise_vp(MODULE | VALUES, 0);
        let mut without = values_tree(6).m;
        without.optimise_vp(MODULE, 0);
        assert_ne!(kept.write(), without.write(), "the placement is kept");
        let mut both = values_tree(6).m;
        both.optimise_vp(ALL | VALUES, 0);
        for input in (0..64).chain([u32::MAX, u32::MAX - 1, 0x8000_0000, 12345]) {
            assert_eq!(
                values_run(&kept, input),
                values_run(&plain, input),
                "input {input}"
            );
            assert_eq!(
                values_run(&both, input),
                values_run(&plain, input),
                "input {input}"
            );
        }
    }

    /// [`VALUES`] keeps the placement only in a program in which it merges
    /// at least [`VALUES_MIN_MERGED`] instructions: one below that number,
    /// however large the share, is written byte for byte as without the
    /// pass. (The other tests of a kept placement use small modules and
    /// ask for no least number.)
    #[test]
    fn values_pass_is_kept_only_where_much_is_merged() {
        let base = REUSE | DEAD;
        let live = |wide: u32, placed: bool| {
            let mut m = values_tree(wide).m;
            m.optimise_vp(if placed { base | VALUES } else { base }, 0);
            let effects = m.effects();
            m.live_count(&effects)
        };
        let write = |wide: u32, passes: u32| {
            let mut m = values_tree(wide).m;
            m.optimise_vp(passes, VALUES_MIN_MERGED);
            m.write()
        };
        // A tree `wide` merges 2 * wide + 1 instructions, a third of it.
        let under = (VALUES_MIN_MERGED as u32 - 2) / 2;
        let over = VALUES_MIN_MERGED as u32 / 2;
        for wide in [under, over] {
            assert_eq!(live(wide, false) - live(wide, true), 2 * wide as usize + 1);
        }
        assert!(2 * under as usize + 1 < VALUES_MIN_MERGED);
        assert!(2 * over as usize + 1 >= VALUES_MIN_MERGED);
        assert_eq!(
            write(under, base | VALUES),
            write(under, base),
            "too few merged: left as it was"
        );
        assert_ne!(
            write(over, base | VALUES),
            write(over, base),
            "enough merged: placed"
        );
    }

    /// [`VALUES`] keeps the placement only in a program that repeats at
    /// least [`VALUES_MIN_SHARE`] percent of its instructions in sibling
    /// branches; another program is written byte for byte as without the
    /// pass, and so is every program while the pass is not asked for.
    #[test]
    fn values_pass_is_kept_only_where_enough_is_shared() {
        let write = |wide: u32, passes: u32| {
            let mut m = values_tree(wide).m;
            m.optimise_vp(passes, 0);
            m.write()
        };
        let base = REUSE | DEAD;
        // 1 of 16 instructions shared: below the least share.
        assert_eq!(
            write(0, base | VALUES),
            write(0, base),
            "little shared: left as it was"
        );
        // 13 of 52 shared.
        assert_ne!(
            write(6, base | VALUES),
            write(6, base),
            "much shared: placed"
        );
        let live = |wide: u32, passes: u32| {
            let mut m = values_tree(wide).m;
            m.optimise_vp(passes, 0);
            let effects = m.effects();
            m.live_count(&effects)
        };
        assert_eq!(live(0, base), 16);
        assert_eq!(live(0, base | VALUES), 16);
        assert_eq!(live(6, base), 52);
        assert_eq!(live(6, base | VALUES), 39);
        assert!(13 * 100 >= 52 * VALUES_MIN_SHARE && 100 < 16 * VALUES_MIN_SHARE);
        // Not asked for by `Extra::default()` (the switch's own default is on, `emit::opt_extra`),
        // and without REUSE nothing is shared.
        assert!(!Extra::default().value_place);
        assert_eq!(write(6, DEAD | VALUES), write(6, DEAD));
    }

    /// The merge walk after a kept placement folds what came down under
    /// its branch. `select(odd, x + 1, x + 2)` is made above the branch on
    /// `odd` and stored where `odd` holds; both sides make the same seven
    /// instructions of `x` (7 of 24 shared, so the placement is kept).
    /// Under the branch the select is `x + 1`, and nothing reads `x + 2`.
    #[test]
    fn values_pass_folds_what_came_down_under_its_branch() {
        let selects = |passes: u32| {
            let mut k = kit();
            let i32t = k.m.int(32);
            let ptr = k.m.global("varying", i32t, 3);
            let entry = k.b;
            let [held, other] = [(); 2].map(|()| k.m.new_block());
            let (zero, one, two, seven) = (k.m.i32(0), k.m.i32(1), k.m.i32(2), k.m.i32(7));
            let x = k.m.load(entry, ptr);
            let low = k.m.bin(entry, Bin::And, x, one);
            let odd = k.m.cmp(entry, pred::NE, low, zero);
            let plus_one = k.m.bin(entry, Bin::Add, x, one);
            let plus_two = k.m.bin(entry, Bin::Add, x, two);
            let chosen = k.m.select(entry, odd, plus_one, plus_two);
            k.m.terminate(entry, Term::CondBr(odd, held, other));
            k.m.store(held, ptr, chosen);
            for b in [held, other] {
                let mut v = k.m.bin(b, Bin::Mul, x, seven);
                for _ in 0..3 {
                    v = k.m.bin(b, Bin::Xor, v, x);
                    v = k.m.bin(b, Bin::Mul, v, seven);
                }
                k.m.store(b, ptr, v);
            }
            k.m.store(other, ptr, x);
            k.m.terminate(held, Term::Ret);
            k.m.terminate(other, Term::Ret);
            let mut m = k.m;
            m.optimise_vp(passes, 0);
            let effects = m.effects();
            let live = m.live_count(&effects);
            m.drop_dead_insts(&effects);
            let selects = m
                .blocks
                .iter()
                .flat_map(|b| b.body.iter())
                .filter(|&&i| matches!(m.insts[i as usize].op, Op::Select(..)))
                .count();
            (selects, live)
        };
        let base = FOLD | REUSE | FACTS | DEAD;
        let (kept_selects, before) = selects(base);
        assert_eq!(
            kept_selects, 1,
            "above its branch the select is not decided"
        );
        let (folded, after) = selects(base | VALUES);
        assert_eq!(folded, 0, "under its branch it is its chosen operand");
        assert!(after < before);
    }

    /// A program put back below the least share is written byte for byte
    /// as without the pass with the folds asked for too, and no constant
    /// stays behind. Here `select(odd, 5, 9) + 3` would come down under
    /// the branch on `odd` and fold to a new constant 8, but nothing is
    /// shared: put back.
    #[test]
    fn values_pass_put_back_leaves_no_constant() {
        let run = |passes: u32| {
            let mut k = kit();
            let i32t = k.m.int(32);
            let ptr = k.m.global("varying", i32t, 3);
            let entry = k.b;
            let [held, other] = [(); 2].map(|()| k.m.new_block());
            let (zero, one, three) = (k.m.i32(0), k.m.i32(1), k.m.i32(3));
            let (five, nine) = (k.m.i32(5), k.m.i32(9));
            let x = k.m.load(entry, ptr);
            let low = k.m.bin(entry, Bin::And, x, one);
            let odd = k.m.cmp(entry, pred::NE, low, zero);
            let chosen = k.m.select(entry, odd, five, nine);
            let sum = k.m.bin(entry, Bin::Add, chosen, three);
            k.m.terminate(entry, Term::CondBr(odd, held, other));
            k.m.store(held, ptr, sum);
            k.m.terminate(held, Term::Ret);
            for _ in 0..7 {
                k.m.store(other, ptr, x);
            }
            k.m.terminate(other, Term::Ret);
            let mut m = k.m;
            m.optimise_vp(passes, 0);
            let effects = m.effects();
            (m.live_count(&effects), m.consts.len(), m.write())
        };
        let base = FOLD | REUSE | FACTS | LOADS | FIXED | DEAD;
        assert_eq!(run(base | VALUES), run(base));
    }

    /// A value does not go up into a loop it was not in. The exit of a
    /// loop makes `i * 7` of the loop's count; a read of another lane
    /// reads it, so it would not come down again. It stays in the exit,
    /// not in the header that makes `i`.
    #[test]
    fn value_placement_does_not_move_a_value_up_into_a_loop() {
        let mut k = kit();
        let i32t = k.m.int(32);
        let ptr = k.m.global("varying", i32t, 3);
        let at_ty = k.m.func_ty(i32t, vec![i32t, i32t, i32t]);
        k.m.ptr(at_ty);
        let read_at = k.m.function(
            "dx.op.waveReadLaneAt.i32",
            at_ty,
            Some(Attr::NoUnwind),
            false,
        );
        let entry = k.b;
        let [header, body, exit] = [(); 3].map(|()| k.m.new_block());
        let (zero, one, three, seven, code) =
            (k.m.i32(0), k.m.i32(1), k.m.i32(3), k.m.i32(7), k.m.i32(117));
        k.m.terminate(entry, Term::Br(header));
        let i = k.m.phi(header, i32t);
        let more = k.m.cmp(header, pred::IULT, i, three);
        k.m.terminate(header, Term::CondBr(more, body, exit));
        k.m.store(body, ptr, i);
        let next = k.m.bin(body, Bin::Add, i, one);
        k.m.terminate(body, Term::Br(header));
        k.m.set_phi(i, vec![(zero, entry), (next, body)]);
        let product = k.m.bin(exit, Bin::Mul, i, seven);
        let read = k.m.call(exit, read_at, vec![code, product, zero]);
        k.m.store(exit, ptr, read);
        k.m.terminate(exit, Term::Ret);
        let m = values_placed(k.m);
        assert_eq!(values_block_of(&m, product), exit);
        m.write();
    }

    /// Two loops, and a product of the first loop's count read in the body
    /// of the second. `nested` false: the first loop's header leaves
    /// straight into the second loop's header; the product stays in the
    /// first header and does not go down into the second loop, which it
    /// was not in. `nested` true: the second loop is inside the first,
    /// behind a block of the first alone; the product goes down to that
    /// block, the lowest above its reader in the fewest loops, and not
    /// into the inner loop.
    #[test]
    fn value_placement_does_not_move_a_value_down_into_a_loop() {
        for nested in [false, true] {
            let mut k = kit();
            let i32t = k.m.int(32);
            let ptr = k.m.global("varying", i32t, 3);
            let entry = k.b;
            let [outer, between, inner, inner_body, outer_latch, exit] =
                [(); 6].map(|()| k.m.new_block());
            let (zero, one, three, seven) = (k.m.i32(0), k.m.i32(1), k.m.i32(3), k.m.i32(7));
            k.m.terminate(entry, Term::Br(outer));
            let i = k.m.phi(outer, i32t);
            let product = k.m.bin(outer, Bin::Mul, i, seven);
            let more = k.m.cmp(outer, pred::IULT, i, three);
            // The first loop's own block: its whole body, or the way to the
            // inner loop.
            k.m.store(between, ptr, i);
            let next = k.m.bin(outer_latch, Bin::Add, i, one);
            k.m.terminate(outer_latch, Term::Br(outer));
            k.m.set_phi(i, vec![(zero, entry), (next, outer_latch)]);
            let j = k.m.phi(inner, i32t);
            let again = k.m.cmp(inner, pred::IULT, j, three);
            let sum = k.m.bin(inner_body, Bin::Add, product, j);
            k.m.store(inner_body, ptr, sum);
            let next_j = k.m.bin(inner_body, Bin::Add, j, one);
            k.m.terminate(inner_body, Term::Br(inner));
            k.m.terminate(exit, Term::Ret);
            if nested {
                // outer -> between -> inner <-> inner_body; inner -> outer_latch -> outer.
                k.m.terminate(outer, Term::CondBr(more, between, exit));
                k.m.terminate(between, Term::Br(inner));
                k.m.set_phi(j, vec![(zero, between), (next_j, inner_body)]);
                k.m.terminate(inner, Term::CondBr(again, inner_body, outer_latch));
            } else {
                // outer <-> between -> outer_latch; outer -> inner <-> inner_body; inner -> exit.
                k.m.terminate(outer, Term::CondBr(more, between, inner));
                k.m.terminate(between, Term::Br(outer_latch));
                k.m.set_phi(j, vec![(zero, outer), (next_j, inner_body)]);
                k.m.terminate(inner, Term::CondBr(again, inner_body, exit));
            }
            let m = values_placed(k.m);
            let want = if nested { between } else { outer };
            assert_eq!(values_block_of(&m, product), want, "nested {nested}");
            m.write();
        }
    }

    /// What depends on where it runs or can trap stays in its block: a read
    /// of memory, a wave operation, a float to integer cast, a derivative,
    /// and arithmetic that reads one of them.
    #[test]
    fn value_placement_keeps_reads_wave_operations_and_unsafe_casts_in_place() {
        let mut k = kit();
        let (i32t, f32t) = (k.m.int(32), k.m.float());
        let ptr = k.m.global("varying", i32t, 3);
        let first_ty = k.m.func_ty(i32t, vec![i32t, i32t]);
        k.m.ptr(first_ty);
        let first = k.m.function(
            "dx.op.waveReadLaneFirst.i32",
            first_ty,
            Some(Attr::ReadOnly),
            false,
        );
        let unary_ty = k.m.func_ty(f32t, vec![i32t, f32t]);
        k.m.ptr(unary_ty);
        let unary =
            k.m.function("dx.op.unary.f32", unary_ty, Some(Attr::ReadNone), false);
        let entry = k.b;
        let [then, other, end] = [(); 3].map(|()| k.m.new_block());
        let (zero, one) = (k.m.i32(0), k.m.i32(1));
        let (code_first, code_abs, code_ddx) = (k.m.i32(118), k.m.i32(6), k.m.i32(83));
        let x = k.m.load(entry, ptr);
        let as_float = k.m.cast(entry, Cast::Bitcast, x, f32t);
        let c = k.m.cmp(entry, pred::NE, x, zero);
        k.m.terminate(entry, Term::CondBr(c, then, other));
        let read = k.m.call(then, k.reads, vec![x, one]);
        let lane = k.m.call(then, first, vec![code_first, x]);
        let to_int = k.m.cast(then, Cast::FpToUi, as_float, i32t);
        let slope = k.m.call(then, unary, vec![code_ddx, as_float]);
        let abs = k.m.call(then, unary, vec![code_abs, as_float]);
        let abs_bits = k.m.cast(then, Cast::Bitcast, abs, i32t);
        let slope_bits = k.m.cast(then, Cast::Bitcast, slope, i32t);
        let sum = k.m.bin(then, Bin::Add, read, lane);
        let sum = k.m.bin(then, Bin::Add, sum, to_int);
        let sum = k.m.bin(then, Bin::Add, sum, abs_bits);
        let sum = k.m.bin(then, Bin::Add, sum, slope_bits);
        k.m.store(then, ptr, sum);
        k.m.terminate(then, Term::Br(end));
        // The other side makes the same cast, derivative and absolute value.
        let to_int_other = k.m.cast(other, Cast::FpToUi, as_float, i32t);
        let slope_other = k.m.call(other, unary, vec![code_ddx, as_float]);
        let slope_other_bits = k.m.cast(other, Cast::Bitcast, slope_other, i32t);
        let abs_other = k.m.call(other, unary, vec![code_abs, as_float]);
        let other_bits = k.m.cast(other, Cast::Bitcast, abs_other, i32t);
        let sum_other = k.m.bin(other, Bin::Add, other_bits, to_int_other);
        let sum_other = k.m.bin(other, Bin::Add, sum_other, slope_other_bits);
        k.m.store(other, ptr, sum_other);
        k.m.terminate(other, Term::Br(end));
        k.m.terminate(end, Term::Ret);
        let m = values_placed(k.m);
        for (v, what) in [
            (read, "a read"),
            (lane, "a wave operation"),
            (to_int, "a float to integer cast"),
            (slope, "a derivative"),
            (slope_bits, "what reads the derivative"),
        ] {
            assert_eq!(values_block_of(&m, v), then, "{what} stays");
        }
        // Not one instruction above the branch for the two sides either.
        for (v, what) in [
            (to_int_other, "the other side's cast"),
            (slope_other, "the other side's derivative"),
        ] {
            assert_eq!(values_block_of(&m, v), other, "{what} stays");
        }
        let abs_at: Vec<usize> = [abs, abs_other]
            .iter()
            .map(|&v| values_block_of(&m, v))
            .filter(|&b| b != usize::MAX)
            .collect();
        assert_eq!(
            abs_at,
            [entry],
            "the absolute value both sides make is one, above them"
        );
        m.write();
    }

    /// A call that takes a derivative of its operand reads it in the lanes
    /// beside it, as a lane read does, and so may any call not known to
    /// read its own lane alone.
    /// The lowering makes `sampleCmp` and `calculateLOD` in a compute
    /// program too (only `sample` and `sampleBias` become `sampleLevel`
    /// outside a pixel program), so the compute-only rule does not keep
    /// their operands above a per-lane branch.
    #[test]
    fn value_placement_keeps_what_a_derivative_reads_above_the_branch() {
        for (name, code) in [
            ("dx.op.calculateLOD.f32", 81),
            ("dx.op.sampleCmp.f32", 64),
            ("dx.op.sample.f32", 60),
            ("dx.op.sampleBias.f32", 61),
            ("dx.op.unary.f32", 83),
            ("dx.op.unary.f32", 86),
        ] {
            let mut k = kit();
            let i32t = k.m.int(32);
            let ptr = k.m.global("varying", i32t, 3);
            let fty = k.m.func_ty(i32t, vec![i32t, i32t]);
            k.m.ptr(fty);
            let takes = k.m.function(name, fty, Some(Attr::ReadOnly), false);
            let entry = k.b;
            let [then, end] = [(); 2].map(|()| k.m.new_block());
            let (zero, one, seven, code) = (k.m.i32(0), k.m.i32(1), k.m.i32(7), k.m.i32(code));
            let x = k.m.load(entry, ptr);
            let coord = k.m.bin(entry, Bin::Mul, x, seven);
            let low = k.m.bin(entry, Bin::And, x, one);
            let c = k.m.cmp(entry, pred::NE, low, zero);
            k.m.terminate(entry, Term::CondBr(c, then, end));
            let read = k.m.call(then, takes, vec![code, coord]);
            k.m.store(then, ptr, read);
            k.m.terminate(then, Term::Br(end));
            k.m.terminate(end, Term::Ret);
            let m = values_placed(k.m);
            assert_eq!(values_block_of(&m, coord), entry, "{name} {code:?}");
        }
    }

    /// What a read of another lane reads does not go down: the product is
    /// made above a per-lane branch, by every lane, and read below it from
    /// a lane that may not have taken the branch. The same product read by
    /// this lane's own arithmetic goes down to its reader.
    #[test]
    fn value_placement_keeps_what_another_lane_reads_above_the_branch() {
        for across in [true, false] {
            let mut k = kit();
            let i32t = k.m.int(32);
            let ptr = k.m.global("varying", i32t, 3);
            let at_ty = k.m.func_ty(i32t, vec![i32t, i32t, i32t]);
            k.m.ptr(at_ty);
            let read_at = k.m.function(
                "dx.op.waveReadLaneAt.i32",
                at_ty,
                Some(Attr::NoUnwind),
                false,
            );
            let entry = k.b;
            let [then, end] = [(); 2].map(|()| k.m.new_block());
            let (zero, one, seven, code) = (k.m.i32(0), k.m.i32(1), k.m.i32(7), k.m.i32(117));
            let x = k.m.load(entry, ptr);
            let product = k.m.bin(entry, Bin::Mul, x, seven);
            let low = k.m.bin(entry, Bin::And, x, one);
            let c = k.m.cmp(entry, pred::NE, low, zero);
            k.m.terminate(entry, Term::CondBr(c, then, end));
            let read = if across {
                k.m.call(then, read_at, vec![code, product, zero])
            } else {
                k.m.bin(then, Bin::Add, product, one)
            };
            k.m.store(then, ptr, read);
            k.m.terminate(then, Term::Br(end));
            k.m.terminate(end, Term::Ret);
            let m = values_placed(k.m);
            let want = if across { entry } else { then };
            assert_eq!(values_block_of(&m, product), want, "across {across}");
            m.write();
        }
    }
}

#[cfg(test)]
mod query_state_tests {
    use super::*;

    /// A ray query's state read whose value nothing reads leaves, though its declaration says
    /// `nounwind` (a write to [`effect`]); one whose value is read stays, and so does the
    /// query's step, which has an effect.
    #[test]
    fn unread_query_state_reads_leave_and_read_ones_and_the_step_stay() {
        let mut m = Module::default();
        let (i32t, i1t, void) = (m.int(32), m.int(1), m.void());
        let main_ty = m.func_ty(void, vec![]);
        m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let state_ty = m.func_ty(i32t, vec![i32t, i32t]);
        m.ptr(state_ty);
        let state = m.function("dx.op.rayQuery_StateScalar.i32", state_ty, Some(Attr::NoUnwind), false);
        let step_ty = m.func_ty(i1t, vec![i32t, i32t]);
        m.ptr(step_ty);
        let step = m.function("dx.op.rayQuery_Proceed.i1", step_ty, Some(Attr::NoUnwind), false);
        let sink_ty = m.func_ty(void, vec![i32t, i32t]);
        m.ptr(sink_ty);
        let sink = m.function("dx.op.bufferStore.i32", sink_ty, Some(Attr::NoUnwind), false);
        let b = m.new_block();
        let (k184, k0) = (m.i32(184), m.i32(0));
        let proceed = m.call(b, step, vec![k184, k0]);
        let unread = m.call(b, state, vec![k184, k0]);
        let read = m.call(b, state, vec![k184, k0]);
        m.call(b, sink, vec![k0, read]);
        m.terminate(b, Term::Ret);
        let effects = m.effects();
        let V::Func(state) = state else { unreachable!() };
        assert_eq!(effects[state as usize], Effect::Writes, "declared as a write");
        m.drop_dead_insts(&effects);
        let id = |v: V| match v {
            V::Inst(i) => i,
            _ => unreachable!(),
        };
        let body = &m.blocks[b].body;
        assert!(body.contains(&id(proceed)), "the step has an effect");
        assert!(!body.contains(&id(unread)), "an unread state read leaves");
        assert!(body.contains(&id(read)), "a read state read stays");
        assert_eq!(body.len(), 3);
    }
}

#[cfg(test)]
mod forward_tests {
    use super::*;

    /// A module with `main` and `n` blocks; returns it and the blocks.
    fn module(n: usize) -> (Module, Vec<usize>) {
        let mut m = Module::default();
        let void = m.void();
        let main_ty = m.func_ty(void, vec![]);
        let _ = m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let blocks = (0..n).map(|_| m.new_block()).collect();
        (m, blocks)
    }

    fn incoming(m: &Module, phi: V) -> Vec<(V, usize)> {
        let V::Inst(i) = phi else { panic!("not an instruction") };
        match &m.insts[i as usize].op {
            Op::Phi(inc) => inc.clone(),
            _ => panic!("not a phi"),
        }
    }

    #[test]
    fn an_empty_block_is_left_out_and_the_join_takes_its_value_from_its_predecessor() {
        // entry -> a | e;  a: x = 1 + 2 -> t;  e (empty) -> t;  t: phi [x, a], [2, e]
        let (mut m, b) = module(4);
        let (entry, a, e, t) = (b[0], b[1], b[2], b[3]);
        let i32t = m.int(32);
        let (zero, one, two) = (m.i32(0), m.i32(1), m.i32(2));
        let c = m.cmp(entry, pred::EQ, zero, one);
        m.terminate(entry, Term::CondBr(c, a, e));
        let x = m.bin(a, Bin::Add, one, two);
        m.terminate(a, Term::Br(t));
        m.terminate(e, Term::Br(t));
        let phi = m.phi(t, i32t);
        m.set_phi(phi, vec![(x, a), (two, e)]);
        m.terminate(t, Term::Ret);
        assert!(m.forward());
        assert!(matches!(m.term(entry), Some(Term::CondBr(_, x, y)) if x == a && y == t));
        assert_eq!(incoming(&m, phi), vec![(x, a), (two, entry)]);
        assert!(!m.reached()[e]);
    }

    #[test]
    fn an_empty_block_stays_where_its_predecessor_also_reaches_the_target_directly() {
        // entry -> t | e;  e (empty) -> t;  t: phi [1, entry], [2, e]: entry would need two values
        let (mut m, b) = module(3);
        let (entry, e, t) = (b[0], b[1], b[2]);
        let i32t = m.int(32);
        let (zero, one, two) = (m.i32(0), m.i32(1), m.i32(2));
        let c = m.cmp(entry, pred::EQ, zero, one);
        m.terminate(entry, Term::CondBr(c, t, e));
        m.terminate(e, Term::Br(t));
        let phi = m.phi(t, i32t);
        m.set_phi(phi, vec![(one, entry), (two, e)]);
        m.terminate(t, Term::Ret);
        assert!(!m.forward());
        assert!(matches!(m.term(entry), Some(Term::CondBr(_, x, y)) if x == t && y == e));
        assert_eq!(incoming(&m, phi), vec![(one, entry), (two, e)]);
    }

    #[test]
    fn a_chain_of_empty_blocks_is_left_out_whole() {
        // entry -> e1 -> e2 -> t (all but entry and t empty)
        let (mut m, b) = module(4);
        let (entry, e1, e2, t) = (b[0], b[1], b[2], b[3]);
        m.terminate(entry, Term::Br(e1));
        m.terminate(e1, Term::Br(e2));
        m.terminate(e2, Term::Br(t));
        m.terminate(t, Term::Ret);
        assert!(m.forward());
        assert!(matches!(m.term(entry), Some(Term::Br(x)) if x == t));
    }
}

#[cfg(test)]
mod tails_tests {
    use super::*;

    /// A module with `main` and `n` blocks; returns it and the blocks.
    fn module(n: usize) -> (Module, Vec<usize>) {
        let mut m = Module::default();
        let void = m.void();
        let main_ty = m.func_ty(void, vec![]);
        let _ = m.ptr(main_ty);
        m.function("main", main_ty, None, true);
        let blocks = (0..n).map(|_| m.new_block()).collect();
        (m, blocks)
    }

    fn incoming(m: &Module, phi: V) -> Vec<(V, usize)> {
        let V::Inst(i) = phi else { panic!("not an instruction") };
        match &m.insts[i as usize].op {
            Op::Phi(inc) => inc.clone(),
            _ => panic!("not a phi"),
        }
    }

    fn op(m: &Module, v: V) -> Op {
        let V::Inst(i) = v else { panic!("not an instruction") };
        m.insts[i as usize].op.clone()
    }

    /// The graph is still one `write` takes: every join has one value per
    /// edge into its block, every value is read where its definition
    /// dominates, every edge back goes to a block that dominates its source
    /// (one entry per loop), and the module is written.
    fn check(m: &Module) {
        let (rpo, preds, idom) = m.analyze();
        let mut num = vec![usize::MAX; m.blocks.len()];
        for (k, &b) in rpo.iter().enumerate() {
            num[b] = k;
        }
        let dominates = |a: usize, mut b: usize| loop {
            if a == b {
                return true;
            }
            if b == 0 {
                return false;
            }
            b = idom[b];
        };
        // Per instruction: its block and place there (joins first).
        let mut at = HashMap::new();
        for &b in &rpo {
            for (k, &i) in m.blocks[b].phis.iter().chain(&m.blocks[b].body).enumerate() {
                at.insert(i, (b, k));
            }
        }
        let read = |v: V, b: usize, k: usize| {
            if let V::Inst(i) = v {
                let &(d, j) = at.get(&i).expect("a value read is defined in a block reached");
                assert!(dominates(d, b) && (d != b || j < k), "a value read where it is not defined");
            }
        };
        for &b in &rpo {
            for &p in &m.blocks[b].phis {
                let mut from: Vec<usize> = incoming(m, V::Inst(p)).iter().map(|x| x.1).collect();
                let mut want = preds[b].clone();
                from.sort_unstable();
                want.sort_unstable();
                assert_eq!(from, want, "the joins of block {b}");
                for (v, q) in incoming(m, V::Inst(p)) {
                    read(v, q, usize::MAX);
                }
            }
            let joins = m.blocks[b].phis.len();
            for (k, &i) in m.blocks[b].body.iter().enumerate() {
                for_each_operand(&m.insts[i as usize].op, |v| read(v, b, joins + k));
            }
            if let Some(Term::CondBr(c, ..)) = m.blocks[b].term {
                read(c, b, usize::MAX);
            }
            for &s in successors(m.blocks[b].term).iter() {
                if num[s] <= num[b] {
                    assert!(dominates(s, b), "the edge {b} -> {s} enters a loop from the side");
                }
            }
        }
        assert!(!m.write().is_empty());
    }

    struct Shape {
        m: Module,
        a: usize,
        bb: usize,
        x: usize,
        s: usize,
        p: usize,
        i: V,
        y: V,
        r: V,
    }

    /// entry: `pad` additions -> h
    /// h: i = phi [0, entry], [i2, p] (in a loop; else i = 1); br (i == 3), a, x
    /// a: br (i == 5), bb, s;  bb -> p;  x: y = i + 1 -> s
    /// s: z = phi [1, a], [y, x]; w = z + i -> p
    ///    (`below`: -> t: u = w + 1 -> p, and p joins u from t)
    /// p: r = phi [7, bb], [w, s]; in a loop: i2 = i + r; br (i2 < 10), h, out; else -> out
    /// out: ret
    /// p post-dominates a; the region of a's branch is {bb, s} (and t), and
    /// x enters it at s from the side.
    fn side_entry(in_loop: bool, below: bool, pad: usize) -> Shape {
        let (mut m, b) = module(9);
        let (entry, h, a, bb, x, s, p, out, t) = (b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8]);
        let i32t = m.int(32);
        let (zero, one, three, five, seven, ten) = (m.i32(0), m.i32(1), m.i32(3), m.i32(5), m.i32(7), m.i32(10));
        let mut acc = one;
        for _ in 0..pad {
            acc = m.bin(entry, Bin::Add, acc, one);
        }
        m.terminate(entry, Term::Br(h));
        let i = if in_loop { m.phi(h, i32t) } else { one };
        let c0 = m.cmp(h, pred::EQ, i, three);
        m.terminate(h, Term::CondBr(c0, a, x));
        let c1 = m.cmp(a, pred::EQ, i, five);
        m.terminate(a, Term::CondBr(c1, bb, s));
        m.terminate(bb, Term::Br(p));
        let y = m.bin(x, Bin::Add, i, one);
        m.terminate(x, Term::Br(s));
        let z = m.phi(s, i32t);
        m.set_phi(z, vec![(one, a), (y, x)]);
        let w = m.bin(s, Bin::Add, z, i);
        let r = m.phi(p, i32t);
        if below {
            m.terminate(s, Term::Br(t));
            let u = m.bin(t, Bin::Add, w, one);
            m.terminate(t, Term::Br(p));
            m.set_phi(r, vec![(seven, bb), (u, t)]);
        } else {
            m.terminate(s, Term::Br(p));
            m.set_phi(r, vec![(seven, bb), (w, s)]);
        }
        if in_loop {
            let i2 = m.bin(p, Bin::Add, i, r);
            let c2 = m.cmp(p, pred::IULT, i2, ten);
            m.terminate(p, Term::CondBr(c2, h, out));
            m.set_phi(i, vec![(zero, entry), (i2, p)]);
        } else {
            m.terminate(p, Term::Br(out));
        }
        m.terminate(out, Term::Ret);
        Shape { m, a, bb, x, s, p, i, y, r }
    }

    #[test]
    fn a_join_entered_from_the_side_inside_a_loop_is_copied_into_its_predecessors() {
        let Shape { mut m, a, bb, x, s, p, i, y, r } = side_entry(true, false, 40);
        let (one, seven) = (m.i32(1), m.i32(7));
        assert_eq!(m.tails(), 1);
        assert!(!m.reached()[s]);
        // a branched to s: a new block on that edge holds a's copy, with the join's value from a.
        let Some(Term::CondBr(_, t, nb)) = m.term(a) else { panic!("a no longer branches") };
        assert_eq!(t, bb);
        assert_ne!(nb, s);
        assert!(m.blocks[nb].phis.is_empty());
        let [from_a] = m.blocks[nb].body[..] else { panic!("one instruction in a's copy") };
        assert!(matches!(op(&m, V::Inst(from_a)), Op::Bin(Bin::Add, v, w) if v == one && w == i));
        assert!(matches!(m.term(nb), Some(Term::Br(q)) if q == p));
        // x only jumped to s: its copy is at x's end, with x's value.
        let [first, from_x] = m.blocks[x].body[..] else { panic!("x and its copy") };
        assert_eq!(V::Inst(first), y);
        assert!(matches!(op(&m, V::Inst(from_x)), Op::Bin(Bin::Add, v, w) if v == y && w == i));
        assert!(matches!(m.term(x), Some(Term::Br(q)) if q == p));
        // p joins each copy's value from where it is.
        let mut joined = incoming(&m, r);
        joined.sort_by_key(|x| x.1);
        let mut want = vec![(seven, bb), (V::Inst(from_a), nb), (V::Inst(from_x), x)];
        want.sort_by_key(|x| x.1);
        assert_eq!(joined, want);
        check(&m);
        // Nothing is entered from the side any more.
        assert_eq!(m.tails(), 0);
    }

    #[test]
    fn a_join_entered_from_the_side_outside_loops_stays() {
        let Shape { mut m, s, .. } = side_entry(false, false, 40);
        assert_eq!(m.tails(), 0);
        assert!(m.reached()[s]);
    }

    #[test]
    fn a_join_with_a_wave_operation_or_a_barrier_stays() {
        for (name, opcode, attr) in [
            ("dx.op.waveReadLaneFirst.i32", 118, Attr::NoUnwind),
            ("dx.op.barrier", 80, Attr::NoDuplicate),
        ] {
            let Shape { mut m, s, i, .. } = side_entry(true, false, 40);
            let i32t = m.int(32);
            let fty = m.func_ty(i32t, vec![i32t, i32t]);
            let _ = m.ptr(fty);
            let f = m.function(name, fty, Some(attr), false);
            let k = m.i32(opcode);
            m.call(s, f, vec![k, i]);
            assert_eq!(m.tails(), 0, "{name}");
            assert!(m.reached()[s]);
        }
    }

    #[test]
    fn a_join_whose_value_is_read_below_it_is_copied_and_the_block_below_too() {
        // s's value w is read in t (s's one successor): after s's copies t is entered by x
        // and by a's new block, w joined there; then t is entered from the side and copied
        // too, and the join goes with it.
        let Shape { mut m, a, bb, x, s, p, i, y, r } = side_entry(true, true, 40);
        let (one, seven) = (m.i32(1), m.i32(7));
        assert_eq!(m.tails(), 2);
        assert!(!m.reached()[s]);
        check(&m);
        let Some(Term::CondBr(_, t, nb)) = m.term(a) else { panic!("a no longer branches") };
        assert_eq!(t, bb);
        assert!(m.blocks[nb].phis.is_empty() && m.blocks[x].phis.is_empty());
        // Each path computes w and then u from it, in its own block.
        let [w_a, u_a] = m.blocks[nb].body[..] else { panic!("a's copies") };
        assert!(matches!(op(&m, V::Inst(w_a)), Op::Bin(Bin::Add, v, w) if v == one && w == i));
        assert!(matches!(op(&m, V::Inst(u_a)), Op::Bin(Bin::Add, v, w) if v == V::Inst(w_a) && w == one));
        let [first, w_x, u_x] = m.blocks[x].body[..] else { panic!("x's copies") };
        assert_eq!(V::Inst(first), y);
        assert!(matches!(op(&m, V::Inst(w_x)), Op::Bin(Bin::Add, v, w) if v == y && w == i));
        assert!(matches!(op(&m, V::Inst(u_x)), Op::Bin(Bin::Add, v, w) if v == V::Inst(w_x) && w == one));
        let mut joined = incoming(&m, r);
        joined.sort_by_key(|x| x.1);
        let mut want = vec![(seven, bb), (V::Inst(u_a), nb), (V::Inst(u_x), x)];
        want.sort_by_key(|x| x.1);
        assert_eq!(joined, want);
        assert!(matches!(m.term(nb), Some(Term::Br(q)) if q == p));
    }

    #[test]
    fn a_join_whose_handle_is_read_below_it_stays() {
        // A join of handles is not DXIL: s makes a handle t reads, and s stays.
        let Shape { mut m, s, i, .. } = side_entry(true, true, 40);
        let i32t = m.int(32);
        let handle = m.named_struct("dx.types.Handle", vec![i32t]);
        let make_ty = m.func_ty(handle, vec![i32t, i32t]);
        let _ = m.ptr(make_ty);
        let make = m.function("dx.op.createHandleFromHeap", make_ty, Some(Attr::ReadNone), false);
        let annotate_ty = m.func_ty(handle, vec![i32t, handle]);
        let _ = m.ptr(annotate_ty);
        let annotate = m.function("dx.op.annotateHandle", annotate_ty, Some(Attr::ReadNone), false);
        let (k218, k216) = (m.i32(218), m.i32(216));
        let h = m.call(s, make, vec![k218, i]);
        let Some(Term::Br(t)) = m.term(s) else { panic!("s jumps to t") };
        m.call(t, annotate, vec![k216, h]);
        assert_eq!(m.tails(), 0);
        assert!(m.reached()[s]);
    }

    #[test]
    fn a_value_read_below_a_join_that_stays_is_joined_from_the_copies() {
        // As above, but t holds a wave operation: t stays, and joins the copies' w.
        let Shape { mut m, a, x, s, i, .. } = side_entry(true, true, 40);
        let i32t = m.int(32);
        let fty = m.func_ty(i32t, vec![i32t, i32t]);
        let _ = m.ptr(fty);
        let f = m.function("dx.op.waveReadLaneFirst.i32", fty, Some(Attr::NoUnwind), false);
        let k = m.i32(118);
        let Some(Term::Br(t)) = m.term(s) else { panic!("s jumps to t") };
        let first = m.call(t, f, vec![k, i]);
        assert_eq!(m.tails(), 1);
        assert!(!m.reached()[s] && m.reached()[t]);
        check(&m);
        let Some(Term::CondBr(_, _, nb)) = m.term(a) else { panic!("a no longer branches") };
        let [w_a] = m.blocks[nb].body[..] else { panic!("a's copy") };
        let w_x = *m.blocks[x].body.last().unwrap();
        let [join] = m.blocks[t].phis[..] else { panic!("one join in t") };
        let mut joined = incoming(&m, V::Inst(join));
        joined.sort_by_key(|x| x.1);
        let mut want = vec![(V::Inst(w_a), nb), (V::Inst(w_x), x)];
        want.sort_by_key(|x| x.1);
        assert_eq!(joined, want);
        // t's add reads the join; its wave operation is not copied.
        let [u, call] = m.blocks[t].body[..] else { panic!("t's instructions") };
        assert_eq!(V::Inst(call), first);
        assert!(matches!(op(&m, V::Inst(u)), Op::Bin(Bin::Add, v, _) if v == V::Inst(join)));
    }

    #[test]
    fn a_join_stays_where_its_copy_would_grow_the_program_by_more_than_an_eighth() {
        let Shape { mut m, s, .. } = side_entry(true, false, 0);
        assert_eq!(m.tails(), 0);
        assert!(m.reached()[s]);
    }

    #[test]
    fn copies_that_cannot_all_be_made_within_the_budget_are_all_undone() {
        // 27 lines: s's copy fits the budget (30), t's after it does not (31): neither stays.
        let Shape { mut m, s, .. } = side_entry(true, true, 8);
        let written = m.write();
        let (blocks, insts, consts) = (m.blocks.len(), m.insts.len(), m.consts.len());
        assert_eq!(m.tails(), 0);
        assert!(m.reached()[s]);
        assert_eq!((m.blocks.len(), m.insts.len(), m.consts.len()), (blocks, insts, consts));
        assert_eq!(m.write(), written);
        // With a little more room both are made.
        let Shape { mut m, .. } = side_entry(true, true, 13);
        assert_eq!(m.tails(), 2);
        check(&m);
    }

    #[test]
    fn a_loop_header_entered_from_the_side_stays() {
        // entry -> h;  h: i = phi [0, entry], [i2, q]; br (i == 3), a, x
        // a: br (i == 5), bb, s;  bb -> q;  x -> s
        // s (an inner loop's header): j = phi [0, a], [0, x], [j2, t] -> t
        // t: j2 = j + 1; br (j2 < 4), s, q
        // q: i2 = i + 1; br (i2 < 10), h, out;  out: ret
        let (mut m, b) = module(9);
        let (entry, h, a, bb, x, s, t, q, out) = (b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7], b[8]);
        let i32t = m.int(32);
        let (zero, one, three, four, five, ten) = (m.i32(0), m.i32(1), m.i32(3), m.i32(4), m.i32(5), m.i32(10));
        for _ in 0..40 {
            m.bin(entry, Bin::Add, one, one);
        }
        m.terminate(entry, Term::Br(h));
        let i = m.phi(h, i32t);
        let c0 = m.cmp(h, pred::EQ, i, three);
        m.terminate(h, Term::CondBr(c0, a, x));
        let c1 = m.cmp(a, pred::EQ, i, five);
        m.terminate(a, Term::CondBr(c1, bb, s));
        m.terminate(bb, Term::Br(q));
        m.terminate(x, Term::Br(s));
        let j = m.phi(s, i32t);
        m.terminate(s, Term::Br(t));
        let j2 = m.bin(t, Bin::Add, j, one);
        let c2 = m.cmp(t, pred::IULT, j2, four);
        m.terminate(t, Term::CondBr(c2, s, q));
        m.set_phi(j, vec![(zero, a), (zero, x), (j2, t)]);
        let i2 = m.bin(q, Bin::Add, i, one);
        let c3 = m.cmp(q, pred::IULT, i2, ten);
        m.terminate(q, Term::CondBr(c3, h, out));
        m.set_phi(i, vec![(zero, entry), (i2, q)]);
        m.terminate(out, Term::Ret);
        assert_eq!(m.tails(), 0);
        assert!(m.reached()[s]);
    }

    #[test]
    fn a_latch_entered_from_the_side_stays() {
        // entry -> h;  h: i = phi [0, entry], [k, s], [i2, q]; br (i == 3), a, x
        // a: br (i == 5), bb, s;  bb -> q;  x -> s
        // s (a latch): k = i + 2; br (k < 8), h, q
        // q: i2 = i + 1; br (i2 < 10), h, out;  out: ret
        let (mut m, b) = module(8);
        let (entry, h, a, bb, x, s, q, out) = (b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]);
        let i32t = m.int(32);
        let (zero, one, two, three, five, eight, ten) =
            (m.i32(0), m.i32(1), m.i32(2), m.i32(3), m.i32(5), m.i32(8), m.i32(10));
        for _ in 0..40 {
            m.bin(entry, Bin::Add, one, one);
        }
        m.terminate(entry, Term::Br(h));
        let i = m.phi(h, i32t);
        let c0 = m.cmp(h, pred::EQ, i, three);
        m.terminate(h, Term::CondBr(c0, a, x));
        let c1 = m.cmp(a, pred::EQ, i, five);
        m.terminate(a, Term::CondBr(c1, bb, s));
        m.terminate(bb, Term::Br(q));
        m.terminate(x, Term::Br(s));
        let k = m.bin(s, Bin::Add, i, two);
        let c2 = m.cmp(s, pred::IULT, k, eight);
        m.terminate(s, Term::CondBr(c2, h, q));
        let i2 = m.bin(q, Bin::Add, i, one);
        let c3 = m.cmp(q, pred::IULT, i2, ten);
        m.terminate(q, Term::CondBr(c3, h, out));
        m.set_phi(i, vec![(zero, entry), (k, s), (i2, q)]);
        m.terminate(out, Term::Ret);
        assert_eq!(m.tails(), 0);
        assert!(m.reached()[s]);
    }
}
