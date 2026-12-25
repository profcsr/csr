//! What a program of ours reads, written as the native renderer reads it (`native/crates/csr-pc/src/render/bindings.rs`, tag `VSH5`).
//!
//! The same layout as the reference pack tool (csr-refpack) writes (`crates/csr-refpack/src/bindings.rs`), from our translator's [`HostShader`]. Ours binds
//! every view of a table through the table's list (`t252`), as the reference does where it binds nothing through the root signature: the
//! lists of registers taken out of the tables (constants at `b128..`, raw buffers at `t128..`, views in space 2) stay empty, and the
//! renderer serves the program from its lists. A word or a register the renderer has nothing for refuses the program, with the reason:
//! nothing is bound as nought that the program reads.
use csr_translator::emit::sites::{RTAS_VIEWS, SLOT_RTAS, USER_RTAS};
use csr_translator::emit::sites_lmb::{SLOT_INSTANCES, SLOT_POOL};
use csr_translator::emit::{EVERY_ENTRY, HostShader, SLOT_FAULTS, USER_GROUP_BASE, USER_MEMORY_BASE, USER_QUAD_MASK, USER_VIEW_ADDRESS, USER_VIEW_BIAS, USER_ZERO};
use csr_translator::{HwStage, NativeProgram, ResourceType, RootType};

/// Words of a view's record in a table.
const RECORD: u32 = 8;
/// The renderer's sources from here on are values it makes for the programs (`FROM_US + n` for the translator's `RootType::Other(n)`).
pub const FROM_US: u32 = 6;
/// The renderer's word of nought.
const ZERO: u32 = FROM_US + 0x10a;
/// The highest register of space 1 below the structures for rays. Of the unordered views from here on the renderer has the places of a
/// structure's instances in its pool (`u<248 + k>`, beside `t<248 + k>`) and the pool (`u254`), laid out as the larp layer's
/// (`render/rays.rs`, `rays.hlsl` `positions` and `instances`; [`SLOT_INSTANCES`], [`SLOT_POOL`]); the counters of a diagnostics build
/// (`u252`) it has not.
const FIRST_STRUCTURE: u8 = SLOT_RTAS;

/// A structure for rays a program traces: `t<248 + k>`, at an entry of a table. `places`: it looks up the triangles its rays hit, and
/// reads where each instance's are at `u<248 + k>`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Structure {
    k: u8,
    slot: u8,
    entry: u32,
    places: bool,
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

/// The entries of the views in table `slot` the game's program says it uses, without those of constants.
fn entries(native: &NativeProgram, slot: u8) -> impl Iterator<Item = u32> + '_ {
    let views = native.used.iter().filter(move |u| u.root == RootType::Table && u.slot == slot && matches!(u.kind, ResourceType::Srv | ResourceType::Uav));
    views.map(|u| u.table_offset_dwords / RECORD)
}

/// The renderer's number of a stage in the binding data.
fn stage_number(stage: HwStage) -> Result<u32, String> {
    match stage {
        HwStage::Vs => Ok(4),
        HwStage::Ps => Ok(5),
        HwStage::Ms => Ok(6),
        HwStage::Cs => Ok(7),
        other => Err(format!("a program of stage {other:?}")),
    }
}

