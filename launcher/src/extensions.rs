//! Extension points for features planned after this version.
//!
//! None of these exist yet. The only code that downloads is
//! `tools::deps` (Get dependencies and Repair, after a press). Each future
//! feature gets its own module and an entry here (they are not listed in
//! the window).
//!
//! Planned: OptiScaler download and verify (would reuse `tools::verify`
//! and `third_party.json`), update check, rollback to the previous engine
//! build, Switch Pro pad detection, the neural
//! rendering file picker and the local "optimise for my PC" build.

/// A feature that is not part of v1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Planned {
    OptiScaler,
    UpdateCheck,
    Rollback,
    SwitchPadDetect,
}

impl Planned {
    pub const ALL: &'static [Planned] = &[
        Planned::OptiScaler,
        Planned::UpdateCheck,
        Planned::Rollback,
        Planned::SwitchPadDetect,
    ];

    /// Whether the feature is built in. Always false in v1.
    pub fn available(self) -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn nothing_planned_is_enabled_in_v1() {
        assert!(super::Planned::ALL.iter().all(|p| !p.available()));
    }
}
