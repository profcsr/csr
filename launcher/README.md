# csr

A small, portable launcher for csr and [larp](CREDITS.md)-based builds. It
starts **your own copy** of the game with settings you pick in a window
instead of editing `.cmd` files.

- **The native PC program** (`bin\csr.exe`): every shader translated 1:1,
  nothing skipped, on AMD and NVIDIA cards.
- **Your profile**: csr's defaults are the chosen console preset
  (its resolution, the game's own upscaler, no frame generation). Your daily
  choices (frame cap, upscaler, densities, frame generation, input) are a
  profile on top, off until you turn it on; it can be read from a PLAY
  script's `set` lines. A choice the program's own menu has a row for is
  written into its `settings.ini` (comments kept), never set as a variable,
  so the in-game menu can still change it; a change made there becomes the
  profile's after the session.
- **No .cmd files**: Play prepares every pipeline first when the
  build, its pack, the D3D12 runtime, the driver or a keyed switch changed,
  then starts the game. The Options page has the upscaler (game's own TAAU,
  FSR, XeSS, DLSS and mode), frame generation and the common picture rows.
  System takes a csr build folder as it comes (`bin\csr.exe`,
  `csr_native.dll`, `render.pack`, `D3D12`, `fsr`, `xess`) and checks it.

- One exe (no browser engine, no installer), nothing written to the
  registry unless you press a fix on a System check (each says what it
  changes first). The program's data stays in its own home
  (`%LOCALAPPDATA%\csr`, as a build's PLAY script has it) unless you keep it
  beside the launcher (System, Data folder). Idle, the launcher uses next to
  no processor time.
- **Fair defaults.** A fresh config is the console's picture: the game's own
  upscaler, no frame generation, no sharpening, all six integrity gates on
  (G1-G6).
- **Options in tiers**, each saying what it costs: safe tuning (same
  picture), changes the picture, relaxes a gate, experimental. An option
  that is off sets nothing.
- **Recommended for this PC**: picked from the hardware csr reads, with the
  reason for every change.
- **Keyboard and mouse keys** (Options): the program's own `bindings.ini`,
  found where the program reads it; each control's keys from a list of the
  keys it reads, keys two controls now share flagged, Save with the old file
  kept in `backups` first (a running game takes it at once), Usual keys.
- **Graphics & display** edits the program's own `settings.ini`, the file
  its in-game menu uses, line by line with a backup first.
- **Test run**: how to start the program's own fair benchmark and its last
  result, and a console test run, with a difference table against the
  previous run and against a run with every option off.
- **Shaders**: `render.pack` is made here first, on your PC from your own
  game files (never downloaded), with the card kind it is made for; then
  every pipeline is prepared ahead of play, with progress and time left.
  csr says when a change means preparing again.
- **Saves**: a backup before every launch (last 5 kept), export, import with
  undo. Saves are only ever copied. An import takes the saves and storage
  and waits for the program's next start, which puts it in place.
- **System**: hardware, checks with their reasons (also the card the game
  runs on with two cards, overlays and pad remappers running) and, where
  csr can, a fix on press: the high-performance card, a page file Windows
  manages, GPU scheduling on and, on NVIDIA cards only, a 1 GiB shader
  heap in the program's driver profile. The last three need an administrator: csr.exe
  runs once more as administrator for that one change (Windows asks
  first), never the window or the game. The program's library
  build for your processor (baseline, AVX2 or AVX-512), collect logs with
  your user and PC names masked, verify files, clean the cache.
- **Console**: the engine's log, live, with filter and copy.

csr never uploads anything. csr downloads only when you press Get
dependencies (or Repair) on the System page, and only from the vendors' own
sites: the Direct3D 12 Agility SDK (Microsoft, NuGet), AMD FidelityFX, Intel
XeSS, SDL3 and, when Windows lacks it, the Visual C++ runtime. Each file's
version, size and SHA-256 are pinned in `dependencies.json` and checked before
it is used; the card also lists every file and where it goes, for a PC
without internet. NVIDIA DLSS is not fetched (its licence does not allow it
in a GPL program): bring your own, in `bin\dlss`.

## Folder layout

Put `csr.exe` in a folder of its own:

```
csr.exe              the launcher
third_party.json     list of known engine files (for Verify files)
bin\csr.exe          the native program, with csr_native.dll, render.pack,
                     D3D12\, fsr\ and xess\ beside it (or a build folder
                     chosen on the System page)
bin\csr-starter.exe  makes render.pack and the PC program from your game
                     files, offline (Shaders page)
bin\cpu\<tier>\csr_native.dll  optional library builds per processor;
                     csr copies the fastest one beside the native program
data\                saves and the program's settings (when kept beside
                     the launcher)
cache\               compiled shaders (likewise)
logs\                play.log (the program's console output beside
                     it: play.console.txt), frame times, csr-tests.json,
                     safe-start.note (the engine writes it after a GPU loss or
                     a start with no frames: reason=device-lost|no-frames,
                     when=<time>; csr offers "Start safely once")
backups\             save backups made by csr
csr.ini              your launcher settings
```

## First start

1. Choose the game folder (the one with the title's `MicrosoftGame.config`), or let
   csr find it: it looks in the usual places for a build the engine knows.
   csr runs the executable that file names; to run another one, set
   `game_exe = <path>` in `csr.ini`.
2. Check what csr found on your PC and start with Native or Recommended.
3. Prepare shaders now, or skip: Play prepares them first. csr never lets
   the game compile while you play (it runs the program's compile-only
   mode first, also after a driver update).

Then press **Play**. Start csr normally, never as administrator: an elevated
game gets its own, empty shader cache, so csr refuses to start one.

**Desktop shortcut** (Play page) plays the chosen player profile without the
window: `csr.exe --play [profile]`. The window opens instead when something
needs you (first-run setup, shaders to prepare, a question, an error, a
crash); otherwise csr closes when the game does. The Play page also shows
the time played, per player profile and in all (kept on this PC only).

## In the game

| Key | Does |
|---|---|
| F9 | larp's performance panel |
| F10 | larp's settings menu |
| F7 | first-person view |
| Alt + Enter | borderless window on or off |

## License

GPL-3.0-or-later, like larp. See [LICENSE](LICENSE) and [CREDITS.md](CREDITS.md).
Donations are 100% voluntary and come with no perks: everyone gets exactly
the same csr.
