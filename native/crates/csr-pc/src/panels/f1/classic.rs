//! F10 in csr's look: the larp menu's classic panel (`crate::panels::csr::classic`), with the larp menu's four pages (Picture,
//! Controls, Untested, Pad: [`pages`]) over every row of this menu, and the larp menu's keys: up and down move, left and right
//! (and the page keys) go to the page before or after, Enter (A) takes a value to be chosen in `< >` (up, down, left and right
//! step over the values this card cannot run, Enter sets it, Esc cancels, Space the default), Space (X) puts the row back to its
//! default, Esc (B) closes. A row with no values of its own (an action, a key to bind, a preset list) does on Enter what it does in
//! the new look, which still draws what only it has (a list to pick from, a text box, a question).
//!
//! F1 opens the new look, the engine's menu (`super::super::opened_with`); F10 and a pad's combination open this one, unless its
//! Menu style row (the larp menu's, in both looks) asks for the new look there too.
//!
//! From larp (larp-hle `settings/menu.rs` `classic_panel`, `controls_panel`, `pad_panel`, and `settings/avail.rs`), GPL-3.0.

use std::sync::{Arc, Mutex, PoisonError};

use crate::panels::csr::classic::{self as sheet, Line as SheetLine, Sheet, When as SheetWhen};
use crate::panels::csr::Tone;
use crate::panels::f1::base::core::i18n;
use crate::panels::f1::base::game::settings::{Page, When};
use crate::panels::f1::base::modules::gameinput::mouse;

use super::menu::{self, BACK, CONFIRM, DOWN, LEFT, NEXT_PAGE, PREV_PAGE, RESET, RIGHT, UP};
use super::{Item, Line, Section, State, Tab, rows, set_to, start_now, studio, tabs, values_of, view};

/// The larp menu's pages, as message keys of their names (larp's `PAGE_NAMES`).
pub(in crate::panels::f1) const PAGES: [&str; 4] = ["menu.page.picture", "look.tab.controls", "menu.page.untested", "menu.page.pad"];
const PICTURE: usize = 0;
const CONTROLS: usize = 1;
const UNTESTED: usize = 2;
const PAD: usize = 3;

/// The sections of csr's Controls tab whose rows are the Pad page's (the rest of the tab is the Controls page's).
const PAD_SECTIONS: [&str; 4] = ["look.section.pad", "look.section.vibration", "look.section.pad_bindings", "look.section.sticks"];
/// The sections whose rows come after the larp menu's own rows at the end of Picture (the menu's own rows and files).
const MENU_SECTIONS: [&str; 3] = ["look.section.menu", "look.section.folders", "look.section.support"];
/// The rows the larp menu's Picture page ends with, in its order (style, export, import, recommend, fair, the benchmarks).
const PICTURE_LAST: [Item; 7] = [Item::Style, Item::Export, Item::Import, Item::AutoDetect, Item::Fair, Item::Bench(true), Item::Bench(false)];
/// The start options the larp menu's Controls page has, after the profile and mouse and keyboard, in its order.
const CONTROLS_STARTS: [&str; 4] = ["sensitivity", "invert_y", "wheel_invert", "vehicle_auto_center"];
/// The start options the larp menu's Pad page begins with, after the pad's line: button names, vibration.
const PAD_STARTS: [&str; 2] = ["prompts", "vibration_strength"];

/// The first line shown, per page.
static TOPS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Whether F10 shows the classic panel: in csr's look, unless F1 opened the menu or the Menu style row asks for the new look.
pub(in crate::panels::f1) fn on(s: &State) -> bool {
    crate::panels::csr::on() && !super::super::engine_look() && menu::classic_style(s)
}

/// The cursor of the look that is not shown (its tab and its rows), kept while the other shows: the classic panel's pages and the
/// new look's tabs are other lists. The first: which look the menu's cursor is of now.
static CURSORS: Mutex<(Option<bool>, [(usize, Vec<usize>); 2])> = Mutex::new((None, [(0, Vec::new()), (0, Vec::new())]));

/// The menu's cursor is the shown look's: where it was left in that look, after the other showed (the style row, F1 after F10).
pub(in crate::panels::f1) fn settle(s: &mut State) {
    let now = on(s);
    let mut c = CURSORS.lock().unwrap_or_else(PoisonError::into_inner);
    match c.0 {
        Some(was) if was == now => return,
        Some(was) => {
            c.1[usize::from(was)] = (s.menu.look.tab, std::mem::take(&mut s.menu.look.row));
            let (tab, row) = std::mem::take(&mut c.1[usize::from(now)]);
            s.menu.look.tab = tab;
            s.menu.look.row = row;
            s.menu.look.top = None;
            s.menu.edit = None;
        }
        None => {}
    }
    c.0 = Some(now);
}

/// Whether the new look has something up that only it draws and answers: a list, a question, the text box, the studio,
/// the search, its bar.
pub(in crate::panels::f1) fn modal(s: &State) -> bool {
    let p = &s.menu.look;
    p.choosing.is_some()
        || p.ask_reset
        || p.bar.is_some()
        || p.shortcut.is_some()
        || p.open.is_some()
        || p.search.is_some()
        || studio::active(s)
        || super::super::tools::list_open()
}

/// The larp menu's Picture page's options in its order (larp-game `settings.rs` `SETTINGS`, those of `Page::Picture`).
const LARP_PICTURE: &[&str] = &[
    "language", "resolution", "frame_rate", "upscaler", "upscaler_mode", "ray_reconstruction", "rr_preset", "rr_raw",
    "neural_rendering", "neural_rendering_scale", "neural_rendering_intensity", "neural_rendering_structure", "neural_rendering_tone",
    "neural_rendering_skin", "neural_rendering_auto_mask", "fsr_ray_regen", "gi_disocclusion_fix", "upscaler_sharpening",
    "hud_placement", "hud_scale", "exposure", "hdr", "hdr_paper_white", "hdr_peak_nits", "hdr_black_level", "hdr_brightness", "frame_generation", "frame_generator", "frame_warp",
    "frame_warp_reach", "frame_warp_stick_rate", "frame_warp_mouse_calibration", "frame_warp_timing", "xell_tick", "fsr_fg_swapchain", "reflex",
    "antilag2", "texture_detail", "texture_bias", "nvapi_cvv", "first_person", "fov_third_on_foot", "fov_third_vehicle", "fov_first_on_foot",
    "fov_first_vehicle", "left_stick_sensitivity", "left_stick_curve", "right_stick_sensitivity", "right_stick_curve", "stick_dead_zone", "draw_scale",
    "crowd_density", "traffic_density", "vignette", "film_grain", "lens_flares", "perf_alerts", "alert_frames", "alert_vram", "alert_shaders",
    "alert_hitches", "alert_cpu", "alert_integrity", "alert_runtime", "optiscaler", "letterbox", "background_fps", "ds_speaker",
    "ds_speaker_gain", "ds_police_radio", "achievements", "achievement_toasts", "weather_fix", "scaling_mode", "taa", "motion_blur",
    "motion_blur_limit", "motion_blur_scale", "gamma", "sync_interval", "texture_upgrades_a_frame",
];

