//! `LARP_SHADER_DEDUP_QUAD_LANES=1` ([`super::Extra::dedup_lanes`], off by default): one read
//! of another lane's value for one value and lane, across blocks. From tequila 960efe5db8
//! (`opt/lanes.rs`, `LARP_DEDUP_QUAD_LANES`, sub-commit 6f2bce1), with two changes: the lane
//! index is made one value first ([`Module::dedup_lane_indices`]), and a program whose blocks
//! have a cycle that is not a natural loop is left as it is.
//!
//! The lowering reads values across the quad in the block of each use: a pixel program's
//! `quadReadLaneAt` / `quadOp` of a constant lane or exchange (`lower.rs`, `quad_read`,
//! `quad_pick`, `quad_live`), a compute program's sample with derivatives the lanes 0, 1 and 2
//! of its quad by `waveReadLaneAt` (`quad_lanes`, the lane rebuilt from `waveGetLaneIndex` in
//! each block). [`Module::merge`] keeps an operation that depends on the running lanes to its
//! block. A read of a fixed lane (`quadReadLaneAt`, `quadOp`, `waveReadLaneAt`) of one value is
//! the same read wherever the lanes that run it ran the dominating one with it:
//!
//! - The later read `U` is dominated by the earlier `D` with the same function and operands
//!   (the value read and the lane, both SSA values, after the replacements so far).
//! - Every natural loop that holds `D` holds `U`: within one pass of those loops, every path
//!   from the loop's header to `U` goes through `D` (`D` dominates `U`), so each lane at `U`
//!   ran `D` in the same pass, with every other lane at `U`. The lanes at `U` are among those
//!   that were at `D`, and the value read is the one `D` read (an SSA value of the same pass).
//!   (`U` after a loop that holds `D` would take, in each lane, `D` of the pass the lane left
//!   in, while the source lane may have left in another: kept.)
//!
//! A source lane that runs `U` ran `D` in the same pass, and `D` gave its value: every result
//! D3D defines is the same. One that does not run `U` gives `U` no defined value (D3D:
//! undefined), and `D`'s is one it may give; it is also the value the source lane's register
//! still holds, as the console's cross-lane read and AMD's `v_readlane`/DPP of a lane outside
//! EXEC would read it (the value is live at `U`, so its register is that lane's still).
//! Helper lanes: a quad operation reads a helper lane as any other, and a helper lane runs the
//! same blocks and computes the same SSA values as before, so `U` of a helper source is `D` of
//! it. Nothing moves: `D` stays where it was, `U` is dropped and its readers read `D`.
//! Operations whose result depends on which lanes run (`waveReadLaneFirst`, the wave sums,
//! votes and ballots) are not reads of a fixed lane and are left alone.
//!
//! The loop rule needs every cycle to be a natural loop (entered through a header that
//! dominates it): a branch back to a block that does not dominate where it comes from makes
//! the pass leave the program alone.

use super::{FxHashMap, Module, Op, V};

/// Whether a function reads a fixed lane of its value operand: the lane is an operand (a
/// constant quad lane, a quad exchange, or a wave lane index).
fn fixed_lane_read(name: &str) -> bool {
    let Some(short) = name.strip_prefix("dx.op.") else { return false };
    let base = short.split('.').next().unwrap_or("");
    matches!(base, "quadReadLaneAt" | "quadOp" | "waveReadLaneAt")
}

/// Whether a function is the lane's own index (`WaveGetLaneIndex`): one value for a lane for
/// the whole run of the program, whichever lanes run with it.
fn lane_index(name: &str) -> bool {
    name == "dx.op.waveGetLaneIndex" || name.starts_with("dx.op.waveGetLaneIndex.")
}

