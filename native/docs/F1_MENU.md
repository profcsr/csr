# The F1 menu: everything the classic program's has

Made from the classic program's source (`settings/look.rs`, `extra.rs`, `menu.rs`, `neural.rs`, `studio.rs`, `tools.rs`, `keybinds.rs`) and the native program at f31793634, 2026-12-23. "works": the native program's settings or bindings.ini do it today, by its code, not by a run. "nat-xx": that branch adds it; "(to be asked)": it fits there, but nothing there shows it yet. "nobody": no branch has it.

The last column is the plan from before the menu was merged. Which rows are dim now, and what they say, is in `crates/csr-pc/src/panels/f1/base/ready.rs` (`not_ready`).

Without Expert, tabs are joined: Picture (with Screen effects, Lighting, Shadows, Frame generation, Memory), Display (with Stats panel), Advanced (with Tools), and rows for experts are hidden; the search finds all.

Rows in this list by state (QUICK counts twice): nat-ext 2, nat-f3 16, nat-fg 6, nat-hud 5, nat-keys 15, nat-menu 45, nat-nr 9, nothing to do 2, nobody 95, works 141.

## Quick

The rows players change most (each is in its own tab too), then the pinned rows (Favourites) and the rows changed this session (Recent). Button: Auto Optimize.

### Quick Settings

| Row | Setting key | Native program |
| --- | --- | --- |
| Presets | menu `picture_preset` | nat-menu |
| Resolution | `resolution` | works |
| Frame rate cap | `frame_rate` | works |
| Upscaler | `upscaler` | works |
| DLSS/FSR4 | `upscaler_mode` | works |
| Frame generation | `frame_generation` | nat-fg |
| Ray tracing | menu `ray_tracing` | works |
| NVIDIA Reflex | `reflex` | works |

## Picture

### Presets

| Row | Setting key | Native program |
| --- | --- | --- |
| Presets | menu `picture_preset` | nat-menu |
| Performance preset | menu `graphics_preset` | nat-menu |
| Device presets (Series S, Xbox Series X, PS5 Pro, High-End PC, Low-End 6 GB; on confirm only) | menu `preset` | works |

### Output

