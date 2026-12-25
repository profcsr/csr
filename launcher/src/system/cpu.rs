//! The processor's instruction-set tier, and which library build it can run.
//!
//! Releases may ship one build of the program's library per tier, each in
//! its own folder: `bin\cpu\avx512` (x86-64-v4), `bin\cpu\avx2`
//! (x86-64-v3) and `bin\cpu\baseline` (every 64-bit PC). The launcher
//! copies the fastest tier this processor supports beside the program
//! before a start; a folder with none simply runs the one there.

/// x86-64 microarchitecture levels, as the engine builds are compiled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum CpuTier {
    /// Any 64-bit x86 processor.
    #[default]
    Baseline,
    /// x86-64-v3: AVX2, FMA, BMI1/2, F16C, LZCNT, MOVBE.
    Avx2,
    /// x86-64-v4: AVX-512 F, BW, CD, DQ and VL on top of v3.
    Avx512,
}

impl CpuTier {
    pub const ALL: [CpuTier; 3] = [CpuTier::Baseline, CpuTier::Avx2, CpuTier::Avx512];

    /// The i18n key of the tier's short name.
    pub fn label_key(self) -> &'static str {
        match self {
            CpuTier::Baseline => "cpu.tier.baseline",
            CpuTier::Avx2 => "cpu.tier.avx2",
            CpuTier::Avx512 => "cpu.tier.avx512",
        }
    }

    /// The folder under `bin\cpu` holding this tier's build of the library.
    pub fn dir_name(self) -> &'static str {
        match self {
            CpuTier::Baseline => "baseline",
            CpuTier::Avx2 => "avx2",
            CpuTier::Avx512 => "avx512",
        }
    }
}

/// The instruction-set extensions that decide the tier.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpuFeatures {
    pub avx2: bool,
    pub fma: bool,
    pub bmi1: bool,
    pub bmi2: bool,
    pub f16c: bool,
    pub lzcnt: bool,
    pub movbe: bool,
    pub avx512f: bool,
    pub avx512bw: bool,
    pub avx512cd: bool,
    pub avx512dq: bool,
    pub avx512vl: bool,
}

impl CpuFeatures {
    /// This processor's features, read with `cpuid` through the standard
    /// library (the operating system's support for the wide registers is
    /// checked too).
    #[cfg(target_arch = "x86_64")]
    pub fn detect() -> Self {
        use std::arch::is_x86_feature_detected as has;
        Self {
            avx2: has!("avx2"),
            fma: has!("fma"),
            bmi1: has!("bmi1"),
            bmi2: has!("bmi2"),
            f16c: has!("f16c"),
            lzcnt: has!("lzcnt"),
            movbe: has!("movbe"),
            avx512f: has!("avx512f"),
            avx512bw: has!("avx512bw"),
            avx512cd: has!("avx512cd"),
            avx512dq: has!("avx512dq"),
            avx512vl: has!("avx512vl"),
        }
    }

    #[cfg(not(target_arch = "x86_64"))]
    pub fn detect() -> Self {
        Self::default()
    }

    pub fn tier(&self) -> CpuTier {
        let v3 = self.avx2
            && self.fma
            && self.bmi1
            && self.bmi2
            && self.f16c
            && self.lzcnt
            && self.movbe;
        let v4 =
            v3 && self.avx512f && self.avx512bw && self.avx512cd && self.avx512dq && self.avx512vl;
        if v4 {
            CpuTier::Avx512
        } else if v3 {
            CpuTier::Avx2
        } else {
            CpuTier::Baseline
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v3() -> CpuFeatures {
        CpuFeatures {
            avx2: true,
            fma: true,
            bmi1: true,
            bmi2: true,
            f16c: true,
            lzcnt: true,
            movbe: true,
            ..Default::default()
        }
    }

    #[test]
    fn tiers_follow_the_microarchitecture_levels() {
        assert_eq!(CpuFeatures::default().tier(), CpuTier::Baseline);
        assert_eq!(v3().tier(), CpuTier::Avx2);
        // AVX2 without MOVBE (some early parts) is not v3.
        let no_movbe = CpuFeatures {
            movbe: false,
            ..v3()
        };
        assert_eq!(no_movbe.tier(), CpuTier::Baseline);
        let v4 = CpuFeatures {
            avx512f: true,
            avx512bw: true,
            avx512cd: true,
            avx512dq: true,
            avx512vl: true,
            ..v3()
        };
        assert_eq!(v4.tier(), CpuTier::Avx512);
        // AVX-512 F alone (no VL/BW) is still v3.
        let partial = CpuFeatures {
            avx512f: true,
            ..v3()
        };
        assert_eq!(partial.tier(), CpuTier::Avx2);
        // Whatever this machine is, detection gives one of the tiers.
        let _ = CpuFeatures::detect().tier();
    }
}
