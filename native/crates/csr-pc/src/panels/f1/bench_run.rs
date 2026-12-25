//! F1's benchmark: the plan page's run, and what came of it. `crate::scene::bench` measures, in a game begun anew with a copy of the player's saves
//! and settings; that game begins the player's again, where the result goes into a settings slot and onto the results page. The engine's job
//! (`base/optimise.rs`) says how a result is judged, named and shown.
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

use super::State;
use super::base::core::i18n;
use super::base::game::settings::SETTINGS;
use super::base::optimise::{self, DLSS5_KEY, Job, Measure, Outcome, Trial};
use super::look::studio::{self, Choices};
use super::{file, menu, share};
use crate::scene::bench;

fn tr(key: &'static str) -> &'static str {
    i18n::text(key)
}

fn fmt(key: &'static str, args: &[&dyn std::fmt::Display]) -> String {
    i18n::format(key, args)
}

/// What the player asked for, until its result is taken.
fn job_file(s: &State) -> PathBuf {
    s.path.with_file_name("benchmark-job.ini")
}

/// Starts the run: the game begins anew for it. `replace`: the slot the result may take when all six are full.
pub(super) fn begin(s: &mut State, goal: usize, series_s: bool, c: &Choices, replace: Option<usize>) -> Result<(), String> {
    if !crate::system::saves_settle(Duration::from_secs(5)) {
        return Err("The game is still saving. Try again in a moment.".into());
    }
    let mut job = studio::bench_job(s, goal, series_s, c, super::base::profiles::MAIN);
    job.replace = replace;
    let with = bench::ready(goal)?;
    let copy = bench::copied().ok_or("the game has no data folder yet")?;
    // The copy's files get what every measure has; the player's stay as they are.
    let said = |e: std::io::Error| format!("{}: {e}", copy.display());
    let settings = copy.join("settings.ini");
    let mut ini = file::File::parse(&super::read_text(&settings).unwrap_or_default());
    let mut own = super::read_text(&super::menu_path(&s.path)).unwrap_or_default();
    for (key, value) in job.settings_for(&job.picks_of(&Trial::Base)) {
        if let Some(row) = key.strip_prefix('+') {
            own = optimise::with_menu_value(&own, row, &value);
            continue;
        }
        let key = if key == DLSS5_KEY { "neural_rendering" } else { &key };
        if let Some(def) = SETTINGS.iter().find(|def| def.key == key) {
            ini.set(def.key, &value, def.page);
        }
    }
    if !menu::console_fixed() {
        own = optimise::with_menu_value(&own, "console", if series_s { "series-s" } else { "series-x" });
    }
    super::save(&settings, &ini.text()).map_err(said)?;
    super::save(&super::menu_path(&settings), &own).map_err(said)?;
    match std::fs::copy(optimise::dlss5_file(&s.path.with_file_name("")), copy.join("dlss5.ini")) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(said(e)),
        _ => {}
    }
    super::save(&job_file(s), &job.render()).map_err(|e| e.to_string())?;
    tracing::info!("settings       menu: benchmark {}", job.name());
    s.menu.note = Some(tr("bench.run.restarting").to_owned());
    crate::system::again(with, Vec::new());
    Ok(())
}

/// In the run itself: F1 or Esc ends it, and the player's keys and pads do nothing else. In the player's game: takes a result that waits, once.
/// Whether the title and the menu get nothing of this poll.
pub(super) fn tick(s: &mut State, fresh_keys: &[u8], _: u32) -> bool {
    static BEGUN: AtomicBool = AtomicBool::new(false);
    let first = !BEGUN.swap(true, Relaxed);
    if bench::runs() {
        const ESC: u8 = 0x1b;
        const F1: u8 = 0x70;
        if first {
            crate::panels::notice("Benchmark", tr("bench.run.loading").to_owned());
        }
        if fresh_keys.iter().any(|key| [ESC, F1].contains(key)) {
            bench::cancel();
        }
        return true;
    }
    if first {
        take(s);
        take_fair(s);
    }
    false
}

// ---------------------------------------------------------------- the fair benchmark (csr)

/// csr: what the fair run (F10's "Benchmark: Series S/X profile") left for the player's game: its console, until its result is taken.
fn fair_file(s: &State) -> PathBuf {
    s.path.with_file_name("fair-benchmark.ini")
}

