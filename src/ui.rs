//! Modern Bauhaus egui interface for SoundHack 3000.
//!
//! Aesthetic principles:
//! - Warm archival paper canvas (#F4F1EA), matte ink black (#141414) structural grid
//! - Three primary Bauhaus accents: Red (#D63226), Blue (#1D5BB5), Yellow (#E8B322)
//! - Zero wasted space, generous mouse & touch hit areas, tactile geometric rotary knobs
//! - Top 7-module Bauhaus selector switches seamlessly between all SoundHack processors
//! - Live geometric visualizer: STFT spectrum, KEMAR 360° binaural radar, or sinc curve
//! - Large iconic circular Bauhaus Red FREEZE performance button + PANIC reset

use std::sync::Arc;
use truce::prelude::*;
use egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use truce_egui::EguiEditor;

use crate::dsp::{SPECTRUM_BARS, UiTelemetry};
use crate::params::*;
use crate::presets::{FACTORY_PRESETS, apply_preset};

pub const EDITOR_WIDTH: u32 = 900;
pub const EDITOR_HEIGHT: u32 = 480;

// Modern Bauhaus palette
const BG_PAPER: Color32 = Color32::from_rgb(244, 241, 234);     // #F4F1EA warm archival paper
const BG_CARD: Color32 = Color32::from_rgb(250, 248, 243);      // #FAF8F3 crisp panel surface
const BG_SCOPE: Color32 = Color32::from_rgb(22, 22, 24);        // #161618 deep matte ink scope
const INK_BLACK: Color32 = Color32::from_rgb(20, 20, 22);       // #141416 primary ink
const INK_MUTED: Color32 = Color32::from_rgb(108, 105, 98);     // #6C6962 secondary label
const GRID_LINE: Color32 = Color32::from_rgb(210, 205, 195);    // #D2CDC3 hairline grid

const BAUHAUS_RED: Color32 = Color32::from_rgb(214, 50, 38);    // #D63226 performance / Freeze
const BAUHAUS_BLUE: Color32 = Color32::from_rgb(29, 91, 181);   // #1D5BB5 primary accent
const BAUHAUS_YELLOW: Color32 = Color32::from_rgb(232, 179, 34);// #E8B322 secondary accent

use Soundhack3000ParamsParamId as P;

pub fn create_editor(
    params: Arc<Soundhack3000Params>,
    telemetry: Arc<UiTelemetry>,
) -> Box<dyn Editor> {
    let mut selected_preset: Option<usize> = None;

    let editor = EguiEditor::new(
        params,
        (EDITOR_WIDTH, EDITOR_HEIGHT),
        move |ui: &mut egui::Ui, ctx: &PluginContext<Soundhack3000Params>| {
            // Configure crisp light Bauhaus visuals (including ComboBox surfaces)
            let visuals = ui.visuals_mut();
            visuals.override_text_color = Some(INK_BLACK);
            visuals.panel_fill = BG_PAPER;
            visuals.window_fill = BG_CARD;
            visuals.extreme_bg_color = BG_PAPER;
            visuals.widgets.noninteractive.bg_fill = BG_CARD;
            visuals.widgets.inactive.weak_bg_fill = BG_CARD;
            visuals.widgets.inactive.bg_fill = BG_CARD;
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.0_f32, INK_BLACK);
            visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(235, 231, 222);
            visuals.widgets.hovered.bg_fill = Color32::from_rgb(235, 231, 222);
            visuals.widgets.hovered.bg_stroke = Stroke::new(1.2_f32, INK_BLACK);
            visuals.widgets.active.weak_bg_fill = BG_PAPER;
            visuals.widgets.active.bg_fill = BG_PAPER;
            visuals.widgets.open.weak_bg_fill = BG_CARD;
            visuals.widgets.open.bg_fill = BG_CARD;

            let full_rect = ui.max_rect();
            ui.painter().rect_filled(full_rect, 0.0, BG_PAPER);

            // Outer Bauhaus structural margin
            let pad = 14.0;
            let inner = full_rect.shrink(pad);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));

            // ── 1. HEADER BAR (Logo + Bauhaus geometric mark + Preset selector + PANIC) ──
            draw_header(&mut ui, ctx, &telemetry, &mut selected_preset);
            ui.add_space(10.0);

            // ── 2. 7-PROCESSOR BAUHAUS MODULE SELECTOR ──
            draw_processor_tabs(&mut ui, ctx);
            ui.add_space(10.0);

            // ── 3. MAIN WORKSPACE: Left Visualizer + Right Performance/Global, Bottom Controls ──
            let proc_idx = ctx.processor.value().clamp(0, 6) as usize;

            ui.horizontal(|ui| {
                // Left: Live Bauhaus Visualizer (560 x 175)
                let viz_size = Vec2::new(560.0, 172.0);
                draw_visualizer(ui, ctx, &telemetry, proc_idx, viz_size);

                ui.add_space(12.0);

                // Right: Performance & Global Panel (FREEZE red circle + Mix / Output / FFT / Window)
                let right_w = (inner.width() - 560.0 - 12.0).max(260.0);
                draw_global_performance_panel(ui, ctx, proc_idx, Vec2::new(right_w, 172.0));
            });

            ui.add_space(10.0);

            // ── 4. ACTIVE PROCESSOR PARAMETER DECK ──
            let deck_h = (inner.bottom() - ui.cursor().top()).max(160.0);
            draw_processor_deck(&mut ui, ctx, proc_idx, Vec2::new(inner.width(), deck_h));

            // Request repaint for smooth live visualizer & meters
            ui.ctx().request_repaint();
        },
    );

    Box::new(editor)
}

