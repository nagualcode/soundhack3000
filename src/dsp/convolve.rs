//! Spectral Convolution & Ring-Convolve ported from Tom Erbe's SoundHack
//! (`Processing/Convolve.c` and `Processing/RingModulate.c`).
//!
//! Includes:
//! - Complex spectral multiplication (`ConvolveBlock` / `RingModulate`)
//! - Exact `BrightenFFT` (+6 dB/octave spectral tilt)
//! - 5 real-time IR sources: Self-Convolve (delayed spectral frame), Captured IR
//!   (via Freeze), Metallic Comb, Noise Burst, and Harmonic Resonator.

use super::math::{FastRng, MAX_HALF_FFT};

const BINS: usize = MAX_HALF_FFT + 1;
const HIST_FRAMES: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConvolveSource {
    SelfConvolve = 0,
    CapturedIr = 1,
    MetallicComb = 2,
    NoiseBurst = 3,
    HarmonicResonator = 4,
}

impl ConvolveSource {
    #[inline]
    pub fn from_index(i: i32) -> Self {
        match i {
            0 => Self::SelfConvolve,
            1 => Self::CapturedIr,
            2 => Self::MetallicComb,
            3 => Self::NoiseBurst,
            _ => Self::HarmonicResonator,
        }
    }
}

pub struct ConvolveSettings {
    pub source: ConvolveSource,
    pub ring_mod: bool,
    pub brighten: bool,
    pub delay_frames: usize,
    pub decay: f32, // 0..1
    pub freeze: bool,
}

pub struct SpectralConvolver {
    hist_re: Box<[[[f32; BINS]; 2]; HIST_FRAMES]>,
    hist_im: Box<[[[f32; BINS]; 2]; HIST_FRAMES]>,
    hist_write: usize,

    captured_re: [[f32; BINS]; 2],
    captured_im: [[f32; BINS]; 2],
    has_captured: bool,
    was_frozen: bool,

    // Precomputed deterministic noise phase for NoiseBurst IR
    noise_re: [f32; BINS],
    noise_im: [f32; BINS],

    // Scratch
    ir_re: [f32; BINS],
    ir_im: [f32; BINS],
}

impl Default for SpectralConvolver {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralConvolver {
    pub fn new() -> Self {
        let mut rng = FastRng::new(0xC047_017E);
        let mut noise_re = [0.0_f32; BINS];
        let mut noise_im = [0.0_f32; BINS];
        for k in 0..BINS {
            let ph = rng.next_f32() * core::f32::consts::TAU;
            let amp = 0.4 + 0.6 * rng.next_f32();
            noise_re[k] = amp * ph.cos();
            noise_im[k] = amp * ph.sin();
        }
        Self {
            hist_re: vec![[[0.0; BINS]; 2]; HIST_FRAMES]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            hist_im: vec![[[0.0; BINS]; 2]; HIST_FRAMES]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            hist_write: 0,
            captured_re: [[0.0; BINS]; 2],
            captured_im: [[0.0; BINS]; 2],
            has_captured: false,
            was_frozen: false,
            noise_re,
            noise_im,
            ir_re: [0.0; BINS],
            ir_im: [0.0; BINS],
        }
    }

    pub fn reset(&mut self) {
        for f in 0..HIST_FRAMES {
            for ch in 0..2 {
                self.hist_re[f][ch].fill(0.0);
                self.hist_im[f][ch].fill(0.0);
            }
        }
        for ch in 0..2 {
            self.captured_re[ch].fill(0.0);
            self.captured_im[ch].fill(0.0);
        }
        self.hist_write = 0;
        self.has_captured = false;
        self.was_frozen = false;
    }

    /// Exact port of `Convolve.c::BrightenFFT` (+6 dB/octave linear frequency tilt).
    fn brighten_fft(re: &mut [f32; BINS], im: &mut [f32; BINS], half: usize) {
        let scale = 2.0 / (half as f32).max(1.0);
        re[0] = 0.0;
        im[0] = 0.0;
        for k in 1..=half {
            let g = (k as f32) * scale;
            re[k] *= g;
            im[k] *= g;
        }
    }

