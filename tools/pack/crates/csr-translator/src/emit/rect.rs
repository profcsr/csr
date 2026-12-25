//! The geometry shader that completes the console's rectangle lists (list
//! topology 17, pipeline topology type 19). A rectangle comes as three
//! vertices, three corners of a screen-aligned rectangle; the hardware
//! draws the whole rectangle and continues every vertex shader output
//! linearly into the fourth corner. The host has no such topology: the
//! draw goes out as a triangle list with this shader behind the translated
//! vertex shader, so vertex counts, vertex numbers, indices and indirect
//! arguments stay the title's, and each rectangle arrives here as one
//! triangle.
//!
//! Which vertex is the corner between the other two varies:
//! the title's full-screen rectangles come as top left, bottom left, bottom
//! right (the second), its tiled lighting as top left, bottom left, top
//! right (the first). The corner is the vertex that shares x with one of
//! the others and y with the other; the fourth vertex lies opposite it,
//! `a + b - corner` for the position and every float output. That holds
//! for three vertices with one positive w (then it is the same in clip
//! space and on the screen, whatever the interpolation mode); three that
//! differ in w, or are not such corners, stay the triangle they make.
//!
//! Flat values are the first vertex's: both triangles start with it (the
//! halves on either side of the diagonal through it, turning as the three
//! vertices do), which is the vertex the host takes a flat input from, and
//! the fourth vertex's integer outputs are the first vertex's.
//!
//! shortcut: that the console takes a rectangle's flat values from its
//! first vertex follows from the hardware's provoking-vertex setting for
//! triangles; it is not measured on a rectangle.

use super::bitcode::{Attr, Bin, Term, V, pred};
use super::container::SigElement;
use super::shader::{Geometry, Shader};
use crate::ShaderError;
use crate::dxbc::{Container, FourCC};

/// Vertices emitted per rectangle: two triangles.
const VERTICES: u32 = 6;

/// The scalars a geometry shader may emit per invocation (vertices times
/// output components).
const MAX_SCALARS: u32 = 1024;

/// The geometry shader (a DXIL container) for rectangle lists drawn with
/// the translated vertex shader `vs` and, if the pipeline has one, the
/// translated pixel shader `ps` (both as [`super::HostShader::dxil`]). Its
/// inputs and outputs are the vertex shader's outputs, register for
/// register, so it links with both. A pixel shader that declares a
/// primitive id gets the rectangle's number, which the host leaves to the
/// geometry stage when there is one.
pub fn rect_list_gs(vs: &[u8], ps: Option<&[u8]>) -> Result<Vec<u8>, ShaderError> {
    let sig = |dxil: &[u8], fourcc| -> Result<Vec<SigElement>, ShaderError> {
        let c = Container::parse(dxil)?;
        let Some(part) = c.part(fourcc) else {
            return Ok(Vec::new());
        };
        let mut elements = super::signature(part.data)?;
        // `OSG1` gives an output's register and type, not its interpolation: that is in
        // `PSV0`, as the vertex shader declares it ([`vs_modes`]).
        if fourcc == FourCC::OSG1
            && vs_modes()
            && let Some(modes) = c.part(FourCC::PSV0).and_then(|p| super::psv_interps(p.data, false))
        {
            for e in &mut elements {
                if let Some(row) = e.row {
                    e.interp = modes.get(&(true, row, e.col, 0)).copied().unwrap_or(0);
                }
            }
        }
        Ok(elements)
    };
    let outputs = sig(vs, FourCC::OSG1)?;
    let wanted = match ps {
        Some(ps) => sig(ps, FourCC::ISG1)?,
        None => Vec::new(),
    };
    build(outputs, &wanted)
}

