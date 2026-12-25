//! Performance alerts (csr; larp's `larp-gpu` `alerts.rs`): a short toast at the right edge of the picture when something
//! the renderer already measures keeps the game from its target for a while, saying what was measured and, where there is
//! one, what helps. F10's "Performance alerts" row (`perf_alerts`, or `LARP_PERF_ALERTS`) sets how much is said: off (the
//! default), important only, or all; a row per kind mutes that kind (`alert_<kind>`, or `LARP_PERF_ALERTS_MUTE`), and the
//! row's own line says the last alert and this session's counts. The session's counts are logged at the end of the run.
//!
//! Design (larp's, kept as it was):
//! - Honest figures only. Every number in a toast is one the renderer already keeps for F9 or its log (the frame times at
//!   the present, the card's busy share, its memory against its budget, the time draws waited for their pipelines, the
//!   gates' counts). A fix is named from a measured change of this session ([`Ledger`]: an F10 change, the frame time
//!   before and after, compared only when the same thing limited both sides); otherwise it points to the F10 row that
//!   helps, never to a made-up saving. Nothing is measured anew.
//! - Evidence, not samples ([`Track`]): each second in play a kind's meter rises by its gain when the second is bad and
//!   falls by its decay when it is good; the toast comes when the meter reaches its mark, once; it can come again only
//!   after the meter stood at zero for [`CALM_S`] and the kind's back-off passed (1, 3, 9, at most 15 minutes).
//! - Quiet when it would be in the way ([`Scene`]): nothing is judged or shown while F10 or the achievements' page is
//!   open, in the pause menu, in a cutscene or a faded-out screen (loading), while the window is behind, while the
//!   benchmark runs or the in-play pipeline window shows, or in the first [`GRACE_S`] after play resumes.
//! - Never a flood: one toast at a time, at most [`MOST_PER_MINUTE`] a minute and [`GAP_S`] between two; one that cannot
//!   show within [`PENDING_S`] is dropped (counted).
//! - Zero cost when off: the panels' thread reads one byte.
//!
//! "Upscaler" (larp's `runtime` kind, `alert_runtime`): an upscaler asked for that cannot run in this run, so the engine's
//! own answers; said once for each reason, the reason its loading gave (`crate::render::upscaler::problem`).
//!
//! On this engine (no translating layer between the title and the card) larp's "layer thread" kind has nothing to measure:
//! the card waiting on the layer's own submit thread (the engine's lists go to the card from its own threads). Its row is
//! not offered.
//!
//! Inspired by VODKA v0.7.7's `perf_alerts` and advisor (GPL-3.0-or-later, after TrustNo1's work), larp-more-better's
//! "+N fps" deltas and jaxe's stutter row (GPL-3.0-or-later); no code taken from them.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, Ordering::Relaxed};
use std::time::{Duration, Instant};

use csr_core::i18n;

use super::perf::Limit;

/// How much is said.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Level {
    Off = 0,
    /// What costs frames or the picture.
    Important = 1,
    /// Also what is worth knowing (hitches, small shader waits).
    All = 2,
}

impl Level {
    fn of(n: u8) -> Level {
        match n {
            0 => Level::Off,
            2 => Level::All,
            _ => Level::Important,
        }
    }
}

// Off unless asked for (the alerts are opt-in).
static LEVEL: AtomicU8 = AtomicU8::new(Level::Off as u8);

/// The F10 row (`LARP_PERF_ALERTS` gives it as the row): 0 off, 1 important, 2 all; `None` its default, off.
pub(crate) fn set_level(value: Option<f64>) {
    let level = value.map_or(Level::Off, |v| Level::of(v as u8));
    LEVEL.store(level as u8, Relaxed);
}

pub(crate) fn level() -> Level {
    Level::of(LEVEL.load(Relaxed))
}

/// What an alert is about. The order is the F10 rows'.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// Frames slower than the target, and what limits them (the card or the game's threads).
    Frames = 0,
    /// The card's memory at its budget.
    Vram = 1,
    /// Draws waiting for their pipelines in play.
    Shaders = 2,
    /// Repeated hitches no counter explains.
    Hitches = 3,
    /// A gate counted something in the last 5 s.
    Integrity = 4,
    /// An upscaler asked for that cannot run in this run, and why (larp's `runtime` kind).
    Runtime = 5,
}

pub(crate) const KINDS: [Kind; 6] = [Kind::Frames, Kind::Vram, Kind::Shaders, Kind::Hitches, Kind::Integrity, Kind::Runtime];

impl Kind {
    /// Its name in `LARP_PERF_ALERTS_MUTE`, the F10 row's key (`alert_<key>`) and the log.
    pub(crate) const fn key(self) -> &'static str {
        match self {
            Kind::Frames => "frames",
            Kind::Vram => "vram",
            Kind::Shaders => "shaders",
            Kind::Hitches => "hitches",
            Kind::Integrity => "integrity",
            Kind::Runtime => "runtime",
        }
    }

    const fn bit(self) -> u32 {
        1 << self as u32
    }
}

/// The kinds muted in F10, a bit each.
static MUTED: AtomicU32 = AtomicU32::new(0);
/// The kinds `LARP_PERF_ALERTS_MUTE` mutes ([`UNREAD`] until read).
static ENV_MUTED: AtomicU32 = AtomicU32::new(UNREAD);
const UNREAD: u32 = u32::MAX;

/// An F10 row: kind `index` ([`KINDS`]) muted (its value 0) or not.
pub(crate) fn set_muted(index: usize, value: Option<f64>) {
    let Some(kind) = KINDS.get(index) else { return };
    if value == Some(0.0) {
        MUTED.fetch_or(kind.bit(), Relaxed);
    } else {
        MUTED.fetch_and(!kind.bit(), Relaxed);
    }
}