/// csr: the settings file of the fair run: every option of `settings.ini` at its default (the title's own: the console profile's), but
/// for the fair test's (`super::tools::FAIR_METHOD`, the declared preset of gate G6): the same as F10's "Fair test (console)" row makes.
fn fair_settings(text: &str) -> String {
    let mut ini = file::File::parse(text);
    // (The language stays the player's, as the row keeps it.)
    for def in SETTINGS.iter().filter(|def| def.target != super::base::game::settings::Target::Language) {
        let value = super::tools::FAIR_METHOD.iter().find(|(key, _)| *key == def.key).map_or("default", |(_, value)| value);
        ini.set(def.key, value, def.page);
    }
    ini.text()
}

/// csr: the menu's own file of the fair run: every start row at its default but the menu's own look (`FAIR_KEEPS`), and the console.
fn fair_menu(text: &str, series_s: bool, console_fixed: bool) -> String {
    let mut own = text.to_owned();
    for start in super::extra::STARTS.iter().filter(|o| o.store == super::extra::Store::Menu) {
        if !super::tools::FAIR_KEEPS.contains(&start.key) {
            own = optimise::with_menu_value(&own, start.key, start.values[0].0);
        }
    }
    if !console_fixed {
        own = optimise::with_menu_value(&own, "console", if series_s { "series-s" } else { "series-x" });
    }
    own
}

/// csr: starts the fair run on the console profile of `series_s`: the game begins anew in a copy of the player's saves with the fair
/// test's settings, flies the advisor's route (the same stops, hour and weather each time: the same workload) and measures it once;
/// the player's game begins again with the result. Nothing of the player's is changed.
pub(super) fn begin_fair(s: &mut State, series_s: bool) -> Result<(), String> {
    if !crate::system::saves_settle(Duration::from_secs(5)) {
        return Err("The game is still saving. Try again in a moment.".into());
    }
    let with = bench::ready_fair(series_s)?;
    let copy = bench::copied().ok_or("the game has no data folder yet")?;
    let said = |e: std::io::Error| format!("{}: {e}", copy.display());
    let settings = copy.join("settings.ini");
    super::save(&settings, &fair_settings(&super::read_text(&settings).unwrap_or_default())).map_err(said)?;
    let own = super::read_text(&super::menu_path(&s.path)).unwrap_or_default();
    super::save(&super::menu_path(&settings), &fair_menu(&own, series_s, menu::console_fixed())).map_err(said)?;
    super::save(&fair_file(s), &format!("series_s = {}\n", u8::from(series_s))).map_err(|e| e.to_string())?;
    tracing::info!("settings       menu: fair benchmark, {}", if series_s { "Series S" } else { "Series X" });
    s.menu.note = Some(tr("bench.run.restarting").to_owned());
    crate::system::again(with, Vec::new());
    Ok(())
}

/// csr: the fair run's result that waits, once: on the results page and as a note; no profile is saved (nothing was tuned).
fn take_fair(s: &mut State) {
    let path = fair_file(s);
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    if let Err(e) = std::fs::remove_file(&path) {
        tracing::warn!("settings       menu: {}: {e}", path.display());
    }
    let series_s = text.lines().any(|line| line.replace(' ', "") == "series_s=1");
    let found = bench::results().unwrap_or_default();
    if found == bench::CANCELLED {
        return say(s, tr("bench.run.cancelled").to_owned());
    }
    let console = if series_s { "Series S" } else { "Series X" };
    let title = fmt("bench.title", &[&console]);
    let Some(m) = fair_measure(&found) else {
        return say(s, fmt("bench.results.no_result", &[&title]));
    };
    let numbers = fmt("bench.results.numbers", &[&format!("{:.1}", m.fps), &format!("{:.1}", m.p99), &format!("{:.1}", m.worst)]);
    let workload = found.lines().find_map(|line| line.strip_prefix("# workload: ")).unwrap_or_default();
    let rows = format!(
        "{}\t{title}\n{}\t{numbers}\n{}\t{}\n",
        tr("bench.results.goal"),
        tr("bench.results.measured"),
        tr("bench.fair.workload"),
        workload,
    );
    say(s, format!("{title}: {numbers}"));
    studio::show_results(s, &rows);
}

/// The measure of a fair run's results (its [`bench::FAIR_LINE`]).
fn fair_measure(text: &str) -> Option<Measure> {
    let line = text.lines().find_map(|line| line.strip_prefix(bench::FAIR_LINE))?;
    measure(line.split_once(": ")?.1)
}

#[cfg(test)]
mod fair_tests {
    use super::*;

