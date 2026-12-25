//! The engine's frame-time file (`LARP_FRAME_TIMES`) and its scoring.
//!
//! Each line is the wall-clock time it was written (Unix milliseconds),
//! then the present intervals (microseconds) that ended by then, oldest
//! first. The scoring follows the fair test's scorer step by step: average
//! frame rate, the 1% and 0.1% lows (the mean frame time of the slowest 1%
//! / 0.1% of frames, as a rate, the frame count rounded up), median, 95th
//! and 99th percentile and longest frame, the share of frames over 50 ms,
//! and the 95th percentile of the change from one frame to the next.

/// One line: when it was written and its intervals in milliseconds.
#[derive(Clone, Debug, PartialEq)]
pub struct Block {
    pub at_ms: f64,
    pub frames_ms: Vec<f64>,
}

pub fn parse(text: &str) -> Vec<Block> {
    text.lines()
        .filter_map(|line| {
            let mut parts = line.split_ascii_whitespace();
            let at_ms: f64 = parts.next()?.parse().ok()?;
            let frames_ms: Vec<f64> = parts
                .filter_map(|p| p.parse::<f64>().ok())
                .map(|us| us / 1000.0)
                .collect();
            (!frames_ms.is_empty()).then_some(Block { at_ms, frames_ms })
        })
        .collect()
}

/// Every frame of the file, in order.
pub fn all_frames(blocks: &[Block]) -> Vec<f64> {
    blocks
        .iter()
        .flat_map(|b| b.frames_ms.iter().copied())
        .collect()
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Score {
    pub frames: usize,
    pub seconds: f64,
    pub avg_fps: f64,
    pub low1_fps: f64,
    pub low01_fps: f64,
    pub median_ms: f64,
    pub p95_ms: f64,
    pub p99_ms: f64,
    pub longest_ms: f64,
    pub over50_pct: f64,
    pub over100: usize,
    pub f2f95_ms: f64,
}

impl Score {
    /// Scores frame times in milliseconds; `None` for fewer than `min`.
    pub fn from_frames(frames: &[f64], min: usize) -> Option<Self> {
        let n = frames.len();
        if n < min.max(2) {
            return None;
        }
        let mut sorted = frames.to_vec();
        sorted.sort_by(f64::total_cmp);
        let pct = |p: f64| sorted[((p / 100.0 * n as f64).floor() as usize).min(n - 1)];
        let total: f64 = frames.iter().sum();
        let rate = |fraction: f64| {
            let k = ((n as f64 * fraction).ceil() as usize).clamp(1, n);
            let slow: f64 = sorted[n - k..].iter().sum();
            1000.0 * k as f64 / slow
        };
        let mut change: Vec<f64> = frames.windows(2).map(|w| (w[1] - w[0]).abs()).collect();
        change.sort_by(f64::total_cmp);
        let f2f95 = change[((0.95 * change.len() as f64).floor() as usize).min(change.len() - 1)];
        Some(Self {
            frames: n,
            seconds: total / 1000.0,
            avg_fps: 1000.0 * n as f64 / total,
            low1_fps: rate(0.01),
            low01_fps: rate(0.001),
            median_ms: pct(50.0),
            p95_ms: pct(95.0),
            p99_ms: pct(99.0),
            longest_ms: sorted[n - 1],
            over50_pct: 100.0 * frames.iter().filter(|&&f| f > 50.0).count() as f64 / n as f64,
            over100: frames.iter().filter(|&&f| f > 100.0).count(),
            f2f95_ms: f2f95,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scoring_matches_the_fair_scorer() {
        // 98 frames of 16 ms, one of 60 and one of 120.
        let mut f = vec![16.0; 98];
        f.push(60.0);
        f.push(120.0);
        let s = Score::from_frames(&f, 100).unwrap();
        let total = 16.0 * 98.0 + 60.0 + 120.0;
        assert_eq!(s.frames, 100);
        assert!((s.avg_fps - 1000.0 * 100.0 / total).abs() < 1e-9);
        // 1%: ceil(100 * 0.01) = 1 frame, the slowest (120 ms).
        assert!((s.low1_fps - 1000.0 / 120.0).abs() < 1e-9);
        assert!((s.low01_fps - 1000.0 / 120.0).abs() < 1e-9);
        assert_eq!(s.median_ms, 16.0);
        assert_eq!(s.p95_ms, 16.0);
        // floor(0.99 * 100) = index 99 of the sorted list.
        assert_eq!(s.p99_ms, 120.0);
        assert_eq!(s.longest_ms, 120.0);
        assert!((s.over50_pct - 2.0).abs() < 1e-9);
        assert_eq!(s.over100, 1);
        // Changes: 97 zeros, 44, 60 -> sorted, index floor(0.95 * 99) = 94 -> 0.
        assert_eq!(s.f2f95_ms, 0.0);
        assert!(Score::from_frames(&f[..50], 100).is_none());
        // 1% of 1000 frames is 10 frames: their mean.
        let mut g = vec![10.0; 990];
        g.extend([50.0; 10]);
        let s = Score::from_frames(&g, 100).unwrap();
        assert!((s.low1_fps - 20.0).abs() < 1e-9);
        assert!((s.low01_fps - 20.0).abs() < 1e-9);
    }

    #[test]
    fn every_line_of_the_file_is_read() {
        let text = "1000 100000 100000 100000\n1300 100000 100000 100000\n1600 100000 100000 100000\nnot a line\n";
        let blocks = parse(text);
        assert_eq!(blocks.len(), 3);
        assert_eq!(all_frames(&blocks).len(), 9);
        assert!(
            all_frames(&blocks)
                .iter()
                .all(|f| (*f - 100.0).abs() < 1e-9)
        );
    }
}
