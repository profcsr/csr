//! DXIL emission (decision 0003, step 3): a console vertex, pixel, compute
//! or mesh shader as a PC DXIL container (SM 6.6) that host D3D12 accepts.
//! Compute shaders keep the console's thread-group size; one that depends
//! on the lane layout (cross-lane operations) declares the console's wave
//! size (`WaveSize`), so the host device must support it.
//!
//! What the host binds for a translated shader ([`HostShader`]):
//!
//! * **User data** at `b0, space 0` (32-bit root constants or a constant
//!   buffer, per stage): dword `index` holds a root parameter's value, as
//!   [`UserData`] lists. A root-constant dword is the constant. A view
//!   table (CBV/SRV/UAV) is the byte offset of its list in
//!   `t<`[`SLOT_TABLES`]`>` times 8 (below); a sampler table is the byte
//!   offset of its first descriptor in its heap, the descriptor index times
//!   16 (the console's descriptor size). The code adds offsets in the
//!   console's units (32 bytes a view descriptor, 16 a sampler). The heap
//!   bases of dynamic resources are 0 and not listed.
//! * **Descriptors** through SM 6.6 `ResourceDescriptorHeap[]` and
//!   `SamplerDescriptorHeap[]`. The root signature needs
//!   `CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED` and `SAMPLER_HEAP_DIRECTLY_INDEXED`.
//!   - A view descriptor loaded through a root parameter of type `Table` is
//!     the view at the heap slot the host wrote in dword (address / 32) of
//!     the raw buffer `t<`[`SLOT_TABLES`]`>` in [`ROOT_CBV_SPACE`] (listed
//!     in [`HostShader::root_srvs`]): the stage's lists of host view slots,
//!     one per view table.
//!   - A table's constant view is no descriptor of its own: the dword of
//!     its list says where its constants lie, in the raw view of the title
//!     memory the card reads in place ([`heap_view_slot`], by offset:
//!     [`CONSTANTS_IN_HEAP`]) or at the start of a raw view the host made
//!     for them, and the scalar loads of the console code read raw bytes
//!     there.
//!   - A sampler descriptor through a table, and any descriptor through the
//!     heap itself (root types `ResourceHeap`, `SamplerHeap`: an index the
//!     program computes), is at the index the console address gives: the
//!     host heaps keep the title's order for the title's own slots. A
//!     computed view index is clamped to [`view_title_limit`], the null
//!     slot that ends the title's slots in the host heap.
//! * **Immediate samplers** as static samplers `s<n>, space 0`, `n` the
//!   position in [`HostShader::samplers`] (the console sampler words) and
//!   [`HostShader::static_samplers`] (the same decoded into a D3D12 static
//!   sampler description). Comparison sampling: an
//!   immediate sampler it uses has a comparison filter there (bit 0x80);
//!   a heap sampler it uses must be a comparison sampler on the host.
//! * **Root CBVs and root SRVs** (raw buffers) as root descriptors
//!   `b<i>` / `t<i>` in [`ROOT_CBV_SPACE`], `i` the title's root parameter
//!   index ([`HostShader::root_cbvs`], [`HostShader::root_srvs`]); the
//!   address the title sets is the buffer's.
//! * **Vertex fetch**. The title's mesh and
//!   vertex programs fetch vertices themselves with typed-format loads
//!   (`tbuffer_load_format_*`): the format (8_8_8_8 unorm, 16_16 snorm,
//!   2_10_10_10 unorm, 8_8_8_8 and 16_16_16_16 uint...) is in the
//!   instruction, so the translation reads raw bytes and converts them
//!   itself. Their descriptors are built around a root SRV (stride 1, no
//!   record limit): the host binds the root SRV `t<slot>` above with the
//!   address the title sets, nothing more. The vertex index, the stride
//!   and the attribute offset are the shader's own arithmetic on data in
//!   that buffer (per-stream headers), not descriptor fields.
//! * **Buffer views in the heap** are declared by how the shader reads
//!   them: raw (ByteAddressBuffer) for dword loads and stores, atomics and
//!   typed-format loads without an index; structured with the used-resource
//!   entry's stride when indexed; typed with four 32-bit float channels for
//!   `buffer_load_format_*` and `buffer_store_format_*`. The host's view at
//!   that index must be of that kind and start at the console descriptor's
//!   base address (raw: `R32_TYPELESS` with the raw flag), whatever kind the
//!   title's view description says. Typed-format loads from heap
//!   descriptors (1,024 world compute programs, ray-tracing material
//!   resolves) read raw views this way.
//!
//! * **Texture atomics** use a scalar integer UAV. The host binds R32_UINT
//!   for 32-bit operations and R32G32_UINT for 64-bit operations. The latter
//!   require SM 6.6 atomic support on typed and descriptor-heap resources.
//!
//! Entry points: [`translate`] (container bytes as the title passes them
//! at pipeline creation → [`HostShader`]), [`emit`] (the same with the
//! earlier stages already run). The root constants of each stage must
//! cover [`HostShader::user_data_dwords`]. Stability: these types and the
//! binding scheme are what pipeline creation builds on; changes are
//! announced.
//! * **Signatures** as the console container has them (same semantics,
//!   registers and masks), so the input layout and stage linking are the
//!   title's; pixel outputs are plain 32-bit values.
//! * **Mesh shaders** ([`HwStage::Ms`], `ms_6_6`): user data and
//!   descriptors as above (the root constants visible to the mesh stage);
//!   the pipeline is a mesh pipeline (pipeline-state stream, no input
//!   layout) with the title's pixel shader. The thread group is the
//!   console's in lanes (`[numthreads]` in the DXIL), the vertex and
//!   primitive maxima its own, triangles only, no wave size required. The
//!   console numbers groups in x only: the draw path passes the title's
//!   count as `DispatchMesh(x, 1, 1)`. Per-primitive outputs (`PSG1`) are
//!   the console's, without `SV_PrimitiveID` and `SV_CullPrimitive` (the
//!   console never exports them).
//! * **Rectangle lists** ([`rect_list_gs`], `gs_6_6`): the console draws a
//!   rectangle from three vertices; the host has no such topology. A
//!   pipeline the title makes for rectangles (topology type 19) gets a
//!   geometry shader of ours between the translated vertex and pixel
//!   shaders and draws triangle lists with the title's own vertex counts.
//!   It binds nothing.

mod alike;
mod bitcode;
/// Typed buffer accesses run on the host GPU (normalized codes, d16 data).
#[cfg(test)]
mod buffer_tests;
pub(crate) mod by_hash;
mod fast_fp_list;
pub mod gi_fill;
/// Joined mesh and pixel programs of the native pack that hand on only what is read (the reference translator's `handed`).
pub mod handed;
pub use by_hash::{code_key, rules_for};
pub mod sites;
pub mod sites_lmb;
mod container;
pub(crate) mod exact_trig;
mod counted;
#[cfg(any(feature = "host", all(test, windows)))]
pub mod host;
mod lower;
mod made;
/// `LARP_MESH_EXACT` (vodka b7669275c4): mesh programs' own output counts.
mod meshexact;
pub use meshexact::{MeshExact, mesh_exact_setting, summary as mesh_exact_summary};
mod own_bits;
mod rect;
mod sampler;
mod shader;
mod threading;
pub mod validator;
mod wave;

use crate::dxbc::{Container, FourCC};
use crate::native::{HwStage, NativeProgram, RootType};
use crate::{ShaderError, io, ir, resource, structure};

pub use sampler::StaticSampler;
pub use lower::{
    bvh_fences_enabled, cbv_sentinel_on, coherent_views_enabled, heap_first_lane_enabled, heap_nonuniform_programs, host_float_bits,
    host_nvidia, host_uses_wave32, rdna_float_minmax, set_host_amd, set_host_max_wave, set_host_nvidia, set_host_rdna2,
    AmdArch, amd_arch_of, amd_newer_fixes, amd_plain_branches, host_amd_arch, mesh_wave32, set_host_amd_arch,
    host_native_f16_override, host_uses_native_f16, parse_host_native_f16_env, resolve_host_native_f16,
    set_host_uses_native_f16,
};
pub use rect::rect_list_gs;
pub use shader::{
    BYTES_IN_HEAP, BYTES_PLACE, CONSTANTS_IN_HEAP, CONSTANTS_REACH, MEMORY_FAULTS, MEMORY_PAGES, ROOT_CBV_SPACE, SAMPLER_SPACE, SLOT_FAULTS, SLOT_MEMORY, SHIFT_STRUCTURE, SLOT_SHIFTS, SLOT_STRIDES,
    SLOT_STRIDE_CBV, SLOT_STRIDES_COUNT, SLOT_TABLES, TABLE_SLOT_MASK, USER_DATA_SPACE, USER_GROUP_BASE, USER_MEMORY_BASE, USER_QUAD_MASK, USER_ZERO,
    USER_VIEW_ADDRESS, USER_VIEW_BIAS, VIEW_INTEGER, VIEW_SIGNED, VIEW_STRIDE_BITS, heap_view_slot, set_view_heap_limit, set_view_title_limit, view_heap_limit, view_title_limit,
};
pub use shader::{LOOP_REPORT_ENTRIES, loop_report_read, loop_report_slot};

/// The loop limit without an override: 2^20.
pub const DEFAULT_LOOP_LIMIT: u32 = lower::LOOP_LIMIT;

static NATIVE_BINDING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Translations for the native renderer's pack (csr `tools/pack`), in the whole process from now on: what a program reads is bound as
/// that renderer binds it, and its defaults are those of the gates. Call it before the first translation (the switches below are read
/// once). Our layer never calls it, and translates as before.
///
/// - Gate G4: no loop has an iteration limit unless `LARP_SHADER_LOOP_CAPS` asks for one ([`loop_caps`] unset is
///   [`LoopCaps::Uncapped`]; `wide` keeps the guard at 1,048,576 passes, and `LARP_SHADER_LOOP_GUARD` names programs that keep it).
/// - Table words are plain: the renderer packs a raw view's shift at bit 28 of a word, ours at bit 29 ([`table_shift_packed`] off).
/// - The larp-more-better ray sites are on ([`sites_lmb_on`]): the renderer's structures are the card's own, so a console walk of
///   them reads nothing it could walk, and all 64 programs of the game that trace are in that table. The triangles a hit looks up
///   are in the renderer's pool, laid out as larp-gpu's (`rays.hlsl` `positions`/`instances`; [`sites_lmb::SLOT_POOL`]).
/// - A compute program by hash whose dispatches ask more than 65,535 groups in x and that reads its group in y too gets the group
///   base all the same (`lower::BASE_ALWAYS`), so the renderer runs every group of it in parts.
pub fn set_native_binding(on: bool) {
    NATIVE_BINDING.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether [`set_native_binding`] asked for the native renderer's binding.
pub fn native_binding() -> bool {
    NATIVE_BINDING.load(std::sync::atomic::Ordering::Relaxed)
}

/// The iteration count after which a translated loop is left, per lane and
/// per entry into the loop: [`DEFAULT_LOOP_LIMIT`].
///
/// With the `diagnostics` feature, `LARP_SHADER_LOOP_LIMIT` (decimal or
/// `0x` hex, at least 1) sets it instead. A loop that hits the limit in
/// every lane of a full-screen pass still runs for seconds (2^20 times a
/// 4K screen is about 10^13 iterations); a much lower limit shows whether
/// such loops are what makes a frame slow. The value is part of the
/// translation, so the shader cache must key on it (`larp-gpu`'s does).
/// `LARP_SHADER_LOOP_CAPS` unset or `wide` ([`loop_caps`], the default since build 123, gate
/// G4): every stage's loops run up to [`lower::LOOP_LIMIT`] (1,048,576 iterations) instead of
/// the per-stage caps (pixel 128, vertex/mesh 256, compute 4,096; `fast`) that cut a genuine
/// long loop short. The console has no cap; a million is the guard the runtime-integrity
/// checklist accepts ("not a 128/256/4096 cap"). Risk: the per-stage caps were set after the
/// opening cutscene lost the card when a loop read data not there yet; a loop that never ends
/// runs a million times before it leaves (`lower::loop_limit_for`). In the shader cache key
/// ([`crate::SWITCHES`]).
pub fn wide_loop_caps() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_WIDE_LOOP_CAPS.get() {
        return on;
    }
    loop_caps() == LoopCaps::Wide
}

/// What `LARP_SHADER_LOOP_CAPS` asks of the loops whose end the code does not state (a loop
/// that counts to a literal, `counted`, never has a limit): [`loop_caps`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopCaps {
    /// `fast` (or `stage`, `caps`, `default`, `0`), relaxing gate G4 for speed: the per-stage
    /// caps (pixel 128, vertex/mesh 256, compute 4,096).
    Stage,
    /// Unset, `wide`, `1` or any other word (the default): [`wide_loop_caps`].
    Wide,
    /// `none`: [`no_loop_caps`].
    Uncapped,
}

/// `LARP_SHADER_LOOP_CAPS` as this process reads it once ([`parse_loop_caps`]).
pub fn loop_caps() -> LoopCaps {
    static CAPS: std::sync::OnceLock<LoopCaps> = std::sync::OnceLock::new();
    *CAPS.get_or_init(|| {
        let asked = std::env::var("LARP_SHADER_LOOP_CAPS").ok();
        // (Gate G4 for the native pack: no cap unless one is asked for, `set_native_binding`.)
        if asked.is_none() && native_binding() { LoopCaps::Uncapped } else { parse_loop_caps(asked.as_deref()) }
    })
}

/// `LARP_SHADER_LOOP_CAPS`'s value: `none` [`LoopCaps::Uncapped`]; `fast`, `stage`, `caps`,
/// `default` or `0` [`LoopCaps::Stage`]; `wide`, `1`, anything else or unset [`LoopCaps::Wide`]
/// (case and spaces around it ignored).
fn parse_loop_caps(value: Option<&str>) -> LoopCaps {
    match value.map(str::trim) {
        Some(v) if v.eq_ignore_ascii_case("wide") || v == "1" => LoopCaps::Wide,
        Some(v) if v.eq_ignore_ascii_case("none") => LoopCaps::Uncapped,
        // The per-stage caps cut loops short (gate G4): an option since build 123.
        // (`fast`, build 144: the launcher's name for them.)
        Some(v) if ["fast", "stage", "caps", "default", "0"].iter().any(|s| v.eq_ignore_ascii_case(s)) => {
            LoopCaps::Stage
        }
        // Unset (or another word): every loop runs to the wide guard.
        _ => LoopCaps::Wide,
    }
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`wide_loop_caps`] (the default since build 123).
    static TEST_WIDE_LOOP_CAPS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`no_loop_caps`].
    static TEST_NO_LOOP_CAPS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// `LARP_SHADER_LOOP_CAPS=none` (off unless set): no loop has an iteration limit. A loop
/// header gets no counter, no back edge or exit branch compares a count with a limit, and no
/// lane leaves the program at a limit (no way out, no discard): every loop ends by its own
/// test only, as the console runs it. Compared with [`wide_loop_caps`] (the same loops run in
/// full, with a guard at a million passes) the loops are an add, a compare and a branch a pass
/// shorter and keep no extra way out live, which AMD's compiler kept the program's values
/// live through. Risk: a loop that never ends on the host (a count or a link read from data
/// the host has not got, a waterfall over lanes the host wave does not hold) is not stopped
/// at all, so the GPU hangs until Windows resets it; a program named by `LARP_SHADER_LOOP_GUARD`
/// ([`loop_guarded`]) keeps wide's guard for that. A limit named by `LARP_SHADER_LOOP_LIMIT`
/// (diagnostics builds) still counts; the loop report (`LARP_LOOP_REPORT`) has nothing to
/// report (with `wide` it names the loops that run a million passes). In the shader cache key
/// ([`crate::SWITCHES`]). Ported from motherforge/mothercore 883254c6e2 (`LOOP_LIMIT = 0`: no
/// counter phi, limit compare or abort block; GPL-3.0-or-later, mothercore authors), here a
/// switch beside the per-stage caps.
pub fn no_loop_caps() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_NO_LOOP_CAPS.get() {
        return on;
    }
    loop_caps() == LoopCaps::Uncapped && loop_limit() == lower::LOOP_LIMIT
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`loop_guarded`] for every program.
    static TEST_LOOP_GUARD: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// `LARP_SHADER_LOOP_GUARD` (unset: none): programs, by their 16-digit hashes (`0x` optional,
/// separated by commas or spaces), whose uncounted loops keep the guard of
/// `LARP_SHADER_LOOP_CAPS=wide` (1,048,576 passes, [`lower::LOOP_LIMIT`]) under
/// [`no_loop_caps`]: a program the loop report (`LARP_LOOP_REPORT`, a run with `wide`) names,
/// whose loop does not end on the host, stops there instead of hanging the GPU, and still runs
/// every pass the console runs. Every other program is translated as without the switch.
/// Nothing without `none`. In the shader cache key ([`crate::SWITCHES`]).
pub fn loop_guarded(hash: u64) -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_LOOP_GUARD.get() {
        return on;
    }
    static LIST: std::sync::OnceLock<Vec<u64>> = std::sync::OnceLock::new();
    LIST.get_or_init(|| parse_hash_list(std::env::var("LARP_SHADER_LOOP_GUARD").ok().as_deref()))
        .contains(&hash)
}

/// The program hashes of a list such as `LARP_SHADER_LOOP_GUARD`'s: 16 hex digits each (`0x`
/// optional), separated by commas or white space; other entries are left out.
fn parse_hash_list(value: Option<&str>) -> Vec<u64> {
    value
        .unwrap_or_default()
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter_map(|h| {
            let digits = h.strip_prefix("0x").or_else(|| h.strip_prefix("0X")).unwrap_or(h);
            (digits.len() == 16).then(|| u64::from_str_radix(digits, 16).ok()).flatten()
        })
        .collect()
}

/// Whether the program being lowered on this thread has loops without a count:
/// [`no_loop_caps`] and not [`loop_guarded`].
pub(super) fn loops_uncounted() -> bool {
    no_loop_caps() && !loop_guarded(by_hash::current_hash())
}

/// Whether some translated loop can stop before its own exit below the guard of
/// [`lower::LOOP_LIMIT`] passes: the per-stage caps (`LARP_SHADER_LOOP_CAPS=fast`) or a lower
/// `LARP_SHADER_LOOP_LIMIT` (diagnostics). Gate G4 fails then: the host's runtime gates
/// (`larp-gpu`'s `gates`) say so.
pub fn loops_capped() -> bool {
    loops_capped_by(loop_caps(), loop_limit())
}

fn loops_capped_by(caps: LoopCaps, limit: u32) -> bool {
    caps == LoopCaps::Stage || limit < lower::LOOP_LIMIT
}

pub fn loop_limit() -> u32 {
    static LIMIT: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *LIMIT.get_or_init(|| {
        if cfg!(feature = "diagnostics") {
            parse_loop_limit(std::env::var("LARP_SHADER_LOOP_LIMIT").ok().as_deref())
        } else {
            lower::LOOP_LIMIT
        }
    })
}

/// Whether a lane stopped by the iteration limit ([`loop_limit`]) says so:
/// with the `diagnostics` feature and `LARP_LOOP_REPORT` set (not `0`),
/// the back edge that stops it stores the program's hash and the loop
/// header's console offset into the host's report buffer
/// ([`loop_report_slot`], `shader::Shader::report_loop`), and the host says
/// each loop once (`larp-gpu`'s `loopreport`). So one run names every
/// program whose loop ends at the limit and not by its own test: a
/// translation that does not end (a value two host waves do not share), or
/// a count read from data the host has not got. The store changes the
/// translation, so the switch is part of the shader cache's key
/// ([`crate::SWITCHES`]); a pixel program with it writes a view, which the
/// card may run without early depth tests.
pub fn loop_report() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        cfg!(feature = "diagnostics") && std::env::var_os("LARP_LOOP_REPORT").is_some_and(|v| v != "0")
    })
}

/// Whether this process runs under Wine (ntdll exports `wine_get_version`), as `larp-gpu`'s
/// `host::on_wine` tells: the default of the translator switches measured on Windows only.
fn on_wine() -> bool {
    static WINE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *WINE.get_or_init(|| {
        #[cfg(windows)]
        {
            use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleA, GetProcAddress};
            // SAFETY: plain lookups in ntdll, always loaded.
            unsafe {
                let ntdll = GetModuleHandleA(c"ntdll.dll".as_ptr().cast());
                !ntdll.is_null() && GetProcAddress(ntdll, c"wine_get_version".as_ptr().cast()).is_some()
            }
        }
        #[cfg(not(windows))]
        {
            false
        }
    })
}

/// A translator switch that is on by default on Windows and off under Wine (vkd3d-proton):
/// `1` turns it on, `0` off, anything else (or unset) leaves the default.
fn windows_switch(name: &str) -> bool {
    match std::env::var(name).ok().as_deref().map(str::trim) {
        Some("1") => true,
        Some("0") => false,
        _ => !on_wine(),
    }
}

/// `LARP_LOOP_EXIT`: a loop whose back edge is a block of its own (a latch reached from one
/// branch whose other side leaves the loop) meets its iteration limit ([`loop_limit`]) in that
/// branch and leaves through the loop's own exit, as a loop whose branch goes straight back
/// already does, instead of returning from the program at the latch. That return inside each
/// loop made AMD's compiler keep the values of the whole program live through its loops
/// (CS_Gather_Classified_19: 256 VGPRs and spills, 144 without). A lane stopped by the limit
/// then goes on after the loop (a pixel lane is no longer discarded there). On by default on
/// Windows (measured on an RX 7900 XT), off under Wine (never measured under vkd3d-proton);
/// `0` / `1` say otherwise. Part of the translation: the shader cache keys on it
/// ([`crate::SWITCHES`], and its value as this host takes it). Ported from cool_fox 6becc5fc2.
pub fn loop_exit() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| windows_switch("LARP_LOOP_EXIT"))
}

