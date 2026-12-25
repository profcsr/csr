//! csr's CPU placement (CARRY-MERGED.md): which of the PC's processors the engine's threads run on, and at what priority.
//!
//! * [`placement`]: `LARP_CORES` (`free` default, `fast`, `ccd`): the engine's threads on an Intel hybrid's P-cores or an X3D part's
//!   stacked-cache CCD; nothing bound where the cores are all alike (every single-CCD Ryzen). `LARP_JOB_CORES=all` (off): its job workers
//!   may use the spare E-cores too.
//! * [`cores`]: `LARP_CORE_THREADS` (`main`, `busiest`; off): the engine's main thread gets a core of its own. `LARP_BG_ECORES` (off):
//!   background work (file reads, pipelines no draw waits for) selects a hybrid's E-cores.
//! * [`prio`]: `LARP_THREAD_PRIO` (upstream's by default; `remap`, `clamp`), `LARP_AUDIO_PRIO`, `LARP_JOB_PRIO`.
//! * [`mmcss`]: `LARP_MMCSS_GAMES` (off): the renderer's frame threads join MMCSS "Games".
//!
//! Hooked by one line each: `csr-pc` `system/threads.rs` (`begins`, `create`, `priority`), `start.rs` (before the engine's entry),
//! `system/reads.rs` (the reading threads), `render/pipelines.rs` (`make_all`) and the renderer's frame threads (`submit.rs`,
//! `screen_generated.rs`). The instruction replacements for Intel processors (insertq, monitorx/mwaitx) are in
//! `csr-loader` `console_insn/`, where the emulator is.
pub mod cores;
pub mod mmcss;
pub mod placement;
pub mod prio;

pub use placement::{main_title_thread, title_thread};
