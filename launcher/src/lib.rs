//! csr: a small, portable launcher for larp-based builds.
//!
//! Layout: `config` (settings, options, presets, csr.ini), `engine`
//! (environment, process, settings files, logs), `bench` (test runs),
//! `system` (hardware, checks), `saves` (backups, export, import), `tools`
//! (logs, cache, verify, hotkeys), `i18n` (languages), `ui` (the window).

pub mod bench;
pub mod config;
pub mod engine;
pub mod extensions;
pub mod fsutil;
pub mod i18n;
pub mod paths;
pub mod saves;
pub mod system;
pub mod title;
pub mod tools;
pub mod ui;
