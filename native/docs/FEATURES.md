# What the classic program has, and the native program

As of 2026-12-23. "Missing" is still to be ported: nothing is meant to stay so. Found by reading both sources; "there" means the code is there and its
tests pass, not that it was seen in the game. What other branches bring is named with its branch and not judged here.

| Feature | State | Notes |
| --- | --- | --- |
| Saves and settings.ini | there | the same data folder |
| Mouse and keyboard, mouse camera, map, menus, driving | there | `csr-input` |
| Keys from bindings.ini, changed live | there | taken over once from the classic program's controls.ini, by its layout (`csr-input/src/{controls_ini,layouts}.rs`) |
| DualSense, DualShock 4: triggers, light bar, haptics, touchpad | there | `playstation.rs`, `touchpad.rs` |
| First person, field of view, crowds, screen effects | there | `engine/` |
| Rain and weather fixes | there | the weather fix only with `HUSTLER_WEATHER_FIX=1` |
| Sound: other endpoint, mix unlock | there | `csr-sound` |
| Range allocator race, turn limit | there | `engine/ranges.rs`, `small.rs` |
| Record set guard, record pool room, script call on a gone object | there | added here |
| Achievements: kept, notice, list in the menu | there | added here; not seen in the game yet |
| Achievements: pictures, page, pins, pause menu entries | there | added here; not seen in the game yet |
| Screenshot key (F12 or controls.ini's) | there | added here; not seen in the game yet. The menu's folder choice: `screenshot::set_folder`, for nat-menu's row; the pad's button is nat-keys' |
| Object detail distance held (LOD scale) | nat-hud | its settings commit names draw distance; whether the scale is held is not checked |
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
| Shader translation, console memory, descriptor and heap fixes | not needed | the native renderer and memory take their place; not checked one by one |