fn draw_header(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    telemetry: &UiTelemetry,
    selected_preset: &mut Option<usize>,
) {
    let h = 42.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();

    // Bottom thick Bauhaus structural rule
    p.line_segment(
        [Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())],
        Stroke::new(2.0_f32, INK_BLACK),
    );

    // Bauhaus geometric triad mark (Red circle, Yellow triangle, Blue square)
    let cy = rect.center().y - 2.0;
    let x0 = rect.left() + 10.0;
    p.circle_filled(Pos2::new(x0, cy), 8.0, BAUHAUS_RED);
    p.add(egui::Shape::convex_polygon(
        vec![
            Pos2::new(x0 + 21.0, cy - 8.0),
            Pos2::new(x0 + 29.0, cy + 8.0),
            Pos2::new(x0 + 13.0, cy + 8.0),
        ],
        BAUHAUS_YELLOW,
        Stroke::NONE,
    ));
    p.rect_filled(
        Rect::from_center_size(Pos2::new(x0 + 42.0, cy), Vec2::splat(15.0)),
        0.0,
        BAUHAUS_BLUE,
    );

    // Title + subtitle
    p.text(
        Pos2::new(x0 + 62.0, cy - 1.0),
        Align2::LEFT_CENTER,
        "SOUNDHACK 3000",
        FontId::proportional(20.0),
        INK_BLACK,
    );
    p.text(
        Pos2::new(x0 + 240.0, cy + 1.0),
        Align2::LEFT_CENTER,
        "JARDIM SONORO",
        FontId::proportional(10.5),
        INK_MUTED,
    );

    // Right side controls: Preset selector + Mini I/O meters + PANIC button
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
        Pos2::new(rect.right() - 410.0, rect.top() + 4.0),
        Pos2::new(rect.right(), rect.bottom() - 6.0),
    )));
    child.horizontal(|ui| {
        // Preset dropdown
        let cur_label = selected_preset
            .and_then(|i| FACTORY_PRESETS.get(i))
            .map(|pr| format!("{} — {}", pr.category, pr.name))
            .unwrap_or_else(|| "Presets (16)".to_string());

        egui::ComboBox::from_id_salt("sh3k_presets")
            .selected_text(egui::RichText::new(cur_label).size(11.5).color(INK_BLACK))
            .width(220.0)
            .show_ui(ui, |ui| {
                for (idx, preset) in FACTORY_PRESETS.iter().enumerate() {
                    let label = format!("[{}] {}", preset.category, preset.name);
                    let is_sel = *selected_preset == Some(idx);
                    if ui.selectable_label(is_sel, label).clicked() {
                        *selected_preset = Some(idx);
                        apply_preset(ctx.params(), preset);
                    }
                }
            });

        ui.add_space(10.0);

        // Compact IN / OUT RMS bar meters
        let in_rms = UiTelemetry::load_f32(&telemetry.in_rms);
        let out_rms = UiTelemetry::load_f32(&telemetry.out_rms);
        draw_mini_meter(ui, "IN", in_rms, BAUHAUS_BLUE);
        ui.add_space(4.0);
        draw_mini_meter(ui, "OUT", out_rms, BAUHAUS_YELLOW);

        ui.add_space(10.0);

        // PANIC button
        let panic_on = ctx.panic.value();
        let (prect, presp) = ui.allocate_exact_size(Vec2::new(62.0, 26.0), Sense::click());
        let bg = if panic_on { BAUHAUS_RED } else { INK_BLACK };
        ui.painter().rect_filled(prect, CornerRadius::same(2), bg);
        ui.painter().text(
            prect.center(),
            Align2::CENTER_CENTER,
            "PANIC",
            FontId::proportional(11.0),
            BG_PAPER,
        );
        if presp.clicked() {
            let next = !panic_on;
            ctx.begin_edit(P::Panic);
            ctx.set_param(P::Panic, if next { 1.0 } else { 0.0 });
            ctx.end_edit(P::Panic);
        }
    });
}

