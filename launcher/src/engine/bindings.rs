//! The native program's mouse and keyboard keys, `bindings.ini`: one line
//! a control (`MoveUp = W`, `A = Shift, Enter`), comments after `#`, and
//! settings lines (sensitivity and the like) that are left as they are.
//!
//! The file is the program's: it makes it at its first start, reads it
//! again while it runs when it is saved, and its F1 menu edits it too. csr
//! finds it where the program does, edits only the lines of the controls
//! that changed (a line in its place, comments and the rest kept), keeps
//! the file as it was in `backups` first, and says where two controls now
//! share a key that did not before.

use std::path::{Path, PathBuf};

/// The file's name.
pub const FILE: &str = "bindings.ini";

/// A control: its line's name, the names the program also reads for it,
/// whether it takes one key only, and its usual keys.
pub struct Control {
    pub key: &'static str,
    pub aliases: &'static [&'static str],
    pub single: bool,
    pub usual: &'static str,
}

impl Control {
    /// The i18n key of its name.
    pub fn label_key(&self) -> String {
        format!("bind.{}", self.key)
    }
}

const fn m(key: &'static str, usual: &'static str) -> Control {
    Control {
        key,
        aliases: &[],
        single: false,
        usual,
    }
}

const fn one(key: &'static str, aliases: &'static [&'static str], usual: &'static str) -> Control {
    Control {
        key,
        aliases,
        single: true,
        usual,
    }
}

/// Every control, in the program's order (its `CONTROLS`).
pub const CONTROLS: &[Control] = &[
    m("MoveUp", "W"),
    m("MoveDown", "S"),
    m("MoveLeft", "A"),
    m("MoveRight", "D"),
    m("Sprint", "none"),
    m("Walk", "none"),
    m("RT", "Mouse1"),
    m("LT", "Mouse2"),
    m("A", "Shift, Enter"),
    m("B", "R, Backspace"),
    m("X", "Space, X"),
    m("Y", "F"),
    m("LB", "Tab"),
    m("RB", "Q, Mouse5"),
    m("LS", "Ctrl"),
    m("RS", "C, Mouse3"),
    m("Focus", "CapsLock, Mouse4"),
    m("Menu", "Esc"),
    m("View", "V"),
    m("DpadUp", "Up"),
    m("DpadDown", "Down"),
    m("DpadLeft", "Left"),
    m("DpadRight", "E, Right"),
    one("Horn", &[], "N"),
    one("Handbrake", &[], "Space"),
    one("AircraftYawLeft", &["aircraft_yaw_left", "YawLeft"], "Q"),
    one("AircraftYawRight", &["aircraft_yaw_right", "YawRight"], "E"),
    m("AircraftPitchForward", "Shift"),
    m("AircraftPitchBack", "Ctrl"),
    one("AircraftGear", &["aircraft_gear", "LandingGear"], "G"),
    one("Headlights", &["headlights"], "H"),
    one("QuickThrow", &["quick_throw"], "G"),
    one("SwitchShoulder", &["switch_shoulder"], "X"),
    one("Dive", &["dive"], "Ctrl"),
    one("VehicleAim", &["vehicle_aim"], "Mouse2"),
    one("RightStickMouse", &["right_stick_mouse"], "Alt"),
    m("LookUp", "I"),
    m("LookDown", "K"),
    m("LookLeft", "J"),
    m("LookRight", "L"),
];

/// The usual file, as the program makes it (its `DEFAULT_BINDINGS_INI`).
pub const USUAL: &str = "\
# Save to reload bindings while playing, or use F1 (or F10) -> Controls.
# Restart to change Enabled, NativeAim, MenuMouse or prompt icons.
# Live hotkeys: F5 = on-foot mode, F6 = cursor lock, F8 = auto-center, [/] = AimSensitivity
Sensitivity = 0.135
NativeAim = 1
AimSensitivity = 0.0015
InvertY = 0
MenuMouse = 1
Prompts = auto
# Set to 0 when your on-foot bindings already match the game controller layout.
AutoPadLayout = 1
KeyboardDriving = 1
VehicleAutoCenter = auto
NativeActions = 1
WheelWeaponSwitch = 1
Headlights = H
QuickThrow = G
SwitchShoulder = X
Dive = Ctrl
VehicleAim = Mouse2
Horn = N
Handbrake = Space
AircraftYawLeft = Q
AircraftYawRight = E
AircraftPitchForward = Shift
AircraftPitchBack = Ctrl
AircraftGear = G
Focus = CapsLock, Mouse4
RightStickMouse = Alt
MoveUp = W
MoveDown = S
MoveLeft = A
MoveRight = D
Sprint = none
SprintMode = tap
Walk = none
RT = Mouse1
LT = Mouse2
A = Shift, Enter
B = R, Backspace
X = Space, X
Y = F
LB = Tab
RB = Q, Mouse5
LS = Ctrl
RS = C, Mouse3
Menu = Esc
View = V
DpadUp = Up
DpadDown = Down
DpadLeft = Left
DpadRight = E, Right
LookUp = I
LookDown = K
LookLeft = J
LookRight = L
";

/// Key names as the program writes them, and the other names it reads.
const NAMES: &[(&str, &[&str])] = &[
    ("Mouse1", &["LMB", "LEFTMOUSE"]),
    ("Mouse2", &["RMB", "RIGHTMOUSE"]),
    ("Mouse3", &["MMB"]),
    ("Mouse4", &["XBUTTON1"]),
    ("Mouse5", &["XBUTTON2"]),
    ("WheelUp", &[]),
    ("WheelDown", &[]),
    ("Backspace", &["BACK"]),
    ("Tab", &[]),
    ("Enter", &["RETURN"]),
    ("Shift", &[]),
    ("LShift", &["LEFT_SHIFT", "LEFTSHIFT"]),
    ("RShift", &["RIGHT_SHIFT", "RIGHTSHIFT"]),
    ("Ctrl", &["CONTROL"]),
    ("LCtrl", &["LCONTROL", "LEFT_CTRL", "LEFTCTRL"]),
    ("RCtrl", &["RCONTROL", "RIGHT_CTRL", "RIGHTCTRL"]),
    ("Alt", &["MENU"]),
    ("LAlt", &["LMENU", "LEFT_ALT", "LEFTALT"]),
    ("RAlt", &["RMENU", "RIGHT_ALT", "RIGHTALT"]),
    ("CapsLock", &["CAPS"]),
    ("Esc", &["ESCAPE"]),
    ("Space", &["SPACEBAR"]),
    ("PageUp", &["PGUP"]),
    ("PageDown", &["PGDN"]),
    ("End", &[]),
    ("Home", &[]),
    ("Left", &["ARROW_LEFT"]),
    ("Up", &["ARROW_UP"]),
    ("Right", &["ARROW_RIGHT"]),
    ("Down", &["ARROW_DOWN"]),
    ("Insert", &["INS"]),
    ("Delete", &["DEL"]),
    ("Num0", &["NUMPAD0"]),
    ("Num1", &["NUMPAD1"]),
    ("Num2", &["NUMPAD2"]),
    ("Num3", &["NUMPAD3"]),
    ("Num4", &["NUMPAD4"]),
    ("Num5", &["NUMPAD5"]),
    ("Num6", &["NUMPAD6"]),
    ("Num7", &["NUMPAD7"]),
    ("Num8", &["NUMPAD8"]),
    ("Num9", &["NUMPAD9"]),
    ("F1", &[]),
    ("F2", &[]),
    ("F3", &[]),
    ("F4", &[]),
    ("F5", &[]),
    ("F6", &[]),
    ("F7", &[]),
    ("F8", &[]),
    ("F9", &[]),
    ("F10", &[]),
    ("F11", &[]),
    ("F12", &[]),
    ("Semicolon", &[]),
    ("Equals", &["PLUS"]),
    ("Comma", &[]),
    ("Minus", &[]),
    ("Period", &["DOT"]),
    ("Slash", &[]),
    ("Grave", &["TILDE"]),
    ("LBracket", &[]),
    ("Backslash", &[]),
    ("RBracket", &[]),
    ("Quote", &["APOSTROPHE"]),
];

/// Keys the program keeps for itself while it runs (its menus, panels and
/// live hotkeys): a control there does not always get them.
pub const PROGRAM_KEYS: &[&str] = &[
    "F1", "F3", "F5", "F6", "F7", "F8", "F9", "F10", "LBracket", "RBracket",
];

/// The written name of a key name the program reads (`None`: it would not
/// read it). One letter or digit is itself, in capitals.
pub fn canonical(name: &str) -> Option<String> {
    let up = name.trim().to_ascii_uppercase();
    if up.len() == 1 && up.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(up);
    }
    NAMES
        .iter()
        .find(|(n, aliases)| n.eq_ignore_ascii_case(&up) || aliases.contains(&up.as_str()))
        .map(|(n, _)| n.to_string())
}

