//! A small independent window with the normal playback actions.

use crate::{app::App, i18n::gettext, model::Action, theme::{self, Icon}};

pub(super) fn show(app: &mut App, ctx: &egui::Context) {
    if !app.settings.compact_player_open {
        return;
    }
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("spoty-compact-player"),
        egui::ViewportBuilder::default()
            .with_title("Spoty")
            .with_inner_size([350.0, 154.0])
            .with_min_inner_size([300.0, 154.0])
            .with_resizable(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop),
        |ui, _| {
            let palette = app.palette;
            if ui.ctx().input(|input| input.viewport().close_requested()) {
                app.settings.compact_player_open = false;
                app.actions.push(Action::SettingsChanged);
                return;
            }
            egui::Frame::new()
                .fill(palette.panel)
                .inner_margin(egui::Margin::same(12))
                .show(ui, |ui| {
                    let now = app.now_playing();
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(64.0), egui::Sense::hover());
                        super::widgets::playing_cover(
                            ui, &palette, app.backend.art(), "compact-player",
                            now.as_ref().and_then(|now| now.art_small.as_deref().or(now.art_url.as_deref())),
                            rect, 8.0,
                        );
                        ui.vertical(|ui| {
                            theme::text(ui, now.as_ref().map_or("", |now| &now.title), theme::bold(15.0), palette.text);
                            theme::text(ui, now.as_ref().map_or("", |now| &now.subtitle), theme::regular(12.0), palette.secondary);
                            ui.horizontal(|ui| {
                                for (icon, label, action) in [
                                    (Icon::SkipBackFilled, "Previous", Action::Previous),
                                    (if now.as_ref().is_some_and(|now| now.playing) { Icon::PauseFilled } else { Icon::PlayFilled }, "Play / pause", Action::TogglePlay),
                                    (Icon::SkipForwardFilled, "Next", Action::Next),
                                ] {
                                    if theme::icon_button(ui, icon, 18.0, palette.text, palette.accent, &gettext(app.locale, label)).clicked() {
                                        app.actions.push(action);
                                    }
                                }
                            });
                        });
                    });
                    if let Some(now) = now {
                        let duration = now.duration_ms.max(1);
                        let mut position = now.position_ms as f32 / duration as f32;
                        if ui.add(egui::Slider::new(&mut position, 0.0..=1.0).show_value(false)).changed() {
                            app.actions.push(Action::Seek((position * duration as f32) as u32));
                        }
                    }
                });
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        },
    );
}
