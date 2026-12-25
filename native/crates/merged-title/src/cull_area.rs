//! The near-detail area's far corners worked out in `f64` (`LARP_CULL_AREA`, off by default; `1`, or F10 > Upscaling > Detail >
//! "Near detail precision", places it at the next start).
//!
//! Once a frame the title works out the area in which things near the player are drawn at full detail from the corners of its view: a
//! function (title+0x55CA220, eight calls from +0xA1C6C9 on) inverts the product of three `f32` matrices of the view (camera, projection,
//! placement, at +0x40, +0x80 and +0x200) and takes each corner through it at the near and the far plane. With a near plane of 0.05 and a
//! far one near 10,000 the `f32` inversion loses so much that even with the camera still each far corner moves by 200 to 850 units from
//! one frame to the next, and props and plants near the player drop out of full detail for single frames.
//!
//! With the switch on, each of the eight calls goes to [`corner`] instead: the title's own function runs as before, then the far corner
//! is worked out again in `f64` from the same three matrices and written over the title's. The near corner is the title's.
//!
//! Not console-exact: the console has the same `f32` arithmetic and the same flicker. It is a change of the title's behaviour, so it is an
//! option, off by default. All or none: the function's first 104 bytes and the eight calls are compared before anything is written.
//!
//! Lineage: PengVIn (`crates/pengvin-game/src/cull_area.rs`), as carried by Fidelity (`near_far.rs`) and SHADDER v12.0 (`apps/larp/src/
//! near_far.rs`, by shadder6; on by default there), all GPL-3.0-or-later; the arithmetic and its test are theirs.

use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed};

/// The supported build (BLAKE3 of its executable).
const BUILD: &str = crate::tables::BUILD;

type Corner = unsafe extern "system" fn(*const u8, f32, f32, *mut [f32; 4], *mut [f32; 4]);

/// The title's corner function.
const CORNER: usize = 0x55C_A220;
/// Its first 104 bytes: `sub rsp, 0x88`, the eight `xmm` saves, and the first loads of the view's matrices.
const CODE: [u8; 104] = [
    0x48, 0x81, 0xEC, 0x88, 0x00, 0x00, 0x00, 0xC5, 0x78, 0x29, 0x6C, 0x24, 0x70, 0xC5, 0x78, 0x29, 0x64, 0x24, 0x60, 0xC5, 0x78, 0x29,
    0x5C, 0x24, 0x50, 0xC5, 0x78, 0x29, 0x54, 0x24, 0x40, 0xC5, 0x78, 0x29, 0x4C, 0x24, 0x30, 0xC5, 0x78, 0x29, 0x44, 0x24, 0x20, 0xC5,
    0xF8, 0x29, 0x7C, 0x24, 0x10, 0xC5, 0xF8, 0x29, 0x34, 0x24, 0xC5, 0xF8, 0x28, 0xA9, 0x90, 0x00, 0x00, 0x00, 0xC4, 0xE2, 0x79, 0x18,
    0x41, 0x44, 0xC5, 0x78, 0x28, 0x81, 0xB0, 0x00, 0x00, 0x00, 0xC4, 0x62, 0x79, 0x18, 0x49, 0x4C, 0xC5, 0xF8, 0x28, 0xB1, 0x80, 0x00,
    0x00, 0x00, 0xC4, 0xE2, 0x79, 0x18, 0x59, 0x40, 0xC5, 0xF8, 0x28, 0xB9, 0xA0, 0x00, 0x00, 0x00,
];
/// The eight calls of it: four corners, twice.
const CALLS: [(usize, [u8; 5]); 8] = [
    (0xA1_C6C9, [0xE8, 0x52, 0xDB, 0xBA, 0x04]),
    (0xA1_C6E6, [0xE8, 0x35, 0xDB, 0xBA, 0x04]),
    (0xA1_C703, [0xE8, 0x18, 0xDB, 0xBA, 0x04]),
    (0xA1_C720, [0xE8, 0xFB, 0xDA, 0xBA, 0x04]),
    (0xA1_C8AB, [0xE8, 0x70, 0xD9, 0xBA, 0x04]),
    (0xA1_C8CD, [0xE8, 0x4E, 0xD9, 0xBA, 0x04]),
    (0xA1_C8EF, [0xE8, 0x2C, 0xD9, 0xBA, 0x04]),
    (0xA1_C914, [0xE8, 0x07, 0xD9, 0xBA, 0x04]),
];
/// The view's camera, projection and placement matrices.
const MATRICES: [usize; 3] = [0x40, 0x80, 0x200];

