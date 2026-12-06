//! Unified SoundHack 3000 DSP engine combining all 7 classic SoundHack processors
//! with zero-allocation real-time execution, smooth mode crossfading, sleep-on-silence,
//! and lock-free UI telemetry.

pub mod binaural;
pub mod convolve;
pub mod dynamics;
pub mod extract;
pub mod kemar;
pub mod math;
pub mod mutate;
pub mod pvoc;
pub mod stft;
pub mod varispeed;

use std::sync::atomic::{AtomicU32, Ordering};
use truce::prelude::*;

use crate::params::{FFT_SIZES, Soundhack3000Params};
use binaural::{BinauralProcessor, BinauralSettings};
use convolve::{ConvolveSettings, ConvolveSource, SpectralConvolver};
use dynamics::{DynamicsMode, DynamicsSettings, SpectralDynamics};
use extract::{ExtractSettings, SpectralExtractor};
use math::{MAX_HALF_FFT, WindowType};
use mutate::{MutateSettings, MutateSource, MutateType, SpectralMutator};
use pvoc::{PhaseVocoder, PvocSettings};
use stft::StftProcessor;
use varispeed::{SincVarispeed, VarispeedSettings};

pub const SPECTRUM_BARS: usize = 64;

/// Lock-free atomic telemetry shared between the audio thread and the Bauhaus egui editor.
pub struct UiTelemetry {
    pub spectrum: [AtomicU32; SPECTRUM_BARS],
    pub in_rms: AtomicU32,
    pub out_rms: AtomicU32,
    pub live_azimuth: AtomicU32,
    pub live_varispeed: AtomicU32,
}

impl Default for UiTelemetry {
    fn default() -> Self {
        Self::new()
    }
}

impl UiTelemetry {
    pub fn new() -> Self {
        Self {
            spectrum: core::array::from_fn(|_| AtomicU32::new(0)),
            in_rms: AtomicU32::new(0),
            out_rms: AtomicU32::new(0),
            live_azimuth: AtomicU32::new(0),
            live_varispeed: AtomicU32::new(1.0_f32.to_bits()),
        }
    }

    #[inline]
    pub fn store_f32(slot: &AtomicU32, val: f32) {
        slot.store(val.to_bits(), Ordering::Relaxed);
    }

    #[inline]
    pub fn load_f32(slot: &AtomicU32) -> f32 {
        f32::from_bits(slot.load(Ordering::Relaxed))
    }

    /// Update 64 log-spaced spectrum bars (0..1) from current STFT complex bins.
    pub fn update_spectrum(&self, bins_re: &[f32; MAX_HALF_FFT + 1], bins_im: &[f32; MAX_HALF_FFT + 1], fft_size: usize) {
        let half = (fft_size / 2).max(1);
        let norm = 1.0 / (fft_size as f32 * 0.25);
        for bar in 0..SPECTRUM_BARS {
            // Log frequency mapping from bin 1..half
            let t0 = (bar as f32) / (SPECTRUM_BARS as f32);
            let t1 = ((bar + 1) as f32) / (SPECTRUM_BARS as f32);
            let b0 = ((half as f32).powf(t0) as usize).clamp(1, half);
            let b1 = ((half as f32).powf(t1) as usize).clamp(b0, half);
            let mut peak = 0.0_f32;
            for k in b0..=b1 {
                let m = (bins_re[k] * bins_re[k] + bins_im[k] * bins_im[k]).sqrt() * norm;
                if m > peak {
                    peak = m;
                }
            }
            let db = 20.0 * peak.max(1e-6).log10();
            let visual = ((db + 72.0) / 72.0).clamp(0.0, 1.0);
            let prev = Self::load_f32(&self.spectrum[bar]);
            let smoothed = if visual > prev {
                prev + 0.55 * (visual - prev)
            } else {
                prev * 0.86
            };
            Self::store_f32(&self.spectrum[bar], smoothed);
        }
    }
}

/// Complete SoundHack 3000 DSP state (heap-boxed once at creation so stack footprint
/// stays tiny on DAW/test threads; zero heap alloc in `process`).
pub struct SoundHackEngine {
    sample_rate: f32,
    stft: Box<StftProcessor>,
    pvoc: Box<PhaseVocoder>,
    mutate: Box<SpectralMutator>,
    dynamics: Box<SpectralDynamics>,
    extract: Box<SpectralExtractor>,
    binaural: Box<BinauralProcessor>,
    convolve: Box<SpectralConvolver>,
    varispeed: Box<SincVarispeed>,

