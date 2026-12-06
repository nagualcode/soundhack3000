//! Modern Bauhaus × Classic SoundHack egui interface for SoundHack 3000.
//!
//! Visual tribute to Tom Erbe's original SoundHack plugins (`++bubbler`, `++pitchdelay`,
//! `++matrix`, `++phasor`) and iconic open-ring SoundHack logo:
//! - Crisp light paper canvas (#F7F6F2) & matte ink black (#121214) structural rings/pills
//! - Iconic SoundHack open-ring logo emblem + double-bordered pill title bar
//! - Original SoundHack organic pastel palette per processor & knob position
//!   (terracotta peach -> sage green -> turquoise -> periwinkle lavender)
//! - Signature SoundHack open-ring rotary knobs with orbiting pastel indicator dot
//! - Rounded pill toggles & steppers, live visualizer, and large FREEZE / PANIC controls

use std::sync::Arc;
use egui::{self, Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use truce::prelude::*;
use truce_egui::EguiEditor;

use crate::dsp::{SPECTRUM_BARS, UiTelemetry};
use crate::params::*;
use crate::presets::{FACTORY_PRESETS, apply_preset};

pub const EDITOR_WIDTH: u32 = 900;
pub const EDITOR_HEIGHT: u32 = 488;

// SoundHack × Modern Bauhaus Palette (sampled from original SoundHack plugin UIs)
const BG_PAPER: Color32 = Color32::from_rgb(246, 245, 241);      // #F6F5F1 clean archival white
const BG_CARD: Color32 = Color32::from_rgb(255, 255, 255);       // #FFFFFF crisp card surface
const BG_SCOPE: Color32 = Color32::from_rgb(18, 19, 21);         // #121315 deep matte scope
const INK_BLACK: Color32 = Color32::from_rgb(18, 18, 20);        // #121214 primary ink
const INK_MUTED: Color32 = Color32::from_rgb(104, 102, 98);      // #686662 secondary ink
const KNOB_DISC: Color32 = Color32::from_rgb(152, 152, 154);     // #98989A SoundHack grey dial core

// Original SoundHack pastel control tones
const SH_TURQUOISE: Color32 = Color32::from_rgb(126, 201, 201);  // #7EC9C9 ++bubbler cyan
const SH_ROSE: Color32 = Color32::from_rgb(201, 93, 139);        // #C95D8B ++pitchdelay rose
const SH_TERRACOTTA: Color32 = Color32::from_rgb(164, 93, 84);   // #A45D54 ++matrix terracotta
const SH_SAGE: Color32 = Color32::from_rgb(146, 194, 150);       // #92C296 knob sage green
const SH_TEAL: Color32 = Color32::from_rgb(30, 132, 168);        // #1E84A8 ++phasor ocean blue
const SH_LAVENDER: Color32 = Color32::from_rgb(150, 162, 214);   // #96A2D6 knob periwinkle
const SH_PEACH: Color32 = Color32::from_rgb(200, 155, 130);      // #C89B82 knob warm peach
const SH_ALERT_RED: Color32 = Color32::from_rgb(204, 68, 58);    // #CC443A freeze/panic active

const MODULE_COLORS: [Color32; 7] = [
    SH_TURQUOISE,  // 0: PVOC
    SH_ROSE,       // 1: MUTATE
    SH_TERRACOTTA, // 2: DYNAMICS
    SH_SAGE,       // 3: EXTRACT
    SH_TEAL,       // 4: BINAURAL
    SH_LAVENDER,   // 5: CONVOLVE
    SH_PEACH,      // 6: VARISPEED
];

use Soundhack3000ParamsParamId as P;

/// Smoothly interpolate the iconic SoundHack knob dot color across normalized value [0..1]:
/// Peach (#C89B82) -> Sage (#92C296) -> Turquoise (#7EC9C9) -> Periwinkle Lavender (#96A2D6)
fn soundhack_dot_color(norm: f32) -> Color32 {
    let t = norm.clamp(0.0, 1.0);
    let lerp = |a: Color32, b: Color32, u: f32| -> Color32 {
        Color32::from_rgb(
            (a.r() as f32 + (b.r() as f32 - a.r() as f32) * u) as u8,
            (a.g() as f32 + (b.g() as f32 - a.g() as f32) * u) as u8,
            (a.b() as f32 + (b.b() as f32 - a.b() as f32) * u) as u8,
        )
    };
    if t < 0.35 {
        lerp(SH_PEACH, SH_SAGE, t / 0.35)
    } else if t < 0.70 {
        lerp(SH_SAGE, SH_TURQUOISE, (t - 0.35) / 0.35)
    } else {
        lerp(SH_TURQUOISE, SH_LAVENDER, (t - 0.70) / 0.30)
    }
}

pub fn create_editor(
    params: Arc<Soundhack3000Params>,
    telemetry: Arc<UiTelemetry>,
) -> Box<dyn Editor> {
    let mut selected_preset: Option<usize> = None;

    let editor = EguiEditor::new(
        params,
        (EDITOR_WIDTH, EDITOR_HEIGHT),
        move |ui: &mut egui::Ui, ctx: &PluginContext<Soundhack3000Params>| {
            let visuals = ui.visuals_mut();
            visuals.override_text_color = Some(INK_BLACK);
            visuals.panel_fill = BG_PAPER;
            visuals.window_fill = BG_CARD;
            visuals.extreme_bg_color = BG_PAPER;
            visuals.widgets.noninteractive.bg_fill = BG_CARD;
            visuals.widgets.inactive.weak_bg_fill = BG_CARD;
            visuals.widgets.inactive.bg_fill = BG_CARD;
            visuals.widgets.inactive.bg_stroke = Stroke::new(1.5_f32, INK_BLACK);
            visuals.widgets.hovered.weak_bg_fill = Color32::from_rgb(236, 235, 230);
            visuals.widgets.hovered.bg_fill = Color32::from_rgb(236, 235, 230);
            visuals.widgets.hovered.bg_stroke = Stroke::new(1.8_f32, INK_BLACK);
            visuals.widgets.active.weak_bg_fill = BG_PAPER;
            visuals.widgets.active.bg_fill = BG_PAPER;
            visuals.widgets.open.weak_bg_fill = BG_CARD;
            visuals.widgets.open.bg_fill = BG_CARD;

            let full_rect = ui.max_rect();
            ui.painter().rect_filled(full_rect, 0.0, BG_PAPER);

            let pad = 14.0;
            let inner = full_rect.shrink(pad);
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner));

            let proc_idx = ctx.processor.value().clamp(0, 6) as usize;
            let mod_color = MODULE_COLORS[proc_idx];

            // ── 1. HEADER BAR: SoundHack Emblem + Pill Title + Presets + Meters + PANIC ──
            draw_header(&mut ui, ctx, &telemetry, proc_idx, mod_color, &mut selected_preset);
            ui.add_space(10.0);

            // ── 2. 7-PROCESSOR MODULE SELECTOR ──
            draw_processor_tabs(&mut ui, ctx);
            ui.add_space(10.0);

            // ── 3. MIDDLE ROW: Visualizer (left) + Global / Freeze Performance (right) ──
            ui.horizontal(|ui| {
                let viz_size = Vec2::new(556.0, 174.0);
                draw_visualizer(ui, ctx, &telemetry, proc_idx, mod_color, viz_size);

                ui.add_space(12.0);

                let right_w = (inner.width() - 556.0 - 12.0).max(260.0);
                draw_global_performance_panel(ui, ctx, proc_idx, mod_color, Vec2::new(right_w, 174.0));
            });

            ui.add_space(10.0);

            // ── 4. ACTIVE PROCESSOR PARAMETER DECK ──
            let deck_h = (inner.bottom() - ui.cursor().top()).max(162.0);
            draw_processor_deck(&mut ui, ctx, proc_idx, mod_color, Vec2::new(inner.width(), deck_h));

            ui.ctx().request_repaint();
        },
    );

    Box::new(editor)
}