/// The title's function, where it is mapped.
static TITLES: AtomicUsize = AtomicUsize::new(0);
/// F10's row (`settings.ini` `cull_area`): 0 its default (off), 1 off, 2 on. `LARP_CULL_AREA` goes first.
static ROW: AtomicU8 = AtomicU8::new(0);

/// The `cull_area` row as the settings have it (`None`: its default, off). Read at [`install`], before the title runs.
pub fn set_row(on: Option<bool>) {
    ROW.store(on.map_or(0, |on| 1 + u8::from(on)), Relaxed);
}

/// Whether the patch is asked for: `LARP_CULL_AREA` if it says, else the row; off by default.
fn wanted() -> bool {
    crate::switch::asked("LARP_CULL_AREA").unwrap_or(ROW.load(Relaxed) == 2)
}

unsafe extern "system" fn corner(view: *const u8, x: f32, y: f32, near: *mut [f32; 4], far: *mut [f32; 4]) {
    // SAFETY: the title's own call, with its own arguments, to its own function; then the same view's matrices read as that function
    // reads them, and the far corner it wrote written again.
    unsafe {
        std::mem::transmute::<usize, Corner>(TITLES.load(Relaxed))(view, x, y, near, far);
        let [camera, projection, place] = MATRICES.map(|at| view.add(at).cast::<[f32; 16]>().read_unaligned());
        if let Some(point) = far_point(&camera, &projection, &place, x, y) {
            far.write_unaligned(point);
        }
    }
}

type Matrix = [[f64; 4]; 4];

fn wide(m: &[f32; 16]) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| f64::from(m[r * 4 + c])))
}

fn product(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|r| std::array::from_fn(|c| (0..4).map(|k| a[r][k] * b[k][c]).sum()))
}

/// The inverse, by Gauss-Jordan with the largest pivot; `None` for a matrix that has none.
fn undone(m: &Matrix) -> Option<Matrix> {
    let mut a = *m;
    let mut undo: Matrix = std::array::from_fn(|r| std::array::from_fn(|c| if r == c { 1.0 } else { 0.0 }));
    for col in 0..4 {
        let row = (col..4).max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))?;
        a.swap(row, col);
        undo.swap(row, col);
        let d = a[col][col];
        if d == 0.0 || !d.is_finite() {
            return None;
        }
        for c in 0..4 {
            a[col][c] /= d;
            undo[col][c] /= d;
        }
        for r in (0..4).filter(|&r| r != col) {
            let k = a[r][col];
            for c in 0..4 {
                a[r][c] -= k * a[col][c];
                undo[r][c] -= k * undo[col][c];
            }
        }
    }
    Some(undo)
}

/// The view's corner at screen place (`x`, `y`) on the far plane, in `f64`; `None` where the matrices give none.
fn far_point(camera: &[f32; 16], projection: &[f32; 16], place: &[f32; 16], x: f32, y: f32) -> Option<[f32; 4]> {
    let back = undone(&product(&product(&wide(camera), &wide(projection)), &wide(place)))?;
    let at = [f64::from(x), f64::from(y), 1.0, 1.0];
    let h: [f64; 4] = std::array::from_fn(|c| (0..4).map(|k| at[k] * back[k][c]).sum());
    if h[3] == 0.0 || !h.iter().all(|v| v.is_finite()) {
        return None;
    }
    Some([(h[0] / h[3]) as f32, (h[1] / h[3]) as f32, (h[2] / h[3]) as f32, 1.0])
}

