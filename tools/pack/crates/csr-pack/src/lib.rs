//! `render.pack` for the native renderer, made by our own translator (`csr-translator`) from the player's own game files.
//!
//! The pack's layout is the one the renderer reads (`native/crates/csr-pc/src/render/pack.rs`, tag `HUSTLER2`), as the reference pack tool (csr-refpack)
//! writes it (`crates/csr-refpack`): every program of the game translated, a pixel program also in the form with the quad mask, and the
//! joined mesh and pixel forms for the mesh programs that hand on more than a PC's may. What is new is who translates: ours, with every
//! AMD (RDNA2/3/4) and NVIDIA fix of our layer, under the gates:
//!
//! - G1: no stand-in. Every program is the translation of the game's own; there are no replacement programs here (the reference pack has 93).
//!   A program that cannot be made is told with its reason and left out, and the others go on.
//! - G4: no loop cap ([`csr_translator::emit::set_native_binding`]: `LARP_SHADER_LOOP_CAPS` unset is `none`), and the group base where a
//!   dispatch asks more groups in x than Direct3D runs.
//!
//! The pack's key ([`key`]) is our translator's digest, its switches and the kind of card ([`Card`]): another of any of them, another pack.
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::io::{Read as _, Seek, SeekFrom, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use csr_translator::emit::handed::{self, Value};
use csr_translator::emit::{self, AmdArch, HostShader};
use csr_translator::{Container, FourCC, HwStage, NativeProgram};

pub mod bindings;
pub mod reference;

const TAG: &[u8; 8] = b"HUSTLER2";
const HEAD: u64 = 16;
const ENTRY: u64 = 56;
/// The renderer's slot of nothing behind the game's own views (`render/views.rs`, `NULL`); the arena's view is the next one.
pub const NULL_VIEW: u32 = 606_782;
/// The last slot of its heap.
pub const LAST_VIEW: u32 = 999_999;
/// Some of the game's programs nest deep.
const STACK: usize = 64 << 20;
/// Programs the list at the front of the pack has room for. (The game has some 28,000.)
const ROOM: u64 = 1 << 16;
/// The digest of every source file of our translator (`build.rs`).
pub const TRANSLATOR: &str = env!("CSR_TRANSLATOR_DIGEST");
/// Another number, and every pack is made again: what a pack of this tool holds besides what the translator makes.
const FORMAT: u32 = 1;

/// The maker of a card.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Maker {
    Nvidia,
    Amd,
}

/// The kind of card the programs are for: a pack for one kind is not right for another. AMD's carry the architecture, which our
/// translator's fixes for RX 7000 and RX 9000 go by (`LARP_AMD_NEWER_FIXES`, `LARP_MESH_WAVE32`, ...).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Card {
    pub maker: Maker,
    /// The most lanes of a wave the programs are made for: 32, or 64 on AMD's (`amd-32`: waves of 32 there too).
    pub lanes: u32,
    pub arch: AmdArch,
}

impl Card {
    pub const NVIDIA: Card = Card { maker: Maker::Nvidia, lanes: 32, arch: AmdArch::Other };

    pub const fn amd(lanes: u32, arch: AmdArch) -> Card {
        Card { maker: Maker::Amd, lanes, arch }
    }
}

fn arch_word(arch: AmdArch) -> &'static str {
    match arch {
        AmdArch::Rdna2 => "rdna2",
        AmdArch::Rdna3 => "rdna3",
        AmdArch::Rdna4 => "rdna4",
        AmdArch::Other => "other",
    }
}

impl std::fmt::Display for Card {
    /// One word, for the name of a file: `nvidia-32`, `amd-64-rdna2`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.maker {
            Maker::Nvidia => write!(f, "nvidia-{}", self.lanes),
            Maker::Amd => write!(f, "amd-{}-{}", self.lanes, arch_word(self.arch)),
        }
    }
}

impl std::str::FromStr for Card {
    type Err = String;

    /// `nvidia-32`, `amd-64-rdna2`, `amd-32-rdna3`, ... (`amd-64` alone: an AMD card of no architecture we know).
    fn from_str(word: &str) -> Result<Self, String> {
        let wrong = || format!("`{word}` is no kind of card (nvidia-32, amd-64-rdna2, amd-64-rdna3, amd-64-rdna4, amd-32-rdna2, ...)");
        let mut parts = word.split('-');
        let (maker, lanes) = (parts.next().ok_or_else(wrong)?, parts.next().ok_or_else(wrong)?);
        let lanes: u32 = lanes.parse().map_err(|_| wrong())?;
        if !matches!(lanes, 32 | 64) {
            return Err(wrong());
        }
        let card = match (maker, parts.next()) {
            ("nvidia", None) if lanes == 32 => Card::NVIDIA,
            ("amd", arch) => {
                let arch = match arch {
                    Some("rdna2") => AmdArch::Rdna2,
                    Some("rdna3") => AmdArch::Rdna3,
                    Some("rdna4") => AmdArch::Rdna4,
                    Some("other") | None => AmdArch::Other,
                    _ => return Err(wrong()),
                };
                Card::amd(lanes, arch)
            }
            _ => return Err(wrong()),
        };
        if parts.next().is_some() { Err(wrong()) } else { Ok(card) }
    }
}

