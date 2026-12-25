//! The window: a slim navigation rail on the left and one page at a time,
//! a first-run setup, and everything about a running engine (play, shader
//! preparation, the two test runs).
//!
//! Light by design: native egui, no browser engine. The window repaints on
//! input, and while the engine runs a few times a second; otherwise it
//! sleeps.

mod about_view;
mod achievements_view;
mod console_view;
mod deps_view;
mod donate;
mod gallery;
mod graphics_view;
mod keys_view;
mod options_view;
mod pack_view;
mod play;
mod profile_view;
mod quick;
mod saves_view;
mod setup;
mod shaders_view;
mod share_view;
mod shell;
mod shots;
mod suggest_view;
mod system_view;
mod task;
mod test_view;
mod theme;
mod widgets;

use std::path::PathBuf;
use std::time::{Duration, Instant};

use eframe::egui::{self, Align, Layout, Margin, RichText, Vec2};

use crate::bench::{console_test, history};
use crate::config::graphics;
use crate::config::presets::{self, Preset};
use crate::config::{self, Settings};
use crate::engine::frametimes::{self, Score};
use crate::engine::ini::IniDoc;
use crate::engine::{self, Event, LaunchPlan, Mode, Pc, Session, Summary};
use crate::i18n::{self, tr, trf};
use crate::paths::Layout as Folders;
use crate::system::{self, Hardware, checks};
use crate::tools::cache::CacheItem;
use crate::tools::verify::Row;
use task::Task;
use theme::Tone;

/// Starts the launcher window (one per launcher folder).
/// DLLs the launcher loads by name come from Windows' own folder only: a
/// `winmm.dll`, `dxgi.dll` or `opengl32.dll` a mod left beside csr.exe is
/// never loaded into it (the program it starts keeps the normal search).
/// The exe's own imports get the same rule from `build.rs`.
fn system_dlls_only() {
    #[cfg(windows)]
    // SAFETY: a documented call with a documented flag, before any thread.
    unsafe {
        use windows::Win32::System::LibraryLoader::{
            LOAD_LIBRARY_SEARCH_SYSTEM32, SetDefaultDllDirectories,
        };
        let _ = SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32);
    }
}

pub fn run() -> eframe::Result {
    system_dlls_only();
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The elevated run of one fix (see `system::fixes`): that, and nothing else.
    if let Some(fix) = system::fixes::parse(&args) {
        let code = match fix {
            Ok(f) => system::fixes::run(&f).code(),
            Err(()) => 1,
        };
        std::process::exit(code);
    }
    let flags = shots::Flags::parse(&args);
    if let Some(path) = flags.shot.clone() {
        // Review screenshots: off screen, no window and no lock.
        let size = flags
            .size
            .map_or(Vec2::new(1080.0, 760.0), |(w, h)| Vec2::new(w, h));
        if let Err(e) = run_headless(&path, flags.scale.unwrap_or(1.0), size, args) {
            eprintln!("screenshot {}: {e}", path.display());
        }
        return Ok(());
    }
    let root = Folders::discover();
    let Some(_lock) = shell::single_instance(root.root()) else {
        shell::message_box(
            "csr",
            "csr is already open from this folder. Switch to its window instead.",
        );
        return Ok(());
    };
    crate::tools::launchlog::init();
    // Quick play (the desktop shortcut): the window only when there is something to see.
    let quick = match quick::parse(&args) {
        Some(player) => match quick::play(player) {
            None => return Ok(()),
            Some(app) => Some(app),
        },
        None => None,
    };
    let (min_w, min_h) = config::WindowPlace::MIN;
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("csr")
        .with_app_id("csr")
        .with_inner_size([1080.0, 760.0])
        .with_min_inner_size([min_w as f32, min_h as f32])
        .with_icon(theme::icon());
    // `--offscreen` (developers: measuring memory and CPU): the real window,
    // placed off every screen, out of the taskbar and never activated.
    let offscreen = args.iter().any(|a| a == "--offscreen");
    let layout_debug = args.iter().any(|a| a == "--layout-debug");
    // Where the window was last, while a screen is still there.
    let place = config::load(&root.config_file())
        .window
        .filter(shell::on_a_screen);
    if offscreen {
        viewport = viewport
            .with_position([-32000.0, -32000.0])
            .with_taskbar(false)
            .with_active(false);
    } else if let Some(p) = place {
        viewport = viewport
            .with_position([p.x as f32, p.y as f32])
            .with_inner_size([p.w as f32, p.h as f32])
            .with_maximized(p.maximized);
    }
    let options = eframe::NativeOptions {
        viewport,
        centered: !offscreen && place.is_none(),
        ..Default::default()
    };
    eframe::run_native(
        "csr",
        options,
        Box::new(|cc| {
            theme::install_fonts(&cc.egui_ctx);
            theme::install_style(&cc.egui_ctx);
            theme::set_layout_debug(&cc.egui_ctx, layout_debug);
            let mut app = match quick {
                Some(mut app) => {
                    app.adopt(&cc.egui_ctx);
                    app
                }
                None => {
                    let mut app = App::new(&cc.egui_ctx);
                    app.apply_dev_args(args.into_iter());
                    app
                }
            };
            app.keep_place = !offscreen;
            Ok(Box::new(app))
        }),
    )
}

/// Renders the window's content off screen at `size` points (times
/// `scale` in pixels) and saves it as PNGs, one per screenful of the page.
/// No window, no GPU; time is simulated at 60 frames a second.
fn run_headless(
    path: &std::path::Path,
    scale: f32,
    size: Vec2,
    args: Vec<String>,
) -> std::io::Result<()> {
    let ctx = egui::Context::default();
    theme::install_fonts(&ctx);
    theme::install_style(&ctx);
    theme::set_layout_debug(&ctx, args.iter().any(|a| a == "--layout-debug"));
    let mut app = App::new(&ctx);
    app.apply_dev_args(args.into_iter());
    let (w, h) = (
        (size.x * scale).round() as usize,
        (size.y * scale).round() as usize,
    );
    let mut raster = shots::Raster::default();
    let mut time = 0.0f64;
    let mut settled = 0u32;
    let mut part = 1u32;
    let mut offset = 0.0f32;
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
            time: Some(time),
            predicted_dt: 1.0 / 60.0,
            focused: true,
            ..Default::default()
        };
        if let Some(vp) = input.viewports.get_mut(&input.viewport_id) {
            vp.native_pixels_per_point = Some(scale);
            vp.inner_rect = input.screen_rect;
        } else {
            input.viewports.insert(
                input.viewport_id,
                egui::ViewportInfo {
                    native_pixels_per_point: Some(scale),
                    inner_rect: input.screen_rect,
                    ..Default::default()
                },
            );
        }
        let mut out = ctx.run_ui(input, |ui| app.draw(ui));
        raster.update(&out.textures_delta);
        out.textures_delta.clear();
        time += 1.0 / 60.0;
        let ready = app.hw.is_some() && !app.last_session.running();
        if !ready {
            if Instant::now() > deadline {
                return Err(std::io::Error::other("the page never finished loading"));
            }
            std::thread::sleep(Duration::from_millis(15));
            continue;
        }
        settled += 1;
        if settled < shots::SETTLE_FRAMES {
            continue;
        }
        let prims = ctx.tessellate(out.shapes, out.pixels_per_point);
        let pixels = raster.draw(&prims, out.pixels_per_point, w, h, theme::BG);
        shots::write_png(&shots::part_path(path, part), w, h, &pixels)?;
        let page = app.page_size;
        if page.content > offset + page.view + 1.0 && part < shots::MAX_PARTS {
            part += 1;
            offset += (page.view - 48.0).max(100.0);
            app.shot_scroll = Some(offset);
            settled = shots::SETTLE_FRAMES - 3;
        } else {
            return Ok(());
        }
    }
}

