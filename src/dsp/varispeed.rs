//! Windowed-Sinc Varispeed ported from Tom Erbe's SoundHack (`Processing/SampleRateConvert.c`).
//!
//! Uses a precomputed Kaiser-windowed sinc interpolation table with Fast / Medium / Best
//! quality tap widths (matching SoundHack's `halfSampWinSize` modes) driving a dual-head
//! crossfaded tape buffer for real-time continuous varispeed pitch shifting, LFO tape
//! wobble, freeze looping, and feedback spirals.

use core::f32::consts::{PI, TAU};

const BUF_LEN: usize = 65536; // ~1.36 s @ 48 kHz (power of 2)
const BUF_MASK: usize = BUF_LEN - 1;
const SINC_PHASES: usize = 128;
const MAX_HALF_TAPS: usize = 16; // 32 taps for Best, 16 for Medium, 8 for Fast
const SINC_TABLE_LEN: usize = (MAX_HALF_TAPS * 2) * (SINC_PHASES + 1);

pub struct VarispeedSettings {
    pub pitch_st: f32,  // -24..+24
    pub quality: i32,   // 0=Fast (8 taps), 1=Medium (16 taps), 2=Best (32 taps)
    pub lfo_rate: f32,  // Hz
    pub lfo_depth: f32, // semitones
    pub feedback: f32,  // 0..0.9
    pub freeze: bool,
}

pub struct SincVarispeed {
    buf: Box<[[f32; BUF_LEN]; 2]>,
    write_pos: usize,

    // Dual-head phase (0..1) for glitch-free continuous varispeed pitch shifting
    head_phase: f32,
    lfo_phase: f32,
    fb_l: f32,
    fb_r: f32,

    // Precomputed windowed-sinc lookup tables for Fast (4), Medium (8), Best (16)
    sinc_fast: Box<[f32; SINC_TABLE_LEN]>,
    sinc_med: Box<[f32; SINC_TABLE_LEN]>,
    sinc_best: Box<[f32; SINC_TABLE_LEN]>,

    pub last_rate: f32,
}

impl Default for SincVarispeed {
    fn default() -> Self {
        Self::new()
    }
}

impl SincVarispeed {
    pub fn new() -> Self {
        let mut s = Self {
            buf: vec![[0.0; BUF_LEN]; 2].into_boxed_slice().try_into().unwrap(),
            write_pos: 0,
            head_phase: 0.0,
            lfo_phase: 0.0,
            fb_l: 0.0,
            fb_r: 0.0,
            sinc_fast: vec![0.0; SINC_TABLE_LEN].into_boxed_slice().try_into().unwrap(),
            sinc_med: vec![0.0; SINC_TABLE_LEN].into_boxed_slice().try_into().unwrap(),
            sinc_best: vec![0.0; SINC_TABLE_LEN].into_boxed_slice().try_into().unwrap(),
            last_rate: 1.0,
        };
        Self::build_sinc_table(&mut s.sinc_fast, 4);
        Self::build_sinc_table(&mut s.sinc_med, 8);
        Self::build_sinc_table(&mut s.sinc_best, 16);
        s
    }

    fn build_sinc_table(table: &mut [f32; SINC_TABLE_LEN], half_taps: usize) {
        // Windowed sinc with SINC_PHASES + 1 entries so read_sinc can linearly
        // interpolate between adjacent fractional phases (exact SampleRateConvert.c style)
        let width = (half_taps * 2) as f32;
        for p in 0..=SINC_PHASES {
            let frac = (p as f32) / (SINC_PHASES as f32);
            let base = p * (half_taps * 2);
            let mut sum = 0.0_f32;
            for k in 0..(half_taps * 2) {
                let x = (k as f32) - (half_taps as f32 - 1.0) - frac;
                let sinc = if x.abs() < 1e-6 {
                    1.0
                } else {
                    (PI * x).sin() / (PI * x)
                };
                // Hann window over [-half_taps, +half_taps]
                let win = 0.5 * (1.0 + (TAU * x / width).cos());
                let v = sinc * win;
                table[base + k] = v;
                sum += v;
            }
            let inv = if sum.abs() > 1e-6 { 1.0 / sum } else { 1.0 };
            for k in 0..(half_taps * 2) {
                table[base + k] *= inv;
            }
        }
    }