/// The renderer's number of a stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Stage {
    Quad = 0,
    Vertex = 1,
    Pixel = 2,
    Compute = 3,
    Mesh = 4,
}

/// A program for the pack.
pub struct Made {
    pub hash: u64,
    pub stage: Stage,
    pub bindings: Vec<u8>,
    pub code: Vec<u8>,
    /// Its form: [`USUAL`] or [`JOINED`].
    pub form: u8,
}

pub const USUAL: u8 = 0;
/// Half of a pair that hands on only what is read: a pixel program under its hash, or a mesh program under a key ([`numbered`]). What it binds
/// stands with the usual form.
pub const JOINED: u8 = 2;

/// One that could not be made. `stage` is not known of what is no program at all.
#[derive(Clone, Debug)]
pub struct Missing {
    pub hash: u64,
    pub stage: Option<Stage>,
    pub why: String,
}

#[derive(Default, Debug)]
pub struct Went {
    /// How many of each stage, by its number.
    pub made: [usize; 5],
    /// Joined forms, of mesh and of pixel programs.
    pub joined: usize,
    /// Of all, those a start before this one had made.
    pub kept: usize,
    pub missing: Vec<Missing>,
}

/// Every different container in the files of the game in folder `game`, with its [`hash`], in one order whichever thread was first.
pub fn of_game(game: &Path, threads: usize) -> std::io::Result<Vec<(u64, Vec<u8>)>> {
    let all = Mutex::new(Vec::new());
    csr_archive::each(&csr_archive::files(game)?, threads, |s| {
        let one = (s.hash, s.container.to_vec());
        all.lock().unwrap_or_else(|e| e.into_inner()).push(one);
    })?;
    let mut all = all.into_inner().unwrap_or_else(|e| e.into_inner());
    all.sort_unstable_by_key(|c| c.0);
    all.dedup_by_key(|c| c.0);
    Ok(all)
}

/// What a program is called: as the renderer does (`render/created.rs`).
pub fn hash(container: &[u8]) -> u64 {
    u64::from_be_bytes(*blake3::hash(container).as_bytes().first_chunk().expect("thirty-two are more"))
}

/// Says for which card programs are made from now on, in the whole process, and how the renderer lays out its heap. Once, before the
/// first program: the translator reads its switches once.
pub fn set_card(card: Card) {
    emit::set_native_binding(true);
    emit::set_view_heap_limit(LAST_VIEW);
    emit::set_view_title_limit(NULL_VIEW);
    let (nvidia, amd) = (card.maker == Maker::Nvidia, card.maker == Maker::Amd);
    emit::set_host_nvidia(nvidia);
    emit::set_host_amd(amd);
    emit::set_host_rdna2(amd && card.arch == AmdArch::Rdna2);
    emit::set_host_amd_arch(if amd { card.arch } else { AmdArch::Other });
    emit::set_host_max_wave(card.lanes);
    // (Every card the native renderer starts on has 16-bit operations: RTX, RX 6000 and later.)
    emit::set_host_uses_native_f16(emit::resolve_host_native_f16(true, nvidia, false, emit::host_native_f16_override()));
}

/// The switch that says which pixel programs have their killed lanes go on with their quad (`emit::kills_go_on_key`).
pub const KILLS_GO_ON: &str = "LARP_KILLS_GO_ON";

/// What [`KILLS_GO_ON`] is to be set to for a pack for `card`, if anything: `asked` is `--kills`, `set` the switch as the process found it.
/// `--kills` wins (`none` is no program: `0`); then the switch as set; unset, a pack for RX 6000 (`amd-64-rdna2`) takes every program
/// (`all`), larp's build 93 fix of the outlines around alpha-tested foliage, which the player confirmed. Its never-take list stays out
/// (the programs AMD's compiler loses the device on, with the glass pre-pass). Other cards: unset, as before.
pub fn kills_go_on_for(card: Card, asked: Option<&str>, set: Option<&str>) -> Option<String> {
    match (asked, set) {
        (Some(word), _) if word.trim().eq_ignore_ascii_case("none") => Some("0".to_owned()),
        (Some(word), _) => Some(word.trim().to_owned()),
        (None, Some(_)) => None,
        (None, None) => (card == Card::amd(64, AmdArch::Rdna2)).then(|| "all".to_owned()),
    }
}

