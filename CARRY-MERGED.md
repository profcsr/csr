# What csr carries on top of upstream

csr's own code lives in crates of its own (`native/crates/merged-*`) or in new files; upstream's files get one-line hooks only, each marked
`// csr` (or `# csr` in a Cargo.toml). This file lists every hook, so a merge conflict is found by name. Switch names keep their source
project's names (`HUSTLER_*` the engine's, `LARP_*` larp's); every one is a row of `native/docs/SWITCHES.md` (test `switch_registry`).

## System layer

### Crates

| Crate | What | Switches (default) |
|---|---|---|
| `merged-names` | the names csr goes by on the PC (folders, library, program, log, screenshots), the one-time read of the old folder | none |
| `merged-cpu` | thread placement for Intel hybrids and larger-L3 parts, title thread priorities, MMCSS | `LARP_CORES` (free), `LARP_CORE_THREADS` (off), `LARP_BG_ECORES` (off), `LARP_JOB_CORES` (off), `LARP_THREAD_PRIO` (keep: upstream's), `LARP_AUDIO_PRIO`, `LARP_JOB_PRIO` (unset), `LARP_MMCSS_GAMES` (off), `LARP_AUDIO_MMCSS` (off) |
| `merged-title` | larp's title-code patches, byte-checked, placed after upstream's | `LARP_PHASE_QUEUE_WAIT` (on), `LARP_CHILD_GUARD` (on), `LARP_NATIVE_JOBS` (on), `LARP_WATER_ORDER` (on), `LARP_SPIN_FIX` (off), `LARP_JOB_RING` (off), `LARP_UNDERWATER_GLASS` (off), `LARP_CULL_AREA` (off; F10 `cull_area`), `LARP_NODE_LOCK_PAIR` (on), `LARP_NODE_WAIT_S` (15), `LARP_JOBPOOL_LOG` (on), `LARP_JOBPOOL_SCALE` (1: off), `LARP_TITLE_GUARDS` (off), `LARP_POOL_FULL_GUARD` (on), `LARP_ENTRY_TYPE_GUARD` (on), `LARP_STREAM_SPEED_RULE` (unset; picture), `LARP_REFLECTION_TILES` (on), `LARP_ULTRA_REFLECTION_UPSCALE` (on), `LARP_ULTRA_PROBE_ATLAS` (16), `LARP_TREE_FIX` (on), `LARP_VIEW_FINISH_GUARD` (off), `LARP_JOB_WAIT_ON_ADDRESS` (off, refuses: upstream's job look), `LARP_CAS_TO_LOCK_ADD`, `LARP_DIV4_PATCH`, `LARP_FAST_SCAN_4DA9EC0`, `LARP_STREAM_BIT_TEST_OR`, `LARP_PRERENDER_PREFETCH` (off), `LARP_PSO_CACHE` (n.a.) |
| `merged-system` | achievement toast queue, inflate cache, read-ahead, the switch registry test | `LARP_ACH_TOAST` (off), `LARP_INFLATE_CACHE` (off), `LARP_INFLATE_CACHE_MB` (512), `LARP_INFLATE_CACHE_VERIFY` (on), `LARP_STREAM_READ_AHEAD` (off) |
| `merged-gates` | G1-G4 counters (held/broken); the renderer port fills them | none |

`merged-title/src/water_order.rs` (`LARP_WATER_ORDER`, on): the title's water ripple/foam race (one frame gets two frames' disturbers, the
next none, wherever something moves the water), ordered against the disturbers' per-frame rotation. Credit: larp-more-better v0.8.0
(b72e757, its issue #217, GPL-3.0, `LARP_WATER_DISTURBER_ORDER`), carried on by default in LarpCity (`github.com/larpcity/larp`,
19c7c9ff95) and Revive; csr takes larp's port (`crates/larp-hle/src/water_order.rs`) with its tests, on by default. 15 branches and one
detour, every byte compared before the first is written, placed after upstream's patches and before `LARP_SPIN_FIX`; holds with upstream's
job order (`HUSTLER_PC_JOB_ORDER`) on and off. Its log line: `water order: on ...`, then the counts once a minute.

### New files in upstream crates

- `csr-loader/src/console_insn/insertq_thunk.rs`: `insertq` as a call to an SSE2 thunk where it first faults (`LARP_PATCH_INSERTQ`, on; only CPUs without SSE4a fault).
- `csr-loader/src/console_insn/waits.rs`: `monitorx`/`mwaitx` replaced where they first fault (`LARP_PATCH_WAITS`, on), the replacing lock, the emulator's hook.
- `csr-loader/src/console_insn/resident.rs`: the working set asked before `VirtualQuery` (same answer, microseconds).
- `csr-loader/src/crash_dump.rs`: minidump beside `crashes.log` (`LARP_CRASH_DUMP`, small).
- `csr-loader/src/script_end.rs`: a script's fault through an object that is gone at +0x3de5030 / +0x3de5f4f ends the game's call into it as a `return 0` (`LARP_SCRIPT_CALL_END`, on); upstream's `script_null.rs` keeps +0x3de5cea. From Clancy v1.11.0 via SHADDER v12.0 (GPL-3.0-or-later).
- `csr-loader/src/entity_guard.rs`: the entity test's read of an unknown model (+0x4aad563) leaves by its own "no match" for every caller (`LARP_ENTITY_GUARD`, on). From Clancy v1.11.0 via SHADDER v12.0.
- `csr-loader/src/frame_batch_take.rs`: a frame batch take on an empty context pool (+0x8f67e7) waits for a context and tests again (`LARP_FRAME_BATCH_GUARD`, on). From larp (larpcity #2989).
- `csr-pc/src/system/waits.rs`: the title's `Sleep`, ours only with `LARP_LOAD_POLL_US` / `LARP_LOAD_HAND_OVER` / `LARP_AUDIO_PACER_HIRES` (all off): loading polls and audio pacers on a high-resolution timer, a loading tick's hand-over by events. From larp (tequila v0.6.0, larp-more-better v0.7.0).
- `csr-pc/src/system/shield.rs`: urgent reads raised to the highest priority within 60 ms per 100 ms (`LARP_DSTORAGE_SHIELD`, off), the reading threads' memory priority (`LARP_DSTORAGE_MEMPRIO`, unset). From larp (vodka v0.9.1).
- `csr-pc/src/render/stall.rs`: what our threads wait for after `LARP_STALL_S` (20) s without a frame, and a removed card looked for while frames stop (`LARP_STALL_REMOVED_CHECK`, on). From larp.
- `csr-pc/src/render/vram_reserve.rs`: Windows asked to keep the card memory the game uses resident on 8 GB cards and smaller (`LARP_VRAM_RESERVE`, auto). From Clancy v2.0.1 via SHADDER v12.0.
- `csr-pc/src/watch.rs`: the script functions called after the engine's script update: the cutscene and faded-screen look (frame generation, the alerts) and the controls keys hold.
- `csr-pc/src/panels/csr/alerts.rs`: the performance alerts (`LARP_PERF_ALERTS` / F10 `perf_alerts`, off; `LARP_PERF_ALERTS_MUTE`).
- `csr-pc/src/system/capture.rs`: the photo mode's capture service (`LARP_PHOTO_EXPORT`, on; `LARP_PHOTO_DIR`).
- `csr-input/src/pad_taps.rs`: pads sampled every 8 ms, a press between two frames reaches the game (`LARP_PAD_TAPS`, on). From larp.
- `csr-input/src/battery.rs`: the pad and its battery for F9's PAD row.
- `csr-input/src/speaker.rs`: the DualSense speaker and police radio (`LARP_DS_SPEAKER`, `LARP_DS_POLICE_RADIO` on; `LARP_DS_SPEAKER_GAIN_DB`), title audio patches byte-checked.
- `csr-core/src/profile.rs`: the profile folder as `%USERPROFILE%` in reports.
- `native/docs/SWITCHES.md`: the switch registry.

### Hooks in upstream files

| File | Hook |
|---|---|
| `native/Cargo.toml` | members `crates/merged-*`; `merged-*` workspace dependencies |
| `native/apps/game/Cargo.toml` | `[lib] name = "csr_native"`, `[[bin]] name = "csr-native"` |
| `native/apps/game/src/lib.rs` | `#[unsafe(export_name = "csr_start")]` on `csr_start` |
| `native/apps/game/src/main.rs` | usage text says `csr-native` |
| `csr-core/src/logging.rs` | `open_log`: `keep_older` first (`LARP_LOG_KEEP`, 30); `kept_logs`, `stamp`, one test |
| `csr-core/Cargo.toml`, `src/config.rs` | `merged-names` dep; `join(merged_names::HOME)` in `default_dir_from` and its tests |
| `csr-input/Cargo.toml`, `src/mnk.rs` | `merged-names` dep; three `bindings.ini` paths under `merged_names::HOME` |
| `csr-loader/Cargo.toml` | windows-sys feature `Win32_System_ProcessStatus` |
| `csr-loader/src/lib.rs` | `mod crash_dump;`, `mod script_end; mod entity_guard; mod frame_batch_take;` and their `pub use` line |
| `csr-loader/src/console_insn.rs` | `mod insertq_thunk; mod resident; mod waits;` and `configure()`; in `emulate`: `avail` (2 lines), the resume line on an undecodable site, `waits::replace_faulting`; in `writable_end`: `resident::writable_end` first |
| `csr-loader/src/crash.rs` | `report_crashes`: `console_insn::configure()`; `log_crashes_to`: `crash_dump::prepare`; `report_unhandled`: `crash_dump::write_and_say`; `handler`: `script_end::recover`, `entity_guard::recover` after upstream's `script_null::recover`, `frame_batch_take::recover` before upstream's `steps_over` |
| `csr-pc/Cargo.toml` | `merged-*` deps |
| `csr-pc/src/lib.rs` | `mod watch;` |
| `csr-pc/src/render/mod.rs`, `start.rs` | `mod stall;`; `stall::start(&device)` after `clock::start` |
| `csr-pc/src/render/space.rs`, `start.rs` | `hold_low_addresses` right after the log begins; `second` takes the held stretch first; `why_no_low_addresses`, `aslr_policy`, one test |
| `csr-pc/src/render/pace.rs` | `sleep`: `split` and the thread's high-resolution timer (`LARP_FRAME_WAITABLE_TIMER`, off); `waitable_timer`, `mod timer`, one test |
| `csr-pc/src/render/mod.rs`, `frames.rs` | `mod frame_times;`; `shown`: `frame_times::written` beside the log's frame line (`LARP_FRAME_TIMES`) |
| `csr-pc/src/render/objects.rs`, `pipelines.rs` | `stall::doing` notes at the fence wait and the pipeline wait |
| `csr-loader/src/crash.rs`, `lib.rs` | `crashes_folder()` and its `pub use` |
| `csr-loader/src/hooks.rs`, `crash.rs`, `lib.rs` | the known ends' table, `known_ends_in` and `quiet_watchdog` (`LARP_TITLE_WATCHDOG=0`) after upstream's heartbeat; `report`: its two lines after the first, `module_base_of`; `pub use hooks::known_ends_in` |
| `csr-pc/src/start.rs` | `watch::install`, the input's `controls_ready` and `hold` from `watch`; `merged_title::frames_from` + `merged_title::install` + `merged_cpu::main_title_thread` before the engine's entry; `crashes`: `csr_loader::guard_script_faults(base)`, `csr_loader::known_ends_in`, `csr_loader::quiet_watchdog`; message says `csr-native` |
| `csr-pc/src/scripthook.rs` | `updated`: `watch::tick` |
| `csr-input/src/lib.rs`, `frame.rs`, `pads.rs`, `xinput.rs` | `mod pad_taps;`; `next`: `pads::read_fresh` and the two `pad_taps` calls; `read_fresh` in place of `read`; `xinput::read` says whether it read |
| `csr-input/src/sticks.rs`, `csr-game/src/settings.rs`, `csr-pc/src/settings/mod.rs`, F1 lists (`look.rs`, `classic.rs`, `csr/layout.rs`) | settings.ini `stick_dead_zone` (off): `Ours::StickDeadZone`, its row, `sticks::set_dead_zone`, `past_dead_zone` before the response |
| `csr-input/src/ways.rs`, `mouselook.rs`, `mnk.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Mouse `ads_sensitivity` (`LARP_ADS_SENS`, 1): its row in `ways`, `ARMED_AIMING` set after `eval_pad`, `aiming_sensitivity` in the look |
| `csr-input/src/ways.rs`, `mnk.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Mouse `stick_drag_range` (`LARP_STICK_DRAG_RANGE`, auto): its row in `ways`, `drag_sensitivity` for the positional stick in a puzzle drag |
| `csr-input/src/ways.rs`, `native_actions.rs`, `mnk.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Mouse `wheel_radial_panels` (`LARP_WHEEL_RADIAL_PANELS`, off): its switch in `ways`, `panel_step` in `feed_slots`, the shoulder press after `eval_pad` |
| `csr-input/src/ways.rs`, `vehicle.rs`, `mnk.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Vehicle `smooth_steering` (`LARP_SMOOTH_STEERING`, off): its row in `ways`, the ramp at the end of `vehicle.rs`, applied after `eval_pad` while the keys drive |
| `csr-input/src/ways.rs`, `vehicle.rs`, `mnk.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Vehicle `gas_ramp` (`LARP_GAS_RAMP`, off): its row in `ways`, `GasRamp` at the end of `vehicle.rs`, applied to the gas trigger after `eval_pad` |
| `csr-input/src/ways.rs`, `mnk.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Vehicle `flight_mouse` (`LARP_FLIGHT_MOUSE`, off): its switch in `ways`, `flight_mouse_on`, the routed counts through `update_look` onto the left stick |
| `csr-input/src/ways.rs`, `mouselook.rs`; F1 `extra.rs`, `look.rs`, `csr/layout.rs` | F1 Mouse `map_wheel_invert` (`LARP_MAP_WHEEL_INVERT`, off): its switch in `ways`, `map_wheel` on the map camera's wheel |
| `csr-pc/src/system/window.rs` | `create`: `detach_ime(window)` (`LARP_IME_DETACH`, on) |
| `csr-sound/Cargo.toml`, `src/crew.rs` | `merged-cpu` dep; `run`: `merged_cpu::mmcss::join_pro_audio()` (`LARP_AUDIO_MMCSS`) |
| `csr-input/Cargo.toml`, `src/script.rs` | windows-sys feature `Win32_System_Performance`; `Scripted::started` an `Option`, `script_anchor` (`LARP_INPUT_ANCHOR_QPC`, tests only) |
| `csr-pc/src/system/mod.rs` | `mod waits; mod shield;`; `install`: `waits::places` after `absent::places` |
| `csr-pc/src/system/reads.rs` | `Lanes::next_of_lane` under `next`; `work(reader)` with the lane and `shield::raise` around `finish`; `shield::memory_priority` as each thread starts |
| `csr-input/src/playstation.rs` | the reader's output reports go one at a time without waiting (`Outgoing`, `Sent`; the write's outcome applied as before) |
| `csr-input/src/keys.rs`, `strength.rs` | `down` and the trigger keys ask `GetAsyncKeyState` for the physical button when Windows swaps them (`buttons_swapped`, `physical`) |
| `csr-input/src/mouselook.rs` | `window_message`: the reclaim branch (`LARP_MOUSE_RECLAIM`); `focus_message`, `reclaim_*` before `register_raw`; two tests |
| `csr-pc/src/render/generate.rs`, `panels/mod.rs` | `watch::cutscene_plays`, `watch::screen_faded` |
| `csr-pc/src/system/threads.rs` | `begins`: `merged_cpu::title_thread()` |
| `csr-pc/src/system/ending.rs` | `gone`: `merged_title::at_exit()`, `csr_loader::log_guard_counts()` |
| `csr-pc/src/system/program.rs` | `LIBRARY`, `START` from `merged_names` |
| `csr-pc/src/system/reads.rs` | `unpacked`: inflate cache look-up and keep; `work`: `hint` (3 lines); helpers `inflated`, `ahead` |
| `csr-pc/src/system/files.rs` | `File::handle()` |
| `csr-core/src/lib.rs` | `pub mod profile;` |
| `csr-loader/src/crash.rs`, `crash_dump.rs` | `append_to_log` and the dump's line: `csr_core::profile::hidden` |
| `csr-pc/src/player/logs.rs` | `redact`: the profile's whole path as `%USERPROFILE%` first (and its tests) |
| `csr-pc/src/system/threads.rs` | `create`: each thread's purpose (`PURPOSES`, `purpose_word`); `priority`: `merged_cpu::prio::priority`, `widen_job_worker` before upstream's hold |
| `csr-pc/src/system/reads.rs`, `render/pipelines.rs` | `merged_cpu::cores::bind_background` (reading threads; a pipeline no draw waits for) |
| `csr-pc/src/render/submit.rs`, `screen_generated.rs` | `merged_cpu::mmcss::join_current_thread` after each frame thread's priority |
| `csr-pc/src/system/services.rs`, `system/mod.rs` | `not_here`: `capture::answer` first; `mod capture;` |
| `csr-pc/src/system/tasks.rs` | test of the lost-task case (mothercore 2ed3694) |
| `csr-pc/src/system/ending.rs` | `gone`: `alerts::session_summary()` |
| `csr-pc/src/settings/mod.rs` | `take`: `alerts::note_change`; `tell_ours`: `PerfAlerts`, `AlertMute`, `CullArea` (`merged_title::cull_area::set_row`) |
| `csr-pc/src/panels/f1/extra.rs` | the `cull_area` start row (`LARP_CULL_AREA`), placed in csr's Upscaling > Detail (`panels/csr/layout.rs`; its words in `locales/csr`) |
| `csr-game/src/settings.rs` | `Ours::PerfAlerts`, `Ours::AlertMute`, `Ours::CullArea`, their rows (and the cull area row's test) |
| `csr-pc/src/panels/mod.rs` | `Panels`: `achievement` (merged_system toast queue drawn), `alert`, painted slots 6 and 7, notices under the achievement toast |
| `csr-pc/src/panels/building.rs`, `waiting.rs` | csr's colours (`waiting::colours`), `building::shown`, `LARP_NO_PLAY_NOW` (on), csr's name in place of the game's |
| `csr-pc/src/panels/f1/look.rs`, `tools.rs`, `base/ready.rs` | `Item::Fair` (`*fair`), `tools::run_fair` |
| `csr-pc/src/render/gates.rs`, `render/mod.rs` | `WINDOW`, `gates_window()` |
| `csr-pc/src/render/card.rs`, `render/mod.rs` | `look`: `vram_reserve::tick()`; `mod vram_reserve;` |
| `csr-pc/src/watch.rs` | `screen_faded()` beside the cutscene watch |
| `csr-pc/src/achievements/pause.rs` | `landing_open()` |
| `csr-pc/src/screenshot.rs` | `folder` is `pub(crate)` (photos go there) |
| `csr-input/src/lib.rs`, `haptics.rs`, `playstation.rs` | `mod battery; mod speaker;`, `speaker::install`; the speaker ring on channels 1 and 2; the HID loop's audio path and headphone jack; `battery::ps_report` |
| `csr-pc/src/achievements.rs` | progress file under `merged_names::HOME`; unlock: `merged_system::toast::unlocked` before upstream's notice |
| `csr-pc/src/panels/f1/base/folders.rs`, `player/mod.rs`, `render/fsr.rs`, `render/nvidia_files.rs`, `screenshot.rs` (+ its tests) | `%LOCALAPPDATA%` folder `merged_names::HOME`; screenshots `merged_names::SHOTS` |

### Names (`merged-names`)

| What | csr |
|---|---|
| the player's folder | `%LOCALAPPDATA%\csr` |
| the library | `csr_native.dll` |
| its entry | `csr_start` |
| the tool | `csr-native.exe` |
| the PC program | `csr.exe` (`merged_names::PROGRAM`, for the start scripts) |
| the run's log | `csr.log` (`merged_names::LOG`, for the start scripts) |
| screenshots | `csr_<time>.png`, `Pictures\csr` |

As the engine has them: the engine's own window name and class, `crashes.log`, `crash-<time>-<pid>.dmp`.

## Game names (title_names, csr game gate)

No name, title id or executable of the title is written in the native tree: `merged_names::title_names` (`native/crates/merged-names/src/title_names.rs`)
reads them once from the title's `MicrosoftGame.config` in its folder (`init` in `Folders::find`). Which build it is stays proven by the
executable's BLAKE3 (`title::BUILD`). The data folder keeps its form (`{:08X}` of the id), so saves stay where they are.

| File | Hook |
|---|---|
| `csr-pc/src/title.rs` | `PROGRAM` and `ID` gone (read at run time); `BUILD`'s comment names no file |
| `csr-pc/src/start.rs` | `title_names::init(&game)?` in `Folders::find`; `exe()` for the program's file (3 places), `id_folder_of(id())` for the data folder, `id()` for `Game::id`; the message box title is `display()` |
| `apps/game/src/main.rs` | usage text says "the game's executable" |
| `csr-pc/src/panels/waiting.rs` | heading and window name from `display()` |
| `csr-input/src/controls_ini.rs` | `<data>\<id_folder()>\controls.ini` (2 lines) |
| `csr-pc/src/player/save_share.rs` | `SCID` const -> `scid()` (`title_names::scid`; tests set a stand-in id); test paths use the stand-in id |
| `csr-pc/src/session.rs` | test paths use a stand-in id |
| `csr-game/src/prompts/hook.rs` | a test's near-miss class name made neutral |
| comments (`csr-game/src/hooks.rs`, `mips.rs`; `csr-input/src/mnk.rs`, `mouselook.rs`, `native_actions.rs`, `vehicle.rs`; `csr-pc/src/engine/textures.rs`, `threads.rs`, `view_angle.rs`; `native/docs/PC_RENDER.md`, `PC_SYSTEM.md`) | the engine's type names without their prefix, "the title" for its name, "<title id>" in docs |

## Left out of csr builds (features off; the public tree does not have them)

- `replacements` (csr-refpack): the hand-written stand-in HLSL (`shaders/replace`) built into the pack maker and taken in place of translations. Off: no
  stand-ins (gate G1), every program is the translation (`build.rs` writes an empty list). User decision 12-24: csr does not carry
  `shaders/replace`; a stand-in comes back only for a program that cannot be translated, and only after asking the user.

## Moved into native/ (so the public tree, which has only native/, builds)

- `locales/` (upstream's top level, with csr's `locales/csr`) -> `native/locales/`: `csr-core/build.rs`, `csr-pc/build.rs`
  (`Path::new("../../locales")`), `csr-pc/src/achievements.rs` (9 `include_str!` lines). Before, a tree with only native/ read
  whatever `locales/` lay beside it (csr's classic catalogs) or failed.
- `native/docs/scenes/test-spot.txt` -> `csr-pc/src/scene/test-spot.txt` (its test's `include_str!`; native/docs is not public).

## SHADDER v12.0: looked at, not taken

- The 4K reflection stride rule of program 130d3d04172e5456 (LMB v0.8.1, in SHADDER's `larp-shader` `by_hash/code.rs`): checked against the
  console program (compute, code 14976 bytes, FNV-1a 0xaaea44c8ba0b0c9e). At +0x4a8 the console has `v_fmac_f32 v15, v17, v16;
  v_mul_legacy_f32 v15, 3.0, v15; v_cvt_u32_f32 v17, v15; v_add_nc_u32 v15, 1, v17`: the index is `u32(3.0 * f) + 1`, the product in
  32-bit float. The rule writes `v_cvt_u32_f32 v17, v15; v_lshl_add_u32 v17, v17, 1, v17` over +0x4ac..+0x4b8: `3 * u32(f) + 1` in
  integers. The two differ where f is not whole, and where 3f passes 2^24 (the float product rounds: if f counts the pixels of a 3840x2160
  output, that is its bottom third, the symptom the rule names). The console computes the float product, and our translation does the
  same, so the rule is a change of the console's code, not a fix of the translation: not taken (exactness). If 4K players see the band, it
  can come back as an opt-in picture rule.
- Low card memory (SHADDER's 6 GB items), checked against the native renderer: the 2 MiB slabs for ray structures it has already (its
  structures' field takes memory by 2 MiB blocks, `render/field.rs` `BLOCK`); the 96 MiB floor of the free texture-heap reserve has no
  counterpart (empty texture heaps go after 5 s, `render/files_card.rs` `KEPT`; `render/files.rs` `RESERVE` is the room left to others when
  unseen textures are trimmed, another quantity); the lazy depth-UAV twin is not taken yet: the twins are made with the texture
  (`render/textures.rs`) and moving that into the barrier recorder (`render/layouts.rs`, on the recording threads) is a renderer change
  for after the renderer review. The 300 m ray-structure clamp: never (gate G2).
