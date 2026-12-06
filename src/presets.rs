//! Factory presets for SoundHack 3000 (spanning all 7 classic SoundHack processors).
//!
//! Each preset can be applied directly inside the plugin GUI or exported as `.preset`
//! TOML files in `presets/<Category>/` for DAW preset browsers.

use crate::params::Soundhack3000Params;

#[derive(Clone, Copy, Debug)]
pub struct FactoryPreset {
    pub name: &'static str,
    pub category: &'static str,
    pub comment: &'static str,
    pub processor: i32,
    pub fft_size: i32,
    pub window: i32,
    pub freeze: bool,
    pub mix: f32,
    pub output_gain: f32,
    // PVOC
    pub pvoc_pitch: f32,
    pub pvoc_phase_lock: bool,
    pub pvoc_smear: f32,
    pub pvoc_gate_ratio: f32,
    pub pvoc_min_amp: f32,
    // MUTATE
    pub mut_type: i32,
    pub mut_source: i32,
    pub mut_omega: f32,
    pub mut_persist: f32,
    pub mut_delta_emph: f32,
    pub mut_delay_ms: f32,
    pub mut_absolute: bool,
    // DYNAMICS
    pub dyn_mode: i32,
    pub dyn_thresh: f32,
    pub dyn_factor: f32,
    pub dyn_time_ms: f32,
    pub dyn_low_hz: f32,
    pub dyn_high_hz: f32,
    pub dyn_below: bool,
    pub dyn_relative: bool,
    pub dyn_average: bool,
    pub dyn_group: bool,
    // EXTRACT
    pub ext_balance: f32,
    pub ext_frames: i32,
    pub ext_stead_dev: f32,
    pub ext_trans_dev: f32,
    // BINAURAL
    pub bin_azimuth: f32,
    pub bin_elevation: i32,
    pub bin_orbit_hz: f32,
    pub bin_width: f32,
    // CONVOLVE
    pub conv_source: i32,
    pub conv_ring_mod: bool,
    pub conv_brighten: bool,
    pub conv_delay_ms: f32,
    pub conv_decay: f32,
    // VARISPEED
    pub vari_pitch: f32,
    pub vari_quality: i32,
    pub vari_lfo_rate: f32,
    pub vari_lfo_depth: f32,
    pub vari_feedback: f32,
}

const BASE: FactoryPreset = FactoryPreset {
    name: "Init",
    category: "Phase Vocoder",
    comment: "Default SoundHack 3000 state",
    processor: 0,
    fft_size: 2,
    window: 0,
    freeze: false,
    mix: 100.0,
    output_gain: 0.0,
    pvoc_pitch: 0.0,
    pvoc_phase_lock: true,
    pvoc_smear: 0.0,
    pvoc_gate_ratio: 0.0,
    pvoc_min_amp: -96.0,
    mut_type: 0,
    mut_source: 0,
    mut_omega: 50.0,
    mut_persist: 50.0,
    mut_delta_emph: 0.0,
    mut_delay_ms: 180.0,
    mut_absolute: false,
    dyn_mode: 0,
    dyn_thresh: -24.0,
    dyn_factor: 0.1,
    dyn_time_ms: 50.0,
    dyn_low_hz: 20.0,
    dyn_high_hz: 20000.0,
    dyn_below: true,
    dyn_relative: true,
    dyn_average: false,
    dyn_group: false,
    ext_balance: 0.0,
    ext_frames: 6,
    ext_stead_dev: 40.0,
    ext_trans_dev: 25.0,
    bin_azimuth: 0.0,
    bin_elevation: 1,
    bin_orbit_hz: 0.0,
    bin_width: 100.0,
    conv_source: 0,
    conv_ring_mod: false,
    conv_brighten: true,
    conv_delay_ms: 80.0,
    conv_decay: 50.0,
    vari_pitch: 0.0,
    vari_quality: 2,
    vari_lfo_rate: 0.5,
    vari_lfo_depth: 0.0,
    vari_feedback: 0.0,
};