/// The key of a pack made for `card` by this tool, in the process as it is now: the format, our translator's digest (every source file of
/// it), the values of the switches it reads and the card. A pack whose `.key` beside it says another is stale.
pub fn key(card: Card) -> String {
    let mut digest = blake3::Hasher::new();
    digest.update(&FORMAT.to_le_bytes()).update(TRANSLATOR.as_bytes());
    let mut switches = String::new();
    for name in csr_translator::SWITCHES {
        if let Ok(value) = std::env::var(name) {
            switches.push_str(&format!("{name}={value};"));
        }
    }
    digest.update(switches.as_bytes());
    digest.update(card.to_string().as_bytes());
    format!("csr-pack {FORMAT} {card} translator {} switches [{switches}] key {}", &TRANSLATOR[..16], &digest.finalize().to_hex()[..32])
}

fn native(container: &[u8]) -> Result<NativeProgram, String> {
    let c = Container::parse(container).map_err(|e| e.to_string())?;
    let part = c.part(FourCC::DXIL).ok_or("no program in it")?;
    let all = csr_translator::native_programs(part.data).map_err(|e| e.to_string())?;
    all.into_iter().find(|p| matches!(p.stage, HwStage::Vs | HwStage::Ps | HwStage::Cs | HwStage::Ms)).ok_or_else(|| "no program of a stage the renderer has".to_owned())
}

/// Runs a step of the translator; a panic in it is that program's fault alone.
pub fn guarded<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or_else(|e| {
        let said = e.downcast_ref::<String>().map(String::as_str).or_else(|| e.downcast_ref::<&str>().copied());
        Err(format!("the translator gave up: {}", said.unwrap_or("no reason")))
    })
}

fn translated(container: &[u8], quad: bool) -> Result<HostShader, String> {
    guarded(|| if quad { emit::translate_quad_masked(container) } else { emit::translate(container) }.map_err(|e| e.to_string()))
}

/// The program of `container` as the renderer wants it, a pixel program also with the quad mask. A mesh program that hands on more than a
/// PC's may hands on the position alone; [`make`] makes its joined forms. ([`set_card`] first.)
pub fn program(hash: u64, container: &[u8]) -> Vec<Result<Made, Missing>> {
    let native = match guarded(|| native(container)) {
        Ok(native) => native,
        Err(why) => return vec![Err(Missing { hash, stage: None, why })],
    };
    let whole = |stage| -> Result<Made, Missing> {
        let made = || -> Result<Made, String> {
            let host = if stage == Stage::Mesh && too_much(container)? {
                handed::with(Vec::new(), || translated(container, false))?
            } else {
                translated(container, stage == Stage::Quad)?
            };
            Ok(Made { hash, stage, bindings: bindings::written(&host, &native)?, code: host.dxil, form: USUAL })
        };
        made().map_err(|why| Missing { hash, stage: Some(stage), why })
    };
    match native.stage {
        HwStage::Vs => vec![whole(Stage::Vertex)],
        HwStage::Ms => vec![whole(Stage::Mesh)],
        HwStage::Cs => vec![whole(Stage::Compute)],
        _ => vec![whole(Stage::Pixel), whole(Stage::Quad)],
    }
}

pub fn too_much(container: &[u8]) -> Result<bool, String> {
    guarded(|| handed::too_much(container).map_err(|e| e.to_string()))
}

/// The key of the `n`th joined form of mesh program `hash` that a pack made here has, as `render/joined.rs` looks for it.
pub fn numbered(hash: u64, n: u32) -> u64 {
    hash ^ u64::from_le_bytes(*blake3::hash(&n.to_le_bytes()).as_bytes().first_chunk().expect("thirty-two are more"))
}

/// A program that may stand in a pair.
struct Whole<'c> {
    container: &'c [u8],
    /// What its usual form binds, by its stage; the renderer binds that for its other form too.
    binds: Vec<(Stage, Vec<u8>)>,
    /// The values it hands on (a mesh program) or takes (a pixel program), as the console's program declares them.
    declares: Vec<Value>,
    /// Those a pixel program reads.
    reads: Vec<Value>,
}

/// One half of a pair to make: a mesh or a pixel program with only what is read.
struct Half<'a> {
    hash: u64,
    stage: Stage,
    of: &'a Whole<'a>,
    reads: &'a [Value],
}

impl Half<'_> {
    fn made(&self) -> Result<Made, Missing> {
        let made = || -> Result<Made, String> {
            let container = self.of.container;
            let usual = self.of.binds.iter().find(|b| b.0 == self.stage).ok_or("its usual form is missing")?;
            let native = guarded(|| native(container))?;
            let host = handed::with(self.reads.to_vec(), || translated(container, self.stage == Stage::Quad))?;
            if bindings::written(&host, &native)? != usual.1 {
                return Err("it binds something else than the usual form".to_owned());
            }
            Ok(Made { hash: self.hash, stage: self.stage, bindings: Vec::new(), code: host.dxil, form: JOINED })
        };
        made().map_err(|why| Missing { hash: self.hash, stage: Some(self.stage), why: format!("half of a pair: {why}") })
    }
}