/// Shows an error when the window itself cannot open.
pub fn fatal(message: &str) {
    shell::message_box(
        "csr",
        &format!("csr could not open its window.\n\n{message}"),
    );
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    Play,
    Options,
    Graphics,
    Test,
    Shaders,
    Saves,
    Achievements,
    System,
    Console,
    About,
}

impl Page {
    const ALL: [Page; 10] = [
        Page::Play,
        Page::Options,
        Page::Graphics,
        Page::Test,
        Page::Shaders,
        Page::Saves,
        Page::Achievements,
        Page::System,
        Page::Console,
        Page::About,
    ];
    fn key(self) -> &'static str {
        match self {
            Page::Play => "nav.play",
            Page::Options => "nav.options",
            Page::Graphics => "nav.graphics",
            Page::Test => "nav.test",
            Page::Shaders => "nav.shaders",
            Page::Saves => "nav.saves",
            Page::Achievements => "nav.achievements",
            Page::System => "nav.system",
            Page::Console => "nav.console",
            Page::About => "nav.about",
        }
    }
    fn icon(self) -> char {
        use theme::icon;
        match self {
            Page::Play => icon::PLAY_CIRCLE,
            Page::Options => icon::TUNE,
            Page::Graphics => icon::DISPLAY,
            Page::Test => icon::SPEED,
            Page::Shaders => icon::SHADERS,
            Page::Saves => icon::SAVE,
            Page::Achievements => icon::VERIFIED,
            Page::System => icon::MEMORY,
            Page::Console => icon::TERMINAL,
            Page::About => icon::INFO,
        }
    }
    fn arg(self) -> &'static str {
        match self {
            Page::Play => "play",
            Page::Options => "options",
            Page::Graphics => "graphics",
            Page::Test => "test",
            Page::Shaders => "shaders",
            Page::Saves => "saves",
            Page::Achievements => "achievements",
            Page::System => "system",
            Page::Console => "console",
            Page::About => "about",
        }
    }
}

/// A short message at the top of the page.
struct Banner {
    text: String,
    error: bool,
    at: Instant,
    /// A file to show in Explorer from the banner.
    reveal: Option<PathBuf>,
}

/// The state before the last preset, trim or reset: the options and
/// console as they were, and whether `settings.ini` changed (its
/// `.csr-backup` then holds the file before it).
struct Undo {
    options: std::collections::BTreeSet<&'static str>,
    choices: std::collections::BTreeMap<&'static str, &'static str>,
    console: config::Console,
    /// "My profile": used, and its fields.
    profile: (bool, config::profile::Profile),
    file: bool,
}

/// A question that blocks the rest of the window until answered.
enum Dialog {
    StopEngine,
    BackupFailed {
        error: String,
        mode: Mode,
    },
    ReplaceSaves {
        source: PathBuf,
        restore: bool,
    },
    DeleteActiveCache(Vec<PathBuf>),
    /// A preset's changes and the reasons, before they are applied.
    ApplyPreset(Preset, presets::Plan),
    /// A check's fix: what it changes, before it is made.
    Fix(checks::Fix),
}

/// What the running engine is for.
enum Run {
    Play,
    /// A play session with one console's own settings (this run only).
    ConsoleTest {
        console: config::Console,
    },
    Prepare,
}

/// What the last engine run left behind.
struct Report {
    mode: Mode,
    duration: Duration,
    exit: Option<i32>,
    stopped: bool,
    summary: Summary,
    /// Scored from the frame-time file, when there is one.
    frames: Option<Score>,
    log: PathBuf,
}

struct CacheView {
    scan: Task<Vec<CacheItem>>,
    delete: Task<std::io::Result<usize>>,
    items: Vec<(CacheItem, bool)>,
    scanned: bool,
}

struct VerifyView {
    task: Task<Result<Vec<Row>, String>>,
    rows: Option<Vec<Row>>,
    error: Option<String>,
}