/// [`rect_list_gs`] from the vertex shader's outputs and the pixel
/// shader's inputs.
fn build(mut outputs: Vec<SigElement>, ps_inputs: &[SigElement]) -> Result<Vec<u8>, ShaderError> {
    let unsupported = |what| ShaderError::Unsupported { offset: 0, what };
    if outputs.iter().any(|e| e.row.is_none()) {
        return Err(unsupported("a rectangle list output without a register"));
    }
    let Some(position) = outputs
        .iter()
        .position(|e| e.kind == 3 && e.comp == 9 && e.cols == 4)
    else {
        return Err(unsupported("a rectangle list without a four-component position"));
    };
    for e in &mut outputs {
        // The vertex shader's modes ([`vs_modes`]); where it has none, the
        // interpolation `emit_program` declares for a vertex shader's outputs
        // without one. A geometry shader's inputs carry the same modes.
        if e.interp == 0 {
            e.interp = match (e.kind, e.comp) {
                (3, _) => 4,
                (0 | 6 | 7, 9) => 2,
                (0, _) => 1,
                _ => 0,
            };
        }
        e.usage = (1 << e.cols) - 1;
    }
    let mut s = Shader::new(false);
    s.geometry = Some(Geometry {
        max_vertices: VERTICES,
    });
    s.inputs = outputs.clone();
    // The primitive id the pixel shader declares, as one more output.
    let wanted = ps_inputs
        .iter()
        .find(|e| e.kind == 10 && e.row.is_some())
        .filter(|_| !outputs.iter().any(|o| o.kind == 10));
    let primitive = match wanted {
        Some(e) => {
            // Alone in its columns, and in a row of constant elements.
            let clash = outputs.iter().any(|o| {
                let overlap = o.col < e.col + e.cols && e.col < o.col + o.cols;
                o.row == e.row && (o.interp != 1 || overlap)
            });
            if clash {
                return Err(unsupported(
                    "a rectangle list whose primitive id shares a register with a vertex output",
                ));
            }
            outputs.push(SigElement {
                interp: 1,
                usage: (1 << e.cols) - 1,
                ..e.clone()
            });
            Some(outputs.len() - 1)
        }
        None => None,
    };
    let scalars: u32 = outputs.iter().map(|e| u32::from(e.cols)).sum();
    if scalars * VERTICES > MAX_SCALARS {
        return Err(unsupported(
            "a rectangle list with more output components than a geometry shader emits",
        ));
    }
    s.outputs = outputs;
    let b = s.entry;

    // Every input of the three vertices: [element][column][vertex].
    let mut corners: Vec<Vec<[V; 3]>> = Vec::new();
    for id in 0..s.inputs.len() {
        let mut columns = Vec::new();
        for col in 0..s.inputs[id].cols {
            columns.push([0, 1, 2].map(|vertex| load(&mut s, id, col, vertex)));
        }
        corners.push(columns);
    }

    // One positive w, and no two vertices in one place.
    let (x, y, w) = (
        corners[position][0],
        corners[position][1],
        corners[position][3],
    );
    let zero = s.m.f32(0);
    let mut plain = s.m.cmp(b, pred::OGT, w[0], zero);
    for &other in &w[1..] {
        let one_w = same(&mut s, other, w[0]);
        plain = both(&mut s, plain, one_w);
    }
    for (i, j) in [(0, 1), (0, 2), (1, 2)] {
        let (same_x, same_y) = (same(&mut s, x[i], x[j]), same(&mut s, y[i], y[j]));
        let together = both(&mut s, same_x, same_y);
        let apart = not(&mut s, together);
        plain = both(&mut s, plain, apart);
    }
    // corner[i]: vertex i is the corner between the other two (the first
    // that shares x with one of them and y with the other).
    let mut corner: Vec<V> = Vec::new();
    for i in 0..3 {
        let (a, c) = ((i + 1) % 3, (i + 2) % 3);
        let (xa, yc) = (same(&mut s, x[i], x[a]), same(&mut s, y[i], y[c]));
        let (xc, ya) = (same(&mut s, x[i], x[c]), same(&mut s, y[i], y[a]));
        let (one, other) = (both(&mut s, xa, yc), both(&mut s, xc, ya));
        let shares = either(&mut s, one, other);
        let mut here = both(&mut s, shares, plain);
        for &found in &corner {
            let earlier = not(&mut s, found);
            here = both(&mut s, here, earlier);
        }
        corner.push(here);
    }

    // What the six emitted vertices carry: [element][column][vertex].
    let mut emitted: Vec<Vec<[V; 6]>> = Vec::new();
    for (id, columns) in corners.iter().enumerate() {
        let float = s.inputs[id].comp == 9;
        let mut out = Vec::new();
        for &[p0, p1, p2] in columns {
            // The fourth vertex: `a + b - corner`. Integers (flat), and
            // three vertices without a corner, keep the first vertex's
            // value; the second triangle of the latter is then empty.
            let mut fourth = p0;
            if float {
                for (k, (a, c, at)) in [(p1, p2, p0), (p2, p0, p1), (p0, p1, p2)]
                    .into_iter()
                    .enumerate()
                {
                    let sum = s.m.bin(b, Bin::Add, a, c);
                    let opposite = s.m.bin(b, Bin::Sub, sum, at);
                    fourth = s.m.select(b, corner[k], opposite, fourth);
                }
            }
            // Corner first: (v0, v1, v3), (v0, v3, v2). Second: (v0, v1,
            // v2), (v0, v2, v3). Third: (v0, v1, v2), (v0, v3, v1).
            let third = s.m.select(b, corner[0], fourth, p2);
            let fifth = s.m.select(b, corner[1], p2, fourth);
            let sixth = s.m.select(b, corner[0], p2, p1);
            let sixth = s.m.select(b, corner[1], fourth, sixth);
            out.push([p0, p1, third, p0, fifth, sixth]);
        }
        emitted.push(out);
    }

    // The rectangle's number: the triangle's, three vertices a rectangle.
    let mut number = None;
    if let Some(id) = primitive {
        let n = s.op(b, "primitiveID.i32", Attr::ReadNone, s.t.i32, 108, &[]);
        number = Some((id, n));
    }
    let stream = s.m.i8(0);
    for vertex in 0..VERTICES as usize {
        for (id, columns) in emitted.iter().enumerate() {
            let name = if s.outputs[id].comp == 9 {
                "storeOutput.f32"
            } else {
                "storeOutput.i32"
            };
            for (col, values) in columns.iter().enumerate() {
                let args = [
                    s.m.i32(id as u32),
                    s.m.i32(0),
                    s.m.i8(col as u8),
                    values[vertex],
                ];
                s.op(b, name, Attr::NoUnwind, s.t.void, 5, &args);
            }
        }
        if let Some((id, n)) = number {
            let args = [s.m.i32(id as u32), s.m.i32(0), s.m.i8(0), n];
            s.op(b, "storeOutput.i32", Attr::NoUnwind, s.t.void, 5, &args);
        }
        s.op(b, "emitStream", Attr::NoUnwind, s.t.void, 97, &[stream]);
        // The strip ends after the first triangle.
        if vertex == 2 {
            s.op(b, "cutStream", Attr::NoUnwind, s.t.void, 98, &[stream]);
        }
    }
    s.m.terminate(b, Term::Ret);
    Ok(s.finish())
}