/// The pairs that need it, of `large` (mesh programs that hand on too much) and `pixels`: each mesh program once for every set of values read
/// behind it, and each pixel program once. (The game compiles the two of a pair together: the pixel program declares the very values the mesh
/// program hands on.)
fn pairs<'a>(large: &'a BTreeMap<u64, Whole<'a>>, pixels: &'a HashMap<u64, Whole<'a>>, missing: &mut Vec<Missing>) -> Vec<Half<'a>> {
    let mut by_values: BTreeMap<&[Value], Vec<u64>> = BTreeMap::new();
    pixels.iter().for_each(|(&hash, p)| by_values.entry(&p.declares).or_default().push(hash));
    let (mut out, mut behind) = (Vec::new(), BTreeSet::new());
    for (&hash, of) in large {
        let mut forms = BTreeMap::new();
        let mut behind_it: Vec<u64> = by_values.get(&of.declares[..]).into_iter().flatten().copied().collect();
        // (In one order, whichever thread was first: the forms are numbered by it.)
        behind_it.sort_unstable();
        for pixel in behind_it {
            match guarded(|| handed::columns(of.container, &pixels[&pixel].reads).map_err(|e| e.to_string())) {
                Ok(columns) => {
                    forms.entry(columns).or_insert(&pixels[&pixel].reads[..]);
                    behind.insert(pixel);
                }
                Err(why) => missing.push(Missing { hash, stage: Some(Stage::Mesh), why }),
            }
        }
        out.extend(forms.into_values().map(|reads| Half { hash, stage: Stage::Mesh, of, reads }));
    }
    for hash in behind {
        let of = &pixels[&hash];
        out.extend([Stage::Pixel, Stage::Quad].map(|stage| Half { hash, stage, of, reads: &of.reads }));
    }
    out
}

/// Where a program lies in the pack.
#[derive(Clone, Copy)]
struct Entry {
    code: u32,
    at: u64,
    bindings: u32,
    /// The first bytes of a digest of both: whether what a stopped start left is what it wrote.
    mark: [u8; 24],
}

impl Entry {
    fn bytes(&self, (hash, stage, form): (u64, Stage, u8)) -> [u8; ENTRY as usize] {
        let mut out = [0; ENTRY as usize];
        out[..8].copy_from_slice(&hash.to_le_bytes());
        (out[8], out[9]) = (stage as u8, form);
        out[12..16].copy_from_slice(&self.code.to_le_bytes());
        out[16..24].copy_from_slice(&self.at.to_le_bytes());
        out[24..48].copy_from_slice(&self.mark);
        out[48..52].copy_from_slice(&self.bindings.to_le_bytes());
        out
    }

    fn read(row: &[u8; ENTRY as usize]) -> Option<((u64, Stage, u8), Self)> {
        let word = |at: usize| u32::from_le_bytes(*row[at..].first_chunk().expect("inside a row"));
        let long = |at: usize| u64::from_le_bytes(*row[at..].first_chunk().expect("inside a row"));
        let stage = [Stage::Quad, Stage::Vertex, Stage::Pixel, Stage::Compute, Stage::Mesh].into_iter().find(|&s| s as u8 == row[8])?;
        Some(((long(0), stage, row[9]), Self { code: word(12), at: long(16), bindings: word(48), mark: *row[24..].first_chunk().expect("inside a row") }))
    }
}

fn mark(bindings: &[u8], code: &[u8]) -> [u8; 24] {
    let mut digest = blake3::Hasher::new();
    digest.update(bindings).update(code);
    *digest.finalize().as_bytes().first_chunk().expect("thirty-two are more")
}

/// The pack as it grows: the programs behind a list that is written last, and beside it the rows of that list as they come (`journal`), so that
/// another start goes on behind the last program that is whole. The work folder is the key's own ([`make`]).
struct Pack {
    path: PathBuf,
    file: File,
    journal: File,
    at: u64,
    list: BTreeMap<(u64, Stage, u8), Entry>,
}

impl Pack {
    fn open(work: &Path, card: Card) -> std::io::Result<Self> {
        let open = |path: &Path| File::options().read(true).write(true).create(true).truncate(false).open(path);
        let path = work.join(format!("programs-{card}"));
        let (mut file, mut journal) = (open(&path)?, open(&work.join(format!("list-{card}")))?);
        let mut rows = Vec::new();
        journal.read_to_end(&mut rows)?;
        let len = file.metadata()?.len();
        let (mut at, mut whole, mut list) = (HEAD + ENTRY * ROOM, 0, BTreeMap::new());
        file.seek(SeekFrom::Start(at.min(len)))?;
        let mut bytes = Vec::new();
        for row in rows.as_chunks::<{ ENTRY as usize }>().0 {
            let Some((key, entry)) = Entry::read(row) else { break };
            let size = u64::from(entry.bindings) + u64::from(entry.code);
            if entry.at != at || at + size > len {
                break;
            }
            bytes.resize(size as usize, 0);
            file.read_exact(&mut bytes)?;
            let (bindings, code) = bytes.split_at(entry.bindings as usize);
            if mark(bindings, code) != entry.mark {
                break;
            }
            (at, whole) = (at + size, whole + ENTRY);
            // (Pairs are made again: they are numbered in one go.)
            if key.2 == USUAL {
                list.insert(key, entry);
            }
        }
        file.set_len(at)?;
        journal.set_len(whole)?;
        file.seek(SeekFrom::Start(at))?;
        journal.seek(SeekFrom::Start(whole))?;
        Ok(Self { path, file, journal, at, list })
    }

