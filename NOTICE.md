# Notices and credits

csr is free software under the **GNU General Public License, version 3 or later** ([LICENSE](LICENSE)). This file is the one place where the projects csr's code comes from are named. Elsewhere in the code and docs they are called "the original base", "an earlier fork" or "an earlier project".

## Where the code comes from

- **The original base:** the `larp` source by CNF, commit `1c2a608` (GPL-3.0-or-later).
- **The new base (branch `base-next`):** LarpCity, `github.com/larpcity/larp`, branch `main` at commit `0fb659f67` (GPL-3.0-or-later), which was built on the original base.
- **The water transmission safeguards** (`shaders/replace/water_transmission.hlsli`: non-finite sums skipped, slice writes guarded, in the full grid the extrema vote limited to marching lanes): by GCSC666 (Water Test W1), taking selected numerical safeguards by GIMZZY from funk-larp v1.5.2 (`github.com/funkyraptorzz/funk-larp`, GPL-3.0-or-later).
- **The game as a Windows program of its own (`native/`):** **Hustler** by CoinTosser, `git.gtahub.st/skodar/CoinTosser` (GPL-3.0-or-later): the
  program made from the player's own copy of the game, the renderer that records Direct3D 12 itself, and the parts below it, which come from
  larp by CNF and LarpCity (GPL-3.0-or-later). The fork below put a menu, displays, settings and features on it and changed its renderer and system
  parts; csr carries those. One of the effect switches in `native/crates/csr-game/src/hooks.rs` is of ZiZc3's VI-Patch
  (`github.com/ZiZc3/VI-Patch`), by way of VIda.
- **The earlier fork:** Darner by TrustNo1 and its contributors, `git.gtahub.st/TrustNo1/Darner` (GPL-3.0-or-later): the native program's menu, displays, settings and features named above, and the ports from the projects below. Paths below in `gpu::` or `hle::` are that fork's own modules.
- **Earlier forks named by commit in code comments:**
  - VIctory by Marvisak and contributors, `github.com/Marvisak/VIctory` (GPL-3.0-or-later), and these forks of it:
    - VIctory-xmem (lobomfz)
    - victory-8gb (CuteBooty)
    - VIctory-Hydra (ToLIManl)
    - ReVIctory (staticman256)
    - DexNom's VIctory
    - VIctory-RTX
    - longroad
  - Commits by cool_fox and Bruno Magalhães in VIctory.
  - FoxHound.
