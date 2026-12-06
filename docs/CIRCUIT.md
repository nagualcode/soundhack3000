# SoundHack 3000 — Engineering & DSP Porting Dossier

This document records the white-box porting of Tom Erbe's classic Mac OS 9 / Carbon
**SoundHack** C source code (`github.com/tomerbe/SoundHack`, MIT License) into a unified,
zero-allocation, real-time Rust audio plugin (`soundhack3000`).

## Evidence Tags

| Tag | Meaning |
|---|---|
| **[SRC]** | Read directly from Tom Erbe's SoundHack C source files |
| **[DATA]** | Extracted verbatim from SoundHack C header tables (`ImpulsesC.h`) |
| **[ART]** | Published literature (Larry Polansky & Tom Erbe, *Spectral Mutation in SoundHack*, Computer Music Journal; Bill Gardner & Keith Martin, MIT KEMAR HRTF) |
| **[DESIGN]** | Real-time adaptation where the original offline file processor had no streaming equivalent |

## 1. Core Math, FFT & Windowing (`src/dsp/math.rs`, `src/dsp/stft.rs`)

- **[SRC]** `Math/FFT.c`: In-place radix-2 Cooley-Tukey complex FFT with `1/N` inverse scaling.
  Ported with precomputed stage twiddle tables (`SoundHackFft`) for zero-trig inner loops.
- **[SRC]** `Math/Windows.c`: All 7 original SoundHack windows implemented verbatim:
  - **Von Hann**: Preserves the authentic SoundHack quirk `a = 0.50, b = 0.40` (`0.50 - 0.40 * cos(2*pi*i/(N-1))`), giving `0.10` endpoints and `0.90` center rather than standard `0.50 - 0.50 * cos`. Verified by unit test `von_hann_preserves_soundhack_quirk`.
  - **Hamming**: `0.54 - 0.46 * cos(2*pi*i/(N-1))`.
  - **Kaiser**: `beta = 6.8` using exact `ino()` modified Bessel `I0` series (`t = 1e-8`, max 25 terms), zeroed endpoints.
  - **Triangle**, **Sinc**, **Ramp**, **Rectangle**: Exact formulas from `Math/Windows.c`.
- **[SRC]** `Math/PhaseVocoderRoutines.c::ScaleWindows`: Unity-gain overlap-add (COLA) normalization across hop spacing (`N / 4`, 4x overlap).
- **[DESIGN]** Pre-allocated static ring buffers up to `MAX_FFT = 2048` allow switching FFT size (256 / 512 / 1024 / 2048) and window type on the audio thread with zero heap allocations.

## 2. The Seven Unified Processors

### 2.1 PVOC — Phase Vocoder (`src/dsp/pvoc.rs`)
- **[SRC]** `Processing/PhaseVocoder.c::SimpleSpectralGate`: Per-frame peak detection, `maskRatio * maxAmplitude` and `minAmplitude` hard bin gating.
- **[SRC]** `Processing/PhaseVocoder.c::PhaseInterpolate`: Instantaneous phase velocity with optional 3-bin peak **Phase Locking** (`k-1`, `k`, `k+1` dominant partial locking with `±phasePerBand` compensation).
- **[DESIGN]** Real-time pitch shifting (`-24..+24 st`) via instantaneous-frequency bin remapping and phase accumulation, plus **Spectral Freeze** (locks magnitude and phase velocity) and **Spectral Smear** (exponential magnitude persistence).

### 2.2 MUTATE — Spectral Mutation (`src/dsp/mutate.rs`)
- **[SRC][ART]** `Processing/Mutate.c`: All 7 Polansky/Erbe mutation algorithms ported verbatim:
  - `USIM`, `ISIM`, `IUIM`, `UUIM`, `LCM`, `LCM-IUIM`, `LCM-UUIM`.
- **[SRC]** `Mutate.c::PickMutateTable`: Exact 1/3-octave band decision table (`log2(bands) * 3` steps) with `omega`, `bandPersistence`, `deltaEmphasis` (`-1..+1`), and `absolute` mode.
- **[DESIGN]** Because SoundHack originally mutated two sound files offline, SoundHack 3000 provides 4 real-time target sources: **Self-Delay** (pre-allocated 64-frame STFT history ring), **Cross L/R**, **Frozen Capture** (triggered by the Freeze button), and **Harmonic Synth** (overtone comb scaled to input level). A gentle `0.995` leak prevents unbounded DC accumulation during indefinite real-time streaming.