| Row | Setting key | Native program |
| --- | --- | --- |
| Resolution | `resolution` | works |
| Console | `console` | nat-menu (the native program reads `HUSTLER_CONSOLE` at its start; the row has to hand it over) |
| Aspect ratio | menu `aspect_ratio` | works, from the next start: 2304x1440, 3440x1440, 5120x1440 or 1920x1440 in place of 2560x1440 (`engine/shapes.rs`) |
| Supersampling | menu `supersampling` | works, from the next start: 3840x2160 (2560x1440 on Series S) brought down to the Resolution, or nothing, as in the classic program (`settings/shape.rs`) |
| Stretch to the window | menu `stretch` | works |
| Bars beside the pause menu and map | menu `pause_bars` | works |
| Black bars in cutscenes | menu `cutscene_bars` | works |
| Upscaler | `upscaler` | works |
| DLSS/FSR4 | `upscaler_mode` | works |
| Render scale (title's) | `scaling_mode` | works, from the next start (`scale.rs`); only under the game's own upscaler |
| Frame rate cap | `frame_rate` | works |
| NVIDIA Reflex | `reflex` | works |
| NVIDIA Frame Warp | `frame_warp` | nat-hud |
| Frame Warp reach | `frame_warp_reach` | nat-hud |
| GPU | menu `adapter` | works, from the next start |

### Upscaler

| Row | Setting key | Native program |
| --- | --- | --- |
| DLSS model | menu `dlss_preset` | works |
| Sharpen amount | `upscaler_sharpening` | works |
| Sharpener | menu `sharpener` | works (native key `upscaler_sharpener`) |

### Detail

| Row | Setting key | Native program |
| --- | --- | --- |
| Texture LOD bias | menu `mip_bias` | works |
| Anisotropic filtering | menu `aniso` | nat-menu (the native program reads `HUSTLER_ANISO` at its start; the row has to hand it over) |
| Temporal anti-aliasing | `taa` | works |
| Draw distance | `draw_distance` | works |

### World

| Row | Setting key | Native program |
| --- | --- | --- |
| Crowd density | `crowd_density` | works |
| Traffic density | `traffic_density` | works |

### Ray tracing

| Row | Setting key | Native program |
| --- | --- | --- |
| Ray tracing | menu `ray_tracing` | works |
| Ray Reconstruction (DLSS) | menu `ray_reconstruction` | works |
| Ray Reconstruction preset | menu `rr_preset` | works |
| Reflection quality | `reflection_quality` | works |
| RT build (hardware) | menu `hw_rt_host` | works (one choice: there is one way) |
| RT hit triangles (HW) | menu `hw_rt_positions` | works (one choice: there is one way) |
| RT compaction (HW) | menu `hw_rt_compact` | works (one choice: there is one way) |

### The game's own options of unknown effect (tag UNTESTED)

| Row | Setting key | Native program |
| --- | --- | --- |
| Desired frame rate | `desired_fps` | works |
| Global illumination quality | `global_illumination_quality` | works |
| Graphics quality preset | `graphics_quality_preset` | works |
| Lighting quality | `lighting_quality` | works |
| Mirror quality | `mirror_quality` | works |
| Particle quality | `particle_quality` | works |
| Subsurface scattering | `subsurface_scatter_quality` | works |
| Tessellation | `tessellation` | works |
| Asynchronous compute | `async_compute_enabled` | works |
| Light through thin surfaces | `alpha_transmission` | works |
| Ray-tracing structure quality | `bvh_quality` | works |
| Damage models | `damage_models_enabled` | works |
| Decal quality | `decal_quality` | works |
| Deep surface quality | `deepsurface_quality` | works |
| Fur display quality | `fur_display_quality` | works |
| Hair memory budget | `hair_gpu_memory_budget` | works |
| Hair simulation quality | `hair_simulation_quality` | works |
| Lens flare resolution shift | `lens_flares_screen_res_div_exponent` | works |
| Parallax occlusion quality | `pom_quality` | works |
| Sharpening strength (adv.) | `sharpen_intensity` | works |
| Screen-space samples | `ssro_sample_count` | works |
| Transfer queues | `transfer_queues_enabled` | works |
| Tree quality | `tree_quality` | works |
| Tree tessellation | `tree_tessellation_enabled` | works |
| Imposter quality | `imposter_quality` | works |
| High-detail vehicles | `vehicle_hd_count` | works |
| Map multisampling | `map_msaa` | works |
| Variable-rate shading | `vrs_enabled` | works |
| Time-of-day quality | `timecycle_quality` | works |

## DLSS 5

| Row | Setting key | Native program |
| --- | --- | --- |
| Enable DLSS 5 | dlss5.ini `enabled` | nat-nr |
| NR Preset | dlss5.ini `preset` | nat-nr |
| NR Style | dlss5.ini `style` | nat-nr |
| NR Intensity | dlss5.ini `intensity` | nat-nr |
| NR Local Tone | dlss5.ini `tone` | nat-nr |
| NR Local Structure | dlss5.ini `structure` | nat-nr |
| NR Skin Structure | dlss5.ini `skin` | nat-nr |
| NR Automatic Mask | dlss5.ini `mask` | nat-nr |
| NR UI Correction | dlss5.ini `ui` | nat-nr |

## Screen effects

### Screen effects

| Row | Setting key | Native program |
| --- | --- | --- |
| Vignette | menu `vignette` | works |
| Aim and speed vignette | menu `aim_vignette` | works |
| Screen darkening strength | menu `darkening_strength` | works |
| Dark screen edges | menu `screen_gradient` | works (native key `dark_edges`) |
| Screen overlay | menu `screen_overlay` | works |
| Lens flare | menu `lens_flare` | works |
| Depth of field | menu `depth_of_field` | works |
| Heat haze | menu `heat_haze` | works |
| Weather | menu `weather` | works |

### Motion blur

| Row | Setting key | Native program |
| --- | --- | --- |
| Motion blur | `motion_blur` | works |
| Motion blur limit | `motion_blur_limit` | works |
| Motion blur scale | `motion_blur_scale` | works |

## Lighting

### Picture

| Row | Setting key | Native program |
| --- | --- | --- |
| Light estimate | menu `light_estimate` | works |
| Gray shadow lift | menu `shadow_lift` | works |
| Exposure | `exposure` | works |
| Gamma | `gamma` | works |
| Neutral probe light | menu `neutral_probe` | works |
| Reflection estimate | menu `reflection_estimate` | works |
| Fog cap | menu `fog_cap` | works |
| Water light | menu `water_light` | works |
| Heap defrag and heat haze | menu `leave_out` | works |
| Repainted textures | menu `repainted_textures` | nothing to do: it had the classic program look again at textures the title paints over in memory; here a texture the card paints is one object from the start, and the few the processor paints are read again when it says so (`PC_RENDER.md`, "Textures"). Locked in the classic program too |
| Foliage speck fix | menu `chroma_scrub` | nothing to do: in the classic program it filters what is left of the engine's own light under the estimate, and that is dropped by default there and always here |
| Mirror light | menu `mirror_light` | works |

### The game's own options of unknown effect (tag UNTESTED)

| Row | Setting key | Native program |
| --- | --- | --- |
| Volumetrics quality | `volumetrics_quality` | works |
| Water quality | `water_quality` | works |
| Volumetric lighting quality | `volumetrics_lighting_quality` | works |
| Volumetric full resolution | `volumetrics_raymarch_resolution_unclamped` | works |
| Water lighting quality | `water_lighting_quality` | works |
| Water reflection width | `water_reflection_res_x` | works |
| Water reflection height | `water_reflection_res_y` | works |
| Water screen-space reflection | `water_reflection_ssr` | works |
| Water simulation quality | `water_simulation_quality` | works |
| Water wave simulation | `water_surface_wave_sim_quality` | works |
| Water tessellation | `water_tessellation_quality` | works |

## Shadows

### Ray-traced shadows

| Row | Setting key | Native program |
| --- | --- | --- |
| Distant RT shadows | menu `distant_rt_shadows` | works |

### The game's own options of unknown effect (tag UNTESTED)

| Row | Setting key | Native program |
| --- | --- | --- |
| Sun shadow quality | `directional_shadow_quality` | works |
| Local shadow quality | `local_shadow_quality` | works |
| Sun screen-space shadows | `directional_screen_space_shadow_quality` | works |
| Ray-traced sun shadows | `rt_directional_shadows` | works |
| Ray-traced local shadows | `rt_local_shadows` | works |
| Ray-traced distant lights | `rt_lod_light_shadows` | works |
| Ray-traced moving shadows | `rt_dynamic_shadows` | works |
| See-through shadow quality | `shadow_alpha_shadow_quality` | works |
| Tinted see-through shadows | `shadow_alpha_tinted_shadows` | works |
| Grass shadows | `shadow_grass_shadows` | works |
| Long shadows | `shadow_long_shadows` | works |
| Particle shadows | `shadow_particle_shadows` | works |
| Soft shadows | `shadow_soft_shadows` | works |
| Height-map shadow quality | `world_height_shadow_quality` | works |

## Memory

### Memory budgets

| Row | Setting key | Native program |
| --- | --- | --- |
| Video memory limit | menu `card_budget` | works (`rows::set`, at once): `HUSTLER_CARD_BUDGET_MB`, `render/limit.rs`. Without a value: what Windows gives |
| Streaming budget | menu `stream_budget` | nat-menu (the native program reads `HUSTLER_STREAM_BUDGET_MB` at its start; the row has to hand it over) |
| NVIDIA shader heap | NVIDIA driver profile | can be read (`rows::shader_heap`); every start asks the driver for 1 GiB if it is less (`render/driver_profile.rs`). A row that writes it is open |
| REBAR MEMORY | menu `rebar` | works at the next start (`base::begin` hands it to `HUSTLER_GPU_UPLOAD`): off runs as without Resizable BAR (`render/cvv.rs`, as `LARP_NO_REBAR=1`) |
| REVERSE REBAR | menu `rrb` | works (`rows::set`, at once): `HUSTLER_RRB`. Textures of the files the card has no room for lie in the PC's memory |
| NVAPI CPU-Visible VRAM (CVV) | `nvapi_cvv` | nobody |
| NVIDIA shader heap | NVIDIA driver profile | nobody |
| REVERSE REBAR | menu `rrb` | nobody |
| NVAPI CPU-Visible VRAM (CVV) | `nvapi_cvv` | nat-hud |

### Copies of game memory

| Row | Setting key | Native program |
| --- | --- | --- |
| Skip big copy-backs | menu `wc_no_back` | always so, nothing to change: only the few pictures the engine reads are copied back |
| Card reads game memory | menu `inplace_view` | always so, nothing to change: the card reads the engine's memory where it is |
| Soft views (no cut freezes) | menu `soft_views` | always so, nothing to change: no Windows views are made or cut |
| Texture no wait | menu `texture_no_wait` | nothing to change: a draw waits, 50 ms at most, only for a texture of a picture the engine keeps (`Views::bring`); without that it stays wrong |

### Textures

| Row | Setting key | Native program |
| --- | --- | --- |
| Texture quality | `texture_detail` | works |
| Texture pass budget | menu `texture_pass_budget` | nothing to change: there is no pass over the textures once a frame; a thread of their own brings them |

### PC memory (RAM)

| Row | Setting key | Native program |
| --- | --- | --- |
| RAM trim | menu `ram_trim` | works (`rows::set`, at once): `HUSTLER_RAM_TRIM`, `system/trim.rs` |
| Free idle pipelines | menu `pipeline_release` | works (`rows::set`, at once): `HUSTLER_PIPELINE_RELEASE`; off: none are taken away |
| Keep audio in RAM | menu `audio_heap_lock` | works (`rows::set`, at once): `HUSTLER_AUDIO_HEAP_LOCK`, `csr-sound` |

### The game's own options of unknown effect (tag UNTESTED)

| Row | Setting key | Native program |
| --- | --- | --- |
| Texture quality | `texture_quality` | works |
| Decoration texture shift | `decoration_texture_shift` | works |
| Grass detail distance | `grass_lod` | works |
| Object detail distance | `object_detail_distance` | works |
| Texture distance, all | `texture_distance_all` | works |
| Texture distance, high mat. | `texture_distance_high_mat` | works |
| Texture distance, medium mat. | `texture_distance_medium_mat` | works |
| Texture distance, low mat. | `texture_distance_low_mat` | works |
| Texture distance, buildings | `texture_distance_buildings` | works |
| Texture distance, objects | `texture_distance_objects` | works |
| Texture distance, HD models | `texture_distance_hd_models` | works |
| Texture distance, lone HD | `texture_distance_lone_hd` | works |
| Texture distance, distant | `texture_distance_distant` | works |
| Texture distance, far 1 | `texture_distance_far_1` | works |
| Texture distance, far 2 | `texture_distance_far_2` | works |
| Texture distance, far 3 | `texture_distance_far_3` | works |
| Texture distance, far 4 | `texture_distance_far_4` | works |
| Small object cull size | `small_cull_threshold` | works |
| Texture upgrades a frame | `texture_upgrades_a_frame` | works |
| Texture streaming quality | `texture_streaming_quality` | works |
| People texture limit | `people_texture_limit` | works |
| People props texture limit | `people_props_texture_limit` | works |
| Vehicle detail bias | `vehicle_lod_bias` | works |
| Vehicle texture limit | `vehicle_texture_limit` | works |
| Weapon texture limit | `weapon_texture_limit` | works |
| Texture level bias | `texture_level_bias` | works |

## Frame generation

### Frame generation

| Row | Setting key | Native program |
| --- | --- | --- |
| Frame generation | `frame_generation` | nat-fg |
| FRAME GEN TYPE | `frame_generator` | nat-fg |
| Frame generation pacing | menu `fg_backend` | nat-fg (to be asked) |
| FSR 4 INT8 MODEL | menu `fsr4_int8` | works |
| Frame gen paused in cutscenes | menu `cutscene_gate` | nat-fg (to be asked) |
| FRAME GEN PAUSED IN MOVIES | menu `movie_gate` | nat-fg (to be asked) |

## Display and info

### On-screen indicators

| Row | Setting key | Native program |
| --- | --- | --- |
| WHAT LIMITS FPS (F2) | menu `what_limits_fps` | works (`rows::set`, at once): `HUSTLER_WHAT_LIMITS_FPS`, F2, `panels/limits.rs` |
| FPS AT THE TOP (F4) | menu `fps_line` | works |
| FPS AND STATS POSITION | menu `panel_corner` | works for the F9 panel (`panel_side`, two corners); nat-f3 for F3 |
| Start-up advice | menu `advisor` | works (`rows::set`, next start): `HUSTLER_ADVISOR=0` for none. Memory below its rated speed, and the driver's small room for shaders |

### HUD

| Row | Setting key | Native program |
| --- | --- | --- |
| HUD placement | `hud_placement` | nat-hud |
| HUD scale | `hud_scale` | nat-hud |

### Language

| Row | Setting key | Native program |
| --- | --- | --- |
| INTERFACE LANGUAGE | `language` | nat-hud |

### Output

| Row | Setting key | Native program |
| --- | --- | --- |
| FULLSCREEN (NO BORDER) | menu `display_mode` | works |
| HDR (TURN ON WINDOWS HDR) | menu `hdr` | works |
| HDR PAPER WHITE | menu `hdr_paper_white` | nat-menu (the native program reads `HUSTLER_HDR_PAPER_WHITE` at its start; the row has to hand it over) |
| HDR PEAK BRIGHTNESS | menu `hdr_max_nits` | nat-menu (the native program reads `HUSTLER_HDR_MAX_NITS` at its start; the row has to hand it over) |
| Sync interval | `sync_interval` | works |
| TEARING (NO VSYNC) | menu `tearing` | nat-menu (the native program reads `HUSTLER_NO_TEARING` at its start; the row has to hand it over) |
| FRAME PACING | menu `pace` | works |

### Start

| Row | Setting key | Native program |
| --- | --- | --- |
| Skip intro videos | menu `skip_intro` | works |
| SKIP START SCREEN | menu `skip_start` | works |
| Dark title bar | menu `dark_title` | works |

### Power

| Row | Setting key | Native program |
| --- | --- | --- |
| KEEP SCREEN ON | menu `keep_awake` | works |
| IDLE POWER SAVER | menu `pause_idle` | works: fewer frames, nothing of the card's is touched |
| RENDER THREAD PRIORITY BOOST | menu `record_side` | works |

### Achievements

| Row | Setting key | Native program |
| --- | --- | --- |
| ACHIEVEMENTS | menu `achievements` | nat-ext |
| PAUSE MENU ENTRIES | menu `pause_entries` | nat-ext (named as missing there) |

### SCREENSHOTS

| Row | Setting key | Native program |
| --- | --- | --- |
| SCREENSHOT FOLDER | menu `screenshot_folder` | works |

### Sound

| Row | Setting key | Native program |
| --- | --- | --- |
| WORLD SPEAKER VOLUME | menu `dsp_gain` | works |

## Stats panel (F3)

### Performance panels

| Row | Setting key | Native program |
| --- | --- | --- |
| Panel shown | menu `panel_shown` | nat-f3 draws it; the row is nat-menu's |
| Performance panel at start (F9) | menu `perf_overlay` | nat-menu (the native program reads `HUSTLER_PERF_OVERLAY` at its start; the row has to hand it over) |
| SEE-THROUGH | menu `stats_see` | nat-f3 draws it; the row is nat-menu's |
| FPS AND FRAME TIME | menu `stats_fps` | nat-f3 draws it; the row is nat-menu's |
| CONSOLE AND BUILD | menu `stats_game` | nat-f3 draws it; the row is nat-menu's |
| RESOLUTION, DLSS, RAYS | menu `stats_picture` | nat-f3 draws it; the row is nat-menu's |
| GPU TIME AND DRAWS | menu `stats_gpu` | nat-f3 draws it; the row is nat-menu's |
| GPU TEMPERATURE | menu `stats_gpu_temp` | works, NVIDIA cards only (as in the classic program) |
| GAME RAM AND VRAM | menu `stats_memory` | nat-f3 draws it; the row is nat-menu's |
| CPU USE AND FREE RAM | menu `stats_cpu` | nat-f3 draws it; the row is nat-menu's |
| PC SPECS (CPU, RAM, GPU) | menu `stats_specs` | nat-f3 draws it; the row is nat-menu's |
| GRAPHS | menu `stats_graphs` | nat-f3 draws it; the row is nat-menu's |
| WHAT THE PANEL COSTS | menu `stats_cost` | nat-f3 draws it; the row is nat-menu's |
| Panels size | menu `panel_scale` | works for the F9 panel; nat-f3 for F3 |
| Panel background | menu `panel_opacity` | nat-f3 draws it; the row is nat-menu's |
| Panel colour | menu `panel_color` | nat-f3 draws it; the row is nat-menu's |

### Small panel

| Row | Setting key | Native program |
| --- | --- | --- |
| Frame time and 1% low | menu `panel_small_detail` | nat-f3 draws it; the row is nat-menu's |

## Controls

### Input

| Row | Setting key | Native program |
| --- | --- | --- |
| Input mode | menu `controls` | nat-menu (the native program reads `HUSTLER_MNK` at its start; the row has to hand it over) |
| Mouse and keyboard | controls.ini `enabled` | nat-keys |
| Keyboard in the game | menu `game_keyboard` | nat-keys (to be asked) |
| Mouse capture | menu `mouse_capture` | nat-keys (to be asked) |
| English keyboard | menu `english_keyboard` | nat-keys (to be asked) |

### Mouse

| Row | Setting key | Native program |
| --- | --- | --- |
| Mouse sensitivity | menu `sensitivity` | works (bindings.ini `AimSensitivity`) |
| Direct mouse aim | menu `native_mouse` | nat-keys (bindings.ini `NativeAim` is read; no function sets it) |
| INVERT MOUSE Y | menu `invert_y` | works (bindings.ini) |
| Unarmed left click | menu `lmb_melee` | nat-keys (to be asked) |
| Mouse in game menus | menu `menu_mouse` | nat-keys (bindings.ini `MenuMouse` is read; no function sets it) |
| Invert mouse wheel | menu `wheel_invert` | nat-keys (to be asked) |
| No stick acceleration for mouse | menu `mouse_linear_look` | nat-keys (to be asked) |
| Radial wheel sensitivity | menu `wheel_sensitivity` | nat-keys (to be asked) |
| Invert map drag | menu `map_drag_invert` | nat-keys (to be asked) |
| Map drag sensitivity | menu `map_drag_sensitivity` | nat-keys (to be asked) |
| Map key speed | menu `map_key_speed` | nat-keys (to be asked) |

### Camera

| Row | Setting key | Native program |
| --- | --- | --- |
| First-person view | `first_person` | works |
| VEHICLE AUTO-CENTER | menu `vehicle_auto_center` | works (bindings.ini) |

### Vehicle

| Row | Setting key | Native program |
| --- | --- | --- |
| Keyboard driving | controls.ini | works (bindings.ini) |
| Hold radio wheel while driving | menu `wheel_hold` | nat-keys (to be asked) |

### Binding options

| Row | Setting key | Native program |
| --- | --- | --- |
| Use assigned bindings only | menu `bindings_only` | nat-keys (to be asked) |

### Controller

| Row | Setting key | Native program |
| --- | --- | --- |
| BUTTON PROMPTS | menu `prompts` | works (bindings.ini, next start) |
| PlayStation pads | menu `dualsense` | nat-menu (the native program reads `HUSTLER_DUALSENSE` at its start; the row has to hand it over) |
| ADAPTIVE TRIGGERS | menu `ds_triggers` | nat-menu (the native program reads `HUSTLER_DS_TRIGGERS` at its start; the row has to hand it over) |
| TRIGGER STRENGTH | menu `ds_trigger_strength` | nat-menu (the native program reads `HUSTLER_DS_TRIGGER_STRENGTH` at its start; the row has to hand it over) |
| L2 TRIGGER STRENGTH | menu `ds_trigger_strength_left` | nobody |
| R2 TRIGGER STRENGTH | menu `ds_trigger_strength_right` | nobody |
| DualSense light bar | menu `ds_lightbar` | nat-menu (the native program reads `HUSTLER_DS_LIGHTBAR` at its start; the row has to hand it over) |
| DUALSENSE HAPTICS | menu `ds_haptics` | nat-menu (the native program reads `HUSTLER_DS_HAPTICS` at its start; the row has to hand it over) |
| DualSense haptics gain | menu `haptics_gain` | nat-menu (the native program reads `HUSTLER_HAPTICS_GAIN_DB` at its start; the row has to hand it over) |
| Other controllers | menu `generic_pads` | nobody |
| Map controller buttons | controls.ini | nobody |
| Stadia controller | menu `hid_pads` | nobody |

### Vibration

| Row | Setting key | Native program |
| --- | --- | --- |
| Vibration strength | menu `vibration_strength` | nobody |
| Trigger vibration strength | menu `trigger_vibration_strength` | nobody |
| Game rumble | menu `vibration_game` | nobody |

### Key press strength

| Row | Setting key | Native program |
| --- | --- | --- |
| Left trigger key strength (aim / brake) | menu `lt_strength` | nobody |
| Right trigger key strength (shoot / gas) | menu `rt_strength` | nobody |
| Key strength step | menu `strength_step` | nobody |

## Tools

### Menu

| Row | Setting key | Native program |
| --- | --- | --- |
| Menu background transparency | menu `see` | nat-menu |
| Interface text size | menu `text` | nat-menu |
| Menu layout | menu `menu_layout` | nat-menu |
| Graphs | menu `menu_graphs` | nat-menu |

### Folders

| Row | Setting key | Native program |
| --- | --- | --- |
| csr folder | `HUSTLER_HOME` | nat-menu (the native program reads `HUSTLER_DATA_DIR` at its start; the row has to hand it over) |
| Shader cache folder | `HUSTLER_CACHE_DIR` | nat-menu (the native program reads `HUSTLER_CACHE_DIR` at its start; the row has to hand it over) |

### Shaders

| Row | Setting key | Native program |
| --- | --- | --- |
| PRECOMPILE WORKERS | menu `preload_workers` | works, from the next start |

## Advanced (for tests)

### Renderer

| Row | Setting key | Native program |
| --- | --- | --- |
| Early depth test | menu `early_depth` | nothing to change: the programs are finished before the game runs |
| Relay (speed, triangles) | menu `relay` | always so, nothing to change: the engine's own threads record the card's lists |
| Card steps | menu `card_steps` | always so, nothing to change: queues wait for each other on the card |
| Constants after placed copies | menu `placed_fills` | always so, nothing to change: constants and copies run on the card in the engine's order |
| Narrow GPU barriers | menu `narrow_barriers` | nothing to change: layout changes name what they wait for; the engine does not say it of memory, so that waits for everything |
| Indirect batch | menu `indirect_batch` | nothing to change: each indirect draw goes to the card by itself, nothing is translated that could be shared |
| Card compares from (KB) | menu `card_buffers_min_kb` | nothing to change: memory is not compared |
| Constants heap in place | menu `port_constants` | always so, nothing to change: constants are read where the engine wrote them |
| Thin lists | menu `thin` | always so, nothing to change: there is only the list the engine records |
| Join parts | menu `join_parts` | nothing to change: lists are not cut into parts |
| ASYNC SUBMIT (FRAME GEN WITHOUT THIN) | menu `async_submit` | always so, nothing to change: the engine's own thread hands the lists over |
| Recording threads | menu `recording_threads` | nat-menu (the native program reads `HUSTLER_SUBRENDER_WORKERS` at its start; the row has to hand it over) |
| Narrow bake waits | menu `bake_flush_narrow` | always so, nothing to change: such work waits for its own textures only |

### Fixes of the game's code

| Row | Setting key | Native program |
| --- | --- | --- |
| Rain fog fix | menu `rain_range` | nat-menu (the native program reads `HUSTLER_RAIN_FIX` at its start; the row has to hand it over) |
| Record set guard | menu `record_guard` | nat-menu (the native program reads `HUSTLER_RECORD_GUARD` at its start; the row has to hand it over) |
| Step over game checks | menu `skip_title_asserts` | works (`rows::set`, at once): `HUSTLER_SKIP_TITLE_ASSERTS`, `csr-loader/src/crash.rs` |

## The bar under every tab and its menus

| Row | Setting key | Native program |
| --- | --- | --- |
| Profile: the profiles, add a profile, switch | profiles in the data folder | works; a restart with the other profile |
| Settings: import, export | `share.rs` | nat-menu |
| Settings: import and export controls | `share.rs` | nat-menu |
| Settings: auto-detect run again, with its list and UNDO | `rig` | nat-menu (needs the card and processor facts of `rig`) |
| Settings: reset all to play defaults | all rows | nat-menu |
| Save data: import a save (list), export the save | data folder | works (`src/player/`) |
| Shaders: preload and restart | `look.preload` | works: looks for what is missing at the next start |
| Shaders: clear and restart | `look.clear_shaders` | works: compiled pipelines only |
| Zip logs for a bug report | the classic program's `zip-logs` | works |
| Close |  | nat-menu |
| Save changes |  | nat-menu |
| Save and restart, save and close the game |  | works |

## Tools (T; More actions)

| Row | Setting key | Native program |
| --- | --- | --- |
| Quick tools: undo, redo, pin, revert, reset section, menu scale, original toolbar, return |  | nat-menu |
| Hold V: the menu hidden; hold B: compare with the last edit |  | nat-menu |
| Settings advisor: 7 goals, apply now |  | nat-menu |
| Settings advisor: 7 goals, run benchmark; plan page; results page | `optimise`, `route`, `bench_run.rs` | the run works (`scene::bench::ready` and `results`): measured at three places instead of along a flight, the winner is not saved as a slot. The menu's pages: nat-menu |
| Profiles: 6 slots (save, load, rename, duplicate, restore session, before a test, earlier session, import, export) | `GraphicsProfiles\profile-N.ini` | nat-menu |
| Changed settings: each with its opening value |  | nat-menu |
| About |  | nat-menu |

## The menu itself

| Row | Setting key | Native program |
| --- | --- | --- |
| Tabs (Q, E; LB, RB), mouse, wheel, search (/), Expert switch, value lists, reset row and reset tab with its question, notes |  | nat-menu |
| Text box with its own keyboard |  | nat-menu |
| Now card: fps, card use, memory; Restart card |  | nat-menu |
| Live scene window in the menu | the overlay's hole over the game | nat-menu |
| Move the menu (Ctrl + arrows, View + cross), left or right column | menu `menu_position` | nat-menu |
| 12 languages | `locales/*.json` | nat-menu (the texts are the classic program's files; the native program has no language code yet) |

## Switch rows (csr)

Rows of the menu's own file that hand a switch over at the next start (`panels/f1/base/begin.rs`; `reshade` and `window_place`
before the rest, as their parts begin first). The first value leaves the variable unset (the switch's own default); a variable
set outside wins. Both looks have each row (`panels/csr/layout.rs`, `panels/f1/look.rs`); F10's classic panel has them on its pages.

| Row | Key | Variable | Tab / section |
| --- | --- | --- | --- |
| TAA off with upscalers | menu `allow_taa_off` | `LARP_ALLOW_TAA_OFF` | Upscaling / Detail |
| Hold texture bias at 0 | menu `mip_bias_floor` | `LARP_MIP_BIAS_FLOOR` | Upscaling / Detail |
| Tree distance fix | menu `tree_fix` | `LARP_TREE_FIX` | Upscaling / Detail |
| Point-mip anisotropic samplers | menu `sampler_point_mip_aniso` | `LARP_SAMPLER_POINT_MIP_ANISO` | Upscaling / Detail |
| Distant windows fix | menu `window_fence` | `LARP_WINDOW_FENCE` | Upscaling / Detail |
| RT denoiser preset | menu `rt_ultra` | `LARP_RT_ULTRA` | Upscaling / Ray tracing |
| RT: finer screen reflections | menu `rt_experimental` | `LARP_RT_EXPERIMENTAL` | Upscaling / Ray tracing |
| Ultra reflection tile fix | menu `reflection_tiles` | `LARP_REFLECTION_TILES` | Upscaling / Ray tracing |
| Ultra reflection grid fix | menu `ultra_reflection_upscale` | `LARP_ULTRA_REFLECTION_UPSCALE` | Upscaling / Ray tracing |
| Ultra GI probe atlas | menu `ultra_probe_atlas` | `LARP_ULTRA_PROBE_ATLAS` | Upscaling / Ray tracing |
| RR: water guides | menu `rr_water` | `LARP_RR_WATER` | Upscaling / Upscaler |
| RR: mirror motion | menu `rr_specular_motion` | `LARP_RR_SPECULAR_MOTION` | Upscaling / Upscaler |
| RR: clean colour input | menu `rr_sanitize_color` | `LARP_RR_SANITIZE_COLOR` | Upscaling / Upscaler |
| RR: glass mask | menu `dlss_mask_combine` | `LARP_DLSS_MASK_COMBINE` | Upscaling / Upscaler |
| DLSS jitter floor | menu `dlss_jitter_floor` | `LARP_DLSS_JITTER_FLOOR` | Upscaling / Upscaler |
| Keep DLSS SR ready | menu `dlss_keep_sr` | `LARP_DLSS_KEEP_SR` | Upscaling / Upscaler |
| Screen | menu `monitor` | `LARP_MONITOR` | Display / Output |
| Keep the window's place | menu `window_place` | `LARP_WINDOW_PLACE` | Display / Output |
| HDR start refresh | menu `hdr_refresh` | `LARP_HDR_REFRESH` | Display / HDR |
| ReShade | menu `reshade` | `LARP_RESHADE` | Display / Screen effects |
| Rain sky | menu `rain_sky` | `LARP_WEATHER_RAIN_SKY` | Display / Weather |
| More seasonal rain | menu `rain_linear` | `LARP_WEATHER_RAIN_LINEAR` | Display / Weather |
| Exit Game in the pause menu | menu `exit_game` | `LARP_EXIT_GAME` | Display / Start |
| Keep AMD clocks up | menu `gpu_awake_light` | `LARP_GPU_AWAKE_LIGHT` | Display / Power |
| Sound threads: Pro Audio | menu `audio_mmcss` | `LARP_AUDIO_MMCSS` | Display / Sound |
| Menu keys | menu `menu_keys` | `LARP_MENU_KEYS` | Display / Menu |
| Performance panel key | menu `overlay_key` | `LARP_OVERLAY_KEY` | HUD and stats / Performance panels |
| Frame warp: our own program | menu `frame_warp_own` | `LARP_FRAME_WARP_OWN` | Frames / Frame generation |
| FG: keep history on resets | menu `fg_reset_guard` | `LARP_FG_RESET_GUARD` | Frames / Frame generation |
| Frame limiter: timer waits | menu `frame_waitable_timer` | `LARP_FRAME_WAITABLE_TIMER` | Frames / Latency |
| Take the mouse back from overlays | menu `mouse_reclaim` | `LARP_MOUSE_RECLAIM` | Controls / Input |
| No input method in the game | menu `ime_detach` | `LARP_IME_DETACH` | Controls / Input |
| Quick controller presses | menu `pad_taps` | `LARP_PAD_TAPS` | Controls / Controller |
| Unused texture limit | menu `kept_mib` | `LARP_PC_RENDER_KEPT_MIB` | Memory / Textures |
| Unused textures go after | menu `kept_seconds` | `LARP_PC_RENDER_KEPT_SECONDS` | Memory / Textures |
| Texture detail at speed | menu `stream_speed_rule` | `LARP_STREAM_SPEED_RULE` | Memory / Textures |
| Hair shadow fix | menu `hair_shadow_fix` | `LARP_HAIR_SHADOW_FIX` | Lighting / Picture |
| 16-bit depth bias | menu `d16_bias` | `LARP_D16_BIAS` | Lighting / Picture |
| Frame batch guard | menu `frame_batch_guard` | `LARP_FRAME_BATCH_GUARD` | Advanced (for tests) / Fixes of the game's code |
| Motion node lock guard | menu `node_lock_pair` | `LARP_NODE_LOCK_PAIR` | Advanced (for tests) / Fixes of the game's code |
| Motion node lock watch | menu `node_wait_s` | `LARP_NODE_WAIT_S` | Advanced (for tests) / Fixes of the game's code |
| Stall report after | menu `stall_s` | `LARP_STALL_S` | Advanced (for tests) / Fixes of the game's code |
| Removed card check | menu `stall_removed_check` | `LARP_STALL_REMOVED_CHECK` | Advanced (for tests) / Fixes of the game's code |
| Full pool guard | menu `pool_full_guard` | `LARP_POOL_FULL_GUARD` | Advanced (for tests) / Fixes of the game's code |
| Pack entry type guard | menu `entry_type_guard` | `LARP_ENTRY_TYPE_GUARD` | Advanced (for tests) / Fixes of the game's code |
| Scene queue room | menu `scene_queue_room` | `LARP_SCENE_QUEUE_ROOM` | Advanced (for tests) / Fixes of the game's code |
| Game watchdog | menu `title_watchdog` | `LARP_TITLE_WATCHDOG` | Advanced (for tests) / Fixes of the game's code |
| Load race guards | menu `title_guards` | `LARP_TITLE_GUARDS` | Advanced (for tests) / Fixes of the game's code |
| View finish guard | menu `view_finish_guard` | `LARP_VIEW_FINISH_GUARD` | Advanced (for tests) / Fixes of the game's code |
| Full-size water reflections fix | menu `water_full_record` | `LARP_WATER_FULL_RECORD` | Advanced (for tests) / Fixes of the game's code |
| Job pool log | menu `jobpool_log` | `LARP_JOBPOOL_LOG` | Advanced (for tests) / Diagnostics |
| Job pool size | menu `jobpool_scale` | `LARP_JOBPOOL_SCALE` | Advanced (for tests) / Diagnostics |
| Loading hand-over | menu `load_hand_over` | `LARP_LOAD_HAND_OVER` | Advanced (for tests) / Diagnostics |
| Loading poll wait | menu `load_poll_us` | `LARP_LOAD_POLL_US` | Advanced (for tests) / Diagnostics |
| Audio pacer timer | menu `audio_pacer_hires` | `LARP_AUDIO_PACER_HIRES` | Advanced (for tests) / Diagnostics |
| Reading threads' memory priority | menu `dstorage_memprio` | `LARP_DSTORAGE_MEMPRIO` | Advanced (for tests) / Diagnostics |
| Urgent read shield | menu `dstorage_shield` | `LARP_DSTORAGE_SHIELD` | Advanced (for tests) / Diagnostics |
| Driver background work | menu `d3d12_bg_mode` | `LARP_D3D12_BG_MODE` | Advanced (for tests) / Diagnostics |
| Driver shader cache trim | menu `driver_cache_trim` | `LARP_DRIVER_CACHE_TRIM` | Advanced (for tests) / Diagnostics |
| Frame times file | menu `frame_times` | `LARP_FRAME_TIMES` | Advanced (for tests) / Diagnostics |
| Seasonal rain exponent | menu `rain_linear_exp` | `LARP_WEATHER_RAIN_LINEAR_EXP` | Advanced (for tests) / Diagnostics |
| Ray Regeneration: signal split | menu `ray_regen_split` | `LARP_FSR_RAY_REGEN_SPLIT` | Advanced (for tests) / Diagnostics |
| Ray Regeneration: stability | menu `ray_regen_stability` | `LARP_FSR_RAY_REGEN_STABILITY` | Advanced (for tests) / Diagnostics |
| Ray Regeneration: max radiance | menu `ray_regen_max_radiance` | `LARP_FSR_RAY_REGEN_MAX_RADIANCE` | Advanced (for tests) / Diagnostics |
| Ray Regeneration: diffuse hit distance | menu `ray_regen_diffuse_hit` | `LARP_FSR_RAY_REGEN_DIFFUSE_HIT` | Advanced (for tests) / Diagnostics |
| Ray Regeneration: bypass weight | menu `ray_regen_bypass` | `LARP_FSR_RAY_REGEN_BYPASS` | Advanced (for tests) / Diagnostics |
| Ray Regeneration: validation | menu `ray_regen_validation` | `LARP_FSR_RAY_REGEN_VALIDATION` | Advanced (for tests) / Diagnostics |
| Raw reflections | menu `rr_raw` | `LARP_RR_RAW` | Upscaling / Upscaler |
