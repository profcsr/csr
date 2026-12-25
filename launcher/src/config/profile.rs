//! The player's own profile for the native program: his daily choices on
//! top of csr's defaults.
//!
//! csr's defaults are a declared console preset (Series S or Series X: the
//! console's resolution, the title's own upscaler, no frame generation).
//! A profile is a short list of the native program's switches that differ
//! from it (frame cap, upscaler, densities, frame generation, input). It is
//! off until the player turns it on, and every field can be cleared on its
//! own. It is kept in `csr.ini` as `profile.<SWITCH> = <value>` lines and
//! can be read from a PLAY script (`set "NAME=value"` lines, as in
//! `PLAY-CSR.cmd` and `play-local.cmd`).
//!
//! A field the program also has a menu row for (upscaler, frame generation,
//! frame cap, densities, the screen effects) is never set as a variable: a
//! variable fixes the row, so the in-game menu could no longer change it.
//! The launcher writes it into the row's file instead (`settings.ini`, or the
//! menu's own `menu_style.ini`) before a start, and reads the files back
//! after the session, so a change made in the game stays the profile's.

use std::collections::BTreeMap;

/// The program's file a menu row lives in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RowFile {
    /// `data\<title id>\settings.ini` (sections `picture`, `untested`).
    Settings,
    /// `data\<title id>\menu_style.ini`, beside it: the F1 menu's own start
    /// rows that are no setting of the program (`aniso`); a start row that is
    /// one (the screen effects, the photos) is kept in `settings.ini` there.
    /// `key = value` lines, no sections.
    Menu,
}

/// How a field's value is written in its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowValue {
    /// The same word.
    Same,
    /// The field's only value (`1`) is this word in the row; any other word
    /// in the row clears the field.
    Flag(&'static str),
}

/// A menu row a field is written to instead of a variable.
#[derive(Clone, Copy, Debug)]
pub struct Row {
    pub file: RowFile,
    /// The `settings.ini` section (empty for the menu's file).
    pub section: &'static str,
    pub key: &'static str,
    pub value: RowValue,
    /// The words the row takes (`None`: every value the field takes). A
    /// value the row does not offer is set as the variable instead.
    pub takes: Option<&'static [&'static str]>,
}

const fn row(key: &'static str) -> Option<Row> {
    Some(Row {
        file: RowFile::Settings,
        section: "picture",
        key,
        value: RowValue::Same,
        takes: None,
    })
}

const fn row_of(key: &'static str, takes: &'static [&'static str]) -> Option<Row> {
    Some(Row {
        file: RowFile::Settings,
        section: "picture",
        key,
        value: RowValue::Same,
        takes: Some(takes),
    })
}

const fn flag(key: &'static str, word: &'static str) -> Option<Row> {
    Some(Row {
        file: RowFile::Settings,
        section: "picture",
        key,
        value: RowValue::Flag(word),
        takes: None,
    })
}

/// The draw distances the program's row offers.
const DRAW_ROW: &[&str] = &[
    "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%", "125%", "150%",
];
/// The crowd and traffic densities the program's rows offer.
const DENSITY_ROW: &[&str] = &[
    "0%", "10%", "25%", "40%", "50%", "65%", "75%", "85%", "100%", "125%", "150%",
];
/// The frame generators the program's row offers (`frame_generator` of its
/// settings: dlss, fsr, xess, mvfg and DittoSR's).
const GENERATOR_ROW: &[&str] = &["dlss", "fsr", "xess", "mvfg", "ditto"];

/// What a field accepts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// One of a fixed list.
    Values(&'static [&'static str]),
    /// A share from `min`% to `max`%, written as `70%`.
    Percent { min: u32, max: u32 },
    /// A folder or a line of text (one line, no `"`).
    Text,
}

/// One field of a profile.
#[derive(Clone, Copy, Debug)]
pub struct Field {
    /// The native program's switch.
    pub var: &'static str,
    pub kind: Kind,
    /// Differs from the preset's picture or pace (shown as such).
    pub picture: bool,
    /// Turns frame generation on: off in the preset (gate G3), and off in
    /// a safe start.
    pub frame_generation: bool,
    /// The program's menu row for it (written there, never as a variable).
    pub row: Option<Row>,
    /// Shown under "More fields" (unless it is set): the rows of the
    /// native program beyond the daily few.
    pub more: bool,
}