/// Draw the iconic SoundHack open-ring emblem (tribute to `logo.jpg`).
fn draw_soundhack_logo(p: &egui::Painter, center: Pos2, radius: f32, accent: Color32) {
    // Thick outer black ring open at top-right (~-65° to ~-15° in screen coords)
    let start = (-10.0_f32).to_radians();
    let end = (290.0_f32).to_radians();
    draw_arc_rounded(p, center, radius, start, end, radius * 0.34, INK_BLACK);

    // Floating white/accent dot in the top-right gap (-40 deg)
    let dot_ang = (-40.0_f32).to_radians();
    let dot_pos = Pos2::new(
        center.x + radius * dot_ang.cos(),
        center.y + radius * dot_ang.sin(),
    );
    let dot_r = radius * 0.22;
    p.circle_filled(dot_pos, dot_r, accent);
    p.circle_stroke(dot_pos, dot_r, Stroke::new(1.8_f32, INK_BLACK));

    // Inner white circle with black outline and iconic "0"
    let inner_r = radius * 0.56;
    p.circle_filled(center, inner_r, BG_CARD);
    p.circle_stroke(center, inner_r, Stroke::new(1.8_f32, INK_BLACK));
    p.text(
        Pos2::new(center.x, center.y + 0.5),
        Align2::CENTER_CENTER,
        "0",
        FontId::proportional(radius * 0.72),
        INK_BLACK,
    );
}