- **Running without Resizable BAR** (`csr_pc::render::cvv` `SHARED`: the third kind of memory for the processor's buffers, a custom write-combined L0 heap where neither Windows' GPU upload heaps nor NVIDIA's CPU-visible memory are there): the way of Nerr's larp-nerr 7.0 (`render/space.rs` `UploadMode::SharedFallback`, GPL-3.0-or-later), written anew here, with the renderer's mapped buffers in such heaps too.
- **NVIDIA's PC Latency Stats** (`csr_pc::render::pclstats`: the provider, its events and the ping message loop, with its tests): from Clancy v2.0.1 `crates/clancy-gpu/src/pclstats.rs` (GPL-3.0); the provider's identity, event names and fields follow NVIDIA's PCLStats header (Reflex SDK, MIT).
- The **empty record pool guard** (`heap_events::record_rebuilt`: a 48-byte record rebuild waits while the title's record pool has no free record, instead of writing at address 0) follows a mitigation by LinkoArts (commit e0d4488) and Jaxe, from a larp issue report (#6419); ported by GCSC666 (PR #1132).
- **Vodka** by skuza, `git.gtahub.st/skuza/vodka` (GPL-3.0-or-later), another fork of the new base on the same game build: the crowd and traffic density hooks and their scaling (`csr_pc::engine::crowds`); the draw distance that scales object detail distance, grass detail distance and small object cull size together (`draw_distance_value`); the heat haze left out on its own, the early composites' and scattering programs' patterns (`csr_shader::emit::postfx`); the RCAS sharpener after DLSS (`csr_pc::render::sharpen`); the AVX2 in-place copy path and `rep movsq` bulk copy (`gpu::safecopy`); the four-part split of large indirect dispatches that covers the final gather at native 4K (`csr_pc::render::indirect`); the thick 3D texture layout where each depth slab holds the whole mip chain, as addrlib lays it out (`csr_formats::texture`), from its pull request 991 by oVolkra (`github.com/skuza-oss/vodka`), itself after LarpCity pull request 4123.
  - **Beer RR's title half** (`merged_title::reflections`: the seven places, the stubs that follow one byte, the title's own settings seen by its filter's samples, and their tests), from vodka v0.9.2 `crates/larp-hle/src/beer.rs`, itself Beer RR from larp-more-better v0.8.1 (GPL-3.0-or-later).
  - **Frame Warp** (`csr_pc::render::warp`: the camera prediction, the mirrored edge margin, the DLSS frame generation pairing with its bidirectional distortion field, the guards and resets, the reach setting and the status) and the **Reflex** changes (`csr_pc::render::reflex`: Reflex on while DLSS frame generation runs, NVAPI only on an NVIDIA card, the presenting frame cleared after each present): ported from Vodka by skuza, `git.gtahub.st/skuza/vodka` (also `github.com/skuza-oss/vodka`, GPL-3.0-or-later). Its Frame Warp is adapted from **tomk134's vodka-fw**, <https://github.com/tomk134/vodka-fw> (GPL-3.0-or-later): Build 21, commit `0ede3b2` (<https://github.com/tomk134/vodka-fw/blob/0ede3b2/patches/vodka-v0.7.3-framewarp.patch>: the stick velocity predictor, the mouse slow-pan smoother, warp timing normalization, the slow-turn fade, the eased calibrator weight and the enabled-mode defaults) and the fw4 patch at `02792df` (<https://github.com/tomk134/vodka-fw/tree/02792df2492a711c77b4903384f251dcb30741f6>: the camera controls, mirrored margins and field). Thanks to tomk134 (`tomgks#1371` on Fluxer). The online axis calibrator and trust gate come, by Vodka's credits, from `chasmlol/reflex2-framewarp-reshade`.
  - The **ray-traced local shadow** fix at medium and above (`shaders/replace`: the seven programs of the shadow-mask atlas; `csr_shader` `by_hash/code.rs`, `whole.rs`, `tests/shadow_atlas.rs`): the atlas layout the lighting reads, and the tile classifier in lane pairs (megafist-dragon's report there; the paired route is nerofrizzy's, Whiskey).
  - The **mirror makeup** fix (`csr_shader` `emit/lower.rs`: `color_outputs`, `by_hash/bounded_scalar_reads.rs`): compact pixel exports go to the enabled render targets, and the decoration blur's table reads stop at their view (iPixzl's, larp #3260 and #3261).
  - Console sampling and tile rules (`csr_shader` `emit/by_hash/`): far lamp profiles as **cube arrays** (`cube_arrays.rs`, PandaChanMan), **rounded point samples** of the sun shadow's pyramid (`rounded_point_samples.rs`, larp-more-better PR #4426 through recompdev/tequila), the sun's tiled shadows in lane pairs (nerofrizzy/Whiskey), the fog tile bounds (`fog_tile_bounds.rs`, geektechniquestudios, larp #2998), the water reflections' resolve at full resolution (Nerr/larp-nerr), the reflections' wider texel cache (`lds_bytes.rs`), and four idle group-memory reads (larp #3531, #4059).
  - The thick 3D address tests in `csr-formats` (`thick_3d_full_chain_matches_gfx10_slab_addresses`, `thick_3d_bc_blocks_match_gfx10_at_the_far_corner`), ported with Vodka 0.7.1's slab layout by GCSC666 (PR #1122): the slab addresses from larp issue #3845 and Altroo's compiled addrlib case from larp issue #4123.
  - The **DLSS 5 neural rendering HDR10 bridge** (`csr_pc::render::neural`, `neural.hlsl`: PQ/BT.2020 encoded to an 8-bit proxy around paper white, the model's change resolved back into the HDR10 picture, capped at 2x lift), from Vodka 0.7.5, ported by GCSC666 (PR #1124).
  - **Opus voices on a thread of their own** (`hle::modules::apu`): the idea of taking the decoding off the title's sound update is that of Vodka's `larp-hle` `apu.rs` (which credits LarpCity #3858); written anew here.
  - **More stripes for the descriptor records** (`gpu::descriptor` `stripe_of`): 4,096 of them in place of 64, and the mix of the slot's higher bits, are those of Vodka's `larp-gpu` `descriptor.rs`.
  - **How much two resources of the alias pool may overlap** (`gpu::poolheap`: `allowed_overlap`, `incompatible_float_alias`, with their tests): the bound by the console bytes a pair shares is from Vodka's issue #215 and LarpCity #1816 (hasmangreg, ivorycrayon); the shoreline's float pair kept apart is rison1337's (Vodka #443, issues #295 and #322). R11G11B10 textures kept apart where there is room (`kept_apart`, `room_apart`) follow ka1qux's clancy-larp (`adae0edb`) and recompdev's tequila (`49973e7`), both GPL-3.0, as Vodka carries them.
  - Five **faster replacement programs** (`shaders/replace`): the tiled cascade shadows (`191ecaed66eea3b1`: jstBRA, larpcity/larp #5603, and ly05010419, Vodka #939), the final gather's two forms, the lighting history and the material masks (`2dc364df5d3278b8`, `940c2635dc1312f4`, `34fb51b8a0312e82`, `f0c91b4d2578f5bf`: Vodka 0.7.2, with nerofrizzy's Whiskey), the last four with their views read from the descriptor heap and the third with the earlier fork's reflection history test.
  - The **clouds' density volume** (`shaders/replace/0908c3a85098c08c.compute.hlsl`): Vodka 0.8.1's program by skuza, each channel sampling only what it is made of; the neighbours' coordinates rounded as the translation's and the views opened as the earlier fork's other replacements do.
  - **Tables' constants as root constant buffers** (`csr_shader` `HostShader::rooted`, `gpu::draw`): the idea, the choice of views and the shares of the root signature are those of Vodka 0.7.2's promoted bindings, with nerofrizzy's Whiskey; the binding through the earlier fork's table lists is our own. The forms of four replacement programs that read them (`shaders/replace/*.rooted.hlsl`, `.rooted`) follow its `.cbvs` and `.srvs` files.
  - **Fewer storage workers on small processors** (`hle::modules::dstorage` `pool_for`, `helpers_wanted`, `waits::is_old`): the worker counts, when the helpers join in, the ages at which a read counts as old and the raised priority for it are those of Vodka's `streaming_workers`, `burst_workers_for` and `starvation_guard`; the priorities are one level lower here, as the title's threads are.
  - **Textures moved out of nearly empty heaps** (`gpu::mips` `compact`, `gpu::texheap` `sparse` and `relocate`, `d3d12ma/shim.cpp`): after LarpCity pull request 5691 (`github.com/larpcity/larp`, GPL-3.0-or-later) as Vodka carries it; the pass here is a smaller one of our own.
  - **Rain in free roam** (`csr_pc::engine::rain`, `HUSTLER_WEATHER=rain`): the rain fix of Enlil (GPL-3.0-or-later), based on KetcappDev's Universal Rain Fix (MIT), in kGierek's rebase, from Vodka 0.8.1.
  - **Script calls on a missing object** (`csr_loader` `script_null.rs`, `HUSTLER_SCRIPT_NULL`): the place, the stack's layout and the way back in are those of Vodka 0.8.1's `parachute_guard.rs`; made to cover every call whose answer is tested next.
  - **Legacy multiplies without their rule where no class test reads them** (`csr_shader` `emit/bitcode/fastfp.rs` `relax_products`, `HUSTLER_CLASS_CONE`): Vodka 0.8.1's `relax_class_products` and one-sided products; following infinities and the sign of zeros through the arithmetic (`Reach`) is our own.
  - **Shorter programs in the native renderer's pack** (`csr_shader` `emit/bitcode/opt/lean.rs`): ported from the converter in Hustler by CoinTosser (`git.gtahub.st/skodar/CoinTosser`, GPL-3.0-or-later), most of which is Vodka's by skuza: its whole clean-up stage (`emit/bitcode/opt.rs`), the "0 times anything is 0" rule taken off products among it, mesh programs in groups of 32 threads (`bitcode.rs`, `fold_mesh_wave32`), and the wave skips around costly selects (`opt/guarded.rs`, which names nerofrizzy's Whiskey v0.1.1 as its source).
  - **Views, samplers and raw buffers bound by the root signature in the native renderer's pack** (`csr_shader` `emit/abi.rs`, `emit/lower/tables.rs`): the planner and the rules for what may be bound so are ported from the converter in Hustler by CoinTosser (`git.gtahub.st/skodar/CoinTosser`, GPL-3.0-or-later).
  - **The mouse's raw input on a thread of its own** (`hle` `gameinput/mouse/rawthread.rs`): after Vodka's `vodka-raw-mouse` thread (0.5.3).
  - **The idle upscaler given back under Ray Reconstruction** (`gpu::dlss` `sr_idle.rs`): after Vodka 0.8.1's `release_idle`.
  - **Small heaps for the chunks of reserved buffers** (`gpu::heaps` `RtTiles` and `GeometryTiles`, `gpu::sparse` `idle_us`): the kinds, their sizes and the shorter unmap wait over the card's budget are those of Vodka's `CardTilesFixed` and `CardGeometryTiles`, the first after LarpCity pull request 5692 (`github.com/larpcity/larp`, GPL-3.0-or-later); the making ahead, the release on the worker and the rule for small cards are our own.
  - **The title's shadow denoiser kept on under Ray Reconstruction** (`KnownBuild::rr_patches`) follows Vodka 0.4.1, which stopped turning it off; no code was taken.
  - The **AMD ray query and branch guards**: a ray query's committed triangle is read only behind a committed hit, in the translator (`csr_shader::emit::rayquery`) and in thirteen replacement shaders (Vodka 0.8.0, #2060 by slashkeyvalue and ddxsuperman, ported there by FrancescoGrazioso; #3699 by Vados2343 with LiquidChrist's analysis), and on AMD cards branches are written on the plain condition (`emit/bitcode/opt.rs`, `branch_on_plain_conditions`: iceboerg00, LeagueRaINi and VGLALALA, for every shader by silverspell03 in #3969).
  - The **water's light in the tiles of local lamps** (`shaders/replace/6f225b641c5b0708.compute.hlsl` and the `WATER_LAMP_TILES` parts of `water_transmission.hlsli`): Vodka 0.7.7's tiled entry to the shared water body, by Elijah-J (`github.com/skuza-oss/vodka` pull request 2585, GPL-3.0-or-later); here with the earlier fork's safeguards, `precise` arithmetic and heap layouts, and the title's own lane vote.
  - The **mesh programs' own output counts** (`csr_shader::emit::meshexact`, `HUSTLER_MESH_EXACT`, and its hooks in `emit/lower.rs`): ported from Vodka 0.8.1 by skuza (`emit/meshexact.rs`, `emit/meshcounts.rs`), which credits GIMZZY v3.0.0 (GPL-3.0-or-later); the proof that the whole thread group holds the same counts is our own.
  - The **road material's normals with the gradients of their join** (`csr_translator` `emit/bitcode/opt/road.rs`, `LARP_ROAD_NORMAL_GRADIENTS`, off by default): vodka 0.9.0's `road_normal_gradients` (643a8c3c9f, skuza), adapted from VODKA #1566 by rison1337; written for this translator's module.
- **Shader translator speedups** (`csr_shader`): ported from DropItLikeItsHot's larp line (`RicerBoy/DropItLikeItsHot`, GPL-3.0-or-later). The fast float lowering (`HUSTLER_FAST_FP`: `emit/bitcode/fastfp.rs`, its hooks in `emit/lower.rs`) is its hand port of Vodka 0.6.1 by skuza (`github.com/skuza-oss/vodka`, commit `a3afc7a`, GPL-3.0-or-later: the `fast` flags outside the strict cone, with Vodka's water foam fix and its strict position and depth cone); the clip and cull distances in the strict cone are DropItLikeItsHot's. The extra clean-up passes (`HUSTLER_OPT_MORE`: `emit/bitcode/opt/more.rs` and `more/`, their tests and the interpreter of random programs) are its hand port of ten of Vodka 0.6.1's translator passes (`collapse_invariant_wave_waterfalls`, `coalesce_raw_loads`, `rewrite_interval_scan_loops`, `hoist_heap_handles`, `fold_uniform_wave_reads` with `wave_uniform_set`, `narrow_raw_loads`, `fold_simple_diamonds` (after OceanDrive `73a5cfdb78`), `merge_linear_blocks`, `simplify_select_trees`, `dedup_barriers`), with DropItLikeItsHot's stricter conditions (loops that lanes leave apart, heap handles moved only on an index alike there, address bounds proved without the host's tables, the lookup loop shared over the lanes that run); the bounds they use (`upper_bound`) come there from LarpCity pull request 272 by uwutaube. The wide scalar and global loads (`HUSTLER_SMEM_VEC`: `emit/lower.rs` `raw_load_dwords`, and its card test) are by sozialamt, from pull request 354 on `RicerBoy/DropItLikeItsHot` (GPL-3.0-or-later).
- **Several counters in group memory taken in one order** (`csr_shader` `emit/bitcode/pairs.rs`, `emit/shader.rs` `pair_lanes`, `emit` `counts_in_order`): the lane pairs' group memory for a group of one console wave, and its use for programs with two such counters or more, after Vodka 0.8.1 (`github.com/skuza-oss/vodka`, `larp-shader`, GPL-3.0-or-later). Here a program that cannot be paired keeps its other forms.
- **FSR frame generation told of HDR10** (`gpu::fsrfg` `transfer_and_luminance`: the PQ transfer and its 0 to 10,000 nits for 10-bit pictures on an HDR10 swap chain): after Vodka 0.8.1 (`github.com/skuza-oss/vodka`, `larp-gpu` `fsrfg.rs`, GPL-3.0-or-later).
- **FSR Ray Regeneration** (`csr_pc::render::rayregen`, `rayregen_pass`, `shaders/rayregen.hlsl`): our earlier larp's port (picks110, GPL-3.0-or-later), written anew here. The split of the noisy picture into AMD's diffuse and specular signals by albedo and roughness, its floors (minimum albedo 0.02, minimum total 0.004), the still-reprojection depth delta, the maximum radiance of 100 and the stability bias of 0.5, and three refusals before it stops, are adapted from Rselless's `ray-regen-bridge` (`fsrd_prepass.hlsl`, `fsrd_compose.hlsl`, `fsrd_common.hlsli`; GPL-3.0); the residual carried around the denoiser from 7ROBE's OptiScaler (`FSRDInputConv.hlsl`, GPL-3.0); the camera checks and the barrier behind the denoiser from MatheusFerreiraS's OpenNR-OptiScaler pipeline contract (`docs/fsrd_pipeline_contract.md`, GPL-3.0). The descriptions and the octahedral normals follow AMD's `ffx_denoiser.h` and FSR SDK manual (FidelityFX SDK v2.4.0, MIT).
- **The guarded selects pass** (`HUSTLER_GUARDED_SELECTS`: `csr_shader` `emit/bitcode/opt/guards.rs`): after `remove_guarded_selects` of Vodka 0.8.1 (`github.com/skuza-oss/vodka`, `larp-shader` `emit/bitcode/opt.rs`, GPL-3.0-or-later): the walk over uses that keeps what every reader needs, the taking apart of conditions, and the joins and operations it goes through. The sets of conditions, the conditions of blocks and edges, and the stricter operands (integer divisions, samples, handles, wave and quad operations) are our own.
- **The camera's turn limit** (`csr_game::hooks::Hooks::turn_limit`, fast-turn motion vectors): found by SASKOMANDO in SAS CNF LARP LAUNCHER 1.4.2 (GPL-3.0, its `sas` branch, `3c3ed03`); taken as the patch in LarpCity pull request 3362 by moistman7 (`github.com/larpcity/larp`, GPL-3.0-or-later).
- **The script functions after the script update** (`csr_pc::watch`, `csr_pc::scripthook`): **worldsmith by worldsmithh** and the worldsmith contributors, WorldSmithTrainerVI, `git.gtahub.st/WorldSmith/WorldSmithTrainerVI` (GPL-3.0-or-later): the three script functions called there (whether a cutscene plays, whether the screen is faded out, a control's value for the next frame), their addresses and the hashes they are checked by (each matched against build 1.0.2.1 here). Its attribution notice, kept as its section 7(b) additional term asks:
  > worldsmith (this menu, its features, its loader, its installer scripts, and the addresses, signatures and methods worked out for it) is by **worldsmithh and the worldsmith contributors** (<https://git.gtahub.st/WorldSmith/WorldSmithTrainerVI>). Banner, logo and menu theme art by **Cavs**. Licence: GPL-3.0-or-later. Code and facts it takes from other projects keep their own credits and licences, named in the code and in the README.
  >
  > Additional term (GPL-3.0 section 7(b): preservation of author attributions): every copy, fork, port, translation, adaptation or other work that takes code, addresses, signatures, methods or texts from this source must keep this notice and must visibly credit **"worldsmith by worldsmithh"** (and **Cavs** where the art is used) in its documentation and in its about / credits text, including any in-game credits screen.

  No art of it is used. The script-function hashes it lists come, by its own data file, from the VISE project's published natives list for build 1.0.2.1.
- **Achievements** (`csr_pc::achievements`, `csr_pc::panels::awards`): **Meritline** by SumoNoir (iamdopamine), <https://github.com/iamdopamine/Meritline>, commit `5659723` (MIT, Copyright (c) 2026 SumoNoir): reading the title's achievement progress updates on their way to its HTTP library, and the JSON reader for them; the pause menu entries (the addresses of the title's menu code, cloning its Settings entry and the checks on it, the text lookup for the new entries and how a confirm on them is recognised); the achievements page's layout; the progress file's format; the gamerscore of each achievement. The achievements' pictures are its icons, used with its owner's permission: they are not in this repository (it holds no binary files). Get `1.png` to `54.png` from <https://github.com/iamdopamine/Meritline/tree/main/icons> and see `docs/achievements.md` for where they go. The page's background picture is its `src/pause-hub-background.rgb` (kept outside the repository the same way, as `background.png`), and the page's Xbox and PlayStation button pictures are its `prompts/xb_*.rle` and `ps_*.rle` (A, B, LB, RB), kept as text in `csr_pc::panels::awards_glyphs`. The pause menu entry's trophy (its `src/trophy_normal.rgba` and `trophy_focus.rgba`, kept as text) and how it is made and shown (the title's texture factory, a dictionary of its own registered in the title's texture store, the icon widget's dictionary and key) are its as well, in `csr_pc::achievements::pause::trophy`.
- **Reflections traced at full resolution, in our translator's pack** (`tools/pack` `csr-translator` `emit/by_hash/reflections.rs` and
  `lds_bytes.rs`, `LARP_REFLECTION_FULL_RES`): the rules as larp-more-better v0.8.1 by REA carries them (GPL-3.0-or-later): the temporal
  resolves' wider texel cache and the spatial filters' tiles by zeldapkmn (`github.com/larpcity/larp` pull request 5225), backported by
  MarkPorohnja (Vodka pull request 902, `github.com/skuza-oss/vodka`); the three TemporalResolve1 siblings, the filters' gather and store at
  the pixel and four idle group-memory reads from recompdev's tequila (main `d2f9bf172d`, GPL-3.0-or-later), after NEAT v0.2.0 by
  clemthohere (`NEAT-Xbox-compatibility-layer`, commit `0a8b11c`, GPL-3.0-or-later) and larp pull request 4059. The words are theirs,
  checked again against this title's code (`tests/reflections_full_res.rs`).
- **The water reflections' resolve at full resolution, in our translator's pack** (`csr-translator` `emit/by_hash/water_resolve.rs`,
  `LARP_WATER_FULL_RES`): by Nerr (larp-nerr `f73e22b`), via aqu1nex (Vodka pull request 533, Vodka 0.7.1), with the history candidates of
  PoolBoyVI (Vodka pull request 1285), as larp-more-better v0.8.1 and tequila carry them (GPL-3.0-or-later). Its dispatch from the full-size
  record (`csr_pc::render::water_record`, `LARP_WATER_FULL_RECORD`): after larp-more-better v0.8.1's `larp-gpu` `draw/water.rs` by REA
  (GPL-3.0-or-later), written again for the native renderer. The full-size reflection passes run in parts past 65,535 groups
  (`csr_pc::render::indirect` `OVER`): the four programs from tequila's `larp-gpu` `indirect.rs` (after NEAT v0.2.0 `0b50429` and `f4a371c`).
- **The local RT shadows' atlas in one layout, in our translator's pack** (`csr-translator` `emit/by_hash/shadow_atlas.rs`, `by_hash.rs`
  `SHADOW_ATLAS_LAYOUT`, `lower.rs` `shadow_atlas_read` / `shadow_atlas_write`, `LARP_SHADOW_ATLAS_LAYOUT`, off): larp-more-better v0.8.1 by
  REA (`SHADOW_ATLAS_LAYOUT`, `shadow_atlas_read_kind`, `shadow_atlas_write_match`) and the two code rules as tequila carries them, after
  Vodka by skuza, where the seven others were replacement shaders (all GPL-3.0-or-later). Here all nine are the title's programs, translated.
- **The time of day's picture rows** (`csr_pc::engine::timecycle`, `tc_*`): after PegasusVI v3.2.0 by the PegasusVI Contributors (GPL-3.0-or-later): the frame blend it detours, its variables and their numbers in the title's table, the values per level and the reflections' roughness cap; written anew here.
- **Behavioural reference:** XCL by ivall and contributors, `github.com/ivall/xcl` (GPL-2.0-only). It was used as a reference for behaviour; no XCL code is included.
- **Other forks of the base credited upstream:** larp-amd (iceboerg00, Bov3rs), VIda-LARP (Zelbrad), larp-amd-linux (StormicK, MrStuffnStuff).

## Contributors credited by the new base

- **Core reviewers, GPU, shaders, memory and stability:**
  - vanya890, ZerefDragnee1l, Kal0s-design, weidana678-star, snakeed, erdtreefaithful, yyc160
  - kadiratesdev, ambrosia-works, Lakanya, smacket-dev, prikhi, SteamEngineAmur, ExzoTikStyle
  - unluckiestly, mikakod, az1111mb, HolyRoses, DriifterSelf, Logan1h, iws322112, rtho782, kirksw
- **AMD RDNA debugging:** Dyll-Dot, Skilletz-ttv, Spo7ty.
- **Linux, SteamOS and Proton:** cadae, r32601366.
- **Controls, input, ultrawide, UI and localisation:**
  - greedtv92, IndianStalker, Kassadd, 860776819, Logard0, Lynat1k
  - Wraithstalker90, H-Bole, Magn-coder, SheppardX, Omnicrash, compl3xity1337
- **AmericasLauncher runner entry:** u/xI_AM_AFRICAx.

## Protocol references

- **DualSense haptics over Bluetooth** (`gameinput/playstation.rs`, `bt_haptics_report`): the
  output report layout follows SAxense by Sdore (https://apps.sdore.me/SAxense, MPL-2.0). No
  code was copied; the report is written from its description.
- **NVIDIA Reflex Frame Warp** (`csr_pc::render::warp`): the runtime's NGX feature
  number, its parameter names and the order of its two cameras follow reflex2-framewarp-reshade
  by chasmlol (`github.com/chasmlol/reflex2-framewarp-reshade`, MIT, Copyright (c) 2026
  chasmlol). No code was copied; the pass is written anew.

The earlier fork's contributors are in [CREDITS.md](CREDITS.md).

## Third-party files not in this repository

These are redistributable SDK files that a release package supplies; each stays under its own licence:
- the D3D12 Agility SDK
- NVIDIA DLSS and Streamline
- AMD FidelityFX (FSR, and the Ray Regeneration denoiser for the RX 9000)
- SDL3 (zlib licence; the official libsdl-org Windows build, which the launcher's Get dependencies puts in `bin`)

NVIDIA's Frame Warp runtime (`nvngx_latewarp.dll`) is in no package: it is in no public NVIDIA
SDK yet, so csr neither ships nor downloads it. A player who wants Frame Warp supplies their
own copy.

The repository holds no game files, code or assets.

## Notices of code under other licences

- **Meritline** by SumoNoir (iamdopamine), commit `5659723`: the native renderer's reading of achievement progress, its
  JSON reader, the pause-menu entries and the achievements page's layout. MIT, Copyright (c) 2026 SumoNoir. Its pictures
  are not part of csr.
- **AMD's address library** (as shipped in Mesa, `src/amd/addrlib`): the texture layout rules in the native renderer's
  `texture.rs`. MIT, Copyright (C) 2007-2026 Advanced Micro Devices, Inc. (kept in the file).
- **KetcappDev's Larp Universal Rain Fix**: the base of the free-roam rain fix (Enlil, GPL-3.0-or-later). MIT.
- **libdeflate** 1.27 (Eric Biggers and contributors): MIT, the full notice in `native/third-party/libdeflate-1.27/COPYING`.
- **Opus** 1.5.2 (Xiph.Org and contributors): BSD-3-Clause, the full notice in `native/third-party/opus-1.5.2/COPYING`.
- **mimalloc** (Microsoft): MIT, through its Rust crate. Other Rust crates: as listed in the `Cargo.lock` files, each
  under its own licence.

The MIT licence, as these notices refer to it:

> Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated
> documentation files (the "Software"), to deal in the Software without restriction, including without limitation the
> rights to use, copy, modify, merge, publish, distribute, sublicense, and/or sell copies of the Software, and to permit
> persons to whom the Software is furnished to do so, subject to the following conditions:
>
> The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
> Software.
>
> THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
> WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE AUTHORS OR
> COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR
> OTHERWISE, ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

## Not in csr

Upstream parts csr leaves out of its source and its builds: the trainer, online play, the update check, the mod loader,
the add-on ownership switches, the impulse-trigger code, the achievements' pictures and the hand-written stand-in shader
programs (csr translates every program on the player's PC). Redistributable SDK files a release package may supply stay
under their own licences (the D3D12 Agility SDK, SDL3 under zlib, and the upscaler and frame-generation SDKs of AMD,
NVIDIA and Intel); the release lists them with their licences.

This repository holds no game files, code or assets. The programs the native renderer runs are made on the player's PC
from the player's own copy of the game, and stay there.