    /// What was made of program `hash` before, if all of it was.
    fn kept(&mut self, hash: u64) -> std::io::Result<Option<Vec<Made>>> {
        let of = |stage| self.list.get(&(hash, stage, USUAL)).map(|e| (stage, *e));
        let alone = [Stage::Vertex, Stage::Compute, Stage::Mesh].into_iter().find_map(of);
        let there: Vec<_> = match (alone, of(Stage::Pixel), of(Stage::Quad)) {
            (Some(one), ..) => vec![one],
            (None, Some(pixel), Some(quad)) => vec![pixel, quad],
            _ => return Ok(None),
        };
        let mut out = Vec::new();
        for (stage, entry) in there {
            let mut bindings = vec![0; entry.bindings as usize];
            let mut code = vec![0; entry.code as usize];
            self.file.seek(SeekFrom::Start(entry.at))?;
            self.file.read_exact(&mut bindings)?;
            self.file.read_exact(&mut code)?;
            out.push(Made { hash, stage, bindings, code, form: USUAL });
        }
        self.file.seek(SeekFrom::Start(self.at))?;
        Ok(Some(out))
    }

    fn put(&mut self, hash: u64, m: &Made) -> std::io::Result<()> {
        if self.list.len() as u64 == ROOM {
            return Err(std::io::Error::other("more programs than its list has room for"));
        }
        let entry = Entry { code: m.code.len() as u32, at: self.at, bindings: m.bindings.len() as u32, mark: mark(&m.bindings, &m.code) };
        let key = (hash, m.stage, m.form);
        self.file.write_all(&m.bindings)?;
        self.file.write_all(&m.code)?;
        self.journal.write_all(&entry.bytes(key))?;
        self.list.insert(key, entry);
        self.at += (m.bindings.len() + m.code.len()) as u64;
        Ok(())
    }

    /// Writes the list and gives the file the name `out`.
    fn finish(mut self, out: &Path) -> std::io::Result<()> {
        let mut head = TAG.to_vec();
        head.extend((self.list.len() as u32).to_le_bytes());
        head.extend([0; 4]);
        self.list.iter().for_each(|(&key, entry)| head.extend(entry.bytes(key)));
        self.file.seek(SeekFrom::Start(0))?;
        self.file.write_all(&head)?;
        self.file.sync_all()?;
        drop(self.file);
        std::fs::rename(&self.path, out)
    }
}

/// What the threads share.
struct State<'c> {
    pack: Pack,
    went: Went,
    failed: Option<std::io::Error>,
    /// How many joined forms each mesh program has so far.
    forms: HashMap<u64, u32>,
    /// The pixel programs, and the mesh programs that hand on too much: for the pairs.
    pixels: HashMap<u64, Whole<'c>>,
    large: BTreeMap<u64, Whole<'c>>,
}

/// Asked for every program before it goes in; what it refuses is missing.
pub type Check<'a> = &'a (dyn Fn(&Made) -> Result<(), String> + Sync);

impl State<'_> {
    fn add(&mut self, made: Result<Made, Missing>, is_kept: bool) {
        let m = match made {
            Ok(_) if self.failed.is_some() => return,
            Ok(m) => m,
            Err(missing) => return self.went.missing.push(missing),
        };
        let mut key = m.hash;
        if m.form == JOINED && m.stage == Stage::Mesh {
            // (Without a gap, whichever could not be made: so the renderer looks for them.)
            let n = self.forms.entry(m.hash).or_default();
            key = numbered(m.hash, *n);
            *n += 1;
        }
        if !is_kept && let Err(e) = self.pack.put(key, &m) {
            self.failed = Some(e);
            return;
        }
        self.went.made[m.stage as usize] += usize::from(m.form == USUAL);
        self.went.joined += usize::from(m.form == JOINED);
        self.went.kept += usize::from(is_kept);
    }
}

fn checked(made: Result<Made, Missing>, check: Check<'_>) -> Result<Made, Missing> {
    made.and_then(|m| match check(&m) {
        Ok(()) => Ok(m),
        Err(why) => Err(Missing { hash: m.hash, stage: Some(m.stage), why }),
    })
}