    // Mode switching & panic state
    last_processor: i32,
    last_fft_size: usize,
    mode_fade: f32,
    last_panic: bool,

    // Sleep-on-silence state (performance.md #10)
    silent_samples: usize,
    sleeping: bool,

    // Dry delay line to align dry signal with STFT latency
    dry_ring: Box<[[f32; 4096]; 2]>,
    dry_write: usize,

    // UI telemetry meter accumulator
    in_acc: f32,
    out_acc: f32,
    meter_count: usize,
}

impl Default for SoundHackEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl SoundHackEngine {
    pub fn new() -> Self {
        Self {
            sample_rate: 48000.0,
            stft: Box::new(StftProcessor::new(1024, WindowType::VonHann)),
            pvoc: Box::new(PhaseVocoder::new()),
            mutate: Box::new(SpectralMutator::new()),
            dynamics: Box::new(SpectralDynamics::new()),
            extract: Box::new(SpectralExtractor::new()),
            binaural: Box::new(BinauralProcessor::new()),
            convolve: Box::new(SpectralConvolver::new()),
            varispeed: Box::new(SincVarispeed::new()),
            last_processor: 0,
            last_fft_size: 1024,
            mode_fade: 1.0,
            last_panic: false,
            silent_samples: 0,
            sleeping: false,
            dry_ring: vec![[0.0; 4096]; 2].into_boxed_slice().try_into().unwrap(),
            dry_write: 0,
            in_acc: 0.0,
            out_acc: 0.0,
            meter_count: 0,
        }
    }

    pub fn set_sample_rate(&mut self, sr: f32) {
        let clamped = sr.clamp(8000.0, 384000.0);
        if (clamped - self.sample_rate).abs() > 0.1 {
            self.sample_rate = clamped;
            self.reset();
        }
    }

    pub fn reset(&mut self) {
        self.stft.reset();
        self.pvoc.reset();
        self.mutate.reset();
        self.dynamics.reset();
        self.extract.reset();
        self.binaural.reset();
        self.convolve.reset();
        self.varispeed.reset();
        self.dry_ring[0].fill(0.0);
        self.dry_ring[1].fill(0.0);
        self.dry_write = 0;
        self.silent_samples = 0;
        self.sleeping = false;
        self.mode_fade = 1.0;
    }

    #[inline]
    pub fn is_sleeping(&self) -> bool {
        self.sleeping
    }

    #[inline]
    pub fn latency_samples(&self, processor: i32, fft_idx: i32) -> usize {
        if processor == 4 || processor == 6 {
            0
        } else {
            FFT_SIZES[(fft_idx as usize).min(FFT_SIZES.len() - 1)]
        }
    }

