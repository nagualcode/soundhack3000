//! Spectral Mutation ported from Tom Erbe & Larry Polansky's SoundHack (`Processing/Mutate.c`).
//!
//! Implements all 7 classic SoundHack mutation algorithms:
//! - USIM (Uniform Signed Interval Mutation)
//! - ISIM (Irregular Signed Interval Mutation)
//! - IUIM (Irregular Unsigned Interval Mutation)
//! - UUIM (Uniform Unsigned Interval Mutation)
//! - LCM  (Linear Contour Mutation)
//! - LCM-IUIM
//! - LCM-UUIM
//!
//! Includes exact 1/3-octave band decision table (`PickMutateTable`), band persistence,
//! delta emphasis, and absolute vs delta mode.

use super::math::{FastRng, MAX_HALF_FFT, cart_to_polar, polar_to_cart, wrap_phase};

const BINS: usize = MAX_HALF_FFT + 1;
const MAX_SMALL_STEPS: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MutateType {
    Usim = 0,
    Isim = 1,
    Iuim = 2,
    Uuim = 3,
    Lcm = 4,
    LcmIuim = 5,
    LcmUulm = 6,
}

impl MutateType {
    #[inline]
    pub fn from_index(i: i32) -> Self {
        match i {
            0 => Self::Usim,
            1 => Self::Isim,
            2 => Self::Iuim,
            3 => Self::Uuim,
            4 => Self::Lcm,
            5 => Self::LcmIuim,
            _ => Self::LcmUulm,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MutateSource {
    SelfDelay = 0,
    CrossLR = 1,
    FrozenCapture = 2,
    HarmonicSynth = 3,
}

impl MutateSource {
    #[inline]
    pub fn from_index(i: i32) -> Self {
        match i {
            0 => Self::SelfDelay,
            1 => Self::CrossLR,
            2 => Self::FrozenCapture,
            _ => Self::HarmonicSynth,
        }
    }
}

pub struct MutateSettings {
    pub kind: MutateType,
    pub source: MutateSource,
    pub omega: f32,       // 0..1
    pub persist: f32,     // 0..1
    pub delta_emph: f32,  // -1..+1
    pub delay_frames: usize,
    pub absolute: bool,
    pub freeze: bool,
}

const TARGET_HISTORY_FRAMES: usize = 64;

pub struct SpectralMutator {
    source_j_mag: [[f32; BINS]; 2],
    source_j_phase: [[f32; BINS]; 2],
    target_j_mag: [[f32; BINS]; 2],
    target_j_phase: [[f32; BINS]; 2],
    mutant_j_mag: [[f32; BINS]; 2],
    mutant_j_phase: [[f32; BINS]; 2],

    // Frozen target capture (triggered by Freeze button)
    frozen_mag: [[f32; BINS]; 2],
    frozen_phase: [[f32; BINS]; 2],
    has_frozen: bool,
    was_frozen: bool,

    // Delayed spectral frame history for Self-Delay target (zero-alloc ring)
    hist_mag: Box<[[[f32; BINS]; 2]; TARGET_HISTORY_FRAMES]>,
    hist_phase: Box<[[[f32; BINS]; 2]; TARGET_HISTORY_FRAMES]>,
    hist_write: usize,

    // 1/3-octave band decision tables (exact PickMutateTable)
    decision_a: [bool; BINS],
    decision_b: [bool; BINS],
    small_a: [bool; MAX_SMALL_STEPS],
    small_b: [bool; MAX_SMALL_STEPS],
    rng: FastRng,
    harmonic_phase: f32,

    // Scratch
    src_mag: [[f32; BINS]; 2],
    src_phase: [[f32; BINS]; 2],
    tgt_mag: [f32; BINS],
    tgt_phase: [f32; BINS],
}

impl Default for SpectralMutator {
    fn default() -> Self {
        Self::new()
    }
}

impl SpectralMutator {
    pub fn new() -> Self {
        Self {
            source_j_mag: [[0.0; BINS]; 2],
            source_j_phase: [[0.0; BINS]; 2],
            target_j_mag: [[0.0; BINS]; 2],
            target_j_phase: [[0.0; BINS]; 2],
            mutant_j_mag: [[0.0; BINS]; 2],
            mutant_j_phase: [[0.0; BINS]; 2],
            frozen_mag: [[0.0; BINS]; 2],
            frozen_phase: [[0.0; BINS]; 2],
            has_frozen: false,
            was_frozen: false,
            hist_mag: vec![[[0.0; BINS]; 2]; TARGET_HISTORY_FRAMES]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            hist_phase: vec![[[0.0; BINS]; 2]; TARGET_HISTORY_FRAMES]
                .into_boxed_slice()
                .try_into()
                .unwrap(),
            hist_write: 0,
            decision_a: [false; BINS],
            decision_b: [false; BINS],
            small_a: [false; MAX_SMALL_STEPS],
            small_b: [false; MAX_SMALL_STEPS],
            rng: FastRng::new(0x50AD_4A01),
            harmonic_phase: 0.0,
            src_mag: [[0.0; BINS]; 2],
            src_phase: [[0.0; BINS]; 2],
            tgt_mag: [0.0; BINS],
            tgt_phase: [0.0; BINS],
        }
    }

    pub fn reset(&mut self) {
        for ch in 0..2 {
            self.source_j_mag[ch].fill(0.0);
            self.source_j_phase[ch].fill(0.0);
            self.target_j_mag[ch].fill(0.0);
            self.target_j_phase[ch].fill(0.0);
            self.mutant_j_mag[ch].fill(0.0);
            self.mutant_j_phase[ch].fill(0.0);
            self.frozen_mag[ch].fill(0.0);
            self.frozen_phase[ch].fill(0.0);
        }
        for f in 0..TARGET_HISTORY_FRAMES {
            for ch in 0..2 {
                self.hist_mag[f][ch].fill(0.0);
                self.hist_phase[f][ch].fill(0.0);
            }
        }
        self.hist_write = 0;
        self.has_frozen = false;
        self.was_frozen = false;
        self.decision_a.fill(false);
        self.decision_b.fill(false);
        self.small_a.fill(false);
        self.small_b.fill(false);
        self.harmonic_phase = 0.0;
    }

    /// Exact port of `Mutate.c::PickMutateTable`.
    fn pick_mutate_table(
        rng: &mut FastRng,
        omega: f32,
        persist: f32,
        bands: usize,
        decision: &mut [bool; BINS],
        small: &mut [bool; MAX_SMALL_STEPS],
    ) {
        let log2_bands = (bands as f32).log2().max(1.0) as usize;
        let num_steps = (log2_bands * 3).clamp(1, MAX_SMALL_STEPS);

        for step in 0..num_steps {
            if persist < rng.next_f32() && small[step] {
                small[step] = false;
            }
        }

        let mut old_count = 0usize;
        for step in 0..num_steps {
            if small[step] {
                old_count += 1;
            }
        }

        let target_count = ((omega.clamp(0.0, 1.0) * num_steps as f32) as usize).min(num_steps);
        let mut guard = 0usize;
        if old_count < target_count {
            let mut n = old_count;
            while n < target_count && guard < 256 {
                guard += 1;
                let step = (rng.next_f32() * num_steps as f32) as usize;
                let step = step.min(num_steps - 1);
                if !small[step] {
                    small[step] = true;
                    n += 1;
                }
            }
        } else if old_count > target_count {
            let mut n = old_count;
            while n > target_count && guard < 256 {
                guard += 1;
                let step = (rng.next_f32() * num_steps as f32) as usize;
                let step = step.min(num_steps - 1);
                if small[step] {
                    small[step] = false;
                    n -= 1;
                }
            }
        }

        // Map 1/3-octave decisions onto linear FFT bins
        let mut next_octave = -1.0_f32 / 3.0;
        let mut next_division = (2.0_f32.powf(next_octave) * bands as f32) as usize;
        let mut step = num_steps - 1;
        for band in (0..=bands).rev() {
            if band <= next_division && step > 0 {
                step -= 1;
                next_octave -= 1.0 / 3.0;
                next_division = (2.0_f32.powf(next_octave) * bands as f32) as usize;
            }
            decision[band] = small[step];
        }
    }

    #[inline]
    fn iui_mutate(source_delta: f32, target_delta: f32) -> f32 {
        if source_delta < 0.0 {
            -target_delta.abs()
        } else {
            target_delta.abs()
        }
    }

    #[inline]
    fn lc_mutate(source_delta: f32, target_delta: f32) -> f32 {
        if target_delta < 0.0 {
            -source_delta.abs()
        } else {
            source_delta.abs()
        }
    }

    #[inline]
    fn usi_mutate(source_delta: f32, target_delta: f32, omega: f32) -> f32 {
        source_delta + omega * (target_delta - source_delta)
    }

    #[inline]
    fn uui_mutate(source_delta: f32, target_delta: f32, omega: f32) -> f32 {
        let v = (source_delta + omega * (target_delta - source_delta)).abs();
        if source_delta < 0.0 { -v } else { v }
    }

    #[inline]
    fn usi_mutate_phase(source_delta: f32, target_delta: f32, omega: f32) -> f32 {
        // Shortest-arc circular phase-delta interpolation (prevents 180-deg jumps across +/-pi)
        wrap_phase(source_delta + omega * wrap_phase(target_delta - source_delta))
    }

    #[inline]
    fn uui_mutate_phase(source_delta: f32, target_delta: f32, omega: f32) -> f32 {
        let v = wrap_phase(source_delta + omega * wrap_phase(target_delta - source_delta)).abs();
        if source_delta < 0.0 { -v } else { v }
    }

    pub fn process_frame(
        &mut self,
        bins_re: &mut [[f32; BINS]; 2],
        bins_im: &mut [[f32; BINS]; 2],
        fft_size: usize,
        cfg: &MutateSettings,
    ) {
        let half = fft_size / 2;
        let omega = cfg.omega.clamp(0.0, 1.0);

        for ch in 0..2 {
            cart_to_polar(
                &bins_re[ch],
                &bins_im[ch],
                &mut self.src_mag[ch],
                &mut self.src_phase[ch],
                half,
            );
        }

        // Capture frozen target on rising edge of Freeze
        if cfg.freeze && !self.was_frozen {
            for ch in 0..2 {
                self.frozen_mag[ch][..=half].copy_from_slice(&self.src_mag[ch][..=half]);
                self.frozen_phase[ch][..=half].copy_from_slice(&self.src_phase[ch][..=half]);
            }
            self.has_frozen = true;
        }
        self.was_frozen = cfg.freeze;

        // Store current frame into history ring
        let write_idx = self.hist_write;
        for ch in 0..2 {
            self.hist_mag[write_idx][ch][..=half].copy_from_slice(&self.src_mag[ch][..=half]);
            self.hist_phase[write_idx][ch][..=half].copy_from_slice(&self.src_phase[ch][..=half]);
        }
        self.hist_write = (self.hist_write + 1) % TARGET_HISTORY_FRAMES;

        let delay_frames = cfg.delay_frames.clamp(1, TARGET_HISTORY_FRAMES - 1);
        let read_idx = (write_idx + TARGET_HISTORY_FRAMES - delay_frames) % TARGET_HISTORY_FRAMES;

        // Update 1/3-octave decision tables
        match cfg.kind {
            MutateType::Isim | MutateType::Lcm | MutateType::Iuim => {
                Self::pick_mutate_table(
                    &mut self.rng,
                    omega,
                    cfg.persist,
                    half,
                    &mut self.decision_a,
                    &mut self.small_a,
                );
            }
            MutateType::LcmIuim | MutateType::LcmUulm => {
                Self::pick_mutate_table(
                    &mut self.rng,
                    omega,
                    cfg.persist,
                    half,
                    &mut self.decision_a,
                    &mut self.small_a,
                );
                Self::pick_mutate_table(
                    &mut self.rng,
                    omega,
                    cfg.persist,
                    half,
                    &mut self.decision_b,
                    &mut self.small_b,
                );
            }
            MutateType::Usim | MutateType::Uuim => {}
        }

        self.harmonic_phase = (self.harmonic_phase + 0.09) % core::f32::consts::TAU;

        for ch in 0..2 {
            // Select target spectrum
            match cfg.source {
                MutateSource::SelfDelay => {
                    self.tgt_mag[..=half].copy_from_slice(&self.hist_mag[read_idx][ch][..=half]);
                    self.tgt_phase[..=half].copy_from_slice(&self.hist_phase[read_idx][ch][..=half]);
                }
                MutateSource::CrossLR => {
                    let other = 1 - ch;
                    self.tgt_mag[..=half].copy_from_slice(&self.src_mag[other][..=half]);
                    self.tgt_phase[..=half].copy_from_slice(&self.src_phase[other][..=half]);
                }
                MutateSource::FrozenCapture => {
                    if self.has_frozen {
                        self.tgt_mag[..=half].copy_from_slice(&self.frozen_mag[ch][..=half]);
                        self.tgt_phase[..=half].copy_from_slice(&self.frozen_phase[ch][..=half]);
                    } else {
                        self.tgt_mag[..=half].copy_from_slice(&self.hist_mag[read_idx][ch][..=half]);
                        self.tgt_phase[..=half]
                            .copy_from_slice(&self.hist_phase[read_idx][ch][..=half]);
                    }
                }
                MutateSource::HarmonicSynth => {
                    // Internal harmonic comb / overtone spectral target scaled to input RMS
                    let mut sum_mag = 0.0_f32;
                    for k in 0..=half {
                        sum_mag += self.src_mag[ch][k];
                    }
                    let avg = sum_mag / (half as f32 + 1.0);
                    for k in 0..=half {
                        let comb = ((k as f32 * 0.25 + self.harmonic_phase).sin() * 0.5 + 0.5).powi(3);
                        self.tgt_mag[k] = avg * 4.0 * comb;
                        self.tgt_phase[k] = wrap_phase(self.src_phase[ch][k] + self.harmonic_phase);
                    }
                }
            }

            // Exact SoundHack `MutateSpectrum` per-bin loop
            let mut max_src = 0.0_f32;
            for k in 0..=half {
                if self.src_mag[ch][k] > max_src {
                    max_src = self.src_mag[ch][k];
                }
            }
            let abs_floor = max_src * 0.05;

            for k in 0..=half {
                let (src_amp_d, tgt_amp_d) = if cfg.absolute {
                    self.mutant_j_mag[ch][k] = abs_floor;
                    (self.src_mag[ch][k] - abs_floor, self.tgt_mag[k] - abs_floor)
                } else {
                    (
                        self.src_mag[ch][k] - self.source_j_mag[ch][k],
                        self.tgt_mag[k] - self.target_j_mag[ch][k],
                    )
                };

                let src_ph_d = wrap_phase(self.src_phase[ch][k] - self.source_j_phase[ch][k]);
                let tgt_ph_d = wrap_phase(self.tgt_phase[k] - self.target_j_phase[ch][k]);

                let (mut_amp_d, mut_ph_d) = match cfg.kind {
                    MutateType::Isim => {
                        if self.decision_a[k] {
                            (tgt_amp_d, tgt_ph_d)
                        } else {
                            (src_amp_d, src_ph_d)
                        }
                    }
                    MutateType::Iuim => {
                        if self.decision_a[k] {
                            (
                                Self::iui_mutate(src_amp_d, tgt_amp_d),
                                Self::iui_mutate(src_ph_d, tgt_ph_d),
                            )
                        } else {
                            (src_amp_d, src_ph_d)
                        }
                    }
                    MutateType::Lcm => {
                        if self.decision_a[k] {
                            (
                                Self::lc_mutate(src_amp_d, tgt_amp_d),
                                Self::lc_mutate(src_ph_d, tgt_ph_d),
                            )
                        } else {
                            (src_amp_d, src_ph_d)
                        }
                    }
                    MutateType::Usim => (
                        Self::usi_mutate(src_amp_d, tgt_amp_d, omega),
                        Self::usi_mutate_phase(src_ph_d, tgt_ph_d, omega),
                    ),
                    MutateType::Uuim => (
                        Self::uui_mutate(src_amp_d, tgt_amp_d, omega),
                        Self::uui_mutate_phase(src_ph_d, tgt_ph_d, omega),
                    ),
                    MutateType::LcmIuim => {
                        let (mut a, mut p) = if self.decision_a[k] {
                            (
                                Self::lc_mutate(src_amp_d, tgt_amp_d),
                                Self::lc_mutate(src_ph_d, tgt_ph_d),
                            )
                        } else {
                            (src_amp_d, src_ph_d)
                        };
                        if self.decision_b[k] {
                            a = Self::iui_mutate(a, tgt_amp_d);
                            p = Self::iui_mutate(p, tgt_ph_d);
                        }
                        (a, p)
                    }
                    MutateType::LcmUulm => {
                        let (a, p) = if self.decision_a[k] {
                            (
                                Self::lc_mutate(src_amp_d, tgt_amp_d),
                                Self::lc_mutate(src_ph_d, tgt_ph_d),
                            )
                        } else {
                            (src_amp_d, src_ph_d)
                        };
                        (
                            Self::uui_mutate(a, tgt_amp_d, omega),
                            Self::uui_mutate_phase(p, tgt_ph_d, omega),
                        )
                    }
                };

                // Delta emphasis (exact Mutate.c formula, with clean decay when source & target go quiet)
                let bin_energy = self.src_mag[ch][k].max(self.tgt_mag[k]);
                let leak = if bin_energy < 1e-4 { 0.85 } else { 0.992 };
                let prev_m = self.mutant_j_mag[ch][k] * leak;
                let mut res_amp = if cfg.delta_emph >= 0.0 {
                    prev_m + (1.0 - cfg.delta_emph) * mut_amp_d
                } else {
                    (1.0 + cfg.delta_emph) * prev_m + mut_amp_d
                };
                if res_amp < 0.0 {
                    res_amp = 0.0;
                }
                // Soft cap against extreme feedback spikes in real-time use
                let cap = (self.src_mag[ch][k].max(self.tgt_mag[k]) * 4.0).max(1.0);
                if res_amp > cap {
                    res_amp = cap;
                }

                let res_ph = wrap_phase(self.mutant_j_phase[ch][k] + mut_ph_d);

                self.mutant_j_mag[ch][k] = res_amp;
                self.mutant_j_phase[ch][k] = res_ph;
                self.source_j_mag[ch][k] = self.src_mag[ch][k];
                self.source_j_phase[ch][k] = self.src_phase[ch][k];
                self.target_j_mag[ch][k] = self.tgt_mag[k];
                self.target_j_phase[ch][k] = self.tgt_phase[k];
            }

            polar_to_cart(
                &self.mutant_j_mag[ch],
                &self.mutant_j_phase[ch],
                &mut bins_re[ch],
                &mut bins_im[ch],
                half,
            );
        }
    }
}