/// The binding data of `s`, made from `native`. An error where the renderer has nothing for what the program reads.
pub fn written(s: &HostShader, native: &NativeProgram) -> Result<Vec<u8>, String> {
    let stage = stage_number(s.stage)?;
    if s.root_uavs.contains(&SLOT_FAULTS) {
        return Err("it reads the game's memory by address, which the renderer has no list for".to_owned());
    }
    let places = |u: u8| (SLOT_INSTANCES..SLOT_INSTANCES + RTAS_VIEWS).contains(&u);
    if let Some(u) = s.root_uavs.iter().find(|&&u| u >= FIRST_STRUCTURE && !places(u) && u != SLOT_POOL) {
        return Err(format!("it binds u{u}, a list of the layer's for rays the renderer has not"));
    }
    if !s.root_indexed_views.is_empty() {
        return Err("a view chosen by a root constant".to_owned());
    }
    let mut structures: Vec<Structure> = Vec::new();
    let mut user = Vec::with_capacity(s.user_data.len());
    for u in &s.user_data {
        let (from, dword) = match u.root {
            RootType::Constants => (0, u.dword),
            RootType::Table => (2, u.dword),
            RootType::Other(n) if (USER_RTAS..USER_RTAS + u32::from(RTAS_VIEWS)).contains(&n) => {
                let k = (n - USER_RTAS) as u8;
                if !structures.iter().any(|t| t.k == k) {
                    let places = s.root_uavs.contains(&(SLOT_INSTANCES + k));
                    structures.push(Structure { k, slot: u.slot, entry: u.dword / RECORD, places });
                }
                (ZERO, 0)
            }
            RootType::Other(n @ (USER_GROUP_BASE | USER_QUAD_MASK)) => (FROM_US + n, 0),
            RootType::Other(n) if n == USER_VIEW_ADDRESS || n == USER_VIEW_ADDRESS + 1 => (FROM_US + n, u.dword),
            // How far a root view begins early: nought, the renderer binds the very address. The base of the game's memory: only read
            // with the list of faults, refused above. Nought itself.
            RootType::Other(USER_VIEW_BIAS | USER_MEMORY_BASE | USER_ZERO) => (ZERO, 0),
            other => return Err(format!("a word from {other:?}, which the renderer has no value for")),
        };
        user.push([u.index, u32::from(u.slot), from, dword]);
    }
    structures.retain(|t| s.root_srvs.contains(&(SLOT_RTAS + t.k)));
    // The renderer binds the places beside their structure and the pool with them, and nothing of either alone.
    for &u in s.root_uavs.iter().filter(|&&u| places(u)) {
        if !structures.iter().any(|t| t.places && SLOT_INSTANCES + t.k == u) {
            return Err(format!("it reads the places of instances at u{u} without their structure"));
        }
    }
    if s.root_uavs.contains(&SLOT_POOL) != structures.iter().any(|t| t.places) {
        return Err("it reads the pool of triangles without the places of instances, or those without the pool".to_owned());
    }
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
    out.bytes(&s.root_cbvs);
    out.bytes(&s.root_srvs);
    out.bytes(&s.root_uavs);
    // (Views chosen by a root constant: none, refused above.)
    out.rows::<5>(&[]);
    out.rows(&s.half_views.iter().map(|&(slot, word)| [u32::from(slot), word]).collect::<Vec<_>>());
    out.word(s.half_accesses);
    out.word(s.lds_meetings[0]);
    out.word(s.lds_meetings[1]);
    out.rows(&s.constant_reads.iter().map(|&(slot, word, end, more)| [u32::from(slot), word, end, more]).collect::<Vec<_>>());
    out.rows(&slot_views);
    // Constants bound through the root signature: none.
    out.rows::<3>(&[]);
    // Raw buffers bound by their address: none; the structures, which the renderer binds from their rows, with the places of their
    // instances where the program looks up the triangles it hits.
    out.rows(&structures.iter().map(|t| [u32::from(SLOT_RTAS + t.k), u32::from(t.slot), t.entry, u32::from(t.places)]).collect::<Vec<_>>());
    // Views, samplers and unordered views of space 2: none, nor shifts for them.
    out.rows::<4>(&[]);
    out.word(0);
    out.rows::<4>(&[]);
    out.rows::<4>(&[]);
    // Flags: the table words are plain (`csr_translator::emit::set_native_binding`).
    out.word(0);
    out.word(0);
    // (A digest with the key of the tool that made the first pack, which nobody checks.)
    out.0.extend([0; 32]);
    Ok(out.0)
}

