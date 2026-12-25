//! Launcher settings: what the user picked, and `csr.ini`.
//!
//! Picture settings are not kept here: they live in the engine's own
//! `settings.ini` (see [`graphics`]), which the F10 menu writes too.

pub mod choice;
pub mod graphics;
pub mod options;
pub mod presets;
pub mod profile;
pub mod recommend;
pub mod share;
mod store;
pub mod suggest;
pub mod vram;

use std::collections::{BTreeMap, BTreeSet};

pub use choice::Choice;
use choice::choice;
pub use store::{load, save};

use crate::i18n::Lang;

/// The program setting that means "the one in `bin`".
pub const ENGINE_AUTO: &str = "auto";

/// The player profile that is the data folder itself (the native program's
/// first profile, `profiles.txt`).
pub const PLAYER_MAIN: &str = "main";

choice!(
    /// Where the native program keeps its data, cache and settings: its own
    /// home (`%LOCALAPPDATA%\csr`, shared with a build folder's PLAY script)
    /// or the launcher's folder (portable).
    DataHome {
    Own => "own", "datahome.own";
    Launcher => "launcher", "datahome.launcher";
});

choice!(Console {
    SeriesS => "series-s", "console.series_s";
    SeriesX => "series-x", "console.series_x";
});

choice!(Controls {
    Auto => "auto", "controls.auto";
    Pad => "pad", "controls.pad";
    Mnk => "mnk", "controls.mnk";
});

choice!(Prompts {
    Auto => "auto", "prompts.auto";
    PlayStation => "playstation", "prompts.playstation";
    Xbox => "xbox", "prompts.xbox";
    Keys => "keys", "prompts.keys";
});

choice!(Overlay {
    Off => "off", "overlay.off";
    Small => "small", "overlay.small";
    Medium => "medium", "overlay.medium";
});

/// Everything the launcher remembers, saved in `csr.ini`.
#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub language: Lang,
    pub setup_done: bool,
    /// The native program: `auto` (`bin\csr.exe`) or
    /// a file relative to the launcher folder or absolute.
    pub native_engine: String,
    /// Where the native program keeps its data (see [`DataHome`]).
    pub native_data: DataHome,
    /// The player's own profile is used on top of the preset (native).
    pub profile_on: bool,
    /// The player's own profile (see [`profile`]); kept while off.
    pub profile: profile::Profile,
    /// The player profile that plays (`profiles.txt` of the native program;
    /// `main` is the data folder itself).
    pub player: String,
    /// The game folder (holding the title's `MicrosoftGame.config` and the
    /// executable it names); empty if unset.
    pub game_dir: String,
    /// The title's executable when it is not the one the game folder's
    /// manifest names (`game_exe` in csr.ini); empty: the manifest's.
    pub game_exe: String,
    pub console: Console,
    pub controls: Controls,
    pub prompts: Prompts,
    pub overlay: Overlay,
    /// Skip the title's intro movie.
    pub skip_intro: bool,
    pub backup_saves: bool,
    /// DualSense adaptive triggers (off sets `LARP_DS_TRIGGERS=0`; on is the engine's auto).
    pub ds_triggers: bool,
    /// DualSense haptics (off sets `LARP_DS_HAPTICS=0`; on is the engine's auto).
    pub ds_haptics: bool,
    /// The offline achievements record and its notifications
    /// (the engine's default, on; off sets `LARP_ACHIEVEMENTS=0`).
    pub achievements: bool,
    /// Ids of the opt-in options that are on (see [`options::OPTIONS`]).
    pub options: BTreeSet<&'static str>,
    /// The chosen value of each choice option that is on (option id ->
    /// choice id); an option on without an entry has its first choice.
    pub choices: BTreeMap<&'static str, &'static str>,
    /// "Measure performance": the engine's timing and cause logs
    /// (some GPU work); runtime only, not part of the shader identity.
    pub measure: bool,
    /// The last session ended with the GPU device removed.
    pub last_crash: bool,
    /// File name (in `backups\`) of the backup taken before the last import.
    pub undo_import: String,
    /// The shader identity the last finished "Prepare shaders" ran with.
    pub shaders_key: String,
    /// What that identity was made of (see `engine::env::KeyParts`), to say
    /// why shaders must be prepared again.
    pub shaders_parts: String,
    /// Ids of suggestions the player hid ("Not now").
    pub hidden_suggestions: BTreeSet<String>,
    /// Where the window was when it last moved (`None`: centred, the
    /// default size).
    pub window: Option<WindowPlace>,
}

