//! Phase Vocoder ported from Tom Erbe's SoundHack (`Processing/PhaseVocoder.c`).
//!
//! Includes:
//! - Exact `SimpleSpectralGate` (mask ratio + min amplitude floor)
//! - Exact `PhaseInterpolate` with optional 3-bin peak **Phase Locking**
//! - Real-time spectral pitch shifting (-24..+24 semitones) via instantaneous frequency
//!   estimation and bin-remapped phase accumulation
//! - Spectral Freeze (holds magnitude + instantaneous frequency while continuing phase)
//! - Spectral Smear (exponential magnitude smoothing for electroacoustic drones)

use core::f32::consts::TAU;
use super::math::{MAX_HALF_FFT, cart_to_polar, polar_to_cart, wrap_phase};

const BINS: usize = MAX_HALF_FFT + 1;

pub struct PvocSettings {
    pub pitch_st: f32,
    pub phase_lock: bool,
    pub smear: f32,      // 0..1
    pub gate_ratio: f32, // 0..1
    pub min_amp: f32,    // linear amplitude floor
    pub freeze: bool,
}

pub struct PhaseVocoder {
    last_phase_in: [[f32; BINS]; 2],
    last_phase_out: [[f32; BINS]; 2],
    smear_mag: [[f32; BINS]; 2],
    gate_mask: [[f32; BINS]; 2],
    frozen_mag: [[f32; BINS]; 2],
    frozen_dphase: [[f32; BINS]; 2],
    was_frozen: bool,

    // Scratch arrays (zero alloc)
    mag: [f32; BINS],
    phase: [f32; BINS],
    inst_dphase: [f32; BINS],
    out_mag: [f32; BINS],
    out_dphase: [f32; BINS],
}

impl Default for PhaseVocoder {
    fn default() -> Self {
        Self::new()
    }
}

impl PhaseVocoder {
    pub fn new() -> Self {
        Self {
            last_phase_in: [[0.0; BINS]; 2],
            last_phase_out: [[0.0; BINS]; 2],
            smear_mag: [[0.0; BINS]; 2],
            gate_mask: [[1.0; BINS]; 2],
            frozen_mag: [[0.0; BINS]; 2],
            frozen_dphase: [[0.0; BINS]; 2],
            was_frozen: false,
            mag: [0.0; BINS],
            phase: [0.0; BINS],
            inst_dphase: [0.0; BINS],
            out_mag: [0.0; BINS],
            out_dphase: [0.0; BINS],
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.last_phase_in[ch].fill(0.0);
            self.last_phase_out[ch].fill(0.0);
            self.smear_mag[ch].fill(0.0);
            self.gate_mask[ch].fill(1.0);
            self.frozen_mag[ch].fill(0.0);
            self.frozen_dphase[ch].fill(0.0);
        }
        self.was_frozen = false;
    }