/// Binding data read back into its lists, for comparing two packs' (`pack-compare`). The names are the renderer's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Read {
    pub stage: u32,
    pub words: Vec<[u32; 4]>,
    pub console_samplers: Vec<[u32; 4]>,
    pub static_samplers: Vec<[u32; 10]>,
    pub root_cbvs: Vec<u8>,
    pub root_srvs: Vec<u8>,
    pub root_uavs: Vec<u8>,
    pub indexed: Vec<[u32; 5]>,
    pub halves: Vec<[u32; 2]>,
    pub log_counts: [u32; 3],
    pub constant_reads: Vec<[u32; 4]>,
    pub slot_views: Vec<[u32; 2]>,
    pub taken_cbvs: Vec<[u32; 3]>,
    pub taken_srvs: Vec<[u32; 4]>,
    pub table_srvs: Vec<[u32; 4]>,
    pub bundle: u32,
    pub samplers: Vec<[u32; 4]>,
    pub table_uavs: Vec<[u32; 4]>,
    pub flags: u32,
    pub shift_base: u32,
}

/// The fields of [`Read`] by name, and whether the renderer takes it (the others are for a log).
pub const FIELDS: [(&str, bool); 20] = [
    ("stage", true),
    ("words", true),
    ("console_samplers", false),
    ("static_samplers", true),
    ("root_cbvs", true),
    ("root_srvs", true),
    ("root_uavs", true),
    ("indexed", true),
    ("halves", true),
    ("log_counts", false),
    ("constant_reads", false),
    ("slot_views", true),
    ("taken_cbvs", true),
    ("taken_srvs", true),
    ("table_srvs", true),
    ("bundle", true),
    ("samplers", true),
    ("table_uavs", true),
    ("flags", true),
    ("shift_base", true),
];

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn word(&mut self) -> Result<u32, String> {
        let (w, rest) = self.0.split_first_chunk::<4>().ok_or("binding data cut short")?;
        self.0 = rest;
        Ok(u32::from_le_bytes(*w))
    }

    fn bytes(&mut self) -> Result<Vec<u8>, String> {
        let n = self.word()? as usize;
        let (b, rest) = self.0.split_at_checked(n).ok_or("binding data cut short")?;
        self.0 = rest;
        Ok(b.to_vec())
    }

    fn rows<const N: usize>(&mut self) -> Result<Vec<[u32; N]>, String> {
        let n = self.word()? as usize;
        if n > self.0.len() / (4 * N).max(1) {
            return Err("a list longer than the data".to_owned());
        }
        (0..n).map(|_| Ok(std::array::from_fn::<_, N, _>(|_| self.word().unwrap_or(u32::MAX)))).collect()
    }
}

impl Read {
    /// The lists of `data`, which the renderer would read; and an error for what it would refuse for sure (a tag, a length, code inside).
    pub fn of(data: &[u8]) -> Result<Self, String> {
        let body = data.strip_prefix(b"VSH5").ok_or("binding data without its tag")?;
        let body = body.len().checked_sub(32).map(|n| &body[..n]).ok_or("binding data without its digest")?;
        let mut r = Reader(body);
        let stage = r.word()?;
        if !r.bytes()?.is_empty() {
            return Err("code inside the binding data".to_owned());
        }
        let out = Self {
            stage,
            words: r.rows()?,
            console_samplers: r.rows()?,
            static_samplers: r.rows()?,
            root_cbvs: r.bytes()?,
            root_srvs: r.bytes()?,
            root_uavs: r.bytes()?,
            indexed: r.rows()?,
            halves: r.rows()?,
            log_counts: [r.word()?, r.word()?, r.word()?],
            constant_reads: r.rows()?,
            slot_views: r.rows()?,
            taken_cbvs: r.rows()?,
            taken_srvs: r.rows()?,
            table_srvs: r.rows()?,
            bundle: r.word()?,
            samplers: r.rows()?,
            table_uavs: r.rows()?,
            flags: r.word()?,
            shift_base: r.word()?,
        };
        if !r.0.is_empty() {
            return Err(format!("{} bytes behind the binding data", r.0.len()));
        }
        Ok(out)
    }

