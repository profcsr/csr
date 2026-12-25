//! The launcher's portable folder layout.
//!
//! Everything lives beside `csr.exe`, except the native program's data and
//! cache when the player keeps them in its own home (`%LOCALAPPDATA%\csr`,
//! the default: the folder a build's PLAY script uses too). Nothing goes to
//! the registry. Every path here is discovered at run time.

use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct Layout {
    root: PathBuf,
    /// The native program's own home (`data`, `cache` there instead of in
    /// the launcher's folder), when the player keeps its data there.
    home: Option<PathBuf>,
}

impl Layout {
    /// The folder `csr.exe` lives in; falls back to the working directory.
    pub fn discover() -> Self {
        let root = std::env::current_exe()
            .ok()
            .and_then(|exe| exe.parent().map(Path::to_path_buf))
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        Self { root, home: None }
    }

    /// A layout rooted somewhere specific (tests, tools).
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            home: None,
        }
    }

    /// The same layout with the program's data and cache in `home` (`None`:
    /// in the launcher's folder). Logs, backups and `csr.ini` stay here.
    pub fn with_home(mut self, home: Option<PathBuf>) -> Self {
        self.home = home;
        self
    }

    /// The home the data and cache are in, when it is not the launcher's folder.
    pub fn home(&self) -> Option<&Path> {
        self.home.as_deref()
    }

    pub fn root(&self) -> &Path {
        &self.root
    }
    pub fn bin(&self) -> PathBuf {
        self.root.join("bin")
    }
    pub fn data(&self) -> PathBuf {
        self.home.as_deref().unwrap_or(&self.root).join("data")
    }
    pub fn cache(&self) -> PathBuf {
        self.home.as_deref().unwrap_or(&self.root).join("cache")
    }
    pub fn logs(&self) -> PathBuf {
        self.root.join("logs")
    }
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }
    pub fn config_file(&self) -> PathBuf {
        self.root.join("csr.ini")
    }
    pub fn manifest_file(&self) -> PathBuf {
        self.root.join("third_party.json")
    }
    /// `data\<title id>`: the engine's data folder for the title in
    /// `game_folder` (the folder of the executable that runs), the id its
    /// manifest gives (`crate::title::data_folder_name`).
    pub fn title_data(&self, game_folder: &Path) -> PathBuf {
        let data = self.data();
        data.join(crate::title::data_folder_name(game_folder, &data))
    }
    /// `data\<title id>\saves`: the save containers.
    pub fn saves(&self, game_folder: &Path) -> PathBuf {
        self.title_data(game_folder).join("saves")
    }

    /// The folder of a player profile of the native program: the title's
    /// data folder for `main`, else `data\<title id>\profiles\<id>`.
    pub fn player_data(&self, game_folder: &Path, player: &str) -> PathBuf {
        let title = self.title_data(game_folder);
        if player == crate::config::PLAYER_MAIN || !crate::config::valid_player(player) {
            title
        } else {
            title.join("profiles").join(player)
        }
    }

    /// A player profile's save containers.
    pub fn saves_of(&self, game_folder: &Path, player: &str) -> PathBuf {
        self.player_data(game_folder, player).join("saves")
    }

    /// Resolves a path the user configured: relative paths are taken from
    /// the launcher folder, absolute ones are kept.
    pub fn resolve(&self, configured: &str) -> PathBuf {
        let p = Path::new(configured.trim());
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            self.root.join(p)
        }
    }

    /// Stores a picked path relative to the launcher folder when it is
    /// inside it, so the folder stays portable.
    pub fn portable(&self, picked: &Path) -> String {
        match picked.strip_prefix(&self.root) {
            Ok(rel) if !rel.as_os_str().is_empty() => rel.display().to_string(),
            _ => picked.display().to_string(),
        }
    }
}

/// True when `folder` holds the game: its manifest names an executable
/// that is there (`crate::title`).
pub fn is_game_folder(folder: &Path) -> bool {
    crate::title::is_game_folder(folder)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn relative_paths_resolve_under_root() {
        let l = Layout::at("root");
        assert_eq!(
            l.resolve("bin\\csr.exe"),
            Path::new("root").join("bin\\csr.exe")
        );
        // No manifest and no title folder yet: the engine's id for none.
        assert_eq!(
            l.saves(Path::new("no-game-here")),
            Path::new("root")
                .join("data")
                .join("00000000")
                .join("saves")
        );
    }

    #[test]
    fn a_home_moves_data_and_cache_only() {
        let l = Layout::at("root").with_home(Some(PathBuf::from("home")));
        assert_eq!(l.data(), Path::new("home").join("data"));
        assert_eq!(l.cache(), Path::new("home").join("cache"));
        assert_eq!(l.logs(), Path::new("root").join("logs"));
        assert_eq!(l.config_file(), Path::new("root").join("csr.ini"));
        assert_eq!(l.bin(), Path::new("root").join("bin"));
        assert_eq!(Layout::at("root").home(), None);
    }

    #[test]
    fn a_player_profile_has_its_own_saves() {
        let l = Layout::at("root");
        let g = Path::new("no-game-here");
        assert_eq!(l.saves_of(g, "main"), l.saves(g));
        assert_eq!(
            l.saves_of(g, "p2"),
            l.title_data(g).join("profiles").join("p2").join("saves")
        );
        assert_eq!(l.saves_of(g, "..\\x"), l.saves(g), "never outside");
    }

    #[test]
    fn portable_keeps_paths_inside_root_relative() {
        let root = std::env::temp_dir().join("csr-portable-test");
        let l = Layout::at(&root);
        assert_eq!(
            l.portable(&root.join("bin").join("csr.exe")),
            format!("bin{}csr.exe", std::path::MAIN_SEPARATOR)
        );
        let outside = std::env::temp_dir().join("elsewhere").join("csr.exe");
        assert_eq!(l.portable(&outside), outside.display().to_string());
    }
}
