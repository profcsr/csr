//! The PC program: the game's executable made into one Windows starts, by the native workspace's own tool
//! (`csr-native.exe pc-program <exe> <out>`, which refuses any other build than the one it is for). It is written
//! beside `csr_native.dll`, in the native folder, and stays on this PC: it is the player's own game.
use std::path::Path;
use std::process::Command;

/// The program's name: NVIDIA's driver profile goes by it (csr's names: `merged_names::PROGRAM` and the tool of
/// native/apps/game, CARRY-MERGED.md).
pub const PROGRAM: &str = "csr.exe";
pub const TOOL: &str = "csr-native.exe";

/// Makes (or keeps, when it is up to date) `<folder>\csr.exe` from `exe`. What the tool said.
pub fn make(exe: &Path, folder: &Path, version_name: &str) -> Result<String, String> {
    let tool = folder.join(TOOL);
    if !tool.is_file() {
        return Err(format!(
            "{} is missing: the native renderer's files are not installed",
            tool.display()
        ));
    }
    let mut c = Command::new(&tool);
    c.arg("pc-program").arg(exe).arg(folder.join(PROGRAM));
    if !version_name.is_empty() {
        c.arg(version_name);
    }
    let out = c.output().map_err(|e| format!("{}: {e}", tool.display()))?;
    let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
    if out.status.success() {
        Ok(said)
    } else {
        Err(format!(
            "{TOOL} pc-program: {}{}",
            String::from_utf8_lossy(&out.stderr).trim(),
            if said.is_empty() {
                String::new()
            } else {
                format!(" ({said})")
            }
        ))
    }
}
