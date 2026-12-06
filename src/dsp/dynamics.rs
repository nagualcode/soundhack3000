//! Spectral Dynamics ported from Tom Erbe's SoundHack (`Processing/Dynamics.c`).
//!
//! Implements per-bin Spectral Gate, Spectral Expander, and Spectral Compressor
//! with relative-to-peak thresholding, 4-frame averaging, 1/3-octave band grouping,
//! below/above trigger direction, and configurable low/high frequency band bounds.

use super::math::{MAX_HALF_FFT, cart_to_polar, polar_to_cart};

const BINS: usize = MAX_HALF_FFT + 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DynamicsMode {
    Gate = 0,
    Expand = 1,
    Compress = 2,
}

impl DynamicsMode {
    #[inline]
    pub fn from_index(i: i32) -> Self {
        match i {
            0 => Self::Gate,
            1 => Self::Expand,
            _ => Self::Compress,
        }
    }
}

pub struct DynamicsSettings {
    pub mode: DynamicsMode,
    pub threshold_lin: f32, // linear amplitude (0..1)
    pub factor: f32,        // gain for Gate (0..4), exponent for Expand/Compress
    pub time_ms: f32,       // attack/release smoothing time in ms
    pub low_hz: f32,
    pub high_hz: f32,
    pub below: bool,
    pub relative: bool,
    pub average: bool,
    pub group: bool,
}

pub struct SpectralDynamics {
    cur_fac: [[f32; BINS]; 2],
    frames: [[[f32; BINS]; 4]; 2],
    peak_env: [f32; 2],
    cur_frame: usize,

    // Scratch
    mag: [f32; BINS],
    phase: [f32; BINS],
}

impl Default for SpectralDynamics {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralDynamics {
    pub fn new() -> Self {
        Self {
            cur_fac: [[1.0; BINS]; 2],
            frames: [[[0.0; BINS]; 4]; 2],
            peak_env: [0.0; 2],
            cur_frame: 0,
            mag: [0.0; BINS],
            phase: [0.0; BINS],
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.cur_fac[ch].fill(1.0);
            self.peak_env[ch] = 0.0;
            for f in 0..4 {
                self.frames[ch][f].fill(0.0);
            }
        }
        self.cur_frame = 0;
    }

    /// Average `cur_fac` across 1/3-octave bands (exact `Dynamics.c` grouping loop).
    fn group_third_octave(cur_fac: &mut [f32; BINS], half: usize) {
        let mut last_div = half;
        let mut next_oct = -1.0_f32 / 3.0;
        let mut next_div = (2.0_f32.powf(next_oct) * half as f32) as usize;
        let mut count = 0usize;
        let mut sum = 0.0_f32;

        for band in (0..=half).rev() {
            if band <= next_div && count > 0 {
                let avg = sum / count as f32;
                for i in (next_div + 1)..=last_div {
                    cur_fac[i] = avg;
                }
                last_div = next_div;
                next_oct -= 1.0 / 3.0;
                next_div = (2.0_f32.powf(next_oct) * half as f32) as usize;
                count = 0;
                sum = 0.0;
            }
            sum += cur_fac[band];
            count += 1;
        }
    }

    pub fn process_frame(
        &mut self,
        bins_re: &mut [[f32; BINS]; 2],
        bins_im: &mut [[f32; BINS]; 2],
        fft_size: usize,
        hop_size: usize,
        sample_rate: f32,
        cfg: &DynamicsSettings,
    ) {
        let half = fft_size / 2;
        let bin_hz = sample_rate / (fft_size as f32);
        let low_band = ((cfg.low_hz / bin_hz) as usize).min(half);
        let high_band = ((cfg.high_hz / bin_hz) as usize).clamp(low_band, half);

        let frame_ms = (hop_size as f32 / sample_rate) * 1000.0;
        let steps = (cfg.time_ms / frame_ms.max(0.1)).max(1.0);
        // For Compress mode in SoundHack, exponent < 1; for Expand, exponent > 1.
        let target_factor = match cfg.mode {
            DynamicsMode::Gate => cfg.factor,
            DynamicsMode::Expand => cfg.factor.max(1.0),
            DynamicsMode::Compress => (1.0 / cfg.factor.max(1.0)).clamp(0.1, 1.0),
        };
        let increment = (target_factor - 1.0) / steps;

        // Scale absolute threshold to FFT magnitude domain (~fft_size * 0.25)
        let abs_thresh = cfg.threshold_lin * (fft_size as f32) * 0.25;

        for ch in 0..2 {
            cart_to_polar(
                &bins_re[ch],
                &bins_im[ch],
                &mut self.mag,
                &mut self.phase,
                half,
            );

            let trigger_val = if cfg.relative {
                let mut max_amp = 0.0_f32;
                for k in 0..=half {
                    if self.mag[k] > max_amp {
                        max_amp = self.mag[k];
                    }
                }
                // Smooth peak follower (instant attack, ~40 ms release) prevents
                // abrupt frame-to-frame jumps in Expand/Compress threshold
                let rel_coeff = (-frame_ms / 40.0).exp();
                let smoothed_peak = if max_amp > self.peak_env[ch] {
                    max_amp
                } else {
                    self.peak_env[ch] * rel_coeff + max_amp * (1.0 - rel_coeff)
                };
                self.peak_env[ch] = smoothed_peak;
                (cfg.threshold_lin * smoothed_peak).max(1e-7)
            } else {
                abs_thresh.max(1e-7)
            };

            for k in low_band..=high_band {
                if cfg.average {
                    self.frames[ch][self.cur_frame][k] = self.mag[k];
                    let avg = 0.25
                        * (self.frames[ch][0][k]
                            + self.frames[ch][1][k]
                            + self.frames[ch][2][k]
                            + self.frames[ch][3][k]);
                    let avefac = if cfg.below {
                        avg / (avg + trigger_val)
                    } else {
                        trigger_val / (avg + trigger_val)
                    };
                    self.cur_fac[ch][k] = target_factor + (1.0 - target_factor) * avefac;
                } else {
                    let triggered = if cfg.below {
                        self.mag[k] < trigger_val
                    } else {
                        self.mag[k] > trigger_val
                    };
                    if triggered {
                        let next = self.cur_fac[ch][k] + increment;
                        self.cur_fac[ch][k] = if target_factor <= 1.0 {
                            next.max(target_factor)
                        } else {
                            next.min(target_factor)
                        };
                    } else {
                        let next = self.cur_fac[ch][k] - increment;
                        self.cur_fac[ch][k] = if target_factor <= 1.0 {
                            next.min(1.0)
                        } else {
                            next.max(1.0)
                        };
                    }
                }
            }

            if cfg.group {
                Self::group_third_octave(&mut self.cur_fac[ch], half);
            }

            match cfg.mode {
                DynamicsMode::Gate => {
                    for k in low_band..=high_band {
                        self.mag[k] *= self.cur_fac[ch][k];
                    }
                }
                DynamicsMode::Expand | DynamicsMode::Compress => {
                    for k in low_band..=high_band {
                        if self.mag[k] > 1e-12 {
                            let ratio = (self.mag[k] / trigger_val).clamp(1e-6, 1e4);
                            let out = ratio.powf(self.cur_fac[ch][k]) * trigger_val;
                            self.mag[k] = out.min(self.mag[k] * 8.0 + 1.0);
                        }
                    }
                }
            }

            polar_to_cart(
                &self.mag,
                &self.phase,
                &mut bins_re[ch],
                &mut bins_im[ch],
                half,
            );
        }

        self.cur_frame = (self.cur_frame + 1) & 3;
    }
}