/// The options csr keeps under another key than the larp menu's (larp's key, csr's), so that they stand in larp's place.
const LARP_NAMES: &[(&str, &str)] = &[
    ("draw_scale", "draw_distance"),
    ("texture_bias", "mip_bias"),
    ("lens_flares", "lens_flare"),
    ("letterbox", "cutscene_bars"),
    ("hdr_peak_nits", "hdr_max_nits"),
];

/// The DLSS 5 card's rows (`dlss5.ini`, [`super::super::neural`]) by the larp menu's keys for the same settings; the card's rows larp
/// had none for (preset, style, interface) stand after its last one.
const LARP_NEURAL: &[(&str, &str)] = &[
    ("enabled", "neural_rendering"),
    ("intensity", "neural_rendering_intensity"),
    ("structure", "neural_rendering_structure"),
    ("tone", "neural_rendering_tone"),
    ("skin", "neural_rendering_skin"),
    ("mask", "neural_rendering_auto_mask"),
];

/// The larp menu's place of an option among its Picture page's ([`LARP_PICTURE`]), by its key or the key of the setting a start
/// option is ([`LARP_NAMES`] where csr's key is another), or of a row of the DLSS 5 card ([`LARP_NEURAL`]).
fn larp_rank(s: &State, item: Item) -> Option<usize> {
    let key = match item {
        Item::Opt(o) => s.opts[o].def.key,
        Item::Start(i) => super::super::extra::STARTS[i].key,
        Item::Neural(k) => LARP_NEURAL.iter().find(|(of, _)| *of == k).map_or("neural_rendering_auto_mask", |(_, larp)| larp),
        _ => return None,
    };
    let key = LARP_NAMES.iter().find(|(_, ours)| *ours == key).map_or(key, |(larp, _)| larp);
    LARP_PICTURE.iter().position(|&k| k == key)
}

/// Which of the larp menu's pages a row is on, by what it is and, for a row of the engine's, the tab and section it is in.
fn page_of(s: &State, tab: &str, section: &str, item: Item) -> usize {
    match item {
        // An option: the page the larp menu has it on (every option it has is one of its own).
        Item::Opt(o) if s.opts[o].def.page == Page::Untested => UNTESTED,
        Item::Opt(_) => PICTURE,
        Item::Profile | Item::Mnk | Item::KeyboardDriving | Item::Bind(_) | Item::ResetControls | Item::KeybindPresets | Item::ExportControls | Item::ImportControls => CONTROLS,
        Item::PadInfo | Item::PadBind(_) | Item::PadFind | Item::PadMap => PAD,
        _ if tab == "look.tab.controls" && PAD_SECTIONS.contains(&section) => PAD,
        _ if tab == "look.tab.controls" => CONTROLS,
        _ => PICTURE,
    }
}

/// The menu's tabs (`tabs`, every row once) as the larp menu's four pages, each one list with no headings: Picture has larp's
/// options in larp's order, then the engine's rows larp never had (in csr's tab order), then larp's last rows (Menu style,
/// export, import, recommend, fair test, benchmarks) and the menu's other rows; Controls larp's mouse and keyboard rows, the
/// engine's others, the key bindings and the presets and reset; Untested larp's untested options; Pad the pad's line, its button
/// names and vibration, the engine's other pad rows, then the pad's buttons.
pub(super) fn pages(s: &State, tabs: Vec<Tab>) -> Vec<Tab> {
    let mut seen: Vec<Item> = Vec::new();
    let mut on: [Vec<(Item, bool)>; 4] = Default::default();
    for t in &tabs {
        for section in &t.sections {
            for &item in &section.items {
                if seen.contains(&item) {
                    continue;
                }
                seen.push(item);
                on[page_of(s, t.name, section.title, item)].push((item, MENU_SECTIONS.contains(&section.title)));
            }
        }
    }
    let start = |item: Item| match item {
        Item::Start(i) => Some(super::super::extra::STARTS[i].key),
        _ => None,
    };
    // Picture.
    let mut ranked: Vec<(usize, Item)> = on[PICTURE].iter().filter_map(|&(item, _)| larp_rank(s, item).map(|r| (r, item))).collect();
    ranked.sort_by_key(|&(r, _)| r);
    let mut picture: Vec<Item> = ranked.iter().map(|&(_, item)| item).collect();
    picture.extend(on[PICTURE].iter().filter(|&&(item, menu)| !menu && larp_rank(s, item).is_none() && !PICTURE_LAST.contains(&item)).map(|&(item, _)| item));
    picture.extend(PICTURE_LAST.iter().copied().filter(|item| seen.contains(item)));
    picture.extend(on[PICTURE].iter().filter(|&&(item, menu)| menu && larp_rank(s, item).is_none() && !PICTURE_LAST.contains(&item)).map(|&(item, _)| item));
    // Controls.
    let controls_first = |item: &Item| matches!(item, Item::Profile | Item::Mnk | Item::KeyboardDriving) || start(*item).is_some_and(|k| CONTROLS_STARTS.contains(&k));
    let controls_last = |item: &Item| matches!(item, Item::Bind(_) | Item::ExportControls | Item::ImportControls | Item::KeybindPresets | Item::ResetControls);
    let has = |item: &Item| on[CONTROLS].iter().any(|(i, _)| i == item);
    let mut controls: Vec<Item> = [Item::Profile, Item::Mnk].into_iter().filter(has).collect();
    for key in CONTROLS_STARTS {
        controls.extend(on[CONTROLS].iter().map(|&(i, _)| i).filter(|&i| start(i) == Some(key)));
    }
    controls.extend([Item::KeyboardDriving].into_iter().filter(has));
    controls.extend(on[CONTROLS].iter().map(|&(i, _)| i).filter(|i| !controls_first(i) && !controls_last(i)));
    controls.extend(on[CONTROLS].iter().map(|&(i, _)| i).filter(|i| matches!(i, Item::Bind(_))));
    controls.extend([Item::ExportControls, Item::ImportControls, Item::KeybindPresets, Item::ResetControls].into_iter().filter(has));
    // Untested: in the options' order.
    let untested: Vec<Item> = on[UNTESTED].iter().map(|&(i, _)| i).collect();
    // Pad.
    let mut pad = vec![Item::PadInfo];
    for key in PAD_STARTS {
        pad.extend(on[PAD].iter().map(|&(i, _)| i).filter(|&i| start(i) == Some(key)));
    }
    let binds = |i: &Item| matches!(i, Item::PadFind | Item::PadBind(_));
    pad.extend(on[PAD].iter().map(|&(i, _)| i).filter(|i| !binds(i) && !pad.contains(i)).collect::<Vec<_>>());
    pad.extend(on[PAD].iter().map(|&(i, _)| i).filter(binds));
    [picture, controls, untested, pad]
        .into_iter()
        .zip(PAGES)
        .map(|(items, name)| Tab { name, sections: vec![Section { title: name, items }] })
        .collect()
}

