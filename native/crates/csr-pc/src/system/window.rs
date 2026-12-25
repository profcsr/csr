//! The game's window (docs/PC_SYSTEM.md, "The window"): an ordinary one, or one that covers the screen it is on.
//!
//! The engine makes one window as it starts and asks Windows for its messages once a frame, on the same thread; its own procedure only hands them
//! on to Windows. So the window is made here, in the way the player wants it, and what comes for it is looked at here first: a wish to close it
//! ends the game, Alt+Enter changes its way, keys and the mouse are the input side's, and the rest is Windows'.
use std::ffi::c_void;
use std::sync::atomic::Ordering::{Acquire, Release};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64};
use std::sync::{Mutex, OnceLock};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
    MONITORINFOEXW, MonitorFromRect, MonitorFromWindow,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MAPVK_VK_TO_VSC_EX, MapVirtualKeyW, VK_F10};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::imports::Ours;
use super::tasks::lock;

/// What the input side does with a message; an answer: it was for it, and nobody else sees it.
pub type Messages = fn(window: *mut c_void, message: u32, wparam: usize, lparam: isize) -> Option<isize>;
static MESSAGES: OnceLock<Messages> = OnceLock::new();

/// The game's window, once there is one.
static WINDOW: AtomicIsize = AtomicIsize::new(0);
/// It is to cover the screen when it comes.
static BEGINS_WHOLE: AtomicBool = AtomicBool::new(true);
/// It covers its screen; which that is, and where that lay when the window was put over it.
static WHOLE: AtomicBool = AtomicBool::new(false);
static SCREEN: Mutex<(isize, [i32; 4])> = Mutex::new((0, [0; 4]));
/// The size of the pictures it shows: width, height.
static PICTURE: AtomicU64 = AtomicU64::new(0);
/// Where it was as an ordinary window.
static BEFORE: Mutex<Option<RECT>> = Mutex::new(None);

const ORDINARY: u32 = WS_OVERLAPPEDWINDOW;
const BARE: u32 = WS_POPUP;

pub(super) fn imports() -> Vec<Ours> {
    const WINDOWS: &str = "ext-ms-win-rtcore-ntuser-window-ansi-l1-1-0.dll";
    vec![
        (WINDOWS, "CreateWindowExA", create as *const () as usize),
        (WINDOWS, "DefWindowProcA", procedure as *const () as usize),
        ("ext-ms-win-rtcore-ntuser-window-l1-1-0.dll", "ShowWindow", show as *const () as usize),
    ]
}

/// Who gets the messages for keys and the mouse. Before the game runs.
pub(super) fn tell(messages: Messages) {
    let _ = MESSAGES.set(messages);
}

/// What the engine calls once a frame to say that its first thread goes on. When nobody has for half a minute, another thread of its own ends the game.
static GOES_ON: OnceLock<extern "C" fn()> = OnceLock::new();

/// # Safety
/// `base` is where the build all of this is for is mapped.
pub(super) unsafe fn watched(base: usize) {
    const SAYS_SO: usize = 0x221_59F0;
    // SAFETY: a function of the engine's without arguments, by contract.
    let _ = GOES_ON.set(unsafe { std::mem::transmute::<usize, extern "C" fn()>(base + SAYS_SO) });
}

fn ours() -> Option<HWND> {
    let window = WINDOW.load(Acquire);
    (window != 0).then_some(window as HWND)
}

// ---- Where it stands ---------------------------------------------------------------------------------------------------------------------

/// Whether it is to cover the screen or to be an ordinary one: when it comes, or from now on. (The player's setting.)
pub(crate) fn covers(whole: bool) {
    BEGINS_WHOLE.store(whole, Release);
    if let Some(window) = ours() {
        // (Its own thread changes it.)
        // SAFETY: a message for the game's window, without anything that would have to live until it comes.
        unsafe { PostMessageA(window, COVERS, 0, 0) };
    }
}

/// A message of ours: it is to be as [`covers`] says.
const COVERS: u32 = WM_APP + 0x850;

