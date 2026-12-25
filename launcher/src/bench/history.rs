//! Test results kept between runs (`logs\csr-tests.json`) and the
//! difference tables: against the previous run of the same test and
//! against the last run with every option off.

use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::engine::frametimes::Score;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum TestKind {
    /// A normal play session with one console's own settings.
    Console,
}

/// The figures of one run; a missing figure was not measured by that test.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Metrics {
    pub avg_fps: Option<f64>,
    pub low1_fps: Option<f64>,
    pub low01_fps: Option<f64>,
    pub median_ms: Option<f64>,
    pub p95_ms: Option<f64>,
    pub p99_ms: Option<f64>,
    pub longest_ms: Option<f64>,
    pub over50_pct: Option<f64>,
    pub f2f95_ms: Option<f64>,
    pub frames: Option<u64>,
    /// G1..G6 counters over the window, when the test reports them.
    pub gates: Option<[u64; 6]>,
}

impl From<&Score> for Metrics {
    fn from(s: &Score) -> Self {
        Self {
            avg_fps: Some(s.avg_fps),
            low1_fps: Some(s.low1_fps),
            low01_fps: Some(s.low01_fps),
            median_ms: Some(s.median_ms),
            p95_ms: Some(s.p95_ms),
            p99_ms: Some(s.p99_ms),
            longest_ms: Some(s.longest_ms),
            over50_pct: Some(s.over50_pct),
            f2f95_ms: Some(s.f2f95_ms),
            frames: Some(s.frames as u64),
            gates: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    pub kind: TestKind,
    /// `2026-01-31_14-05-09`, local time.
    pub when: String,
    /// Every opt-in option was off (the reference run).
    pub baseline: bool,
    /// Option ids that were on.
    pub options: Vec<String>,
    /// The engine file's name.
    pub engine: String,
    pub metrics: Metrics,
}

/// A metric's name (i18n key), unit, and whether higher is better.
pub struct MetricDef {
    pub key: &'static str,
    pub unit: &'static str,
    pub higher_is_better: bool,
    pub get: fn(&Metrics) -> Option<f64>,
}

pub const METRICS: &[MetricDef] = &[
    MetricDef {
        key: "metric.avg",
        unit: "fps",
        higher_is_better: true,
        get: |m| m.avg_fps,
    },
    MetricDef {
        key: "metric.low1",
        unit: "fps",
        higher_is_better: true,
        get: |m| m.low1_fps,
    },
    MetricDef {
        key: "metric.low01",
        unit: "fps",
        higher_is_better: true,
        get: |m| m.low01_fps,
    },
    MetricDef {
        key: "metric.median",
        unit: "ms",
        higher_is_better: false,
        get: |m| m.median_ms,
    },
    MetricDef {
        key: "metric.p95",
        unit: "ms",
        higher_is_better: false,
        get: |m| m.p95_ms,
    },
    MetricDef {
        key: "metric.p99",
        unit: "ms",
        higher_is_better: false,
        get: |m| m.p99_ms,
    },
    MetricDef {
        key: "metric.longest",
        unit: "ms",
        higher_is_better: false,
        get: |m| m.longest_ms,
    },
    MetricDef {
        key: "metric.over50",
        unit: "%",
        higher_is_better: false,
        get: |m| m.over50_pct,
    },
    MetricDef {
        key: "metric.f2f95",
        unit: "ms",
        higher_is_better: false,
        get: |m| m.f2f95_ms,
    },
];

/// One row of a difference table.
#[derive(Clone, Debug, PartialEq)]
pub struct Diff {
    pub key: &'static str,
    pub unit: &'static str,
    pub now: Option<f64>,
    pub then: Option<f64>,
    /// `now - then`, when both are known.
    pub delta: Option<f64>,
    /// The change is an improvement (`None`: no change or unknown).
    pub better: Option<bool>,
}

pub fn diff(now: &Metrics, then: Option<&Metrics>) -> Vec<Diff> {
    METRICS
        .iter()
        .map(|m| {
            let a = (m.get)(now);
            let b = then.and_then(|t| (m.get)(t));
            let delta = a.zip(b).map(|(a, b)| a - b);
            let better = delta.and_then(|d| {
                if d.abs() < 1e-9 {
                    None
                } else {
                    Some((d > 0.0) == m.higher_is_better)
                }
            });
            Diff {
                key: m.key,
                unit: m.unit,
                now: a,
                then: b,
                delta,
                better,
            }
        })
        .collect()
}

/// All kept runs, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct History {
    pub runs: Vec<Run>,
}

/// Runs kept per test.
pub const KEEP: usize = 50;

impl History {
    /// The kept runs; a run this launcher does not know (an older test's)
    /// is left out, the rest kept.
    pub fn load(path: &Path) -> Self {
        #[derive(Deserialize)]
        struct Any {
            runs: Vec<serde_json::Value>,
        }
        let Some(any) = std::fs::read_to_string(path)
            .ok()
            .and_then(|t| serde_json::from_str::<Any>(&t).ok())
        else {
            return Self::default();
        };
        Self {
            runs: any
                .runs
                .into_iter()
                .filter_map(|v| serde_json::from_value(v).ok())
                .collect(),
        }
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        crate::fsutil::write_atomic(path, text.as_bytes(), None).map(|_| ())
    }

