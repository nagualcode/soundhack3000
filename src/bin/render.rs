//! Offline renderer, audio analyzer, and CPU benchmark for SoundHack 3000.
//!
//! Usage:
//!   soundhack3000-render --bench                    # Benchmark all 7 processors + sleep
//!   soundhack3000-render --export-presets           # Write presets/<Category>/*.preset TOML files
//!   soundhack3000-render <out.wav> <preset|default> [seconds] [sample_rate]

use std::fs;
use std::path::Path;
use std::time::Instant;

use soundhack3000::dsp::SoundHackEngine;
use soundhack3000::params::{PROCESSOR_NAMES, Soundhack3000Params};
use soundhack3000::presets::{FACTORY_PRESETS, apply_preset};

fn make_test_signal(num_samples: usize, sr: f32) -> (Vec<f32>, Vec<f32>) {
    // Rich electroacoustic test signal: harmonic chord + percussive clicks + filtered noise
    let mut l = vec![0.0_f32; num_samples];
    let mut r = vec![0.0_f32; num_samples];
    let mut rng = 0x1234_5678_u32;
    let freqs = [110.0_f32, 164.81, 220.0, 277.18, 329.63, 440.0, 659.25];
    for i in 0..num_samples {
        let t = i as f32 / sr;
        let mut s_l = 0.0_f32;
        let mut s_r = 0.0_f32;
        for (idx, &f) in freqs.iter().enumerate() {
            let ph = core::f32::consts::TAU * f * t;
            let amp = 0.07 / (1.0 + idx as f32 * 0.2);
            s_l += ph.sin() * amp;
            s_r += (ph + 0.35 * idx as f32).sin() * amp;
        }
        // Periodic percussive impulse every 0.25 s
        let beat_phase = (t % 0.25) * sr;
        let env = (-beat_phase / (sr * 0.006)).exp();
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        let noise = ((rng >> 8) as f32 / 16_777_216.0) * 2.0 - 1.0;
        let transient = noise * env * 0.25;
        l[i] = (s_l + transient).clamp(-0.95, 0.95);
        r[i] = (s_r + transient * 0.85).clamp(-0.95, 0.95);
    }
    (l, r)
}

fn write_wav_16(path: &Path, l: &[f32], r: &[f32], sr: u32) {
    let n = l.len().min(r.len());
    let data_bytes = (n * 4) as u32;
    let mut out = Vec::with_capacity(44 + data_bytes as usize);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&2u16.to_le_bytes()); // stereo
    out.extend_from_slice(&sr.to_le_bytes());
    out.extend_from_slice(&(sr * 4).to_le_bytes());
    out.extend_from_slice(&4u16.to_le_bytes());
    out.extend_from_slice(&16u16.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_bytes.to_le_bytes());
    for i in 0..n {
        let sl = (l[i].clamp(-1.0, 1.0) * 32767.0) as i16;
        let sr_s = (r[i].clamp(-1.0, 1.0) * 32767.0) as i16;
        out.extend_from_slice(&sl.to_le_bytes());
        out.extend_from_slice(&sr_s.to_le_bytes());
    }
    fs::write(path, out).expect("failed to write wav");
}

