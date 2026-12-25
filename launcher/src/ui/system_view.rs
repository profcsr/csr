//! The System page: what csr found on this PC, the checks with their
//! reasons, which engine build runs, and the maintenance tools (collect
//! logs, verify files, clean the cache, folders, hotkeys).

use std::path::PathBuf;

use eframe::egui::{self, Align, Layout, RichText, Vec2};

use super::theme::{self, Tone};
use super::widgets;
use super::{App, Dialog, shell, task::Task};
use crate::config::ENGINE_AUTO;
use crate::fsutil::human_size;
use crate::i18n::{tr, trf};
use crate::system::checks::{Check, Fix, Level};
use crate::system::{CpuTier, Hardware, gib};
use crate::tools::cache::{self, CacheKind};
use crate::tools::hotkeys::HOTKEYS;
use crate::tools::logs;
use crate::tools::verify::{self, Manifest, Status};

/// The i18n key of what a build file is for.
fn build_file_key(name: &str) -> &'static str {
    match name {
        "csr.exe" => "build.f.program",
        "csr_native.dll" => "build.f.library",
        crate::engine::native::PACK => "build.f.pack",
        n if n.starts_with("D3D12") => "build.f.d3d12",
        n if n.starts_with("fsr") => "build.f.fsr",
        n if n.starts_with("xess\\libxess.dll") => "build.f.xess",
        _ => "build.f.xess_fg",
    }
}

/// The text "Copy report" puts on the clipboard (before masking).
pub fn report_text(
    hw: &Hardware,
    checks: &[Check],
    engine: &str,
    crash: Option<&crate::engine::Summary>,
) -> String {
    let mut s = String::from("csr system report\n");
    s.push_str(&format!("csr {}\n", env!("CARGO_PKG_VERSION")));
    s.push_str(&format!("engine: {engine}\n"));
    let opt = |v: Option<String>| v.unwrap_or_else(|| "?".into());
    s.push_str(&format!("gpu: {}\n", opt(hw.gpu_line())));
    s.push_str(&format!(
        "gpu family: {} ({})\n",
        hw.gpu_family.label(),
        hw.gpu_vendor.name()
    ));
    s.push_str(&format!("driver: {}\n", opt(hw.driver.clone())));
    s.push_str(&format!("cpu: {}\n", opt(hw.cpu_line())));
    if let Some((p, e)) = hw.hybrid {
        s.push_str(&format!("hybrid: {p} performance + {e} efficiency cores\n"));
    }
    s.push_str(&format!("cpu tier: {:?}\n", hw.cpu_tier));
    s.push_str(&format!("ram: {}\n", opt(hw.ram.map(gib))));
    s.push_str(&format!("page file: {}\n", opt(hw.pagefile.map(gib))));
    s.push_str(&format!(
        "windows: {}\n",
        opt(hw.windows.as_ref().map(|w| w.text()))
    ));
    if let Some(c) = crash.filter(|c| c.crashed()) {
        let kind = if c.device_removed {
            "gpu device removed"
        } else {
            "engine panic"
        };
        s.push_str(&format!("last crash: {kind}\n"));
        if let Some(line) = &c.crash_line {
            s.push_str(&format!("  {line}\n"));
        }
    }
    s.push_str("checks:\n");
    for c in checks {
        s.push_str(&format!("  {:?} {} {}\n", c.level, c.id, c.value));
    }
    s
}

impl App {
    pub(super) fn poll_tools(&mut self, ctx: &egui::Context) {
        self.poll_deps();
        if let Some(heap) = self.nv_look.poll() {
            crate::tools::launchlog::info("nvidia", &format!("shader heap: {heap:?}"));
            self.nv_heap = Some(heap);
            self.nv_stale = false;
            self.refresh_checks();
        }
        if let Some((fix, result)) = self.admin_fix.poll() {
            self.finish_admin_fix(fix, result);
        }
        if let Some(made) = self.shortcut.poll() {
            match made {
                Ok(file) => self.info(trf("quick.shortcut.done", &[("f", &file)])),
                Err(e) => self.error(trf("err.generic", &[("err", &e)])),
            }
        }
        if let Some(items) = self.cache.scan.poll() {
            self.cache.items = items.into_iter().map(|i| (i, false)).collect();
            self.cache.scanned = true;
        }
        if let Some(result) = self.cache.delete.poll() {
            match result {
                Ok(n) => self.info(trf("tools.cache.deleted", &[("n", &n.to_string())])),
                Err(e) => self.error(trf("err.generic", &[("err", &e.to_string())])),
            }
            self.scan_cache(ctx);
        }
        if let Some(result) = self.verify.task.poll() {
            match result {
                Ok(rows) => {
                    self.verify.rows = Some(rows);
                    self.verify.error = None;
                }
                Err(e) => self.verify.error = Some(e),
            }
        }
    }