/// The kinds a `LARP_PERF_ALERTS_MUTE` value names (by [`Kind::key`], comma or space apart; `all` every one).
pub(crate) fn parse_mutes(text: &str) -> u32 {
    text.split([',', ' ', ';'])
        .map(|w| w.trim().to_ascii_lowercase())
        .filter(|w| !w.is_empty())
        .map(|w| if w == "all" { KINDS.iter().fold(0, |m, k| m | k.bit()) } else { KINDS.iter().find(|k| k.key() == w).map_or(0, |k| k.bit()) })
        .fold(0, |m, b| m | b)
}

fn muted() -> u32 {
    let mut env = ENV_MUTED.load(Relaxed);
    if env == UNREAD {
        env = std::env::var("LARP_PERF_ALERTS_MUTE").map_or(0, |v| parse_mutes(&v));
        ENV_MUTED.store(env, Relaxed);
    }
    MUTED.load(Relaxed) | env
}

/// Where the game is, as far as alerts care.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Scene {
    Play,
    /// F10, the achievements' page, the pause menu, a cutscene, a faded-out screen, the window behind, the benchmark.
    Quiet,
}

/// After play resumes, nothing is judged for this long (loading in, the camera settling).
pub(crate) const GRACE_S: f64 = 10.0;
/// A raised kind is cleared after its meter stood at zero this long.
pub(crate) const CALM_S: f64 = 10.0;
/// At most this many toasts in any minute.
pub(crate) const MOST_PER_MINUTE: usize = 2;
/// Between the end of one toast and the next.
pub(crate) const GAP_S: f64 = 8.0;
/// A toast that cannot show within this long is dropped.
pub(crate) const PENDING_S: f64 = 30.0;
/// How long a toast stays (before its fade out).
const LIFE_IMPORTANT_S: f32 = 7.0;
const LIFE_INFO_S: f32 = 5.0;
const FADE_IN_S: f32 = 0.4;
const FADE_OUT_S: f32 = 0.8;

/// One second of what the renderer measured.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sample {
    /// Seconds since alerts began.
    pub secs: f64,
    pub scene: Scene,
    /// The in-play pipeline window shows (its own words say it).
    pub warmup: bool,
    /// The frames in the second, their mean and longest time, and the hitches (frames far over the second before's mean).
    pub frames: u32,
    pub mean_ms: f32,
    pub longest_ms: f32,
    pub hitches: u32,
    /// The frame rate aimed at: the cap, else 30.
    pub target: u32,
    /// What limits the rate (F9's "limited by").
    pub bound: Option<Limit>,
    /// Milliseconds draws waited for their pipelines in the second (all threads), and those asked for and not made.
    pub pipeline_wait_ms: f32,
    pub queued: u64,
    /// The card's memory in use and its budget.
    pub vram: Option<[u64; 2]>,
    /// The gates' last 5 s window: 0 none counted, 2 one counted; its message key.
    pub integrity: (u8, &'static str),
    /// An upscaler asked for that is not to be had, and why (`crate::render::upscaler::problem`).
    pub runtime: Option<String>,
}

impl Sample {
    fn fps(&self) -> f32 {
        if self.mean_ms > 0.0 { 1000.0 / self.mean_ms } else { 0.0 }
    }

    /// Below the target (by more than 8 %), and not because of the cap.
    fn slow(&self) -> bool {
        self.frames > 0 && self.fps() < self.target as f32 * 0.92 && !matches!(self.bound, Some(Limit::Cap(_)))
    }

    fn vram_full(&self) -> Option<bool> {
        self.vram.map(|[used, budget]| budget > 0 && u128::from(used) * 100 >= u128::from(budget) * 97)
    }
}

/// A toast's words.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Toast {
    pub kind: Kind,
    pub important: bool,
    pub head: String,
    pub hint: String,
    /// The F10 row that helps (an option's key, or `*auto`: the recommended settings): F10 opened within [`JUMP_FOR`] of the toast opens
    /// on it (larp's jump).
    pub jump: &'static str,
}

/// How long after a toast F10 opens at the row that helps.
const JUMP_FOR: Duration = Duration::from_secs(30);

/// How a meter kind's evidence moves: up by `gain` a bad second, down by `decay` a good one, raised at `mark`, never above `most`.
#[derive(Clone, Copy, Debug)]
struct Rule {
    gain: u32,
    decay: u32,
    mark: u32,
    most: u32,
}

/// The kinds judged second by second, with their rules; integrity is said on a change.
fn rule(kind: Kind) -> Option<Rule> {
    Some(match kind {
        // About 8 s of slow frames (a good second takes two back).
        Kind::Frames => Rule { gain: 1, decay: 2, mark: 8, most: 12 },
        // 5 s at the budget.
        Kind::Vram => Rule { gain: 1, decay: 1, mark: 5, most: 8 },
        // 2 s of heavy waits in a few.
        Kind::Shaders => Rule { gain: 2, decay: 1, mark: 4, most: 8 },
        // A hitch in 3 or 4 seconds of a short while.
        Kind::Hitches => Rule { gain: 3, decay: 1, mark: 9, most: 12 },
        Kind::Integrity | Kind::Runtime => return None,
    })
}

/// Whether the second is bad for `kind`; `None` when it says nothing about it.
fn bad(kind: Kind, s: &Sample) -> Option<bool> {
    match kind {
        Kind::Frames => (s.frames > 0).then(|| s.slow()),
        Kind::Vram => s.vram_full(),
        Kind::Shaders => Some(s.pipeline_wait_ms >= 40.0),
        Kind::Hitches => (s.frames > 0).then(|| s.hitches >= 1 && s.pipeline_wait_ms < 10.0),
        Kind::Integrity | Kind::Runtime => None,
    }
}

/// A meter kind over time.
#[derive(Clone, Copy, Debug, Default)]
struct Track {
    meter: u32,
    raised: bool,
    calm_since: Option<f64>,
    rearm_at: f64,
    /// Times raised so far (the back-off grows with them).
    strikes: u32,
}

