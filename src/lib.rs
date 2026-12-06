//! SoundHack 3000 — Unified modern real-time port of Tom Erbe's classic SoundHack
//! electroacoustic spectral processors, by Jardim Sonoro.

pub mod denormals;
pub mod dsp;
pub mod params;
pub mod presets;
pub mod ui;

#[cfg(test)]
mod tests;

use std::sync::{Arc, OnceLock};
use truce::prelude::*;

use crate::denormals::NoDenormals;
use crate::dsp::{SoundHackEngine, UiTelemetry};
use crate::params::Soundhack3000Params;

const CHUNK_SIZE: usize = 512;

fn shared_telemetry() -> &'static Arc<UiTelemetry> {
    static TELEMETRY: OnceLock<Arc<UiTelemetry>> = OnceLock::new();
    TELEMETRY.get_or_init(|| Arc::new(UiTelemetry::new()))
}

pub struct Soundhack3000 {
    pub engine: SoundHackEngine,
    in_l: [f32; CHUNK_SIZE],
    in_r: [f32; CHUNK_SIZE],
    out_l: [f32; CHUNK_SIZE],
    out_r: [f32; CHUNK_SIZE],
}

impl Default for Soundhack3000 {
    fn default() -> Self {
        Self {
            engine: SoundHackEngine::new(),
            in_l: [0.0; CHUNK_SIZE],
            in_r: [0.0; CHUNK_SIZE],
            out_l: [0.0; CHUNK_SIZE],
            out_r: [0.0; CHUNK_SIZE],
        }
    }
}

impl PluginLogic for Soundhack3000 {
    type Params = Soundhack3000Params;
    type DspState = Self;

    fn reset(state: &mut Self::DspState, _params: &Self::Params, config: &AudioConfig) {
        state.engine.set_sample_rate(config.sample_rate as f32);
        state.engine.reset();
    }

    fn process(
        state: &mut Self::DspState,
        params: &Self::Params,
        buffer: &mut AudioBuffer,
        _events: &EventList,
        _context: &mut ProcessContext,
    ) -> ProcessStatus {
        let _guard = NoDenormals::new();
        let total = buffer.num_samples();
        let channels = buffer.channels();
        if total == 0 || channels == 0 {
            return ProcessStatus::Normal;
        }

        let telemetry = shared_telemetry();
        let mut offset = 0;

        while offset < total {
            let chunk = (total - offset).min(CHUNK_SIZE);

            // Copy input chunk into stack scratch (handles mono or stereo safely)
            {
                let (in0, _) = buffer.io(0);
                state.in_l[..chunk].copy_from_slice(&in0[offset..offset + chunk]);
            }
            if channels >= 2 {
                let (in1, _) = buffer.io(1);
                state.in_r[..chunk].copy_from_slice(&in1[offset..offset + chunk]);
            } else {
                state.in_r[..chunk].copy_from_slice(&state.in_l[..chunk]);
            }

            state.engine.process_block(
                &state.in_l[..chunk],
                &state.in_r[..chunk],
                &mut state.out_l[..chunk],
                &mut state.out_r[..chunk],
                params,
                Some(telemetry),
            );

            // Write output chunk back
            {
                let (_, out0) = buffer.io(0);
                out0[offset..offset + chunk].copy_from_slice(&state.out_l[..chunk]);
            }
            if channels >= 2 {
                let (_, out1) = buffer.io(1);
                out1[offset..offset + chunk].copy_from_slice(&state.out_r[..chunk]);
            }

            offset += chunk;
        }

        ProcessStatus::Normal
    }

    fn editor(params: Arc<Soundhack3000Params>) -> Box<dyn Editor> {
        ui::create_editor(params, Arc::clone(shared_telemetry()))
    }
}

truce::plugin! {
    logic: Soundhack3000,
    params: Soundhack3000Params,
}

truce::enable_rt_paranoid!();
