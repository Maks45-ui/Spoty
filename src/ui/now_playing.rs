//! The track currently playing, beside the library or search results.

use egui::{Frame, Margin, Sense, Stroke, Vec2};

use crate::app::{App, NowPlaying};
use crate::i18n::gettext;
use crate::model::{Action, Page};
use crate::theme::{self, Icon};

const PANEL_ID: &str = "now-playing-panel";

pub(super) fn side_panel(app: &mut App, ui: &mut egui::Ui) {
    let palette = app.palette;
    let fit = super::yielding_panel(
        ui.ctx(),
        PANEL_ID,
        theme::SIDE_PANEL_MIN_WIDTH..=560.0,
        app.settings.queue_width,
        ui.available_width() - super::topbar::least_width(ui.ctx()),
    );
    let panel = egui::Panel::right(PANEL_ID)
        .resizable(true)
        .default_size(app.settings.queue_width)
        .size_range(fit.range.clone())
        .show_separator_line(false)
        .frame(super::panel_frame(
            app,
            Frame::new()
                .fill(palette.panel)
                .inner_margin(Margin::same(16)),
            super::PanelSide::Right,
        ));
    let response = panel.show(ui, |ui| {
        let body = super::panel_layout::surface_rect(ui.max_rect(), Margin::same(16));
        super::glass::panel_at(app, ui, body, app.settings.panel_opacity);
        let controls =
            super::window_controls_reservation(ui.ctx(), true, false, ui.available_width());
        ui.add_space(controls.queue_top);
        egui::Sides::new().shrink_left().show(
            ui,
            |ui| {
                theme::text(
                    ui,
                    gettext(app.locale, "Now playing"),
                    theme::bold(16.0),
                    palette.text,
                );
            },
            |ui| {
                if theme::icon_button(
                    ui, Icon::Monitor, 18.0, palette.secondary, palette.text,
                    &gettext(app.locale, "Floating mini player"),
                ).clicked() {
                    app.settings.compact_player_open = !app.settings.compact_player_open;
                    app.actions.push(Action::SettingsChanged);
                }
                if theme::icon_button(
                    ui,
                    Icon::X,
                    18.0,
                    palette.secondary,
                    palette.text,
                    &gettext(app.locale, "Close"),
                )
                .clicked()
                {
                    app.actions.push(Action::ToggleNowPlayingPanel);
                }
            },
        );
        ui.add_space(12.0);
        let old_content = app.settings.right_panel_content;
        let columns = super::panel_layout::tab_columns(ui.available_width());
        let tab_width = ((ui.available_width() - 6.0 * (columns - 1) as f32) / columns as f32).max(0.0);
        egui::Grid::new("now-playing-tabs").num_columns(columns).spacing(egui::vec2(6.0, 6.0)).show(ui, |ui| {
            for (index, title) in ["Lyrics", "Queue", "Album", "Recent"].iter().enumerate() {
                let label = gettext(app.locale, title);
                let button = egui::Button::selectable(old_content == index as u8,
                    egui::RichText::new(label.as_ref()).font(theme::medium(13.0)))
                    .wrap_mode(egui::TextWrapMode::Truncate).corner_radius(10);
                if ui.add_sized([tab_width, 30.0], button).on_hover_text(label.as_ref()).clicked() {
                    app.settings.right_panel_content = index as u8;
                    app.actions.push(Action::SettingsChanged);
                }
                if (index + 1) % columns == 0 { ui.end_row(); }
            }
        });
        if app.settings.right_panel_content == 1
            && (old_content != 1 || matches!(app.queue, crate::model::Loadable::NotLoaded))
        {
            app.actions.push(Action::RefreshQueue);
        }
        if app.settings.right_panel_content == 3 && !app.recents.loaded_once && !app.recents.loading {
            app.actions.push(Action::LoadMoreRecents);
        }
        ui.add_space(12.0);
        egui::ScrollArea::vertical()
            .id_salt(PANEL_ID)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                if app.settings.right_panel_content == 3 {
                    super::queue::recents_contents(app, ui);
                    return;
                }
                if let Some(now) = app.now_playing() {
                    track(app, ui, &now);
                    ui.add_space(12.0);
                    match app.settings.right_panel_content {
                        1 => super::queue::contents(app, ui, true),
                        2 => album_details(app, ui, &now),
                        3 => super::queue::recents_contents(app, ui),
                        _ if !now.is_episode => super::lyrics::now_playing_card(app, ui, &now),
                        _ => {}
                    }
                } else {
                    Frame::new()
                        .fill(palette.surface)
                        .stroke(Stroke::new(1.0, palette.outline))
                        .corner_radius(14)
                        .inner_margin(Margin::symmetric(12, 24))
                        .show(ui, |ui| {
                            ui.set_width(ui.available_width());
                            ui.vertical_centered(|ui| {
                                theme::icon(ui, Icon::Music, 28.0, palette.secondary);
                                ui.add_space(6.0);
                                theme::text(
                                    ui,
                                    gettext(app.locale, "Nothing playing"),
                                    theme::medium(14.0),
                                    palette.secondary,
                                );
                            });
                        });
                }
            });
    });
    let width = response.response.rect.width();
    if (width - app.settings.queue_width).abs() > 1.0 && super::panel_dragged(ui.ctx(), PANEL_ID) {
        app.settings.queue_width = width;
        app.actions.push(Action::SettingsChanged);
    }
}