/// The pad in use and its battery as the larp menu's Pad page says it (`csr_input::battery`, looked at anew every five seconds
/// at most), and whether its battery is low.
pub(in crate::panels::f1) fn pad_info() -> (String, bool) {
    let v = csr_input::battery::now();
    if v == u32::MAX {
        return (i18n::text("menu.pad.none").to_owned(), false);
    }
    let mut out = match (v >> 12) & 0xF {
        1 => "Xbox",
        2 => "PlayStation",
        _ => i18n::text("menu.pad.info.label"),
    }
    .to_owned();
    let percent = v & 0xFF;
    let power = (v >> 8) & 0xF;
    if percent <= 100 {
        out.push_str(&format!("  {}{percent}%", if v & 1 << 16 != 0 { "~" } else { "" }));
    }
    if let Some(key) = match power {
        2 => Some("menu.pad.charging"),
        3 => Some("menu.pad.full"),
        4 => Some("menu.pad.wired"),
        _ => None,
    } {
        out.push_str("  ");
        out.push_str(i18n::text(key));
    }
    (out, percent <= 20 && power == 1)
}

// ---------------------------------------------------------------- what this card can run

/// The card's maker, as far as it is known (larp's `avail::Gpu`). csr never runs on Intel's cards: one is told apart only so
/// that what is NVIDIA's or AMD's alone is greyed on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::panels::f1) enum Card {
    Nvidia,
    Amd { rdna4: bool },
    Intel,
    Unknown,
}

impl Card {
    fn of(vendor: u32, device: u32, name: &str) -> Card {
        match vendor {
            0x10DE => Card::Nvidia,
            0x1002 => Card::Amd { rdna4: crate::render::card::arch_of(vendor, device, name).0 == crate::render::card::Arch::Rdna4 },
            0x8086 => Card::Intel,
            _ => Card::Unknown,
        }
    }

    fn not_nvidia(self) -> bool {
        matches!(self, Card::Amd { .. } | Card::Intel)
    }

    fn not_amd(self) -> bool {
        matches!(self, Card::Nvidia | Card::Intel)
    }
}

#[cfg(test)]
static TEST_CARD: Mutex<Card> = Mutex::new(Card::Unknown);

/// This PC's card, asked of DXGI once (no device is made).
fn card() -> Card {
    #[cfg(test)]
    return *TEST_CARD.lock().unwrap_or_else(PoisonError::into_inner);
    #[cfg(not(test))]
    {
        static CARD: std::sync::OnceLock<Card> = std::sync::OnceLock::new();
        *CARD.get_or_init(|| match crate::render::figures::card_ids() {
            Some((vendor, device, _)) => Card::of(vendor, device, &crate::render::figures::card_name().unwrap_or_default()),
            None => Card::Unknown,
        })
    }
}

/// What a value's rule needs of the PC and of the other options.
#[derive(Clone, Copy, Debug)]
pub(in crate::panels::f1) struct Facts<'a> {
    pub(in crate::panels::f1) card: Card,
    /// The upscaler that answers: `off`, `dlss`, `fsr`, `xess`, `dittosr`.
    pub(in crate::panels::f1) upscaler: &'a str,
    /// The frame generator chosen, if one is.
    pub(in crate::panels::f1) generator: Option<&'a str>,
    /// `optiscaler\dxgi.dll` is beside the program.
    pub(in crate::panels::f1) optiscaler: Option<bool>,
    /// AMD's denoiser was found, AMD-signed, and AMD's runtime made one on this card at the start (`render::rayregen`).
    pub(in crate::panels::f1) ray_regen: Option<bool>,
}

/// Whether option `key` at its value `text` (`value` its number) can work on this PC: `Err` with the message key of why not. The
/// larp menu's rule table (`settings/avail.rs` `choice`) on csr's options; a fact not known greys nothing, and an option's
/// default always works (it is not asked here).
pub(in crate::panels::f1) fn rule(key: &str, text: &str, value: f64, f: &Facts) -> Result<(), &'static str> {
    let on = value >= 0.5;
    let nvidia = || if f.card.not_nvidia() { Err("avail.nvidia_only") } else { Ok(()) };
    let amd = || if f.card.not_amd() { Err("avail.amd_only") } else { Ok(()) };
    let upscaler = || if f.upscaler == "off" { Err("avail.needs_upscaler") } else { Ok(()) };
    match key {
        "upscaler" if text == "dlss" => nvidia(),
        "ray_reconstruction" if on => nvidia().and(if f.upscaler == "dlss" { Ok(()) } else { Err("avail.needs_dlss_upscaler") }),
        "rr_preset" => nvidia(),
        "rr_raw" if on => nvidia(),
        "reflex" | "nvapi_cvv" if on => nvidia(),
        "antilag2" | "fsr_fg_swapchain" if on => amd(),
        "frame_generation" if on => upscaler().and(if matches!(f.generator, Some("fsr" | "ditto")) && value > 1.0 { Err("avail.fsr_2x") } else { Ok(()) }),
        "frame_generator" if text == "dlss" => nvidia(),
        "neural_rendering" if on => nvidia().and(upscaler()),
        key if key.starts_with("neural_rendering_") => nvidia(),
        "fsr_ray_regen" if on => match f.card {
            Card::Nvidia | Card::Intel | Card::Amd { rdna4: false } => Err("avail.rdna4_only"),
            _ if f.upscaler != "fsr" => Err("avail.needs_fsr_upscaler"),
            _ if f.ray_regen == Some(false) => Err("avail.ray_regen_missing"),
            _ => Ok(()),
        },
        "optiscaler" if on && f.optiscaler == Some(false) => Err("avail.optiscaler_missing"),
        _ => Ok(()),
    }
}