    pub(super) fn system_page(&mut self, ui: &mut egui::Ui) {
        widgets::page_title(ui, tr("nav.system"), tr("system.title"), tr("system.sub"));
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S4;
            ui.columns(2, |cols| {
                self.hardware_card(&mut cols[0]);
                self.checks_card(&mut cols[1]);
            });
        });
        ui.add_space(theme::S4);
        self.game_folder_card(ui);
        ui.add_space(theme::S4);
        self.native_card(ui);
        ui.add_space(theme::S4);
        self.deps_card(ui);
        ui.add_space(theme::S4);
        self.logs_card(ui);
        ui.add_space(theme::S4);
        self.verify_card(ui);
        ui.add_space(theme::S4);
        self.cache_card(ui);
        ui.add_space(theme::S4);
        hotkeys_card(ui);
    }

    fn hardware_card(&mut self, ui: &mut egui::Ui) {
        let hw = self.hw();
        let unknown = || tr("pc.unknown").to_string();
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("system.hardware"),
                Some(tr("system.hardware.desc")),
                |_| {},
            );
            widgets::body(ui, |ui| {
                if self.hw.is_none() {
                    ui.add(egui::Spinner::new().color(theme::ACCENT));
                    return;
                }
                let rows: Vec<(&str, String)> = vec![
                    (tr("pc.gpu"), hw.gpu.clone().unwrap_or_else(unknown)),
                    (
                        tr("pc.family"),
                        format!("{} · {}", hw.gpu_vendor.name(), hw.gpu_family.label()),
                    ),
                    (tr("pc.vram"), hw.vram.map(gib).unwrap_or_else(unknown)),
                    (tr("pc.driver"), hw.driver.clone().unwrap_or_else(unknown)),
                    (tr("pc.cpu"), hw.cpu.clone().unwrap_or_else(unknown)),
                    (
                        tr("pc.cores"),
                        match (hw.cores, hw.threads, hw.hybrid) {
                            (Some(c), Some(t), Some((p, e))) => trf(
                                "pc.cores.hybrid",
                                &[
                                    ("c", &c.to_string()),
                                    ("t", &t.to_string()),
                                    ("p", &p.to_string()),
                                    ("e", &e.to_string()),
                                ],
                            ),
                            (Some(c), Some(t), None) => format!("{c} / {t}"),
                            (_, Some(t), _) => t.to_string(),
                            _ => unknown(),
                        },
                    ),
                    (tr("pc.tier"), tr(hw.cpu_tier.label_key()).to_string()),
                    (tr("pc.ram"), hw.ram.map(gib).unwrap_or_else(unknown)),
                    (
                        tr("pc.pagefile"),
                        hw.pagefile.map(gib).unwrap_or_else(unknown),
                    ),
                    (
                        tr("pc.display"),
                        hw.display
                            .map(|d| {
                                let mut s = format!("{}x{}", d.width, d.height);
                                if let Some(hz) = d.refresh_hz {
                                    s.push_str(&format!(" · {hz} Hz"));
                                }
                                if d.hdr {
                                    s.push_str(" · HDR");
                                }
                                s
                            })
                            .unwrap_or_else(unknown),
                    ),
                    (
                        tr("pc.windows"),
                        hw.windows
                            .as_ref()
                            .map(|w| w.text())
                            .unwrap_or_else(unknown),
                    ),
                ];
                for (k, v) in rows {
                    widgets::fact(ui, k, |ui| {
                        ui.add(egui::Label::new(v).truncate());
                    });
                }
                ui.add_space(theme::S1);
                widgets::icon_note(ui, theme::icon::LOCK, tr("system.local_only"));
            });
        });
    }

    fn checks_card(&mut self, ui: &mut egui::Ui) {
        let mut again = false;
        let mut copy = false;
        let mut fix = None;
        let busy_fix = self.running() || self.admin_fix.running();
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("system.checks"),
                Some(tr("system.checks.desc")),
                |ui| {
                    if widgets::icon_button(ui, theme::icon::REFRESH, tr("system.again")).clicked()
                    {
                        again = true;
                    }
                    if widgets::icon_button(ui, theme::icon::COPY, tr("system.copy")).clicked() {
                        copy = true;
                    }
                },
            );
            widgets::body(ui, |ui| {
                for c in &self.checks {
                    let (tone, mark) = match c.level {
                        Level::Pass => (Tone::Good, Some(true)),
                        Level::Info => (Tone::Neutral, None),
                        Level::Warn => (Tone::Warn, Some(false)),
                        Level::Fail => (Tone::Bad, Some(false)),
                    };
                    ui.horizontal_top(|ui| {
                        ui.spacing_mut().item_spacing.x = theme::S3;
                        let c_icon = match mark {
                            Some(true) => theme::icon::CHECK_CIRCLE,
                            Some(false) if c.level == Level::Fail => theme::icon::ERROR,
                            Some(false) => theme::icon::WARNING,
                            None => theme::icon::INFO,
                        };
                        widgets::line_icon(ui, c_icon, theme::ICON, tone.color(), theme::T_BODY);
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.horizontal_wrapped(|ui| {
                                ui.label(
                                    RichText::new(tr(&c.title_key()))
                                        .font(theme::medium(theme::T_BODY)),
                                );
                                if !c.value.is_empty() {
                                    ui.label(RichText::new(&c.value).color(theme::TEXT_2));
                                }
                            });
                            widgets::small_weak(ui, tr(&c.reason_key()));
                            if let Some(f) = c.fix {
                                let label = if f.needs_admin() {
                                    format!("{} ({})", tr(f.key()), tr("fix.admin.short"))
                                } else {
                                    tr(f.key()).to_string()
                                };
                                if widgets::secondary(ui, &label, !busy_fix).clicked() {
                                    fix = Some(f);
                                }
                            }
                        });
                    });
                    ui.add_space(theme::S1);
                }
            });
        });
        if let Some(f) = fix {
            self.dialog = Some(Dialog::Fix(f));
        }
        if again {
            self.nv_stale = true;
            self.refresh_checks();
        }
        if copy {
            let engine = self.engine_path().display().to_string();
            // The last session's crash, from our own log only.
            let crash = std::fs::metadata(self.folders.logs().join("play.log"))
                .ok()
                .map(|_| {
                    let log = self.folders.logs().join("play.log");
                    crate::engine::session::summary_of(&log, &log.with_extension("console.txt"))
                });
            let text = report_text(&self.hw(), &self.checks, &engine, crash.as_ref());
            let scrubbed = logs::scrubber_for(&self.folders, &self.settings.game_dir).scrub(&text);
            ui.ctx().copy_text(scrubbed);
            self.info(tr("system.copied"));
        }
    }

    /// Makes a check's fix, after its question was answered yes.
    pub(super) fn apply_fix(&mut self, fix: Fix, ctx: &egui::Context) {
        use crate::system::fixes::{self, Admin};
        crate::tools::launchlog::info("fix", &format!("{fix:?} asked"));
        let admin = match fix {
            Fix::GpuPreference => {
                let program = self.engine_path();
                match crate::system::gpupref::set_high(&program) {
                    Ok(()) => self.info(tr("fix.gpupref.done")),
                    Err(e) => self.error(trf("err.generic", &[("err", &e.to_string())])),
                }
                return self.refresh_checks();
            }
            Fix::PageFile => {
                // What it was, kept first (Windows' own dialog sets it back).
                let Some(files) = fixes::paging_files() else {
                    return self.error(tr("fix.unread"));
                };
                let stamp = crate::fsutil::Stamp::now();
                let backup = self
                    .folders
                    .backups()
                    .join(format!("pagefile-{}.txt", stamp.file_stamp()));
                let text = fixes::paging_backup_text(&files, &stamp.date());
                if let Err(e) = crate::fsutil::write_atomic(&backup, text.as_bytes(), None) {
                    return self.error(trf("err.generic", &[("err", &e.to_string())]));
                }
                Admin::PageFileAuto
            }
            Fix::Hags => Admin::HagsOn,
            Fix::NvHeap => {
                let program = self.engine_path();
                if !program.is_file() {
                    return self.error(tr("err.native_missing"));
                }
                Admin::NvHeap(program)
            }
        };
        self.admin_fix = Task::start(ctx, move || (fix, fixes::ask(&admin)));
    }

    /// The end of a fix's elevated run.
    fn finish_admin_fix(
        &mut self,
        fix: Fix,
        result: Result<crate::system::fixes::Ended, crate::system::fixes::AskError>,
    ) {
        use crate::system::fixes::{AskError, Ended};
        crate::tools::launchlog::info("fix", &format!("{fix:?}: {result:?}"));
        match result {
            // The program reads its driver profile at its next start.
            Ok(Ended::Done) if fix == Fix::NvHeap => self.info(tr("fix.nvheap.done")),
            Ok(Ended::Done) => {
                if !self.restart.contains(&fix) {
                    self.restart.push(fix);
                }
                self.info(tr("fix.done.restart"));
            }
            Ok(Ended::AlreadySo) => self.info(tr("fix.already")),
            Ok(Ended::NotAdmin) => self.error(tr("fix.not_admin")),
            Ok(Ended::Failed(e)) => self.error(trf("fix.failed", &[("err", &e.to_string())])),
            Err(AskError::Declined) => self.info(tr("fix.declined")),
            Err(AskError::Other(e)) => self.error(trf("err.generic", &[("err", &e)])),
        }
        self.nv_stale = true;
        self.refresh_checks();
    }

    /// The game folder, shown with user and PC names masked.
    pub(super) fn game_folder_card(&mut self, ui: &mut egui::Ui) {
        let dir = self.settings.game_dir.clone();
        let valid = self.settings.game_ready();
        let shown = logs::scrubber_for(&self.folders, "").scrub(&dir);
        let mut change = false;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("game.folder"), Some(tr("game.folder.desc")), |ui| {
                if widgets::secondary_icon(
                    ui,
                    theme::icon::FOLDER_OPEN,
                    tr("game.folder.change"),
                    !self.running(),
                )
                .clicked()
                {
                    change = true;
                }
            });
            widgets::body(ui, |ui| {
                ui.horizontal(|ui| {
                    if valid {
                        widgets::badge_icon(ui, theme::icon::CHECK, tr("setup.found"), Tone::Good);
                    } else {
                        widgets::badge_icon(
                            ui,
                            theme::icon::ERROR,
                            tr("state.needs_game"),
                            Tone::Bad,
                        );
                    }
                    let text = if dir.is_empty() {
                        tr("game.folder.none").to_string()
                    } else {
                        shown
                    };
                    ui.add(
                        egui::Label::new(
                            RichText::new(text)
                                .font(theme::mono(theme::T_SMALL))
                                .color(theme::TEXT_2),
                        )
                        .truncate(),
                    );
                });
            });
        });
        if change && let Some(picked) = rfd::FileDialog::new().pick_folder() {
            self.settings.game_dir = picked.display().to_string();
            self.refresh_checks();
        }
    }

    /// The native program: which file starts (a picked one or the newest in
    /// `bin`), its library, pack and starter, and the library's CPU tier builds.
    fn native_card(&mut self, ui: &mut egui::Ui) {
        let running = self.running() || self.pack.job.is_some();
        let program = self.engine_path();
        let my_tier = self.pc().cpu;
        let auto = self.settings.native_engine_is_auto();
        let library = crate::engine::native::library_target(&program);
        let tier = crate::engine::native::tier_library(&program, my_tier).map(|t| t.1);
        let lib_name = library
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let dir = program
            .parent()
            .map(|p| p.to_path_buf())
            .unwrap_or_default();
        let mut pick = false;
        let mut pick_folder = false;
        let mut set_auto = false;
        let mut home_pick = None;
        let build = crate::engine::native::check_build(&dir);
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("tools.native"),
                Some(tr("tools.native.desc")),
                |ui| {
                    if widgets::secondary_icon(
                        ui,
                        theme::icon::FOLDER_OPEN,
                        tr("build.pick"),
                        !running,
                    )
                    .on_hover_text(tr("build.pick.tip"))
                    .clicked()
                    {
                        pick_folder = true;
                    }
                    if widgets::ghost(ui, tr("tools.engine.pick"), !running).clicked() {
                        pick = true;
                    }
                    if !auto && widgets::ghost(ui, tr("tools.engine.auto"), !running).clicked() {
                        set_auto = true;
                    }
                },
            );
            widgets::body(ui, |ui| {
                let file_fact =
                    |ui: &mut egui::Ui, label: &str, path: &std::path::Path, found: bool| {
                        widgets::fact(ui, label, |ui| {
                            let (icon, key, tone) = if found {
                                (theme::icon::CHECK, "tools.engine.found", Tone::Good)
                            } else {
                                (theme::icon::ERROR, "tools.engine.missing", Tone::Bad)
                            };
                            widgets::badge_icon(ui, icon, tr(key), tone);
                            let name = path
                                .file_name()
                                .map(|n| n.to_string_lossy().into_owned())
                                .unwrap_or_default();
                            ui.label(RichText::new(name).font(theme::mono(theme::T_SMALL)));
                        });
                    };
                file_fact(ui, tr("tools.engine.now"), &program, program.is_file());
                file_fact(
                    ui,
                    tr("tools.native.library"),
                    &library,
                    library.is_file() || tier.is_some(),
                );
                let pack = crate::engine::native::pack(&program);
                file_fact(ui, tr("rpack.file"), &pack, pack.is_file());
                let starter = crate::engine::native::starter(&program);
                file_fact(ui, tr("tools.native.starter"), &starter, starter.is_file());
                widgets::fact(ui, tr("tools.engine.mode"), |ui| {
                    ui.label(if auto {
                        tr("tools.engine.mode_auto")
                    } else {
                        tr("tools.engine.mode_file")
                    });
                });
                widgets::fact(ui, tr("build.folder"), |ui| {
                    ui.add(
                        egui::Label::new(
                            RichText::new(self.shown_path(&build.bin))
                                .font(theme::mono(theme::T_SMALL))
                                .color(theme::TEXT_2),
                        )
                        .truncate(),
                    );
                });
                widgets::fact(ui, tr("pc.tier"), |ui| {
                    ui.label(tr(my_tier.label_key()));
                });
                ui.add_space(theme::S3);
                widgets::eyebrow(ui, tr("build.files"));
                for f in &build.files {
                    let (mark, tone_note) = if f.found {
                        ((theme::icon::CHECK, theme::GOOD), None)
                    } else if f.needed
                        && !(f.name == crate::engine::native::PACK && build.can_make_pack)
                    {
                        (
                            (theme::icon::ERROR, theme::BAD),
                            Some(("build.needed", Tone::Bad)),
                        )
                    } else if f.needed {
                        (
                            (theme::icon::REMOVE, theme::TEXT_3),
                            Some(("build.made_here", Tone::Neutral)),
                        )
                    } else {
                        (
                            (theme::icon::REMOVE, theme::TEXT_3),
                            Some(("build.optional", Tone::Neutral)),
                        )
                    };
                    widgets::list_row(ui, Some(mark), f.name, tr(build_file_key(f.name)), |ui| {
                        if let Some((k, tone)) = tone_note {
                            widgets::badge(ui, tr(k), tone);
                        }
                    });
                }
                ui.add_space(theme::S3);
                widgets::row(ui, tr("datahome.title"), &self.data_home_text(), |ui| {
                    ui.add_enabled_ui(!running, |ui| {
                        let mut h = self.settings.native_data;
                        if widgets::choice(ui, "native_data", &mut h) {
                            home_pick = Some(h);
                        }
                    });
                });
                ui.add_space(theme::S3);
                widgets::eyebrow(ui, tr("tools.native.builds"));
                for t in CpuTier::ALL.iter().rev() {
                    let present = dir.join("cpu").join(t.dir_name()).join(&lib_name).is_file();
                    let runs = *t <= my_tier;
                    let path = format!("cpu\\{}\\{lib_name}", t.dir_name());
                    widgets::list_row(
                        ui,
                        Some(if present {
                            (theme::icon::CHECK, theme::GOOD)
                        } else {
                            (theme::icon::REMOVE, theme::TEXT_3)
                        }),
                        &path,
                        tr(t.label_key()),
                        |ui| {
                            if !runs {
                                widgets::badge(ui, tr("tools.engine.not_this_cpu"), Tone::Neutral);
                            } else if Some(*t) == tier {
                                widgets::badge_icon(
                                    ui,
                                    theme::icon::CHECK,
                                    tr("tools.engine.chosen"),
                                    Tone::Accent,
                                );
                            }
                        },
                    );
                }
                widgets::small_weak(ui, tr("tools.native.builds.desc"));
            });
        });
        if set_auto {
            self.settings.native_engine = ENGINE_AUTO.to_string();
            self.pack.state = None;
        }
        if pick
            && let Some(exe) = rfd::FileDialog::new()
                .add_filter("csr.exe", &["exe"])
                .pick_file()
        {
            self.settings.native_engine = self.folders.portable(&exe);
            self.pack.state = None;
        }
        if pick_folder && let Some(folder) = rfd::FileDialog::new().pick_folder() {
            self.use_build_folder(&folder);
        }
        if let Some(h) = home_pick {
            self.settings.native_data = h;
        }
    }

    /// Takes a build folder (laid out as a build's own: `bin\csr.exe`, its
    /// library, `render.pack`, `D3D12`, `fsr`, `xess`) when it has what play
    /// needs; says what is missing otherwise.
    pub(super) fn use_build_folder(&mut self, folder: &std::path::Path) {
        let check = crate::engine::native::check_build(folder);
        if !check.ok() {
            return self.error(trf("build.bad", &[("files", &check.missing().join(", "))]));
        }
        self.settings.native_engine = self.folders.portable(&check.program());
        self.pack.state = None;
        self.info(trf("build.taken", &[("f", &self.shown_path(&check.bin))]));
    }

    /// Where the native program's data is, in words with the folder.
    fn data_home_text(&self) -> String {
        let folder = self
            .folders
            .data()
            .parent()
            .map(|p| p.display().to_string())
            .unwrap_or_default();
        let shown = logs::scrubber_for(&self.folders, "").scrub(&folder);
        trf(
            match self.settings.native_data {
                crate::config::DataHome::Own => "datahome.own.desc",
                crate::config::DataHome::Launcher => "datahome.launcher.desc",
            },
            &[("f", &shown)],
        )
    }

    fn logs_card(&mut self, ui: &mut egui::Ui) {
        let mut collect = false;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("tools.logs"), Some(tr("tools.logs.desc")), |ui| {
                if widgets::secondary_icon(ui, theme::icon::BUG, tr("tools.logs.run"), true)
                    .clicked()
                {
                    collect = true;
                }
            });
            widgets::body(ui, |ui| {
                ui.horizontal_wrapped(|ui| {
                    for (label, path) in [
                        (tr("tools.folder.logs"), self.folders.logs()),
                        (tr("tools.folder.backups"), self.folders.backups()),
                        (tr("tools.folder.csr"), self.folders.root().to_path_buf()),
                    ] {
                        if widgets::ghost_icon(ui, theme::icon::FOLDER_OPEN, label, path.is_dir())
                            .clicked()
                        {
                            shell::open_path(&path);
                        }
                    }
                });
            });
        });
        if collect {
            let scrubber = logs::scrubber_for(&self.folders, &self.settings.game_dir);
            match logs::collect(&self.folders, &scrubber) {
                Ok(zip) => {
                    let name = zip
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    self.info(trf("tools.logs.done", &[("name", &name)]));
                    if let Some(b) = self.banner.as_mut() {
                        b.reveal = Some(zip);
                    }
                }
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    self.error(tr("tools.logs.none"))
                }
                Err(e) => self.error(trf("err.generic", &[("err", &e.to_string())])),
            }
        }
    }

    pub(super) fn scan_cache(&mut self, ctx: &egui::Context) {
        let folders = self.folders.clone();
        self.cache.scan = Task::start(ctx, move || cache::scan(&folders));
    }

    pub(super) fn delete_cache(&mut self, ctx: &egui::Context, paths: Vec<PathBuf>) {
        let folders = self.folders.clone();
        self.cache.items.clear();
        self.cache.delete = Task::start(ctx, move || cache::delete(&folders, &paths));
    }

    fn cache_card(&mut self, ui: &mut egui::Ui) {
        let busy = self.cache.scan.running() || self.cache.delete.running();
        let running = self.running();
        let mut scan = false;
        let mut delete: Option<(Vec<PathBuf>, bool)> = None;
        widgets::card(ui, |ui| {
            widgets::head(ui, tr("tools.cache"), Some(tr("tools.cache.desc")), |ui| {
                if busy {
                    ui.add(egui::Spinner::new().color(theme::ACCENT));
                } else if widgets::secondary_icon(
                    ui,
                    theme::icon::SEARCH,
                    tr("tools.cache.scan"),
                    true,
                )
                .clicked()
                {
                    scan = true;
                }
            });
            if busy || !self.cache.scanned {
                return;
            }
            widgets::body(ui, |ui| {
                if self.cache.items.is_empty() {
                    widgets::weak(ui, tr("tools.cache.empty"));
                    return;
                }
                for (item, ticked) in &mut self.cache.items {
                    ui.horizontal(|ui| {
                        ui.set_min_height(44.0);
                        ui.add_enabled_ui(!running, |ui| {
                            widgets::switch(ui, ticked, &item.label);
                        });
                        ui.label(RichText::new(&item.label).font(theme::medium(theme::T_BODY)));
                        let (key, tone) = match item.kind {
                            CacheKind::Active => ("cache.active", Tone::Accent),
                            CacheKind::Old => ("cache.old", Tone::Neutral),
                            CacheKind::Unused => ("cache.unused", Tone::Neutral),
                        };
                        widgets::badge(ui, tr(key), tone);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new(human_size(item.size))
                                    .font(theme::medium(theme::T_BODY))
                                    .color(theme::TEXT_2),
                            );
                        });
                    });
                }
                let chosen: Vec<PathBuf> = self
                    .cache
                    .items
                    .iter()
                    .filter(|(_, t)| *t)
                    .map(|(i, _)| i.path.clone())
                    .collect();
                let active = self
                    .cache
                    .items
                    .iter()
                    .any(|(i, t)| *t && i.kind == CacheKind::Active);
                if widgets::danger_icon(
                    ui,
                    theme::icon::DELETE,
                    tr("tools.cache.delete"),
                    Vec2::ZERO,
                    !chosen.is_empty() && !running,
                )
                .clicked()
                {
                    delete = Some((chosen, active));
                }
            });
        });
        let ctx = ui.ctx().clone();
        if scan {
            self.scan_cache(&ctx);
        }
        if let Some((paths, active)) = delete {
            if active {
                self.dialog = Some(Dialog::DeleteActiveCache(paths));
            } else {
                self.delete_cache(&ctx, paths);
            }
        }
    }

    fn verify_card(&mut self, ui: &mut egui::Ui) {
        let busy = self.verify.task.running();
        let mut run = false;
        widgets::card(ui, |ui| {
            widgets::head(
                ui,
                tr("tools.verify"),
                Some(tr("tools.verify.desc")),
                |ui| {
                    if busy {
                        ui.add(egui::Spinner::new().color(theme::ACCENT));
                    } else if widgets::secondary_icon(
                        ui,
                        theme::icon::VERIFIED,
                        tr("tools.verify.run"),
                        true,
                    )
                    .clicked()
                    {
                        run = true;
                    }
                },
            );
            if let Some(e) = &self.verify.error {
                ui.label(
                    RichText::new(trf("tools.verify.manifest_error", &[("err", e)]))
                        .font(theme::regular(theme::T_SMALL))
                        .color(theme::BAD),
                );
            }
            let Some(rows) = &self.verify.rows else {
                return;
            };
            widgets::body(ui, |ui| {
                for r in rows {
                    let (mark, tone, key) = match &r.status {
                        Status::Match => (Some(true), Tone::Good, "verify.match"),
                        Status::Mismatch => (Some(false), Tone::Bad, "verify.mismatch"),
                        Status::Missing => (Some(false), Tone::Bad, "verify.missing"),
                        Status::Unreadable(_) => (Some(false), Tone::Bad, "verify.unreadable"),
                        Status::NotPinned => (None, Tone::Neutral, "verify.not_pinned"),
                        Status::Unlisted => (None, Tone::Neutral, "verify.unlisted"),
                        Status::MadeHere => (None, Tone::Neutral, "verify.made_here"),
                    };
                    ui.horizontal(|ui| {
                        widgets::mark(ui, mark, tone.color());
                        let name = ui.label(&r.name);
                        if let Some(h) = &r.sha256 {
                            name.on_hover_text(format!("SHA-256 {h}"));
                        }
                        widgets::badge(ui, tr(key), tone);
                        if !r.version.is_empty() {
                            ui.label(
                                RichText::new(&r.version)
                                    .font(theme::regular(theme::T_SMALL))
                                    .color(theme::TEXT_3),
                            );
                        }
                        if verify::is_safe_url(&r.url)
                            && widgets::ghost_icon(
                                ui,
                                theme::icon::OPEN_IN_NEW,
                                tr("verify.official"),
                                true,
                            )
                            .on_hover_text(&r.url)
                            .clicked()
                        {
                            shell::open(&r.url);
                        }
                    });
                }
            });
        });
        if run {
            let engine = self.engine_path();
            let manifest_path = self.folders.manifest_file();
            let ctx = ui.ctx().clone();
            self.verify.task = Task::start(&ctx, move || {
                let manifest = Manifest::load(&manifest_path)?;
                // The PC program is the player's own, made here; the shipped tools beside it.
                let dir = engine.parent().map(|p| p.to_path_buf()).unwrap_or_default();
                let extra = [
                    dir.join(crate::engine::native::STARTER),
                    crate::engine::native::tool(&engine),
                    dir.join(crate::engine::native::PACKER),
                ];
                Ok(verify::verify_native(&engine, &extra, &manifest))
            });
        }
    }
}