const fn values(var: &'static str, v: &'static [&'static str], picture: bool) -> Field {
    Field {
        var,
        kind: Kind::Values(v),
        picture,
        frame_generation: false,
        row: None,
        more: false,
    }
}

const fn percent(var: &'static str, min: u32, max: u32) -> Field {
    Field {
        var,
        kind: Kind::Percent { min, max },
        picture: true,
        frame_generation: false,
        row: None,
        more: false,
    }
}

const fn text(var: &'static str) -> Field {
    Field {
        var,
        kind: Kind::Text,
        picture: false,
        frame_generation: false,
        row: None,
        more: false,
    }
}

impl Field {
    const fn in_row(mut self, row: Option<Row>) -> Field {
        self.row = row;
        self
    }
    /// Under "More fields".
    const fn more(mut self) -> Field {
        self.more = true;
        self
    }
    /// Left out of a safe start, as frame generation (it reprojects frames
    /// at the present: gate G3).
    const fn like_frame_generation(mut self) -> Field {
        self.frame_generation = true;
        self
    }
}

/// A row of the menu's own file (`menu_style.ini`).
const fn menu_row(key: &'static str) -> Option<Row> {
    Some(Row {
        file: RowFile::Menu,
        section: "",
        key,
        value: RowValue::Same,
        takes: None,
    })
}

/// A title quality key (`settings.ini [untested]`).
const fn untested_row(key: &'static str) -> Option<Row> {
    Some(Row {
        file: RowFile::Settings,
        section: "untested",
        key,
        value: RowValue::Same,
        takes: None,
    })
}

/// A row-only field (the native program has no variable for it): its name
/// is `row:<key>`, never given as a variable ([`vars`] leaves it out).
pub const ROW_ONLY: &str = "row:";

const OFF_ON: &[&str] = &["off", "on"];
const FOV: &[&str] = &[
    "70", "71", "72", "73", "74", "75", "76", "77", "78", "79", "80", "81", "82", "83", "84", "85",
    "86", "87", "88", "89", "90", "91", "92", "93", "94", "95", "96", "97", "98", "99", "100",
    "101", "102", "103", "104", "105", "106", "107", "108", "109", "110", "111", "112", "113",
    "114", "115", "116", "117", "118", "119", "120",
];
const STICK_SCALES: &[&str] = &[
    "25%", "50%", "60%", "70%", "80%", "90%", "100%", "110%", "125%", "150%",
];
const STICK_CURVES: &[&str] = &["linear", "quadratic"];

/// Every field a profile may hold, in display order.
pub const FIELDS: &[Field] = &[
    values(
        "HUSTLER_FRAME_RATE",
        &["30", "40", "60", "120", "144", "240", "unlimited"],
        false,
    )
    .in_row(row("frame_rate")),
    values(
        "HUSTLER_RESOLUTION",
        &[
            "1280x720",
            "1664x936",
            "1920x1080",
            "2560x1440",
            "3840x2160",
        ],
        true,
    )
    .in_row(row("resolution")),
    values("HUSTLER_UPSCALER", &["off", "fsr", "xess", "dlss"], true).in_row(row("upscaler")),
    values(
        "HUSTLER_UPSCALER_SCALE",
        &[
            "native",
            "ultra quality",
            "quality",
            "balanced",
            "performance",
            "ultra performance",
        ],
        true,
    )
    .in_row(row("upscaler_mode")),
    values("HUSTLER_ANISO", &["2", "4", "8", "16"], true).in_row(Some(Row {
        file: RowFile::Menu,
        section: "",
        key: "aniso",
        value: RowValue::Same,
        takes: None,
    })),
    percent("HUSTLER_DRAW_DISTANCE", 20, 150).in_row(row_of("draw_distance", DRAW_ROW)),
    percent("HUSTLER_CROWD_DENSITY", 0, 150).in_row(row_of("crowd_density", DENSITY_ROW)),
    percent("HUSTLER_TRAFFIC_DENSITY", 0, 150).in_row(row_of("traffic_density", DENSITY_ROW)),
    // The screen effects: the settings file's own rows (the F10 menu's), `off` leaves one out.
    values("HUSTLER_NO_VIGNETTE", &["1"], true).in_row(flag("vignette", "off")),
    values("HUSTLER_NO_AIM_VIGNETTE", &["1"], true).in_row(flag("aim_vignette", "off")),
    values("HUSTLER_NO_HEAT_HAZE", &["1"], true).in_row(flag("heat_haze", "off")),
    Field {
        var: "HUSTLER_FRAME_GENERATION",
        kind: Kind::Values(&["2x", "3x", "4x"]),
        picture: true,
        frame_generation: true,
        row: row("frame_generation"),
        more: false,
    },
    values(
        "HUSTLER_FRAME_GENERATOR",
        &["xess", "fsr", "dlss", "mvfg", "ditto"],
        true,
    )
    .in_row(row_of("frame_generator", GENERATOR_ROW)),
    values("LARP_SHIFT_SPRINT_TOGGLE", &["1"], false),
    values("LARP_PAD_FIRST_PERSON", &["stick_clicks"], false),
    text("HUSTLER_SDL_PATH"),
    // DittoSR's FidelityFX library, when not in `dittosr\` beside the program.
    text("LARP_DITTOSR_PATH"),
    text("SDL_GAMECONTROLLERCONFIG"),
    // sov87's weather progression and season fix (no row: a variable).
    values("HUSTLER_WEATHER_FIX", &["1"], true),
    // ---- More fields: every other row of the native program a player may
    // choose for himself (written into its row, as above). ----
    values("HUSTLER_DISPLAY_MODE", &["borderless", "windowed"], false)
        .in_row(row("display_mode"))
        .more(),
    values("HUSTLER_HDR", OFF_ON, false)
        .in_row(row("hdr"))
        .more(),
    values(
        "HUSTLER_HDR_PAPER_WHITE",
        &["80", "100", "150", "200", "250", "300", "400", "500"],
        false,
    )
    .in_row(menu_row("hdr_paper_white"))
    .more(),
    values(
        "HUSTLER_HDR_MAX_NITS",
        &["auto", "400", "600", "800", "1000", "1500", "2000", "4000"],
        false,
    )
    .in_row(menu_row("hdr_max_nits"))
    .more(),
    values("row:sync_interval", &["1", "2", "3", "4"], false)
        .in_row(row("sync_interval"))
        .more(),
    values(
        "HUSTLER_ASPECT",
        &["16:9", "16:10", "21:9", "32:9", "4:3"],
        false,
    )
    .in_row(row("aspect_ratio"))
    .more(),
    values("HUSTLER_SUPERSAMPLING", &["off", "1.25", "1.5", "2"], true)
        .in_row(row("supersampling"))
        .more(),
    values("HUSTLER_PACE", &["off", "auto", "1", "2", "4"], false)
        .in_row(row("pace"))
        .more(),
    values("HUSTLER_REFLEX", &["off", "on", "boost"], false)
        .in_row(row("reflex"))
        .more(),
    values("LARP_ANTILAG2", OFF_ON, false)
        .in_row(row("antilag2"))
        .more(),
    values("HUSTLER_FRAME_WARP", OFF_ON, true)
        .in_row(row("frame_warp"))
        .like_frame_generation()
        .more(),
    values("LARP_FSR_FG_SWAPCHAIN", OFF_ON, false)
        .in_row(row("fsr_fg_swapchain"))
        .more(),
    values(
        "HUSTLER_SHARPENING",
        &[
            "off", "0.1", "0.2", "0.3", "0.4", "0.5", "0.6", "0.7", "0.8", "0.9", "1",
        ],
        true,
    )
    .in_row(row("upscaler_sharpening"))
    .more(),
    values("HUSTLER_SHARPENER", &["rcas", "cas", "nis"], true)
        .in_row(row("upscaler_sharpener"))
        .more(),
    values(
        "HUSTLER_TEXTURE_DETAIL",
        &["full", "1 level down", "2 levels down"],
        true,
    )
    .in_row(row("texture_detail"))
    .more(),
    values("row:motion_blur", OFF_ON, true)
        .in_row(row("motion_blur"))
        .more(),
    values("HUSTLER_DEPTH_OF_FIELD", OFF_ON, true)
        .in_row(row("depth_of_field"))
        .more(),
    values("HUSTLER_DARK_EDGES", OFF_ON, true)
        .in_row(row("dark_edges"))
        .more(),
    values("HUSTLER_SCREEN_OVERLAY", OFF_ON, true)
        .in_row(row("screen_overlay"))
        .more(),
    values("HUSTLER_LENS_FLARE", OFF_ON, true)
        .in_row(row("lens_flare"))
        .more(),
    values(
        "HUSTLER_EXPOSURE",
        &["-1.0", "-0.5", "-0.25", "0.0", "+0.25", "+0.5", "+1.0"],
        true,
    )
    .in_row(row("exposure"))
    .more(),
    values(
        "HUSTLER_SHADOW_LIFT",
        &[
            "off", "10%", "20%", "30%", "40%", "50%", "60%", "70%", "80%", "90%", "100%",
        ],
        true,
    )
    .in_row(row("shadow_lift"))
    .more(),
    values("HUSTLER_FIRST_PERSON", OFF_ON, false)
        .in_row(row("first_person"))
        .more(),
    values("row:first_person_fov", FOV, false)
        .in_row(row("first_person_fov"))
        .more(),
    values(
        "HUSTLER_HUD_SCALE",
        &["50%", "75%", "100%", "125%", "150%"],
        false,
    )
    .in_row(row("hud_scale"))
    .more(),
    values(
        "HUSTLER_HUD_PLACEMENT",
        &["centered", "screen edges"],
        false,
    )
    .in_row(row("hud_placement"))
    .more(),
    values("HUSTLER_WEATHER", &["game", "rain", "varied"], true)
        .in_row(row("weather"))
        .more(),
    values(
        "HUSTLER_RAY_TRACING",
        &["hardware", "software", "off"],
        true,
    )
    .in_row(row("ray_tracing"))
    .more(),
    values("HUSTLER_DISTANT_RT_SHADOWS", OFF_ON, true)
        .in_row(row("distant_rt_shadows"))
        .more(),
    values("HUSTLER_WATER_LIGHT", OFF_ON, true)
        .in_row(row("water_light"))
        .more(),
    values(
        "row:shadow_soft_shadows",
        &["low", "medium", "high", "ultra"],
        true,
    )
    .in_row(untested_row("shadow_soft_shadows"))
    .more(),
    values("LARP_CULL_AREA", OFF_ON, true)
        .in_row(row("cull_area"))
        .more(),
    values("HUSTLER_SKIP_START", OFF_ON, false)
        .in_row(row("skip_start"))
        .more(),
    values("HUSTLER_PAUSE_IDLE_SECS", &["off", "1 min", "5 min"], false)
        .in_row(row("pause_idle"))
        .more(),
    values("HUSTLER_KEEP_AWAKE", OFF_ON, false)
        .in_row(row("keep_awake"))
        .more(),
    values("HUSTLER_DARK_TITLE", &["off", "on", "auto"], false)
        .in_row(row("dark_title"))
        .more(),
    values(
        "HUSTLER_DSP_GAIN",
        &["100%", "150%", "200%", "300%", "400%"],
        false,
    )
    .in_row(row("dsp_gain"))
    .more(),
    // The card's memory (the native program's menu rows and its S1 reserve):
    // fields of this PC, never in a share code.
    values(
        "HUSTLER_CARD_BUDGET_MB",
        &["4096", "6144", "8192", "10240", "12288"],
        false,
    )
    .in_row(menu_row("card_budget"))
    .more(),
    values(
        "HUSTLER_STREAM_BUDGET_MB",
        &["2000", "2200", "2500", "3000", "4000", "5000", "6000"],
        false,
    )
    .in_row(menu_row("stream_budget"))
    .more(),
    values(
        "HUSTLER_RAM_TRIM",
        &["driver-cache", "soft", "whole", "off"],
        false,
    )
    .in_row(menu_row("ram_trim"))
    .more(),
    values("LARP_VRAM_RESERVE", &["1", "0"], false).more(),
    values("row:left_stick_sensitivity", STICK_SCALES, false)
        .in_row(row("left_stick_sensitivity"))
        .more(),
    values("row:left_stick_curve", STICK_CURVES, false)
        .in_row(row("left_stick_curve"))
        .more(),
    values("row:right_stick_sensitivity", STICK_SCALES, false)
        .in_row(row("right_stick_sensitivity"))
        .more(),
    values("row:right_stick_curve", STICK_CURVES, false)
        .in_row(row("right_stick_curve"))
        .more(),
];

/// The field of a switch, by its name (`HUSTLER_*`, any case).
pub fn field(var: &str) -> Option<&'static Field> {
    let var = var.trim();
    FIELDS.iter().find(|f| f.var.eq_ignore_ascii_case(var))
}