/// The start options and rows that only NVIDIA's cards run, whatever their value (DLSS's presets and ray reconstruction,
/// DLSS 5).
fn nvidia_row(item: Item) -> bool {
    match item {
        Item::Start(i) => matches!(
            super::super::extra::STARTS[i].key,
            "dlss_preset"
                | "ray_reconstruction"
                | "rr_preset"
                | "rr_raw"
                | "rr_water"
                | "rr_specular_motion"
                | "rr_sanitize_color"
                | "dlss_mask_combine"
                | "dlss_jitter_floor"
                | "dlss_keep_sr"
        ),
        Item::Neural(_) => true,
        _ => false,
    }
}

/// The start options that only AMD's cards run, whatever their value: the clocks' heartbeat behind menus, AMD's denoiser's knobs.
fn amd_row(item: Item) -> bool {
    match item {
        Item::Start(i) => {
            let key = super::super::extra::STARTS[i].key;
            key == "gpu_awake_light" || key.starts_with("ray_regen_")
        }
        _ => false,
    }
}

/// The text of an option's value as its rules read it: what the environment fixed, else the choice, else its default.
fn chosen<'a>(s: &'a State, key: &str, default: &'a str) -> std::borrow::Cow<'a, str> {
    let Some(opt) = s.opts.iter().find(|o| o.def.key == key) else { return default.into() };
    if let Some((text, _)) = &opt.env {
        return text.to_ascii_lowercase().into();
    }
    opt.wanted.map_or(default, |i| opt.def.choices[i].text).into()
}

/// The facts of this PC and of the menu's options now.
fn with_facts<T>(s: &State, then: impl FnOnce(&Facts) -> T) -> T {
    let card = card();
    let asked = chosen(s, "upscaler", "off");
    // Auto: DLSS where the card is NVIDIA's, else FSR.
    let upscaler = match asked.as_ref() {
        "auto" if card == Card::Nvidia => "dlss",
        "auto" => "fsr",
        other => other,
    };
    let generator = s.opts.iter().any(|o| o.def.key == "frame_generator").then(|| chosen(s, "frame_generator", ""));
    let optiscaler = {
        static THERE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        Some(*THERE.get_or_init(|| {
            std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join("optiscaler").join("dxgi.dll").is_file())).unwrap_or(false)
        }))
    };
    let generator = generator.as_deref().filter(|g| !g.is_empty());
    then(&Facts { card, upscaler, generator, optiscaler, ray_regen: crate::render::rayregen::known() })
}

/// Whether value `to` of a row (an index as [`values`] counts, the default first) can work on this PC.
fn avail(s: &State, item: &Item, to: usize) -> Result<(), &'static str> {
    if to == 0 {
        return Ok(());
    }
    if nvidia_row(*item) && card().not_nvidia() {
        return Err("avail.nvidia_only");
    }
    if amd_row(*item) && card().not_amd() {
        return Err("avail.amd_only");
    }
    let Item::Opt(o) = *item else { return Ok(()) };
    let def = s.opts[o].def;
    let Some(choice) = def.choices.get(to - 1) else { return Ok(()) };
    with_facts(s, |f| rule(def.key, choice.text, choice.value, f))
}

/// Whether a row can do nothing here but its default and off (larp's `avail::row`): its first reason.
fn row_avail(s: &State, item: &Item) -> Result<(), &'static str> {
    let Some((count, _)) = values(s, item) else { return Ok(()) };
    let off = |to: usize| match *item {
        Item::Opt(o) => s.opts[o].def.choices.get(to.wrapping_sub(1)).is_some_and(|c| c.value == 0.0),
        _ => false,
    };
    let mut why = None;
    for to in (1..count).filter(|&to| !off(to)) {
        match avail(s, item, to) {
            Ok(()) => return Ok(()),
            Err(key) => why = why.or(Some(key)),
        }
    }
    why.map_or(Ok(()), Err)
}

/// The status line of a row whose value cannot work here, or that is greyed (larp's `avail_line`).
fn avail_line(s: &State, item: &Item) -> Option<String> {
    let (_, at) = values(s, item)?;
    if let Err(key) = avail(s, item, at) {
        let instead = match *item {
            Item::Opt(o) => s.opts[o].display_text(None),
            _ => i18n::text("menu.value.default").to_owned(),
        };
        return Some(i18n::format("avail.ignored", &[&i18n::text(key), &instead]));
    }
    row_avail(s, item).err().map(|key| i18n::format("avail.greyed", &[&i18n::text(key)]))
}

// ---------------------------------------------------------------- keys

/// The values a row is chosen from here, and the one it has: [`values_of`]'s, and a preset's own list.
fn values(s: &State, item: &Item) -> Option<(usize, usize)> {
    match *item {
        Item::Start(i) if super::super::picture::is_preset(i) => {
            Some((super::super::extra::STARTS[i].values.len(), super::super::picture::current(s, i)))
        }
        _ => values_of(s, item),
    }
}

/// The row given its value `to`.
fn apply(s: &mut State, item: Item, to: usize) {
    match item {
        Item::Start(i) if super::super::picture::is_preset(i) => super::super::picture::apply_preset(s, i, to),
        _ => set_to(s, item, to),
    }
}

/// The next value of `n` from `from` going back or on that this card runs; `from` itself if none.
fn step(s: &State, item: &Item, n: usize, from: usize, back: bool) -> usize {
    let mut at = from;
    for _ in 0..n {
        at = if back { (at + n - 1) % n } else { (at + 1) % n };
        if avail(s, item, at).is_ok() {
            return at;
        }
    }
    from
}

/// The page shown, how many pages there are, and the page's rows in order.
fn tab_rows(s: &mut State) -> (usize, usize, Vec<Item>) {
    let tabs = tabs(s);
    let n = tabs.len();
    s.menu.look.row.resize(n, 0);
    s.menu.look.tab = s.menu.look.tab.min(n - 1);
    let tab = s.menu.look.tab;
    (tab, n, rows(&tabs[tab]))
}

