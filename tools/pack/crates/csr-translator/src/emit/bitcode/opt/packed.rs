//! `LARP_SHADER_DEAD_CHAN_NARROW=1` ([`super::Extra::dead_chan_narrow`], off by default): the
//! half of a packed word that a reader never sees is not computed for it. From tequila
//! 960efe5db8 (sub-commit d657d69, `LARP_DEAD_CHAN_NARROW`: `trim_packed_inputs`,
//! `low_half_input`, `and_mask`, `low_bits_zero`); its `unsigned_max` is our own
//! [`Module::known_u32_max`] (larpcity #5460) here, the same kind of sound upper bound.
//!
//! The console packs two 16-bit halves into one register (`v_pack_b32_f16`, `v_cvt_pk_*`,
//! `v_lshl_or_b32`, `v_and_or_b32`), and the lowering writes that as `or(low, high)` with `high`
//! shifted up by 16. A later reader that takes one half (`shl x, 16`, `and x, 0xffff`,
//! `lshr x, 16`) then still reads the whole `or`, and the other half's computation stays live.
//! Each 32-bit reader of `x = or(l, h)` reads instead:
//!
//! - `shl x, 16` and `and x, 0xffff` see only the low 16 bits of `x`. Where the low 16 bits of
//!   `h` are known zero ([`Module::low_bits_zero`]), those of `l | h` are those of `l`, so the
//!   reader reads `l` (`l` itself where it is `and(l', 0xffff)`: the same low 16 bits). An
//!   `and(x', 0xffff)` around `x` is looked through the same way.
//! - `lshr x, 16` sees only the high 16 bits. Where `l <= 0xffff` ([`Module::known_u32_max`]),
//!   those of `l | h` are those of `h`, so it reads `h`.
//! - `legacyF16ToF32(x)` (DXIL 131) converts the half in the low 16 bits of `x` and ignores the
//!   rest: it reads as `and x, 0xffff` does. (Tequila has this reader only with its NVIDIA-gated
//!   `LARP_F16_EXPAND`; it is exact on every host by DXIL's definition of the operation.)
//!
//! Every reader computes the same bits for every input. The value read instead is an operand of
//! (an operand of) the one it replaces, so it is made before the reader on every path. Nothing
//! else changes here; the dead-code pass that follows drops the half no reader needs.

use super::{Bin, Module, Op, V};

impl Module {
    /// The instruction `v` is, if any.
    fn packed_op(&self, v: V) -> Option<&Op> {
        let V::Inst(i) = v else { return None };
        Some(&self.insts[i as usize].op)
    }

    /// `x` where `v` is `and(x, k)` or `and(k, x)` with the 32-bit constant `k`.
    fn and_mask(&self, v: V, k: u32) -> Option<V> {
        let &Op::Bin(Bin::And, a, b) = self.packed_op(v)? else {
            return None;
        };
        [(a, b), (b, a)].into_iter().find_map(|(a, b)| (self.int_k(b) == Some((32, k.into()))).then_some(a))
    }

    /// Whether the low `count` bits of the integer `v` are zero for every input (`false` when
    /// not known, and at `depth` 0). A join is proved by its incoming values, each either the
    /// join itself, the join with a proved value added, subtracted, or-ed or xor-ed (by
    /// induction over the passes of its loop: the join holds such bits on entry and keeps
    /// them), or proved on its own.
    pub(super) fn low_bits_zero(&self, v: V, count: u32, depth: u32) -> bool {
        if count == 0 {
            return true;
        }
        if let Some((_, k)) = self.int_k(v) {
            return k.trailing_zeros() >= count;
        }
        if depth == 0 {
            return false;
        }
        let aligned = |x| self.low_bits_zero(x, count, depth - 1);
        match self.packed_op(v) {
            Some(&Op::Bin(Bin::Shl, x, s)) => self.int_k(s).is_some_and(|(bits, s)| {
                s < u64::from(bits) && self.low_bits_zero(x, count.saturating_sub(s as u32), depth - 1)
            }),
            Some(&Op::Bin(Bin::Mul, a, b)) => {
                if let Some((_, k)) = self.int_k(a) {
                    k == 0 || self.low_bits_zero(b, count.saturating_sub(k.trailing_zeros()), depth - 1)
                } else if let Some((_, k)) = self.int_k(b) {
                    k == 0 || self.low_bits_zero(a, count.saturating_sub(k.trailing_zeros()), depth - 1)
                } else {
                    aligned(a) || aligned(b)
                }
            }
            Some(&Op::Bin(Bin::Add | Bin::Sub | Bin::Or | Bin::Xor, a, b)) | Some(&Op::Select(_, a, b)) => {
                aligned(a) && aligned(b)
            }
            Some(&Op::Bin(Bin::And, a, b)) => aligned(a) || aligned(b),
            Some(Op::Phi(incoming)) if !incoming.is_empty() => incoming.iter().all(|&(inc, _)| {
                if inc == v {
                    return true;
                }
                if let Some(&Op::Bin(Bin::Add | Bin::Sub | Bin::Or | Bin::Xor, a, b)) = self.packed_op(inc) {
                    if a == v && aligned(b) {
                        return true;
                    }
                    if b == v && aligned(a) {
                        return true;
                    }
                }
                aligned(inc)
            }),
            _ => false,
        }
    }