fn draw_header(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    telemetry: &UiTelemetry,
    proc_idx: usize,
    mod_color: Color32,
    selected_preset: &mut Option<usize>,
) {
    let h = 44.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), h), Sense::hover());
    let p = ui.painter();

    // Bottom crisp rule
    p.line_segment(
        [Pos2::new(rect.left(), rect.bottom()), Pos2::new(rect.right(), rect.bottom())],
        Stroke::new(1.8_f32, INK_BLACK),
    );

    // 1. Iconic SoundHack logo emblem (homage to logo.jpg)
    let cy = rect.center().y - 2.0;
    draw_soundhack_logo(p, Pos2::new(rect.left() + 18.0, cy), 15.5, mod_color);

    // 2. Classic SoundHack double-bordered pill header: [soundhack (pastel)] [++MODULE / 3000 (black)]
    let pill_rect = Rect::from_min_size(Pos2::new(rect.left() + 44.0, cy - 16.0), Vec2::new(340.0, 32.0));
    p.rect_filled(pill_rect, CornerRadius::same(16), BG_CARD);
    p.rect_stroke(pill_rect, CornerRadius::same(16), Stroke::new(2.0_f32, INK_BLACK), StrokeKind::Inside);

    let inner_pill = pill_rect.shrink(3.5);
    p.rect_filled(inner_pill, CornerRadius::same(13), INK_BLACK);

    // Left colored capsule ("soundhack") matching ++bubbler / ++pitchdelay / ++phasor
    let left_cap = Rect::from_min_size(inner_pill.min, Vec2::new(124.0, inner_pill.height()));
    p.rect_filled(left_cap, CornerRadius::same(13), mod_color);

    let left_txt_col = if mod_color == SH_TEAL || mod_color == SH_TERRACOTTA || mod_color == SH_ROSE {
        BG_CARD
    } else {
        INK_BLACK
    };
    p.text(
        left_cap.center(),
        Align2::CENTER_CENTER,
        "soundhack",
        FontId::proportional(15.5),
        left_txt_col,
    );

    // Right dark half: "++<active module>  3000"
    let mod_tag = format!("++{}  3000", PROCESSOR_NAMES[proc_idx].to_lowercase());
    p.text(
        Pos2::new(left_cap.right() + 12.0, inner_pill.center().y),
        Align2::LEFT_CENTER,
        mod_tag,
        FontId::proportional(14.5),
        BG_CARD,
    );

    // 3. Right controls: Preset selector + SoundHack circular I/O meters + PANIC pill
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_max(
        Pos2::new(rect.right() - 424.0, rect.top() + 5.0),
        Pos2::new(rect.right(), rect.bottom() - 6.0),
    )));
    child.horizontal(|ui| {
        let cur_label = selected_preset
            .and_then(|i| FACTORY_PRESETS.get(i))
            .map(|pr| format!("{} — {}", pr.category, pr.name))
            .unwrap_or_else(|| "Presets (16)".to_string());

        egui::ComboBox::from_id_salt("sh3k_presets")
            .selected_text(egui::RichText::new(cur_label).size(11.5).color(INK_BLACK))
            .width(226.0)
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

        let in_rms = UiTelemetry::load_f32(&telemetry.in_rms);
        let out_rms = UiTelemetry::load_f32(&telemetry.out_rms);
        draw_mini_meter(ui, "IN", in_rms, SH_SAGE);
        ui.add_space(4.0);
        draw_mini_meter(ui, "OUT", out_rms, SH_TURQUOISE);

        ui.add_space(10.0);

        // PANIC pill button
        let panic_on = ctx.panic.value();
        let (prect, presp) = ui.allocate_exact_size(Vec2::new(66.0, 26.0), Sense::click());
        let bg = if panic_on { SH_ALERT_RED } else { INK_BLACK };
        ui.painter().rect_filled(prect, CornerRadius::same(13), bg);
        ui.painter().text(
            prect.center(),
            Align2::CENTER_CENTER,
            "PANIC",
            FontId::proportional(11.0),
            BG_CARD,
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
    p.rect_filled(bar_rect, CornerRadius::same(4), INK_BLACK);
    let db = 20.0 * rms.max(1e-5).log10();
    let frac = ((db + 60.0) / 60.0).clamp(0.0, 1.0);
    if frac > 0.02 {
        let fill = Rect::from_min_max(
            bar_rect.min + Vec2::splat(1.5),
            Pos2::new(
                bar_rect.left() + 1.5 + (bar_rect.width() - 3.0) * frac,
                bar_rect.max.y - 1.5,
            ),
        );
        p.rect_filled(fill, CornerRadius::same(2), if frac > 0.92 { SH_ALERT_RED } else { color });
    }
}

fn draw_processor_tabs(ui: &mut egui::Ui, ctx: &PluginContext<Soundhack3000Params>) {
    let active = ctx.processor.value().clamp(0, 6) as usize;
    let total_w = ui.available_width();
    let gap = 6.0;
    let tab_w = (total_w - gap * 6.0) / 7.0;
    let tab_h = 44.0;

    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = gap;
        for i in 0..7 {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(tab_w, tab_h), Sense::click());
            let is_active = i == active;
            let accent = MODULE_COLORS[i];

            let p = ui.painter();
            if is_active {
                p.rect_filled(rect, CornerRadius::same(10), INK_BLACK);
                let strip = Rect::from_min_size(
                    Pos2::new(rect.left() + 8.0, rect.top() + 3.0),
                    Vec2::new(rect.width() - 16.0, 4.0),
                );
                p.rect_filled(strip, CornerRadius::same(2), accent);
            } else {
                let bg = if resp.hovered() {
                    Color32::from_rgb(236, 235, 230)
                } else {
                    BG_CARD
                };
                p.rect_filled(rect, CornerRadius::same(10), bg);
                p.rect_stroke(rect, CornerRadius::same(10), Stroke::new(1.4_f32, INK_BLACK), StrokeKind::Inside);
                // Signature SoundHack pastel dot with black ring
                let dot_c = Pos2::new(rect.left() + 12.0, rect.top() + 12.0);
                p.circle_filled(dot_c, 4.0, accent);
                p.circle_stroke(dot_c, 4.0, Stroke::new(1.2_f32, INK_BLACK));
            }

            let title_col = if is_active { BG_CARD } else { INK_BLACK };
            let sub_col = if is_active {
                Color32::from_rgb(196, 194, 188)
            } else {
                INK_MUTED
            };

            p.text(
                Pos2::new(rect.center().x, rect.top() + 18.0),
                Align2::CENTER_CENTER,
                PROCESSOR_NAMES[i],
                FontId::proportional(12.0),
                title_col,
            );
            p.text(
                Pos2::new(rect.center().x, rect.top() + 33.0),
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
    mod_color: Color32,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();

    p.rect_filled(rect, CornerRadius::same(8), BG_SCOPE);
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.8_f32, INK_BLACK), StrokeKind::Inside);

    for g in 1..4 {
        let y = rect.top() + rect.height() * (g as f32) * 0.25;
        p.line_segment(
            [Pos2::new(rect.left() + 10.0, y), Pos2::new(rect.right() - 10.0, y)],
            Stroke::new(0.6_f32, Color32::from_rgb(44, 46, 50)),
        );
    }

    match proc_idx {
        4 => {
            // KEMAR Binaural 360° radar
            let center = rect.center();
            let radius = rect.height() * 0.39;
            p.circle_stroke(center, radius, Stroke::new(1.4_f32, Color32::from_rgb(76, 78, 84)));
            p.circle_stroke(center, radius * 0.55, Stroke::new(0.8_f32, Color32::from_rgb(56, 58, 64)));
            p.line_segment(
                [Pos2::new(center.x - radius - 10.0, center.y), Pos2::new(center.x + radius + 10.0, center.y)],
                Stroke::new(0.8_f32, Color32::from_rgb(60, 62, 68)),
            );
            p.line_segment(
                [Pos2::new(center.x, center.y - radius - 10.0), Pos2::new(center.x, center.y + radius + 10.0)],
                Stroke::new(0.8_f32, Color32::from_rgb(60, 62, 68)),
            );

            p.circle_filled(center, 11.0, BG_CARD);
            p.circle_filled(Pos2::new(center.x, center.y - 12.0), 3.0, SH_SAGE);

            let az = UiTelemetry::load_f32(&telemetry.live_azimuth);
            let elev = ctx.bin_elevation.value();
            let elev_r = match elev {
                0 => radius * 0.65,
                2 => radius * 0.96,
                _ => radius * 0.82,
            };
            let rad = (az - 90.0).to_radians();
            let src_pos = Pos2::new(center.x + elev_r * rad.cos(), center.y + elev_r * rad.sin());
            p.line_segment([center, src_pos], Stroke::new(2.0_f32, SH_TURQUOISE));
            p.circle_filled(src_pos, 8.5, SH_ROSE);
            p.circle_stroke(src_pos, 12.0, Stroke::new(1.5_f32, SH_PEACH));

            p.text(
                Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
                Align2::LEFT_CENTER,
                format!("KEMAR HRTF  AZ {:05.1}°  {}", az, ELEVATION_NAMES[elev.clamp(0, 2) as usize]),
                FontId::monospace(11.0),
                BG_CARD,
            );
        }
        6 => {
            // Windowed-Sinc Varispeed curve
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
            p.add(egui::Shape::line(pts, Stroke::new(2.4_f32, SH_PEACH)));
            p.text(
                Pos2::new(rect.left() + 14.0, rect.top() + 16.0),
                Align2::LEFT_CENTER,
                format!(
                    "WINDOWED-SINC VARISPEED   RATE {:.3}x   QUALITY {}",
                    rate,
                    VARISPEED_QUALITY_NAMES[ctx.vari_quality.value().clamp(0, 2) as usize]
                ),
                FontId::monospace(11.0),
                BG_CARD,
            );
        }
        _ => {
            // Live 64-band spectrum analyzer colored with the active module's pastel tone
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
                    SH_ROSE
                } else if v > 0.78 {
                    SH_PEACH
                } else {
                    mod_color
                };
                p.rect_filled(bar, 1.0, col);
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
                if frozen { SH_ROSE } else { BG_CARD },
            );
        }
    }
}