fn hotkeys_card(ui: &mut egui::Ui) {
    widgets::card(ui, |ui| {
        widgets::head(
            ui,
            tr("tools.hotkeys"),
            Some(tr("tools.hotkeys.desc")),
            |_| {},
        );
        widgets::body(ui, |ui| {
            egui::Grid::new("hotkeys")
                .num_columns(2)
                .spacing([theme::S4, theme::S3])
                .show(ui, |ui| {
                    for (key, what) in HOTKEYS {
                        widgets::keycap(ui, key);
                        ui.label(RichText::new(tr(what)).color(theme::TEXT_2));
                        ui.end_row();
                    }
                });
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_copied_report_is_masked() {
        let hw = Hardware {
            gpu: Some("Card".into()),
            cpu: Some("Chip".into()),
            ..Default::default()
        };
        let text = report_text(&hw, &[], "Q:\\Users\\Jane.Doe\\csr\\bin\\csr.exe", None);
        let mut s = logs::Scrubber::default();
        s.add("Jane.Doe", "<user>");
        let out = s.scrub(&text);
        assert!(out.contains("gpu: Card"));
        assert!(!out.contains("Jane"), "{out}");
        // Even a name the scrubber was not told about is masked in a
        // `\Users\<name>` path.
        let other = logs::Scrubber::default().scrub("C:\\Users\\Someone\\x");
        assert_eq!(other, "C:\\Users\\<user>\\x");
    }

    #[test]
    fn the_report_has_the_last_crash_and_masks_its_paths() {
        let hw = Hardware::default();
        let sum = crate::engine::Summary {
            device_removed: true,
            crash_line: Some("larp_gpu: Device removed at C:\\Users\\Jane.Doe\\x.rs".into()),
            ..Default::default()
        };
        let text = report_text(&hw, &[], "csr.exe", Some(&sum));
        let out = logs::Scrubber::default().scrub(&text);
        assert!(out.contains("last crash: gpu device removed"), "{out}");
        assert!(out.contains("Device removed at"), "{out}");
        assert!(!out.contains("Jane"), "{out}");
        // A clean session adds nothing.
        let clean = report_text(&hw, &[], "csr.exe", Some(&Default::default()));
        assert!(!clean.contains("last crash"));
    }
}