fn album_details(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    theme::text(ui, gettext(app.locale, "Album"), theme::bold(16.0), palette.text);
    theme::text(ui, &now.album_name, theme::medium(15.0), palette.text);
    theme::text(ui, &now.subtitle, theme::regular(13.0), palette.secondary);
    if let Some(id) = &now.album_id
        && theme::pill_button(ui, &palette, &gettext(app.locale, "Open album"), false).clicked()
    {
        app.actions.push(Action::Open(Page::Album(id.clone())));
    }
}

fn track(app: &mut App, ui: &mut egui::Ui, now: &NowPlaying) {
    let palette = app.palette;
    let page = now
        .album_id
        .as_ref()
        .map(|id| Page::Album(id.clone()))
        .or_else(|| now.show_id.as_ref().map(|id| Page::Show(id.clone())));
    let side = ui.available_width().max(0.0);
    let (rect, cover) = ui.allocate_exact_size(
        Vec2::splat(side),
        if page.is_some() {
            Sense::click()
        } else {
            Sense::hover()
        },
    );
    super::widgets::playing_cover(
        ui,
        &palette,
        app.backend.art(),
        PANEL_ID,
        now.art_url.as_deref().or(now.art_small.as_deref()),
        rect,
        14.0,
    );
    if let Some(page) = &page {
        let cover = cover.on_hover_cursor(egui::CursorIcon::PointingHand);
        if cover.clicked() {
            app.actions.push(Action::Open(page.clone()));
        }
    }
    ui.add_space(12.0);
    let metadata_fill = app.now_playing_tint().map_or(palette.surface, |tint| {
        super::blend(palette.surface, tint, 0.20)
    });
    Frame::new()
        .fill(metadata_fill)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(14)
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let title = crate::bidi::layout(
                ui.painter(),
                &now.title,
                theme::bold(if ui.available_width() < 280.0 { 20.0 } else { 24.0 }),
                palette.text,
                ui.available_width(),
                2,
                Some(crate::bidi::ELLIPSIS),
            );
            ui.add(egui::Label::new(title).selectable(false))
                .on_hover_text(&now.title);
            if !now.subtitle.is_empty() {
                ui.add_space(2.0);
                let subtitle = crate::bidi::layout(ui.painter(), &now.subtitle,
                    theme::regular(13.0), palette.secondary, ui.available_width(), 2,
                    Some(crate::bidi::ELLIPSIS));
                ui.add(egui::Label::new(subtitle).selectable(false)).on_hover_text(&now.subtitle);
            }
            if let Some(page) = page
                && !now.album_name.is_empty()
                && now.album_name != now.subtitle
            {
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    theme::icon(ui, Icon::Disc, 15.0, palette.secondary);
                    let album = crate::bidi::layout(ui.painter(), &now.album_name,
                        theme::medium(12.0), palette.text, ui.available_width(), 1,
                        Some(crate::bidi::ELLIPSIS));
                    if ui.add(egui::Label::new(album).sense(Sense::click()))
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text(&now.album_name)
                        .clicked()
                    {
                        app.actions.push(Action::Open(page));
                    }
                });
            }
        });
}
