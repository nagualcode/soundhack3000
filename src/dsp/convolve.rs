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

    /// Gentle SoundHack `BrightenFFT` (+6 dB/octave tilt, capped near Nyquist so
    /// high-frequency quantization/aliasing noise is never boosted into harsh hiss).
    fn brighten_fft(re: &mut [f32; BINS], im: &mut [f32; BINS], half: usize) {
        let inv_half = 1.0 / (half as f32).max(1.0);
        re[0] = 0.0;
        im[0] = 0.0;
        for k in 1..=half {
            let f = (k as f32) * inv_half; // 0..1 (Nyquist)
            // +6 dB/oct up to ~0.45*Nyquist, then gentle roll-off toward Nyquist
            let tilt = (f * 3.2).min(1.6) * (1.0 - 0.55 * f * f);
            re[k] *= tilt;
            im[k] *= tilt;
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
                    // Zero-phase metallic comb avoids circular wrap-around clicks inside STFT frame
                    let spacing = 2.5 + (delay as f32) * 0.45;
                    let sharpness = 1.0 + decay * 4.5;
                    for k in 0..=half {
                        let c = ((k as f32) * core::f32::consts::PI / spacing)
                            .cos()
                            .abs()
                            .powf(sharpness);
                        self.ir_re[k] = c;
                        self.ir_im[k] = 0.0;
                    }
                }
                ConvolveSource::NoiseBurst => {
                    let tilt = 1.0 - decay * 0.8;
                    for k in 0..=half {
                        let f = (k as f32) / (half as f32);
                        let env = (1.0 - f * tilt).max(0.05) * (1.0 - 0.6 * f * f);
                        let sign = if ch == 1 && (k & 1) == 1 { -1.0 } else { 1.0 };
                        self.ir_re[k] = self.noise_re[k] * env;
                        self.ir_im[k] = self.noise_im[k] * env * sign;
                    }
                }
                ConvolveSource::HarmonicResonator => {
                    // Zero-phase harmonic resonator avoids circular wrap-around clicks
                    let fund = (3.0 + (delay as f32) * 0.5).max(2.0);
                    let q = 2.0 + decay * 10.0;
                    for k in 0..=half {
                        let dist = ((k as f32) % fund - fund * 0.5).abs() / (fund * 0.5);
                        let peak = (1.0 - dist).clamp(0.0, 1.0).powf(q);
                        self.ir_re[k] = peak;
                        self.ir_im[k] = 0.0;
                    }
                }
            }

            // Normalize IR by blend of peak and RMS so narrow combs never explode HF gain
            let mut sum_sq = 0.0_f32;
            let mut peak_mag = 0.0_f32;
            for k in 0..=half {
                let m2 = self.ir_re[k] * self.ir_re[k] + self.ir_im[k] * self.ir_im[k];
                sum_sq += m2;
                let m = m2.sqrt();
                if m > peak_mag {
                    peak_mag = m;
                }
            }
            let rms = (sum_sq / (half as f32 + 1.0)).sqrt();
            let ref_lvl = peak_mag.max(rms);
            let norm = if ref_lvl > 1e-6 { 1.0 / ref_lvl } else { 1.0 };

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
