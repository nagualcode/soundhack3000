//! Quality-gate tests for SoundHack 3000 (see Jardim Sonoro `quality-gates.md`).

use crate::dsp::SoundHackEngine;
use crate::dsp::math::{SoundHackFft, WindowType, fill_window};
use crate::dsp::stft::StftProcessor;
use crate::params::Soundhack3000Params;
use crate::presets::{FACTORY_PRESETS, apply_preset};
use truce::prelude::*;
use truce_core::PluginRuntime;

fn make_sine_block(len: usize, freq: f32, sr: f32, phase0: f32) -> Vec<f32> {
    (0..len)
        .map(|i| 0.4 * (phase0 + core::f32::consts::TAU * freq * (i as f32) / sr).sin())
        .collect()
}

#[test]
fn info_and_buses_are_valid() {
    let info = <crate::Plugin as PluginRuntime>::info();
    assert!(!info.name.is_empty());
    let buses = <crate::Plugin as PluginRuntime>::bus_layouts();
    assert!(!buses.is_empty());

    let params = Soundhack3000Params::default();
    let infos = params.param_infos();
    assert!(infos.len() >= 40, "expected full SoundHack parameter surface, got {}", infos.len());
    for p in &infos {
        assert!(p.default_plain.is_finite(), "param {} default not finite", p.name);
    }
}

#[test]
fn state_round_trips_and_survives_garbage() {
    let p1 = <crate::Plugin as PluginExport>::create();
    apply_preset(p1.params(), &FACTORY_PRESETS[2]);
    let infos = p1.params().param_infos();
    let saved_norm: Vec<(u32, f64)> = infos
        .iter()
        .map(|i| (i.id, p1.params().get_normalized(i.id).unwrap_or(0.0)))
        .collect();

    let mut p2 = <crate::Plugin as PluginExport>::create();
    for &(id, v) in &saved_norm {
        p2.params().set_normalized(id, v);
    }
    assert_eq!(p2.params().processor.value(), FACTORY_PRESETS[2].processor as i64);
    assert!((p2.params().mut_omega.value() - FACTORY_PRESETS[2].mut_omega).abs() < 1e-2);

    // Must survive garbage bytes without panicking
    let garbage = [0xFFu8, 0x00, 0xDE, 0xAD, 0xBE, 0xEF, 0x13, 0x37];
    let _ = p2.load_state(&garbage);
}

#[test]
fn untouched_it_is_quiet() {
    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();
    let zeros = vec![0.0_f32; 512];
    let mut out_l = vec![0.0_f32; 512];
    let mut out_r = vec![0.0_f32; 512];

    for _ in 0..10 {
        engine.process_block(&zeros, &zeros, &mut out_l, &mut out_r, &params, None);
        for &s in out_l.iter().chain(out_r.iter()) {
            assert!(s.abs() < 1e-6, "expected silence, got {s}");
        }
    }
}

#[test]
fn panic_silences_everything_at_once() {
    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();
    apply_preset(&params, &FACTORY_PRESETS[14]);
    params.vari_feedback.set_value(85.0);

    let sig = make_sine_block(512, 220.0, 48000.0, 0.0);
    let mut out_l = vec![0.0_f32; 512];
    let mut out_r = vec![0.0_f32; 512];
    for _ in 0..8 {
        engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
    }

    // Trigger Panic -> immediate exact zero output
    params.panic.set_value(true);
    engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
    for &s in out_l.iter().chain(out_r.iter()) {
        assert_eq!(s, 0.0, "panic must silence immediately");
    }
}

#[test]
fn process_is_allocation_free() {
    #[cfg(feature = "rt-paranoid")]
    {
        assert!(truce::rt::is_active(), "run with --features rt-paranoid");
        truce::rt::set_check_dealloc(true);
    }

    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();
    let sig = make_sine_block(512, 330.0, 48000.0, 0.0);
    let mut out_l = vec![0.0_f32; 512];
    let mut out_r = vec![0.0_f32; 512];

    // Warm up outside RT section
    engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);

    let report = truce::rt::audit(|| {
        let _sec = truce::rt::RtSection::enter();
        for proc_idx in 0..7 {
            params.processor.set_value(proc_idx);
            engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
            engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
        }
    });
    assert_eq!(report.1, 0, "audio process must not allocate (saw {} allocs)", report.1);
}

#[cfg(feature = "rt-paranoid")]
#[test]
fn the_rt_checker_catches_an_allocation() {
    assert!(truce::rt::is_active(), "run with --features rt-paranoid");
    let report = truce::rt::audit(|| {
        let _sec = truce::rt::RtSection::enter();
        let v: Vec<u8> = vec![42u8; 1024];
        std::hint::black_box(&v);
    });
    assert!(
        report.1 > 0,
        "rt-paranoid checker must catch intentional allocation inside RtSection"
    );
}

