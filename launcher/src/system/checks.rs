//! The startup system check: pass / warn / fail rows, each with the value
//! found and the reason. Pure: it reads only what it is given, so every
//! rule is tested without touching this PC.

use super::{GIB, GpuFamily, Hardware};
use crate::i18n::{tr, trf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Pass,
    Info,
    Warn,
    Fail,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    /// i18n key of the row's name (`check.<id>`); its reason is
    /// `check.<id>.ok` (pass, info) or `check.<id>.bad` (warn, fail).
    pub id: &'static str,
    pub level: Level,
    /// What was found, as shown.
    pub value: String,
    /// What csr can change for it, only when the player presses it.
    pub fix: Option<Fix>,
}

/// A change csr offers on a check's row. Nothing is changed until it is
/// pressed and its question answered; one that needs an administrator says
/// so, and Windows asks then (see `system::fixes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fix {
    /// The program's graphics preference: "High performance" (the user's own setting).
    GpuPreference,
    /// Windows manages the page file (administrator; after a restart).
    PageFile,
    /// Hardware-accelerated GPU scheduling on (administrator; after a restart).
    Hags,
    /// NVIDIA's shader heap for the program: 1 GiB (administrator).
    NvHeap,
}

impl Fix {
    pub const ALL: &'static [Fix] = &[Fix::GpuPreference, Fix::PageFile, Fix::Hags, Fix::NvHeap];

    /// The i18n key of its button; `.title` and `.body` are its question.
    pub fn key(self) -> &'static str {
        match self {
            Fix::GpuPreference => "fix.gpupref",
            Fix::PageFile => "fix.pagefile",
            Fix::Hags => "fix.hags",
            Fix::NvHeap => "fix.nvheap",
        }
    }

    /// Windows asks for an administrator's consent first.
    pub fn needs_admin(self) -> bool {
        match self {
            Fix::GpuPreference => false,
            Fix::PageFile | Fix::Hags | Fix::NvHeap => true,
        }
    }
}

impl Check {
    pub fn title_key(&self) -> String {
        format!("check.{}", self.id)
    }
    pub fn reason_key(&self) -> String {
        let l = match self.level {
            Level::Pass | Level::Info => "ok",
            Level::Warn | Level::Fail => "bad",
        };
        format!("check.{}.{l}", self.id)
    }
}

/// What the checks need beyond the hardware.
#[derive(Clone, Debug, Default)]
pub struct Context {
    pub game_folder_ok: bool,
    pub engine_found: bool,
    /// Free bytes on the launcher's drive (cache, logs, backups).
    pub free_launcher: Option<u64>,
    /// The file names of the processes running (overlays, remappers).
    pub running: Vec<String>,
    /// The program's Windows graphics preference (`None`: none set).
    pub gpu_pref: Option<u32>,
    /// Windows' page file setting (`None`: not read).
    pub paging_files: Option<Vec<String>>,
    /// Fixes made since Windows last started: they hold after a restart.
    pub restart: Vec<Fix>,
    /// NVIDIA's shader heap for the program (`None`: not looked at yet).
    pub nv_heap: Option<super::nvprofile::Heap>,
}

/// Every check id, in display order (for the i18n test).
pub const IDS: &[&str] = &[
    "elevated",
    "gpu",
    "gpupref",
    "nvheap",
    "vram",
    "driver",
    "cpu",
    "tier",
    "ram",
    "ramchannels",
    "pagefile",
    "disk",
    "windows",
    "hags",
    "devmode",
    "rebar",
    "display",
    "overlays",
    "remappers",
    "game",
    "engine",
];