/// `LARP_RECT_VS_MODES` (on unless `0`, `off` or `false`; build 123, vodka PR #3955,
/// 492da68599): the rectangle stage's inputs and outputs take the interpolation the vertex
/// shader declares for each output (its `PSV0`), not a mode by type alone (every float
/// linear). A flat float the console's vertex program declares in a row the pixel shader's
/// primitive id shares was taken as linear, the row then had two modes, the stage was refused
/// ("a rectangle list whose primitive id shares a register with a vertex output") and the
/// draws fell back to one triangle a rectangle. A rectangle pipeline whose vertex shader
/// declares a float output flat, centroid, without perspective or per sample now declares
/// that mode in its geometry stage too (as the pixel shader reads it), where it said linear
/// before. Not a shader translation (no [`crate::SWITCHES`] entry): the stage is made with
/// each pipeline, and the switch keys the pipeline blobs as every `LARP_` variable not
/// listed as runtime-only does. Read once.
fn vs_modes() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_VS_MODES.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !std::env::var("LARP_RECT_VS_MODES")
            .is_ok_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
    })
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`vs_modes`].
    static TEST_VS_MODES: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Column `col` of input `id` at vertex `vertex` of the triangle.
fn load(s: &mut Shader, id: usize, col: u8, vertex: u32) -> V {
    let (name, ty) = if s.inputs[id].comp == 9 {
        ("loadInput.f32", s.t.f32)
    } else {
        ("loadInput.i32", s.t.i32)
    };
    let args = [
        s.m.i32(id as u32),
        s.m.i32(0),
        s.m.i8(col),
        s.m.i32(vertex),
    ];
    let entry = s.entry;
    s.op(entry, name, Attr::ReadNone, ty, 4, &args)
}

