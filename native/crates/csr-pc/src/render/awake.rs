//! The card kept awake while the title draws next to nothing (`LARP_GPU_AWAKE_LIGHT`, off by default).
//!
//! Behind its pause menu, on the black screen between two scenes and while a save loads, the title gives the card a few draws a frame. The
//! driver takes the clocks down within half a second and needs 200 to 300 ms of full load to bring them back: tequila measured the first five or
//! six frames behind every menu at 40 to 65 ms instead of 22 to 27. A light stretch begins after [`BEGINS`] frames of fewer than [`LIGHT`]
//! draws in a row and ends once the frames have been heavy for [`ENDS`] ([`Watch`]); it keeps the card awake for [`MOST`] at most. While it
//! lasts, on AMD cards, a heartbeat of ours runs on a compute queue of its own: at most two dispatches of one wave of an integer loop into a
//! buffer of ours (`shaders/awake.hlsl`). Nothing of the title's waits for it or reads what it writes: no picture change, no gate touched. It
//! costs power while a menu is up. (NVIDIA's side, the driver's Reflex boost, is not here.)
//!
//! `1`/`on`: keep awake (AMD); `count`: only the log of the stretches, the baseline to compare with; unset/`0`: nothing.
//!
//! After larp 155x (`crates/larp-gpu/src/cardawake.rs`, after tequila v0.6.0 accf510's `Watch`, and `gpuawake.rs`, after XEL's gpu_awake by
//! Prime1997; all GPL-3.0-or-later).
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC};

use crate::d3d::err;

const PROGRAM: &[u8] = include_bytes!("../../shaders/awake.dxil");

/// A frame of fewer draws is a light one: the title's menus have 3 to 80, its world thousands.
const LIGHT: u64 = 500;
/// So many light frames in a row begin a light stretch (a single one is the frame without a picture between two shots of a scene).
const BEGINS: u32 = 4;
/// The frames have to be heavy for this long before the card is let go.
const ENDS: Duration = Duration::from_millis(1500);
/// How long one stretch keeps the card awake at most.
const MOST: Duration = Duration::from_secs(180);
/// The heartbeat's sleep while it is not wanted.
const IDLE: Duration = Duration::from_millis(4);

/// What `LARP_GPU_AWAKE_LIGHT` asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    Off,
    /// Only the log.
    Count,
    On,
}

fn parse(value: Option<&str>) -> Mode {
    match value.map(|v| v.trim().to_ascii_lowercase()).as_deref() {
        Some("count") => Mode::Count,
        Some("1" | "on" | "true" | "yes") => Mode::On,
        _ => Mode::Off,
    }
}

fn mode() -> Mode {
    static MODE: OnceLock<Mode> = OnceLock::new();
    *MODE.get_or_init(|| {
        let mode = parse(std::env::var("LARP_GPU_AWAKE_LIGHT").ok().as_deref());
        if mode != Mode::Off {
            tracing::info!("PC renderer: the card kept awake behind menus (LARP_GPU_AWAKE_LIGHT): {mode:?}");
        }
        mode
    })
}

/// Light stretches, frame by frame.
struct Watch {
    light: u32,
    since: Option<Instant>,
    heavy: Option<Instant>,
    awake: bool,
}

impl Watch {
    const fn new() -> Self {
        Self { light: 0, since: None, heavy: None, awake: false }
    }

    /// A frame of `draws` ends at `now`: whether the card is to be kept awake.
    fn frame(&mut self, draws: u64, now: Instant) -> bool {
        if draws < LIGHT {
            self.heavy = None;
            self.light = self.light.saturating_add(1);
            let since = *self.since.get_or_insert(now);
            self.awake = (self.awake || self.light >= BEGINS) && now.duration_since(since) < MOST;
        } else {
            self.light = 0;
            if now.duration_since(*self.heavy.get_or_insert(now)) >= ENDS {
                (self.awake, self.since) = (false, None);
            }
        }
        self.awake
    }
}