### 2.3 DYNAMICS — Spectral Dynamics (`src/dsp/dynamics.rs`)
- **[SRC]** `Processing/Dynamics.c::SpectralGate` & `SpectralCompand`: Per-bin **Gate**, **Expand**, and **Compress** modes with `below`/`above` trigger direction, `relative`-to-frame-peak thresholding, 4-frame moving `average`, 1/3-octave critical-band `group`ing, linear attack/release `increment` from `time_ms`, and `lowBand`..`highBand` frequency limits.

### 2.4 EXTRACT — Spectral Extraction (`src/dsp/extract.rs`)
- **[SRC]** `Processing/Extract.c::SpectralExtract`: Tracks instantaneous frequency across a ring of `4..=12` STFT frames (`instFreq[j]`), computes mean absolute frequency deviation (`freqDeviation`), and softly separates **Steady-State** (`steadDev`) vs **Transient** (`transDev`) spectra.
- **[DESIGN]** Real-time **Steady ↔ Transient Balance** (`-100%..+100%`) continuously morphs between isolated pitched partials and pure percussive attacks.

### 2.5 BINAURAL — KEMAR HRTF Spatializer (`src/dsp/binaural.rs`, `src/dsp/kemar.rs`)
- **[DATA]** All 42 MIT KEMAR impulse responses (`a000..a360`, Elevated `e`, Ear Level `z`, Lowered `l`, up to 136 taps) and interaural delay tables (`impulseDelayE/Z/L`) extracted verbatim from `Processing/ImpulsesC.h` via `tools/extract_kemar.py`.
- **[SRC]** `Processing/Binaural.c::NewImpulse`, `CopyImpulse`, `MixImpulse`: Exact 30-degree sector mapping and linear impulse/delay interpolation across 0°–360°.
- **[DESIGN]** Implemented as a zero-latency 192-tap time-domain FIR filter with a 64-sample dual-kernel crossfade on angle/elevation updates (completely click-free during live automation or continuous **Orbit LFO** rotation).

### 2.6 CONVOLVE — Spectral Convolution & Ring-Convolve (`src/dsp/convolve.rs`)
- **[SRC]** `Processing/Convolve.c::ConvolveBlock` & `BrightenFFT` (+6 dB/octave linear frequency tilt) and `Processing/RingModulate.c` (complex spectral ring-modulation product).
- **[DESIGN]** 5 real-time IR sources with RMS auto-normalization: **Self-Convolve** (delayed spectral frame), **Captured IR** (Freeze button), **Metallic Comb**, **Noise Burst**, and **Harmonic Resonator**.

### 2.7 VARISPEED — Windowed-Sinc Varispeed (`src/dsp/varispeed.rs`)
- **[SRC]** `Processing/SampleRateConvert.c`: Precomputed 128-phase Hann-windowed sinc interpolation tables for **Fast** (8-tap), **Medium** (16-tap), and **Best** (32-tap) quality modes.
- **[DESIGN]** Continuous dual-head raised-cosine crossfaded tape buffer (`65536` samples) for glitch-free real-time pitch shifting (`-24..+24 st`), LFO varispeed wobble, Freeze tape-hold, and soft-saturated feedback spirals.

## 3. Real-Time Safety & Performance Architecture

- **Zero heap allocation in `process`**: Verified by `process_is_allocation_free` and negative control `the_rt_checker_catches_an_allocation` under `--features rt-paranoid`.
- **Subnormal protection**: `NoDenormals` sets FTZ+DAZ on x86-64 (MXCSR) and FZ on aarch64 (FPCR) around every `process` call (`src/denormals.rs`).
- **Sleep-on-silence**: After 0.5 s below `-110 dBFS` (when not frozen), the engine sleeps and outputs exact zeros, waking immediately on audio or Freeze (`silence_sleeps_and_wakes_on_audio`).
- **Click-free mode switching**: Switching between any of the 7 processors applies a 10 ms crossfade.
