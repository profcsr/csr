//! Quick play: `csr.exe --play [profile]` (the desktop shortcut) starts the
//! game without the window. The window opens instead, where it was asked
//! to, whenever there is something to see or answer: the first-run setup,
//! an unknown profile, shaders to prepare first, a question, an error, a
//! start that did not happen, or a session that ended in a crash.
//! Otherwise csr exits when the game does (after the same end-of-session
//! steps as the window: time played, the profile's menu changes, logs).

use std::time::{Duration, Instant};

use eframe::egui;

use super::{App, Run};
use crate::engine::Mode;
use crate::i18n::trf;

/// The argument.
pub const ARG: &str = "--play";

/// `--play` with the profile after it, if one is named (`None`: no quick
/// play; `Some(None)`: the profile csr has).
pub fn parse(args: &[String]) -> Option<Option<String>> {
    let at = args.iter().position(|a| a == ARG)?;
    Some(
        args.get(at + 1)
            .filter(|p| !p.starts_with("--"))
            .map(|p| p.trim().to_string()),
    )
}

/// Plays without the window. `None`: the game ran and ended well (csr
/// exits); `Some(app)`: the window opens with this state.
pub(super) fn play(player: Option<String>) -> Option<App> {
    let ctx = egui::Context::default();
    let mut app = App::new(&ctx);
    crate::tools::launchlog::info(
        "quick play",
        &format!("{ARG} {}", player.as_deref().unwrap_or("")),
    );
    if app.setup.is_some() {
        return Some(app);
    }
    if let Some(p) = player {
        let dir = app.folders.title_data(&app.settings.game_folder());
        if crate::saves::players(&dir).iter().any(|x| x.id == p) {
            app.settings.player = p;
        } else {
            app.error(trf("quick.no_player", &[("p", &p)]));
            return Some(app);
        }
    }
    let deadline = Instant::now() + Duration::from_secs(90);
    let mut asked = false;
    let mut played = false;
    loop {
        app.tick(&ctx);
        if app.dialog.is_some() || app.banner.as_ref().is_some_and(|b| b.error) {
            return Some(app);
        }
        match (&app.session, &app.run) {
            // Shaders are prepared first: the window shows how far.
            (Some(_), Some(Run::Prepare)) => return Some(app),
            (Some(_), _) => {
                played = true;
                std::thread::sleep(Duration::from_millis(500));
                continue;
            }
            (None, _) if played => {
                app.persist();
                let crashed = app.report.as_ref().is_some_and(|r| r.summary.crashed());
                return (crashed || app.safe_note.is_some()).then_some(app);
            }
            _ => {}
        }
        // The card is known first: the driver is part of the shaders' identity.
        if !asked && app.hw.is_some() {
            asked = true;
            app.start(Mode::Play);
            continue;
        }
        let waiting = app.pack.start_after.is_some()
            || app.pack.prepared.running()
            || app.play_after_prepare.is_some();
        if (asked && !waiting) || Instant::now() > deadline {
            return Some(app);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

impl App {
    /// One step of the window's work without the window: what it picks up
    /// each frame, and `csr.ini`.
    pub(super) fn tick(&mut self, ctx: &egui::Context) {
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
        self.poll_session(ctx);
        self.poll_tools(ctx);
        self.poll_pack(ctx);
        self.persist();
    }

    /// Moves the state of a quick play into the window: its jobs wake this
    /// window from now on.
    pub(super) fn adopt(&mut self, ctx: &egui::Context) {
        self.pack.ctx = ctx.clone();
        self.wake = true;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn play_takes_the_profile_after_it() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(parse(&a(&[])), None);
        assert_eq!(parse(&a(&["--page", "play"])), None);
        assert_eq!(parse(&a(&["--play"])), Some(None));
        assert_eq!(parse(&a(&["--play", "p2"])), Some(Some("p2".into())));
        assert_eq!(parse(&a(&["--play", "--offscreen"])), Some(None));
    }
}