fn draw_mini_meter(ui: &mut egui::Ui, label: &str, rms: f32, color: Color32) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(42.0, 26.0), Sense::hover());
    let p = ui.painter();
    p.text(
        Pos2::new(rect.left(), rect.top() + 5.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(9.0),
        INK_MUTED,
    );
    let bar_rect = Rect::from_min_max(
        Pos2::new(rect.left(), rect.top() + 13.0),
        Pos2::new(rect.right(), rect.bottom() - 2.0),
    );
    p.rect_filled(bar_rect, 1.0, GRID_LINE);
    let db = 20.0 * rms.max(1e-5).log10();
    let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    let fill = Rect::from_min_max(
        bar_rect.min,
        Pos2::new(bar_rect.left() + bar_rect.width() * frac, bar_rect.max.y),
    );
    p.rect_filled(fill, 1.0, if frac > 0.92 { BAUHAUS_RED } else { color });
}

fn draw_processor_tabs(ui: &mut egui::Ui, ctx: &PluginContext<Soundhack3000Params>) {
    let active = ctx.processor.value().clamp(0, 6) as usize;
    let total_w = ui.available_width();
    let gap = 6.0;
    let tab_w = (total_w - gap * 6.0) / 7.0;
    let tab_h = 46.0;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for i in 0..7 {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, tab_h), Sense::click());
            let is_active = i == active;
            let accent = match i {
                0 | 4 => BAUHAUS_BLUE,
                1 | 5 => BAUHAUS_RED,
                _ => BAUHAUS_YELLOW,
            };

            let p = ui.painter();
            if is_active {
                p.rect_filled(rect, CornerRadius::same(2), INK_BLACK);
                // Top Bauhaus accent bar
                let bar = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 4.0));
                p.rect_filled(bar, 0.0, accent);
            } else {
                let bg = if resp.hovered() {
                    Color32::from_rgb(235, 231, 222)
                } else {
                    BG_CARD
                };
                p.rect_filled(rect, CornerRadius::same(2), bg);
                p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.0_f32, GRID_LINE), StrokeKind::Inside);
                // Subtle top accent dot
                p.circle_filled(Pos2::new(rect.left() + 9.0, rect.top() + 9.0), 3.0, accent);
            }

            let title_col = if is_active { BG_PAPER } else { INK_BLACK };
            let sub_col = if is_active {
                Color32::from_rgb(190, 186, 178)
            } else {
                INK_MUTED
            };

            p.text(
                Pos2::new(rect.center().x, rect.top() + 19.0),
                Align2::CENTER_CENTER,
                PROCESSOR_NAMES[i],
                FontId::proportional(12.5),
                title_col,
            );
            p.text(
                Pos2::new(rect.center().x, rect.top() + 35.0),
                Align2::CENTER_CENTER,
                PROCESSOR_SUBTITLES[i],
                FontId::proportional(9.2),
                sub_col,
            );

            if resp.clicked() {
                ctx.begin_edit(P::Processor);
                ctx.set_param(P::Processor, (i as f64) / 6.0);
                ctx.end_edit(P::Processor);
            }
        }
    });
}