/// What a key does in the classic panel.
pub(in crate::panels::f1) fn act_on(s: &mut State, act: u32) {
    let (tab, n, list) = tab_rows(s);
    if list.is_empty() {
        s.menu.edit = None;
        if act & (LEFT | PREV_PAGE) != 0 {
            s.menu.look.tab = (tab + n - 1) % n;
        } else if act & (RIGHT | NEXT_PAGE) != 0 {
            s.menu.look.tab = (tab + 1) % n;
        } else if act & BACK != 0 {
            menu::close(s);
        }
        return;
    }
    let at = s.menu.look.row[tab].min(list.len() - 1);
    let item = list[at];
    if let Some(e) = s.menu.edit {
        let Some((count, _)) = values(s, &item) else {
            s.menu.edit = None;
            return;
        };
        if act & (UP | LEFT) != 0 {
            s.menu.edit = Some(step(s, &item, count, e, true));
        } else if act & (DOWN | RIGHT) != 0 {
            s.menu.edit = Some(step(s, &item, count, e, false));
        } else if act & RESET != 0 {
            s.menu.edit = Some(0);
        } else if act & CONFIRM != 0 {
            s.menu.edit = None;
            s.menu.note = None;
            apply(s, item, e.min(count - 1));
        } else if act & BACK != 0 {
            s.menu.edit = None;
        }
        return;
    }
    let fixed_by = |s: &State| match item {
        Item::Opt(o) => s.opts[o].def.env.filter(|_| s.opts[o].env.is_some()),
        _ => None,
    };
    if act & UP != 0 {
        s.menu.look.row[tab] = (at + list.len() - 1) % list.len();
        s.menu.note = None;
    } else if act & DOWN != 0 {
        s.menu.look.row[tab] = (at + 1) % list.len();
        s.menu.note = None;
    } else if act & (LEFT | PREV_PAGE) != 0 {
        s.menu.look.tab = (tab + n - 1) % n;
        s.menu.note = None;
    } else if act & (RIGHT | NEXT_PAGE) != 0 {
        s.menu.look.tab = (tab + 1) % n;
        s.menu.note = None;
    } else if act & CONFIRM != 0 {
        let fix = match item {
            Item::Opt(o) if fixed_by(s).is_none() => super::super::fix_frame_generation(s, s.opts[o].def.key),
            _ => None,
        };
        if let Some(var) = fixed_by(s) {
            s.menu.note = Some(i18n::format("menu.note.fixed_by_env", &[&var]));
        } else if let Some(note) = fix {
            // The frame generation rows' one press: FSR turned on where frame generation needs an upscaler of ours.
            s.menu.note = Some(note);
        } else if let Some((_, now)) = values(s, &item).filter(|_| crate::panels::f1::base::ready::not_ready(s, item).is_none()) {
            s.menu.note = None;
            s.menu.edit = Some(now);
        } else if item != Item::PadInfo {
            // An action, a key to bind, a list: as the new look does it.
            super::act_on(s, CONFIRM);
        }
    } else if act & RESET != 0 {
        match (item, fixed_by(s)) {
            (Item::Opt(_), Some(var)) => s.menu.note = Some(i18n::format("menu.note.fixed_by_env", &[&var])),
            (Item::Opt(o), None) => {
                s.menu.note = None;
                menu::change(s, o, None);
            }
            (Item::PadInfo, _) => {}
            _ => super::act_on(s, RESET),
        }
    } else if act & BACK != 0 {
        menu::close(s);
    }
}

// ---------------------------------------------------------------- what it shows

/// When a row's change counts, as the larp menu's when column says it: `pending` is the new look's mark of a change that waits for
/// the next start.
fn when_of(s: &State, item: Item, pending: bool) -> Option<SheetWhen> {
    let start = |later: bool| Some(if later { SheetWhen::Start } else { SheetWhen::Now });
    match item {
        Item::Opt(o) => {
            let opt = &s.opts[o];
            Some(match (&opt.env, opt.when(s.live)) {
                (Some(_), _) => SheetWhen::Env,
                (None, When::Now) => SheetWhen::Now,
                (None, When::Reset) => SheetWhen::Reset,
                (None, When::Start(_)) => SheetWhen::Start,
            })
        }
        Item::Start(i) if super::super::extra::fixed(i) => Some(SheetWhen::Env),
        Item::Start(i) => start(!start_now(super::super::extra::STARTS[i].key)),
        Item::Mnk if super::mnk_fixed().is_some() => Some(SheetWhen::Env),
        Item::KeyboardDriving => start(mouse::keyboard_driving_wanted() != crate::panels::f1::base::vehicle::keyboard_driving()),
        Item::Profile => Some(SheetWhen::Preset),
        Item::Bind(i) if menu::rebinding(s) == Some(i) => Some(SheetWhen::Listening),
        Item::Bind(_) => Some(SheetWhen::Rebind),
        Item::ResetControls | Item::KeybindPresets | Item::ExportControls | Item::ImportControls | Item::PadMap => Some(SheetWhen::Action),
        Item::Console | Item::Heap | Item::Folder(_) | Item::Bench(_) => Some(SheetWhen::Start),
        // The pad's line and its buttons (the larp menu's Pad page says no when of them).
        Item::PadInfo | Item::PadFind | Item::PadBind(_) => {
            pending.then_some(SheetWhen::Start)
        }
        _ => start(pending),
    }
}

