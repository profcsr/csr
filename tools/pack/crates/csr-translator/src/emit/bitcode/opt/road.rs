//! `LARP_ROAD_NORMAL_GRADIENTS` (off unless `1`, `on`, `true` or `yes`; a picture option, keyed per program): the road material's
//! normals read with the gradients of where their coordinates join.
//!
//! The road material's pixel program ([`ROAD_MATERIAL`]) reads the normals of its four layers each in a branch of its own, all at one of the
//! same two parallax-corrected coordinate pairs. Neighbouring pixels can leave out different layers, so the implicit gradient of such a read
//! can take a pixel that never made the coordinates: a steep normal on one pixel, a dark speck or ring under headlights. Here the fine
//! derivatives of both pairs are made at the block where the pairs join, above every layer's branch, and each read takes those of the pair it
//! selects (`SampleGrad`). The reads stay in their branches: as many of them, the same views, offsets, level clamp and sampler bias. Nothing
//! changes unless all four reads have that shape, and no other program is touched. The title's own picture differs where it had the specks,
//! so it is asked for.
//!
//! From vodka 0.9.0 (643a8c3c9f, skuza, `crates/larp-shader/src/emit/bitcode/opt.rs` `road_normal_gradients`), adapted from VODKA #1566 by
//! rison1337, GPL-3.0-or-later; written for this translator's module. Vodka's later replacement program for the same material (0.9.1,
//! 31f7b40998) is not taken: the native pack has no replacement programs (G1).
use std::collections::HashMap;
use std::sync::OnceLock;

use super::Attr;
use super::{Module, Op, Ty, V};

/// The road material's pixel program, by its hash.
pub(crate) const ROAD_MATERIAL: u64 = 0xd4f7_cbbb_f181_e452;

/// `dx.op` codes: a sample, its gradient form, the fine derivatives along x and y.
const SAMPLE_GRAD: u32 = 63;
const FINE_X: u32 = 85;
const FINE_Y: u32 = 86;

/// Whether the option is asked for in this run. Read once.
pub(crate) fn road_on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        std::env::var("LARP_ROAD_NORMAL_GRADIENTS").is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "1" | "on" | "true" | "yes"))
    })
}

impl Module {
    /// A call of `dx.op.<name>` with `code` and `args` at the end of `block`, declared if it is not.
    fn road_dx_op(&mut self, block: usize, name: &str, attr: Attr, ret: Ty, code: u32, args: &[V]) -> V {
        let i32t = self.int(32);
        let mut params = vec![i32t];
        params.extend(args.iter().map(|&a| self.type_of(a)));
        let fty = self.func_ty(ret, params);
        self.ptr(fty);
        let f = self.function(&format!("dx.op.{name}"), fty, Some(attr), false);
        let mut all = vec![self.i32(code)];
        all.extend_from_slice(args);
        self.call(block, f, all)
    }