    pub fn push(&mut self, run: Run) {
        self.runs.push(run);
        let kind = self.runs.last().map(|r| r.kind);
        while self.runs.iter().filter(|r| Some(r.kind) == kind).count() > KEEP {
            if let Some(i) = self.runs.iter().position(|r| Some(r.kind) == kind) {
                self.runs.remove(i);
            }
        }
    }

    pub fn of(&self, kind: TestKind) -> Vec<&Run> {
        self.runs.iter().filter(|r| r.kind == kind).collect()
    }

    /// The run before the newest of this test.
    pub fn previous(&self, kind: TestKind) -> Option<&Run> {
        let runs = self.of(kind);
        runs.len().checked_sub(2).map(|i| runs[i])
    }

    /// The newest run with every option off (not counting the newest run
    /// itself when it is that reference).
    pub fn baseline(&self, kind: TestKind) -> Option<&Run> {
        let runs = self.of(kind);
        let (_, older) = runs.split_last()?;
        older.iter().rev().find(|r| r.baseline).copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fsutil::test_dir;

    fn run(kind: TestKind, baseline: bool, avg: f64, p99: f64) -> Run {
        Run {
            kind,
            when: "2026-01-01_00-00-00".into(),
            baseline,
            options: vec![],
            engine: "csr.exe".into(),
            metrics: Metrics {
                avg_fps: Some(avg),
                p99_ms: Some(p99),
                ..Default::default()
            },
        }
    }

    #[test]
    fn differences_know_which_way_is_better() {
        let a = run(TestKind::Console, false, 50.0, 30.0).metrics;
        let b = run(TestKind::Console, true, 45.0, 25.0).metrics;
        let d = diff(&a, Some(&b));
        let avg = d.iter().find(|r| r.key == "metric.avg").unwrap();
        assert_eq!(avg.delta, Some(5.0));
        assert_eq!(avg.better, Some(true));
        let p99 = d.iter().find(|r| r.key == "metric.p99").unwrap();
        assert_eq!(p99.delta, Some(5.0));
        assert_eq!(p99.better, Some(false), "a longer p99 is worse");
        let low = d.iter().find(|r| r.key == "metric.low1").unwrap();
        assert_eq!((low.now, low.delta, low.better), (None, None, None));
        assert!(diff(&a, None).iter().all(|r| r.then.is_none()));
    }

    #[test]
    fn previous_and_baseline_runs() {
        let mut h = History::default();
        assert!(h.previous(TestKind::Console).is_none());
        h.push(run(TestKind::Console, true, 40.0, 30.0));
        assert!(h.previous(TestKind::Console).is_none());
        // The newest run is itself the reference: none other yet.
        assert!(h.baseline(TestKind::Console).is_none());
        h.push(run(TestKind::Console, false, 44.0, 28.0));
        assert_eq!(
            h.previous(TestKind::Console).unwrap().metrics.avg_fps,
            Some(40.0)
        );
        assert_eq!(
            h.baseline(TestKind::Console).unwrap().metrics.avg_fps,
            Some(40.0)
        );
        h.push(run(TestKind::Console, true, 41.0, 29.0));
        // A new reference run compares with the reference before it.
        assert_eq!(
            h.baseline(TestKind::Console).unwrap().metrics.avg_fps,
            Some(40.0)
        );
        for i in 0..KEEP + 5 {
            h.push(run(TestKind::Console, false, i as f64, 1.0));
        }
        assert_eq!(h.of(TestKind::Console).len(), KEEP);
        let dir = test_dir("history");
        let f = dir.join("csr-tests.json");
        h.save(&f).unwrap();
        assert_eq!(History::load(&f), h);
        assert_eq!(History::load(&dir.join("none.json")), History::default());
        // A run of a test this launcher does not know is left out, the rest kept.
        let mut text = std::fs::read_to_string(&f).unwrap();
        text = text.replacen("\"Console\"", "\"Retired\"", 1);
        std::fs::write(&f, text).unwrap();
        assert_eq!(History::load(&f).runs.len(), h.runs.len() - 1);
    }
}
