//! csr: the names the program goes by on the PC, in one place (CARRY-MERGED.md, "Names"): what a player sees as a file or a folder. The
//! classic fallback keeps its own `larp.exe` ([`CLASSIC_PROGRAM`]): the two programs stay apart (the card driver's store of compiled programs
//! is kept per program path, and two names would evict each other's).
//!
//! | What | Name |
//! |---|---|
//! | the player's folder | `%LOCALAPPDATA%\csr` ([`HOME`]) |
//! | the library the program begins in | `csr_native.dll` ([`LIBRARY`]) |
//! | its entry | `csr_start` ([`START`]) |
//! | the PC program (made on the PC) | `csr.exe` ([`PROGRAM`]; the start scripts pass it to `csr-native pc-program`) |
//! | the run's log (`HUSTLER_LOG_FILE`, set by the start scripts) | `csr.log` ([`LOG`]) |
//! | screenshots | `csr_<time>.png`, `Pictures\csr` ([`SHOTS`]) |
pub mod title_names;

/// The player's folder under `%LOCALAPPDATA%`: saves, settings, caches, logs, screenshots.
pub const HOME: &str = "csr";
/// The library the PC program begins in.
pub const LIBRARY: &str = "csr_native.dll";
/// The library's entry the program's first instruction calls.
pub const START: &str = "csr_start";
/// The PC program `csr-native pc-program` makes.
pub const PROGRAM: &str = "csr.exe";
/// The classic program, in the folder above this program's ("Start the game as": classic).
pub const CLASSIC_PROGRAM: &str = "larp.exe";
/// The run's log file.
pub const LOG: &str = "csr.log";
/// Screenshots' names begin so, and their folder in Pictures is named so.
pub const SHOTS: &str = "csr";