/// `LARP_LOOP_EXIT_JUMPS`: [`loop_exit`] for the jumps back it leaves alone, in compute
/// programs: a counted loop whose back edge is a plain jump (no test, and no branch of its own
/// before it that [`loop_exit`] folds the count into) meets its iteration limit
/// ([`loop_limit`]) in an exit branch the loop already has, one that comes before every such
/// jump, and the lanes the limit stops leave the loop there and go on after it, instead of
/// returning from the program at the jump. Each such return leaves every loop around it at
/// once, and the AMD compiler joined them all and kept their values live through the whole
/// nest (bogdy 97361c3, RGA gfx1100: CS 7a071f90 2368 B scratch and 256 VGPRs -> none and
/// 193; 39f0e9ae 12692 scratch loads -> 3948; here [`loop_exit`] already covers those). RGA
/// gfx1031 over the title's 2574 compute programs: 65 change, 38 of them to fewer VGPRs
/// (3592426e 130 -> 99, a3d1a26a 161 -> 112, 99c2faa9 96 -> 64), 8 to more (b33d6539 752 ->
/// 928 B scratch with fewer scratch accesses, the others +1 to +13 VGPRs); a wave-wide exit
/// branch is never taken for the test. On with [`loop_exit`] unless `0`; off with
/// the loop report ([`loop_report`]), and in pixel, vertex and mesh programs. Part of the
/// translation: the shader cache keys on it ([`crate::SWITCHES`], and [`loop_exit`] as this
/// host takes it).
pub fn loop_exit_jumps() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| loop_exit() && !std::env::var("LARP_LOOP_EXIT_JUMPS").is_ok_and(|v| v.trim() == "0"))
}

/// `LARP_RAY_EXTENT_BITS` (on unless `=0`): an inline ray query's validity test compares
/// its TMin and TMax as ordered integer bits (upstream #4550), so the test agrees with the
/// range `TraceRayInline` gets where float compares flush subnormal endpoints. `=0` keeps
/// the float compares from before. In [`crate::SWITCHES`]: it changes the translation.
pub fn ray_extent_bits() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_RAY_EXTENT_BITS").is_ok_and(|v| v.trim() == "0"))
}

/// `LARP_SHADER_SITES=lmb` (off unless so): the programs of larp-more-better's ray-tracing site
/// table ([`sites_lmb`], 64 programs, larp-frontier lineage, GPL-3.0-or-later) have their
/// console structure walks translated as host ray queries by its machinery ([`sites_lmb`] and
/// `lower/rayquery_lmb.rs`), in place of [`sites`]' table and machinery, which are then not
/// consulted. Off, every program translates as before. In [`crate::SWITCHES`]: it changes the
/// translation. Read once (the variable alone; nothing it calls reads this again).
pub fn sites_lmb_on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        let asked = std::env::var("LARP_SHADER_SITES").ok();
        let asked = asked.as_deref().map(str::trim);
        // (For the native pack: on unless `=larp` asks for the small table, whose programs that it leaves out then walk title memory.)
        if native_binding() { !asked.is_some_and(|v| v.eq_ignore_ascii_case("larp")) } else { asked.is_some_and(|v| v.eq_ignore_ascii_case("lmb")) }
    })
}

/// `LARP_EXECZ_BARRIER` (on unless `=0`): a compute program whose entry `s_cbranch_execz`
/// skips a group barrier has both sides meet at that barrier, and a wave-wide EXECZ branch
/// that could bypass one is refused (upstream #4114), so no wave of a group waits at a
/// barrier another wave never reaches. `=0` translates them as before. In
/// [`crate::SWITCHES`]: it changes the translation.
pub fn execz_barrier() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_EXECZ_BARRIER").is_ok_and(|v| v.trim() == "0"))
}

/// `LARP_ONE_WAVE_PAIRS` (on unless `=0`): a compute group of one console wave whose chosen
/// form runs it as two 32-lane host waves with group barriers in a loop each lane leaves on
/// its own is translated as lane pairs, one host wave, with its group memory and barriers
/// (upstream #6131), so the two host waves cannot pass those barriers a different number of
/// times and hang; on a host whose widest waves are 32 lanes a program whose pairing is
/// refused is refused. `=0` keeps the chosen form and lane pairs without group memory, as
/// before. In [`crate::SWITCHES`]: it changes the translation.
pub fn one_wave_pairs() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_ONE_WAVE_PAIRS").is_ok_and(|v| v.trim() == "0"))
}

/// `LARP_RQ_COMMITTED_GUARD` (on unless `=0`; build 131, vodka 6a180282b7 / vodka-rdna
/// 18c57226): a site's committed triangle-only getters (front face, barycentrics, instance,
/// geometry and primitive fields, the object-to-world matrix) are read only in a block that a
/// committed triangle hit enters; DXR leaves them undefined on a miss, and a driver may follow
/// a stale instance pointer for them. Status and RayT stay on every traced lane. Exact: every
/// output was already selected by the hit, and a miss's fields are the zeros the select gave.
/// Both site lowerings (`rayquery`, `rayquery_lmb`). `=0`: the getters in every traced lane,
/// as before. In [`crate::SWITCHES`]: it changes the translation.
pub fn rq_committed_guard() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_RQ_COMMITTED_GUARD").is_ok_and(|v| v.trim() == "0"))
}

/// `LARP_MASK_NUMBERS` (on unless `=0`): a console wave64 compute program refused at 64 lanes
/// on a host of 64-lane waves for a lane mask with lanes elsewhere read as data
/// ([`lower::MASK_ELSEWHERE`]) is lowered once more with the mask's number made by the scalar
/// operations that wrote it ([`lower::with_mask_numbers`], from mothercore 21a110bd13): one
/// host wave of 64, the console's wave, exact. Programs that translate at 64 lanes stay as
/// they were. `=0`: such a program takes the forms for 32 lanes, as before. In
/// [`crate::SWITCHES`]: it changes the translation.
pub fn mask_numbers() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| !std::env::var("LARP_MASK_NUMBERS").is_ok_and(|v| v.trim() == "0"))
}

/// `LARP_SHADER_UAV_FENCE_NEEDED` (off unless `1`, `on` or `true`; build 121, after funk
/// 93d98a48b1 part (b)): a group barrier of a program that writes UAVs fences them (barrier
/// mode bit 2) only where a memory access on one side may need ordering with a write on the
/// other (`lower::uav_fenced_barriers`; every read counts, whatever its view). Exact under the
/// D3D12/DXIL memory model: the fence orders nothing at the barriers it leaves out. Part of
/// the translation ([`crate::SWITCHES`]).
pub fn uav_fence_needed() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on(std::env::var("LARP_SHADER_UAV_FENCE_NEEDED").ok().as_deref()))
}

/// `LARP_SHADER_CB_ROW_ONCE` (off unless `1`, `on` or `true`; build 121, funk 61bb4031ad and
/// adbb613ee7): reads of several dwords of a constant buffer at an offset the code computes
/// (`s_buffer_load_dwordx2`-`x16`, a per-lane `buffer_load_dwordx2`-`x4` through a constant
/// buffer view) load each 16-byte row the dwords span once, not once per dword (x4: 4 loads
/// to 2, x8 8 to 3, x16 16 to 5). The same rows (a subset of the per-dword ones, wrapping
/// alike) and the same dwords: exact. Part of the translation ([`crate::SWITCHES`]).
pub fn cb_row_once() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_CB_ROW_ONCE.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on(std::env::var("LARP_SHADER_CB_ROW_ONCE").ok().as_deref()))
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`cb_row_once`].
    pub(crate) static TEST_CB_ROW_ONCE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// `LARP_VEC_SBUFFER`: a scalar buffer load of several dwords (`s_buffer_load_dwordx2` to
/// `x16`) through a raw view (a table's SRV, a buffer the program picks from the heap, a
/// table's constant view at an offset the code computes) reads up to 4 dwords with one
/// `rawBufferLoad` instead of one load a dword. The same dwords at the same byte offsets either
/// way, out of bounds too: a raw load zeroes each 32-bit component out of the view's bounds on
/// its own (D3D11.3 functional spec 22.4.10, `ld_raw`), as the GPU test
/// `s_buffer_load_vector_loads_match_d3d12_for_aligned_and_partial_oob` checks on hardware and
/// WARP. (Differs only where a computed offset wraps past 2^32 within the 16 bytes of one
/// load.) Ported from bogdy (`BOGDY_VEC_SBUFFER`, db2f954) and larp PR #2691, whose tests these
/// are. Off unless `1`: RGA gfx1031, CS 7a071f90 784 B scratch and 256 VGPRs -> none and 213,
/// but 39f0e9ae 2848 -> 2928 B scratch (with 5848 -> 5457 scratch loads); not yet measured in
/// game. Part of the translation: the shader cache keys on it ([`crate::SWITCHES`]).
pub fn vec_sbuffer() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var("LARP_VEC_SBUFFER").is_ok_and(|v| v.trim() == "1"))
}

/// `LARP_JOIN_EDGES`: empty edge blocks are left out of the module
/// ([`bitcode::Module::skip_empty_edges`]), so that a loop whose exits all lead to one join
/// has one exit block, as DXC's code has, not one empty block per exit, which the AMD
/// compiler joined behind per-lane flags (CS 8cb27ccf 144 -> 72 VGPRs, 57724872 96 -> 45).
/// Exact: no instruction moves. On by default on Windows (measured on an RX 7900 XT), off
/// under Wine (never measured under vkd3d-proton); `0` / `1` say otherwise. Part of the
/// translation: the shader cache keys on it ([`crate::SWITCHES`], and its value as this host
/// takes it). Ported from cool_fox 1e316adbe.
pub fn join_edges() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| windows_switch("LARP_JOIN_EDGES"))
}

/// `LARP_SHADER_UNIFORM_LOADS=1` (off by default): in a compute program, each 32-bit element a
/// buffer or texture read gives at a wave-uniform place goes through `WaveReadLaneFirst` at
/// once (`bitcode::Module::first_lane_loads`), so that the AMD compiler keeps it, and what is
/// computed from it, in scalar registers as the console's did (jaxe: CS 6697dff1 198 -> 192
/// VGPRs, 7 -> 8 waves, RX 7900 XT). Exact: a place is taken as uniform only where the module
/// proves it (the lanes that run the read together read the same bytes). Not measured on RDNA 2
/// here (no RGA on this PC); jaxe has it on by default on Windows. Part of the translation: the
/// shader cache keys on it ([`crate::SWITCHES`], and [`jaxe92_key`]). Ported from jaxe
/// (MrEikka/jaxe, git.gtahub.st, v2026.12.16.1, `JAXE_UNIFORM_LOADS`; GPL-3.0-or-later), from
/// upstream v2026.12.10.1 and cool_fox 1e316adbe.
pub fn uniform_loads() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_UNIFORM_LOADS.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on(std::env::var("LARP_SHADER_UNIFORM_LOADS").ok().as_deref()))
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`uniform_loads`].
    pub(crate) static TEST_UNIFORM_LOADS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// `LARP_SHADER_LDS_BOUNDS=1` (off by default; build 123, from larp-more-better 5c6340cd22,
/// v0.6.3): in a compute program, an LDS access whose address is derived from the group id
/// (`lower::group_derived`) is bounds-checked against the title's LDS, as the console checks
/// it: each dword of it outside reads 0, and a write or atomic there is not done (an atomic
/// returns 0). Without it such an address past the title's LDS reads and writes the
/// translator's own dwords that follow it (the wave-order, exchange and `gone` dwords) or
/// whatever the host has past the group's memory. A fidelity fix; off until the programs it
/// changes are counted (`larp translate --list` lists them: `lds_bounds_lowered`). Part of the
/// translation: the shader cache keys on it ([`crate::SWITCHES`]).
pub fn lds_bounds() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_LDS_BOUNDS.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on(std::env::var("LARP_SHADER_LDS_BOUNDS").ok().as_deref()))
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`lds_bounds`].
    pub(crate) static TEST_LDS_BOUNDS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// The LDS accesses of the last emission on this thread ([`emit`]) at an address derived from
/// the group id, which [`lds_bounds`] bounds-checks (counted with the switch off too).
pub fn lds_bounds_lowered() -> u32 {
    lower::take_lds_bounded()
}

/// `LARP_SHADER_GFX10_IDIOMS=1` (off by default; build 123, after tequila 960efe5db8): an
/// integer median (`v_med3_i32`, `v_med3_u32`) with two constant operands and one other takes
/// the constants first, so that the clean-up folds its first two compares and a clamp is left
/// (`lower::med3_order`); the median is the same in any order. Tequila's other idiom (loads
/// whose every lane is only bitcast retyped to the other overload) is not taken: bitcasts cost
/// nothing on RDNA and the retype renames loads other passes and tests look for by name. Part
/// of the translation: the shader cache keys on it ([`crate::SWITCHES`]).
pub fn gfx10_idioms() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on(std::env::var("LARP_SHADER_GFX10_IDIOMS").ok().as_deref()))
}

/// `LARP_SHADER_GATHER4_SAMPLER` (on unless `=0`; build 126 batch, from forge b824b0d278
/// (#171), `emit/lower.rs` `image_gather4_l`, GPL-3.0; on by default and with 2D arrays since
/// build 132, after Legend eab812d): a gather at a named level (`image_gather4_l`, done as four
/// texel reads) takes the static sampler's level bias and least/greatest level, clamps the level
/// to the view's last one, gives the sampler's border colour to a texel outside the view on an
/// axis whose address mode is BORDER, and on a 2D array reads the slice its coordinate names
/// (rounded, within the array). `=0`: the level is the named one alone, a level past the view's
/// last reads zeros (the dimensions there are 0), coordinates past the edge are clamped, and a
/// 2D array's gather reads level 0 by the host's gather. Part of the translation: the shader
/// cache keys on it ([`crate::SWITCHES`]).
pub fn gather4_sampler() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_GATHER4_SAMPLER.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on_by_default(std::env::var("LARP_SHADER_GATHER4_SAMPLER").ok().as_deref()))
}

/// `LARP_SHADER_ADD_SUB_OVERFLOW` (on unless `=0` since build 132; build 126 batch, from forge
/// ebee99cfb5 (#1837), `emit/lower.rs` scalar adds, GPL-3.0; VIcious Cycle `VICIOUS_SIGNED_SCC`):
/// `s_add_i32`, `s_addk_i32` and `s_sub_i32` set SCC to their signed overflow, as the GFX10 ISA
/// says. `=0`: their SCC has no value and a program that reads it after one of them is refused
/// ("the carry of a scalar operation"). Only such programs change. Part of the translation: the shader cache keys on it
/// ([`crate::SWITCHES`]).
pub fn add_sub_overflow() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_ADD_SUB_OVERFLOW.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on_by_default(std::env::var("LARP_SHADER_ADD_SUB_OVERFLOW").ok().as_deref()))
}

/// `LARP_MESH_THREAD_BOUNDS=1` (off by default; build 126 batch, from vodka `emit/lower.rs`
/// `mesh_prologue`, GPL-3.0): a mesh program of a one-dimensional group declares at most as many
/// vertices and primitives as it has lanes, also when the declared maxima fit the host's 32 KiB.
/// Exact by the rule `lower::mesh_prologue` states: lane n writes only vertex n and primitive n,
/// so slots past the lanes are never written; their primitives were culled to zero area anyway.
/// It saves the host the unused output slots and the extra cull passes. Not with
/// `LARP_MESH_EXACT=1`, which keeps the console's maxima to clamp its own counts to (as vodka).
/// Part of the translation: the shader cache keys on it ([`crate::SWITCHES`]).
pub fn mesh_thread_bounds() -> bool {
    #[cfg(test)]
    if let Some(on) = TEST_MESH_THREAD_BOUNDS.get() {
        return on;
    }
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| parse_on(std::env::var("LARP_MESH_THREAD_BOUNDS").ok().as_deref()))
}

#[cfg(test)]
thread_local! {
    /// For tests on this thread: override [`gather4_sampler`].
    pub(crate) static TEST_GATHER4_SAMPLER: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// For tests on this thread: override [`add_sub_overflow`].
    pub(crate) static TEST_ADD_SUB_OVERFLOW: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// For tests on this thread: override [`mesh_thread_bounds`].
    pub(crate) static TEST_MESH_THREAD_BOUNDS: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// What the last emission on this thread ([`emit`]) found for the offline audit (gathers at a
/// named level and their samplers, a mesh program's output bytes); read and forgotten here.
/// Counted whatever the switches say; it changes no translation.
pub fn audit_diag() -> AuditDiag {
    lower::take_diag()
}

/// [`audit_diag`]: counts of the last emission on this thread.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct AuditDiag {
    /// Gathers at a named level done as four texel reads (`image_gather4_l`, `_l_o`).
    pub gather4_l: u32,
    /// Of those, with a sampler that is not a constant (from the heap, or chosen by a branch).
    pub gather4_l_heap: u32,
    /// With a static sampler whose U or V address mode is BORDER.
    pub gather4_l_border: u32,
    /// With a static sampler whose level bias is not 0.
    pub gather4_l_bias: u32,
    /// With a static sampler whose least level is above 0.
    pub gather4_l_min_lod: u32,
    /// With a static sampler without a mip filter (its levels 0 to 0: the base level is read).
    pub gather4_l_no_mips: u32,
    /// With a static sampler with a mip filter and a greatest level below 13 (a clamp a
    /// texture of up to 8192 texels can reach).
    pub gather4_l_max_lod: u32,
    /// A mesh program's output bytes (D3D12's count) at the console's maxima and as emitted.
    pub mesh_bytes: Option<(u64, u64)>,
    /// A mesh program with `LARP_MESH_EXACT` set: `exact`, or why it keeps the maxima.
    pub mesh_class: Option<&'static str>,
    /// `LARP_MESH_EXACT=verify`, a program with a plan: whether its exact form matched.
    pub mesh_same: Option<bool>,
}

/// A build 92 switch's value: `1`/`on`/`true` on, anything else (or unset) off.
fn parse_on(value: Option<&str>) -> bool {
    matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("1" | "on" | "true"))
}

/// A switch that is on unless set to an off word (`0`, `off`, `false`, `no`).
fn parse_on_by_default(value: Option<&str>) -> bool {
    !matches!(value.map(|v| v.trim().to_ascii_lowercase()).as_deref(), Some("0" | "off" | "false" | "no"))
}

#[test]
fn default_on_switches_are_off_only_when_asked() {
    assert!(parse_on_by_default(None));
    assert!(parse_on_by_default(Some("1")));
    assert!(parse_on_by_default(Some("")));
    for off in ["0", "off", " OFF ", "false", "no"] {
        assert!(!parse_on_by_default(Some(off)), "{off}");
    }
}

#[test]
fn build_92_switches_are_off_unless_asked() {
    assert!(!parse_on(None));
    assert!(!parse_on(Some("0")));
    assert!(!parse_on(Some("off")));
    assert!(!parse_on(Some("auto")));
    assert!(parse_on(Some("1")));
    assert!(parse_on(Some(" ON ")));
}

/// `LARP_TABLE_SHIFT_PACKED=1`: a raw view whose descriptor comes through a
/// table takes its alignment shift from the bits packed into its `t252`
/// word again (before build 90). Off by default (larpcity #6436): the shift
/// is the slot's `t253` (`SLOT_SHIFTS`) dword, since a word built before
/// its slot took another view carries a stale shift. Keyed by
/// [`crate::SWITCHES`].
pub fn table_shift_packed() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        !native_binding() && std::env::var("LARP_TABLE_SHIFT_PACKED").is_ok_and(|v| matches!(v.trim(), "1" | "on" | "true"))
    })
}

/// `LARP_CMP_SAMPLER_FIX` (on by default except on an NVIDIA host): a static sampler a
/// program compares with gets the comparison reduction in place of its own
/// (`(filter & !0x180) | 0x80`); off, the comparison bit is ORed in as before, which turns a
/// minimum (0x100) sampler into a maximum (0x180) one. `0` turns it off, `1` on. Part of the
/// translation: the shader cache keys on it ([`crate::SWITCHES`], and its value as this host
/// takes it). The variable is read once; the host is asked at each call. From
/// ByBogdy/victory-bogdy v2.4.0 (`BOGDY_CMP_SAMPLER_FIX`).
pub fn cmp_sampler_fix() -> bool {
    static ENV: std::sync::OnceLock<Option<bool>> = std::sync::OnceLock::new();
    let asked = *ENV.get_or_init(|| match std::env::var("LARP_CMP_SAMPLER_FIX").ok().as_deref().map(str::trim) {
        Some("0") => Some(false),
        Some("1") => Some(true),
        _ => None,
    });
    asked.unwrap_or_else(|| !lower::host_is_nvidia())
}

/// A static sampler's filter with the comparison reduction (`fixed`: the
/// reduction it had cleared first). The replacement path takes it too
/// (`larp-gpu` `shader_replace`).
pub fn comparison_filter(filter: u32, fixed: bool) -> u32 {
    if fixed { (filter & !0x180) | 0x80 } else { filter | 0x80 }
}

#[test]
fn comparison_filter_replaces_the_reduction_only_when_fixed() {
    // Minimum reduction (0x100) of a linear filter (0x15).
    assert_eq!(comparison_filter(0x115, true), 0x95);
    assert_eq!(comparison_filter(0x115, false), 0x195);
    assert_eq!(comparison_filter(0x15, true), 0x95);
    assert_eq!(comparison_filter(0x15, false), 0x95);
    // Maximum (0x180) becomes comparison; comparison stays.
    assert_eq!(comparison_filter(0x195, true), 0x95);
    assert_eq!(comparison_filter(0x95, true), 0x95);
}

/// The clean-up passes that run over a translated program before it is
/// written (`bitcode::opt`): a set of that module's pass bits. Every pass
/// is exact, so the switch is for telling a translator fault from a
/// clean-up fault, and for measuring what the clean-up is worth.
/// `LARP_SHADER_OPT`:
/// - unset: every pass.
/// - `0`: none (the module as the lowering made it).
/// - a number (decimal or `0x` hex): those passes; 1 dead code, 2 constants
///   and identities, 4 one instruction for one value, 8 what a branch taken
///   says about its condition, 16 one read for one place within a block,
///   32 a first-lane read of two host waves without the round that asks
///   which half has a lane (where every lane has one).
///   64 one read for one place of a buffer the program cannot change,
///   over the blocks above it.
///
/// Part of the translation: the shader cache keys on it (`larp-gpu`'s
/// does).
/// `LARP_FAST_FP=1` (off unless `1`, `on`, `true` or `full`; keyed in the shader cache by
/// [`crate::SWITCHES`]): LLVM fast-math flags `0x19` on f32 arithmetic outside the
/// strict cones (`bitcode::Module::strict_fp_insts`). From VGLALALA/vodka-rdna v1.4.0's
/// NaN/Inf-safe AMD form, which it measured recovering ~8-15% GPU time on RX 6000/7000.
/// `full`: LLVM's `fast` (`0x1f`) instead, vodka's and tequila's `FAST_FP` flags (a launcher
/// option, [`fast_fp_list`]).
pub fn fast_fp() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| {
        matches!(
            std::env::var("LARP_FAST_FP").as_deref().map(str::trim),
            Ok("1" | "on" | "true" | "full")
        )
    })
}