pub struct App {
    folders: Folders,
    settings: Settings,
    saved: Settings,
    page: Page,
    setup: Option<setup::Setup>,
    hardware: Task<Hardware>,
    hw: Option<Hardware>,
    checks: Vec<checks::Check>,
    session: Option<Session>,
    run: Option<Run>,
    stop_requested: bool,
    /// G6 of the running session: it started on the declared preset with no
    /// picture-changing option.
    start_preset: bool,
    /// Play asked for while shaders were not prepared for this engine and these options: the
    /// shaders are prepared first, and this mode starts when that has finished.
    play_after_prepare: Option<Mode>,
    /// The engine's note asking for a safe start (see `engine::safenote`).
    safe_note: Option<engine::safenote::Note>,
    report: Option<Report>,
    last_session: Task<Option<Report>>,
    banner: Option<Banner>,
    dialog: Option<Dialog>,
    cache: CacheView,
    verify: VerifyView,
    /// The runtimes the program loads (System page, Get dependencies).
    deps: deps_view::DepsView,
    /// The native program's render pack: its state and its making.
    pack: pack_view::PackView,
    /// The SDL pad mapping being typed on the Options page (`None`: the profile's).
    sdl_map: Option<String>,
    /// The engine's `settings.ini`, as last read.
    ini: IniDoc,
    console: console_view::ConsoleView,
    history: history::History,
    /// Time played, per player profile (`csr-playtime.ini`).
    playtime: crate::tools::playtime::Playtime,
    /// Option tiers folded open on the Options page.
    open_base: bool,
    /// The Game quality (advanced) group is open on the Graphics page.
    open_quality: bool,
    /// "My profile" shows its fields under "More fields" too.
    profile_more: bool,
    /// What the last preset, trim or reset changed, to undo it.
    undo: Option<Undo>,
    /// "Show all" of the suggestions is open.
    suggest_all: bool,
    /// The search boxes of the Options and Graphics pages.
    options_search: String,
    share_input: String,
    share_preview: Option<Result<crate::config::share::Preview, crate::config::share::ShareError>>,
    /// The Options page shows its advanced rows.
    show_advanced: bool,
    gfx_search: String,
    /// The page scroll a screenshot run asks for (`--shot`).
    shot_scroll: Option<f32>,
    /// The page's scroll area, as last laid out.
    page_size: shots::PageSize,
    /// The widget gallery (`--page gallery`, developers only).
    gallery: Option<gallery::Gallery>,
    /// The page on screen and when it opened (it fades in).
    shown_page: Page,
    page_at: Instant,
    /// The window's place is kept in `csr.ini` (not in screenshots or off screen).
    keep_place: bool,
    /// The place last seen and since when, kept once it is still for a moment.
    place_seen: Option<(config::WindowPlace, Instant)>,
    /// The window took over from a quick play: jobs it started woke no
    /// window, so it looks twice a second.
    wake: bool,
    /// The desktop shortcut being made.
    shortcut: Task<Result<String, String>>,
    /// A fix's elevated run, while Windows asks and it runs.
    admin_fix: Task<(
        checks::Fix,
        Result<system::fixes::Ended, system::fixes::AskError>,
    )>,
    /// Fixes made since csr started: they hold after Windows restarts.
    restart: Vec<checks::Fix>,
    /// NVIDIA's shader heap for the program, as last read; its read, and
    /// whether it is to be read again.
    nv_heap: Option<system::nvprofile::Heap>,
    nv_look: Task<system::nvprofile::Heap>,
    nv_stale: bool,
    /// Options > Keyboard and mouse keys (`bindings.ini`).
    keys: keys_view::KeysView,
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        let root = Folders::discover();
        let settings = config::load(&root.config_file());
        // The native program's data in its own home (the default) or here.
        let folders = root.with_home(engine::native::home_for(&settings));
        // English only for the first release; the other texts stay for later.
        i18n::set_lang(i18n::Lang::En);
        let setup = (!settings.setup_done).then(setup::Setup::default);
        let logs = folders.logs();
        let safe_note = engine::safenote::read(&logs);
        let history = history::History::load(&logs.join("csr-tests.json"));
        let playtime = crate::tools::playtime::Playtime::load(
            &folders.root().join(crate::tools::playtime::FILE),
        );
        let mut app = Self {
            hardware: Task::start(ctx, Hardware::detect),
            hw: None,
            checks: Vec::new(),
            saved: settings.clone(),
            settings,
            ini: IniDoc::default(),
            console: console_view::ConsoleView::new(),
            history,
            playtime,
            folders,
            page: Page::Play,
            setup,
            session: None,
            run: None,
            stop_requested: false,
            start_preset: true,
            play_after_prepare: None,
            safe_note,
            report: None,
            last_session: Task::start(ctx, move || last_session(&logs)),
            banner: None,
            dialog: None,
            cache: CacheView {
                scan: Task::idle(),
                delete: Task::idle(),
                items: Vec::new(),
                scanned: false,
            },
            deps: deps_view::DepsView::default(),
            verify: VerifyView {
                task: Task::idle(),
                rows: None,
                error: None,
            },
            pack: pack_view::PackView::new(ctx),
            sdl_map: None,
            open_base: false,
            open_quality: false,
            profile_more: false,
            undo: None,
            suggest_all: false,
            options_search: String::new(),
            share_input: String::new(),
            share_preview: None,
            show_advanced: false,
            gfx_search: String::new(),
            shot_scroll: None,
            page_size: shots::PageSize::default(),
            gallery: None,
            shown_page: Page::Play,
            // Already shown: the first page does not fade in.
            page_at: Instant::now()
                .checked_sub(Duration::from_secs(1))
                .unwrap_or_else(Instant::now),
            keep_place: false,
            place_seen: None,
            wake: false,
            shortcut: Task::idle(),
            admin_fix: Task::idle(),
            restart: Vec::new(),
            nv_heap: None,
            nv_look: Task::idle(),
            nv_stale: true,
            keys: keys_view::KeysView::default(),
        };
        // A test run that did not finish left the player's settings aside: put them back.
        let _ = console_test::restore(&app.settings_ini());
        app.reload_ini();
        crate::tools::launchlog::build(&app.engine_path());
        app
    }

    /// Developer flags for reviewing the window: `--page <name>` (play,
    /// options, graphics, test, shaders, saves, system, console, about),
    /// `--report` (the summary of the existing `logs\play.log`), `--setup
    /// <1-3>` (a first-run step), `--dialog <preset|stop>` (a question, as
    /// shown; nothing happens unless it is answered), and `--shot` /
    /// `--scale` (see `shots.rs`). Unknown arguments are ignored.
    fn apply_dev_args(&mut self, args: impl Iterator<Item = String>) {
        let args: Vec<String> = args.collect();
        if args.iter().any(|a| a == "--report") {
            self.report = last_session(&self.folders.logs());
        }
        for pair in args.windows(2) {
            match pair[0].as_str() {
                "--page" => {
                    if let Some(p) = Page::ALL.iter().find(|p| p.arg() == pair[1]) {
                        self.page = *p;
                        self.setup = None;
                    } else if pair[1] == "gallery" {
                        self.gallery = Some(gallery::Gallery::default());
                        self.setup = None;
                    }
                }
                "--setup" => {
                    if let Ok(n @ 1..=3) = pair[1].parse::<u8>() {
                        self.setup = Some(setup::Setup::at(n - 1));
                    }
                }
                "--dialog" => match pair[1].as_str() {
                    "preset" => {
                        let plan = presets::plan(Preset::Recommended, &self.hw(), &self.ini);
                        self.dialog = Some(Dialog::ApplyPreset(Preset::Recommended, plan));
                    }
                    "stop" => self.dialog = Some(Dialog::StopEngine),
                    _ => {}
                },
                _ => {}
            }
        }
        self.shown_page = self.page;
        if self.page == Page::Console {
            self.console.open(&self.folders, None);
        }
    }

    fn info(&mut self, text: impl Into<String>) {
        let text = text.into();
        crate::tools::launchlog::info("notice", &text);
        self.banner = Some(Banner {
            text,
            error: false,
            at: Instant::now(),
            reveal: None,
        });
    }

    fn error(&mut self, text: impl Into<String>) {
        let text = text.into();
        crate::tools::launchlog::warn("notice", &text);
        self.banner = Some(Banner {
            text,
            error: true,
            at: Instant::now(),
            reveal: None,
        });
    }

    fn running(&self) -> bool {
        self.session.is_some()
    }

    /// `path` as shown: under the launcher folder, relative to it.
    fn shown_path(&self, path: &std::path::Path) -> String {
        path.strip_prefix(self.folders.root())
            .unwrap_or(path)
            .display()
            .to_string()
    }

    fn settings_ini(&self) -> PathBuf {
        self.folders
            .title_data(&self.settings.game_folder())
            .join("settings.ini")
    }

    /// The saves that play: the chosen player profile's.
    fn saves_dir(&self) -> PathBuf {
        self.folders
            .saves_of(&self.settings.game_folder(), self.settings.player_id())
    }

    /// The pre-launch backup: the player profile's saves and storage.
    fn auto_backup(&self) -> Result<Option<PathBuf>, crate::saves::SaveError> {
        let player = self
            .folders
            .player_data(&self.settings.game_folder(), self.settings.player_id());
        crate::saves::backup_auto_player(&player, &self.folders.backups())
    }

    fn reload_ini(&mut self) {
        self.ini = IniDoc::load(&self.settings_ini()).unwrap_or_default();
    }

    /// The native program's menu file (`menu_style.ini`).
    fn menu_ini(&self) -> PathBuf {
        self.folders
            .title_data(&self.settings.game_folder())
            .join(engine::native::MENU_FILE)
    }

    /// Follows the settings: the program's data home. Called each frame
    /// (cheap when nothing changed).
    fn sync_folders(&mut self) {
        let home = engine::native::home_for(&self.settings);
        if self.folders.home() != home.as_deref() {
            self.folders = self.folders.clone().with_home(home);
            self.reload_ini();
            self.read_safe_note();
        }
    }

    /// Writes what a start takes from the launcher into the program's own
    /// files (the profile's menu rows, the skipped intro), never as
    /// variables, so its menu can still change them.
    fn write_start_rows(&mut self, safe: bool) -> bool {
        let menu = IniDoc::load(&self.menu_ini()).unwrap_or_default();
        let rows = engine::native::start_rows(&self.settings, safe, &self.ini, &menu);
        if rows.is_empty() {
            return true;
        }
        let dir = self.folders.title_data(&self.settings.game_folder());
        match engine::native::write_rows(&dir, &rows) {
            Ok(_) => {
                self.reload_ini();
                true
            }
            Err(e) => {
                self.error(trf("err.settings_save", &[("err", &e.to_string())]));
                false
            }
        }
    }

    /// The hardware, once detected (defaults meanwhile).
    fn hw(&self) -> Hardware {
        self.hw.clone().unwrap_or_default()
    }

    fn pc(&self) -> Pc {
        Pc {
            cpu: self
                .hw
                .as_ref()
                .map(|h| h.cpu_tier)
                .unwrap_or_else(|| system::CpuFeatures::detect().tier()),
            elevated: system::is_elevated(),
        }
    }

    /// The program that starts (`bin\csr.exe`, or the one chosen).
    fn engine_path(&self) -> PathBuf {
        engine::native::program(&self.settings, &self.folders)
    }

    fn shader_key(&self) -> String {
        self.shader_key_of(&self.settings)
    }

    fn shader_key_of(&self, settings: &Settings) -> String {
        engine::env::hash_parts(&self.key_parts_of(settings))
    }

    fn key_parts(&self) -> engine::env::KeyParts {
        self.key_parts_of(&self.settings)
    }

    /// What decides the prepared pipelines' identity for `settings`, with
    /// the driver.
    fn key_parts_of(&self, settings: &Settings) -> engine::env::KeyParts {
        let program = engine::native::program(settings, &self.folders);
        let parts = engine::env::key_parts(settings, &program, self.pc().cpu);
        let driver = self.hw.as_ref().and_then(|h| h.driver.as_deref());
        engine::env::with_driver(parts, driver)
    }

    /// Why the shaders must be prepared again, in plain words.
    fn shaders_why_text(&self) -> String {
        let why = engine::env::why_changed(
            &self.settings.shaders_parts,
            !self.settings.shaders_key.is_empty(),
            &self.key_parts(),
        );
        why_text(&why)
    }

    /// Shaders were prepared for exactly this program and these options, and
    /// `bin\prepared.id` says what its files are now, with no lost device or
    /// driver cache since (see `engine::prepared`).
    fn shaders_ready(&self) -> bool {
        self.prepare_decision().ready
    }

    /// The one place that decides whether shaders must be prepared before
    /// play, with the stored and needed keys and the reason (for the log).
    pub(super) fn prepare_decision(&self) -> engine::prepared::Decision {
        let needed = self.shader_key();
        let exact = !self.settings.shaders_key.is_empty() && self.settings.shaders_key == needed;
        let now = self.key_parts();
        let why = if exact {
            Vec::new()
        } else {
            engine::env::why_changed(
                &self.settings.shaders_parts,
                !self.settings.shaders_key.is_empty(),
                &now,
            )
        };
        let keyed_now = now
            .items
            .iter()
            .any(|i| !i.starts_with("renderer=") && !i.starts_with("driver="));
        engine::prepared::decide_native(self.pack.prep.as_ref(), exact, &why, keyed_now)
    }

    /// A safe start runs another shader-keyed option set than a normal start.
    fn safe_set_differs(&self) -> bool {
        self.shader_key_of(&self.settings.without_risky()) != self.shader_key()
    }

    fn read_safe_note(&mut self) {
        self.safe_note = engine::safenote::read(&self.folders.logs());
    }

    fn clear_safe_note(&mut self) {
        engine::safenote::clear(&self.folders.logs());
        self.safe_note = None;
    }

    /// Shaders were prepared for exactly the options a safe start uses.
    fn safe_start_ready(&self) -> bool {
        let s = self.settings.without_risky();
        !self.settings.shaders_key.is_empty() && self.settings.shaders_key == self.shader_key_of(&s)
    }

    fn refresh_checks(&mut self) {
        let hw = self.hw();
        let ctx = checks::Context {
            game_folder_ok: self.settings.game_ready(),
            engine_found: self.engine_path().is_file(),
            free_launcher: system::free_space(self.folders.root()),
            running: system::hooks::running(),
            gpu_pref: system::gpupref::read(&self.engine_path()),
            paging_files: system::fixes::paging_files(),
            restart: self.restart.clone(),
            nv_heap: self.nv_heap.clone(),
        };
        self.checks = checks::run(&hw, &ctx);
        // NVIDIA's driver settings are read off the window's thread.
        if hw.gpu_vendor == system::GpuVendor::Nvidia && self.nv_stale && !self.nv_look.running() {
            let program = self.engine_path();
            self.nv_look = Task::start(&self.pack.ctx, move || system::nvprofile::read(&program));
        }
    }

    /// Writes `csr.ini` whenever the settings changed.
    fn persist(&mut self) {
        if self.settings != self.saved {
            match config::save(&self.folders.config_file(), &self.settings) {
                Ok(()) => self.saved = self.settings.clone(),
                Err(e) => {
                    // Try again only after the next change.
                    self.saved = self.settings.clone();
                    self.error(trf("err.settings_save", &[("err", &e.to_string())]));
                }
            }
        }
    }

    /// Changes keys of the engine's `settings.ini` (backup, atomic write).
    fn write_ini(&mut self, changes: &[(&str, &str, &str)]) {
        if self.running() {
            return self.error(tr("gfx.locked"));
        }
        match crate::engine::ini::apply(&self.settings_ini(), changes) {
            // The backup now holds the file before this change, not before the preset.
            Ok(true) => self.undo = None,
            Ok(false) => {}
            Err(e) => self.error(trf("err.settings_save", &[("err", &e.to_string())])),
        }
        self.reload_ini();
    }

    /// Changes `settings.ini` keys (and the console) so that one Undo puts
    /// them back: a VRAM trim, Reset to native.
    fn write_undoable(
        &mut self,
        changes: &[(&str, &str, &str)],
        console: Option<config::Console>,
        done: &str,
    ) -> bool {
        if self.running() {
            self.error(tr("gfx.locked"));
            return false;
        }
        let before = Undo {
            options: self.settings.options.clone(),
            choices: self.settings.choices.clone(),
            console: self.settings.console,
            profile: (self.settings.profile_on, self.settings.profile.clone()),
            file: false,
        };
        match crate::engine::ini::apply(&self.settings_ini(), changes) {
            Ok(file) => {
                if let Some(c) = console {
                    self.settings.console = c;
                }
                self.undo = Some(Undo { file, ..before });
                self.info(done.to_string());
                self.reload_ini();
                return true;
            }
            Err(e) => self.error(trf("err.settings_save", &[("err", &e.to_string())])),
        }
        self.reload_ini();
        false
    }

    /// Puts back what the last preset, trim or reset changed: the options
    /// and console, and `settings.ini` from its backup.
    fn undo_last(&mut self) {
        if self.running() {
            return self.error(tr("gfx.locked"));
        }
        let Some(u) = self.undo.take() else {
            return;
        };
        if u.file {
            let ini = self.settings_ini();
            let backup = crate::engine::ini::backup_path(&ini);
            let restored = std::fs::read(&backup)
                .and_then(|bytes| crate::fsutil::write_atomic(&ini, &bytes, Some(&backup)));
            if let Err(e) = restored {
                self.reload_ini();
                return self.error(trf("err.settings_save", &[("err", &e.to_string())]));
            }
        }
        self.settings.options = u.options;
        self.settings.choices = u.choices;
        self.settings.console = u.console;
        (self.settings.profile_on, self.settings.profile) = u.profile;
        self.reload_ini();
        self.info(tr("undo.done"));
    }

    /// Starts the engine to play or prepare shaders (after the save
    /// backup, for play).
    fn start(&mut self, mode: Mode) {
        if self.running() {
            return;
        }
        crate::tools::launchlog::build(&self.engine_path());
        // The player's own OptiScaler beside the program as its option (the
        // F10 row) asks, before the check for DLLs that are not csr's.
        if let Some(bin) = self.engine_path().parent() {
            let step = engine::env::arrange_optiscaler(bin, self.settings.is_on("optiscaler"));
            if let Some(line) = step.line() {
                crate::tools::launchlog::info("start", &line);
            }
        }
        if let Err(e) = engine::plan(&self.settings, &self.folders, mode, self.pc()) {
            return self.error(e.message());
        }
        // The profile's rows go into the program's files first: what they say
        // decides the prepared pipelines too.
        if !self.write_start_rows(mode == Mode::SafePlay) {
            return;
        }
        // The program's files are being made, or are known not to fit this game build or
        // card: they are made first (Shaders page).
        if self.pack.job.is_some() || self.pack.known_unready() {
            return self.error(tr(if self.pack.job.is_some() {
                "rpack.busy"
            } else {
                "rpack.not_ready"
            }));
        }
        // The prepared state is read off the window's thread (it hashes the pack): a start
        // waits for a look at it that is not stale.
        if mode != Mode::PrepareShaders && !self.pack.play_once {
            let fresh = self.pack.prep.as_ref().is_some_and(|p| !p.stale())
                || (self.pack.just_looked && self.pack.prep.is_some());
            if !fresh || self.pack.prepared.running() {
                self.pack.start_after = Some(mode);
                return self.check_prepared();
            }
        }
        // Never compile while playing: shaders not prepared for exactly this engine and these
        // options are prepared first, then play starts by itself. (A first start with no list
        // of pipelines yet plays once after its compute pipelines are compiled.)
        let mut ready = self.shaders_ready() || std::mem::take(&mut self.pack.play_once);
        if mode == Mode::SafePlay && self.safe_set_differs() {
            // The safe start's options differ from the normal ones: only shaders prepared for
            // exactly that set will do, and preparing the normal set would not help.
            if !self.safe_start_ready() {
                return self.error(tr("safe.shaders"));
            }
            ready = true;
        }
        // One decision for the log: the prepared.id check (L6) with its keys and reason.
        let decision = self.prepare_decision();
        crate::tools::launchlog::prepare_decision(
            mode,
            ready,
            &decision.stored,
            &decision.needed,
            &format!("{}; {}", decision.reason, self.shaders_why_text()),
        );
        if mode != Mode::PrepareShaders && !ready {
            self.play_after_prepare = Some(mode);
            return self.launch(Mode::PrepareShaders);
        }
        if mode != Mode::PrepareShaders
            && self.settings.backup_saves
            && let Err(e) = self.auto_backup()
        {
            let error = e
                .detail()
                .unwrap_or_else(|| tr(e.message_key()).to_string());
            self.dialog = Some(Dialog::BackupFailed { error, mode });
            return;
        }
        self.launch(mode);
    }

    fn launch(&mut self, mode: Mode) {
        let mut plan = match engine::plan(&self.settings, &self.folders, mode, self.pc()) {
            Ok(p) => p,
            Err(e) => return self.error(e.message()),
        };
        // The compile-only run: all threads but two, or every one at high priority.
        if mode == Mode::PrepareShaders {
            engine::prepared::set_threads(&mut plan.env, self.pack.threads);
            plan.priority = self.pack.threads.priority();
            self.pack.last_end = None;
        }
        let run = if mode == Mode::PrepareShaders {
            Run::Prepare
        } else {
            Run::Play
        };
        self.spawn(plan, mode, run);
    }

    fn spawn(&mut self, plan: LaunchPlan, mode: Mode, run: Run) {
        match Session::start(&plan, mode) {
            Ok(s) => {
                self.session = Some(s);
                self.run = Some(run);
                self.stop_requested = false;
                self.start_preset = self.start_is_preset();
                self.report = None;
                self.banner = None;
                self.console.follow_file(plan.log.clone());
            }
            Err(e) => self.error(trf("err.start_failed", &[("err", &e.to_string())])),
        }
    }

    /// A play session with one console's own settings and a 60 fps cap, for
    /// this run only: the player's `settings.ini` is put back afterwards.
    fn start_console_test(&mut self, console: config::Console) {
        if self.running() {
            return;
        }
        let s = console_test::clean_settings(&self.settings, console);
        let plan = match engine::plan(&s, &self.folders, Mode::Play, self.pc()) {
            Ok(p) => p,
            Err(e) => return self.error(e.message()),
        };
        // Never compile while playing: this run's options need their own prepared shaders.
        if self.settings.shaders_key.is_empty()
            || self.settings.shaders_key != self.shader_key_of(&s)
        {
            return self.error(tr("test.console.shaders"));
        }
        if self.settings.backup_saves
            && let Err(e) = self.auto_backup()
        {
            let error = e
                .detail()
                .unwrap_or_else(|| tr(e.message_key()).to_string());
            return self.error(trf("err.generic", &[("err", &error)]));
        }
        let ini = self.settings_ini();
        if let Err(e) = console_test::begin(&ini, console) {
            return self.error(trf("err.settings_save", &[("err", &e.to_string())]));
        }
        self.spawn(plan, Mode::Play, Run::ConsoleTest { console });
        if self.session.is_none() {
            let _ = console_test::restore(&ini);
            self.reload_ini();
        }
    }

    /// Picks up engine events; finishes runs when the engine exits.
    fn poll_session(&mut self, ctx: &egui::Context) {
        let Some(session) = self.session.as_mut() else {
            return;
        };
        ctx.request_repaint_after(Duration::from_millis(400));
        let mut ended: Option<Option<i32>> = None;
        for event in session.poll() {
            match event {
                Event::Exited(code) => ended = Some(code),
                Event::Lost(e) => {
                    self.banner = Some(Banner {
                        text: trf("err.lost", &[("err", &e)]),
                        error: true,
                        at: Instant::now(),
                        reveal: None,
                    });
                    ended = Some(None);
                }
                Event::Progress(p) => crate::tools::launchlog::progress(&p),
            }
        }
        let Some(exit) = ended else {
            return;
        };
        let Some(session) = self.session.take() else {
            return;
        };
        let run = self.run.take();
        let mut summary = session.summary();
        summary.preset = Some(self.start_preset);
        let is_play = matches!(run, Some(Run::Play | Run::ConsoleTest { .. }));
        if is_play {
            self.add_playtime(session.elapsed());
        }
        // The start moved the last frame-time file aside: one there now is this session's
        // (the native program writes it once it has the switch; until then, its figures).
        let frames = if is_play {
            frame_score(&self.folders.logs().join("frametimes.txt"))
        } else {
            None
        };
        crate::tools::launchlog::ended(&crate::tools::launchlog::Ended {
            mode: session.mode,
            program: &session.program,
            pid: session.pid(),
            exit,
            duration: session.elapsed(),
            stopped: self.stop_requested,
            summary: &summary,
            frames: frames.as_ref(),
            progress: &session.progress,
            logs: session.log.parent().unwrap_or(std::path::Path::new("")),
        });
        match run {
            Some(Run::Prepare) => {
                let end = engine::prepared::prepare_end(
                    exit,
                    &session.progress,
                    summary.device_removed,
                    self.stop_requested,
                );
                self.finish_native_prepare(end, &session.progress);
            }
            Some(Run::Play) => {
                self.settings.last_crash = summary.device_removed;
                // A lost device or a lost AMD driver cache: every pipeline is compiled again
                // before the next play (also for the build's own scripts: prepared.id goes).
                if summary.device_removed
                    || engine::prepared::says_cache_lost(&engine::read_log(&session.log))
                {
                    self.forget_prepared(summary.device_removed);
                }
                // A change made in the game's menu stays the profile's.
                let dir = self.folders.title_data(&self.settings.game_folder());
                engine::native::sync_profile(&mut self.settings, &dir);
                engine::native::sync_options(
                    &mut self.settings,
                    &dir,
                    session.mode == Mode::SafePlay,
                );
            }
            Some(Run::ConsoleTest { console }) => {
                self.finish_console_test(console, frames.as_ref(), summary.all_gates());
            }
            None => {}
        }
        self.report = Some(Report {
            mode: session.mode,
            duration: session.elapsed(),
            exit,
            stopped: self.stop_requested,
            summary,
            frames,
            log: session.log.clone(),
        });
        let stopped = self.stop_requested;
        self.stop_requested = false;
        self.reload_ini();
        self.read_safe_note();
        // Shaders prepared for a play that asked: it starts now (not when the player stopped it).
        if let Some(mode) = self.play_after_prepare.take()
            && !stopped
            && self.shaders_ready()
        {
            self.start(mode);
        }
    }

    /// Adds a play session's length to the player profile it played.
    fn add_playtime(&mut self, played: Duration) {
        let player = self.settings.player_id().to_string();
        self.playtime.add(&player, played.as_secs());
        let path = self.folders.root().join(crate::tools::playtime::FILE);
        if let Err(e) = self.playtime.save(&path) {
            crate::tools::launchlog::warn("playtime", &e.to_string());
        }
    }

    /// Puts the player's settings back and keeps the run's figures.
    fn finish_console_test(
        &mut self,
        console: config::Console,
        frames: Option<&Score>,
        gates: Option<[u64; 6]>,
    ) {
        if let Err(e) = console_test::restore(&self.settings_ini()) {
            self.error(trf("err.settings_save", &[("err", &e.to_string())]));
        }
        match frames {
            Some(score) => {
                let kept = console_test::clean_settings(&self.settings, console).options;
                let options = kept.iter().map(|s| s.to_string()).collect();
                let mut metrics: history::Metrics = score.into();
                metrics.gates = gates;
                self.record_with(history::TestKind::Console, false, options, metrics);
                self.info(tr("test.console.saved"));
            }
            None => self.error(tr("test.console.none")),
        }
    }

    fn record_with(
        &mut self,
        kind: history::TestKind,
        baseline: bool,
        options: Vec<String>,
        metrics: history::Metrics,
    ) {
        let engine = self
            .engine_path()
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        self.history.push(history::Run {
            kind,
            when: crate::fsutil::Stamp::now().file_stamp(),
            baseline: baseline || options.is_empty(),
            options,
            engine,
            metrics,
        });
        if let Err(e) = self
            .history
            .save(&self.folders.logs().join("csr-tests.json"))
        {
            self.error(trf("err.generic", &[("err", &e.to_string())]));
        }
    }

    /// Applies a preset (after its pop-up, for the PC-tuned ones).
    fn apply_preset(&mut self, plan: &presets::Plan) {
        if self.running() {
            return self.error(tr("gfx.locked"));
        }
        let ini = self.settings_ini();
        let before = Undo {
            options: self.settings.options.clone(),
            choices: self.settings.choices.clone(),
            console: self.settings.console,
            profile: (self.settings.profile_on, self.settings.profile.clone()),
            file: false,
        };
        match presets::apply(plan, &mut self.settings, &ini) {
            Ok(file) => {
                self.undo = Some(Undo { file, ..before });
                self.info(tr("preset.applied"));
            }
            Err(e) => self.error(trf("err.settings_save", &[("err", &e.to_string())])),
        }
        self.reload_ini();
    }

    /// Turns a suggestion on: exactly its option, setting or console, one
    /// Undo for it. Nothing else changes.
    fn apply_suggestion(&mut self, rule: &'static config::suggest::Rule) {
        use config::suggest::Act;
        if self.running() {
            return self.error(tr("gfx.locked"));
        }
        let before = Undo {
            options: self.settings.options.clone(),
            choices: self.settings.choices.clone(),
            console: self.settings.console,
            profile: (self.settings.profile_on, self.settings.profile.clone()),
            file: false,
        };
        let mut file_changes: Vec<(&str, &str, &str)> = Vec::new();
        for act in rule.acts {
            match *act {
                Act::Option(id) => {
                    let first =
                        config::options::find(id).and_then(|o| o.choices.first().map(|(c, _)| *c));
                    match first {
                        Some(c) => self.settings.set_choice(id, Some(c)),
                        None => self.settings.set_option(id, true),
                    }
                }
                Act::Setting(key, value) => {
                    let section = graphics::find(key).map(|s| s.section).unwrap_or("picture");
                    file_changes.push((section, key, value));
                }
                Act::Console(c) => self.settings.console = c,
            }
        }
        let file = if file_changes.is_empty() {
            Ok(false)
        } else {
            engine::ini::apply(&self.settings_ini(), &file_changes)
        };
        match file {
            Ok(file) => {
                self.undo = Some(Undo { file, ..before });
                self.info(tr("preset.applied").to_string());
            }
            Err(e) => self.error(trf("err.settings_save", &[("err", &e.to_string())])),
        }
        self.reload_ini();
    }

    fn rail(&mut self, ui: &mut egui::Ui) {
        egui::Panel::left("rail")
            .exact_size(theme::RAIL_W)
            .resizable(false)
            .frame(egui::Frame::new().fill(theme::PANEL).inner_margin(Margin {
                left: 12,
                right: 12,
                top: 20,
                bottom: 16,
            }))
            .show_separator_line(true)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.add_space(theme::S2);
                    ui.spacing_mut().item_spacing.x = theme::S2;
                    // The wordmark: "csr" in the logo's face, and the accent dot at the
                    // top right of its letters.
                    let word = ui
                        .label(
                            RichText::new("csr")
                                .font(theme::brand(24.0))
                                .color(theme::TEXT),
                        )
                        .rect;
                    let r = 3.5;
                    let ink_top = word.center().y - 6.0;
                    ui.painter().circle_filled(
                        egui::pos2(word.max.x + 2.0 + r, ink_top + r),
                        r,
                        theme::ACCENT,
                    );
                    ui.add_space(2.0 * r + 4.0);
                    ui.label(
                        RichText::new(concat!("v", env!("CARGO_PKG_VERSION")))
                            .font(theme::medium(theme::T_SMALL))
                            .color(theme::TEXT_3),
                    );
                });
                ui.add_space(theme::S5);
                ui.spacing_mut().item_spacing.y = theme::S1;
                let locked = self.setup.is_some();
                // The foot first (bottom up), then the pages in the room above it: on a
                // short window they scroll instead of running under Play.
                let top = ui.cursor().top();
                let foot = ui
                    .with_layout(Layout::bottom_up(Align::Min), |ui| {
                        if !locked {
                            self.rail_status(ui);
                        }
                    })
                    .response
                    .rect;
                let mut room = ui.max_rect();
                room.min.y = top;
                room.max.y = if locked {
                    room.max.y
                } else {
                    (foot.top() - theme::S3).max(top)
                };
                ui.scope_builder(egui::UiBuilder::new().max_rect(room), |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("rail-pages")
                        .auto_shrink([false, true])
                        .show(ui, |ui| {
                            for page in Page::ALL {
                                if widgets::nav_item(
                                    ui,
                                    page.icon(),
                                    tr(page.key()),
                                    self.page == page && !locked,
                                    !locked,
                                )
                                .clicked()
                                {
                                    self.open_page(page, ui.ctx());
                                }
                            }
                        });
                });
            });
    }

    fn open_page(&mut self, page: Page, ctx: &egui::Context) {
        self.page = page;
        match page {
            Page::Graphics | Page::Play | Page::Options => self.reload_ini(),
            Page::System => self.refresh_checks(),
            Page::Console => self.console.open(&self.folders, self.session.as_ref()),
            _ => {}
        }
        let _ = ctx;
    }

    /// The rail's foot: what runs now, and Play or Stop. Play is the filled
    /// main action unless the open page has its own.
    fn rail_status(&mut self, ui: &mut egui::Ui) {
        let w = ui.available_width();
        ui.spacing_mut().item_spacing.y = theme::S2;
        // Bottom-up: this is the lowest item, directly below Play or Stop.
        // A small, voluntary donation button; nothing depends on it.
        donate::button(ui, w);
        if let Some(s) = &self.session {
            let what = match &self.run {
                Some(Run::Prepare) => tr("run.prepare"),
                _ => tr("run.play"),
            };
            let elapsed = widgets::duration(s.elapsed());
            if widgets::danger_icon(
                ui,
                theme::icon::STOP_CIRCLE,
                tr("play.stop"),
                Vec2::new(w, theme::H_LARGE),
                true,
            )
            .clicked()
            {
                self.dialog = Some(Dialog::StopEngine);
            }
            ui.horizontal(|ui| {
                ui.add_space(theme::S2);
                widgets::dot(ui, theme::GOOD);
                ui.label(
                    RichText::new(format!("{what} · {elapsed}"))
                        .font(theme::medium(theme::T_SMALL))
                        .color(theme::TEXT_2),
                );
            });
        } else {
            let ready = engine::plan(&self.settings, &self.folders, Mode::Play, self.pc()).is_ok();
            let own_primary = matches!(self.page, Page::Play | Page::Shaders);
            let kind = if own_primary {
                widgets::Kind::Secondary
            } else {
                widgets::Kind::Primary
            };
            if widgets::button(
                ui,
                kind,
                Some(theme::icon::PLAY),
                tr("play.button"),
                Vec2::new(w, theme::H_LARGE),
                ready,
            )
            .clicked()
            {
                self.start(Mode::Play);
            }
        }
    }

    fn banner_ui(&mut self, ui: &mut egui::Ui) {
        let Some(b) = &self.banner else {
            return;
        };
        if !b.error && b.reveal.is_none() && b.at.elapsed() > Duration::from_secs(8) {
            self.banner = None;
            return;
        }
        if !b.error {
            ui.ctx().request_repaint_after(Duration::from_secs(1));
        }
        let tone = if b.error { Tone::Bad } else { Tone::Good };
        let mut close = false;
        let mut reveal = None;
        widgets::notice(ui, tone, |ui| {
            widgets::split_row(
                ui,
                "banner",
                0.0,
                0.0,
                |ui| {
                    ui.add(egui::Label::new(RichText::new(&b.text).color(theme::TEXT)).wrap());
                },
                |ui| {
                    if widgets::close_button(ui).clicked() {
                        close = true;
                    }
                    if let Some(path) = &b.reveal
                        && widgets::ghost_icon(
                            ui,
                            theme::icon::FOLDER_OPEN,
                            tr("btn.open_folder"),
                            true,
                        )
                        .clicked()
                    {
                        reveal = Some(path.clone());
                    }
                },
            );
        });
        ui.add_space(theme::S4);
        if let Some(path) = reveal {
            shell::reveal(&path);
        }
        if close {
            self.banner = None;
        }
    }

    fn dialog_ui(&mut self, ctx: &egui::Context) {
        let Some(dialog) = &self.dialog else {
            return;
        };
        let (title, body, confirm, danger) = match dialog {
            Dialog::StopEngine => (
                tr("play.stop_confirm.title").to_string(),
                tr("play.stop_confirm.body").to_string(),
                tr("play.stop"),
                true,
            ),
            Dialog::BackupFailed { error, .. } => (
                tr("err.backup_failed.title").to_string(),
                trf("err.backup_failed.body", &[("err", error)]),
                tr("btn.play_anyway"),
                true,
            ),
            Dialog::ReplaceSaves { restore, .. } => (
                tr(if *restore {
                    "saves.restore_confirm.title"
                } else {
                    "saves.import_confirm.title"
                })
                .to_string(),
                tr("saves.replace_confirm.body").to_string(),
                tr(if *restore {
                    "saves.restore"
                } else {
                    "saves.import"
                }),
                false,
            ),
            Dialog::DeleteActiveCache(_) => (
                tr("tools.cache.confirm.title").to_string(),
                tr("tools.cache.confirm.body").to_string(),
                tr("btn.delete"),
                true,
            ),
            Dialog::ApplyPreset(p, _) => (
                tr(p.key()).to_string(),
                tr("preset.popup.body").to_string(),
                tr("btn.apply"),
                false,
            ),
            Dialog::Fix(f) => {
                let mut body = tr(&format!("{}.body", f.key())).to_string();
                if f.needs_admin() {
                    body.push_str("\n\n");
                    body.push_str(tr("fix.admin"));
                }
                (
                    tr(&format!("{}.title", f.key())).to_string(),
                    body,
                    tr(f.key()),
                    false,
                )
            }
        };
        let hw = self.hw();
        let mut answer: Option<bool> = None;
        let modal = egui::Modal::new(egui::Id::unique("csr-dialog"))
            .backdrop_color(egui::Color32::from_black_alpha(150))
            .frame(
                egui::Frame::new()
                    .fill(theme::PANEL)
                    .stroke(egui::Stroke::new(1.0, theme::LINE_STRONG))
                    .corner_radius(egui::CornerRadius::same(theme::R_PANEL))
                    .shadow(theme::DIALOG_SHADOW)
                    .inner_margin(Margin::same(theme::PANEL_PAD)),
            )
            .show(ctx, |ui| {
                ui.set_width(if matches!(dialog, Dialog::ApplyPreset(..)) {
                    520.0
                } else {
                    420.0
                });
                ui.spacing_mut().item_spacing.y = theme::S2;
                ui.label(RichText::new(&title).font(theme::strong(theme::T_H2)));
                widgets::weak(ui, &body);
                if let Dialog::ApplyPreset(_, plan) = dialog {
                    ui.add_space(theme::S2);
                    preset_popup(ui, &hw, plan);
                }
                ui.add_space(theme::S4);
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let b = if danger {
                        widgets::danger(ui, confirm, Vec2::ZERO, true)
                    } else {
                        widgets::primary(ui, confirm, Vec2::ZERO, true)
                    };
                    if b.clicked() {
                        answer = Some(true);
                    }
                    if widgets::secondary(ui, tr("btn.cancel"), true).clicked() {
                        answer = Some(false);
                    }
                });
            });
        if modal.should_close() && answer.is_none() {
            answer = Some(false);
        }
        let Some(yes) = answer else {
            return;
        };
        let Some(dialog) = self.dialog.take() else {
            return;
        };
        if !yes {
            return;
        }
        match dialog {
            Dialog::StopEngine => {
                if let Some(s) = &self.session {
                    self.stop_requested = true;
                    s.kill();
                }
            }
            Dialog::BackupFailed { mode, .. } => self.launch(mode),
            Dialog::ReplaceSaves { source, restore } => self.replace_saves(&source, restore),
            Dialog::DeleteActiveCache(paths) => self.delete_cache(ctx, paths),
            Dialog::ApplyPreset(_, plan) => self.apply_preset(&plan),
            Dialog::Fix(f) => self.apply_fix(f, ctx),
        }
    }
}