#[test]
fn extreme_settings_stay_finite_and_bounded() {
    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();

    let sig = make_sine_block(512, 440.0, 48000.0, 0.0);
    let mut out_l = vec![0.0_f32; 512];
    let mut out_r = vec![0.0_f32; 512];

    for proc_idx in 0..7 {
        params.processor.set_value(proc_idx);
        params.mix.set_value(100.0);
        params.output_gain.set_value(12.0);
        params.pvoc_pitch.set_value(24.0);
        params.pvoc_smear.set_value(100.0);
        params.mut_omega.set_value(100.0);
        params.mut_delta_emph.set_value(-100.0);
        params.dyn_factor.set_value(4.0);
        params.vari_pitch.set_value(24.0);
        params.vari_feedback.set_value(90.0);
        engine.reset();

        for _ in 0..16 {
            engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
            for &s in out_l.iter().chain(out_r.iter()) {
                assert!(s.is_finite(), "non-finite sample in processor {proc_idx}");
                assert!(s.abs() <= 4.01, "unbounded sample {s} in processor {proc_idx}");
            }
        }
    }
}

#[test]
fn every_preset_parses_sounds_and_stays_bounded() {
    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();

    let sig_l = make_sine_block(512, 220.0, 48000.0, 0.0);
    let sig_r = make_sine_block(512, 330.0, 48000.0, 0.7);
    let mut out_l = vec![0.0_f32; 512];
    let mut out_r = vec![0.0_f32; 512];

    for preset in FACTORY_PRESETS {
        apply_preset(&params, preset);
        engine.reset();
        let mut energy = 0.0_f32;
        for _ in 0..20 {
            engine.process_block(&sig_l, &sig_r, &mut out_l, &mut out_r, &params, None);
            for &s in out_l.iter().chain(out_r.iter()) {
                assert!(s.is_finite(), "NaN in preset {}", preset.name);
                assert!(s.abs() <= 4.01, "unbounded sample in preset {}", preset.name);
                energy += s * s;
            }
        }
        assert!(energy > 1e-4, "preset {} produced silence!", preset.name);
    }
}

#[test]
fn silence_sleeps_and_wakes_on_audio() {
    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();
    let zeros = vec![0.0_f32; 512];
    let mut out_l = vec![0.0_f32; 512];
    let mut out_r = vec![0.0_f32; 512];

    for _ in 0..60 {
        engine.process_block(&zeros, &zeros, &mut out_l, &mut out_r, &params, None);
    }
    assert!(engine.is_sleeping(), "engine should sleep after >0.5s silence");

    let sig = make_sine_block(512, 440.0, 48000.0, 0.0);
    let mut energy = 0.0_f32;
    for _ in 0..10 {
        engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
        energy += out_l.iter().map(|x| x * x).sum::<f32>();
    }
    assert!(!engine.is_sleeping(), "engine must wake on audio");
    assert!(energy > 1.0, "engine must output audio after waking");
}

#[test]
fn stft_identity_is_transparent() {
    for &fft_size in &[256usize, 512, 1024, 2048] {
        for &win in &[WindowType::VonHann, WindowType::Hamming, WindowType::Kaiser] {
            let mut stft = StftProcessor::new(fft_size, win);
            let total = fft_size * 6;
            let input = make_sine_block(total, 440.0, 48000.0, 0.0);
            let mut output = vec![0.0_f32; total];
            for i in 0..total {
                let (l, _) = stft.process_sample(input[i], input[i], |_, _, _, _| {});
                output[i] = l;
            }
            let lat = stft.latency_samples();
            let mut err_sq = 0.0_f64;
            let mut sig_sq = 0.0_f64;
            for i in (lat + fft_size)..total {
                let diff = (output[i] - input[i - lat]) as f64;
                err_sq += diff * diff;
                sig_sq += (input[i - lat] as f64).powi(2);
            }
            let snr_db = 10.0 * (sig_sq / err_sq.max(1e-18)).log10();
            assert!(
                snr_db > 50.0,
                "STFT identity SNR too low ({snr_db:.1} dB) for N={fft_size} win={win:?}"
            );
        }
    }
}

#[test]
fn von_hann_preserves_soundhack_quirk() {
    let mut w = [0.0_f32; 256];
    fill_window(&mut w, 256, WindowType::VonHann);
    assert!((w[0] - 0.10).abs() < 1e-4, "expected 0.10 endpoint, got {}", w[0]);
    assert!((w[128] - 0.90).abs() < 2e-3, "expected ~0.90 center, got {}", w[128]);
}