/// The window's place and size in points, and whether it was maximised.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WindowPlace {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub maximized: bool,
}

impl WindowPlace {
    /// The smallest window the pages are laid out for.
    pub const MIN: (u32, u32) = (860, 560);
    const MAX: u32 = 16384;

    /// `x,y,w,h` and `max` or `normal`, as `csr.ini` keeps it. A size under
    /// the smallest is raised to it; anything that does not read is `None`.
    pub fn parse(v: &str) -> Option<Self> {
        let parts: Vec<&str> = v.split(',').map(str::trim).collect();
        let [x, y, w, h, state] = parts.as_slice() else {
            return None;
        };
        let maximized = match *state {
            "max" => true,
            "normal" => false,
            _ => return None,
        };
        let (x, y): (i32, i32) = (x.parse().ok()?, y.parse().ok()?);
        let (w, h): (u32, u32) = (w.parse().ok()?, h.parse().ok()?);
        if x.unsigned_abs() > Self::MAX || y.unsigned_abs() > Self::MAX {
            return None;
        }
        Some(Self {
            x,
            y,
            w: w.clamp(Self::MIN.0, Self::MAX),
            h: h.clamp(Self::MIN.1, Self::MAX),
            maximized,
        })
    }

    pub fn text(&self) -> String {
        let state = if self.maximized { "max" } else { "normal" };
        format!("{},{},{},{},{state}", self.x, self.y, self.w, self.h)
    }
}

impl Default for Settings {
    /// A fresh config: native picture, every gate on, no option.
    fn default() -> Self {
        Self {
            language: Lang::En,
            setup_done: false,
            native_engine: ENGINE_AUTO.to_string(),
            native_data: DataHome::Own,
            profile_on: false,
            profile: profile::Profile::new(),
            player: PLAYER_MAIN.to_string(),
            game_dir: String::new(),
            game_exe: String::new(),
            console: Console::SeriesS,
            controls: Controls::Auto,
            prompts: Prompts::Auto,
            overlay: Overlay::Off,
            skip_intro: true,
            backup_saves: true,
            ds_triggers: true,
            ds_haptics: true,
            achievements: true,
            options: BTreeSet::new(),
            choices: BTreeMap::new(),
            measure: false,
            last_crash: false,
            undo_import: String::new(),
            shaders_key: String::new(),
            shaders_parts: String::new(),
            hidden_suggestions: BTreeSet::new(),
            window: None,
        }
    }
}

impl Settings {
    /// The folder of the executable that runs: the override's (`game_exe`)
    /// where set, else the game folder. Its manifest names the title id.
    pub fn game_folder(&self) -> std::path::PathBuf {
        let exe = self.game_exe.trim();
        if !exe.is_empty()
            && let Some(dir) = std::path::Path::new(exe).parent()
        {
            return dir.to_path_buf();
        }
        std::path::PathBuf::from(self.game_dir.trim())
    }

    /// The executable to run: the override where set, else the one the
    /// game folder's manifest names.
    pub fn game_exe_path(&self) -> Result<std::path::PathBuf, crate::title::GameError> {
        let exe = self.game_exe.trim();
        if exe.is_empty() {
            crate::title::game_exe(std::path::Path::new(self.game_dir.trim()))
        } else if std::path::Path::new(exe).is_file() {
            Ok(std::path::PathBuf::from(exe))
        } else {
            Err(crate::title::GameError::ExeMissing(exe.to_string()))
        }
    }

    /// True when there is an executable to run.
    pub fn game_ready(&self) -> bool {
        self.game_exe_path().is_ok()
    }

    pub fn is_on(&self, id: &str) -> bool {
        self.options.contains(id)
    }

    /// Turns an option on or off. Unknown ids are ignored.
    pub fn set_option(&mut self, id: &str, on: bool) {
        let Some(o) = options::find(id) else {
            return;
        };
        if on {
            self.options.insert(o.id);
        } else {
            self.options.remove(o.id);
            self.choices.remove(o.id);
        }
    }