/// The preset pop-up's body: what was detected, and each change with a
/// "?" that says why.
fn preset_popup(ui: &mut egui::Ui, hw: &Hardware, plan: &presets::Plan) {
    widgets::well(ui, |ui| {
        widgets::eyebrow(ui, tr("preset.popup.detected"));
        let unknown = tr("pc.unknown").to_string();
        ui.vertical(|ui| {
            widgets::fact(ui, tr("pc.gpu"), |ui| {
                ui.label(hw.gpu_line().unwrap_or_else(|| unknown.clone()));
            });
            widgets::fact(ui, tr("pc.cpu"), |ui| {
                ui.label(hw.cpu_line().unwrap_or_else(|| unknown.clone()));
            });
        });
        ui.add_space(theme::S2);
        widgets::eyebrow(ui, tr("preset.popup.changes"));
        for r in &plan.reasons {
            ui.horizontal(|ui| {
                widgets::mark(ui, Some(true), theme::ACCENT_INK);
                ui.label(trf(r.what, &[("v", &r.value)]));
                widgets::help(ui, &trf(r.why, &[("v", &r.detail)]));
            });
        }
        if !plan.advice.is_empty() {
            ui.add_space(theme::S2);
            widgets::eyebrow(ui, tr("preset.popup.advice"));
            for a in &plan.advice {
                widgets::small_weak(ui, tr(a.key()));
            }
        }
    });
}