    pub fn process_frame(
        &mut self,
        bins_re: &mut [[f32; BINS]; 2],
        bins_im: &mut [[f32; BINS]; 2],
        fft_size: usize,
        cfg: &ConvolveSettings,
    ) {
        let half = fft_size / 2;

        // Capture IR on Freeze rising edge
        if cfg.freeze && !self.was_frozen {
            for ch in 0..2 {
                self.captured_re[ch][..=half].copy_from_slice(&bins_re[ch][..=half]);
                self.captured_im[ch][..=half].copy_from_slice(&bins_im[ch][..=half]);
            }
            self.has_captured = true;
        }
        self.was_frozen = cfg.freeze;

        // Push current frame into history ring
        let w = self.hist_write;
        for ch in 0..2 {
            self.hist_re[w][ch][..=half].copy_from_slice(&bins_re[ch][..=half]);
            self.hist_im[w][ch][..=half].copy_from_slice(&bins_im[ch][..=half]);
        }
        self.hist_write = (w + 1) % HIST_FRAMES;

        let delay = cfg.delay_frames.clamp(1, HIST_FRAMES - 1);
        let r = (w + HIST_FRAMES - delay) % HIST_FRAMES;
        let decay = cfg.decay.clamp(0.0, 1.0);

        for ch in 0..2 {
            // Build normalized IR spectrum
            match cfg.source {
                ConvolveSource::SelfConvolve => {
                    self.ir_re[..=half].copy_from_slice(&self.hist_re[r][ch][..=half]);
                    self.ir_im[..=half].copy_from_slice(&self.hist_im[r][ch][..=half]);
                }
                ConvolveSource::CapturedIr => {
                    if self.has_captured {
                        self.ir_re[..=half].copy_from_slice(&self.captured_re[ch][..=half]);
                        self.ir_im[..=half].copy_from_slice(&self.captured_im[ch][..=half]);
                    } else {
                        self.ir_re[..=half].copy_from_slice(&self.hist_re[r][ch][..=half]);
                        self.ir_im[..=half].copy_from_slice(&self.hist_im[r][ch][..=half]);
                    }
                }
                ConvolveSource::MetallicComb => {
                    let spacing = 2.0 + (delay as f32) * 0.4;
                    let sharpness = 1.0 + decay * 6.0;
                    for k in 0..=half {
                        let c = ((k as f32) * core::f32::consts::PI / spacing).cos().abs().powf(sharpness);
                        let ph = (k as f32) * (0.37 + ch as f32 * 0.11);
                        self.ir_re[k] = c * ph.cos();
                        self.ir_im[k] = c * ph.sin();
                    }
                }
                ConvolveSource::NoiseBurst => {
                    let tilt = 1.0 - decay * 0.8;
                    for k in 0..=half {
                        let f = (k as f32) / (half as f32);
                        let env = (1.0 - f * tilt).max(0.05);
                        let sign = if ch == 1 && (k & 1) == 1 { -1.0 } else { 1.0 };
                        self.ir_re[k] = self.noise_re[k] * env;
                        self.ir_im[k] = self.noise_im[k] * env * sign;
                    }
                }
                ConvolveSource::HarmonicResonator => {
                    let fund = (3.0 + (delay as f32) * 0.5).max(2.0);
                    let q = 2.0 + decay * 14.0;
                    for k in 0..=half {
                        let dist = ((k as f32) % fund - fund * 0.5).abs() / (fund * 0.5);
                        let peak = (1.0 - dist).clamp(0.0, 1.0).powf(q);
                        let ph = (k as f32) * 0.21;
                        self.ir_re[k] = peak * ph.cos();
                        self.ir_im[k] = peak * ph.sin();
                    }
                }
            }

            // Normalize IR RMS so convolution output stays level-matched
            let mut sum_sq = 0.0_f32;
            for k in 0..=half {
                sum_sq += self.ir_re[k] * self.ir_re[k] + self.ir_im[k] * self.ir_im[k];
            }
            let rms = (sum_sq / (half as f32 + 1.0)).sqrt();
            let norm = if rms > 1e-6 { 1.0 / rms } else { 1.0 };

            if cfg.ring_mod {
                // SoundHack RingModulate spectral product (real * real, imag * imag + cross)
                for k in 0..=half {
                    let xr = bins_re[ch][k];
                    let xi = bins_im[ch][k];
                    let hr = self.ir_re[k] * norm;
                    let hi = self.ir_im[k] * norm;
                    // Spectral ring modulation: conjugate-symmetric amplitude/phase cross-product
                    bins_re[ch][k] = xr * hr + xi * hi;
                    bins_im[ch][k] = xi * hr - xr * hi;
                }
            } else {
                // Exact SoundHack `ConvolveBlock` complex spectral multiplication
                for k in 0..=half {
                    let xr = bins_re[ch][k];
                    let xi = bins_im[ch][k];
                    let hr = self.ir_re[k] * norm;
                    let hi = self.ir_im[k] * norm;
                    bins_re[ch][k] = hr * xr - hi * xi;
                    bins_im[ch][k] = hr * xi + hi * xr;
                }
            }

            if cfg.brighten {
                Self::brighten_fft(&mut bins_re[ch], &mut bins_im[ch], half);
            }
        }
    }
}