    /// What the renderer's reader would refuse of it, of the rules a writer can break (`render/bindings.rs`).
    pub fn refused(&self) -> Option<String> {
        if !(4..=7).contains(&self.stage) {
            return Some(format!("stage number {}", self.stage));
        }
        if !self.indexed.is_empty() {
            return Some("a view chosen by a root constant".to_owned());
        }
        if self.flags > 1 {
            return Some(format!("flags {:#x}", self.flags));
        }
        let mut seen = std::collections::BTreeSet::new();
        for w in &self.words {
            if w[0] >= 64 || !seen.insert(w[0]) {
                return Some(format!("word {} of the constants twice or out of reach", w[0]));
            }
            if w[2] == 2 && w[3] != 0 {
                return Some(format!("word {} from a table at {}", w[0], w[3]));
            }
            if matches!(w[2], 1 | 3..=5) {
                return Some(format!("word {} from a source of kind {}", w[0], w[2]));
            }
        }
        if self.slot_views.iter().any(|s| s[1] == EVERY_ENTRY) {
            return Some("a table read at places the program works out, as numbers of views".to_owned());
        }
        if let Some(h) = self.halves.iter().find(|h| h[1] % 8 != 0) {
            return Some(format!("a half view at word {} of a table", h[1]));
        }
        None
    }

    /// The names of the fields in which `self` and `other` differ.
    pub fn differences(&self, other: &Self) -> Vec<&'static str> {
        let same = [
            self.stage == other.stage,
            self.words == other.words,
            self.console_samplers == other.console_samplers,
            self.static_samplers == other.static_samplers,
            self.root_cbvs == other.root_cbvs,
            self.root_srvs == other.root_srvs,
            self.root_uavs == other.root_uavs,
            self.indexed == other.indexed,
            self.halves == other.halves,
            self.log_counts == other.log_counts,
            self.constant_reads == other.constant_reads,
            self.slot_views == other.slot_views,
            self.taken_cbvs == other.taken_cbvs,
            self.taken_srvs == other.taken_srvs,
            self.table_srvs == other.table_srvs,
            self.bundle == other.bundle,
            self.samplers == other.samplers,
            self.table_uavs == other.table_uavs,
            self.flags == other.flags,
            self.shift_base == other.shift_base,
        ];
        FIELDS.iter().zip(same).filter(|(_, same)| !same).map(|(f, _)| f.0).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use csr_translator::emit::UserData;