static WANTED: AtomicBool = AtomicBool::new(false);
static DRAWN_BEFORE: AtomicU64 = AtomicU64::new(0);
static BEATS: AtomicU64 = AtomicU64::new(0);

/// A frame of the title's ended, with `drawn` draws since the start.
pub(super) fn frame(device: &ID3D12Device, drawn: u64) {
    let mode = mode();
    if mode == Mode::Off {
        return;
    }
    static WATCH: Mutex<Watch> = Mutex::new(Watch::new());
    let draws = drawn.saturating_sub(DRAWN_BEFORE.swap(drawn, Relaxed));
    let awake = WATCH.lock().unwrap_or_else(PoisonError::into_inner).frame(draws, Instant::now());
    static AWAKE: AtomicBool = AtomicBool::new(false);
    if AWAKE.swap(awake, Relaxed) != awake {
        tracing::info!("PC renderer: a light stretch {} ({} heartbeats so far)", if awake { "begins" } else { "ends" }, BEATS.load(Relaxed));
    }
    let on = awake && mode == Mode::On && super::card::amd();
    WANTED.store(on, Relaxed);
    if on {
        static STARTED: std::sync::Once = std::sync::Once::new();
        let device = device.clone();
        STARTED.call_once(move || {
            let started = std::thread::Builder::new().name("card awake".into()).spawn(move || {
                if let Err(why) = beat(&device, || true) {
                    tracing::warn!("PC renderer: no heartbeat to keep the card awake: {why}");
                }
            });
            if let Err(why) = started {
                tracing::warn!("PC renderer: no heartbeat to keep the card awake: {why}");
            }
        });
    }
}

