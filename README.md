# SoundHack 3000

*Seven classic electroacoustic spectral machines from 1991, unified inside one modern Bauhaus instrument.*

<p align="left">
  <a class="bmc" href="https://buymeacoffee.com/jardimsonoro" rel="noopener">
    <img src="https://cdn.buymeacoffee.com/buttons/v2/default-yellow.png" alt="Buy Me a Coffee" width="217" height="60" loading="lazy">
  </a>
</p>

**Formats:** AU (macOS) · VST3 · CLAP · Standalone &nbsp;|&nbsp; **Platforms:** macOS (Apple Silicon) · Windows (x86_64) · Linux (x86_64)

![SoundHack 3000 Bauhaus Interface](docs/screenshot.png)

---

## Why SoundHack 3000 exists (a tribute to Tom Erbe)

For generations of electroacoustic composers, **SoundHack** by **Tom Erbe** was not just a utility — it was a rite of passage. Written in the early 1990s for classic Mac OS and later spun into individual plugins, SoundHack gave musicians direct, unapologetic access to spectral mutation (developed with Larry Polansky), phase vocoding, per-bin spectral dynamics, steady-state/transient extraction, MIT KEMAR binaural spatialization, spectral convolution, and windowed-sinc varispeed.

This project was born out of deep gratitude and personal history. I hold a degree in **Musical Composition from the Universidade Federal do Paraná (UFPR)** and remain an eternal student and composer of electroacoustic music. SoundHack shaped the way I listen to spectra, transients, and space. Bringing Tom Erbe's MIT-licensed C algorithms back to life on modern 64-bit DAWs — unified under a single, immediate, modern Bauhaus interface where every classic SoundHack processor is one click away — is my tribute to Tom Erbe and to everyone still chasing strange, beautiful sounds inside the FFT.

SoundHack 3000 is open-source (MIT) and community-driven. Test it on your weirdest recordings, open issues, share presets, and send PRs.

---

## What is inside, exactly?

Instead of scattering your session across seven separate legacy plugins, **SoundHack 3000** puts all seven classic SoundHack processors behind a single top module selector, with click-free 10 ms mode crossfading, a shared live geometric visualizer, a big red **FREEZE / CAPTURE** performance button, and a **PANIC** reset:

| # | Module | Original SoundHack Source | What it does |
|---|---|---|---|
| **01** | **PVOC** | `Processing/PhaseVocoder.c` | Phase vocoder pitch shifting (`±24 st`), 3-bin peak **Phase Locking**, `SimpleSpectralGate`, spectral smear, and live **Spectral Freeze**. |
| **02** | **MUTATE** | `Processing/Mutate.c` | All 7 Larry Polansky & Tom Erbe spectral mutation algorithms (**USIM, ISIM, IUIM, UUIM, LCM, LCM-IUIM, LCM-UUIM**), exact 1/3-octave band persistence, delta emphasis, and 4 real-time target sources (*Self-Delay, Cross L/R, Frozen Capture, Harmonic*). |
| **03** | **DYNAMICS** | `Processing/Dynamics.c` | Per-bin **Spectral Gate**, **Spectral Expander**, and **Spectral Compressor** with below/above trigger, relative-to-peak thresholding, 4-frame averaging, 1/3-octave band grouping, and low/high frequency band bounds. |
| **04** | **EXTRACT** | `Processing/Extract.c` | Instantaneous frequency deviation separator across 4–12 STFT frames, continuously morphing between isolated **Steady-State** (tonal) and **Transient** (percussive/noisy) spectra. |
| **05** | **BINAURAL** | `Processing/Binaural.c` + `ImpulsesC.h` | All 42 verbatim MIT **KEMAR HRTF** impulse responses (Elevated, Ear Level, Lowered) with authentic interaural time delays, click-free dual-FIR crossfading, and a continuous **360° Orbit LFO**. |
| **06** | **CONVOLVE** | `Processing/Convolve.c` + `RingModulate.c` | Spectral convolution & **Ring-Convolve** complex spectral multiplication, Tom Erbe's `+6 dB/oct` **BrightenFFT** tilt, and 5 live IR sources (*Self-Convolve, Captured IR, Metallic Comb, Noise Burst, Harmonic*). |
| **07** | **VARISPEED** | `Processing/SampleRateConvert.c` | Windowed-sinc varispeed (`Fast` 8-tap, `Medium` 16-tap, `Best` 32-tap) on a dual-head crossfaded tape buffer with `±24 st` pitch/rate, LFO tape wobble, freeze hold, and feedback spirals. |

Even the famous SoundHack quirk in `Math/Windows.c::VonHannWindow` (`a = 0.50, b = 0.40`, giving `0.10` endpoints rather than `0.0`) is preserved verbatim alongside Hamming, Kaiser (`β = 6.8`), Triangle, Sinc, Ramp, and Rectangle windows. See [docs/CIRCUIT.md](docs/CIRCUIT.md) for the full white-box engineering dossier.

