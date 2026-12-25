# What the classic program has, and the native program

As of 2026-12-23. "Missing" is still to be ported: nothing is meant to stay so. Found by reading both sources; "there" means the code is there and its
tests pass, not that it was seen in the game. What other branches bring is named with its branch and not judged here. The rows after FSR Ray
Regeneration were added on 2026-12-25 from that day's commits.

| Feature | State | Notes |
| --- | --- | --- |
| Saves and settings.ini | there | the same data folder |
| Mouse and keyboard, mouse camera, map, menus, driving | there | `csr-input` |
| Keys from bindings.ini, changed live | there | taken over once from the classic program's controls.ini, by its layout (`csr-input/src/{controls_ini,layouts}.rs`) |
| DualSense, DualShock 4: triggers, light bar, haptics, touchpad | there | `playstation.rs`, `touchpad.rs` |
| First person, field of view, crowds, screen effects | there | `engine/` |
| Rain and weather fixes | there | the weather fix only with F10's `weather_fix` row or `HUSTLER_WEATHER_FIX=1` (off by default) |
| Sound: other endpoint, mix unlock | there | `csr-sound` |
| Range allocator race, turn limit | there | `engine/ranges.rs`, `small.rs` |
| Record set guard, record pool room, script call on a gone object | there | added here |
| Achievements: kept, notice, list in the menu | there | added here; not seen in the game yet |
| Achievements: pictures, page, pins, pause menu entries | there | added here; not seen in the game yet |
| Screenshot key (F12 or controls.ini's) | there | added here; not seen in the game yet. The menu's folder choice: `screenshot::set_folder`, for nat-menu's row; the pad's button is nat-keys' |
| Object detail distance held (LOD scale) | there | put back once a frame where the title's two stores replace a chosen value (`settings`); not seen in the game yet |
| Switch, 8BitDo, generic and Stadia pads | there | added here: with `SDL3.dll` beside the program (or in the folder above) SDL reads every pad but Sony's, else XInput and our HID readers. SDL's start was tried on a PC without a pad; no such pad was tried. Without SDL these pads do not rumble, as in the classic program |
| Pad buttons bound anew, macros, pad hotkeys | nat-keys | `gameinput/{bindings,hotkeys}.rs` |
| Switch, generic and Stadia pads (SDL3, HID) | missing | `gameinput/{sdl,generic,stadia}.rs` |
| Pad buttons bound anew, macros, pad hotkeys | there | `csr-input/src/{pad_bindings,hotkeys,chord_gate}.rs`; not seen in the game yet |
| What F5 to F8 and the sensitivity keys did, on the picture | there | not seen in the game yet |
| Walk key, keys' push in menus and on the map | there | `Walk`, `WalkScale`; `HUSTLER_KEY_STICK_MENU` |
| Keys for one game action each (indicators, radio, holster, phone, ...), puzzle drag, aircraft throttle, roll and fire, radio wheel, left click as melee, wheel turned round | missing | the first group needs the script hook |
| Vibration and trigger strength | missing | `gameinput/{vibration,strength}.rs` |
| Vibration (strengths, switch), key press strength, L2/R2 strength | there | added here; no pad was connected, not seen in the game yet |
| Log zip from inside the game | nat-size | the classic program's `zip-logs` takes the native log too |
| Ultrawide | nat-size | `mods.rs` says so itself |
| Settings export and import | missing | |
| Key presets | layouts there | Classic PC, Modern PC: `layouts::set_layout`; saved files: nat-menu |
| Settings export and import | nat-menu | with the F1 menu (`panels/f1/share.rs`) |
| Key presets | nat-keys | |
| Save export and import | nat-size | |
| F1 menu, F3 overlay | nat-menu, nat-f3 | |
| HUD, exposure, language, Frame Warp | nat-hud | |
| Reflex, HDR | nat-rx | |
| Frame generation; upscalers, sharpening, ray reconstruction; DLSS 5 | nat-fg; nat-rr; nat-nr | |
| FSR Ray Regeneration (AMD's denoiser before FSR, RX 9000) | there | F10 row `fsr_ray_regen` or `LARP_FSR_RAY_REGEN=1`, off by default; nothing loaded on other cards; untested on an RX 9000 |
| Device presets (larp's five) | there | Picture > Presets in both looks, applied on confirm only; none is picked by default (G6) |
| Frame-rate cap behind other windows | there | F10 row `background_fps`, off by default |
| Upscaler alert, achievement notices row | there | F10 rows `alert_runtime`, `achievement_toasts` |
| Film grain row, field of view for each of the four views, HDR black level and brightness | there | `film_grain` on (as drawn); `fov_*`, `hdr_black_level`, `hdr_brightness` the title's own unless chosen; not seen in the game yet |
| Picture rows: colour strength, yellow cast, time-of-day dials, full-detail reflections, RT denoiser preset, hair shadow fix, texture bias floor, point-mip samplers | there | `colour_strength`, `yellow_cast`, `tc_*`, `full_reflections`, `LARP_RT_ULTRA`, `LARP_HAIR_SHADOW_FIX`, `LARP_MIP_BIAS_FLOOR`, `LARP_SAMPLER_POINT_MIP_ANISO`; opt-in (picture change); not seen in the game yet |
| Weather calendar rain (sky, coverage), texture bands at driving speed | there | `LARP_WEATHER_RAIN_SKY`, `LARP_WEATHER_RAIN_LINEAR`, `LARP_STREAM_SPEED_RULE`; opt-in (picture change) |
| Reflections at GI Ultra: translator rules, tile lists, upscale byte, probe atlas, water record | there | `LARP_REFLECTION_FULL_RES`, `LARP_WATER_FULL_RES`, `LARP_WATER_FULL_RECORD`, `LARP_REFLECTION_TILES`, `LARP_ULTRA_REFLECTION_UPSCALE`, `LARP_ULTRA_PROBE_ATLAS`; on, the title's code at the console's levels; not seen in the game yet |
| Shader picture options: road headlight specks, water ray ID check, RT shadow atlas layout | there | `LARP_ROAD_NORMAL_GRADIENTS`, `LARP_WATER_UNWRITTEN`, `LARP_SHADOW_ATLAS_LAYOUT`; opt-in, in the pack's key |
| Exactness fixes: tree hand-over, distant windows' barrier, sRGB own views, 16-bit depth bias, structures' addresses apart (G2) | there | `LARP_TREE_FIX`, `LARP_WINDOW_FENCE`, `LARP_D16_BIAS` on; the sRGB views and the G2 reservation have no switch |
| DittoSR frame generation | there | `frame_generator = ditto`; frame generation off by default (G3) |
| Frame Warp on any card, by our own program | there | `LARP_FRAME_WARP_OWN` auto (where NVIDIA's library is not); `frame_warp` off by default |
| Frame generation history reset after a gap, opt-in reset guard | there | the gap rule has no switch; `LARP_FG_RESET_GUARD` off |
| NVIDIA: DLSS model by card and mode, jitter phase floor, Super Resolution kept beside Ray Reconstruction, PC Latency Stats, Reflex with DLSS frame generation, two-version DLSS warning | there | untested here (no NVIDIA card); AMD byte-identical |
| NVIDIA Ray Reconstruction: water guide, specular motion, glass in the bias mask, clean colour input, filters back when it stops, Ultra reflections for raw | there | `LARP_RR_WATER`, `LARP_RR_SPECULAR_MOTION`, `LARP_DLSS_MASK_COMBINE`, `LARP_RR_SANITIZE_COLOR` opt-in; untested here |
| Running without Resizable BAR | there | ordinary memory the card reads over PCIe, slower, said in the log; `LARP_NO_REBAR` to try it |
| NVIDIA's mapped shader cache trim, D3D12 background mode | there | `LARP_DRIVER_CACHE_TRIM` auto (NVIDIA, 24 GiB or less), `LARP_D3D12_BG_MODE` unset |
| Card kept awake behind menus (AMD) | there | `LARP_GPU_AWAKE_LIGHT`, off |
| Crash and freeze guards: frame batch take, element pool take, node lock pair and wait, scene queue room, pack entry type; opt-in view finish guard, title guards, watchdog quit | there | each site byte-checked first; not seen in the game yet (the crashes do not come on demand) |
| Stall watch, removed card looked for while frames stop, known crash causes in the report, batch pool log | there | `stalls.log`; `crashes.log` "known:" and "what helps:" |
| Logs of the last 30 starts kept | there | `LARP_LOG_KEEP` |
| Low addresses reserved at the start | there | the log says why when none are left |
| Window: screen choice, place kept, menu and figures keys, Exit Game in the pause menu | there | `LARP_MONITOR`, `LARP_WINDOW_PLACE`, `LARP_MENU_KEYS`, `LARP_OVERLAY_KEY`, `LARP_EXIT_GAME`; not tried on a second screen |
| The player's own ReShade, OptiScaler row | there | `LARP_RESHADE`, `optiscaler`; opt-in, csr ships neither |
| HDR: an ordinary picture where HDR10 is refused, opt-in start refresh | there | `LARP_HDR_REFRESH` off; no HDR screen here |
| Input: pad taps between frames, raw mouse taken back, input method detached, swapped buttons, stick dead zone, aiming sensitivity, puzzle drag range, weapon wheel panels, map wheel invert, gas ramp, smooth steering, mouse flight | there | F1 Mouse, Vehicle and Controller rows; not seen in the game yet |
| PlayStation pad reader that never waits for its output report | there | not tried with a Bluetooth DualSense |
| Sound threads in MMCSS Pro Audio, loading and audio pacer waits, reads shield, reading threads' memory priority, waitable frame timer | there | all opt-in, timing only |
| Frame times file, most card memory said at the end | there | `LARP_FRAME_TIMES`; the launcher's last-run figures |
| Settings: inline comments kept, earlier larp keys read, cutscene bars "16:9 only", TAA kept on under upscalers | there | `LARP_ALLOW_TAA_OFF` lets 0 count |
| Ported switches as F10/F1 rows | there | counted from the next start; F1_MENU.md, SWITCHES.md |
| Shader translation, console memory, descriptor and heap fixes | not needed | the native renderer and memory take their place; not checked one by one |