    /// Process one stereo STFT frame in-place.
    pub fn process_frame(
        &mut self,
        bins_re: &mut [[f32; BINS]; 2],
        bins_im: &mut [[f32; BINS]; 2],
        fft_size: usize,
        hop_size: usize,
        cfg: &PvocSettings,
    ) {
        let half = fft_size / 2;
        let phase_per_band = (hop_size as f32) * TAU / (fft_size as f32);
        let pitch_ratio = 2.0_f32.powf(cfg.pitch_st / 12.0);
        let is_pitch_unity = (cfg.pitch_st).abs() < 0.01;
        let capture_now = cfg.freeze && !self.was_frozen;
        self.was_frozen = cfg.freeze;

        for ch in 0..2 {
            cart_to_polar(
                &bins_re[ch],
                &bins_im[ch],
                &mut self.mag,
                &mut self.phase,
                half,
            );

            // 1. SoundHack SimpleSpectralGate (PhaseVocoder.c) with per-bin temporal
            // mask smoothing to prevent binary 0/1 musical-noise chattering
            if cfg.gate_ratio > 0.0001 || cfg.min_amp > 1e-5 {
                let mut max_amp = 0.0_f32;
                for k in 0..=half {
                    if self.mag[k] > max_amp {
                        max_amp = self.mag[k];
                    }
                }
                let mask_amp = cfg.gate_ratio * max_amp;
                for k in 0..=half {
                    let target = if self.mag[k] < mask_amp || self.mag[k] < cfg.min_amp {
                        0.0
                    } else {
                        1.0
                    };
                    let prev = self.gate_mask[ch][k];
                    let coeff = if target > prev { 0.55 } else { 0.25 };
                    let m = prev + coeff * (target - prev);
                    self.gate_mask[ch][k] = m;
                    self.mag[k] *= m;
                }
            } else {
                self.gate_mask[ch][..=half].fill(1.0);
            }

            // 2. Instantaneous phase advance (PhaseVocoder.c::PhaseInterpolate with optional PhaseLocking)
            for k in 0..=half {
                let expected = (k as f32) * phase_per_band;
                if self.mag[k] <= 1e-6 {
                    self.inst_dphase[k] = expected;
                    self.last_phase_in[ch][k] = self.phase[k];
                } else {
                    let raw_diff = if cfg.phase_lock {
                        let mut best_amp = self.mag[k];
                        let mut best_diff = self.phase[k] - self.last_phase_in[ch][k];
                        if k > 1 && self.mag[k - 1] > best_amp && self.mag[k - 1] > 1e-6 {
                            best_amp = self.mag[k - 1];
                            best_diff = (self.phase[k - 1] - self.last_phase_in[ch][k - 1])
                                - phase_per_band;
                        }
                        if k < half && self.mag[k + 1] > best_amp && self.mag[k + 1] > 1e-6 {
                            best_diff = (self.phase[k + 1] - self.last_phase_in[ch][k + 1])
                                + phase_per_band;
                        }
                        best_diff
                    } else {
                        self.phase[k] - self.last_phase_in[ch][k]
                    };
                    self.last_phase_in[ch][k] = self.phase[k];
                    let dev = wrap_phase(raw_diff - expected);
                    self.inst_dphase[k] = expected + dev;
                }
            }

            // 3. Spectral Freeze
            if capture_now {
                self.frozen_mag[ch][..=half].copy_from_slice(&self.mag[..=half]);
                self.frozen_dphase[ch][..=half].copy_from_slice(&self.inst_dphase[..=half]);
            }
            if cfg.freeze {
                self.mag[..=half].copy_from_slice(&self.frozen_mag[ch][..=half]);
                self.inst_dphase[..=half].copy_from_slice(&self.frozen_dphase[ch][..=half]);
            }

            // 4. Spectral Smear (exponential magnitude persistence)
            if cfg.smear > 0.001 {
                let alpha = (cfg.smear * 0.96).min(0.985);
                let one_m = 1.0 - alpha;
                for k in 0..=half {
                    let s = self.smear_mag[ch][k] * alpha + self.mag[k] * one_m;
                    self.smear_mag[ch][k] = s;
                    self.mag[k] = s;
                }
            } else {
                self.smear_mag[ch][..=half].copy_from_slice(&self.mag[..=half]);
            }

            // 5. Pitch Shift (spectral bin remapping + phase propagation)
            if is_pitch_unity && !cfg.freeze && cfg.smear <= 0.001 {
                // Transparent identity path when pitch=0, no freeze, no smear
                for k in 0..=half {
                    self.last_phase_out[ch][k] = self.phase[k];
                }
                polar_to_cart(
                    &self.mag,
                    &self.phase,
                    &mut bins_re[ch],
                    &mut bins_im[ch],
                    half,
                );
            } else {
                self.out_mag[..=half].fill(0.0);
                self.out_dphase[..=half].fill(0.0);

                if is_pitch_unity {
                    self.out_mag[..=half].copy_from_slice(&self.mag[..=half]);
                    self.out_dphase[..=half].copy_from_slice(&self.inst_dphase[..=half]);
                } else {
                    // Continuous pull-mapping (`src = dst / pitch_ratio`) with linear
                    // magnitude interpolation so pitch-up (+12 st) never leaves empty
                    // odd bins or tears the window main lobe.
                    let inv_ratio = 1.0 / pitch_ratio;
                    for dst in 0..=half {
                        let src_f = (dst as f32) * inv_ratio;
                        let s0 = src_f.floor() as usize;
                        if s0 >= half {
                            continue;
                        }
                        let frac = src_f - (s0 as f32);
                        let m0 = self.mag[s0];
                        let m1 = self.mag[s0 + 1];
                        let mag_interp = m0 + frac * (m1 - m0);
                        self.out_mag[dst] = mag_interp;
                        // Inherit instantaneous phase velocity from the stronger neighbor
                        let dp_src = if m0 >= m1 {
                            self.inst_dphase[s0]
                        } else {
                            self.inst_dphase[s0 + 1]
                        };
                        self.out_dphase[dst] = dp_src * pitch_ratio;
                    }
                }

                for k in 0..=half {
                    let next_p = wrap_phase(self.last_phase_out[ch][k] + self.out_dphase[k]);
                    self.last_phase_out[ch][k] = next_p;
                    self.phase[k] = next_p;
                }

                polar_to_cart(
                    &self.out_mag,
                    &self.phase,
                    &mut bins_re[ch],
                    &mut bins_im[ch],
                    half,
                );
            }
        }
    }
}