/// What the classic panel shows now; none where the new look has to draw (`modal`) or there is nothing to show.
fn sheet_of(s: &State) -> Option<Sheet> {
    if s.opts.is_empty() || modal(s) {
        return None;
    }
    let v = view(s);
    let tabs = tabs(s);
    let tab = v.tab.min(tabs.len().checked_sub(1)?);
    let page = PAGES.iter().position(|&p| p == tabs[tab].name).unwrap_or(PICTURE);
    let items = rows(&tabs[tab]);
    // The view's lines are the page's heading (larp's pages have none: dropped) and then its rows, in order.
    let mut lines = Vec::with_capacity(v.lines.len());
    let mut row_items = Vec::new();
    let mut next = items.iter();
    let mut picked = 0;
    let (mut changed, mut waiting) = (0, 0);
    for (n, line) in v.lines.iter().enumerate() {
        let Line::Row { label, value, dim, pending, .. } = line else { continue };
        if n == v.picked {
            picked = lines.len();
        }
        let item = next.next().copied();
        let when = item.and_then(|item| when_of(s, item, *pending));
        let mark = match item {
            Some(Item::Opt(o)) => s.opts[o].wanted.is_some() && s.opts[o].env.is_none(),
            // A start option: a setting of the program chosen, or one of the menu's file off its default (the rows of
            // `controls.ini` have no mark, as the larp menu's Controls page had none).
            Some(Item::Start(i)) if !super::super::picture::is_preset(i) => {
                let o = &super::super::extra::STARTS[i];
                if crate::panels::f1::base::ours::is(o.key) {
                    crate::panels::f1::base::ours::changed(o.key)
                } else {
                    o.store == super::super::extra::Store::Menu && values_of(s, &Item::Start(i)).is_some_and(|(_, at)| at != super::super::extra::default_of(o))
                }
            }
            _ => false,
        };
        changed += usize::from(mark);
        waiting += usize::from(*pending);
        // Greyed (larp's): the label where this PC runs nothing of the row but its default and off, the value where it cannot
        // run the one chosen.
        let greyed = item.is_some_and(|item| row_avail(s, &item).is_err());
        let cannot = item.is_some_and(|item| values(s, &item).is_some_and(|(_, at)| avail(s, &item, at).is_err()));
        let value_tone = match item {
            Some(Item::PadInfo) if pad_info().1 => Tone::Later,
            Some(Item::Bind(i)) if menu::rebinding(s) == Some(i) => Tone::Later,
            _ if *dim || cannot => Tone::Dim,
            _ => Tone::Value,
        };
        lines.push(SheetLine::Row {
            label: crate::panels::csr::menu::calm(label),
            value: value.clone(),
            when,
            changed: mark,
            dim: *dim || greyed,
            value_tone,
        });
        row_items.push((lines.len() - 1, item));
    }
    let picked_item = row_items.iter().find(|(n, _)| *n == picked).and_then(|(_, item)| *item);
    // The value being chosen, as its row's list names it.
    let editing = s.menu.edit.and_then(|e| match v.lines.get(v.picked) {
        Some(Line::Row { values, .. }) => Some(values.get(e).cloned().unwrap_or_else(|| e.to_string())),
        _ => None,
    });
    // The notes: what comes before a tab is when the change counts, what comes after it how it stands.
    let mut effect = Vec::new();
    let mut state = Vec::new();
    for note in &v.notes {
        let (before, after) = note.split_once('\t').unwrap_or((note.as_str(), ""));
        if !before.trim().is_empty() {
            effect.push(before.trim().to_owned());
        }
        if !after.trim().is_empty() {
            state.push(after.trim().to_owned());
        }
    }
    // A row whose help says nothing of when its change counts: what its when column says (larp's `when_localized`).
    if effect.is_empty() {
        let row_when = match lines.get(picked) {
            Some(SheetLine::Row { when, .. }) => *when,
            _ => None,
        };
        match row_when {
            Some(SheetWhen::Now | SheetWhen::Preset) => effect.push(i18n::text("menu.effect.now").to_owned()),
            Some(SheetWhen::Reset) => effect.push(i18n::text("menu.effect.reset").to_owned()),
            Some(SheetWhen::Start) => effect.push(i18n::text("menu.effect.start").to_owned()),
            _ => {}
        }
    }
    let effect_tone = match lines.get(picked) {
        Some(SheetLine::Row { when: Some(SheetWhen::Env), .. }) => Tone::Fixed,
        Some(SheetLine::Row { when: Some(SheetWhen::Start), .. }) => Tone::Later,
        _ => Tone::Now,
    };
    // The status line: a note of the menu's, else why the value cannot work here (larp's), else how the row stands; on Controls the
    // file its rows are kept in (larp's).
    let controls_file = || {
        (page == CONTROLS).then(|| {
            // A long path keeps its end (larp's).
            let line = i18n::format("menu.status.controls_file", &[&mouse::controls_path().display()]);
            let most = usize::from(sheet::COLUMNS - 2);
            match line.chars().count() {
                n if n > most => format!("...{}", line.chars().skip(n + 3 - most).collect::<String>()),
                _ => line,
            }
        })
    };
    let status = s
        .menu
        .note
        .clone()
        .or_else(|| picked_item.and_then(|item| avail_line(s, &item)))
        .or_else(|| state.first().cloned())
        .or_else(|| v.foot_note.clone())
        .or_else(controls_file)
        .unwrap_or_default();
    let head = i18n::text(match page {
        CONTROLS => "menu.page_about.controls",
        UNTESTED => "menu.page_about.untested",
        PAD => "menu.pad.about_page",
        _ => "menu.page_about.picture",
    })
    .to_owned();
    let rebinding = matches!(picked_item, Some(Item::Bind(i)) if menu::rebinding(s) == Some(i));
    let hints = i18n::text(match page {
        _ if editing.is_some() => "menu.hints.edit",
        _ if rebinding => "menu.hints.rebind",
        CONTROLS => "menu.hints.controls",
        PAD => "menu.pad.hints",
        _ => "menu.hints.browse",
    })
    .to_owned();
    let mut tops = TOPS.lock().unwrap_or_else(PoisonError::into_inner);
    tops.resize(tabs.len(), 0);
    let top = sheet::keep_in_view(tops[tab], picked, &lines);
    tops[tab] = top;
    Some(Sheet {
        title: i18n::text("menu.title").to_owned(),
        head,
        hints,
        tabs: PAGES.iter().map(|&p| i18n::text(p).to_owned()).collect(),
        tab: page,
        lines,
        picked,
        top,
        editing,
        changed,
        waiting,
        about: v.help_text.clone(),
        effect: effect.join(" "),
        effect_tone,
        status,
    })
}