/// Two floats are equal.
fn same(s: &mut Shader, a: V, b: V) -> V {
    let entry = s.entry;
    s.m.cmp(entry, pred::OEQ, a, b)
}

fn both(s: &mut Shader, a: V, b: V) -> V {
    let entry = s.entry;
    s.m.bin(entry, Bin::And, a, b)
}

fn either(s: &mut Shader, a: V, b: V) -> V {
    let entry = s.entry;
    s.m.bin(entry, Bin::Or, a, b)
}

fn not(s: &mut Shader, a: V) -> V {
    let (entry, on) = (s.entry, s.m.bool(true));
    s.m.bin(entry, Bin::Xor, a, on)
}

#[cfg(test)]
mod tests {
    use super::super::bitcode::Term;
    use super::super::container::SigElement;
    use super::super::shader::Shader;
    use super::{TEST_VS_MODES, rect_list_gs};
    use crate::dxbc::{Container, FourCC};

    /// vodka #3955's test: a vertex shader with a position and a two-column float in row 1 of
    /// interpolation `mode`; a pixel shader with a primitive id in column `col` of row 1.
    fn shaders(mode: u8, col: u8) -> (Vec<u8>, Vec<u8>) {
        let position = SigElement {
            name: "SV_Position".into(),
            index: 0,
            kind: 3,
            comp: 9,
            interp: 4,
            row: Some(0),
            col: 0,
            cols: 4,
            usage: 15,
            half: false,
        };
        let uv = SigElement { name: "TEXCOORD".into(), kind: 0, interp: 1, row: Some(1), cols: 2, usage: 3, ..position.clone() };
        let mut vs = Shader::new(false);
        vs.outputs = vec![position, SigElement { interp: mode, ..uv.clone() }];
        let e = vs.entry;
        vs.m.terminate(e, Term::Ret);
        let mut ps = Shader::new(true);
        ps.inputs = vec![SigElement {
            name: "SV_PrimitiveID".into(),
            kind: 10,
            comp: 5,
            col,
            cols: 1,
            usage: 1,
            ..uv
        }];
        let e = ps.entry;
        ps.m.terminate(e, Term::Ret);
        (vs.finish(), ps.finish())
    }

    fn with_modes<T>(on: bool, f: impl FnOnce() -> T) -> T {
        let was = TEST_VS_MODES.replace(Some(on));
        let r = f();
        TEST_VS_MODES.set(was);
        r
    }

    #[test]
    fn flat_float_can_share_a_rectangle_row_with_primitive_id() {
        // UV occupies xy. A flat integer may share z, but never y or a linear row.
        let (vs, ps) = shaders(1, 2);
        let gs = with_modes(true, || rect_list_gs(&vs, Some(&ps))).unwrap();
        let parsed = Container::parse(&gs).unwrap();
        let psv = parsed.part(FourCC::PSV0).unwrap().data;
        for input in [true, false] {
            let modes = super::super::psv_interps(psv, input).unwrap();
            assert_eq!(modes[&(true, 1, 0, 0)], 1);
        }
        let (vs, ps) = shaders(1, 1);
        assert!(with_modes(true, || rect_list_gs(&vs, Some(&ps))).is_err());
        let (vs, ps) = shaders(2, 2);
        assert!(with_modes(true, || rect_list_gs(&vs, Some(&ps))).is_err());
    }

    /// `LARP_RECT_VS_MODES=0`: the stage as before (the flat float taken as linear, the row
    /// refused); a stage that was made before is made the same either way where the vertex
    /// shader's modes are the defaults.
    #[test]
    fn off_takes_floats_as_linear_as_before() {
        let (vs, ps) = shaders(1, 2);
        assert!(with_modes(false, || rect_list_gs(&vs, Some(&ps))).is_err());
        let (vs, _) = shaders(2, 2);
        let off = with_modes(false, || rect_list_gs(&vs, None)).unwrap();
        let on = with_modes(true, || rect_list_gs(&vs, None)).unwrap();
        assert_eq!(off, on);
        // A flat float without a primitive id: made either way, its mode now the vertex
        // shader's.
        let (vs, _) = shaders(1, 2);
        let off = with_modes(false, || rect_list_gs(&vs, None)).unwrap();
        let on = with_modes(true, || rect_list_gs(&vs, None)).unwrap();
        assert_ne!(off, on);
    }
}