impl Field {
    /// The i18n key of the field's name (`profile.<var>`).
    pub fn title_key(&self) -> String {
        format!("profile.{}", self.var)
    }

    /// `value` as kept, when this field accepts it.
    pub fn accept(&self, value: &str) -> Option<String> {
        let v = value.trim();
        if v.is_empty() {
            return None;
        }
        match self.kind {
            Kind::Values(list) => list
                .iter()
                .find(|x| x.eq_ignore_ascii_case(v))
                .map(|x| x.to_string()),
            Kind::Percent { min, max } => {
                let n: u32 = v.trim_end_matches('%').trim().parse().ok()?;
                (min..=max).contains(&n).then(|| format!("{n}%"))
            }
            Kind::Text => {
                (!v.contains(['"', '\n', '\r']) && v.len() <= 1024).then(|| v.to_string())
            }
        }
    }

    /// The values a select offers (percent fields in steps of 5).
    pub fn choices(&self) -> Vec<String> {
        match self.kind {
            Kind::Values(list) => list.iter().map(|s| s.to_string()).collect(),
            Kind::Percent { min, max } => (min..=max).step_by(5).map(|n| format!("{n}%")).collect(),
            Kind::Text => Vec::new(),
        }
    }

    /// The row word for `value`, when this field has a row that takes it.
    pub fn row_word(&self, value: &str) -> Option<String> {
        let row = self.row?;
        let word = match row.value {
            RowValue::Same => value.to_string(),
            RowValue::Flag(w) => w.to_string(),
        };
        match row.takes {
            Some(list) if !list.iter().any(|x| x.eq_ignore_ascii_case(&word)) => None,
            _ => Some(word),
        }
    }