fn draw_visualizer(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    telemetry: &UiTelemetry,
    proc_idx: usize,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, CornerRadius::same(2), BG_SCOPE);
    p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.5_f32, INK_BLACK), StrokeKind::Inside);

    // Subtle geometric grid
    for g in 1..4 {
        let y = rect.top() + rect.height() * (g as f32) * 0.25;
        p.line_segment(
            [Pos2::new(rect.left() + 8.0, y), Pos2::new(rect.right() - 8.0, y)],
            Stroke::new(0.5_f32, Color32::from_rgb(48, 48, 52)),
        );
    }

    match proc_idx {
        4 => {
            // KEMAR Binaural 360° geometric radar
            let center = rect.center();
            let radius = rect.height() * 0.39;
            p.circle_stroke(center, radius, Stroke::new(1.2_f32, Color32::from_rgb(75, 75, 80)));
            p.circle_stroke(center, radius * 0.55, Stroke::new(0.8_f32, Color32::from_rgb(55, 55, 60)));
            // Crosshairs
            p.line_segment(
                [Pos2::new(center.x - radius - 10.0, center.y), Pos2::new(center.x + radius + 10.0, center.y)],
                Stroke::new(0.8_f32, Color32::from_rgb(60, 60, 65)),
            );
            p.line_segment(
                [Pos2::new(center.x, center.y - radius - 10.0), Pos2::new(center.x, center.y + radius + 10.0)],
                Stroke::new(0.8_f32, Color32::from_rgb(60, 60, 65)),
            );

            // Listener head silhouette (geometric circle + nose)
            p.circle_filled(center, 11.0, BG_PAPER);
            p.circle_filled(Pos2::new(center.x, center.y - 12.0), 3.0, BAUHAUS_YELLOW);

            // Active sound source dot (azimuth 0° = front/up, clockwise)
            let az = UiTelemetry::load_f32(&telemetry.live_azimuth);
            let elev = ctx.bin_elevation.value();
            let elev_r = match elev {
                0 => radius * 0.65,
                2 => radius * 0.96,
                _ => radius * 0.82,
            };
            let rad = (az - 90.0).to_radians();
            let src_pos = Pos2::new(center.x + elev_r * rad.cos(), center.y + elev_r * rad.sin());
            p.line_segment([center, src_pos], Stroke::new(2.0_f32, BAUHAUS_BLUE));
            p.circle_filled(src_pos, 9.0, BAUHAUS_RED);
            p.circle_stroke(src_pos, 13.0, Stroke::new(1.5_f32, BAUHAUS_YELLOW));

            p.text(
                Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
                Align2::LEFT_CENTER,
                format!("KEMAR HRTF  AZ {:05.1}°  {}", az, ELEVATION_NAMES[elev.clamp(0, 2) as usize]),
                FontId::monospace(11.0),
                BG_PAPER,
            );
        }
        6 => {
            // Windowed-Sinc Varispeed kernel & rate indicator
            let rate = UiTelemetry::load_f32(&telemetry.live_varispeed).clamp(0.25, 4.0);
            let mid_y = rect.center().y + 12.0;
            let amp = rect.height() * 0.34;
            let samples = 120;
            let mut pts = Vec::with_capacity(samples);
            let span = 6.0 * rate.sqrt();
            for i in 0..samples {
                let t = (i as f32 / (samples - 1) as f32) * 2.0 - 1.0;
                let x = t * span;
                let sinc = if x.abs() < 1e-4 {
                    1.0
                } else {
                    (core::f32::consts::PI * x).sin() / (core::f32::consts::PI * x)
                };
                let win = 0.5 * (1.0 + (core::f32::consts::PI * t).cos());
                let px = rect.left() + 16.0 + (i as f32 / (samples - 1) as f32) * (rect.width() - 32.0);
                let py = mid_y - sinc * win * amp;
                pts.push(Pos2::new(px, py));
            }
            p.add(egui::Shape::line(pts, Stroke::new(2.2_f32, BAUHAUS_YELLOW)));
            p.text(
                Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
                Align2::LEFT_CENTER,
                format!(
                    "WINDOWED-SINC VARISPEED   RATE {:.3}x   QUALITY {}",
                    rate,
                    VARISPEED_QUALITY_NAMES[ctx.vari_quality.value().clamp(0, 2) as usize]
                ),
                FontId::monospace(11.0),
                BG_PAPER,
            );
        }
        _ => {
            // Live 64-band Bauhaus geometric spectrum analyzer
            let pad_x = 14.0;
            let pad_y = 26.0;
            let plot = Rect::from_min_max(
                Pos2::new(rect.left() + pad_x, rect.top() + pad_y),
                Pos2::new(rect.right() - pad_x, rect.bottom() - 12.0),
            );
            let bar_step = plot.width() / (SPECTRUM_BARS as f32);
            let bar_w = (bar_step - 2.0).max(2.0);

            let frozen = ctx.freeze.value();
            for i in 0..SPECTRUM_BARS {
                let v = UiTelemetry::load_f32(&telemetry.spectrum[i]).clamp(0.0, 1.0);
                let h = (v * plot.height()).max(2.0);
                let x = plot.left() + (i as f32) * bar_step;
                let bar = Rect::from_min_max(
                    Pos2::new(x, plot.bottom() - h),
                    Pos2::new(x + bar_w, plot.bottom()),
                );
                let col = if frozen {
                    BAUHAUS_RED
                } else if v > 0.78 {
                    BAUHAUS_YELLOW
                } else {
                    BAUHAUS_BLUE
                };
                p.rect_filled(bar, 0.0, col);
            }

            let fft_str = FFT_SIZE_NAMES[ctx.fft_size.value().clamp(0, 3) as usize];
            let win_str = WINDOW_NAMES[ctx.window.value().clamp(0, 6) as usize];
            let header = format!(
                "{}  //  {} PTS  //  {}{}",
                PROCESSOR_SUBTITLES[proc_idx].to_uppercase(),
                fft_str,
                win_str.to_uppercase(),
                if frozen { "  [FROZEN]" } else { "" }
            );
            p.text(
                Pos2::new(rect.left() + 14.0, rect.top() + 14.0),
                Align2::LEFT_CENTER,
                header,
                FontId::monospace(10.5),
                if frozen { BAUHAUS_RED } else { BG_PAPER },
            );
        }
    }
}