/// Presses a key and lets it go, the way Windows tells the window of it. (For scenes.)
pub(crate) fn press(vk: u8) {
    const GONE_UP: isize = 0b11 << 30;
    let Some(window) = ours() else { return };
    // SAFETY: a plain question, and messages for the game's window.
    unsafe {
        let scan = MapVirtualKeyW(vk.into(), MAPVK_VK_TO_VSC_EX);
        let key = 1 | (scan as isize & 0xff) << 16 | isize::from(scan >> 8 != 0) << 24;
        // (F10 is one of the system's keys, as those are that go down with Alt.)
        let (down, up) = if vk == VK_F10 as u8 { (WM_SYSKEYDOWN, WM_SYSKEYUP) } else { (WM_KEYDOWN, WM_KEYUP) };
        PostMessageA(window, down, vk.into(), key);
        PostMessageA(window, up, vk.into(), key | GONE_UP);
    }
}

fn size(r: &RECT) -> [i32; 2] {
    [r.right - r.left, r.bottom - r.top]
}

/// `[width, height]` made smaller to lie in `room`, its shape kept.
fn within(size: [i32; 2], room: [i32; 2]) -> [i32; 2] {
    let [w, h] = size.map(|n| i64::from(n.max(1)));
    let [across, down] = room.map(|n| i64::from(n.max(1)));
    if w <= across && h <= down {
        return size;
    }
    let made = if w * down > h * across { [across, h * across / w] } else { [w * down / h, down] };
    made.map(|n| n.max(1) as i32)
}

/// Where an ordinary window stands whose inside is as large as the pictures, or as large as `work` (what the taskbar leaves of the screen) has
/// room for: in the middle. `frame`: what its edges and its title take.
fn place(picture: [i32; 2], work: &RECT, frame: [i32; 2]) -> RECT {
    let room = size(work);
    let inside = within(picture, [room[0] - frame[0], room[1] - frame[1]]);
    let [w, h] = [inside[0] + frame[0], inside[1] + frame[1]];
    let (left, top) = (work.left + (room[0] - w) / 2, work.top + (room[1] - h) / 2);
    RECT { left, top, right: left + w, bottom: top + h }
}

/// A screen: all of it, and what the taskbar leaves of it. Before there is a window (`of` none): the one `LARP_MONITOR` names, if it does.
fn screen(of: HWND, otherwise: u32) -> (HMONITOR, RECT, RECT) {
    // SAFETY: plain questions; the answer goes into a structure that says its size.
    unsafe {
        let chosen = if of.is_null() { chosen_screen() } else { None };
        let monitor = chosen.map_or_else(|| MonitorFromWindow(of, otherwise), |m| m as HMONITOR);
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(monitor, &mut info);
        (monitor, info.rcMonitor, info.rcWork)
    }
}

// ---- The screen it opens on ---------------------------------------------------------------------------------------------------------------

/// One of the screens there are: Windows' name of it (`\\.\DISPLAY2`), whether it is the main one, and its handle.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Screen {
    device: String,
    primary: bool,
    monitor: isize,
}

/// The screens in the order `LARP_MONITOR`'s numbers count them: the main one first, then by name.
fn in_order(mut screens: Vec<Screen>) -> Vec<Screen> {
    screens.sort_by(|a, b| b.primary.cmp(&a.primary).then_with(|| a.device.to_ascii_lowercase().cmp(&b.device.to_ascii_lowercase())));
    screens
}

/// The screen `asked` names (its number from 1 in [`in_order`]'s order, or its name); none for nothing, `primary`, or one there is not.
fn named<'a>(asked: &str, screens: &'a [Screen]) -> Option<&'a Screen> {
    let asked = asked.trim();
    if asked.is_empty() || asked.eq_ignore_ascii_case("primary") {
        return None;
    }
    match asked.parse::<usize>() {
        Ok(n) => n.checked_sub(1).and_then(|i| screens.get(i)),
        Err(_) => screens.iter().find(|s| s.device.eq_ignore_ascii_case(asked)),
    }
}

fn screens() -> Vec<Screen> {
    unsafe extern "system" fn each(monitor: HMONITOR, _: HDC, _: *mut RECT, list: LPARAM) -> i32 {
        // SAFETY: the list below, alive for the call.
        let list = unsafe { &mut *(list as *mut Vec<Screen>) };
        // SAFETY: a structure of the size it says.
        let mut info: MONITORINFOEXW = unsafe { std::mem::zeroed() };
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        // SAFETY: as above.
        if unsafe { GetMonitorInfoW(monitor, std::ptr::from_mut(&mut info).cast::<MONITORINFO>()) } != 0 {
            let len = info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len());
            list.push(Screen {
                device: String::from_utf16_lossy(&info.szDevice[..len]),
                primary: info.monitorInfo.dwFlags & 1 != 0,
                monitor: monitor as isize,
            });
        }
        1
    }
    let mut list = Vec::new();
    // SAFETY: the callback writes only into `list`, which outlives the call.
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), std::ptr::from_mut(&mut list) as LPARAM) };
    in_order(list)
}