/// Places the patch on the supported build when asked.
///
/// # Safety
/// The title of build `hash` is mapped at `base` and none of it runs yet.
pub unsafe fn install(hash: &str, base: usize) {
    if !wanted() {
        return;
    }
    if !hash.eq_ignore_ascii_case(BUILD) {
        tracing::warn!("cull area: none for this build (LARP_CULL_AREA): the near-detail area stays as the title works it out");
        return;
    }
    // SAFETY: mapped image code, by contract; read only.
    let at = |rva: usize, len: usize| unsafe { std::slice::from_raw_parts((base + rva) as *const u8, len) };
    if at(CORNER, CODE.len()) != CODE || CALLS.iter().any(|(rva, call)| at(*rva, call.len()) != call) {
        tracing::warn!("cull area: the title's code differs at title+{CORNER:#x} or its calls, not patched (LARP_CULL_AREA)");
        return;
    }
    TITLES.store(base + CORNER, Relaxed);
    let mut placed = 0;
    for (rva, call) in CALLS {
        // SAFETY: by contract; a direct call of the function `corner` stands in for, with its signature, compared above.
        match unsafe { crate::loader::call_site(base + rva, &call, corner as *const () as usize) } {
            Ok(()) => placed += 1,
            Err(e) => tracing::warn!("cull area: the call at title+{rva:#x} not placed: {e}"),
        }
    }
    tracing::info!("cull area: the near-detail area's far corners in f64 at {placed} of {} calls (LARP_CULL_AREA)", CALLS.len());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn like_the_titles(c: [f32; 3]) -> [[f32; 16]; 3] {
        let camera = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, c[1], -c[0], -c[2], 1.0];
        let projection = [1.218_750_1, 0.0, 0.0, 0.0, 0.0, 2.166_667, 0.0, 0.0, 0.0, 0.0, -1.000_005, -1.0, 0.0, 0.0, -0.050_000_25, 0.0];
        let place = [208.0, 0.0, 0.0, 0.0, 0.0, -120.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 208.0, 120.0, 0.0, 1.0];
        [camera, projection, place]
    }

    const CORNERS: [(f32, f32); 4] = [(0.0, 0.0), (416.0, 0.0), (416.0, 240.0), (0.0, 240.0)];

    #[test]
    fn far_corners_stay_still_under_subpixel_jitter() {
        let [camera, projection, place] = like_the_titles([-3805.496, -6096.4756, 2592.5566]);
        for (x, y) in CORNERS {
            let points = [(0.5, 0.5), (-0.5, 0.5), (0.5, -0.5), (-0.5, -0.5)].map(|(right, up)| {
                let mut p = projection;
                (p[8], p[9]) = (2.0 * right / 3440.0, 2.0 * up / 1440.0);
                far_point(&camera, &p, &place, x, y).unwrap()
            });
            for (a, b) in points.iter().flat_map(|a| points.iter().map(move |b| (a, b))) {
                let moved = (0..3).map(|k| (f64::from(a[k]) - f64::from(b[k])).powi(2)).sum::<f64>().sqrt();
                assert!(moved < 40.0, "({x}, {y}) moved by {moved}");
            }
        }
    }

    #[test]
    fn no_inverse_no_corner() {
        let zero = [0.0f32; 16];
        assert!(far_point(&zero, &zero, &zero, 0.0, 0.0).is_none());
    }

    #[test]
    fn every_call_is_of_the_corner_function() {
        for (at, call) in CALLS {
            let to = i32::from_le_bytes(call[1..].try_into().unwrap()) as i64;
            assert_eq!((call[0], at as i64 + 5 + to), (0xE8, CORNER as i64), "+{at:#x}");
        }
    }

    #[test]
    fn off_unless_asked() {
        set_row(None);
        assert_eq!(ROW.load(Relaxed), 0);
        set_row(Some(true));
        assert_eq!(ROW.load(Relaxed), 2);
        set_row(Some(false));
        assert_eq!(ROW.load(Relaxed), 1);
        set_row(None);
    }
}