/// The wait before a kind can be raised again after its `strikes`-th clear: 1, 3, 9, 15 min.
pub(crate) fn back_off(strikes: u32) -> f64 {
    (60.0 * 3f64.powi(strikes.saturating_sub(1).min(8) as i32)).min(900.0)
}

impl Track {
    /// Steps by one judged second; whether the kind is raised now.
    fn step(&mut self, rule: Rule, bad: Option<bool>, now: f64) -> bool {
        match bad {
            Some(true) => self.meter = (self.meter + rule.gain).min(rule.most),
            Some(false) => self.meter = self.meter.saturating_sub(rule.decay),
            None => {}
        }
        if self.raised {
            if self.meter == 0 {
                let since = *self.calm_since.get_or_insert(now);
                if now - since >= CALM_S {
                    self.raised = false;
                    self.calm_since = None;
                    self.rearm_at = now + back_off(self.strikes);
                }
            } else {
                self.calm_since = None;
            }
            return false;
        }
        if self.meter >= rule.mark && now >= self.rearm_at {
            self.raised = true;
            self.strikes += 1;
            return true;
        }
        false
    }
}

/// A kind's counts this session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Tally {
    pub raised: u32,
    pub shown: u32,
    /// Raised but not shown in time (another toast, the rate limit, play stopped).
    pub held: u32,
    /// Raised but muted or under the level.
    pub muted: u32,
    /// Judged seconds that were bad.
    pub bad_s: u32,
}

/// What may show: the level and the muted kinds.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Gate {
    pub level: Level,
    pub muted: u32,
}

impl Gate {
    fn lets(self, t: &Toast) -> bool {
        self.muted & t.kind.bit() == 0
            && match self.level {
                Level::Off => false,
                Level::Important => t.important,
                Level::All => true,
            }
    }
}

/// The alerts' judgement, apart from the clock and the screen: steps by one [`Sample`] a second.
#[derive(Debug, Default)]
pub(crate) struct Watch {
    tracks: [Track; KINDS.len()],
    pending: Vec<(Toast, f64)>,
    shown_at: VecDeque<f64>,
    busy_until: f64,
    play_since: Option<f64>,
    /// The integrity level last said, and since when it is clean again.
    integrity_said: u8,
    /// The upscaler's problem last said: each one once.
    runtime_said: Option<String>,
    green_since: Option<f64>,
    pub tally: [Tally; KINDS.len()],
    pub last: Option<(Toast, f64)>,
}

impl Watch {
    /// Whether `s` is a second that is judged (in play, past the grace).
    fn judging(&mut self, s: &Sample) -> bool {
        let play = s.scene == Scene::Play && !s.warmup;
        if !play {
            self.play_since = None;
            return false;
        }
        let since = *self.play_since.get_or_insert(s.secs);
        s.secs - since >= GRACE_S
    }

    /// Steps by `s`; the toast to show now, if any.
    pub(crate) fn step(&mut self, s: &Sample, gate: Gate, ledger: &Ledger) -> Option<Toast> {
        let judging = self.judging(s);
        let mut raised = Vec::new();
        if judging {
            for kind in KINDS {
                let Some(rule) = rule(kind) else { continue };
                let bad = bad(kind, s);
                if bad == Some(true) {
                    self.tally[kind as usize].bad_s += 1;
                }
                if self.tracks[kind as usize].step(rule, bad, s.secs) {
                    raised.push(kind);
                }
            }
            // Integrity: said when it gets worse; clean for a minute, it can be said again.
            let (level, _) = s.integrity;
            if level > self.integrity_said {
                self.integrity_said = level;
                raised.push(Kind::Integrity);
            }
            if level == 0 {
                let since = *self.green_since.get_or_insert(s.secs);
                if s.secs - since >= 60.0 {
                    self.integrity_said = 0;
                }
            } else {
                self.green_since = None;
            }
            // An upscaler that cannot run: said once for each reason (larp's).
            if let Some(why) = &s.runtime
                && self.runtime_said.as_ref() != Some(why)
            {
                self.runtime_said = Some(why.clone());
                raised.push(Kind::Runtime);
            }
        }
        for kind in raised {
            let toast = compose(kind, s, ledger);
            let tally = &mut self.tally[kind as usize];
            tally.raised += 1;
            if gate.lets(&toast) {
                self.pending.retain(|(t, _)| t.kind != kind);
                self.pending.push((toast, s.secs));
            } else {
                tally.muted += 1;
            }
        }
        // Dropped: too old, or no longer let through (muted since, the level lowered).
        let tally = &mut self.tally;
        self.pending.retain(|(t, at)| {
            let keep = s.secs - at < PENDING_S && gate.lets(t);
            if !keep {
                tally[t.kind as usize].held += 1;
            }
            keep
        });
        while self.shown_at.front().is_some_and(|&at| s.secs - at >= 60.0) {
            self.shown_at.pop_front();
        }
        if !judging || s.secs < self.busy_until || self.shown_at.len() >= MOST_PER_MINUTE || self.pending.is_empty() {
            return None;
        }
        // The important first, then the oldest.
        let at = (0..self.pending.len()).min_by(|&a, &b| {
            let (ta, wa) = &self.pending[a];
            let (tb, wb) = &self.pending[b];
            tb.important.cmp(&ta.important).then(wa.total_cmp(wb))
        })?;
        let (toast, _) = self.pending.remove(at);
        self.shown_at.push_back(s.secs);
        let life = if toast.important { LIFE_IMPORTANT_S } else { LIFE_INFO_S };
        self.busy_until = s.secs + f64::from(life + FADE_IN_S + FADE_OUT_S) + GAP_S;
        self.tally[toast.kind as usize].shown += 1;
        self.last = Some((toast.clone(), s.secs));
        Some(toast)
    }

