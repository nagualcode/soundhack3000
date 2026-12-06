//! KEMAR HRTF Binaural Spatializer ported from Tom Erbe's SoundHack (`Processing/Binaural.c`).
//!
//! Uses the exact 42 MIT KEMAR impulse responses extracted from `ImpulsesC.h`
//! (Elevated, Ear Level, Lowered) with authentic interaural time delays and
//! angular interpolation (`CopyImpulse` / `MixImpulse`).
//!
//! Real-time enhancements:
//! - Smooth dual-FIR crossfade when azimuth or elevation changes (zero clicks)
//! - Continuous orbit LFO (-2..+2 Hz)
//! - Zero-latency time-domain FIR convolution (192 taps, auto-vectorizable)

use super::kemar::*;

const FIR_LEN: usize = 192; // max 136 impulse + max 33 interaural delay < 192
const RING_LEN: usize = 256;
const RING_MASK: usize = RING_LEN - 1;

pub struct BinauralSettings {
    pub azimuth_deg: f32, // 0..360
    pub elevation: i32,   // 0=Lowered, 1=Ear Level, 2=Elevated
    pub orbit_hz: f32,    // -2..+2 Hz
    pub width: f32,       // 0..1
}

pub struct BinauralProcessor {
    // Mirrored ring buffer so `in_ring[pos..pos+FIR_LEN]` is always contiguous for SIMD FIR
    in_ring: [f32; RING_LEN * 2],
    write_pos: usize,

    // Active and previous FIR kernels for click-free crossfade on angle updates
    ir_l: [f32; FIR_LEN],
    ir_r: [f32; FIR_LEN],
    prev_ir_l: [f32; FIR_LEN],
    prev_ir_r: [f32; FIR_LEN],
    xfade: f32,
    xfade_step: f32,

    last_angle: f32,
    last_elev: i32,
    orbit_angle: f32,
    update_counter: usize,
    pub current_azimuth: f32,
}

impl Default for BinauralProcessor {
    fn default() -> Self {
        Self::new()
    }
}

impl BinauralProcessor {
    pub fn new() -> Self {
        let mut s = Self {
            in_ring: [0.0; RING_LEN * 2],
            write_pos: 0,
            ir_l: [0.0; FIR_LEN],
            ir_r: [0.0; FIR_LEN],
            prev_ir_l: [0.0; FIR_LEN],
            prev_ir_r: [0.0; FIR_LEN],
            xfade: 1.0,
            xfade_step: 1.0 / 32.0,
            last_angle: -999.0,
            last_elev: -1,
            orbit_angle: 0.0,
            update_counter: 0,
            current_azimuth: 0.0,
        };
        s.rebuild_ir(0.0, 1);
        s.prev_ir_l = s.ir_l;
        s.prev_ir_r = s.ir_r;
        s.xfade = 1.0;
        s
    }

    pub fn reset(&mut self) {
        self.in_ring.fill(0.0);
        self.write_pos = 0;
        self.orbit_angle = 0.0;
        self.update_counter = 0;
    }

    /// Mix two KEMAR impulses with their exact interaural delays (ported from `Binaural.c::MixImpulse`).
    fn mix_impulse(
        src_a: &[f32; KEMAR_LEN],
        src_b: &[f32; KEMAR_LEN],
        target: &mut [f32; FIR_LEN],
        percent_b: f32,
        delay_a: usize,
        delay_b: usize,
    ) {
        target.fill(0.0);
        let one_m = 1.0 - percent_b;
        for m in 0..KEMAR_LEN {
            let idx_a = m + delay_a;
            if idx_a < FIR_LEN {
                target[idx_a] += src_a[m] * one_m;
            }
            let idx_b = m + delay_b;
            if idx_b < FIR_LEN {
                target[idx_b] += src_b[m] * percent_b;
            }
        }
    }

    /// Map 30-degree sector (0..11) to left & right ear KEMAR table indices and delay indices
    /// matching `Binaural.c::NewImpulse`.
    fn sector_indices(sector: usize) -> ((usize, usize, usize, usize), (usize, usize, usize, usize)) {
        // Returns ((l_a, l_b, dl_a, dl_b), (r_a, r_b, dr_a, dr_b))
        match sector % 12 {
            0 => ((IDX_000, IDX_030, 0, 1), (IDX_360, IDX_330, 0, 11)),
            1 => ((IDX_030, IDX_060, 1, 2), (IDX_330, IDX_300, 11, 10)),
            2 => ((IDX_060, IDX_090, 2, 3), (IDX_300, IDX_270, 10, 9)),
            3 => ((IDX_090, IDX_120, 3, 4), (IDX_270, IDX_240, 9, 8)),
            4 => ((IDX_120, IDX_150, 4, 5), (IDX_240, IDX_210, 8, 7)),
            5 => ((IDX_150, IDX_180, 5, 6), (IDX_210, IDX_181, 7, 6)),
            6 => ((IDX_180, IDX_210, 6, 7), (IDX_181, IDX_150, 6, 5)),
            7 => ((IDX_210, IDX_240, 7, 8), (IDX_150, IDX_120, 5, 4)),
            8 => ((IDX_240, IDX_270, 8, 9), (IDX_120, IDX_090, 4, 3)),
            9 => ((IDX_270, IDX_300, 9, 10), (IDX_090, IDX_060, 3, 2)),
            10 => ((IDX_300, IDX_330, 10, 11), (IDX_060, IDX_030, 2, 1)),
            _ => ((IDX_330, IDX_000, 11, 0), (IDX_030, IDX_360, 1, 0)),
        }
    }