    #[test]
    fn the_fair_run_writes_the_fair_tests_settings_and_reads_its_line() {
        let ini = fair_settings("[settings]\nframe_rate = unlimited\ncrowd_density = 50%\n");
        assert!(ini.contains("frame_rate = 60") && ini.contains("resolution = 1920x1080") && ini.contains("crowd_density = default"), "{ini}");
        assert!(ini.contains("frame_generation = off") && ini.contains("upscaler = off"), "{ini}");
        let own = fair_menu("console = series-x\npanel_scale = 125\nstretch = 1\n", true, false);
        assert!(own.contains("console = series-s") && own.contains("panel_scale = 125"), "{own}");
        assert!(own.contains("stretch = 0") && !own.contains("stretch = 1"), "{own}");
        assert!(fair_menu("console = series-x\n", true, true).contains("console = series-x"), "a console the command line fixes stays");
        let text = format!("{} Series X: 41.5 fps, 99 of 100 frames within 31.2 ms, the longest 48.0 ms\n# workload: 3 stops\n", bench::FAIR_LINE);
        let m = fair_measure(&text).expect("its measure");
        assert_eq!((m.fps, m.p99, m.worst), (41.5, 31.2, 48.0));
        assert!(fair_measure("# Stable 30: reached\n").is_none());
    }
}

/// A line's measure: `<fps> fps, 99 of 100 frames within <ms> ms, the longest <ms> ms`.
fn measure(text: &str) -> Option<Measure> {
    let (fps, rest) = text.split_once(" fps, 99 of 100 frames within ")?;
    let (p99, worst) = rest.split_once(" ms, the longest ")?;
    Some(Measure { fps: fps.trim().parse().ok()?, p99: p99.parse().ok()?, worst: worst.trim().strip_suffix(" ms")?.parse().ok()?, frames: 0 })
}

/// Puts what the run measured into its job.
fn record(job: &mut Job, text: &str) {
    let pairs = |line: &str| -> Vec<(String, String)> { line.split(", ").filter_map(|p| p.split_once(" = ")).map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect() };
    let picked: Vec<_> = text.lines().filter(|line| !line.starts_with('#')).flat_map(pairs).collect();
    let mut check = None;
    for (name, m) in text.lines().filter_map(|line| line.strip_prefix("# ")?.rsplit_once(": ")).filter_map(|(name, m)| Some((name, measure(m)?))) {
        match name {
            "picked" => check = Some(m),
            "the best picture" => job.done.push((Trial::Base, Outcome::Measured(m))),
            _ => {
                let of = pairs(name);
                let at = job.steps.iter().enumerate().find_map(|(i, step)| Some((i, step.values.iter().position(|v| v.settings == of)?)));
                if let Some((i, v)) = at {
                    job.done.push((Trial::Step(i, v), Outcome::Measured(m)));
                }
            }
        }
    }
    if let Some(m) = check {
        let picks = job.steps.iter().map(|step| step.values.iter().position(|v| v.settings.iter().all(|pair| picked.contains(pair))).unwrap_or(0)).collect();
        job.done.push((Trial::Check(picks), Outcome::Measured(m)));
    }
}