/// Every key a control can have, as the program writes them: letters,
/// digits, then the named keys.
pub fn all_keys() -> Vec<String> {
    let mut out: Vec<String> = ('A'..='Z').chain('0'..='9').map(String::from).collect();
    out.extend(NAMES.iter().map(|(n, _)| n.to_string()));
    out
}

/// The keys of a value (`none` and the like: no key). A key the program
/// would not read is kept as written.
pub fn keys_of(value: &str) -> Vec<String> {
    let v = value.trim();
    if matches!(
        v.to_ascii_lowercase().as_str(),
        "" | "none" | "unbound" | "off"
    ) {
        return Vec::new();
    }
    v.split(',')
        .map(str::trim)
        .filter(|k| !k.is_empty())
        .map(|k| canonical(k).unwrap_or_else(|| k.to_string()))
        .collect()
}

/// A value as written: `none`, `W` or `Shift, Enter`.
pub fn value_of(keys: &[String]) -> String {
    if keys.is_empty() {
        "none".to_string()
    } else {
        keys.join(", ")
    }
}

fn is_line_of(c: &Control, name: &str) -> bool {
    c.key.eq_ignore_ascii_case(name) || c.aliases.iter().any(|a| a.eq_ignore_ascii_case(name))
}

/// The value a file gives a control: its last line's (the program reads
/// the file top down), `None` when it has none.
pub fn value_in(text: &str, c: &Control) -> Option<String> {
    let mut out = None;
    for line in text.trim_start_matches('\u{feff}').lines() {
        let code = line.split('#').next().unwrap_or("").trim();
        if let Some((name, value)) = code.split_once('=')
            && is_line_of(c, name.trim())
        {
            out = Some(value.trim().to_string());
        }
    }
    out
}