    /// The field's value for a row's `word` (`None`: the field is cleared,
    /// the row is at the program's own value).
    pub fn from_row(&self, word: &str) -> Option<String> {
        let row = self.row?;
        let w = word.trim();
        match row.value {
            RowValue::Flag(f) => (w == f).then(|| "1".to_string()),
            RowValue::Same => self.accept(w),
        }
    }
}

/// A profile: switch -> value, every entry accepted by its field.
pub type Profile = BTreeMap<&'static str, String>;

/// Sets one field (`None` or a value the field refuses clears it).
pub fn set(profile: &mut Profile, var: &str, value: Option<&str>) {
    let Some(f) = field(var) else {
        return;
    };
    match value.and_then(|v| f.accept(v)) {
        Some(v) => {
            profile.insert(f.var, v);
        }
        None => {
            profile.remove(f.var);
        }
    }
}

/// The profile's entries a start uses, as `(field, value)`. A safe start
/// leaves frame generation out (it relaxes gate G3 and is a common cause of
/// a lost card).
fn used(profile: &Profile, safe: bool) -> impl Iterator<Item = (&'static Field, &String)> {
    FIELDS
        .iter()
        .filter(move |f| !(safe && f.frame_generation))
        .filter_map(|f| profile.get(f.var).map(|v| (f, v)))
        // A generator alone generates nothing; with frame generation left out it is dropped too.
        .filter(move |(f, _)| {
            f.var != "HUSTLER_FRAME_GENERATOR" || (generates_frames(profile) && !safe)
        })
}