    /// [`ROAD_MATERIAL`]'s four normal reads given the gradients of their coordinates' join; whether they were.
    pub(super) fn road_normal_gradients(&mut self) -> bool {
        let Some(&sample) = self.func_ids.get("dx.op.sample.f32") else { return false };
        let reached = self.reached();
        let mut joins = HashMap::new();
        let mut channels = HashMap::<u32, u32>::new();
        for (block, b) in self.blocks.iter().enumerate().filter(|(b, _)| reached[*b]) {
            joins.extend(b.phis.iter().map(|&id| (V::Inst(id), block)));
            for &id in &b.body {
                if let Op::Extract(V::Inst(read), channel) = self.insts[id as usize].op {
                    *channels.entry(read).or_default() |= 1 << channel;
                }
            }
        }
        let op = |v: V| match v {
            V::Inst(i) => Some(&self.insts[i as usize].op),
            _ => None,
        };
        // The normals are the only reads of two channels at a selected pair. (Register and block numbers differ between hosts.)
        let mut sites = Vec::new();
        for (block, b) in self.blocks.iter().enumerate().filter(|(b, _)| reached[*b]) {
            for (at, &id) in b.body.iter().enumerate() {
                let Op::Call(f, args) = &self.insts[id as usize].op else { continue };
                if *f != sample || args.len() != 11 || channels.get(&id) != Some(&3) {
                    continue;
                }
                let (Some(&Op::Select(cond, u, s)), Some(&Op::Select(other, v, t))) = (op(args[3]), op(args[4])) else { continue };
                let uv = [u, v, s, t];
                let Some(&join) = joins.get(&u) else { continue };
                if cond == other && uv.iter().all(|x| joins.get(x) == Some(&join)) {
                    sites.push((block, at, id, cond, join, uv));
                }
            }
        }
        let &[(.., join, uv), _, _, _] = sites.as_slice() else { return false };
        let tree = self.dominator_tree();
        if !sites.iter().all(|&(block, .., j, pairs)| j == join && pairs == uv && block != join && Self::dominates(&tree.idom, join, block)) {
            return false;
        }
        // At the end of the join's body: below its phis, above its branch.
        let float = self.float();
        let gradients = [FINE_X, FINE_Y].map(|fine| uv.map(|x| self.road_dx_op(join, "unary.f32", Attr::ReadNone, float, fine, &[x])));
        let undef = self.undef(float);
        // From the last read of a block to its first, so that `at` stays right.
        for &(block, at, id, cond, ..) in sites.iter().rev() {
            let rest = self.blocks[block].body.split_off(at);
            let axes = gradients.map(|[u, v, s, t]| {
                let x = self.select(block, cond, u, s);
                [x, self.select(block, cond, v, t), undef]
            });
            let Op::Call(_, args) = &self.insts[id as usize].op else { unreachable!("a site is a call") };
            // The same arguments, with the gradients before the level clamp.
            let mut args = args[1..].to_vec();
            args.splice(9..9, axes.into_iter().flatten());
            let ret = self.insts[id as usize].ty;
            let V::Inst(read) = self.road_dx_op(block, "sampleGrad.f32", Attr::ReadOnly, ret, SAMPLE_GRAD, &args) else {
                unreachable!("a call is an instruction")
            };
            // The read keeps its number: what extracts from it stands.
            self.blocks[block].body.pop();
            self.insts[id as usize].op = self.insts[read as usize].op.clone();
            self.blocks[block].body.extend(rest);
        }
        // (The validator refuses a declaration nothing calls, should these have been the program's only implicit reads.)
        self.drop_unused_functions();
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Bin, Term, pred};
    use super::*;
    use crate::emit::container::SigElement;
    use crate::emit::shader::Shader;

    const SAMPLE: &str = "dx.op.sample.f32";
    const GRAD: &str = "dx.op.sampleGrad.f32";

    /// How a program differs from the road material.
    #[derive(Clone, Copy, Debug, PartialEq)]
    enum Shape {
        Road,
        /// One layer reads three channels: no normal.
        ThreeChannels,
        /// One layer selects its two coordinates by different conditions.
        MixedSelect,
        /// One layer is read in the join itself.
        InJoin,
        Layers(usize),
    }

    fn element(name: &str, kind: u8, interp: u8) -> SigElement {
        SigElement { name: name.into(), index: 0, kind, comp: 9, interp, row: Some(0), col: 0, cols: 4, usage: 15, half: false }
    }