/// `text` with the control's line set to `value`: the first line of the
/// control (or of a name the program also reads for it) takes it in its
/// place, a second one goes, and a control without a line gets one at the
/// end. Comments, other lines and the line ends are kept. (As the
/// program's own `upsert_ini_key`, which also adds the other pitch
/// direction to a file that had neither.)
pub fn with_value(text: &str, c: &Control, value: &str) -> String {
    let eol = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let mut out: Vec<String> = Vec::new();
    let mut replaced = false;
    for raw in text.trim_start_matches('\u{feff}').lines() {
        let code = raw.split('#').next().unwrap_or("").trim();
        if let Some((name, _)) = code.split_once('=')
            && is_line_of(c, name.trim())
        {
            if !replaced {
                out.push(format!("{} = {value}", c.key));
                replaced = true;
            }
            continue;
        }
        out.push(raw.to_string());
    }
    if !replaced {
        out.push(format!("{} = {value}", c.key));
        let pitch = ["AircraftPitchForward", "AircraftPitchBack"];
        if let Some(i) = pitch.iter().position(|p| *p == c.key) {
            let other = find(pitch[1 - i]).expect("a control");
            if value_in(&out.join("\n"), other).is_none() {
                out.push(format!("{} = {}", other.key, other.usual));
            }
        }
    }
    let mut joined = out.join(eol);
    joined.push_str(eol);
    joined
}

