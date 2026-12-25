# Building csr

csr is a single Rust crate with its own workspace and `Cargo.lock`. It does
not depend on, or build inside, the larp engine's workspace.

## Requirements

- Windows 10 or 11, x86-64.
- Rust through [rustup](https://rustup.rs). The toolchain is pinned in
  `rust-toolchain.toml` and installed on first use.
- The MSVC build tools (Visual Studio Build Tools, "Desktop development
  with C++"). If `link.exe` is not found, run the build from a
  "x64 Native Tools" prompt or call `vcvars64.bat` first.

## Develop

```
cargo run                 # debug build, with a console for messages
cargo test                # unit tests
cargo fmt --check
cargo clippy --all-targets -- -D warnings
```

Run from a folder laid out as in the README (a `bin\csr.exe` beside the
exe) to try launching; everything else works without the engine.

For reviewing the window without clicking through it:

```
csr.exe --page <name>   open on a page: play, options, graphics, test,
                        shaders, saves, system, console, about
csr.exe --report        show the summary card for logs\play.log
csr.exe --setup <1-3>   open on a first-run step
csr.exe --dialog <preset|stop>
                        open with a question shown (nothing happens unless
                        it is answered)
csr.exe --shot <file.png> [--scale 1.25] [--size 860x560]
                        render the window's content off screen (no window,
                        no GPU: a small software rasterizer) and save it as a
                        PNG, each further screenful of a long page as
                        <file>-2.png, ...; --scale renders as on a display at
                        that scale, --size at that window size in points
                        (1080x760 unless given; 860x560 is the smallest).
                        Combine with --page/--setup/--dialog.
csr.exe --page gallery  every widget of the look on one page
csr.exe --offscreen     the real window placed off screen, out of the taskbar
                        (for measuring memory and CPU without it showing)
```

Only one csr window runs per launcher folder (a second start says so and
exits), so close the review window before starting another.

## Release build

```
powershell -ExecutionPolicy Bypass -File build-release.ps1
```

The script builds `target\release\csr.exe` (opt-level 3, LTO, stripped,
`panic = "abort"`) and removes this PC's paths from the binary:

- It sets `CARGO_ENCODED_RUSTFLAGS` with `--remap-path-prefix` for the cargo
  home, the rustup home and the repository folder. The paths are read from
  the environment at build time; none are stored in the repository.
  (Cargo's `config.toml` cannot expand environment variables in
  `rustflags`, so this step lives in the script.)
- `/PDBALTPATH:%_PDB%` keeps only the PDB's file name in the exe (also set
  in `.cargo/config.toml` for normal builds).
- `+crt-static` links the C runtime into the exe (also in
  `.cargo/config.toml`), so `csr.exe` needs no Visual C++ redistributable.
  The script then checks that the exe imports no `vcruntime140*.dll`.
- Afterwards it scans the exe for the user name, profile folder, PC name
  and repository path, and fails if any is found.

Ship `csr.exe` with `third_party.json`, `README.md`, `LICENSE` and
`CREDITS.md`.

## Layout of the code

```
src/
  main.rs            entry point
  lib.rs             module list
  paths.rs           the portable folder layout
  fsutil.rs          zip, atomic writes, sizes, timestamps
  system/            hardware (mod.rs), CPU tier + engine pick (cpu.rs),
                     the system checks (checks.rs)
  config/            csr.ini (mod.rs, store.rs), the option tiers
                     (options.rs), settings.ini's picture settings
                     (graphics.rs), presets with reasons (presets.rs),
                     the player's profile for the native program (profile.rs)
  engine/            native.rs (the native program: its names, switches,
                     log words), env.rs (the start's environment), ini.rs (the
                     engine's settings files, line-preserving), session.rs
                     (process), logparse.rs (play.log), frametimes.rs
                     (frame-time file + scoring), tail.rs (live log)
  bench/             builtin.rs (the program's fair benchmark result),
                     console_test.rs (the console test run), history.rs
  saves/             backups, export, import, undo
  tools/             logs (scrubbing), cache, verify, hotkeys
  i18n/              en.rs, id.rs: key -> text tables
  ui/                the window (eframe/egui): theme.rs + widgets.rs hold
                     the look; one file per page; shots.rs renders review
                     screenshots off screen; gallery.rs shows every widget
  extensions.rs      planned features (none active yet)
```

## Adding a language

Copy `src/i18n/en.rs` to a new file, translate the right-hand side, add a
variant to `Lang` and its table in `src/i18n/mod.rs`. `cargo test` checks
that no key is unknown to English and that `{placeholders}` match; a text
not translated yet shows in English.

## Adding an engine option

Add an entry to `OPTIONS` in `src/config/options.rs`: its tier (safe
tuning, changes the picture, relaxes a gate, experimental), the gate it
relaxes, its variables, whether the shader cache is keyed on it, the
evidence for its gain and its source. Add `opt.<id>` / `opt.<id>.desc`
texts. Off means its variables are left unset, so the engine's default and
its shader cache stay as they were (a test checks this for every option).

- `choices(...)`: a value list instead of on/off (shown as a select whose
  first entry, `opt.<id>.default`, is the engine's own value; each choice
  has an `opt.<id>.<choice>` label).
- `inverted(...)`: an engine switch that is on by default. The row shows
  on while nothing is set; turning it off sets the engine's off value.
- `advanced(...)`: listed only with "Show advanced", a search, or when
  changed.

## Changing the look

The tokens are constants in `src/ui/theme.rs`: the surface ladder, text
levels, the accent (`ACCENT` and its soft and ink forms), status colours,
spacing, radii, the type scale, icons and motion times. The bundled fonts
and icons live in `assets/` (see CREDITS.md and `tools/subset_fonts.py`);
a new icon must be added to the subset there first. The building blocks
(panels, pill buttons, chips, segmented control, switch, select, slider,
badges, stat tiles, rows, tables, terminal, rail item, focus ring) are in
`src/ui/widgets.rs`; `csr.exe --page gallery` shows them all.

## Not in this version

Controls remapping, update check, the neural rendering
file picker, OptiScaler, preset share codes, the local PGO build and
rollback are listed on the About page as planned. The only code that
downloads is `src/tools/deps.rs` (Get dependencies and Repair, after a press,
only the vendor files pinned in `dependencies.json`, over Windows' own HTTPS).

## Known limits

- The exe has no embedded icon resource yet (the window has one).
- The session summary is "Measured" from the engine's frame-time file
  (`LARP_FRAME_TIMES`, set for every play); without it, it falls back to
  larp's 5-second statistics and says "Estimated".
- `cargo build --release` alone leaves this PC's paths in the exe; publish
  only what `build-release.ps1` makes.
