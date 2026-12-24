//! A floating playback card using the application's current palette.

use egui::{Align2, Rect, Sense, Stroke, Ui, UiBuilder, ViewportCommand, pos2, vec2};

use crate::{
    app::App,
    i18n::gettext,
    model::Action,
    theme::{self, Icon, Palette},
    util,
};

use super::widgets::{SliderEvent, thin_slider};

pub(super) fn show(app: &mut App, ctx: &egui::Context) {
    if !app.settings.compact_player_open {
        return;
    }
    ctx.show_viewport_immediate(
        egui::ViewportId::from_hash_of("spoty-compact-player"),
        egui::ViewportBuilder::default()
            .with_title("Spoty")
            .with_inner_size([400.0, 222.0])
            .with_min_inner_size([400.0, 222.0])
            .with_max_inner_size([400.0, 222.0])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(false)
            .with_window_level(egui::WindowLevel::AlwaysOnTop),
        |ui, _| {
            if ui.ctx().input(|input| input.viewport().close_requested()) {
                close(app);
                return;
            }
            card(app, ui);
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(500));
        },
    );
}

fn close(app: &mut App) {
    app.settings.compact_player_open = false;
    app.actions.push(Action::SettingsChanged);
}

pub(super) fn card(app: &mut App, ui: &mut Ui) {
    super::glass::prepare(app, ui, false);
    let palette = app.palette;
    let bounds = ui.max_rect().shrink(4.0);
    let origin = bounds.min;
    super::glass::surface(ui, bounds, &palette, 22.0);
    ui.painter().rect_stroke(
        bounds,
        18.0,
        Stroke::new(1.0, palette.outline),
        egui::StrokeKind::Inside,
    );

    // Keep the drag region separate from close, transport and seeking.
    let header = Rect::from_min_max(origin, pos2(bounds.right() - 44.0, origin.y + 40.0));
    if ui
        .interact(header, ui.id().with("drag"), Sense::drag())
        .drag_started()
    {
        ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag);
    }
    ui.painter()
        .circle_filled(origin + vec2(20.0, 21.0), 3.0, palette.accent);
    ui.painter().text(
        origin + vec2(30.0, 21.0),
        Align2::LEFT_CENTER,
        "Spoty",
        theme::bold(12.0),
        palette.text,
    );
    let status = if app.now_playing().is_some() {
        "Now playing"
    } else {
        "Nothing playing"
    };
    line(
        ui,
        Rect::from_min_size(
            origin + vec2(78.0, 13.0),
            vec2(bounds.width() - 130.0, 18.0),
        ),
        &gettext(app.locale, status),
        11.0,
        palette.secondary,
        false,
    );

    let close_rect = Rect::from_center_size(
        pos2(bounds.right() - 22.0, origin.y + 21.0),
        vec2(28.0, 28.0),
    );
    if control(
        ui,
        &palette,
        close_rect,
        Icon::X,
        14.0,
        &gettext(app.locale, "Close"),
        false,
    ) {
        close(app);
    }

    let now = app.now_playing();
    let cover = Rect::from_min_size(origin + vec2(18.0, 49.0), vec2(96.0, 96.0));
    super::widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        "compact-player",
        now.as_ref()
            .and_then(|now| now.art_url.as_deref().or(now.art_small.as_deref())),
        cover,
        12.0,
    );
    let text_left = cover.right() + 18.0;
    let text_width = bounds.right() - 18.0 - text_left;
    let title = now
        .as_ref()
        .map(|now| now.title.clone())
        .unwrap_or_else(|| gettext(app.locale, "Nothing playing").into_owned());
    line(
        ui,
        Rect::from_min_size(pos2(text_left, origin.y + 51.0), vec2(text_width, 25.0)),
        &title,
        18.0,
        palette.text,
        true,
    );
    line(
        ui,
        Rect::from_min_size(pos2(text_left, origin.y + 80.0), vec2(text_width, 20.0)),
        now.as_ref().map_or("", |now| &now.subtitle),
        12.5,
        palette.secondary,
        false,
    );

    let play_center = pos2(text_left + 70.0, origin.y + 127.0);
    let controls = [
        (
            pos2(play_center.x - 52.0, play_center.y),
            32.0,
            Icon::SkipBackFilled,
            "Previous",
            Action::Previous,
            false,
        ),
        (
            play_center,
            42.0,
            if now.as_ref().is_some_and(|now| now.playing) {
                Icon::PauseFilled
            } else {
                Icon::PlayFilled
            },
            "Play / pause",
            Action::TogglePlay,
            true,
        ),
        (
            pos2(play_center.x + 52.0, play_center.y),
            32.0,
            Icon::SkipForwardFilled,
            "Next",
            Action::Next,
            false,
        ),
    ];
    for (center, edge, icon, label, action, primary) in controls {
        if control(
            ui,
            &palette,
            Rect::from_center_size(center, vec2(edge, edge)),
            icon,
            if primary { 20.0 } else { 17.0 },
            &gettext(app.locale, label),
            primary,
        ) {
            app.actions.push(action);
        }
    }

    let (position, duration) = now
        .as_ref()
        .map(|now| (now.position_ms, now.duration_ms))
        .unwrap_or((0, 0));
    let slider_rect = Rect::from_min_size(
        origin + vec2(18.0, 163.0),
        vec2(bounds.width() - 36.0, 16.0),
    );
    let mut slider_ui = ui.new_child(UiBuilder::new().max_rect(slider_rect));
    if duration == 0 {
        slider_ui.disable();
    }
    let fraction = if duration > 0 {
        position as f32 / duration as f32
    } else {
        0.0
    };
    match thin_slider(
        &mut slider_ui,
        &palette,
        ui.id().with("compact-seek"),
        &gettext(app.locale, "Playback position (%)"),
        fraction,
        slider_rect.width(),
        None,
    ) {
        SliderEvent::Dragging(value) => app.seek_preview = Some(value),
        SliderEvent::Committed(value) => {
            app.seek_preview = None;
            if duration > 0 {
                app.actions
                    .push(Action::Seek((value * duration as f32) as u32));
            }
        }
        SliderEvent::None => {}
    }
    let shown = app
        .seek_preview
        .map_or(position, |value| (value * duration as f32) as u32);
    for (x, align, time) in [
        (slider_rect.left(), Align2::LEFT_CENTER, shown),
        (slider_rect.right(), Align2::RIGHT_CENTER, duration),
    ] {
        ui.painter().text(
            pos2(x, origin.y + 193.0),
            align,
            util::format_duration_ms(time),
            theme::regular(11.0),
            palette.secondary,
        );
    }
}