    /// The chosen choice id of a choice option that is on (its first
    /// choice when none is kept); `None` when off or not a choice option.
    pub fn choice_of(&self, id: &str) -> Option<&'static str> {
        let o = options::find(id)?;
        if !self.is_on(id) || o.choices.is_empty() {
            return None;
        }
        self.choices
            .get(id)
            .copied()
            .or_else(|| o.choices.first().map(|(c, _)| *c))
    }

    /// Sets a choice option: `Some(choice id)` turns it on with that value,
    /// `None` turns it off (the engine's own value). Unknown ids or choices
    /// are ignored.
    pub fn set_choice(&mut self, id: &str, choice: Option<&str>) {
        let Some(o) = options::find(id) else {
            return;
        };
        match choice {
            None => self.set_option(id, false),
            Some(c) => {
                if let Some(c) = o.choice_id(c) {
                    self.set_option(id, true);
                    self.choices.insert(o.id, c);
                }
            }
        }
    }

    /// The variables an option sets while on, with a choice option's chosen
    /// value (empty while off).
    pub fn option_vars(&self, o: &'static options::OptionDef) -> Vec<(&'static str, &'static str)> {
        if !self.is_on(o.id) {
            return Vec::new();
        }
        let vars = o.vars;
        match self.choice_of(o.id).and_then(|c| o.choice_value(c)) {
            Some(v) => vars.iter().map(|&(k, _)| (k, v)).collect(),
            None => vars.to_vec(),
        }
    }

    /// Options that are on, by tier.
    pub fn on_in(&self, tier: options::Tier) -> Vec<&'static options::OptionDef> {
        options::OPTIONS
            .iter()
            .filter(|o| o.tier == tier && self.is_on(o.id))
            .collect()
    }

    /// Options on that make the picture differ from the declared console
    /// preset's (G6), whatever their tier.
    pub fn picture_options_on(&self) -> Vec<&'static options::OptionDef> {
        options::OPTIONS
            .iter()
            .filter(|o| o.picture && self.is_on(o.id))
            .collect()
    }

    /// Anything beyond safe tuning is on (the safe-mode offer drops these).
    pub fn any_risky(&self) -> bool {
        options::OPTIONS
            .iter()
            .any(|o| self.is_on(o.id) && o.tier.is_risky())
    }

    /// The settings a safe start uses: the options beyond safe tuning are off.
    pub fn without_risky(&self) -> Settings {
        let mut s = self.clone();
        for o in options::OPTIONS {
            if o.tier.is_risky() {
                s.set_option(o.id, false);
            }
        }
        s
    }

    pub fn native_engine_is_auto(&self) -> bool {
        self.native_engine.trim().is_empty()
            || self.native_engine.trim().eq_ignore_ascii_case(ENGINE_AUTO)
    }

    /// The profile's variables for a start (none while the profile is off).
    pub fn profile_vars(&self, safe: bool) -> Vec<(&'static str, String)> {
        if self.profile_on {
            profile::vars(&self.profile, safe)
        } else {
            Vec::new()
        }
    }

    /// The profile's menu rows a start writes into the program's files (none
    /// while the profile is off).
    pub fn profile_rows(&self, safe: bool) -> Vec<profile::RowChange> {
        if self.profile_on {
            profile::row_changes(&self.profile, safe)
        } else {
            Vec::new()
        }
    }

    /// The player profile as kept: `main` or `p<n>`.
    pub fn player_id(&self) -> &str {
        let p = self.player.trim();
        if valid_player(p) { p } else { PLAYER_MAIN }
    }

    /// `key = value` lines for `csr.ini`.
    pub fn to_ini(&self) -> String {
        let mut out = String::from(
            "# csr launcher settings. Edit with the launcher; unknown lines are ignored.\n",
        );
        let mut kv = |k: &str, v: &str| {
            out.push_str(k);
            out.push_str(" = ");
            out.push_str(v);
            out.push('\n');
        };
        let on = |b: bool| if b { "on" } else { "off" };
        kv("language", self.language.key());
        kv("setup_done", on(self.setup_done));
        kv("native_engine", &self.native_engine);
        kv("native_data", self.native_data.key());
        kv("profile_on", on(self.profile_on));
        kv("player", self.player_id());
        kv("game_dir", &self.game_dir);
        if !self.game_exe.trim().is_empty() {
            kv("game_exe", &self.game_exe);
        }
        kv("console", self.console.key());
        kv("controls", self.controls.key());
        kv("prompts", self.prompts.key());
        kv("overlay", self.overlay.key());
        kv("skip_intro", on(self.skip_intro));
        kv("backup_saves", on(self.backup_saves));
        kv("ds_triggers", on(self.ds_triggers));
        kv("ds_haptics", on(self.ds_haptics));
        kv("achievements", on(self.achievements));
        kv("measure", on(self.measure));
        kv("last_crash", on(self.last_crash));
        kv("undo_import", &self.undo_import);
        kv("shaders_key", &self.shaders_key);
        kv("shaders_parts", &self.shaders_parts);
        let hidden: Vec<&str> = self.hidden_suggestions.iter().map(String::as_str).collect();
        kv("suggestions_hidden", &hidden.join(","));
        if let Some(w) = &self.window {
            kv("window", &w.text());
        }
        for o in options::OPTIONS {
            let v = self.choice_of(o.id).unwrap_or(on(self.is_on(o.id)));
            kv(&format!("option.{}", o.id), v);
        }
        for (k, v) in &self.profile {
            kv(&format!("profile.{k}"), v);
        }
        out
    }

    /// Reads `csr.ini` text. Unknown keys (also those of older versions)
    /// and unreadable values are ignored and keep their defaults, so a
    /// damaged line never loses the rest.
    pub fn from_ini(text: &str) -> Self {
        let mut s = Self::default();
        // Editors may save a byte-order mark; it is not part of the first key.
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            let flag = parse_flag(v);
            fn set<C: Choice>(slot: &mut C, v: &str) {
                if let Some(c) = C::from_key(v) {
                    *slot = c;
                }
            }
            match k {
                "language" => set(&mut s.language, v),
                "setup_done" => s.setup_done = flag.unwrap_or(s.setup_done),
                "native_engine" if !v.is_empty() => s.native_engine = v.to_string(),
                "native_data" => set(&mut s.native_data, v),
                "profile_on" => s.profile_on = flag.unwrap_or(s.profile_on),
                "player" if valid_player(v) => s.player = v.to_string(),
                "game_dir" => s.game_dir = v.to_string(),
                "game_exe" => s.game_exe = v.to_string(),
                "console" => set(&mut s.console, v),
                "controls" => set(&mut s.controls, v),
                "prompts" => set(&mut s.prompts, v),
                "overlay" => set(&mut s.overlay, v),
                "skip_intro" => s.skip_intro = flag.unwrap_or(s.skip_intro),
                "backup_saves" => s.backup_saves = flag.unwrap_or(s.backup_saves),
                "ds_triggers" => s.ds_triggers = flag.unwrap_or(s.ds_triggers),
                "ds_haptics" => s.ds_haptics = flag.unwrap_or(s.ds_haptics),
                "achievements" => s.achievements = flag.unwrap_or(s.achievements),
                "measure" => s.measure = flag.unwrap_or(s.measure),
                "last_crash" => s.last_crash = flag.unwrap_or(s.last_crash),
                "undo_import" => s.undo_import = v.to_string(),
                "shaders_key" => s.shaders_key = v.to_string(),
                "shaders_parts" => s.shaders_parts = v.to_string(),
                "window" => s.window = WindowPlace::parse(v),
                "suggestions_hidden" => {
                    s.hidden_suggestions = v
                        .split(',')
                        .map(str::trim)
                        .filter(|id| {
                            !id.is_empty()
                                && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
                        })
                        .map(str::to_string)
                        .collect();
                }
                _ => {
                    if let Some(var) = k.strip_prefix("profile.") {
                        profile::set(&mut s.profile, var, Some(v));
                        continue;
                    }
                    let Some(id) = k.strip_prefix("option.") else {
                        continue;
                    };
                    let choice = options::find(id).and_then(|o| o.choice_id(v));
                    match (choice, flag) {
                        (Some(c), _) => s.set_choice(id, Some(c)),
                        (None, Some(on)) => s.set_option(id, on),
                        (None, None) => {}
                    }
                }
            }
        }
        s
    }
}

