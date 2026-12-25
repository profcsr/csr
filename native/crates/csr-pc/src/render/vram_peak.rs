//! csr: the most of the card's memory the game had in the run, against Windows' budget, said once as the game ends (for the launcher's
//! last-run figures: `card memory at the most: ...`).
//!
//! Looked at every 5 s with the gates' line. Nothing but the log changes.
//!
//! Lineage: vodka v0.8.0's last-run measured video memory badge (`vram-observed.json`: peak against the budget, pressure seen),
//! GPL-3.0-or-later; written anew for csr's log.

use std::sync::Mutex;

/// The most used and the budget then, the smallest budget seen, how often the use was over the budget, and how many looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Peak {
    most: u64,
    budget_then: u64,
    least_budget: u64,
    over: u64,
    looks: u64,
}

impl Peak {
    fn look(&mut self, [used, budget]: [u64; 2]) {
        if budget == 0 {
            return;
        }
        self.looks += 1;
        if used > self.most {
            (self.most, self.budget_then) = (used, budget);
        }
        if self.least_budget == 0 || budget < self.least_budget {
            self.least_budget = budget;
        }
        if used > budget {
            self.over += 1;
        }
    }

    fn line(&self) -> Option<String> {
        (self.looks > 0).then(|| {
            format!(
                "card memory at the most: {} MiB of a {} MiB budget (the least budget {} MiB), over the budget in {} of {} looks",
                self.most >> 20,
                self.budget_then >> 20,
                self.least_budget >> 20,
                self.over,
                self.looks
            )
        })
    }
}

static PEAK: Mutex<Peak> = Mutex::new(Peak { most: 0, budget_then: 0, least_budget: 0, over: 0, looks: 0 });

/// One look at the card's memory now.
pub(super) fn look() {
    if let Some([card, _]) = super::figures::memory() {
        PEAK.lock().unwrap_or_else(std::sync::PoisonError::into_inner).look(card);
    }
}

/// Says the run's most, once, as the process ends.
pub(crate) fn log_exit() {
    if let Some(line) = PEAK.lock().unwrap_or_else(std::sync::PoisonError::into_inner).line() {
        tracing::info!("PC renderer: {line}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_is_kept_with_its_budget_and_the_times_over_are_counted() {
        let mut p = Peak::default();
        assert_eq!(p.line(), None);
        const MIB: u64 = 1 << 20;
        p.look([8_000 * MIB, 11_000 * MIB]);
        p.look([0, 0]);
        p.look([11_500 * MIB, 11_200 * MIB]);
        p.look([9_000 * MIB, 10_800 * MIB]);
        assert_eq!(
            p.line().unwrap(),
            "card memory at the most: 11500 MiB of a 11200 MiB budget (the least budget 10800 MiB), over the budget in 1 of 3 looks"
        );
    }
}