pub fn find(key: &str) -> Option<&'static Control> {
    CONTROLS.iter().find(|c| c.key == key)
}

/// Two keys that are pressed by the same key: the same, or `Shift` and
/// one of its sides.
fn overlap(a: &str, b: &str) -> bool {
    let sides = |k: &str| -> Vec<String> {
        match k {
            "Shift" => vec!["LShift".into(), "RShift".into()],
            "Ctrl" => vec!["LCtrl".into(), "RCtrl".into()],
            "Alt" => vec!["LAlt".into(), "RAlt".into()],
            other => vec![other.to_string()],
        }
    };
    sides(a).iter().any(|s| sides(b).contains(s))
}

/// The keys of every control as a file has them (a control without a
/// line: its usual keys, as the program reads one key controls).
pub fn keys_in(text: &str) -> Vec<(&'static Control, Vec<String>)> {
    CONTROLS
        .iter()
        .map(|c| {
            let v = value_in(text, c).unwrap_or_else(|| c.usual.to_string());
            (c, keys_of(&v))
        })
        .collect()
}

/// The controls sharing a key: (control, other control, key) once a pair.
fn shared(keys: &[(&'static Control, Vec<String>)]) -> Vec<(&'static str, &'static str, String)> {
    let mut out = Vec::new();
    for (i, (a, ka)) in keys.iter().enumerate() {
        for (b, kb) in &keys[i + 1..] {
            if let Some(k) = ka.iter().find(|x| kb.iter().any(|y| overlap(x, y))) {
                out.push((a.key, b.key, k.clone()));
            }
        }
    }
    out
}

/// A key that two controls share in `text` and do not share in the usual
/// file (the usual one has a few on purpose: one acts on foot, the other in
/// a vehicle or aircraft).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Clash {
    pub a: &'static str,
    pub b: &'static str,
    pub key: String,
}

pub fn clashes(text: &str) -> Vec<Clash> {
    let usual: Vec<(&str, &str)> = shared(&keys_in(USUAL))
        .into_iter()
        .map(|(a, b, _)| (a, b))
        .collect();
    shared(&keys_in(text))
        .into_iter()
        .filter(|(a, b, _)| !usual.contains(&(*a, *b)))
        .map(|(a, b, key)| Clash { a, b, key })
        .collect()
}

/// Where the program reads the file from, and whether it is there: as the
/// program looks for it (`HUSTLER_MNK_BINDINGS` is never set by csr):
/// beside the build (the folder above `bin`), beside the program, then in
/// its data folder; with none there, where it will make it.
pub fn path(program: &Path, data: &Path) -> (PathBuf, bool) {
    let dir = program.parent().unwrap_or(Path::new(""));
    let in_bin = dir
        .file_name()
        .is_some_and(|n| n.eq_ignore_ascii_case("bin"));
    let root = if in_bin { dir.parent() } else { None };
    let mut candidates = Vec::new();
    if let Some(r) = root {
        candidates.push(r.join(FILE));
    }
    candidates.push(dir.join(FILE));
    candidates.push(data.join(super::native::HOME).join(FILE));
    if let Some(p) = candidates.iter().find(|p| p.is_file()) {
        return (p.clone(), true);
    }
    if let Some(r) = root
        && (r.join("options.ini").is_file() || r.join("series-x.cmd").is_file())
    {
        return (r.join(FILE), false);
    }
    (dir.join(FILE), false)
}

/// Saves `text` as the file: what it held before goes to `backup` first.
pub fn save(path: &Path, text: &str, backup: &Path) -> std::io::Result<bool> {
    if let Some(dir) = backup.parent() {
        std::fs::create_dir_all(dir)?;
    }
    crate::fsutil::write_atomic(path, text.as_bytes(), Some(backup))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_control_has_its_usual_line_and_the_usual_file_has_no_clash() {
        for c in CONTROLS {
            assert_eq!(value_in(USUAL, c).as_deref(), Some(c.usual), "{}", c.key);
            for k in keys_of(c.usual) {
                assert_eq!(canonical(&k), Some(k.clone()), "{}", c.key);
            }
        }
        assert!(clashes(USUAL).is_empty());
        assert_eq!(all_keys().len(), 36 + NAMES.len());
    }

    #[test]
    fn key_names_are_read_as_the_program_reads_them() {
        assert_eq!(canonical("w").as_deref(), Some("W"));
        assert_eq!(canonical("lmb").as_deref(), Some("Mouse1"));
        assert_eq!(canonical("Escape").as_deref(), Some("Esc"));
        assert_eq!(canonical("nope"), None);
        assert_eq!(keys_of(" none "), Vec::<String>::new());
        assert_eq!(keys_of("shift, enter"), ["Shift", "Enter"]);
        assert_eq!(value_of(&[]), "none");
    }

    #[test]
    fn a_line_changes_in_its_place_and_the_rest_stays() {
        let text = "# mine\r\nSensitivity = 0.2\r\nMoveUp = W # forward\r\nmoveup = Up\r\n";
        let c = find("MoveUp").unwrap();
        let out = with_value(text, c, "Z, Up");
        assert_eq!(out, "# mine\r\nSensitivity = 0.2\r\nMoveUp = Z, Up\r\n");
        // An alias's line is the control's.
        let yaw = find("AircraftYawLeft").unwrap();
        assert_eq!(value_in("YawLeft = Z\n", yaw).as_deref(), Some("Z"));
        assert_eq!(
            with_value("YawLeft = Z\n", yaw, "Q"),
            "AircraftYawLeft = Q\n"
        );
        // A missing pitch direction brings the other's usual key along.
        let fwd = find("AircraftPitchForward").unwrap();
        assert_eq!(
            with_value("A = Enter\n", fwd, "W"),
            "A = Enter\nAircraftPitchForward = W\nAircraftPitchBack = Ctrl\n"
        );
    }

    #[test]
    fn a_new_shared_key_is_a_clash_and_the_usual_ones_are_not() {
        let c = find("Horn").unwrap();
        let text = with_value(USUAL, c, "W");
        assert_eq!(
            clashes(&text),
            [Clash {
                a: "MoveUp",
                b: "Horn",
                key: "W".into()
            }]
        );
        // Shift and its left side are the same key.
        let walk = with_value(USUAL, find("Walk").unwrap(), "LShift");
        assert!(
            clashes(&walk).iter().any(|x| x.b == "A" || x.a == "A"),
            "{:?}",
            clashes(&walk)
        );
    }

    #[test]
    fn the_file_is_found_where_the_program_looks() {
        let dir = crate::fsutil::test_dir("bindings-path");
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        let program = bin.join("csr.exe");
        let data = dir.join("data");
        assert_eq!(path(&program, &data), (bin.join(FILE), false));
        std::fs::write(dir.join("options.ini"), "").unwrap();
        assert_eq!(path(&program, &data), (dir.join(FILE), false));
        let in_data = data.join("csr").join(FILE);
        std::fs::create_dir_all(in_data.parent().unwrap()).unwrap();
        std::fs::write(&in_data, USUAL).unwrap();
        assert_eq!(path(&program, &data), (in_data, true));
        std::fs::write(bin.join(FILE), USUAL).unwrap();
        assert_eq!(path(&program, &data), (bin.join(FILE), true));
        let backup = dir.join("backups").join("b.ini");
        let changed = with_value(USUAL, find("Horn").unwrap(), "J");
        assert!(save(&bin.join(FILE), &changed, &backup).unwrap());
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), USUAL);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
