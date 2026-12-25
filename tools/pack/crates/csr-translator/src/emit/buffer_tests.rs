//! Typed buffer accesses as the console's buffer unit makes them, after
//! cool_fox 9a6c829d6 (whose `valu_tests` these follow):
//!
//! - Normalized buffer codes load as the float nearest their quotient
//!   (`lower.rs` `norm_quotient`, `exact_norm`; VIctory da82e444). The
//!   method itself is checked for every code of every width it takes, on
//!   the CPU, by a model of the emitted arithmetic (`u32` integers,
//!   conversions of integers below 2^24 to `f32`).
//! - d16 data through a typed view of an integer format the program picks
//!   from the view heap keeps its 16 bits (`lower.rs` `integer_view`,
//!   `shader.rs` `VIEW_INTEGER`; VIctory 4243a96a).
//!
//! On Windows, synthetic console programs are translated and run on the
//! host GPU and on WARP, their results compared bit for bit.

/// `(Q, r)`: `Q = floor(a * 2^32 / d)` as the translation computes it in
/// 32 bits, `d = 2^w - 1`, and the remainder of `a * (2^32 mod d)` by `d`.
fn quotient(a: u32, w: u32) -> (u32, u32) {
    let d = (1u64 << w) - 1;
    let (kk, r) = ((1u64 << 32) / d, (1u64 << 32) % d);
    let mut q = a.wrapping_mul(kk as u32);
    let mut rem = a;
    if r != 1 {
        let t = a.wrapping_mul(r as u32);
        q = q.wrapping_add(t / d as u32);
        rem = t % d as u32;
    }
    (q, rem)
}

/// A model of `Lower::norm_quotient` (widths but 11 and 12).
fn model_quotient(a: u32, w: u32) -> u32 {
    let (q, _) = quotient(a, w);
    let top = ((q >> 8) as f32).to_bits();
    let e = top >> 23;
    let shift = if q < 1 << 24 { 0 } else { e.wrapping_sub(127 + 15) };
    let up = (q << 1) >> shift & 1;
    let m = (q >> shift) + up;
    let scale = f32::from_bits((shift + 127 - 32) << 23);
    (m as f32 * scale).to_bits()
}

/// A model of `Lower::exact_norm`.
fn model_exact(a: u32, w: u32) -> u32 {
    let d = (1u64 << w) - 1;
    let kk = (1u64 << 32) / d;
    let (mut q, mut rem) = quotient(a, w);
    let mut bias = 127 + 23 - 32u32;
    if kk < 1 << 24 && q < 1 << 24 {
        let t = rem << 8;
        q = (q << 8) | (t / d as u32);
        rem = t % d as u32;
        bias = 127 + 23 - 40;
    }
    let shift = 1 + (25..32).filter(|&bit| q >= 1 << bit).count() as u32;
    let mant = q >> shift;
    let half = q >> (shift - 1) & 1;
    let rest = (q & ((1 << (shift - 1)) - 1)) | rem;
    let up = half & if rest != 0 { 1 } else { mant & 1 };
    let mant = mant + up;
    let carry = mant >> 24;
    let mant = mant >> carry;
    let bits = (bias + shift + carry) << 23 | (mant & 0x7F_FFFF);
    if a == 0 { 0 } else { bits }
}

/// The bits of the float nearest to `a / d`, ties to even, by exact
/// integer comparison of the candidates around the host's quotient.
fn nearest(a: u32, d: u32) -> u32 {
    if a == 0 {
        return 0;
    }
    let f = (f64::from(a) / f64::from(d)) as f32;
    // |m * 2^e * d - a| as an exact rational over 2^-e: compare
    // |m * d - a * 2^-e| at a common scale (the floats here lie in (0, 1)).
    let error = |bits: u32| -> u128 {
        let (exp, frac) = (bits >> 23 & 0xFF, bits & 0x7F_FFFF);
        let m = u128::from(frac | 0x80_0000);
        let k = 150 - exp; // value = m / 2^k
        let lhs = m * u128::from(d);
        let rhs = u128::from(a) << k;
        lhs.abs_diff(rhs)
    };
    let b = f.to_bits();
    let mut best = b;
    for c in [b - 1, b + 1] {
        let (ec, eb) = (error(c), error(best));
        if ec < eb || (ec == eb && c & 1 == 0) {
            best = c;
        }
    }
    best
}

/// Every code of every width from 2 to 16 gives the nearest float by the
/// method `norm_quotient` takes for its width, and by `exact_norm` for any.
#[test]
fn normalized_quotients_are_nearest_for_every_code() {
    for w in 2..=16u32 {
        let d = (1u32 << w) - 1;
        for a in 0..d {
            let want = nearest(a, d);
            let exact = model_exact(a, w);
            assert_eq!(exact, want, "exact_norm: {w}-bit code {a}: {exact:#010x}, want {want:#010x}");
            if !matches!(w, 11 | 12) {
                let got = model_quotient(a, w);
                assert_eq!(got, want, "norm_quotient: {w}-bit code {a}: {got:#010x}, want {want:#010x}");
            }
        }
    }
}

#[cfg(windows)]
mod gpu {
    use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
    use windows::Win32::Graphics::Direct3D12::*;
    use windows::Win32::Graphics::Dxgi::Common::*;
    use windows::Win32::Graphics::Dxgi::*;
    use windows::core::Interface;

