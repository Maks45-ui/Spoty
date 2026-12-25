//! Finite startup animation and a live Soloist loading view. The mark is seven
//! vector rectangles. No images, videos, render targets or background tasks.
use std::time::Duration;

use egui::{Align2, Color32, Frame, Id, Rect, Ui, pos2, vec2};

use crate::{app::App, i18n::gettext, soloist::Status, theme};

const INTRO_SECONDS: f64 = 1.15;
const HEIGHTS: [f32; 7] = [26.0, 48.0, 70.0, 52.0, 82.0, 46.0, 24.0];

#[derive(Clone, Copy, Default)]
struct Intro {
    since: Option<f64>,
    finished: bool,
}

impl Intro {
    fn visible(&mut self, now: f64, reduced: bool, skip: bool) -> bool {
        if self.finished {
            return false;
        }
        let since = *self.since.get_or_insert(now);
        if reduced || skip || now - since >= INTRO_SECONDS {
            self.finished = true;
            return false;
        }
        true
    }
}

fn reduced(app: &App, ui: &Ui) -> bool {
    app.settings.reduced_glass_effects || crate::motion::reduced(ui.ctx())
}

fn schedule(ui: &Ui, intro: bool) {
    if ui.input(|input| input.viewport().minimized == Some(true)) {
        return;
    }
    let millis = if !ui.input(|input| input.focused) {
        125
    } else if intro {
        16
    } else {
        33
    };
    ui.ctx()
        .request_repaint_after(Duration::from_millis(millis));
}

/// Once per main-window context. Returning from sleep or opening the tray does
/// not restart it. Backend work continues in App::background_frame.
pub(super) fn intro(app: &App, ui: &mut Ui) -> bool {
    if cfg!(test) {
        return false;
    }
    let enabled = !app.offline;
    #[cfg(feature = "demo")]
    let enabled = enabled || app.demo_startup_wave == 1;
    if !enabled {
        return false;
    }
    let now = ui.input(|input| input.time);
    let key = Id::new("spoty-wave-intro");
    let mut state = ui
        .ctx()
        .data(|data| data.get_temp::<Intro>(key))
        .unwrap_or_default();
    let skip = ui.input(|input| input.key_pressed(egui::Key::Escape));
    let visible = state.visible(now, reduced(app, ui), skip);
    ui.ctx().data_mut(|data| data.insert_temp(key, state));
    if !visible {
        return false;
    }
    let progress = ((now - state.since.unwrap_or(now)) / INTRO_SECONDS).clamp(0.0, 1.0) as f32;
    let palette = app.palette;
    egui::CentralPanel::default()
        .frame(Frame::new().fill(palette.window))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            backdrop(ui, rect, palette);
            let scale = (rect.width() / 600.0).clamp(0.65, 1.0);
            let center = rect.center() - vec2(0.0, 12.0);
            let reveal = (progress / 0.28).clamp(0.0, 1.0);
            let fade = reveal * ((1.0 - progress) / 0.20).clamp(0.0, 1.0);
            let rise = 1.0 - (1.0 - reveal).powi(3);
            let logo = pos2(center.x - 90.0 * scale, center.y + (1.0 - rise) * 12.0);
            bars(
                ui,
                logo,
                1.0 * scale,
                palette.accent,
                fade,
                Some((progress, true)),
            );
            ui.painter().text(
                pos2(center.x - 28.0 * scale, center.y - 6.0 * scale),
                Align2::LEFT_CENTER,
                "Spoty",
                theme::semibold(40.0 * scale),
                palette.text.gamma_multiply(fade),
            );
            ui.painter().text(
                pos2(center.x - 26.0 * scale, center.y + 30.0 * scale),
                Align2::LEFT_CENTER,
                gettext(app.locale, "To the rhythm of your day"),
                theme::regular(13.0 * scale),
                palette.secondary.gamma_multiply(fade),
            );
            let button = Rect::from_center_size(
                pos2(rect.center().x, rect.bottom() - 40.0),
                vec2(150.0, 32.0),
            );
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(button));
            if theme::soft_button(
                &mut child,
                &palette,
                None,
                &gettext(app.locale, "Skip"),
                false,
            )
            .clicked()
            {
                state.finished = true;
                ui.ctx().data_mut(|data| data.insert_temp(key, state));
            }
            fastframe_titlebar::drag(ui, Rect::from_min_size(rect.min, vec2(rect.width(), 40.0)));
        });
    schedule(ui, true);
    true
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Start,
    Session,
    Verify,
    Ready,
}