/// The result that waits: judged, saved to a slot and shown.
fn take(s: &mut State) {
    let path = job_file(s);
    let Ok(text) = std::fs::read_to_string(&path) else { return };
    // (Once: whatever comes of it.)
    if let Err(e) = std::fs::remove_file(&path) {
        tracing::warn!("settings       menu: {}: {e}", path.display());
    }
    let Some(mut job) = Job::parse(&text) else { return };
    let found = bench::results();
    if found.as_deref() == Some(bench::CANCELLED) {
        return say(s, tr("bench.run.cancelled").to_owned());
    }
    record(&mut job, found.as_deref().unwrap_or_default());
    let name = job.name();
    let Some((picks, m)) = job.winner() else {
        let note = match job.best_measure() {
            Some(m) if optimise::is_stable(job.goal) => {
                fmt("bench.results.stable_fail", &[&format!("{:.1}", m.fps), &format!("{:.1}", m.p99), &format!("{:.1}", m.worst), &optimise::stable_fps(job.goal)])
            }
            _ => fmt("bench.results.no_result", &[&name]),
        };
        return say(s, note);
    };
    let summary = fmt("bench.results.fps", &[&format!("{:.1}", m.fps), &format!("{:.0}", m.p99)]);
    let names: [Option<String>; 6] = std::array::from_fn(|i| menu::value(s, &format!("profile_name_{i}")));
    let used: [bool; 6] = std::array::from_fn(|i| studio::slot(s, i).is_file());
    let replaced = optimise::pick_slot(&names, &used, &name).is_none().then(|| job.replace.and_then(|r| names[r].clone())).flatten();
    let profile = profile(s, &job, &picks);
    let (slot, note, saved_as) = match optimise::slot_for(&names, &used, &name, job.replace) {
        Some(n) => match studio::write(s, studio::slot(s, n), &profile) {
            Ok(()) => {
                menu::set_value(s, &format!("profile_name_{n}"), Some(&name));
                let note = match &replaced {
                    Some(old) => fmt("bench.results.replaced", &[&name, &(n + 1), old, &summary]),
                    None => fmt("bench.results.saved", &[&name, &(n + 1), &summary]),
                };
                (Some(n), note, fmt("bench.results.slot", &[&(n + 1), &name]))
            }
            Err(e) => (None, fmt("bench.results.not_saved", &[&name, &summary, &e]), fmt("bench.results.not_saved_short", &[&e])),
        },
        None => (None, fmt("bench.results.full", &[&name, &summary]), tr("bench.results.full_short").to_owned()),
    };
    let rows = results_text(&job, &picks, &m, slot, &saved_as);
    say(s, note.clone());
    studio::show_results(s, &rows);
    s.menu.note = Some(note);
}

fn say(s: &mut State, note: String) {
    tracing::info!("settings       menu: benchmark: {note}");
    crate::panels::notice("Benchmark", note.clone());
    studio::set_result(s, &note);
}

/// The player's settings with the run's picks and the goal's own on top. What was fixed for measuring only stays as the player has it.
fn profile(s: &State, job: &Job, picks: &[usize]) -> String {
    let steps = |key: &str| job.steps.iter().any(|step| step.values.iter().any(|v| v.settings.iter().any(|pair| pair.0 == key)));
    let chosen = job.settings_for(picks).into_iter().filter(|(key, _)| steps(key) || key.starts_with(['+', '~']));
    let console = (!menu::console_fixed()).then(|| ("+console".to_owned(), if job.series_s { "series-s" } else { "series-x" }.to_owned()));
    let mut entries = share::snapshot(s);
    for (key, value) in chosen.chain(job.keep.iter().cloned()).chain(console) {
        let (section, key) = match key.strip_prefix('+') {
            Some(row) => (share::MENU_SECTION, row),
            None if key == DLSS5_KEY => (share::SETTINGS_SECTION, "neural_rendering"),
            None => (share::SETTINGS_SECTION, key.as_str()),
        };
        match entries.iter_mut().find(|e| e.section == section && e.key == key) {
            Some(e) => e.value = value,
            None => entries.push(share::Entry { section, key: key.to_owned(), value }),
        }
    }
    share::render(&entries)
}

/// The results page's rows (`label<TAB>value` lines; a first `#slot N` line names the slot saved to), as the engine has them.
fn results_text(job: &Job, picks: &[usize], m: &Measure, slot: Option<usize>, saved_as: &str) -> String {
    let mut rows = Vec::new();
    if let Some(n) = slot {
        rows.push(format!("#slot {n}"));
    }
    let numbers = fmt("bench.results.numbers", &[&format!("{:.1}", m.fps), &format!("{:.1}", m.p99), &format!("{:.1}", m.worst)]);
    rows.push(format!("{}\t{}", tr("bench.results.goal"), job.name()));
    rows.push(format!("{}\t{saved_as}", tr("bench.results.saved_as")));
    rows.push(format!("{}\t{numbers}", tr("bench.results.measured")));
    if let Some(b) = job.base() {
        rows.push(format!("{}\t{}", tr("bench.results.baseline"), fmt("bench.results.baseline_value", &[&format!("{:.1}", b.fps)])));
    }
    for (i, (step, &p)) in job.steps.iter().zip(picks).enumerate() {
        let value = &step.values[p].label;
        let text = match job.ratio(i, p) {
            _ if p == 0 => fmt("bench.results.best", &[value]),
            Some((f, ..)) => fmt("bench.results.gain", &[value, &format!("{:+.0}%", (f - 1.0) * 100.0)]),
            None => value.clone(),
        };
        rows.push(format!("{}\t{text}", step.label));
    }
    rows.join("\n") + "\n"
}