/// Shows the classic panel from the next present on; false where the new look is to draw.
pub(in crate::panels::f1) fn show(s: &State) -> bool {
    let Some(sheet) = sheet_of(s) else { return false };
    let panel = sheet::panel(&sheet);
    // (Clicks land on what the new look painted last: nothing of it shows now.)
    crate::panels::f1::base::gpu::overlay::dmenu::forget();
    crate::panels::f1::base::gpu::overlay::show_painted(Arc::new(move |w, h| sheet::paint(&panel, w, h)));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(card: Card, upscaler: &str, generator: Option<&str>) -> Facts<'static> {
        let upscaler: &'static str = Box::leak(upscaler.to_owned().into_boxed_str());
        let generator = generator.map(|g| &*Box::leak(g.to_owned().into_boxed_str()));
        Facts { card, upscaler, generator, optiscaler: Some(false), ray_regen: None }
    }

    #[test]
    fn what_only_one_maker_runs_is_greyed_on_the_other_cards() {
        let rx6000 = Card::Amd { rdna4: false };
        let rx9000 = Card::Amd { rdna4: true };
        for (card, nvidia, amd) in [(Card::Nvidia, true, false), (rx6000, false, true), (rx9000, false, true), (Card::Intel, false, false), (Card::Unknown, true, true)] {
            let f = facts(card, "fsr", Some("fsr"));
            assert_eq!(rule("upscaler", "dlss", 1.0, &f).is_ok(), nvidia, "{card:?}");
            assert_eq!(rule("frame_generator", "dlss", 1.0, &f).is_ok(), nvidia, "{card:?}");
            assert_eq!(rule("reflex", "on", 1.0, &f).is_ok(), nvidia, "{card:?}");
            assert_eq!(rule("nvapi_cvv", "on", 1.0, &f).is_ok(), nvidia, "{card:?}");
            assert_eq!(rule("rr_preset", "k", 11.0, &f).is_ok(), nvidia, "{card:?}");
            assert_eq!(rule("neural_rendering_scale", "0.5", 0.5, &f).is_ok(), nvidia, "{card:?}");
            assert_eq!(rule("antilag2", "on", 1.0, &f).is_ok(), amd, "{card:?}");
            assert_eq!(rule("fsr_fg_swapchain", "on", 1.0, &f).is_ok(), amd, "{card:?}");
            // Off always works, and what every card runs.
            assert!(rule("reflex", "off", 0.0, &f).is_ok() && rule("antilag2", "off", 0.0, &f).is_ok());
            assert!(rule("upscaler", "fsr", 2.0, &f).is_ok() && rule("frame_generator", "mvfg", 4.0, &f).is_ok());
        }
        // FSR Ray Regeneration: RX 9000 only, with FSR upscaling.
        assert_eq!(rule("fsr_ray_regen", "on", 1.0, &facts(rx9000, "fsr", None)), Ok(()));
        assert_eq!(rule("fsr_ray_regen", "on", 1.0, &facts(rx6000, "fsr", None)), Err("avail.rdna4_only"));
        assert_eq!(rule("fsr_ray_regen", "on", 1.0, &facts(rx9000, "off", None)), Err("avail.needs_fsr_upscaler"));
        assert_eq!(rule("fsr_ray_regen", "on", 1.0, &facts(Card::Nvidia, "dlss", None)), Err("avail.rdna4_only"));
        // (No signed denoiser, or AMD's runtime refused one: greyed; not known yet: not.)
        let without = Facts { ray_regen: Some(false), ..facts(rx9000, "fsr", None) };
        assert_eq!(rule("fsr_ray_regen", "on", 1.0, &without), Err("avail.ray_regen_missing"));
        assert_eq!(rule("fsr_ray_regen", "on", 1.0, &Facts { ray_regen: Some(true), ..without }), Ok(()));
        assert_eq!(rule("fsr_ray_regen", "off", 0.0, &without), Ok(()));
        // Ray reconstruction needs DLSS upscaling too.
        assert_eq!(rule("ray_reconstruction", "on", 1.0, &facts(Card::Nvidia, "fsr", None)), Err("avail.needs_dlss_upscaler"));
        // Frame generation needs an upscaler; FSR's makes 2x only.
        assert_eq!(rule("frame_generation", "2x", 1.0, &facts(rx6000, "off", None)), Err("avail.needs_upscaler"));
        assert_eq!(rule("frame_generation", "2x", 1.0, &facts(rx6000, "fsr", Some("fsr"))), Ok(()));
        assert_eq!(rule("frame_generation", "3x", 2.0, &facts(rx6000, "fsr", Some("fsr"))), Err("avail.fsr_2x"));
        assert_eq!(rule("frame_generation", "3x", 2.0, &facts(rx6000, "fsr", Some("mvfg"))), Ok(()));
        assert_eq!(rule("optiscaler", "on", 1.0, &facts(rx6000, "fsr", None)), Err("avail.optiscaler_missing"));
        // Intel's card: neither maker's.
        assert!(Card::of(0x8086, 0x56A0, "Intel(R) Arc(TM) A770").not_nvidia() && Card::of(0x8086, 0, "").not_amd());
        assert_eq!(Card::of(0x1002, 0x7550, "AMD Radeon RX 9070 XT"), rx9000);
        assert_eq!(Card::of(0x1002, 0x73DF, "AMD Radeon RX 6700 XT"), rx6000);
    }

    /// A menu over the settings of a new folder, as the program has it after its start (not the program's one menu: none is opened).
    fn sample_state() -> State {
        let folder = std::env::temp_dir().join(format!("csr-classic-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join("settings.ini");
        crate::settings::load(file.clone());
        let opts = super::super::super::SETTINGS
            .iter()
            .map(|def| super::super::super::Opt { def, wanted: None, running: None, title: None, env: None, ready: false })
            .collect();
        let mut s = State { file: super::super::super::file::File::parse(""), path: file, opts, menu: menu::Menu::default(), live: true };
        s.menu.values = Some(Default::default());
        // (csr's menu is the whole list, as the program sets it at its first poll.)
        s.menu.look.expert = true;
        super::super::super::renew(&mut s);
        s
    }

    #[test]
    fn the_four_pages_have_every_row_once_in_larps_order() {
        let mut s = sample_state();
        assert!(on(&s), "the classic panel is F10's by default");
        let pages = tabs(&s);
        assert_eq!(pages.iter().map(|p| p.name).collect::<Vec<_>>(), PAGES);
        let all: Vec<Item> = pages.iter().flat_map(rows).collect();
        for (n, item) in all.iter().enumerate() {
            assert!(!all[..n].contains(item), "{item:?} is on two pages");
        }
        let picture = rows(&pages[PICTURE]);
        let at = |list: &[Item], key: &str| list.iter().position(|i| matches!(*i, Item::Opt(o) if s.opts[o].def.key == key));
        // larp's order: language, resolution, frame rate, upscaler..., frame generation before Reflex, motion blur near the end.
        let (language, upscaler, generation, reflex) = (at(&picture, "language"), at(&picture, "upscaler"), at(&picture, "frame_generation"), at(&picture, "reflex"));
        assert!(language < upscaler && upscaler < generation && generation < reflex, "{language:?} {upscaler:?} {generation:?} {reflex:?}");
        // Rows csr keeps under another key stand in larp's place: the draw distance (larp's draw_scale) after the upscaler and
        // before the crowds; the DLSS 5 card's rows after the upscaler, in larp's order.
        let (draw, crowds) = (at(&picture, "draw_distance"), at(&picture, "crowd_density"));
        assert!(draw.is_some() && upscaler < draw && draw < crowds, "{draw:?} {crowds:?}");
        let neural = |k: &'static str| picture.iter().position(|&i| i == Item::Neural(k));
        if let (Some(on), Some(intensity), Some(skin)) = (neural("enabled"), neural("intensity"), neural("skin")) {
            assert!(upscaler < Some(on) && on < intensity && intensity < skin && Some(skin) < generation, "{on} {intensity} {skin}");
        }
        // The page ends with larp's own rows, the style first.
        let style = picture.iter().position(|&i| i == Item::Style).expect("the menu style row");
        assert!(picture[style..].contains(&Item::Export) && picture[style..].contains(&Item::Fair));
        assert!(rows(&pages[UNTESTED]).iter().all(|&i| matches!(i, Item::Opt(o) if s.opts[o].def.page == Page::Untested)));
        assert!(s.opts.iter().enumerate().filter(|(_, o)| o.def.page == Page::Untested).all(|(o, _)| rows(&pages[UNTESTED]).contains(&Item::Opt(o))));
        let controls = rows(&pages[CONTROLS]);
        assert_eq!(controls.first(), Some(&Item::Profile));
        assert_eq!(controls.last(), Some(&Item::ResetControls));
        assert!(controls.iter().any(|i| matches!(i, Item::Bind(_))));
        let pad = rows(&pages[PAD]);
        assert_eq!(pad.first(), Some(&Item::PadInfo));
        assert!(matches!(pad.last(), Some(Item::PadBind(_))));
        // The style row switches F10 to the new look, whose tabs are the engine's; and back, where the cursor was.
        s.menu.look.tab = 2;
        settle(&mut s);
        menu::switch_style(&mut s);
        assert!(!on(&s));
        settle(&mut s);
        assert!(tabs(&s).iter().all(|t| t.name != PAGES[PICTURE] && t.name != PAGES[PAD]), "the new look's tabs");
        menu::switch_style(&mut s);
        settle(&mut s);
        assert!(on(&s) && s.menu.look.tab == 2);
        let _ = std::fs::remove_dir_all(s.path.parent().unwrap());
    }

    /// Pictures of the four pages where `CSR_OVERLAY_SHOTS` says (`f10-classic-*.png`), for review; none otherwise.
    #[test]
    fn pictures_of_the_pages() {
        let Some(to) = std::env::var_os("CSR_OVERLAY_SHOTS").map(std::path::PathBuf::from) else { return };
        std::fs::create_dir_all(&to).unwrap();
        *TEST_CARD.lock().unwrap() = Card::Amd { rdna4: false };
        let mut s = sample_state();
        let generator = s.opts.iter().position(|o| o.def.key == "frame_generator").unwrap();
        let fsr = s.opts[generator].def.choices.iter().position(|c| c.text == "fsr");
        s.opts[generator].wanted = fsr;
        let output = [1920u32, 1080];
        let mut shoot = |s: &State, name: &str| {
            let sheet = sheet_of(s).expect("a page");
            let panel = sheet::panel(&sheet);
            let (w, h, px) = sheet::paint(&panel, output[0], output[1]).unwrap();
            let at = [(output[0] - w) / 2, (output[1] - h) / 2];
            let mut rgb = vec![0u8; (output[0] * output[1] * 3) as usize];
            for y in 0..output[1] {
                for x in 0..output[0] {
                    let (px_, py) = (x.wrapping_sub(at[0]), y.wrapping_sub(at[1]));
                    let c = if px_ < w && py < h { px[(py * w + px_) as usize] } else { [0, 0, 0, 0] };
                    let a = u32::from(c[3]);
                    let i = ((y * output[0] + x) * 3) as usize;
                    for (k, g) in [70u32, 78, 92].into_iter().enumerate() {
                        rgb[i + k] = ((u32::from(c[k]) * a + g * (255 - a)) / 255) as u8;
                    }
                }
            }
            std::fs::write(to.join(name), crate::render::pictures::png(output, &rgb)).unwrap();
        };
        let pages = tabs(&s);
        s.menu.look.row.resize(pages.len(), 0);
        for (p, page) in pages.iter().enumerate() {
            s.menu.look.tab = p;
            let sheet = sheet_of(&s).unwrap();
            let marked: Vec<&str> = sheet.lines.iter().filter_map(|l| match l { SheetLine::Row { label, changed: true, .. } => Some(label.as_str()), _ => None }).collect();
            println!("{}: {} rows, changed {marked:?}", page.name, rows(page).len());
        }
        let find = |s: &State, page: usize, item: Item| rows(&tabs(s)[page]).iter().position(|&i| i == item).unwrap();
        // Picture at frame generation (FSR chosen: 3x and up greyed), then choosing it; at the style row; at its end.
        let generation = s.opts.iter().position(|o| o.def.key == "frame_generation").unwrap();
        s.menu.look.tab = PICTURE;
        s.menu.look.row[PICTURE] = find(&s, PICTURE, Item::Opt(generation));
        shoot(&s, "f10-classic-picture.png");
        s.menu.edit = Some(1);
        shoot(&s, "f10-classic-picture-choosing.png");
        s.menu.edit = None;
        let antilag = s.opts.iter().position(|o| o.def.key == "reflex").unwrap();
        s.menu.look.row[PICTURE] = find(&s, PICTURE, Item::Opt(antilag));
        shoot(&s, "f10-classic-picture-reflex-on-amd.png");
        s.menu.look.row[PICTURE] = find(&s, PICTURE, Item::Style);
        shoot(&s, "f10-classic-picture-style.png");
        for (page, name, row) in [(CONTROLS, "f10-classic-controls.png", 2), (UNTESTED, "f10-classic-untested.png", 0), (PAD, "f10-classic-pad.png", 1)] {
            s.menu.look.tab = page;
            s.menu.look.row[page] = row;
            shoot(&s, name);
        }
        *TEST_CARD.lock().unwrap() = Card::Unknown;
        let _ = std::fs::remove_dir_all(s.path.parent().unwrap());
    }

    #[test]
    fn every_message_the_panel_says_is_in_every_catalog() {
        let keys = [
            "menu.page.picture",
            "look.tab.controls",
            "menu.page.untested",
            "menu.page.pad",
            "menu.page_about.picture",
            "menu.page_about.controls",
            "menu.page_about.untested",
            "menu.pad.about_page",
            "menu.when.now",
            "menu.when.reset",
            "menu.when.start",
            "menu.when.env",
            "menu.when.preset",
            "menu.when.rebind",
            "menu.when.action",
            "menu.when.listening",
            "menu.hints.browse",
            "menu.hints.edit",
            "menu.hints.controls",
            "menu.hints.rebind",
            "menu.pad.hints",
            "menu.status.controls_file",
            "menu.pad.info.label",
            "menu.pad.info.about",
            "look.menu_style.label",
            "look.menu_style.about",
            "look.menu_style.classic",
            "look.menu_style.new",
            "avail.fsr_2x",
            "avail.nvidia_only",
            "avail.amd_only",
            "avail.rdna4_only",
            "avail.needs_fsr_upscaler",
            "avail.ray_regen_missing",
            "avail.greyed",
            "avail.ignored",
        ];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../locales/csr");
        for entry in std::fs::read_dir(&folder).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for key in keys {
                assert!(text.contains(&format!("\"{key}\"")), "{key} is not in {}", path.display());
            }
        }
    }
}