pub const FACTORY_PRESETS: &[FactoryPreset] = &[
    FactoryPreset {
        name: "Glass Cathedral",
        category: "Phase Vocoder",
        comment: "Octave-up phase-locked vocoder with spectral smear (2048 Von Hann)",
        processor: 0,
        fft_size: 3,
        window: 0,
        mix: 75.0,
        pvoc_pitch: 12.0,
        pvoc_phase_lock: true,
        pvoc_smear: 58.0,
        pvoc_gate_ratio: 6.0,
        ..BASE
    },
    FactoryPreset {
        name: "Spectral Mist Pad",
        category: "Phase Vocoder",
        comment: "Heavy spectral smear with Kaiser windowing and gentle spectral gating",
        processor: 0,
        fft_size: 3,
        window: 2,
        mix: 100.0,
        pvoc_pitch: -5.0,
        pvoc_phase_lock: true,
        pvoc_smear: 84.0,
        pvoc_gate_ratio: 15.0,
        ..BASE
    },
    FactoryPreset {
        name: "Polansky USIM Ghost",
        category: "Mutation",
        comment: "Uniform signed interval mutation against a 220 ms self-delayed copy",
        processor: 1,
        fft_size: 2,
        window: 0,
        mix: 90.0,
        mut_type: 0,
        mut_source: 0,
        mut_omega: 62.0,
        mut_persist: 70.0,
        mut_delta_emph: 22.0,
        mut_delay_ms: 220.0,
        ..BASE
    },
    FactoryPreset {
        name: "Irregular LCM Swarm",
        category: "Mutation",
        comment: "Linear contour + irregular unsigned interval cross-channel mutation",
        processor: 1,
        fft_size: 2,
        window: 1,
        mix: 100.0,
        mut_type: 5,
        mut_source: 1,
        mut_omega: 52.0,
        mut_persist: 35.0,
        mut_delta_emph: -18.0,
        ..BASE
    },
    FactoryPreset {
        name: "Harmonic Chimera",
        category: "Mutation",
        comment: "UUIM mutation sculpted by the internal harmonic overtone spectrum",
        processor: 1,
        fft_size: 2,
        window: 2,
        mix: 85.0,
        mut_type: 3,
        mut_source: 3,
        mut_omega: 58.0,
        mut_persist: 60.0,
        ..BASE
    },
    FactoryPreset {
        name: "Spectral Gate Shimmer",
        category: "Dynamics",
        comment: "Per-bin relative spectral gate isolating only the loudest partials",
        processor: 2,
        fft_size: 2,
        window: 0,
        mix: 100.0,
        dyn_mode: 0,
        dyn_thresh: -20.0,
        dyn_factor: 0.02,
        dyn_time_ms: 40.0,
        dyn_below: true,
        dyn_relative: true,
        ..BASE
    },
    FactoryPreset {
        name: "Inverse Spectral Duck",
        category: "Dynamics",
        comment: "Ducks dominant partials above threshold, revealing hidden spectral noise",
        processor: 2,
        fft_size: 2,
        window: 1,
        mix: 100.0,
        output_gain: 4.0,
        dyn_mode: 0,
        dyn_thresh: -18.0,
        dyn_factor: 0.05,
        dyn_time_ms: 65.0,
        dyn_below: false,
        dyn_relative: true,
        dyn_average: true,
        dyn_group: true,
        ..BASE
    },
    FactoryPreset {
        name: "Third-Octave Expander",
        category: "Dynamics",
        comment: "Spectral expander grouped into 1/3-octave critical bands",
        processor: 2,
        fft_size: 2,
        window: 0,
        mix: 100.0,
        dyn_mode: 1,
        dyn_thresh: -26.0,
        dyn_factor: 2.1,
        dyn_time_ms: 35.0,
        dyn_below: true,
        dyn_relative: true,
        dyn_group: true,
        ..BASE
    },
    FactoryPreset {
        name: "Pure Pitched Mist",
        category: "Extraction",
        comment: "Isolates steady-state tonal partials and strips percussive transients",
        processor: 3,
        fft_size: 2,
        window: 0,
        mix: 100.0,
        ext_balance: -100.0,
        ext_frames: 8,
        ext_stead_dev: 35.0,
        ext_trans_dev: 25.0,
        ..BASE
    },
    FactoryPreset {
        name: "Percussion Skeleton",
        category: "Extraction",
        comment: "Extracts only high-deviation transient attacks and breath noise",
        processor: 3,
        fft_size: 1,
        window: 1,
        mix: 100.0,
        ext_balance: 100.0,
        ext_frames: 5,
        ext_stead_dev: 40.0,
        ext_trans_dev: 18.0,
        ..BASE
    },
    FactoryPreset {
        name: "KEMAR Orbit 360",
        category: "Binaural",
        comment: "Continuous ear-level KEMAR HRTF binaural rotation around the listener",
        processor: 4,
        mix: 100.0,
        bin_azimuth: 0.0,
        bin_elevation: 1,
        bin_orbit_hz: 0.25,
        bin_width: 100.0,
        ..BASE
    },
    FactoryPreset {
        name: "Elevated Over-Head",
        category: "Binaural",
        comment: "Elevated KEMAR HRTF (+40 deg) with slow counter-clockwise drift",
        processor: 4,
        mix: 100.0,
        bin_azimuth: 135.0,
        bin_elevation: 2,
        bin_orbit_hz: -0.12,
        bin_width: 100.0,
        ..BASE
    },
    FactoryPreset {
        name: "Self-Convolve Glass",
        category: "Convolution",
        comment: "Convolves incoming audio with its own delayed spectral frame + BrightenFFT",
        processor: 5,
        fft_size: 2,
        window: 0,
        mix: 80.0,
        conv_source: 0,
        conv_ring_mod: false,
        conv_brighten: true,
        conv_delay_ms: 140.0,
        conv_decay: 65.0,
        ..BASE
    },
    FactoryPreset {
        name: "Ring-Convolve Metal",
        category: "Convolution",
        comment: "SoundHack spectral ring-modulation through a sharp metallic comb IR",
        processor: 5,
        fft_size: 2,
        window: 1,
        mix: 85.0,
        conv_source: 2,
        conv_ring_mod: true,
        conv_brighten: true,
        conv_delay_ms: 95.0,
        conv_decay: 75.0,
        ..BASE
    },
    FactoryPreset {
        name: "Tape Spiral Down",
        category: "Varispeed",
        comment: "Windowed-sinc fifth-down varispeed with gentle tape wobble and feedback",
        processor: 6,
        mix: 75.0,
        vari_pitch: -7.0,
        vari_quality: 2,
        vari_lfo_rate: 0.35,
        vari_lfo_depth: 0.8,
        vari_feedback: 42.0,
        ..BASE
    },
    FactoryPreset {
        name: "Flutter Octave Up",
        category: "Varispeed",
        comment: "Classic electroacoustic octave-up varispeed shimmer with tape flutter",
        processor: 6,
        mix: 65.0,
        vari_pitch: 12.0,
        vari_quality: 1,
        vari_lfo_rate: 3.2,
        vari_lfo_depth: 0.35,
        vari_feedback: 28.0,
        ..BASE
    },
];