fn run_bench() {
    let sr = 48000.0_f32;
    let seconds = 10.0_f32;
    let total = (sr * seconds) as usize;
    let block = 512usize;
    let (in_l, in_r) = make_test_signal(total, sr);
    let mut out_l = vec![0.0_f32; total];
    let mut out_r = vec![0.0_f32; total];

    println!("SoundHack 3000 CPU Benchmark ({seconds:.0}s stereo @ {sr:.0} Hz, block {block})");
    println!("{:<12} {:>10} {:>10} {:>10} {:>10} {:>10}", "Processor", "Time(ms)", "xRealtime", "CPU(%)", "RMS(dB)", "Peak(dB)");
    println!("{}", "-".repeat(68));

    let mut engine = SoundHackEngine::new();
    let params = Soundhack3000Params::default();

    for proc_idx in 0..7 {
        // Pick first factory preset for this processor
        if let Some(p) = FACTORY_PRESETS.iter().find(|p| p.processor == proc_idx) {
            apply_preset(&params, p);
        } else {
            params.processor.set_value(proc_idx as i64);
        }
        engine.set_sample_rate(sr);
        engine.reset();

        let t0 = Instant::now();
        let mut pos = 0;
        while pos < total {
            let end = (pos + block).min(total);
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
        let elapsed = t0.elapsed().as_secs_f64();
        let xrt = (seconds as f64) / elapsed;
        let cpu = 100.0 / xrt;

        let mut sum_sq = 0.0_f64;
        let mut peak = 0.0_f32;
        for i in 0..total {
            sum_sq += (out_l[i] as f64).powi(2) + (out_r[i] as f64).powi(2);
            peak = peak.max(out_l[i].abs()).max(out_r[i].abs());
        }
        let rms = (sum_sq / (2.0 * total as f64)).sqrt() as f32;
        let rms_db = 20.0 * rms.max(1e-7).log10();
        let peak_db = 20.0 * peak.max(1e-7).log10();

        println!(
            "{:<12} {:>10.2} {:>9.1}x {:>9.2}% {:>9.1} {:>9.1}",
            PROCESSOR_NAMES[proc_idx as usize],
            elapsed * 1000.0,
            xrt,
            cpu,
            rms_db,
            peak_db
        );
    }

    // Silence / sleep-on-idle benchmark
    let zeros = vec![0.0_f32; total];
    params.processor.set_value(0);
    params.freeze.set_value(false);
    engine.reset();
    let t0 = Instant::now();
    let mut pos = 0;
    while pos < total {
        let end = (pos + block).min(total);
        engine.process_block(
            &zeros[pos..end],
            &zeros[pos..end],
            &mut out_l[pos..end],
            &mut out_r[pos..end],
            &params,
            None,
        );
        pos = end;
    }
    let elapsed = t0.elapsed().as_secs_f64();
    let xrt = (seconds as f64) / elapsed;
    println!(
        "{:<12} {:>10.2} {:>9.1}x {:>9.2}%   sleeping={}",
        "IDLE/SLEEP",
        elapsed * 1000.0,
        xrt,
        100.0 / xrt,
        engine.is_sleeping()
    );
}

fn export_presets() {
    for (idx, p) in FACTORY_PRESETS.iter().enumerate() {
        let dir = Path::new("presets").join(p.category);
        fs::create_dir_all(&dir).expect("mkdir presets");
        let file_name = format!("{}.preset", p.name);
        let uuid = format!("50AD4A00-3000-4000-8000-{:012X}", idx + 1);
        let b = |v: bool| if v { 1 } else { 0 };
        let toml = format!(
            concat!(
                "uuid = \"{uuid}\"\n",
                "name = \"{name}\"\n",
                "category = \"{cat}\"\n",
                "author = \"Jardim Sonoro\"\n",
                "comment = \"{comment}\"\n\n",
                "[params]\n",
                "processor = {processor}\n",
                "fft_size = {fft_size}\n",
                "window = {window}\n",
                "freeze = {freeze}\n",
                "mix = {mix:.4}\n",
                "output_gain = {output_gain:.4}\n",
                "panic = 0\n",
                "pvoc_pitch = {pvoc_pitch:.4}\n",
                "pvoc_phase_lock = {pvoc_phase_lock}\n",
                "pvoc_smear = {pvoc_smear:.4}\n",
                "pvoc_gate_ratio = {pvoc_gate_ratio:.4}\n",
                "pvoc_min_amp = {pvoc_min_amp:.4}\n",
                "mut_type = {mut_type}\n",
                "mut_source = {mut_source}\n",
                "mut_omega = {mut_omega:.4}\n",
                "mut_persist = {mut_persist:.4}\n",
                "mut_delta_emph = {mut_delta_emph:.4}\n",
                "mut_delay_ms = {mut_delay_ms:.4}\n",
                "mut_absolute = {mut_absolute}\n",
                "dyn_mode = {dyn_mode}\n",
                "dyn_thresh = {dyn_thresh:.4}\n",
                "dyn_factor = {dyn_factor:.4}\n",
                "dyn_time_ms = {dyn_time_ms:.4}\n",
                "dyn_low_hz = {dyn_low_hz:.4}\n",
                "dyn_high_hz = {dyn_high_hz:.4}\n",
                "dyn_below = {dyn_below}\n",
                "dyn_relative = {dyn_relative}\n",
                "dyn_average = {dyn_average}\n",
                "dyn_group = {dyn_group}\n",
                "ext_balance = {ext_balance:.4}\n",
                "ext_frames = {ext_frames}\n",
                "ext_stead_dev = {ext_stead_dev:.4}\n",
                "ext_trans_dev = {ext_trans_dev:.4}\n",
                "bin_azimuth = {bin_azimuth:.4}\n",
                "bin_elevation = {bin_elevation}\n",
                "bin_orbit_hz = {bin_orbit_hz:.4}\n",
                "bin_width = {bin_width:.4}\n",
                "conv_source = {conv_source}\n",
                "conv_ring_mod = {conv_ring_mod}\n",
                "conv_brighten = {conv_brighten}\n",
                "conv_delay_ms = {conv_delay_ms:.4}\n",
                "conv_decay = {conv_decay:.4}\n",
                "vari_pitch = {vari_pitch:.4}\n",
                "vari_quality = {vari_quality}\n",
                "vari_lfo_rate = {vari_lfo_rate:.4}\n",
                "vari_lfo_depth = {vari_lfo_depth:.4}\n",
                "vari_feedback = {vari_feedback:.4}\n",
            ),
            uuid = uuid,
            name = p.name,
            cat = p.category,
            comment = p.comment,
            processor = p.processor,
            fft_size = p.fft_size,
            window = p.window,
            freeze = b(p.freeze),
            mix = p.mix,
            output_gain = p.output_gain,
            pvoc_pitch = p.pvoc_pitch,
            pvoc_phase_lock = b(p.pvoc_phase_lock),
            pvoc_smear = p.pvoc_smear,
            pvoc_gate_ratio = p.pvoc_gate_ratio,
            pvoc_min_amp = p.pvoc_min_amp,
            mut_type = p.mut_type,
            mut_source = p.mut_source,
            mut_omega = p.mut_omega,
            mut_persist = p.mut_persist,
            mut_delta_emph = p.mut_delta_emph,
            mut_delay_ms = p.mut_delay_ms,
            mut_absolute = b(p.mut_absolute),
            dyn_mode = p.dyn_mode,
            dyn_thresh = p.dyn_thresh,
            dyn_factor = p.dyn_factor,
            dyn_time_ms = p.dyn_time_ms,
            dyn_low_hz = p.dyn_low_hz,
            dyn_high_hz = p.dyn_high_hz,
            dyn_below = b(p.dyn_below),
            dyn_relative = b(p.dyn_relative),
            dyn_average = b(p.dyn_average),
            dyn_group = b(p.dyn_group),
            ext_balance = p.ext_balance,
            ext_frames = p.ext_frames,
            ext_stead_dev = p.ext_stead_dev,
            ext_trans_dev = p.ext_trans_dev,
            bin_azimuth = p.bin_azimuth,
            bin_elevation = p.bin_elevation,
            bin_orbit_hz = p.bin_orbit_hz,
            bin_width = p.bin_width,
            conv_source = p.conv_source,
            conv_ring_mod = b(p.conv_ring_mod),
            conv_brighten = b(p.conv_brighten),
            conv_delay_ms = p.conv_delay_ms,
            conv_decay = p.conv_decay,
            vari_pitch = p.vari_pitch,
            vari_quality = p.vari_quality,
            vari_lfo_rate = p.vari_lfo_rate,
            vari_lfo_depth = p.vari_lfo_depth,
            vari_feedback = p.vari_feedback,
        );
        fs::write(dir.join(&file_name), toml).expect("write preset");
    }
    println!("Exported {} factory presets into presets/", FACTORY_PRESETS.len());
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.get(1).map(|s| s.as_str()) == Some("--bench") {
        run_bench();
        return;
    }
    if args.get(1).map(|s| s.as_str()) == Some("--export-presets") {
        export_presets();
        return;
    }

    let out_path = args.get(1).map(|s| s.as_str()).unwrap_or("render.wav");
    let preset_name = args.get(2).map(|s| s.as_str()).unwrap_or("default");
    let seconds: f32 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(4.0);
    let sr: u32 = args.get(4).and_then(|s| s.parse().ok()).unwrap_or(48000);

    let params = Soundhack3000Params::default();
    if preset_name != "default" {
        if let Some(p) = FACTORY_PRESETS
            .iter()
            .find(|p| p.name.eq_ignore_ascii_case(preset_name))
        {
            apply_preset(&params, p);
        } else {
            eprintln!("Unknown preset '{preset_name}', using default");
        }
    }

    let total = (sr as f32 * seconds) as usize;
    let (in_l, in_r) = make_test_signal(total, sr as f32);
    let mut out_l = vec![0.0_f32; total];
    let mut out_r = vec![0.0_f32; total];

    let mut engine = SoundHackEngine::new();
    engine.set_sample_rate(sr as f32);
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

    write_wav_16(Path::new(out_path), &out_l, &out_r, sr);
    println!("Wrote {out_path} ({seconds}s @ {sr} Hz)");
}