fn draw_global_performance_panel(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    proc_idx: usize,
    mod_color: Color32,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), BG_CARD);
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.8_f32, INK_BLACK), StrokeKind::Inside);

    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect.shrink(10.0)));

    child.vertical(|ui| {
        ui.horizontal(|ui| {
            // Left: Large iconic circular FREEZE / CAPTURE button with SoundHack thick black ring
            let freeze_on = ctx.freeze.value();
            let btn_size = Vec2::new(88.0, 102.0);
            let (brect, bresp) = ui.allocate_exact_size(btn_size, Sense::click());
            let center = Pos2::new(brect.center().x, brect.top() + 40.0);
            let radius = 31.0;

            let fill = if freeze_on {
                SH_ALERT_RED
            } else if bresp.hovered() {
                SH_ROSE
            } else {
                mod_color
            };
            ui.painter().circle_filled(center, radius, fill);
            ui.painter().circle_stroke(center, radius, Stroke::new(3.5_f32, INK_BLACK));

            let label_txt = match proc_idx {
                1 => "CAPTURE",
                5 => "CAP IR",
                _ => "FREEZE",
            };
            let txt_col = if freeze_on || fill == SH_ROSE || fill == SH_TEAL || fill == SH_TERRACOTTA {
                BG_CARD
            } else {
                INK_BLACK
            };
            ui.painter().text(
                center,
                Align2::CENTER_CENTER,
                if freeze_on { "HELD" } else { label_txt },
                FontId::proportional(11.5),
                txt_col,
            );
            ui.painter().text(
                Pos2::new(center.x, brect.bottom() - 8.0),
                Align2::CENTER_CENTER,
                if freeze_on { "ACTIVE" } else { "HOLD / LOCK" },
                FontId::proportional(9.5),
                if freeze_on { SH_ALERT_RED } else { INK_MUTED },
            );

            if bresp.clicked() {
                ctx.begin_edit(P::Freeze);
                ctx.set_param(P::Freeze, if freeze_on { 0.0 } else { 1.0 });
                ctx.end_edit(P::Freeze);
            }

            ui.add_space(10.0);

            soundhack_knob(ui, ctx, P::Mix, "mix", 86.0);
            ui.add_space(4.0);
            soundhack_knob(ui, ctx, P::OutputGain, "output", 86.0);
        });

        ui.add_space(10.0);

        ui.horizontal(|ui| {
            soundhack_stepper(ui, ctx, P::FftSize, "FFT", &FFT_SIZE_NAMES, 132.0);
            ui.add_space(8.0);
            soundhack_stepper(ui, ctx, P::Window, "WINDOW", &WINDOW_NAMES, 144.0);
        });
    });
}