pub fn shader_opt() -> u32 {
    static PASSES: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *PASSES.get_or_init(|| parse_shader_opt(std::env::var("LARP_SHADER_OPT").ok().as_deref()))
}

/// Whether pixel-shader discard calls are deferred to a unified exit block.
/// This is an opt-in workaround for an AMD RDNA 2 DXIL compiler miscompile;
/// it leaves translations unchanged unless LARP_DEFER_DISCARDS=1.
pub fn defer_pixel_discards() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| {
        std::env::var("LARP_DEFER_DISCARDS").is_ok_and(|value| {
            matches!(
                value.trim().to_ascii_lowercase().as_str(),
                "1" | "true" | "on"
            )
        })
    })
}

/// `LARP_SHADER_OPT`'s value; every pass when it is unset or
/// unreadable.
fn parse_shader_opt(value: Option<&str>) -> u32 {
    let parsed = value
        .map(str::trim)
        .and_then(|v| match v.strip_prefix("0x") {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => v.parse().ok(),
        });
    parsed.map_or(bitcode::opt::ALL, |n| n & bitcode::opt::ALL)
}

/// `LARP_SHADER_CFG_SIMPLIFY` (off by default): larpcity #3758's CFG simplification in the
/// constant-folding rounds of the clean-up (`bitcode::opt`, `Module::simplify_cfg`), which was
/// reverted here for blocky sun rays on RDNA 2 (458af78176), back for a re-test on current
/// drivers. Values: unset, `0` or anything else: off, the translation as without it; `1` or
/// `all`: every step; `trampolines`: only the threading through empty blocks (step 3, the
/// suspect); `branches`: only same-target branch folding and chain coalescing (steps 1 and 2).
/// Needs the constant-folding pass (`LARP_SHADER_OPT` bit 2, on by default). Part of the
/// translation: the shader cache keys on it ([`crate::SWITCHES`]), so each value has
/// translations of its own.
pub fn cfg_simplify() -> u8 {
    static MODE: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *MODE.get_or_init(|| parse_cfg_simplify(std::env::var("LARP_SHADER_CFG_SIMPLIFY").ok().as_deref()))
}

/// `LARP_SHADER_CFG_SIMPLIFY`'s value as `bitcode::opt::CFG_*` steps.
fn parse_cfg_simplify(value: Option<&str>) -> u8 {
    use bitcode::opt::{CFG_ALL, CFG_BRANCHES, CFG_TRAMPOLINES};
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("1" | "all" | "on" | "true") => CFG_ALL,
        Some("trampolines") => CFG_TRAMPOLINES,
        Some("branches") => CFG_BRANCHES,
        _ => 0,
    }
}

#[test]
fn cfg_simplify_is_off_unless_asked() {
    use bitcode::opt::{CFG_ALL, CFG_BRANCHES, CFG_TRAMPOLINES};
    assert_eq!(parse_cfg_simplify(None), 0);
    assert_eq!(parse_cfg_simplify(Some("0")), 0);
    assert_eq!(parse_cfg_simplify(Some("off")), 0);
    assert_eq!(parse_cfg_simplify(Some("1")), CFG_ALL);
    assert_eq!(parse_cfg_simplify(Some(" ALL ")), CFG_ALL);
    assert_eq!(parse_cfg_simplify(Some("trampolines")), CFG_TRAMPOLINES);
    assert_eq!(parse_cfg_simplify(Some("branches")), CFG_BRANCHES);
}

/// The opt-in clean-up passes of build 82 (`bitcode::opt::Extra`), each by its own keyed
/// switch (all in [`crate::SWITCHES`]; none uses a `LARP_SHADER_OPT` bit, whose numbers
/// clash between upstream, bogdy and Edynu). All unset: `Extra::default()`, the translation
/// exactly as without them.
pub fn opt_extra() -> bitcode::opt::Extra {
    static ASKED: std::sync::OnceLock<bitcode::opt::Extra> = std::sync::OnceLock::new();
    let asked = ASKED.get_or_init(|| bitcode::opt::Extra {
        clean: parse_opt_clean(std::env::var("LARP_SHADER_OPT_CLEAN").ok().as_deref()),
        loads: parse_opt_loads(std::env::var("LARP_SHADER_OPT_LOADS").ok().as_deref()),
        edynu: parse_opt_edynu(std::env::var("LARP_SHADER_OPT_EDYNU").ok().as_deref()),
        lmb: parse_lmb_opt(std::env::var("LARP_SHADER_LMB_OPT").ok().as_deref()),
        value_place: parse_value_place(std::env::var("LARP_SHADER_VALUE_PLACE").ok().as_deref()),
        // Build 123 (tequila 960efe5db8): one read of another lane's value for one value and
        // lane across blocks (`bitcode/opt/lanes.rs`; off unless `1`/`on`/`true`).
        dedup_lanes: parse_on(std::env::var("LARP_SHADER_DEDUP_QUAD_LANES").ok().as_deref()),
        // Build 123 (tequila 960efe5db8): readers of one half of a packed word read that half,
        // and raw reads narrowed after the last dead-code pass (`bitcode/opt/packed.rs`; off unless
        // `1`/`on`/`true`).
        dead_chan_narrow: parse_on(std::env::var("LARP_SHADER_DEAD_CHAN_NARROW").ok().as_deref()),
        ..Default::default()
    });
    // The host is asked at each call (it is told when the device is made).
    bitcode::opt::Extra { newer_amd: amd_newer_fixes(), plain_branches: amd_plain_branches(), ..*asked }
}

/// `LARP_SHADER_VALUE_PLACE` (on unless `0`, `off` or `false`; build 121, larpcity #6596):
/// position-free values of a compute program placed once between their operands and their
/// readers (`bitcode::opt::Module::place_shared_values`), kept only where that makes at least
/// 20% and 3,000 of the program's instructions one. Exact (only moves of values that cannot
/// trap). In the title only CS_ScreenProbes_ActivateRays 39f0e9aeb156a61c qualifies (RDNA 2:
/// 2.8-3.3 ms to 0.58 ms, no scratch memory). Part of the translation ([`crate::SWITCHES`]).
fn parse_value_place(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false"))
}

#[test]
fn value_place_is_on_unless_turned_off() {
    assert!(parse_value_place(None));
    assert!(parse_value_place(Some("1")));
    assert!(parse_value_place(Some("")));
    assert!(!parse_value_place(Some("0")));
    assert!(!parse_value_place(Some(" OFF ")));
    assert!(!parse_value_place(Some("false")));
}

/// A switch's value as a set of named parts: `1`/`all`/`on`/`true` every part (`all`), else
/// a list of the names in `parts` separated by commas, `+` or spaces; an unknown name or
/// `0`/`off` gives none.
fn parse_parts(value: Option<&str>, all: u8, parts: &[(&str, u8)]) -> u8 {
    let Some(value) = value.map(|v| v.trim().to_ascii_lowercase()) else {
        return 0;
    };
    if matches!(value.as_str(), "1" | "all" | "on" | "true") {
        return all;
    }
    let mut bits = 0;
    for name in value.split([',', '+', ' ']).filter(|s| !s.is_empty()) {
        match parts.iter().find(|(n, _)| *n == name) {
            Some(&(_, bit)) => bits |= bit,
            None => return 0,
        }
    }
    bits
}

/// `LARP_SHADER_OPT_CLEAN` (off by default): exact clean-up of the select chains, legacy
/// multiply guards and barriers the lowering leaves (`bitcode::opt::CLEAN_*`). `1`/`all`:
/// every part; or a list of `selects` (bogdy's `simplify_select_trees` and larpcity #5460's
/// `factor_select_i1`), `guards` (bogdy's `fold_scaled_integer_guards`), `barriers` (bogdy's
/// `dedup_barriers`).
fn parse_opt_clean(value: Option<&str>) -> u8 {
    use bitcode::opt::{CLEAN_ALL, CLEAN_BARRIERS, CLEAN_GUARDS, CLEAN_SELECTS};
    parse_parts(
        value,
        CLEAN_ALL,
        &[("selects", CLEAN_SELECTS), ("guards", CLEAN_GUARDS), ("barriers", CLEAN_BARRIERS)],
    )
}

#[test]
fn opt_clean_is_off_unless_asked() {
    use bitcode::opt::{CLEAN_ALL, CLEAN_BARRIERS, CLEAN_GUARDS, CLEAN_SELECTS};
    assert_eq!(parse_opt_clean(None), 0);
    assert_eq!(parse_opt_clean(Some("0")), 0);
    assert_eq!(parse_opt_clean(Some("off")), 0);
    assert_eq!(parse_opt_clean(Some("nonsense")), 0);
    assert_eq!(parse_opt_clean(Some("1")), CLEAN_ALL);
    assert_eq!(parse_opt_clean(Some(" All ")), CLEAN_ALL);
    assert_eq!(parse_opt_clean(Some("selects")), CLEAN_SELECTS);
    assert_eq!(parse_opt_clean(Some("guards,barriers")), CLEAN_GUARDS | CLEAN_BARRIERS);
}

/// `LARP_SHADER_OPT_LOADS` (off by default): the raw-load family (`bitcode::opt::LOADS_*`).
/// `1`/`on`: larpcity #5460's `coalesce_raw_loads` (`wide`) and bogdy's `coalesce_raw_reads` +
/// `narrow_raw_loads` (`reads`); `dom`: those and bogdy's DOM_LOADS (reuse of a raw SRV read
/// across dominated blocks while nothing is written); or a list of `wide`, `reads`, `dom`.
fn parse_opt_loads(value: Option<&str>) -> u8 {
    use bitcode::opt::{LOADS_DOM, LOADS_READS, LOADS_WIDE};
    if value.is_some_and(|v| v.trim().eq_ignore_ascii_case("dom")) {
        return LOADS_WIDE | LOADS_READS | LOADS_DOM;
    }
    parse_parts(value, LOADS_WIDE | LOADS_READS, &[("wide", LOADS_WIDE), ("reads", LOADS_READS), ("dom", LOADS_DOM)])
}

#[test]
fn opt_loads_is_off_unless_asked() {
    use bitcode::opt::{LOADS_DOM, LOADS_READS, LOADS_WIDE};
    assert_eq!(parse_opt_loads(None), 0);
    assert_eq!(parse_opt_loads(Some("0")), 0);
    assert_eq!(parse_opt_loads(Some("1")), LOADS_WIDE | LOADS_READS);
    assert_eq!(parse_opt_loads(Some("DOM")), LOADS_WIDE | LOADS_READS | LOADS_DOM);
    assert_eq!(parse_opt_loads(Some("wide")), LOADS_WIDE);
    assert_eq!(parse_opt_loads(Some("reads,dom")), LOADS_READS | LOADS_DOM);
}

/// `LARP_SHADER_LMB_OPT` (off by default; build 119): larp-more-better's translator rules that
/// keep the console's results bit for bit, by part (`bitcode::opt::LMB_*`). `1`/`all`: every
/// part; or a list of `legacy` (a legacy multiply's zero test that can never hold is left out,
/// `bitcode/opt/lmb_guards.rs`; any host) and `whole` (larp-more-better's by-hash forms for
/// console wave64 compute programs, `by_hash/whole_lmb.rs`; hosts of 32-lane waves only, an
/// AMD host's translations stay as they are). Read once; part of the translation (the shader
/// cache keys on it, [`crate::SWITCHES`]).
pub fn lmb_opt() -> u8 {
    static ASKED: std::sync::OnceLock<u8> = std::sync::OnceLock::new();
    *ASKED.get_or_init(|| parse_lmb_opt(std::env::var("LARP_SHADER_LMB_OPT").ok().as_deref()))
}

fn parse_lmb_opt(value: Option<&str>) -> u8 {
    use bitcode::opt::{LMB_ALL, LMB_LEGACY, LMB_RCP, LMB_WHOLE};
    parse_parts(value, LMB_ALL, &[("legacy", LMB_LEGACY), ("whole", LMB_WHOLE), ("rcp", LMB_RCP)])
}

/// `LARP_SHADER_LMB_OPT=rcp` as it comes out on this host: on for an AMD RDNA 2 host only.
/// The console's `v_rcp_f32` (and `v_rcp_iflag_f32`, the same reciprocal) is written as an f32
/// divide `1.0 / x` with LLVM's `arcp` flag alone (no nnan, ninf or nsz), which allows AMD's
/// compiler to emit the hardware reciprocal `v_rcp_f32` itself: on gfx10.3 the console's own
/// instruction, so the same bits for every input (NaN, infinities, zeros of either sign and
/// denormals under the same float mode), where the plain divide asks for the host's own
/// division (D3D: within 2.5 ULP; where the driver computes it correctly rounded, several
/// instructions and not always the console's bits). `arcp` only allows the reciprocal: which
/// form the driver then takes is not checked here (no RGA on this PC), hence off by default
/// until a GPU check / A/B. larp-more-better tags every such divide on every host; on
/// RDNA 3/4 (another transcendental unit) and NVIDIA (`MUFU.RCP`) the reciprocal is not known
/// to be the console's, so they stay as they are. The `v_rcp_f32` whose result is rounded to a
/// whole number soon after stays corrected to the rounded reciprocal (`lower::rcp_rounded`).
pub fn lmb_rcp_on() -> bool {
    lmb_opt() & bitcode::opt::LMB_RCP != 0 && lower::host_is_amd() && lower::host_amd_arch() == lower::AmdArch::Rdna2
}

#[test]
fn lmb_opt_is_off_unless_asked() {
    use bitcode::opt::{LMB_ALL, LMB_LEGACY, LMB_WHOLE};
    assert_eq!(parse_lmb_opt(None), 0);
    assert_eq!(parse_lmb_opt(Some("0")), 0);
    assert_eq!(parse_lmb_opt(Some("1")), LMB_ALL);
    assert_eq!(parse_lmb_opt(Some("legacy")), LMB_LEGACY);
    assert_eq!(parse_lmb_opt(Some("whole")), LMB_WHOLE);
    assert_eq!(parse_lmb_opt(Some("legacy,whole,rcp")), LMB_ALL);
    assert_eq!(parse_lmb_opt(Some("rcp")), bitcode::opt::LMB_RCP);
}

/// `LARP_SHADER_OPT_EDYNU` (off by default): Edynu/larp-amd-rdna's CFG passes (via Jarvis-69
/// 6bc40a50d6), with RDNA 2 measurements (RX 6900 XT): `jumps` (jump-only blocks left out of
/// compute programs), `tails` (side-entered joins in loops copied into their predecessors:
/// 39f0e9aeb156a61c 256 VGPRs + 2,912 B scratch to 192, none), `1`/`all` both.
fn parse_opt_edynu(value: Option<&str>) -> u8 {
    use bitcode::opt::{EDYNU_JUMPS, EDYNU_TAILS};
    parse_parts(value, EDYNU_JUMPS | EDYNU_TAILS, &[("jumps", EDYNU_JUMPS), ("tails", EDYNU_TAILS)])
}

#[test]
fn opt_edynu_is_off_unless_asked() {
    use bitcode::opt::{EDYNU_JUMPS, EDYNU_TAILS};
    assert_eq!(parse_opt_edynu(None), 0);
    assert_eq!(parse_opt_edynu(Some("0")), 0);
    assert_eq!(parse_opt_edynu(Some("jumps")), EDYNU_JUMPS);
    assert_eq!(parse_opt_edynu(Some("tails")), EDYNU_TAILS);
    assert_eq!(parse_opt_edynu(Some("all")), EDYNU_JUMPS | EDYNU_TAILS);
    assert_eq!(parse_opt_edynu(Some("jumps,tails")), EDYNU_JUMPS | EDYNU_TAILS);
}

/// `LARP_SHADER_LOOP_LIMIT`'s value; the default when it is unset,
/// unreadable or 0.
fn parse_loop_limit(value: Option<&str>) -> u32 {
    let parsed = value
        .map(str::trim)
        .and_then(|v| match v.strip_prefix("0x") {
            Some(hex) => u32::from_str_radix(hex, 16).ok(),
            None => v.parse().ok(),
        });
    match parsed {
        Some(n) if n > 0 => n,
        _ => lower::LOOP_LIMIT,
    }
}

/// The digest D3D12 checks in a DXBC container's header (bytes 4..20): the
/// hash of the container's bytes from 20 on, as translations carry it
/// (`container::hash`). For containers made elsewhere (shader replacement).
pub fn container_digest(container: &[u8]) -> [u8; 16] {
    container::hash(container.get(20..).unwrap_or_default())
}

/// A translated shader and what the host binds for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostShader {
    pub stage: HwStage,
    /// The DXIL container, hashed as D3D12 expects.
    pub dxil: Vec<u8>,
    /// The user-data dwords the shader reads.
    pub user_data: Vec<UserData>,
    /// Immediate samplers: the four sampler words of `s<n>`.
    pub samplers: Vec<[u32; 4]>,
    /// The same samplers decoded, `s<n>` at position n: the static sampler
    /// descriptions the host's root signature declares.
    pub static_samplers: Vec<StaticSampler>,
    /// Root CBVs the shader reads: root parameter indices, each bound as
    /// `b<index>` in [`ROOT_CBV_SPACE`].
    pub root_cbvs: Vec<u8>,
    /// Root SRVs (raw buffers) the shader reads: `t<index>` in
    /// [`ROOT_CBV_SPACE`].
    pub root_srvs: Vec<u8>,
    /// Root UAVs (raw buffers) the shader reads or writes: `u<index>` in
    /// [`ROOT_CBV_SPACE`].
    pub root_uavs: Vec<u8>,
    /// Heap descriptors that can be selected from root state at bind time.
    pub root_indexed_views: Vec<crate::resource::RootIndexedView>,
    /// Table descriptors (root parameter, dword in the table), in order,
    /// whose buffer the shader moves sixteen bits a channel through as
    /// unsigned integers, through an unsigned handle: every access through
    /// the place is a d16
    /// typed access (`buffer_load_format_d16_*`, `buffer_store_format_d16_*`)
    /// or a format load whose result the code reads only as halves, and the
    /// program picks nothing from that table at run time. On the console
    /// those 16 bits move as they are through a 16-bit integer view (the
    /// title's `R16G16B16A16_UINT` and `R16_UINT` buffers) and a 16-bit
    /// float one alike; an unsigned view carries them unchanged, and the
    /// host shows a 16-bit float or signed buffer view at these places as
    /// the unsigned format of the same layout.
    pub half_views: Vec<(u8, u32)>,
    /// The accesses lowered so, for the log.
    pub half_accesses: u32,
    /// A console wave64 compute program run as two host waves of 32 that meet at a group
    /// barrier around its LDS accesses (`lower::Lower::split_lds`): the meetings made, and
    /// those left out where no LDS write can lie since the halves last met
    /// (`lower::lds_left_out`). Zero for every other program.
    pub lds_meetings: [u32; 2],
    /// The tables' constant views the program reads, each one it loads from
    /// a fixed place in a table ([`SLOT_TABLES`]): root parameter, dword of
    /// the view in its table, the end of the bytes it reads there at
    /// offsets fixed in its code, and the number of its reads at offsets
    /// the code computes. For the host's diagnostics: the reads past a
    /// view's size.
    pub constant_reads: Vec<(u8, u32, u32, u32)>,
    /// The table entries (root parameter, entry) whose dword the program
    /// takes as a view's heap slot alone: it reads the view's descriptor as
    /// numbers (its size), reads or writes the view through a handle that
    /// is no raw shader view's, or (for the programs
    /// `by_hash::BOUNDED_SCALAR_READS` names) needs its bounds for a scalar
    /// buffer read at an offset the code computes. With
    /// [`EVERY_ENTRY`] for the entry: any entry of the table (it reaches
    /// the table for such a use at a place its code does not fix). At
    /// every other entry the host may name a buffer view's bytes where they
    /// lie in place of a view ([`BYTES_IN_HEAP`]): the program makes only
    /// raw handles of it, which take the dword either way, or none.
    pub slot_views: Vec<(u8, u32)>,
}

/// The entry of [`HostShader::slot_views`] that stands for every entry of
/// its table.
pub const EVERY_ENTRY: u32 = u32::MAX;

impl HostShader {
    /// Size of the user-data buffer the shader declares, in dwords (a
    /// multiple of 4; 0 when it reads none). Root constants must cover it.
    pub fn user_data_dwords(&self) -> u32 {
        let n = self
            .user_data
            .iter()
            .map(|u| u.index + 1)
            .max()
            .unwrap_or(0);
        n.next_multiple_of(4)
    }
}

/// One dword of user data and the root parameter that fills it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UserData {
    /// Dword in the user-data buffer (the console's user-data index).
    pub index: u32,
    /// Root parameter index in the title's root signature.
    pub slot: u8,
    /// `Constants` or `Table` (see the module notes for the value).
    pub root: RootType,
    /// Dword within the parameter.
    pub dword: u32,
}

/// Translates the vertex, pixel, compute or mesh program of a console
/// shader container.
pub fn translate(container: &[u8]) -> Result<HostShader, ShaderError> {
    let first = translate_for_host(container);
    // A host whose widest waves are 64 lanes (AMD RDNA) runs waves of 32 too: a program
    // that does not translate for 64 lanes is translated once more with the forms for 32
    // lanes, the ones tested on NVIDIA. Every program that translates stays as it was.
    if matches!(first, Err(ShaderError::Unsupported { .. })) && lower::host_runs_wave64() && !host_uses_wave32() {
        if let Ok(shader) = lower::with_forced_wave32(|| translate_for_host(container)) {
            return Ok(shader);
        }
    }
    first
}

