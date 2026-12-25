# Credits

csr stands entirely on other people's work. Thank you.

## First of all

- **CoinTosser**: **Hustler**, the native renderer. csr's native mode (the
  game run as a Windows program of its own, its programs converted on the
  player's PC) is built on Hustler; all credit for that approach is
  CoinTosser's.
- **CNF**: the original larp and the CNF build line that csr's shader
  translator grew from.
- **larpcity** (LarpCity, `larpcity/larp`) and its three main contributors
  **gamingwithhomie**, **vanya890** and **ExzoTikStyle**: csr's shader
  translator, and much of what the native mode carries over from it. Its other contributors are listed below.

## Also with thanks

- **vodka** (skuza and contributors; `skuza-oss/vodka`): streaming, memory,
  frame pacing, mesh and loop exactness, frame warp; much of Hustler's
  converter is vodka's.
- **Darner** (TrustNo1; GPL-3.0-or-later): a
  fork of Hustler whose fixes and menus came along with it: nv-profile,
  button prompts and their font, native ultrawide output, HDR10, the
  mouse-look and call hooks, map mouse and vehicle steering, the dark title
  bar, the menu look, the Streamline frame generation backend, the water
  mosaic fix, BVH builder fences, the hot-block guard, worker stack size,
  descriptor stripes, BCPack test cases; with Zettrox's controller hold
  (Z-ROX).
- **tequila** (recompdev), **mothercore** (motherforge, ERROR890),
  **Clancy** (ka1qux, clancy-larp), **Bogdy** (ByBogdy, victory-bogdy),
  **skodar** (the clean copy of Hustler, Skodar-FrameGen and SFL-Larp),
  **LMB** (larp-more-better), **Kelvaroq**, **PegasusVI** and **vodka-rdna**
  (VGLALALA): ports named feature by feature below.