fn draw_processor_deck(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    proc_idx: usize,
    mod_color: Color32,
    size: Vec2,
) {
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(8), BG_CARD);
    p.rect_stroke(rect, CornerRadius::same(8), Stroke::new(1.8_f32, INK_BLACK), StrokeKind::Inside);

    // Classic SoundHack dark header bar with pastel module accent pill
    let strip = Rect::from_min_size(rect.min, Vec2::new(rect.width(), 28.0));
    p.rect_filled(
        strip,
        CornerRadius { nw: 8, ne: 8, sw: 0, se: 0 },
        INK_BLACK,
    );
    let badge = Rect::from_min_size(
        Pos2::new(strip.left() + 8.0, strip.top() + 5.0),
        Vec2::new(28.0, 18.0),
    );
    p.rect_filled(badge, CornerRadius::same(9), mod_color);
    let badge_txt = if mod_color == SH_TEAL || mod_color == SH_TERRACOTTA || mod_color == SH_ROSE {
        BG_CARD
    } else {
        INK_BLACK
    };
    p.text(
        badge.center(),
        Align2::CENTER_CENTER,
        format!("0{}", proc_idx + 1),
        FontId::monospace(10.5),
        badge_txt,
    );
    p.text(
        Pos2::new(badge.right() + 10.0, strip.center().y),
        Align2::LEFT_CENTER,
        format!(
            "++{}  —  {}",
            PROCESSOR_NAMES[proc_idx].to_lowercase(),
            PROCESSOR_SUBTITLES[proc_idx].to_uppercase()
        ),
        FontId::monospace(11.5),
        BG_CARD,
    );

    let body = Rect::from_min_max(
        Pos2::new(rect.left() + 14.0, strip.bottom() + 14.0),
        Pos2::new(rect.right() - 14.0, rect.bottom() - 10.0),
    );
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body));

    match proc_idx {
        0 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                soundhack_knob(ui, ctx, P::PvocPitch, "pitch shift", 92.0);
                soundhack_knob(ui, ctx, P::PvocSmear, "smear", 92.0);
                soundhack_knob(ui, ctx, P::PvocGateRatio, "gate mask", 92.0);
                soundhack_knob(ui, ctx, P::PvocMinAmp, "min amp", 92.0);
                ui.add_space(12.0);
                ui.vertical(|ui| {
                    ui.add_space(26.0);
                    soundhack_toggle(ui, ctx, P::PvocPhaseLock, "phase lock", mod_color, 134.0);
                });
            });
        }
        1 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 14.0;
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    soundhack_stepper(ui, ctx, P::MutType, "MUTATION", &MUTATE_TYPE_NAMES, 158.0);
                    ui.add_space(8.0);
                    soundhack_stepper(ui, ctx, P::MutSource, "TARGET", &MUTATE_SOURCE_NAMES, 158.0);
                    ui.add_space(8.0);
                    soundhack_toggle(ui, ctx, P::MutAbsolute, "absolute mode", mod_color, 158.0);
                });
                ui.add_space(8.0);
                soundhack_knob(ui, ctx, P::MutOmega, "omega", 90.0);
                soundhack_knob(ui, ctx, P::MutPersist, "persistence", 90.0);
                soundhack_knob(ui, ctx, P::MutDeltaEmph, "delta emph", 90.0);
                soundhack_knob(ui, ctx, P::MutDelayMs, "self delay", 90.0);
            });
        }
        2 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    soundhack_stepper(ui, ctx, P::DynMode, "MODE", &DYNAMICS_MODE_NAMES, 148.0);
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        soundhack_toggle(ui, ctx, P::DynBelow, "below", mod_color, 70.0);
                        soundhack_toggle(ui, ctx, P::DynRelative, "rel", SH_SAGE, 70.0);
                    });
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        soundhack_toggle(ui, ctx, P::DynAverage, "avg 4f", SH_TURQUOISE, 70.0);
                        soundhack_toggle(ui, ctx, P::DynGroup, "1/3 oct", SH_LAVENDER, 70.0);
                    });
                });
                ui.add_space(6.0);
                soundhack_knob(ui, ctx, P::DynThresh, "threshold", 84.0);
                soundhack_knob(ui, ctx, P::DynFactor, "factor", 84.0);
                soundhack_knob(ui, ctx, P::DynTimeMs, "time", 84.0);
                soundhack_knob(ui, ctx, P::DynLowHz, "low band", 84.0);
                soundhack_knob(ui, ctx, P::DynHighHz, "high band", 84.0);
            });
        }
        3 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 20.0;
                soundhack_knob(ui, ctx, P::ExtBalance, "steady ↔ trans", 96.0);
                soundhack_knob(ui, ctx, P::ExtSteadDev, "steady dev", 96.0);
                soundhack_knob(ui, ctx, P::ExtTransDev, "trans dev", 96.0);
                soundhack_knob(ui, ctx, P::ExtFrames, "frames", 96.0);
            });
        }
        4 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 18.0;
                soundhack_knob(ui, ctx, P::BinAzimuth, "azimuth", 96.0);
                soundhack_knob(ui, ctx, P::BinOrbitHz, "orbit speed", 96.0);
                soundhack_knob(ui, ctx, P::BinWidth, "width", 96.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(26.0);
                    soundhack_stepper(ui, ctx, P::BinElevation, "ELEVATION", &ELEVATION_NAMES, 162.0);
                });
            });
        }
        5 => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                ui.vertical(|ui| {
                    ui.add_space(2.0);
                    soundhack_stepper(ui, ctx, P::ConvSource, "IMPULSE", &CONVOLVE_SOURCE_NAMES, 168.0);
                    ui.add_space(8.0);
                    soundhack_toggle(ui, ctx, P::ConvRingMod, "ring-convolve", SH_ROSE, 168.0);
                    ui.add_space(6.0);
                    soundhack_toggle(ui, ctx, P::ConvBrighten, "brighten +6dB", mod_color, 168.0);
                });
                ui.add_space(12.0);
                soundhack_knob(ui, ctx, P::ConvDelayMs, "delay / pitch", 94.0);
                soundhack_knob(ui, ctx, P::ConvDecay, "density", 94.0);
            });
        }
        _ => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.0;
                soundhack_knob(ui, ctx, P::VariPitch, "pitch / rate", 92.0);
                soundhack_knob(ui, ctx, P::VariLfoRate, "lfo rate", 92.0);
                soundhack_knob(ui, ctx, P::VariLfoDepth, "lfo depth", 92.0);
                soundhack_knob(ui, ctx, P::VariFeedback, "feedback", 92.0);
                ui.add_space(10.0);
                ui.vertical(|ui| {
                    ui.add_space(26.0);
                    soundhack_stepper(ui, ctx, P::VariQuality, "SINC QUALITY", &VARISPEED_QUALITY_NAMES, 148.0);
                });
            });
        }
    }
}