fn step(status: &Status, verified: bool) -> Step {
    match status {
        Status::Pairing { .. } => Step::Session,
        Status::Ready { .. } if verified => Step::Ready,
        Status::Ready { .. } => Step::Verify,
        _ => Step::Start,
    }
}

/// Used only by the existing SoloistView::Loading route, never by failures or
/// key entry. The existing timeout and recovery banner remain authoritative.
pub(super) fn loading(app: &App, ui: &mut Ui) {
    let palette = app.palette;
    let phase = step(&app.soloist_status, app.soloist_device_id.is_some());
    let calm = reduced(app, ui);
    let time = ui.input(|input| input.time);
    let fade_id = Id::new("soloist-wave-fade");
    let (mut appeared, last) = ui
        .ctx()
        .data(|data| data.get_temp::<(f64, f64)>(fade_id))
        .unwrap_or((time, time));
    if time - last > 0.4 {
        appeared = time;
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(fade_id, (appeared, time)));
    let fade = if calm {
        1.0
    } else {
        ((time - appeared) / 0.18).clamp(0.0, 1.0) as f32
    };
    egui::CentralPanel::default()
        .frame(Frame::new().fill(palette.window))
        .show(ui, |ui| {
            let rect = ui.max_rect();
            backdrop(ui, rect, palette);
            ui.set_opacity(fade);
            let width = (rect.width() - 48.0).clamp(250.0, 520.0).min(rect.width());
            let card = Rect::from_center_size(rect.center() - vec2(0.0, 20.0), vec2(width, 146.0));
            ui.painter().add(
                egui::epaint::Shadow {
                    offset: [0, 14],
                    blur: 38,
                    spread: 0,
                    color: palette.shadow,
                }
                .as_shape(card, 30.0),
            );
            ui.painter().rect_filled(card, 30, palette.panel);
            ui.painter().rect_stroke(
                card,
                30,
                egui::Stroke::new(1.0, palette.outline),
                egui::StrokeKind::Inside,
            );
            let small = width < 380.0;
            let emblem = pos2(
                card.left() + if small { 43.0 } else { 62.0 },
                card.center().y,
            );
            let animate = (!calm && phase != Step::Ready).then_some((time as f32, false));
            bars(
                ui,
                emblem,
                if small { 0.5 } else { 0.65 },
                palette.accent,
                1.0,
                animate,
            );
            let left = card.left() + if small { 78.0 } else { 118.0 };
            let text_width = (card.right() - left - 18.0).max(1.0);
            let label = super::widgets::ellipsized(
                ui,
                "SPOTY / SOLOIST",
                theme::semibold(10.5),
                palette.secondary,
                text_width,
                1,
            );
            ui.painter()
                .galley(pos2(left, card.top() + 28.0), label, palette.secondary);
            let title = if phase == Step::Ready {
                gettext(app.locale, "Ready to listen")
            } else {
                gettext(app.locale, "Preparing your player")
            };
            let title = super::widgets::ellipsized(
                ui,
                &title,
                theme::semibold(if small { 18.0 } else { 23.0 }),
                palette.text,
                text_width,
                1,
            );
            ui.painter()
                .galley(pos2(left, card.top() + 49.0), title, palette.text);
            let message = if !app.is_connected() {
                gettext(app.locale, "Connecting to Spotify…")
            } else if phase == Step::Ready {
                gettext(app.locale, "Soloist is ready.")
            } else {
                app.soloist_wait_message()
            };
            ui.interact(card, Id::new("soloist-wave-status"), egui::Sense::hover())
                .widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::WidgetType::ProgressIndicator,
                        true,
                        message.as_ref(),
                    )
                });
            let message = super::widgets::ellipsized(
                ui,
                &message,
                theme::regular(12.5),
                palette.secondary,
                text_width,
                2,
            );
            ui.painter()
                .galley(pos2(left, card.top() + 83.0), message, palette.secondary);
            if let Status::Downloading { received, total } = &app.soloist_status {
                if *total > 0 {
                    let bar = Rect::from_min_size(
                        pos2(card.left() + 24.0, card.bottom() - 13.0),
                        vec2(width - 48.0, 3.0),
                    );
                    ui.painter().rect_filled(bar, 2, palette.outline);
                    let fraction = (*received as f64 / *total as f64).clamp(0.0, 1.0) as f32;
                    ui.painter().rect_filled(
                        Rect::from_min_size(bar.min, vec2(bar.width() * fraction, 3.0)),
                        2,
                        palette.accent,
                    );
                }
            }
            let labels = [
                gettext(app.locale, "Launch"),
                gettext(app.locale, "Session"),
                gettext(app.locale, "Readiness"),
            ];
            let index = phase as usize;
            let spacing = (width / 3.0).min(136.0);
            let first = rect.center().x - spacing;
            for (n, label) in labels.iter().enumerate() {
                let x = first + n as f32 * spacing;
                let color = if n <= index {
                    palette.accent
                } else {
                    palette.dim
                };
                let y = card.bottom() + 33.0;
                ui.painter().circle_filled(pos2(x - 29.0, y), 3.0, color);
                ui.painter().text(
                    pos2(x - 18.0, y),
                    Align2::LEFT_CENTER,
                    label.as_ref(),
                    theme::regular(11.5),
                    if n == index {
                        palette.text
                    } else {
                        palette.secondary
                    },
                );
            }
            fastframe_titlebar::drag(ui, Rect::from_min_size(rect.min, vec2(rect.width(), 40.0)));
        });
    if !calm && (phase != Step::Ready || fade < 1.0) {
        schedule(ui, false);
    }
}