fn draw_global_performance_panel(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    proc_idx: usize,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), BG_CARD);
    p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.2_f32, INK_BLACK), StrokeKind::Inside);

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)));

    child.vertical(|ui| {
        ui.horizontal(|ui| {
            // Left: Large iconic Bauhaus Red circular FREEZE / CAPTURE button
            let freeze_on = ctx.freeze.value();
            let btn_size = Vec2::new(86.0, 98.0);
            let (brect, bresp) = ui.allocate_exact_size(btn_size, Sense::click());
            let center = Pos2::new(brect.center().x, brect.top() + 39.0);
            let radius = 31.0;

            if freeze_on {
                ui.painter().circle_filled(center, radius, BAUHAUS_RED);
                ui.painter().circle_stroke(center, radius + 4.0, Stroke::new(2.0_f32, INK_BLACK));
            } else {
                let fill = if bresp.hovered() {
                    Color32::from_rgb(232, 92, 82)
                } else {
                    BAUHAUS_RED
                };
                ui.painter().circle_filled(center, radius, fill);
            }

            let label_txt = match proc_idx {
                1 => "CAPTURE",
                5 => "CAP IR",
                _ => "FREEZE",
            };
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                if freeze_on { "HELD" } else { label_txt },
                FontId::proportional(11.5),
                BG_PAPER,
            );
            ui.painter().text(
                Pos2::new(center.x, brect.bottom() - 8.0),
                Align2::CENTER_CENTER,
                if freeze_on { "ACTIVE" } else { "HOLD / LOCK" },
                FontId::proportional(9.5),
                if freeze_on { BAUHAUS_RED } else { INK_MUTED },
            );

            if bresp.clicked() {
                ctx.begin_edit(P::Freeze);
                ctx.set_param(P::Freeze, if freeze_on { 0.0 } else { 1.0 });
                ctx.end_edit(P::Freeze);
            }

            ui.add_space(10.0);

            // Mix & Output Gain knobs
            bauhaus_knob(ui, ctx, P::Mix, "MIX", BAUHAUS_BLUE, 84.0);
            ui.add_space(6.0);
            bauhaus_knob(ui, ctx, P::OutputGain, "OUTPUT", INK_BLACK, 84.0);
        });

        ui.add_space(12.0);

        // Bottom row of Global panel: FFT Size & Window Type selectors
        ui.horizontal(|ui| {
            bauhaus_stepper(ui, ctx, P::FftSize, "FFT", &FFT_SIZE_NAMES, 130.0);
            ui.add_space(8.0);
            bauhaus_stepper(ui, ctx, P::Window, "WINDOW", &WINDOW_NAMES, 142.0);
        });
    });
}