/// Apply a factory preset directly to `Soundhack3000Params`.
pub fn apply_preset(params: &Soundhack3000Params, p: &FactoryPreset) {
    params.processor.set_value(p.processor as i64);
    params.fft_size.set_value(p.fft_size as i64);
    params.window.set_value(p.window as i64);
    params.freeze.set_value(p.freeze);
    params.mix.set_value(p.mix as f64);
    params.output_gain.set_value(p.output_gain as f64);
    params.panic.set_value(false);

    params.pvoc_pitch.set_value(p.pvoc_pitch as f64);
    params.pvoc_phase_lock.set_value(p.pvoc_phase_lock);
    params.pvoc_smear.set_value(p.pvoc_smear as f64);
    params.pvoc_gate_ratio.set_value(p.pvoc_gate_ratio as f64);
    params.pvoc_min_amp.set_value(p.pvoc_min_amp as f64);

    params.mut_type.set_value(p.mut_type as i64);
    params.mut_source.set_value(p.mut_source as i64);
    params.mut_omega.set_value(p.mut_omega as f64);
    params.mut_persist.set_value(p.mut_persist as f64);
    params.mut_delta_emph.set_value(p.mut_delta_emph as f64);
    params.mut_delay_ms.set_value(p.mut_delay_ms as f64);
    params.mut_absolute.set_value(p.mut_absolute);

    params.dyn_mode.set_value(p.dyn_mode as i64);
    params.dyn_thresh.set_value(p.dyn_thresh as f64);
    params.dyn_factor.set_value(p.dyn_factor as f64);
    params.dyn_time_ms.set_value(p.dyn_time_ms as f64);
    params.dyn_low_hz.set_value(p.dyn_low_hz as f64);
    params.dyn_high_hz.set_value(p.dyn_high_hz as f64);
    params.dyn_below.set_value(p.dyn_below);
    params.dyn_relative.set_value(p.dyn_relative);
    params.dyn_average.set_value(p.dyn_average);
    params.dyn_group.set_value(p.dyn_group);

    params.ext_balance.set_value(p.ext_balance as f64);
    params.ext_frames.set_value(p.ext_frames as i64);
    params.ext_stead_dev.set_value(p.ext_stead_dev as f64);
    params.ext_trans_dev.set_value(p.ext_trans_dev as f64);

    params.bin_azimuth.set_value(p.bin_azimuth as f64);
    params.bin_elevation.set_value(p.bin_elevation as i64);
    params.bin_orbit_hz.set_value(p.bin_orbit_hz as f64);
    params.bin_width.set_value(p.bin_width as f64);

    params.conv_source.set_value(p.conv_source as i64);
    params.conv_ring_mod.set_value(p.conv_ring_mod);
    params.conv_brighten.set_value(p.conv_brighten);
    params.conv_delay_ms.set_value(p.conv_delay_ms as f64);
    params.conv_decay.set_value(p.conv_decay as f64);

    params.vari_pitch.set_value(p.vari_pitch as f64);
    params.vari_quality.set_value(p.vari_quality as i64);
    params.vari_lfo_rate.set_value(p.vari_lfo_rate as f64);
    params.vari_lfo_depth.set_value(p.vari_lfo_depth as f64);
    params.vari_feedback.set_value(p.vari_feedback as f64);
}