/// The variables a start sets from the profile: only fields without a menu
/// row (or a value the row does not offer); the others are [`row_changes`].
pub fn vars(profile: &Profile, safe: bool) -> Vec<(&'static str, String)> {
    used(profile, safe)
        .filter(|(f, v)| f.row_word(v).is_none() && !f.var.starts_with(ROW_ONLY))
        .map(|(f, v)| (f.var, v.clone()))
        .collect()
}

/// One row change: the file, its section, the key and the word.
pub type RowChange = (RowFile, &'static str, &'static str, String);

/// What a start writes into the program's files from the profile: each
/// field with a menu row that takes its value.
pub fn row_changes(profile: &Profile, safe: bool) -> Vec<RowChange> {
    used(profile, safe)
        .filter_map(|(f, v)| {
            let row = f.row?;
            Some((row.file, row.section, row.key, f.row_word(v)?))
        })
        .collect()
}

/// After a session: the profile's row fields take what the files say now
/// (the in-game menu may have changed them). `word(file, key)` reads a row
/// (`None`: no such line). Only fields the profile holds change; returns
/// whether any did.
pub fn sync_from_rows(
    profile: &mut Profile,
    word: impl Fn(RowFile, &str) -> Option<String>,
) -> bool {
    let mut changed = false;
    for f in FIELDS {
        let (Some(row), Some(now)) = (f.row, profile.get(f.var).cloned()) else {
            continue;
        };
        // A value the row does not take was set as a variable: nothing to read back.
        if f.row_word(&now).is_none() {
            continue;
        }
        let Some(w) = word(row.file, row.key) else {
            continue;
        };
        match f.from_row(&w) {
            Some(v) if v != now => {
                profile.insert(f.var, v);
                changed = true;
            }
            Some(_) => {}
            None => {
                profile.remove(f.var);
                changed = true;
            }
        }
    }
    changed
}