---

## Installing

Download the latest release archive for your OS from the [Releases](https://github.com/nagualcode/soundhack3000/releases/latest) page:

| Platform | Formats included | Install path |
|---|---|---|
| **macOS (Apple Silicon)** | AU (`.component`), VST3, CLAP, Standalone, Presets | Run `./install.sh` (installs to `~/Library/Audio/Plug-Ins/...`, clears quarantine with `xattr -cr`, restarts `AudioComponentRegistrar`). |
| **Windows (x86_64)** | VST3, CLAP, Standalone, Presets | Copy `.vst3` to `C:\Program Files\Common Files\VST3\` and `.clap` to `C:\Program Files\Common Files\CLAP\`. |
| **Linux (x86_64)** | VST3, CLAP, Standalone, Presets | Copy `.vst3` to `~/.vst3/` and `.clap` to `~/.clap/`. |

In **Ableton Live**, look under **Audio Units → Jardim Sonoro → SoundHack 3000** (or VST3 / CLAP).

---

## First contact (in five minutes)

1. Drop **SoundHack 3000** onto a vocal, acoustic guitar, field recording, or drum loop.
2. Start on **01 PVOC**: push **SMEAR** to `60%`, turn **PITCH SHIFT** to `+12 st`, and hit the red **FREEZE** circle on a chord to lock an infinite crystalline drone.
3. Click **02 MUTATE**: select **LCM-IUIM**, set **TARGET** to **Self-Delay**, and sweep **OMEGA** — your audio mutates spectrally with its own past.
4. Click **04 EXTRACT**: turn **STEADY ↔ TRANS** all the way left (`-100%`) to hear only the pure pitched resonance, then all the way right (`+100%`) to isolate the dry percussive skeleton.
5. Click **05 BINAURAL** (put on headphones!): set **ORBIT SPEED** to `0.25 Hz` and flip **ELEVATION** between *Lowered*, *Ear Level*, and *Elevated* to hear the original 1990s MIT KEMAR head model spin around you.

---

## Factory Presets (16)

Accessible directly from the **Presets (16)** menu in the top bar, and shipped as `.preset` files in `presets/`:

- **Phase Vocoder:** *Glass Cathedral*, *Spectral Mist Pad*
- **Mutation:** *Polansky USIM Ghost*, *Irregular LCM Swarm*, *Harmonic Chimera*
- **Dynamics:** *Spectral Gate Shimmer*, *Inverse Spectral Duck*, *Third-Octave Expander*
- **Extraction:** *Pure Pitched Mist*, *Percussion Skeleton*
- **Binaural:** *KEMAR Orbit 360*, *Elevated Over-Head*
- **Convolution:** *Self-Convolve Glass*, *Ring-Convolve Metal*
- **Varispeed:** *Tape Spiral Down*, *Flutter Octave Up*

---

## Performance & Real-Time Architecture

SoundHack 3000 is written in pure Rust (`truce` + `egui`), with zero heap allocations on the audio thread (verified by `rt-paranoid`), FTZ/DAZ subnormal guards on x86-64 and ARM64, stereo-packed single-FFT STFT transforms, and automatic sleep-on-silence (`0.06% CPU` at idle).

Measured offline on Apple Silicon (10 s stereo @ 48 kHz, block size 512):

| Processor | Speed (× real-time) | Single-core CPU |
|---|---:|---:|
| **PVOC** | 91.2× | 1.10% |
| **MUTATE** | 74.3× | 1.35% |
| **DYNAMICS** | 91.3× | 1.10% |
| **EXTRACT** | 70.7× | 1.41% |
| **BINAURAL** | 59.8× | 1.67% |
| **CONVOLVE** | 111.0× | 0.90% |
| **VARISPEED** | 116.3× | 0.86% |
| **IDLE / SLEEP** | 1808.8× | 0.06% |

---

## Building from source

Requires Rust (stable, edition 2024) and `cargo-truce` (`cargo install cargo-truce --version 6.3.0`).

```bash
# Run all quality-gate tests including real-time allocation verification
cargo test --release --lib --no-default-features --features rt-paranoid --locked

# Run the offline CPU benchmark
cargo run --release --no-default-features --bin soundhack3000-render -- --bench

# Build and install AU locally (macOS)
cargo truce install --au2 --user

# Run standalone app
cargo truce run
```

---

## Licence & Attribution

Released under the **MIT License** — see [LICENSE](LICENSE).

Original SoundHack DSP algorithms and KEMAR HRTF tables by **Tom Erbe** (`github.com/tomerbe/SoundHack`, MIT License). KEMAR HRTF measurements originally by Bill Gardner & Keith Martin (MIT Media Lab). Spectral Mutation theory by Larry Polansky & Tom Erbe.

*SoundHack 3000 is an independent open-source tribute by Jardim Sonoro (`nagualcode`) and is not officially affiliated with or endorsed by Tom Erbe or SoundHack.*