/// Seconds since 1970.
/// The reasons shaders must be prepared again, as one short text.
pub(crate) fn why_text(why: &[engine::env::Why]) -> String {
    use engine::env::Why;
    let mut parts: Vec<String> = Vec::new();
    for w in why {
        parts.push(match w {
            Why::First => tr("why.first").to_string(),
            Why::Engine => tr("why.engine").to_string(),
            Why::Driver => tr("why.driver").to_string(),
            Why::Option(id) => {
                let title = crate::config::options::find(id)
                    .map(|o| tr(&o.title_key()).to_string())
                    .unwrap_or_default();
                trf("why.option", &[("name", &title)])
            }
            Why::Other => tr("why.other").to_string(),
        });
    }
    parts.push(tr("why.act").to_string());
    parts.join(" ")
}

/// Scores a frame-time file (a session's whole length).
fn frame_score(path: &std::path::Path) -> Option<Score> {
    let text = std::fs::read_to_string(path).ok()?;
    Score::from_frames(&frametimes::all_frames(&frametimes::parse(&text)), 30)
}

/// The last session, from the files it left (read off the window's thread).
fn last_session(logs: &std::path::Path) -> Option<Report> {
    let log = logs.join("play.log");
    if !log.is_file() {
        return None;
    }
    let summary = engine::session::summary_of(&log, &log.with_extension("console.txt"));
    let times = logs.join("frametimes.txt");
    // A native log with a frame-time file from before it (a build without the
    // switch) is not scored from that file: the file must be written until the
    // session's end, as the log is.
    let fresh = || -> Option<bool> {
        let at = |p: &std::path::Path| std::fs::metadata(p).ok()?.modified().ok();
        let (t, l) = (at(&times)?, at(&log)?);
        Some(t + Duration::from_secs(120) >= l)
    };
    let frames = if !summary.native || fresh() == Some(true) {
        frame_score(&times)
    } else {
        None
    };
    Some(Report {
        mode: Mode::Play,
        duration: Duration::ZERO,
        exit: None,
        stopped: false,
        summary,
        frames,
        log,
    })
}