    /// The session's counts in one line ("frames 2 (1 shown) ..."), or `None` with none raised.
    pub(crate) fn summary(&self) -> Option<String> {
        let parts: Vec<String> =
            KINDS.iter().zip(&self.tally).filter(|(_, t)| t.raised > 0).map(|(k, t)| format!("{} {} ({} shown)", k.key(), t.raised, t.shown)).collect();
        (!parts.is_empty()).then(|| parts.join(", "))
    }
}

fn t(key: &str) -> &str {
    i18n::text(key)
}

fn f(key: &str, args: &[&dyn std::fmt::Display]) -> String {
    i18n::format(key, args)
}

/// A toast's words for `kind`, from the second that raised it.
pub(crate) fn compose(kind: Kind, s: &Sample, ledger: &Ledger) -> Toast {
    let fps = format!("{:.0}", s.fps());
    let over = format!("{:.1}", (s.mean_ms - 1000.0 / s.target.max(1) as f32).max(0.0));
    // (The row that helps, as larp's toasts name it: the recommended settings, the draw distance, the texture detail, else the alerts' own.)
    let (important, head, hint, jump) = match kind {
        Kind::Frames => match s.bound {
            Some(Limit::Gpu(_)) => {
                let hint = ledger
                    .costliest()
                    .map(|(what, ms)| f("alerts.hint.measured", &[&what, &format!("{ms:.1}")]))
                    .unwrap_or_else(|| t("alerts.hint.gpu").to_owned());
                (true, f("alerts.frames.gpu", &[&s.target, &fps, &over]), hint, "*auto")
            }
            Some(Limit::Game) => (true, f("alerts.frames.game", &[&s.target, &fps]), t("alerts.hint.game").to_owned(), "draw_distance"),
            _ => (true, f("alerts.frames.other", &[&s.target, &fps]), t("alerts.hint.other").to_owned(), "perf_alerts"),
        },
        Kind::Vram => {
            let [used, budget] = s.vram.unwrap_or([0, 0]);
            let gb = |b: u64| format!("{:.1}", b as f64 / f64::from(1u32 << 30));
            (true, f("alerts.vram", &[&gb(used), &gb(budget)]), t("alerts.hint.vram").to_owned(), "texture_detail")
        }
        Kind::Shaders => (
            s.pipeline_wait_ms >= 150.0,
            f("alerts.shaders", &[&format!("{:.0}", s.pipeline_wait_ms), &s.queued]),
            t("alerts.hint.shaders").to_owned(),
            "perf_alerts",
        ),
        Kind::Hitches => (false, f("alerts.hitches", &[&format!("{:.0}", s.longest_ms)]), t("alerts.hint.hitches").to_owned(), "perf_alerts"),
        Kind::Integrity => {
            let (level, why) = s.integrity;
            let key = if level >= 2 { "alerts.integrity.fail" } else { "alerts.integrity.check" };
            (level >= 2, f(key, &[&t(why)]), t("alerts.hint.integrity").to_owned(), "perf_alerts")
        }
        Kind::Runtime => (true, f("alerts.runtime", &[&s.runtime.as_deref().unwrap_or("-")]), t("alerts.hint.runtime").to_owned(), "upscaler"),
    };
    Toast { kind, important, head, hint, jump }
}

/// What limits a second, for comparing two sides of a change: the cap, the card, the game, not known.
fn bound_class(b: Option<Limit>) -> u8 {
    match b {
        Some(Limit::Cap(_)) => 0,
        Some(Limit::Gpu(_)) => 1,
        Some(Limit::Game) => 2,
        None => 4,
    }
}

/// An F10 change, measured: the mean frame time of the seconds in play before it and after.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Measured {
    pub what: String,
    pub before_ms: f32,
    pub after_ms: f32,
    /// The same thing limited every second of both sides (else the two say nothing of it).
    pub comparable: bool,
    /// And it was the card.
    pub gpu: bool,
}

#[derive(Clone, Debug)]
struct Open {
    what: String,
    before: Option<(f32, u8)>,
    after: Vec<(f32, u8)>,
    settle: u32,
}

/// The measured changes of this session (the "+N fps" of a change, as measured here).
#[derive(Clone, Debug, Default)]
pub(crate) struct Ledger {
    recent: VecDeque<(f32, u8)>,
    open: Option<Open>,
    pub done: VecDeque<Measured>,
}

/// In-play seconds kept as the "before" of a change, and those taken "after" it (past [`SETTLE`] more, for the frame
/// reset and the streaming to settle).
const BEFORE: usize = 6;
const AFTER: usize = 5;
const SETTLE: u32 = 2;

impl Ledger {
    /// A change was made (`what`: "label old -> new").
    pub(crate) fn note(&mut self, what: &str) {
        match &mut self.open {
            // Another change before the first was measured: measured together.
            Some(o) => {
                o.what = format!("{}, {what}", o.what);
                o.after.clear();
                o.settle = SETTLE;
            }
            None => {
                let before = (self.recent.len() >= 3).then(|| {
                    let n = self.recent.len() as f32;
                    let mean = self.recent.iter().map(|r| r.0).sum::<f32>() / n;
                    let class = if self.recent.iter().all(|r| r.1 == self.recent[0].1) { self.recent[0].1 } else { u8::MAX };
                    (mean, class)
                });
                self.open = Some(Open { what: what.to_owned(), before, after: Vec::new(), settle: SETTLE });
            }
        }
        self.recent.clear();
    }

    /// A second: kept when in play.
    pub(crate) fn step(&mut self, s: &Sample, play: bool) {
        if !play || s.frames == 0 {
            return;
        }
        let entry = (s.mean_ms, bound_class(s.bound));
        let Some(o) = &mut self.open else {
            self.recent.push_back(entry);
            if self.recent.len() > BEFORE {
                self.recent.pop_front();
            }
            return;
        };
        if o.settle > 0 {
            o.settle -= 1;
            return;
        }
        o.after.push(entry);
        if o.after.len() < AFTER {
            return;
        }
        let o = self.open.take().expect("open above");
        if let Some((before_ms, class)) = o.before {
            let after_ms = o.after.iter().map(|a| a.0).sum::<f32>() / o.after.len() as f32;
            let comparable = class != u8::MAX && class != 0 && o.after.iter().all(|a| a.1 == class);
            self.done.push_back(Measured { what: o.what, before_ms, after_ms, comparable, gpu: class == 1 });
            if self.done.len() > 8 {
                self.done.pop_front();
            }
        }
    }