- For the native renderer in particular: **PengVIn** (joshdude; the scene
  runner), **tomk134** (vodka-fw, the frame-warp predictor), **chasmlol**
  (how NVIDIA's Frame Warp runtime is called; reference only, no code),
  **Meritline** by SumoNoir (the achievements' reading and pages, MIT, see
  [NOTICE.md](NOTICE.md)), **Enlil** and **KetcappDev** (the free-roam rain
  fix, KetcappDev's part MIT).
- Every other contributor of larpcity and of the forks below, as listed.
- The libraries under "Third-party code" at the end of this file.

Licences and the notices they require: [NOTICE.md](NOTICE.md). GPL copyright
and licence notices inside source files stay as their authors wrote them.

## Upstream

- **[larpcity/larp](https://github.com/larpcity/larp)** (LarpCity), maintained
  by gamingwithhomie and its contributors. csr's shader translator and
  much of its feature set come from LarpCity's AMD v1.3.0
  release line, with the original authors listed below.
- LarpCity is itself a modified version of
  [VIctory](https://github.com/Marvisak/VIctory) and started from CNF's
  original larp.

## Pull requests and contributors

The engine commits after the upstream base collect these larpcity/larp pull
requests (open or merged at the time they were taken):

#144, #665, #709, #973, #1025, #1190, #1230, #1423, #1448, #1459, #1485,
#1557, #1718, #1816, #1881, #1902, #1945, #1960, #1969, #1998, #2004,
#2018, #2068, #2096, #2117, #2232, #2253, #2264, #2265, #2335, #2338,
#2389, #2530, #2658, #2697, #2776, #2891, #2911, #3000, #3010, #3027,
#3033, #3035, #3045, #3062, #3091, #3135, #3196, #3235, #3260, #3261,
#3292, #3307, #3323, #3328, #3349, #3364, #3372, #3530, #3570, #3586,
#3635, #3641, #3656, #3658, #3669, #3756, #3758 (test helper only), #3772,
#3845, #3859, #3858, #3883, #4011, #4014, #4079, #4080, #4123, #4166,
#4169, #4179, #4221, #4293, #4320, #4355, #4356, #4359, #4362, #4363,
#4371, #4373, #4380, #4413, #4414, #4434, #4447, #4478, #4499, #4568,
#4585, #4620, #4650, #4659, #4668, #4845, #4885, #4912, #4915, #4916,
#4927, #4945, #4967, #4974, #5003, #5011, #5065, #5120, #5122, #5126,
#5128, #5130, #5132, #5145, #5152, #5173, #5210, #5233, #5248, #5260,
#5264, #5283, #5304, #5312, #5313, #5323, #5324, #5326, #5329, #5332,
#5339, #5348, #5355, #5356, #5365, #5386, #5393, #5399, #5401, #5409,
#5457, #5461, #5464, #5466, #5469, #5470, #5471, #5473, #5480, #5484,
#5488, #5490, #5497, #5498, #5499, #5500, #5507, #5522, #5524, #5525,
#5534, #5538, #5539, #5543, #5546, #5548, #5550, #5556, #5557, #5561,
#5563, #5567, #5573, #5574, #5575, #5576, #5577, #5579, #5591, #5594,
#5602, #5604, #5611, #5614, #5646, #5663, #5673, #5676, #5681, #5876,
#5890, #5891, #5914, #5918, #5930, #5980; and, cited in the code,
#3362, #3715, #3744, #4458, #4646, #5502, #5691, #5698, #6530.

Authors and co-authors of that work (as named in its commits):

AidenCB, al-elessar, Alperen Kakcı, Altroo, amazedturnip, Anon0ne, arismoko,
Arutemu2099, Assaf112, Avttok, Baichuan, bangforyourbuck-sudo, BeegSchmooze,
bobjoe400, boludoz, BronkOnGithub, brutalizer69, Bryan Valverde, Bud-Open,
byburak3525, cjt42554-crypto, DanteP, DarthPotato, deebsy, Dick-Tucker,
DrinkYourKoolAid, egemego, Ewout van Mansom, ExzoTikStyle, eyyun, FIocker,
gamingwithhomie, gaut33680-sudo, geektechniquestudios, gsucristo, guhttps,
happyrain01, haroldrc, HolyRoses, iceboerg00, iPixzl, iws322112,
James Forrester, Jesse Casco, jfm1894, Jonas G. Morsch (JonasGMorsch),
Jose Vizuete Gonzalez, jstBRA, Juliano Laranjeira, Jumbled, Kaan Koç,
Kal0s-design, KelboLive, Kisanae, larp-amd-fix, larping-clanker, Lee-cher,
Lesloo, liam-mcelhaney122, lixonik, Logan, LouisBunt, lucz-dev,
Luis-Muller-Larp, Luislariosss, mariocjun, mattiolocoding, mihalij, Ming,
modeape, MrEikka, mynzjerko, Ortomanic, ows, Pablo, Pavan Rikhi, PeppaWutz,
ponhei9502, qenjuquany, ramon-victor, RedactedMule, Robert Žerdík,
Rodri Mora, ruoye, RussianSanta12, s3lverd, Samuel Henrique, Sasha,
Saurabh Bhoir, scratchyone, setsumi-vrc, sizzlins, SnakeD, SteamEngineAmur,
TibixDev, TrinityForever15, Triston1228, turnip, UlisesVoxer, ustayemre,
vanya890, Vezlin1, VGLALALA, vMohammad24, volkra, Yahia Kemari, yaro,
Yaroslav Gontovoy, YoshiNb, Youness El Alami, ZerefDragnee1l, and the
reporters and testers named in the commits and pull requests (among them
arthurbcanfild, hasmangreg, ivorycrayon and 9soqko).

## Forks and projects ported from

Each port is named in the code where it is used, with the commit or pull
request it came from. Licences are as the code states them.

- **JonasGMorsch/larp-amd-rdna2**: deferred list translation, heap feed and
  audio threading (split/defer, split/heapfeed, split/audio); the deferred
  translators' thread count and the upload blocks kept for unrecorded lists.
- **TrinityForever15/larp-amd-rdna2**: a stand-in for an empty ray-tracing
  top level, which hung RDNA 2 (`LARP_RT_EMPTY_TOP`), by way of victory-bogdy.
- **skuza-oss/vodka** (GPL-3.0 / GPL-3.0-or-later): libdeflate inflate,
  deferred-list pinning, EcoQoS opt-out, the alias-pool overlap limit as it
  ships it; mesh programs' own output counts (`LARP_MESH_EXACT`) and thread
  bounds, the slot publish order, the lighting/P11 subrender split, pooled
  card constants, empty heaps released on a thread of their own, thin-list
  batch stealing and priority raise, the low-VRAM policy, the storage inflate
  cache, XMA AVX2 kernels, frame-cap deadlines, crash and device-removal
  reports; DLSS 5 neural rendering, Intel XeSS upscaling and frame
  generation, the frame-warp predictor, pad stick response, mouse look, phone
  photo sizes; its PRs #3801 (GI disocclusion fix, sanleesam), #4018 (haze
  history), #3953 (RDNA 2 fast-math list), #1881 (hair tables at submit),
  #3595 (heap-pass helpers, VGLALALA), #3955 (rect vertex modes) and #1850
  (motixo). Through its frame warp: **tomk134/vodka-fw** and
  **chasmlol/reflex2-framewarp-reshade** (GPL-3.0-or-later).
- **VGLALALA/vodka-rdna** (GPL-3.0): the NaN/Inf-safe fast-math form
  (`LARP_FAST_FP`, v1.4.0), SRV layouts kept as an opt-in (#78), the guarded
  ray-tracing dispatch list (#8, lalatarkas), the programs whose kills always
  end (e48536bcd1).
- **recompdev/tequila** (GPL-3.0-or-later): barriers around card-constant
  copies (the rain fix) and on alias-copy destinations, view slots stamped at
  send, submit-ahead batching, the exposure-histogram barrier, shader
  clean-ups (lane-read dedup, packed halves, 32-thread groups widened, GFX10
  med3), storage read-ahead, the frame-time log, D3D background work.
- **ka1qux/clancy-larp** (clancy, GPL-3.0): the subrender recording order,
  empty placed-texture heaps kept (in D3D12MA), upload memory made ahead,
  mapped buffer heaps, the ray-tracing gather barrier, dropped ray-tracing
  dispatches cleared, direct dispatches in exact parts, device-removal kinds
  and reports, heaps held for retired objects, title-code guards, AMD
  replacement-shader exclusions, the FSR pause reset and frame-generation
  reset, wave32 ballot reads, integer SRVs of table places.
- **dagorhir-larpiest/dagorhir** (Dagorhir, GPL-3.0): uploads read in place,
  mip lists recorded in parts, packed copy runs, the ray-tracing prebuild-size
  cache, ray-tracing input/scratch reuse and refit, root-view and list memos,
  MMCSS frame threads, the background log writer, the pipeline seed format,
  the Downtown scene's input clock.
- **motherforge/mothercore** (GPL-3.0 / GPL-3.0-or-later): denoiser choice by
  game build, the DLSS ray-reconstruction preset, the indirect-args spare
  pool, pipeline blob dedupe (ERROR890), loops translated without a cap, lane
  mask numbers, its by-hash program forms, AMD generation ID ranges; the idea
  of idle background pipeline makers.
- **larp-more-better** (lmb, larp-frontier lineage, GPL-3.0-or-later): frame
  warp, the hair tile shadows, job-worker wake, title-code patches (title_opt,
  spin fix), RT Ultra, ray-reconstruction guide buffers, its ray-tracing site
  table and ray-query lowering (`LARP_SHADER_SITES=lmb`), its exact
  translator rules (`LARP_SHADER_LMB_OPT`), LDS bounds checks, the DualSense
  speaker, cutscene letterbox removal, the F10 presets, the bug bundle, HDR
  output, frame-generation interval smoothing, lazy memory commit.
- **rickestrickster/larp** (v1.3.0-rr-release, GPL-3.0-or-later): the
  ray-reconstruction hit-distance fill, by way of larp-more-better.
- **funk-larp** (funk, finn; GPL-3.0): barrier union merge and one-call
  barriers, buffer sequence isolation, readback resend, the UAV-fence and
  one-load-per-constant-row shader options, the RDNA 2 compiler-fault
  address, the write watch's ask-once.
- **jaxe** (MrEikka/jaxe on git.gtahub.st, AMD snapshot eikkapine/jaxe;
  GPL-3.0-or-later): f16 rounding and min/max optimizations, the F10 Pad
  tab, join wake (itself from the **LarpCeption** fork, larpcity PR #4646);
  Anti-Lag 2, FSR frame generation through AMD's swap chain, anisotropic
  filtering of plain samplers, the title-priority clamp, wave-uniform loads,
  mesh wave32 on RDNA 4, the known-bad pipeline list.
- **iceboerg00/larp-amd**: the pipeline compiler guard, placement and
  sparse-mapping fixes; from larp-amd 4.7 the pipeline cache-loss probe,
  paging, cold-skip, write-watch and barrier-merge adaptations; async saves
  (after thanos-larp), replacement-shader slot indices on AMD, first-lane heap
  indices in pixel programs, the byte-offset view guard, display kept on.
- **ByBogdy/victory-bogdy** (v2.4.0, GPL): empty draw skipping, core
  threads, the D16 depth bias, the comparison-sampler fix, LOD bias and
  raised anisotropy, shader clean-up passes (select trees, integer guards,
  barrier dedup, raw-read coalescing), AMD branch threading, the thin-list
  boost, split ray-tracing build levels; with **iceboerg00/bogdy-amd** (#209,
  lemonteaau) by way of bogdy-rdna.
- **VIctory / ReVictory**, **victory-7900xtx**, **Victory-xmem**: loader,
  descriptor, audio and memory ports:
  - **Marvisak/VIctory** (GPL-3.0-or-later): the native 16-bit shader option,
    integer and normalized view fixes (cool_fox), the lifecycle delivery
    order, the save recovery rule, the hudless capture.
  - **ReVIctory** (staticman256): the thin-list design, the console
    instruction fault fix, null views for samplers in view heaps,
    ray-tracing temporaries, CPU sets.
  - **lobomfz/VIctory-xmem**: the range-allocator fixes (upstream PR #466,
    vMohammad24), DualSense haptics and trigger effects (#273), the Bink
    module (C-GDev, also in **CuteBooty/victory-8gb**; the idea from **XCL**
    PR #1053).
  - **victory-7900xtx**: the window lifecycle subclass (via larpcity #6530).
  - **ToLIManl/VIctory-Hydra**: where the title keeps its LOD-scale globals.
  - **VIctory-RTX** / **longroad** / foxhound: NVIDIA host float fast paths
    (native max/min, med3 clamp).
  - **VIctory-Belobug-AMD**: AMD BVH builder atomic ordering.
  - **DexNom/VIctory** (PR 62): the amdxc64 crash fix for RX 9000.
  - A victory fork's GPU texture detile.
- **Zelbrad/VIda-LARP**: even frame pacing (`LARP_EVEN_PACING`).
- **Edynu/larp-amd-rdna** (via Jarvis-69): jump-only block and loop-tail
  passes (`LARP_SHADER_OPT_EDYNU`).
- **Kelvaroq**: the host RAM floor for new host copies; through clancy, the
  ray-tracing gather barrier and AMD replacement exclusions.
- **DILIH**: cull-first (`LARP_CULL_FIRST`); readback resend, through funk.
- **CNF-Larp** (72dadfb): the disjoint copy-span proof;
  **blueoutpost/CNF-Larp-linux-amd**: coherent UAVs in AMD compute programs;
  **CNF-KittyGasm** (hawttawtyprincess, GPL-3.0-or-later): the dynamic VRAM
  governor's texture drop; **SAS CNF LARP LAUNCHER** 1.4.2 (SASKOMANDO,
  GPL-3.0): the camera turn-limit removal, via larpcity #3362.
- **FrancescoGelosoEterea/VIscosity** (marquezini, GPL-3.0): DualShock 4
  reading and the rumble reports.
- **Trexies/VIwork**: descriptor loads for the puddle-detect programs.
- **iPixzl/larp** (paging, via larp-amd and vodka), **SousaTrashBin/larp**
  (LOD bias, via vodka), **VIne-xmem** (Tim-van-Oudheusden) and **Revive**
  (both via clancy).
- **forge** (larpcity): the barrier read skip, the compiler-guard parking
  rule, the 65,535-group dispatch check, the gather4 sampler fix, add/sub
  overflow; UlisesVoxer's direct heap-feed branch with vanya890's follow-ups.
- **vrdna** (xoykor): the 4,096 descriptor stripes.
- **zeref** (perf-texture-mip-tail-strips): mip-tail detile on macro-tile
  strips; with **merller**, the FSR frame-generation HDR10 fix.
- **AMER** v5.2.3, **Legend**, **Delusion** (larp-frontier), **RedHex** and
  **LarpedChimera**: named in the code as sources or go-betweens of the work
  above.
- **VI-Patch** "Weather fix" (ZiZc3, TaPiOn- and idarius; hook by FIocker,
  PR 3744), **lowbit's PS5 weather study** (GPL-3.0-only, ported by boludoz)
  and **sov87/larp-weather-fix** (GPL-3.0-or-later, ported by maxdoorman):
  the weather hooks.
- Players of the LarpCity **settings-by-spec** forum, whose reports the
  recommended settings are built from.

## Third-party code

- In the native renderer (`native/third-party/`): libdeflate 1.27 (MIT, its
  `COPYING`) and [Opus](https://opus-codec.org) 1.5.2 (BSD-3-Clause, its
  `COPYING`); AMD's address library rules in `texture.rs` (MIT, AMD's notice
  kept in the file); [mimalloc](https://github.com/microsoft/mimalloc) (MIT,
  through its Rust crate).
- Rust crates as listed in `native/Cargo.lock`, `tools/pack/Cargo.lock`,
  `tools/starter/Cargo.lock` and `launcher/Cargo.lock`, each under its own
  license.
- The launcher's libraries are listed in
  [launcher/CREDITS.md](launcher/CREDITS.md).

If your work is in csr and missing here, or credited wrongly, please open an
issue.

## Everyone whose code the native version carries

The native version is built on Hustler by CoinTosser (named in NOTICE.md).

Feature by feature, menu and settings (from our earlier larp, GPL-3.0-or-later, and those it credits):
- Device presets (Series S, Xbox Series X, PS5 Pro, High-End PC, Low-End 6 GB): larp 155x (larp-hle settings/presets.rs, presets/*.ini), their contents larp-more-better's launcher presets (larp-frontier lineage).
- Frame-rate cap in background: larp 155x (larp-gpu frame.rs), after larp-more-better's LARP_UNFOCUSED_FPS.
- Weather fix row: larp 155x (larp-game settings.rs weather_fix), for the engine's weather fixes (sov87's larp-weather-fix).
- The upscaler alert (alert_runtime): larp 155x (larp-gpu alerts.rs, dlss.rs problem).
- Achievement notifications row: larp 155x (larp-hle modules/achievements.rs set_toasts).
- FSR Ray Regeneration (fsr_ray_regen, AMD's denoiser before FSR on an RX 9000): larp picks110 (larp-gpu rayregen.rs, rayregen/pass.rs, rayregen/sign.rs), with the split and lessons of Rselless/ray-regen-bridge, OpenNR-OptiScaler and 7ROBE's OptiScaler (named in NOTICE.md).

Feature by feature, picture, weather and frame generation (from our earlier larp, GPL-3.0-or-later, and those it credits):
- Samplers in D3D12's bounds with point levels for anisotropic ones (`LARP_SAMPLER_POINT_MIP_ANISO`): larp 155x (larp-gpu sampler.rs), after upstream larp #6531; the one-sample point read is Legend's (7f2938b).
- Time of day's picture rows (`tc_chromatic_aberration`, `tc_rt_reflection_roughness`, `tc_gi_probe_bounce`, `tc_crystal_water`, `tc_smooth_slod_fade`, `tc_rt_bvh_distance`): PegasusVI v3.2.0's live time-cycle dials (PegasusVI Contributors).
- DittoSR frame generation (`frame_generator = ditto`): larp 155x (larp-gpu dlssfg.rs `Generator::Ditto`, fsrfg.rs on DittoSR's runtime), after larp-more-better's `LARP_FRAME_GENERATOR=ditto`.
- RT denoiser preset and the High row's 32 steps (`LARP_RT_ULTRA`, `LARP_RT_EXPERIMENTAL`): larp 155x (larp-hle rtultra.rs), a port of larp-more-better v0.6.3's RT Ultra quality preset overrides (REA).
- Rain of the weather calendar (`LARP_WEATHER_RAIN_SKY`, `LARP_WEATHER_RAIN_LINEAR`): larp 155x (larp-hle weather_rain.rs, rain_sky.rs, rain_linear.rs), after larp #5574.
- OptiScaler row (`optiscaler`): larp 155x (larp-gpu optiscaler.rs; there the launcher moved the file).
- Road headlight rings and specks (`LARP_ROAD_NORMAL_GRADIENTS`, translator): vodka 0.9.0 (643a8c3c9f by skuza), adapted from VODKA #1566 by rison1337.

How NVIDIA's Frame Warp runtime is called was learned from chasmlol's open-source work (named in NOTICE.md).

The graphics-heap twin, the 256-byte constant buffers and the conditional flag stores come from a contributor's performance fork (2026-12-02).

csr's system layer (CARRY-MERGED.md) carries larp's ports, each credited in its file: the insertq thunk (LMB v0.7.0), the monitorx/mwaitx
replacement (ReVictory), thread placement (larp; its main-core watcher from victory-bogdy v2.4.0 by ByBogdy), the title-code patches (funk-larp
v2.2.0, VIctory Bogdy V2.6, PengVIn, Clancy v2.0.1, larp-more-better v0.5.0-v0.8.0 from REA; the water disturbers' order on by default as in LarpCity), the achievement toast's queue (mothercore),
the read-ahead (Tequila), and larp's own crash dump, inflate cache and switch registry.

From SHADDER v12.0 (by shadder6, GPL-3.0-or-later), with the original authors it credits: the script-call and entity-test crash guards
(Clancy v1.11.0); the underwater glass's code checks (Coroq, via Fidelity; the patch itself is PengVIn 0.3.0's, via larp); the near-detail precision option (PengVIn, via Fidelity); the card memory reservation on small cards (Clancy v2.0.1).

On the NVIDIA side (all GPL-3.0-or-later): the title's reflection filters handed to Ray Reconstruction and back by stubs, and its raw reflections
(`LARP_RR_RAW`), are Beer RR's title half (Beer, larp-more-better v0.8.1, via vodka v0.9.2); Ultra reflections kept while they run are vodka v0.9.2's.
Ray Reconstruction's water guide (`LARP_RR_WATER`, larp-more-better's idea) and mirrored motion (`LARP_RR_SPECULAR_MOTION`) are vodka v0.9.2's; the glass in its bias mask (`LARP_DLSS_MASK_COMBINE`) is vodka's #4265 by Finesse9x, after tequila.
The cleaning of Ray Reconstruction's colour input (`LARP_RR_SANITIZE_COLOR`) is larp-more-better v0.8.1's.
The DLSS jitter phase floor (16, and 32 for Ray Reconstruction) is funk-larp v2.2.0's, via larp.
DLSS's model by card and mode (K up to Balanced, M and L below, K everywhere on RTX 20 and 30) is vodka 0.9.0's, with larp #6611 (Dr.Jumbled).
Super Resolution kept ready beside Ray Reconstruction, with its hold backoff (`LARP_DLSS_KEEP_SR`), is vodka v0.9.2's.
NVIDIA's PC Latency Stats and the overlay's ping (Alt+Z) are Clancy v2.0.1's (GPL-3.0), after NVIDIA's PCLStats header (MIT); the ping answered on the presenter window as SFL-Larp v1.1.1 by skodar does it.
The warning where `nvngx_dlss.dll` and `nvngx_dlssg.dll` are of two versions is larp #3782 (chefulano).
HDR's fallback where the window refuses HDR10 is vodka v0.9.1's (man4red), via tequila 0.6.0; the title's HDR black level and brightness fields, and the startup HDR refresh (`LARP_HDR_REFRESH`), are vodka's (#1287, somacoder).
The guard that keeps TAA on under the upscalers (`LARP_ALLOW_TAA_OFF`) is vodka v0.9.0's, from larp-more-better v0.8.0.
The D3D12 background processing mode switch (`LARP_D3D12_BG_MODE`) is vodka v0.9.2's.
For every card: running without Resizable BAR / Smart Access Memory (`LARP_NO_REBAR` to try it) follows Nerr's larp-nerr 7.0.
The trim of NVIDIA's mapped shader cache from the working set (`LARP_DRIVER_CACHE_TRIM`) is clancy's (ka1qux/clancy-larp), via larp.
## Feature by feature: system, input and crash guards from larp

From larp (our own earlier renderer, larp-amd picks155x, GPL-3.0-or-later), each with the project it came from there:

- Frame batch guard (a take on an empty batch context pool waits for a context): larpcity forge, larpcity/larp#2989.
- Motion node lock pair and node wait watch (freeze guards): tequila v0.6.0.
- The job pool's log and opt-in scale: larp-more-better v0.8.1.
- The element pool's empty take in place of its trap (+0xC32642): larp-more-better v0.8.1 (REA).
- The opt-in title guards (load pool phase, empty entity slot): clancy-larp 1d7c05df3, via larp.
- The opt-in stream speed rule: vodka v0.9.1 (idea credited there to Jarvis-69 and the bogdy fork), via larp.
- Stall watch and the removed-card check while frames stop: larp (the check after vodka #3966).
- What the crash report says of known crash addresses: larp's table of known ends and its troubleshooting page.
- The watchdog told to quit (`LARP_TITLE_WATCHDOG=0`): larp, the flag found in VIctory-NVIDIA #1428.
- The raw mouse input taken back from an overlay on focus: funk-larp v2.2.0, via larp.
- Pad presses kept between two frames: larp.
- The input script's scene clock (`LARP_INPUT_ANCHOR_QPC`): Dagorhir 0283772231, via larp.
- The stick dead zone: larp, after jaxe's fork.
- The aiming sensitivity, the puzzle drag range, the wheel on the weapon wheel's panels, smooth keyboard steering, the flying mouse and the map wheel invert: larp.
- The input method detached from the game window: larp.
- The frame time file (`LARP_FRAME_TIMES`): tequila 827511da91, via larp.
- The opt-in loading and audio pacer waits: tequila v0.6.0 and larp-more-better v0.7.0 (PR #219), via larp.
- The opt-in reads shield (vodka v0.9.1) and reading threads' memory priority: via larp.
- The sound's decoding threads in MMCSS "Pro Audio" (`LARP_AUDIO_MMCSS`): vodka v0.9.2 d0a599489c (#5286, JoshTheGameDev).
- The frame limiter's high-resolution waitable timer (`LARP_FRAME_WAITABLE_TIMER`): vodka v0.9.0.
- Windows' swapped mouse buttons respected: vodka 0.7.7 (#1994, Kal0s-design).
- The keyboard gas ramp (`gas_ramp`): vodka v0.9.2 (#45/#50, ash).
- The logs of earlier starts kept (`LARP_LOG_KEEP`): Hustler AMD beta-3 (Macko).
- The PlayStation pad reader that never waits for its output report: tequila dbc058a.
- Low addresses held at the start, and why none are there: Fidelity (after a note by codyrainy).

## Feature by feature: from other forks

- Textures nobody shows bound by bytes and age (opt-in `LARP_PC_RENDER_KEPT_MIB`): Hustler AMD beta 3 (Macko, 90accc0672).
- The game window's place, size and screen kept from one start to the next (`LARP_WINDOW_PLACE`): vodka v0.9.2 (#18, #27, ge1st).
- The menu's, the classic panel's and the figures' keys (`LARP_MENU_KEYS`, `LARP_OVERLAY_KEY`): vodka v0.9.0/v0.9.1 (#4204, #4440, James-bb-ALT).
- A value the menu changes keeps its line's inline comment in `settings.ini`: vodka v0.9.1 (#4949, rdj415).
- The player's own ReShade loaded before the device (opt-in `LARP_RESHADE`): after Nerr's larp-nerr 7.0 (`reshade.rs`). ReShade is crosire's (BSD-3-Clause) and is not part of csr.
- The crash report's known causes for the archive reader's inflate checks (+0x1330A44, +0x1330A4A) and NVIDIA 621.47's background compiler fault: vodka v0.9.2 (#4904; #31 reported by Spood).
- The run's most card memory against the budget, said as the game ends (for the launcher's last-run figures): vodka v0.8.0 (`vram-observed.json`).
- Exit Game in the pause menu (`LARP_EXIT_GAME`): larp-more-better v0.8.1 (REA, native_pause).
- The scene queue's room (`LARP_SCENE_QUEUE_ROOM`), and the loader's moves of fields that count backwards: Clancy v2.0.1 (ka1qux, cb464ac9).
- A pack entry with no type passed over in place of the crash at +0x56EDAB (`LARP_ENTRY_TYPE_GUARD`): Clancy v2.0.1 (ka1qux, 438d71cd).

Feature by feature, picture side (from our earlier larp, GPL-3.0-or-later, and the projects it took them from):
- Frame Warp on any card, our own program: larp-more-better v0.6.0 (REA) as larp 155x carried it.
- The 16-bit depth bias scale: victory-bogdy v2.4.0 (ByBogdy), via larp 155x.
- Film grain row: larp 155x's screen effects (larp-hle screenfx.rs).
- FOV for all four views: larp 155x (larp-hle fov.rs).
- larp settings.ini keys read as csr's, cutscene bars "16:9 only": larp 155x (larp-game settings.rs, larp-hle letterbox.rs).
- Object detail distance held against the title's resets: larp 155x (larp-hle settings.rs), places from ToLIManl/VIctory-Hydra (ecbd78be7).
- Structures' addresses kept apart from the game's (render/numbers.rs): Fidelity hustler-4 (808squigg) via Nerr's numbers.rs, GPL-3.0-or-later; written anew from their description.
- Barrier before the distant windows' draws: vodka v0.9.2 (PR #4360, Obuk0 and a vodka contributor), also Fidelity hustler-5.
- sRGB default views of sRGB textures shaders write: Nerr 7.1 (textures.rs view_format), GPL-3.0-or-later; written anew from R6's description.
- Full-detail reflections: vodka 0.9.0 (gi_ultra.rs full_reflections; found by Beer via larp-more-better and a vodka contributor, VODKA #5090).
- Yellow-cast reduction: vodka 0.9.0 (#3069 by somacoder, planes.rs correct_scene).
- Card kept awake behind menus: larp 155x (cardawake.rs after tequila v0.6.0 accf510; gpuawake.rs after XEL's gpu_awake by Prime1997).
- Hair shadow fix: larp 155x (apps/larp hair.rs), a port of larp-more-better v0.6.0 (LMB issue #12); also in Fidelity hustler-5.
- Texture bias floor under our upscalers: tequila v0.6.0 (e314476) via larp 155x.
- Frame generation reset guard: larp 155x (dlssfg.rs kept_reset) after mothercore a6c4bc1f74.
- Colour strength row: after Nerr 7.0's live colour controls (GPL-3.0-or-later), written anew from R6's description.

The shader translator's rules for reflections traced at full resolution (GI Ultra): from larp-more-better v0.8.1 by REA, with the original
authors it credits: the temporal resolves' texel cache and the spatial filters' tiles by zeldapkmn (LarpCity #5225), backported by
MarkPorohnja (VODKA #902); the three TemporalResolve1 siblings and the filters' gather and store at the pixel from NEAT v0.2.0 by
clemthohere, as recompdev's tequila carries them; the water reflections' resolve at full resolution by Nerr (larp-nerr), via aqu1nex
(VODKA #533), its history candidates by PoolBoyVI (VODKA #1285), and its dispatch from the full-size record in the renderer (larp-more-better's
`draw/water.rs`); the local RT shadows' atlas in one layout (larp-more-better's lowering rules and tequila's code rules, after Vodka by
skuza) (all GPL-3.0-or-later).

- 0x4e454f
- 0xkn0wh3r3
- 101Leafy
- 1mosce
- 73N1X
- 9hvn9yt2vk-netizen
- a
- Abdellah K.
- abilliontokens
- Abolfazl Montazer
- ACSchafer
- adam
- Adamit0
- adelmosabba
- adhd-speed
- Advait Palve
- adwen-007
- Afutuga
- AgneyaK
- Ahyildiz
- aidanthehorrible
- AlanQiang0418
- ALeCs1080
- alessiodeia
- Alex Pogorov
- Alilou92
- Alxspb
- Andrea Casale
- Andrew Song
- andrewpozdnakov7-jpg
- Andreww2009
- AnoHunted
- armin
- ArnoX5
- artor410
- ashrafsdrop
- AsterionXeity
- aventureroestelar-source
- AwkGrep256
- Aws
- Babu Akhil
- BackseatDrivers-Unbound
- BaggyALPHA
- ballsimulation
- banaanpapa
- Barbital11111
- BastienRdz
- BE29ZZ
- bigboss22869
- Bionov
- Biskwit
- BlackBookOfficial
- Blitzball996
- Bloxive
- Bora Sevim
- borntofrag
- Brazzo978
- broccolize
- brucegrapes
- Bruno Magalhães
- Burak Bayraktaroglu
- burgmarcos
- bvtterbroot
- cadfan
- cafeoh
- Caillou
- Calvix2k
- Cannnabis
- cansevenhalim0-ui
- Capt-Speed
- Carlos Sant'Anna
- cccw
- CDworks-Design
- chaseb64
- Chris James
- Claude
- cnuonr
- codec_d
- Coder629nx
- Codex
- Codex Assistant
- Colin Leahy
- compaccount1-coder
- cosminn1337
- CowboyBingus
- CpyBad
- CristianCiubancan
- Cuon7
- CuteBooty
- cwWwWwW
- cxccxc
- cxchhh
- CyberCroissant
- Czer0xx
- Damokles2
- danielibabet
- Dathinel
- Davetheshrew-git
- David Palacios
- Davide
- dcastell1
- Dek
- Demos974
- Denkiyaa
- DenseCow
- derkoch1337
- Devin
- DexNom
- dheerajc8073
- Diego
- Diego Casares
- DiosET3RN0
- ditugapt
- divyeshganta
- DocBlack89
- Dominik Fuchs
- DoubleD17
- dsh38
- duckey-dev
- DueTonight
- Duff
- DuskyProjects
- dys
- dyshay
- EatCodeSleep2
- Eduardo Bertozzi
- Eduardo Oliveira
- egehan9129
- eipastel
- Electricrocks
- ElectroBroskie
- Elijah Rosen
- elsi06
- Enzo Souza Duarte
- erax4193
- Erwan Leboucher
- Escarribur
- EspressU
- Ethan Anderson
- Exorion
- FaLLenSkiLL
- Fama Roman
- fever308
- FIocker
- flav
- Fleurrenza
- fluffyflattershy-afk
- fox-5090
- fromrivertothesea
- fuzeofficial
- fxceless
- g25367329-alt
- Gabriele Cabrini
- GANESH.G R
- Gauss999
- Gaussian
- gertvw23
- ghptc
- Gilles
- gilmar-sales
- gilmarcs
- Giuseppe Rainone
- GraVI
- grosterr
- HailLucifer666
- Hamody47YT
- Harnoor Singh
- harrisotiropoulos-jpg
- hatch
- henriazz10
- Henrique Bueno
- heresfilly09
- Hermes Agent
- heromike405-arch
- hingeowl
- holoslicer
- HolyRoses
- hophaver
- HQasper
- hussainmussa
- iBooM72
- icdmkg2
- ifBars
- igoroliveiradevv
- illuminatedfellow
- imjustprism
- Indy2l
- invismann
- IRennie74
- iridiumlotus
- IridiumLotus
- IronMan
- isgti07-hub
- ismailchaka1
- ItsMK1
- itsRevela
- Jake
- James
- JARVIX
- jaschinski97-ops
- JCreecher
- jensmonne
- Jeremy Goldberg
- Jeremy Ruiz
- Jesper-Andersson
- jhon17parizotto-byte
- Jineggegg
- JoeY54
- joeypercia
- John
- Jonathan
- Jose
- JRamos1993
- JuanF007
- julio
- Junior Farias
- justrealyme
- k0ma
- Kajcsi
- kc01-8
- KelvinSilvaDev
- Kenzi
- Keshav Bihani
- kewb
- Khaled Abbas
- Kikoarl
- kkrlock
- KoLolX3
- kp
- krofty
- Kyle Soderlund
- L-696
- lameloball2813-ui
- LaunchDoesntCode
- ldanyyl
- Leonardo Capitani Pansonato
- LF2000 Builder
- Local engineering
- Local Test
- lordon1a
- Louis Faust
- Luca121
- LucaruluDev
- Lucas Caldeira
- LUIS LARIOS
- Luiz Gustavo Benicio Neves
- Luiz Neves
- Luiz Otavio Mello de Campos
- Lyrnc
- M4gnif1cus
- Maledetto
- Manley.B
- Manuel Pérez
- Maraco91
- marquezini
- marquezlale-creator
- Marvis
- masteraapjes
- Mateo
- Mateus Biegalski
- Matheus
- mattiolocoding
- mdrzn
- MeckeDev
- Mehmet Can Özcan
- Melow-code
- meower
- Mericas77
- mgunes1311-lab
- Michael Caxias
- Michael Strassburger
- Mikael Järvinen
- mikan123pro
- mikey
- mint17
- Mit1123
- mizzied
- MMaddoux
- moe-miau
- MrSquirrel489
- mstrmoos
- Mumogg
- Murillo Jorge Nóbrega de Melo
- nathanbzrr
- Nazzgy
- NemesisDawn
- Nick Bell
- nidea1
- nino-exe
- Nixitov
- noahp
- Noelmo Melo
- Noname0202
- Nosheboo
- Nostyxx
- NotADonky43
- NotGomenesai
- notquiteog
- NuraadGit
- Nyutt
- nyxctura
- oddiums
- OGShotz
- okone
- Omeya Sawant
- Ondra97
- openragee
- P2GR
- Paul Hachmang
- Pedro Castro
- Pedro Fortunato
- pes7
- Peter Großmann
- pgm1207
- pharos-off
- Pierrespeick
- Pietro
- popsterrs
- Pototoooo
- psttt432454
- PsyloZ
- qlfu
- qramiq
- quaternion
- r4.
- Rafa7046
- raffclar
- RanoGames
- Rayane Daoudi
- RB-404
- readmet3xt-lab
- regiumlepidi
- Remag501
- remijn
- Richard
- Robbie Groenewoudt
- robzombie91
- RVZO6
- Sadounet01
- Saitken91
- saltdam36
- sansj24k
- Santiago Quiceno Puerta
- Saul5662
- sdelectron
- seabed-dev
- Sebastian
- Sebastian Kondratowicz
- ShalakZ
- sharan104
- Shawn
- shreezzz
- shym_v
- simbaui4life
- Sinan Mutlu
- SkivHisink
- sklzygit
- skuza
- SlopComp
- slyde
- SmallDevBigNothing
- smolpupperino
- spacede
- spk
- spook40
- Starchaser1024
- Stas Darevskiy
- steven-seagull27
- superboynick
- superhero-520
- Surendher R
- T1bolus
- t90
- tedin7
- Tex
- TG0000
- tharun-37
- thatb1end
- thatblend
- The-DarkMatter
- Theconesfm
- TheDarkDnKTv
- theOleksiyHoncharov
- TheOriginalF
- ThePerfomance
- thesubtleties
- Thomas Askharoun
- Tigran Zhampeissov
- tikD1337
- timorjay
- Togicx
- Tolko
- Travis Johnson
- tribbedev
- Trillazill
- Tristan1019-user
- trustno1-code
- trustno1-coder
- tupacfan04
- txmazing
- tyr0nsur
- uiliannn
- unueberlegt
- upipibi
- usehoplite[bot]
- Vanthys
- Vax
- VI Personal
- vilanxVI
- vilaris
- viper-community
- VIREX
- Vladimir
- Vladislav
- vvzxcvv
- Vyacheslav Venglovsky
- Walid ben miled
- Walking Sim Game
- warmooff-ops
- Wazzabeee
- whoalin1
- wike1701
- Wiktorxd-1
- wish131400
- worldsmithh
- wrq2007
- wzl271
- Xiaobonor
- xiepeixuan
- xrobau
- xss3009
- xteral67
- Yaekai
- yanggx98
- yeedgrthfgv
- Yorivel
- Yoruiopz
- Yoshi-233
- YounesAH15
- Your Name
- Your Name Here
- Yuanzer
- yujqitm
- Yumaste
- Yusuf Al-Khawaldeh
- Yve
- ZazaJr24
- ZBZD-p
- zicrwang
- 李雨峰
- 王锐琪
- 给伊莉雅补魔
- 蜃晞芒

## Feature by feature: Ultra GI, trees and water (larp)

From our earlier larp (GPL-3.0-or-later) and the projects it took them from:

- Ultra GI's reflection tile lists kept apart after Ultra: vodka PR #5189 (HabibX34, man4red; f00685be4f) and larp-more-better v0.8.1 (REA, `rtultra.rs` `on_sr_destroy`).
- No second upscale of Ultra's reflections, Ultra's probe atlas at 16: larp-more-better v0.6.2-v0.8.1 (REA, `rtultra.rs`).
- Trees that no longer vanish above the title's own tree quality: larp-more-better v0.8.1 (REA, "tree v10"), via tequila v0.6.0 (827e112) and larp (b538e3511d).
- The water resolve's fallback taps checking the ray ID (opt-in `LARP_WATER_UNWRITTEN`, translator): TibixDev (larp-amd PR #720, d13781ef) as vodka 0.7.1 carries it.
- Frame generation's history started anew after a gap between frames: larp-more-better v0.8.0 (REA, b72e757 `dlssfg.rs` `history_gap`), via larp (591f32a8b6).
- The view finish fill's bounded probe (opt-in `LARP_VIEW_FINISH_GUARD`): larp-more-better v0.8.1 (REA, `heap_events/view_guard.rs`).
- The screen the game opens on (`LARP_MONITOR`): larp-more-better v0.8.1 (REA, `monitor.rs`).