/// [`translate`] with the forms of the host's wave size (or those [`lower::with_forced_wave32`]
/// asks for).
fn translate_for_host(container: &[u8]) -> Result<HostShader, ShaderError> {
    let _zone = csr_tracy::zone!("shader: translate");
    let c = Container::parse(container)?;
    let native = translated_program(&c)?;
    let p = crate::spill::build(&native)?;
    // Host ray queries in place of listed structure walks ([`sites`]); as before if that
    // form does not translate.
    let substituted = if sites_lmb_on() { sites_lmb::substituted(&c, &native, &p) } else { sites::substituted(&c, &native, &p) };
    if let Some(q) = substituted {
        match translate_built(&c, &native, &q) {
            Ok(shader) => return Ok(shader),
            Err(e) => sites::note(by_hash::hash(&c), &format!("translated with its walks: {e}")),
        }
    }
    translate_built(&c, &native, &p)
}

/// [`translate`] of a pixel program's container, as the variant that takes the
/// quad sample mask: the program begins by killing every pixel whose bit of the
/// [`USER_QUAD_MASK`] dword is clear, and is depth-tested after it runs
/// (`lower::with_quad_mask`). Programs of other stages translate as by [`translate`].
pub fn translate_quad_masked(container: &[u8]) -> Result<HostShader, ShaderError> {
    lower::with_quad_mask(|| translate(container))
}

/// The pixel stage of the quad mask variant of a pipeline that has none (depth or
/// stencil only): it reads the position the first stage writes (`first`, its
/// translation's container, at the same row of its signature), kills the pixels
/// whose bit of the [`USER_QUAD_MASK`] dword is clear and writes no target.
pub fn quad_mask_ps(first: &[u8]) -> Result<HostShader, ShaderError> {
    let c = Container::parse(first)?;
    let outputs = match c.part(FourCC::OSG1) {
        Some(part) => signature(part.data)?,
        None => Vec::new(),
    };
    let mut position = outputs
        .into_iter()
        .find(|e| e.kind == 3)
        .ok_or(ShaderError::Malformed("a first stage that writes no position"))?;
    position.interp = 4;
    position.usage = 0;
    let mut s = shader::Shader::new(true);
    s.inputs = vec![position];
    let b = s.entry;
    let h = s.user_data_handle();
    s.user_data = 1;
    let row = s.m.i32(0);
    let r = s.op(b, "cbufferLoadLegacy.i32", bitcode::Attr::ReadOnly, s.t.cbuf_ret, 59, &[h, row]);
    let mask = s.m.extract(b, r, 0);
    s.kill_by_quad_mask(b, 0, mask);
    s.m.terminate(b, bitcode::Term::Ret);
    Ok(HostShader {
        stage: HwStage::Ps,
        dxil: s.finish(),
        user_data: vec![UserData { index: 0, slot: 0, root: RootType::Other(USER_QUAD_MASK), dword: 0 }],
        samplers: Vec::new(),
        static_samplers: Vec::new(),
        root_cbvs: Vec::new(),
        root_srvs: Vec::new(),
        root_uavs: Vec::new(),
        root_indexed_views: Vec::new(),
        half_views: Vec::new(),
        half_accesses: 0,
        constant_reads: Vec::new(),
        slot_views: Vec::new(),
        lds_meetings: [0; 2],
    })
}

/// The program of `c` that [`translate`] translates: its vertex, pixel, compute or mesh
/// program.
fn translated_program(c: &Container) -> Result<NativeProgram, ShaderError> {
    let dxil = c
        .part(FourCC::DXIL)
        .ok_or(ShaderError::Malformed("no DXIL part"))?;
    crate::native_programs(dxil.data)?
        .into_iter()
        .find(|p| {
            matches!(
                p.stage,
                HwStage::Vs | HwStage::Ps | HwStage::Cs | HwStage::Ms
            )
        })
        .ok_or(ShaderError::Unsupported {
            offset: 0,
            what: "a container without a vertex, pixel, compute or mesh program",
        })
}

/// Whether [`translate`] of `container` can differ between builds with and without the
/// `diagnostics` feature: in a diagnostics build, for a program with a site with a candidate body
/// in [`sites`]' table, which such a build counts ([`sites::counted`], for no other program).
/// The translation reads the feature nowhere else but in [`loop_limit`], whose value is a setting
/// of its own. The shader cache keys on it.
pub fn differs_by_diagnostics(container: &[u8]) -> bool {
    sites::counted()
        && Container::parse(container).is_ok_and(|c| {
            let h = by_hash::hash(&c);
            if sites_lmb_on() { sites_lmb::has_bodies(h) } else { sites::has_bodies(h) }
        })
}

/// What `LARP_NO_LIVE_QUADS` says of the pixel programs whose killed lanes go on with their
/// quad ([`structure::live_quad_sources`]): which of them are translated with those lanes
/// leaving at the kill instead ([`structure::without_live_quads`]).
///
/// On AMD cards under Windows (RX 6800 XT, RX 6950 XT, RX 6600 and RX 9070 XT in the reports;
/// driver 32.0.21045.29003) a pixel program in the first form removed the device seconds
/// into the world (0x887A0006, a page fault at an address inside no allocation): its kill
/// reads the live bit of the four lanes of the quad (`isHelperLane`, four `QuadReadLaneAt`),
/// and the lanes of a quad without a live lane leave there (`discard`, `ret`). Several
/// programs of that form each did it alone, and with every one in the other form the world
/// ran on (#353: Dyll-Dot found the form and wrote the switch; #430: 88 minutes on the
/// RX 6950 XT). Why the driver faults on it is not known.
///
/// The other form is the one a program falls back to when the first does not translate:
/// a killed lane is no quad partner past the kill, so derivatives at the edge of an
/// alpha-tested surface can differ.
#[derive(Debug, Clone, PartialEq, Eq)]
enum NoLiveQuads {
    /// Not set, or not readable: every such program on an AMD host under Windows, none on another
    /// (nor under Wine, [`live_quads_host`]).
    ByHost,
    /// `0`, `off`, `none`, `false`, `no`.
    None,
    /// `1`, `on`, `all`, `true`, `yes`, also as one entry of a list (`all,<hash>`).
    All,
    /// A list of program hashes (16 hex digits each, `0x` before them allowed, by commas), in order.
    Named(Vec<u64>),
}

/// The words for every program and for none, as `LARP_NO_LIVE_QUADS` takes them (case aside).
const NO_LIVE_QUADS_ALL: [&str; 5] = ["1", "on", "all", "true", "yes"];
const NO_LIVE_QUADS_NONE: [&str; 5] = ["0", "off", "none", "false", "no"];

#[cfg(test)]
fn parse_no_live_quads(value: Option<&str>) -> NoLiveQuads {
    read_no_live_quads(value).0
}

/// [`NoLiveQuads`] of a `LARP_NO_LIVE_QUADS` value, and the entries of a list that are no
/// program hash and no word for every program, as written (for the log, [`no_live_quads_unread`]).
fn read_no_live_quads(value: Option<&str>) -> (NoLiveQuads, Vec<String>) {
    let v = value.map(str::trim).unwrap_or_default();
    let word = v.to_ascii_lowercase();
    if word.is_empty() {
        return (NoLiveQuads::ByHost, Vec::new());
    }
    if NO_LIVE_QUADS_NONE.contains(&word.as_str()) {
        return (NoLiveQuads::None, Vec::new());
    }
    if NO_LIVE_QUADS_ALL.contains(&word.as_str()) {
        return (NoLiveQuads::All, Vec::new());
    }
    let hash = |h: &str| {
        let digits = h.strip_prefix("0x").or_else(|| h.strip_prefix("0X")).unwrap_or(h);
        (digits.len() == 16).then(|| u64::from_str_radix(digits, 16).ok()).flatten()
    };
    let (mut named, mut unread, mut all) = (Vec::new(), Vec::new(), false);
    for entry in v.split(',').map(str::trim).filter(|h| !h.is_empty()) {
        if NO_LIVE_QUADS_ALL.contains(&entry.to_ascii_lowercase().as_str()) {
            all = true;
        } else if let Some(h) = hash(entry) {
            named.push(h);
        } else {
            unread.push(entry.to_owned());
        }
    }
    let asked = if all {
        // Every program: the hashes beside it name some of them.
        NoLiveQuads::All
    } else if named.is_empty() || !unread.is_empty() {
        // An entry that is no hash: as not set, so an AMD host keeps its default.
        NoLiveQuads::ByHost
    } else {
        named.sort_unstable();
        named.dedup();
        NoLiveQuads::Named(named)
    };
    (asked, unread)
}

impl NoLiveQuads {
    /// Whether the pixel program `hash` is translated with its killed lanes leaving at the kill.
    fn takes(&self, host_amd: bool, hash: u64) -> bool {
        match self {
            NoLiveQuads::ByHost => host_amd,
            NoLiveQuads::None => false,
            NoLiveQuads::All => true,
            NoLiveQuads::Named(named) => named.binary_search(&hash).is_ok(),
        }
    }

    /// What the translation cache keys: nothing when no program is taken, so the keys of
    /// the hosts and runs it changes nothing for stay as they were.
    fn key(&self, host_amd: bool) -> Option<String> {
        match self {
            NoLiveQuads::ByHost => host_amd.then(|| "all".to_owned()),
            NoLiveQuads::None => None,
            NoLiveQuads::All => Some("all".to_owned()),
            NoLiveQuads::Named(named) => {
                Some(named.iter().map(|h| format!("{h:016x}")).collect::<Vec<_>>().join(","))
            }
        }
    }
}

fn no_live_quads_read() -> &'static (NoLiveQuads, Vec<String>) {
    static ASKED: std::sync::OnceLock<(NoLiveQuads, Vec<String>)> = std::sync::OnceLock::new();
    ASKED.get_or_init(|| read_no_live_quads(std::env::var("LARP_NO_LIVE_QUADS").ok().as_deref()))
}

fn no_live_quads() -> &'static NoLiveQuads {
    &no_live_quads_read().0
}

/// The entries of `LARP_NO_LIVE_QUADS` that were not read (no program hash, no word for every
/// program), as written: for the log, which this crate does not write.
pub fn no_live_quads_unread() -> &'static [String] {
    &no_live_quads_read().1
}

/// `LARP_NO_LIVE_QUADS` as it comes out on this host ([`NoLiveQuads`]), for the translation
/// cache's key and the log: `all`, a list of hashes, or nothing. The host's vendor is read
/// at each call (`set_host_amd`, when the host device is made), not kept.
pub fn no_live_quads_key() -> Option<String> {
    no_live_quads().key(live_quads_host())
}

/// Pixel programs that `LARP_KILLS_GO_ON` never takes, whatever it asks (`all` included):
/// with their killed lanes going on, AMD's D3D12 compiler (`amdxc64.dll`) builds a form that
/// removes the device (`0x887A0006`) on RX 7000 and RX 9070 XT (larp #353, larp-amd #119,
/// #476, #479, #493, #526; vodka-rdna e48536bcd1 by VGLALALA, v1.3.3). They keep leaving at
/// the kill, as they do without the switch. `cad3ecfdcdcf2a7d` (the breakable-glass alpha
/// pre-pass) too: the program AMD's compiler crashes on on RX 9060 XT / 9070 XT (larp's layer
/// leaves it out on AMD), and one Macko's hustler-amd beta 2.1 keeps out of its own forms on
/// RX 7000; taken before the switch is on by default for more than RDNA 2 packs (`csr-pack`
/// sets it for `amd-64-rdna2`). Sorted for the binary search.
const KILLS_GO_ON_UNSAFE: [u64; 6] = [
    0x35df_f737_5942_8365,
    0x43fc_2af1_f709_20f1,
    0x59b1_ba49_4f18_c894,
    0xb375_6505_5f2f_7d3b,
    0xc10e_7d95_d826_6d2a,
    0xcad3_ecfd_cdcf_2a7d,
];

/// Whether `hash` is one of [`KILLS_GO_ON_UNSAFE`].
fn kills_go_on_unsafe(hash: u64) -> bool {
    KILLS_GO_ON_UNSAFE.binary_search(&hash).is_ok()
}

/// `LARP_KILLS_GO_ON`: the pixel programs whose killed lanes go on with their quad
/// ([`structure::live_quad_sources`]) that are translated with every lane going on past the
/// kill, the killed ones until the export ([`lower::with_kills_going_on`]). Read as
/// `LARP_NO_LIVE_QUADS` is (`0`, `all`, a list of program hashes); unset, none. It wins over
/// `LARP_NO_LIVE_QUADS` for the programs it takes.
///
/// A third form beside the two of [`NoLiveQuads`]: as the first, a lane that goes on past a
/// kill has its quad partners, so a sample past the kill has its derivatives (with the lanes
/// leaving at the kill, the form an AMD host takes, it has not: the level of detail of a
/// texture sampled past a kill is undefined in the pixels beside a killed one, which shows as
/// coarse blocks around alpha-tested foliage); as the second, no lane reads the live bits of
/// its quad (`isHelperLane`, four `QuadReadLaneAt`) and none leaves at the kill: the two
/// things the first form does where the AMD Windows driver removed the device (#353).
fn kills_go_on() -> &'static NoLiveQuads {
    static ASKED: std::sync::OnceLock<NoLiveQuads> = std::sync::OnceLock::new();
    ASKED.get_or_init(|| read_kills_go_on(std::env::var("LARP_KILLS_GO_ON").ok().as_deref()))
}

/// [`NoLiveQuads`] of a `LARP_KILLS_GO_ON` value: read as `LARP_NO_LIVE_QUADS` is, but with no
/// default by host: unset or not readable, it takes no program on any host.
fn read_kills_go_on(value: Option<&str>) -> NoLiveQuads {
    match read_no_live_quads(value).0 {
        NoLiveQuads::ByHost => NoLiveQuads::None,
        asked => asked,
    }
}

/// `LARP_KILLS_GO_ON` as read, for the log: `all`, a list of hashes, or nothing.
pub fn kills_go_on_key() -> Option<String> {
    kills_go_on().key(false)
}

/// The build 92 jaxe translator switches as they come out on this host (their defaults follow
/// the host: an RDNA card, RDNA 4), for the shader cache's key: `None` when every one is off,
/// so the keys stay as without them; else their names, the ones on.
pub fn jaxe92_key() -> Option<String> {
    let mut on = Vec::new();
    if rdna_float_minmax() {
        on.push("LARP_RDNA_FLOAT_MINMAX");
    }
    if uniform_loads() {
        on.push("LARP_SHADER_UNIFORM_LOADS");
    }
    if mesh_wave32() {
        on.push("LARP_MESH_WAVE32");
    }
    // build 119: follows the host (RDNA 2 only)
    if lmb_rcp_on() {
        on.push("LARP_SHADER_LMB_OPT=rcp");
    }
    // batch D: vodka #3953's fast-math list, RDNA 2 hosts only (off by default)
    if let Some(value) = fast_fp_list::key() {
        on.push(value);
    }
    // build 131: vodka #3969's plain branches on every AMD host (on by default there)
    if amd_plain_branches() {
        on.push("LARP_AMD_PLAIN_BRANCHES");
    }
    // build 130: `LARP_EXACT_TRIG=all_fast` takes the hardware's turns on RDNA 2 hosts only
    if let Some(value) = exact_trig::key() {
        on.push(value);
    }
    if on.is_empty() { None } else { Some(on.join(",")) }
}

/// The host [`NoLiveQuads::ByHost`] takes programs on: an AMD card under Windows only. The
/// device losses it avoids were AMD's Windows driver's (`amdxc64`); under Wine the programs go
/// to vkd3d-proton and RADV/ACO, which run the first form, and the other form there gives the
/// quad partners of killed lanes undefined derivatives (rainbow glass and lamps on an RX 9070 XT
/// under Proton). As `LARP_LOOP_EXIT` and `LARP_JOIN_EDGES`, measured on Windows only.
fn live_quads_host() -> bool {
    lower::host_is_amd() && !on_wine()
}

/// [`translate`] with every pixel program's killed lanes leaving at the kill, whatever
/// `LARP_NO_LIVE_QUADS` says: the form [`NoLiveQuads`] picks, for tools and tests.
pub fn translate_leaving_at_kills(container: &[u8]) -> Result<HostShader, ShaderError> {
    let c = Container::parse(container)?;
    let native = translated_program(&c)?;
    let p = crate::spill::build(&native)?;
    FELL_BACK.with(|f| f.set(None));
    structure::without_live_quads(|| translate_structured(&c, &native, &p))
}

/// [`translate`] with every lane of a pixel program going on past its kills, whatever the
/// switches say: the form `LARP_KILLS_GO_ON` picks, for tools and tests.
pub fn translate_going_on_past_kills(container: &[u8]) -> Result<HostShader, ShaderError> {
    let c = Container::parse(container)?;
    let native = translated_program(&c)?;
    let p = crate::spill::build(&native)?;
    FELL_BACK.with(|f| f.set(None));
    lower::with_kills_going_on(|| translate_structured(&c, &native, &p))
}

/// [`translate`] of the program built. A pixel program whose killed lanes go on with their
/// quad ([`structure::live_quad_sources`]) and does not translate so is translated with them
/// leaving at the kill ([`structure::without_live_quads`]), as before they went on; so is
/// one `LARP_NO_LIVE_QUADS` takes ([`NoLiveQuads`]), without the first form being tried.
fn translate_built(c: &Container, native: &NativeProgram, p: &ir::Program) -> Result<HostShader, ShaderError> {
    FELL_BACK.with(|f| f.set(None));
    if native.stage != HwStage::Ps {
        // Whole-quad mode is a pixel program's: no other stage has a kill that goes on.
        return structure::without_live_quads(|| translate_structured(c, native, p));
    }
    let hash = by_hash::hash(c);
    if kills_go_on().takes(false, hash)
        && !kills_go_on_unsafe(hash)
        && !structure::live_quad_sources(p).is_empty()
    {
        // Every lane goes on past the kills; a program that does not translate so leaves at
        // them, as one that does not translate in the first form does.
        return match lower::with_kills_going_on(|| translate_structured(c, native, p)) {
            Err(e) => {
                FELL_BACK.with(|f| f.set(Some(e)));
                structure::without_live_quads(|| translate_structured(c, native, p))
            }
            r => r,
        };
    }
    if no_live_quads().takes(live_quads_host(), by_hash::hash(c)) && !structure::live_quad_sources(p).is_empty() {
        return structure::without_live_quads(|| translate_structured(c, native, p));
    }
    match translate_structured(c, native, p) {
        Err(e) if !structure::live_quad_sources(p).is_empty() => {
            FELL_BACK.with(|f| f.set(Some(e)));
            structure::without_live_quads(|| translate_structured(c, native, p))
        }
        r => r,
    }
}

thread_local! {
    /// Why the last [`translate_built`] on this thread left its killed lanes leaving at the
    /// kill, if it did ([`live_quads_fell_back`]).
    static FELL_BACK: std::cell::Cell<Option<ShaderError>> = const { std::cell::Cell::new(None) };
}

/// Whether the last translation on this thread fell back to killed lanes leaving at the kill,
/// with the error of the attempt that had them go on; taken once.
pub fn live_quads_fell_back() -> Option<ShaderError> {
    FELL_BACK.take()
}

/// The kills of the last emission on this thread ([`emit`]) whose branch a lane takes by its
/// quad ([`structure::live_quad_sources`]): those where a quad with no live lane leaves, and
/// those where every lane goes on (the kill sits where a quad's lanes may be apart).
pub fn live_quads_lowered() -> [u32; 2] {
    lower::take_live_quads()
}

/// The kills of `container`'s pixel program whose killed lanes go on with their quad
/// ([`structure::live_quad_sources`]): mask operations whose result an `s_wqm` reads and whose
/// SCC a branch reads. Zero for any other program, and for one that does not build.
pub fn live_quad_kills(container: &[u8]) -> usize {
    let Ok(c) = Container::parse(container) else { return 0 };
    let Ok(native) = translated_program(&c) else { return 0 };
    if native.stage != HwStage::Ps {
        return 0;
    }
    let Ok(p) = crate::spill::build(&native) else { return 0 };
    let sources = structure::live_quad_sources(&p);
    let read: std::collections::HashSet<_> = p
        .blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter(|i| i.name().starts_with("s_cbranch_scc"))
        .filter_map(|i| i.read(ir::Reg::Scc))
        .collect();
    p.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter(|i| i.write(ir::Reg::Scc).is_some_and(|s| read.contains(&s)))
        .filter(|i| i.writes.iter().any(|&(r, v)| matches!(r, ir::Reg::S(_)) && sources.contains(&v)))
        .count()
}

/// The instructions of `container`'s program that read other lanes as the console's lanes:
/// [pixel reads within a quad, compute samples with implicit derivatives, `ds_bpermute_b32` in a
/// compute wave of 64] ([`lower::lane_reads`]). Zeros for a program that does not build.
pub fn lane_reads(container: &[u8]) -> [usize; 3] {
    let Ok(c) = Container::parse(container) else { return [0; 3] };
    let Ok(native) = translated_program(&c) else { return [0; 3] };
    let Ok(p) = crate::spill::build(&native) else { return [0; 3] };
    lower::lane_reads(&p, native.stage, native.wave64)
}

/// [`translate_built`] of one structurisation.
fn translate_structured(c: &Container, native: &NativeProgram, p: &ir::Program) -> Result<HostShader, ShaderError> {
    // Structurisation first: tracing per-lane descriptors needs it (its
    // failure is reported after the earlier stages').
    let st = structure::structure(p);
    let res = resource::track(p, &native.layout, native.stage, st.as_ref().ok())?;
    let io = io::raise(p, native)?;
    let st = st?;
    emit(c, native, p, &st, &io, &res)
}