    use super::super::host::Host;
    use super::super::{HostShader, lower, validator};
    use crate::native::{ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
    use crate::{io, ir, resource, structure};

    const S_ENDPGM: u32 = 0xBF81_0000;

    /// SOP1 `s_mov_b32 sdst, src0`.
    const fn s_mov_b32(sdst: u8, src0: u8) -> u32 {
        0xBE80_0000 | (sdst as u32) << 16 | 0x03 << 8 | src0 as u32
    }

    /// SMEM `s_load_dwordx4 s[dst:dst+3], s[base:base+1], 0` (soffset = null).
    const fn s_load_dwordx4(dst: u8, base: u8) -> [u32; 2] {
        [0x3D << 26 | 0x02 << 18 | (dst as u32) << 6 | (base as u32 >> 1), 125 << 25]
    }

    /// VOP1 `op vdst, src0` (`src0`: 0..105 = SGPR, 256..511 = VGPR).
    const fn vop1(op: u16, vdst: u8, src0: u16) -> u32 {
        0x7E00_0000 | (vdst as u32) << 17 | (op as u32) << 9 | (src0 as u32 & 0x1FF)
    }

    /// MUBUF `buffer_store_dword vdata, off, s[srsrc:srsrc+3], 0 offset:byte_off`.
    const fn buffer_store_dword(vdata: u8, srsrc: u8, byte_off: u16) -> [u32; 2] {
        [
            0x38 << 26 | 0x1C << 18 | (byte_off as u32 & 0xFFF),
            0x80 << 24 | ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8,
        ]
    }

    /// MTBUF `op vdata, off, s[srsrc:srsrc+3], 0 format:format` (at byte 0).
    const fn mtbuf(op: u8, vdata: u8, srsrc: u8, format: u8) -> [u32; 2] {
        [
            0x3A << 26 | (format as u32 & 0x7F) << 19 | (op as u32 & 7) << 16,
            0x80 << 24 | (op as u32 >> 3 & 1) << 21 | (srsrc as u32 >> 2 & 0x1F) << 16 | (vdata as u32) << 8,
        ]
    }

    const fn sgpr(n: u8) -> u16 {
        n as u16
    }

    const fn vgpr(n: u8) -> u16 {
        256 + n as u16
    }

    /// MUBUF `op vdata, vaddr, s[srsrc:srsrc+3], 0 [idxen] offset:byte_off`
    /// (soffset the inline constant 0).
    const fn mubuf(op: u8, vdata: u8, vaddr: u8, srsrc: u8, idxen: bool, byte_off: u16) -> [u32; 2] {
        [
            0x38 << 26 | (op as u32 >> 7 & 1) << 25 | (op as u32 & 0x7F) << 18 | (idxen as u32) << 13 | (byte_off as u32 & 0xFFF),
            0x80 << 24 | ((srsrc as u32 >> 2) & 0x1F) << 16 | (vdata as u32) << 8 | vaddr as u32,
        ]
    }

    /// SMEM `s_load_dwordx4 s[dst:dst+3], s[base:base+1], s<soffset>`.
    const fn s_load_dwordx4_at(dst: u8, base: u8, soffset: u8) -> [u32; 2] {
        [0x3D << 26 | 0x02 << 18 | (dst as u32) << 6 | (base as u32 >> 1), (soffset as u32) << 25]
    }

    /// VOP2 `op vdst, src0, vsrc1` (`src0`: 0..105 = SGPR, 256..511 = VGPR).
    const fn vop2(op: u8, vdst: u8, src0: u16, vsrc1: u8) -> u32 {
        (op as u32) << 25 | (vdst as u32) << 17 | (vsrc1 as u32) << 9 | (src0 as u32 & 0x1FF)
    }

    /// A one-thread console compute program: 4 dwords of root constants in
    /// `s0..s3` (copied to `v1..v4`), the descriptor of a raw buffer from a
    /// table (user data `s4`) in `s[8:11]`; runs `body`, then stores `v0` to
    /// byte 0 of the buffer. Translated, and validated where `dxil.dll` is.
    fn build_valu_cs(body: &[u32]) -> HostShader {
        build_cs(body, false)
    }

    /// [`build_valu_cs`], with `heap` the view heap's address in `s6` (a
    /// `ResourceHeap` parameter; the body sets `s7`), for descriptors the
    /// body picks from it.
    fn build_cs(body: &[u32], heap: bool) -> HostShader {
        build_cs_full(body, heap, [1, 1, 1], false, false, None, |_| {})
    }

    /// [`build_cs`] for `threads`, a wave64 program with `wave64`; `emitted`: through
    /// [`super::super::emit`] (its retries included, such as taking per-lane branches
    /// wave-wide), else lowered once.
    fn build_cs_with(body: &[u32], heap: bool, threads: [u32; 3], wave64: bool, emitted: bool) -> HostShader {
        build_cs_full(body, heap, threads, wave64, emitted, None, |_| {})
    }

    fn build_cs_with_table_entry(
        body: &[u32],
        heap: bool,
        extra_view: Option<(u32, ResourceType)>,
        check: impl FnOnce(&lower::Lowered),
    ) -> HostShader {
        build_cs_full(body, heap, [1, 1, 1], false, false, extra_view, check)
    }

    fn build_cs_full(
        body: &[u32],
        heap: bool,
        threads: [u32; 3],
        wave64: bool,
        emitted: bool,
        extra_view: Option<(u32, ResourceType)>,
        check: impl FnOnce(&lower::Lowered),
    ) -> HostShader {
        let mut words = vec![s_mov_b32(5, 0x80)];
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        for i in 0..4u8 {
            words.push(vop1(0x001, i + 1, sgpr(i)));
        }
        words.extend_from_slice(body);
        words.extend_from_slice(&buffer_store_dword(0, 8, 0));
        words.push(S_ENDPGM);
        let mut native = NativeProgram {
            stage: HwStage::Cs,
            wave64,
            vgprs: 8,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
            ],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 4,
                slot: 1,
            }],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 5 << 1, // 5 user SGPRs: s0..s4
                threads,
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        if let Some((table_offset_dwords, kind)) = extra_view {
            native.used.push(UsedResource { table_offset_dwords, kind, ..native.used[0] });
        }
        if heap {
            native.layout.push(RootParam {
                root: RootType::ResourceHeap,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 6,
                slot: 2,
            });
            native.io = StageIo::Cs(ComputeIo {
                rsrc2: 8 << 1, // 8 user SGPRs: s0..s7
                threads,
            });
        }
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        if emitted {
            let c = crate::dxbc::Container { digest: [0; 16], version: (0, 0), size: 0, parts: Vec::new(), raw: &[] };
            let shader = super::super::emit(&c, &native, &p, &st, &io, &res).expect("emit");
            if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
                let mut copy = shader.dxil.clone();
                v.validate(&mut copy).expect("DXIL validation failed");
            }
            return shader;
        }
        let l = lower::lower(&lower::Parts {
            native: &native,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
        })
        .expect("lower");
        check(&l);
        let shader = HostShader {
            stage: HwStage::Cs,
            dxil: l.dxil,
            user_data: l.user_data,
            static_samplers: Vec::new(),
            samplers: l.samplers,
            root_cbvs: l.root_cbvs,
            root_srvs: l.root_srvs,
            root_uavs: l.root_uavs,
            root_indexed_views: res.root_indexed_views.clone(),
            half_views: l.half_views,
            half_accesses: l.half_accesses,
            lds_meetings: l.lds_meetings,
            constant_reads: l.constant_reads,
            slot_views: l.slot_views,
        };
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        shader
    }

    /// Stores `v1` to the buffer, then reads it back into `v0` with the
    /// tbuffer load `op` in buffer format `format`.
    fn tbuffer_load_of_v1(op: u8, format: u8) -> HostShader {
        let mut body = buffer_store_dword(1, 8, 0).to_vec();
        body.extend(mtbuf(op, 0, 8, format));
        build_valu_cs(&body)
    }

    #[test]
    fn scalar_table_srv_reads_at_computed_offsets_take_a_bounded_view_by_hash() {
        use super::super::by_hash::{Lowering, enter_lowering};

        let mut descriptor = s_load_dwordx4(12, 4);
        descriptor[1] |= 32; // table slot 1, entry 1
        // s_buffer_load_dwordx2 s[16:17], s[12:15], immediate 8 or register s0.
        for listed in [false, true] {
            let _lowering = enter_lowering(Lowering {
                bounded_scalar_reads: listed,
                ..Lowering::default()
            });
            for (offset, computed) in [((125 << 25) | 8, false), (0, true)] {
                let mut body = descriptor.to_vec();
                body.extend([0xf424_0406, offset]);
                body.push(vop1(0x001, 0, sgpr(17)));
                build_cs_with_table_entry(&body, false, Some((8, ResourceType::Srv)), |lowered| {
                    // Only a read the code places may pass the view's end, and only a
                    // program `by_hash` names is bound by it: every other keeps the heap form.
                    assert_eq!(
                        lowered.slot_views.contains(&(1, 1)),
                        listed && computed,
                        "listed {listed}, computed {computed}"
                    );
                });
                build_cs_with_table_entry(&body, false, Some((8, ResourceType::Cbv)), |lowered| {
                    assert!(!lowered.slot_views.contains(&(1, 1)));
                });
            }
        }
    }

    /// clancy 8fa21c22f4: an `R32_UINT` SRV of a table place ([`Lowering::uint_srv`], the tiled
    /// cascades' view at table dword 40) is loaded as unsigned integers; the next place stays
    /// a float view.
    #[test]
    fn scalar_uint_table_srv_emits_integer_load() {
        use super::super::by_hash::{Lowering, enter_lowering};

        let _lowering = enter_lowering(Lowering {
            uint_srv: Some((4, 40)),
            ..Lowering::default()
        });
        for (dword, format, ty) in [(40, 0x105, "i32"), (44, 0x409, "f32")] {
            let mut body = vec![vop1(0x001, 5, 128)]; // element 0
            let mut descriptor = s_load_dwordx4(12, 4);
            descriptor[1] |= dword * 4;
            body.extend(descriptor);
            body.extend(mubuf(0x00, 0, 5, 12, true, 0));
            build_cs_with_table_entry(&body, false, Some((40, ResourceType::Srv)), |lowered| {
                assert_eq!(
                    lowered.typed_buffer_accesses,
                    [(format!("dx.op.bufferLoad.{ty}"), [0x000a, format], None)],
                    "table dword {dword}"
                );
            });
        }
    }

    #[test]
    fn scalar_uint_table_uav_emits_integer_load_and_full_mask_store() {
        use super::super::by_hash::{Lowering, enter_lowering};

        let _lowering = enter_lowering(Lowering {
            uint_buffer: Some((4, 480)),
            ..Lowering::default()
        });
        for (dword, format, ty) in [(480, 0x105, "i32"), (484, 0x409, "f32")] {
            let mut body = vec![vop1(0x001, 5, 128)]; // element 0
            let mut descriptor = s_load_dwordx4(12, 4);
            descriptor[1] |= dword * 4;
            body.extend(descriptor);
            body.extend(mubuf(0x07, 1, 5, 12, true, 0));
            body.extend(mubuf(0x00, 0, 5, 12, true, 0));
            // Put the next descriptor inside the same declared UAV range; it is not the UINT view.
            build_cs_with_table_entry(&body, false, Some((480, ResourceType::Uav)), |lowered| {
                assert_eq!(
                    lowered.typed_buffer_accesses,
                    [
                        (format!("dx.op.bufferStore.{ty}"), [0x100a, format], Some(15)),
                        (format!("dx.op.bufferLoad.{ty}"), [0x100a, format], None),
                    ],
                    "table dword {dword}"
                );
            });
        }
    }

    /// One GPU test at a time (several at once on WARP have hung or
    /// crashed the test process in cool_fox's runs).
    static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn device(warp: bool) -> Result<Host, String> {
        let err = |e: windows::core::Error| e.message().to_string();
        // SAFETY: plain D3D12/DXGI calls with valid out pointers.
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).map_err(err)?;
            let mut device: Option<ID3D12Device> = None;
            if warp {
                let adapter: IDXGIAdapter = factory.EnumWarpAdapter().map_err(err)?;
                D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_0, &mut device).map_err(err)?;
            } else {
                D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device).map_err(err)?;
                if let Some(made) = &device
                    && let Ok(adapter) = factory.EnumAdapterByLuid::<IDXGIAdapter1>(made.GetAdapterLuid())
                    && let Ok(desc) = adapter.GetDesc1()
                    && (desc.Flags & 2 != 0 || (desc.VendorId == 0x1414 && desc.DeviceId == 0x8c))
                {
                    return Err("the default device is the software adapter".to_owned());
                }
            }
            let device = device.ok_or("no device")?;
            let mut sm = D3D12_FEATURE_DATA_SHADER_MODEL { HighestShaderModel: D3D_SHADER_MODEL_6_6 };
            device
                .CheckFeatureSupport(D3D12_FEATURE_SHADER_MODEL, (&raw mut sm).cast(), size_of_val(&sm) as u32)
                .map_err(err)?;
            if sm.HighestShaderModel.0 < D3D_SHADER_MODEL_6_6.0 {
                return Err(format!("SM {:#x} only", sm.HighestShaderModel.0));
            }
            Ok(Host { device })
        }
    }

    fn buffer(device: &ID3D12Device, bytes: u64, heap: D3D12_HEAP_TYPE, state: D3D12_RESOURCE_STATES) -> ID3D12Resource {
        let props = D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: if heap == D3D12_HEAP_TYPE_DEFAULT {
                D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS
            } else {
                D3D12_RESOURCE_FLAG_NONE
            },
            ..Default::default()
        };
        let mut r: Option<ID3D12Resource> = None;
        // SAFETY: valid descriptions and out pointer.
        unsafe { device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r) }
            .expect("CreateCommittedResource");
        r.expect("a buffer")
    }

    fn transition(r: &ID3D12Resource, from: D3D12_RESOURCE_STATES, to: D3D12_RESOURCE_STATES) -> D3D12_RESOURCE_BARRIER {
        D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER {
                    // SAFETY: a borrowed pointer the barrier never releases.
                    pResource: unsafe { std::mem::transmute_copy(r) },
                    Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,
                    StateBefore: from,
                    StateAfter: to,
                }),
            },
        }
    }

    /// What the view heap holds besides the raw view of the buffer at slot
    /// 0: at `slot`, a view of `format` (`view` says which), and the host's
    /// table of strides by slot ([`super::super::SLOT_STRIDES`]) its
    /// `stride` there.
    #[derive(Clone, Copy)]
    struct Typed {
        slot: u32,
        format: DXGI_FORMAT,
        stride: u32,
        view: TestView,
    }

    /// The view at [`Typed::slot`].
    #[derive(Clone, Copy)]
    enum TestView {
        /// An unordered view of 4 elements of the buffer from byte 64 (for
        /// stores; the translation reads a view the program picks from the
        /// heap and does not write as a shader resource).
        Store,
        /// A shader resource view of 4 elements of other memory whose first
        /// two dwords are these.
        Read([u32; 2]),
        /// A shader resource view of a one-row texture `width` wide at level
        /// 0, with `levels` levels, whose texel x holds x at every level (so a
        /// sample tells which texel it read).
        Texture { width: u32, levels: u16 },
    }

    /// Runs `shader` once per case (the case in its root constants) on
    /// `host`; the dword it stores, per case. The table's list (t252), the
    /// shifts (t253) and every other root view the translation declares
    /// read zeros (the table's descriptor is the raw view at heap slot 0),
    /// but the table of strides, which holds `typed`'s.
    fn run(host: &Host, shader: &HostShader, cases: &[[u32; 4]], typed: Option<Typed>) -> Result<Vec<u32>, String> {
        let (root, pso) = host.compute_pipeline(shader)?;
        let device = &host.device;
        let n = cases.len() as u64;
        // SAFETY: D3D12 calls on live objects with valid descriptions; the
        // list's resources outlive its execution (waited for below).
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let alloc: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(|e| e.to_string())?;
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
                .map_err(|e| e.to_string())?;
            let target = buffer(device, 256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
            let zeros = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let back = buffer(device, 4 * n.max(1), D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 16,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: 64,
                        Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                        ..Default::default()
                    },
                },
            };
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();
            device.CreateUnorderedAccessView(&target, None, Some(&uav), cpu);
            for k in 1..16 {
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + k * step };
                device.CreateUnorderedAccessView(&target, None, Some(&uav), at);
            }
            let strides = buffer(device, 1 << 16, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let mut p = std::ptr::null_mut();
            strides.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, 1 << 16);
            let mut _source = Vec::new();
            if let Some(t) = typed {
                p.cast::<u32>().add(t.slot as usize).write(t.stride);
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + t.slot as usize * step };
                match t.view {
                    TestView::Texture { width, levels } => {
                        let desc = D3D12_RESOURCE_DESC {
                            Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                            Width: u64::from(width),
                            Height: 1,
                            DepthOrArraySize: 1,
                            MipLevels: levels,
                            Format: t.format,
                            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                            ..Default::default()
                        };
                        let props = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
                        let mut tex: Option<ID3D12Resource> = None;
                        device
                            .CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COPY_DEST, None, &mut tex)
                            .map_err(|e| e.to_string())?;
                        let tex = tex.ok_or("a texture")?;
                        for mip in 0..levels {
                            let width = (width >> mip).max(1);
                            let pitch = (4 * width).next_multiple_of(256);
                            let up = buffer(device, u64::from(pitch), D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                            let mut q = std::ptr::null_mut();
                            up.Map(0, None, Some(&mut q)).map_err(|e| e.to_string())?;
                            for x in 0..width {
                                q.cast::<f32>().add(x as usize).write(x as f32);
                            }
                            up.Unmap(0, None);
                            let footprint = D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                                Offset: 0,
                                Footprint: D3D12_SUBRESOURCE_FOOTPRINT {
                                    Format: t.format,
                                    Width: width,
                                    Height: 1,
                                    Depth: 1,
                                    RowPitch: pitch,
                                },
                            };
                            let src = D3D12_TEXTURE_COPY_LOCATION {
                                // SAFETY: borrowed pointers the copy never releases.
                                pResource: std::mem::transmute_copy(&up),
                                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { PlacedFootprint: footprint },
                            };
                            let dst = D3D12_TEXTURE_COPY_LOCATION {
                                // SAFETY: as above.
                                pResource: std::mem::transmute_copy(&tex),
                                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: mip.into() },
                            };
                            list.CopyTextureRegion(&dst, 0, 0, 0, &src, None);
                            _source.push(up);
                        }
                        list.ResourceBarrier(&[transition(
                            &tex,
                            D3D12_RESOURCE_STATE_COPY_DEST,
                            D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                        )]);
                        device.CreateShaderResourceView(&tex, None, at);
                        _source.push(tex);
                    }
                    TestView::Store => {
                        let view = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                            Format: t.format,
                            ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                            Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                                Buffer: D3D12_BUFFER_UAV { FirstElement: 8, NumElements: 4, ..Default::default() },
                            },
                        };
                        device.CreateUnorderedAccessView(&target, None, Some(&view), at);
                    }
                    TestView::Read(words) => {
                        let b = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                        let mut q = std::ptr::null_mut();
                        b.Map(0, None, Some(&mut q)).map_err(|e| e.to_string())?;
                        std::ptr::write_bytes(q.cast::<u8>(), 0, 256);
                        std::ptr::copy_nonoverlapping(words.as_ptr(), q.cast::<u32>(), 2);
                        b.Unmap(0, None);
                        let view = D3D12_SHADER_RESOURCE_VIEW_DESC {
                            Format: t.format,
                            ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                            Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                            Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                                Buffer: D3D12_BUFFER_SRV { FirstElement: 0, NumElements: 4, ..Default::default() },
                            },
                        };
                        device.CreateShaderResourceView(&b, Some(&view), at);
                        _source.push(b);
                    }
                }
            }
            strides.Unmap(0, None);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pso);
            // Root views after the user data, by slot then kind, as
            // `Host::root_signature_for` declares them.
            let mut views: Vec<(u8, u8)> = shader
                .root_cbvs
                .iter()
                .map(|&r| (r, 0))
                .chain(shader.root_srvs.iter().map(|&r| (r, 1)))
                .chain(shader.root_uavs.iter().map(|&r| (r, 2)))
                .collect();
            views.sort_unstable();
            views.dedup();
            let zero_va = zeros.GetGPUVirtualAddress();
            let mut scratch = Vec::new();
            for (k, &(slot, kind)) in views.iter().enumerate() {
                let param = 1 + k as u32;
                match kind {
                    0 => list.SetComputeRootConstantBufferView(param, zero_va),
                    1 if slot == super::super::SLOT_STRIDES => {
                        list.SetComputeRootShaderResourceView(param, strides.GetGPUVirtualAddress())
                    }
                    1 => list.SetComputeRootShaderResourceView(param, zero_va),
                    _ => {
                        let b = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
                        list.SetComputeRootUnorderedAccessView(param, b.GetGPUVirtualAddress());
                        scratch.push(b);
                    }
                }
            }
            let dwords = shader.user_data_dwords().max(1) as usize;
            for (i, case) in cases.iter().enumerate() {
                let mut ud = vec![0u32; dwords];
                for u in &shader.user_data {
                    ud[u.index as usize] = match (u.root, u.slot) {
                        (RootType::Constants, 0) => case[u.dword as usize],
                        (RootType::Table, 1) | (RootType::ResourceHeap, 2) => 0,
                        (RootType::Other(crate::emit::USER_ZERO), 0) => 0,
                        other => return Err(format!("unexpected user data {other:?}")),
                    };
                }
                list.SetComputeRoot32BitConstants(0, ud.len() as u32, ud.as_ptr().cast(), 0);
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[transition(
                    &target,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                list.CopyBufferRegion(&back, 4 * i as u64, &target, 0, 4);
                list.ResourceBarrier(&[transition(
                    &target,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                )]);
            }
            list.Close().map_err(|e| e.to_string())?;
            queue.ExecuteCommandLists(&[Some(list.cast().map_err(|e| e.to_string())?)]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| e.to_string())?;
            queue.Signal(&fence, 1).map_err(|e| e.to_string())?;
            let start = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 {
                if let Err(e) = device.GetDeviceRemovedReason() {
                    return Err(format!("device removed: {e}"));
                }
                if start.elapsed().as_secs() > 60 {
                    return Err("the dispatches did not complete".to_owned());
                }
                std::thread::yield_now();
            }
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            let out = std::slice::from_raw_parts(p.cast::<u32>(), cases.len()).to_vec();
            back.Unmap(0, None);
            Ok(out)
        }
    }

    /// [`run`] on the hardware adapter and WARP (those there are), checking
    /// each result with `check(backend, case, result)`.
    fn run_cases(shader: &HostShader, cases: &[[u32; 4]], check: impl FnMut(&str, [u32; 4], u32)) {
        run_cases_with(shader, cases, None, check);
    }

    /// [`run_cases`] with a typed view in the heap ([`Typed`]).
    fn run_cases_with(
        shader: &HostShader,
        cases: &[[u32; 4]],
        typed: Option<Typed>,
        mut check: impl FnMut(&str, [u32; 4], u32),
    ) {
        let _one = super::super::host::GPU_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let mut ran = 0;
        for (label, warp) in [("hardware", false), ("warp", true)] {
            let host = match device(warp) {
                Ok(host) => host,
                Err(e) => {
                    eprintln!("no SM 6.6 {label} device ({e}); skipped");
                    continue;
                }
            };
            let got = run(&host, shader, cases, typed).unwrap_or_else(|e| panic!("{label}: {e}"));
            for (case, got) in cases.iter().zip(got) {
                check(label, *case, got);
            }
            ran += 1;
        }
        assert!(ran > 0, "no SM 6.6 device");
    }

    /// Codes of the normalized formats sampled below: every code of up to
    /// 10 bits; for 16 bits a stride, the RX 6700 XT's division misses
    /// (257, 261, ...) and the ends.
    fn normalized_codes(bits: u32) -> Vec<u32> {
        if bits <= 10 {
            return (0..1 << bits).collect();
        }
        let edges = [1, 2, 3, 255, 256, 257, 261, 265, 269, 511, 512, 1000, 0x7FFF, 0x8000, 0x8001, 0xFFFE, 0xFFFF];
        (0..=0xFFFF).step_by(257).chain(edges).collect()
    }

    /// f32 -> f16 rounding cases where rounding toward zero and to nearest even
    /// differ: (input f32 bits, the half to nearest even).
    const F16_RNE_CASES: [(u32, u32); 12] = [
        (0x3F80_1800, 0x3C01), // 1 + 0.75 step: up
        (0x3F80_1000, 0x3C00), // 1 + 0.5 step, even: stays
        (0x3F80_3000, 0x3C02), // 1 + 1.5 steps, odd: up to even
        (0x3F80_0FFF, 0x3C00), // just under half a step: stays
        (0xBF80_1800, 0xBC01), // negative: up in magnitude
        (0x477F_F000, 0x7C00), // 65520: overflows to infinity
        (0x477F_EFFF, 0x7BFF), // just under: the largest half
        (0x3340_0000, 0x0001), // 0.75 of the smallest denormal half: up
        (0x33C0_0000, 0x0002), // 1.5 of it, odd: up to even
        (0x3F80_0000, 0x3C00), // exact
        (0x7F80_0000, 0x7C00), // infinity
        (0x0000_0000, 0x0000), // zero
    ];

    /// `v_cvt_f16_f32 v0, v1` with native 16-bit operations: what the host's own
    /// conversion gives, case by case (`None` where it rounds to nearest even).
    fn f16_cvt_mismatches() -> Vec<String> {
        let prev = super::super::lower::TEST_HOST_NATIVE_F16.replace(Some(true));
        let shader = build_valu_cs(&[vop1(0x0A, 0, vgpr(1))]);
        super::super::lower::TEST_HOST_NATIVE_F16.set(prev);
        let cases: Vec<[u32; 4]> = F16_RNE_CASES.iter().map(|&(a, _)| [a, 0, 0, 0]).collect();
        let mut bad = Vec::new();
        run_cases(&shader, &cases, |backend, [a, ..], got| {
            let want = F16_RNE_CASES.iter().find(|c| c.0 == a).expect("case").1;
            let got = got & 0xFFFF;
            eprintln!("{backend}: f16({a:#010x}) = {got:#06x} (nearest even {want:#06x})");
            if got != want {
                bad.push(format!("{backend}: f16({a:#010x}) = {got:#06x}, nearest even {want:#06x}"));
            }
        });
        bad
    }

    /// `LARP_EXACT_TRIG`: `v_sin_f32` / `v_cos_f32` give on the hardware and WARP the bits
    /// `exact_trig::model` gives (the nearest f32 to the sine and cosine in turns; its own
    /// tests check it against PengVIn's fixed-point reference). Normal and zero angles: a host
    /// may flush a denormal one before the form sees it.
    #[test]
    fn exact_trig_runs_as_its_model() {
        use super::super::exact_trig::{TEST_EXACT_TRIG, model};
        let mut angles: Vec<f32> = (0..300u32).map(|i| f32::from_bits(0x3400_0000 + i * 0x2d_8327)).collect();
        for edge in [0.125f32, 0.25, 0.375, 0.5, 1.0] {
            let b = edge.to_bits();
            angles.extend((b - 10..=b + 10).map(f32::from_bits));
        }
        angles.extend([0.0, -0.0, 3.0, 1.0e7, 8_388_607.5, f32::MAX, f32::MIN_POSITIVE, f32::INFINITY, f32::NAN]);
        let negative: Vec<f32> = angles.iter().map(|&a| -a).collect();
        angles.extend(negative);
        let cases: Vec<[u32; 4]> = angles.iter().map(|a| [a.to_bits(), 0, 0, 0]).collect();
        for (op, cosine) in [(0x035, false), (0x036, true)] {
            let prev = TEST_EXACT_TRIG.replace(Some(true));
            let shader = build_valu_cs(&[vop1(op, 0, vgpr(1))]);
            TEST_EXACT_TRIG.set(prev);
            let mut bad = Vec::new();
            run_cases(&shader, &cases, |backend, [a, ..], got| {
                let want = model(f32::from_bits(a), cosine);
                let ok = if want.is_nan() { f32::from_bits(got).is_nan() } else { got == want.to_bits() };
                if !ok {
                    bad.push(format!("{backend}: {}({a:#010x}) = {got:#010x}, model {:#010x}", if cosine { "cos" } else { "sin" }, want.to_bits()));
                }
            });
            assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), cases.len(), bad[..bad.len().min(20)].join("\n"));
        }
        // A result nothing reads: the series leaves with it, and its flags (the validator in
        // `build_valu_cs` refuses flags without their use).
        let prev = TEST_EXACT_TRIG.replace(Some(true));
        build_valu_cs(&[vop1(0x035, 2, vgpr(1))]);
        TEST_EXACT_TRIG.set(prev);
    }

    /// Threads of a [`build_lanes_cs`] group.
    const LANES: u32 = 1024;

    /// A console compute program of [`LANES`] threads over one buffer of dwords: thread `i`
    /// reads dword `s0 + i` into `v1`, runs `body` (which leaves its result in `v0`), and stores
    /// `v0` at byte `4 (s0 + i) + s1`.
    fn build_lanes_cs(body: &[u32]) -> HostShader {
        let mut words = vec![
            vop2(0x25, 5, sgpr(0), 0),                 // v_add_nc_u32 v5, s0, v0
            vop2(0x1A, 6, 128 + 2, 5),                 // v_lshlrev_b32 v6, 2, v5
            vop2(0x25, 7, sgpr(1), 6),                 // v_add_nc_u32 v7, s1, v6
            0x38 << 26 | 0x0C << 18 | 1 << 12,         // buffer_load_dword v1, v6, s[8:11], 0 offen
            0x80 << 24 | (8 >> 2) << 16 | 1 << 8 | 6,
            0xBF8C_0F70, // s_waitcnt vmcnt(0)
        ];
        words.extend_from_slice(body);
        // buffer_store_dword v0, v7, s[8:11], 0 offen
        words.extend([0x38 << 26 | 0x1C << 18 | 1 << 12, 0x80 << 24 | (8 >> 2) << 16 | 7]);
        build_cs_with(&words, false, [LANES, 1, 1], false, false)
    }

    /// Runs `shader` (from [`build_lanes_cs`]) over `inputs` on `host`, all of them `repeat`
    /// times in one list: the dword it stored for each input, and the time from submission to
    /// completion.
    fn run_lanes(host: &Host, shader: &HostShader, inputs: &[u32], repeat: u32) -> Result<(Vec<u32>, std::time::Duration), String> {
        let (root, pso) = host.compute_pipeline(shader)?;
        let device = &host.device;
        let n = inputs.len().div_ceil(LANES as usize) * LANES as usize;
        let words = 64 + 2 * n;
        let bytes = 4 * words as u64;
        // SAFETY: D3D12 calls on live objects with valid descriptions; the list's resources
        // outlive its execution (waited for below).
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(|e| e.to_string())?;
            let alloc: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(|e| e.to_string())?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).map_err(|e| e.to_string())?;
            let data = buffer(device, bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let up = buffer(device, bytes, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let mut p = std::ptr::null_mut();
            up.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, bytes as usize);
            std::ptr::copy_nonoverlapping(inputs.as_ptr(), p.cast::<u32>().add(64), inputs.len());
            up.Unmap(0, None);
            let zeros = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let strides = buffer(device, 1 << 16, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            strides.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, 1 << 16);
            strides.Unmap(0, None);
            let back = buffer(device, 4 * n as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 16,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: words as u32,
                        Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                        ..Default::default()
                    },
                },
            };
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();
            for k in 0..16 {
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + k * step };
                device.CreateUnorderedAccessView(&data, None, Some(&uav), at);
            }
            list.CopyBufferRegion(&data, 0, &up, 0, bytes);
            list.ResourceBarrier(&[transition(&data, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS)]);
            list.SetDescriptorHeaps(&[Some(heap.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pso);
            let mut views: Vec<(u8, u8)> = shader
                .root_cbvs
                .iter()
                .map(|&r| (r, 0))
                .chain(shader.root_srvs.iter().map(|&r| (r, 1)))
                .chain(shader.root_uavs.iter().map(|&r| (r, 2)))
                .collect();
            views.sort_unstable();
            views.dedup();
            let zero_va = zeros.GetGPUVirtualAddress();
            let mut scratch = Vec::new();
            for (k, &(slot, kind)) in views.iter().enumerate() {
                let param = 1 + k as u32;
                match kind {
                    0 => list.SetComputeRootConstantBufferView(param, zero_va),
                    1 if slot == super::super::SLOT_STRIDES => {
                        list.SetComputeRootShaderResourceView(param, strides.GetGPUVirtualAddress())
                    }
                    1 => list.SetComputeRootShaderResourceView(param, zero_va),
                    _ => {
                        let b = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
                        list.SetComputeRootUnorderedAccessView(param, b.GetGPUVirtualAddress());
                        scratch.push(b);
                    }
                }
            }
            let dwords = shader.user_data_dwords().max(1) as usize;
            for _ in 0..repeat {
                for d in 0..n / LANES as usize {
                    let case = [64 + (d * LANES as usize) as u32, 4 * n as u32, 0, 0];
                    let mut ud = vec![0u32; dwords];
                    for u in &shader.user_data {
                        ud[u.index as usize] = match (u.root, u.slot) {
                            (RootType::Constants, 0) => case[u.dword as usize],
                            (RootType::Table, 1) | (RootType::ResourceHeap, 2) => 0,
                            (RootType::Other(crate::emit::USER_ZERO), 0) => 0,
                            other => return Err(format!("unexpected user data {other:?}")),
                        };
                    }
                    list.SetComputeRoot32BitConstants(0, ud.len() as u32, ud.as_ptr().cast(), 0);
                    list.Dispatch(1, 1, 1);
                }
            }
            list.ResourceBarrier(&[transition(&data, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            list.CopyBufferRegion(&back, 0, &data, 4 * (64 + n as u64), 4 * n as u64);
            list.Close().map_err(|e| e.to_string())?;
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| e.to_string())?;
            let start = std::time::Instant::now();
            queue.ExecuteCommandLists(&[Some(list.cast().map_err(|e| e.to_string())?)]);
            queue.Signal(&fence, 1).map_err(|e| e.to_string())?;
            while fence.GetCompletedValue() < 1 {
                if let Err(e) = device.GetDeviceRemovedReason() {
                    return Err(format!("device removed: {e}"));
                }
                if start.elapsed().as_secs() > 600 {
                    return Err("the dispatches did not complete".to_owned());
                }
                std::thread::sleep(std::time::Duration::from_micros(200));
            }
            let took = start.elapsed();
            back.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            let out = std::slice::from_raw_parts(p.cast::<u32>(), inputs.len()).to_vec();
            back.Unmap(0, None);
            Ok((out, took))
        }
    }

    /// Distance in units in the last place between two f32 (by their order as integers).
    fn ulps(a: u32, b: u32) -> u64 {
        let key = |x: u32| if x & 0x8000_0000 != 0 { -i64::from(x & 0x7FFF_FFFF) } else { i64::from(x) };
        key(a).abs_diff(key(b))
    }

    /// Reduced angles in turns, `|t| <= 0.5`: a stride of (1e-6, 0.5], about the folds, small
    /// ones, both signs.
    fn probe_turns(stride: usize) -> Vec<f32> {
        let mut out: Vec<f32> = (1.0e-6f32.to_bits()..=0.5f32.to_bits()).step_by(stride).map(f32::from_bits).collect();
        for edge in [0.125f32, 0.25, 0.375, 0.5] {
            let b = edge.to_bits();
            out.extend((b - 2000..=b.min(0.5f32.to_bits() - 1) + 1).map(f32::from_bits).filter(|t| *t <= 0.5));
        }
        out.extend((1..2000u32).map(|i| f32::from_bits(0x0080_0000 + i * 0x1_7001)));
        let negative: Vec<f32> = out.iter().map(|&a| -a).collect();
        out.extend(negative);
        out
    }

    /// The f32 `r` (radians) whose `fl32(r * fl32(1 / (2 pi)))` is `t` (turns), if one is
    /// within two ULPs of `t / (1 / (2 pi))`.
    fn radians_for(t: f32) -> Option<f32> {
        let c = f32::from_bits(0x3e22_f983);
        let r0 = (f64::from(t) / f64::from(c)) as f32;
        (-2i32..=2).map(|k| f32::from_bits(r0.to_bits().wrapping_add_signed(k))).find(|r| *r * c == t)
    }

    /// Measurement (run by hand, `--ignored --nocapture`): what the host's own functions give.
    /// 1. The host's bare `Sin`/`Cos(r)` on the hardware, for every `r` within 2 ULPs of
    ///    `t * 2 pi`: whether it is a function of `p = fl32(r * fl32(1 / (2 pi)))` (a multiply
    ///    then the turns instruction, as AMD's compiler is expected to make it), and that
    ///    function (`hw(p)`) against the model and the reference at `p`; whether `hw` is odd
    ///    and whether a large `p` gives what its fraction gives.
    /// 2. The default form (`Lower::trig_turns`) against the model and against `hw(t)`.
    #[test]
    #[ignore]
    fn trig_probe_the_hosts_functions() {
        use super::super::exact_trig::{TEST_RAW_TRIG, model, reference::turns_fixed};
        let _one = super::super::host::GPU_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut turns = probe_turns(389);
        let large: Vec<f32> = (0..20000u32).map(|i| 0.5 + i as f32 * 0.0150013).chain((0..4000u32).map(|i| 255.0 + i as f32 * 0.000611)).collect();
        let c = f32::from_bits(0x3e22_f983);
        let mut rs: Vec<f32> = Vec::new();
        let mut unreachable = 0usize;
        for &t in turns.iter().chain(&large) {
            let r0 = (f64::from(t) / f64::from(c)) as f32;
            rs.extend((-2i32..=2).map(|k| f32::from_bits(r0.to_bits().wrapping_add_signed(k))));
            unreachable += usize::from(radians_for(t).is_none());
            rs.push(t * std::f32::consts::TAU);
        }
        for &t in &large {
            let f = t - t.round_ties_even();
            rs.extend(radians_for(f));
            rs.extend(radians_for(-f));
        }
        eprintln!("{} of {} turns have no f32 r with fl(r * fl(1/(2 pi))) == t", unreachable, turns.len() + large.len());
        let inputs: Vec<u32> = rs.iter().map(|r| r.to_bits()).collect();
        let host = device(false).expect("hardware");
        let mut hw: [std::collections::HashMap<u32, u32>; 2] = Default::default();
        for (op, cosine) in [(0x035u16, false), (0x036, true)] {
            let name = if cosine { "cos" } else { "sin" };
            TEST_RAW_TRIG.set(true);
            let shader = build_lanes_cs(&[vop1(op, 0, vgpr(1))]);
            TEST_RAW_TRIG.set(false);
            let (got, _) = run_lanes(&host, &shader, &inputs, 1).expect("run");
            let by_p = &mut hw[usize::from(cosine)];
            let (mut clash, mut hist_m, mut hist_f) = (0usize, [0usize; 6], [0usize; 6]);
            for (r, g) in rs.iter().zip(&got) {
                let p = *r * c;
                if let Some(old) = by_p.insert(p.to_bits(), *g)
                    && old != *g
                {
                    clash += 1;
                }
                if p.abs() <= 0.5 {
                    hist_m[ulps(*g, model(p, cosine).to_bits()).min(5) as usize] += 1;
                    hist_f[ulps(*g, turns_fixed(p, cosine).to_bits()).min(5) as usize] += 1;
                }
            }
            let (mut odd, mut odd_no) = (0usize, 0usize);
            for (&p, &g) in by_p.iter() {
                if let Some(&h) = by_p.get(&(p ^ 0x8000_0000)) {
                    let want = if cosine { g } else { g ^ 0x8000_0000 };
                    if h == want { odd += 1 } else { odd_no += 1 }
                }
            }
            let (mut same, mut differ, mut shown) = (0usize, 0usize, 0);
            for &t in &large {
                let f = t - t.round_ties_even();
                if let (Some(a), Some(b)) = (by_p.get(&t.to_bits()), by_p.get(&f.to_bits())) {
                    if a == b {
                        same += 1
                    } else {
                        differ += 1;
                        if shown < 4 {
                            shown += 1;
                            eprintln!("  {name}: hw({t}) = {a:#010x}, hw({f}) = {b:#010x}");
                        }
                    }
                }
            }
            eprintln!(
                "bare {name} hardware: {} radians; inconsistent as a function of p at {clash}; |p| <= 1/2: ULPs 0/1/2/3/4/5+ of hw(p) from model(p) {hist_m:?}, from reference(p) {hist_f:?}; hw(-p) as odd/even: {odd} yes, {odd_no} no; large p: hw(p) == hw(fraction) {same}, differs {differ}",
                rs.len()
            );
        }
        turns.extend(&large);
        let inputs: Vec<u32> = turns.iter().map(|t| t.to_bits()).collect();
        for (op, cosine) in [(0x035u16, false), (0x036, true)] {
            let name = if cosine { "cos" } else { "sin" };
            let shader = build_lanes_cs(&[vop1(op, 0, vgpr(1))]);
            for (label, warp) in [("hardware", false), ("warp", true)] {
                let Ok(host) = device(warp) else { continue };
                let (got, _) = run_lanes(&host, &shader, &inputs, 1).expect("run");
                let (mut hist, mut hist_hw, mut known) = ([0usize; 6], [0usize; 6], 0usize);
                for (t, g) in turns.iter().zip(&got) {
                    let f = t - t.round_ties_even();
                    hist[ulps(*g, model(f, cosine).to_bits()).min(5) as usize] += 1;
                    if let Some(&h) = hw[usize::from(cosine)].get(&t.to_bits()) {
                        known += 1;
                        hist_hw[ulps(*g, h).min(5) as usize] += 1;
                    }
                }
                eprintln!(
                    "default {name} {label}: {} angles, ULPs 0/1/2/3/4/5+ from the model {hist:?}; from hw(t) (the {known} known) {hist_hw:?}",
                    turns.len()
                );
            }
        }
    }

    /// The default adapter's PCI vendor and device ids (what [`device`]`(false)` runs on).
    fn hardware_ids() -> Option<(u32, u32)> {
        // SAFETY: plain DXGI calls with valid out pointers.
        unsafe {
            let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
            let desc = factory.EnumAdapters1(0).ok()?.GetDesc1().ok()?;
            Some((desc.VendorId, desc.DeviceId))
        }
    }

    /// FNV-1a of the RX 6700 XT's `v_sin_f32` / `v_cos_f32` bits for the reachable turns of
    /// [`hardware_turns_give_the_hosts_instruction_the_console_operand`] (sin, cos), to tell
    /// whether another AMD card's instruction gives the same bits.
    const RDNA2_TURNS_PRINT: [u64; 2] = [0xfd1f_6ac4_223c_0465, 0x36f9_c0ac_8e37_0b35];

    /// `LARP_EXACT_TRIG=all_fast` on an AMD RDNA 2 host (`Lower::trig_turns_hardware`): for every
    /// turn some radians reach, the translated `v_sin_f32` / `v_cos_f32` give what the host's
    /// bare `Sin` / `Cos` of those radians give (its turns instruction of that very operand),
    /// unreduced angles and the special values included; `v_mul_f32 x, 1/(2 pi)` before them
    /// gives what `Sin` / `Cos(x)` gives. Elsewhere skipped (another vendor's `Sin` is not the
    /// console's instruction); on another AMD architecture it prints whether that instruction
    /// gives the RX 6700 XT's bits ([`RDNA2_TURNS_PRINT`]).
    #[test]
    fn hardware_turns_give_the_hosts_instruction_the_console_operand() {
        use super::super::exact_trig::{TEST_HARDWARE_TURNS, TEST_RAW_TRIG};
        let Some((0x1002, id)) = hardware_ids() else {
            eprintln!("not an AMD adapter; skipped");
            return;
        };
        let arch = super::super::lower::amd_arch_of(id);
        if arch == super::super::lower::AmdArch::Other {
            eprintln!("AMD {id:#x} is not RDNA 2/3/4; skipped");
            return;
        }
        let _one = super::super::host::GPU_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(host) = device(false) else { return };
        let mut turns = probe_turns(997);
        turns.extend((0..20000u32).map(|i| 0.5 + i as f32 * 0.0150013));
        turns.extend((0..4000u32).map(|i| 255.0 + i as f32 * 0.000611));
        turns.extend([0.0f32, -0.0, 0.5, -0.5, 0.25, -0.25, 1.0, 3.0, -3.0, 255.75, 256.0, 300.0, 1.0e7, f32::INFINITY, f32::NAN]);
        let more: Vec<f32> = turns.iter().filter(|t| **t > 0.5).map(|t| -t).collect();
        turns.extend(more);
        let reach: Vec<(f32, f32)> = turns.iter().filter_map(|&t| radians_for(t).map(|r| (t, r))).collect();
        let same = |a: u32, b: u32| a == b || (f32::from_bits(a).is_nan() && f32::from_bits(b).is_nan());
        for (op, cosine) in [(0x035u16, false), (0x036, true)] {
            let name = if cosine { "cos" } else { "sin" };
            TEST_RAW_TRIG.set(true);
            let bare = build_lanes_cs(&[vop1(op, 0, vgpr(1))]);
            TEST_RAW_TRIG.set(false);
            let radians: Vec<u32> = reach.iter().map(|(_, r)| r.to_bits()).collect();
            let (want, _) = run_lanes(&host, &bare, &radians, 1).expect("bare");
            let print = want.iter().fold(0xcbf2_9ce4_8422_2325u64, |h, w| (h ^ u64::from(*w)).wrapping_mul(0x0100_0000_01b3));
            let rdna2 = print == RDNA2_TURNS_PRINT[usize::from(cosine)];
            eprintln!("{name}: AMD {id:#x} ({arch:?}) turns print {print:#018x}, the RX 6700 XT's: {rdna2}");
            let prev = TEST_HARDWARE_TURNS.replace(Some(true));
            let shader = build_lanes_cs(&[vop1(op, 0, vgpr(1))]);
            let folded = build_lanes_cs(&[vop2(0x08, 1, 248, 1), vop1(op, 0, vgpr(1))]);
            TEST_HARDWARE_TURNS.set(prev);
            let inputs: Vec<u32> = turns.iter().map(|t| t.to_bits()).collect();
            let (got, _) = run_lanes(&host, &shader, &inputs, 1).expect("hardware turns");
            let by_t: std::collections::HashMap<u32, u32> = reach.iter().zip(&want).map(|((t, _), w)| (t.to_bits(), *w)).collect();
            let mut bad = Vec::new();
            for (t, g) in turns.iter().zip(&got) {
                if let Some(&w) = by_t.get(&t.to_bits())
                    && !same(*g, w)
                {
                    bad.push(format!("{name}({t:e} = {:#010x}) = {g:#010x}, hardware {w:#010x}", t.to_bits()));
                }
            }
            eprintln!("{name}: {} turns, {} reachable, all as the hardware: {}", turns.len(), reach.len(), bad.is_empty());
            assert!(bad.is_empty(), "{} of {}:\n{}", bad.len(), reach.len(), bad[..bad.len().min(20)].join("\n"));
            let (got, _) = run_lanes(&host, &folded, &radians, 1).expect("folded");
            let (want_x, _) = run_lanes(&host, &bare, &radians, 1).expect("bare x");
            let bad = got.iter().zip(&want_x).filter(|(g, w)| !same(**g, **w)).count();
            assert_eq!(bad, 0, "{name} of v_mul_f32 x, 1/(2 pi): {bad} of {} not Sin(x)", radians.len());
        }
    }

    /// Cost (run by hand, `--ignored --nocapture`): 384 `v_sin_f32` / `v_add_f32` pairs per
    /// thread (three dependent chains) over 2^20 threads, twice, in each form, against the same chain of adds and
    /// moves alone; the extra time per instruction in f32 operation slots of the hardware
    /// (taken as 40 CUs of 128 lanes at 2.6 GHz, the RX 6700 XT).
    #[test]
    #[ignore]
    fn trig_cost_microbenchmark() {
        use super::super::exact_trig::{TEST_EXACT_TRIG, TEST_HARDWARE_TURNS};
        let _one = super::super::host::GPU_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let host = device(false).expect("hardware");
        // three independent chains (v1/v2, v3/v4, v5/v6; v5 and v6 are free after the load)
        const PAIRS: u32 = 3 * 128;
        let chain = |sine: bool| {
            let mut body = vec![vop2(0x03, 3, 242, 1), vop2(0x03, 5, 244, 1)]; // v3 = v1 + 1, v5 = v1 + 2
            for _ in 0..PAIRS / 3 {
                for (x, y) in [(1u8, 2u8), (3, 4), (5, 6)] {
                    body.push(if sine { vop1(0x035, y, vgpr(x)) } else { vop1(0x001, y, vgpr(x)) });
                    body.push(vop2(0x03, x, vgpr(y), x)); // v_add_f32 vx, vy, vx
                }
            }
            body.extend([vop2(0x03, 1, vgpr(3), 1), vop2(0x03, 1, vgpr(5), 1), vop1(0x001, 0, vgpr(1))]);
            body
        };
        let inputs: Vec<u32> = (0..1u32 << 20).map(|i| (0.001f32 + i as f32 * 1.1e-6).to_bits()).collect();
        let time = |shader: &HostShader| {
            run_lanes(&host, shader, &inputs, 1).expect("warm");
            (0..3).map(|_| run_lanes(&host, shader, &inputs, 2).expect("run").1).min().unwrap()
        };
        let base = time(&build_lanes_cs(&chain(false)));
        let mut forms = vec![("default", build_lanes_cs(&chain(true)))];
        let prev = TEST_HARDWARE_TURNS.replace(Some(true));
        forms.push(("all_fast (RDNA 2)", build_lanes_cs(&chain(true))));
        TEST_HARDWARE_TURNS.set(prev);
        let prev = TEST_EXACT_TRIG.replace(Some(true));
        forms.push(("f64 series (1)", build_lanes_cs(&chain(true))));
        TEST_EXACT_TRIG.set(prev);
        let sites = f64::from(PAIRS) * 2.0 * f64::from(1u32 << 20);
        eprintln!("adds and moves alone: {base:?}");
        for (name, shader) in &forms {
            let t = time(shader);
            let extra = (t.as_secs_f64() - base.as_secs_f64()) / sites;
            eprintln!("{name}: {t:?}, {:.3} ns more per instruction and thread, about {:.1} f32 operation slots", extra * 1e9, extra * 40.0 * 128.0 * 2.6e9);
        }
    }

    /// The native-16-bit f32 -> f16 conversion rounds to nearest even on every host,
    /// as the console does.
    #[test]
    fn native_f16_conversion_rounds_to_nearest_even() {
        let bad = f16_cvt_mismatches();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    /// `v_max_f32` / `v_min_f32` on every pair of edge values (NaNs aside: their path is
    /// FMax/FMin unchanged) give the console's result: the larger / smaller, +0 over -0
    /// for a maximum and -0 under +0 for a minimum; a denormal may read as the zero it
    /// equals where the host flushes.
    #[test]
    fn float_max_min_pick_the_consoles_zero_and_value() {
        const EDGE: [u32; 13] = [
            0x0000_0000, 0x8000_0000, 0x3F80_0000, 0xBF80_0000, 0x3F00_0000, 0x4000_0000,
            0x0080_0000, 0x0000_0001, 0x8000_0001, 0x7F80_0000, 0xFF80_0000, 0x4F00_0000, 0xCF00_0000,
        ];
        let mut cases = Vec::new();
        for &a in &EDGE {
            for &b in &EDGE {
                cases.push([a, b, 0, 0]);
            }
        }
        let denormal = |x: u32| x & 0x7F80_0000 == 0 && x & 0x7F_FFFF != 0;
        let flushed = |x: u32| if denormal(x) { x & 0x8000_0000 } else { x };
        for (op, max) in [(0x10u8, true), (0x0F, false)] {
            let shader = build_valu_cs(&[vop2(op, 0, vgpr(1), 2)]);
            run_cases(&shader, &cases, |backend, [a, b, ..], got| {
                let (fa, fb) = (f32::from_bits(flushed(a)), f32::from_bits(flushed(b)));
                // The console's pick on the values as a float operation reads them.
                let want = if fa == fb {
                    let (ia, ib) = (flushed(a), flushed(b));
                    if max { ia & ib } else { ia | ib }
                } else if (fa > fb) == max {
                    a
                } else {
                    b
                };
                let ok = got == want || flushed(got) == flushed(want) || (denormal(a) || denormal(b)) && f32::from_bits(flushed(got)) == f32::from_bits(flushed(want));
                assert!(ok, "{backend}: {}({a:#010x}, {b:#010x}) = {got:#010x}, want {want:#010x}", if max { "max" } else { "min" });
            });
        }
    }

    /// A normalized format's ends load as exactly 1.0 and -1.0, the signed
    /// formats' two lowest codes both -1.0.
    #[test]
    fn normalized_buffer_formats_load_their_ends_exactly() {
        // tbuffer_load_format_x; (format, dword stored, value loaded).
        let cases: &[(u8, u32, f32)] = &[
            (1, 0xFF, 1.0),   // 8_UNORM
            (7, 0xFFFF, 1.0), // 16_UNORM
            (2, 0x7F, 1.0),   // 8_SNORM: the top, the one above the lowest, the lowest
            (2, 0x81, -1.0),
            (2, 0x80, -1.0),
            (8, 0x7FFF, 1.0), // 16_SNORM
            (8, 0x8001, -1.0),
            (8, 0x8000, -1.0),
        ];
        for &(format, stored, want) in cases {
            let shader = tbuffer_load_of_v1(0, format);
            run_cases(&shader, &[[stored, 0, 0, 0]], |backend, _, got| {
                assert_eq!(got, want.to_bits(), "{backend}: format {format} of {stored:#x} = {got:#010x}, want {want}");
            });
        }
    }

    /// Every normalized code loads as the float nearest its exact quotient,
    /// as the console's buffer unit converts it, not as the host divides:
    /// unsigned and signed, 8, 10 (the x channel of 2_10_10_10) and 16
    /// bits, the signed formats' two lowest codes -1.0.
    #[test]
    fn normalized_buffer_formats_load_correctly_rounded_quotients() {
        // (format, bits, signed): 8_UNORM, 16_UNORM, 8_SNORM, 16_SNORM,
        // 2_10_10_10_UNORM and _SNORM.
        for (format, bits, signed) in [(1u8, 8u32, false), (7, 16, false), (2, 8, true), (8, 16, true), (50, 10, false), (51, 10, true)] {
            let shader = tbuffer_load_of_v1(0, format);
            let cases: Vec<[u32; 4]> = normalized_codes(bits).iter().map(|&a| [a, 0, 0, 0]).collect();
            run_cases(&shader, &cases, |backend, [a, ..], got| {
                // The magnitude's nearest quotient, its sign; the ends 1.0
                // and -1.0 (and the lowest code -1.0 too).
                let (m, d, negative) = if signed {
                    let top = (1i32 << (bits - 1)) - 1;
                    let s = (((a << (32 - bits)) as i32) >> (32 - bits)).max(-top);
                    (s.unsigned_abs(), top as u32, s < 0)
                } else {
                    (a, (1u32 << bits) - 1, false)
                };
                let q = if m == d { 1.0f32.to_bits() } else { super::nearest(m, d) };
                let want = if negative { q | 0x8000_0000 } else { q };
                let sign = if signed { "signed" } else { "unsigned" };
                assert_eq!(got, want, "{backend}: {bits}-bit {sign} normalized {a:#x} loads as {got:#010x}, want {want:#010x}");
            });
        }
    }

    /// A title truncates `x * (2^n - 1)` back to the code it stored (a
    /// material index read from a vertex colour's alpha, as
    /// `v_mul_legacy_f32` by 255.0 then `v_cvt_u32_f32`): every code comes
    /// back as itself, which a quotient one ulp low breaks.
    #[test]
    fn normalized_codes_truncate_back_to_themselves() {
        for (format, bits) in [(1u8, 8u32), (7, 16)] {
            let scale = (((1u32 << bits) - 1) as f32).to_bits();
            let mut body = buffer_store_dword(1, 8, 0).to_vec();
            body.extend(mtbuf(0, 0, 8, format));
            // v_mul_legacy_f32 v0, literal, v0; v_cvt_u32_f32 v0, v0.
            body.extend([0x07 << 25 | 0xFF, scale]);
            body.push(vop1(0x07, 0, vgpr(0)));
            let shader = build_valu_cs(&body);
            let cases: Vec<[u32; 4]> = normalized_codes(bits).iter().map(|&a| [a, 0, 0, 0]).collect();
            run_cases(&shader, &cases, |backend, [a, ..], got| {
                assert_eq!(got, a, "{backend}: {bits}-bit code {a} comes back as {got}");
            });
        }
    }

    /// f32 bit patterns for the f16 narrowing tests: a sweep over all of them, and per sign
    /// and exponent the mantissas at each bit edge (ties, the denormal and overflow edges).
    fn f16_cases() -> Vec<u32> {
        let mut xs: Vec<u32> = (0..=u32::MAX).step_by(65_521).collect();
        for sign in [0, 0x8000_0000] {
            for e in 0..=255u32 {
                for j in 0..23 {
                    for m in [1u32 << j, (1 << j) - 1, (1 << j) | 1, 3 << j, 0x7F_FFFF >> j, 0x7F_FFFF ^ (1 << j)] {
                        xs.push(sign | e << 23 | (m & 0x7F_FFFF));
                    }
                }
            }
        }
        xs
    }

    /// `LARP_F16_SHORT`: the short f16 narrowing (the default) gives the bits of the long
    /// form (`LARP_F16_SHORT=0`) on the hardware and WARP, for every class of f32 and both
    /// roundings: toward zero (`v_cvt_pkrtz_f16_f32`, two inputs a case) and to nearest even
    /// (`v_cvt_f16_f32` under MODE's default).
    #[test]
    fn f16_short_form_matches_the_long_form() {
        let xs = f16_cases();
        let pairs: Vec<[u32; 4]> = xs.chunks(2).map(|p| [p[0], *p.get(1).unwrap_or(&0), 0, 0]).collect();
        let singles: Vec<[u32; 4]> = xs.iter().map(|&x| [x, 0, 0, 0]).collect();
        // v_cvt_pkrtz_f16_f32 v0, v1, v2; v_cvt_f16_f32 v0, v1
        for (what, body, cases) in [
            ("toward zero", vop2(0x2F, 0, vgpr(1), 2), &pairs),
            ("to nearest even", vop1(0x0A, 0, vgpr(1)), &singles),
        ] {
            let was = lower::TEST_F16_SHORT.replace(Some(false));
            let long = build_valu_cs(&[body]);
            lower::TEST_F16_SHORT.set(Some(true));
            let short = build_valu_cs(&[body]);
            lower::TEST_F16_SHORT.set(was);
            assert_ne!(long.dxil, short.dxil, "{what}: the switch changes nothing");
            let mut want = std::collections::HashMap::new();
            run_cases(&long, cases, |backend, case, got| {
                want.insert((backend.to_owned(), case), got);
            });
            let (mut bad, mut mismatches, mut checked) = (Vec::new(), 0usize, 0usize);
            run_cases(&short, cases, |backend, case, got| {
                let w = want[&(backend.to_owned(), case)];
                checked += 1;
                if got != w {
                    mismatches += 1;
                }
                if got != w && bad.len() < 40 {
                    bad.push(format!("{backend}: {:#010x} {:#010x}: short {got:#010x}, long {w:#010x}", case[0], case[1]));
                }
            });
            assert_eq!(mismatches, 0, "{what}: {mismatches} mismatches:\n{}", bad.join("\n"));
            eprintln!("{what}: {} cases, {checked} results compared", cases.len());
        }
    }

    /// d16 data through a typed view the program picks from the view heap,
    /// as the face network keeps its tensors (`R16G16B16A16_UINT`): stored
    /// (`buffer_store_format_d16_xyzw` at element 0 of the unordered view at
    /// slot 1, then the memory read back raw) and loaded
    /// (`buffer_load_format_d16_xyzw` of the view at slot 2), each channel's
    /// 16 bits through a view of an integer format, unsigned or signed, as
    /// they are; through a float view (`R16G16B16A16_FLOAT`) halves, as
    /// before.
    #[test]
    fn d16_data_of_integer_views_picked_from_the_heap_keeps_its_bits() {
        use super::super::{VIEW_INTEGER, VIEW_SIGNED};
        // s7 = 0, the heap address's high half; v_mov_b32 v5, 0: element 0;
        // s[12:15] the descriptor at byte s3 of the view heap.
        let program = |access: [u32; 2], out: [u32; 2]| {
            let mut body = vec![s_mov_b32(7, 0x80), vop1(0x001, 5, 128)];
            body.extend(s_load_dwordx4_at(12, 6, 3));
            body.extend(access);
            body.extend(out);
            build_cs(&body, true)
        };
        // buffer_store_format_d16_xyzw v[1:2], v5, s[12:15] idxen, then
        // buffer_load_dword v0, off, s[8:11] offset:64 / 68.
        let store = mubuf(0x87, 1, 5, 12, true, 0);
        let stores = [mubuf(0x0C, 0, 0, 8, false, 64), mubuf(0x0C, 0, 0, 8, false, 68)];
        // buffer_load_format_d16_xyzw v[6:7], v5, s[12:15] idxen, then
        // v_mov_b32 v0, v6 / v7 (and once more, for two words).
        let load = mubuf(0x83, 6, 5, 12, true, 0);
        let loads = [6, 7].map(|r| [vop1(0x001, 0, vgpr(r)), vop1(0x001, 0, vgpr(r))]);
        // (format, the table's dword, two dwords of data)
        let views = [
            (DXGI_FORMAT_R16G16B16A16_UINT, 8 | VIEW_INTEGER, [0xBEEF_1234u32, 0x8001_7FFF]),
            (DXGI_FORMAT_R16G16B16A16_SINT, 8 | VIEW_INTEGER | VIEW_SIGNED, [0xBEEF_1234, 0x8001_7FFF]),
            (DXGI_FORMAT_R16G16B16A16_FLOAT, 8, [0x4000_3C00, 0x3555_C200]),
        ];
        let mut wrong = Vec::new();
        for (format, stride, data) in views {
            for k in 0..2 {
                for (what, slot, access, out, view) in [
                    ("stored", 1u32, store, stores[k], TestView::Store),
                    ("loaded", 2, load, loads[k], TestView::Read(data)),
                ] {
                    let typed = Typed { slot, format, stride, view };
                    let case = [data[0], data[1], 0, 32 * slot];
                    run_cases_with(&program(access, out), &[case], Some(typed), |backend, _, got| {
                        let want = data[k];
                        if got != want {
                            wrong.push(format!(
                                "{backend}: {format:?} ({stride:#x}), dword {k} {what}: {got:#010x}, want {want:#010x}"
                            ));
                        }
                    });
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// A point sample through an immediate sampler whose truncation bit is clear reads the
    /// texel the console's does (rounded to a 1/256 grid of a texel, ties to even, then
    /// truncated): at u = n * (1 / w), the corners the title's shadow min/max mips read (the
    /// host read n - 1 there for most n on NVIDIA), and 1/1024 and 1/256 of a texel below each
    /// edge (texel n and n - 1; any truncating host, WARP too, reads n - 1 at the first without
    /// the move, and a step of 1/128 reads n at the second). Each at the level the host reads: named, with the sampler's bias, within the
    /// sampler's levels, and within a view of fewer levels.
    #[test]
    fn point_samples_on_a_texel_edge_read_the_texel_after_it() {
        use super::super::by_hash::{Lowering, set_test_lowering};

        // Lowered as a program `by_hash::ROUNDED_POINT_SAMPLES` names.
        struct Restore(Option<Lowering>);
        impl Drop for Restore {
            fn drop(&mut self) {
                set_test_lowering(self.0);
            }
        }
        let _restore =
            Restore(set_test_lowering(Some(Lowering { rounded_points: true, ..Lowering::default() })));
        // A 1D row in a 2D texture. Its mips have widths 80, 40 and 20.
        let typed = Typed {
            slot: 1,
            format: DXGI_FORMAT_R32_FLOAT,
            stride: 0,
            view: TestView::Texture { width: 80, levels: 3 },
        };
        let mut wrong = Vec::new();
        // (named LOD, bias in 1/256 units, minimum mip, maximum mip, expected mip).
        for (lod, bias, min_mip, max_mip, mip) in [
            (0.0f32, 0, 0, 2, 0),
            (2.0, 0, 0, 2, 2),
            (0.5, 0, 0, 2, 1),
            (0.0, 512, 0, 2, 2),
            (0.0, 0, 2, 2, 2),
            (2.0, 0, 0, 1, 1),
            (8.0, 0, 0, 12, 2),
        ] {
            // Load the image from the heap, then sample at (v1, v2), level v3,
            // through an immediate clamp sampler with point filters.
            let mut body = vec![s_mov_b32(7, 0x80)];
            body.extend([0x3D << 26 | 0x03 << 18 | 12 << 6 | 6 >> 1, 3 << 25]);
            for (reg, word) in [(20, 0x92), (21, min_mip << 8 | max_mip << 20), (22, 1 << 26 | bias)] {
                body.extend([s_mov_b32(reg, 0xFF), word]);
            }
            body.push(s_mov_b32(23, 0x80));
            body.extend([0xF090_0108, 1 | 3 << 16 | 5 << 21]);
            let shader = build_cs_full(&body, true, [1, 1, 1], false, true, None, |_| {});

            let width = (80 >> mip) as u32;
            let w = width as f32;
            let case = |u: f32| [u.to_bits(), 0.5f32.to_bits(), lod.to_bits(), 32];
            let cases: Vec<_> = (0..width)
                .map(|n| case(n as f32 * (1.0 / w)))
                .chain((1..width).flat_map(|n| {
                    [case((n as f32 - 1.0 / 1024.0) / w), case((n as f32 - 1.0 / 256.0) / w)]
                }))
                .collect();
            run_cases_with(&shader, &cases, Some(typed), |backend, [u, ..], got| {
                let u = f32::from_bits(u);
                let scaled = f64::from(u) * f64::from(width);
                let texel = ((scaled * 256.0).round_ties_even() / 256.0).floor() as f32;
                if got != texel.to_bits() {
                    wrong.push(format!("{backend}: lod={lod} bias={bias}/256 range={min_mip}..{max_mip} mip={mip} u={u}: read {}, expected {texel}", f32::from_bits(got)));
                }
            });
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// `LARP_SHADER_GATHER4_SAMPLER` (forge b824b0d278, whose test this follows): a gather at a
    /// named level (`image_gather4_l`) gives a texel outside the view on a BORDER axis the
    /// sampler's border colour, and reads a level past the view's last at the last one; without
    /// the switch it clamps the coordinates.
    #[test]
    fn gather4_l_honours_the_border_and_the_last_level() {
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                crate::emit::TEST_GATHER4_SAMPLER.set(None);
            }
        }
        let _restore = Restore;
        // A row of 8 texels at level 0 and 4 at level 1, texel x holding x.
        let typed = Typed {
            slot: 1,
            format: DXGI_FORMAT_R32_FLOAT,
            stride: 0,
            view: TestView::Texture { width: 8, levels: 2 },
        };
        // (switch, address word (U bits 0-2, V bits 3-5: 6 border, 2 clamp), border type,
        // dmask, level, u, the first texel (u0, v1) gathered). The row is one texel high, so
        // v1 is outside on a BORDER V axis: those cases use a clamped V (0x16, 0x12).
        let cases = [
            // BORDER on U, transparent black / opaque white / opaque black (alpha 1).
            (true, 0x16u32, 0u32, 0x1u32, 0.0f32, -0.25f32, 0.0f32),
            (true, 0x16, 2, 0x1, 0.0, 1.25, 1.0),
            (true, 0x16, 1, 0x1, 0.0, 1.25, 0.0),
            (true, 0x16, 1, 0x8, 0.0, 1.25, 1.0),
            // inside the view: the texel
            (true, 0x16, 2, 0x1, 0.0, 0.5, 3.0),
            // BORDER on both: v1 is outside
            (true, 0x36, 2, 0x1, 0.0, 0.5, 1.0),
            // CLAMP: the edge texel at level 0, and level 20 read at level 1 (the last)
            (true, 0x12, 0, 0x1, 0.0, 1.25, 7.0),
            (true, 0x12, 0, 0x1, 20.0, 1.25, 3.0),
            // without the switch: clamped coordinates (a level past the last is left out:
            // what a host reads there is not defined)
            (false, 0x16, 2, 0x1, 0.0, 1.25, 7.0),
        ];
        let mut wrong = Vec::new();
        for (on, addr, border, dmask, lod, u, want) in cases {
            crate::emit::TEST_GATHER4_SAMPLER.set(Some(on));
            // Load the image from the heap, then gather at (v1, v2), level v3, through an
            // immediate sampler with linear filters and levels 0 to 12.
            let mut body = vec![s_mov_b32(7, 0x80)];
            body.extend([0x3D << 26 | 0x03 << 18 | 12 << 6 | 6 >> 1, 3 << 25]);
            for (reg, word) in [(20, addr), (21, 12u32 << 20), (22, 1 << 26), (23, border << 30)] {
                body.extend([s_mov_b32(reg, 0xFF), word]);
            }
            // image_gather4_l v[4:7], v[1:3], s[12:19], s[20:23] dmask:<dmask>; then v0 = v4
            body.extend([
                0x3C << 26 | 0x44 << 18 | dmask << 8 | 0x8,
                1 | 4 << 8 | 3 << 16 | 5 << 21,
                0xBF8C_0F70, // s_waitcnt vmcnt(0)
                0x7E00_0304, // v_mov_b32 v0, v4
            ]);
            let shader = build_cs_full(&body, true, [1, 1, 1], false, true, None, |_| {});
            let case = [u.to_bits(), 0.5f32.to_bits(), lod.to_bits(), 32];
            run_cases_with(&shader, &[case], Some(typed), |backend, _, got| {
                if got != want.to_bits() {
                    wrong.push(format!(
                        "{backend}: switch {on} address {addr:#x} border {border} dmask {dmask:#x} level {lod} u {u}: read {}, want {want}",
                        f32::from_bits(got)
                    ));
                }
            });
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    mod host_float_tests {
        use super::*;

        struct ResetFloatBits(Option<u32>);
        impl Drop for ResetFloatBits {
            fn drop(&mut self) {
                crate::emit::lower::set_test_host_float_bits(self.0);
            }
        }

        fn with_float_bits<R>(bits: u32, f: impl FnOnce() -> R) -> R {
            let prev = crate::emit::lower::set_test_host_float_bits(Some(bits));
            let _guard = ResetFloatBits(prev);
            f()
        }

        const fn vop2(op: u32, vdst: u8, vsrc1: u8, src0: u16) -> u32 {
            (op << 25) | ((vdst as u32) << 17) | ((vsrc1 as u32) << 9) | (src0 as u32 & 0x1FF)
        }

        const fn v_mov_lit(vdst: u8, lit: u32) -> [u32; 2] {
            [vop1(0x01, vdst, 0xFF), lit]
        }

        const fn vop3_med3(vdst: u8, src0: u16, src1: u16, src2: u16) -> [u32; 2] {
            [
                (0x35 << 26) | (0x157 << 16) | (vdst as u32),
                ((src2 as u32) << 18) | ((src1 as u32) << 9) | (src0 as u32),
            ]
        }

        fn eval_shader(bits: u32, body: &[u32], cases: &[[u32; 4]]) -> Vec<(&'static str, Vec<u32>)> {
            let shader = with_float_bits(bits, || build_valu_cs(body));
            let mut by_backend: Vec<(&'static str, Vec<u32>)> = Vec::new();
            run_cases(&shader, cases, |label, _, got| {
                let static_label: &'static str = match label {
                    "hardware" => "hardware",
                    "warp" => "warp",
                    other => panic!("unexpected backend {other}"),
                };
                if let Some((_, vec)) = by_backend.iter_mut().find(|(l, _)| *l == static_label) {
                    vec.push(got);
                } else {
                    let mut vec = Vec::with_capacity(cases.len());
                    vec.push(got);
                    by_backend.push((static_label, vec));
                }
            });
            by_backend
        }

        const EDGE_F32: [u32; 13] = [
            0x0000_0000, // +0.0
            0x8000_0000, // -0.0
            0x3F80_0000, // 1.0
            0xBF80_0000, // -1.0
            0x3F00_0000, // 0.5
            0x4000_0000, // 2.0
            f32::MIN_POSITIVE.to_bits(),
            0x0000_0001, // +subnormal
            0x8000_0001, // -subnormal
            f32::INFINITY.to_bits(),
            f32::NEG_INFINITY.to_bits(),
            0x7FC0_0000, // +qNaN
            0xFFC0_0001, // -qNaN
        ];

        fn bits_match_nan_aware(got: u32, want: u32) -> bool {
            if f32::from_bits(got).is_nan() && f32::from_bits(want).is_nan() {
                true
            } else {
                got == want
            }
        }

        #[test]
        fn bitmask_isolates_each_fast_path_in_emitted_dxil() {
            // 1. FMax/FMin: only bit 0 changes emitted DXIL.
            let max_body = [vop2(0x10, 0, 2, vgpr(1))];
            let dxil_0 = with_float_bits(0, || build_valu_cs(&max_body).dxil);
            let dxil_1 = with_float_bits(1, || build_valu_cs(&max_body).dxil);
            let dxil_2 = with_float_bits(2, || build_valu_cs(&max_body).dxil);
            let dxil_4 = with_float_bits(4, || build_valu_cs(&max_body).dxil);
            assert_ne!(dxil_0, dxil_1, "bit 0 must affect v_max_f32 lowering");
            assert_eq!(dxil_0, dxil_2, "bit 1 must not affect v_max_f32 lowering");
            assert_eq!(dxil_0, dxil_4, "bit 2 must not affect v_max_f32 lowering");

            // 2. legacy_mul (dynamic): bit 1 only optimizes constant factors; two dynamic operands stay unchanged.
            let mul_body = [vop2(0x07, 0, 2, vgpr(1))];
            let m0 = with_float_bits(0, || build_valu_cs(&mul_body).dxil);
            let m1 = with_float_bits(1, || build_valu_cs(&mul_body).dxil);
            let m2 = with_float_bits(2, || build_valu_cs(&mul_body).dxil);
            let m4 = with_float_bits(4, || build_valu_cs(&mul_body).dxil);
            assert_eq!(m0, m1, "bit 0 must not affect v_mul_legacy_f32 lowering");
            assert_eq!(m0, m2, "bit 1 must leave dynamic v_mul_legacy_f32 unchanged");
            assert_eq!(m0, m4, "bit 2 must not affect v_mul_legacy_f32 lowering");

            // 3. legacy_mul with inline normal constant vs subnormal literal:
            // normal constant skips its own zero check; subnormal literal must NOT.
            let sub_const_body = [vop2(0x07, 0, 1, 0xFF), 0x0000_0001];
            let norm_const_body = [vop2(0x07, 0, 1, 244)]; // 2.0 inline float
            let sub_dxil = with_float_bits(2, || build_valu_cs(&sub_const_body).dxil);
            let norm_base = with_float_bits(0, || build_valu_cs(&norm_const_body).dxil);
            let norm_dxil = with_float_bits(2, || build_valu_cs(&norm_const_body).dxil);
            assert_ne!(sub_dxil, norm_dxil, "subnormal constant must not use normal-constant shortcut");
            assert!(norm_dxil.len() <= norm_base.len(), "bit 1 constant shortcut must not bloat DXIL");

            // 4. med3 with two non-NaN inline constants in all 3 permutations: only bit 2 changes emitted DXIL.
            for perm in [
                [vgpr(1), 128u16, 242u16], // (v, 0.0, 1.0)
                [128u16, vgpr(1), 242u16], // (0.0, v, 1.0)
                [128u16, 242u16, vgpr(1)], // (0.0, 1.0, v)
            ] {
                let med_body = vop3_med3(0, perm[0], perm[1], perm[2]);
                let d0 = with_float_bits(0, || build_valu_cs(&med_body).dxil);
                let d1 = with_float_bits(1, || build_valu_cs(&med_body).dxil);
                let d2 = with_float_bits(2, || build_valu_cs(&med_body).dxil);
                let d4 = with_float_bits(4, || build_valu_cs(&med_body).dxil);
                assert_eq!(d0, d1, "bit 0 must not affect med3 lowering");
                assert_eq!(d0, d2, "bit 1 must not affect med3 lowering");
                assert_ne!(d0, d4, "bit 2 must affect two-constant med3 lowering");
            }

            // 5. med3 with a NaN constant or 3 dynamic operands stays byte-identical under bit 2.
            let mut nan_med = v_mov_lit(2, 0x7FC0_0000).to_vec();
            nan_med.extend_from_slice(&v_mov_lit(3, 1.0f32.to_bits()));
            nan_med.extend_from_slice(&vop3_med3(0, vgpr(1), vgpr(2), vgpr(3)));
            assert_eq!(
                with_float_bits(0, || build_valu_cs(&nan_med).dxil),
                with_float_bits(4, || build_valu_cs(&nan_med).dxil),
                "NaN constant in med3 must fall back to baseline lowering"
            );
            let dyn_med = vop3_med3(0, vgpr(1), vgpr(2), vgpr(3));
            assert_eq!(
                with_float_bits(0, || build_valu_cs(&dyn_med).dxil),
                with_float_bits(4, || build_valu_cs(&dyn_med).dxil),
                "dynamic med3 must fall back to baseline lowering"
            );
        }

        #[test]
        fn fmax_fmin_bit0_matches_baseline_across_edge_cases() {
            let mut cases = Vec::new();
            for &a in &EDGE_F32 {
                for &b in &EDGE_F32 {
                    cases.push([a, b, 0, 0]);
                }
            }
            for (op, name) in [(0x10u32, "v_max_f32"), (0x0F, "v_min_f32")] {
                let body = [vop2(op, 0, 2, vgpr(1))];
                let base = eval_shader(0, &body, &cases);
                let fast = eval_shader(1, &body, &cases);
                for ((label_b, b_res), (label_f, f_res)) in base.iter().zip(fast.iter()) {
                    assert_eq!(label_b, label_f);
                    for (idx, (&[a, b, ..], (&g0, &g1))) in cases.iter().zip(b_res.iter().zip(f_res.iter())).enumerate() {
                        let both_zero = (a & 0x7FFF_FFFF) == 0 && (b & 0x7FFF_FFFF) == 0;
                        // A denormal source: the baseline joins equal sources' bits and may keep the
                        // denormal where the host's FMax/FMin flushes it; any float read of either
                        // result sees the same zero.
                        let denormal = |x: u32| x & 0x7F80_0000 == 0 && x & 0x7F_FFFF != 0;
                        let flush = |x: u32| if denormal(x) { x & 0x8000_0000 } else { x };
                        let zero = |x: u32| flush(x) & 0x7FFF_FFFF == 0;
                        if (denormal(a) || denormal(b)) && (flush(g0) == flush(g1) || *label_f == "warp" && zero(g0) && zero(g1)) {
                            continue;
                        }
                        if both_zero && *label_f == "warp" {
                            // DXIL FMax/FMin leaves +0 vs -0 sign unspecified when both inputs are zero;
                            // verify both results are zero.
                            assert_eq!(g1 & 0x7FFF_FFFF, 0, "warp {name} case {idx} ({a:#010x}, {b:#010x}): got {g1:#010x}");
                        } else {
                            assert!(
                                bits_match_nan_aware(g1, g0),
                                "{label_f} {name} mismatch at ({a:#010x}, {b:#010x}): fast={g1:#010x}, base={g0:#010x}"
                            );
                        }
                    }
                }
            }
        }

        #[test]
        fn legacy_mul_bit1_matches_baseline_across_edge_cases_and_constants() {
            let mut pair_cases = Vec::new();
            for &a in &EDGE_F32 {
                for &b in &EDGE_F32 {
                    pair_cases.push([a, b, 0, 0]);
                }
            }
            let dyn_body = [vop2(0x07, 0, 2, vgpr(1))];
            let base = eval_shader(0, &dyn_body, &pair_cases);
            let fast = eval_shader(2, &dyn_body, &pair_cases);
            for ((label_b, b_res), (label_f, f_res)) in base.iter().zip(fast.iter()) {
                assert_eq!(label_b, label_f);
                for (&[a, b, ..], (&g0, &g1)) in pair_cases.iter().zip(b_res.iter().zip(f_res.iter())) {
                    assert!(
                        bits_match_nan_aware(g1, g0),
                        "{label_f} dynamic legacy_mul ({a:#010x}, {b:#010x}): fast={g1:#010x}, base={g0:#010x}"
                    );
                }
            }

            let single_cases: Vec<[u32; 4]> = EDGE_F32.iter().map(|&a| [a, 0, 0, 0]).collect();
            for (cname, cbits) in [
                ("normal +2.0", 2.0f32.to_bits()),
                ("normal -0.5", (-0.5f32).to_bits()),
                ("subnormal", 0x0000_0001),
                ("zero", 0.0f32.to_bits()),
                ("inf", f32::INFINITY.to_bits()),
                ("qNaN", 0x7FC0_0000),
            ] {
                let body = [vop2(0x07, 0, 1, 0xFF), cbits];
                let base_c = eval_shader(0, &body, &single_cases);
                let fast_c = eval_shader(2, &body, &single_cases);
                for ((_, b_res), (label_f, f_res)) in base_c.iter().zip(fast_c.iter()) {
                    for (&[a, ..], (&g0, &g1)) in single_cases.iter().zip(b_res.iter().zip(f_res.iter())) {
                        assert!(
                            bits_match_nan_aware(g1, g0),
                            "{label_f} const({cname}) legacy_mul ({a:#010x}): fast={g1:#010x}, base={g0:#010x}"
                        );
                    }
                }
            }
        }

        #[test]
        fn med3_bit2_matches_baseline_for_all_permutations_and_edge_cases() {
            // The med3 fast path (bit 2) is only ever on with an NVIDIA host
            // (`resolve_host_float_bits`): on other hardware it is checked on WARP alone. AMD's
            // FMin/FMax take -0 and +0 as equal, so med3(NaN, -0, +0) gives +0 there, where the
            // console gives -0: a result of a path that never runs on AMD.
            let hardware_runs_it = super::hardware_ids().is_some_and(|(vendor, _)| vendor == 0x10DE);
            let single_cases: Vec<[u32; 4]> = EDGE_F32.iter().map(|&a| [a, 0, 0, 0]).collect();
            let configs: [(&str, u32, u32, [u32; 2]); 5] = [
                ("perm0 (v, 0, 1)", 0.0f32.to_bits(), 1.0f32.to_bits(), vop3_med3(0, vgpr(1), 128, 242)),
                ("perm1 (0, v, 1)", 0.0f32.to_bits(), 1.0f32.to_bits(), vop3_med3(0, 128, vgpr(1), 242)),
                ("perm2 (0, 1, v)", 0.0f32.to_bits(), 1.0f32.to_bits(), vop3_med3(0, 128, 242, vgpr(1))),
                ("reversed (v, 1, -1)", 1.0f32.to_bits(), (-1.0f32).to_bits(), vop3_med3(0, vgpr(1), 242, 243)),
                ("signed zeros (v, -0, +0)", 0x8000_0000, 0x0000_0000, vop3_med3(0, vgpr(1), 240, 128)),
            ];
            for (label, c1, c2, body) in configs {
                // For the signed-zeros check use v_mov_lit(-0.0) + inline +0.0 (`128`);
                // for the first four inline-constant configs, emit `vop3_med3` directly.
                let body_vec: Vec<u32> = if c1 == 0x8000_0000 {
                    let mut v = v_mov_lit(2, 0x8000_0000).to_vec();
                    v.extend_from_slice(&vop3_med3(0, vgpr(1), vgpr(2), 128));
                    v
                } else {
                    body.to_vec()
                };
                let base = eval_shader(0, &body_vec, &single_cases);
                let fast = eval_shader(4, &body_vec, &single_cases);
                let lo_bits = if f32::from_bits(c1).total_cmp(&f32::from_bits(c2)).is_le() { c1 } else { c2 };
                for ((_, b_res), (backend, f_res)) in base.iter().zip(fast.iter()) {
                    if *backend == "hardware" && !hardware_runs_it {
                        continue;
                    }
                    for (&[a, ..], (&g0, &g1)) in single_cases.iter().zip(b_res.iter().zip(f_res.iter())) {
                        if f32::from_bits(a).is_nan() {
                            if (lo_bits & 0x7FFF_FFFF) == 0 && (c2 & 0x7FFF_FFFF) == 0 && *backend == "warp" {
                                assert_eq!(g1 & 0x7FFF_FFFF, 0, "warp med3 {label} NaN input {a:#010x}: got {g1:#010x}");
                            } else {
                                // For med3(NaN, lo, hi), clamp yields lo (the non-NaN minimum), matching RDNA2.
                                assert_eq!(
                                    g1, lo_bits,
                                    "{backend} med3 {label} NaN input {a:#010x}: expected lo={lo_bits:#010x}, got {g1:#010x}"
                                );
                            }
                        } else if (g0 & 0x7FFF_FFFF) == 0
                            && (g1 & 0x7FFF_FFFF) == 0
                            && (*backend == "warp" || ((c1 & 0x7FFF_FFFF) == 0 && (c2 & 0x7FFF_FFFF) == 0))
                        {
                            // WARP's DXIL FMax/FMin and raw hardware FMin(FMax)/FMax(FMin) on (-0.0, +0.0)
                            // may differ in zero sign.
                        } else {
                            assert_eq!(
                                g1, g0,
                                "{backend} med3 {label} input {a:#010x}: fast={g1:#010x}, base={g0:#010x}"
                            );
                        }
                    }
                }
            }
        }

        #[test]
        fn all_bitmask_combinations_match_baseline_on_combined_shader() {
            // Exercises v_max_f32, v_min_f32, v_mul_legacy_f32, and med3(x, -1.0, 1.0) together.
            let body = [
                vop2(0x10, 5, 2, vgpr(1)), // v5 = max(v1, v2)
                vop2(0x0F, 6, 2, vgpr(1)), // v6 = min(v1, v2)
                vop2(0x07, 7, 6, vgpr(5)), // v7 = legacy_mul(v5, v6)
                vop3_med3(0, vgpr(7), 243, 242)[0], // v0 = med3(v7, -1.0, 1.0)
                vop3_med3(0, vgpr(7), 243, 242)[1],
            ];

            let mut cases = Vec::new();
            for &a in &EDGE_F32 {
                for &b in &EDGE_F32 {
                    cases.push([a, b, 0, 0]);
                }
            }
            let base = eval_shader(0, &body, &cases);
            for mask in 1..=7u32 {
                let fast = eval_shader(mask, &body, &cases);
                for ((_, b_res), (backend, f_res)) in base.iter().zip(fast.iter()) {
                    for (&[a, b, ..], (&g0, &g1)) in cases.iter().zip(b_res.iter().zip(f_res.iter())) {
                        // When bit 2 is set and v7 is NaN, clamp produces -1.0 while baseline returns min = -1.0 too;
                        // if WARP leaves +/-0 sign unspecified under bit 0, check magnitude for all-zero pairs.
                        let both_zero = (a & 0x7FFF_FFFF) == 0 && (b & 0x7FFF_FFFF) == 0;
                        if both_zero && *backend == "warp" && (mask & 1 != 0) {
                            assert_eq!(g1 & 0x7FFF_FFFF, 0);
                        } else if f32::from_bits(g0).is_nan() && (mask & 4 != 0) {
                            assert_eq!(g1, (-1.0f32).to_bits());
                        } else {
                            assert!(
                                bits_match_nan_aware(g1, g0),
                                "{backend} combined mask={mask} ({a:#010x}, {b:#010x}): fast={g1:#010x}, base={g0:#010x}"
                            );
                        }
                    }
                }
            }
        }

        #[test]
        fn wave32_non_nvidia_keeps_host_float_disabled_while_nvidia_enables_it() {
            assert_eq!(crate::emit::lower::resolve_host_float_bits(0b111, false), 0);
            assert_eq!(crate::emit::lower::resolve_host_float_bits(0b111, true), 0b111);
            assert_eq!(crate::emit::lower::resolve_host_float_bits(0b101, true), 0b101);

            let max_body = [vop2(0x10, 0, 2, vgpr(1))];
            let prev_wave = crate::emit::lower::TEST_HOST_WAVE32.replace(Some(true));
            let base_w32 = with_float_bits(0, || build_valu_cs(&max_body).dxil);
            let non_nv_w32 = with_float_bits(
                crate::emit::lower::resolve_host_float_bits(0b111, false),
                || build_valu_cs(&max_body).dxil,
            );
            let nv_w32 = with_float_bits(
                crate::emit::lower::resolve_host_float_bits(0b111, true),
                || build_valu_cs(&max_body).dxil,
            );
            crate::emit::lower::TEST_HOST_WAVE32.set(prev_wave);

            assert_eq!(base_w32, non_nv_w32, "wave32 non-NVIDIA must match baseline DXIL");
            assert_ne!(base_w32, nv_w32, "wave32 NVIDIA with LARP_HOST_FLOAT must emit optimized DXIL");
        }


        /// The programs the build 92 translator switches touch (float max/min and its
        /// neighbours; raw buffer reads at uniform and per-lane offsets), translated as the
        /// switches leave them: their DXIL, by name.
        fn build_92_corpus() -> Vec<(String, Vec<u8>)> {
            let mut out = Vec::new();
            let bodies: Vec<(&str, Vec<u32>)> = vec![
                ("v_max_f32", vec![vop2(0x10, 0, 2, vgpr(1))]),
                ("v_min_f32", vec![vop2(0x0F, 0, 2, vgpr(1))]),
                ("v_mul_legacy_f32", vec![vop2(0x07, 0, 2, vgpr(1))]),
                ("v_add_f32", vec![vop2(0x03, 0, 2, vgpr(1))]),
                ("med3", vop3_med3(0, vgpr(1), 128, 242).to_vec()),
                (
                    "combined",
                    vec![
                        vop2(0x10, 5, 2, vgpr(1)),
                        vop2(0x0F, 6, 2, vgpr(1)),
                        vop2(0x07, 7, 6, vgpr(5)),
                        vop3_med3(0, vgpr(7), 243, 242)[0],
                        vop3_med3(0, vgpr(7), 243, 242)[1],
                    ],
                ),
            ];
            for (name, body) in bodies {
                out.push((name.to_owned(), build_valu_cs(&body).dxil));
            }
            for (op, n) in [(0x08u8, 1u8), (0x0a, 4), (0x0c, 16)] {
                for (kind, k) in [(ResourceType::Srv, "srv"), (ResourceType::Cbv, "cbv")] {
                    out.push((format!("s_buffer_load x{n} {k}"), build_sbuffer_load_cs(op, n, kind).0.dxil));
                }
                out.push((format!("s_buffer_load x{n} heap"), build_heap_sbuffer_load_cs(op, n).0.dxil));
            }
            out
        }

        /// One number for [`build_92_corpus`] (std's SipHash with its fixed keys).
        fn corpus_digest(corpus: &[(String, Vec<u8>)]) -> u64 {
            use std::hash::{Hash, Hasher};
            let mut h = std::collections::hash_map::DefaultHasher::new();
            for (name, dxil) in corpus {
                name.hash(&mut h);
                dxil.hash(&mut h);
            }
            h.finish()
        }

        /// Prints [`build_92_corpus`]'s digest; run in build 91's tree and here to compare
        /// (`cargo test -p csr-translator --lib build_92_corpus_digest -- --ignored --nocapture`).
        #[test]
        #[ignore]
        fn build_92_corpus_digest() {
            let corpus = with_float_bits(0, build_92_corpus);
            for (name, dxil) in &corpus {
                println!("corpus {name}: {} bytes", dxil.len());
            }
            println!("BUILD92_CORPUS_DIGEST {:#018x}", corpus_digest(&corpus));
        }

        /// [`corpus_digest`] of [`build_92_corpus`] in build 91's tree (picks91, 7f17959982, with
        /// this corpus pasted in; `build_92_corpus_digest`).
        const BUILD91_CORPUS_DIGEST: u64 = 0x5de9_7cc5_ea07_21bd;

        /// Build 92's translator switches all said off (`LARP_RDNA_FLOAT_MINMAX`,
        /// `LARP_SHADER_UNIFORM_LOADS`, `LARP_MESH_WAVE32`) translate exactly as they come out
        /// unset on a host that is not RDNA 4 (the default), and the corpus's digest is build
        /// 91's (`BUILD91_CORPUS_DIGEST`, from build 91's tree at 7f17959982 with this corpus).
        #[test]
        fn build_92_switches_off_translate_as_build_91() {
            let off = || {
                let was = (
                    crate::emit::lower::set_test_rdna_float_minmax(Some(false)),
                    crate::emit::TEST_UNIFORM_LOADS.replace(Some(false)),
                    lower::TEST_MESH_WAVE32.replace(Some(false)),
                );
                let corpus = with_float_bits(0, build_92_corpus);
                crate::emit::lower::set_test_rdna_float_minmax(was.0);
                crate::emit::TEST_UNIFORM_LOADS.set(was.1);
                lower::TEST_MESH_WAVE32.set(was.2);
                corpus
            };
            let off = off();
            let unset = with_float_bits(0, build_92_corpus);
            assert_eq!(off, unset, "the switches unset are the switches off");
            assert_eq!(corpus_digest(&off), BUILD91_CORPUS_DIGEST, "build 91's translation");
        }

        struct ResetRdnaMinMax(Option<bool>);
        impl Drop for ResetRdnaMinMax {
            fn drop(&mut self) {
                crate::emit::lower::set_test_rdna_float_minmax(self.0);
            }
        }

        /// `f` with [`crate::emit::lower::rdna_float_minmax`] said `on` (`LARP_RDNA_FLOAT_MINMAX`
        /// on an RDNA host), and the NVIDIA forms off.
        fn with_rdna_minmax<R>(on: bool, f: impl FnOnce() -> R) -> R {
            let prev = crate::emit::lower::set_test_rdna_float_minmax(Some(on));
            let _guard = ResetRdnaMinMax(prev);
            with_float_bits(0, f)
        }

        #[test]
        fn rdna_float_minmax_parses_on_only() {
            use crate::emit::lower::parse_rdna_float_minmax as parse;
            assert!(!parse(None));
            assert!(!parse(Some("0")));
            assert!(!parse(Some("off")));
            assert!(!parse(Some("2")));
            assert!(parse(Some("1")));
            assert!(parse(Some(" On ")));
            assert!(parse(Some("true")));
        }

        /// Off, the translation is the one before build 92 (the two-zeros test); on, a
        /// `v_max_f32`/`v_min_f32` is the plain FMax/FMin (the NVIDIA form's DXIL), and nothing
        /// else changes.
        #[test]
        fn rdna_float_minmax_changes_only_max_and_min() {
            for op in [0x10u32, 0x0F] {
                let body = [vop2(op, 0, 2, vgpr(1))];
                let base = with_float_bits(0, || {
                    let prev = crate::emit::lower::set_test_rdna_float_minmax(Some(false));
                    let _g = ResetRdnaMinMax(prev);
                    build_valu_cs(&body).dxil
                });
                let off = with_rdna_minmax(false, || build_valu_cs(&body).dxil);
                let on = with_rdna_minmax(true, || build_valu_cs(&body).dxil);
                let nvidia = with_float_bits(1, || build_valu_cs(&body).dxil);
                assert_eq!(base, off, "off must keep the two-zeros test");
                assert_ne!(off, on, "on must drop the two-zeros test");
                assert_eq!(on, nvidia, "on must be the plain FMax/FMin");
                assert!(on.len() < off.len());
            }
            // legacy multiply, med3 and an add: unchanged.
            let others: [Vec<u32>; 3] = [
                vec![vop2(0x07, 0, 2, vgpr(1))],
                vop3_med3(0, vgpr(1), 128, 242).to_vec(),
                vec![vop2(0x03, 0, 2, vgpr(1))],
            ];
            for body in others {
                assert_eq!(
                    with_rdna_minmax(false, || build_valu_cs(&body).dxil),
                    with_rdna_minmax(true, || build_valu_cs(&body).dxil),
                    "{body:x?}"
                );
            }
        }

        /// On the AMD card the tests run on (an RX 6700 XT, gfx1031, here), the plain FMax/FMin
        /// gives the console's results for every pair of edge values: -0 below +0, a NaN gives
        /// the other source. A denormal pair may come out flushed (the old form joined the
        /// bits); WARP's FMax/FMin leaves the zero's sign open, so it is checked on magnitude.
        #[test]
        fn rdna_float_minmax_matches_baseline_on_amd_hardware() {
            let mut cases = Vec::new();
            for &a in &EDGE_F32 {
                for &b in &EDGE_F32 {
                    cases.push([a, b, 0, 0]);
                }
            }
            for (op, name) in [(0x10u32, "v_max_f32"), (0x0F, "v_min_f32")] {
                let body = [vop2(op, 0, 2, vgpr(1))];
                let base_shader = with_rdna_minmax(false, || build_valu_cs(&body));
                let fast_shader = with_rdna_minmax(true, || build_valu_cs(&body));
                let mut base: Vec<(String, u32)> = Vec::new();
                run_cases(&base_shader, &cases, |label, _, got| base.push((label.to_string(), got)));
                let mut fast: Vec<(String, u32)> = Vec::new();
                run_cases(&fast_shader, &cases, |label, _, got| fast.push((label.to_string(), got)));
                assert_eq!(base.len(), fast.len());
                let denormal = |x: u32| x & 0x7F80_0000 == 0 && x & 0x7F_FFFF != 0;
                let flush = |x: u32| if denormal(x) { x & 0x8000_0000 } else { x };
                for (i, ((label, g0), (_, g1))) in base.iter().zip(&fast).enumerate() {
                    let [a, b, ..] = cases[i % cases.len()];
                    if (denormal(a) || denormal(b)) && flush(*g0) & 0x7FFF_FFFF == flush(*g1) & 0x7FFF_FFFF {
                        continue;
                    }
                    if label == "warp" && (a | b) & 0x7FFF_FFFF == 0 {
                        assert_eq!(g1 & 0x7FFF_FFFF, 0, "warp {name} ({a:#010x}, {b:#010x})");
                        continue;
                    }
                    assert!(
                        bits_match_nan_aware(*g1, *g0),
                        "{label} {name} ({a:#010x}, {b:#010x}): native={g1:#010x}, exact={g0:#010x}"
                    );
                }
            }
        }
    }

    const VCC_LO: u32 = 106;
    const EXEC_LO: u32 = 126;
    /// VOPC `v_cmp_eq_u32 vcc_lo, k, v0` (`k` an inline constant 0..=64; v0: the thread's id).
    const fn v_cmp_eq_v0(k: u32) -> u32 {
        0x7C00_0000 | 0xC2 << 17 | (128 + k)
    }
    /// SOP1 `s_and_saveexec_b32 s<sdst>, vcc_lo`.
    const fn s_and_saveexec_vcc(sdst: u32) -> u32 {
        0xBE80_0000 | sdst << 16 | 0x3C << 8 | VCC_LO
    }
    /// SOP2 `s_or_b32 exec_lo, exec_lo, s<s>`.
    const fn s_or_exec(s: u32) -> u32 {
        0x8000_0000 | 0x10 << 23 | EXEC_LO << 16 | s << 8 | EXEC_LO
    }
    /// SOPP `s_cbranch_execz` `skip` dwords ahead of the next instruction.
    const fn s_cbranch_execz(skip: u32) -> u32 {
        0xBF80_0000 | 8 << 16 | skip
    }

    /// SOPP `s_barrier`.
    const S_BARRIER: u32 = 0xBF8A_0000;
    /// SOP1 `s_and_saveexec_b64 s[sdst:sdst+1], vcc`.
    const fn s_and_saveexec_vcc64(sdst: u32) -> u32 {
        0xBE80_0000 | sdst << 16 | 0x24 << 8 | VCC_LO
    }
    /// SOP2 `s_or_b64 exec, exec, s[s:s+1]`.
    const fn s_or_exec64(s: u32) -> u32 {
        0x8000_0000 | 0x11 << 23 | EXEC_LO << 16 | s << 8 | EXEC_LO
    }

    #[test]
    fn entry_barrier_then_scalar_join_is_not_a_loop() {
        // The first EXECZ guards only a barrier. Its appended meeting block jumps
        // back in storage order, not in control flow. The second guards an SGPR.
        let words = [v_cmp_eq_v0(0), s_and_saveexec_vcc64(20), s_cbranch_execz(1),
            S_BARRIER, s_or_exec64(20), s_mov_b32(16, 129), v_cmp_eq_v0(32),
            s_and_saveexec_vcc64(20), s_cbranch_execz(1), s_mov_b32(16, 130),
            s_or_exec64(20), vop1(1, 0, 16)];
        let code = words.iter().copied().chain([S_ENDPGM]).flat_map(u32::to_le_bytes).collect::<Vec<_>>();
        let p = ir::build(&code, true, 8).unwrap();
        let mut rewritten = ir::reconverge_entry_barrier(&p).unwrap();
        let st = structure::structure(&rewritten).unwrap();
        let wide = lower::escaping_execz_branches(&rewritten, &st);
        assert_eq!(wide.len(), 1);
        assert!(!lower::unsafe_scalar_widening(&rewritten, &wide));
        // A real back edge to the entry must still fail closed.
        let end = rewritten.blocks.iter_mut().find(|b| b.exit == ir::Exit::End).unwrap();
        end.exit = ir::Exit::Jump(0);
        assert!(lower::unsafe_scalar_widening(&rewritten, &wide));
        for wave32 in [true, false] {
            let was = lower::TEST_HOST_WAVE32.replace(Some(wave32));
            build_cs_with(&words, false, [128, 1, 1], true, true);
            lower::TEST_HOST_WAVE32.set(was);
        }
    }

    #[test]
    fn non_entry_scalar_join_cannot_widen_over_a_group_barrier() {
        // The first (scalar) branch puts the EXECZ in a non-entry block. The
        // scalar is live at the join; only the fallthrough arm has the barrier.
        let words = [s_mov_b32(16, 129), 0xbf06_8000, 0xbf84_0001, vop1(1, 2, 128),
            v_cmp_eq_v0(0), s_and_saveexec_vcc64(20), s_cbranch_execz(2),
            s_mov_b32(16, 130), S_BARRIER, s_or_exec64(20), vop1(1, 5, 16), S_ENDPGM];
        let native = NativeProgram { stage: HwStage::Cs, wave64: true, vgprs: 8, layout: vec![], used: vec![],
            io: StageIo::Cs(ComputeIo { threads: [128, 1, 1], rsrc2: 1 << 15 }),
            code: words.into_iter().flat_map(u32::to_le_bytes).collect() };
        let p = ir::build(&native.code, true, 8).unwrap();
        assert!(ir::reconverge_entry_barrier(&p).is_none());
        let st = structure::structure(&p).unwrap();
        let wide = lower::escaping_execz_branches(&p, &st);
        assert_eq!(wide.len(), 1);
        assert!(!wide.contains(&0));
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).unwrap();
        let io = io::raise(&p, &native).unwrap();
        let c = crate::dxbc::Container { digest: [0; 16], version: (0, 0), size: 0, parts: Vec::new(), raw: &[] };
        for host_wave32 in [true, false] {
            let was = lower::TEST_HOST_WAVE32.replace(Some(host_wave32));
            let result = super::super::emit(&c, &native, &p, &st, &io, &res);
            lower::TEST_HOST_WAVE32.set(was);
            assert!(matches!(result, Err(crate::ShaderError::Unsupported { what: "a wave-wide EXECZ branch can bypass a group barrier", .. })), "host_wave32={host_wave32}: {:?}", result.err());
        }
    }

    #[test]
    fn single_guard_scalar_and_barrier_preserve_both_wave_decisions() {
        let body = [
            s_mov_b32(16, 129), v_cmp_eq_v0(32), s_and_saveexec_vcc64(20), s_cbranch_execz(2),
            s_mov_b32(16, 130), S_BARRIER, s_or_exec64(20), vop1(1, 0, 16),
        ];
        // Both the original guard and the retest after the unconditional
        // meeting must be wide. Neither is an independent scalar join now.
        for host_wave32 in [true, false] {
            let (_, widened) = translated(&body, 128, true, host_wave32);
            assert_eq!(widened, 2, "host_wave32={host_wave32}");
        }
    }

    /// The heap handles (`(sampler, nonuniform)`) that translating `body` (a wave64 program
    /// with `wave64`) in a group of `threads` as `emit` does makes, and how many branches it
    /// took wave-wide. `host_wave32`: on a host whose widest wave is 32 lanes.
    fn translated(body: &[u32], threads: u32, wave64: bool, host_wave32: bool) -> (Vec<(bool, bool)>, usize) {
        super::super::shader::HEAP_HANDLES.with(|h| h.borrow_mut().clear());
        super::super::WIDENED.set(0);
        let was = lower::TEST_HOST_WAVE32.replace(Some(host_wave32));
        build_cs_with(body, false, [threads, 1, 1], wave64, true);
        lower::TEST_HOST_WAVE32.set(was);
        let handles = super::super::shader::HEAP_HANDLES.with(|h| h.take());
        assert!(!handles.is_empty(), "no heap handle made");
        (handles, super::super::WIDENED.get())
    }

    /// [`translated`] for a wave32 program in a group of 32 threads.
    fn handles_of(body: &[u32]) -> (Vec<(bool, bool)>, usize) {
        translated(body, 32, false, false)
    }

    fn all_uniform(handles: &[(bool, bool)]) -> bool {
        handles.iter().all(|&(_, nonuniform)| !nonuniform)
    }

    fn all_non_uniform(handles: &[(bool, bool)]) -> bool {
        handles.iter().all(|&(_, nonuniform)| nonuniform)
    }

    /// A descriptor loaded again in a region that lanes skip on their own (`s_and_saveexec`
    /// of a per-lane compare, `s_cbranch_execz`), used after the join: a phi of two edges,
    /// the skip's and the region's.
    fn per_lane_skip() -> Vec<u32> {
        let mut body = vec![v_cmp_eq_v0(0), s_and_saveexec_vcc(20), s_cbranch_execz(2)];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.push(s_or_exec(20));
        body
    }

    /// [`per_lane_skip`] in wave64 form (`s_and_saveexec_b64`, `s_or_b64 exec`).
    fn per_lane_skip64() -> Vec<u32> {
        let mut body = vec![v_cmp_eq_v0(0), s_and_saveexec_vcc64(20), s_cbranch_execz(2)];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.push(s_or_exec64(20));
        body
    }

    /// [`per_lane_skip`]: the descriptor phi joins the skip's edge and the region's. On the
    /// console the region's scalar load runs once for the wave; the lowering asks for the skip
    /// to be the wave's, the retry takes that one branch wave-wide, and the joined descriptor
    /// is the wave's one, a uniform handle.
    #[test]
    fn a_descriptor_joined_from_two_edges_after_a_per_lane_skip_takes_the_skip_wave_wide() {
        let (handles, widened) = handles_of(&per_lane_skip());
        assert_eq!(widened, 1, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// Per-lane skips one inside the other, each loading the descriptor: both taken
    /// wave-wide, uniform.
    #[test]
    fn a_descriptor_joined_after_nested_per_lane_skips_takes_both_wave_wide() {
        let mut body = vec![v_cmp_eq_v0(0), s_and_saveexec_vcc(20), s_cbranch_execz(8)];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.extend([v_cmp_eq_v0(1), s_and_saveexec_vcc(21), s_cbranch_execz(2)]);
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.extend([s_or_exec(21), s_or_exec(20)]);
        let (handles, widened) = handles_of(&body);
        assert_eq!(widened, 2, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// A wave32 program on a wave32 host in a group of one wave: the console wave is the
    /// host's, the skip is taken wave-wide.
    #[test]
    fn a_wave32_join_on_a_wave32_host_takes_the_skip_wave_wide() {
        let (handles, widened) = translated(&per_lane_skip(), 32, false, true);
        assert_eq!(widened, 1, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// A wave64 program on a host of 64-lane waves in a group of one wave: the console wave is
    /// the host's, the skip is taken wave-wide.
    #[test]
    fn a_wave64_join_on_a_wave64_host_takes_the_skip_wave_wide() {
        let (handles, widened) = translated(&per_lane_skip64(), 64, true, false);
        assert_eq!(widened, 1, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// The same joins in groups of several console waves (four of 32 lanes, on either host;
    /// two of 64 on a wave64 host): each wave would take the skip on its own, so it is not
    /// taken wave-wide. Each lane keeps its own descriptor (non-uniform), nothing is asked of
    /// the retry, and the program is still translated.
    #[test]
    fn a_join_in_a_group_of_several_waves_falls_back_to_non_uniform() {
        for (body, threads, wave64, host_wave32) in [
            (per_lane_skip(), 128, false, true),
            (per_lane_skip(), 128, false, false),
            (per_lane_skip64(), 128, true, false),
        ] {
            let (handles, widened) = translated(&body, threads, wave64, host_wave32);
            let case = format!("{threads} threads, wave64 {wave64}, wave32 host {host_wave32}");
            assert_eq!(widened, 0, "{case}: {handles:?}");
            assert!(all_non_uniform(&handles), "{case}: {handles:?}");
        }
    }

    /// [`per_lane_skip`] with a group barrier (`s_barrier`) in the skipped region, in a group of
    /// four waves: taking the skip wave-wide would leave the barrier to the waves with a lane
    /// in the region, and the group would wait for the others forever. Not widened: each
    /// lane's own descriptor, non-uniform, and still a translation.
    #[test]
    fn a_join_after_a_skip_holding_a_group_barrier_in_several_waves_falls_back_to_non_uniform() {
        let mut body = vec![v_cmp_eq_v0(0), s_and_saveexec_vcc(20), s_cbranch_execz(3)];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.extend([S_BARRIER, s_or_exec(20)]);
        for host_wave32 in [true, false] {
            let (handles, widened) = translated(&body, 128, false, host_wave32);
            assert_eq!(widened, 0, "wave32 host {host_wave32}: {handles:?}");
            assert!(all_non_uniform(&handles), "wave32 host {host_wave32}: {handles:?}");
        }
    }

    /// A panic inside [`lower::with_split_joins`] (caught, as a compile worker does) leaves the
    /// setting it found: the next program on the thread is widened again, and inside an outer
    /// `with_split_joins` it stays per-lane.
    #[test]
    fn a_panic_inside_with_split_joins_restores_the_setting_before() {
        let caught = std::panic::catch_unwind(|| lower::with_split_joins(|| panic!("a lowering that panics")));
        assert!(caught.is_err());
        let (handles, widened) = handles_of(&per_lane_skip());
        assert_eq!(widened, 1, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
        lower::with_split_joins(|| {
            let caught = std::panic::catch_unwind(|| lower::with_split_joins(|| panic!("a lowering that panics")));
            assert!(caught.is_err());
            let (handles, widened) = handles_of(&per_lane_skip());
            assert_eq!(widened, 0, "{handles:?}");
            assert!(all_non_uniform(&handles), "{handles:?}");
        });
    }

    /// A console mesh program of one wave of 32 lanes with a raw buffer view in its table (user
    /// data 0, so `s8` after the 8 system SGPRs: [`HwStage::user_sgpr`]): `s[12:15]` holds the
    /// view's descriptor, the lane's number is in `v0`, then `body` runs and every lane stores
    /// `v0` through `s[12:15]`. It exports nothing. Translated as `emit` does, and validated
    /// where `dxil.dll` is. The heap handles it made.
    fn mesh_handles_of(body: &[u32]) -> Vec<(bool, bool)> {
        let shader = mesh_shader_of(body);
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        let handles = super::super::shader::HEAP_HANDLES.with(|h| h.take());
        assert!(!handles.is_empty(), "no heap handle made");
        handles
    }

    /// [`mesh_handles_of`]'s program, translated (not validated); its heap handles are left in
    /// `HEAP_HANDLES`.
    fn mesh_shader_of(body: &[u32]) -> HostShader {
        let mut words = vec![s_mov_b32(9, 0x80)];
        words.extend_from_slice(&s_load_dwordx4(12, 8));
        // v_mbcnt_lo_u32_b32 v0, -1, 0
        words.extend([0xD765_0000, 193 | 128 << 9]);
        words.extend_from_slice(body);
        words.extend_from_slice(&buffer_store_dword(0, 12, 0));
        words.push(S_ENDPGM);
        let native = NativeProgram {
            stage: HwStage::Ms,
            wave64: false,
            vgprs: 8,
            layout: vec![RootParam {
                root: RootType::Table,
                table_offset_dwords: 0,
                sgprs: 1,
                base_register: 0,
                user_data: 0,
                slot: 0,
            }],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 0,
                slot: 0,
            }],
            io: StageIo::Ms(crate::native::MeshIo {
                outputs: Vec::new(),
                clip_cntl: 0,
                threads: 32,
                max_vertices: 3,
                max_primitives: 1,
                topology: 2,
                lds_bytes: 0,
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let c = crate::dxbc::Container { digest: [0; 16], version: (0, 0), size: 0, parts: Vec::new(), raw: &[] };
        super::super::shader::HEAP_HANDLES.with(|h| h.borrow_mut().clear());
        super::super::WIDENED.set(0);
        let shader = super::super::emit(&c, &native, &p, &st, &io, &res).expect("emit");
        assert_eq!(shader.stage, HwStage::Ms);
        assert_eq!(super::super::WIDENED.get(), 0, "a mesh program is not widened");
        shader
    }

    /// `LARP_MESH_WAVE32` (build 92, RDNA 4 by default): off (and as a non-RDNA 4 host takes
    /// it), the mesh program is the one before; on, it declares a wave size. Note: DXC's
    /// validator refuses `WaveSize` outside compute (and node) programs, so the on form is off
    /// the DXIL spec; jaxe ships it on RDNA 4, whose driver takes it (the layer does not run the
    /// validator at run time). This test records that refusal where `dxil.dll` is.
    #[test]
    fn mesh_wave32_declares_a_wave_size_only_when_on() {
        let with = |on: Option<bool>| {
            let was = lower::TEST_MESH_WAVE32.replace(on);
            let dxil = mesh_shader_of(&[]).dxil;
            super::super::shader::HEAP_HANDLES.with(|h| h.take());
            lower::TEST_MESH_WAVE32.set(was);
            dxil
        };
        let (default, off, on) = (with(None), with(Some(false)), with(Some(true)));
        assert_eq!(default, off, "unset on a host that is not RDNA 4: as before");
        assert_ne!(off, on);
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            v.validate(&mut off.clone()).expect("the off form validates");
            let refused = v.validate(&mut on.clone()).err().map(|e| e.to_string()).unwrap_or_default();
            assert!(
                refused.is_empty() || refused.contains("WaveSize only allowed on compute"),
                "{refused}"
            );
        }
    }

    /// [`per_lane_skip`] in a mesh program (the descriptor `s[12:15]`, loaded again in the
    /// region from the table at `s[8:9]`): only compute programs take a skip wave-wide, so each
    /// lane keeps its own descriptor (non-uniform) and the mesh program still translates.
    #[test]
    fn a_descriptor_joined_after_a_per_lane_skip_in_a_mesh_program_is_non_uniform() {
        let mut body = vec![v_cmp_eq_v0(0), s_and_saveexec_vcc(20), s_cbranch_execz(2)];
        body.extend_from_slice(&s_load_dwordx4(12, 8));
        body.push(s_or_exec(20));
        let handles = mesh_handles_of(&body);
        assert!(all_non_uniform(&handles), "{handles:?}");
    }

    /// The control for [`a_descriptor_joined_after_a_per_lane_skip_in_a_mesh_program_is_non_uniform`]:
    /// the same mesh program without the skip makes a uniform handle.
    #[test]
    fn a_descriptor_loaded_once_in_a_mesh_program_is_uniform() {
        let handles = mesh_handles_of(&[]);
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// A wave64 program on a wave32 host, in a group of one console wave and of two: each
    /// console wave is two host waves, and such programs go through the forms of their own
    /// (`emit_forms`), so the skip is not taken wave-wide. Each lane keeps its own descriptor
    /// (non-uniform), nothing is asked of the retry, and the program is still translated.
    #[test]
    fn a_wave64_join_split_across_wave32_halves_falls_back_to_non_uniform() {
        for threads in [64, 128] {
            let (handles, widened) = translated(&per_lane_skip64(), threads, true, true);
            assert_eq!(widened, 0, "{threads} threads: {handles:?}");
            assert!(all_non_uniform(&handles), "{threads} threads: {handles:?}");
        }
    }

    /// [`per_lane_skip`] where the skip is not taken wave-wide (the form after the retry
    /// failed): each lane's own descriptor, a non-uniform handle, and still a translation.
    #[test]
    fn a_descriptor_joined_after_a_skip_left_per_lane_falls_back_to_non_uniform() {
        let (handles, widened) = lower::with_split_joins(|| handles_of(&per_lane_skip()));
        assert_eq!(widened, 0, "{handles:?}");
        assert!(all_non_uniform(&handles), "{handles:?}");
    }

    /// The same join after a branch on SCC of a scalar compare: the whole wave goes one way;
    /// uniform, nothing asked.
    #[test]
    fn a_descriptor_joined_after_a_scalar_branch_stays_uniform() {
        let mut body = vec![
            // s_cmp_eq_u32 s0, 0
            0xBF00_0000 | 0x06 << 16 | 128 << 8,
            // s_cbranch_scc0 over the load
            0xBF80_0000 | 4 << 16 | 2,
        ];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        let (handles, widened) = handles_of(&body);
        assert_eq!(widened, 0, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// [`per_lane_skip`] with another scalar the region writes (`s12`) read past the join: with
    /// the skip the wave's, every lane holds the wave's `s12` as on the console; uniform.
    #[test]
    fn a_descriptor_joined_beside_another_escaping_scalar_is_uniform_once_the_skip_is_the_waves() {
        let mut body = vec![s_mov_b32(12, 128), v_cmp_eq_v0(0), s_and_saveexec_vcc(20), s_cbranch_execz(3)];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.extend([s_mov_b32(12, 133), s_or_exec(20), vop1(0x001, 0, sgpr(12))]);
        let (handles, widened) = handles_of(&body);
        assert_eq!(widened, 1, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// [`per_lane_skip`] taken by `s_cbranch_execnz` (the region runs only when no lane is left
    /// in the mask): wave-wide too, uniform.
    #[test]
    fn a_descriptor_joined_after_an_execnz_skip_is_uniform_once_the_skip_is_the_waves() {
        let mut body = vec![v_cmp_eq_v0(0), s_and_saveexec_vcc(20), 0xBF80_0000 | 9 << 16 | 2];
        body.extend_from_slice(&s_load_dwordx4(8, 4));
        body.push(s_or_exec(20));
        let (handles, widened) = handles_of(&body);
        assert_eq!(widened, 1, "{handles:?}");
        assert!(all_uniform(&handles), "{handles:?}");
    }

    /// A one-group console compute program of 32 threads (wave32) with two raw buffer views in
    /// its table, at table bytes 0 and 32 (`s4` the table, `s0..s3` root constants): `s[8:11]`
    /// holds the first view's descriptor, then `body` runs. Translated as `emit` does, and
    /// validated where `dxil.dll` is.
    fn build_two_view_cs(body: &[u32]) -> HostShader {
        let mut words = vec![s_mov_b32(5, 0x80)];
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(body);
        words.push(S_ENDPGM);
        let used = |at: u32| UsedResource {
            kind: ResourceType::Uav,
            root: RootType::Table,
            table_offset_dwords: at,
            lower_bound: at / 8,
            stride: 0,
            dwords: 4,
            user_data: 4,
            slot: 1,
        };
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 8,
            layout: vec![
                RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
                RootParam { root: RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
            ],
            used: vec![used(0), used(8)],
            io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [32, 1, 1] }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        // (as `emit` translates it, its retries included)
        let c = crate::dxbc::Container { digest: [0; 16], version: (0, 0), size: 0, parts: Vec::new(), raw: &[] };
        let shader = super::super::emit(&c, &native, &p, &st, &io, &res).expect("emit");
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        shader
    }

    /// A device as [`device`] makes it, with the debug layer and GPU-based validation on when
    /// `LARP_TEST_GBV` is set: then an error if either cannot be turned on or the device has no
    /// info queue (no debug layer on it), rather than a device without them.
    fn checked_device(warp: bool) -> Result<Host, String> {
        let gbv = std::env::var_os("LARP_TEST_GBV").is_some();
        if gbv {
            // SAFETY: a plain D3D12 call with a valid out pointer, before any device is made.
            unsafe {
                let mut debug: Option<ID3D12Debug1> = None;
                D3D12GetDebugInterface(&mut debug)
                    .map_err(|e| format!("LARP_TEST_GBV: no debug interface: {}", e.message()))?;
                let d = debug.ok_or("LARP_TEST_GBV: no ID3D12Debug1 for GPU-based validation")?;
                d.EnableDebugLayer();
                d.SetEnableGPUBasedValidation(true);
            }
        }
        let host = device(warp)?;
        if gbv {
            host.device
                .cast::<ID3D12InfoQueue>()
                .map_err(|e| format!("LARP_TEST_GBV: the device has no info queue: {}", e.message()))?;
        }
        Ok(host)
    }

    /// Forgets the debug layer's stored messages on `host`'s device.
    fn clear_debug_messages(host: &Host) {
        if let Ok(queue) = host.device.cast::<ID3D12InfoQueue>() {
            // SAFETY: a plain call on a live info queue.
            unsafe { queue.ClearStoredMessages() };
        }
    }

    /// The debug layer's stored messages on `host`'s device (none without it), each with its
    /// severity (`D3D12_MESSAGE_SEVERITY`: 0 corruption, 1 error, 2 warning, 3 info, 4 message).
    /// An error if the device has no info queue (no debug layer).
    fn debug_messages(host: &Host) -> Result<Vec<(i32, String)>, String> {
        let queue = host.device.cast::<ID3D12InfoQueue>().map_err(|e| format!("no info queue: {}", e.message()))?;
        let mut out = Vec::new();
        // SAFETY: the message is read into a buffer of the length the queue reports.
        unsafe {
            for i in 0..queue.GetNumStoredMessages() {
                let mut len = 0usize;
                let _ = queue.GetMessage(i, None, &mut len);
                let mut buffer = vec![0u64; len.div_ceil(8)];
                let m = buffer.as_mut_ptr().cast::<D3D12_MESSAGE>();
                if queue.GetMessage(i, Some(m), &mut len).is_ok() {
                    let m = &*m;
                    let b = std::slice::from_raw_parts(m.pDescription, m.DescriptionByteLength.saturating_sub(1));
                    out.push((m.Severity.0, String::from_utf8_lossy(b).into_owned()));
                }
            }
        }
        Ok(out)
    }

    /// Runs `shader` (from [`build_two_view_cs`]) as one group of 32 threads on `host`, the
    /// table's first view the raw buffer view of bytes 0..256 of a buffer (heap slot 0), the
    /// second that of bytes 256..512 (slot 1); the table's list (t252) names them. The buffer's
    /// 128 dwords after the run.
    fn run_two_views(host: &Host, shader: &HostShader) -> Result<Vec<u32>, String> {
        let (root, pso) = host.compute_pipeline(shader)?;
        let device = &host.device;
        // SAFETY: D3D12 calls on live objects with valid descriptions; the list's resources
        // outlive its execution (waited for below).
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .map_err(|e| e.to_string())?;
            let alloc: ID3D12CommandAllocator =
                device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(|e| e.to_string())?;
            let list: ID3D12GraphicsCommandList =
                device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).map_err(|e| e.to_string())?;
            let target = buffer(device, 512, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let zeros = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let back = buffer(device, 512, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);
            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: 2,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            // (the root signature indexes the sampler heap too: one must be bound)
            let samplers: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER,
                    NumDescriptors: 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();
            for k in 0..2u64 {
                let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_UAV {
                            FirstElement: 64 * k,
                            NumElements: 64,
                            Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                            ..Default::default()
                        },
                    },
                };
                let at = D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + k as usize * step };
                device.CreateUnorderedAccessView(&target, None, Some(&uav), at);
            }
            // the table's list: the descriptor at table byte b is the view at the slot in dword b / 32
            let lists = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let mut p = std::ptr::null_mut();
            lists.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, 256);
            p.cast::<u32>().add(1).write(1);
            lists.Unmap(0, None);
            list.SetDescriptorHeaps(&[Some(heap.clone()), Some(samplers.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pso);
            let mut views: Vec<(u8, u8)> = shader
                .root_cbvs
                .iter()
                .map(|&r| (r, 0))
                .chain(shader.root_srvs.iter().map(|&r| (r, 1)))
                .chain(shader.root_uavs.iter().map(|&r| (r, 2)))
                .collect();
            views.sort_unstable();
            views.dedup();
            let zero_va = zeros.GetGPUVirtualAddress();
            let mut scratch = Vec::new();
            for (k, &(slot, kind)) in views.iter().enumerate() {
                let param = 1 + k as u32;
                match kind {
                    0 => list.SetComputeRootConstantBufferView(param, zero_va),
                    1 if slot == super::super::SLOT_TABLES => list.SetComputeRootShaderResourceView(param, lists.GetGPUVirtualAddress()),
                    1 => list.SetComputeRootShaderResourceView(param, zero_va),
                    _ => {
                        let b = buffer(device, 1 << 16, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                        list.SetComputeRootUnorderedAccessView(param, b.GetGPUVirtualAddress());
                        scratch.push(b);
                    }
                }
            }
            let dwords = shader.user_data_dwords().max(1) as usize;
            let mut ud = vec![0u32; dwords];
            for u in &shader.user_data {
                ud[u.index as usize] = match (u.root, u.slot) {
                    (RootType::Constants, 0) | (RootType::Table, 1) => 0,
                    (RootType::Other(crate::emit::USER_ZERO), 0) => 0,
                    other => return Err(format!("unexpected user data {other:?}")),
                };
            }
            list.SetComputeRoot32BitConstants(0, ud.len() as u32, ud.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);
            list.ResourceBarrier(&[transition(&target, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            list.CopyBufferRegion(&back, 0, &target, 0, 512);
            list.Close().map_err(|e| e.to_string())?;
            queue.ExecuteCommandLists(&[Some(list.cast().map_err(|e| e.to_string())?)]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| e.to_string())?;
            queue.Signal(&fence, 1).map_err(|e| e.to_string())?;
            let start = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 {
                if let Err(e) = device.GetDeviceRemovedReason() {
                    return Err(format!("device removed: {e}"));
                }
                if start.elapsed().as_secs() > 60 {
                    return Err("the dispatch did not complete".to_owned());
                }
                std::thread::yield_now();
            }
            let mut p = std::ptr::null_mut();
            back.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            let out = std::slice::from_raw_parts(p.cast::<u32>(), 128).to_vec();
            back.Unmap(0, None);
            Ok(out)
        }
    }

    /// Lanes 0..7 of a wave of 32 load the table's second descriptor in a region the others
    /// skip (`s_and_saveexec` of `v_cmp_gt_u32 8, v0`, `s_cbranch_execz`), and after the join
    /// every lane stores 1 at byte `4 * (lane + 1)` through `s[8:11]`. On the console the
    /// region's scalar load runs once for the wave, so every lane stores through the second
    /// view. Per backend (hardware, WARP): the view each lane stored through. With
    /// `LARP_TEST_GBV` (the debug layer and GPU-based validation) the hardware backend must run
    /// and the debug layer must report no corruption, error or warning; WARP may refuse the
    /// console's wave size.
    #[test]
    fn lanes_that_skipped_a_region_store_through_the_descriptor_it_loaded() {
        let gbv = std::env::var_os("LARP_TEST_GBV").is_some();
        const VCC_LO: u32 = 106;
        const EXEC_LO: u32 = 126;
        let body = [
            // v_cmp_gt_u32 vcc_lo, 8, v0
            0x7C00_0000 | 0xC4 << 17 | (128 + 8),
            // s_mov_b32 s13, 32
            s_mov_b32(13, 128 + 32),
            // s_and_saveexec_b32 s20, vcc_lo
            0xBE80_0000 | 20 << 16 | 0x3C << 8 | VCC_LO,
            // s_cbranch_execz over the load
            0xBF80_0000 | 8 << 16 | 2,
            // s_load_dwordx4 s[8:11], s[4:5], s13 (the table's second descriptor)
            s_load_dwordx4_at(8, 4, 13)[0],
            s_load_dwordx4_at(8, 4, 13)[1],
            // s_or_b32 exec_lo, exec_lo, s20
            0x8000_0000 | 0x10 << 23 | EXEC_LO << 16 | 20 << 8 | EXEC_LO,
            // v_lshlrev_b32 v1, 2, v0; v_add_nc_u32 v1, 4, v1; v_mov_b32 v2, 1
            0x1A << 25 | 1 << 17 | (128 + 2), // (vsrc1 v0: 0 in bits 9..17)
            0x25 << 25 | 1 << 17 | 1 << 9 | (128 + 4),
            vop1(0x001, 2, 128 + 1),
            // buffer_store_dword v2, v1, s[8:11], 0 offen
            0x38 << 26 | 0x1C << 18 | 1 << 12,
            0x80 << 24 | (8 >> 2) << 16 | 2 << 8 | 1,
        ];
        let shader = build_two_view_cs(&body);
        let mut wrong = Vec::new();
        let mut ran = Vec::new();
        let mut skipped = Vec::new();
        for (backend, warp) in [("hardware", false), ("WARP", true)] {
            let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            let host = match checked_device(warp) {
                Ok(host) => host,
                Err(e) => {
                    eprintln!("{backend}: no device: {e}");
                    skipped.push(format!("{backend}: no device: {e}"));
                    continue;
                }
            };
            // (what the debug layer said of making the device, such as CheckFeatureSupport being
            // superseded under the Agility SDK, is not this program's)
            clear_debug_messages(&host);
            // (WARP's waves are not of 32 lanes: a pipeline that keeps the console's wave of 32
            // is refused there)
            if let Err(e) = host.compute_pipeline(&shader) {
                eprintln!("{backend}: no pipeline: {e}");
                skipped.push(format!("{backend}: no pipeline: {e}"));
                continue;
            }
            let got = run_two_views(&host, &shader);
            let messages = match debug_messages(&host) {
                Ok(messages) => messages,
                Err(e) if gbv => panic!("{backend}: LARP_TEST_GBV: {e}"),
                Err(_) => Vec::new(),
            };
            for (severity, m) in messages {
                eprintln!("{backend} debug layer ({severity}): {m}");
                if gbv && severity <= 2 {
                    wrong.push(format!("{backend}: debug layer message of severity {severity}: {m}"));
                }
            }
            ran.push(backend);
            let words = match got {
                Ok(words) => words,
                Err(e) => panic!("{backend}: {e}"),
            };
            let by: Vec<char> = (0..32)
                .map(|lane| match (words[lane + 1], words[64 + lane + 1]) {
                    (0, 1) => 'B',
                    (1, 0) => 'A',
                    (0, 0) => '-',
                    _ => '?',
                })
                .collect();
            let by: String = by.into_iter().collect();
            eprintln!("{backend}: lanes 0..31 stored through {by}");
            if by != "B".repeat(32) {
                wrong.push(format!("{backend}: a lane that skipped the region stored through another view: {by}"));
            }
        }
        if gbv {
            assert!(ran.contains(&"hardware"), "LARP_TEST_GBV: the hardware backend did not run ({})", skipped.join("; "));
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Builds a 1-thread compute shader with table entry 0 as a raw UAV
    /// (`s[8:11]`) and table entry 1 (`byte 32`) as a raw SRV (`s[12:15]`),
    /// copying 1 dword from byte 0 of the SRV to byte 0 of the UAV.
    fn build_table_copy_cs() -> HostShader {
        let mut words = vec![
            // s5 = 0 (table high dword), s6 = 32 (entry 1 byte offset)
            s_mov_b32(5, 0x80),
            s_mov_b32(6, 128 + 32),
        ];
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(&s_load_dwordx4_at(12, 4, 6));
        // buffer_load_dword v0, off, s[12:15], 0 offset:0
        words.extend_from_slice(&mubuf(0x0C, 0, 0, 12, false, 0));
        // buffer_store_dword v0, off, s[8:11], 0 offset:0
        words.extend_from_slice(&buffer_store_dword(0, 8, 0));
        words.push(S_ENDPGM);
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 4,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
            ],
            used: vec![
                UsedResource {
                    kind: ResourceType::Uav,
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
                UsedResource {
                    kind: ResourceType::Srv,
                    root: RootType::Table,
                    table_offset_dwords: 8,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
            ],
            io: StageIo::Cs(ComputeIo {
                threads: [1, 1, 1],
                rsrc2: 0,
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let c = crate::dxbc::Container {
            digest: [0; 16],
            version: (0, 0),
            size: 0,
            parts: Vec::new(),
            raw: &[],
        };
        let shader = super::super::emit(&c, &native, &p, &st, &io, &res).expect("emit");
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        shader
    }

    /// Table-bound raw SRV/UAV shaders read their raw-view alignment shift
    /// from `SLOT_SHIFTS` (`t253`), not the bits packed into their
    /// `SLOT_TABLES` (`t252`) word, which can be stale (larpcity #6436), as
    /// bindless `ResourceHeap` buffer accesses do.
    #[test]
    fn table_bound_raw_views_and_heap_views_read_slot_shifts() {
        let table_shader = build_table_copy_cs();
        assert!(table_shader.root_srvs.contains(&super::super::SLOT_TABLES));
        assert!(
            table_shader.root_srvs.contains(&super::super::SLOT_SHIFTS),
            "a table word's raw-view shift must come from SLOT_SHIFTS (t253): {:?}",
            table_shader.root_srvs
        );

        // Bindless ResourceHeap buffer load through s[12:15] must still declare SLOT_SHIFTS.
        let mut heap_body = vec![s_mov_b32(7, 0x80)];
        heap_body.extend_from_slice(&s_load_dwordx4_at(12, 6, 3));
        heap_body.extend_from_slice(&mubuf(0x0C, 0, 0, 12, false, 0));
        let heap_shader = build_cs(&heap_body, true);
        assert!(
            heap_shader.root_srvs.contains(&super::super::SLOT_SHIFTS),
            "bindless ResourceHeap shader must still declare SLOT_SHIFTS: {:?}",
            heap_shader.root_srvs
        );
    }

    /// Builds a 1-thread compute shader where `s[8:11]` is table entry 0
    /// (raw UAV) and `s[12:15]` is a mixed `Source::Phi` merging table entry 1
    /// (raw SRV, taken when `s0 != 0`) and a bindless `ResourceHeap` descriptor
    /// at byte offset `s1` (taken when `s0 == 0`), copying 1 dword to the UAV.
    fn build_mixed_phi_copy_cs() -> HostShader {
        let mut words = vec![
            // s5 = 0 (table high dword), s7 = 0 (heap high dword), s16 = 32 (table entry 1)
            s_mov_b32(5, 0x80),
            s_mov_b32(7, 0x80),
            s_mov_b32(16, 128 + 32),
        ];
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(&s_load_dwordx4_at(12, 4, 16));
        // s_cmp_eq_u32 s0, 0; s_cbranch_scc0 +2 (skip heap load when s0 != 0)
        words.push(0xBF00_0000 | 0x06 << 16 | 128 << 8);
        words.push(0xBF80_0000 | 4 << 16 | 2);
        words.extend_from_slice(&s_load_dwordx4_at(12, 6, 1));
        // buffer_load_dword v0, off, s[12:15], 0 offset:0
        words.extend_from_slice(&mubuf(0x0C, 0, 0, 12, false, 0));
        // buffer_store_dword v0, off, s[8:11], 0 offset:0
        words.extend_from_slice(&buffer_store_dword(0, 8, 0));
        words.push(S_ENDPGM);
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 4,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
                RootParam {
                    root: RootType::ResourceHeap,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 6,
                    slot: 2,
                },
            ],
            used: vec![
                UsedResource {
                    kind: ResourceType::Uav,
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
                UsedResource {
                    kind: ResourceType::Srv,
                    root: RootType::Table,
                    table_offset_dwords: 8,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
            ],
            io: StageIo::Cs(ComputeIo {
                threads: [1, 1, 1],
                rsrc2: 8 << 1,
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let c = crate::dxbc::Container {
            digest: [0; 16],
            version: (0, 0),
            size: 0,
            parts: Vec::new(),
            raw: &[],
        };
        let shader = super::super::emit(&c, &native, &p, &st, &io, &res).expect("emit");
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        shader
    }

    /// Runs `shader` (`build_table_copy_cs` or `build_mixed_phi_copy_cs`) on
    /// `host` with `table_words` in `SLOT_TABLES` (and optional `shifts_words`
    /// in `SLOT_SHIFTS`), placing:
    /// - slot 0: raw UAV over a zero-initialized 64-byte DEFAULT output buffer
    /// - slot `heap_view_slot()`: raw SRV over DEFAULT `heap_words` (`BYTES_IN_HEAP`)
    /// - slot `heap_view_slot() + 1`: raw SRV over DEFAULT `src_words`
    fn run_packed_shift_copy(
        host: &Host,
        shader: &HostShader,
        src_words: &[u32; 16],
        heap_words: &[u32; 16],
        table_words: [u32; 2],
        shifts_words: Option<&[u32]>,
        user_consts: [u32; 4],
    ) -> Result<[u32; 4], String> {
        let (root, pso) = host.compute_pipeline(shader)?;
        let device = &host.device;
        let heap_slot = super::super::heap_view_slot();
        let srv_slot = heap_slot + 1;
        // SAFETY: self-contained single-dispatch compute test.
        unsafe {
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                    Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                    ..Default::default()
                })
                .map_err(|e| e.to_string())?;
            let alloc: ID3D12CommandAllocator = device
                .CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT)
                .map_err(|e| e.to_string())?;
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None)
                .map_err(|e| e.to_string())?;
            let dst = buffer(device, 64, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let zeros = buffer(device, 64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let src = buffer(device, 64, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let src_stage = buffer(device, 64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let heap_buf = buffer(device, 64, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let heap_stage = buffer(device, 64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let lists = buffer(device, 256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let lists_stage = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let shifts_buf = buffer(device, 256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
            let shifts_stage = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
            let back = buffer(device, 64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);

            let mut p = std::ptr::null_mut();
            zeros.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, 64);
            zeros.Unmap(0, None);

            src_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::copy_nonoverlapping(src_words.as_ptr(), p.cast::<u32>(), src_words.len());
            src_stage.Unmap(0, None);

            heap_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::copy_nonoverlapping(heap_words.as_ptr(), p.cast::<u32>(), heap_words.len());
            heap_stage.Unmap(0, None);

            lists_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, 256);
            p.cast::<u32>().add(0).write(table_words[0]);
            p.cast::<u32>().add(1).write(table_words[1]);
            lists_stage.Unmap(0, None);

            shifts_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            std::ptr::write_bytes(p.cast::<u8>(), 0, 256);
            if let Some(sw) = shifts_words {
                let count = sw.len().min(64);
                std::ptr::copy_nonoverlapping(sw.as_ptr(), p.cast::<u32>(), count);
            }
            shifts_stage.Unmap(0, None);

            let heap: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                    NumDescriptors: (srv_slot + 2).max(8),
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            let samplers: ID3D12DescriptorHeap = device
                .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                    Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER,
                    NumDescriptors: 1,
                    Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                    NodeMask: 0,
                })
                .map_err(|e| e.to_string())?;
            let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
            let cpu = heap.GetCPUDescriptorHandleForHeapStart();

            let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_UAV {
                        FirstElement: 0,
                        NumElements: 16,
                        Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                        ..Default::default()
                    },
                },
            };
            device.CreateUnorderedAccessView(&dst, None, Some(&uav), cpu);

            let raw_srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                Format: DXGI_FORMAT_R32_TYPELESS,
                ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                    Buffer: D3D12_BUFFER_SRV {
                        FirstElement: 0,
                        NumElements: 16,
                        Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                        ..Default::default()
                    },
                },
            };
            device.CreateShaderResourceView(
                &heap_buf,
                Some(&raw_srv),
                D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + heap_slot as usize * step },
            );
            device.CreateShaderResourceView(
                &src,
                Some(&raw_srv),
                D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + srv_slot as usize * step },
            );

            // Populate DEFAULT buffers from UPLOAD staging before dispatching.
            list.CopyBufferRegion(&dst, 0, &zeros, 0, 64);
            list.CopyBufferRegion(&src, 0, &src_stage, 0, 64);
            list.CopyBufferRegion(&heap_buf, 0, &heap_stage, 0, 64);
            list.CopyBufferRegion(&lists, 0, &lists_stage, 0, 256);
            list.CopyBufferRegion(&shifts_buf, 0, &shifts_stage, 0, 256);
            list.ResourceBarrier(&[
                transition(&dst, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                transition(&src, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                transition(&heap_buf, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                transition(&lists, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                transition(&shifts_buf, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
            ]);
            list.SetDescriptorHeaps(&[Some(heap.clone()), Some(samplers.clone())]);
            list.SetComputeRootSignature(&root);
            list.SetPipelineState(&pso);
            let mut views: Vec<(u8, u8)> = shader
                .root_cbvs
                .iter()
                .map(|&r| (r, 0))
                .chain(shader.root_srvs.iter().map(|&r| (r, 1)))
                .chain(shader.root_uavs.iter().map(|&r| (r, 2)))
                .collect();
            views.sort_unstable();
            views.dedup();
            for (k, &(slot, kind)) in views.iter().enumerate() {
                let param = 1 + k as u32;
                match (kind, slot) {
                    (1, s) if s == super::super::SLOT_TABLES => {
                        list.SetComputeRootShaderResourceView(param, lists.GetGPUVirtualAddress());
                    }
                    (1, s) if s == super::super::SLOT_SHIFTS => {
                        list.SetComputeRootShaderResourceView(param, shifts_buf.GetGPUVirtualAddress());
                    }
                    other => return Err(format!("unexpected root view {other:?}")),
                }
            }
            let dwords = shader.user_data_dwords().max(1) as usize;
            let mut ud = vec![0u32; dwords];
            for u in &shader.user_data {
                ud[u.index as usize] = match (u.root, u.slot) {
                    (RootType::Constants, 0) => user_consts[u.dword as usize],
                    (RootType::Table, 1) | (RootType::ResourceHeap, 2) => 0,
                    _ => 0,
                };
            }
            list.SetComputeRoot32BitConstants(0, ud.len() as u32, ud.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);
            list.ResourceBarrier(&[transition(
                &dst,
                D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                D3D12_RESOURCE_STATE_COPY_SOURCE,
            )]);
            list.CopyBufferRegion(&back, 0, &dst, 0, 64);
            list.Close().map_err(|e| e.to_string())?;
            queue.ExecuteCommandLists(&[Some(list.cast().map_err(|e| e.to_string())?)]);
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| e.to_string())?;
            queue.Signal(&fence, 1).map_err(|e| e.to_string())?;
            let start = std::time::Instant::now();
            while fence.GetCompletedValue() < 1 {
                if let Err(e) = device.GetDeviceRemovedReason() {
                    return Err(format!("device removed: {e}"));
                }
                if start.elapsed().as_secs() > 60 {
                    return Err("the dispatch did not complete".to_owned());
                }
                std::thread::yield_now();
            }
            back.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
            let slice = std::slice::from_raw_parts(p.cast::<u32>(), 4);
            let out = [slice[0], slice[1], slice[2], slice[3]];
            back.Unmap(0, None);
            Ok(out)
        }
    }

    /// Verifies on hardware + WARP (and under `LARP_TEST_GBV=1` Debug Layer)
    /// that a table word's raw-view shift (0, 4, 8, 12 bytes) comes from its
    /// slot's `SLOT_SHIFTS` dword for both raw SRVs and raw UAVs, under
    /// table words whose packed bits 29..=30 hold another (stale) shift
    /// (larpcity #6436), and that `BYTES_IN_HEAP` entries continue to read
    /// from `heap_view_slot()` at `units * 16`.
    #[test]
    fn table_shifts_come_from_slot_shifts_under_stale_packed_bits_and_in_heap() {
        let gbv = std::env::var_os("LARP_TEST_GBV").is_some();
        let shader = build_table_copy_cs();
        assert!(shader.root_srvs.contains(&super::super::SLOT_SHIFTS));
        let srv_slot = super::super::heap_view_slot() + 1;
        assert!(srv_slot < 64, "the test's SLOT_SHIFTS holds 64 slots");
        let src_words: [u32; 16] = std::array::from_fn(|i| 0xA000_0000 | (i as u32 * 4));
        let heap_words: [u32; 16] = std::array::from_fn(|i| 0xB000_0000 | (i as u32 * 4));

        let placed = |units: u32, place: u32| super::super::BYTES_IN_HEAP | place << 28 | units;
        let cases: [(&str, [u32; 2], [u32; 4]); 9] = [
            ("srv=0,uav=0", [0, srv_slot], [src_words[0], 0, 0, 0]),
            ("srv=4,uav=12", [12 << 27, srv_slot | (4 << 27)], [0, 0, 0, src_words[1]]),
            ("srv=8,uav=8", [8 << 27, srv_slot | (8 << 27)], [0, 0, src_words[2], 0]),
            ("srv=12,uav=4", [4 << 27, srv_slot | (12 << 27)], [0, src_words[3], 0, 0]),
            (
                "in_heap=32B,uav=8",
                [8 << 27, super::super::BYTES_IN_HEAP | 2],
                [0, 0, heap_words[8], 0],
            ),
            // `BYTES_PLACE` (bits 28..=29): the bytes begin 4, 8 or 12 bytes into their unit.
            ("in_heap=0B+4,uav=0", [0, placed(0, 1)], [heap_words[1], 0, 0, 0]),
            ("in_heap=0B+12,uav=4", [4 << 27, placed(0, 3)], [0, heap_words[3], 0, 0]),
            ("in_heap=16B+8,uav=8", [8 << 27, placed(1, 2)], [0, 0, heap_words[6], 0]),
            ("in_heap=32B+12,uav=12", [12 << 27, placed(2, 3)], [0, 0, 0, heap_words[11]]),
        ];

        let mut wrong = Vec::new();
        let mut ran = Vec::new();
        for (backend, warp) in [("hardware", false), ("WARP", true)] {
            let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            let host = match checked_device(warp) {
                Ok(host) => host,
                Err(e) => {
                    eprintln!("{backend}: no device: {e}");
                    continue;
                }
            };
            clear_debug_messages(&host);
            for (label, table_words, expected) in cases {
                // The shifts the cases pack go to t253 (UAV slot 0, SRV `srv_slot`); the
                // words carry another shift in their packed bits, as a word built before
                // its slot took another view does.
                let mut shifts = vec![0u32; 64];
                let mut words = table_words;
                for (word, slot) in words.iter_mut().zip([0, srv_slot]) {
                    if *word & super::super::BYTES_IN_HEAP == 0 {
                        let shift = (*word >> 27) & 12;
                        shifts[slot as usize] = shift;
                        *word = (*word & !(3 << 29)) | (((shift + 4) % 16) << 27);
                    }
                }
                match run_packed_shift_copy(&host, &shader, &src_words, &heap_words, words, Some(&shifts), [0; 4]) {
                    Ok(got) if got != expected => {
                        wrong.push(format!("{backend} {label}: got {got:#x?}, want {expected:#x?}"));
                    }
                    Ok(_) => {}
                    Err(e) => wrong.push(format!("{backend} {label}: {e}")),
                }
            }
            let messages = match debug_messages(&host) {
                Ok(messages) => messages,
                Err(e) if gbv => panic!("{backend}: LARP_TEST_GBV: {e}"),
                Err(_) => Vec::new(),
            };
            for (severity, m) in messages {
                eprintln!("{backend} debug layer ({severity}): {m}");
                if gbv && severity <= 2 {
                    wrong.push(format!("{backend}: debug layer message of severity {severity}: {m}"));
                }
            }
            ran.push(backend);
        }
        assert!(!ran.is_empty(), "neither hardware nor WARP D3D12 backend ran");
        if gbv {
            assert!(ran.contains(&"hardware"), "LARP_TEST_GBV: hardware backend did not run");
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// Verifies on hardware + WARP (and under `LARP_TEST_GBV=1` Debug Layer)
    /// that a mixed `Table` + `ResourceHeap` `Source::Phi` keeps `SLOT_SHIFTS`
    /// (`t253`), masks bits 29..=30 via `in_heap` before indexing `t253` and
    /// the view heap on the table arm, handles `BYTES_IN_HEAP` on the table
    /// arm, and reads `t253` normally on the `ResourceHeap` arm.
    #[test]
    fn mixed_table_and_heap_phi_masks_packed_shift_before_reading_slot_shifts() {
        let gbv = std::env::var_os("LARP_TEST_GBV").is_some();
        let shader = build_mixed_phi_copy_cs();
        assert!(shader.root_srvs.contains(&super::super::SLOT_TABLES));
        assert!(
            shader.root_srvs.contains(&super::super::SLOT_SHIFTS),
            "mixed Table + ResourceHeap phi must keep SLOT_SHIFTS: {:?}",
            shader.root_srvs
        );
        let srv_slot = super::super::heap_view_slot() + 1;
        let src_words: [u32; 16] = std::array::from_fn(|i| 0xC000_0000 | (i as u32 * 4));
        let heap_words: [u32; 16] = std::array::from_fn(|i| 0xD000_0000 | (i as u32 * 4));

        // The UAV (table entry 0, slot 0) takes its shift from t253 too (larpcity #6436): slot
        // 0 holds what its word packs (4, or 8 for the in-heap cases, 0 on the heap arm).
        let mut shifts_4 = vec![0u32; (srv_slot + 2) as usize];
        shifts_4[srv_slot as usize] = 4;
        shifts_4[0] = 4;
        let mut shifts_4_uav8 = shifts_4.clone();
        shifts_4_uav8[0] = 8;
        let mut shifts_8 = vec![0u32; (srv_slot + 2) as usize];
        shifts_8[srv_slot as usize] = 8;

        let cases: [(&str, [u32; 2], &[u32], [u32; 4], [u32; 4]); 4] = [
            (
                "table_packed_shift",
                [4 << 27, srv_slot | (4 << 27)],
                &shifts_4,
                [1, 0, 0, 0],
                [0, src_words[1], 0, 0],
            ),
            (
                "table_in_heap",
                [8 << 27, super::super::BYTES_IN_HEAP | 2],
                &shifts_4_uav8,
                [1, 0, 0, 0],
                [0, 0, heap_words[8], 0],
            ),
            (
                // units 1, `BYTES_PLACE` 2: byte 24 of the heap view
                "table_in_heap_placed",
                [8 << 27, super::super::BYTES_IN_HEAP | 2 << 28 | 1],
                &shifts_4_uav8,
                [1, 0, 0, 0],
                [0, 0, heap_words[6], 0],
            ),
            (
                "heap_arm",
                [0, 0],
                &shifts_8,
                [0, srv_slot * 32, 0, 0],
                [src_words[2], 0, 0, 0],
            ),
        ];

        let mut wrong = Vec::new();
        let mut ran = Vec::new();
        for (backend, warp) in [("hardware", false), ("WARP", true)] {
            let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            let host = match checked_device(warp) {
                Ok(host) => host,
                Err(e) => {
                    eprintln!("{backend}: no device: {e}");
                    continue;
                }
            };
            clear_debug_messages(&host);
            for &(label, table_words, shifts_words, user_consts, expected) in &cases {
                match run_packed_shift_copy(
                    &host,
                    &shader,
                    &src_words,
                    &heap_words,
                    table_words,
                    Some(shifts_words),
                    user_consts,
                ) {
                    Ok(got) if got != expected => {
                        wrong.push(format!("{backend} {label}: got {got:#x?}, want {expected:#x?}"));
                    }
                    Ok(_) => {}
                    Err(e) => wrong.push(format!("{backend} {label}: {e}")),
                }
            }
            let messages = match debug_messages(&host) {
                Ok(messages) => messages,
                Err(e) if gbv => panic!("{backend}: LARP_TEST_GBV: {e}"),
                Err(_) => Vec::new(),
            };
            for (severity, m) in messages {
                eprintln!("{backend} debug layer ({severity}): {m}");
                if gbv && severity <= 2 {
                    wrong.push(format!("{backend}: debug layer message of severity {severity}: {m}"));
                }
            }
            ran.push(backend);
        }
        assert!(!ran.is_empty(), "neither hardware nor WARP D3D12 backend ran");
        if gbv {
            assert!(ran.contains(&"hardware"), "LARP_TEST_GBV: hardware backend did not run");
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }

    /// MUBUF `buffer_atomic_add` (0x32) or `buffer_atomic_cmpswap` (0x31)
    /// `vdata, vaddr, s[srsrc:srsrc+3], 0 [idxen]`, returning the memory's
    /// value with `glc`.
    const fn buffer_atomic(op: u8, vdata: u8, vaddr: u8, srsrc: u8, idxen: bool, glc: bool) -> [u32; 2] {
        let [w0, w1] = mubuf(op, vdata, vaddr, srsrc, idxen, 0);
        [w0 | (glc as u32) << 14, w1]
    }

    /// A buffer atomic (`op`) through a view picked from the heap, at
    /// element 1 of the slot in root constant 3, or at byte 0 of the
    /// table's raw view (`heap` false): the `dx.op` calls and handles it
    /// emits.
    fn atomic_ops(op: u8, heap: bool) -> Vec<String> {
        // s7 = 0 (the heap's high dword), v5 = 1 (the element), v0 = 7, v1 = 3.
        let mut body = vec![s_mov_b32(7, 0x80), vop1(0x001, 5, 129), vop1(0x001, 0, 135), vop1(0x001, 1, 131)];
        let srsrc = if heap {
            body.extend(s_load_dwordx4_at(12, 6, 3));
            12
        } else {
            8
        };
        body.extend(buffer_atomic(op, 0, 5, srsrc, heap, true));
        let (_, ops) = super::super::shader::recording(|| build_cs(&body, heap));
        ops
    }

    fn after<'a>(ops: &'a [String], handle: &str) -> Vec<&'a str> {
        let at = ops.iter().position(|o| o == handle).unwrap_or_else(|| panic!("no {handle} in {ops:?}"));
        ops[at + 1..].iter().map(String::as_str).collect()
    }

    /// An atomic through a view the program picks from the heap is a typed
    /// one at the element where the host's table marks the slot's view as
    /// one of a 32-bit integer format (a typed view on the host, unsigned
    /// or signed as the table says), raw
    /// elsewhere; one through the table's view stays raw alone.
    #[test]
    fn heap_atomics_go_typed_through_integer_views_and_raw_elsewhere() {
        for (op, name) in [(0x32, "atomicBinOp.i32"), (0x31, "atomicCompareExchange.i32")] {
            let ops = atomic_ops(op, true);
            for handle in ["handle 0x100a 0x105", "handle 0x100a 0x104"] {
                let typed = after(&ops, handle);
                assert_eq!(typed.iter().find(|o| o.starts_with("atomic")), Some(&name), "{handle}: {ops:?}");
            }
            assert_eq!(ops.iter().filter(|o| *o == name).count(), 3, "two typed and a raw {name}: {ops:?}");
            assert!(ops.iter().any(|o| o == "handle 0x100b 0x0"), "the raw handle: {ops:?}");

            let ops = atomic_ops(op, false);
            assert!(!ops.iter().any(|o| o.starts_with("handle 0x100a")), "no typed handle: {ops:?}");
            assert_eq!(ops.iter().filter(|o| *o == name).count(), 1, "{ops:?}");
        }
    }

    #[test]
    fn scoped_reachability_witness() {
        let plain: Vec<u32> = Vec::new();
        let skip32 = per_lane_skip();
        let skip64 = per_lane_skip64();
        // `v_mbcnt_lo_u32_b32 v1, -1, 0`: crosses 32-lane halves so wave64>32 on a
        // wave32 host enters split-wave lowering and calls `own_bits::find`.
        let cross_half = [0xD765_0001u32, 193 | (128 << 9)];
        let mut saw_own_positive = false;
        for wave64 in [false, true] {
            let skip = if wave64 { &skip64 } else { &skip32 };
            let bodies: [(&str, &[u32]); 3] = [
                ("plain", &plain),
                ("per_lane_skip", skip),
                ("cross_half", &cross_half),
            ];
            for threads in [32u32, 64, 128] {
                for host_wave32 in [false, true] {
                    for (label, body) in bodies {
                        super::super::own_bits::FIND_HITS.set(0);
                        super::super::alike::FIND_HITS.set(0);
                        lower::rayquery::SYNTHETIC_HITS.set(0);
                        let was = lower::TEST_HOST_WAVE32.replace(Some(host_wave32));
                        let _ = build_cs_with(body, false, [threads, 1, 1], wave64, true);
                        lower::TEST_HOST_WAVE32.set(was);

                        let program = NativeProgram {
                            stage: HwStage::Cs,
                            wave64,
                            vgprs: 8,
                            layout: Vec::new(),
                            used: Vec::new(),
                            io: StageIo::Cs(ComputeIo { rsrc2: 0, threads: [threads, 1, 1] }),
                            code: Vec::new(),
                        };
                        let gate13 = super::super::by_hash::tag13_gate(&program, host_wave32);
                        let own_hits = super::super::own_bits::FIND_HITS.get();
                        let alike_hits = super::super::alike::FIND_HITS.get();
                        let syn_hits = lower::rayquery::SYNTHETIC_HITS.get();
                        assert!(
                            own_hits == 0 || gate13,
                            "own_bits ran without tag 13 gate ({label}, wave64={wave64}, threads={threads}, host32={host_wave32})"
                        );
                        if own_hits > 0 {
                            saw_own_positive = true;
                        }
                        assert_eq!(alike_hits, 0, "alike ran for unlisted shader");
                        assert_eq!(syn_hits, 0, "synthetic ran for unlisted shader");
                    }
                }
            }
        }
        assert!(saw_own_positive, "expected at least one wave64>32 on wave32-host case to run own_bits::find");
    }

    /// `LARP_VEC_SBUFFER` on or off for `f` on this thread.
    fn with_vec_sbuffer<T>(on: bool, f: impl FnOnce() -> T) -> T {
        struct Restore(Option<bool>);
        impl Drop for Restore {
            fn drop(&mut self) {
                lower::TEST_VEC_SBUFFER.set(self.0);
            }
        }
        let _restore = Restore(lower::TEST_VEC_SBUFFER.replace(Some(on)));
        f()
    }

    /// SMEM `s_buffer_load_dword{,x2,x4,x8,x16} s[dst..], s[base:base+3], s<soffset> offset:imm`
    /// (`op`: 0x08=x1, 0x09=x2, 0x0a=x4, 0x0b=x8, 0x0c=x16; `soffset`: 125 for NULL).
    const fn s_buffer_load(op: u8, dst: u8, base: u8, soffset: u8, offset: u32) -> [u32; 2] {
        [
            0x3D << 26 | (op as u32) << 18 | (dst as u32) << 6 | (base as u32 >> 1),
            (soffset as u32) << 25 | (offset & 0x1F_FFFF),
        ]
    }

    /// Builds a 1-thread compute shader with table entry 0 as a raw UAV
    /// (`s[8:11]`) and table entry 1 (`byte offset 32`) as `read_kind`
    /// (`s[12:15]`), loading `count` dwords via `s_buffer_load` (`op`) at byte
    /// offset `s0` into `s[16..16+count]` and storing all `count` dwords to
    /// bytes `0..4*count` of the UAV.
    fn build_sbuffer_load_cs(op: u8, count: u8, read_kind: ResourceType) -> (HostShader, Vec<String>) {
        let mut words = vec![
            // s5 = 0 (table high dword), s6 = 32 (entry 1 byte offset)
            s_mov_b32(5, 0x80),
            s_mov_b32(6, 128 + 32),
        ];
        // s[8:11] = table[0] (UAV), s[12:15] = table[1] (SRV or CBV)
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(&s_load_dwordx4_at(12, 4, 6));
        // s[16..16+count] = s_buffer_load(s[12:15], soffset=s0, offset=0)
        words.extend_from_slice(&s_buffer_load(op, 16, 12, 0, 0));
        for k in 0..count {
            words.push(vop1(0x001, 0, sgpr(16 + k)));
            words.extend_from_slice(&buffer_store_dword(0, 8, 4 * u16::from(k)));
        }
        words.push(S_ENDPGM);
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 4,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
            ],
            used: vec![
                UsedResource {
                    kind: ResourceType::Uav,
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
                UsedResource {
                    kind: read_kind,
                    root: RootType::Table,
                    table_offset_dwords: 8,
                    lower_bound: 0,
                    stride: 0,
                    dwords: 4,
                    user_data: 4,
                    slot: 1,
                },
            ],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 5 << 1, // 5 user SGPRs: s0..s4
                threads: [1, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let (l, ops) = super::super::shader::recording(|| {
            lower::lower(&lower::Parts {
                native: &native,
                p: &p,
                st: &st,
                io: &io,
                res: &res,
                inputs: Vec::new(),
                outputs: Vec::new(),
                prims: Vec::new(),
                mesh_stride: 0,
            })
            .expect("lower")
        });
        let shader = HostShader {
            stage: HwStage::Cs,
            dxil: l.dxil,
            user_data: l.user_data,
            static_samplers: Vec::new(),
            samplers: l.samplers,
            root_cbvs: l.root_cbvs,
            root_srvs: l.root_srvs,
            root_uavs: l.root_uavs,
            root_indexed_views: res.root_indexed_views.clone(),
            half_views: l.half_views,
            half_accesses: l.half_accesses,
            lds_meetings: l.lds_meetings,
            constant_reads: l.constant_reads,
            slot_views: l.slot_views,
        };
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        (shader, ops)
    }

    /// Builds a 1-thread compute shader with table entry 0 as a raw UAV
    /// (`s[8:11]`) and a bindless `ResourceHeap` descriptor (`s[12:15]`, loaded
    /// from `s[6:7]` at byte offset `s1`), loading `count` dwords via
    /// `s_buffer_load` (`op`) at dynamic byte offset `s0` into `s[16..16+count]`
    /// and storing all `count` dwords to bytes `0..4*count` of the UAV.
    fn build_heap_sbuffer_load_cs(op: u8, count: u8) -> (HostShader, Vec<String>) {
        let mut words = vec![
            // s5 = 0 (table high dword), s7 = 0 (heap high dword)
            s_mov_b32(5, 0x80),
            s_mov_b32(7, 0x80),
        ];
        // s[8:11] = table[0] (UAV), s[12:15] = ResourceHeap[s1 / 32]
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(&s_load_dwordx4_at(12, 6, 1));
        // s[16..16+count] = s_buffer_load(s[12:15], soffset=s0, offset=0)
        words.extend_from_slice(&s_buffer_load(op, 16, 12, 0, 0));
        for k in 0..count {
            words.push(vop1(0x001, 0, sgpr(16 + k)));
            words.extend_from_slice(&buffer_store_dword(0, 8, 4 * u16::from(k)));
        }
        words.push(S_ENDPGM);
        let native = NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 4,
            layout: vec![
                RootParam {
                    root: RootType::Constants,
                    table_offset_dwords: 0,
                    sgprs: 4,
                    base_register: 0,
                    user_data: 0,
                    slot: 0,
                },
                RootParam {
                    root: RootType::Table,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 4,
                    slot: 1,
                },
                RootParam {
                    root: RootType::ResourceHeap,
                    table_offset_dwords: 0,
                    sgprs: 1,
                    base_register: 0,
                    user_data: 6,
                    slot: 2,
                },
            ],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 4,
                slot: 1,
            }],
            io: StageIo::Cs(ComputeIo {
                rsrc2: 8 << 1, // 8 user SGPRs: s0..s7
                threads: [1, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        let (l, ops) = super::super::shader::recording(|| {
            lower::lower(&lower::Parts {
                native: &native,
                p: &p,
                st: &st,
                io: &io,
                res: &res,
                inputs: Vec::new(),
                outputs: Vec::new(),
                prims: Vec::new(),
                mesh_stride: 0,
            })
            .expect("lower")
        });
        let shader = HostShader {
            stage: HwStage::Cs,
            dxil: l.dxil,
            user_data: l.user_data,
            static_samplers: Vec::new(),
            samplers: l.samplers,
            root_cbvs: l.root_cbvs,
            root_srvs: l.root_srvs,
            root_uavs: l.root_uavs,
            root_indexed_views: res.root_indexed_views.clone(),
            half_views: l.half_views,
            half_accesses: l.half_accesses,
            lds_meetings: l.lds_meetings,
            constant_reads: l.constant_reads,
            slot_views: l.slot_views,
        };
        if let Ok(mut v) = validator::Validator::load(validator::Validator::default_path().as_deref()) {
            let mut copy = shader.dxil.clone();
            v.validate(&mut copy).expect("DXIL validation failed");
        }
        (shader, ops)
    }

    /// `LARP_VEC_SBUFFER`: x2 and x4 read with one raw load (mask 3 / 15), x8 with 2 and x16
    /// with 4, through a table's SRV, a table's constant view at a computed offset and a
    /// buffer picked from the heap; off, one load a dword.
    #[test]
    fn s_buffer_load_vectorizes_srv_and_dynamic_cbv_into_wide_raw_loads() {
        let count_raw_loads = |op: u8, count: u8, kind: ResourceType| -> usize {
            let (_, ops) = build_sbuffer_load_cs(op, count, kind);
            ops.iter().filter(|o| o.as_str() == "rawBufferLoad.f32").count()
        };
        let count_heap_raw_loads = |op: u8, count: u8| -> usize {
            let (_, ops) = build_heap_sbuffer_load_cs(op, count);
            ops.iter().filter(|o| o.as_str() == "rawBufferLoad.f32").count()
        };
        for on in [true, false] {
            // The loads past x1's one: on, 0 for x2 and x4, 1 for x8, 3 for x16; off, one a dword.
            let more = |n: usize| if on { n.div_ceil(4) - 1 } else { n - 1 };
            with_vec_sbuffer(on, || {
                for (kind, name) in [(ResourceType::Srv, "SRV"), (ResourceType::Cbv, "CBV")] {
                    let x1 = count_raw_loads(0x08, 1, kind);
                    for (op, n) in [(0x09, 2u8), (0x0a, 4), (0x0b, 8), (0x0c, 16)] {
                        let got = count_raw_loads(op, n, kind);
                        assert_eq!(got, x1 + more(n.into()), "s_buffer_load_dwordx{n} {name}, on {on}");
                    }
                }
                let x1 = count_heap_raw_loads(0x08, 1);
                for (op, n) in [(0x09, 2u8), (0x0a, 4), (0x0b, 8), (0x0c, 16)] {
                    let got = count_heap_raw_loads(op, n);
                    assert_eq!(got, x1 + more(n.into()), "s_buffer_load_dwordx{n} ResourceHeap, on {on}");
                }
            });
        }
    }

    #[test]
    fn s_buffer_load_vector_loads_match_d3d12_for_aligned_and_partial_oob() {
        let gbv = std::env::var_os("LARP_TEST_GBV").is_some();
        let src_words: [u32; 18] = std::array::from_fn(|i| 0x1000_0001u32 + (i as u32) * 0x0101_0101);
        let cbv_words: [u32; 16] = std::array::from_fn(|i| 0xC000_0000u32 | (i as u32 * 4));
        // The same programs with `LARP_VEC_SBUFFER` on (one load for up to 4 dwords) and off
        // (one a dword): both must read what D3D12 says.
        let shaders = |on: bool| {
            with_vec_sbuffer(on, || {
                [
                    build_sbuffer_load_cs(0x0a, 4, ResourceType::Srv).0,
                    build_sbuffer_load_cs(0x0b, 8, ResourceType::Srv).0,
                    build_sbuffer_load_cs(0x0c, 16, ResourceType::Srv).0,
                    build_sbuffer_load_cs(0x0a, 4, ResourceType::Cbv).0,
                    build_sbuffer_load_cs(0x0b, 8, ResourceType::Cbv).0,
                    build_heap_sbuffer_load_cs(0x0a, 4).0,
                ]
            })
        };
        // And `LARP_SHADER_UNIFORM_LOADS` (build 92): the loads at the uniform offset `s0` read
        // through the first lane; the same bytes.
        let uniform = |on: bool| {
            struct Restore(Option<bool>);
            impl Drop for Restore {
                fn drop(&mut self) {
                    super::super::TEST_UNIFORM_LOADS.set(self.0);
                }
            }
            let _restore = Restore(super::super::TEST_UNIFORM_LOADS.replace(Some(true)));
            shaders(on)
        };
        let forms = [
            ("vector", shaders(true)),
            ("per dword", shaders(false)),
            ("vector, uniform loads", uniform(true)),
            ("per dword, uniform loads", uniform(false)),
        ];
        for k in 0..forms[0].1.len() {
            assert_ne!(forms[1].1[k].dxil, forms[3].1[k].dxil, "uniform loads change program {k}");
        }

        let heap_slot = super::super::heap_view_slot();
        let srv_slot = heap_slot + 1;
        let cbv_slot = heap_slot + 2;

        let run_case = |host: &Host,
                        shader: &HostShader,
                        table_entry1: u32,
                        byte_offset: u32,
                        heap_byte_offset: u32,
                        out_dwords: usize|
         -> Result<Vec<u32>, String> {
            let (root, pso) = host.compute_pipeline(shader)?;
            let device = &host.device;
            let src_bytes = (src_words.len() * 4) as u64;
            let meta_bytes = (((cbv_slot + 4) * 4) as u64).max(256);
            // SAFETY: D3D12 calls on live objects with valid descriptions;
            // resources outlive execution (fenced before readback).
            unsafe {
                let queue: ID3D12CommandQueue = device
                    .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                        Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                        ..Default::default()
                    })
                    .map_err(|e| e.to_string())?;
                let alloc: ID3D12CommandAllocator =
                    device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).map_err(|e| e.to_string())?;
                let list: ID3D12GraphicsCommandList =
                    device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &alloc, None).map_err(|e| e.to_string())?;
                let target = buffer(device, 256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                let zeros_stage = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let src = buffer(device, src_bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                let src_stage = buffer(device, src_bytes, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let cbv_buf = buffer(device, 256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                let cbv_stage = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let lists = buffer(device, 256, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                let lists_stage = buffer(device, 256, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let strides = buffer(device, meta_bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                let strides_stage = buffer(device, meta_bytes, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let shifts = buffer(device, meta_bytes, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_STATE_COMMON);
                let shifts_stage = buffer(device, meta_bytes, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_STATE_GENERIC_READ);
                let back = buffer(device, (4 * out_dwords) as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_STATE_COPY_DEST);

                let mut p = std::ptr::null_mut();
                zeros_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
                std::ptr::write_bytes(p.cast::<u8>(), 0, 256);
                zeros_stage.Unmap(0, None);

                src_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
                std::ptr::copy_nonoverlapping(src_words.as_ptr(), p.cast::<u32>(), src_words.len());
                src_stage.Unmap(0, None);

                cbv_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
                std::ptr::write_bytes(p.cast::<u8>(), 0, 256);
                std::ptr::copy_nonoverlapping(cbv_words.as_ptr(), p.cast::<u32>(), cbv_words.len());
                cbv_stage.Unmap(0, None);

                lists_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
                std::ptr::write_bytes(p.cast::<u8>(), 0, 256);
                // table[0] -> heap slot 0 (UAV), table[1] -> `table_entry1`
                p.cast::<u32>().write(0);
                p.cast::<u32>().add(1).write(table_entry1);
                lists_stage.Unmap(0, None);

                strides_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
                std::ptr::write_bytes(p.cast::<u8>(), 0, meta_bytes as usize);
                // Non-zero stride marks `srv_slot` as a raw buffer for ResourceHeap `picked`
                // loads; `cbv_slot` remains 0 so it takes the CBV fallback branch.
                p.cast::<u32>().add(srv_slot as usize).write(4);
                strides_stage.Unmap(0, None);

                shifts_stage.Map(0, None, Some(&mut p)).map_err(|e| e.to_string())?;
                std::ptr::write_bytes(p.cast::<u8>(), 0, meta_bytes as usize);
                shifts_stage.Unmap(0, None);

                let heap: ID3D12DescriptorHeap = device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,
                        NumDescriptors: (cbv_slot + 2).max(8),
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .map_err(|e| e.to_string())?;
                let samplers: ID3D12DescriptorHeap = device
                    .CreateDescriptorHeap(&D3D12_DESCRIPTOR_HEAP_DESC {
                        Type: D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER,
                        NumDescriptors: 1,
                        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
                        NodeMask: 0,
                    })
                    .map_err(|e| e.to_string())?;
                let step = device.GetDescriptorHandleIncrementSize(D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV) as usize;
                let cpu = heap.GetCPUDescriptorHandleForHeapStart();
                let uav = D3D12_UNORDERED_ACCESS_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_UAV_DIMENSION_BUFFER,
                    Anonymous: D3D12_UNORDERED_ACCESS_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_UAV {
                            FirstElement: 0,
                            NumElements: 64,
                            Flags: D3D12_BUFFER_UAV_FLAG_RAW,
                            ..Default::default()
                        },
                    },
                };
                device.CreateUnorderedAccessView(&target, None, Some(&uav), cpu);
                let srv = D3D12_SHADER_RESOURCE_VIEW_DESC {
                    Format: DXGI_FORMAT_R32_TYPELESS,
                    ViewDimension: D3D12_SRV_DIMENSION_BUFFER,
                    Shader4ComponentMapping: D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,
                    Anonymous: D3D12_SHADER_RESOURCE_VIEW_DESC_0 {
                        Buffer: D3D12_BUFFER_SRV {
                            FirstElement: 0,
                            NumElements: src_words.len() as u32,
                            Flags: D3D12_BUFFER_SRV_FLAG_RAW,
                            ..Default::default()
                        },
                    },
                };
                device.CreateShaderResourceView(
                    &src,
                    Some(&srv),
                    D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + heap_slot as usize * step },
                );
                device.CreateShaderResourceView(
                    &src,
                    Some(&srv),
                    D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + srv_slot as usize * step },
                );
                let cbv = D3D12_CONSTANT_BUFFER_VIEW_DESC {
                    BufferLocation: cbv_buf.GetGPUVirtualAddress(),
                    SizeInBytes: 256,
                };
                device.CreateConstantBufferView(
                    Some(&cbv),
                    D3D12_CPU_DESCRIPTOR_HANDLE { ptr: cpu.ptr + cbv_slot as usize * step },
                );

                // Populate DEFAULT buffers from UPLOAD staging before dispatching.
                list.CopyBufferRegion(&target, 0, &zeros_stage, 0, 256);
                list.CopyBufferRegion(&src, 0, &src_stage, 0, src_bytes);
                list.CopyBufferRegion(&cbv_buf, 0, &cbv_stage, 0, 256);
                list.CopyBufferRegion(&lists, 0, &lists_stage, 0, 256);
                list.CopyBufferRegion(&strides, 0, &strides_stage, 0, meta_bytes);
                list.CopyBufferRegion(&shifts, 0, &shifts_stage, 0, meta_bytes);
                list.ResourceBarrier(&[
                    transition(&target, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_UNORDERED_ACCESS),
                    transition(&src, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    transition(&cbv_buf, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER),
                    transition(&lists, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    transition(&strides, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                    transition(&shifts, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE),
                ]);

                list.SetDescriptorHeaps(&[Some(heap.clone()), Some(samplers.clone())]);
                list.SetComputeRootSignature(&root);
                list.SetPipelineState(&pso);
                let mut views: Vec<(u8, u8)> = shader
                    .root_cbvs
                    .iter()
                    .map(|&r| (r, 0))
                    .chain(shader.root_srvs.iter().map(|&r| (r, 1)))
                    .chain(shader.root_uavs.iter().map(|&r| (r, 2)))
                    .collect();
                views.sort_unstable();
                views.dedup();
                for (k, &(slot, kind)) in views.iter().enumerate() {
                    let param = 1 + k as u32;
                    match (kind, slot) {
                        (0, _) => list.SetComputeRootConstantBufferView(param, cbv_buf.GetGPUVirtualAddress()),
                        (1, s) if s == super::super::SLOT_TABLES => {
                            list.SetComputeRootShaderResourceView(param, lists.GetGPUVirtualAddress());
                        }
                        (1, s) if s == super::super::SLOT_STRIDES => {
                            list.SetComputeRootShaderResourceView(param, strides.GetGPUVirtualAddress());
                        }
                        (1, s) if s == super::super::SLOT_SHIFTS => {
                            list.SetComputeRootShaderResourceView(param, shifts.GetGPUVirtualAddress());
                        }
                        other => return Err(format!("unexpected root view {other:?}")),
                    }
                }
                let dwords = shader.user_data_dwords().max(1) as usize;
                let mut ud = vec![0u32; dwords];
                for u in &shader.user_data {
                    ud[u.index as usize] = match (u.root, u.slot) {
                        (RootType::Constants, 0) if u.dword == 0 => byte_offset,
                        (RootType::Constants, 0) if u.dword == 1 => heap_byte_offset,
                        _ => 0,
                    };
                }
                list.SetComputeRoot32BitConstants(0, ud.len() as u32, ud.as_ptr().cast(), 0);
                list.Dispatch(1, 1, 1);
                list.ResourceBarrier(&[transition(
                    &target,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_COPY_SOURCE,
                )]);
                list.CopyBufferRegion(&back, 0, &target, 0, (4 * out_dwords) as u64);
                list.Close().map_err(|e| e.to_string())?;
                queue.ExecuteCommandLists(&[Some(list.cast().map_err(|e| e.to_string())?)]);
                let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(|e| e.to_string())?;
                queue.Signal(&fence, 1).map_err(|e| e.to_string())?;
                let start = std::time::Instant::now();
                while fence.GetCompletedValue() < 1 {
                    if let Err(e) = device.GetDeviceRemovedReason() {
                        return Err(format!("device removed: {e}"));
                    }
                    if start.elapsed().as_secs() > 60 {
                        return Err("the dispatch did not complete".to_owned());
                    }
                    std::thread::yield_now();
                }
                let mut rp = std::ptr::null_mut();
                back.Map(0, None, Some(&mut rp)).map_err(|e| e.to_string())?;
                let out = std::slice::from_raw_parts(rp.cast::<u32>(), out_dwords).to_vec();
                back.Unmap(0, None);
                Ok(out)
            }
        };

        let mut wrong = Vec::new();
        let mut ran = Vec::new();
        for (backend, warp) in [("hardware", false), ("WARP", true)] {
            let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
            let host = match checked_device(warp) {
                Ok(host) => host,
                Err(e) => {
                    eprintln!("{backend}: no device: {e}");
                    continue;
                }
            };
            clear_debug_messages(&host);

            for (form, [shader_srv_x4, shader_srv_x8, shader_srv_x16, shader_cbv_x4, shader_cbv_x8, shader_heap_x4]) in &forms {
                let check = |wrong: &mut Vec<String>,
                             label: &str,
                             shader: &HostShader,
                             table_entry1: u32,
                             byte_offset: u32,
                             heap_byte_offset: u32,
                             expected: &[u32]| {
                    match run_case(&host, shader, table_entry1, byte_offset, heap_byte_offset, expected.len()) {
                        Ok(got) if got != expected => {
                            wrong.push(format!("{backend} {form} {label}: got {got:#x?}, want {expected:#x?}"));
                        }
                        Ok(_) => {}
                        Err(e) => wrong.push(format!("{backend} {form} {label}: {e}")),
                    }
                };

                // Table SRV x4 / x8 / x16 (aligned, partial-OOB, full-OOB).
                check(&mut wrong, "srv x4 aligned", &shader_srv_x4, srv_slot, 8, 0, &src_words[2..6]);
                check(
                    &mut wrong,
                    "srv x4 partial OOB",
                    &shader_srv_x4,
                    srv_slot,
                    64,
                    0,
                    &[src_words[16], src_words[17], 0, 0],
                );
                check(&mut wrong, "srv x4 full OOB", &shader_srv_x4, srv_slot, 128, 0, &[0, 0, 0, 0]);
                let mut want_x8_oob = src_words[12..18].to_vec();
                want_x8_oob.extend_from_slice(&[0, 0]);
                check(&mut wrong, "srv x8 partial OOB", &shader_srv_x8, srv_slot, 48, 0, &want_x8_oob);
                check(&mut wrong, "srv x16 aligned", &shader_srv_x16, srv_slot, 0, 0, &src_words[0..16]);
                let mut want_x16_oob = src_words[8..18].to_vec();
                want_x16_oob.extend_from_slice(&[0; 6]);
                check(&mut wrong, "srv x16 partial OOB", &shader_srv_x16, srv_slot, 32, 0, &want_x16_oob);

                // Dynamic-offset table CBV x4 / x8 (aligned, unaligned `& !3`, partial OOB, CONSTANTS_IN_HEAP).
                check(&mut wrong, "cbv x4 aligned", &shader_cbv_x4, srv_slot, 8, 0, &src_words[2..6]);
                check(&mut wrong, "cbv x4 unaligned & !3", &shader_cbv_x4, srv_slot, 10, 0, &src_words[2..6]);
                check(
                    &mut wrong,
                    "cbv x4 partial OOB",
                    &shader_cbv_x4,
                    srv_slot,
                    64,
                    0,
                    &[src_words[16], src_words[17], 0, 0],
                );
                check(
                    &mut wrong,
                    "cbv x4 in-heap + unaligned",
                    &shader_cbv_x4,
                    super::super::CONSTANTS_IN_HEAP | 1,
                    6,
                    0,
                    &src_words[5..9],
                );
                check(&mut wrong, "cbv x8 partial OOB", &shader_cbv_x8, srv_slot, 48, 0, &want_x8_oob);

                // Bindless ResourceHeap (`picked`) x4: raw-buffer branch (aligned + partial OOB)
                // and CBV fallback branch (`SLOT_STRIDES[cbv_slot] == 0`).
                check(&mut wrong, "heap x4 raw aligned", &shader_heap_x4, 0, 8, srv_slot * 32, &src_words[2..6]);
                check(
                    &mut wrong,
                    "heap x4 raw partial OOB",
                    &shader_heap_x4,
                    0,
                    64,
                    srv_slot * 32,
                    &[src_words[16], src_words[17], 0, 0],
                );
                check(&mut wrong, "heap x4 cbv fallback", &shader_heap_x4, 0, 16, cbv_slot * 32, &cbv_words[4..8]);
            }

            let messages = match debug_messages(&host) {
                Ok(messages) => messages,
                Err(e) if gbv => panic!("{backend}: LARP_TEST_GBV: {e}"),
                Err(_) => Vec::new(),
            };
            for (severity, m) in messages {
                eprintln!("{backend} debug layer ({severity}): {m}");
                if gbv && severity <= 2 {
                    wrong.push(format!("{backend}: debug layer message of severity {severity}: {m}"));
                }
            }
            ran.push(backend);
        }
        assert!(!ran.is_empty(), "expected at least one D3D12 backend (hardware or WARP)");
        if gbv {
            assert!(ran.contains(&"hardware"), "LARP_TEST_GBV: hardware backend did not run");
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}

/// `LARP_SHADER_LDS_BOUNDS` (larp-more-better 5c6340cd22, whose program this is): an LDS
/// access at an address derived from the group id is found, counted, and bounds-checked only
/// with the switch; one at a thread's own address is not.
mod lds_bounds_tests {
    use super::super::lower;
    use crate::native::{
        ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource,
    };
    use crate::{io, ir, resource, structure};

    const V_MOV_V3_S5: u32 = 0x7E06_0205;
    const S_MOV_S5_ZERO: u32 = 0xBE85_0380;
    const S_LOAD_DWORDX4_S8_S4: [u32; 2] = [0xF408_0202, 125 << 25];
    const V_MOV_V2_S0: u32 = 0x7E04_0200;
    const V_LSHL_V1_V3_BY_9: u32 = 0x3402_0689;
    const V_LSHL_V4_V0_BY_2: u32 = 0x3408_0082;
    const DS_WRITE_B32_V1_V2: [u32; 2] = [0xD834_0000, 0x0000_0201];
    const DS_WRITE_B32_V4_V2: [u32; 2] = [0xD834_0000, 0x0000_0204];
    const DS_READ_B32_V0_V4: [u32; 2] = [0xD8D8_0000, 0x0000_0004];
    const DS_READ_B32_V0_V1: [u32; 2] = [0xD8D8_0000, 0x0000_0001];
    const S_WAITCNT_LGKMCNT_0: u32 = 0xBF8C_C07F;
    const BUFFER_STORE_DWORD_V0_S8: [u32; 2] = [0xE070_0000, 0x8002_0000];
    const S_ENDPGM: u32 = 0xBF81_0000;

    /// 32 threads, 512 bytes of LDS, the group id x in `s5` (after five user SGPRs): `v3` the
    /// group id, `v1` it times 512 (the first group's past the LDS is the next group's), `v4` a
    /// thread's own dword; then `body`, and `v0` stored.
    fn program(body: &[[u32; 2]]) -> NativeProgram {
        let mut words = vec![V_MOV_V3_S5, S_MOV_S5_ZERO];
        words.extend(S_LOAD_DWORDX4_S8_S4);
        words.extend([V_MOV_V2_S0, V_LSHL_V1_V3_BY_9, V_LSHL_V4_V0_BY_2]);
        for op in body {
            words.extend(op);
        }
        words.push(S_WAITCNT_LGKMCNT_0);
        words.extend(BUFFER_STORE_DWORD_V0_S8);
        words.push(S_ENDPGM);
        NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 8,
            layout: vec![
                RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
                RootParam { root: RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
            ],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 4,
                slot: 1,
            }],
            io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1 | 1 << 7 | 1 << 15, threads: [32, 1, 1] }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    /// The DXIL `native` lowers to with the switch `on`, and the accesses counted.
    fn lowered(native: &NativeProgram, on: bool) -> (Vec<u8>, u32) {
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("IR");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resources");
        let io = io::raise(&p, native).expect("IO");
        let was = super::super::TEST_LDS_BOUNDS.replace(Some(on));
        lower::take_lds_bounded();
        let l = lower::lower(&lower::Parts {
            native,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
        });
        let counted = lower::take_lds_bounded();
        super::super::TEST_LDS_BOUNDS.set(was);
        (l.expect("lower").dxil, counted)
    }

    #[test]
    fn group_indexed_lds_addresses_are_found_and_thread_indexed_ones_are_not() {
        let native = program(&[DS_WRITE_B32_V1_V2, DS_READ_B32_V0_V4]);
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("IR");
        let io = io::raise(&p, &native).expect("IO");
        let derived = lower::group_derived(&p, &io);
        let address = |name: &str| {
            let inst = p.blocks.iter().flat_map(|b| &b.insts).find(|i| i.name() == name).expect(name);
            let crate::gfx10::Fields::Ds { addr: Some(crate::gfx10::Operand::Vector { reg, .. }), .. } = &inst.fields else {
                panic!("{name} address")
            };
            inst.read(ir::Reg::V(*reg)).expect("address value")
        };
        assert!(derived.contains(&address("ds_write_b32")));
        assert!(!derived.contains(&address("ds_read_b32")));
    }

    #[test]
    fn only_group_indexed_accesses_change_and_only_with_the_switch() {
        // A write at the group's address, a read at the thread's: one access counted either
        // way, the translation changed only with the switch on.
        let native = program(&[DS_WRITE_B32_V1_V2, DS_READ_B32_V0_V4]);
        let (off, counted_off) = lowered(&native, false);
        let (on, counted_on) = lowered(&native, true);
        assert_eq!((counted_off, counted_on), (1, 1));
        assert_ne!(off, on, "the write is checked with the switch on");
        assert_eq!(lowered(&native, false).0, off, "the same translation each time");
        // Both at the group's address: two.
        let native = program(&[DS_WRITE_B32_V1_V2, DS_READ_B32_V0_V1]);
        let (off, counted_off) = lowered(&native, false);
        let (on, counted_on) = lowered(&native, true);
        assert_eq!((counted_off, counted_on), (2, 2));
        assert_ne!(off, on);
        // Both at the thread's own address: nothing counted, nothing changed.
        let native = program(&[DS_WRITE_B32_V4_V2, DS_READ_B32_V0_V4]);
        let (off, counted_off) = lowered(&native, false);
        let (on, counted_on) = lowered(&native, true);
        assert_eq!((counted_off, counted_on), (0, 0));
        assert_eq!(off, on);
    }

    #[test]
    fn off_by_default() {
        assert!(super::super::TEST_LDS_BOUNDS.get().is_none());
        assert!(!super::super::parse_on(None));
    }
}

/// `LARP_SHADOW_ATLAS_LAYOUT` (`by_hash::SHADOW_ATLAS_LAYOUT`, `Lowering::shadow_atlas`): the atlas's
/// store `class << 6 | value` of a quantized visibility and its read `byte & 63`, `(byte >> 6) & 3`
/// are lowered as `value << 2 | class` and `(byte >> 2) & 63`, `byte & 3` only with the detail on,
/// and only where they are anchored so. After larp-more-better v0.8.1's two tests
/// (`shadow_atlas_ir_rewrites_store_and_read_layout_only_when_enabled`, `..._ignores_unanchored_shift_six`).
mod shadow_atlas_tests {
    use super::super::by_hash::{Lowering, enter_lowering};
    use super::super::lower;
    use crate::native::{ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo, UsedResource};
    use crate::{io, ir, resource, structure};

    const S_MOV_S5_ZERO: u32 = 0xBE85_0380;
    const S_LOAD_DWORDX4_S8_S4: [u32; 2] = [0xF408_0202, 125 << 25];
    const S_WAITCNT_LGKMCNT_0: u32 = 0xBF8C_C07F;
    const BUFFER_STORE_DWORD_V0_S8: [u32; 2] = [0xE070_0000, 0x8002_0000];
    const S_ENDPGM: u32 = 0xBF81_0000;
    /// `v_mov_b32 v8, 3`, `v_mov_b32 v7, 0.5`
    const CLASS_AND_VISIBILITY: [u32; 2] = [0x7E10_0283, 0x7E0E_02F0];
    /// `v_fma_f32 v7, 63.0, v7, 0.5`, `v_cvt_u32_f32 v7, v7`: the value, `round(63 v)`
    const QUANTIZED: [u32; 4] = [0xD54B_0007, 0x03C2_0EFF, 0x427C_0000, 0x7E0E_0F07];
    /// `v_add_nc_u32 v7, v0, 5`: a value of another kind
    const OTHER_VALUE: [u32; 1] = [0x4A0E_0085];
    /// `v_lshl_or_b32 v7, v8, 6, v7`: the byte
    const PACK: [u32; 2] = [0xD76F_0007, 0x041D_0D08];
    /// `v_and_b32 v6, 63, v7`, `v_bfe_u32 v5, v7, 6, 2`, `v_add_nc_u32 v0, v5, v6`
    const UNPACK: [u32; 4] = [0x360C_0EBF, 0xD548_0005, 0x0209_0D07, 0x4A00_0D05];
    /// `v_and_b32 v6, 63, v7`, `v_mov_b32 v0, v6`: a mask of 63 with no class read beside it
    const MASK_ALONE: [u32; 2] = [0x360C_0EBF, 0x7E00_0306];

    fn program(body: &[&[u32]]) -> NativeProgram {
        let mut words = vec![S_MOV_S5_ZERO];
        words.extend(S_LOAD_DWORDX4_S8_S4);
        for part in body {
            words.extend_from_slice(part);
        }
        words.push(S_WAITCNT_LGKMCNT_0);
        words.extend(BUFFER_STORE_DWORD_V0_S8);
        words.push(S_ENDPGM);
        NativeProgram {
            stage: HwStage::Cs,
            wave64: false,
            vgprs: 9,
            layout: vec![
                RootParam { root: RootType::Constants, table_offset_dwords: 0, sgprs: 4, base_register: 0, user_data: 0, slot: 0 },
                RootParam { root: RootType::Table, table_offset_dwords: 0, sgprs: 1, base_register: 0, user_data: 4, slot: 1 },
            ],
            used: vec![UsedResource {
                kind: ResourceType::Uav,
                root: RootType::Table,
                table_offset_dwords: 0,
                lower_bound: 0,
                stride: 0,
                dwords: 4,
                user_data: 4,
                slot: 1,
            }],
            io: StageIo::Cs(ComputeIo { rsrc2: 5 << 1, threads: [1, 1, 1] }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        }
    }

    /// The DXIL `native` lowers to with the detail `on`.
    fn lowered(native: &NativeProgram, on: bool) -> Vec<u8> {
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("IR");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st)).expect("resources");
        let io = io::raise(&p, native).expect("IO");
        let _entered = enter_lowering(Lowering { shadow_atlas: on, ..Lowering::default() });
        let l = lower::lower(&lower::Parts {
            native,
            p: &p,
            st: &st,
            io: &io,
            res: &res,
            inputs: Vec::new(),
            outputs: Vec::new(),
            prims: Vec::new(),
            mesh_stride: 0,
        });
        let dxil = l.expect("lower").dxil;
        if let Ok(mut v) = super::super::validator::Validator::load(super::super::validator::Validator::default_path().as_deref()) {
            let mut copy = dxil.clone();
            v.validate(&mut copy).expect("DXIL validation");
        }
        dxil
    }

    #[test]
    fn the_anchored_store_and_read_change_only_with_the_detail() {
        let native = program(&[&CLASS_AND_VISIBILITY, &QUANTIZED, &PACK, &UNPACK]);
        assert_ne!(lowered(&native, false), lowered(&native, true));
        // the store alone, and the read alone (the byte made otherwise)
        let store = program(&[&CLASS_AND_VISIBILITY, &QUANTIZED, &PACK, &[0x7E00_0307]]);
        assert_ne!(lowered(&store, false), lowered(&store, true));
        let read = program(&[&CLASS_AND_VISIBILITY, &OTHER_VALUE, &UNPACK]);
        assert_ne!(lowered(&read, false), lowered(&read, true));
    }

    #[test]
    fn a_shift_by_six_of_another_value_and_a_lone_mask_stay() {
        let native = program(&[&CLASS_AND_VISIBILITY, &OTHER_VALUE, &PACK, &MASK_ALONE]);
        assert_eq!(lowered(&native, false), lowered(&native, true));
    }

    /// The layouts the two lowerings make and read: the store's byte read back by the read gives
    /// the value and the class again, in either layout, for every value and class the atlas holds.
    #[test]
    fn both_layouts_give_back_value_and_class() {
        for value in 0..64u32 {
            for class in 0..4u32 {
                let title = class << 6 | value;
                assert_eq!((title & 63, title >> 6 & 3), (value, class));
                let ours = value << 2 | class & 3;
                assert_eq!((ours >> 2 & 63, ours & 3), (value, class));
                assert!(ours <= 255);
            }
        }
        // what the tiled lighting reads as visibility, byte / 255: fully shadowed (class 3, value 0)
        // is 192 in the title's layout, 3 in ours
        let (class, value) = (3u32, 0u32);
        assert_eq!((class << 6 | value, value << 2 | class), (192, 3));
    }
}