impl Module {
    /// Each natural loop's header, for each block it holds; `None` when a branch goes back to
    /// a block that does not dominate where it comes from (a cycle that is not a natural loop).
    fn loops_of(&self, tree: &super::Tree) -> Option<Vec<Vec<usize>>> {
        let n = self.blocks.len();
        let mut number = vec![usize::MAX; n];
        for (k, &b) in tree.order.iter().enumerate() {
            number[b] = k;
        }
        for &b in &tree.order {
            for &s in super::successors(self.blocks[b].term).iter() {
                if number[s] <= number[b] && !Self::dominates(&tree.idom, s, b) {
                    return None;
                }
            }
        }
        let mut loops = vec![Vec::new(); n];
        let mut seen = vec![usize::MAX; n];
        for &header in &tree.order {
            let tails: Vec<usize> =
                tree.preds[header].iter().copied().filter(|&p| Self::dominates(&tree.idom, header, p)).collect();
            if tails.is_empty() {
                continue;
            }
            let mut work = vec![header];
            seen[header] = header;
            for t in tails {
                if seen[t] != header {
                    seen[t] = header;
                    work.push(t);
                }
            }
            while let Some(b) = work.pop() {
                loops[b].push(header);
                if b == header {
                    continue;
                }
                for &p in &tree.preds[b] {
                    if seen[p] != header {
                        seen[p] = header;
                        work.push(p);
                    }
                }
            }
        }
        Some(loops)
    }

    /// Walks the dominator tree and replaces each call of a function `pick` takes whose
    /// arguments (as replaced so far) are those of a call in a dominating block (or earlier in
    /// its own) by that call, where `keep(d, u)` holds of the two calls' blocks. Returns how many
    /// calls were replaced; they leave their blocks and their readers read the first.
    fn reuse_dominating_calls(&mut self, pick: &[bool], keep: impl Fn(usize, usize) -> bool) -> u32 {
        let tree = self.dominator_tree();
        let mut repl: Vec<Option<V>> = vec![None; self.insts.len()];
        // Scoped by the dominator tree: what each block's dominators called.
        let mut table: FxHashMap<(u32, Vec<V>), (u32, usize)> = FxHashMap::default();
        let mut undo: Vec<((u32, Vec<V>), Option<(u32, usize)>)> = Vec::new();
        // (block, undo mark, children walked)
        let mut stack: Vec<(usize, usize, bool)> = vec![(0, 0, false)];
        let mut removed = 0;
        while let Some(top) = stack.last_mut() {
            let (b, _, walked) = *top;
            if walked {
                let (_, mark, _) = stack.pop().expect("top");
                while undo.len() > mark {
                    let (key, old) = undo.pop().expect("above the mark");
                    match old {
                        Some(o) => table.insert(key, o),
                        None => table.remove(&key),
                    };
                }
                continue;
            }
            top.2 = true;
            top.1 = undo.len();
            for k in 0..self.blocks[b].body.len() {
                let i = self.blocks[b].body[k];
                let Op::Call(f, args) = &self.insts[i as usize].op else { continue };
                if !pick[*f as usize] {
                    continue;
                }
                let key = (*f, args.iter().map(|&a| super::resolve(&repl, a)).collect::<Vec<_>>());
                match table.get(&key) {
                    Some(&(d, db)) if keep(db, b) => {
                        repl[i as usize] = Some(V::Inst(d));
                        removed += 1;
                    }
                    old => {
                        let old = old.copied();
                        table.insert(key.clone(), (i, b));
                        undo.push((key, old));
                    }
                }
            }
            for &c in tree.children[b].iter().rev() {
                stack.push((c, 0, false));
            }
        }
        if removed > 0 {
            self.rewrite_values(&repl);
            for blk in &mut self.blocks {
                blk.body.retain(|&i| repl[i as usize].is_none());
            }
        }
        removed
    }