    /// Two coordinate pairs that join below a branch, then layers each read in a branch of their own, as the road material does: the
    /// program, the join, the pairs, and each read with its block and condition.
    fn road(shape: Shape) -> (Shader, usize, [V; 4], Vec<(usize, V, V)>) {
        let mut s = Shader::new(true);
        let f32t = s.t.f32;
        s.inputs.push(element("TEXCOORD", 0, 2));
        s.outputs.push(element("SV_Target", 16, 0));
        s.samplers = 1;
        let entry = s.entry;
        let (zero, undef_i, undef) = (s.m.i32(0), s.m.undef(s.t.i32), s.m.undef(f32t));
        let input = [0u8, 1, 2, 3].map(|c| {
            let (id, col) = (s.m.i32(0), s.m.i8(c));
            s.op(entry, "loadInput.f32", Attr::ReadNone, f32t, 4, &[id, zero, col, undef_i])
        });
        let image = s.root_srv_handle(0);
        let sampler = s.sampler_handle(entry, 0);
        let level = s.m.f32(0);
        let k = |s: &mut Shader, x: f32| s.m.f32(x.to_bits());
        // The parallax: a read in each arm keeps it a branch.
        let (left, right, join) = (s.m.new_block(), s.m.new_block(), s.m.new_block());
        let half = k(&mut s, 0.5);
        let steep = s.m.cmp(entry, pred::OGT, input[2], half);
        s.m.terminate(entry, Term::CondBr(steep, left, right));
        let arms = [left, right].map(|b| {
            let ret = s.t.res_ret;
            let r = s.op(b, "sampleLevel.f32", Attr::ReadOnly, ret, 62, &[image, sampler, input[0], input[1], undef, undef, zero, zero, undef_i, level]);
            let height = s.m.extract(b, r, u32::from(b == right));
            let uv = [0usize, 1, 2, 3].map(|n| {
                let by = k(&mut s, 0.25 * (n + 1) as f32);
                let by = s.m.bin(b, Bin::Mul, height, by);
                s.m.bin(b, Bin::Add, input[n % 2], by)
            });
            s.m.terminate(b, Term::Br(join));
            uv
        });
        let uv = [0usize, 1, 2, 3].map(|n| {
            let phi = s.m.phi(join, f32t);
            s.m.set_phi(phi, vec![(arms[0][n], left), (arms[1][n], right)]);
            phi
        });
        let mut sum = [s.m.bin(join, Bin::Mul, uv[0], uv[3]); 2];
        let layers = if let Shape::Layers(n) = shape { n } else { 4 };
        let (mut at, mut sites) = (join, Vec::new());
        for n in 0..layers {
            let last = n + 1 == layers;
            let in_join = n == 0 && shape == Shape::InJoin;
            let (layer, next) = if in_join { (at, at) } else { (s.m.new_block(), s.m.new_block()) };
            let edge = k(&mut s, 0.1 * (n + 1) as f32);
            if !in_join {
                let weight = s.m.cmp(at, pred::OGT, input[3], edge);
                s.m.terminate(at, Term::CondBr(weight, layer, next));
            }
            let cond = s.m.cmp(layer, pred::OLT, input[2], edge);
            let other = if last && shape == Shape::MixedSelect { s.m.cmp(layer, pred::OLT, input[3], edge) } else { cond };
            let [u, v, s1, t] = uv;
            let xy = [s.m.select(layer, cond, u, s1), s.m.select(layer, other, v, t)];
            let (clamp, shift, ret) = (k(&mut s, n as f32), s.m.i32(n as u32), s.t.res_ret);
            let read = s.op(layer, "sample.f32", Attr::ReadOnly, ret, 60, &[image, sampler, xy[0], xy[1], undef, undef, shift, zero, undef_i, clamp]);
            let mut xy = [0, 1].map(|c| s.m.extract(layer, read, c));
            if last && shape == Shape::ThreeChannels {
                let z = s.m.extract(layer, read, 2);
                xy[1] = s.m.bin(layer, Bin::Mul, xy[1], z);
            }
            sites.push((layer, read, cond));
            let added = [0, 1].map(|c| s.m.bin(layer, Bin::Add, sum[c], xy[c]));
            if in_join {
                sum = added;
                continue;
            }
            s.m.terminate(layer, Term::Br(next));
            sum = [0, 1].map(|c| {
                let phi = s.m.phi(next, f32t);
                s.m.set_phi(phi, vec![(sum[c], at), (added[c], layer)]);
                phi
            });
            at = next;
        }
        for c in 0..4u8 {
            let (id, col, void) = (s.m.i32(0), s.m.i8(c), s.t.void);
            let x = sum[usize::from(c % 2)];
            s.op(at, "storeOutput.f32", Attr::NoUnwind, void, 5, &[id, zero, col, x]);
        }
        s.m.terminate(at, Term::Ret);
        (s, join, uv, sites)
    }

    /// The calls of `name` in the blocks.
    fn count(m: &Module, name: &str) -> usize {
        let named = |i: u32| matches!(&m.insts[i as usize].op, Op::Call(f, _) if m.funcs[*f as usize].name == name);
        m.blocks.iter().map(|b| b.body.iter().filter(|&&i| named(i)).count()).sum()
    }

