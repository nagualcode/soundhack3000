//! Spectral Extraction ported from Tom Erbe's SoundHack (`Processing/Extract.c`).
//!
//! Separates incoming audio into Steady-State (pitched/tonal) and Transient (noisy/percussive)
//! components by tracking each FFT bin's instantaneous frequency deviation across a ring
//! of N STFT frames (4..=12).
//!
//! Performance optimization: caches the per-frame instantaneous frequency in a ring buffer
//! so each hop only computes ONE phase difference per bin instead of `N - 1`.

use core::f32::consts::TAU;
use super::math::{MAX_HALF_FFT, cart_to_polar, polar_to_cart, wrap_phase};

const BINS: usize = MAX_HALF_FFT + 1;
const MAX_FRAMES: usize = 12;

pub struct ExtractSettings {
    /// -1.0 = 100% Steady-State, 0.0 = 50/50 blend, +1.0 = 100% Transient
    pub balance: f32,
    pub frames: usize,
    pub stead_dev_hz: f32,
    pub trans_dev_hz: f32,
}

pub struct SpectralExtractor {
    prev_phase: [[f32; BINS]; 2],
    inst_freq_ring: Box<[[[f32; BINS]; MAX_FRAMES]; 2]>,
    // Per-bin smoothed gain mask eliminates frame-to-frame binary chattering ("musical noise")
    smooth_mask: [[f32; BINS]; 2],
    cur_frame: usize,
    blocks_seen: usize,

    // Scratch
    mag: [f32; BINS],
    phase: [f32; BINS],
    out_mag: [f32; BINS],
}

impl Default for SpectralExtractor {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralExtractor {
    pub fn new() -> Self {
        Self {
            prev_phase: [[0.0; BINS]; 2],
            inst_freq_ring: vec![[[0.0; BINS]; MAX_FRAMES]; 2]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            smooth_mask: [[0.0; BINS]; 2],
            cur_frame: 0,
            blocks_seen: 0,
            mag: [0.0; BINS],
            phase: [0.0; BINS],
            out_mag: [0.0; BINS],
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.prev_phase[ch].fill(0.0);
            self.smooth_mask[ch].fill(0.0);
            for f in 0..MAX_FRAMES {
                self.inst_freq_ring[ch][f].fill(0.0);
            }
        }
        self.cur_frame = 0;
        self.blocks_seen = 0;
    }

    pub fn process_frame(
        &mut self,
        bins_re: &mut [[f32; BINS]; 2],
        bins_im: &mut [[f32; BINS]; 2],
        fft_size: usize,
        hop_size: usize,
        sample_rate: f32,
        cfg: &ExtractSettings,
    ) {
        let half = fft_size / 2;
        let num_frames = cfg.frames.clamp(4, MAX_FRAMES);
        let divisor = 1.0 / ((self.blocks_seen + 1).min(num_frames) as f32);
        let cycles_band = sample_rate / (fft_size as f32);
        let cycles_frame = sample_rate / ((hop_size as f32) * TAU);
        let stead_dev = cfg.stead_dev_hz.max(0.5);
        let trans_dev = cfg.trans_dev_hz.max(0.5);
        let inv_stead = 1.0 / stead_dev;
        let inv_trans = 1.0 / trans_dev;

        let bal = cfg.balance.clamp(-1.0, 1.0);
        let steady_gain = if bal <= 0.0 { 1.0 } else { 1.0 - bal };
        let trans_gain = if bal >= 0.0 { 1.0 } else { 1.0 + bal };

        let cur = self.cur_frame % num_frames;

        for ch in 0..2 {
            cart_to_polar(
                &bins_re[ch],
                &bins_im[ch],
                &mut self.mag,
                &mut self.phase,
                half,
            );

            // Compute and store ONLY the newest instantaneous frequency per bin
            let expected_per_bin = (hop_size as f32) * TAU / (fft_size as f32);
            for k in 0..=half {
                let ph = self.phase[k];
                let expected = (k as f32) * expected_per_bin;
                let freq = if self.mag[k] <= 1e-6 {
                    // Below noise floor: keep nominal bin frequency so silent bins don't
                    // trigger spurious ±pi phase-jump transients
                    (k as f32) * cycles_band
                } else {
                    let dev = wrap_phase((ph - self.prev_phase[ch][k]) - expected);
                    self.prev_phase[ch][k] = ph;
                    ((expected + dev) * cycles_frame).abs()
                };
                self.inst_freq_ring[ch][cur][k] = freq;
            }

            // Sum consecutive frequency deviations across the cached ring
            for k in 0..=half {
                let mut freq_dev = 0.0_f32;
                let mut prev_f = self.inst_freq_ring[ch][(cur + 1) % num_frames][k];
                for j in 1..(num_frames - 1) {
                    let idx = (cur + 1 + j) % num_frames;
                    let f = self.inst_freq_ring[ch][idx][k];
                    freq_dev += (prev_f - f).abs();
                    prev_f = f;
                }
                freq_dev *= divisor;

                let trans_mask = if freq_dev > 2.0 * trans_dev {
                    1.0
                } else if freq_dev > trans_dev {
                    (freq_dev - trans_dev) * inv_trans
                } else {
                    0.0
                };

                let stead_mask = if freq_dev > stead_dev {
                    0.0
                } else {
                    (stead_dev - freq_dev) * inv_stead
                };

                let target_mask = (stead_mask * steady_gain + trans_mask * trans_gain).clamp(0.0, 1.0);
                // Smooth bin mask across hops (fast attack, gentle release) to eliminate musical-noise crackle
                let prev_m = self.smooth_mask[ch][k];
                let coeff = if target_mask > prev_m { 0.45 } else { 0.25 };
                let sm = prev_m + coeff * (target_mask - prev_m);
                self.smooth_mask[ch][k] = sm;
                self.out_mag[k] = self.mag[k] * sm;
            }

            polar_to_cart(
                &self.out_mag,
                &self.phase,
                &mut bins_re[ch],
                &mut bins_im[ch],
                half,
            );
        }

        self.cur_frame = (cur + 1) % num_frames;
        self.blocks_seen = self.blocks_seen.saturating_add(1);
    }
}