fn line(ui: &mut Ui, rect: Rect, text: &str, size: f32, color: egui::Color32, bold: bool) {
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    child.set_clip_rect(rect.intersect(ui.clip_rect()));
    theme::text(
        &mut child,
        text,
        if bold {
            theme::bold(size)
        } else {
            theme::regular(size)
        },
        color,
    )
    .on_hover_text(text);
}

fn control(
    ui: &Ui,
    palette: &Palette,
    rect: Rect,
    icon: Icon,
    size: f32,
    label: &str,
    primary: bool,
) -> bool {
    let response = ui.interact(rect, ui.id().with(label), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Button, ui.is_enabled(), label)
    });
    let active = response.hovered() || response.has_focus();
    if primary || active {
        let fill = if primary {
            if active {
                palette.accent_hover
            } else {
                palette.accent
            }
        } else {
            palette.surface_hover
        };
        ui.painter()
            .circle_filled(rect.center(), rect.width() / 2.0, fill);
    }
    let color = if primary {
        palette.on_accent
    } else if active {
        palette.text
    } else {
        palette.secondary
    };
    let scale = if response.is_pointer_button_down_on() {
        0.9
    } else {
        1.0
    };
    theme::paint_icon(ui, icon, rect, size * scale, color);
    theme::focus_ring(ui, &response);
    response.on_hover_text(label).clicked()
}