    fn host(stage: HwStage) -> HostShader {
        HostShader {
            stage,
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

    fn native(stage: HwStage) -> NativeProgram {
        NativeProgram { stage, wave64: false, vgprs: 0, layout: Vec::new(), used: Vec::new(), io: csr_translator::native::StageIo::None, code: Vec::new() }
    }

    #[test]
    fn what_ours_binds_reads_back_as_written() {
        let mut s = host(HwStage::Cs);
        s.user_data = vec![
            UserData { index: 0, slot: 1, root: RootType::Constants, dword: 3 },
            UserData { index: 1, slot: 2, root: RootType::Table, dword: 0 },
            UserData { index: 2, slot: 0, root: RootType::Other(USER_GROUP_BASE), dword: 0 },
            UserData { index: 3, slot: 2, root: RootType::Other(USER_RTAS + 1), dword: 16 },
        ];
        s.root_srvs = vec![252, 253, SLOT_RTAS + 1];
        s.slot_views = vec![(2, 5), (2, 1)];
        let read = Read::of(&written(&s, &native(HwStage::Cs)).unwrap()).unwrap();
        assert_eq!(read.refused(), None);
        assert_eq!(read.stage, 7);
        assert_eq!(read.words, [[0, 1, 0, 3], [1, 2, 2, 0], [2, 0, FROM_US + USER_GROUP_BASE, 0], [3, 2, ZERO, 0]]);
        // The structure stands among the raw buffers, at its entry; the tables' own lists are empty.
        assert_eq!(read.taken_srvs, [[u32::from(SLOT_RTAS) + 1, 2, 2, 0]]);
        assert_eq!(read.slot_views, [[2, 1], [2, 5]]);
        assert!(read.taken_cbvs.is_empty() && read.table_srvs.is_empty() && read.table_uavs.is_empty() && read.flags == 0);
        assert!(read.differences(&read).is_empty());
    }

    #[test]
    fn a_structure_whose_hits_are_looked_up_has_its_places() {
        let mut s = host(HwStage::Cs);
        s.user_data = vec![
            UserData { index: 0, slot: 1, root: RootType::Other(USER_RTAS), dword: 0 },
            UserData { index: 1, slot: 1, root: RootType::Other(USER_RTAS + 1), dword: 24 },
        ];
        s.root_srvs = vec![SLOT_RTAS, SLOT_RTAS + 1];
        s.root_uavs = vec![SLOT_INSTANCES + 1, SLOT_POOL];
        let read = Read::of(&written(&s, &native(HwStage::Cs)).unwrap()).unwrap();
        assert_eq!(read.refused(), None);
        // The second looks its hits up: its places beside it (`u249`), the pool (`u254`) with them.
        assert_eq!(read.taken_srvs, [[u32::from(SLOT_RTAS), 1, 0, 0], [u32::from(SLOT_RTAS) + 1, 1, 3, 1]]);
        assert_eq!(read.root_uavs, [SLOT_INSTANCES + 1, SLOT_POOL]);
        // The pool alone, or places without the pool: the renderer binds neither so.
        s.root_uavs = vec![SLOT_POOL];
        assert!(written(&s, &native(HwStage::Cs)).unwrap_err().contains("pool"));
        s.root_uavs = vec![SLOT_INSTANCES + 1];
        assert!(written(&s, &native(HwStage::Cs)).unwrap_err().contains("pool"));
    }

    #[test]
    fn what_the_renderer_has_nothing_for_is_refused() {
        let refused = |change: &dyn Fn(&mut HostShader), why: &str| {
            let mut s = host(HwStage::Ps);
            change(&mut s);
            let said = written(&s, &native(HwStage::Ps)).expect_err(why);
            assert!(said.contains(why), "{said:?} for {why:?}");
        };
        refused(&|s| s.root_uavs.push(SLOT_FAULTS), "by address");
        refused(&|s| s.root_uavs.push(252), "u252");
        refused(&|s| s.root_uavs.push(254), "pool");
        refused(&|s| s.root_uavs.push(SLOT_INSTANCES), "without their structure");
        refused(&|s| s.user_data.push(UserData { index: 0, slot: 0, root: RootType::Other(0x1ff), dword: 0 }), "no value for");
        refused(&|s| s.stage = HwStage::Gs, "stage");
    }

    #[test]
    fn every_entry_is_the_entries_the_game_names() {
        let mut s = host(HwStage::Ps);
        s.slot_views = vec![(3, EVERY_ENTRY)];
        let mut n = native(HwStage::Ps);
        let used = |kind, offset| csr_translator::UsedResource {
            kind,
            root: RootType::Table,
            table_offset_dwords: offset,
            lower_bound: 0,
            stride: 0,
            dwords: 8,
            user_data: 0,
            slot: 3,
        };
        n.used = vec![used(ResourceType::Srv, 16), used(ResourceType::Cbv, 24), used(ResourceType::Uav, 8)];
        let read = Read::of(&written(&s, &n).unwrap()).unwrap();
        assert_eq!(read.slot_views, [[3, 1], [3, 2]]);
        assert_eq!(read.refused(), None);
    }
}