    fn rebuild_ir(&mut self, mut angle: f32, elev: i32) {
        angle = angle.rem_euclid(360.0);
        let sector = ((angle / 30.0).floor() as usize) % 12;
        let ratio = (angle - (sector as f32) * 30.0) / 30.0;

        let (table, delays) = match elev {
            0 => (&IMPULSES_LOWERED, &DELAY_LOWERED),
            2 => (&IMPULSES_ELEVATED, &DELAY_ELEVATED),
            _ => (&IMPULSES_EAR_LEVEL, &DELAY_EAR_LEVEL),
        };

        let ((la, lb, dla, dlb), (ra, rb, dra, drb)) = Self::sector_indices(sector);

        self.prev_ir_l = self.ir_l;
        self.prev_ir_r = self.ir_r;
        Self::mix_impulse(&table[la], &table[lb], &mut self.ir_l, ratio, delays[dla], delays[dlb]);
        Self::mix_impulse(&table[ra], &table[rb], &mut self.ir_r, ratio, delays[dra], delays[drb]);

        // Normalize gain to match dry level (~0.55 matches KEMAR RMS)
        const NORM: f32 = 0.55;
        for i in 0..FIR_LEN {
            self.ir_l[i] *= NORM;
            self.ir_r[i] *= NORM;
        }

        self.last_angle = angle;
        self.last_elev = elev;
        self.xfade = 0.0;
    }

    #[inline]
    pub fn process_sample(&mut self, in_l: f32, in_r: f32, sample_rate: f32, cfg: &BinauralSettings) -> (f32, f32) {
        // Advance orbit LFO
        if cfg.orbit_hz.abs() > 0.001 {
            self.orbit_angle = (self.orbit_angle + cfg.orbit_hz * 360.0 / sample_rate).rem_euclid(360.0);
        }
        let target_angle = (cfg.azimuth_deg + self.orbit_angle).rem_euclid(360.0);
        self.current_azimuth = target_angle;

        // Recompute HRTF kernel at control rate (every 32 samples) ONLY once the
        // previous 32-sample crossfade has finished (eliminates mid-xfade zipper crackle).
        self.update_counter += 1;
        if self.update_counter >= 32 && self.xfade >= 1.0 {
            self.update_counter = 0;
            let angle_diff = (target_angle - self.last_angle).abs();
            if angle_diff > 0.15 || cfg.elevation != self.last_elev {
                self.rebuild_ir(target_angle, cfg.elevation);
            }
        }

        // Write mono sample in reverse-time mirrored buffer so FIR dot product is contiguous
        let mono = 0.5 * (in_l + in_r);
        self.write_pos = self.write_pos.wrapping_sub(1) & RING_MASK;
        let wp = self.write_pos;
        self.in_ring[wp] = mono;
        self.in_ring[wp + RING_LEN] = mono;

        let src = &self.in_ring[wp..wp + FIR_LEN];
        let mut acc_l = 0.0_f32;
        let mut acc_r = 0.0_f32;

        if self.xfade >= 1.0 {
            let ir_l = &self.ir_l;
            let ir_r = &self.ir_r;
            for k in 0..FIR_LEN {
                let s = src[k];
                acc_l += s * ir_l[k];
                acc_r += s * ir_r[k];
            }
        } else {
            let mut prev_l = 0.0_f32;
            let mut prev_r = 0.0_f32;
            let ir_l = &self.ir_l;
            let ir_r = &self.ir_r;
            let pir_l = &self.prev_ir_l;
            let pir_r = &self.prev_ir_r;
            for k in 0..FIR_LEN {
                let s = src[k];
                acc_l += s * ir_l[k];
                acc_r += s * ir_r[k];
                prev_l += s * pir_l[k];
                prev_r += s * pir_r[k];
            }
            let t = self.xfade;
            acc_l = prev_l + t * (acc_l - prev_l);
            acc_r = prev_r + t * (acc_r - prev_r);
            self.xfade = (self.xfade + self.xfade_step).min(1.0);
        }

        // Width control blends stereo binaural output with centered mono
        let mid = 0.5 * (acc_l + acc_r);
        let side_l = acc_l - mid;
        let side_r = acc_r - mid;
        let w = cfg.width.clamp(0.0, 1.0);
        (mid + side_l * w, mid + side_r * w)
    }
}