/// Emits a program whose earlier stages already ran.
pub fn emit(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    st: &structure::Structured,
    io: &io::Io,
    res: &resource::Resources,
) -> Result<HostShader, ShaderError> {
    let _zone = csr_tracy::zone!("shader: emit");
    ir::with_gone(by_hash::stripped_gone(c), || {
        let rewritten = (native.stage == HwStage::Cs && execz_barrier())
            .then(|| ir::reconverge_entry_barrier(p))
            .flatten()
            .and_then(|program| {
                // Splitting a scalar assignment and its use at the barrier hides
                // the original join. Test the same EXEC wave-wide on both sides
                // of the meeting, which every thread reaches unconditionally.
                let structured = if lower::escaping_execz_branches(p, st).contains(&0) {
                    let ir::Exit::Branch { taken: meeting, .. } = program.blocks[0].exit else { return None };
                    structure::structure_wide(&program, &[0, meeting].into_iter().collect()).ok()?
                } else {
                    structure::structure(&program).ok()?
                };
                let tracked = resource::track(&program, &native.layout, native.stage, Some(&structured)).ok()?;
                let raised = io::raise(&program, native).ok()?;
                Some((program, structured, raised, tracked))
            });
        let (p, st, io, res) = match rewritten.as_ref() {
            Some((program, structured, raised, tracked)) => (program, structured, raised, tracked),
            None => (p, st, io, res),
        };
        match emit_forms(c, native, p, st, io, res) {
            // A descriptor only measured: once more with eight-dword loads taken for 2D
            // images ([`lower::with_measured_descriptors`]).
            Err(ShaderError::Unsupported { what, .. }) if what == lower::ONLY_DATA => {
                lower::with_measured_descriptors(|| emit_forms(c, native, p, st, io, res))
            }
            r => r,
        }
    })
}

/// [`emit`]: the forms tried.
fn emit_forms(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    st: &structure::Structured,
    io: &io::Io,
    res: &resource::Resources,
) -> Result<HostShader, ShaderError> {
    // (what an earlier program's lowering on this thread left behind)
    lower::take_needs();
    lower::take_live_quads();
    lower::take_lds_bounded();
    lower::take_diag();
    lower::take_loop_barriers();
    // the rules of this one program, for every form of it tried below
    let _rules = by_hash::enter(by_hash::rules(c));
    let hash = by_hash::hash(c);
    let _hash = by_hash::enter_hash(hash);
    // and whether its heap indices are all marked non-uniform (`LARP_HEAP_NONUNIFORM`), decided
    // once here rather than at each heap handle
    let _heap_nonuniform = lower::enter_heap_nonuniform(hash);
    // and its lowering details by its own hash ([`by_hash::Lowering`])
    let _lowering = by_hash::enter_lowering(by_hash::lowering(c));
    let mark = LOOP_BARRIER_FORMS.with_borrow(Vec::len);
    let chosen = forms(c, native, p, st, io, res);
    // A group of one console wave runs as the console runs it, with two console lanes to a host
    // thread ([`lane_pairs`]), when the form chosen kept group barriers in a loop each lane
    // leaves on its own ([`LOOP_BARRIER_FORMS`]). The group is then one host wave, and no
    // barrier waits for another wave; on a host of 32-lane waves, a program whose lane pairs
    // are refused is refused ([`paired_or_refused`]). A form that was tried and dropped does
    // not count.
    // CS_Tiling_Generate_Opaque (2cc4c197ee29e291) has such a form, and the form it keeps has
    // no such loop.
    // (`LARP_ONE_WAVE_PAIRS=0`: the chosen form as before this change)
    let kept = one_wave_pairs()
        && matches!(&chosen, Ok(shader)
            if LOOP_BARRIER_FORMS.with_borrow(|forms| forms[mark..].contains(&shader.dxil)));
    let paired = (kept && one_console_wave(native)).then(|| lane_pairs(c, native, p));
    LOOP_BARRIER_FORMS.with_borrow_mut(|forms| forms.truncate(mark));
    paired_or_refused(chosen, paired, by_hash::hash(c), lower::host_max_wave_is_32())
}

/// What [`emit_forms`] returns for the form it chose (`chosen`), given `paired`: the program as lane
/// pairs ([`lane_pairs`]), tried only when the chosen form runs a group of one console wave as
/// two host waves of 32 lanes with group barriers in a loop each lane leaves on its own. Without
/// it, the chosen form. With it, the paired form, or, where the pairing is refused, an
/// [`ShaderError::Unsupported`] naming the program (`hash`, [`by_hash::hash`]) and both
/// causes: the chosen form's two host waves pass those barriers a different number of times,
/// and can wait for each other for good. A paired form that asks for 64-lane waves counts as a
/// refusal: it is no single 32-lane host wave. Where the host itself runs waves of 32
/// (`host_wave32`, [`lower::host_max_wave_is_32`]) that is the whole rule. On a host of 64-lane
/// waves, which retries a program that fails at 64 lanes with the forms for 32, a pairing that
/// succeeds still gives the paired form, and a refusal falls back to the chosen form rather
/// than failing the retry.
fn paired_or_refused(
    chosen: Result<HostShader, ShaderError>,
    paired: Option<Result<(HostShader, Option<u32>), ShaderError>>,
    hash: u64,
    host_wave32: bool,
) -> Result<HostShader, ShaderError> {
    // [`emit`] retries a refusal naming a descriptor read only as data ([`lower::ONLY_DATA`])
    // with measured descriptors: the lane-pair refusal is kept, at its own place, rather than
    // wrapped in the refusal below that names something else.
    let data_refusal = paired.as_ref().and_then(lane_pair_data_refusal);
    let why = match paired {
        None => return chosen,
        Some(Ok((shader, wave))) if wave != Some(64) => return Ok(shader),
        // (a 64-lane host's retry with the forms for 32 lanes: a refusal is main's fallback)
        Some(_) if !host_wave32 => return chosen,
        Some(Ok(_)) => "the paired form asks for 64-lane waves".to_owned(),
        Some(Err(ShaderError::Unsupported { what, .. })) => what.to_owned(),
        Some(Err(e)) => e.to_string(),
    };
    settled(
        Err(ShaderError::Unsupported {
            offset: 0,
            what: kept_text(format!(
                "program {hash:016x}: a group barrier in a loop each lane leaves on its own, in a group of one \
                 console wave run as two 32-lane host waves; lane pairs refused: {why}"
            )),
        }),
        data_refusal,
    )
}

/// `text` as the `&'static str` a [`ShaderError`] holds: each distinct text is allocated once
/// and kept for the life of the process (one per program [`paired_or_refused`] refuses).
fn kept_text(text: String) -> &'static str {
    static KEPT: std::sync::Mutex<std::collections::BTreeSet<&'static str>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut kept = KEPT
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(&known) = kept.get(text.as_str()) {
        return known;
    }
    let new: &'static str = Box::leak(text.into_boxed_str());
    kept.insert(new);
    new
}

/// Whether `native` is a compute program whose thread group is one console wave of 64 lanes:
/// what [`emit_forms`] may take as lane pairs once it has lowered the program. Its translation
/// then depends on `bitcode/pairs.rs` too, which [`by_hash::rules_for`] keys for such a program
/// with a loop.
pub(super) fn one_console_wave(native: &NativeProgram) -> bool {
    native.wave64
        && matches!(native.io,
            crate::native::StageIo::Cs(cs) if cs.threads.iter().product::<u32>() == 64)
}

