# csr

Most builds didn't work very well for me, so here is my own. (Full credit goes
to the community, I am not smart enough for this.)

**csr** is a fork of **Hustler** by CoinTosser, the native renderer for the
Xbox Series build on PC, with [larp](https://github.com/larpcity/larp)'s (LarpCity)
shader translator, features, overlays and launcher brought over to it.

## What it runs on

- **Graphics cards:** AMD Radeon RX 6000, 7000 and 9000; NVIDIA GeForce RTX
  (RTX 20 / Turing and newer). Intel graphics cards are not supported.
- **Processors:** Intel and AMD, 64-bit.
- **Windows 10 or 11**, 64-bit.
- **Resizable BAR** turned on (AMD calls it Smart Access Memory).

csr is tested on an RX 6000-series card; other cards are supported but less
tested.

## Every shader, 1:1

Every shader the title uses is translated 1:1 from the console's own code, on
your PC. None is replaced by a hand-written stand-in and none is skipped.
(Ray-tracing shaders trace the card's own ray-tracing structures, built from
the same geometry.)

## Fair defaults: gates G1-G6

With nothing changed, csr keeps these gates:

- **G1 Pipelines:** every draw and dispatch waits for its pipeline, however
  long it takes. No compile budgets, skip lists or stand-in shaders.
- **G2 Ray-tracing geometry:** all of it is built and traced (DXR 1.1 and
  newer). No triangle, instance or ray budgets, no drops for one card maker.
- **G3 Present:** every shown frame waits for the GPU work and memory before
  it. No forced or repeated presents. Frame generation is off by default.
- **G4 Loops and mesh:** shader loops and mesh/compute dispatches run their
  exact counts. No caps, nothing cut.
- **G5 Frame counts:** the F9 overlay counts real and generated frames apart
  and reports dropped generated frames.
- **G6 Defaults:** settings start from a declared Series S or Series X preset
  (resolution, upscaler), with frame generation off.

Options that change the picture, relax a gate or are experimental are off
and say so in the launcher. Every switch is listed in
[native/docs/SWITCHES.md](native/docs/SWITCHES.md).
If you find anything in a default setup that breaks these rules, please open
an issue.

## Features

- **Upscaling:** FSR 4.x, XeSS, DLSS and DittoSR.
- **Frame generation:** FSR, XeSS, MVFG and DLSS frame generation, switched
  live in F10 (off by default).
- **F9 overlay:** performance and info, with real and generated frame counts.
- **F10 menu:** larp's settings menu, most rows live.
- **Controller and keyboard:** DualSense haptics (USB and Bluetooth), speaker
  and police radio on the pad's speaker; sprint toggle; stick curves; letter
  keys by their place on the keyboard (AZERTY, QWERTZ and others).
- **Photos:** photo mode and phone photos saved as full-size PNG.
- **Weather fix** (opt-in).
- **AMD Anti-Lag 2** (opt-in, AMD only).
- **Crash reports:** a report and a small memory dump after a crash;
  Ctrl+F12 zips the logs for a bug report.
- **Launcher (`csr.exe`):** profiles, switches, save backups, shader prepare
  with progress, and the pack made on your PC.

## Install and play

1. Unpack the zip anywhere outside the game's folder.
2. Start `csr.exe` and point it at your game folder, or let it find the game.
3. On the first start the launcher makes the pack and prepares the shaders on
   your PC, with a progress bar. It runs again only when something needs it
   (a csr or driver update).
4. Play from the launcher.

## Important

- **This repository contains no game files, code or assets.** You need your
  own legally obtained copy of the game. Nothing from the game is shipped:
  the pack and the pipelines are made on your PC from your copy and stay
  there. csr never changes game files.
- csr is not affiliated with or endorsed by the game's developer or
  publisher.

## Building

Requirements: Windows 10/11 x64, [rustup](https://rustup.rs) (the toolchain
is pinned in `rust-toolchain.toml`), Visual Studio Build Tools with the C++
workload, and the Windows SDK (`dxc.exe`).

Shader translator and pack tool:

```
cd tools/pack
cargo test --workspace --locked
cargo build --release --locked -p csr-pack
```

Native renderer:

```
cd native
cargo test --workspace --locked
cargo build --release --locked -p csr-native
```

Starter:

```
cd tools/starter
cargo build --release --locked
```

Launcher (`csr.exe`):

```
cd launcher
powershell -ExecutionPolicy Bypass -File build-release.ps1
```

Release builds are made per processor tier (`baseline` for every 64-bit PC,
`avx2`) with the build machine's paths removed from the binaries (no debug
info, stripped symbols). The launcher's downloads are pinned to their official
sources and SHA-256 in [launcher/dependencies.json](launcher/dependencies.json)
and [launcher/third_party.json](launcher/third_party.json); a file that
differs is refused. Every release page lists the SHA-256 of the zip and its
main files.

## License and credits

csr is licensed under **GPL-3.0-or-later** ([LICENSE](LICENSE)). Third-party code keeps its own notice (for
example `native/third-party/libdeflate-1.27/COPYING`, MIT). Every binary release is published with the complete
corresponding source for that exact build, including its build scripts and the launcher's source, at no charge
([GPLv3 section 6](https://www.gnu.org/licenses/gpl-3.0.html#section6)).

Built on **Hustler** by CoinTosser and on the larp line of **CNF** and
**[larpcity](https://github.com/larpcity/larp)** (gamingwithhomie, vanya890, ExzoTikStyle).
Everyone else, feature by feature: [CREDITS.md](CREDITS.md) and
[launcher/CREDITS.md](launcher/CREDITS.md). Licence notices: [NOTICE.md](NOTICE.md).
If your work is in csr and missing or wrongly credited, please open an issue.
