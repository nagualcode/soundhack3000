//! Core math, FFT, polar conversion, and windowing routines ported from Tom Erbe's
//! SoundHack (`Math/FFT.c`, `Math/Windows.c`, `Math/PhaseVocoderRoutines.c`).
//!
//! All routines operate strictly in-place on caller-owned slices with zero heap
//! allocations on the audio thread.

use core::f32::consts::{PI, TAU};

pub const MAX_FFT: usize = 2048;
pub const MAX_HALF_FFT: usize = MAX_FFT / 2;

/// Window types matching `ToolBox/Menu.h` and `Math/Windows.c`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowType {
    VonHann = 0,
    Hamming = 1,
    Kaiser = 2,
    Triangle = 3,
    Sinc = 4,
    Ramp = 5,
    Rectangle = 6,
}

impl WindowType {
    #[inline]
    pub fn from_index(idx: i32) -> Self {
        match idx {
            0 => Self::VonHann,
            1 => Self::Hamming,
            2 => Self::Kaiser,
            3 => Self::Triangle,
            4 => Self::Sinc,
            5 => Self::Ramp,
            _ => Self::Rectangle,
        }
    }
}

/// Modified Bessel function I0(x) ported from `Math/Windows.c::ino()`.
#[inline]
fn bessel_i0(x: f32) -> f32 {
    let y = x * 0.5;
    let t = 1.0e-8_f32;
    let mut e = 1.0_f32;
    let mut de = 1.0_f32;
    for i in 1..=25 {
        de = de * y / (i as f32);
        let sde = de * de;
        e += sde;
        if e * t > sde {
            break;
        }
    }
    e
}

/// Fill `window[..size]` with Tom Erbe's exact SoundHack window function (`Math/Windows.c`).
///
/// Note the famous SoundHack quirk in `VonHannWindow`: `a = 0.50, b = 0.40` (not `0.50, 0.50`),
/// preserved faithfully here.
pub fn fill_window(window: &mut [f32], size: usize, kind: WindowType) {
    if size == 0 {
        return;
    }
    let w = &mut window[..size];
    match kind {
        WindowType::VonHann => {
            // Exact SoundHack `VonHannWindow` (Math/Windows.c): a = 0.50, b = 0.40
            let denom = (size.saturating_sub(1)).max(1) as f32;
            for (i, slot) in w.iter_mut().enumerate() {
                *slot = 0.50 - 0.40 * (TAU * (i as f32) / denom).cos();
            }
        }
        WindowType::Hamming => {
            let denom = (size.saturating_sub(1)).max(1) as f32;
            for (i, slot) in w.iter_mut().enumerate() {
                *slot = 0.54 - 0.46 * (TAU * (i as f32) / denom).cos();
            }
        }
        WindowType::Kaiser => {
            // Exact SoundHack `KaiserWindow` with beta = 6.8
            let half = size / 2;
            let bes = bessel_i0(6.8);
            let xind = ((size.saturating_sub(1)) as f64).powi(2).max(1.0);
            for i in 0..half {
                let fi = (i as f64) * (i as f64) * 4.0;
                let arg = (1.0 - fi / xind).max(0.0).sqrt() as f32;
                let v = bessel_i0(6.8 * arg) / bes;
                w[half + i] = v;
                w[half - i] = v;
            }
            w[0] = 0.0;
            w[size - 1] = 0.0;
        }
        WindowType::Triangle => {
            let mut up = true;
            let mut tmp = 0.0_f32;
            let step = 1.0 / (size as f32);
            for slot in w.iter_mut() {
                *slot = 2.0 * tmp;
                if up {
                    tmp += step;
                    if tmp > 0.5 {
                        tmp = 1.0 - tmp;
                        up = false;
                    }
                } else {
                    tmp -= step;
                }
            }
        }
        WindowType::Sinc => {
            let half = (size as f32) * 0.5;
            for (i, slot) in w.iter_mut().enumerate() {
                let d = (i as f32) - half;
                if d.abs() < 1e-6 {
                    *slot = 1.0;
                } else {
                    *slot = (size as f32) * ((PI * d / half).sin() / (2.0 * PI * d));
                }
            }
        }
        WindowType::Ramp => {
            let inv = 1.0 / (size as f32);
            for (i, slot) in w.iter_mut().enumerate() {
                *slot = 1.0 - (i as f32) * inv;
            }
        }
        WindowType::Rectangle => {
            for slot in w.iter_mut() {
                *slot = 1.0;
            }
        }
    }
}