    /// The first step: a `waveGetLaneIndex` in a block a block with one dominates gives that
    /// one's result (the lane's index is one value for the whole run, in or out of loops). The
    /// values made of it in each block are then one for [`Module::merge`]'s [`super::REUSE`],
    /// and a compute program's derivative reads have one lane operand for [`Self::dedup_lane_reads`].
    /// Returns how many were replaced.
    pub(super) fn dedup_lane_indices(&mut self) -> u32 {
        if self.blocks.is_empty() {
            return 0;
        }
        let pick: Vec<bool> = self.funcs.iter().map(|f| lane_index(&f.name)).collect();
        if !pick.iter().any(|&p| p) {
            return 0;
        }
        self.reuse_dominating_calls(&pick, |_, _| true)
    }

    /// See the module documentation. Returns how many reads were replaced.
    pub(super) fn dedup_lane_reads(&mut self) -> u32 {
        if self.blocks.is_empty() {
            return 0;
        }
        let pick: Vec<bool> = self.funcs.iter().map(|f| fixed_lane_read(&f.name)).collect();
        if !pick.iter().any(|&p| p) {
            return 0;
        }
        let tree = self.dominator_tree();
        let Some(loops) = self.loops_of(&tree) else { return 0 };
        // Every loop holding `d` holds `u`.
        let within = |d: usize, u: usize| loops[d].iter().all(|h| loops[u].contains(h));
        self.reuse_dominating_calls(&pick, within)
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Bin, Op, Term, V};
    use super::super::{Extra, MODULE, pred};
    use crate::emit::shader::Shader;

    fn read(s: &mut Shader, block: usize, x: V, lane: u32) -> V {
        let k = s.m.i32(lane);
        let i32t = s.t.i32;
        s.op(block, "quadReadLaneAt.i32", Attr::NoUnwind, i32t, 122, &[x, k])
    }

    fn store(s: &mut Shader, block: usize, v: V) {
        let ptr = s.m.global("out", s.t.i32, 0);
        s.m.store(block, ptr, v);
    }

    fn calls(s: &Shader, name: &str) -> usize {
        s.m.blocks
            .iter()
            .flat_map(|b| &b.body)
            .filter(|&&i| matches!(&s.m.insts[i as usize].op, Op::Call(f, _) if s.m.funcs[*f as usize].name == name))
            .count()
    }

    fn compute() -> (Shader, V) {
        let mut s = Shader::new(false);
        s.threads = Some([8, 8, 1]);
        let e = s.entry;
        let k0 = s.m.i32(0);
        let i32t = s.t.i32;
        let x = s.op(e, "threadIdInGroup.i32", Attr::ReadNone, i32t, 95, &[k0]);
        (s, x)
    }

    /// A coordinate read across the quad in the entry block, then under a branch of a lane's
    /// own (`entry -> then -> join`, `entry -> join`).
    fn diamond(lane_again: u32) -> (Shader, V) {
        let (mut s, x) = compute();
        let e = s.entry;
        let k0 = s.m.i32(0);
        let first = read(&mut s, e, x, 1);
        store(&mut s, e, first);
        let then = s.m.new_block();
        let join = s.m.new_block();
        let c = s.m.cmp(e, pred::EQ, x, k0);
        s.m.terminate(e, Term::CondBr(c, then, join));
        let again = read(&mut s, then, x, lane_again);
        store(&mut s, then, again);
        s.m.terminate(then, Term::Br(join));
        s.m.terminate(join, Term::Ret);
        (s, again)
    }

    #[test]
    fn a_dominated_read_of_the_same_lane_is_the_first() {
        let (mut s, again) = diamond(1);
        assert_eq!(s.m.dedup_lane_reads(), 1);
        assert_eq!(calls(&s, "dx.op.quadReadLaneAt.i32"), 1);
        let V::Inst(again) = again else { unreachable!() };
        assert!(!s.m.blocks.iter().any(|b| b.body.contains(&again)));
        // The store under the branch takes the entry block's read.
        let stored = s.m.blocks[1].body.iter().find_map(|&i| match s.m.insts[i as usize].op {
            Op::Store(_, v) => Some(v),
            _ => None,
        });
        assert!(matches!(stored, Some(V::Inst(i)) if s.m.blocks[0].body.contains(&i)));
    }