    /// Process a stereo audio buffer in-place. Zero heap allocations.
    pub fn process_block(
        &mut self,
        left_in: &[f32],
        right_in: &[f32],
        left_out: &mut [f32],
        right_out: &mut [f32],
        params: &Soundhack3000Params,
        telemetry: Option<&UiTelemetry>,
    ) {
        let n = left_in.len().min(left_out.len());
        if n == 0 {
            return;
        }

        // Handle Panic button (rising edge or held)
        let panic_now = params.panic.value();
        if panic_now {
            if !self.last_panic {
                self.reset();
            }
            self.last_panic = true;
            left_out[..n].fill(0.0);
            right_out[..n].fill(0.0);
            if let Some(t) = telemetry {
                UiTelemetry::store_f32(&t.out_rms, 0.0);
            }
            return;
        }
        self.last_panic = false;

        let proc_idx = (params.processor.value() as i32).clamp(0, 6);
        let fft_idx = (params.fft_size.value() as i32).clamp(0, 3) as usize;
        let fft_size = FFT_SIZES[fft_idx];
        let win_type = WindowType::from_index(params.window.value() as i32);
        let freeze = params.freeze.value();

        // Detect processor or FFT size switch -> brief click-free 10 ms fade-in
        if proc_idx != self.last_processor || (proc_idx != 4 && proc_idx != 6 && fft_size != self.last_fft_size) {
            self.last_processor = proc_idx;
            self.last_fft_size = fft_size;
            self.mode_fade = 0.0;
            self.sleeping = false;
            self.silent_samples = 0;
        }

        // Configure STFT if spectral processor
        let is_spectral = proc_idx != 4 && proc_idx != 6;
        if is_spectral {
            self.stft.configure(fft_size, win_type);
        }

        // Sleep-on-silence check: wake immediately if input > -110 dBFS or frozen
        let mut block_in_peak = 0.0_f32;
        for i in 0..n {
            let l = left_in[i].abs();
            let r = right_in[i].abs();
            if l > block_in_peak {
                block_in_peak = l;
            }
            if r > block_in_peak {
                block_in_peak = r;
            }
        }
        if block_in_peak > 3.16e-6 || freeze {
            self.sleeping = false;
            self.silent_samples = 0;
        }
        if self.sleeping {
            left_out[..n].fill(0.0);
            right_out[..n].fill(0.0);
            if let Some(t) = telemetry {
                UiTelemetry::store_f32(&t.in_rms, 0.0);
                UiTelemetry::store_f32(&t.out_rms, 0.0);
            }
            return;
        }

        // Snapshot block-level control parameters using .value() so block-rate reads
        // respond immediately without 512x smoother slowdown (mix & output_gain are
        // smoothed per-sample in the audio loop below).
        let sr = self.sample_rate;
        let hop_ms = ((fft_size / 4) as f32 / sr) * 1000.0;

        let pvoc_cfg = PvocSettings {
            pitch_st: params.pvoc_pitch.value(),
            phase_lock: params.pvoc_phase_lock.value(),
            smear: params.pvoc_smear.value() * 0.01,
            gate_ratio: params.pvoc_gate_ratio.value() * 0.01,
            min_amp: if params.pvoc_min_amp.value() <= -95.0 {
                0.0
            } else {
                db_to_linear(params.pvoc_min_amp.value()) * (fft_size as f32) * 0.25
            },
            freeze,
        };

        let mut_cfg = MutateSettings {
            kind: MutateType::from_index(params.mut_type.value() as i32),
            source: MutateSource::from_index(params.mut_source.value() as i32),
            omega: params.mut_omega.value() * 0.01,
            persist: params.mut_persist.value() * 0.01,
            delta_emph: params.mut_delta_emph.value() * 0.01,
            delay_frames: ((params.mut_delay_ms.value() / hop_ms.max(0.5)).round() as usize).max(1),
            absolute: params.mut_absolute.value(),
            freeze,
        };

        let dyn_cfg = DynamicsSettings {
            mode: DynamicsMode::from_index(params.dyn_mode.value() as i32),
            threshold_lin: db_to_linear(params.dyn_thresh.value()),
            factor: params.dyn_factor.value(),
            time_ms: params.dyn_time_ms.value(),
            low_hz: params.dyn_low_hz.value(),
            high_hz: params.dyn_high_hz.value(),
            below: params.dyn_below.value(),
            relative: params.dyn_relative.value(),
            average: params.dyn_average.value(),
            group: params.dyn_group.value(),
        };

        let ext_cfg = ExtractSettings {
            balance: params.ext_balance.value() * 0.01,
            frames: params.ext_frames.value() as usize,
            stead_dev_hz: params.ext_stead_dev.value(),
            trans_dev_hz: params.ext_trans_dev.value(),
        };

        let bin_cfg = BinauralSettings {
            azimuth_deg: params.bin_azimuth.value(),
            elevation: params.bin_elevation.value() as i32,
            orbit_hz: params.bin_orbit_hz.value(),
            width: params.bin_width.value() * 0.01,
        };

        let conv_cfg = ConvolveSettings {
            source: ConvolveSource::from_index(params.conv_source.value() as i32),
            ring_mod: params.conv_ring_mod.value(),
            brighten: params.conv_brighten.value(),
            delay_frames: ((params.conv_delay_ms.value() / hop_ms.max(0.5)).round() as usize).max(1),
            decay: params.conv_decay.value() * 0.01,
            freeze,
        };

        let mut vari_cfg = VarispeedSettings {
            pitch_st: params.vari_pitch.value(),
            quality: params.vari_quality.value() as i32,
            lfo_rate: params.vari_lfo_rate.value(),
            lfo_depth: params.vari_lfo_depth.value(),
            feedback: params.vari_feedback.value() * 0.01,
            freeze,
        };

        let dry_latency = if is_spectral { self.stft.latency_samples() } else { 0 };
        let fade_step = 1.0 / (sr * 0.010).max(32.0); // 10 ms smooth mode crossfade

        let mut block_out_peak = 0.0_f32;
        let mut last_gain_db = f32::NAN;
        let mut out_gain = 1.0_f32;

        for i in 0..n {
            let mix = params.mix.read() * 0.01;
            let gain_db = params.output_gain.read();
            if (gain_db - last_gain_db).abs() > 1e-4 {
                out_gain = db_to_linear(gain_db);
                last_gain_db = gain_db;
            }
            let in_l = left_in[i];
            let in_r = right_in[i];

            // Store dry into latency-compensated ring
            self.dry_ring[0][self.dry_write] = in_l;
            self.dry_ring[1][self.dry_write] = in_r;
            let dry_read = self.dry_write.wrapping_sub(dry_latency) & 4095;
            let dry_l = self.dry_ring[0][dry_read];
            let dry_r = self.dry_ring[1][dry_read];
            self.dry_write = (self.dry_write + 1) & 4095;

            let (wet_l, wet_r) = match proc_idx {
                4 => self.binaural.process_sample(in_l, in_r, sr, &bin_cfg),
                6 => {
                    // Per-sample smoothed pitch & feedback eliminates zipper noise during automation
                    vari_cfg.pitch_st = params.vari_pitch.read();
                    vari_cfg.feedback = params.vari_feedback.read() * 0.01;
                    self.varispeed.process_sample(in_l, in_r, sr, &vari_cfg)
                }
                _ => {
                    let pvoc = &mut self.pvoc;
                    let mutate = &mut self.mutate;
                    let dynamics = &mut self.dynamics;
                    let extract = &mut self.extract;
                    let convolve = &mut self.convolve;
                    self.stft.process_sample(in_l, in_r, |re, im, n_fft, hop| {
                        match proc_idx {
                            0 => pvoc.process_frame(re, im, n_fft, hop, &pvoc_cfg),
                            1 => mutate.process_frame(re, im, n_fft, &mut_cfg),
                            2 => dynamics.process_frame(re, im, n_fft, hop, sr, &dyn_cfg),
                            3 => extract.process_frame(re, im, n_fft, hop, sr, &ext_cfg),
                            5 => convolve.process_frame(re, im, n_fft, &conv_cfg),
                            _ => {}
                        }
                        if let Some(t) = telemetry {
                            t.update_spectrum(&re[0], &im[0], n_fft);
                        }
                    })
                }
            };

            let mf = self.mode_fade;
            if mf < 1.0 {
                self.mode_fade = (mf + fade_step).min(1.0);
            }

            // Mix dry/wet + soft safety clip at +/- 4.0 (+12 dBFS) so output always stays bounded
            let mut y_l = (dry_l * (1.0 - mix) + wet_l * mix * mf) * out_gain;
            let mut y_r = (dry_r * (1.0 - mix) + wet_r * mix * mf) * out_gain;

            if !y_l.is_finite() {
                y_l = 0.0;
            }
            if !y_r.is_finite() {
                y_r = 0.0;
            }
            y_l = y_l.clamp(-4.0, 4.0);
            y_r = y_r.clamp(-4.0, 4.0);

            left_out[i] = y_l;
            right_out[i] = y_r;

            let p = y_l.abs().max(y_r.abs());
            if p > block_out_peak {
                block_out_peak = p;
            }

            self.in_acc += in_l * in_l + in_r * in_r;
            self.out_acc += y_l * y_l + y_r * y_r;
            self.meter_count += 1;
        }

        // Update telemetry at ~30 Hz
        if let Some(t) = telemetry {
            if self.meter_count >= 1024 {
                let inv = 0.5 / (self.meter_count as f32);
                let in_r = (self.in_acc * inv).sqrt();
                let out_r = (self.out_acc * inv).sqrt();
                UiTelemetry::store_f32(&t.in_rms, in_r);
                UiTelemetry::store_f32(&t.out_rms, out_r);
                UiTelemetry::store_f32(&t.live_azimuth, self.binaural.current_azimuth);
                UiTelemetry::store_f32(&t.live_varispeed, self.varispeed.last_rate);
                self.in_acc = 0.0;
                self.out_acc = 0.0;
                self.meter_count = 0;
            }
        }

        // Sleep-on-silence transition (~0.5 s below -110 dBFS)
        if block_in_peak <= 3.16e-6 && block_out_peak <= 3.16e-6 && !freeze {
            self.silent_samples += n;
            if self.silent_samples >= (sr * 0.5) as usize {
                self.sleeping = true;
            }
        } else {
            self.silent_samples = 0;
        }
    }
}