/// The heartbeat's thread: while it is wanted, at most two dispatches are on the card at once; as long as `goes_on` says.
fn beat(device: &ID3D12Device, goes_on: impl Fn() -> bool) -> Result<(), String> {
    // SAFETY: plain creations and recordings of our own, on our own queue; the buffer and the pipeline live as long as this thread.
    unsafe {
        let queue: ID3D12CommandQueue = device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_COMPUTE, ..Default::default() })
            .map_err(err("the heartbeat's queue"))?;
        super::crash::name(&queue, "card awake");
        let parameter = D3D12_ROOT_PARAMETER1 {
            ParameterType: D3D12_ROOT_PARAMETER_TYPE_UAV,
            Anonymous: D3D12_ROOT_PARAMETER1_0 { Descriptor: D3D12_ROOT_DESCRIPTOR1 { ShaderRegister: 0, RegisterSpace: 0, Flags: D3D12_ROOT_DESCRIPTOR_FLAG_NONE } },
            ShaderVisibility: D3D12_SHADER_VISIBILITY_ALL,
        };
        let desc = D3D12_VERSIONED_ROOT_SIGNATURE_DESC {
            Version: D3D_ROOT_SIGNATURE_VERSION_1_1,
            Anonymous: D3D12_VERSIONED_ROOT_SIGNATURE_DESC_0 { Desc_1_1: D3D12_ROOT_SIGNATURE_DESC1 { NumParameters: 1, pParameters: &parameter, ..Default::default() } },
        };
        let mut blob = None;
        D3D12SerializeVersionedRootSignature(&desc, &mut blob, None).map_err(err("the heartbeat's root signature"))?;
        let blob = blob.ok_or("no root signature")?;
        let bytes = std::slice::from_raw_parts(blob.GetBufferPointer().cast::<u8>(), blob.GetBufferSize());
        let signature: ID3D12RootSignature = device.CreateRootSignature(0, bytes).map_err(err("the heartbeat's root signature"))?;
        let mut pipeline = D3D12_COMPUTE_PIPELINE_STATE_DESC {
            pRootSignature: std::mem::ManuallyDrop::new(Some(signature.clone())),
            CS: D3D12_SHADER_BYTECODE { pShaderBytecode: PROGRAM.as_ptr().cast(), BytecodeLength: PROGRAM.len() },
            ..Default::default()
        };
        let made = device.CreateComputePipelineState::<ID3D12PipelineState>(&pipeline);
        std::mem::ManuallyDrop::drop(&mut pipeline.pRootSignature);
        let pipeline = made.map_err(err("the heartbeat's program"))?;
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: 256,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            Flags: D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS,
            ..Default::default()
        };
        let mut buffer: Option<ID3D12Resource> = None;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        device
            .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut buffer)
            .map_err(err("the heartbeat's buffer"))?;
        let buffer = buffer.ok_or("no buffer")?;
        let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).map_err(err("the heartbeat's fence"))?;
        let mut lists = Vec::new();
        for _ in 0..2 {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_COMPUTE).map_err(err("the heartbeat's allocator"))?;
            let list: ID3D12GraphicsCommandList = device
                .CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_COMPUTE, &allocator, None)
                .map_err(err("the heartbeat's list"))?;
            list.Close().map_err(err("the heartbeat's list"))?;
            lists.push((allocator, list));
        }
        let mut sent = 0u64;
        while goes_on() {
            if !WANTED.load(Relaxed) {
                std::thread::sleep(IDLE);
                continue;
            }
            // (The one sent two before this is through: its list may be used again.)
            while fence.GetCompletedValue() + 2 <= sent {
                std::thread::sleep(Duration::from_micros(200));
            }
            let (allocator, list) = &lists[(sent % 2) as usize];
            allocator.Reset().map_err(err("the heartbeat's allocator"))?;
            list.Reset(allocator, &pipeline).map_err(err("the heartbeat's list"))?;
            list.SetComputeRootSignature(&signature);
            list.SetComputeRootUnorderedAccessView(0, buffer.GetGPUVirtualAddress());
            list.Dispatch(1, 1, 1);
            list.Close().map_err(err("the heartbeat's list"))?;
            queue.ExecuteCommandLists(&[Some(windows::core::Interface::cast(list).map_err(err("the heartbeat's list"))?)]);
            sent += 1;
            queue.Signal(&fence, sent).map_err(err("the heartbeat's fence"))?;
            BEATS.fetch_add(1, Relaxed);
        }
        // (Only a test stops it: its lists are through before they go.)
        while fence.GetCompletedValue() < sent {
            std::thread::sleep(Duration::from_millis(1));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The heartbeat runs on the card with nothing for the debug layer to say.
    #[test]
    fn the_heartbeat_beats() {
        let Some(gpu) = crate::render::testgpu::Gpu::get() else { return };
        WANTED.store(true, Relaxed);
        let from = BEATS.load(Relaxed);
        beat(&gpu.device, || BEATS.load(Relaxed) < from + 6).unwrap();
        WANTED.store(false, Relaxed);
        let said = gpu.complaints();
        assert!(said.is_empty(), "{}", said.join(" | "));
    }

    #[test]
    fn it_is_off_unless_asked_for() {
        for (value, mode) in [(None, Mode::Off), (Some("0"), Mode::Off), (Some(" on "), Mode::On), (Some("1"), Mode::On), (Some("COUNT"), Mode::Count)] {
            assert_eq!(parse(value), mode, "{value:?}");
        }
    }

    #[test]
    fn a_light_stretch_begins_after_four_frames_and_ends_after_heavy_ones() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut w = Watch::new();
        assert!(!w.frame(50, at(0)) && !w.frame(50, at(16)) && !w.frame(50, at(33)));
        assert!(w.frame(50, at(50)), "the fourth light frame");
        assert!(w.frame(5000, at(66)), "heavy, but not for long");
        assert!(w.frame(5000, at(1000)));
        assert!(!w.frame(5000, at(1600)), "heavy for 1.5 s");
        // One light frame between heavy ones begins nothing.
        let mut w = Watch::new();
        assert!(!w.frame(50, at(0)));
        assert!(!w.frame(5000, at(16)));
        assert!(!w.frame(50, at(33)));
        // A stretch keeps it awake for three minutes at the most.
        let mut w = Watch::new();
        for n in 0..4 {
            w.frame(50, at(n));
        }
        assert!(w.frame(50, at(179_000)));
        assert!(!w.frame(50, at(181_000)));
    }
}
