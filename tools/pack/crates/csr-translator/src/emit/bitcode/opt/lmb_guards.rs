//! `LARP_SHADER_LMB_OPT=legacy` ([`super::LMB_LEGACY`]): the zero tests of a legacy multiply
//! (`v_mul_legacy_f32`) that can never hold are left
//! out. After larp-more-better's FLM3 (`emit/bitcode/opt/flm3.rs`,
//! `simplify_legacy_mul_guards`, larp-frontier lineage, GPL-3.0-or-later) in its exact
//! `LEGACY-MUL-ZERO-SIGN` mode only, with a prover of our own:
//!
//! - larp-more-better's default mode drops the guard when one factor is a non-zero constant or
//!   both are finite, so a zero factor then gives `±0` by IEEE rules where the console's legacy
//!   multiply gives `+0` (a sign change: not taken here);
//! - its bound arithmetic rounds the bound it asks of an operand to the nearest float
//!   (`a + k >= m` asked as `a >= m - k`, with `m - k` rounded), so a sum it proves at least
//!   `1e-18` can be exactly zero (`a = -1, k = 1`); not taken here either.
//!
//! The lowering of a legacy multiply is `select(a == 0 | b == 0, +0.0, a * b)` (`lower.rs`
//! `legacy_mul`; one compare once FOLD has dropped a constant's). A compare `x == 0.0` (`OEQ`)
//! that is false for every value `x` can take is left out of it, and the select with it when no
//! compare is left: the select then gives the product it gave before for every input. Nothing
//! else changes: the product is the same instruction, so the module computes the same bits.
//!
//! `x == 0.0` is false for every `x` this file proves "never zero": a NaN, an infinity, or a
//! float of magnitude at least the least normal float (2^-126), so the answer does not depend
//! on whether the host flushes denormals; and wherever a proof rests on another compare of `x`
//! (a branch taken on `x != 0`, `x > k`), that compare runs in the same program and under the
//! same float mode as the zero test.

use super::*;

/// The least normal f32: a constant at least this far from zero compares unequal to zero
/// whether or not the host flushes denormals.
const MIN_NORMAL: f32 = f32::MIN_POSITIVE;

/// A condition known to be `want` in the blocks a branch on it dominates.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Fact {
    cond: V,
    want: bool,
}

impl Module {
    fn lmb_is_f32(&self, v: V) -> bool {
        matches!(self.types[self.type_of(v).0 as usize], TypeDef::Float)
    }

    /// `v` with `bitcast(bitcast(x))` round trips to the same type taken off.
    fn lmb_peel(&self, mut v: V) -> V {
        for _ in 0..8 {
            let V::Inst(i) = v else { break };
            let Op::Cast(Cast::Bitcast, x) = self.insts[i as usize].op else { break };
            let V::Inst(j) = x else { break };
            match self.insts[j as usize].op {
                Op::Cast(Cast::Bitcast, inner) if self.type_of(inner) == self.type_of(v) => v = inner,
                _ => break,
            }
        }
        v
    }

    fn lmb_same(&self, a: V, b: V) -> bool {
        self.lmb_peel(a) == self.lmb_peel(b)
    }