thread_local! {
    /// The DXIL of each form that [`emit_program`] lowered on this thread with group barriers
    /// kept in a loop each lane leaves on its own ([`lower::take_loop_barriers`]). [`emit_forms`]
    /// looks for the form it chose here.
    static LOOP_BARRIER_FORMS: std::cell::RefCell<Vec<Vec<u8>>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// [`emit_forms`] under the program's rules: each form in its turn.
fn forms(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    st: &structure::Structured,
    io: &io::Io,
    res: &resource::Resources,
) -> Result<HostShader, ShaderError> {
    if let crate::native::StageIo::Cs(compute) = native.io
        && execz_barrier()
    {
        let mut wide = lower::escaping_execz_branches(p, st);
        wide.extend(st.wide.iter().copied());
        if !wide.is_empty() {
            if compute.threads.iter().product::<u32>() > (if native.wave64 { 64 } else { 32 })
                && lower::unsafe_scalar_widening(p, &wide)
            {
                return Err(ShaderError::Unsupported { offset: 0, what: "a wave-wide EXECZ branch can bypass a group barrier" });
            }
            if native.wave64 && host_uses_wave32() && compute.threads.iter().product::<u32>() > 64
                && wide.iter().any(|&block| block != 0)
                && lower::branch_regions(st, true).is_none_or(|regions| regions.iter().any(|(_, region)| wide.iter().any(|&block| region[block]))) {
                return Err(ShaderError::Unsupported { offset: 0, what: "a split-wave scalar vote without group convergence" });
            }
            let exact = structure::structure_wide(p, &wide)?;
            let tracked = resource::track(p, &native.layout, native.stage, Some(&exact))?;
            #[cfg(test)]
            WIDENED.set(wide.len());
            return emit_program(c, native, p, &exact, io, &tracked).map(|(shader, _)| shader);
        }
    }
    // A program named in [`by_hash`]: each host wave as a wave of its own, where its wave-wide
    // values are the allocation idiom's ([`lower::wave_local`]), before the form that has the
    // two host waves exchange them.
    if by_hash::rule(c) == Some(by_hash::Rule::LocalWaves)
        && native.stage == HwStage::Cs
        && native.wave64
        && host_uses_wave32()
        && lower::wave_local(p, st).is_ok()
    {
        let local = lower::with_local_waves(|| emit_program(c, native, p, st, io, res));
        if matches!(&local, Ok((_, wave)) if *wave != Some(64)) {
            return local.map(|(shader, _)| shader);
        }
    }
    let original = emit_program(c, native, p, st, io, res);
    // A console wave64 compute program on a host that runs the console's waves (64 lanes,
    // AMD) refused where not every lane runs: once more without its early-outs, then
    // without its skips, as the 32-lane forms below do. Only for programs that do not
    // translate otherwise; every other program's translation stays as it was.
    if !host_uses_wave32()
        && native.stage == HwStage::Cs
        && native.wave64
        && matches!(&original, Err(ShaderError::Unsupported { what, .. }) if lower::needs_every_lane(what))
    {
        // A lane mask with lanes elsewhere read as data: the one host wave is the console's
        // wave, so the mask's number is what the scalar operations that wrote it make
        // ([`lower::with_mask_numbers`]). (`LARP_MASK_NUMBERS=0`: as before.)
        if mask_numbers()
            && matches!(&original, Err(ShaderError::Unsupported { what, .. }) if *what == lower::MASK_ELSEWHERE)
        {
            let again = lower::with_mask_numbers(|| emit_program(c, native, p, st, io, res));
            if again.is_ok() {
                return again.map(|(shader, _)| shader);
            }
        }
        for form in [ir::without_early_outs(p), ir::without_skips(p, false), ir::without_skips(p, true)] {
            let Some(p) = form else { continue };
            let Ok(st) = structure::structure(&p) else { continue };
            let Ok(io) = io::raise(&p, native) else { continue };
            let Ok(res) = resource::track(&p, &native.layout, native.stage, Some(&st)) else { continue };
            let again = emit_program(c, native, &p, &st, &io, &res);
            if again.is_ok() {
                return again.map(|(shader, _)| shader);
            }
        }
    }
    // A console wave64 compute program on a host of 32-lane waves that
    // still needs 64 lanes, or whose cross-lane code sits where not every
    // lane runs: once more with its early-outs left out
    // ([`ir::without_early_outs`]), which is what usually keeps the whole
    // body from being a block every lane runs.
    let stuck = match &original {
        Ok((_, wave)) => *wave == Some(64),
        Err(ShaderError::Unsupported { what, .. }) => lower::needs_every_lane(what),
        Err(_) => false,
    };
    // (a mask with lanes elsewhere is only helped by the exact forms: not by each half-wave
    // on its own)
    let exact_only = matches!(&original, Err(ShaderError::Unsupported { what, .. }) if *what == lower::MASK_ELSEWHERE);
    // A lane-pair refusal that names a descriptor read only as data ([`lower::ONLY_DATA`]):
    // [`emit`] retries on that refusal alone, so it must reach the program's final result
    // rather than be dropped here when the paired form does not take the program at 32 lanes.
    let mut paired_err: Option<(usize, &'static str)> = None;
    if stuck && native.stage == HwStage::Cs && native.wave64 && host_uses_wave32() {
        let done = |r: &Result<(HostShader, Option<u32>), ShaderError>| matches!(r, Ok((_, wave)) if *wave != Some(64));
        // A program named in [`by_hash`]: as the console runs it, two console lanes to a
        // host thread ([`lane_pairs`]).
        // (and on a host of 32-lane waves the programs `by_hash::pairs_first` names, before their
        // own rule below)
        if by_hash::rule(c) == Some(by_hash::Rule::LanePairs) || by_hash::pairs_first(c) {
            let paired = lane_pairs(c, native, p);
            if done(&paired) {
                return paired.map(|(shader, _)| shader);
            }
            paired_err = lane_pair_data_refusal(&paired);
        }
        // Each host wave as a wave of its own (`lower::with_local_waves`),
        // for programs still stopped where not every lane runs. Where the
        // wave operations are the allocation idiom ([`lower::wave_local`])
        // that is exact. Other programs are taken the same way last of all,
        // each half-wave giving its own results (approximate: a tile-wide
        // result becomes two half-tile ones).
        let idiom = |p: &ir::Program, st: &structure::Structured| match lower::wave_local(p, st) {
            Ok(()) => true,
            Err(_) => false,
        };
        // The program in two other forms: without its early-outs, and
        // without any branch that only skips code no lane is left for.
        let form = |p: Option<ir::Program>| {
            p.and_then(|p| {
                let st = structure::structure(&p).ok()?;
                let io = io::raise(&p, native).ok()?;
                let res = resource::track(&p, &native.layout, native.stage, Some(&st)).ok()?;
                Some((p, st, io, res))
            })
        };
        // A program named in [`by_hash`]: as the console runs it. No skip is left out (a
        // lane the console keeps out of a region stays out of it), the per-lane branches
        // around its cross-lane code are the whole wave's ([`widen`]), and the two host
        // waves exchange there.
        if by_hash::rule(c) == Some(by_hash::Rule::WaveWide) {
            let again = widen(c, native, p, false, Some((st, io, res)));
            if done(&again) {
                return again.map(|(shader, _)| shader);
            }
        }
        // A program named in [`by_hash`]: as the console runs it. No skip is left out (a
        // lane the console keeps out of a region stays out of it), the per-lane branches
        // around its cross-lane code are the whole wave's ([`widen`]), the two host waves
        // exchange there, and first-lane reads of values made of scalars need no exchange
        // ([`lower::with_made`]).
        if by_hash::rule(c) == Some(by_hash::Rule::WaveWideMade) {
            let again = lower::with_made(|| widen(c, native, p, false, Some((st, io, res))));
            if done(&again) {
                return again.map(|(shader, _)| shader);
            }
        }
        let forms = [form(ir::without_early_outs(p)), form(ir::without_skips(p, false))];
        for f in &forms {
            if let Some((p, st, io, res)) = f {
                let again = emit_program(c, native, p, st, io, res);
                if done(&again) {
                    return again.map(|(shader, _)| shader);
                }
            }
        }
        // The form with every skip left out that the code after it cannot see
        // ([`ir::without_skips`]): made where it is first tried (below), taken again last.
        let mut deep = None;
        // exact first: each host wave on its own where that is exact (the idiom, every
        // form; no barriers), then the other exact forms; then approximate
        for exact in [true, false] {
            if !exact {
                // Before anything approximate, the exact forms that cost group barriers.
                // Every skip left out that the code after it cannot see
                // ([`ir::without_skips`], `deep`): most of the body is then code every
                // lane runs, where the two host waves can exchange.
                let deep = deep.get_or_insert_with(|| form(ir::without_skips(p, true)));
                if let Some((p, st, io, res)) = &*deep {
                    let again = emit_program(c, native, p, st, io, res);
                    if done(&again) {
                        return again.map(|(shader, _)| shader);
                    }
                }
                // A program named in [`by_hash`]: as the console runs it. The branches around
                // its wave-wide values are taken by the whole console wave ([`widen`], on the
                // program as it is: no skip is left out, so a wave with no lane left for a
                // region stays out of it as on the console), and the two host waves exchange
                // those values there.
                if by_hash::rule(c) == Some(by_hash::Rule::ConsoleBranches) {
                    let again = lower::with_console_branches(|| widen(c, native, p, true, None));
                    if done(&again) {
                        return again.map(|(shader, _)| shader);
                    }
                }
            }
            if exact_only {
                continue;
            }
            // The program as it is before its other forms: a host wave on
            // its own may leave at an early-out as the console's wave does,
            // so nothing is gained by leaving the early-outs out, and
            // without them the lanes and groups the console drops after a
            // few loads walk every loop on whatever their records hold
            // (CS_Prop_BatchCull and CS_Tree_BatchCull: counts and offsets
            // read from the heap, in loops nested three deep).
            if idiom(p, st) == exact {
                let local = lower::with_local_waves(|| emit_program(c, native, p, st, io, res));
                if done(&local) {
                    return local.map(|(shader, _)| shader);
                }
            }
            for f in &forms {
                if let Some((p, st, io, res)) = f
                    && idiom(p, st) == exact
                {
                    let local = lower::with_local_waves(|| emit_program(c, native, p, st, io, res));
                    if done(&local) {
                        return local.map(|(shader, _)| shader);
                    }
                }
            }
        }
        if !exact_only {
            // Last: every mask and lane read per host wave.
            for f in &forms {
                if let Some((p, st, io, res)) = f {
                    let local = lower::with_local_waves_any(|| emit_program(c, native, p, st, io, res));
                    if done(&local) {
                        return local.map(|(shader, _)| shader);
                    }
                }
            }
            let local = lower::with_local_waves_any(|| emit_program(c, native, p, st, io, res));
            if done(&local) {
                return local.map(|(shader, _)| shader);
            }
        }
        // Last of all: the per-lane branches around the places still stopped taken as the
        // console takes them, by the whole wave at once ([`widen`]), at two group barriers per
        // such branch, for a program every other form left at 64 lanes. It comes after every
        // other form because it puts group barriers inside branches and loops, and four runs
        // lost the card in a submission of two programs that had just moved to it
        // (`ptfx_CS_lightAtlas_Sprite` and `_Trail`); those programs are taken by an earlier
        // form and never get here. A program left at 64 lanes is refused by a host of 32-lane
        // waves (its pipeline fails, E_INVALIDARG on an RTX 5070), so it never runs either
        // way. On an RTX 5070 this brings `CS_Tiling_Generate_Opaque` and `CS_Visibility` to
        // 32 lanes.
        let deep = deep.get_or_insert_with(|| form(ir::without_skips(p, true)));
        let bases = [
            deep.as_ref().map(|f| &f.0),
            forms[1].as_ref().map(|f| &f.0),
            forms[0].as_ref().map(|f| &f.0),
            Some(p),
        ];
        if let Some(base) = bases.into_iter().flatten().next() {
            let first = std::ptr::eq(base, p).then_some((st, io, res));
            let again = widen(c, native, base, false, first);
            if done(&again) {
                return again.map(|(shader, _)| shader);
            }
        }
        // Still at 64 lanes: the host refuses the pipeline (E_INVALIDARG) and the program
        // never runs. Once more without the cautious half of the stall guard of
        // `ir::without_skips` (a skip kept in front of any region that reads lanes and has a
        // loop; one in front of a loop that provably never ends for an empty wave stays): with
        // it CS_CalcRasterClassificationListCounts (eae3498e6553afa8) and its two variants
        // (67353810417f6c19, 4e9b58cc637d9272) keep the skip in front of the thread-0 prefix sum
        // over the group's waves (0xfb8 in eae3...), whose two loops are bounded by scalar
        // counters and end on any wave, and an RTX 4070 refused all three.
        if matches!(&original, Ok((_, Some(64)))) {
            if ir::stall_guard_off() {
                ir::note_still_wide();
            } else {
                let (again, wide) =
                    ir::without_stall_guard(|| emit_forms(c, native, p, st, io, res));
                if again.is_ok() && !wide {
                    return again;
                }
            }
        }
    }
    // SCC of a mask operation joined with a scalar test behind a per-lane skip (the 32-lane
    // trace programs), or a scalar descriptor joined there (`lower::Lower::split_join`): right
    // once the wave takes that skip together ([`widen`]; the lowering has named the skipped
    // blocks).
    let original = match original {
        Err(ShaderError::Unsupported { what, .. })
            if native.stage == HwStage::Cs && what == lower::LANE_MASK =>
        {
            let initial_needs = lower::take_needs();
            let initial_wide = if initial_needs.is_empty() {
                Vec::new()
            } else {
                lower::branches_around_of(p, st, res, &initial_needs).unwrap_or_default()
            };
            let again = widen_with(c, native, p, false, initial_wide, Some((st, io, res)));
            match again {
                Ok(_) => again,
                // (a descriptor joined after a per-lane skip: each lane's own, non-uniform,
                // rather than no translation)
                Err(_) => lower::with_split_joins(|| emit_program(c, native, p, st, io, res)),
            }
        }
        other => other,
    };
    let original = original.map(|(shader, _)| shader);
    // Retry unsupported programs only. Threading can separate an unknown
    // register value from its apparent use on a mutually exclusive path.
    if !matches!(original, Err(ShaderError::Unsupported { .. })) {
        return settled(original, paired_err);
    }
    let edges = threading::constant_edges(p, st);
    if edges.is_empty() {
        return settled(original, paired_err);
    }
    let threaded = (|| -> Result<HostShader, ShaderError> {
        let p = ir::thread_edges(p, &edges)?;
        let st = structure::structure(&p)?;
        let io = io::raise(&p, native)?;
        let res = resource::track(&p, &native.layout, native.stage, Some(&st))?;
        match emit_program(c, native, &p, &st, &io, &res) {
            // (a descriptor joined after a per-lane skip, as above: each lane's own rather than
            // no translation)
            Err(ShaderError::Unsupported { what, .. }) if what == lower::LANE_MASK => {
                lower::with_split_joins(|| emit_program(c, native, &p, &st, &io, &res))
            }
            r => r,
        }
        .map(|(shader, _)| shader)
    })();
    settled(threaded, paired_err)
}

#[cfg(test)]
thread_local! {
    /// How many branches the last [`widen`] on this thread took wave-wide, for tests.
    pub(super) static WIDENED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The refusal text of [`BARRIER_IN_WIDE`].
const BARRIER_IN_WIDE_WHAT: &str =
    "a group barrier in a wave-wide branch in a thread group of several console waves";

/// What [`widen`] stops with for a group barrier in a widened branch's region in a thread group
/// of several console waves.
const BARRIER_IN_WIDE: ShaderError = ShaderError::Unsupported {
    offset: 0,
    what: BARRIER_IN_WIDE_WHAT,
};

/// Whether a group barrier (`s_barrier`) is in a widened branch's region or its loop header
/// reached again from that region. With an indirect exit, any group barrier is considered guarded.
fn barrier_in_wide(
    p: &ir::Program,
    st: &structure::Structured,
    wide: &std::collections::HashSet<usize>,
) -> bool {
    let barrier = |blk: &ir::Block| blk.insts.iter().any(|i| i.name() == "s_barrier");
    if wide.is_empty() || !p.blocks.iter().any(barrier) {
        return false;
    }
    let Some(regions) = lower::branch_regions(st, true) else {
        return true;
    };
    let can_reach = |starts: &[usize], target: usize| -> bool {
        let mut seen = vec![false; st.exits.len()];
        let mut stack = Vec::new();
        for &from in starts {
            match st.exits.get(from) {
                Some(&structure::LaneExit::Jump(t)) => stack.push(t),
                Some(&structure::LaneExit::Branch { taken, not_taken, .. }) => {
                    stack.push(taken);
                    stack.push(not_taken);
                }
                Some(&structure::LaneExit::Indirect) => return true,
                _ => {}
            }
        }
        while let Some(u) = stack.pop() {
            if u == target {
                return true;
            }
            if u >= seen.len() {
                return true;
            }
            if seen[u] {
                continue;
            }
            seen[u] = true;
            match st.exits[u] {
                structure::LaneExit::Jump(t) => stack.push(t),
                structure::LaneExit::Branch { taken, not_taken, .. } => {
                    stack.push(taken);
                    stack.push(not_taken);
                }
                structure::LaneExit::Indirect => return true,
                _ => {}
            }
        }
        false
    };
    regions.into_iter().filter(|(b, _)| wide.contains(b)).any(|(d, region)| {
        region
            .iter()
            .enumerate()
            .any(|(blk, &inside)| inside && p.blocks.get(blk).is_some_and(barrier))
            || (p.blocks.get(d).is_some_and(barrier)
                && (region.get(d).copied().unwrap_or(true) || {
                    let starts: Vec<usize> = (0..st.exits.len())
                        .filter(|&b| b == d || region.get(b).copied().unwrap_or(true))
                        .collect();
                    can_reach(&starts, d)
                }))
    })
}

/// `p` (a console wave64 compute program on a host of 32-lane waves) with the per-lane
/// branches around its cross-lane code taken wave-wide ([`structure::structure_wide`]): the
/// lowering names the blocks where the two host waves must meet and could not
/// (`lower::take_needs`), the branches whose regions hold them are widened, and so on until
/// it translates or a branch cannot be widened. Only where a thread group is one console
/// wave: with several, the waves of a group would decide differently and a barrier inside
/// such a branch would wait for threads that never come.
///
/// A program whose console waves are the host's (the first arm of [`widen_with`]) is taken
/// wave-wide in a group of several waves too: each wave then takes a widened branch on its
/// own, as the console's waves do, and nothing has the waves meet. That holds only while no
/// group barrier (`s_barrier`) stands in a widened branch's region or a loop header it can
/// reach again. A wave that skips the region or exits the loop could leave the others waiting.
/// Widening then stops with [`BARRIER_IN_WIDE`] and `emit_forms` tries the program's other forms.
///
/// `per_lane_resources`: the resources are tracked on the per-lane form of the program
/// instead of the widened one. A waterfall loop is proven on what a lane knows where it
/// enters the loop ([`resource::track`]); inside a widened branch a lane knows nothing of
/// its own EXEC bit, the proof fails, and the loop's first-lane read would be exchanged
/// between the host waves inside a loop each lane leaves on its own. The loop is the same
/// console code either way: a lane in EXEC is served on the pass that reads its own value,
/// and a lane outside EXEC (which the per-lane form does not bring there) has every
/// instruction of the loop masked off and leaves after one pass.
fn widen(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    per_lane_resources: bool,
    first: Option<(&structure::Structured, &io::Io, &resource::Resources)>,
) -> Result<(HostShader, Option<u32>), ShaderError> {
    widen_with(c, native, p, per_lane_resources, Vec::new(), first)
}

/// [`widen`], with the branches of `initial_wide` wide from the first round on (stopping with
/// [`BARRIER_IN_WIDE`] on the first round too when one holds a group barrier in a group of
/// several console waves). `first`: the caller's structure, IO and resources of `p`
/// (`structure(p)`, no branch wide), taken for the first round when it has none wide rather
/// than made again.
fn widen_with(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    per_lane_resources: bool,
    initial_wide: Vec<usize>,
    first: Option<(&structure::Structured, &io::Io, &resource::Resources)>,
) -> Result<(HostShader, Option<u32>), ShaderError> {
    const NOT: ShaderError = ShaderError::Unsupported {
        offset: 0,
        what: "wave-wide branches in a thread group of several console waves",
    };
    #[cfg(test)]
    WIDENED.set(0);
    match native.io {
        // (a program whose waves are the host's meets no one: no barrier, any group)
        crate::native::StageIo::Cs(_) if !(native.wave64 && host_uses_wave32()) => {}
        crate::native::StageIo::Cs(cs) if cs.threads.iter().product::<u32>() == 64 => {}
        _ => return Err(NOT),
    }
    // (a thread group of several console waves: see `widen`)
    let several_waves = match native.io {
        crate::native::StageIo::Cs(cs) => {
            cs.threads.iter().product::<u32>() > if native.wave64 { 64 } else { 32 }
        }
        _ => false,
    };
    let mut wide: std::collections::HashSet<usize> = initial_wide.into_iter().collect();
    let per_lane = if per_lane_resources {
        let st = structure::structure(p)?;
        Some(resource::track(p, &native.layout, native.stage, Some(&st))?)
    } else {
        None
    };
    // (a first round with no branch wide is `structure(p)`: the caller's, when it has it)
    let mut first = first.filter(|_| !per_lane_resources && wide.is_empty());
    loop {
        let (made_st, made_io, tracked);
        let (st, io, res) = match first.take() {
            Some(f) => f,
            None => {
                made_st = structure::structure_wide(p, &wide)?;
                made_io = io::raise(p, native)?;
                let res = match &per_lane {
                    Some(res) => res,
                    None => {
                        tracked = resource::track(p, &native.layout, native.stage, Some(&made_st))?;
                        &tracked
                    }
                };
                (&made_st, &made_io, res)
            }
        };
        if several_waves && barrier_in_wide(p, st, &wide) {
            #[cfg(test)]
            WIDENED.set(0);
            return Err(BARRIER_IN_WIDE);
        }
        lower::take_needs();
        let r = emit_program(c, native, p, st, io, res);
        let needs = lower::take_needs();
        // (or translated for 64-lane waves still: shared memory read and written where not
        // every lane runs, whose blocks the lowering names too)
        let stuck = matches!(&r, Err(ShaderError::Unsupported { what, .. })
                if lower::needs_every_lane(what) || *what == lower::LANE_MASK && !needs.is_empty())
            || matches!(&r, Ok((_, Some(64)))) && !needs.is_empty();
        if !stuck {
            // The console-wave form ([`lower::with_made`]) gives every thread the console
            // wave's scalars only if none written where some lanes run is read where the
            // others run too (a thread that skipped the writer would hold another value):
            // refused otherwise.
            if lower::made_on() && r.is_ok() {
                let escapes = lower::scalar_escapes(p, st);
                if escapes.is_none_or(|e| !e.is_empty()) {
                    return Err(ShaderError::Unsupported {
                        offset: 0,
                        what: "a scalar written where some lanes run, read where the others run",
                    });
                }
            }
            #[cfg(test)]
            WIDENED.set(wide.len());
            return r;
        }
        let more: Vec<usize> = lower::branches_around_of(p, st, res, &needs)
            .unwrap_or_default()
            .into_iter()
            .filter(|b| !wide.contains(b))
            .collect();
        if more.is_empty() {
            #[cfg(test)]
            WIDENED.set(wide.len());
            return r;
        }
        wide.extend(more);
    }
}

/// The bits of a corner's vertex index in a mesh primitive export. GFX10 NGG gives each
/// corner ten bits: a 9-bit index and above it the corner's edge flag (bits 9, 19 and 29),
/// which is no part of the index (bit 31 is the null primitive). Taking all ten bits as the
/// index named a vertex past the declared count for a primitive with an edge flag set, which
/// was culled. From Legend f02a1fd (the switch that chose this, `LARP_MESH_EDGE_FLAGS`, is
/// gone).
const CORNER_INDEX_MASK: u32 = 0x1FF;

/// A console wave64 compute program for a host of 32-lane waves, exact and without a group
/// barrier in its body: the program as the console runs it, each host thread running two
/// console lanes.
///
/// Every branch on a lane mask is taken by the whole wave ([`structure::structure_wide`]
/// with all of them), so the lanes of a wave stay together from the first instruction to the
/// last as on the console, EXEC is a guard on each vector instruction, and a scalar register
/// holds the wave's one value. Lowered as for a host of 64-lane waves, that is the console's
/// program lane for lane. [`lower::with_lane_pairs`] then gives each host thread lanes `n` and
/// `n + 32` of a console wave: a host wave of 32 holds all 64, and a ballot, a reduction, a
/// first-lane read is the console wave's without anything crossing between host waves.
///
/// For a thread group of whole console waves that uses no group memory (the console waves of
/// a group then share nothing; each is a host wave of the group's `threads / 2` host
/// threads), or a group of one console wave that does: it is the one host wave, so each
/// lane of a pair reads and writes its own addresses of the group memory in the console's
/// order, and a group barrier, which all its threads reach together, is kept.
fn lane_pairs(c: &Container, native: &NativeProgram, p: &ir::Program) -> Result<(HostShader, Option<u32>), ShaderError> {
    let per_lane = structure::structure(p)?;
    let wide: std::collections::HashSet<usize> =
        (0..p.blocks.len()).filter(|&b| per_lane.wave_any.get(b).copied().flatten().is_some()).collect();
    let st = structure::structure_lane_pairs(p, &wide)?;
    let io = io::raise(p, native)?;
    let res = resource::track(p, &native.layout, native.stage, Some(&st))?;
    lower::take_needs();
    let r = lower::with_lane_pairs(|| emit_program(c, native, p, &st, &io, &res));
    lower::take_needs();
    r
}

/// The refusal [`lane_pairs`] gives when it is the one [`emit`] retries: a descriptor read
/// only as data ([`lower::ONLY_DATA`]), with the place it was refused at. Every other refusal names
/// nothing the retry acts on, and a success refuses nothing, so both give none and the later forms
/// keep their own refusals.
/// (from larpcity cea2c61308, #6509: Yahia Kemari, vanya890)
fn lane_pair_data_refusal(
    paired: &Result<(HostShader, Option<u32>), ShaderError>,
) -> Option<(usize, &'static str)> {
    match paired {
        Err(ShaderError::Unsupported { offset, what }) if *what == lower::ONLY_DATA => {
            Some((*offset, *what))
        }
        _ => None,
    }
}

/// The program's final result with a lane-pair [`lower::ONLY_DATA`] refusal preferred over any
/// other refusal, at the place that refusal was given: [`emit`] retries that refusal alone
/// with [`lower::with_measured_descriptors`], and `MEASURED` is set only there, so dropping it here
/// would leave the retry never taken. A success and a refusal with no such lane-pair refusal pass
/// through as they are.
fn settled(
    r: Result<HostShader, ShaderError>,
    paired_err: Option<(usize, &'static str)>,
) -> Result<HostShader, ShaderError> {
    match (r, paired_err) {
        (Err(ShaderError::Unsupported { .. }), Some((offset, what))) => {
            Err(ShaderError::Unsupported { offset, what })
        }
        (r, _) => r,
    }
}

/// The translated program, and the wave size it requires of the host.
fn emit_program(
    c: &Container,
    native: &NativeProgram,
    p: &ir::Program,
    st: &structure::Structured,
    io: &io::Io,
    res: &resource::Resources,
) -> Result<(HostShader, Option<u32>), ShaderError> {
    let sig = |fourcc| -> Result<Vec<container::SigElement>, ShaderError> {
        match c.part(fourcc) {
            Some(part) => signature(part.data),
            None => Ok(Vec::new()),
        }
    };
    let pixel = native.stage == HwStage::Ps;
    let mut inputs = sig(FourCC::ISG1)?;
    let mut outputs = sig(FourCC::OSG1)?;
    // Interpolation as the console container's PSV0 declares it, falling back
    // to DXC's defaults when no PSV0 is present; pixel inputs that are read
    // also get the mode their barycentrics say.
    let psv_modes = c
        .part(FourCC::PSV0)
        .and_then(|p| psv_interps(p.data, pixel));
    let interpolated = if pixel { &mut inputs } else { &mut outputs };
    for e in interpolated {
        let from_psv = psv_modes.as_ref().and_then(|m| {
            let key = match e.row {
                Some(r) => (true, r, e.col, 0),
                None => (false, 0, 0, e.kind),
            };
            m.get(&key).copied().filter(|&mode| mode != 0)
        });
        e.interp = from_psv.unwrap_or(match (e.kind, e.comp) {
            (3, _) => 4,
            // Constant, as DXC declares it (the AMD compiler crashed on a
            // front face without a mode).
            (13, _) => 1,
            // Until a read says which mode (`lower`).
            (28, _) => 2,
            (0 | 6 | 7, 9) => 2,
            (0, _) => 1,
            _ => 0,
        });
    }
    // With a conservative depth output (SV_DepthLessEqual, GreaterEqual) DXIL
    // wants the position centroid (or per sample), as DXC declares it then.
    if pixel && outputs.iter().any(|e| matches!(e.kind, 18 | 19)) {
        for e in inputs.iter_mut().filter(|e| e.kind == 3) {
            if !matches!(e.interp, 5 | 7) {
                e.interp = 5;
            }
        }
    }
    // Per-primitive outputs are constant. The console never exports a
    // primitive id or cull flag a mesh shader writes (it culls with the
    // primitive export), so those rows are left out.
    let mut prims = sig(FourCC::PSG1)?;
    prims.retain(|e| !matches!(e.kind, 10 | 30));
    for e in &mut prims {
        e.interp = 1;
    }
    // A mesh group's id arrives multiplied by max(threads, vertices,
    // primitives) (the code divides by that); the thread count is in PSV0
    // from runtime info version 2 on.
    // shortcut: older containers fall back to the group's lane count, right
    // when the HLSL group fills its waves (the title's do).
    let mesh_stride = match &native.io {
        crate::native::StageIo::Ms(ms) => {
            let psv = c.part(FourCC::PSV0).map(|p| p.data);
            let threads = psv
                .filter(|d| crate::dxbc::u32_at(d, 0).is_ok_and(|n| n >= 48))
                .and_then(|d| crate::dxbc::u32_at(d, 4 + 36).ok());
            threads.map_or(ms.threads, |t| {
                t.max(ms.max_vertices).max(ms.max_primitives)
            })
        }
        _ => 0,
    };
    let parts = lower::Parts {
        native,
        p,
        st,
        io,
        res,
        inputs,
        outputs,
        prims,
        mesh_stride,
    };
    let lowered = lower::with_idle_lds_reads(by_hash::idle_lds_reads(c), || lower::lower(&parts));
    // Taken before the `?`, so a lowering that fails does not leave it set for the next one.
    let loop_barriers = lower::take_loop_barriers();
    let l = lowered?;
    if loop_barriers {
        LOOP_BARRIER_FORMS.with_borrow_mut(|forms| forms.push(l.dxil.clone()));
    }
    let wave_size = l.wave_size;
    let shader = HostShader {
        stage: native.stage,
        dxil: l.dxil,
        user_data: l.user_data,
        static_samplers: l
            .samplers
            .iter()
            .enumerate()
            .map(|(n, &w)| {
                let mut s = StaticSampler::from_words(w);
                if l.cmp_samplers >> n & 1 != 0 {
                    // Comparison replaces the reduction: a minimum (0x100)
                    // sampler must not become a maximum one (0x180)
                    // ([`cmp_sampler_fix`]).
                    s.filter = comparison_filter(s.filter, cmp_sampler_fix());
                }
                s
            })
            .collect(),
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
    Ok((shader, wave_size))
}

/// Per-element interpolation modes from a console container's `PSV0` part,
/// keyed by `(allocated, row, col, unallocated_kind)`.
fn psv_interps(
    d: &[u8],
    inputs: bool,
) -> Option<std::collections::HashMap<(bool, u32, u8, u8), u8>> {
    use crate::dxbc::u32_at;
    let info_sz = u32_at(d, 0).ok()? as usize;
    if info_sz < 36 || 4 + info_sz > d.len() {
        return None;
    }
    let in_el = usize::from(*d.get(4 + 28)?);
    let out_el = usize::from(*d.get(4 + 29)?);
    let mut pos = 4 + info_sz;
    let res_cnt = u32_at(d, pos).ok()? as usize;
    pos += 4;
    if res_cnt > 0 {
        let res_sz = u32_at(d, pos).ok()? as usize;
        pos = pos.checked_add(4)?.checked_add(res_cnt.checked_mul(res_sz)?)?;
    }
    let str_len = u32_at(d, pos).ok()? as usize;
    pos = pos.checked_add(4)?.checked_add(str_len)?;
    let idx_cnt = u32_at(d, pos).ok()? as usize;
    pos = pos.checked_add(4)?.checked_add(idx_cnt.checked_mul(4)?)?;
    if pos >= d.len() {
        return Some(std::collections::HashMap::new());
    }
    let el_sz = u32_at(d, pos).ok()? as usize;
    pos += 4;
    if el_sz < 14 {
        return None;
    }
    let (start, count) = if inputs { (0, in_el) } else { (in_el, out_el) };
    let end = start.checked_add(count)?;
    if pos.checked_add(end.checked_mul(el_sz)?)? > d.len() {
        return None;
    }
    let mut out = std::collections::HashMap::with_capacity(count);
    for k in start..end {
        let e = &d[pos + k * el_sz..pos + (k + 1) * el_sz];
        let alloc = e[10] >> 6 & 1 != 0;
        let key = if alloc {
            (true, u32::from(e[9]), (e[10] >> 4) & 3, 0)
        } else {
            (false, 0, 0, e[11])
        };
        out.insert(key, e[13]);
    }
    Some(out)
}

/// The rows of an `ISG1`/`OSG1` part.
fn signature(part: &[u8]) -> Result<Vec<container::SigElement>, ShaderError> {
    use crate::dxbc::u32_at;
    let count = u32_at(part, 0)? as usize;
    let base = u32_at(part, 4)? as usize;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let at = base + 32 * i;
        let name_at = u32_at(part, at + 4)? as usize;
        let name = part
            .get(name_at..)
            .and_then(|s| s.split(|&b| b == 0).next())
            .ok_or(ShaderError::Malformed("signature name out of bounds"))?;
        let mask = *part
            .get(at + 24)
            .ok_or(ShaderError::Malformed("truncated"))?;
        if u32_at(part, at + 28)? != 0 {
            return Err(ShaderError::Unsupported {
                offset: 0,
                what: "a minimum-precision signature element",
            });
        }
        if u32_at(part, at)? != 0 {
            return Err(ShaderError::Unsupported {
                offset: 0,
                what: "a signature element of another stream",
            });
        }
        let kind = match u32_at(part, at + 12)? {
            0 => 0,
            1 => 3,
            2 => 6,
            3 => 7,
            4 => 4,
            5 => 5,
            6 => 1,
            7 => 10,
            8 => 2,
            9 => 13,
            10 => 12,
            64 => 16,
            65 => 17,
            66 => 14,
            67 => 19,
            68 => 18,
            69 => 20,
            70 => 15,
            23 => 28, // barycentrics
            25 => 30, // cull primitive
            _ => {
                return Err(ShaderError::Unsupported {
                    offset: 0,
                    what: "a system value in the signature",
                });
            }
        };
        // 16-bit elements are declared 32-bit; reading or writing one
        // converts (16-bit values travel packed on the console).
        let raw = u32_at(part, at + 16)?;
        let comp = match (kind, raw) {
            // DXIL declares the front face a uint (the validator insists).
            (13, _) => 5,
            (_, 1 | 4) => 5,
            (_, 2 | 5) => 4,
            (_, 3 | 6) => 9,
            (_, c) => {
                return Err(ShaderError::Unsupported {
                    offset: 0,
                    what: match c {
                        0 => "a signature element of unknown type",
                        _ => "a 64-bit signature element",
                    },
                });
            }
        };
        let register = u32_at(part, at + 20)?;
        out.push(container::SigElement {
            name: String::from_utf8_lossy(name).into_owned(),
            index: u32_at(part, at + 8)?,
            kind,
            comp,
            interp: 0,
            row: (register != u32::MAX).then_some(register),
            col: mask.trailing_zeros().min(3) as u8,
            cols: mask.count_ones().max(1) as u8,
            usage: 0,
            half: (4..=6).contains(&raw),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod loop_caps_tests {
    use super::{LoopCaps, parse_loop_caps};

    /// `LARP_SHADER_LOOP_CAPS`: `none` alone lifts every limit; unset, `wide`, `1` or any
    /// other word keeps the guard at a million passes; `fast` and its other names the
    /// per-stage caps.
    #[test]
    fn loop_caps_read_none_wide_and_the_default() {
        for (value, want) in [
            // Unset or an unknown word: wide, the gate-clean default since build 123.
            (None, LoopCaps::Wide),
            (Some(""), LoopCaps::Wide),
            (Some("off"), LoopCaps::Wide),
            (Some("nones"), LoopCaps::Wide),
            // The per-stage caps are asked for by name.
            (Some("0"), LoopCaps::Stage),
            (Some("fast"), LoopCaps::Stage),
            (Some(" FAST "), LoopCaps::Stage),
            (Some("stage"), LoopCaps::Stage),
            (Some(" Caps "), LoopCaps::Stage),
            (Some("default"), LoopCaps::Stage),
            (Some("wide"), LoopCaps::Wide),
            (Some(" WIDE "), LoopCaps::Wide),
            (Some("1"), LoopCaps::Wide),
            (Some("none"), LoopCaps::Uncapped),
            (Some(" None\r"), LoopCaps::Uncapped),
        ] {
            assert_eq!(parse_loop_caps(value), want, "{value:?}");
        }
    }

    /// Gate G4: only the per-stage caps or a limit below the guard cut loops short.
    #[test]
    fn loops_are_capped_by_fast_or_a_lower_limit_only() {
        use super::{lower::LOOP_LIMIT, loops_capped_by};
        assert!(!loops_capped_by(parse_loop_caps(None), LOOP_LIMIT), "the default runs loops in full");
        assert!(!loops_capped_by(LoopCaps::Wide, LOOP_LIMIT));
        assert!(!loops_capped_by(LoopCaps::Uncapped, LOOP_LIMIT));
        assert!(loops_capped_by(parse_loop_caps(Some("fast")), LOOP_LIMIT));
        assert!(loops_capped_by(LoopCaps::Wide, 64));
        assert!(!loops_capped_by(LoopCaps::Wide, LOOP_LIMIT << 1));
    }
}

#[cfg(test)]
mod no_live_quads_tests {
    use super::{NoLiveQuads, parse_no_live_quads, read_kills_go_on, read_no_live_quads};

    const A: u64 = 0xc10e_7d95_d826_6d2a;
    const B: u64 = 0x43fc_2af1_f709_20f1;

    /// `LARP_KILLS_GO_ON` has no default by host: unset, off or not readable, it takes no
    /// program and is in no key, on an AMD host too, so a run without it is translated as
    /// before the switch. `all` and a list take what the same words take for
    /// `LARP_NO_LIVE_QUADS`, on any host.
    #[test]
    fn kills_go_on_never_takes_the_amd_unsafe_programs() {
        let mut sorted = super::KILLS_GO_ON_UNSAFE;
        sorted.sort_unstable();
        assert_eq!(sorted, super::KILLS_GO_ON_UNSAFE, "kept sorted for the binary search");
        for &h in &super::KILLS_GO_ON_UNSAFE {
            assert!(super::kills_go_on_unsafe(h), "{h:016x}");
        }
        assert!(super::kills_go_on_unsafe(0xcad3_ecfd_cdcf_2a7d), "the glass pre-pass is never taken");
        assert!(!super::kills_go_on_unsafe(0x1111_2222_3333_4444));
    }

    #[test]
    fn kills_go_on_takes_no_program_unless_it_is_asked_for() {
        for none in [None, Some(""), Some("  "), Some("0"), Some("off"), Some("junk"), Some("c10e7d95")] {
            let asked = read_kills_go_on(none);
            assert_eq!(asked, NoLiveQuads::None, "{none:?}");
            for amd in [false, true] {
                assert!(!asked.takes(amd, A) && !asked.takes(amd, B), "{none:?} amd={amd}");
                assert_eq!(asked.key(amd), None, "{none:?} amd={amd}");
            }
        }
        for all in ["1", "all", " ALL ", "all,c10e7d95d8266d2a"] {
            let asked = read_kills_go_on(Some(all));
            assert_eq!(asked, NoLiveQuads::All, "{all:?}");
            assert!(asked.takes(false, A) && asked.takes(true, B), "{all:?}");
            assert_eq!(asked.key(false).as_deref(), Some("all"), "{all:?}");
        }
        let asked = read_kills_go_on(Some("0xC10E7D95D8266D2A"));
        assert_eq!(asked, NoLiveQuads::Named(vec![A]));
        for amd in [false, true] {
            assert!(asked.takes(amd, A) && !asked.takes(amd, B));
        }
    }

    #[test]
    fn unset_takes_every_program_on_an_amd_host_and_none_on_another() {
        for unset in [None, Some(""), Some("  ")] {
            let asked = parse_no_live_quads(unset);
            assert_eq!(asked, NoLiveQuads::ByHost);
            assert!(asked.takes(true, A));
            assert!(!asked.takes(false, A));
        }
    }

    #[test]
    fn off_takes_none_and_all_takes_every_program_whatever_the_host() {
        for off in ["0", "off", "none", " OFF ", "false", "No"] {
            let asked = parse_no_live_quads(Some(off));
            assert_eq!(asked, NoLiveQuads::None, "{off:?}");
            assert!(!asked.takes(true, A) && !asked.takes(false, A));
        }
        for all in ["1", "on", "all", "All", "true", " YES "] {
            let asked = parse_no_live_quads(Some(all));
            assert_eq!(asked, NoLiveQuads::All, "{all:?}");
            assert!(asked.takes(true, A) && asked.takes(false, A));
        }
    }

    #[test]
    fn a_list_takes_the_programs_it_names_only_on_any_host() {
        let asked = parse_no_live_quads(Some(" C10E7D95D8266D2A , 43fc2af1f70920f1,c10e7d95d8266d2a,"));
        assert_eq!(asked, NoLiveQuads::Named(vec![B, A]));
        for amd in [false, true] {
            assert!(asked.takes(amd, A) && asked.takes(amd, B));
            assert!(!asked.takes(amd, A + 1));
        }
    }

    #[test]
    fn a_value_that_is_no_list_of_hashes_is_as_unset() {
        for bad in ["maybe", "c10e7d95", "c10e7d95d8266d2a,xyz", "c10e7d95d8266d2a;43fc2af1f70920f1", ",", "0,c10e7d95d8266d2a"] {
            assert_eq!(parse_no_live_quads(Some(bad)), NoLiveQuads::ByHost, "{bad:?}");
        }
    }

    #[test]
    fn hashes_may_be_written_with_0x() {
        let asked = parse_no_live_quads(Some("0xc10e7d95d8266d2a, 0X43FC2AF1F70920F1"));
        assert_eq!(asked, NoLiveQuads::Named(vec![B, A]));
        assert_eq!(parse_no_live_quads(Some("0XC10E7D95D8266D2A")), NoLiveQuads::Named(vec![A]));
        // Still 16 digits after the prefix.
        assert_eq!(parse_no_live_quads(Some("0xc10e7d95")), NoLiveQuads::ByHost);
        assert_eq!(parse_no_live_quads(Some("0x0c10e7d95d8266d2a")), NoLiveQuads::ByHost);
    }

    #[test]
    fn all_in_a_list_takes_every_program() {
        for all in ["all,c10e7d95d8266d2a", "c10e7d95d8266d2a, ALL", "yes,0x43fc2af1f70920f1", "all,xyz"] {
            let asked = parse_no_live_quads(Some(all));
            assert_eq!(asked, NoLiveQuads::All, "{all:?}");
            assert!(asked.takes(false, A) && asked.takes(true, B));
        }
    }

    #[test]
    fn the_entries_not_read_are_named_as_written() {
        let read = |value: &str| read_no_live_quads(Some(value)).1;
        assert_eq!(read("c10e7d95d8266d2a, XYZ ,c10e7d95"), ["XYZ", "c10e7d95"]);
        assert_eq!(read("all,Junk"), ["Junk"]);
        assert_eq!(read("0,c10e7d95d8266d2a"), ["0"]);
        // A word, a list of hashes or nothing leaves nothing unread.
        for read_all in ["", "0", "true", "all,c10e7d95d8266d2a", "0xc10e7d95d8266d2a,", ","] {
            assert!(read(read_all).is_empty(), "{read_all:?}");
        }
        assert!(read_no_live_quads(None).1.is_empty());
    }

    /// The cache's key holds the switch only where it takes a program, and one spelling of
    /// each choice: a host or run it changes nothing for keeps the translations it has, and
    /// one it changes something for is never served the other form's.
    #[test]
    fn the_cache_key_differs_exactly_where_the_translations_do() {
        let key = |value: Option<&str>, amd: bool| parse_no_live_quads(value).key(amd);
        // As before the switch: another vendor's host with it unset or off, an AMD host with it off.
        assert_eq!(key(None, false), None);
        assert_eq!(key(Some("0"), false), None);
        assert_eq!(key(Some("0"), true), None);
        // An AMD host's default is `all`, and is keyed as `all` asked for is.
        assert_eq!(key(None, true).as_deref(), Some("all"));
        assert_eq!(key(Some("ALL"), false), key(None, true));
        assert_eq!(key(Some("1"), true), key(None, true));
        assert_eq!(key(Some("yes"), false), key(None, true));
        assert_eq!(key(Some("all,c10e7d95d8266d2a"), false), key(None, true));
        // A list is keyed by its programs, however it is written.
        let list = key(Some("c10e7d95d8266d2a,43fc2af1f70920f1"), true);
        assert_eq!(list.as_deref(), Some("43fc2af1f70920f1,c10e7d95d8266d2a"));
        assert_eq!(key(Some(" 43FC2AF1F70920F1 ,c10e7d95d8266d2a, 43fc2af1f70920f1"), false), list);
        assert_eq!(key(Some("0x43fc2af1f70920f1,0XC10E7D95D8266D2A"), false), list);
        assert_ne!(list, key(Some("all"), true));
        assert_ne!(key(Some("c10e7d95d8266d2a"), true), list);
        // What is keyed takes programs, and what is not keyed takes none.
        for value in [None, Some("0"), Some("all"), Some("c10e7d95d8266d2a"), Some("junk")] {
            for amd in [false, true] {
                let asked = parse_no_live_quads(value);
                let takes_some = asked.takes(amd, A) || asked.takes(amd, B);
                assert_eq!(asked.key(amd).is_some(), takes_some, "{value:?} amd={amd}");
            }
        }
    }
}

/// The wave-wide retry ([`widen`]) of SCC of a mask operation joined with a scalar test behind a
/// per-lane skip (`lower.rs`: "SCC of a mask operation ... joined with a scalar test"), in thread
/// groups of one console wave and of several, with and without a group barrier in the skipped
/// region.
#[cfg(test)]
mod widen_tests {
    use super::{HostShader, ShaderError};
    use crate::native::{
        ComputeIo, HwStage, NativeProgram, ResourceType, RootParam, RootType, StageIo,
        UsedResource,
    };
    use crate::{io, ir, resource, structure};

    const S_ENDPGM: u32 = 0xBF81_0000;
    const S_BARRIER: u32 = 0xBF8A_0000;
    const VCC_LO: u32 = 106;
    const EXEC_LO: u32 = 126;

    /// SOP1 `s_mov_b32 sdst, src0`.
    const fn s_mov_b32(sdst: u32, src0: u32) -> u32 {
        0xBE80_0000 | sdst << 16 | 0x03 << 8 | src0
    }

    /// SMEM `s_load_dwordx4 s[dst:dst+3], s[base:base+1], 0`.
    const fn s_load_dwordx4(dst: u32, base: u32) -> [u32; 2] {
        [0x3D << 26 | 0x02 << 18 | dst << 6 | (base >> 1), 125 << 25]
    }

    /// The per-lane skip around a mask operation whose SCC ("some lane is left") is read after
    /// the join, as the compiler writes it: `v_cmp_eq_u32 vcc, 0, v0` (lane 0), `s_and_saveexec`
    /// into `s[20..]` (its SCC, no lane, is what the skip brings), `s_cbranch_execz` over the
    /// region, in the region `s_and` of VCC and EXEC into `s[22..]` (its SCC: some lane), then
    /// `s_cselect_b32 s23, 1, 0` after the join, EXEC restored, and `v0 = s23`. `barrier`: an
    /// `s_barrier` in the region after the `s_and`.
    fn scc_after_skip(wave64: bool, barrier: bool) -> Vec<u32> {
        let (saveexec, and, or) = if wave64 {
            (0x24, 0x0F, 0x11)
        } else {
            (0x3C, 0x0E, 0x10)
        };
        let mut body = vec![
            // v_cmp_eq_u32 vcc, 0, v0
            0x7C00_0000 | 0xC2 << 17 | 128,
            // s_and_saveexec s20, vcc
            0xBE80_0000 | 20 << 16 | saveexec << 8 | VCC_LO,
            // s_cbranch_execz over the region
            0xBF80_0000 | 8 << 16 | (1 + u32::from(barrier)),
            // s_and s22, vcc, exec
            0x8000_0000 | and << 23 | 22 << 16 | EXEC_LO << 8 | VCC_LO,
        ];
        if barrier {
            body.push(S_BARRIER);
        }
        body.extend([
            // s_cselect_b32 s23, 1, 0
            0x8000_0000 | 0x0A << 23 | 23 << 16 | 128 << 8 | 129,
            // s_or exec, exec, s20
            0x8000_0000 | or << 23 | EXEC_LO << 16 | 20 << 8 | EXEC_LO,
            // v_mov_b32 v0, s23
            0x7E00_0000 | 0x001 << 9 | 23,
        ]);
        body
    }

    /// A loop that shrinks EXEC on each backedge, with a barrier in its header or at its exit.
    fn scc_in_loop(wave64: bool, barrier_in_header: bool) -> Vec<u32> {
        let mov = if wave64 { 0x04 } else { 0x03 };
        let and = if wave64 { 0x0F } else { 0x0E };
        let inner = scc_after_skip(wave64, false);
        let mut body = vec![
            // Save the original EXEC in s[24..].
            0xBE80_0000 | 24 << 16 | mov << 8 | EXEC_LO,
        ];
        let header = body.len();
        if barrier_in_header {
            body.push(S_BARRIER);
        }
        // s_cbranch_execz to the exit, past the inner skip, the EXEC update and the backedge.
        body.push(0xBF88_0000 | (inner.len() as u32 + 3));
        body.extend(inner);
        body.extend([
            // v_cmp_eq_u32 vcc, 1, v0; s_and exec, vcc, exec
            0x7C00_0000 | 0xC2 << 17 | 129,
            0x8000_0000 | and << 23 | EXEC_LO << 16 | EXEC_LO << 8 | VCC_LO,
        ]);
        // s_branch back to the header.
        let backedge = header as i32 - (body.len() as i32 + 1);
        body.push(0xBF82_0000 | u32::from(backedge as u16));
        // Restore the original EXEC at reconvergence.
        body.push(0xBE80_0000 | EXEC_LO << 16 | mov << 8 | 24);
        if !barrier_in_header {
            body.push(S_BARRIER);
        }
        body
    }

    struct Built {
        native: NativeProgram,
        p: ir::Program,
        st: structure::Structured,
        res: resource::Resources,
        io: io::Io,
    }

    fn empty_container() -> crate::dxbc::Container<'static> {
        crate::dxbc::Container {
            digest: [0; 16],
            version: (0, 0),
            size: 0,
            parts: Vec::new(),
            raw: &[],
        }
    }

    fn build_fixture(body: &[u32], threads: u32, wave64: bool) -> Built {
        let mut words = vec![s_mov_b32(5, 0x80)];
        words.extend_from_slice(&s_load_dwordx4(8, 4));
        words.extend_from_slice(body);
        // buffer_store_dword v0, off, s[8:11], 0
        words.extend([0x38 << 26 | 0x1C << 18, 0x80 << 24 | (8 >> 2) << 16]);
        words.push(S_ENDPGM);
        let native = NativeProgram {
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
                rsrc2: 5 << 1,
                threads: [threads, 1, 1],
            }),
            code: words.iter().flat_map(|w| w.to_le_bytes()).collect(),
        };
        let p = ir::build(&native.code, native.wave64, native.vgprs).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        let res = resource::track(&p, &native.layout, native.stage, Some(&st))
            .expect("resource::track");
        let io = io::raise(&p, &native).expect("io::raise");
        Built { native, p, st, res, io }
    }

    fn validate_dxil(dxil: &[u8]) {
        static LOGGED: std::sync::Once = std::sync::Once::new();
        static VALIDATED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let default = super::validator::Validator::default_path();
        match super::validator::Validator::load(default.as_deref()) {
            Ok(mut v) => {
                let mut copy = dxil.to_vec();
                v.validate(&mut copy).expect("DXIL validation failed");
                let count = VALIDATED.fetch_add(1, std::sync::atomic::Ordering::Relaxed) + 1;
                LOGGED.call_once(|| {
                    eprintln!("widen_tests: dxil.dll validator loaded and active (check #{count})");
                });
            }
            Err(err) => {
                assert!(
                    !(cfg!(windows) && default.is_some()),
                    "dxil.dll exists at {default:?} but Validator::load failed: {err}",
                );
            }
        }
    }

    fn with_host_wave32<T>(host_wave32: bool, f: impl FnOnce() -> T) -> T {
        struct Restore(Option<bool>);
        impl Drop for Restore {
            fn drop(&mut self) {
                super::lower::TEST_HOST_WAVE32.set(self.0);
            }
        }
        let _restore = Restore(super::lower::TEST_HOST_WAVE32.replace(Some(host_wave32)));
        f()
    }

    /// Translates `body` in a group of `threads` as [`super::emit`] does, its retries included.
    fn emitted(body: &[u32], threads: u32, wave64: bool) -> Result<HostShader, ShaderError> {
        let b = build_fixture(body, threads, wave64);
        let c = empty_container();
        super::WIDENED.set(0);
        let shader = super::emit(&c, &b.native, &b.p, &b.st, &b.io, &b.res)?;
        validate_dxil(&shader.dxil);
        Ok(shader)
    }

    /// Calls [`super::widen`] directly (`initial_wide = []`).
    fn widened(body: &[u32], threads: u32, wave64: bool) -> Result<HostShader, ShaderError> {
        let b = build_fixture(body, threads, wave64);
        let c = empty_container();
        super::WIDENED.set(0);
        let (shader, _) =
            super::widen(&c, &b.native, &b.p, false, Some((&b.st, &b.io, &b.res)))?;
        validate_dxil(&shader.dxil);
        Ok(shader)
    }

    /// Derives the initial widening set the same way as `emit_forms`.
    fn initial_wide(c: &crate::dxbc::Container<'_>, b: &Built) -> Vec<usize> {
        super::lower::take_needs();
        let initial = super::emit_program(c, &b.native, &b.p, &b.st, &b.io, &b.res);
        assert!(
            matches!(
                &initial,
                Err(ShaderError::Unsupported { what, .. }) if *what == super::lower::LANE_MASK
            ),
            "expected LANE_MASK before seeded widen, got {:?}",
            initial.map(|_| "translated"),
        );
        let initial_needs = super::lower::take_needs();
        assert!(!initial_needs.is_empty(), "LANE_MASK produced no initial_needs");
        let initial_wide =
            super::lower::branches_around_of(&b.p, &b.st, &b.res, &initial_needs)
                .unwrap_or_default();
        assert!(!initial_wide.is_empty(), "no branches around initial_needs");
        initial_wide
    }

    /// Calls [`super::widen_with`] directly with a seeded branch set.
    fn widened_seeded(body: &[u32], threads: u32, wave64: bool) -> Result<HostShader, ShaderError> {
        let b = build_fixture(body, threads, wave64);
        let c = empty_container();
        let initial_wide = initial_wide(&c, &b);
        super::WIDENED.set(0);
        let (shader, _) = super::widen_with(
            &c,
            &b.native,
            &b.p,
            false,
            initial_wide,
            Some((&b.st, &b.io, &b.res)),
        )?;
        validate_dxil(&shader.dxil);
        Ok(shader)
    }

    type Translate = fn(&[u32], u32, bool) -> Result<HostShader, ShaderError>;

    const ENTRY_POINTS: [(&str, Translate); 3] =
        [("emit", emitted), ("widen", widened), ("widen_with", widened_seeded)];

    /// The test program is the case the retry is for: SCC of a mask operation
    /// ([`structure::Structured::scc_some`]) joined behind the per-lane skip.
    #[test]
    fn the_test_program_joins_an_scc_of_a_mask_operation() {
        let body = scc_after_skip(false, false);
        let p = {
            let mut words = vec![s_mov_b32(5, 0x80)];
            words.extend_from_slice(&s_load_dwordx4(8, 4));
            words.extend_from_slice(&body);
            words.push(S_ENDPGM);
            words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>()
        };
        let p = ir::build(&p, false, 8).expect("ir::build");
        let st = structure::structure(&p).expect("structure");
        assert!(!st.scc_some.is_empty(), "no SCC of a mask operation in the test program");
    }

    /// In a group of one console wave the retry takes the skip wave-wide and the program
    /// translates, a barrier in the region or not (the whole group is the wave, which enters or
    /// does not).
    #[test]
    fn an_scc_join_in_a_group_of_one_wave_is_taken_wave_wide() {
        for host_wave32 in [false, true] {
            with_host_wave32(host_wave32, || {
                for (threads, wave64) in [(32, false), (64, true)] {
                    for barrier in [false, true] {
                        let body = scc_after_skip(wave64, barrier);
                        for (entry, translate) in ENTRY_POINTS {
                            let result = translate(&body, threads, wave64);
                            assert_eq!(
                                super::WIDENED.get(),
                                1,
                                "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}, barrier {barrier}",
                            );
                            assert!(
                                result.is_ok(),
                                "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}, barrier {barrier}: {:?}",
                                result.err(),
                            );
                        }
                    }
                }
            });
        }
    }

    /// In a group of several console waves without a barrier in the region each wave takes the
    /// skip on its own, as on the console: still taken wave-wide, as before.
    #[test]
    fn an_scc_join_in_a_group_of_several_waves_without_a_barrier_is_taken_wave_wide() {
        for host_wave32 in [false, true] {
            with_host_wave32(host_wave32, || {
                for (threads, wave64) in [(64, false), (128, false), (128, true)] {
                    if super::host_uses_wave32() && wave64 {
                        continue;
                    }
                    let body = scc_after_skip(wave64, false);
                    for (entry, translate) in ENTRY_POINTS {
                        let result = translate(&body, threads, wave64);
                        assert_eq!(
                            super::WIDENED.get(),
                            1,
                            "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}",
                        );
                        assert!(
                            result.is_ok(),
                            "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}: {:?}",
                            result.err(),
                        );
                    }
                }
            });
        }
    }

    /// A barrier after the join, outside the region, in a group of several console waves: every
    /// wave reaches it whichever way it went, so the skip is still taken wave-wide.
    #[test]
    fn an_scc_join_before_a_group_barrier_in_several_waves_is_taken_wave_wide() {
        for host_wave32 in [false, true] {
            with_host_wave32(host_wave32, || {
                for (threads, wave64) in [(64, false), (128, false), (128, true)] {
                    if super::host_uses_wave32() && wave64 {
                        continue;
                    }
                    let mut body = scc_after_skip(wave64, false);
                    body.push(S_BARRIER);
                    for (entry, translate) in ENTRY_POINTS {
                        let result = translate(&body, threads, wave64);
                        assert_eq!(
                            super::WIDENED.get(),
                            1,
                            "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}",
                        );
                        assert!(
                            result.is_ok(),
                            "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}: {:?}",
                            result.err(),
                        );
                    }
                }
            });
        }
    }

    /// With an `s_barrier` in the region, in a group of several console waves: a wave with no
    /// lane in the region would not reach the barrier the others wait at. Not taken wave-wide
    /// (both [`super::widen`] and seeded [`super::widen_with`] stop with
    /// [`super::BARRIER_IN_WIDE`]); the per-lane form cannot read the SCC either, so the program
    /// is refused, not translated into a group barrier only some waves reach.
    #[test]
    fn an_scc_join_around_a_group_barrier_in_several_waves_is_refused_not_widened() {
        for host_wave32 in [false, true] {
            with_host_wave32(host_wave32, || {
                for (threads, wave64) in [(64, false), (128, false), (128, true)] {
                    let body = scc_after_skip(wave64, true);
                    let r = emitted(&body, threads, wave64);
                    match r {
                        Err(ShaderError::Unsupported { .. }) => {}
                        other => panic!(
                            "host_wave32 {host_wave32}, emit, {threads} threads, wave64 {wave64}: {:?}",
                            other.map(|_| "translated"),
                        ),
                    }
                    assert_eq!(
                        super::WIDENED.get(),
                        0,
                        "host_wave32 {host_wave32}, emit widened {threads} threads, wave64 {wave64}",
                    );

                    if !super::host_uses_wave32() || !wave64 {
                        for (entry, translate) in ENTRY_POINTS.into_iter().skip(1) {
                            let result = translate(&body, threads, wave64);
                            assert_eq!(
                                super::WIDENED.get(),
                                0,
                                "host_wave32 {host_wave32}, {entry} widened {threads} threads, wave64 {wave64}",
                            );
                            match result {
                                Err(ShaderError::Unsupported { offset: 0, what })
                                    if what == super::BARRIER_IN_WIDE_WHAT => {}
                                other => panic!(
                                    "host_wave32 {host_wave32}, {entry}, {threads} threads, wave64 {wave64}: expected BARRIER_IN_WIDE, got {:?}",
                                    other.map(|_| "translated"),
                                ),
                            }
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn a_group_barrier_in_a_widened_loop_header_is_refused_in_several_waves() {
        for host_wave32 in [false, true] {
            with_host_wave32(host_wave32, || {
                for (wave_threads, wave64) in [(32, false), (64, true)] {
                    if host_wave32 && wave64 {
                        continue;
                    }
                    let body = scc_in_loop(wave64, true);
                    let threads = wave_threads * 2;
                    let b = build_fixture(&body, threads, wave64);
                    let header = b
                        .p
                        .blocks
                        .iter()
                        .position(|block| block.insts.iter().any(|inst| inst.name() == "s_barrier"))
                        .expect("loop header barrier");
                    let wide: std::collections::HashSet<_> =
                        initial_wide(&empty_container(), &b).into_iter().collect();
                    assert!(wide.contains(&header), "the loop header must be widened");
                    assert!(
                        super::barrier_in_wide(&b.p, &b.st, &wide),
                        "the backedge makes the header barrier conditional",
                    );

                    for (entry, translate) in ENTRY_POINTS {
                        let result = translate(&body, threads, wave64);
                        assert_eq!(super::WIDENED.get(), 0, "{entry} widened a loop header barrier");
                        assert!(
                            matches!(
                                &result,
                                Err(ShaderError::Unsupported { offset, what })
                                    if entry == "emit"
                                        || (*offset == 0 && *what == super::BARRIER_IN_WIDE_WHAT)
                            ),
                            "{entry}: expected barrier refusal, got {:?}",
                            result.map(|_| "translated"),
                        );
                    }

                    let after_loop = scc_in_loop(wave64, false);
                    for (body, threads) in [(&body, wave_threads), (&after_loop, threads)] {
                        for (entry, translate) in ENTRY_POINTS {
                            let result = translate(body, threads, wave64);
                            assert!(super::WIDENED.get() >= 1, "{entry} never widened the loop");
                            assert!(
                                result.is_ok(),
                                "{entry}, host_wave32 {host_wave32}, {threads} threads, wave64 {wave64}: {:?}",
                                result.err(),
                            );
                        }
                    }
                }
            });
        }
    }

    #[test]
    fn barrier_in_wide_fails_closed_on_indirect_exit_and_out_of_range_wide_index() {
        let body = scc_in_loop(false, true);
        let mut b = build_fixture(&body, 64, false);
        let mut wide = std::collections::HashSet::new();
        // Out-of-range block id in `wide` must not panic.
        wide.insert(b.p.blocks.len() + 99);
        assert!(!super::barrier_in_wide(&b.p, &b.st, &wide));

        // Indirect exit in structured metadata must fail closed (true) when a barrier exists.
        if let Some(exit) = b.st.exits.first_mut() {
            *exit = structure::LaneExit::Indirect;
        }
        wide.clear();
        wide.insert(0);
        assert!(super::barrier_in_wide(&b.p, &b.st, &wide));
    }

    #[test]
    fn barrier_in_wide_catches_backedge_through_post_dominator() {
        // CFG shape from review: d (barrier) -> body/q, body -> q, q -> d or exit.
        // q post-dominates d so branch_regions excludes q from d's region, yet q can
        // branch back to d on the next iteration.
        let body = scc_in_loop(false, true);
        let base = build_fixture(&body, 64, false);
        let barrier_block = base
            .p
            .blocks
            .iter()
            .find(|blk| blk.insts.iter().any(|i| i.name() == "s_barrier"))
            .expect("barrier block")
            .clone();
        let plain_block = base
            .p
            .blocks
            .iter()
            .find(|blk| !blk.insts.iter().any(|i| i.name() == "s_barrier"))
            .expect("plain block")
            .clone();

        let p = ir::Program {
            blocks: vec![barrier_block, plain_block.clone(), plain_block.clone(), plain_block],
            wave64: false,
            vgprs: base.p.vgprs,
            inputs: base.p.inputs.clone(),
        };
        let when = base
            .st
            .exits
            .iter()
            .find_map(|e| match e {
                structure::LaneExit::Branch { when, .. } => Some(when.clone()),
                _ => None,
            })
            .expect("branch condition");
        let mut st = base.st.clone();
        st.exits = vec![
            structure::LaneExit::Branch { when: when.clone(), taken: 1, not_taken: 2 },
            structure::LaneExit::Jump(2),
            structure::LaneExit::Branch { when, taken: 0, not_taken: 3 },
            structure::LaneExit::End,
        ];
        // Verify q=2 is indeed excluded from d=0's branch region.
        let regions = super::lower::branch_regions(&st, true).expect("structured regions");
        let (_, region0) = regions.iter().find(|(b, _)| *b == 0).expect("region for d=0");
        assert!(!region0[2], "post-dominator q=2 must be outside d=0's region");

        let wide: std::collections::HashSet<usize> = [0].into_iter().collect();
        assert!(
            super::barrier_in_wide(&p, &st, &wide),
            "backedge through post-dominator q=2 back to barrier header d=0 must be refused",
        );

        // Negative control: without the backedge from q=2 to d=0, d=0 runs once unconditionally.
        st.exits[2] = structure::LaneExit::Jump(3);
        assert!(
            !super::barrier_in_wide(&p, &st, &wide),
            "acyclic post-dominator q=2 -> exit must not refuse widening",
        );
    }

    /// SOPC `s_cmp_ge_u32 s<a>, s<b>`.
    const fn s_cmp_ge_u32(a: u32, b: u32) -> u32 {
        0xBF00_0000 | 0x09 << 16 | b << 8 | a
    }

    /// SOP2 `s_add_u32 s<d>, s<d>, 1`.
    const fn s_inc(d: u32) -> u32 {
        0x8000_0000 | d << 16 | 129 << 8 | d
    }

    /// SOPP `s_branch` / `s_cbranch_scc1` by `by` dwords from the next instruction.
    const fn s_branch(by: i16) -> u32 {
        0xBF82_0000 | by as u16 as u32
    }
    const fn s_cbranch_scc1(by: i16) -> u32 {
        0xBF85_0000 | by as u16 as u32
    }

    /// `LARP_LOOP_EXIT_JUMPS` on or off for `f` on this thread.
    fn with_loop_exit_jumps<T>(on: bool, f: impl FnOnce() -> T) -> T {
        struct Restore(Option<bool>);
        impl Drop for Restore {
            fn drop(&mut self) {
                super::lower::TEST_LOOP_EXIT_JUMPS.set(self.0);
            }
        }
        let _restore = Restore(super::lower::TEST_LOOP_EXIT_JUMPS.replace(Some(on)));
        f()
    }

    /// `v_mov_b32 v0, s<s>`.
    const fn v_mov_from(s: u32) -> u32 {
        0x7E00_0000 | 0x001 << 9 | s
    }

    /// Counted loops whose back edge is a plain jump, then `v0 = s22`:
    /// - 0: `while (s20 < s0) s20++;`, the header's branch straight before a latch of its own
    ///   (what `LARP_LOOP_EXIT` folds);
    /// - 1: `while (s20 < s0) { if (s20 < s2) s22++; s20++; }`, a latch two blocks reach;
    /// - 2: that loop inside `while (s21 < s1) { s20 = 0; ...; s21++; }`, whose latch is the
    ///   inner loop's exit.
    fn loops_jumping_back(kind: u8) -> Vec<u32> {
        match kind {
            0 => vec![
                s_mov_b32(22, 128),
                s_mov_b32(20, 128),
                // 2: the header
                s_cmp_ge_u32(20, 0),
                s_cbranch_scc1(2),
                s_inc(20),
                s_branch(-4),
                v_mov_from(22),
            ],
            1 => vec![
                s_mov_b32(22, 128),
                s_mov_b32(20, 128),
                // 2: the header
                s_cmp_ge_u32(20, 0),
                s_cbranch_scc1(5),
                s_cmp_ge_u32(20, 2),
                s_cbranch_scc1(1),
                s_inc(22),
                // 7: the latch
                s_inc(20),
                s_branch(-7),
                // 9: after the loop
                v_mov_from(22),
            ],
            _ => vec![
                s_mov_b32(22, 128),
                s_mov_b32(21, 128),
                // 2: the outer header
                s_cmp_ge_u32(21, 1),
                s_cbranch_scc1(10),
                s_mov_b32(20, 128),
                // 5: the inner header
                s_cmp_ge_u32(20, 0),
                s_cbranch_scc1(5),
                s_cmp_ge_u32(20, 2),
                s_cbranch_scc1(1),
                s_inc(22),
                // 10: the inner latch
                s_inc(20),
                s_branch(-7),
                // 12: the outer latch, after the inner loop
                s_inc(21),
                s_branch(-12),
                // 14: after the outer loop
                v_mov_from(22),
            ],
        }
    }

    /// `LARP_LOOP_EXIT_JUMPS`: the limit of a counted loop whose back edge is a plain jump is
    /// tested in the loop's exit branch (one per loop, nested ones too), and its jump back is
    /// left without a test (no way out of the program); a latch `LARP_LOOP_EXIT` already folds
    /// is left to it. Off, nothing changes. Valid DXIL both ways.
    #[test]
    fn loops_jumping_back_meet_their_limit_at_their_exit_branch() {
        for kind in 0..3u8 {
            let loops = match kind {
                0 if super::loop_exit() => 0,
                0 | 1 => 1,
                _ => 2,
            };
            for on in [false, true] {
                let body = loops_jumping_back(kind);
                with_loop_exit_jumps(on, || {
                    let r = emitted(&body, 32, false);
                    assert!(r.is_ok(), "loops {kind}, on {on}: {:?}", r.err());
                    let placed = super::lower::TEST_LIMIT_EXITS.get();
                    let want =
                        if on && !super::loop_report() && !super::loops_uncounted() { (loops, loops) } else { (0, 0) };
                    assert_eq!(placed, want, "loops {kind}, on {on}: (exit branches, jumps back)");
                });
            }
        }
    }

    fn with_no_loop_caps<T>(on: bool, f: impl FnOnce() -> T) -> T {
        // (`false`: the per-stage caps, an option since build 123, not the wide default.)
        struct Restore(Option<bool>, Option<bool>);
        impl Drop for Restore {
            fn drop(&mut self) {
                super::TEST_NO_LOOP_CAPS.set(self.0);
                super::TEST_WIDE_LOOP_CAPS.set(self.1);
            }
        }
        let _restore =
            Restore(super::TEST_NO_LOOP_CAPS.replace(Some(on)), super::TEST_WIDE_LOOP_CAPS.replace(Some(false)));
        f()
    }

    /// `LARP_SHADER_LOOP_CAPS=none`: the loops whose end the code does not state get no count,
    /// no limit in an exit branch and no way out of the program; the translation is shorter
    /// than the capped one and valid DXIL, with `LARP_LOOP_EXIT_JUMPS` on or off.
    #[test]
    fn uncapped_loops_have_no_count_and_no_way_out() {
        for kind in 0..3u8 {
            for jumps in [false, true] {
                let body = loops_jumping_back(kind);
                with_loop_exit_jumps(jumps, || {
                    let capped = with_no_loop_caps(false, || emitted(&body, 32, false))
                        .unwrap_or_else(|e| panic!("loops {kind}, jumps {jumps}, capped: {e:?}"));
                    let capped_exits = super::lower::TEST_LIMIT_EXITS.get();
                    let uncapped = with_no_loop_caps(true, || with_loop_guard(false, || emitted(&body, 32, false)))
                        .unwrap_or_else(|e| panic!("loops {kind}, jumps {jumps}, uncapped: {e:?}"));
                    assert_eq!(super::lower::TEST_LIMIT_EXITS.get(), (0, 0), "loops {kind}, jumps {jumps}");
                    assert!(
                        uncapped.dxil.len() < capped.dxil.len(),
                        "loops {kind}, jumps {jumps}: {} uncapped vs {} capped bytes",
                        uncapped.dxil.len(),
                        capped.dxil.len()
                    );
                    // (`LARP_SHADER_LOOP_GUARD`: a named program keeps its counts, to the guard)
                    let guarded = with_no_loop_caps(true, || with_loop_guard(true, || emitted(&body, 32, false)))
                        .unwrap_or_else(|e| panic!("loops {kind}, jumps {jumps}, guarded: {e:?}"));
                    assert_eq!(super::lower::TEST_LIMIT_EXITS.get(), capped_exits, "loops {kind}, jumps {jumps}");
                    assert_ne!(guarded.dxil, uncapped.dxil, "loops {kind}, jumps {jumps}");
                    assert_ne!(guarded.dxil, capped.dxil, "loops {kind}, jumps {jumps}: the guard is not the cap");
                });
            }
        }
    }

    /// `LARP_SHADER_LOOP_CAPS=none`: a loop no lane can leave keeps its count to the guard, so
    /// its DXIL loop has a way out and validates ("Loop must have break" otherwise).
    #[test]
    fn uncapped_loop_without_exit_keeps_its_guard() {
        let body = vec![
            s_mov_b32(20, 128),
            // 1: the header, the latch
            s_inc(20),
            s_branch(-2),
            v_mov_from(20),
        ];
        let uncapped = with_no_loop_caps(true, || with_loop_guard(false, || emitted(&body, 32, false)))
            .unwrap_or_else(|e| panic!("uncapped: {e:?}"));
        let capped = with_no_loop_caps(false, || emitted(&body, 32, false)).unwrap_or_else(|e| panic!("capped: {e:?}"));
        assert_ne!(uncapped.dxil, capped.dxil, "the guard, not the cap");
    }

    /// Gate G4: the default translation is wide's (every loop to the guard of 1,048,576
    /// passes), not the per-stage caps' (`LARP_SHADER_LOOP_CAPS=fast`), in every loop shape.
    #[test]
    fn default_loops_take_the_guard_not_the_stage_caps() {
        struct Restore(Option<bool>);
        impl Drop for Restore {
            fn drop(&mut self) {
                super::TEST_WIDE_LOOP_CAPS.set(self.0);
            }
        }
        let caps_set = std::env::var_os("LARP_SHADER_LOOP_CAPS").is_some();
        for kind in 0..3u8 {
            let body = loops_jumping_back(kind);
            let fast = with_no_loop_caps(false, || emitted(&body, 32, false)).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
            let wide = with_no_loop_caps(false, || {
                let _restore = Restore(super::TEST_WIDE_LOOP_CAPS.replace(Some(true)));
                emitted(&body, 32, false)
            })
            .unwrap_or_else(|e| panic!("{kind}: {e:?}"));
            assert_ne!(wide.dxil, fast.dxil, "loops {kind}: the guard is not the stage cap");
            if !caps_set {
                let default = emitted(&body, 32, false).unwrap_or_else(|e| panic!("{kind}: {e:?}"));
                assert_eq!(default.dxil, wide.dxil, "loops {kind}: the default is wide");
            }
        }
    }

    fn with_loop_guard<T>(on: bool, f: impl FnOnce() -> T) -> T {
        struct Restore(Option<bool>);
        impl Drop for Restore {
            fn drop(&mut self) {
                super::TEST_LOOP_GUARD.set(self.0);
            }
        }
        let _restore = Restore(super::TEST_LOOP_GUARD.replace(Some(on)));
        f()
    }

    /// `LARP_SHADER_LOOP_GUARD` reads 16-digit hashes, `0x` or not, between commas or spaces.
    #[test]
    fn loop_guard_reads_program_hashes() {
        assert_eq!(super::parse_hash_list(None), Vec::<u64>::new());
        assert_eq!(
            super::parse_hash_list(Some(" 776d835da5ffa646,0x87DF99711607DD60  7c14 junk,136986812880cead\r")),
            vec![0x776d_835d_a5ff_a646, 0x87df_9971_1607_dd60, 0x1369_8681_2880_cead]
        );
    }

    /// A console wave64 program in host waves of 32 (`wave_base`) whose group is no multiple of
    /// 32 ends in a short host tail wave: it counts its own lanes (`waveActiveOp`) and, short of
    /// 32, takes the counter the full waves left after the group meets again instead of a whole
    /// ticket of 32 (mother 20b9ee3cde). Lanes numbered with `v_mbcnt` (which crosses the
    /// halves) take the relabelled thread index.
    #[test]
    fn a_short_host_tail_wave_takes_the_base_the_full_waves_leave() {
        // VOP3 `v_mbcnt_lo_u32_b32 v0, -1, 0`, `v_mbcnt_hi_u32_b32 v0, -1, v0`
        const fn vop3(op: u32, src0: u32, src1: u32) -> [u32; 2] {
            [0b110101 << 26 | op << 16, src0 | src1 << 9]
        }
        let mut body = vop3(0x365, 193, 128).to_vec();
        body.extend(vop3(0x366, 193, 256));
        with_host_wave32(true, || {
            for threads in [48, 64, 96] {
                super::lower::TEST_TAIL_WAVE_BASES.set(0);
                // (validated by `emitted`: the lane count and the second meeting are valid DXIL)
                emitted(&body, threads, true).unwrap_or_else(|e| panic!("{threads} threads: {e:?}"));
                assert!(
                    super::lower::TEST_TAIL_WAVE_BASES.get() > 0,
                    "{threads} threads: no host wave base that counts its lanes",
                );
            }
        });
    }
}

/// [`lane_pair_data_refusal`], [`settled`] and [`paired_or_refused`]: a lane-pair refusal naming a
/// descriptor read only as data reaches [`emit`]'s measured-descriptor retry (from larpcity
/// cea2c61308, #6509).
#[cfg(test)]
mod lane_pair_data_tests {
    use super::*;

    /// A minimal translated program: what these decisions weigh is which result the program
    /// carries, not what it holds.
    fn host_shader() -> HostShader {
        HostShader {
            stage: HwStage::Cs,
            dxil: Vec::new(),
            user_data: Vec::new(),
            samplers: Vec::new(),
            static_samplers: Vec::new(),
            root_cbvs: Vec::new(),
            root_srvs: Vec::new(),
            root_uavs: Vec::new(),
            root_indexed_views: Vec::new(),
            half_views: Vec::new(),
            half_accesses: 0,
            lds_meetings: [0; 2],
            constant_reads: Vec::new(),
            slot_views: Vec::new(),
        }
    }

    /// The data refusal is kept at its place; any other refusal, and a success, give none.
    #[test]
    fn lane_pair_capture_keeps_only_data_at_its_place() {
        let data_refused = Err(ShaderError::Unsupported { offset: 0x2F, what: lower::ONLY_DATA });
        assert_eq!(lane_pair_data_refusal(&data_refused), Some((0x2F, lower::ONLY_DATA)));
        let other_refused = Err(ShaderError::Unsupported { offset: 0x18, what: lower::MASK_ELSEWHERE });
        assert_eq!(lane_pair_data_refusal(&other_refused), None);
        assert_eq!(lane_pair_data_refusal(&Ok((host_shader(), Some(32)))), None);
    }

    fn own_refusal() -> Result<HostShader, ShaderError> {
        Err(ShaderError::Unsupported { offset: 0x18, what: lower::MASK_ELSEWHERE })
    }

    /// The lane-pair data refusal stands in for another `Unsupported` refusal; a success and a
    /// refusal of another kind stand as they are.
    #[test]
    fn settled_prefers_the_lane_pair_data_refusal() {
        let paired = Some((0x2F, lower::ONLY_DATA));
        assert_eq!(
            settled(own_refusal(), paired),
            Err(ShaderError::Unsupported { offset: 0x2F, what: lower::ONLY_DATA })
        );
        assert_eq!(settled(own_refusal(), None), own_refusal());
        assert_eq!(settled(Ok(host_shader()), paired), Ok(host_shader()));
        let isa = || Err(ShaderError::Isa { offset: 0x4, reason: "bad isa" });
        assert_eq!(settled(isa(), paired), isa());
    }

    /// On a 32-lane host a lane-pair data refusal is the program's result; on a 64-lane host the
    /// chosen form stays.
    #[test]
    fn paired_or_refused_keeps_the_data_refusal_on_32_lanes_only() {
        let paired = || Some(Err(ShaderError::Unsupported { offset: 0x2F, what: lower::ONLY_DATA }));
        assert_eq!(
            paired_or_refused(Ok(host_shader()), paired(), 0x1234, true),
            Err(ShaderError::Unsupported { offset: 0x2F, what: lower::ONLY_DATA })
        );
        assert_eq!(paired_or_refused(Ok(host_shader()), paired(), 0x1234, false), Ok(host_shader()));
    }
}