#[test]
fn fft_round_trip_is_exact() {
    let fft = SoundHackFft::new();
    let n = 1024;
    let x = make_sine_block(n, 523.25, 48000.0, 0.3);
    let mut complex = vec![0.0_f32; n * 2];
    let mut re = vec![0.0_f32; n / 2 + 1];
    let mut im = vec![0.0_f32; n / 2 + 1];
    let mut y = vec![0.0_f32; n];
    fft.real_forward(&x, &mut complex, &mut re, &mut im, n);
    fft.real_inverse(&re, &im, &mut complex, &mut y, n);
    for i in 0..n {
        assert!((x[i] - y[i]).abs() < 1e-5, "FFT mismatch at {i}: {} vs {}", x[i], y[i]);
    }
}

#[test]
fn kemar_binaural_produces_interaural_differences() {
    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(48000.0);
    let params = Soundhack3000Params::default();
    params.processor.set_value(4);
    params.bin_azimuth.set_value(90.0);
    params.bin_elevation.set_value(1);
    params.bin_width.set_value(100.0);

    let sig = make_sine_block(2048, 800.0, 48000.0, 0.0);
    let mut out_l = vec![0.0_f32; 2048];
    let mut out_r = vec![0.0_f32; 2048];
    engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);

    let mut diff_energy = 0.0_f32;
    for i in 256..2048 {
        diff_energy += (out_l[i] - out_r[i]).powi(2);
    }
    assert!(diff_energy > 1.0, "KEMAR HRTF at 90 deg must produce clear L/R ITD/ILD");
}

#[test]
fn rhodes_chord_has_no_buffer_crackle() {
    let sr = 48000.0_f32;
    let total = 48000usize;
    let mut in_l = vec![0.0_f32; total];
    let mut in_r = vec![0.0_f32; total];
    let freqs = [220.0_f32, 277.18, 329.63, 440.0];
    for i in 0..total {
        let t = i as f32 / sr;
        let env = (t / 0.01).min(1.0) * (-t * 1.2).exp();
        let mut s = 0.0_f32;
        for &f in &freqs {
            s += (core::f32::consts::TAU * f * t).sin() * 0.15;
        }
        in_l[i] = s * env;
        in_r[i] = s * env;
    }

    let names = [
        "Glass Cathedral",
        "Spectral Mist Pad",
        "Polansky USIM Ghost",
        "Irregular LCM Swarm",
        "Percussion Skeleton",
        "Pure Pitched Mist",
        "Ring-Convolve Metal",
        "Self-Convolve Glass",
    ];

    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(sr);
    let params = Soundhack3000Params::default();
    let mut out_l = vec![0.0_f32; total];
    let mut out_r = vec![0.0_f32; total];

    for &name in &names {
        let preset = FACTORY_PRESETS.iter().find(|p| p.name == name).unwrap();
        apply_preset(&params, preset);
        engine.reset();
        let mut pos = 0;
        while pos < total {
            let end = (pos + 512).min(total);
            engine.process_block(
                &in_l[pos..end],
                &in_r[pos..end],
                &mut out_l[pos..end],
                &mut out_r[pos..end],
                &params,
                None,
            );
            pos = end;
        }
        let slice = &out_l[4096..];
        let rms = (slice.iter().map(|x| x * x).sum::<f32>() / slice.len() as f32).sqrt();
        let mut d2_sq = 0.0_f32;
        for i in 2..slice.len() {
            let d2 = slice[i] - 2.0 * slice[i - 1] + slice[i - 2];
            d2_sq += d2 * d2;
        }
        let d2_rms = (d2_sq / (slice.len() - 2) as f32).sqrt();
        let ratio_db = 20.0 * (d2_rms.max(1e-9) / rms.max(1e-9)).log10();
        assert!(
            ratio_db < -35.0,
            "preset {name} has excessive HF crackle ({ratio_db:+.1} dB)"
        );
    }
}

#[test]
fn variable_block_sizes_and_sample_rates_are_safe() {

    let rates = [44100.0_f32, 48000.0, 96000.0];
    let blocks = [32usize, 64, 127, 512, 1024, 2048];
    let params = Soundhack3000Params::default();
    let mut engine = SoundHackEngine::new();

    for &sr in &rates {
        engine.set_sample_rate(sr);
        for proc_idx in 0..7 {
            params.processor.set_value(proc_idx);
            engine.reset();
            for &blk in &blocks {
                let sig = make_sine_block(blk, 300.0, sr, 0.0);
                let mut out_l = vec![0.0_f32; blk];
                let mut out_r = vec![0.0_f32; blk];
                engine.process_block(&sig, &sig, &mut out_l, &mut out_r, &params, None);
                for &s in out_l.iter().chain(out_r.iter()) {
                    assert!(s.is_finite(), "non-finite at sr={sr} proc={proc_idx} blk={blk}");
                }
            }
        }
    }
}