    #[test]
    fn another_lane_or_a_sibling_block_reads_again() {
        let (mut s, _) = diamond(2);
        assert_eq!(s.m.dedup_lane_reads(), 0);
        // Two arms: neither dominates the other.
        let (mut s, x) = compute();
        let e = s.entry;
        let k0 = s.m.i32(0);
        let (a, b, join) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
        let c = s.m.cmp(e, pred::EQ, x, k0);
        s.m.terminate(e, Term::CondBr(c, a, b));
        for arm in [a, b] {
            let r = read(&mut s, arm, x, 1);
            store(&mut s, arm, r);
            s.m.terminate(arm, Term::Br(join));
        }
        s.m.terminate(join, Term::Ret);
        assert_eq!(s.m.dedup_lane_reads(), 0);
    }

    #[test]
    fn lane_dependent_wave_operations_are_left_alone() {
        let (mut s, x) = compute();
        let e = s.entry;
        let k0 = s.m.i32(0);
        let i32t = s.t.i32;
        let first = s.op(e, "waveReadLaneFirst.i32", Attr::NoUnwind, i32t, 118, &[x]);
        store(&mut s, e, first);
        let then = s.m.new_block();
        let join = s.m.new_block();
        let c = s.m.cmp(e, pred::EQ, x, k0);
        s.m.terminate(e, Term::CondBr(c, then, join));
        let again = s.op(then, "waveReadLaneFirst.i32", Attr::NoUnwind, i32t, 118, &[x]);
        store(&mut s, then, again);
        s.m.terminate(then, Term::Br(join));
        s.m.terminate(join, Term::Ret);
        assert_eq!(s.m.dedup_lane_reads(), 0);
        assert_eq!(s.m.dedup_lane_indices(), 0);
    }

    /// `entry -> header <-> body`, `header -> after`: reads in `entry`, the loop's `body`
    /// and `after`, as `at` says.
    fn looped(at: [usize; 2]) -> u32 {
        let (mut s, x) = compute();
        let e = s.entry;
        let i32t = s.t.i32;
        let (k0, k1) = (s.m.i32(0), s.m.i32(1));
        let (header, body, after) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
        s.m.terminate(e, Term::Br(header));
        let n = s.m.phi(header, i32t);
        let next = s.m.bin(body, Bin::Add, n, k1);
        s.m.set_phi(n, vec![(k0, e), (next, body)]);
        let more = s.m.cmp(header, pred::IULT, n, x);
        s.m.terminate(header, Term::CondBr(more, body, after));
        s.m.terminate(body, Term::Br(header));
        s.m.terminate(after, Term::Ret);
        let blocks = [e, body, after];
        for b in at {
            let r = read(&mut s, blocks[b], x, 1);
            store(&mut s, blocks[b], r);
        }
        s.m.dedup_lane_reads()
    }

    #[test]
    fn reads_across_loops() {
        // Before the loop, then in it: each lane in the loop read it before.
        assert_eq!(looped([0, 1]), 1);
        // Before the loop, then after it.
        assert_eq!(looped([0, 2]), 1);
        // In the loop's header, then after it (lanes leave the loop in different passes): kept.
        let (mut s, x) = compute();
        let e = s.entry;
        let i32t = s.t.i32;
        let (k0, k1) = (s.m.i32(0), s.m.i32(1));
        let (header, body, after) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
        s.m.terminate(e, Term::Br(header));
        let n = s.m.phi(header, i32t);
        let r = read(&mut s, header, n, 1);
        store(&mut s, header, r);
        let next = s.m.bin(body, Bin::Add, n, k1);
        s.m.set_phi(n, vec![(k0, e), (next, body)]);
        let more = s.m.cmp(header, pred::IULT, n, x);
        s.m.terminate(header, Term::CondBr(more, body, after));
        s.m.terminate(body, Term::Br(header));
        let r = read(&mut s, after, n, 1);
        store(&mut s, after, r);
        s.m.terminate(after, Term::Ret);
        assert_eq!(s.m.dedup_lane_reads(), 0);
    }