fn draw_processor_deck(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    proc_idx: usize,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(2), BG_CARD);
    p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.5_f32, INK_BLACK), StrokeKind::Inside);

    // Section title strip
    let strip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 28.0));
    p.rect_filled(strip, 0.0, INK_BLACK);
    p.text(
        Pos2::new(strip.left() + 12.0, strip.center().y),
        Align2::LEFT_CENTER,
        format!(
            "0{}  //  {} — {}",
            proc_idx + 1,
            PROCESSOR_NAMES[proc_idx],
            PROCESSOR_SUBTITLES[proc_idx].to_uppercase()
        ),
        FontId::monospace(11.5),
        BG_PAPER,
    );

    let body = Rect::from_min_max(
        Pos2::new(rect.left() + 14.0, strip.bottom() + 14.0),
        Pos2::new(rect.right() - 14.0, rect.bottom() - 12.0),
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body));

    match proc_idx {
        0 => {
            // PVOC: Phase Vocoder
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                bauhaus_knob(ui, ctx, P::PvocPitch, "PITCH SHIFT", BAUHAUS_BLUE, 88.0);
                bauhaus_knob(ui, ctx, P::PvocSmear, "SMEAR", BAUHAUS_YELLOW, 88.0);
                bauhaus_knob(ui, ctx, P::PvocGateRatio, "GATE MASK", BAUHAUS_RED, 88.0);
                bauhaus_knob(ui, ctx, P::PvocMinAmp, "MIN AMP", INK_BLACK, 88.0);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    bauhaus_toggle(ui, ctx, P::PvocPhaseLock, "PHASE LOCK", BAUHAUS_BLUE, 130.0);
                });
            });
        }
        1 => {
            // MUTATE: Spectral Mutation
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    bauhaus_stepper(ui, ctx, P::MutType, "MUTATION", &MUTATE_TYPE_NAMES, 155.0);
                    ui.add_space(8.0);
                    bauhaus_stepper(ui, ctx, P::MutSource, "TARGET", &MUTATE_SOURCE_NAMES, 155.0);
                    ui.add_space(8.0);
                    bauhaus_toggle(ui, ctx, P::MutAbsolute, "ABSOLUTE MODE", BAUHAUS_RED, 155.0);
                });
                ui.add_space(8.0);
                bauhaus_knob(ui, ctx, P::MutOmega, "OMEGA", BAUHAUS_RED, 86.0);
                bauhaus_knob(ui, ctx, P::MutPersist, "PERSISTENCE", BAUHAUS_BLUE, 86.0);
                bauhaus_knob(ui, ctx, P::MutDeltaEmph, "DELTA EMPH", BAUHAUS_YELLOW, 86.0);
                bauhaus_knob(ui, ctx, P::MutDelayMs, "SELF DELAY", INK_BLACK, 86.0);
            });
        }
        2 => {
            // DYNAMICS: Spectral Dynamics
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 12.0;
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    bauhaus_stepper(ui, ctx, P::DynMode, "MODE", &DYNAMICS_MODE_NAMES, 145.0);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        bauhaus_toggle(ui, ctx, P::DynBelow, "BELOW", BAUHAUS_BLUE, 69.0);
                        bauhaus_toggle(ui, ctx, P::DynRelative, "REL", BAUHAUS_YELLOW, 69.0);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        bauhaus_toggle(ui, ctx, P::DynAverage, "AVG 4F", INK_BLACK, 69.0);
                        bauhaus_toggle(ui, ctx, P::DynGroup, "1/3 OCT", BAUHAUS_RED, 69.0);
                    });
                });
                ui.add_space(6.0);
                bauhaus_knob(ui, ctx, P::DynThresh, "THRESHOLD", BAUHAUS_RED, 80.0);
                bauhaus_knob(ui, ctx, P::DynFactor, "FACTOR", BAUHAUS_BLUE, 80.0);
                bauhaus_knob(ui, ctx, P::DynTimeMs, "TIME", BAUHAUS_YELLOW, 80.0);
                bauhaus_knob(ui, ctx, P::DynLowHz, "LOW BAND", INK_BLACK, 80.0);
                bauhaus_knob(ui, ctx, P::DynHighHz, "HIGH BAND", INK_BLACK, 80.0);
            });
        }
        3 => {
            // EXTRACT: Spectral Extraction
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                bauhaus_knob(ui, ctx, P::ExtBalance, "STEADY ↔ TRANS", BAUHAUS_YELLOW, 92.0);
                bauhaus_knob(ui, ctx, P::ExtSteadDev, "STEADY DEV", BAUHAUS_BLUE, 92.0);
                bauhaus_knob(ui, ctx, P::ExtTransDev, "TRANS DEV", BAUHAUS_RED, 92.0);
                bauhaus_knob(ui, ctx, P::ExtFrames, "FRAMES", INK_BLACK, 92.0);
            });
        }
        4 => {
            // BINAURAL: KEMAR HRTF
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                bauhaus_knob(ui, ctx, P::BinAzimuth, "AZIMUTH", BAUHAUS_RED, 92.0);
                bauhaus_knob(ui, ctx, P::BinOrbitHz, "ORBIT SPEED", BAUHAUS_BLUE, 92.0);
                bauhaus_knob(ui, ctx, P::BinWidth, "WIDTH", BAUHAUS_YELLOW, 92.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    bauhaus_stepper(ui, ctx, P::BinElevation, "ELEVATION", &ELEVATION_NAMES, 160.0);
                });
            });
        }
        5 => {
            // CONVOLVE: Spectral Convolution & Ring-Convolve
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.vertical(|ui| {
                    ui.add_space(4.0);
                    bauhaus_stepper(ui, ctx, P::ConvSource, "IMPULSE", &CONVOLVE_SOURCE_NAMES, 165.0);
                    ui.add_space(8.0);
                    bauhaus_toggle(ui, ctx, P::ConvRingMod, "RING-CONVOLVE", BAUHAUS_RED, 165.0);
                    ui.add_space(6.0);
                    bauhaus_toggle(ui, ctx, P::ConvBrighten, "BRIGHTEN +6dB", BAUHAUS_YELLOW, 165.0);
                });
                ui.add_space(12.0);
                bauhaus_knob(ui, ctx, P::ConvDelayMs, "DELAY / PITCH", BAUHAUS_BLUE, 90.0);
                bauhaus_knob(ui, ctx, P::ConvDecay, "DENSITY", INK_BLACK, 90.0);
            });
        }
        _ => {
            // VARISPEED: Windowed-Sinc Varispeed
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                bauhaus_knob(ui, ctx, P::VariPitch, "PITCH / RATE", BAUHAUS_YELLOW, 88.0);
                bauhaus_knob(ui, ctx, P::VariLfoRate, "LFO RATE", BAUHAUS_BLUE, 88.0);
                bauhaus_knob(ui, ctx, P::VariLfoDepth, "LFO DEPTH", BAUHAUS_BLUE, 88.0);
                bauhaus_knob(ui, ctx, P::VariFeedback, "FEEDBACK", BAUHAUS_RED, 88.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(16.0);
                    bauhaus_stepper(ui, ctx, P::VariQuality, "SINC QUALITY", &VARISPEED_QUALITY_NAMES, 145.0);
                });
            });
        }
    }
}