/// Normalize analysis & synthesis windows for unity-gain overlap-add (OLA),
/// following `Math/PhaseVocoderRoutines.c::ScaleWindows()`.
///
/// The analysis window uses the exact SoundHack window (preserving spectral
/// main-lobe/side-lobe character, including the VonHann `0.50 - 0.40*cos` quirk),
/// while the synthesis window is smoothly tapered to exact 0.0 at the endpoints
/// (true Hann taper) so phase/magnitude modifications never introduce hop-boundary
/// step discontinuities (buffer-underrun-like crackle).
pub fn build_cola_windows(
    analysis: &mut [f32],
    synthesis: &mut [f32],
    fft_size: usize,
    hop: usize,
    kind: WindowType,
) {
    fill_window(analysis, fft_size, kind);
    let denom = (fft_size.saturating_sub(1)).max(1) as f32;
    for i in 0..fft_size {
        // Pure zero-endpoint Hann synthesis taper
        synthesis[i] = 0.5 * (1.0 - (TAU * (i as f32) / denom).cos());
    }

    // Normalize synthesis window for exact unity-gain OLA across the hop grid.
    let mut sum_prod = 0.0_f32;
    let mut i = 0;
    while i < fft_size {
        sum_prod += analysis[i] * synthesis[i];
        i += hop;
    }
    let inv = if sum_prod > 1e-9 { 1.0 / sum_prod } else { 1.0 };
    for s in &mut synthesis[..fft_size] {
        *s *= inv;
    }
}

/// Precomputed radix-2 Cooley-Tukey FFT engine matching SoundHack's `Math/FFT.c`,
/// with precomputed twiddle tables for zero-trig inner loops.
pub struct SoundHackFft {
    twiddle_cos: [f32; MAX_FFT],
    twiddle_sin: [f32; MAX_FFT],
}

impl Default for SoundHackFft {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundHackFft {
    pub fn new() -> Self {
        // Store twiddles for all butterfly sizes up to MAX_FFT:
        // stage of half-size m (1, 2, 4, ..., MAX_FFT/2) lives at offset m..2*m
        let mut twiddle_cos = [0.0_f32; MAX_FFT];
        let mut twiddle_sin = [0.0_f32; MAX_FFT];
        let mut half = 1usize;
        while half < MAX_FFT {
            let angle_step = -PI / (half as f32);
            for k in 0..half {
                let a = angle_step * (k as f32);
                twiddle_cos[half + k] = a.cos();
                twiddle_sin[half + k] = a.sin();
            }
            half <<= 1;
        }
        Self {
            twiddle_cos,
            twiddle_sin,
        }
    }

    /// In-place complex FFT on interleaved `[re0, im0, re1, im1, ...]` of `n` complex points
    /// (`data.len() >= 2 * n`, `n` is a power of two <= `MAX_FFT`).
    /// `forward = true` computes forward DFT; `forward = false` computes inverse DFT scaled by `1/n`.
    pub fn complex_fft(&self, data: &mut [f32], n: usize, forward: bool) {
        debug_assert!(n.is_power_of_two() && n <= MAX_FFT);
        let len = n << 1;

        // Bit-reversal permutation
        let mut j = 0usize;
        for i in (0..len).step_by(2) {
            if j > i {
                data.swap(i, j);
                data.swap(i + 1, j + 1);
            }
            let mut m = n;
            while m >= 2 && j >= m {
                j -= m;
                m >>= 1;
            }
            j += m;
        }

        // Butterfly stages
        let sign = if forward { 1.0_f32 } else { -1.0_f32 };
        let mut half = 1usize;
        while half < n {
            let step = half << 2; // in floats
            let half_floats = half << 1;
            for k in 0..half {
                let wr = self.twiddle_cos[half + k];
                let wi = sign * self.twiddle_sin[half + k];
                let mut i = k << 1;
                while i < len {
                    let j = i + half_floats;
                    let tr = wr * data[j] - wi * data[j + 1];
                    let ti = wr * data[j + 1] + wi * data[j];
                    data[j] = data[i] - tr;
                    data[j + 1] = data[i + 1] - ti;
                    data[i] += tr;
                    data[i + 1] += ti;
                    i += step;
                }
            }
            half <<= 1;
        }

        if !forward {
            let inv = 1.0 / (n as f32);
            for v in &mut data[..len] {
                *v *= inv;
            }
        }
    }

