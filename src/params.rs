//! Parameter definitions for SoundHack 3000.
//!
//! All 7 original SoundHack processors are unified under one parameter set so
//! every control is DAW-automatable and state-persistent.

use truce::prelude::*;

pub const PROCESSOR_NAMES: [&str; 7] = [
    "PVOC",
    "MUTATE",
    "DYNAMICS",
    "EXTRACT",
    "BINAURAL",
    "CONVOLVE",
    "VARISPEED",
];

pub const PROCESSOR_SUBTITLES: [&str; 7] = [
    "Phase Vocoder",
    "Spectral Mutation",
    "Spectral Dynamics",
    "Spectral Extraction",
    "KEMAR Binaural",
    "Spectral Convolution",
    "Sinc Varispeed",
];

pub const FFT_SIZES: [usize; 4] = [256, 512, 1024, 2048];
pub const FFT_SIZE_NAMES: [&str; 4] = ["256", "512", "1024", "2048"];

pub const WINDOW_NAMES: [&str; 7] = [
    "Von Hann",
    "Hamming",
    "Kaiser",
    "Triangle",
    "Sinc",
    "Ramp",
    "Rectangle",
];

pub const MUTATE_TYPE_NAMES: [&str; 7] = [
    "USIM",
    "ISIM",
    "IUIM",
    "UUIM",
    "LCM",
    "LCM-IUIM",
    "LCM-UUIM",
];

pub const MUTATE_SOURCE_NAMES: [&str; 4] = [
    "Self-Delay",
    "Cross L/R",
    "Frozen",
    "Harmonic",
];

pub const DYNAMICS_MODE_NAMES: [&str; 3] = ["Gate", "Expand", "Compress"];

pub const ELEVATION_NAMES: [&str; 3] = ["Lowered", "Ear Level", "Elevated"];

pub const CONVOLVE_SOURCE_NAMES: [&str; 5] = [
    "Self-Conv",
    "Captured IR",
    "Metallic",
    "Noise Burst",
    "Harmonic",
];

pub const VARISPEED_QUALITY_NAMES: [&str; 3] = ["Fast", "Medium", "Best"];

#[derive(Params)]
pub struct Soundhack3000Params {
    // ── Global ──────────────────────────────────────────────────────────────
    #[param(name = "Processor", range = "discrete(0, 6)", default = 0)]
    pub processor: IntParam,

    #[param(name = "FFT Size", range = "discrete(0, 3)", default = 2)]
    pub fft_size: IntParam,

    #[param(name = "Window", range = "discrete(0, 6)", default = 0)]
    pub window: IntParam,

    #[param(name = "Freeze", default = false)]
    pub freeze: BoolParam,

    #[param(name = "Mix", range = "linear(0, 100)", default = 100.0, unit = "%", smooth = "exp(5)")]
    pub mix: FloatParam,

    #[param(name = "Output Gain", range = "linear(-24, 12)", default = 0.0, unit = "dB", smooth = "exp(5)")]
    pub output_gain: FloatParam,

    #[param(name = "Panic", default = false)]
    pub panic: BoolParam,

    // ── 0: Phase Vocoder (PhaseVocoder.c) ───────────────────────────────────
    #[param(name = "PVoc Pitch", range = "linear(-24, 24)", default = 0.0, unit = "st", smooth = "exp(10)")]
    pub pvoc_pitch: FloatParam,

    #[param(name = "PVoc Phase Lock", default = true)]
    pub pvoc_phase_lock: BoolParam,

    #[param(name = "PVoc Smear", range = "linear(0, 100)", default = 0.0, unit = "%", smooth = "exp(10)")]
    pub pvoc_smear: FloatParam,

    #[param(name = "PVoc Gate Ratio", range = "linear(0, 100)", default = 0.0, unit = "%", smooth = "exp(5)")]
    pub pvoc_gate_ratio: FloatParam,

    #[param(name = "PVoc Min Amp", range = "linear(-96, 0)", default = -96.0, unit = "dB", smooth = "exp(5)")]
    pub pvoc_min_amp: FloatParam,

    // ── 1: Spectral Mutation (Mutate.c) ─────────────────────────────────────
    #[param(name = "Mutate Type", range = "discrete(0, 6)", default = 0)]
    pub mut_type: IntParam,

    #[param(name = "Mutate Target", range = "discrete(0, 3)", default = 0)]
    pub mut_source: IntParam,

    #[param(name = "Mutate Omega", range = "linear(0, 100)", default = 50.0, unit = "%", smooth = "exp(10)")]
    pub mut_omega: FloatParam,

    #[param(name = "Mutate Persist", range = "linear(0, 100)", default = 50.0, unit = "%", smooth = "exp(5)")]
    pub mut_persist: FloatParam,

    #[param(name = "Mutate Delta Emph", range = "linear(-100, 100)", default = 0.0, unit = "%", smooth = "exp(5)")]
    pub mut_delta_emph: FloatParam,

    #[param(name = "Mutate Delay", range = "linear(20, 500)", default = 180.0, unit = "ms", smooth = "exp(15)")]
    pub mut_delay_ms: FloatParam,