/// The screen the window opens on (`LARP_MONITOR`: a number from 1, the main screen first and the others by name, or Windows' name of one,
/// `\\.\DISPLAY2`; unset or `primary`: the main one, as without it). A screen there is not is said once, and the main one is taken. Covering
/// it, the window covers that screen; Alt+Enter and the ordinary window go on from the screen the window is on. From larp-more-better v0.8.1
/// (REA, `crates/larp-gpu/src/monitor.rs`, GPL-3.0-or-later).
fn chosen_screen() -> Option<isize> {
    static CHOSEN: OnceLock<Option<isize>> = OnceLock::new();
    *CHOSEN.get_or_init(|| {
        let asked = std::env::var("LARP_MONITOR").ok()?;
        if asked.trim().is_empty() || asked.trim().eq_ignore_ascii_case("primary") {
            return None;
        }
        let all = screens();
        match named(&asked, &all) {
            Some(s) => {
                tracing::info!("window: on the screen {} (LARP_MONITOR={}){}", s.device, asked.trim(), if s.primary { ", the main one" } else { "" });
                Some(s.monitor)
            }
            None => {
                tracing::warn!("window: no screen {:?} (LARP_MONITOR); there are {:?}; on the main one", asked.trim(), all.iter().map(|s| s.device.as_str()).collect::<Vec<_>>());
                None
            }
        }
    })
}

fn picture() -> [i32; 2] {
    let packed = PICTURE.load(Acquire);
    [(packed >> 32) as i32, packed as u32 as i32]
}

fn ordinary_place(of: HWND) -> RECT {
    place(picture(), &screen(of, MONITOR_DEFAULTTOPRIMARY).2, ordinary_frame())
}

/// What an ordinary window's edges and title take.
fn ordinary_frame() -> [i32; 2] {
    let mut frame = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a plain question.
    unsafe { AdjustWindowRectEx(&mut frame, ORDINARY, 0, 0) };
    size(&frame)
}

fn rect_of([left, top, right, bottom]: [i32; 4]) -> RECT {
    RECT { left, top, right, bottom }
}

/// The screen a place is on (or nearest to): all of it, and what the taskbar leaves of it; none where no screen shows any of it.
fn screen_of(r: &RECT) -> Option<(RECT, RECT)> {
    // SAFETY: plain questions; the answer goes into a structure that says its size.
    unsafe {
        let monitor = MonitorFromRect(r, MONITOR_DEFAULTTONULL);
        if monitor.is_null() {
            return None;
        }
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(monitor, &mut info) != 0).then_some((info.rcMonitor, info.rcWork))
    }
}

/// csr: the screen covered last (`window_place`), if it is there still: all of it as it is now. None where `LARP_MONITOR` names a screen
/// there is: that one comes first.
fn kept_screen() -> Option<RECT> {
    if chosen_screen().is_some() {
        return None;
    }
    screen_of(&rect_of(super::window_place::kept_screen()?)).map(|(all, _)| all)
}

/// csr: the ordinary window's place from the last start (`window_place`), given the pictures' shape, if a screen shows it.
fn kept_ordinary() -> Option<RECT> {
    let kept = super::window_place::kept().ordinary?;
    let (_, work) = screen_of(&rect_of(kept))?;
    Some(rect_of(super::window_place::refit(kept, picture(), ordinary_frame(), size(&work))))
}

fn corners(r: &RECT) -> [i32; 4] {
    [r.left, r.top, r.right, r.bottom]
}

fn move_to(window: HWND, r: &RECT, more: SET_WINDOW_POS_FLAGS) {
    let [w, h] = size(r);
    // SAFETY: the game's window, on its thread or asked of it.
    unsafe { SetWindowPos(window, std::ptr::null_mut(), r.left, r.top, w, h, SWP_NOZORDER | SWP_NOOWNERZORDER | more) };
}