/// A player profile id the native program gives out: `main`, `p2`..`p999`.
/// G6: a start with these settings and this `settings.ini` is the declared
/// console preset: no picture-changing row, option (of any tier: an
/// exactness fix turned off counts) or profile field.
pub fn start_is_preset(settings: &Settings, ini: &crate::engine::ini::IniDoc) -> bool {
    graphics::picture_changes(ini).is_empty()
        && settings.picture_options_on().is_empty()
        && settings.profile_vars(false).is_empty()
        && settings.profile_rows(false).is_empty()
}

pub fn valid_player(id: &str) -> bool {
    id == PLAYER_MAIN
        || (id.len() <= 4
            && id
                .strip_prefix('p')
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())))
}

fn parse_flag(v: &str) -> Option<bool> {
    match v.to_ascii_lowercase().as_str() {
        "on" | "1" | "true" | "yes" => Some(true),
        "off" | "0" | "false" | "no" => Some(false),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn g6_counts_every_picture_change_whatever_its_tier() {
        use crate::engine::ini::IniDoc;
        let ini = IniDoc::default();
        let mut s = Settings::default();
        assert!(start_is_preset(&s, &ini));
        // Same picture: tuning, input rows and a diagnostics knob keep G6.
        s.set_option("audio_mmcss", true);
        s.set_choice("gas_ramp", Some("300"));
        s.set_choice("log_keep", Some("10"));
        s.set_option("title_watchdog_off", true);
        assert!(start_is_preset(&s, &ini));
        // An exactness fix of the engine's turned off is a picture change.
        for id in [
            "tree_fix_off",
            "d16_bias_off",
            "far_fence_off",
            "ultra_probe_atlas",
            "fsr_ray_regen",
            "rr_raw",
            "fg_reset_guard",
        ] {
            let mut t = s.clone();
            match options::find(id).unwrap().choices.first() {
                Some((c, _)) => t.set_choice(id, Some(c)),
                None => t.set_option(id, true),
            }
            assert_eq!(
                start_is_preset(&t, &ini),
                !options::find(id).unwrap().picture,
                "{id}"
            );
        }
        assert!(!options::find("fg_reset_guard").unwrap().picture);
        // The new F10 rows of the Graphics page.
        for line in [
            "colour_strength = 90%",
            "yellow_cast = 50%",
            "tc_rt_bvh_distance = ultra",
            "tc_chromatic_aberration = 0%",
        ] {
            let doc = IniDoc::parse(&format!("[picture]\n{line}\n"));
            assert!(!start_is_preset(&s, &doc), "{line}");
        }
        let doc = IniDoc::parse("[picture]\nalert_runtime = off\ncolour_strength = default\n");
        assert!(start_is_preset(&s, &doc));
        // A safe start leaves the diagnostics out.
        assert!(s.any_risky());
        let safe = s.without_risky();
        assert!(!safe.is_on("title_watchdog_off") && !safe.is_on("log_keep"));
        assert!(safe.is_on("audio_mmcss"));
    }

    #[test]
    fn a_fresh_config_is_fair() {
        let s = Settings::default();
        // The preset as it is: no option, no profile.
        assert!(s.options.is_empty() && s.choices.is_empty());
        assert!(!s.any_risky() && !s.measure);
        assert!(s.native_engine_is_auto());
        assert!(!s.profile_on && s.profile.is_empty() && s.profile_vars(false).is_empty());
        assert_eq!(s.player_id(), PLAYER_MAIN);
    }

    #[test]
    fn profile_lines_and_players_are_checked() {
        let s = Settings::from_ini(
            "profile_on = on\nprofile.HUSTLER_FRAME_RATE = 30\nprofile.HUSTLER_NOT_A_FIELD = 1\nprofile.HUSTLER_FRAME_RATE_X = 1\nplayer = ../x\n",
        );
        assert_eq!(s.profile.len(), 1, "only known fields");
        assert_eq!(s.player_id(), PLAYER_MAIN);
        // The frame cap has a menu row: written there, never a variable.
        assert!(s.profile_vars(false).is_empty());
        assert_eq!(
            s.profile_rows(false),
            vec![(
                profile::RowFile::Settings,
                "picture",
                "frame_rate",
                "30".to_string()
            )]
        );
        assert!(valid_player("p12") && !valid_player("p") && !valid_player("main2"));
    }

    #[test]
    fn ini_round_trip() {
        let mut s = Settings {
            game_dir: "X:\\Some Folder\\game = here".into(),
            game_exe: "X:\\Elsewhere\\title.exe".into(),
            console: Console::SeriesX,
            language: Lang::Id,
            undo_import: "saves-before-import.zip".into(),
            shaders_key: "abc".into(),
            shaders_parts: "e:0102|pack=".into(),
            hidden_suggestions: BTreeSet::from(["layout_6".to_string(), "rtx_fg".to_string()]),
            skip_intro: false,
            ds_triggers: false,
            achievements: false,
            window: Some(WindowPlace {
                x: -1200,
                y: 40,
                w: 1280,
                h: 800,
                maximized: true,
            }),
            ..Default::default()
        };
        s.set_option("anisotropy16", true);
        s.set_option("job_ring", true);
        s.set_choice("recording_threads", Some("5"));
        s.set_choice("xefg_resume", Some("4"));
        s.set_option("no_such_option", true);
        s.measure = true;
        s.native_engine = "bin\\csr.exe".into();
        s.profile_on = true;
        s.player = "p2".into();
        profile::set(&mut s.profile, "HUSTLER_FRAME_RATE", Some("30"));
        profile::set(&mut s.profile, "HUSTLER_DRAW_DISTANCE", Some("70%"));
        assert_eq!(s.options.len(), 4);
        assert!(s.any_risky(), "job_ring is experimental");
        let back = Settings::from_ini(&s.to_ini());
        assert_eq!(back, s);
        assert!(s.to_ini().contains("option.xefg_resume = 4\n"));
    }

    #[test]
    fn the_window_place_reads_back_and_small_or_odd_values_are_caught() {
        let p = WindowPlace::parse("10, -20, 1200, 700, normal").unwrap();
        assert_eq!(
            (p.x, p.y, p.w, p.h, p.maximized),
            (10, -20, 1200, 700, false)
        );
        assert_eq!(WindowPlace::parse(&p.text()), Some(p));
        // Too small: the smallest the pages are laid out for.
        let small = WindowPlace::parse("0,0,100,50,max").unwrap();
        assert_eq!((small.w, small.h, small.maximized), (860, 560, true));
        for bad in [
            "",
            "1,2,3,4",
            "a,0,900,600,normal",
            "0,0,900,600,huge",
            "99999,0,900,600,normal",
        ] {
            assert_eq!(WindowPlace::parse(bad), None, "{bad}");
        }
        assert_eq!(Settings::from_ini("window = 1,2,3\n").window, None);
        assert!(!Settings::default().to_ini().contains("window"));
    }

    #[test]
    fn choice_options() {
        let mut s = Settings::default();
        let resume = options::find("xefg_resume").unwrap();
        assert_eq!(s.choice_of("xefg_resume"), None);
        assert!(s.option_vars(resume).is_empty());
        // Turned on without a choice: the first one.
        s.set_option("xefg_resume", true);
        assert_eq!(s.choice_of("xefg_resume"), Some("2"));
        assert_eq!(s.option_vars(resume), [("LARP_XEFG_RESUME_FRAMES", "2")]);
        s.set_choice("xefg_resume", Some("6"));
        assert_eq!(s.option_vars(resume), [("LARP_XEFG_RESUME_FRAMES", "6")]);
        s.set_choice("xefg_resume", Some("nonsense"));
        assert_eq!(s.choice_of("xefg_resume"), Some("6"));
        s.set_choice("xefg_resume", None);
        assert!(!s.is_on("xefg_resume") && s.choices.is_empty());
        // `on` in csr.ini is the first choice.
        let t = Settings::from_ini("option.xefg_resume = on\noption.recording_threads = 5\n");
        assert_eq!(t.choice_of("xefg_resume"), Some("2"));
        assert_eq!(t.choice_of("recording_threads"), Some("5"));
    }

    #[test]
    fn byte_order_mark_old_keys_and_bad_values() {
        let s = Settings::from_ini("\u{feff}language = id\r\nconsole = series-x\r\n");
        assert_eq!(s.language, Lang::Id);
        assert_eq!(s.console, Console::SeriesX);
        // An older csr.ini (other keys, unknown options) gives a fair config.
        let old = Settings::from_ini(
            "upscaler = fsr\nrender_scale = 0.5\nswitch.coalesce_sends = on\nconsole = series-q\noption.nope = on\n",
        );
        assert_eq!(old.console, Console::SeriesS);
        assert!(old.options.is_empty());
        // An option saved as off stays off.
        let off = Settings::from_ini("option.mmcss = off\n");
        assert!(off.options.is_empty());
    }
}