impl App {
    /// The whole window, one frame.
    fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        if self.wake {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        self.sync_folders();
        if let Some(hw) = self.hardware.poll() {
            self.hw = Some(hw);
            self.refresh_checks();
        }
        if let Some(r) = self.last_session.poll()
            && self.report.is_none()
        {
            self.report = r;
        }
        self.poll_session(&ctx);
        self.poll_tools(&ctx);
        self.poll_pack(&ctx);
        if self.page == Page::Console {
            self.console.poll(&ctx, self.running());
        }

        theme::track_input(&ctx);
        if self.page != self.shown_page {
            self.shown_page = self.page;
            self.page_at = Instant::now();
        }
        // The page fades in (ease-out) when it opens; nothing repaints after.
        let fade = {
            let t = theme::motion(theme::MOTION_PANEL);
            let x = if t > 0.0 {
                (self.page_at.elapsed().as_secs_f32() / t).min(1.0)
            } else {
                1.0
            };
            if x < 1.0 {
                ctx.request_repaint();
            }
            1.0 - (1.0 - x).powi(3)
        };
        self.rail(ui);
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(theme::BG))
            .show(ui, |ui| {
                if self.page == Page::Console && self.setup.is_none() {
                    // The console keeps its own scrolling list.
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 32,
                            right: 32,
                            top: 24,
                            bottom: 24,
                        })
                        .show(ui, |ui| {
                            self.banner_ui(ui);
                            self.console_page(ui);
                        });
                    return;
                }
                let mut area = egui::ScrollArea::vertical().auto_shrink([false, false]);
                if let Some(y) = self.shot_scroll.take() {
                    area = area.vertical_scroll_offset(y);
                }
                let out = area.show(ui, |ui| {
                    egui::Frame::new()
                        .inner_margin(Margin {
                            left: 32,
                            right: 32,
                            top: 24,
                            bottom: 32,
                        })
                        .show(ui, |ui| {
                            // Pages are at most 1360 px wide and centred: full screen keeps
                            // both sides even instead of a column stuck at the left.
                            let avail = ui.available_width();
                            let w = avail.min(1360.0);
                            let pad = ((avail - w) / 2.0).max(0.0);
                            let sx = ui.spacing().item_spacing.x;
                            ui.horizontal_top(|ui| {
                                ui.spacing_mut().item_spacing.x = 0.0;
                                ui.add_space(pad);
                                ui.vertical(|ui| {
                                    ui.spacing_mut().item_spacing.x = sx;
                                    ui.set_width(w);
                                    ui.multiply_opacity(fade);
                                    self.banner_ui(ui);
                                    if let Some(g) = self.gallery.as_mut() {
                                        g.ui(ui);
                                        return;
                                    }
                                    if self.setup.is_some() {
                                        self.setup_ui(ui);
                                        return;
                                    }
                                    match self.page {
                                        Page::Play => self.play_page(ui),
                                        Page::Options => self.options_page(ui),
                                        Page::Graphics => self.graphics_page(ui),
                                        Page::Test => self.test_page(ui),
                                        Page::Shaders => self.shaders_page(ui),
                                        Page::Saves => self.saves_page(ui),
                                        Page::Achievements => self.achievements_page(ui),
                                        Page::System => self.system_page(ui),
                                        Page::Console => {}
                                        Page::About => self.about_page(ui),
                                    }
                                });
                            });
                        });
                });
                self.page_size = shots::PageSize {
                    content: out.content_size.y,
                    view: out.inner_rect.height(),
                };
            });
        self.dialog_ui(&ctx);
        self.track_place(&ctx);
        self.persist();
    }

    /// Keeps where the window is and how big, once it has been still for a
    /// second or as it closes (a drag is not written to `csr.ini` many
    /// times a second). A maximised window keeps its last normal place.
    fn track_place(&mut self, ctx: &egui::Context) {
        if !self.keep_place {
            return;
        }
        let (outer, inner, maximized, minimized, closing) = ctx.input(|i| {
            let v = i.viewport();
            (
                v.outer_rect,
                v.inner_rect,
                v.maximized.unwrap_or(false),
                v.minimized.unwrap_or(false),
                v.close_requested(),
            )
        });
        let (Some(outer), Some(inner)) = (outer, inner) else {
            return;
        };
        if minimized {
            return;
        }
        let now = match (maximized, self.settings.window) {
            (true, Some(old)) => config::WindowPlace {
                maximized: true,
                ..old
            },
            _ => config::WindowPlace {
                x: outer.min.x.round() as i32,
                y: outer.min.y.round() as i32,
                w: (inner.width().round() as u32).max(config::WindowPlace::MIN.0),
                h: (inner.height().round() as u32).max(config::WindowPlace::MIN.1),
                maximized,
            },
        };
        if self.settings.window == Some(now) {
            self.place_seen = None;
            return;
        }
        match self.place_seen {
            Some((seen, since)) if seen == now => {
                if closing || since.elapsed() >= Duration::from_secs(1) {
                    self.settings.window = Some(now);
                    self.place_seen = None;
                } else {
                    ctx.request_repaint_after(Duration::from_millis(1100));
                }
            }
            _ if closing => self.settings.window = Some(now),
            _ => {
                self.place_seen = Some((now, Instant::now()));
                ctx.request_repaint_after(Duration::from_millis(1100));
            }
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_why_text_names_the_option() {
        use engine::env::Why;
        let t = why_text(&[Why::Engine, Why::Option("thread_layout")]);
        let name = tr("opt.thread_layout");
        assert!(t.starts_with("The engine changed."), "{t}");
        assert!(t.contains(name), "{t}");
        assert!(t.ends_with("first."), "{t}");
    }

    #[test]
    fn every_page_has_its_argument() {
        assert!(Page::ALL.iter().all(|p| !p.arg().is_empty()));
    }
}