/// Runs `one` for every number below `count` on `threads` threads with room for the translator, and tells this thread's `tell` how many are
/// done.
pub fn each(count: usize, threads: usize, one: &(dyn Fn(usize) + Sync), tell: &dyn Fn(usize)) -> std::io::Result<()> {
    let (next, done) = (AtomicUsize::new(0), AtomicUsize::new(0));
    std::thread::scope(|s| {
        let work = || {
            loop {
                let n = next.fetch_add(1, Relaxed);
                if n >= count {
                    break;
                }
                one(n);
                done.fetch_add(1, Relaxed);
            }
        };
        let mut all = Vec::new();
        for _ in 0..threads.clamp(1, count.max(1)) {
            match std::thread::Builder::new().name("csr-pack".into()).stack_size(STACK).spawn_scoped(s, work) {
                Ok(thread) => all.push(thread),
                // (Those there are do it.)
                Err(e) if all.is_empty() => return Err(e),
                Err(_) => break,
            }
        }
        while all.iter().any(|t| !t.is_finished()) {
            std::thread::sleep(Duration::from_millis(50));
            tell(done.load(Relaxed));
        }
        Ok(())
    })
}

/// Makes the pack at `out` from `containers`, each with its [`hash`], on `threads` threads, and writes its [`key`] beside it (`<out>.key`).
/// What it has made stays in the folder `work` (on the same disk as `out`, the key's own: another key starts anew), where another start goes
/// on from it. `tell` hears how much of how much is done, from this thread. The file is there whole or not at all; an error is one of the disk,
/// never of a program.
pub fn make<C: AsRef<[u8]> + Sync>(
    containers: &[(u64, C)],
    card: Card,
    work: &Path,
    out: &Path,
    threads: usize,
    check: Check<'_>,
    tell: &dyn Fn(u64, u64),
) -> Result<Went, String> {
    set_card(card);
    let key = key(card);
    let of = |e: std::io::Error| format!("{}: {e}", out.display());
    let mut seen = HashSet::new();
    let containers: Vec<(u64, &[u8])> = containers.iter().map(|c| (c.0, c.1.as_ref())).filter(|c| seen.insert(c.0)).collect();
    // (The pairs, which take as long as a few hundred programs.)
    let total = (containers.len() + containers.len() / 50) as u64;
    // What another key made is of no use: begun anew.
    let note = work.join("key");
    if std::fs::read_to_string(&note).ok().as_deref() != Some(key.as_str()) {
        for kind in ["programs", "list"] {
            let _ = std::fs::remove_file(work.join(format!("{kind}-{card}")));
        }
        std::fs::write(&note, &key).map_err(of)?;
    }
    let pack = Pack::open(work, card).map_err(of)?;
    let state = Mutex::new(State { pack, went: Went::default(), failed: None, forms: HashMap::new(), pixels: HashMap::new(), large: BTreeMap::new() });
    let hold = || state.lock().unwrap_or_else(|e| e.into_inner());

    let program = |n: usize| {
        let (hash, container) = containers[n];
        let kept = {
            let mut state = hold();
            if state.failed.is_some() {
                return;
            }
            state.pack.kept(hash).unwrap_or_else(|e| {
                state.failed = Some(e);
                None
            })
        };
        let is_kept = kept.is_some();
        let made = kept.map_or_else(|| program(hash, container).into_iter().map(|m| checked(m, check)).collect(), |kept| kept.into_iter().map(Ok).collect::<Vec<_>>());
        let good = || made.iter().filter_map(|m| m.as_ref().ok());
        let first = good().next();
        let pixel = first.filter(|m| m.stage == Stage::Pixel);
        let large = first.is_some_and(|m| m.stage == Stage::Mesh) && too_much(container).unwrap_or(false);
        let whole = (large || pixel.is_some()).then(|| {
            let declares = guarded(|| handed::declared(container, large).map_err(|e| e.to_string()))?;
            let reads = pixel.map_or(Ok(Vec::new()), |m| handed::read(&m.code).map_err(|e| e.to_string()))?;
            Ok::<_, String>(Whole { container, binds: good().map(|m| (m.stage, m.bindings.clone())).collect(), declares, reads })
        });
        let mut state = hold();
        match whole {
            Some(Ok(whole)) if large => drop(state.large.insert(hash, whole)),
            Some(Ok(whole)) => drop(state.pixels.insert(hash, whole)),
            _ => {}
        }
        made.into_iter().for_each(|m| state.add(m, is_kept));
    };
    let mut all = each(containers.len(), threads, &program, &|done| tell(done as u64, total));

    if all.is_ok() {
        let (pixels, large) = {
            let mut state = hold();
            (std::mem::take(&mut state.pixels), std::mem::take(&mut state.large))
        };
        let mut missing = Vec::new();
        let halves = pairs(&large, &pixels, &mut missing);
        hold().went.missing.extend(missing);
        // (Made on threads, put in one order: a form's number is its place among its mesh program's.)
        let made: Vec<Mutex<Option<Result<Made, Missing>>>> = halves.iter().map(|_| Mutex::new(None)).collect();
        let half = |n: usize| {
            let one = checked(halves[n].made(), check);
            *made[n].lock().unwrap_or_else(|e| e.into_inner()) = Some(one);
        };
        let from = containers.len() as u64;
        all = each(halves.len(), threads, &half, &|done| tell(from + (total - from) * done as u64 / halves.len().max(1) as u64, total));
        let mut state = hold();
        made.into_iter().filter_map(|m| m.into_inner().unwrap_or_else(|e| e.into_inner())).for_each(|m| state.add(m, false));
    }

    let State { pack, mut went, failed, .. } = state.into_inner().unwrap_or_else(|e| e.into_inner());
    all.and(failed.map_or(Ok(()), Err)).and_then(|()| pack.finish(out)).map_err(of)?;
    let mut key_file = out.as_os_str().to_owned();
    key_file.push(".key");
    std::fs::write(PathBuf::from(key_file), &key).map_err(of)?;
    tell(total, total);
    went.missing.sort_by_key(|m| (m.hash, m.stage));
    Ok(went)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARD: Card = Card::NVIDIA;

    #[test]
    fn a_kind_of_card_is_one_word() {
        for card in [CARD, Card::amd(64, AmdArch::Rdna2), Card::amd(32, AmdArch::Rdna3), Card::amd(64, AmdArch::Rdna4), Card::amd(64, AmdArch::Other)] {
            assert_eq!(card.to_string().parse(), Ok(card));
        }
        assert_eq!("amd-64-rdna3".parse(), Ok(Card::amd(64, AmdArch::Rdna3)));
        assert_eq!("amd-64".parse(), Ok(Card::amd(64, AmdArch::Other)));
        for wrong in ["", "nvidia-64", "amd-16-rdna2", "amd-64-rdna9", "matrox-32", "nvidia-32-rdna2", "amd-64-rdna2-x"] {
            assert!(wrong.parse::<Card>().is_err(), "{wrong}");
        }
    }

    #[test]
    fn the_key_names_the_translator_the_switches_and_the_card() {
        let (amd, nvidia) = (key(Card::amd(64, AmdArch::Rdna2)), key(CARD));
        assert!(amd.contains("amd-64-rdna2") && nvidia.contains("nvidia-32"));
        assert_ne!(amd, nvidia);
        assert_ne!(key(Card::amd(64, AmdArch::Rdna3)), amd, "the architecture is in the key");
        assert_eq!(key(CARD), nvidia, "the same process, the same key");
    }

    /// RX 6000 packs have every killed lane go on by default; `--kills` and the switch as set win; other cards stay as they were.
    #[test]
    fn kills_go_on_by_default_for_rdna2_packs_only() {
        let rdna2 = Card::amd(64, AmdArch::Rdna2);
        assert_eq!(kills_go_on_for(rdna2, None, None).as_deref(), Some("all"));
        for other in [CARD, Card::amd(32, AmdArch::Rdna2), Card::amd(64, AmdArch::Rdna3), Card::amd(64, AmdArch::Rdna4), Card::amd(64, AmdArch::Other)] {
            assert_eq!(kills_go_on_for(other, None, None), None, "{other}");
        }
        assert_eq!(kills_go_on_for(rdna2, None, Some("0")), None, "the switch as set stays");
        assert_eq!(kills_go_on_for(rdna2, Some("none"), None).as_deref(), Some("0"));
        assert_eq!(kills_go_on_for(rdna2, Some(" NONE "), Some("all")).as_deref(), Some("0"), "--kills wins");
        assert_eq!(kills_go_on_for(CARD, Some("c10e7d95d8266d2a"), None).as_deref(), Some("c10e7d95d8266d2a"));
        assert!(csr_translator::SWITCHES.contains(&KILLS_GO_ON), "in the pack's key");
        // The picture options: a pack made without one is remade with it.
        for picture in ["LARP_SHADOW_CLASSIFY_FIX", "LARP_RT_SHADOW_DENOISE_FIX", "LARP_GI_DISOCCLUSION_FIX", "LARP_HAZE_TIGHT_HISTORY", "LARP_EXACT_TRIG", "LARP_ROAD_NORMAL_GRADIENTS"] {
            assert!(csr_translator::SWITCHES.contains(&picture), "{picture} in the pack's key");
        }
    }

    /// Gates G4 and the renderer's layout are the defaults of the native pack: no loop cap, plain table words, and every program that traces
    /// has its walks as host ray queries (larp-more-better's table: the renderer's structures are the card's, no console walk reads them).
    #[test]
    fn the_native_pack_translates_under_the_gates() {
        set_card(Card::amd(64, AmdArch::Rdna2));
        if std::env::var_os("LARP_SHADER_LOOP_CAPS").is_none() {
            assert_eq!(emit::loop_caps(), emit::LoopCaps::Uncapped);
            assert!(!emit::loops_capped() && emit::no_loop_caps());
        }
        assert!(emit::native_binding() && !emit::table_shift_packed());
        if std::env::var_os("LARP_SHADER_SITES").is_none() {
            assert!(emit::sites_lmb_on());
            assert_eq!(emit::sites_lmb::PROGRAMS, 64);
        }
        assert_eq!((emit::view_heap_limit(), emit::view_title_limit()), (LAST_VIEW, NULL_VIEW));
    }

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let at = std::env::temp_dir().join(format!("csr-pack-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&at);
            std::fs::create_dir_all(&at).unwrap();
            Self(at)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn one(hash: u64, stage: Stage, code: &[u8]) -> Made {
        Made { hash, stage, bindings: vec![7; 5], code: code.to_vec(), form: USUAL }
    }

    #[test]
    fn what_is_no_program_is_missing_and_the_pack_is_still_made() {
        let at = Folder::new("missing");
        let out = at.0.join("render.pack");
        let told = std::cell::Cell::new((0, 0));
        let containers = [(1, b"no container"), (2, b"no container"), (1, b"no container")];
        let went = make(&containers, CARD, &at.0, &out, 2, &|_| Ok(()), &|done, total| told.set((done, total))).unwrap();
        assert_eq!(went.missing.iter().map(|m| m.hash).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(told.get(), (2, 2));
        let pack = std::fs::read(&out).unwrap();
        assert_eq!((&pack[..8], &pack[8..16]), (&TAG[..], &[0; 8][..]));
        assert_eq!(std::fs::read_to_string(at.0.join("render.pack.key")).unwrap(), key(CARD));
    }

    #[test]
    fn a_stopped_pack_goes_on_behind_the_last_whole_program() {
        let at = Folder::new("stopped");
        let mut pack = Pack::open(&at.0, CARD).unwrap();
        for m in [one(3, Stage::Compute, b"three"), one(4, Stage::Pixel, b"four"), one(4, Stage::Quad, b"four, masked"), one(5, Stage::Pixel, b"five"), one(6, Stage::Mesh, b"six")] {
            pack.put(m.hash, &m).unwrap();
        }
        pack.put(99, &Made { form: JOINED, ..one(6, Stage::Mesh, b"a pair") }).unwrap();
        let (path, end) = (pack.path.clone(), pack.at);
        drop(pack);
        std::fs::File::options().append(true).open(at.0.join("list-nvidia-32")).unwrap().write_all(&[1; 20]).unwrap();
        let mut pack = Pack::open(&at.0, CARD).unwrap();
        assert_eq!((pack.at, pack.list.len()), (end, 5));
        assert_eq!(pack.kept(3).unwrap().unwrap()[0].code, b"three");
        assert_eq!(pack.kept(4).unwrap().unwrap().iter().map(|m| m.stage).collect::<Vec<_>>(), [Stage::Pixel, Stage::Quad]);
        assert!(pack.kept(5).unwrap().is_none() && pack.kept(7).unwrap().is_none());
        drop(pack);
        std::fs::File::options().write(true).open(&path).unwrap().set_len(end - 8).unwrap();
        assert_eq!(Pack::open(&at.0, CARD).unwrap().list.len(), 5);
        let mut bytes = std::fs::read(&path).unwrap();
        bytes[(HEAD + ENTRY * ROOM) as usize + 12] ^= 1;
        std::fs::write(&path, bytes).unwrap();
        assert_eq!(Pack::open(&at.0, CARD).unwrap().list.len(), 1);
        assert!(Pack::open(&at.0, Card::amd(64, AmdArch::Rdna2)).unwrap().list.is_empty());
    }

    #[test]
    fn the_list_is_sorted_and_names_every_program() {
        let at = Folder::new("list");
        let mut pack = Pack::open(&at.0, CARD).unwrap();
        for m in [one(9, Stage::Mesh, b"nine"), one(2, Stage::Pixel, b"two"), one(2, Stage::Quad, b"two, masked")] {
            pack.put(m.hash, &m).unwrap();
        }
        let out = at.0.join("render.pack");
        pack.finish(&out).unwrap();
        let bytes = std::fs::read(&out).unwrap();
        let rows = bytes[HEAD as usize..].as_chunks::<{ ENTRY as usize }>().0[..3].iter().map(|r| Entry::read(r).unwrap()).collect::<Vec<_>>();
        assert_eq!(rows.iter().map(|r| (r.0.0, r.0.1)).collect::<Vec<_>>(), [(2, Stage::Quad), (2, Stage::Pixel), (9, Stage::Mesh)]);
        let of = |e: &Entry| bytes[(e.at + u64::from(e.bindings)) as usize..][..e.code as usize].to_vec();
        assert_eq!(rows.iter().map(|r| of(&r.1)).collect::<Vec<_>>(), [&b"two, masked"[..], b"two", b"nine"]);
    }

    #[test]
    fn joined_forms_are_keyed_as_the_renderer_looks_for_them() {
        // (`render/joined.rs` `numbered`: the hash xor the first eight bytes, little endian, of the BLAKE3 of the number as a word.)
        let n0 = u64::from_le_bytes(*blake3::hash(&0u32.to_le_bytes()).as_bytes().first_chunk().unwrap());
        assert_eq!(numbered(0x1234, 0), 0x1234 ^ n0);
        assert_ne!(numbered(0x1234, 0), numbered(0x1234, 1));
    }
}