/// The screen it is on, and where that lies.
fn its_screen(window: HWND) -> (isize, [i32; 4]) {
    let (monitor, r, _) = screen(window, MONITOR_DEFAULTTONEAREST);
    (monitor as isize, [r.left, r.top, r.right, r.bottom])
}

/// Lets it cover the screen it is on.
fn cover(window: HWND, more: SET_WINDOW_POS_FLAGS) {
    let on = its_screen(window);
    // (Before it moves: that brings messages which ask for it.)
    *lock(&SCREEN) = on;
    super::window_place::note(|kept| kept.screen = Some(on.1)); // csr: LARP_WINDOW_PLACE
    let [left, top, right, bottom] = on.1;
    move_to(window, &RECT { left, top, right, bottom }, more);
}

/// (Nothing can be done about where it stands then: Windows brings it back as it was.)
fn is_small(window: HWND) -> bool {
    // SAFETY: a plain question.
    unsafe { IsIconic(window) != 0 }
}

/// Whether some of a place is on a screen there is.
fn on_a_screen(r: &RECT) -> bool {
    // SAFETY: a plain question.
    unsafe { !MonitorFromRect(r, MONITOR_DEFAULTTONULL).is_null() }
}

/// From the one way to the other. On the window's thread.
fn change(window: HWND, whole: bool) {
    let style = |style: u32| {
        // SAFETY: the game's window, on its own thread.
        unsafe { SetWindowLongPtrA(window, GWL_STYLE, (style | WS_VISIBLE) as isize) };
    };
    WHOLE.store(whole, Release);
    if whole {
        let mut now = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        // SAFETY: as above.
        let known = unsafe { IsZoomed(window) == 0 && IsIconic(window) == 0 && GetWindowRect(window, &mut now) != 0 };
        *lock(&BEFORE) = known.then_some(now);
        if known {
            super::window_place::note(|kept| kept.ordinary = Some(corners(&now))); // csr: LARP_WINDOW_PLACE
        }
        style(BARE);
        cover(window, SWP_FRAMECHANGED);
    } else {
        // (The screen it was on may have gone since.)
        let before = lock(&BEFORE).take().filter(on_a_screen);
        style(ORDINARY);
        move_to(window, &before.unwrap_or_else(|| ordinary_place(window)), SWP_FRAMECHANGED);
    }
    tracing::info!("window: {}", if whole { "it covers its screen" } else { "an ordinary one" });
}

// ---- What the engine calls ---------------------------------------------------------------------------------------------------------------

/// The engine asks for a window as large as its pictures.
extern "system" fn create(
    more: u32,
    class: *const u8,
    name: *const u8,
    _style: u32,
    _x: i32,
    _y: i32,
    width: i32,
    height: i32,
    _parent: HWND,
    _menu: HMENU,
    instance: *mut c_void,
    _own: *const c_void,
) -> HWND {
    shows(crate::render::meant_for([width as u32, height as u32]));
    let whole = BEGINS_WHOLE.load(Acquire);
    // csr: where it was the last time (LARP_WINDOW_PLACE), else as without.
    let at = if whole {
        kept_screen().unwrap_or_else(|| screen(std::ptr::null_mut(), MONITOR_DEFAULTTOPRIMARY).1)
    } else {
        kept_ordinary().unwrap_or_else(|| ordinary_place(std::ptr::null_mut()))
    };
    let [w, h] = size(&at);
    let style = if whole { BARE } else { ORDINARY };
    let none = std::ptr::null_mut();
    // SAFETY: the engine's class and name; a window of the thread that asks for it.
    let window = unsafe { CreateWindowExA(more, class, name, style, at.left, at.top, w, h, none, none, instance, std::ptr::null()) };
    if !window.is_null() {
        WHOLE.store(whole, Release);
        *lock(&SCREEN) = its_screen(window);
        if whole {
            let on = its_screen(window).1;
            super::window_place::note(|kept| kept.screen = Some(on)); // csr: LARP_WINDOW_PLACE
        }
        WINDOW.store(window as isize, Release);
        super::comfort::dress(window);
        super::iconed(window);
        detach_ime(window); // csr: LARP_IME_DETACH
        tracing::info!("window: {w}x{h} at {},{} for pictures of {width}x{height}; {}", at.left, at.top, if whole { "it covers its screen" } else { "an ordinary one" });
    }
    window
}