    #[param(name = "Mutate Absolute", default = false)]
    pub mut_absolute: BoolParam,

    // ── 2: Spectral Dynamics (Dynamics.c) ───────────────────────────────────
    #[param(name = "Dyn Mode", range = "discrete(0, 2)", default = 0)]
    pub dyn_mode: IntParam,

    #[param(name = "Dyn Threshold", range = "linear(-60, 0)", default = -24.0, unit = "dB", smooth = "exp(5)")]
    pub dyn_thresh: FloatParam,

    #[param(name = "Dyn Factor", range = "linear(0, 4)", default = 0.1, smooth = "exp(5)")]
    pub dyn_factor: FloatParam,

    #[param(name = "Dyn Time", range = "linear(5, 500)", default = 50.0, unit = "ms", smooth = "exp(5)")]
    pub dyn_time_ms: FloatParam,

    #[param(name = "Dyn Low Freq", range = "log(20, 16000)", default = 20.0, unit = "Hz", smooth = "exp(5)")]
    pub dyn_low_hz: FloatParam,

    #[param(name = "Dyn High Freq", range = "log(100, 20000)", default = 20000.0, unit = "Hz", smooth = "exp(5)")]
    pub dyn_high_hz: FloatParam,

    #[param(name = "Dyn Below", default = true)]
    pub dyn_below: BoolParam,

    #[param(name = "Dyn Relative", default = true)]
    pub dyn_relative: BoolParam,

    #[param(name = "Dyn Average", default = false)]
    pub dyn_average: BoolParam,

    #[param(name = "Dyn 1/3 Oct Group", default = false)]
    pub dyn_group: BoolParam,

    // ── 3: Spectral Extraction (Extract.c) ──────────────────────────────────
    #[param(name = "Extract Balance", range = "linear(-100, 100)", default = 0.0, unit = "%", smooth = "exp(10)")]
    pub ext_balance: FloatParam,

    #[param(name = "Extract Frames", range = "discrete(4, 12)", default = 6)]
    pub ext_frames: IntParam,

    #[param(name = "Extract Steady Dev", range = "linear(1, 200)", default = 40.0, unit = "Hz", smooth = "exp(5)")]
    pub ext_stead_dev: FloatParam,

    #[param(name = "Extract Trans Dev", range = "linear(1, 200)", default = 25.0, unit = "Hz", smooth = "exp(5)")]
    pub ext_trans_dev: FloatParam,

    // ── 4: KEMAR Binaural (Binaural.c) ──────────────────────────────────────
    #[param(name = "Binaural Azimuth", range = "linear(0, 360)", default = 0.0, unit = "deg", smooth = "exp(15)")]
    pub bin_azimuth: FloatParam,

    #[param(name = "Binaural Elevation", range = "discrete(0, 2)", default = 1)]
    pub bin_elevation: IntParam,

    #[param(name = "Binaural Orbit", range = "linear(-2, 2)", default = 0.0, unit = "Hz", smooth = "exp(10)")]
    pub bin_orbit_hz: FloatParam,

    #[param(name = "Binaural Width", range = "linear(0, 100)", default = 100.0, unit = "%", smooth = "exp(5)")]
    pub bin_width: FloatParam,

    // ── 5: Spectral Convolution / Ring-Convolve (Convolve.c / RingModulate.c)
    #[param(name = "Convolve Source", range = "discrete(0, 4)", default = 0)]
    pub conv_source: IntParam,

    #[param(name = "Convolve RingMod", default = false)]
    pub conv_ring_mod: BoolParam,

    #[param(name = "Convolve Brighten", default = true)]
    pub conv_brighten: BoolParam,

    #[param(name = "Convolve Delay", range = "linear(10, 400)", default = 80.0, unit = "ms", smooth = "exp(15)")]
    pub conv_delay_ms: FloatParam,

    #[param(name = "Convolve Decay", range = "linear(0, 100)", default = 50.0, unit = "%", smooth = "exp(5)")]
    pub conv_decay: FloatParam,

    // ── 6: Windowed-Sinc Varispeed (SampleRateConvert.c) ────────────────────
    #[param(name = "Varispeed Pitch", range = "linear(-24, 24)", default = 0.0, unit = "st", smooth = "exp(10)")]
    pub vari_pitch: FloatParam,

    #[param(name = "Varispeed Quality", range = "discrete(0, 2)", default = 2)]
    pub vari_quality: IntParam,

    #[param(name = "Varispeed LFO Rate", range = "log(0.05, 12)", default = 0.5, unit = "Hz", smooth = "exp(5)")]
    pub vari_lfo_rate: FloatParam,

    #[param(name = "Varispeed LFO Depth", range = "linear(0, 12)", default = 0.0, unit = "st", smooth = "exp(10)")]
    pub vari_lfo_depth: FloatParam,

    #[param(name = "Varispeed Feedback", range = "linear(0, 90)", default = 0.0, unit = "%", smooth = "exp(10)")]
    pub vari_feedback: FloatParam,
}
