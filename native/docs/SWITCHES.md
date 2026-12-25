# Switches

Every environment switch the native program reads, csr's and upstream's. `merged-system`'s test `switch_registry` fails when code reads a
name that is not listed here, or one listed here is read nowhere; it prints the missing lines in this table's form.

csr's switches have larp's `LARP_*` names (csr's own overlay ones are `CSR_*`). The native engine's go by the native renderer's own names,
`HUSTLER_*` (Hustler by CoinTosser), and so do the build's own variables (`HUSTLER_BUILD_ID`, `HUSTLER_DEFLATE_SRC`, `HUSTLER_OPUS_SRC`).
The launcher shows them under csr's own words.

| Switch | Default | What | Read in |
|---|---|---|---|
| `CSR_BENCHMARK_FAIR` | unset | internal: set by F10's "Benchmark: Series S/X profile" row for the restart into the fair run (`series-s` or `series-x`), beside upstream's HUSTLER_BENCHMARK; gone on the way back. | `crates/csr-pc/src/scene/bench.rs` |
| `CSR_OVERLAY` | on | csr's own look for F9, F10 and the toasts; `0` or `off` gives back the engine's. | `crates/csr-pc/src/panels/csr/mod.rs` |
| `CSR_OVERLAY_SHOTS` | unset | test only: a folder the panel-picture test writes its PNGs to. | `crates/csr-pc/src/panels/csr/mod.rs` |
| `CSR_PERF_OVERLAY` | unset | the size F9 starts at (off, small, medium); wins over LARP_PERF_OVERLAY and the engine's HUSTLER_PERF_OVERLAY. | `crates/csr-pc/src/panels/csr/perf.rs` |
| `HUSTLER_ACHIEVEMENTS` | upstream's | upstream's; see its source | `crates/csr-pc/src/achievements.rs` |
| `HUSTLER_ACH_TROPHY` | upstream's | upstream's; see its source | `crates/csr-pc/src/achievements/pause/trophy.rs` |
| `HUSTLER_ADAPTER` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_ADVISOR` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_AFTER` | unset | internal: a restart's handle of the process before it, which has to be gone first. | `crates/csr-pc/src/system/ending.rs` |
| `HUSTLER_AIM_VIGNETTE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_AMBIENT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_AMBIENT_AIR` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_AMBIENT_CHROMA_SCRUB` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_AMBIENT_RT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/lighting.rs` |
| `HUSTLER_AMBIENT_SPECULAR` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_AMD_CBV_SENTINEL` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/views.rs` |
| `HUSTLER_ANISO` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/begin.rs` |
| `HUSTLER_ANISO_ALL` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/samplers.rs` |
| `HUSTLER_ASPECT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_ASYNC_SUBMIT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_AUDIO_HEAP_LOCK` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_BAKE_FLUSH_NARROW` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_BCPACK_OLD_BC7` | upstream's | upstream's; see its source | `crates/csr-formats/src/bcpack.rs` |
| `HUSTLER_BENCHMARK` | upstream's | upstream's; see its source | `crates/csr-pc/src/scene/bench.rs` |
| `HUSTLER_BENCHMARK_BACK` | upstream's | upstream's; see its source | `crates/csr-pc/src/scene/bench.rs` |
| `HUSTLER_BINDINGS_ONLY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_BUILD_ID` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/mod.rs` |
| `HUSTLER_CACHE_DIR` | upstream's | upstream's; see its source | `crates/csr-core/src/config.rs` |
| `HUSTLER_CACHE_DIR_PICKED` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/folders.rs` |
| `HUSTLER_CARD_BUDGET_MB` | upstream's | upstream's; see its source | `crates/csr-pc/src/rows.rs` |
| `HUSTLER_CARD_BUFFERS_MIN_KB` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_CARD_STEPS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_CLZERO_STATS` | upstream's | upstream's; see its source | `crates/csr-loader/src/console_insn.rs` |
| `HUSTLER_CONSOLE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/mod.rs` |
| `HUSTLER_CONTROLS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/mouse.rs` |
| `HUSTLER_CONTROLS_INI` | upstream's | upstream's; see its source | `crates/csr-input/src/controls_ini.rs` |
| `HUSTLER_CROWD_DENSITY` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_CUTSCENE_BARS` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_CUTSCENE_GATE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_CVV` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_D3D12_DEBUG` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/card.rs` |
| `HUSTLER_D3D12_DRED` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/crash.rs` |
| `HUSTLER_D3D_DEBUG` | off | the D3D12 debug layer in the GPU tests (also read as HUSTLER_D3D_DEBUG); tests only. | `crates/csr-pc/src/d3d.rs` |
| `HUSTLER_DARKENING_STRENGTH` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DARK_EDGES` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DARK_TITLE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DATA_DIR` | upstream's | upstream's; see its source | `crates/csr-core/src/config.rs` |
| `HUSTLER_DATA_DIR_PICKED` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/folders.rs` |
| `HUSTLER_DEFLATE_SRC` | upstream's | upstream's; see its source | `crates/csr-deflate/build.rs` |
| `HUSTLER_DEPTH_OF_FIELD` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DISPLAY_MODE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DISTANT_RT_SHADOWS` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DLSSG` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/screen_tests.rs` |
| `HUSTLER_DLSSG_EACH` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/screen_tests.rs` |
| `HUSTLER_DLSS_PATH` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/nvidia_files.rs` |
| `HUSTLER_DLSS_PRESET` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DRAW_DISTANCE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DSP_GAIN` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_DSTORAGE_CACHE_GB` | upstream's | upstream's; see its source | `crates/csr-pc/src/start.rs` |
| `HUSTLER_DS_HAPTICS` | upstream's | upstream's; see its source | `crates/csr-input/src/haptics.rs` |
| `HUSTLER_DS_LIGHTBAR` | upstream's | upstream's; see its source | `crates/csr-input/src/playstation.rs` |
| `HUSTLER_DS_TOUCHPAD` | upstream's | upstream's; see its source | `crates/csr-input/src/touchpad.rs` |
| `HUSTLER_DS_TRIGGERS` | upstream's | upstream's; see its source | `crates/csr-input/src/haptics.rs` |
| `HUSTLER_DS_TRIGGER_STRENGTH` | upstream's | upstream's; see its source | `crates/csr-input/src/playstation.rs` |
| `HUSTLER_DS_TRIGGER_STRENGTH_LEFT` | upstream's | upstream's; see its source | `crates/csr-input/src/playstation.rs` |
| `HUSTLER_DS_TRIGGER_STRENGTH_RIGHT` | upstream's | upstream's; see its source | `crates/csr-input/src/playstation.rs` |
| `HUSTLER_DUALSENSE` | upstream's | upstream's; see its source | `crates/csr-input/src/frame.rs` |
| `HUSTLER_EACH` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/pipelines.rs` |
| `HUSTLER_EARLY_DEPTH` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_ENGINE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_EXPOSURE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FG_BACKEND` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_FILES_SPLIT_KEPT` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/files_card.rs` |
| `HUSTLER_FIRST_PERSON` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FPS_LINE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_FRAME_GENERATION` | off | wins over the F10 row `frame_generation` and locks it (`off`, `2x`..`6x`). Not set by csr's play scripts or launcher: the row changes frame generation while the game runs (`PC_RENDER.md`, "Switched while the game runs"). | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FRAME_GENERATOR` | DLSS where offered, else FSR | wins over the F10 row `frame_generator` and locks it (`dlss`, `fsr`, `xess`, `mvfg`, `ditto`: DittoSR's by our pacer, 2x). Not set by csr's play scripts or launcher: the row switches the generator while the game runs. | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FRAME_RATE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FRAME_WARP` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FRAME_WARP_MAX_DEG` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FSR4_INT8` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_FSR_PATH` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/fsr.rs` |
| `HUSTLER_GAME_DIR` | upstream's | upstream's; see its source | `crates/csr-core/src/config.rs` |
| `HUSTLER_GAME_KEYBOARD` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_GAME_LANGUAGE` | upstream's | upstream's; see its source | `crates/csr-pc/src/system/title.rs` |
| `HUSTLER_GENERIC_PADS` | upstream's | upstream's; see its source | `crates/csr-input/src/pads.rs` |
| `HUSTLER_GPU_TESTS` | off | `1` lets tests create a real GPU device; without it every GPU test passes by and touches no card. | `crates/csr-pc/src/render/testgpu.rs` |
| `HUSTLER_GPU_UPLOAD` | on | F1's `rebar` row: `0` (off) has the renderer's memory for the processor in ordinary memory the card reads over PCIe, as without Resizable BAR (as `LARP_NO_REBAR=1`; slower, exact). Menu row `rebar` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/cvv.rs` |
| `HUSTLER_HAPTICS_GAIN_DB` | upstream's | upstream's; see its source | `crates/csr-input/src/haptics.rs` |
| `HUSTLER_HDR` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_HDR_MAX_NITS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/begin.rs` |
| `HUSTLER_HDR_PAPER_WHITE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/begin.rs` |
| `HUSTLER_HEAT_HAZE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_HID_PADS` | upstream's | upstream's; see its source | `crates/csr-input/src/pads.rs` |
| `HUSTLER_HOME` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/folders.rs` |
| `HUSTLER_HOME_PICKED` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/folders.rs` |
| `HUSTLER_HUD_PLACEMENT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_HUD_SCALE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_HUD_SIDE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_IME_ENGLISH` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_INDIRECT_BATCH` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_INDIRECT_GUARD` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/indirect.rs` |
| `HUSTLER_INDIRECT_PARTS` | 16 | the parts (2 to 16) a split indirect dispatch runs in, 65,535 groups in x each; fewer relaxes gate G4 (a record past them runs its first so many groups, told). | `crates/csr-pc/src/render/indirect.rs` |
| `HUSTLER_INDIRECT_SPLIT` | on | dispatches of more than 65,535 groups in x run in parts with their first group (every card); `all` splits every indirect dispatch of a program with a group base; `0`/`off` relaxes gate G4 (they run as asked, which Direct3D leaves undefined). | `crates/csr-pc/src/render/recorder.rs` |
| `HUSTLER_INPLACE_VIEW` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_INPUT_SCRIPT` | upstream's | upstream's; see its source | `crates/csr-input/src/script.rs` |
| `HUSTLER_JOIN_PARTS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_KEEP_AWAKE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_KEY_STICK_MENU` | upstream's | upstream's; see its source | `crates/csr-input/src/mnk.rs` |
| `HUSTLER_KIND` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/pipelines.rs` |
| `HUSTLER_LANGUAGE` | upstream's | upstream's; see its source | `crates/csr-core/src/i18n.rs` |
| `HUSTLER_LATEWARP` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/warp_tests.rs` |
| `HUSTLER_LEAVE_OUT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_LENS_FLARE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_LMB_MELEE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_LOG` | upstream's | upstream's; see its source | `crates/csr-core/src/logging.rs` |
| `HUSTLER_LOG_FILE` | upstream's | upstream's; see its source | `crates/csr-core/src/logging.rs` |
| `HUSTLER_MAP_DRAG_INVERT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MAP_DRAG_SENS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MENU_CONSOLE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_DLSS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_FG_TYPE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_FPS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_FRAMEGEN` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_GRAPHS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MENU_LAYOUT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MENU_MOUSE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MENU_PRESET` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_RES` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_RT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MENU_S_RES` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_MIP_BIAS` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_MIRROR_AMBIENT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_MNK` | upstream's | upstream's; see its source | `crates/csr-input/src/frame.rs` |
| `HUSTLER_MNK_BINDINGS` | upstream's | upstream's; see its source | `crates/csr-input/src/mnk.rs` |
| `HUSTLER_MOUSE_CAPTURE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MOUSE_INVERT_Y` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MOUSE_LINEAR_LOOK` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MOUSE_RAW_THREAD` | upstream's | upstream's; see its source | `crates/csr-input/src/mouselook.rs` |
| `HUSTLER_MOUSE_SENS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_MOVIE_GATE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NARROW_BARRIERS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NATIVE_MOUSE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_ADVISOR` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_AIM_VIGNETTE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_DOF` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_HEAT_HAZE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_LENS_FLARE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_PADS` | upstream's | upstream's; see its source | `crates/csr-input/src/pads.rs` |
| `HUSTLER_NO_SCREEN_GRADIENT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_SCREEN_OVERLAY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_NO_TEARING` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/begin.rs` |
| `HUSTLER_NO_VIGNETTE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_OPUS_SRC` | upstream's | upstream's; see its source | `crates/csr-opus/build.rs` |
| `HUSTLER_ORDER_FIXES` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/ordering.rs` |
| `HUSTLER_PACE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_PAD_BUTTONS` | upstream's | upstream's; see its source | `crates/csr-input/src/generic.rs` |
| `HUSTLER_PAD_HOTKEYS` | upstream's | upstream's; see its source | `crates/csr-input/src/hotkeys.rs` |
| `HUSTLER_PAD_LOG` | upstream's | upstream's; see its source | `crates/csr-input/src/stadia.rs` |
| `HUSTLER_PAD_SECONDS` | upstream's | upstream's; see its source | `crates/csr-input/src/playstation.rs` |
| `HUSTLER_PAINTED_EVERY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_PANEL_COLOR` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_CORNER` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_COST` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_CPU` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_FPS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_GAME` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_GPU` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_GPU_TEMP` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_GRAPHS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_MEMORY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_OPACITY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_PICTURE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_SCALE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_PANEL_SEE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_SMALL_DETAIL` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PANEL_SPECS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PARACHUTE_GUARD` | upstream's | upstream's; see its source | `crates/csr-pc/src/start.rs` |
| `HUSTLER_PART` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/pipelines.rs` |
| `HUSTLER_PATCH_CLZERO` | upstream's | upstream's; see its source | `crates/csr-loader/src/console_insn.rs` |
| `HUSTLER_PAUSE_BARS` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_PAUSE_ENTRIES` | upstream's | upstream's; see its source | `crates/csr-pc/src/achievements/pause.rs` |
| `HUSTLER_PAUSE_IDLE_SECS` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_PC_CENSUS` | upstream's | upstream's; see its source | `crates/csr-pc/src/system/census.rs` |
| `HUSTLER_PC_FENCE_LIFETIMES` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/ends.rs` |
| `HUSTLER_PC_FILES` | upstream's | upstream's; see its source | `crates/csr-pc/src/system/files.rs` |
| `HUSTLER_PC_GONE_ENDS` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/submit.rs` |
| `HUSTLER_PC_HEAP_CHECK` | upstream's | upstream's; see its source | `crates/csr-pc/src/system/heap_check.rs` |
| `HUSTLER_PC_JOB_LOOK` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/jobs.rs` |
| `HUSTLER_PC_JOB_ORDER` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/order.rs` |
| `HUSTLER_PC_RENDER_AGAIN` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/prepare.rs` |
| `HUSTLER_PC_RENDER_CACHED_CHECK` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/cached.rs` |
| `HUSTLER_PC_RENDER_COMPILE` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/prepare.rs` |
| `HUSTLER_PC_RENDER_COMPUTE_AS_DIRECT` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/submit.rs` |
| `HUSTLER_PC_RENDER_EVERY` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/present.rs` |
| `HUSTLER_PC_RENDER_GPU_UPLOAD` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/cvv.rs` |
| `HUSTLER_PC_RENDER_KEEP` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/start.rs` |
| `HUSTLER_PC_RENDER_LABELS` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/labels.rs` |
| `HUSTLER_PC_RENDER_LATE_FILES` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/files.rs` |
| `HUSTLER_PC_RENDER_LATE_FRAMES` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/turns.rs` |
| `HUSTLER_PC_RENDER_LEARN` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/start.rs` |
| `HUSTLER_PC_RENDER_LOOK` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/listing.rs` |
| `HUSTLER_PC_RENDER_LOOKS` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/looks.rs` |
| `HUSTLER_PC_RENDER_PACK` | upstream's | upstream's; see its source | `crates/csr-pc/src/start.rs` |
| `HUSTLER_PC_RENDER_PIPELINES` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/start.rs` |
| `HUSTLER_PC_RENDER_PREPARE` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/prepare.rs` |
| `HUSTLER_PC_RENDER_RAYS` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/light.rs` |
| `HUSTLER_PC_RENDER_SKIP_INDIRECT` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/indirect.rs` |
| `HUSTLER_PC_RENDER_SPACE` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/space.rs` |
| `HUSTLER_PC_RENDER_SWAP` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/prepare.rs` |
| `HUSTLER_PC_RENDER_TIMES` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/clock.rs` |
| `HUSTLER_PC_RENDER_TIMES_NAMED` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/clock.rs` |
| `HUSTLER_PC_RENDER_TOP_BUILD` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/rays.rs` |
| `HUSTLER_PC_RENDER_TRY` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/trial.rs` |
| `HUSTLER_PC_RENDER_TRY_FROM` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/trial.rs` |
| `HUSTLER_PC_RENDER_TRY_LIBRARY` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/trial.rs` |
| `HUSTLER_PC_RENDER_TRY_MOST` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/trial.rs` |
| `HUSTLER_PC_RENDER_TRY_PART` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/trial.rs` |
| `HUSTLER_PC_RENDER_TRY_WAITS` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/trial.rs` |
| `HUSTLER_PC_RENDER_WAIT` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/start.rs` |
| `HUSTLER_PC_RENDER_WATCH` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/listing.rs` |
| `HUSTLER_PC_SCALE` | upstream's | upstream's; see its source | `crates/csr-pc/src/scale.rs` |
| `HUSTLER_PC_SOUND_RECORD` | upstream's | upstream's; see its source | `crates/csr-sound/src/lib.rs` |
| `HUSTLER_PERF_OVERLAY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/begin.rs` |
| `HUSTLER_PIPELINE_RELEASE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PIPELINE_WORKERS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_PLACED_FILLS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PORT_CONSTANTS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PRELOAD_JOBS` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_PROBE_NEUTRAL` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_PROFILE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_PROMPTS` | upstream's | upstream's; see its source | `crates/csr-input/src/prompts.rs` |
| `HUSTLER_PS_CREATE_SELECT` | upstream's | upstream's; see its source | `crates/csr-input/src/hotkeys.rs` |
| `HUSTLER_QUAD` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/pipelines.rs` |
| `HUSTLER_RAIN_FIX` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/rain.rs` |
| `HUSTLER_RAIN_RANGE` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_RAM_TRIM` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_RAY_TRACING` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_RECORDING_THREADS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_RECORD_GUARD` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/record_guard.rs` |
| `HUSTLER_RECORD_SIDE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_REFLEX` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_RELAY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_RESOLUTION` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_RESTARTED_FROM` | upstream's | upstream's; see its source | `crates/csr-pc/src/system/ending.rs` |
| `HUSTLER_RR` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_RRB` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_RR_PRESET` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_RT_GATHER_BARRIER` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/ordering.rs` |
| `HUSTLER_SCENE` | upstream's | upstream's; see its source | `crates/csr-pc/src/scene/mod.rs` |
| `HUSTLER_SCENE_END` | upstream's | upstream's; see its source | `crates/csr-pc/src/scene/bench.rs` |
| `HUSTLER_SCENE_SHOTS` | upstream's | upstream's; see its source | `crates/csr-pc/src/scene/mod.rs` |
| `HUSTLER_SCREENSHOT_DIR` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_SCREEN_OVERLAY` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SCRIPT_NULL` | upstream's | upstream's; see its source | `crates/csr-loader/src/script_null.rs` |
| `HUSTLER_SDL_PATH` | upstream's | upstream's; see its source | `crates/csr-input/src/sdl.rs` |
| `HUSTLER_SHADOW_LIFT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SHARED` | unset | internal: for the process that compiles, handles of the sheet and of the game's process. | `crates/csr-pc/src/render/prepare.rs` |
| `HUSTLER_SHARPENER` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SHARPENING` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SKIP_BINK` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_SKIP_INTRO` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SKIP_START` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SKIP_TITLE_ASSERTS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_SLOT_PUBLISH_ORDER` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/views.rs` |
| `HUSTLER_SOFT_VIEWS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_SPACE_UNMAP_REUSED` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/space.rs` |
| `HUSTLER_STACKS` | upstream's | upstream's; see its source | `crates/csr-loader/src/stacks.rs` |
| `HUSTLER_STREAM_BUDGET_MB` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/begin.rs` |
| `HUSTLER_STRETCH` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_SUBRENDER_WORKERS` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/threads.rs` |
| `HUSTLER_SUPERSAMPLING` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_TEARING` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_TEST` | upstream's | upstream's; see its source | `crates/csr-core/src/switch.rs` |
| `HUSTLER_TEST_ALIVE` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/ahead.rs` |
| `HUSTLER_TEST_ALONE` | unset | test only: the engine's own tests read it. | `crates/csr-input/src/lib.rs` |
| `HUSTLER_TEST_BINDINGS_UNWATCHED` | unset | test only: the engine's own tests read it. | `crates/csr-input/src/mnk.rs` |
| `HUSTLER_TEST_COMPILES` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/prepare_tests.rs` |
| `HUSTLER_TEST_COSTS` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/prepare_tests.rs` |
| `HUSTLER_TEST_COUNT` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/prepare_tests.rs` |
| `HUSTLER_TEST_ENDS` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/space.rs` |
| `HUSTLER_TEST_GAME` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/system/files_tests.rs` |
| `HUSTLER_TEST_HOW` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/prepare_tests.rs` |
| `HUSTLER_TEST_KEPT` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/ahead.rs` |
| `HUSTLER_TEST_LIST` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/created.rs` |
| `HUSTLER_TEST_LISTS` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/created.rs` |
| `HUSTLER_TEST_MET` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/ahead.rs` |
| `HUSTLER_TEST_MOST` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/ahead.rs` |
| `HUSTLER_TEST_PACK` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/pack.rs` |
| `HUSTLER_TEST_PICTURE` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/panels/building.rs` |
| `HUSTLER_TEST_PICTURES` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/tests.rs` |
| `HUSTLER_TEST_PLACES` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/sampler_places.rs` |
| `HUSTLER_TEST_PROGRAM` | unset | test only: the engine's own tests read it. | `crates/csr-input/src/program_tests.rs` |
| `HUSTLER_TEST_SAVES` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/system/saves.rs` |
| `HUSTLER_TEST_SCENES` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/scene/mod.rs` |
| `HUSTLER_TEST_UNPACKED` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/system/store_tests.rs` |
| `HUSTLER_TEXSPK_PASS_MS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_TEXTURE_DETAIL` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_TEXTURE_NO_WAIT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_TEXTURE_QUALITY` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_TEXTURE_ROOM_PERCENT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/base/rig.rs` |
| `HUSTLER_THIN` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_TRACE_FOV` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/view_angle.rs` |
| `HUSTLER_TRACY_FINE` | upstream's | upstream's; see its source | `crates/csr-tracy/src/lib.rs` |
| `HUSTLER_TRACY_WAIT` | upstream's | upstream's; see its source | `crates/csr-tracy/src/lib.rs` |
| `HUSTLER_TRAFFIC_DENSITY` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_UI_PCT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/overlay/dfont.rs` |
| `HUSTLER_UPSCALER` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_UPSCALER_SCALE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_VEHICLE_AUTO_CENTER` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_VIEW_FORMAT_CHECK` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/textures.rs` |
| `HUSTLER_VIGNETTE` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_VSYNC` | upstream's | upstream's; see its source | `crates/csr-pc/src/render/refresh.rs` |
| `HUSTLER_WARP` | unset | test only: the engine's own tests read it. | `crates/csr-pc/src/render/pipelines.rs` |
| `HUSTLER_WATER_LIGHT` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_WC_NO_BACK` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_WEATHER` | upstream's | upstream's; see its source | `crates/csr-game/src/settings.rs` |
| `HUSTLER_WEATHER_FIX` | off | `1`: the weather and season fixes installed before the title runs (game build 1.0.2.1); goes first, else F10 row `weather_fix` (larp's), off by default. | `crates/csr-pc/src/engine/weather.rs` |
| `HUSTLER_WHAT_LIMITS_FPS` | upstream's | upstream's; see its source | `crates/csr-pc/src/rows.rs` |
| `HUSTLER_WHEEL_HOLD` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_WHEEL_SCROLL_INVERT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_WHEEL_SENS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_ACH_TOAST` | off | achievement unlocks show as csr's toast (queue in merged-system, drawn by csr's overlay) instead of upstream's notice. | `crates/merged-system/src/toast.rs` |
| `LARP_ALLOW_TAA_OFF` | off | `1`: the setting `taa = 0` counts while DLSS, FSR, XeSS or DittoSR makes the picture large; by default the engine's own TAA value stays then (1 where that is 0), since those upscalers need its jitter. From vodka v0.9.0 (larp-more-better v0.8.0). Menu row `allow_taa_off` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/settings/mod.rs` |
| `LARP_ADS_SENS` | 1 | the mouse look's multiplier while aiming a weapon on foot (0.1 to 2; F1 Mouse "Aiming sensitivity", `ads_sensitivity`, wins once set there); 1 leaves the look as it is, and the weapon is read only when it is not 1. From larp. | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_AMD_DRIVER_CACHE_CHECK` | on (AMD only) | a lost AMD driver shader cache makes the next start prepare again; `log` only says it, `0` off. | `crates/csr-pc/src/render/amdcache.rs` |
| `LARP_ANTILAG2` | off | `1`: AMD Anti-Lag 2 at the game tick (AMD only; rests while frames are generated). F10 row `antilag2`. | `crates/csr-game/src/settings.rs` |
| `LARP_ANTILAG2_MAX_FPS` | unset | a frame cap Anti-Lag 2 is told about (0 = none). | `crates/csr-pc/src/render/antilag.rs` |
| `LARP_AUDIO_MMCSS` | off | opt-in: the sound's decoding threads (XMA, Opus, reverb) also join MMCSS "Pro Audio" (scheduled on a busy CPU; crackle on CPU-bound PCs); where Windows refuses, the log says to check the MMCSS service. Scheduling only. From vodka v0.9.2 (#5286). Menu row `audio_mmcss` (F10/F1, next start; the variable wins). | `crates/merged-cpu/src/mmcss.rs` |
| `LARP_AUDIO_PACER_HIRES` | off | opt-in, experimental (measure first): `1` makes the title's two audio pacers' 1 to 10 ms sleeps wait on a high-resolution timer for the time asked; only when they wake changes, never what they mix. From larp (larp-more-better v0.7.0 PR #219, tequila). Menu row `audio_pacer_hires` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/waits.rs` |
| `LARP_AUDIO_PRIO` | unset (time critical as asked) | the priority the sound's thread gets for its time-critical wish (-15..15); not under `LARP_THREAD_PRIO=clamp`. | `crates/merged-cpu/src/prio.rs` |
| `LARP_BG_ECORES` | off | on a hybrid, the file-reading threads and pipeline workers making a pipeline no draw waits for select the E-cores. | `crates/merged-cpu/src/cores.rs` |
| `LARP_BRING_WAIT_MS` | 2000 | how long work the engine does once waits for its texture's bytes (gate G3), milliseconds. | `crates/csr-pc/src/render/views.rs` |
| `LARP_BUG_BUNDLE` | on | Ctrl+F12 zips the logs for a bug report; `0` turns the key off. | `crates/csr-pc/src/bug_bundle.rs` |
| `LARP_CACHE_PURGE_AFTER_TDR` | on | pipelines kept in a lost device's last minutes are dropped from the cache. | `crates/csr-pc/src/render/compiled.rs` |
| `LARP_CAS_TO_LOCK_ADD` | off | 44 compare-exchange loops that add a constant become one lock xadd. | `crates/merged-title/src/title_opt.rs` |
| `LARP_CHILD_GUARD` | on | a child entity that is gone is skipped, not called; 0 the title's. | `crates/merged-title/src/childguard.rs` |
| `LARP_COLOUR_STRENGTH` | 100% | the row `colour_strength` (0%-150%): how strong the finished picture's colours are, in light, in the present pass (towards its BT.709 / BT.2020 grey or away); the interface stays. Changes the picture: opt-in (100% = as drawn). | `crates/csr-game/src/settings.rs` |
| `LARP_COMMAND_MEMORY_AHEAD` | on (NVIDIA only) | the driver's command memory is taken on a thread while the game starts. | `crates/csr-pc/src/render/prewarm.rs` |
| `LARP_COMPILER_GUARD` | narrow | a crash of the driver's compiler (AMD's) leaves one pipeline out instead of ending the game; `broad` catches more threads, `0` off. Covers pipelines made in play and ahead of their draws; not the compile before play (the prepare step ends there). Nothing is left out by default: RX 9000's known compiler crashes (the glass pre-pass, 3 compute programs) are compiled like the rest. | `crates/csr-pc/src/render/guard.rs` |
| `LARP_CORES` | free | where the engine's threads run: free (Windows decides), fast (Intel P-cores / X3D cache CCD), ccd (fast, one CCD on symmetric parts). Binds nothing where cores are all alike. | `crates/merged-cpu/src/placement.rs` |
| `LARP_CORE_THREADS` | off | main or busiest: the engine's main (or busiest) thread gets a core of its own. | `crates/merged-cpu/src/cores.rs` |
| `LARP_CRASH_DUMP` | small | memory dump beside crashes.log when a crash ends the process: small, full, 0 none. | `crates/csr-loader/src/crash_dump.rs` |
| `LARP_CULL_AREA` | off | 1: the near-detail area's far corners worked out in f64 (props and plants near the player stop dropping out of full detail for single frames); not console-exact, so opt-in; F10 Upscaling > Detail `cull_area` (next start). The function and its 8 calls byte-checked, all or none. From SHADDER v12.0 (PengVIn via Fidelity). | `crates/merged-title/src/cull_area.rs` |
| `LARP_D3D12_BG_MODE` | unset (D3D12's own) | `no-work`, `no-profiling`, `allowed` or `default`: the driver's background processing of the game's programs, set once when the world is first drawn. `no-work` stops new background recompiles (NVIDIA crash #1176) and may cost speed. The first two need Windows' Developer Mode, which csr never turns on: without it the log says the mode stays. From vodka v0.9.2. Menu row `d3d12_bg_mode` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/bgmode.rs` |
| `LARP_D16_BIAS` | on | exactness: pipelines drawing to the console's 16-bit depth with stencil (formats 118-120, run as 32-bit float depth) get their constant DepthBias x256 (saturating), the console's bias for depths 0.5-1 and closer below (shadow acne); slope bias and clamp unchanged. `0` off. Changed pipelines compile once more before play. Menu row `d16_bias` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/depth_bias.rs` |
| `LARP_DITTOSR_PATH` | unset | folder of DittoSR's FidelityFX library (its upscaler, and its frame generation for `frame_generator = ditto`) when not in `dittosr\` beside the program. | `crates/csr-pc/src/render/fsr.rs` |
| `LARP_DIV4_PATCH` | off | a constant size lookup without a division. | `crates/merged-title/src/title_opt.rs` |
| `LARP_DLSS_JITTER_FLOOR` | on | where DLSS makes the picture (NVIDIA), the engine is told of at least 16 jitter phases (32 with Ray Reconstruction), as NVIDIA's guides ask; above that the count is 8 times the ratio of pixel areas (8 at DLAA). FSR, DittoSR, XeSS and the engine's own keep their counts. `0` keeps the area count for DLSS too. From funk-larp v2.2.0 via larp. Menu row `dlss_jitter_floor` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/dlss.rs` |
| `LARP_DLSS_KEEP_SR` | auto | NVIDIA, with Ray Reconstruction: whether DLSS Super Resolution stays ready beside it (a fallback picture then needs no new feature mid-list, a hitch). auto: kept while the card has 10 GiB or more and 1 GiB of it free; otherwise let go after 300 Ray Reconstruction pictures in a row, and held for 60 s (doubling up to 10 min) where the game wants it again within 15 s; over the budget it goes. `1` always kept, `0` always let go. From vodka v0.9.2. Menu row `dlss_keep_sr` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/dlss.rs` |
| `LARP_DLSS_MASK_COMBINE` | off | `1` (NVIDIA, with Ray Reconstruction and the engine's masks, `LARP_UPSCALER_MASKS=1`): Ray Reconstruction's bias mask is the larger of the engine's reactive and transparency masks at each pixel, so car glass and windows do not keep the history of what they mirrored (red or salmon blotches); Super Resolution keeps the masks as they are. vodka has it on with the masks; off here until an NVIDIA run has seen it. From vodka v0.9.2 (#4265, Finesse9x, after tequila). Menu row `dlss_mask_combine` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rr_glass.rs` |
| `LARP_DRED_AFTER_HANG` | on | the start after a GPU loss turns DRED on to say where the card stopped. | `crates/csr-pc/src/system/safe_start.rs` |
| `LARP_DRIVER_CACHE_TRIM` | auto | auto: on for an NVIDIA card on Windows (not Wine) with 24 GiB of memory or less, off otherwise (AMD: off); `1` on anywhere, `0` off. An idle thread drops the pages of NVIDIA's mapped shader cache files (DXCache, NV_Cache) from the game's working set every minute and after pipeline bursts (they go to the standby list and come back with a soft fault). System memory only, nothing drawn changes. From clancy via larp. Menu row `driver_cache_trim` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/drivercache.rs` |
| `LARP_DSTORAGE_MEMPRIO` | unset | opt-in: `low` or `verylow` gives the reading threads that memory priority, so the archive pages they stream through the file cache are the first reused from standby, before the game's own trimmed pages; not their CPU priority. Unset: unchanged. From larp. Menu row `dstorage_memprio` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/shield.rs` |
| `LARP_DSTORAGE_SHIELD` | off | opt-in: an urgent read on one of the first two reading threads runs at the highest thread priority from its start to its landing, the two sharing 60 ms of that per rolling 100 ms; the thread's priority is put back after each read. Only when reads run. From larp (vodka v0.9.1). Menu row `dstorage_shield` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/shield.rs` |
| `LARP_DS_BT_HAPTICS` | on | DualSense haptics over Bluetooth (audio-rate actuators by the HID output report). | `crates/csr-input/src/haptics.rs` |
| `LARP_DS_POLICE_RADIO` | on | with the DualSense speaker, the police scanner radio plays on the pad's speaker too. | `crates/csr-input/src/speaker.rs` |
| `LARP_DS_PS5_FEEL` | auto (on with a PlayStation pad) | the PS5 build's haptic feel for the DualSense; `on`/`off`. | `crates/csr-input/src/feel.rs` |
| `LARP_DS_SPEAKER` | on | a wired DualSense's own speaker plays the sounds the PS5 build sends there (title audio patched at the start, byte-checked; only with a DualSense on USB and USB haptics). | `crates/csr-input/src/speaker.rs` |
| `LARP_DS_SPEAKER_GAIN_DB` | 0 | the pad speaker's level in dB (-24..24); F10's DualSense speaker level row (-12..+6), live. | `crates/csr-input/src/speaker.rs` |
| `LARP_ENGINE_PIPELINE_WAIT` | dispatches | a dispatch whose program's pipeline object the engine has not made yet waits until it is made, with no time limit (the watchdog is told meanwhile; G1). Opt-in, relaxing G1 and counted there: `cut` leaves such a dispatch out once the engine made no pipeline object for 250 ms; `0`/`off` leaves it out at once (the native renderer's own). `1`/`all` (a test): a draw also waits for its object's pipeline, which the title's own draw leaves out (+0xBFDDB). | `crates/csr-pc/src/render/recorder.rs` |
| `LARP_ENTITY_GUARD` | on | the title's entity test reading the model of an entity whose model it does not know (+0x4aad563) counts it as no match instead of crashing; `0` leaves the crash. Byte-checked at start, all or none; counted in the log. From Clancy v1.11 via SHADDER v12.0. | `crates/csr-loader/src/entity_guard.rs` |
| `LARP_ENTRY_TYPE_GUARD` | on | a pack entry whose type none of the title's three tables holds gets the title's own "no type" (0xFF, which every reader of the type takes) instead of the read of address 0xE at +0x56EDAB that ends the game; the pack's own registration still gets the null (and stops, with a line). Stability guard: changes nothing but that crash; counted in the log. Five sites byte-checked. `0` leaves the crash. From Clancy v2.0.1 (438d71cd). Menu row `entry_type_guard` (F10/F1, next start; the variable wins). | `crates/merged-title/src/entry_type.rs` |
| `LARP_EXIT_GAME` | on | the title's own Exit Game row in its pause menu shown (the provider's visibility call given "shown" at +0x2356CC2) and answered: choosing it ends the game as the window's close button does (the `EXIT_GAME` script event taken at the dispatcher's slot +0x62F1010, every other event handed on). Every site byte-checked. `0` leaves the menu as it is. From larp-more-better v0.8.1. Menu row `exit_game` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/exit_game.rs` |
| `LARP_FAST_SCAN_4DA9EC0` | off | a faster scan in a function run once per recording task. | `crates/merged-title/src/title_opt.rs` |
| `LARP_FG_RESET_GUARD` | off | `1`: a temporal reset the title asks for is handed to frame generation only where the camera may have cut (none before, or moved 25 units, turned 45 degrees or changed its angle of view by a quarter since the frame before); else the generated pictures keep their history (no doubled picture while driving). The upscaler is told as before. Opt-in. Menu row `fg_reset_guard` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/fg_reset.rs` |
| `LARP_FG_SKIP_REASONS` | off | the first frame-generation presents without inputs said one by one in the log. | `crates/csr-pc/src/render/fgskip.rs` |
| `LARP_FG_WAITABLE_DRAIN` | off | `1`: drain the frame-latency waitable before FSR frame generation presents (pacing test). | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FLIGHT_MOUSE` | off | opt-in: in the pilot's seat the mouse pitches and rolls (left stick, the stronger of keys and mouse) instead of turning the camera; back in the middle 40 ms after it stops (F1 Vehicle "Mouse flies aircraft", `flight_mouse`, wins once set there). From larp. | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_FRAMES_GIVE_UP` | off | `1`: the old 10 s give-up for lists begun and never sent (G3 escape); default waits for them. | `crates/csr-pc/src/render/ends.rs` |
| `LARP_FRAME_BATCH_GUARD` | on | a frame batch take that finds the title's batch context pool empty (+0x8f67e7, an `int3`: hitch or screen share starving job workers) waits up to 5 s for a context and tests the pool again instead of breaking; `0` leaves the break. Stability guard: changes nothing but that crash; byte-checked at start, counted in the log. From larp (larpcity #2989). Menu row `frame_batch_guard` (F10/F1, next start; the variable wins). | `crates/csr-loader/src/frame_batch_take.rs` |
| `LARP_FRAME_TIMES` | unset | a file: every time between two of the engine's shown frames (µs, oldest first) is appended, one line per log frame line (`<unix ms> <us> <us> ...`), for true 1 % / 0.1 % lows; the launcher's frame time reader scores it. Real frames only (generated pictures are not written: G5). From larp (tequila 827511da91). Menu row `frame_times` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/frame_times.rs` |
| `LARP_FRAME_WAITABLE_TIMER` | off | opt-in (measure first): the frame limiter's waits sleep on a high-resolution waitable timer and spin only their last 0.4 ms (in place of Windows' sleep and a 1.5 ms spin): the same deadlines, less CPU; off until an A/B shows no wait ends later. From vodka v0.9.0 (on there). Menu row `frame_waitable_timer` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/pace.rs` |
| `LARP_FRAME_WARP_OWN` | auto | with the row `frame_warp` on (off by default): `auto` our own program turns the pictures where NVIDIA's latewarp library cannot be had (any card, AMD too); `1` always (A/B on an RTX card), `0` never. Turns about the camera's eye; stands aside with frame generation. Experimental. Menu row `frame_warp_own` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/warp/own.rs` |
| `LARP_FSR4_DLL` | unset | test only: an FSR 4 DLL whose providers the test reads. | `crates/csr-pc/src/render/fsr4_models.rs` |
| `LARP_FSR4_MODEL` | auto | the FSR 4 network: auto, fp8, int8, int8_rdna2 or lite. | `crates/csr-pc/src/render/fsr4_models.rs` |
| `LARP_FSR_FG_ASYNC` | off | `1`: FSR frame generation on AMD's async compute queue (rests on timing; larp measured +4.8%). | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FSR_FG_HOLD_FRAMES` | 120 (RX 7000/9000) | world frames after a start or load in which nothing is generated (larp's RX 9070 XT hang fix); 0 off. | `crates/csr-pc/src/render/generate.rs` |
| `LARP_FSR_FG_SWAPCHAIN` | off | `1`: FSR frame generation through AMD's own swap chain (AMD RX 6000-9000); default our pacer. Wins over the F10 row `fsr_fg_swapchain`, which switches it while the game runs. | `crates/csr-game/src/settings.rs` |
| `LARP_FSR_FG_SWAPCHAIN_VERSION` | newest | the AMD frame generation swap chain version to ask for. | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FSR_FG_VERSION` | newest | the FSR frame generation version to ask for. | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FSR_PATH` | unset | the folder with AMD's FSR effect DLLs (else HUSTLER_FSR_PATH, else `fsr` beside the program). | `crates/csr-pc/src/render/fsr.rs` |
| `LARP_FSR_RAY_REGEN` | auto | AMD FSR Ray Regeneration (AMD's denoiser before FSR; a picture change, so off by default). `auto`/unset: probed on an RX 9000 (RDNA 4) only, the F10 row `fsr_ray_regen` decides (off by default); `1`: the row on and probed on any AMD card (AMD's runtime still refuses those before the RX 9000); `0`: the row off, nothing probed or loaded. Needs FSR upscaling and AMD's signed `amd_fidelityfx_denoiser_dx12.dll` beside its loader in `fsr`. On another maker's card, and on an RX 6000/7000 unless `1`, nothing of it is loaded. While it runs the engine's reflection filters stand down as for Ray Reconstruction. | `crates/csr-game/src/settings.rs` |
| `LARP_FSR_RAY_REGEN_BYPASS` | 1 | 0..16: the weight of the engine's reactive mask for what goes around AMD's denoiser (transparencies, particles); 0 none. Menu row `ray_regen_bypass` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rayregen.rs` |
| `LARP_FSR_RAY_REGEN_DIFFUSE_HIT` | 10 | metres: the hit distance handed with the diffuse signal (the engine gives none). Menu row `ray_regen_diffuse_hit` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rayregen.rs` |
| `LARP_FSR_RAY_REGEN_MAX_RADIANCE` | 100 with an exposure, else AMD's | 0..65504: AMD's maximum radiance in the exposure-normalised units; `0` keeps AMD's own. Menu row `ray_regen_max_radiance` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rayregen.rs` |
| `LARP_FSR_RAY_REGEN_SPLIT` | roughness | how the picture is split between AMD's diffuse and specular signals: `roughness`, `albedo` or `specular`. Menu row `ray_regen_split` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rayregen.rs` |
| `LARP_FSR_RAY_REGEN_STABILITY` | 0.5 | 0..1: AMD's stability bias (AMD's 1 darkens fog and steam, as the open bridges found). Menu row `ray_regen_stability` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rayregen.rs` |
| `LARP_FSR_RAY_REGEN_VALIDATION` | off | `1`: AMD's exhaustive validation of the denoiser's inputs (slower; warnings in the log, for a bug report). Menu row `ray_regen_validation` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rayregen.rs` |
| `LARP_FULL_REFLECTIONS` | off | `1`: reflections traced on the full grid at every ray-tracing quality below the finest (three 12-byte switches of the title's quality table +0x6b4d760; GPU cost, not the console's picture). The row `full_reflections`; at the next start. | `crates/csr-game/src/settings.rs` |
| `LARP_GAS_RAMP` | off | opt-in: keyboard driving's gas key eases the throttle trigger up over so many ms (up to 5000) and lets it down over 250 ms, so a tap gives light gas; a mouse button bound to gas stays instant (F1 Vehicle "Keyboard gas ramp", `gas_ramp`, wins once set there). From vodka v0.9.2 (#45/#50). | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_GPU_AWAKE_LIGHT` | off | `1`/`on`: while the title draws next to nothing (fewer than 500 draws a frame for 4 frames: menus, black screens, loading; at most 180 s a stretch, until 1.5 s of heavy frames) a heartbeat of ours keeps an AMD card's clocks up (one wave of an integer loop on a compute queue of its own, at most two queued; nothing reads it). `count`: only the log of the stretches. No picture change; power cost behind menus. NVIDIA's Reflex boost side not included. Menu row `gpu_awake_light` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/awake.rs` |
| `LARP_HAIR_SHADOW_FIX` | off | `1`: hair goes through the sun's hair tile shadows whatever `rt_local_shadows` is (bit 28 of the hair's draw flags set at +0x3b10a5): no glowing hair against the sun at the lowest setting; the local lights' RT shadows unchanged. Picture change vs the title's lowest: opt-in, at start. Menu row `hair_shadow_fix` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/hair.rs` |
| `LARP_HDR_REFRESH` | off | `1`: once the world has been drawn for 2 s in HDR, the title's HDR black level goes one step off for one settings apply and back at the next, so the title takes its HDR settings again (vodka's fix for a picture that starts dim in HDR, on there by default; whether the native title needs it is not known, so try it where HDR starts dim). A black level changed meanwhile stays. Nothing without HDR. From vodka v0.9.2 (#1287, somacoder). Menu row `hdr_refresh` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/settings/hdr_refresh.rs` |
| `LARP_IME_DETACH` | on | the game window has no input method, so a CJK one (Pinyin, Sogou, Japanese, Korean) never opens its candidate box or takes WASD/Shift in play; `0` keeps it. Only the game window. The opt-in English keyboard (`english_keyboard`) stays as it is. From larp. Menu row `ime_detach` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/window.rs` |
| `LARP_INFLATE_CACHE` | off | zlib reads from files kept unpacked in RAM for the run; the same read again is a copy. | `crates/merged-system/src/reads.rs` |
| `LARP_INFLATE_CACHE_MB` | 512 | the inflate cache's size in MiB (least recently used goes first). | `crates/merged-system/src/reads.rs` |
| `LARP_INFLATE_CACHE_VERIFY` | on | each hit's bytes checked against their BLAKE3; 0 checks only the length. | `crates/merged-system/src/reads.rs` |
| `LARP_INPUT_ANCHOR_QPC` | unset | tests only: with `HUSTLER_INPUT_SCRIPT` whose first line begins `# armed `, the script's seconds count from the QueryPerformanceCounter value a scene plugin writes here later (no step before that). From larp (Dagorhir 0283772231). | `crates/csr-input/src/script.rs` |
| `LARP_JOBPOOL_LOG` | on | a line a minute: the frame task graph's batch context pool (contexts, in use now, peak since start; read every 10 ms, a lower bound), and a warning once when every context was taken (where the frame batch guard waits). Read only. Off word: no lines. From larp (larp-more-better v0.8.1). Menu row `jobpool_log` (F10/F1, next start; the variable wins). | `crates/merged-title/src/jobpool.rs` |
| `LARP_JOBPOOL_SCALE` | 1 | opt-in, experimental: the batch context pool is made with 2 to 4 times the count the title's config gives (at most 4096, 0x9660 bytes each, said in the log); 1 or unset: the title's count. The pool maker's size lookup call (+0x5ADA160) is byte-checked. From larp (larp-more-better v0.8.1). Menu row `jobpool_scale` (F10/F1, next start; the variable wins). | `crates/merged-title/src/jobpool.rs` |
| `LARP_JOB_CORES` | off | `all`: with `LARP_CORES=fast` on a hybrid, the engine's job workers may use the spare E-cores under the same L3. | `crates/merged-cpu/src/placement.rs` |
| `LARP_JOB_PRIO` | unset (as asked; normal under `remap`) | the priority the engine's job workers get for their highest wish (-15..15). | `crates/merged-cpu/src/prio.rs` |
| `LARP_JOB_RING` | off | the job ring's two divisions as compares. | `crates/merged-title/src/job_ring.rs` |
| `LARP_JOB_WAIT_ON_ADDRESS` | off | job workers sleep on WaitOnAddress (event: per-worker events); refused while upstream's job look patches the sleep call. | `crates/merged-title/src/jobwait.rs` |
| `LARP_KEYS_BY_PLACE` | on | stock letter keys by their place on the keyboard (AZERTY, QWERTZ...). | `crates/csr-input/src/mnk.rs` |
| `LARP_LOAD_HAND_OVER` | off | opt-in, experimental (measure first): `1` ends the two sleeps of a loading screen's tick (main thread waiting for its render thread at +0x23CF729, the render thread's Sleep(2) at +0x12073E) when the other side comes to its own. Timing only. From larp (tequila v0.6.0). Menu row `load_hand_over` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/waits.rs` |
| `LARP_LOAD_POLL_US` | unset | opt-in, experimental (measure first): the title's 1 ms loading polls wait on a high-resolution timer for so many µs (at most 1000; 800 takes about 1.0 ms where Sleep(1) takes 1.6). Timing only. Unset or 0: the title's Sleep is Windows' as before. From larp (tequila v0.6.0). Menu row `load_poll_us` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/waits.rs` |
| `LARP_LOG_KEEP` | 30 | how many logs of earlier starts are kept: at each start the previous log (`HUSTLER_LOG_FILE`) moves into `<name>-older` beside it under the UTC time it was last written (once per process), the newest so many kept; `0` replaces it as before. From Hustler AMD beta-3. | `crates/csr-core/src/logging.rs` |
| `LARP_LOG_KEPT` | (set by the program) | not a switch: the program writes its process id here once the log of the start before is kept, so its library opening the same log does not move it again | `crates/csr-core/src/logging.rs` |
| `LARP_MAP_WHEEL_INVERT` | off | opt-in: on the map the mouse wheel zooms the other way round (F1 Mouse "Invert map wheel zoom", `map_wheel_invert`, wins once set there). From larp. | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_MENU_KEYS` | unset | the menu's key and the classic panel's, as `F1,F10` (one name moves only the menu's): F1, F2, F3, F9, F10 or F11 (F2 and F3 only with csr's overlay on); a key taken by something else of ours, or two the same, is said in the log and F1/F10 stay. From vodka v0.9.1 (#4440). Menu row `menu_keys` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/panels/keys.rs` |
| `LARP_MIP_BIAS_FLOOR` | off | `1`: while one of our upscalers answers the title's (`upscaler` not off) and the player gave no `texture_level_bias`, the title's own negative one (-1.5 levels in its Series S preset) is held at 0 (fine patterns flickering under our upscalers); the title's comes back with its own upscaler. Picture change: opt-in. Menu row `mip_bias_floor` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/settings/mod.rs` |
| `LARP_MMCSS_GAMES` | off | the renderer's frame threads join MMCSS "Games" at critical priority (for 8+ cores; a warning below 16 logical processors). | `crates/merged-cpu/src/mmcss.rs` |
| `LARP_MONITOR` | primary | the screen the game window opens on: a number from 1 (the main screen first, the others by Windows' name) or Windows' name of one (`\\.\DISPLAY2`); covering, the window covers that screen. A screen there is not is said, and the main one taken. From larp-more-better v0.8.1. Menu row `monitor` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/window.rs` |
| `LARP_MOUSE_RECLAIM` | on | when the game window gets the focus back (at most every 250 ms) and another program (an overlay such as Discord, Steam or the Game Bar) took or removed the mouse's raw input, it is registered on the game window again, so mouse look keeps working; an off word leaves it. From larp (funk-larp v2.2.0). Menu row `mouse_reclaim` (F10/F1, next start; the variable wins). | `crates/csr-input/src/mouselook.rs` |
| `LARP_MVFG_OFF` | off | `1`: MVFG cannot be chosen (frame generator falls back). | `crates/csr-pc/src/render/mvfg.rs` |
| `LARP_NATIVE_JOBS` | on | four title job functions as exact native code (AVX2); 0 the title's. | `crates/merged-title/src/native_jobs.rs` |
| `LARP_NODE_LOCK_PAIR` | on | a motion task step left out while it holds its node's lock gives the lock back, and a second half-step without its first takes it first (waits at most 100 ms, else that half is left out): without it a lock stays taken, the frame's task graph never ends and the watchdog ends the game. Freeze guard: changes nothing but that; `0` leaves the title's own. Three calls byte-checked. From larp (tequila v0.6.0). Menu row `node_lock_pair` (F10/F1, next start; the variable wins). | `crates/merged-title/src/node_lock.rs` |
| `LARP_NODE_WAIT_S` | 15 | seconds a thread may sleep on a motion node's lock with neither the lock nor the frame count moving before every thread's stack goes to the log and one sleeper gets the lock (below 5 counts as 5; a sleep of 3 s is named in the log); `0` turns the watch off. Changes the run only where the watchdog would end it. From larp (tequila v0.6.0). Menu row `node_wait_s` (F10/F1, next start; the variable wins). | `crates/merged-title/src/node_wait.rs` |
| `LARP_NO_PLAY_NOW` | on | the pipeline window before play offers no "Play now" (no compile hitches: what is missing is made first); `0` gives back the button. | `crates/csr-pc/src/panels/waiting.rs` |
| `LARP_NO_REBAR` | off | `1`: the renderer runs as on a card without Resizable BAR / Smart Access Memory: its heaps for buffers the processor writes, its mapped buffers and the indirect counters are ordinary memory the card reads over PCIe (custom heap, write-combined, L0). Exact (same bytes, order and fences), slower. Without ReBAR that is the way by itself; this tries it on a card that has it. After Nerr 7.0. | `crates/csr-pc/src/render/cvv.rs` |
| `LARP_OPTISCALER` | not chosen | row `optiscaler`: `on` copies the player's `optiscaler\dxgi.dll` beside the program for the next start, `off` takes that copy away (only a file identical to it; renamed if loaded). In a run it is in, csr's own XeSS and XeSS FG stay off. Third-party file: opt-in. From our earlier larp. | `crates/csr-game/src/settings.rs` |
| `LARP_OVERLAY_KEY` | unset (F9) | the key that steps the figures (F9 unset), from the same keys as `LARP_MENU_KEYS` and checked against them. From vodka v0.9.0 (#4204). Menu row `overlay_key` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/panels/keys.rs` |
| `LARP_PAD_FIRST_PERSON` | off | `stick_clicks`/`1`: both sticks pressed switch first or third person. | `crates/csr-input/src/hotkeys.rs` |
| `LARP_PAD_TAPS` | on | the pads (Xbox places, SDL, PlayStation) are sampled every 8 ms between frames, so a press and release inside one long frame still reaches the game once and two quick presses stay two (kept up to 1 s, at most 2 per button; nothing kept while the game does not have the input or for a pad that went away). Sticks untouched. Off word: read once a frame. From larp. Menu row `pad_taps` (F10/F1, next start; the variable wins). | `crates/csr-input/src/pad_taps.rs` |
| `LARP_PATCH_INSERTQ` | on (Intel) | insertq becomes a call to an SSE2 thunk where it first faults; 0 emulates every time. Only CPUs without SSE4a fault. | `crates/csr-loader/src/console_insn/insertq_thunk.rs` |
| `LARP_PATCH_WAITS` | on (Intel) | monitorx/mwaitx replaced by a no-op/pause where they first fault; 0 emulates every time. | `crates/csr-loader/src/console_insn/waits.rs` |
| `LARP_PC_RENDER_KEPT_MIB` | off | opt-in: textures nobody shows (kept on the card for when the engine wants them again) hold at most so much: `auto` an eighth of the card's budget, or a number of MiB; with it they also go after `LARP_PC_RENDER_KEPT_SECONDS`. Off they stay while the card has room (they can fill a 12 GB card over a long drive). The picture is the same; a texture shown again is read again. From Hustler AMD beta 3 (Macko). Menu row `kept_mib` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/files.rs` |
| `LARP_PC_RENDER_KEPT_SECONDS` | 180 | with `LARP_PC_RENDER_KEPT_MIB` on: seconds since nobody showed it after which a texture goes; `0` no such bound. Menu row `kept_seconds` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/files.rs` |
| `LARP_PERF_ALERTS` | off | the performance alerts' level (F10 `perf_alerts`): off, important (1), all (2). | `crates/csr-game/src/settings.rs` |
| `LARP_PERF_ALERTS_MUTE` | none | alert kinds muted by name (frames, vram, shaders, hitches, integrity, runtime, all), comma apart. | `crates/csr-pc/src/panels/csr/alerts.rs` |
| `LARP_PERF_OVERLAY` | unset | larp's name for CSR_PERF_OVERLAY (the size F9 starts at). | `crates/csr-pc/src/panels/csr/perf.rs` |
| `LARP_PHASE_QUEUE_WAIT` | on | the render producer waits for room in its full job ring instead of dropping an entry; 0 the title's. | `crates/merged-title/src/phasewait.rs` |
| `LARP_PHOTO_DIR` | unset | the folder photo-mode and phone photos go to (else F10's Photo folder row: with the screenshots, a Photos folder, or Pictures\csr). | `crates/csr-pc/src/system/capture.rs` |
| `LARP_PHOTO_EXPORT` | on | the photo mode's and the phone's photos saved as full-size PNG (the title's capture service answered); F10's Photo export row, live. | `crates/csr-pc/src/system/capture.rs` |
| `LARP_POOL_FULL_GUARD` | on | an element pool's take that finds the pool full or never made returns 0, which every caller already tests, instead of the `int3` at +0xC32642 (crash 0x80000003); counted in the log. Stability guard: changes nothing but that crash; both sites byte-checked. `0` leaves the trap. From larp-more-better v0.8.1. Menu row `pool_full_guard` (F10/F1, next start; the variable wins). | `crates/merged-title/src/poolfull.rs` |
| `LARP_PRERENDER_PREFETCH` | off | prefetch in the pre-render bucket walk. | `crates/merged-title/src/title_opt.rs` |
| `LARP_PSO_CACHE` | n.a. | not placed here: the renderer owns the title's pipeline lookup. | `crates/merged-title/src/title_opt.rs` |
| `LARP_REFLECTION_TILES` | on | Ultra GI: before the reflections' setup and teardown a second tile list slot that holds the first list's object gets its own back (or nothing, so the title makes one): no squares in reflections after leaving Ultra, no double free when reflections change. Only acts after Ultra shared the lists; `0` the title's. 3 sites byte-checked. After vodka #5189 and larp-more-better v0.8.1. Menu row `reflection_tiles` (F10/F1, next start; the variable wins). | `crates/merged-title/src/ultra_gi.rs` |
| `LARP_RESHADE` | off | opt-in: `1` loads the player's own `ReShade64.dll` from beside the game's program (the folder of `csr_native.dll`; only its folder and Windows' searched) before any card is asked for; its effects change the picture and cover our panels and the HUD; frame generation stays off while it runs (the menu says why); path, size and BLAKE3 in the log. csr never ships or downloads ReShade. After Nerr's larp-nerr 7.0. Menu row `reshade` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/reshade.rs` |
| `LARP_RING_BY_FRAMES` | off | `1`: ring blocks go round by frame count (G3 escape); default after their lists' fences. | `crates/csr-pc/src/render/views.rs` |
| `LARP_RR_RAW` | off | `1` (NVIDIA, with Ray Reconstruction on at the start): all seven of Beer RR's places in the title, so every reflection is traced on the full grid, none taken from the screen and no history of the title's own kept, and Ray Reconstruction cleans all of it (a picture change against the console's, some GPU time). Byte-checked, all or none; the title's filters come back when Ray Reconstruction stops. The setting `reflection_quality` is ultra for the run while it is in place (only Ultra traces a ray for every pixel; below it the pixels the title's filters fill in would have none), as vodka does. From Beer RR (larp-more-better v0.8.1) via vodka v0.9.2. Menu row `rr_raw` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rr.rs`, `crates/csr-pc/src/settings/mod.rs` |
| `LARP_RR_SANITIZE_COLOR` | off | `1` (NVIDIA, with Ray Reconstruction): the engine's picture is copied for Ray Reconstruction with each NaN, infinity or negative value nought and the rest at most 65000, so none stays in its history and spreads; Super Resolution reads the picture as it is. larp-more-better has it on; off here until an NVIDIA run has seen it. From larp-more-better v0.8.1. Menu row `rr_sanitize_color` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rr_color.rs` |
| `LARP_RR_SPECULAR_MOTION` | off | `1` (NVIDIA, with Ray Reconstruction): Ray Reconstruction gets how what smooth surfaces mirror moved (`GBuffer.SpecularMvec`): the mirrored point, as far behind the surface as its ray went, projected into the frame before. Rough surfaces, glass, surfaces that move themselves and what is not known keep the engine's movement. vodka has it on with Ray Reconstruction; off here until an NVIDIA run has seen it. From vodka v0.9.2. Menu row `rr_specular_motion` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rr_motion.rs` |
| `LARP_RR_WATER` | off | `1` (NVIDIA, with Ray Reconstruction): the water's surface (normal, roughness, depth), read right behind the engine's water ray prepass, is laid over Ray Reconstruction's guides where it is in front, so water's reflections are cleaned as water's (the engine draws water after its G-buffer). Each frame's copy has a turn; another frame's water is never shown. vodka has it on with Ray Reconstruction; off here until an NVIDIA run has seen it. From vodka v0.9.2 (larp-more-better's idea). Menu row `rr_water` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/rr_water.rs` |
| `LARP_RT_EARLY_STAND_IN` | off | `1`: a ray structure named before its build gets the empty stand-in (G2 escape); default binds it as itself in the title's submission order. | `crates/csr-pc/src/render/rays.rs` |
| `LARP_RT_EXPERIMENTAL` | off | `1`: the High ray-tracing row's screen-space reflections in 32 steps (the title's 24), written before the title runs after its values are checked. Picture change. From our earlier larp (larp-more-better v0.6.3). Menu row `rt_experimental` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/rt_tune.rs` |
| `LARP_RT_ULTRA` | off | `crisp`/`auto`, `max` or `raw`: a live denoiser preset for ray-traced reflections, GI and local shadows, written before every frame where the title has its own (crisp: 2 reflection denoiser passes, trace distance x1.5; max: 1 pass, x3, faster GI; raw: reflection denoisers off, for LARP_RR_RAW). Picture change; values checked first. From our earlier larp (larp-more-better v0.6.3). Menu row `rt_ultra` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/rt_tune.rs` |
| `LARP_SAMPLER_POINT_MIP_ANISO` | off | `1`: the engine's samplers as upstream #6531 makes them: anisotropic ones whose console levels are point read them by point where the card can (`D3D12_OPTIONS19`), anisotropic point at one sample is one point read, and every field kept in D3D12's bounds. Changes how textures look: opt-in for an A/B. From our earlier larp. Menu row `sampler_point_mip_aniso` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/samplers.rs` |
| `LARP_SCENE_QUEUE_ROOM` | on | the title's scene queue (47,500 entries at +0x940BFF0, its append checks no limit and a larger scene wrote over its cursor and tens of MB behind it) moved before the title runs to a block of ours with room for 1,048,576 (32 MiB; its last page fenced off); nothing left out of a frame, the same work below 47,500. Its 30 references and 17 fields byte-checked; the fullest frame said in the log as it grows. Stability fix; `0` leaves the queue where it is. From Clancy v2.0.1 (cb464ac9). Menu row `scene_queue_room` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/scene_queue.rs` |
| `LARP_SCRIPT_CALL_END` | on | a script's read or write through an object that is gone at +0x3de5030 or +0x3de5f4f ends the game's call into that script as a return of 0 instead of crashing (upstream's HUSTLER_SCRIPT_NULL keeps +0x3de5cea); `0` leaves the crash. Byte-checked at start, all or none; counted in the log. From Clancy v1.11 via SHADDER v12.0. | `crates/csr-loader/src/script_end.rs` |
| `LARP_SHIFT_SPRINT_TOGGLE` | off | a press of Shift keeps the run going on foot until the next press or a stop. | `crates/csr-input/src/mnk.rs` |
| `LARP_SMOOTH_STEERING` | off | opt-in: keyboard steering ramps in while a key is held and back on release (`1`: 120 ms, or 30 to 500 ms), the title's stick dead zone lifted (F1 Vehicle "Smooth keyboard steering", `smooth_steering`, wins once set there). Off: the keys steer at once. From larp. | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_SPIN_FIX` | off | 1/on/all or lock,pop,heap: TTAS lock, pop with pause, bump allocator by shifts. | `crates/merged-title/src/spinfix.rs` |
| `LARP_SPIN_FIX_CAP` | 1024 | the lock's spin cap for LARP_SPIN_FIX (0..=16384). | `crates/merged-title/src/spinfix.rs` |
| `LARP_STALL_REMOVED_CHECK` | on | while no frame begins (from 3 s), the stall watch asks the device once a second whether it was removed; found removed and not reported by another thread within 3 s, the game ends with the reason and the runtime's record instead of the 30 s watchdog. Never acts on a device that is not removed. Off word leaves it out. From larp (after vodka #3966). Menu row `stall_removed_check` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/stall.rs` |
| `LARP_STALL_S` | 20 | seconds without a new frame (after the first) before what our threads wait for (fence, pipeline) is written to `stalls.log` beside crashes.log and the log, with every thread's stack once per run; again at three times it. `0` turns the watch off. A report only. From larp. Menu row `stall_s` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/stall.rs` |
| `LARP_STICK_DRAG_RANGE` | unset | mouse counts from the middle to a full stick in a puzzle drag (50 to 5000; F1 Mouse "Puzzle drag range", `stick_drag_range`, wins once set there); unset or auto: the mouse's positional stick as before. From larp. | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_STREAM_BIT_TEST_OR` | off | a streaming mark as one lock bts. | `crates/merged-title/src/title_opt.rs` |
| `LARP_STREAM_READ_AHEAD` | off | the next waiting read of a file is hinted to Windows as one begins (system file cache). | `crates/merged-system/src/reads.rs` |
| `LARP_STREAM_SPEED_RULE` | unset | opt-in, picture-changing (more texture detail at speed, more streaming while driving): `off` never limits a rising texture band at driving speed (the title keeps large objects at band 1-2, small at 0 above about 28); `soft` allows band 2 (3 for large objects) while the stream pool is within its budget and not starved, never undoing an upgrade. Unset: the title's rule. +0x4FCAB50 byte-checked. From larp (vodka v0.9.1 8eb5f97). Menu row `stream_speed_rule` (F10/F1, next start; the variable wins). | `crates/merged-title/src/stream_speed.rs` |
| `LARP_SYSDEP_LINKED_RECHECK` | off | with LARP_JOB_WAIT_ON_ADDRESS: a worker looks at its linked pool once before sleeping. | `crates/merged-title/src/jobwait.rs` |
| `LARP_SNAPSHOT_STALE_LIVE` | off | `1` (a test): a record written while a list that read a copy of it may still run (`snapshot_stale`, or `read_as_written` in a crowded ring) is read by reference from then on. Default: copies stay, as the title copies at record time; only counted. | `crates/csr-pc/src/render/snapped.rs` |
| `LARP_TC_CHROMATIC_ABERRATION` | the console's | row `tc_chromatic_aberration`: `0%`..`75%` of the time of day's colour fringes. Picture change. After PegasusVI v3.2.0; detours +0x494ca0, every variable checked in the title's table. | `crates/csr-game/src/settings.rs` |
| `LARP_TC_CRYSTAL_WATER` | the console's | row `tc_crystal_water`: `high` water never low quality; `ultra` also a second refraction pass and caustics x1.15. Picture change. After PegasusVI v3.2.0; detours +0x494ca0, every variable checked in the title's table. | `crates/csr-game/src/settings.rs` |
| `LARP_TC_GI_PROBE_BOUNCE` | the console's | row `tc_gi_probe_bounce`: `high`/`ultra` probe gather and shading rate x1.5/x2, probe ray length x1.25/x1.5, bounces x1.15/x1.25. Picture change, GPU time. After PegasusVI v3.2.0; detours +0x494ca0, every variable checked in the title's table. | `crates/csr-game/src/settings.rs` |
| `LARP_TC_RT_BVH_DISTANCE` | the console's | row `tc_rt_bvh_distance`: `high`/`ultra` the ray-traced scene's angle falloff x0.75/x0.5, people and vehicles' radius and detail x1.5/x2. Picture change, GPU time and memory. After PegasusVI v3.2.0; detours +0x494ca0, every variable checked in the title's table. | `crates/csr-game/src/settings.rs` |
| `LARP_TC_RT_REFLECTION_ROUGHNESS` | the console's | row `tc_rt_reflection_roughness`: `high`/`ultra` reflections' roughness cutoffs and the title's cap (+0x6b4df60) raised to 0.55-0.70/0.85-1.00, full ray budgets. Picture change, GPU time. After PegasusVI v3.2.0; detours +0x494ca0, every variable checked in the title's table. | `crates/csr-game/src/settings.rs` |
| `LARP_TC_SMOOTH_SLOD_FADE` | the console's | row `tc_smooth_slod_fade`: `high`/`ultra` far-detail fade range 0.5/1.0, power 4/2.5, their reach x1.15/x1.3. Picture change. After PegasusVI v3.2.0; detours +0x494ca0, every variable checked in the title's table. | `crates/csr-game/src/settings.rs` |
| `LARP_TABLES_BY_REFERENCE` | off | `1`: draw tables read persistent views by reference (exactness escape); default copies them into the ring at record time. | `crates/csr-pc/src/render/views.rs` |
| `LARP_THREAD_PRIO` | keep (upstream's) | `remap` (larp's default: draw/record threads highest, job workers normal) or `clamp` (every wish above normal at most); upstream's hold on 12 or fewer processors after it. | `crates/merged-cpu/src/prio.rs` |
| `LARP_TITLE_GUARDS` | off | opt-in, experimental: `1` runs the load workers' pool phase (+0x5247960) one worker at a time (a race there crashes loading; loads may be slower) and passes over an entity slot with no object in the pool scan (+0x50E7329, would read address 0x70 and leave a lock held until the watchdog). Each byte-checked, placed on its own. From larp (clancy-larp 1d7c05df3). Menu row `title_guards` (F10/F1, next start; the variable wins). | `crates/merged-title/src/title_guards.rs` |
| `LARP_TITLE_WATCHDOG` | on | opt-in debugging aid: `0` tells the title's 30 s watchdog to quit (its flag at +0x71B6340 set every half second; the trap at +0x23CF683 byte-checked), so a long stall is not ended as a crash; a real hang then stays a hang (the stall watch still reports it). From larp (flag from VIctory-NVIDIA #1428). Menu row `title_watchdog` (F10/F1, next start; the variable wins). | `crates/csr-loader/src/hooks.rs` |
| `LARP_TREE_FIX` | on | trees no longer vanish at tree_quality / imposter_quality above the title's own: the hand-over to the flat stand-in stays at level 1's distance and the detailed meshes of the title's 403 tree models reach 1.5 or 2 times as far, never past the last mesh. At the title's own levels every site gives what the title's gives. All sites byte-checked, undone on a refusal; `0` the title's code. From larp-more-better v0.8.1 via tequila v0.6.0 and larp. Menu row `tree_fix` (F10/F1, next start; the variable wins). | `crates/merged-title/src/tree_quality.rs` |
| `LARP_ULTRA_PROBE_ATLAS` | 16 | Ultra GI's radiance probe atlas as every other level has it (the title's 32 blows out mirrors indoors in neon); `32` the title's. Ultra only (no console level). From larp-more-better v0.8.1. Menu row `ultra_probe_atlas` (F10/F1, next start; the variable wins). | `crates/merged-title/src/ultra_gi.rs` |
| `LARP_ULTRA_REFLECTION_UPSCALE` | on | the reflections' upscale switch follows the current level's grid: off where reflections are traced on the full grid (Ultra, and every level with `full_reflections`: the dot grid on cars and metal), on at the title's half-grid levels as the title has it; left to Ray Reconstruction while it has the title's filters off; `0` the title's. From larp-more-better v0.6.2. Menu row `ultra_reflection_upscale` (F10/F1, next start; the variable wins). | `crates/merged-title/src/ultra_gi.rs` |
| `LARP_UNDERWATER_GLASS` | off | 1: glass seen with the camera under water keeps the scene copy behind it instead of black (a picture change, as in larp: compare with console footage first). 8 bytes and the code around them byte-checked. From PengVIn 0.3.0 via larp; code checks from SHADDER v12.0. | `crates/merged-title/src/underwater_glass.rs` |
| `LARP_UPSCALER_MASKS` | off | `1`: the engine makes its reactive and transparency masks and DLSS gets them (NVIDIA; 3 byte-checked patches). | `crates/csr-pc/src/render/upscaler.rs` |
| `LARP_VIEWS_BORROW` | off | `1`: copies of a record in a ready table borrow its slot (exactness escape); default gives every copy its own view. | `crates/csr-pc/src/render/views.rs` |
| `LARP_VIEWS_SETTLE_US` | event | a number of microseconds: a view whose memory is not announced yet settles after that time (exactness escape); default settles at the next list/queue/frame event. | `crates/csr-pc/src/render/views.rs` |
| `LARP_VIEW_FINISH_GUARD` | off | `1`: a bound on the title's view finish fill (+0x50EB750): an object key its frame instance map does not hold (whose probe would turn for ever, the 30 s watchdog end) is left out for that one view and frame, with a line; `report` says it only. Opt-in: one more lookup on every fill call (cost not measured in csr). From larp-more-better v0.8.1. Menu row `view_finish_guard` (F10/F1, next start; the variable wins). | `crates/merged-title/src/view_guard.rs` |
| `LARP_VIEW_SLOTS` | 1000000 (upstream's) | a bigger draw-view heap (a test; capped by the card's limit). 1,391,173 hung an RX 6700 XT, so more is never the default. | `crates/csr-pc/src/render/views.rs` |
| `LARP_VRAM_RESERVE` | auto | auto: on for a card of its own with less than 9 GiB (8 GB cards and smaller), off otherwise; `1` on, `0` off. Windows is asked to keep the card memory the game uses resident (DXGI video memory reservation, up to the budget or the player's limit, once a second at most), so other programs do not push it out; nothing drawn changes. From Clancy v2.0.1 via SHADDER v12.0. | `crates/csr-pc/src/render/vram_reserve.rs` |
| `LARP_WATER_FULL_RECORD` | on | the water reflections' second resolve (`9a33a94e28209a2f`) with the reflections at full size (GI Ultra, no console runs it): run from the full-size dispatch record the title fills, 64 bytes before the half-size one it names (which it leaves empty then). Only when the reflection read and the picture written are of one size and the record lies in the same buffer; at the console's half size nothing changes. Goes with the pack's `LARP_WATER_FULL_RES` rules (csr-translator). `0` runs the record the title names. From larp-more-better v0.8.1 (REA) after Nerr / VODKA #533. Menu row `water_full_record` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/water_record.rs` |
| `LARP_WATER_ORDER` | on | the title's water ripples and foam kept in the frame they were made for (its race doubles them one frame and drops them the next where something moves the water); `probe` counts the race and changes nothing, `0` places nothing. 15 byte-checked branches and one detour, all or none; holds with `HUSTLER_PC_JOB_ORDER` on and off. | `crates/merged-title/src/water_order.rs` |
| `LARP_WEATHER_RAIN_LINEAR` | off | `1`: the rain map's coverage K (+0x82c of the weather density pass's block) sent to the card as K^EXP inside (0, 1): the seasons' rain covers more (0 and 1 unchanged); a per-thread copy is sent, the title's block never written. Picture change; byte-checked. From our earlier larp (#5574). Menu row `rain_linear` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/rain_calendar.rs` |
| `LARP_WEATHER_RAIN_LINEAR_EXP` | 0.5 | the exponent for LARP_WEATHER_RAIN_LINEAR, in [0.25, 1). Menu row `rain_linear_exp` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/rain_calendar.rs` |
| `LARP_WEATHER_RAIN_SKY` | off | `1`: the seasons' rain types that draw a sky without rain take the base type's sky of their name; `N` (2-167): type N's (36: the mission's rain). Memory only, nothing saved; a rain type shown waits up to 120 s. Picture and weather change; byte-checked. From our earlier larp (#5574). Menu row `rain_sky` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/engine/rain_calendar.rs` |
| `LARP_WHEEL_RADIAL_PANELS` | off | opt-in: on the weapon wheel the mouse wheel steps its panels (LB/RB) instead of the items in one (F1 Mouse "Wheel steps weapon wheel panels", `wheel_radial_panels`, wins once set there). From larp (#5304). | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_WINDOW_FENCE` | on | exactness: one global barrier (compute writes -> indirect argument fetch and shader reads) before each indirect draw of the distant windows' pixel program a09dcf112c9345a7, which reads what the title's window culling just wrote with no barrier between (towers flickering or all windows lit at night on AMD). `0` off, to compare. Menu row `window_fence` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/render/far_windows.rs` |
| `LARP_WINDOW_PLACE` | on | the game window's place kept in `window.txt` beside `settings.ini`: an ordinary window opens where and as large as the player left it (given the pictures' shape, within the screen), a covering one on the screen it covered last; a place or screen that is gone is not gone back to; a screen `LARP_MONITOR` names comes first. No picture change. `0` neither reads nor writes it. From vodka v0.9.2. Menu row `window_place` (F10/F1, next start; the variable wins). | `crates/csr-pc/src/system/window_place.rs` |
| `LARP_XEFG_RESUME_FRAMES` | unset | XeSS frame generation comes back after this many frames in a row with inputs (1..60). | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_XEFG_UI` | ui texture | `hudless` (`0`, `off`): XeSS frame generation is given the picture without the interface alone, not the UI texture of the interface and our panels as well (what is half see-through then moves with the scene in the pictures made). Taken when Intel's swap chain is made. | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_XELL_TICK` | unset (the F10 row: at the game tick) | XeLL waits and is told of a frame at the game tick (`1`) or at the present (`0`). | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_XESS_PATH` | unset | the folder with libxess_fg.dll and libxell.dll (else `xess` or `optiscaler` beside the program). | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_YELLOW_CAST` | off | the row `yellow_cast` (0-1, or 25%..100%): takes part of the yellow cast out of the finished picture in the present pass, in light (blue raised where red and green both exceed it, at most 30% of its own; the added light taken out, BT.709 or BT.2020 in HDR); the interface stays. Changes the picture: opt-in. | `crates/csr-game/src/settings.rs` |
