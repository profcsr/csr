# Credits

## The two projects csr stands on

- **Hustler**, by **CoinTosser** — the native PC renderer csr's native
  program is built on (its renderer, its translated-shader pack, its
  settings rows).
- **CNF / larpcity**, by **gamingwithhomie**, **vanya890** and
  **ExzoTikStyle** — **larp**, the Xbox Series to PC translation layer: its
  switches, its logs, the performance panel, the
  settings menu and its fair benchmark, and every larp port in csr's native
  program. The switch names, values and explanations in csr follow larp's
  own documentation. larp is licensed under GPL-3.0; csr uses the same
  license.

## Where csr's options come from

The launcher keeps its option rows short and names no sources; this list
is where every option is credited (the `source` field of each option in
`src/config/options.rs` says the same). The ideas and switches come from
these larp-based projects (all GPL-3.0 unless noted); csr starts them, it
does not contain their engine code:

- **larpcity/larp** — the weather fix (#5574, with csr), fast-trace static
  ray-tracing structures (#5498), fast-turn motion vectors (#3362, after
  the SAS CNF launcher by SASKOMANDO).

- **vodka / vodka-rdna** — the fast-math forms, the lighting fill for new
  surfaces (#3801), the tighter haze history (PR #4018), the RDNA 2 fast-math
  shader list (PR #3953); v0.9.1: protected streaming reads, driving-speed
  streaming (the idea credited there to Jarvis-69 and the bogdy fork) and
  the streaming read order; the turn limit removal as `turn_limit`.
- **Clancy** (v2.0.1) — XeLL at the game tick, frame generation resume
  after N frames, skipping the game's cache write-back, the job ring fix.
- **tequila** — wide compute groups; the idea of labelled opt-in launcher
  options.
- **mothercore** — the gate-passing base csr's defaults follow; gate-relaxing
  options off by default and kept apart from the base; the upscaler masks
  (ERROR890, sites found by PengVIn).
- **Dagorhir** — frame-thread scheduling (MMCSS).
- **larp-more-better** — native ray-tracing site translation, the hair
  shadow fix, the ray-tracing guards.
- **jaxe** (GPL-3.0-or-later) — anisotropic filtering of plain samplers.
- **victory-bogdy**, **Zelbrad / VIda-LARP** — 16x filtering, even frame
  pacing.
- **PengVIn** — correctly rounded sine and cosine.
- **Darner** — parts of the native program's code.
- **csr** — the tested speed-ups and thread layout of its daily build, far
  sun shadows, eight recording threads, the "Measure performance" logs.

## Launcher ideas

A survey of other projects' launchers shaped a few details (no code or
wording was copied): one window per folder (vodka), settings conflict
warnings (funk), starting tools by their full path rather than a bare name,
and keeping the engine's own settings file as the one source of truth that
the F10 menu shares (mothercore, funk).

Ported from **vodka**'s launcher (GPL-3.0): the video-memory estimate,
its numbers and its trim order (`launcher/src/budget.ts`,
`vram-model.json`; `src/config/vram.rs`), and the keys of its PS5 Pro
detail set that csr has (`launcher/src/graphics-presets.ts` `proDetail`,
itself adapted from recompdev/tequila v0.3.0 and LMB v0.6.3;
`src/config/presets.rs` `MAX_DETAIL`). The Maximum Quality rules (raise only,
the rows left out and why, the video-memory steps) follow the "highest"
preset of the Bogdy launcher (GPL-3.0). The Recommended preset is the
engine's own F10 table (`src/config/recommend.rs`). The one-press
dependency download (Get dependencies, Repair) follows vodka's runtime
installer (`launcher/src-tauri/src/runtimes.rs`): every file pinned by
version, size and SHA-256 and fetched from its vendor (`dependencies.json`,
`src/tools/deps.rs`, written anew). Keeping the launcher's own DLL search to
Windows' folder follows vodka's `platform/windows/dll_search.rs`.

## Look

The interface borrows the clean, data-first style of community score pages
(dark surfaces, big-radius cards, pill badges, plain tables, a label on
every value saying where it comes from). Its design rules (a surface ladder
instead of shadows, one accent, pill controls, a 4/8 px spacing scale, a
type scale with tabular numbers, short ease-out motion, a visible focus
ring) were informed by Framework5 (MIT); csr's colours, fonts, radii and
navigation are its own. No name, logo, wording or brand colour of any site
or project is used.

## Fonts and icons

Bundled in `assets/` with their licences, cut down to what csr uses (how,
and the exact downloads, in `tools/subset_fonts.py`):

- [Inter](https://github.com/rsms/inter) 4.1 by The Inter Project Authors —
  the interface text (SIL Open Font License 1.1, `assets/fonts/inter/OFL.txt`)
- [JetBrains Mono](https://github.com/JetBrains/JetBrainsMono) 2.304 by The
  JetBrains Mono Project Authors — logs and file names (SIL Open Font
  License 1.1, `assets/fonts/jetbrains-mono/OFL.txt`)
- [Space Grotesk](https://github.com/floriankarsten/space-grotesk) 2.0.0 by
  The Space Grotesk Project Authors — the Play page headline (SIL Open Font
  License 1.1, `assets/fonts/space-grotesk/OFL.txt`)
- [Unbounded](https://github.com/googlefonts/unbounded) by The Unbounded
  Project Authors — the csr logo: wordmark and app icon, the letters c, s and r
  in the Black weight (SIL Open Font License 1.1,
  `assets/fonts/unbounded/OFL.txt`)
- [Material Symbols Rounded](https://github.com/google/material-design-icons)
  by Google — the icons (Apache License 2.0,
  `assets/icons/material-symbols/LICENSE`)

## Trademarks

- Tako logo (`assets/brand/tako.png`), used to link to the project's Tako
  page. It belongs to Tako, implies no endorsement and is not covered by
  csr's licence.

## Libraries

- [egui / eframe](https://github.com/emilk/egui) — the window (MIT / Apache-2.0)
- [rfd](https://github.com/PolyMeilex/rfd) — folder and file pickers (MIT)
- [zip](https://github.com/zip-rs/zip2) — archives (MIT)
- [RustCrypto sha2](https://github.com/RustCrypto/hashes) — SHA-256 (MIT / Apache-2.0)
- [serde](https://serde.rs), [serde_json](https://github.com/serde-rs/json) — the manifest and test history (MIT / Apache-2.0)
- [windows-rs](https://github.com/microsoft/windows-rs) — Windows APIs (MIT / Apache-2.0)
