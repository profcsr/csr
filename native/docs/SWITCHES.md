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
| `HUSTLER_FRAME_GENERATOR` | DLSS where offered, else FSR | wins over the F10 row `frame_generator` and locks it (`dlss`, `fsr`, `xess`, `mvfg`). Not set by csr's play scripts or launcher: the row switches the generator while the game runs. | `crates/csr-game/src/settings.rs` |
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
| `HUSTLER_GPU_UPLOAD` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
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
| `HUSTLER_WEATHER_FIX` | upstream's | upstream's; see its source | `crates/csr-pc/src/engine/weather.rs` |
| `HUSTLER_WHAT_LIMITS_FPS` | upstream's | upstream's; see its source | `crates/csr-pc/src/rows.rs` |
| `HUSTLER_WHEEL_HOLD` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_WHEEL_SCROLL_INVERT` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `HUSTLER_WHEEL_SENS` | upstream's | upstream's; see its source | `crates/csr-pc/src/panels/f1/extra.rs` |
| `LARP_ACH_TOAST` | off | achievement unlocks show as csr's toast (queue in merged-system, drawn by csr's overlay) instead of upstream's notice. | `crates/merged-system/src/toast.rs` |
| `LARP_AMD_DRIVER_CACHE_CHECK` | on (AMD only) | a lost AMD driver shader cache makes the next start prepare again; `log` only says it, `0` off. | `crates/csr-pc/src/render/amdcache.rs` |
| `LARP_ANTILAG2` | off | `1`: AMD Anti-Lag 2 at the game tick (AMD only; rests while frames are generated). F10 row `antilag2`. | `crates/csr-game/src/settings.rs` |
| `LARP_ANTILAG2_MAX_FPS` | unset | a frame cap Anti-Lag 2 is told about (0 = none). | `crates/csr-pc/src/render/antilag.rs` |
| `LARP_AUDIO_PRIO` | unset (time critical as asked) | the priority the sound's thread gets for its time-critical wish (-15..15); not under `LARP_THREAD_PRIO=clamp`. | `crates/merged-cpu/src/prio.rs` |
| `LARP_BG_ECORES` | off | on a hybrid, the file-reading threads and pipeline workers making a pipeline no draw waits for select the E-cores. | `crates/merged-cpu/src/cores.rs` |
| `LARP_BRING_WAIT_MS` | 2000 | how long work the engine does once waits for its texture's bytes (gate G3), milliseconds. | `crates/csr-pc/src/render/views.rs` |
| `LARP_BUG_BUNDLE` | on | Ctrl+F12 zips the logs for a bug report; `0` turns the key off. | `crates/csr-pc/src/bug_bundle.rs` |
| `LARP_CACHE_PURGE_AFTER_TDR` | on | pipelines kept in a lost device's last minutes are dropped from the cache. | `crates/csr-pc/src/render/compiled.rs` |
| `LARP_CAS_TO_LOCK_ADD` | off | 44 compare-exchange loops that add a constant become one lock xadd. | `crates/merged-title/src/title_opt.rs` |
| `LARP_CHILD_GUARD` | on | a child entity that is gone is skipped, not called; 0 the title's. | `crates/merged-title/src/childguard.rs` |
| `LARP_COMMAND_MEMORY_AHEAD` | on (NVIDIA only) | the driver's command memory is taken on a thread while the game starts. | `crates/csr-pc/src/render/prewarm.rs` |
| `LARP_COMPILER_GUARD` | narrow | a crash of the driver's compiler (AMD's) leaves one pipeline out instead of ending the game; `broad` catches more threads, `0` off. Covers pipelines made in play and ahead of their draws; not the compile before play (the prepare step ends there). Nothing is left out by default: RX 9000's known compiler crashes (the glass pre-pass, 3 compute programs) are compiled like the rest. | `crates/csr-pc/src/render/guard.rs` |
| `LARP_CORES` | free | where the engine's threads run: free (Windows decides), fast (Intel P-cores / X3D cache CCD), ccd (fast, one CCD on symmetric parts). Binds nothing where cores are all alike. | `crates/merged-cpu/src/placement.rs` |
| `LARP_CORE_THREADS` | off | main or busiest: the engine's main (or busiest) thread gets a core of its own. | `crates/merged-cpu/src/cores.rs` |
| `LARP_CRASH_DUMP` | small | memory dump beside crashes.log when a crash ends the process: small, full, 0 none. | `crates/csr-loader/src/crash_dump.rs` |
| `LARP_CULL_AREA` | off | 1: the near-detail area's far corners worked out in f64 (props and plants near the player stop dropping out of full detail for single frames); not console-exact, so opt-in; F10 Upscaling > Detail `cull_area` (next start). The function and its 8 calls byte-checked, all or none. From SHADDER v12.0 (PengVIn via Fidelity). | `crates/merged-title/src/cull_area.rs` |
| `LARP_DITTOSR_PATH` | unset | folder of DittoSR's FidelityFX library when not in `dittosr\` beside the program. | `crates/csr-pc/src/render/fsr.rs` |
| `LARP_DIV4_PATCH` | off | a constant size lookup without a division. | `crates/merged-title/src/title_opt.rs` |
| `LARP_DRED_AFTER_HANG` | on | the start after a GPU loss turns DRED on to say where the card stopped. | `crates/csr-pc/src/system/safe_start.rs` |
| `LARP_DS_BT_HAPTICS` | on | DualSense haptics over Bluetooth (audio-rate actuators by the HID output report). | `crates/csr-input/src/haptics.rs` |
| `LARP_DS_POLICE_RADIO` | on | with the DualSense speaker, the police scanner radio plays on the pad's speaker too. | `crates/csr-input/src/speaker.rs` |
| `LARP_DS_PS5_FEEL` | auto (on with a PlayStation pad) | the PS5 build's haptic feel for the DualSense; `on`/`off`. | `crates/csr-input/src/feel.rs` |
| `LARP_DS_SPEAKER` | on | a wired DualSense's own speaker plays the sounds the PS5 build sends there (title audio patched at the start, byte-checked; only with a DualSense on USB and USB haptics). | `crates/csr-input/src/speaker.rs` |
| `LARP_DS_SPEAKER_GAIN_DB` | 0 | the pad speaker's level in dB (-24..24); F10's DualSense speaker level row (-12..+6), live. | `crates/csr-input/src/speaker.rs` |
| `LARP_ENGINE_PIPELINE_WAIT` | dispatches | a dispatch whose program's pipeline object the engine has not made yet waits until it is made, with no time limit (the watchdog is told meanwhile; G1). Opt-in, relaxing G1 and counted there: `cut` leaves such a dispatch out once the engine made no pipeline object for 250 ms; `0`/`off` leaves it out at once (the native renderer's own). `1`/`all` (a test): a draw also waits for its object's pipeline, which the title's own draw leaves out (+0xBFDDB). | `crates/csr-pc/src/render/recorder.rs` |
| `LARP_ENTITY_GUARD` | on | the title's entity test reading the model of an entity whose model it does not know (+0x4aad563) counts it as no match instead of crashing; `0` leaves the crash. Byte-checked at start, all or none; counted in the log. From Clancy v1.11 via SHADDER v12.0. | `crates/csr-loader/src/entity_guard.rs` |
| `LARP_FAST_SCAN_4DA9EC0` | off | a faster scan in a function run once per recording task. | `crates/merged-title/src/title_opt.rs` |
| `LARP_FG_SKIP_REASONS` | off | the first frame-generation presents without inputs said one by one in the log. | `crates/csr-pc/src/render/fgskip.rs` |
| `LARP_FG_WAITABLE_DRAIN` | off | `1`: drain the frame-latency waitable before FSR frame generation presents (pacing test). | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FRAMES_GIVE_UP` | off | `1`: the old 10 s give-up for lists begun and never sent (G3 escape); default waits for them. | `crates/csr-pc/src/render/ends.rs` |
| `LARP_FSR4_DLL` | unset | test only: an FSR 4 DLL whose providers the test reads. | `crates/csr-pc/src/render/fsr4_models.rs` |
| `LARP_FSR4_MODEL` | auto | the FSR 4 network: auto, fp8, int8, int8_rdna2 or lite. | `crates/csr-pc/src/render/fsr4_models.rs` |
| `LARP_FSR_FG_ASYNC` | off | `1`: FSR frame generation on AMD's async compute queue (rests on timing; larp measured +4.8%). | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FSR_FG_HOLD_FRAMES` | 120 (RX 7000/9000) | world frames after a start or load in which nothing is generated (larp's RX 9070 XT hang fix); 0 off. | `crates/csr-pc/src/render/generate.rs` |
| `LARP_FSR_FG_SWAPCHAIN` | off | `1`: FSR frame generation through AMD's own swap chain (AMD RX 6000-9000); default our pacer. Wins over the F10 row `fsr_fg_swapchain`, which switches it while the game runs. | `crates/csr-game/src/settings.rs` |
| `LARP_FSR_FG_SWAPCHAIN_VERSION` | newest | the AMD frame generation swap chain version to ask for. | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FSR_FG_VERSION` | newest | the FSR frame generation version to ask for. | `crates/csr-pc/src/render/fsrfg.rs` |
| `LARP_FSR_PATH` | unset | the folder with AMD's FSR effect DLLs (else HUSTLER_FSR_PATH, else `fsr` beside the program). | `crates/csr-pc/src/render/fsr.rs` |
| `LARP_INFLATE_CACHE` | off | zlib reads from files kept unpacked in RAM for the run; the same read again is a copy. | `crates/merged-system/src/reads.rs` |
| `LARP_INFLATE_CACHE_MB` | 512 | the inflate cache's size in MiB (least recently used goes first). | `crates/merged-system/src/reads.rs` |
| `LARP_INFLATE_CACHE_VERIFY` | on | each hit's bytes checked against their BLAKE3; 0 checks only the length. | `crates/merged-system/src/reads.rs` |
| `LARP_JOB_CORES` | off | `all`: with `LARP_CORES=fast` on a hybrid, the engine's job workers may use the spare E-cores under the same L3. | `crates/merged-cpu/src/placement.rs` |
| `LARP_JOB_PRIO` | unset (as asked; normal under `remap`) | the priority the engine's job workers get for their highest wish (-15..15). | `crates/merged-cpu/src/prio.rs` |
| `LARP_JOB_RING` | off | the job ring's two divisions as compares. | `crates/merged-title/src/job_ring.rs` |
| `LARP_JOB_WAIT_ON_ADDRESS` | off | job workers sleep on WaitOnAddress (event: per-worker events); refused while upstream's job look patches the sleep call. | `crates/merged-title/src/jobwait.rs` |
| `LARP_KEYS_BY_PLACE` | on | stock letter keys by their place on the keyboard (AZERTY, QWERTZ...). | `crates/csr-input/src/mnk.rs` |
| `LARP_MMCSS_GAMES` | off | the renderer's frame threads join MMCSS "Games" at critical priority (for 8+ cores; a warning below 16 logical processors). | `crates/merged-cpu/src/mmcss.rs` |
| `LARP_MVFG_OFF` | off | `1`: MVFG cannot be chosen (frame generator falls back). | `crates/csr-pc/src/render/mvfg.rs` |
| `LARP_NATIVE_JOBS` | on | four title job functions as exact native code (AVX2); 0 the title's. | `crates/merged-title/src/native_jobs.rs` |
| `LARP_NO_PLAY_NOW` | on | the pipeline window before play offers no "Play now" (no compile hitches: what is missing is made first); `0` gives back the button. | `crates/csr-pc/src/panels/waiting.rs` |
| `LARP_PAD_FIRST_PERSON` | off | `stick_clicks`/`1`: both sticks pressed switch first or third person. | `crates/csr-input/src/hotkeys.rs` |
| `LARP_PATCH_INSERTQ` | on (Intel) | insertq becomes a call to an SSE2 thunk where it first faults; 0 emulates every time. Only CPUs without SSE4a fault. | `crates/csr-loader/src/console_insn/insertq_thunk.rs` |
| `LARP_PATCH_WAITS` | on (Intel) | monitorx/mwaitx replaced by a no-op/pause where they first fault; 0 emulates every time. | `crates/csr-loader/src/console_insn/waits.rs` |
| `LARP_PERF_ALERTS` | off | the performance alerts' level (F10 `perf_alerts`): off, important (1), all (2). | `crates/csr-game/src/settings.rs` |
| `LARP_PERF_ALERTS_MUTE` | none | alert kinds muted by name (frames, vram, shaders, hitches, integrity, all), comma apart. | `crates/csr-pc/src/panels/csr/alerts.rs` |
| `LARP_PERF_OVERLAY` | unset | larp's name for CSR_PERF_OVERLAY (the size F9 starts at). | `crates/csr-pc/src/panels/csr/perf.rs` |
| `LARP_PHASE_QUEUE_WAIT` | on | the render producer waits for room in its full job ring instead of dropping an entry; 0 the title's. | `crates/merged-title/src/phasewait.rs` |
| `LARP_PHOTO_DIR` | unset | the folder photo-mode and phone photos go to (else F10's Photo folder row: with the screenshots, a Photos folder, or Pictures\csr). | `crates/csr-pc/src/system/capture.rs` |
| `LARP_PHOTO_EXPORT` | on | the photo mode's and the phone's photos saved as full-size PNG (the title's capture service answered); F10's Photo export row, live. | `crates/csr-pc/src/system/capture.rs` |
| `LARP_PRERENDER_PREFETCH` | off | prefetch in the pre-render bucket walk. | `crates/merged-title/src/title_opt.rs` |
| `LARP_PSO_CACHE` | n.a. | not placed here: the renderer owns the title's pipeline lookup. | `crates/merged-title/src/title_opt.rs` |
| `LARP_RING_BY_FRAMES` | off | `1`: ring blocks go round by frame count (G3 escape); default after their lists' fences. | `crates/csr-pc/src/render/views.rs` |
| `LARP_RT_EARLY_STAND_IN` | off | `1`: a ray structure named before its build gets the empty stand-in (G2 escape); default binds it as itself in the title's submission order. | `crates/csr-pc/src/render/rays.rs` |
| `LARP_SCRIPT_CALL_END` | on | a script's read or write through an object that is gone at +0x3de5030 or +0x3de5f4f ends the game's call into that script as a return of 0 instead of crashing (upstream's HUSTLER_SCRIPT_NULL keeps +0x3de5cea); `0` leaves the crash. Byte-checked at start, all or none; counted in the log. From Clancy v1.11 via SHADDER v12.0. | `crates/csr-loader/src/script_end.rs` |
| `LARP_SHIFT_SPRINT_TOGGLE` | off | a press of Shift keeps the run going on foot until the next press or a stop. | `crates/csr-input/src/mnk.rs` |
| `LARP_SPIN_FIX` | off | 1/on/all or lock,pop,heap: TTAS lock, pop with pause, bump allocator by shifts. | `crates/merged-title/src/spinfix.rs` |
| `LARP_SPIN_FIX_CAP` | 1024 | the lock's spin cap for LARP_SPIN_FIX (0..=16384). | `crates/merged-title/src/spinfix.rs` |
| `LARP_STREAM_BIT_TEST_OR` | off | a streaming mark as one lock bts. | `crates/merged-title/src/title_opt.rs` |
| `LARP_STREAM_READ_AHEAD` | off | the next waiting read of a file is hinted to Windows as one begins (system file cache). | `crates/merged-system/src/reads.rs` |
| `LARP_SYSDEP_LINKED_RECHECK` | off | with LARP_JOB_WAIT_ON_ADDRESS: a worker looks at its linked pool once before sleeping. | `crates/merged-title/src/jobwait.rs` |
| `LARP_SNAPSHOT_STALE_LIVE` | off | `1` (a test): a record written while a list that read a copy of it may still run (`snapshot_stale`, or `read_as_written` in a crowded ring) is read by reference from then on. Default: copies stay, as the title copies at record time; only counted. | `crates/csr-pc/src/render/snapped.rs` |
| `LARP_TABLES_BY_REFERENCE` | off | `1`: draw tables read persistent views by reference (exactness escape); default copies them into the ring at record time. | `crates/csr-pc/src/render/views.rs` |
| `LARP_THREAD_PRIO` | keep (upstream's) | `remap` (larp's default: draw/record threads highest, job workers normal) or `clamp` (every wish above normal at most); upstream's hold on 12 or fewer processors after it. | `crates/merged-cpu/src/prio.rs` |
| `LARP_UNDERWATER_GLASS` | off | 1: glass seen with the camera under water keeps the scene copy behind it instead of black (a picture change, as in larp: compare with console footage first). 8 bytes and the code around them byte-checked. From PengVIn 0.3.0 via larp; code checks from SHADDER v12.0. | `crates/merged-title/src/underwater_glass.rs` |
| `LARP_UPSCALER_MASKS` | off | `1`: the engine makes its reactive and transparency masks and DLSS gets them (NVIDIA; 3 byte-checked patches). | `crates/csr-pc/src/render/upscaler.rs` |
| `LARP_VIEWS_BORROW` | off | `1`: copies of a record in a ready table borrow its slot (exactness escape); default gives every copy its own view. | `crates/csr-pc/src/render/views.rs` |
| `LARP_VIEWS_SETTLE_US` | event | a number of microseconds: a view whose memory is not announced yet settles after that time (exactness escape); default settles at the next list/queue/frame event. | `crates/csr-pc/src/render/views.rs` |
| `LARP_VIEW_SLOTS` | 1000000 (upstream's) | a bigger draw-view heap (a test; capped by the card's limit). 1,391,173 hung an RX 6700 XT, so more is never the default. | `crates/csr-pc/src/render/views.rs` |
| `LARP_VRAM_RESERVE` | auto | auto: on for a card of its own with less than 9 GiB (8 GB cards and smaller), off otherwise; `1` on, `0` off. Windows is asked to keep the card memory the game uses resident (DXGI video memory reservation, up to the budget or the player's limit, once a second at most), so other programs do not push it out; nothing drawn changes. From Clancy v2.0.1 via SHADDER v12.0. | `crates/csr-pc/src/render/vram_reserve.rs` |
| `LARP_WATER_ORDER` | on | the title's water ripples and foam kept in the frame they were made for (its race doubles them one frame and drops them the next where something moves the water); `probe` counts the race and changes nothing, `0` places nothing. 15 byte-checked branches and one detour, all or none; holds with `HUSTLER_PC_JOB_ORDER` on and off. | `crates/merged-title/src/water_order.rs` |
| `LARP_XEFG_RESUME_FRAMES` | unset | XeSS frame generation comes back after this many frames in a row with inputs (1..60). | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_XEFG_UI` | ui texture | `hudless` (`0`, `off`): XeSS frame generation is given the picture without the interface alone, not the UI texture of the interface and our panels as well (what is half see-through then moves with the scene in the pictures made). Taken when Intel's swap chain is made. | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_XELL_TICK` | unset (the F10 row: at the game tick) | XeLL waits and is told of a frame at the game tick (`1`) or at the present (`0`). | `crates/csr-pc/src/render/xefg.rs` |
| `LARP_XESS_PATH` | unset | the folder with libxess_fg.dll and libxell.dll (else `xess` or `optiscaler` beside the program). | `crates/csr-pc/src/render/xefg.rs` |
