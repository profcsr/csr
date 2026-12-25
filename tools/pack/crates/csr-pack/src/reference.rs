//! The reference translator as its pack tool sets it up (`crates/csr-refpack/src/lib.rs`, `set_card`, `program`), for the binding check
//! (`pack-compare`) alone: its translations of the game's programs, never its replacements, and their binding data written as its tool
//! writes it (`crates/csr-refpack/src/bindings.rs`, without the structures its replacements name).
use csr_shader::emit::handed;
use csr_shader::emit::sites::{RTAS_VIEWS, SLOT_RTAS, USER_RTAS};
use csr_shader::emit::{
    self, EVERY_ENTRY, HostShader, ROOTED_CBV, SLOT_FAULTS, USER_GROUP_BASE, USER_QUAD_MASK, USER_RAW_SHIFTS, USER_VIEW_ADDRESS, WHOLE_LIST,
};
use csr_shader::{Container, FourCC, HwStage, NativeProgram, ResourceType, RootType};

use crate::{Card, LAST_VIEW, Maker, NULL_VIEW, Stage, guarded};

const RECORD: u32 = 8;
const FROM_US: u32 = 6;
const ZERO: u32 = FROM_US + 0x10a;
const RAW_SHIFTS: u32 = FROM_US + 0x10b;

/// As the reference pack tool does for `card` (its kind of card has no architecture).
pub fn set_card(card: Card) {
    let (nvidia, amd) = (card.maker == Maker::Nvidia, card.maker == Maker::Amd);
    emit::set_view_heap_limit(LAST_VIEW);
    emit::set_view_title_limit(NULL_VIEW);
    emit::set_no_root_lists();
    emit::set_host_nvidia(nvidia);
    emit::set_host_amd(amd);
    emit::set_amd_pack_fixes(amd);
    emit::set_cbv_sentinel(amd);
    emit::set_host_max_wave(card.lanes);
    emit::set_lean(nvidia);
    emit::set_host_ray_queries(true);
}

fn native(container: &[u8]) -> Result<NativeProgram, String> {
    let c = Container::parse(container).map_err(|e| e.to_string())?;
    let part = c.part(FourCC::DXIL).ok_or("no program in it")?;
    let all = csr_shader::native_programs(part.data).map_err(|e| e.to_string())?;
    all.into_iter().find(|p| matches!(p.stage, HwStage::Vs | HwStage::Ps | HwStage::Cs | HwStage::Ms)).ok_or_else(|| "no program of a stage the renderer has".to_owned())
}

/// The usual forms of `container`'s program as the reference translator makes them, each with its binding data: `rooted`, with what its pack
/// binds through the root signature (as its pack has them); otherwise all through the tables' lists, as ours.
pub fn program(container: &[u8], rooted: bool) -> Vec<(Stage, Result<Vec<u8>, String>)> {
    let native = match guarded(|| native(container)) {
        Ok(native) => native,
        Err(why) => return vec![(Stage::Compute, Err(why))],
    };
    let translated = |quad: bool| {
        let made = || if quad { emit::translate_quad_masked(container) } else { emit::translate(container) };
        guarded(|| emit::with_rooted(rooted, || emit::with_tables(rooted, made)).map_err(|e| e.to_string()))
    };
    let whole = |stage: Stage| -> Result<Vec<u8>, String> {
        let too_much = stage == Stage::Mesh && guarded(|| handed::too_much(container).map_err(|e| e.to_string()))?;
        let host = if too_much { handed::with(Vec::new(), || translated(false))? } else { translated(stage == Stage::Quad)? };
        written(&host, &native)
    };
    let stages: &[Stage] = match native.stage {
        HwStage::Vs => &[Stage::Vertex],
        HwStage::Ms => &[Stage::Mesh],
        HwStage::Cs => &[Stage::Compute],
        _ => &[Stage::Pixel, Stage::Quad],
    };
    stages.iter().map(|&s| (s, whole(s))).collect()
}

struct Words(Vec<u8>);

impl Words {
    fn word(&mut self, w: u32) {
        self.0.extend(w.to_le_bytes());
    }

    fn rows<const N: usize>(&mut self, rows: &[[u32; N]]) {
        self.word(rows.len() as u32);
        rows.iter().flatten().for_each(|&w| self.word(w));
    }

    fn bytes(&mut self, b: &[u8]) {
        self.word(b.len() as u32);
        self.0.extend(b);
    }
}

fn entries(native: &NativeProgram, slot: u8) -> impl Iterator<Item = u32> + '_ {
    let views = native.used.iter().filter(move |u| u.root == RootType::Table && u.slot == slot && matches!(u.kind, ResourceType::Srv | ResourceType::Uav));
    views.map(|u| u.table_offset_dwords / RECORD)
}