fn backdrop(ui: &Ui, rect: Rect, palette: theme::Palette) {
    super::widgets::paint_vertical_gradient(
        ui,
        rect,
        super::blend(palette.window, palette.accent, 0.10),
        palette.window,
    );
}

fn bars(
    ui: &Ui,
    center: egui::Pos2,
    scale: f32,
    color: Color32,
    opacity: f32,
    animation: Option<(f32, bool)>,
) {
    for (n, height) in HEIGHTS.iter().enumerate() {
        let factor = match animation {
            Some((t, true)) => {
                let p = ((t - n as f32 * 0.035) / 0.45).clamp(0.0, 1.0);
                let settle = 1.0 - (1.0 - p).powi(3);
                (settle + (p * std::f32::consts::PI).sin() * 0.10).max(0.04)
            }
            Some((t, false)) => 0.48 + 0.52 * ((t * 3.2 - n as f32 * 0.7).sin() + 1.0) * 0.5,
            None => 1.0,
        };
        let rect = Rect::from_center_size(
            center + vec2((n as f32 - 3.0) * 11.0 * scale, 0.0),
            vec2(6.5 * scale, height * scale * factor),
        );
        ui.painter()
            .rect_filled(rect, 4, color.gamma_multiply(opacity));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn animated_mark_does_not_upload_images() {
        let ctx = egui::Context::default();
        let _ = ctx.run_ui(Default::default(), |ui| {
            bars(ui, pos2(100.0, 100.0), 1.0, Color32::WHITE, 1.0, None);
        });
        let output = ctx.run_ui(Default::default(), |ui| {
            bars(
                ui,
                pos2(100.0, 100.0),
                1.0,
                Color32::WHITE,
                1.0,
                Some((0.5, false)),
            );
        });
        assert!(output.textures_delta.set.is_empty());
        assert!(output.textures_delta.free.is_empty());
    }
    #[test]
    fn intro_finishes_once_and_never_restarts_after_sleep() {
        let mut state = Intro::default();
        assert!(state.visible(10.0, false, false));
        assert!(state.visible(10.5, false, false));
        assert!(!state.visible(12.0, false, false));
        assert!(!state.visible(10000.0, false, false));
        assert!(state.finished);
        assert!(std::mem::size_of::<Intro>() <= 32);
    }
    #[test]
    fn reduced_motion_and_skip_finish_without_waiting() {
        for (reduced, skip) in [(true, false), (false, true)] {
            let mut state = Intro::default();
            assert!(!state.visible(0.0, reduced, skip));
            assert!(!state.visible(1.0, false, false));
        }
    }
    #[test]
    fn soloist_ready_requires_a_verified_device() {
        let ready = Status::Ready {
            name: "test".into(),
            version: "test".into(),
            expires: 0,
        };
        assert_eq!(step(&ready, false), Step::Verify);
        assert_eq!(step(&ready, true), Step::Ready);
        assert_eq!(step(&Status::Starting, false), Step::Start);
        assert_eq!(
            step(
                &Status::Pairing {
                    name: "test".into(),
                    version: "test".into()
                },
                false
            ),
            Step::Session
        );
    }
}