/// csr: whether `LARP_IME_DETACH` (its value) keeps the input method on the game window: an off word.
fn ime_kept(value: Option<&str>) -> bool {
    value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "off" | "false" | "no"))
}

/// csr: the game window has no input method, so a CJK one (Microsoft Pinyin, Sogou, the Japanese and Korean ones) never opens its
/// candidate box or takes WASD and Shift in play; the game reads keys, never composed text. `LARP_IME_DETACH=0` keeps it. Only this
/// window: our other windows and the rest of the desktop keep theirs.
///
/// Lineage: larp (`crates/larp-hle/src/modules/lifecycle.rs` `detach_ime`, larp-amd picks155x), GPL-3.0-or-later.
fn detach_ime(window: HWND) {
    if window.is_null() || ime_kept(std::env::var("LARP_IME_DETACH").ok().as_deref()) {
        return;
    }
    #[link(name = "imm32")]
    unsafe extern "system" {
        fn ImmAssociateContextEx(hwnd: HWND, himc: *mut c_void, flags: u32) -> i32;
    }
    // SAFETY: the window just made, on its thread; a null context with no flags detaches the input method from this window only.
    let done = unsafe { ImmAssociateContextEx(window, std::ptr::null_mut(), 0) } != 0;
    tracing::info!("window: input method {} (LARP_IME_DETACH=0 keeps it)", if done { "detached, keys go to the game as they are" } else { "not detached: Windows refused" });
}

/// (It is shown, and comes to the front, however the engine wishes to show it.)
extern "system" fn show(window: HWND, _how: i32) -> i32 {
    // SAFETY: the engine's window.
    unsafe {
        let was = ShowWindow(window, SW_SHOW);
        SetForegroundWindow(window);
        crate::panels::waiting::over();
        was
    }
}

/// All messages for windows of the engine's.
extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let answer = if ours() == Some(window) { looked_at(window, message, wparam, lparam) } else { None };
    // SAFETY: as Windows gave them.
    answer.unwrap_or_else(|| unsafe { DefWindowProcA(window, message, wparam, lparam) })
}

/// What a message asks for that Windows would not do, or not so.
#[derive(Debug, PartialEq)]
enum Wish {
    End,
    /// Alt+Enter, and what else comes of that key while it is down.
    Change,
    /// It would do harm: Alt or F10 alone, or a click on the title's right or left end, opens a menu and holds the thread until something closes it. The
    /// engine takes a thread that is held for half a minute for a dead one ([`GOES_ON`]).
    Nothing,
}

/// In what comes with a key: it was down already.
const STILL_DOWN: isize = 1 << 30;
/// The key for looking through the eyes of the person played.
const F7: usize = 0x76;
/// The name of a timer.
const HELD: usize = 0x850;