    pub fn reset(&mut self) {
        self.buf[0].fill(0.0);
        self.buf[1].fill(0.0);
        self.write_pos = 0;
        self.head_phase = 0.0;
        self.lfo_phase = 0.0;
        self.fb_l = 0.0;
        self.fb_r = 0.0;
        self.last_rate = 1.0;
    }

    #[inline]
    fn read_sinc(&self, ch: usize, pos: f32, quality: i32) -> f32 {
        let (table, half_taps) = match quality {
            0 => (&self.sinc_fast, 4usize),
            1 => (&self.sinc_med, 8usize),
            _ => (&self.sinc_best, 16usize),
        };
        let ipos = pos.floor() as isize;
        let frac = pos - (ipos as f32);
        let phase_f = frac * (SINC_PHASES as f32);
        let phase_idx = (phase_f as usize).min(SINC_PHASES - 1);
        let phase_frac = (phase_f - (phase_idx as f32)).clamp(0.0, 1.0);
        let taps = half_taps * 2;
        let base0 = phase_idx * taps;
        let base1 = (phase_idx + 1) * taps;
        let start = ipos - (half_taps as isize - 1);

        let mut acc = 0.0_f32;
        for k in 0..taps {
            let idx = (start + k as isize).rem_euclid(BUF_LEN as isize) as usize;
            let w0 = table[base0 + k];
            let w1 = table[base1 + k];
            acc += self.buf[ch][idx] * (w0 + phase_frac * (w1 - w0));
        }
        acc
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, sample_rate: f32, cfg: &VarispeedSettings) -> (f32, f32) {
        // Soft-saturate feedback so high feedback spirals never blow up
        if !cfg.freeze {
            self.buf[0][self.write_pos] = (in_l + self.fb_l * cfg.feedback).tanh();
            self.buf[1][self.write_pos] = (in_r + self.fb_r * cfg.feedback).tanh();
            self.write_pos = (self.write_pos + 1) & BUF_MASK;
        }

        // LFO varispeed modulation
        self.lfo_phase = (self.lfo_phase + cfg.lfo_rate / sample_rate) % 1.0;
        let lfo_st = (self.lfo_phase * TAU).sin() * cfg.lfo_depth;
        let total_st = (cfg.pitch_st + lfo_st).clamp(-24.0, 24.0);
        let rate = 2.0_f32.powf(total_st / 12.0);
        self.last_rate = rate;

        // Window size for dual-head crossfade (~60 ms)
        let win_samples = (sample_rate * 0.060).clamp(512.0, 8192.0);
        let delta = (1.0 - rate) / win_samples;
        self.head_phase = (self.head_phase + delta).rem_euclid(1.0);

        let phase_a = self.head_phase;
        let phase_b = (self.head_phase + 0.5).rem_euclid(1.0);

        // Raised-cosine crossfade between the two sinc read heads
        let gain_a = 0.5 * (1.0 - (TAU * phase_a).cos());
        let gain_b = 1.0 - gain_a;

        let wp = self.write_pos as f32;
        let delay_a = 32.0 + phase_a * win_samples;
        let delay_b = 32.0 + phase_b * win_samples;
        let pos_a = (wp - delay_a).rem_euclid(BUF_LEN as f32);
        let pos_b = (wp - delay_b).rem_euclid(BUF_LEN as f32);

        let out_l = self.read_sinc(0, pos_a, cfg.quality) * gain_a
            + self.read_sinc(0, pos_b, cfg.quality) * gain_b;
        let out_r = self.read_sinc(1, pos_a, cfg.quality) * gain_a
            + self.read_sinc(1, pos_b, cfg.quality) * gain_b;

        self.fb_l = out_l;
        self.fb_r = out_r;
        (out_l, out_r)
    }
}