/// Signature SoundHack open-ring rotary knob (homage to `++bubbler` / `++pitchdelay` / `++phasor`):
/// Thick black ring with an orbiting gap containing a black-outlined pastel dot, grey inner disc
/// displaying the crisp readout, and bold lowercase label underneath.
fn soundhack_knob(
    ui: &mut egui::Ui,
    ctx: &PluginContext<Soundhack3000Params>,
    id: P,
    label: &str,
    width: f32,
) {
    let height = 104.0;
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(width, height), Sense::click_and_drag());
    let norm = (ctx.get_param(id) as f32).clamp(0.0, 1.0);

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
    let ring_r = (width * 0.36).min(30.0);
    let center = Pos2::new(rect.center().x, rect.top() + ring_r + 8.0);

    // Angle of the orbiting pastel dot (135° to 405°, i.e. 270° sweep)
    let start_ang = 135.0_f32.to_radians();
    let sweep = 270.0_f32.to_radians();
    let dot_ang = start_ang + sweep * norm;
    let gap_half = 24.0_f32.to_radians();

    // Thick black open ring wrapping around the other ~312°
    let arc_start = dot_ang + gap_half;
    let arc_end = dot_ang + core::f32::consts::TAU - gap_half;
    draw_arc_rounded(p, center, ring_r, arc_start, arc_end, 6.0, INK_BLACK);

    // Orbiting pastel indicator dot (color shifts smoothly like original SoundHack plugins!)
    let dot_pos = Pos2::new(center.x + ring_r * dot_ang.cos(), center.y + ring_r * dot_ang.sin());
    let dot_col = soundhack_dot_color(norm);
    p.circle_filled(dot_pos, 5.2, dot_col);
    p.circle_stroke(dot_pos, 5.2, Stroke::new(1.8_f32, INK_BLACK));

    // Inner SoundHack medium-grey disc
    let disc_r = ring_r * 0.64;
    p.circle_filled(center, disc_r, KNOB_DISC);

    // Plain formatted value centered on the dial (crisp white-halo / high-contrast readout)
    let pid: u32 = id.into();
    let plain = ctx.params().get_plain(pid).unwrap_or(norm as f64);
    let is_pct = ctx
        .params()
        .param_infos()
        .into_iter()
        .find(|info| info.id == pid)
        .map(|info| matches!(info.unit, ParamUnit::Percent))
        .unwrap_or(false);
    let val_str = if is_pct {
        format!("{:.0}%", plain)
    } else {
        ctx.params()
            .format_value(pid, plain)
            .unwrap_or_else(|| format!("{:.1}", plain))
    };

    // High-contrast readable pill readout over the center disc
    let readout_rect = Rect::from_center_size(center, Vec2::new(ring_r * 1.65, 18.0));
    p.rect_filled(readout_rect, CornerRadius::same(4), Color32::from_rgba_unmultiplied(255, 255, 255, 220));
    p.text(
        center,
        Align2::CENTER_CENTER,
        val_str,
        FontId::monospace(10.5),
        INK_BLACK,
    );

    // Lowercase bold SoundHack-style label below
    p.text(
        Pos2::new(rect.center().x, center.y + ring_r + 16.0),
        Align2::CENTER_CENTER,
        label,
        FontId::proportional(11.0),
        INK_BLACK,
    );
}