    /// What a reader of the low 16 bits of `word` can read in its place (`word` itself when
    /// nothing is known): see the module documentation.
    fn low_half_input(&self, word: V) -> V {
        let word = self.and_mask(word, 0xffff).unwrap_or(word);
        if let Some(&Op::Bin(Bin::Or, left, right)) = self.packed_op(word) {
            for (low, high) in [(left, right), (right, left)] {
                if self.low_bits_zero(high, 16, 4) {
                    return self.and_mask(low, 0xffff).unwrap_or(low);
                }
            }
        }
        word
    }

    /// See the module documentation. Returns how many readers now read a half.
    pub(super) fn trim_packed_inputs(&mut self) -> u32 {
        let ids: Vec<u32> = self.blocks.iter().flat_map(|b| b.body.iter().copied()).collect();
        let mut trimmed = 0;
        for id in ids {
            let index = id as usize;
            if let Op::Call(f, args) = &self.insts[index].op
                && args.len() == 2
                && self.funcs[*f as usize].name == "dx.op.legacyF16ToF32"
                && self.int_k(args[0]) == Some((32, 131))
            {
                let word = args[1];
                let read = self.low_half_input(word);
                if read != word
                    && let Op::Call(_, args) = &mut self.insts[index].op
                {
                    args[1] = read;
                    trimmed += 1;
                }
                continue;
            }
            let Op::Bin(op, word, amount) = self.insts[index].op else { continue };
            if self.int_bits(self.insts[index].ty) != Some(32) {
                continue;
            }
            let read = match (op, self.int_k(amount)) {
                (Bin::Shl, Some((32, 16))) | (Bin::And, Some((32, 0xffff))) => self.low_half_input(word),
                (Bin::LShr, Some((32, 16))) => match self.packed_op(word) {
                    Some(&Op::Bin(Bin::Or, left, right)) => [(left, right), (right, left)]
                        .into_iter()
                        .find_map(|(low, high)| (self.known_u32_max(low, 4) <= 0xffff).then_some(high))
                        .unwrap_or(word),
                    _ => word,
                },
                _ => word,
            };
            if read != word {
                self.insts[index].op = Op::Bin(op, read, amount);
                trimmed += 1;
            }
        }
        trimmed
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::{Attr, Bin, Module, Op, Term, TypeDef, V};
    use super::super::{DEAD, Extra, FOLD, LOADS, LOADS_READS, MODULE};
    use crate::emit::shader::Shader;

    /// A module whose `n`th `reads` call (`dx.op.bufferLoad.i32` of index `n`) is an input.
    struct Kit {
        s: Shader,
        reads: V,
    }

    fn kit() -> Kit {
        let mut s = Shader::new(false);
        let i32t = s.t.i32;
        let fty = s.m.func_ty(i32t, vec![i32t, i32t]);
        s.m.ptr(fty);
        let reads = s.m.function("dx.op.bufferLoad.i32", fty, Some(Attr::ReadOnly), false);
        Kit { s, reads }
    }

    impl Kit {
        fn input(&mut self, n: u32) -> V {
            let (k0, kn) = (self.s.m.i32(0), self.s.m.i32(n));
            let b = self.s.entry;
            self.s.m.call(b, self.reads, vec![k0, kn])
        }
        fn k(&mut self, x: u32) -> V {
            self.s.m.i32(x)
        }
        fn bin(&mut self, op: Bin, a: V, b: V) -> V {
            let e = self.s.entry;
            self.s.m.bin(e, op, a, b)
        }
        fn store(&mut self, v: V) {
            let e = self.s.entry;
            let ptr = self.s.m.global("out", self.s.t.i32, 0);
            self.s.m.store(e, ptr, v);
        }
    }

    /// The value of `v` for the inputs `ins` (by the index of their `reads` call).
    fn eval(m: &Module, v: V, ins: &[u32]) -> u32 {
        match v {
            V::Const(_) => m.int_k(v).expect("an integer constant").1 as u32,
            V::Inst(i) => match &m.insts[i as usize].op {
                Op::Call(_, args) => ins[m.int_k(args[1]).expect("an input's index").1 as usize],
                &Op::Bin(op, a, b) => {
                    let (a, b) = (eval(m, a, ins), eval(m, b, ins));
                    match op {
                        Bin::And => a & b,
                        Bin::Or => a | b,
                        Bin::Xor => a ^ b,
                        Bin::Add => a.wrapping_add(b),
                        Bin::Mul => a.wrapping_mul(b),
                        Bin::Shl => a << (b & 31),
                        Bin::LShr => a >> (b & 31),
                        op => panic!("unexpected {op:?}"),
                    }
                }
                op => panic!("unexpected {op:?}"),
            },
            _ => panic!("unexpected value"),
        }
    }

    /// What the module stores, in order, for the inputs `ins`.
    fn stored(m: &Module, ins: &[u32]) -> Vec<u32> {
        m.blocks
            .iter()
            .flat_map(|b| &b.body)
            .filter_map(|&i| match m.insts[i as usize].op {
                Op::Store(_, v) => Some(eval(m, v, ins)),
                _ => None,
            })
            .collect()
    }

    fn reads_left(m: &Module) -> usize {
        m.blocks
            .iter()
            .flat_map(|b| &b.body)
            .filter(|&&i| matches!(&m.insts[i as usize].op, Op::Call(f, _) if m.funcs[*f as usize].name == "dx.op.bufferLoad.i32"))
            .count()
    }

    /// `x = or(and(a, 0xffff), shl(b, 16))` and its readers: `shl x, 16`, `and x, 0xffff`,
    /// `lshr x, 16`, each stored; with `high_only` the `lshr` alone.
    fn packed(high_only: bool, low_only: bool) -> Kit {
        let mut k = kit();
        let (a, b) = (k.input(0), k.input(1));
        let (m16, s16) = (k.k(0xffff), k.k(16));
        let low = k.bin(Bin::And, a, m16);
        let high = k.bin(Bin::Shl, b, s16);
        let x = k.bin(Bin::Or, low, high);
        if !high_only {
            let up = k.bin(Bin::Shl, x, s16);
            k.store(up);
            let masked = k.bin(Bin::And, x, m16);
            k.store(masked);
        }
        if !low_only {
            let down = k.bin(Bin::LShr, x, s16);
            k.store(down);
        }
        let e = k.s.entry;
        k.s.m.terminate(e, Term::Ret);
        k
    }

    fn on() -> Extra {
        Extra { dead_chan_narrow: true, ..Extra::default() }
    }

    const INPUTS: [[u32; 2]; 6] =
        [[0, 0], [0xffff_ffff, 0xffff_ffff], [0x1234_5678, 0x9abc_def0], [0xffff, 0x1_0000], [0x8000_0001, 7], [3, 0xffff_0000]];

    #[test]
    fn readers_of_one_half_read_that_half_and_store_the_same() {
        for (high_only, low_only) in [(false, false), (true, false), (false, true)] {
            let plain = packed(high_only, low_only).s.m;
            let mut trimmed = packed(high_only, low_only).s.m;
            trimmed.optimise_with(FOLD | DEAD, 0, on());
            for ins in INPUTS {
                assert_eq!(stored(&trimmed, &ins), stored(&plain, &ins), "{ins:x?}");
            }
            // The half no reader needs is not read any more.
            assert_eq!(reads_left(&trimmed), if high_only || low_only { 1 } else { 2 });
            let mut kept = packed(high_only, low_only).s.m;
            kept.optimise_with(FOLD | DEAD, 0, Extra::default());
            assert_eq!(reads_left(&kept), 2, "off: as before");
        }
    }

    #[test]
    fn the_readers_read_the_halves() {
        let mut m = packed(false, false).s.m;
        let ins = |m: &Module, n: u64| {
            m.blocks[0]
                .body
                .iter()
                .copied()
                .find(|&i| matches!(&m.insts[i as usize].op, Op::Call(_, args) if m.int_k(args[1]) == Some((32, n))))
                .map(V::Inst)
                .expect("the input")
        };
        let (a, b) = (ins(&m, 0), ins(&m, 1));
        assert_eq!(m.trim_packed_inputs(), 3);
        let readers: Vec<Op> = m.blocks[0]
            .body
            .iter()
            .filter_map(|&i| match m.insts[i as usize].op {
                Op::Store(_, V::Inst(r)) => Some(m.insts[r as usize].op.clone()),
                _ => None,
            })
            .collect();
        assert!(matches!(readers[0], Op::Bin(Bin::Shl, x, _) if x == a), "{readers:?}");
        assert!(matches!(readers[1], Op::Bin(Bin::And, x, _) if x == a), "{readers:?}");
        assert!(
            matches!(readers[2], Op::Bin(Bin::LShr, V::Inst(h), _) if matches!(m.insts[h as usize].op, Op::Bin(Bin::Shl, y, _) if y == b)),
            "{readers:?}"
        );
    }

    /// Where the other half may reach into this one, nothing changes.
    #[test]
    fn halves_that_may_overlap_are_left() {
        let mut k = kit();
        let (a, b) = (k.input(0), k.input(1));
        let (s8, s16, m16) = (k.k(8), k.k(16), k.k(0xffff));
        // `high` is only shifted by 8: its bits 8-15 reach the low half.
        let high = k.bin(Bin::Shl, b, s8);
        let x = k.bin(Bin::Or, a, high);
        let up = k.bin(Bin::Shl, x, s16);
        k.store(up);
        let masked = k.bin(Bin::And, x, m16);
        k.store(masked);
        // `a` is not known to fit in 16 bits: its high bits reach the high half.
        let down = k.bin(Bin::LShr, x, s16);
        k.store(down);
        let e = k.s.entry;
        k.s.m.terminate(e, Term::Ret);
        assert_eq!(k.s.m.trim_packed_inputs(), 0);
    }

    #[test]
    fn low_bits_zero_follows_shifts_products_and_joins() {
        let mut k = kit();
        let a = k.input(0);
        let (s16, s12, k16, k3) = (k.k(16), k.k(12), k.k(0x1_0000), k.k(3));
        let sh = k.bin(Bin::Shl, a, s16);
        let sh12 = k.bin(Bin::Shl, a, s12);
        let mul = k.bin(Bin::Mul, a, k16);
        let odd = k.bin(Bin::Mul, sh, k3);
        let and = k.bin(Bin::And, a, sh);
        let add = k.bin(Bin::Add, sh, mul);
        let mixed = k.bin(Bin::Add, sh, a);
        let m = &k.s.m;
        assert!(m.low_bits_zero(sh, 16, 4));
        assert!(!m.low_bits_zero(sh12, 16, 4));
        assert!(m.low_bits_zero(sh12, 12, 4));
        assert!(m.low_bits_zero(mul, 16, 4));
        assert!(m.low_bits_zero(odd, 16, 4));
        assert!(m.low_bits_zero(and, 16, 4));
        assert!(m.low_bits_zero(add, 16, 4));
        assert!(!m.low_bits_zero(mixed, 16, 4));
        assert!(!m.low_bits_zero(a, 1, 4));
        // A loop's join that adds multiples of 2^16 to a multiple of 2^16.
        let mut k = kit();
        let a = k.input(0);
        let (s16, k0) = (k.k(16), k.k(0));
        let step = k.bin(Bin::Shl, a, s16);
        let e = k.s.entry;
        let (head, body, out) = (k.s.m.new_block(), k.s.m.new_block(), k.s.m.new_block());
        k.s.m.terminate(e, Term::Br(head));
        let i32t = k.s.t.i32;
        let n = k.s.m.phi(head, i32t);
        let next = k.s.m.bin(body, Bin::Add, n, step);
        k.s.m.set_phi(n, vec![(k0, e), (next, body)]);
        let c = k.s.m.cmp(head, super::super::pred::NE, n, a);
        k.s.m.terminate(head, Term::CondBr(c, body, out));
        k.s.m.terminate(body, Term::Br(head));
        k.s.m.terminate(out, Term::Ret);
        assert!(k.s.m.low_bits_zero(n, 16, 4));
        // Started at an odd value: not.
        let k1 = k.s.m.i32(1);
        k.s.m.set_phi(n, vec![(k1, e), (next, body)]);
        assert!(!k.s.m.low_bits_zero(n, 16, 4));
    }

    /// Part (a): the raw reads are narrowed after the last dead-code pass, so a lane whose
    /// only reader was dead is not read.
    #[test]
    fn raw_reads_are_narrowed_after_the_dead_code_goes() {
        let narrowed_to = |extra: Extra| {
            let mut s = Shader::new(false);
            let b = s.entry;
            let handle = s.root_srv_handle(3);
            let ptr = s.m.global("offset", s.t.i32, 3);
            let at = s.m.load(b, ptr);
            let unused = s.m.undef(s.t.i32);
            let (all, four) = (s.m.i8(15), s.m.i32(4));
            let i32t = s.t.i32;
            let ret = s.m.ty(TypeDef::Struct(Some("dx.types.ResRet.i32".into()), vec![i32t; 5]));
            let read = s.op(b, "rawBufferLoad.i32", Attr::ReadOnly, ret, 139, &[handle, at, unused, all, four]);
            let e0 = s.m.extract(b, read, 0);
            let e3 = s.m.extract(b, read, 3);
            // dead: nothing reads it
            s.m.bin(b, Bin::Add, e0, e3);
            let out = s.m.global("out", s.t.i32, 0);
            s.m.store(b, out, e0);
            s.m.terminate(b, Term::Ret);
            s.m.optimise_with(LOADS | DEAD, 0, extra);
            let V::Inst(r) = read else { unreachable!() };
            match &s.m.insts[r as usize].op {
                Op::Call(_, args) => s.m.int_k(args[4]).expect("a mask").1,
                op => panic!("{op:?}"),
            }
        };
        let reads = Extra { loads: LOADS_READS, ..Extra::default() };
        assert_eq!(narrowed_to(reads), 15, "off: lane 3 had a reader when the trim ran");
        assert_eq!(narrowed_to(Extra { dead_chan_narrow: true, ..reads }), 1);
        // Without LOADS_READS the switch narrows nothing.
        assert_eq!(narrowed_to(on()), 15);
    }

    /// A half widened to f32 reads the low half too.
    #[test]
    fn a_widened_half_reads_the_low_half() {
        let mut k = kit();
        let (a, b) = (k.input(0), k.input(1));
        let (m16, s16) = (k.k(0xffff), k.k(16));
        let low = k.bin(Bin::And, a, m16);
        let high = k.bin(Bin::Shl, b, s16);
        let x = k.bin(Bin::Or, low, high);
        let e = k.s.entry;
        let f32t = k.s.t.f32;
        let wide = k.s.op(e, "legacyF16ToF32", Attr::ReadNone, f32t, 131, &[x]);
        let out = k.s.m.global("wide", f32t, 0);
        k.s.m.store(e, out, wide);
        k.s.m.terminate(e, Term::Ret);
        let mut m = k.s.m;
        assert_eq!(m.trim_packed_inputs(), 1);
        let V::Inst(w) = wide else { unreachable!() };
        assert!(matches!(&m.insts[w as usize].op, Op::Call(_, args) if args[1] == a));
        m.optimise_with(FOLD | DEAD, 0, on());
        assert_eq!(reads_left(&m), 1, "the high half's input is gone");
    }

    /// Without the switch (`Extra::default()`) nothing changes, also over every pass.
    #[test]
    fn off_by_default() {
        assert!(!Extra::default().dead_chan_narrow);
        let plain = packed(false, false).s.m;
        let mut m = packed(false, false).s.m;
        m.optimise_with(MODULE, 0, Extra::default());
        assert_eq!(reads_left(&m), 2);
        for ins in INPUTS {
            assert_eq!(stored(&m, &ins), stored(&plain, &ins));
        }
    }
}