fn wish(message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<Wish> {
    const ALT: isize = 1 << 29;
    const ENTER: usize = 13;
    const SC_SCREENSAVE: u32 = 0xF140;
    /// (Windows' own name for what a click on the taskbar asks for.)
    const WM_POPUPSYSTEMMENU: u32 = 0x0313;
    match message {
        WM_CLOSE | WM_DESTROY => Some(Wish::End),
        WM_SYSCOMMAND => match (wparam & 0xFFF0) as u32 {
            SC_CLOSE => Some(Wish::End),
            SC_KEYMENU | SC_MOUSEMENU | SC_SCREENSAVE | SC_MONITORPOWER => Some(Wish::Nothing),
            _ => None,
        },
        // (Two clicks on the icon close a window; one opens that menu.)
        WM_NCLBUTTONDOWN if wparam as u32 == HTSYSMENU => Some(Wish::Nothing),
        WM_NCRBUTTONDOWN | WM_NCRBUTTONUP | WM_POPUPSYSTEMMENU => Some(Wish::Nothing),
        WM_SYSKEYDOWN if wparam == ENTER && lparam & (ALT | STILL_DOWN) == ALT => Some(Wish::Change),
        WM_SYSKEYDOWN | WM_SYSCHAR if wparam == ENTER && lparam & ALT != 0 => Some(Wish::Nothing),
        _ => None,
    }
}

fn looked_at(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match wish(message, wparam, lparam) {
        Some(Wish::End) => {
            super::ending::end("the window was closed");
            return Some(0);
        }
        Some(Wish::Change) => {
            change(window, !WHOLE.load(Acquire));
            return Some(0);
        }
        Some(Wish::Nothing) => return Some(0),
        None => {}
    }
    if message == COVERS {
        let whole = BEGINS_WHOLE.load(Acquire);
        if whole != WHOLE.load(Acquire) {
            change(window, whole);
        }
        return Some(0);
    }
    crate::panels::pointer(window, message, wparam, lparam);
    crate::render::reflex::window_message(message);
    if crate::panels::message(message, wparam, lparam) {
        return Some(0);
    }
    if message == WM_KEYDOWN && wparam == F7 && lparam & STILL_DOWN == 0 {
        crate::settings::change_first_person();
    }
    if let Some(answer) = MESSAGES.get().and_then(|messages| messages(window, message, wparam, lparam)) {
        return Some(answer);
    }
    let whole = WHOLE.load(Acquire);
    match message {
        // (All of it is painted anew with every frame.)
        WM_ERASEBKGND => return Some(1),
        // (Windows' own colours may be others now.)
        WM_SETTINGCHANGE => super::comfort::dress(window),
        WM_DISPLAYCHANGE | WM_DPICHANGED if whole && !is_small(window) => cover(window, SWP_NOACTIVATE),
        // SAFETY: Windows sends the place it proposes along.
        WM_DPICHANGED if !whole && lparam != 0 => move_to(window, unsafe { &*(lparam as *const RECT) }, SWP_NOACTIVATE),
        // Somebody moved it to another screen; or it comes back, and its screen is as large as that no longer.
        WM_WINDOWPOSCHANGED if whole && !is_small(window) => {
            let before = *lock(&SCREEN);
            if its_screen(window) != before {
                cover(window, SWP_NOACTIVATE);
            }
        }
        // Windows holds this thread for as long as somebody moves an ordinary window or pulls at its edge. Meanwhile it says that it goes on.
        // SAFETY: plain calls for the game's window, on its own thread.
        WM_ENTERSIZEMOVE => _ = unsafe { SetTimer(window, HELD, 1000, None) },
        // SAFETY: as above.
        WM_EXITSIZEMOVE => {
            // SAFETY: as above.
            unsafe { KillTimer(window, HELD) };
            // csr: where the player left the ordinary window (LARP_WINDOW_PLACE).
            let mut now = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            // SAFETY: plain questions about the game's window.
            if !whole && unsafe { IsZoomed(window) == 0 && IsIconic(window) == 0 && GetWindowRect(window, &mut now) != 0 } {
                super::window_place::note(|kept| kept.ordinary = Some(corners(&now)));
            }
        }
        WM_TIMER if wparam == HELD => {
            GOES_ON.get().inspect(|says| says());
            return Some(0);
        }
        _ => {}
    }
    None
}

// ---- What the renderer asks --------------------------------------------------------------------------------------------------------------

/// The game's window, if there is one yet.
pub(crate) fn handle() -> Option<usize> {
    ours().map(|window| window as usize)
}

pub(crate) fn lives(window: usize) -> bool {
    // SAFETY: Windows takes any number for a window.
    unsafe { IsWindow(window as HWND) != 0 }
}

/// How large it is inside its frame, while it is on the screen.
pub(crate) fn inside() -> Option<[u32; 2]> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    // SAFETY: a plain question about the engine's window.
    let known = unsafe { GetClientRect(ours()?, &mut r) } != 0;
    Some(size(&r).map(|n| n.max(0) as u32)).filter(|size| known && !size.contains(&0))
}

/// It shows pictures of this size from here on.
pub(crate) fn shows([width, height]: [u32; 2]) {
    PICTURE.store(u64::from(width) << 32 | u64::from(height), Release);
}