/// Custom tactile Bauhaus rotary knob with generous hit area (includes label + value).
fn bauhaus_knob(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    id: P,
    label: &str,
    accent: Color32,
    width: f32,
) {
    let height = 98.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let norm = (ctx.get_param(id) as f32).clamp(0.0, 1.0);

    // Drag interaction (vertical drag + shift fine-tune + double-click reset)
    if resp.drag_started() {
        ctx.begin_edit(id);
    }
    if resp.dragged() {
        let sens = if ui.input(|i| i.modifiers.shift) { 0.0012 } else { 0.0055 };
        let next = (norm - resp.drag_delta().y * sens).clamp(0.0, 1.0);
        ctx.set_param(id, next as f64);
    }
    if resp.drag_stopped() {
        ctx.end_edit(id);
    }
    if resp.double_clicked() {
        let pid: u32 = id.into();
        if let Some(info) = ctx.params().param_infos().into_iter().find(|p| p.id == pid) {
            ctx.begin_edit(id);
            ctx.set_param(id, info.default_plain);
            ctx.end_edit(id);
        }
    }

    let p = ui.painter();
    let radius = (width * 0.34).min(26.0);
    let center = Pos2::new(rect.center().x, rect.top() + radius + 12.0);

    // Track arc (270 deg sweep: 135° to 405°)
    let start_ang = 135.0_f32.to_radians();
    let sweep = 270.0_f32.to_radians();
    draw_arc(p, center, radius + 4.5, start_ang, start_ang + sweep, 3.0, GRID_LINE);
    if norm > 0.002 {
        draw_arc(p, center, radius + 4.5, start_ang, start_ang + sweep * norm, 3.5, accent);
    }

    // Solid Bauhaus dial face
    p.circle_filled(center, radius, BG_PAPER);
    p.circle_stroke(center, radius, Stroke::new(1.8_f32, INK_BLACK));

    // Crisp pointer line
    let ang = start_ang + sweep * norm;
    let p_in = Pos2::new(center.x + (radius * 0.25) * ang.cos(), center.y + (radius * 0.25) * ang.sin());
    let p_out = Pos2::new(center.x + (radius * 0.85) * ang.cos(), center.y + (radius * 0.85) * ang.sin());
    p.line_segment([p_in, p_out], Stroke::new(2.4_f32, INK_BLACK));
    p.circle_filled(center, 2.5, accent);

    // Formatted plain value + uppercase label (truce's "%" formatter multiplies by 100,
    // while our % parameters are already in plain 0..100 / -100..100 range).
    let pid: u32 = id.into();
    let plain = ctx.params().get_plain(pid).unwrap_or(norm as f64);
    let is_pct = ctx
        .params()
        .param_infos()
        .into_iter()
        .find(|p| p.id == pid)
        .map(|p| matches!(p.unit, ParamUnit::Percent))
        .unwrap_or(false);
    let val_str = if is_pct {
        format!("{:.0}%", plain)
    } else {
        ctx.params()
            .format_value(pid, plain)
            .unwrap_or_else(|| format!("{:.1}", plain))
    };
    p.text(
        Pos2::new(rect.center().x, center.y + radius + 14.0),
        Align2::CENTER_CENTER,
        val_str,
        FontId::monospace(10.5),
        INK_BLACK,
    );
    p.text(
        Pos2::new(rect.center().x, center.y + radius + 28.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(9.5),
        INK_MUTED,
    );
}

fn draw_arc(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    width: f32,
    color: Color32,
) {
    let steps = 28;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    p.add(egui::Shape::line(pts, Stroke::new(width, color)));
}

/// Bauhaus multi-position selector: supports click to cycle AND vertical drag (1 notch per step).
fn bauhaus_stepper(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    id: P,
    label: &str,
    options: &[&str],
    width: f32,
) {
    let count = options.len().max(1);
    let norm = (ctx.get_param(id) as f32).clamp(0.0, 1.0);
    let cur = ((norm * (count - 1) as f32).round() as usize).min(count - 1);

    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 32.0), Sense::click_and_drag());
    let p = ui.painter();

    let bg = if resp.hovered() {
        Color32::from_rgb(236, 232, 224)
    } else {
        BG_PAPER
    };
    p.rect_filled(rect, CornerRadius::same(2), bg);
    p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.2_f32, INK_BLACK), StrokeKind::Inside);

    p.text(
        Pos2::new(rect.left() + 8.0, rect.top() + 9.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(8.5),
        INK_MUTED,
    );
    p.text(
        Pos2::new(rect.left() + 8.0, rect.bottom() - 10.0),
        Align2::LEFT_CENTER,
        options[cur],
        FontId::proportional(11.5),
        INK_BLACK,
    );
    // Step indicator dots on right
    p.text(
        Pos2::new(rect.right() - 8.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{}/{}", cur + 1, count),
        FontId::monospace(9.5),
        BAUHAUS_BLUE,
    );

    if resp.clicked() {
        let next = (cur + 1) % count;
        let next_norm = if count > 1 { next as f64 / (count - 1) as f64 } else { 0.0 };
        ctx.begin_edit(id);
        ctx.set_param(id, next_norm);
        ctx.end_edit(id);
    } else if resp.dragged() {
        let dy = resp.drag_delta().y;
        if dy.abs() > 8.0 {
            let delta: isize = if dy < 0.0 { 1 } else { -1 };
            let next = ((cur as isize + delta).clamp(0, (count - 1) as isize)) as usize;
            let next_norm = if count > 1 { next as f64 / (count - 1) as f64 } else { 0.0 };
            ctx.begin_edit(id);
            ctx.set_param(id, next_norm);
            ctx.end_edit(id);
        }
    }
}

/// Bauhaus geometric toggle button with generous hit area.
fn bauhaus_toggle(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    id: P,
    label: &str,
    accent: Color32,
    width: f32,
) {
    let on = ctx.get_param(id) >= 0.5;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, 28.0), Sense::click());
    let p = ui.painter();

    if on {
        p.rect_filled(rect, CornerRadius::same(2), accent);
        p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.2_f32, INK_BLACK), StrokeKind::Inside);
    } else {
        let bg = if resp.hovered() {
            Color32::from_rgb(236, 232, 224)
        } else {
            BG_PAPER
        };
        p.rect_filled(rect, CornerRadius::same(2), bg);
        p.rect_stroke(rect, CornerRadius::same(2), Stroke::new(1.2_f32, GRID_LINE), StrokeKind::Inside);
    }

    let text_col = if on && accent != BAUHAUS_YELLOW {
        BG_PAPER
    } else {
        INK_BLACK
    };
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(10.5),
        text_col,
    );

    if resp.clicked() {
        ctx.begin_edit(id);
        ctx.set_param(id, if on { 0.0 } else { 1.0 });
        ctx.end_edit(id);
    }
}