    /// The change measured to cost the card the most (half a millisecond at least): what it was and the milliseconds it added.
    pub(crate) fn costliest(&self) -> Option<(String, f32)> {
        self.done
            .iter()
            .filter(|m| m.comparable && m.gpu && m.after_ms - m.before_ms >= 0.5)
            .max_by(|a, b| (a.after_ms - a.before_ms).total_cmp(&(b.after_ms - b.before_ms)))
            .map(|m| (m.what.clone(), m.after_ms - m.before_ms))
    }

    /// The last measured change in words, for F10.
    pub(crate) fn latest(&self) -> Option<String> {
        let m = self.done.back()?;
        let fps = |ms: f32| 1000.0 / ms.max(0.001);
        Some(if m.comparable {
            let delta = fps(m.after_ms) - fps(m.before_ms);
            f("alerts.ledger", &[&m.what, &format!("{:.0}", fps(m.before_ms)), &format!("{:.0}", fps(m.after_ms)), &format!("{delta:+.1}")])
        } else {
            f("alerts.ledger_apart", &[&m.what])
        })
    }
}

/// Whether a frame of `ms` is a hitch after a second whose mean was `mean`.
pub(crate) fn hitch(ms: f32, mean: f32) -> bool {
    mean > 0.0 && ms > (2.5 * mean).max(mean + 20.0)
}

/// A toast's alpha `t` seconds after it came, staying `life` seconds.
pub(crate) fn fade(t: f32, life: f32) -> f32 {
    if t < FADE_IN_S {
        (t / FADE_IN_S).max(0.05)
    } else if t < FADE_IN_S + life {
        1.0
    } else {
        (1.0 - (t - FADE_IN_S - life) / FADE_OUT_S).max(0.0)
    }
}

/// What the renderer counted, as the sampler reads it once a second.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Read {
    pub frames: u64,
    /// Nanoseconds draws waited for their pipelines, all threads, since the start.
    pub program_wait_ns: u64,
}

/// The alerts while they run: the judgement, the ledger, the toast. Kept by the panels' thread.
pub(crate) struct Live {
    began: Instant,
    second_from: Instant,
    read: Read,
    prev_mean: f32,
    watch: Watch,
    ledger: Ledger,
    /// The toast up, since when, its life.
    toast: Option<(Toast, Instant, f32)>,
    /// The row the newest toast points to, and when it came (taken once by F10, [`take_jump`]).
    jump: Option<(&'static str, Instant)>,
}

static LIVE: Mutex<Option<Live>> = Mutex::new(None);
/// F10 changes waiting for the ledger (from the menu's thread).
static CHANGES: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What one second of the renderer's counts says: `times` the frames of the last minute (oldest first), `read` the counts
/// now, `was` the counts a second (`elapsed`) ago.
pub(crate) struct Second<'a> {
    pub times: &'a [f32],
    pub read: Read,
    pub elapsed: f32,
    pub scene: Scene,
    pub warmup: bool,
    pub cap: u32,
    pub busy: Option<f32>,
    pub queued: u64,
    pub vram: Option<[u64; 2]>,
    pub gates: Option<[u64; 4]>,
}

/// The integrity of the gates' last window: the first gate that counted.
pub(crate) fn integrity(gates: Option<[u64; 4]>) -> (u8, &'static str) {
    const WHY: [&str; 4] = ["perf.integrity.why.g1", "perf.integrity.why.g2", "perf.integrity.why.g3", "perf.integrity.why.g4"];
    match gates.and_then(|g| g.iter().position(|&n| n > 0)) {
        Some(i) => (2, WHY[i]),
        None => (0, "perf.integrity.why.ok"),
    }
}

impl Live {
    fn new(now: Instant, read: Read) -> Live {
        Live { began: now, second_from: now, read, prev_mean: 0.0, watch: Watch::default(), ledger: Ledger::default(), toast: None, jump: None }
    }

    fn sample(&mut self, now: Instant, second: &Second) -> Sample {
        let new = second.read.frames.saturating_sub(self.read.frames).min(second.times.len() as u64) as usize;
        let frames = &second.times[second.times.len() - new..];
        let mean_ms = if frames.is_empty() { 0.0 } else { frames.iter().sum::<f32>() / frames.len() as f32 };
        let longest_ms = frames.iter().copied().fold(0.0, f32::max);
        let hitches = frames.iter().filter(|&&ms| hitch(ms, self.prev_mean)).count() as u32;
        let waited = second.read.program_wait_ns.saturating_sub(self.read.program_wait_ns) as f32 / 1e6 / second.elapsed.max(0.001);
        let fps = if mean_ms > 0.0 { 1000.0 / mean_ms } else { 0.0 };
        Sample {
            secs: now.duration_since(self.began).as_secs_f64(),
            scene: second.scene,
            warmup: second.warmup,
            frames: frames.len() as u32,
            mean_ms,
            longest_ms,
            hitches,
            target: if second.cap > 0 { second.cap } else { 30 },
            bound: super::perf::limit(fps, second.cap, second.busy),
            pipeline_wait_ms: waited,
            queued: second.queued,
            vram: second.vram,
            integrity: integrity(second.gates),
            runtime: crate::render::upscaler::problem(),
        }
    }
}

/// Whether the alerts are on at all (one byte).
pub(crate) fn on() -> bool {
    LEVEL.load(Relaxed) != Level::Off as u8
}