    /// The opcode and operands of a `dx.op` call `v` of one of `names`.
    fn lmb_dx<'a>(&'a self, v: V, names: &[&str]) -> Option<(u64, &'a [V])> {
        let V::Inst(i) = v else { return None };
        let Op::Call(f, args) = &self.insts[i as usize].op else { return None };
        if !names.contains(&self.funcs[*f as usize].name.as_str()) {
            return None;
        }
        let (_, code) = self.int_k(*args.first()?)?;
        Some((code, &args[1..]))
    }

    /// The value read by `WaveReadLaneFirst(x)` (`v`'s source `x`), if `v` is one: a property
    /// [`Self::lmb_pos`] / [`Self::lmb_nonneg`] proves for `x` holds in every lane, so for the
    /// lane read too (not so the branch facts of [`Self::lmb_never_zero`], which are this lane's).
    fn lmb_lane_read(&self, v: V) -> Option<V> {
        match self.lmb_dx(v, &["dx.op.waveReadLaneFirst.f32"]) {
            Some((118, [x])) => Some(*x),
            _ => None,
        }
    }

    /// Whether `v` is NaN or `>= +0` / `-0` (never below zero): the sign of a non-NaN `v` is
    /// clear or `v` is a zero.
    fn lmb_nonneg(&self, v: V, depth: u32) -> bool {
        let v = self.lmb_peel(v);
        if let Some(x) = self.lmb_lane_read(v) {
            return depth > 0 && self.lmb_nonneg(x, depth - 1);
        }
        if let Some(k) = self.float_k(v) {
            return k.is_nan() || k >= 0.0;
        }
        let Some(next) = depth.checked_sub(1) else { return false };
        let V::Inst(i) = v else { return false };
        match &self.insts[i as usize].op {
            Op::Select(_, a, b) => self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next),
            // x * x: +0, a positive number, +inf or NaN.
            Op::Bin(Bin::Mul, a, b) if self.lmb_is_f32(v) => {
                self.lmb_same(*a, *b) || (self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next))
            }
            Op::Bin(Bin::Add, a, b) if self.lmb_is_f32(v) => self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next),
            _ => {
                if let Some((code, args)) = self.lmb_dx(v, &["dx.op.unary.f32"]) {
                    // FAbs 6, Saturate 7, Exp 21, Sqrt 24 (of a non-negative value; sqrt(-0) = -0)
                    return match (code, args) {
                        (6 | 7 | 21, [_]) => true,
                        (24, [x]) => self.lmb_nonneg(*x, next),
                        _ => false,
                    };
                }
                if let Some((code, args)) = self.lmb_dx(v, &["dx.op.binary.f32"]) {
                    // FMax 35: either source non-negative and not NaN-able to a negative
                    // result: max(a, b) >= a when neither is NaN, and a NaN source gives the other.
                    return match (code, args) {
                        (35, [a, b]) => self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next)
                            || self.float_k(*a).is_some_and(|k| k >= 0.0)
                            || self.float_k(*b).is_some_and(|k| k >= 0.0),
                        (36, [a, b]) => self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next),
                        _ => false,
                    };
                }
                if let Some((46, [a, b, c])) = self.lmb_dx(v, &["dx.op.tertiary.f32"]) {
                    // FMad: a * b + c, fused or not, is at least +0 when both terms are.
                    let product = self.lmb_same(*a, *b) || (self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next));
                    return product && self.lmb_nonneg(*c, next);
                }
                false
            }
        }
    }

    /// Whether `v` is NaN or `>= MIN_NORMAL` (a positive normal number or +inf).
    fn lmb_pos(&self, v: V, depth: u32) -> bool {
        let v = self.lmb_peel(v);
        if let Some(x) = self.lmb_lane_read(v) {
            return depth > 0 && self.lmb_pos(x, depth - 1);
        }
        if let Some(k) = self.float_k(v) {
            return k.is_nan() || k >= MIN_NORMAL;
        }
        let Some(next) = depth.checked_sub(1) else { return false };
        let V::Inst(i) = v else { return false };
        match &self.insts[i as usize].op {
            Op::Select(_, a, b) => self.lmb_pos(*a, next) && self.lmb_pos(*b, next),
            // a + b with a >= m and b >= 0 (or -0): rounding is monotone and m is a float, so
            // the sum is at least m (or NaN / +inf).
            Op::Bin(Bin::Add, a, b) if self.lmb_is_f32(v) => {
                (self.lmb_pos(*a, next) && self.lmb_nonneg(*b, next))
                    || (self.lmb_pos(*b, next) && self.lmb_nonneg(*a, next))
            }
            // k * a with a constant k >= 1: at least a (rounding is monotone, k * m >= m).
            Op::Bin(Bin::Mul, a, b) if self.lmb_is_f32(v) => {
                (self.float_k(*a).is_some_and(|k| k >= 1.0 && k.is_finite()) && self.lmb_pos(*b, next))
                    || (self.float_k(*b).is_some_and(|k| k >= 1.0 && k.is_finite()) && self.lmb_pos(*a, next))
            }
            _ => {
                // Sqrt of a value >= m: at least sqrt(m) > m (or NaN / +inf).
                if let Some((24, [x])) = self.lmb_dx(v, &["dx.op.unary.f32"]) {
                    return self.lmb_pos(*x, next);
                }
                if let Some((code, args)) = self.lmb_dx(v, &["dx.op.binary.f32"]) {
                    return match (code, args) {
                        // FMax with a source >= m that is no NaN (a constant): the result is
                        // that source or more.
                        (35, [a, b]) => {
                            self.float_k(*a).is_some_and(|k| k >= MIN_NORMAL && k.is_finite())
                                || self.float_k(*b).is_some_and(|k| k >= MIN_NORMAL && k.is_finite())
                        }
                        // FMin of two such: the smaller, or the other where one is NaN.
                        (36, [a, b]) => self.lmb_pos(*a, next) && self.lmb_pos(*b, next),
                        _ => false,
                    };
                }
                if let Some((46, [a, b, c])) = self.lmb_dx(v, &["dx.op.tertiary.f32"]) {
                    let product = self.lmb_same(*a, *b) || (self.lmb_nonneg(*a, next) && self.lmb_nonneg(*b, next));
                    return product && self.lmb_pos(*c, next);
                }
                false
            }
        }
    }

    /// Whether `fact` (a condition and the value it has) implies, through a compare of `x`
    /// with a constant, that `x == 0.0` is false. Walks `!`, `&` and `|` of conditions.
    fn lmb_fact_nonzero(&self, fact: Fact, x: V, depth: u32) -> bool {
        let Some(next) = depth.checked_sub(1) else { return false };
        let V::Inst(i) = fact.cond else { return false };
        match &self.insts[i as usize].op {
            Op::Cmp(p, lhs, rhs) => {
                // (lt, eq, gt): the relations of the compared value to the constant the
                // compare holds for; NaN aside (a NaN `x` compares unequal to zero anyway).
                let (mut lt, mut eq, mut gt) = match *p {
                    pred::OEQ | pred::UEQ => (false, true, false),
                    pred::ONE | pred::UNE => (true, false, true),
                    pred::OGT | pred::UGT => (false, false, true),
                    pred::OGE | pred::UGE => (false, true, true),
                    pred::OLT | pred::ULT => (true, false, false),
                    pred::OLE | pred::ULE => (true, true, false),
                    _ => return false,
                };
                let (val, k) = if let Some(k) = self.float_k(*rhs).filter(|k| k.is_finite()) {
                    (*lhs, k)
                } else if let Some(k) = self.float_k(*lhs).filter(|k| k.is_finite()) {
                    std::mem::swap(&mut lt, &mut gt);
                    (*rhs, k)
                } else {
                    return false;
                };
                if !self.lmb_is_f32(val) {
                    return false;
                }
                // |x| compared: `x` itself is zero exactly when |x| is.
                let (val, abs) = match self.lmb_dx(self.lmb_peel(val), &["dx.op.unary.f32"]) {
                    Some((6, [inner])) => (*inner, true),
                    _ => (val, false),
                };
                if !self.lmb_same(val, x) {
                    return false;
                }
                if !fact.want {
                    (lt, eq, gt) = (!lt, !eq, !gt);
                }
                // A zero `x` (or |x|) would compare equal to a zero constant, below a normal
                // positive one and above a normal negative one, under either float mode.
                let zero_excluded = (k == 0.0 && !eq)
                    || (k >= MIN_NORMAL && !lt)
                    || (!abs && k <= -MIN_NORMAL && !gt);
                zero_excluded
            }
            Op::Bin(Bin::Xor, a, b) => {
                let (c, flip) = match (self.int_k(*a), self.int_k(*b)) {
                    (None, Some((1, k))) => (*a, k != 0),
                    (Some((1, k)), None) => (*b, k != 0),
                    _ => return false,
                };
                self.lmb_fact_nonzero(Fact { cond: c, want: fact.want != flip }, x, next)
            }
            Op::Bin(Bin::And, a, b) if fact.want => {
                self.lmb_fact_nonzero(Fact { cond: *a, want: true }, x, next)
                    || self.lmb_fact_nonzero(Fact { cond: *b, want: true }, x, next)
            }
            Op::Bin(Bin::Or, a, b) if !fact.want => {
                self.lmb_fact_nonzero(Fact { cond: *a, want: false }, x, next)
                    || self.lmb_fact_nonzero(Fact { cond: *b, want: false }, x, next)
            }
            _ => false,
        }
    }

    /// Whether `x == 0.0` is false for every value `x` takes where `facts` hold.
    fn lmb_never_zero(&self, x: V, facts: &[Fact], depth: u32) -> bool {
        let x = self.lmb_peel(x);
        if let Some(k) = self.float_k(x) {
            return k.is_nan() || k.is_infinite() || k.abs() >= MIN_NORMAL;
        }
        // the branches nearest the select, at the first two levels only (bounded work)
        if depth >= 5 && facts.iter().rev().take(32).any(|&f| self.lmb_fact_nonzero(f, x, 5)) {
            return true;
        }
        if self.lmb_pos(x, depth.min(4)) {
            return true;
        }
        let Some(next) = depth.checked_sub(1) else { return false };
        let V::Inst(i) = x else { return false };
        match &self.insts[i as usize].op {
            Op::Select(_, a, b) => self.lmb_never_zero(*a, facts, next) && self.lmb_never_zero(*b, facts, next),
            // -y (0 - y, either zero): zero exactly when y is.
            Op::Bin(Bin::Sub, z, y) if self.lmb_is_f32(x) && self.float_k(*z) == Some(0.0) => {
                self.lmb_never_zero(*y, facts, next)
            }
            // k * y with |k| >= 1: |k * y| >= |y| (or inf / NaN).
            Op::Bin(Bin::Mul, a, b) if self.lmb_is_f32(x) => {
                let big = |v: V| self.float_k(v).is_some_and(|k| k.is_finite() && k.abs() >= 1.0);
                (big(*a) && self.lmb_never_zero(*b, facts, next)) || (big(*b) && self.lmb_never_zero(*a, facts, next))
            }
            Op::Cast(Cast::Bitcast, bits) => self.lmb_never_zero_bits(*bits, facts, next),
            _ => {
                if let Some(y) = self.lmb_lane_read(x) {
                    // another lane's value: no branch fact of this lane applies to it
                    return self.lmb_never_zero(y, &[], next);
                }
                match self.lmb_dx(x, &["dx.op.unary.f32"]) {
                    // FAbs: zero exactly when its source is. Sqrt: zero exactly when its
                    // source is a zero (a denormal's root is normal; a negative's NaN).
                    Some((6 | 24, [y])) => return self.lmb_never_zero(*y, facts, next),
                    _ => {}
                }
                match self.lmb_dx(x, &["dx.op.binary.f32"]) {
                    // FMax / FMin give one of their sources (the other where one is NaN)
                    Some((35 | 36, [a, b])) => {
                        self.lmb_never_zero(*a, facts, next) && self.lmb_never_zero(*b, facts, next)
                    }
                    _ => false,
                }
            }
        }
    }

    /// [`Self::lmb_never_zero`] of the float whose i32 bits are `bits`.
    fn lmb_never_zero_bits(&self, bits: V, facts: &[Fact], depth: u32) -> bool {
        if let Some((32, k)) = self.int_k(bits) {
            let f = f32::from_bits(k as u32);
            return f.is_nan() || f.is_infinite() || f.abs() >= MIN_NORMAL;
        }
        let Some(next) = depth.checked_sub(1) else { return false };
        let V::Inst(j) = bits else { return false };
        match &self.insts[j as usize].op {
            Op::Cast(Cast::Bitcast, y) if self.lmb_is_f32(*y) => self.lmb_never_zero(*y, facts, next),
            Op::Select(_, a, b) => self.lmb_never_zero_bits(*a, facts, next) && self.lmb_never_zero_bits(*b, facts, next),
            // the sign bit set, cleared or flipped: the magnitude stays.
            Op::Bin(Bin::Xor | Bin::Or, a, b) => {
                let sign = |u: V| self.int_k(u).is_some_and(|(_, k)| k == 0 || k == 0x8000_0000);
                (sign(*a) && self.lmb_never_zero_bits(*b, facts, next))
                    || (sign(*b) && self.lmb_never_zero_bits(*a, facts, next))
            }
            Op::Bin(Bin::And, a, b) => {
                let abs = |u: V| self.int_k(u).is_some_and(|(_, k)| k == 0x7fff_ffff);
                (abs(*a) && self.lmb_never_zero_bits(*b, facts, next))
                    || (abs(*b) && self.lmb_never_zero_bits(*a, facts, next))
            }
            _ => false,
        }
    }

    /// `x` of a compare `x == +0.0` / `+0.0 == x` (`OEQ`), if `c` is one.
    fn lmb_zero_test(&self, c: V) -> Option<V> {
        let V::Inst(i) = c else { return None };
        let Op::Cmp(pred::OEQ, l, r) = self.insts[i as usize].op else { return None };
        let zero = |v: V| self.float_k(v) == Some(0.0);
        if zero(r) {
            Some(l)
        } else if zero(l) {
            Some(r)
        } else {
            None
        }
    }

    /// [`super::LMB_LEGACY`]: see the file's comment. Whether anything changed.
    pub(super) fn lmb_legacy_guards(&mut self) -> bool {
        if self.blocks.is_empty() {
            return false;
        }
        let tree = self.dominator_tree();
        let is_plus_zero = |m: &Self, v: V| matches!(v, V::Const(i) if m.consts[i as usize].1 == Const::Float(0));
        // (select, its new form): `None` the product itself, `Some(c)` a select on `c`.
        let mut edits: Vec<(u32, Option<V>)> = Vec::new();
        let mut facts: Vec<Fact> = Vec::new();
        // facts per block on its dominator path: walk the tree depth first
        let mut stack: Vec<(usize, usize)> = vec![(0, 0)];
        let mut path_facts: Vec<usize> = vec![0];
        while let Some(&(b, k)) = stack.last() {
            if k == 0 {
                // the edge into `b`, when `b` has one way in
                let mut pushed = 0;
                if tree.preds[b].len() == 1 {
                    let p = tree.preds[b][0];
                    if let Some(Term::CondBr(cond, t, f)) = self.blocks[p].term
                        && t != f
                        && matches!(cond, V::Inst(_))
                    {
                        facts.push(Fact { cond, want: b == t });
                        pushed = 1;
                    }
                }
                *path_facts.last_mut().unwrap() = pushed;
                for &id in &self.blocks[b].body {
                    let Op::Select(c, zero, V::Inst(product)) = self.insts[id as usize].op else { continue };
                    if !is_plus_zero(self, zero) || !self.lmb_is_f32(V::Inst(id)) {
                        continue;
                    }
                    let Op::Bin(Bin::Mul, a, bb) = self.insts[product as usize].op else { continue };
                    let factor = |x: V| self.lmb_same(x, a) || self.lmb_same(x, bb);
                    // the tests: `x == 0` or `x == 0 | y == 0` of the product's factors
                    let tests: Vec<(V, V)> = match self.lmb_zero_test(c) {
                        Some(x) => vec![(c, x)],
                        None => {
                            let V::Inst(ci) = c else { continue };
                            let Op::Bin(Bin::Or, l, r) = self.insts[ci as usize].op else { continue };
                            match (self.lmb_zero_test(l), self.lmb_zero_test(r)) {
                                (Some(x), Some(y)) => vec![(l, x), (r, y)],
                                _ => continue,
                            }
                        }
                    };
                    if !tests.iter().all(|&(_, x)| factor(x)) {
                        continue;
                    }
                    let kept: Vec<V> = tests
                        .iter()
                        .filter(|&&(_, x)| !self.lmb_never_zero(x, &facts, 6))
                        .map(|&(t, _)| t)
                        .collect();
                    match kept.as_slice() {
                        [] => edits.push((id, None)),
                        [one] if tests.len() == 2 => edits.push((id, Some(*one))),
                        _ => {}
                    }
                }
            }
            let children = &tree.children[b];
            if k < children.len() {
                stack.last_mut().unwrap().1 += 1;
                stack.push((children[k], 0));
                path_facts.push(0);
            } else {
                stack.pop();
                let n = path_facts.pop().unwrap();
                for _ in 0..n {
                    facts.pop();
                }
            }
        }
        if edits.is_empty() {
            return false;
        }
        let mut repl: Vec<Option<V>> = vec![None; self.insts.len()];
        for (id, form) in edits {
            match form {
                None => {
                    let Op::Select(_, _, product) = self.insts[id as usize].op else { unreachable!() };
                    repl[id as usize] = Some(product);
                }
                Some(c) => {
                    if let Op::Select(cond, _, _) = &mut self.insts[id as usize].op {
                        *cond = c;
                    }
                }
            }
        }
        // The replaced selects stay in their blocks with nothing reading them ([`DEAD`] drops
        // them), as `fold_scaled_integer_guards` leaves its own.
        if repl.iter().any(Option::is_some) {
            self.rewrite_values(&repl);
        }
        true
    }
}