/// Draw a thick rounded-cap arc (used for the SoundHack logo & open-ring knobs).
fn draw_arc_rounded(
    p: &egui::Painter,
    center: Pos2,
    radius: f32,
    start_rad: f32,
    end_rad: f32,
    width: f32,
    color: Color32,
) {
    let steps = 36;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
        let a = start_rad + (end_rad - start_rad) * t;
        pts.push(Pos2::new(center.x + radius * a.cos(), center.y + radius * a.sin()));
    }
    p.add(egui::Shape::line(pts, Stroke::new(width, color)));
    // Rounded end-caps
    let cap_r = width * 0.5;
    let p0 = Pos2::new(center.x + radius * start_rad.cos(), center.y + radius * start_rad.sin());
    let p1 = Pos2::new(center.x + radius * end_rad.cos(), center.y + radius * end_rad.sin());
    p.circle_filled(p0, cap_r, color);
    p.circle_filled(p1, cap_r, color);
}

/// Multi-position rounded pill selector (click to cycle + vertical drag).
fn soundhack_stepper(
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
        Color32::from_rgb(236, 235, 230)
    } else {
        BG_CARD
    };
    p.rect_filled(rect, CornerRadius::same(16), bg);
    p.rect_stroke(rect, CornerRadius::same(16), Stroke::new(1.6_f32, INK_BLACK), StrokeKind::Inside);

    p.text(
        Pos2::new(rect.left() + 12.0, rect.top() + 9.0),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(8.2),
        INK_MUTED,
    );
    p.text(
        Pos2::new(rect.left() + 12.0, rect.bottom() - 10.0),
        Align2::LEFT_CENTER,
        options[cur],
        FontId::proportional(11.2),
        INK_BLACK,
    );
    p.text(
        Pos2::new(rect.right() - 12.0, rect.center().y),
        Align2::RIGHT_CENTER,
        format!("{}/{}", cur + 1, count),
        FontId::monospace(9.5),
        SH_TEAL,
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

/// Classic SoundHack rounded pill toggle button (like `just` / `tempolock` / `LR > MS`).
fn soundhack_toggle(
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
        p.rect_filled(rect, CornerRadius::same(14), accent);
        p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.8_f32, INK_BLACK), StrokeKind::Inside);
    } else {
        let bg = if resp.hovered() {
            Color32::from_rgb(236, 235, 230)
        } else {
            BG_CARD
        };
        p.rect_filled(rect, CornerRadius::same(14), bg);
        p.rect_stroke(rect, CornerRadius::same(14), Stroke::new(1.5_f32, INK_BLACK), StrokeKind::Inside);
    }

    let dark_bg = on && (accent == SH_TEAL || accent == SH_TERRACOTTA || accent == SH_ROSE);
    let text_col = if dark_bg { BG_CARD } else { INK_BLACK };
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