/// Whether a second has passed since the last sample (or none was taken): the panels' thread then reads the counts.
pub(crate) fn due(now: Instant) -> bool {
    lock(&LIVE).as_ref().is_none_or(|live| now.duration_since(live.second_from) >= Duration::from_secs(1))
}

/// One second of counts (the panels' thread, while [`on`]): the judgement steps. Off, the alerts forget their toast.
pub(crate) fn second(now: Instant, second: &Second) {
    let mut held = lock(&LIVE);
    let live = held.get_or_insert_with(|| Live::new(now, second.read));
    if now.duration_since(live.second_from) < Duration::from_secs(1) {
        return;
    }
    let s = live.sample(now, second);
    if s.frames > 0 {
        live.prev_mean = s.mean_ms;
    }
    (live.second_from, live.read) = (now, second.read);
    let play = s.scene == Scene::Play && !s.warmup;
    for change in lock(&CHANGES).drain(..) {
        live.ledger.note(&change);
    }
    live.ledger.step(&s, play);
    if !play {
        live.toast = None;
    }
    let gate = Gate { level: level(), muted: muted() };
    if let Some(toast) = live.watch.step(&s, gate, &live.ledger) {
        tracing::info!(kind = toast.kind.key(), important = toast.important, head = %toast.head, hint = %toast.hint, "alerts: toast");
        let life = if toast.important { LIFE_IMPORTANT_S } else { LIFE_INFO_S };
        live.jump = Some((toast.jump, now));
        live.toast = Some((toast, now, life));
    }
}

/// The toast to draw at `now`: head, hint, whether important, and its alpha in quarters (1 to 4); none when there is none
/// (or the alerts are off).
pub(crate) fn toast(now: Instant) -> Option<(String, String, bool, u8)> {
    let mut held = lock(&LIVE);
    let live = held.as_mut()?;
    if !on() {
        live.toast = None;
        return None;
    }
    let (toast, at, life) = live.toast.as_ref()?;
    let t = now.duration_since(*at).as_secs_f32();
    let alpha = fade(t, *life);
    if alpha <= 0.0 && t > FADE_IN_S {
        live.toast = None;
        return None;
    }
    Some((toast.head.clone(), toast.hint.clone(), toast.important, ((alpha * 4.0).ceil() as u8).clamp(1, 4)))
}

/// An F10 change in play (`what` as "label old -> new"): measured from the seconds in play around it.
pub(crate) fn note_change(what: String) {
    if on() {
        lock(&CHANGES).push(what);
    }
}

/// The F10 row a fresh toast points to, taken once: none without a toast in the last [`JUMP_FOR`].
pub(crate) fn take_jump() -> Option<&'static str> {
    take_jump_at(Instant::now())
}

fn take_jump_at(now: Instant) -> Option<&'static str> {
    let mut held = lock(&LIVE);
    let (key, at) = held.as_mut()?.jump.take()?;
    (now.saturating_duration_since(at) < JUMP_FOR).then_some(key)
}

/// The F10 row's line: the last alert, the session's counts, the last measured change.
pub(crate) fn status() -> String {
    let held = lock(&LIVE);
    let Some(live) = held.as_ref() else { return String::new() };
    let mut said = Vec::new();
    if let Some((toast, at)) = &live.watch.last {
        let ago = (live.began.elapsed().as_secs_f64() - at).max(0.0) as u64;
        said.push(f("alerts.status.last", &[&toast.head, &toast.hint, &ago]));
    }
    if let Some(summary) = live.watch.summary() {
        said.push(f("alerts.status.session", &[&summary]));
    }
    if let Some(change) = live.ledger.latest() {
        said.push(change);
    }
    said.join(" ")
}