/// Frame generation is on in this profile.
pub fn generates_frames(profile: &Profile) -> bool {
    profile.contains_key("HUSTLER_FRAME_GENERATION")
}

/// What a PLAY script (`.cmd`) sets that a profile can hold: its
/// `set "NAME=value"` and `set NAME=value` lines (`%%` read as `%`). Lines
/// that only test or clear a variable, and switches a profile does not
/// hold, are left out; the second value is the number of lines left out.
pub fn from_script(text: &str) -> (Profile, usize) {
    let mut out = Profile::new();
    let mut skipped = 0;
    for raw in text.lines() {
        let line = raw.trim();
        let lower = line.to_ascii_lowercase();
        let Some(rest) = lower.strip_prefix("set ").map(|_| line[4..].trim()) else {
            continue;
        };
        // `set /p`, `set /a`: not a plain value.
        if rest.starts_with('/') {
            continue;
        }
        let body = rest
            .strip_prefix('"')
            .and_then(|r| r.rfind('"').map(|end| &r[..end]))
            .unwrap_or(rest);
        let Some((name, value)) = body.split_once('=') else {
            continue;
        };
        if value.replace("%%", "").contains('%') {
            // Another variable's value (`%CSR_SDL_DIR%`): not known here.
            skipped += 1;
            continue;
        }
        let value = value.replace("%%", "%");
        match field(name).and_then(|f| f.accept(&value).map(|v| (f.var, v))) {
            Some((k, v)) => {
                out.insert(k, v);
            }
            None if name.trim().starts_with("HUSTLER_")
                || name.trim().starts_with("LARP_")
                || name.trim().starts_with("CSR_") =>
            {
                skipped += 1
            }
            None => {}
        }
    }
    (out, skipped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fields_accept_only_their_values() {
        let rate = field("hustler_frame_rate").unwrap();
        assert_eq!(rate.accept(" 30 "), Some("30".into()));
        assert_eq!(rate.accept("31"), None);
        let draw = field("HUSTLER_DRAW_DISTANCE").unwrap();
        assert_eq!(draw.accept("70%"), Some("70%".into()));
        assert_eq!(draw.accept("70"), Some("70%".into()));
        assert_eq!(draw.accept("10%"), None);
        assert_eq!(draw.choices().first().map(String::as_str), Some("20%"));
        let sdl = field("SDL_GAMECONTROLLERCONFIG").unwrap();
        assert!(sdl.accept("030000,Pad,a:b1,").is_some());
        assert_eq!(sdl.accept("x\"y"), None);
        assert!(field("HUSTLER_NOT_A_FIELD").is_none(), "only known fields");
    }

    #[test]
    fn a_safe_start_leaves_frame_generation_out() {
        let mut p = Profile::new();
        set(&mut p, "HUSTLER_FRAME_RATE", Some("30"));
        set(&mut p, "HUSTLER_FRAME_GENERATION", Some("2x"));
        set(&mut p, "HUSTLER_FRAME_GENERATOR", Some("xess"));
        assert!(generates_frames(&p));
        fn keys(p: &Profile, safe: bool) -> Vec<&'static str> {
            row_changes(p, safe)
                .into_iter()
                .map(|(_, _, k, _)| k)
                .chain(vars(p, safe).into_iter().map(|(k, _)| k))
                .collect()
        }
        assert_eq!(
            keys(&p, false),
            ["frame_rate", "frame_generation", "frame_generator"]
        );
        assert_eq!(keys(&p, true), ["frame_rate"]);
        set(&mut p, "HUSTLER_FRAME_GENERATION", None);
        assert!(!generates_frames(&p));
        assert!(keys(&p, false).iter().all(|k| *k != "frame_generator"));
    }

    #[test]
    fn fields_with_a_menu_row_are_written_there_never_as_variables() {
        let mut p = Profile::new();
        set(&mut p, "HUSTLER_UPSCALER", Some("xess"));
        set(&mut p, "HUSTLER_UPSCALER_SCALE", Some("quality"));
        set(&mut p, "HUSTLER_FRAME_GENERATION", Some("2x"));
        set(&mut p, "HUSTLER_FRAME_GENERATOR", Some("xess"));
        set(&mut p, "HUSTLER_DRAW_DISTANCE", Some("70%"));
        set(&mut p, "HUSTLER_CROWD_DENSITY", Some("73%"));
        set(&mut p, "HUSTLER_NO_VIGNETTE", Some("1"));
        set(&mut p, "HUSTLER_ANISO", Some("16"));
        set(&mut p, "LARP_SHIFT_SPRINT_TOGGLE", Some("1"));
        let env: Vec<&str> = vars(&p, false).into_iter().map(|(k, _)| k).collect();
        // A density the row does not offer stays a variable; no-row fields are variables.
        assert_eq!(env, ["HUSTLER_CROWD_DENSITY", "LARP_SHIFT_SPRINT_TOGGLE"]);
        let rows = row_changes(&p, false);
        let has = |file: RowFile, key: &str, word: &str| {
            rows.iter()
                .any(|(f, _, k, w)| *f == file && *k == key && w == word)
        };
        assert!(has(RowFile::Settings, "upscaler", "xess"));
        assert!(has(RowFile::Settings, "upscaler_mode", "quality"));
        assert!(has(RowFile::Settings, "frame_generation", "2x"));
        assert!(has(RowFile::Settings, "frame_generator", "xess"));
        assert!(has(RowFile::Settings, "draw_distance", "70%"));
        assert!(has(RowFile::Settings, "vignette", "off"));
        assert!(has(RowFile::Menu, "aniso", "16"));
        assert!(rows.iter().all(|(_, _, k, _)| *k != "crowd_density"));
        // A safe start writes no frame generation (the start sets it off).
        let safe = row_changes(&p, true);
        assert!(safe.iter().all(|(_, _, k, _)| !k.starts_with("frame_gen")));
        // Every generator is a word of the row (mvfg too): never the variable.
        set(&mut p, "HUSTLER_FRAME_GENERATOR", Some("mvfg"));
        assert!(
            vars(&p, false)
                .iter()
                .all(|(k, _)| *k != "HUSTLER_FRAME_GENERATOR")
        );
        assert!(
            row_changes(&p, false)
                .iter()
                .any(|(_, _, k, w)| *k == "frame_generator" && w == "mvfg")
        );
    }

    #[test]
    fn a_change_made_in_the_game_becomes_the_profiles() {
        let mut p = Profile::new();
        set(&mut p, "HUSTLER_FRAME_GENERATION", Some("2x"));
        set(&mut p, "HUSTLER_UPSCALER", Some("fsr"));
        set(&mut p, "HUSTLER_NO_VIGNETTE", Some("1"));
        set(&mut p, "HUSTLER_FRAME_RATE", Some("60"));
        let files = |file: RowFile, key: &str| -> Option<String> {
            match (file, key) {
                (RowFile::Settings, "frame_generation") => Some("off".into()),
                (RowFile::Settings, "upscaler") => Some("xess".into()),
                (RowFile::Settings, "vignette") => Some("on".into()),
                _ => None,
            }
        };
        assert!(sync_from_rows(&mut p, files));
        assert!(!generates_frames(&p), "turned off in the game");
        assert_eq!(p.get("HUSTLER_UPSCALER").map(String::as_str), Some("xess"));
        assert!(
            !p.contains_key("HUSTLER_NO_VIGNETTE"),
            "the effect is back on"
        );
        assert_eq!(
            p.get("HUSTLER_FRAME_RATE").map(String::as_str),
            Some("60"),
            "no line: kept"
        );
        assert!(!sync_from_rows(&mut p, files));
    }

    #[test]
    fn a_play_script_gives_its_profile_lines() {
        let script = "@echo off\r\n\
            set \"HUSTLER_CONSOLE=series-x\"\r\n\
            set \"HUSTLER_NOT_A_FIELD=1\"\r\n\
            set \"HUSTLER_FRAME_GENERATOR=\"\r\n\
            set \"HUSTLER_FRAME_RATE=30\"\r\n\
            set \"HUSTLER_UPSCALER_SCALE=balanced\"\r\n\
            set \"HUSTLER_DRAW_DISTANCE=70%%\"\r\n\
            set \"HUSTLER_FRAME_GENERATION=2x\"\r\n\
            set \"HUSTLER_FRAME_GENERATOR=xess\"\r\n\
            set \"LARP_SHIFT_SPRINT_TOGGLE=1\"\r\n\
            set LARP_PAD_FIRST_PERSON=stick_clicks\r\n\
            if defined CSR_SDL_DIR set \"HUSTLER_SDL_PATH=%CSR_SDL_DIR%\"\r\n\
            set /p WAS=<\"%ID%\"\r\n\
            rem set \"HUSTLER_ANISO=16\"\r\n";
        let (p, skipped) = from_script(script);
        assert_eq!(p.get("HUSTLER_FRAME_RATE").map(String::as_str), Some("30"));
        assert_eq!(
            p.get("HUSTLER_DRAW_DISTANCE").map(String::as_str),
            Some("70%")
        );
        assert_eq!(
            p.get("HUSTLER_UPSCALER_SCALE").map(String::as_str),
            Some("balanced")
        );
        assert_eq!(
            p.get("LARP_PAD_FIRST_PERSON").map(String::as_str),
            Some("stick_clicks")
        );
        assert!(p.contains_key("HUSTLER_FRAME_GENERATION"));
        // The preset's own lines and the never-on ones are not profile fields.
        assert!(!p.contains_key("HUSTLER_CONSOLE") && !p.contains_key("HUSTLER_SDL_PATH"));
        assert!(
            !p.contains_key("HUSTLER_ANISO"),
            "a comment is not a setting"
        );
        // HUSTLER_CONSOLE, an unknown name and an empty value are not held (the SDL line is
        // a test, not a plain set).
        assert_eq!(skipped, 3);
        // The native program's new names for its switches are the same fields.
        let (p, skipped) =
            from_script("set \"HUSTLER_FRAME_RATE=60\"\r\nset \"HUSTLER_CONSOLE=series-s\"\r\n");
        assert_eq!(p.get("HUSTLER_FRAME_RATE").map(String::as_str), Some("60"));
        assert_eq!(skipped, 1);
    }
}