    /// Forward real-to-complex FFT using scratch buffer `complex[..2*n]`.
    /// Outputs `n/2 + 1` complex bins into `bins_re[..=n/2]` and `bins_im[..=n/2]`.
    pub fn real_forward(
        &self,
        time: &[f32],
        complex: &mut [f32],
        bins_re: &mut [f32],
        bins_im: &mut [f32],
        n: usize,
    ) {
        for i in 0..n {
            complex[i << 1] = time[i];
            complex[(i << 1) + 1] = 0.0;
        }
        self.complex_fft(complex, n, true);
        let half = n >> 1;
        for k in 0..=half {
            bins_re[k] = complex[k << 1];
            bins_im[k] = complex[(k << 1) + 1];
        }
    }

    /// Inverse complex-to-real FFT from `n/2 + 1` Hermitian-symmetric bins into `time[..n]`.
    pub fn real_inverse(
        &self,
        bins_re: &[f32],
        bins_im: &[f32],
        complex: &mut [f32],
        time: &mut [f32],
        n: usize,
    ) {
        let half = n >> 1;
        complex[0] = bins_re[0];
        complex[1] = 0.0;
        complex[half << 1] = bins_re[half];
        complex[(half << 1) + 1] = 0.0;
        for k in 1..half {
            let re = bins_re[k];
            let im = bins_im[k];
            complex[k << 1] = re;
            complex[(k << 1) + 1] = im;
            let conj_idx = (n - k) << 1;
            complex[conj_idx] = re;
            complex[conj_idx + 1] = -im;
        }
        self.complex_fft(complex, n, false);
        for i in 0..n {
            time[i] = complex[i << 1];
        }
    }
}

/// Convert Cartesian spectrum (`bins_re`, `bins_im`) to polar (`mag`, `phase`) for `0..=half`.
#[inline]
pub fn cart_to_polar(re: &[f32], im: &[f32], mag: &mut [f32], phase: &mut [f32], half: usize) {
    for k in 0..=half {
        let r = re[k];
        let i = im[k];
        mag[k] = (r * r + i * i).sqrt();
        phase[k] = if mag[k] > 1e-12 { i.atan2(r) } else { 0.0 };
    }
}

/// Convert polar spectrum (`mag`, `phase`) back to Cartesian (`bins_re`, `bins_im`) for `0..=half`.
#[inline]
pub fn polar_to_cart(mag: &[f32], phase: &[f32], re: &mut [f32], im: &mut [f32], half: usize) {
    for k in 0..=half {
        let m = mag[k];
        let (s, c) = phase[k].sin_cos();
        re[k] = m * c;
        im[k] = m * s;
    }
}

/// Wrap angle into `[-PI, PI]` using branchless multiply-round (no division/fmod).
#[inline]
pub fn wrap_phase(p: f32) -> f32 {
    const INV_TAU: f32 = 1.0 / TAU;
    p - TAU * (p * INV_TAU).round()
}

/// Fast deterministic xorshift32 PRNG (zero allocations, branchless).
#[derive(Clone, Copy, Debug)]
pub struct FastRng {
    state: u32,
}

impl FastRng {
    #[inline]
    pub const fn new(seed: u32) -> Self {
        Self {
            state: if seed == 0 { 0x6D2B_79F5 } else { seed },
        }
    }

    #[inline]
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.state = x;
        x
    }

    /// Uniform float in `[0.0, 1.0)`.
    #[inline]
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 * (1.0 / 16_777_216.0)
    }

    /// Uniform float in `[-1.0, 1.0)`.
    #[inline]
    pub fn next_bipolar(&mut self) -> f32 {
        self.next_f32() * 2.0 - 1.0
    }
}