    fn args(m: &Module, v: V) -> Vec<V> {
        let V::Inst(i) = v else { panic!("not an instruction") };
        let Op::Call(_, a) = &m.insts[i as usize].op else { panic!("not a call") };
        a.clone()
    }

    #[test]
    fn road_reads_take_the_gradients_of_the_pair_they_select() {
        let (mut s, join, uv, sites) = road(Shape::Road);
        let before: Vec<Vec<V>> = sites.iter().map(|&(_, read, _)| args(&s.m, read)).collect();
        let (phis, body) = (s.m.blocks[join].phis.clone(), s.m.blocks[join].body.clone());
        assert!(s.m.road_normal_gradients());
        let m = &s.m;
        // Eight derivatives at the end of the join, and nothing else of it moved.
        assert_eq!((&m.blocks[join].phis, &m.blocks[join].body[..body.len()]), (&phis, &body[..]));
        assert_eq!(m.blocks[join].body.len(), body.len() + 8);
        assert!(matches!(m.term(join), Some(Term::CondBr(..))));
        assert_eq!((count(m, SAMPLE), count(m, GRAD), count(m, "dx.op.unary.f32")), (0, 4, 8));
        let derivative = |x: V, fine: u32| {
            let of_x = |i: u32| matches!(&m.insts[i as usize].op, Op::Call(_, a) if a.len() == 2 && m.int_value(a[0]) == Some(i64::from(fine)) && a[1] == x);
            let made: Vec<V> = m.blocks[join].body.iter().filter(|&&i| of_x(i)).map(|&i| V::Inst(i)).collect();
            assert_eq!(made.len(), 1, "{fine}");
            made[0]
        };
        let [du, dv, ds, dt] = uv.map(|x| [FINE_X, FINE_Y].map(|f| derivative(x, f)));
        for (&(block, read, cond), old) in sites.iter().zip(&before) {
            let V::Inst(id) = read else { unreachable!() };
            let at = m.blocks[block].body.iter().position(|&i| i == id).expect("the read in its branch");
            let new = args(m, read);
            assert_eq!((old.len(), new.len()), (11, 17));
            assert_eq!(m.int_value(new[0]), Some(i64::from(SAMPLE_GRAD)));
            // Views, coordinates, offsets and the level clamp as they were.
            assert_eq!((&new[1..10], new[16]), (&old[1..10], old[10]));
            for axis in 0..2 {
                let g = &new[10 + 3 * axis..13 + 3 * axis];
                for (x, yes, no) in [(g[0], du, ds), (g[1], dv, dt)] {
                    let V::Inst(i) = x else { panic!("a select") };
                    assert!(m.blocks[block].body[..at].contains(&i));
                    assert!(matches!(m.insts[i as usize].op, Op::Select(c, t, f) if (c, t, f) == (cond, yes[axis], no[axis])));
                }
                assert!(m.is_undef(g[2]));
            }
        }
        assert!(!m.func_ids.contains_key(SAMPLE), "nothing calls it, and the validator refuses that");
        assert!(!s.m.road_normal_gradients(), "a second look finds nothing to do");
    }

    #[test]
    fn other_shapes_keep_every_read_and_byte() {
        for shape in [Shape::ThreeChannels, Shape::MixedSelect, Shape::InJoin, Shape::Layers(3), Shape::Layers(5)] {
            let (mut s, _, _, sites) = road(shape);
            let before = s.m.write();
            assert!(!s.m.road_normal_gradients(), "{shape:?}");
            assert_eq!(s.m.write(), before, "{shape:?}");
            assert_eq!((count(&s.m, SAMPLE), count(&s.m, GRAD)), (sites.len(), 0), "{shape:?}");
        }
    }

    #[test]
    fn it_is_asked_for() {
        if std::env::var_os("LARP_ROAD_NORMAL_GRADIENTS").is_none() {
            assert!(!road_on());
        }
        assert_eq!(ROAD_MATERIAL, 0xd4f7cbbbf181e452);
    }
}