/// The reference pack tool's binding data (`crates/csr-refpack/src/bindings.rs` `written`, with no structures of a replacement).
fn written(s: &HostShader, native: &NativeProgram) -> Result<Vec<u8>, String> {
    let stage = match s.stage {
        HwStage::Vs => 4,
        HwStage::Ps => 5,
        HwStage::Ms => 6,
        HwStage::Cs => 7,
        other => return Err(format!("a program of stage {other:?}")),
    };
    if s.root_uavs.contains(&SLOT_FAULTS) {
        return Err("it reads the game's memory by address, which the renderer has no list for".to_owned());
    }
    // (k, slot, entry)
    let mut structures: Vec<(u8, u8, u32)> = Vec::new();
    let mut user = Vec::with_capacity(s.user_data.len());
    for u in &s.user_data {
        let (from, dword) = match u.root {
            RootType::Constants => (0, u.dword),
            RootType::Table => (2, u.dword),
            RootType::Other(n) if (USER_RTAS..USER_RTAS + u32::from(RTAS_VIEWS)).contains(&n) => {
                let k = (n - USER_RTAS) as u8;
                if !structures.iter().any(|t| t.0 == k) {
                    structures.push((k, u.slot, u.dword / RECORD));
                }
                (ZERO, 0)
            }
            RootType::Other(USER_RAW_SHIFTS) => (RAW_SHIFTS, 0),
            RootType::Other(n @ (USER_GROUP_BASE | USER_QUAD_MASK)) => (FROM_US + n, 0),
            RootType::Other(n) if n == USER_VIEW_ADDRESS || n == USER_VIEW_ADDRESS + 1 => (FROM_US + n, u.dword),
            RootType::Other(_) => (ZERO, 0),
            other => return Err(format!("a word from {other:?}")),
        };
        user.push([u.index, u32::from(u.slot), from, dword]);
    }
    structures.retain(|t| s.root_srvs.contains(&(SLOT_RTAS + t.0)));
    if s.rooted.iter().any(|r| r.1 == WHOLE_LIST) {
        return Err("a list behind a root view".to_owned());
    }
    let rooted: Vec<[u32; 3]> = s.rooted.iter().zip(u32::from(ROOTED_CBV)..).map(|(&(slot, entry), b)| [b, u32::from(slot), entry]).collect();
    let mut cbvs = s.root_cbvs.clone();
    cbvs.extend(rooted.iter().map(|r| r[0] as u8));
    cbvs.sort_unstable();
    cbvs.dedup();
    let mut uavs = s.root_uavs.clone();
    uavs.retain(|&u| u < SLOT_RTAS);
    let mut slot_views = Vec::new();
    for &(slot, entry) in &s.slot_views {
        if entry != EVERY_ENTRY {
            slot_views.push([u32::from(slot), entry]);
        } else {
            slot_views.extend(entries(native, slot).map(|e| [u32::from(slot), e]));
        }
    }
    slot_views.sort_unstable();
    slot_views.dedup();

    let mut out = Words(b"VSH5".to_vec());
    out.word(stage);
    out.bytes(&[]);
    out.rows(&user);
    out.rows(&s.samplers);
    let samplers: Vec<[u32; 10]> = s
        .static_samplers
        .iter()
        .map(|t| {
            let [u, v, w] = t.address;
            [t.filter, u, v, w, t.mip_lod_bias.to_bits(), t.max_anisotropy, t.comparison, t.border, t.min_lod.to_bits(), t.max_lod.to_bits()]
        })
        .collect();
    out.rows(&samplers);
    out.bytes(&cbvs);
    out.bytes(&s.root_srvs);
    out.bytes(&uavs);
    out.rows::<5>(&[]);
    out.rows(&s.half_views.iter().map(|&(slot, word)| [u32::from(slot), word]).collect::<Vec<_>>());
    out.word(s.half_accesses);
    out.word(s.lds_meetings[0]);
    out.word(s.lds_meetings[1]);
    out.rows(&s.constant_reads.iter().map(|&(slot, word, end, more)| [u32::from(slot), word, end, more]).collect::<Vec<_>>());
    out.rows(&slot_views);
    out.rows(&rooted);
    let mut addressed: Vec<[u32; 4]> = s.tables.raw.iter().map(|&(t, slot, entry, end)| [u32::from(t), u32::from(slot), entry, end]).collect();
    addressed.extend(structures.iter().map(|t| [u32::from(SLOT_RTAS + t.0), u32::from(t.1), t.2, 0]));
    out.rows(&addressed);
    let four = |rows: &[(u8, u8, u32, u8)]| -> Vec<[u32; 4]> {
        rows.iter().map(|&(register, slot, entry, kind)| [u32::from(register), u32::from(slot), entry, u32::from(kind)]).collect()
    };
    out.rows(&four(&s.tables.views));
    out.word(u32::from(s.tables.shared));
    out.rows(&four(&s.tables.samplers));
    out.rows(&four(&s.tables.unordered));
    out.word(u32::from(s.tables.packed));
    out.word(u32::from(s.tables.unordered_shift_base));
    out.0.extend([0; 32]);
    Ok(out.0)
}