pub fn run(hw: &Hardware, ctx: &Context) -> Vec<Check> {
    let mut out = Vec::new();
    let mut fixes: Vec<(&'static str, Fix)> = Vec::new();
    let mut add = |id, level, value: String| {
        out.push(Check {
            id,
            level,
            value,
            fix: None,
        })
    };
    let unknown = || "?".to_string();

    add(
        "elevated",
        if hw.elevated {
            Level::Fail
        } else {
            Level::Pass
        },
        String::new(),
    );

    match &hw.gpu {
        Some(name) => add(
            "gpu",
            if hw.gpu_family.supported() {
                Level::Pass
            } else if hw.gpu_family == GpuFamily::Unknown {
                Level::Warn
            } else {
                Level::Fail
            },
            format!("{name} ({})", hw.gpu_family.label()),
        ),
        None => add("gpu", Level::Warn, unknown()),
    }

    // Two cards (a laptop's built-in one and its own): Windows' graphics
    // preference for the program decides which one it gets.
    let cards = &hw.cards;
    if cards.count < 2 {
        add("gpupref", Level::Pass, String::new());
    } else {
        use super::gpupref::{HIGH, LOW};
        let name = |n: &Option<String>| n.clone().unwrap_or_else(unknown);
        match ctx.gpu_pref {
            Some(HIGH) => add("gpupref", Level::Pass, name(&cards.high)),
            Some(LOW) => add("gpupref", Level::Warn, name(&cards.low)),
            _ => add("gpupref", Level::Info, name(&cards.high)),
        }
        if ctx.gpu_pref != Some(HIGH) {
            fixes.push(("gpupref", Fix::GpuPreference));
        }
    }

    // NVIDIA only: the driver's shader heap for the program.
    if hw.gpu_vendor == super::GpuVendor::Nvidia {
        use super::nvprofile::{ENOUGH, Heap};
        let mib = |b: u32| format!("{} MiB", b >> 20);
        match &ctx.nv_heap {
            Some(h @ Heap::Set(_)) => {
                let b = h.bytes().unwrap_or(0);
                if b >= ENOUGH {
                    add("nvheap", Level::Pass, mib(b));
                } else {
                    add("nvheap", Level::Warn, mib(b));
                    fixes.push(("nvheap", Fix::NvHeap));
                }
            }
            _ => add("nvheap", Level::Info, unknown()),
        }
    }

    match hw.vram {
        Some(v) => add(
            "vram",
            if v < 6 * GIB - GIB / 2 {
                Level::Fail
            } else if v < 8 * GIB - GIB / 2 {
                Level::Warn
            } else {
                Level::Pass
            },
            super::gib(v),
        ),
        None => add("vram", Level::Warn, unknown()),
    }

    add(
        "driver",
        if hw.driver.is_some() {
            Level::Info
        } else {
            Level::Warn
        },
        hw.driver.clone().unwrap_or_else(unknown),
    );

    let threads = hw.threads.unwrap_or(0);
    add(
        "cpu",
        if threads < 8 {
            Level::Warn
        } else {
            Level::Pass
        },
        hw.cpu_line().unwrap_or_else(unknown),
    );

    add(
        "tier",
        Level::Info,
        format!("{:?}", hw.cpu_tier).to_ascii_uppercase(),
    );

    match hw.ram {
        Some(r) => add(
            "ram",
            if r < 16 * GIB - GIB {
                Level::Warn
            } else {
                Level::Pass
            },
            super::gib(r),
        ),
        None => add("ram", Level::Warn, unknown()),
    }
    // The memory's channels, only where the firmware's names say them.
    {
        use super::memory::Layout;
        let n = |n: &usize| n.to_string();
        match &hw.memory {
            Layout::Unknown => {}
            Layout::Single => add(
                "ramchannels",
                Level::Warn,
                tr("check.ramchannels.one").to_owned(),
            ),
            Layout::SameChannel(modules, channel) => add(
                "ramchannels",
                Level::Warn,
                trf(
                    "check.ramchannels.same",
                    &[("n", &n(modules)), ("channel", &channel.to_string())],
                ),
            ),
            Layout::Multi(modules, channels) => add(
                "ramchannels",
                Level::Pass,
                trf(
                    "check.ramchannels.multi",
                    &[("n", &n(modules)), ("channels", &n(channels))],
                ),
            ),
        }
    }

    // Windows grows a page file it manages itself as it is needed.
    let auto = ctx.paging_files.as_deref().map(super::fixes::paging_auto);
    let restart = |f: Fix| ctx.restart.contains(&f);
    match (hw.pagefile, hw.ram) {
        (Some(p), Some(r)) => {
            // The engine's driver compiles take 400-600 MB each; with less
            // than 32 GB of memory a small page file ends in "out of memory".
            let small = r < 32 * GIB && p < 8 * GIB;
            let mut value = super::gib(p);
            if auto == Some(true) {
                value.push_str(&format!(" · {}", tr("check.pagefile.auto")));
            }
            if restart(Fix::PageFile) {
                value.push_str(&format!(" · {}", tr("check.restart")));
            }
            let level = if small && auto != Some(true) {
                Level::Warn
            } else if restart(Fix::PageFile) {
                Level::Info
            } else {
                Level::Pass
            };
            add("pagefile", level, value);
            if small && auto == Some(false) {
                fixes.push(("pagefile", Fix::PageFile));
            }
        }
        _ => add("pagefile", Level::Info, unknown()),
    }

    match ctx.free_launcher {
        Some(f) => add(
            "disk",
            if f < 10 * GIB {
                Level::Fail
            } else if f < 30 * GIB {
                Level::Warn
            } else {
                Level::Pass
            },
            super::gib(f),
        ),
        None => add("disk", Level::Info, unknown()),
    }

    match &hw.windows {
        Some(w) => add(
            "windows",
            if w.build < 19041 {
                Level::Fail
            } else {
                Level::Pass
            },
            w.text(),
        ),
        None => add("windows", Level::Info, unknown()),
    }

    // Hardware-accelerated GPU scheduling: what the driver runs now wins
    // over the setting (which holds after a restart). Frame generation
    // wants it; csr offers to turn it on only where it was turned off.
    let (level, value, offer) = match (hw.hags_live, hw.hags) {
        (Some(l), _) if !l.supported => (Level::Info, tr("check.hags.unsupported").into(), false),
        (Some(l), _) if l.enabled => (Level::Pass, "on".into(), false),
        (Some(_), Some(true)) => (Level::Info, format!("off · {}", tr("check.restart")), false),
        (Some(_), _) => (Level::Warn, "off".into(), hw.hags == Some(false)),
        (None, Some(true)) => (Level::Pass, "on".into(), false),
        (None, Some(false)) => (Level::Warn, "off".into(), true),
        (None, None) => (Level::Info, unknown(), false),
    };
    add("hags", level, value);
    if offer {
        fixes.push(("hags", Fix::Hags));
    }

    // Developer Mode lets a program turn the driver's shader cache off: loads get slow.
    add(
        "devmode",
        match hw.developer_mode {
            Some(true) => Level::Warn,
            _ => Level::Pass,
        },
        match hw.developer_mode {
            Some(true) => "on".into(),
            Some(false) => "off".into(),
            None => unknown(),
        },
    );

    // The processor writes the card's memory in place (Resizable BAR /
    // Smart Access Memory): without it the native program runs, slower. Nothing is blocked.
    let name = crate::i18n::tr(super::rebar_name_key(hw.gpu_vendor));
    add(
        "rebar",
        match hw.card_writes {
            Some(true) => Level::Pass,
            Some(false) => Level::Warn,
            None => Level::Info,
        },
        match hw.card_writes {
            Some(true) => format!("{name}: on"),
            Some(false) => format!("{name}: off"),
            None => format!("{name}: ?"),
        },
    );

    match hw.display {
        Some(d) => {
            let mut v = format!("{}x{}", d.width, d.height);
            if let Some(hz) = d.refresh_hz {
                v.push_str(&format!(" @ {hz} Hz"));
            }
            if d.hdr {
                v.push_str(" · HDR");
            }
            add("display", Level::Info, v)
        }
        None => add("display", Level::Info, unknown()),
    }

    // Warned of only: csr never closes them.
    for (id, kind) in [
        ("overlays", super::hooks::Kind::Overlay),
        ("remappers", super::hooks::Kind::Remapper),
    ] {
        let seen = super::hooks::found(&ctx.running, kind);
        add(
            id,
            if seen.is_empty() {
                Level::Pass
            } else {
                Level::Warn
            },
            seen.join(", "),
        );
    }

    add(
        "game",
        if ctx.game_folder_ok {
            Level::Pass
        } else {
            Level::Fail
        },
        String::new(),
    );
    add(
        "engine",
        if ctx.engine_found {
            Level::Pass
        } else {
            Level::Fail
        },
        String::new(),
    );
    for (id, fix) in fixes {
        if let Some(c) = out.iter_mut().find(|c| c.id == id) {
            c.fix = Some(fix);
        }
    }
    out
}

/// The worst level among the checks.
pub fn worst(checks: &[Check]) -> Level {
    checks.iter().map(|c| c.level).max().unwrap_or(Level::Pass)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::system::{Display, GpuVendor, WindowsVersion};

    fn good_pc() -> Hardware {
        Hardware {
            gpu: Some("AMD Radeon RX 6700 XT".into()),
            gpu_vendor: GpuVendor::Amd,
            gpu_family: GpuFamily::Rdna2,
            vram: Some(12 * GIB),
            driver: Some("32.0.1.1".into()),
            cpu: Some("A CPU".into()),
            cores: Some(8),
            threads: Some(16),
            ram: Some(32 * GIB),
            memory: crate::system::memory::Layout::Multi(2, 2),
            pagefile: Some(16 * GIB),
            display: Some(Display {
                width: 1920,
                height: 1080,
                refresh_hz: Some(144),
                hdr: false,
            }),
            windows: Some(WindowsVersion {
                build: 26100,
                ..Default::default()
            }),
            hags: Some(true),
            ..Default::default()
        }
    }

    #[test]
    fn memory_in_one_channel_is_a_warning_and_an_unknown_layout_no_row() {
        use crate::system::memory::Layout;
        let ctx = Context::default();
        let with = |memory| {
            run(
                &Hardware {
                    memory,
                    ..good_pc()
                },
                &ctx,
            )
        };
        assert!(!with(Layout::Unknown).iter().any(|c| c.id == "ramchannels"));
        assert_eq!(level(&with(Layout::Single), "ramchannels"), Level::Warn);
        assert_eq!(
            level(&with(Layout::SameChannel(2, 'A')), "ramchannels"),
            Level::Warn
        );
        assert_eq!(
            level(&with(Layout::Multi(2, 2)), "ramchannels"),
            Level::Pass
        );
    }

    fn level(c: &[Check], id: &str) -> Level {
        c.iter().find(|x| x.id == id).unwrap().level
    }

    #[test]
    fn resizable_bar_off_is_a_warning_by_its_vendors_name() {
        let mut hw = good_pc();
        hw.gpu_vendor = super::super::GpuVendor::Amd;
        hw.card_writes = Some(true);
        assert_eq!(level(&run(&hw, &Context::default()), "rebar"), Level::Pass);
        hw.card_writes = Some(false);
        let c = run(&hw, &Context::default());
        assert_eq!(level(&c, "rebar"), Level::Warn);
        let row = c.iter().find(|x| x.id == "rebar").unwrap();
        assert!(
            row.value.starts_with("Smart Access Memory"),
            "{}",
            row.value
        );
        hw.gpu_vendor = super::super::GpuVendor::Nvidia;
        let c = run(&hw, &Context::default());
        let row = c.iter().find(|x| x.id == "rebar").unwrap();
        assert!(row.value.starts_with("Resizable BAR"), "{}", row.value);
        assert_eq!(
            super::super::rebar_howto_key(super::super::GpuVendor::Nvidia),
            "rebar.howto.nvidia"
        );
        hw.card_writes = None;
        assert_eq!(level(&run(&hw, &Context::default()), "rebar"), Level::Info);
        // The native program's own word after a session.
        let line = "INFO csr_pc::render::card: PC renderer: the card: AMD Radeon RX 6700 XT (RDNA 2), 12272 MiB, driver 32.0; Can { model: 66, binding: 3, tiles: 2, mesh: a, rays: b, barriers: true, in_place: false }";
        assert_eq!(super::super::card_writes_of(line), Some(false));
        assert_eq!(
            super::super::card_writes_of(&line.replace("in_place: false", "in_place: true")),
            Some(true)
        );
        assert_eq!(super::super::card_writes_of("in_place: true"), None);
    }

    #[test]
    fn running_overlays_and_remappers_are_named_and_warned_of() {
        let ctx = Context {
            running: vec![
                "RTSS.exe".into(),
                "DS4Windows.exe".into(),
                "Discord.exe".into(),
            ],
            ..Default::default()
        };
        let c = run(&good_pc(), &ctx);
        let row = |id: &str| c.iter().find(|x| x.id == id).unwrap().clone();
        assert_eq!(row("overlays").level, Level::Warn);
        assert_eq!(
            row("overlays").value,
            "RivaTuner Statistics Server, Discord"
        );
        assert_eq!(row("remappers").value, "DS4Windows");
        let quiet = run(&good_pc(), &Context::default());
        assert_eq!(level(&quiet, "overlays"), Level::Pass);
        assert_eq!(level(&quiet, "remappers"), Level::Pass);
    }

    #[test]
    fn two_cards_check_the_programs_graphics_preference() {
        let mut hw = good_pc();
        let row = |hw: &Hardware, pref| {
            let ctx = Context {
                gpu_pref: pref,
                ..Default::default()
            };
            run(hw, &ctx)
                .into_iter()
                .find(|c| c.id == "gpupref")
                .unwrap()
        };
        // One card: nothing to choose.
        assert_eq!(row(&hw, Some(1)).level, Level::Pass);
        assert_eq!(row(&hw, Some(1)).fix, None);
        hw.cards = crate::system::gpupref::Cards {
            count: 2,
            high: Some("Big card".into()),
            low: Some("Built-in card".into()),
        };
        let low = row(&hw, Some(1));
        assert_eq!(
            (low.level, low.value.as_str()),
            (Level::Warn, "Built-in card")
        );
        assert_eq!(low.fix, Some(Fix::GpuPreference));
        let unset = row(&hw, None);
        assert_eq!(
            (unset.level, unset.fix),
            (Level::Info, Some(Fix::GpuPreference))
        );
        let high = row(&hw, Some(2));
        assert_eq!(
            (high.level, high.value.as_str(), high.fix),
            (Level::Pass, "Big card", None)
        );
    }

    #[test]
    fn a_small_page_file_or_scheduling_turned_off_offer_a_fix() {
        let fix = |c: &[Check], id: &str| c.iter().find(|x| x.id == id).unwrap().fix;
        let mut hw = good_pc();
        hw.ram = Some(16 * GIB);
        hw.pagefile = Some(2 * GIB);
        let set = |files: &[&str], restart: Vec<Fix>| Context {
            paging_files: Some(files.iter().map(|s| s.to_string()).collect()),
            restart,
            ..Default::default()
        };
        let own = run(&hw, &set(&["C:\\pagefile.sys 1024 2048"], vec![]));
        assert_eq!(level(&own, "pagefile"), Level::Warn);
        assert_eq!(fix(&own, "pagefile"), Some(Fix::PageFile));
        // Managed by Windows: it grows as needed.
        let auto = run(&hw, &set(&["?:\\pagefile.sys"], vec![]));
        assert_eq!(
            (level(&auto, "pagefile"), fix(&auto, "pagefile")),
            (Level::Pass, None)
        );
        let after = run(&hw, &set(&["?:\\pagefile.sys"], vec![Fix::PageFile]));
        assert_eq!(level(&after, "pagefile"), Level::Info);
        // Not read: no fix offered.
        assert_eq!(fix(&run(&hw, &Context::default()), "pagefile"), None);

        use crate::system::HagsLive;
        hw.hags = Some(false);
        hw.hags_live = Some(HagsLive {
            supported: true,
            enabled: false,
        });
        let off = run(&hw, &Context::default());
        assert_eq!(
            (level(&off, "hags"), fix(&off, "hags")),
            (Level::Warn, Some(Fix::Hags))
        );
        hw.hags = Some(true);
        let pending = run(&hw, &Context::default());
        assert_eq!(
            (level(&pending, "hags"), fix(&pending, "hags")),
            (Level::Info, None)
        );
        hw.hags_live = Some(HagsLive {
            supported: false,
            enabled: false,
        });
        assert_eq!(fix(&run(&hw, &Context::default()), "hags"), None);
        hw.hags_live = Some(HagsLive {
            supported: true,
            enabled: true,
        });
        assert_eq!(level(&run(&hw, &Context::default()), "hags"), Level::Pass);
        assert!(Fix::PageFile.needs_admin() && Fix::Hags.needs_admin());
    }

    #[test]
    fn nvidia_cards_check_the_shader_heap() {
        use crate::system::nvprofile::{ENOUGH, Heap};
        let mut hw = good_pc();
        let row = |hw: &Hardware, heap: Option<Heap>| {
            let ctx = Context {
                nv_heap: heap,
                ..Default::default()
            };
            run(hw, &ctx).into_iter().find(|c| c.id == "nvheap")
        };
        assert!(row(&hw, Some(Heap::Set(None))).is_none(), "AMD: no row");
        hw.gpu_vendor = crate::system::GpuVendor::Nvidia;
        let default = row(&hw, Some(Heap::Set(None))).unwrap();
        assert_eq!(
            (default.level, default.value.as_str()),
            (Level::Warn, "512 MiB")
        );
        assert_eq!(default.fix, Some(Fix::NvHeap));
        let set = row(&hw, Some(Heap::Set(Some(ENOUGH)))).unwrap();
        assert_eq!(
            (set.level, set.value.as_str(), set.fix),
            (Level::Pass, "1024 MiB", None)
        );
        let unread = row(&hw, Some(Heap::Unread("no driver".into()))).unwrap();
        assert_eq!((unread.level, unread.fix), (Level::Info, None));
    }

    #[test]
    fn developer_mode_is_a_warning() {
        let mut hw = good_pc();
        assert_eq!(
            level(&run(&hw, &Context::default()), "devmode"),
            Level::Pass
        );
        hw.developer_mode = Some(true);
        assert_eq!(
            level(&run(&hw, &Context::default()), "devmode"),
            Level::Warn
        );
    }

    #[test]
    fn a_good_pc_passes() {
        let ctx = Context {
            game_folder_ok: true,
            engine_found: true,
            free_launcher: Some(200 * GIB),
            running: vec!["explorer.exe".into()],
            gpu_pref: None,
            paging_files: Some(vec!["?:\\pagefile.sys".into()]),
            restart: Vec::new(),
            nv_heap: None,
        };
        let c = run(&good_pc(), &ctx);
        // Every row but NVIDIA's shader heap on this AMD card.
        assert_eq!(c.len(), IDS.len() - 1);
        assert!(c.iter().all(|x| IDS.contains(&x.id)));
        assert!(worst(&c) <= Level::Info, "{c:#?}");
        assert_eq!(
            c.iter().find(|x| x.id == "display").unwrap().value,
            "1920x1080 @ 144 Hz"
        );
    }

    #[test]
    fn elevation_small_cards_and_missing_files_are_flagged() {
        let mut hw = good_pc();
        hw.elevated = true;
        hw.vram = Some(6 * GIB);
        hw.threads = Some(6);
        hw.ram = Some(16 * GIB);
        hw.pagefile = Some(2 * GIB);
        hw.gpu_family = GpuFamily::ArcA;
        let c = run(&hw, &Context::default());
        assert_eq!(level(&c, "elevated"), Level::Fail);
        assert_eq!(level(&c, "vram"), Level::Warn);
        assert_eq!(level(&c, "cpu"), Level::Warn);
        assert_eq!(level(&c, "ram"), Level::Pass);
        assert_eq!(level(&c, "pagefile"), Level::Warn);
        assert_eq!(level(&c, "gpu"), Level::Fail);
        assert_eq!(level(&c, "game"), Level::Fail);
        assert_eq!(level(&c, "engine"), Level::Fail);
        assert_eq!(level(&c, "disk"), Level::Info);
        assert_eq!(worst(&c), Level::Fail);
        let low = run(
            &hw,
            &Context {
                free_launcher: Some(5 * GIB),
                ..Default::default()
            },
        );
        assert_eq!(level(&low, "disk"), Level::Fail);
        assert_eq!(c[0].reason_key(), "check.elevated.bad");
    }
}