    /// A cycle entered at two blocks (`entry -> a`, `entry -> b`, `a <-> b`): no natural loop
    /// holds it, so the pass does nothing, not even outside it.
    #[test]
    fn a_cycle_that_is_not_a_natural_loop_leaves_the_program_alone() {
        let (mut s, x) = compute();
        let e = s.entry;
        let k0 = s.m.i32(0);
        let first = read(&mut s, e, x, 1);
        store(&mut s, e, first);
        let (a, b, out) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
        let c = s.m.cmp(e, pred::EQ, x, k0);
        s.m.terminate(e, Term::CondBr(c, a, b));
        let ra = read(&mut s, a, x, 1);
        store(&mut s, a, ra);
        let ca = s.m.cmp(a, pred::EQ, ra, k0);
        s.m.terminate(a, Term::CondBr(ca, b, out));
        let rb = read(&mut s, b, x, 1);
        store(&mut s, b, rb);
        let cb = s.m.cmp(b, pred::EQ, rb, k0);
        s.m.terminate(b, Term::CondBr(cb, a, out));
        s.m.terminate(out, Term::Ret);
        assert_eq!(s.m.dedup_lane_reads(), 0);
        assert_eq!(calls(&s, "dx.op.quadReadLaneAt.i32"), 3);
    }

    /// The compute derivative reads of `quad_lanes`: the lane index made again in a dominated
    /// block becomes the first, the lanes built of it are one value after the merge, and the
    /// read of each lane is the first.
    #[test]
    fn derivative_reads_of_a_compute_program_are_one_after_the_lane_index() {
        let build = || {
            let (mut s, x) = compute();
            let e = s.entry;
            let i32t = s.t.i32;
            let k0 = s.m.i32(0);
            let then = s.m.new_block();
            let join = s.m.new_block();
            for b in [e, then] {
                let lane = s.op(b, "waveGetLaneIndex", Attr::ReadOnly, i32t, 111, &[]);
                let not3 = s.m.i32(!3);
                let first = s.m.bin(b, Bin::And, lane, not3);
                let k1 = s.m.i32(1);
                let src = s.m.bin(b, Bin::Or, first, k1);
                let r = s.op(b, "waveReadLaneAt.i32", Attr::NoUnwind, i32t, 117, &[x, src]);
                store(&mut s, b, r);
                if b == e {
                    let c = s.m.cmp(e, pred::EQ, x, k0);
                    s.m.terminate(e, Term::CondBr(c, then, join));
                }
            }
            s.m.terminate(then, Term::Br(join));
            s.m.terminate(join, Term::Ret);
            s
        };
        // Off: two reads, two lane indices.
        let mut off = build();
        off.m.optimise_with(MODULE, 0, Extra::default());
        assert_eq!(calls(&off, "dx.op.waveReadLaneAt.i32"), 2);
        assert_eq!(calls(&off, "dx.op.waveGetLaneIndex"), 2);
        // On: one of each.
        let mut on = build();
        on.m.optimise_with(MODULE, 0, Extra { dedup_lanes: true, ..Extra::default() });
        assert_eq!(calls(&on, "dx.op.waveReadLaneAt.i32"), 1);
        assert_eq!(calls(&on, "dx.op.waveGetLaneIndex"), 1);
    }

    /// Without the switch (`Extra::default()`) the clean-up leaves a dominated read alone.
    #[test]
    fn off_by_default() {
        assert!(!Extra::default().dedup_lanes);
        let (mut s, _) = diamond(1);
        s.m.optimise_with(MODULE, 0, Extra::default());
        assert_eq!(calls(&s, "dx.op.quadReadLaneAt.i32"), 2);
        let (mut s, _) = diamond(1);
        s.m.optimise_with(MODULE, 0, Extra { dedup_lanes: true, ..Extra::default() });
        assert_eq!(calls(&s, "dx.op.quadReadLaneAt.i32"), 1);
    }
}