/// Logs the session's counts once (the end of the run).
pub(crate) fn session_summary() {
    static SAID: AtomicBool = AtomicBool::new(false);
    if SAID.swap(true, Relaxed) {
        return;
    }
    let held = lock(&LIVE);
    let Some(live) = held.as_ref() else { return };
    for (kind, tally) in KINDS.iter().zip(&live.watch.tally) {
        if tally.raised > 0 || tally.bad_s > 0 {
            tracing::info!(
                kind = kind.key(),
                raised = tally.raised,
                shown = tally.shown,
                held_back = tally.held,
                muted = tally.muted,
                bad_seconds = tally.bad_s,
                "alerts: session summary"
            );
        }
    }
    let measured: Vec<String> = live.ledger.done.iter().map(|m| format!("{} {:.1}->{:.1} ms", m.what, m.before_ms, m.after_ms)).collect();
    tracing::info!(
        level = ?level(),
        summary = %live.watch.summary().unwrap_or_else(|| "none raised".to_owned()),
        measured_changes = ?measured,
        "alerts: session"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Gate = Gate { level: Level::All, muted: 0 };

    /// A healthy second in play at 30 fps capped at 30.
    fn calm(secs: f64) -> Sample {
        Sample {
            secs,
            scene: Scene::Play,
            warmup: false,
            frames: 30,
            mean_ms: 33.3,
            longest_ms: 36.0,
            hitches: 0,
            target: 30,
            bound: Some(Limit::Cap(30)),
            pipeline_wait_ms: 0.0,
            queued: 0,
            vram: Some([6 << 30, 10 << 30]),
            integrity: (0, "perf.integrity.why.ok"),
            runtime: None,
        }
    }

    /// GPU-bound at 24 fps.
    fn gpu_slow(secs: f64) -> Sample {
        Sample { frames: 24, mean_ms: 41.7, bound: Some(Limit::Gpu(98.0)), ..calm(secs) }
    }

    /// Steps `w` by `f(second)` for seconds `from..to`; the seconds a toast came at, and of what.
    fn run(w: &mut Watch, from: u32, to: u32, gate: Gate, f: impl Fn(f64) -> Sample) -> Vec<(u32, Kind)> {
        let ledger = Ledger::default();
        (from..to).filter_map(|i| w.step(&f(f64::from(i)), gate, &ledger).map(|t| (i, t.kind))).collect()
    }

    #[test]
    fn each_toast_points_to_the_row_that_helps() {
        let ledger = Ledger::default();
        let jump = |kind, s: &Sample| compose(kind, s, &ledger).jump;
        assert_eq!(jump(Kind::Frames, &gpu_slow(0.0)), "*auto");
        assert_eq!(jump(Kind::Frames, &Sample { bound: Some(Limit::Game), ..gpu_slow(0.0) }), "draw_distance");
        assert_eq!(jump(Kind::Vram, &calm(0.0)), "texture_detail");
        for kind in [Kind::Shaders, Kind::Hitches, Kind::Integrity] {
            assert_eq!(jump(kind, &calm(0.0)), "perf_alerts");
        }
        // Every row named is one of csr's F10 (an option's key, or the recommended settings' action).
        assert_eq!(jump(Kind::Runtime, &Sample { runtime: Some("DLSS not there".into()), ..calm(0.0) }), "upscaler");
        for key in ["draw_distance", "texture_detail", "perf_alerts", "*auto", "upscaler"] {
            assert!(super::super::layout::LAYOUT.iter().flat_map(|(_, s)| s.iter()).any(|(_, keys)| keys.contains(&key)), "{key}");
        }
    }

    #[test]
    fn a_single_slow_second_or_a_few_raise_nothing() {
        let mut w = Watch::default();
        let got = run(&mut w, 0, 120, ON, |s| if (s as u32) % 3 == 0 { gpu_slow(s) } else { calm(s) });
        assert!(got.is_empty(), "{got:?}");
    }

    #[test]
    fn sustained_slow_frames_raise_once_after_the_grace_and_the_mark() {
        let mut w = Watch::default();
        let got = run(&mut w, 0, 200, ON, gpu_slow);
        // The grace (10 s), then 8 bad seconds: the 8th judged second is second 17.
        assert_eq!(got, vec![(17, Kind::Frames)]);
        assert_eq!(w.tally[Kind::Frames as usize].raised, 1);
        assert!(w.tally[Kind::Frames as usize].bad_s > 150);
    }

    #[test]
    fn a_cleared_kind_waits_its_back_off_and_it_grows() {
        let mut w = Watch::default();
        let slow_until = |end: u32| move |s: f64| if (s as u32) < end { gpu_slow(s) } else { calm(s) };
        assert_eq!(run(&mut w, 0, 30, ON, slow_until(30)), vec![(17, Kind::Frames)]);
        let got = run(&mut w, 30, 100, ON, |s| if s < 60.0 { calm(s) } else { gpu_slow(s) });
        assert!(got.is_empty(), "{got:?}");
        assert_eq!(run(&mut w, 100, 110, ON, gpu_slow), vec![(105, Kind::Frames)]);
        assert_eq!([back_off(1), back_off(2), back_off(3), back_off(9)], [60.0, 180.0, 540.0, 900.0]);
    }

    #[test]
    fn quiet_scenes_freeze_judging_and_grace_starts_again() {
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 60, ON, |s| Sample { scene: Scene::Quiet, ..gpu_slow(s) }).is_empty());
        assert_eq!(w.tally[Kind::Frames as usize].bad_s, 0);
        assert_eq!(run(&mut w, 60, 90, ON, gpu_slow), vec![(77, Kind::Frames)]);
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 60, ON, |s| Sample { warmup: true, ..gpu_slow(s) }).is_empty());
    }

    #[test]
    fn rate_limit_spaces_toasts_and_holds_back_the_rest() {
        let mut w = Watch::default();
        let bad = |s: f64| Sample { vram: Some([10 << 30, 10 << 30]), pipeline_wait_ms: 200.0, integrity: (2, "perf.integrity.why.g1"), ..gpu_slow(s) };
        let got = run(&mut w, 0, 61, ON, bad);
        for pair in got.windows(2) {
            assert!(pair[1].0 - pair[0].0 >= 16, "{got:?}");
        }
        for (i, &(at, _)) in got.iter().enumerate() {
            assert!(got[i..].iter().take_while(|(b, _)| b - at < 60).count() <= MOST_PER_MINUTE, "{got:?}");
        }
        assert_eq!(got[0], (10, Kind::Integrity));
        assert!(w.tally.iter().map(|t| t.held).sum::<u32>() > 0, "{:?}", w.tally);
    }

    #[test]
    fn the_level_and_mutes_gate_what_shows() {
        let hitchy = |s: f64| Sample { hitches: 1, longest_ms: 140.0, ..calm(s) };
        let important = Gate { level: Level::Important, muted: 0 };
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 40, important, hitchy).is_empty());
        assert_eq!(w.tally[Kind::Hitches as usize].muted, 1);
        let mut w = Watch::default();
        assert_eq!(run(&mut w, 0, 40, ON, hitchy), vec![(12, Kind::Hitches)]);
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 40, Gate { level: Level::All, muted: Kind::Frames.bit() }, gpu_slow).is_empty());
        assert_eq!(w.tally[Kind::Frames as usize], Tally { raised: 1, shown: 0, held: 0, muted: 1, bad_s: 30 });
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 40, Gate { level: Level::Off, muted: 0 }, gpu_slow).is_empty());
    }

    #[test]
    fn the_cap_is_never_slow() {
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 60, ON, calm).is_empty());
        let mut w = Watch::default();
        let free = |s: f64| Sample { mean_ms: 22.2, frames: 45, bound: Some(Limit::Gpu(99.0)), ..calm(s) };
        assert!(run(&mut w, 0, 60, ON, free).is_empty());
    }

    #[test]
    fn integrity_is_said_when_it_gets_worse_and_again_after_a_clean_minute() {
        let mut w = Watch::default();
        let lvl = |l: u8| move |s: f64| Sample { integrity: (l, "perf.integrity.why.g3"), ..calm(s) };
        assert_eq!(run(&mut w, 0, 30, ON, lvl(2)), vec![(10, Kind::Integrity)]);
        assert!(run(&mut w, 30, 60, ON, lvl(0)).is_empty());
        assert!(run(&mut w, 60, 70, ON, lvl(2)).is_empty(), "not a minute clean");
        assert!(run(&mut w, 70, 131, ON, lvl(0)).is_empty());
        assert_eq!(run(&mut w, 131, 140, ON, lvl(2)), vec![(131, Kind::Integrity)]);
        assert_eq!(integrity(Some([0, 0, 3, 1])), (2, "perf.integrity.why.g3"));
        assert_eq!(integrity(Some([0; 4])).0, 0);
        assert_eq!(integrity(None).0, 0);
    }

    #[test]
    fn an_upscaler_problem_is_said_once_for_each_reason() {
        let mut w = Watch::default();
        let why = |s: f64| Sample { runtime: Some("FSR not there: no library.".into()), ..calm(s) };
        assert_eq!(run(&mut w, 0, 100, ON, why), vec![(10, Kind::Runtime)]);
        let other = |s: f64| Sample { runtime: Some("DLSS not there: not readied.".into()), ..calm(s) };
        assert_eq!(run(&mut w, 100, 140, ON, other), vec![(100, Kind::Runtime)]);
        // Muted by its row, it is counted and not shown.
        let mut w = Watch::default();
        assert!(run(&mut w, 0, 40, Gate { level: Level::All, muted: Kind::Runtime.bit() }, why).is_empty());
        assert_eq!(w.tally[Kind::Runtime as usize].muted, 1);
    }

    #[test]
    fn shader_waits_are_important_only_when_heavy() {
        let ledger = Ledger::default();
        let s = Sample { pipeline_wait_ms: 60.0, queued: 40, ..calm(20.0) };
        let t = compose(Kind::Shaders, &s, &ledger);
        assert!(!t.important);
        assert!(t.head.contains("60") && t.head.contains("40"), "{}", t.head);
        assert!(compose(Kind::Shaders, &Sample { pipeline_wait_ms: 300.0, ..s }, &ledger).important);
    }

    #[test]
    fn the_gpu_hint_names_a_measured_change_only_when_comparable() {
        let mut ledger = Ledger::default();
        let s = |secs: f64, ms: f32| Sample { mean_ms: ms, bound: Some(Limit::Gpu(97.0)), ..calm(secs) };
        for i in 0..6 {
            ledger.step(&s(f64::from(i), 33.0), true);
        }
        ledger.note("Shadows medium -> high");
        for i in 6..13 {
            ledger.step(&s(f64::from(i), 36.0), true);
        }
        let (what, ms) = ledger.costliest().expect("measured");
        assert_eq!(what, "Shadows medium -> high");
        assert!((ms - 3.0).abs() < 0.01);
        assert!(compose(Kind::Frames, &gpu_slow(20.0), &ledger).hint.contains("Shadows"));
        let mut ledger = Ledger::default();
        for i in 0..6 {
            ledger.step(&s(f64::from(i), 33.0), true);
        }
        ledger.note("Crowd density 100% -> 50%");
        for i in 6..13 {
            ledger.step(&Sample { bound: Some(Limit::Game), ..s(f64::from(i), 36.0) }, true);
        }
        assert!(!ledger.done[0].comparable && ledger.costliest().is_none() && ledger.latest().is_some());
        let mut ledger = Ledger::default();
        for i in 0..6 {
            ledger.step(&s(f64::from(i), 33.0), false);
        }
        ledger.note("x");
        for i in 6..13 {
            ledger.step(&s(f64::from(i), 33.0), true);
        }
        assert!(ledger.done.is_empty(), "no before: nothing measured");
    }

    #[test]
    fn hitches_are_far_over_the_mean_and_fades_run_in_hold_and_out() {
        assert!(!hitch(50.0, 33.3) && hitch(90.0, 33.3));
        assert!(!hitch(30.0, 10.0) && hitch(31.0, 10.0));
        assert!(!hitch(500.0, 0.0), "no mean yet");
        assert!(fade(0.0, 5.0) > 0.0 && fade(0.2, 5.0) < 1.0);
        assert_eq!(fade(3.0, 5.0), 1.0);
        assert!(fade(5.8, 5.0) > 0.0 && fade(5.8, 5.0) < 1.0);
        assert_eq!(fade(6.3, 5.0), 0.0);
    }

    #[test]
    fn mutes_parse_by_name() {
        assert_eq!(parse_mutes("vram, hitches"), Kind::Vram.bit() | Kind::Hitches.bit());
        assert_eq!(parse_mutes(" INTEGRITY;nonsense "), Kind::Integrity.bit());
        assert_eq!(parse_mutes("all").count_ones(), KINDS.len() as u32);
        assert_eq!(parse_mutes(""), 0);
        for (i, k) in KINDS.iter().enumerate() {
            assert_eq!(*k as usize, i);
        }
    }

    #[test]
    fn a_second_is_made_of_the_frames_since_the_last() {
        let began = Instant::now();
        let mut live = Live::new(began, Read { frames: 100, program_wait_ns: 0 });
        let times: Vec<f32> = [vec![10.0; 100], vec![33.0; 29], vec![120.0]].concat();
        let second = Second {
            times: &times,
            read: Read { frames: 130, program_wait_ns: 50_000_000 },
            elapsed: 1.0,
            scene: Scene::Play,
            warmup: false,
            cap: 30,
            busy: Some(95.0),
            queued: 3,
            vram: None,
            gates: Some([0; 4]),
        };
        live.prev_mean = 33.0;
        let s = live.sample(began + Duration::from_secs(1), &second);
        assert_eq!((s.frames, s.hitches, s.longest_ms), (30, 1, 120.0));
        assert!((s.pipeline_wait_ms - 50.0).abs() < 0.01);
        assert_eq!(s.target, 30);
    }
}