/// Whether pictures of this size are larger than its screen. (Windows then has to make them smaller itself.)
pub(crate) fn larger_than_screen([width, height]: [u32; 2]) -> bool {
    let Some(window) = ours() else { return false };
    let [w, h] = size(&screen(window, MONITOR_DEFAULTTONEAREST).1).map(|n| n.max(0) as u32);
    w > 0 && h > 0 && (width > w || height > h)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_screen_is_named_by_its_number_main_first_or_by_its_name() {
        let screen = |device: &str, primary: bool, monitor: isize| Screen { device: device.into(), primary, monitor };
        let all = in_order(vec![screen(r"\\.\DISPLAY3", false, 3), screen(r"\\.\DISPLAY2", true, 2), screen(r"\\.\DISPLAY1", false, 1)]);
        assert_eq!(all.iter().map(|s| s.monitor).collect::<Vec<_>>(), [2, 1, 3]);
        assert_eq!(named("1", &all).map(|s| s.monitor), Some(2));
        assert_eq!(named(" 3 ", &all).map(|s| s.monitor), Some(3));
        assert_eq!(named(r"\\.\display1", &all).map(|s| s.monitor), Some(1));
        for none in ["", "primary", "0", "4", r"\\.\DISPLAY9"] {
            assert_eq!(named(none, &all), None, "{none:?}");
        }
    }

    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn the_input_method_is_detached_unless_an_off_word_keeps_it() {
        assert!(!ime_kept(None));
        assert!(!ime_kept(Some("1")));
        assert!(ime_kept(Some(" 0 ")));
        assert!(ime_kept(Some("off")));
    }

    #[test]
    fn an_ordinary_window_has_room_for_the_picture_or_for_as_much_as_there_is() {
        assert_eq!(within([1280, 720], [2560, 1440]), [1280, 720]);
        assert_eq!(within([3840, 2160], [2560, 1400]), [2488, 1400]);
        assert_eq!(within([3840, 2160], [1000, 1400]), [1000, 562]);
        assert_eq!(within([0, 0], [100, 100]), [0, 0]);
        let at = |r: RECT| [r.left, r.top, r.right, r.bottom];
        // In the middle of what the taskbar leaves; the frame comes on top of the picture.
        assert_eq!(at(place([1280, 720], &rect(0, 0, 2560, 1400), [16, 40])), [632, 320, 1928, 1080]);
        // As large as the screen: smaller, with its shape kept.
        assert_eq!(at(place([2560, 1440], &rect(100, 0, 2660, 1400), [16, 40])), [163, 0, 2596, 1400]);
    }

    #[test]
    fn a_place_no_screen_shows_is_none_to_go_back_to() {
        let all = screen(std::ptr::null_mut(), MONITOR_DEFAULTTOPRIMARY).1;
        assert!(on_a_screen(&rect(all.left + 10, all.top + 10, all.left + 700, all.top + 500)));
        assert!(!on_a_screen(&rect(-30_000, -30_000, -29_000, -29_500)));
    }

    #[test]
    fn messages_are_told_apart() {
        const ALT: isize = 1 << 29;
        let of = |message, wparam: u32, lparam| wish(message, wparam as usize, lparam);
        assert_eq!(of(WM_CLOSE, 0, 0), Some(Wish::End));
        // (Windows uses the lowest four bits itself.)
        assert_eq!(of(WM_SYSCOMMAND, SC_CLOSE | 3, 0), Some(Wish::End));
        assert_eq!(of(WM_SYSCOMMAND, SC_KEYMENU, 0), Some(Wish::Nothing));
        assert_eq!(of(WM_SYSCOMMAND, SC_MINIMIZE, 0), None);
        // What holds the thread until a key or a click ends it.
        assert_eq!(of(WM_SYSCOMMAND, SC_MOUSEMENU | 3, 0), Some(Wish::Nothing));
        assert_eq!((of(WM_NCRBUTTONUP, HTCAPTION, 0), of(WM_NCLBUTTONDOWN, HTSYSMENU, 0)), (Some(Wish::Nothing), Some(Wish::Nothing)));
        assert_eq!((of(WM_NCLBUTTONDOWN, HTCAPTION, 0), of(WM_NCLBUTTONDOWN, HTCLOSE, 0)), (None, None));
        assert_eq!(of(WM_SYSKEYDOWN, 13, ALT), Some(Wish::Change));
        assert_eq!(of(WM_SYSKEYDOWN, 13, ALT | 1 << 30), Some(Wish::Nothing));
        assert_eq!(of(WM_SYSCHAR, 13, ALT), Some(Wish::Nothing));
        assert_eq!(of(WM_SYSKEYDOWN, 13, 0), None);
        assert_eq!(of(WM_KEYDOWN, 13, ALT), None);
    }
}
