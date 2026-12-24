//! Shared optical material. Reuses the backdrop texture, with no framebuffer
//! readbacks, extra render targets, persistent meshes or per-panel image copies.
use crate::{app::App, theme::Palette};
use egui::{Color32, Id, Rect, Vec2};

#[derive(Clone, Copy)]
struct Scene {
    screen: Rect,
    photo: Option<(egui::TextureId, Rect, f32)>,
    palette: Palette,
    tint: Color32,
    reduced: bool,
}

pub(super) fn begin(app: &mut App, ui: &egui::Ui) {
    prepare(app, ui, true);
}

pub(super) fn prepare(app: &mut App, ui: &egui::Ui, paint_background: bool) {
    let screen = ui.max_rect();
    let mut photo = if super::customize::background_visible(app) {
        let photo = app.background_photo.as_mut().unwrap();
        let (texture, size) = photo.backdrop(ui.ctx(), app.settings.background_blur.min(100));
        Some((
            texture,
            super::lyrics::cover_uv(screen.size(), size),
            app.settings.background_opacity,
        ))
    } else {
        None
    };
    // Rustify's artwork-backed shell, using Spoty's existing bounded blur cache.
    if photo.is_none() && app.settings.accent_from_art && !app.settings.reduced_glass_effects {
        let art = app
            .now_playing()
            .and_then(|now| now.art_small.or(now.art_url));
        if let Some(texture) =
            app.lyrics_backdrop
                .texture(ui.ctx(), app.backend.art(), art.as_deref())
        {
            photo = Some((
                texture.id(),
                super::lyrics::cover_uv(screen.size(), texture.size_vec2()),
                if app.palette.dark { 0.38 } else { 0.2 },
            ));
        }
    }
    let target = app.now_playing_tint().unwrap_or(app.palette.accent);
    let now = ui.input(|i| i.time);
    let key = Id::new("glass-atmosphere-fade");
    let (mut start, mut end, mut at) = ui
        .ctx()
        .data(|data| data.get_temp::<(Color32, Color32, f64)>(key))
        .unwrap_or((target, target, now));
    let t = ((now - at) / 0.55).clamp(0.0, 1.0) as f32;
    let current = start.lerp_to_gamma(end, t * t * (3.0 - 2.0 * t));
    if end != target {
        start = current;
        end = target;
        at = now;
    }
    let tint = if crate::motion::reduced(ui.ctx()) {
        target
    } else {
        current
    };
    if tint != target {
        ui.ctx().request_repaint();
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(key, (start, end, at)));
    let scene = Scene {
        screen,
        photo,
        palette: app.palette,
        tint,
        reduced: app.settings.reduced_glass_effects || crate::motion::reduced(ui.ctx()),
    };
    ui.ctx()
        .data_mut(|data| data.insert_temp(Id::new("glass-scene"), scene));
    if paint_background && !super::customize::background_visible(app) {
        ui.painter().rect_filled(screen, 0.0, app.palette.window);
        if let Some((texture, crop, opacity)) = photo {
            ui.painter().image(
                texture,
                screen,
                crop,
                Color32::from_white_alpha((opacity * 255.0) as u8),
            );
        }
    }
    if paint_background && photo.is_none() {
        let mut mesh = egui::Mesh::default();
        for p in [
            screen.left_top(),
            screen.right_top(),
            screen.right_bottom(),
            screen.left_bottom(),
        ] {
            mesh.colored_vertex(p, atmosphere(scene, p));
        }
        mesh.add_triangle(0, 1, 2);
        mesh.add_triangle(0, 2, 3);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
}

fn atmosphere(scene: Scene, p: egui::Pos2) -> Color32 {
    let q = (p - scene.screen.min) / scene.screen.size();
    let glow = (1.0 - ((q.x - 0.65).powi(2) + (q.y - 0.15).powi(2)).sqrt()).max(0.0);
    scene.palette.window.lerp_to_gamma(
        scene.tint,
        glow * if scene.palette.dark { 0.30 } else { 0.10 },
    )
}

/// Optical bevel sampled in screen space. Six rounded rings bend the same
/// wallpaper UVs toward the lens normal. Eguis GPU pipeline interpolates UVs.
pub(crate) fn surface(ui: &egui::Ui, rect: Rect, palette: &Palette, radius: f32) {
    material(
        ui,
        rect,
        palette,
        radius,
        if palette.dark { 0.35 } else { 0.72 },
    );
}

fn material(ui: &egui::Ui, rect: Rect, palette: &Palette, radius: f32, fill: f32) {
    if !rect.is_positive() || !ui.is_rect_visible(rect) {
        return;
    }
    let scene = ui
        .ctx()
        .data(|data| data.get_temp::<Scene>(Id::new("glass-scene")));
    let reduced = scene.is_none_or(|s| s.reduced);
    let radius = radius.min(rect.height() * 0.5).min(rect.width() * 0.5);
    let mut reflection = None;
    if !reduced {
        let scene = scene.unwrap();
        let mut mesh = match scene.photo {
            Some((texture, _, _)) => egui::Mesh::with_texture(texture),
            None => egui::Mesh::default(),
        };
        let bevel = radius.min(18.0);
        let rings = [0.0, 0.12, 0.32, 0.60, 0.85, 1.0];
        const N: usize = 48;
        for fraction in rings {
            let inset = bevel * fraction;
            let r = rect.shrink(inset);
            let cr = (radius - inset).max(0.1);
            for i in 0..N {
                let corner = i / 12;
                let theta = std::f32::consts::PI
                    + corner as f32 * std::f32::consts::FRAC_PI_2
                    + (i % 12) as f32 / 11.0 * std::f32::consts::FRAC_PI_2;
                let center = match corner {
                    0 => r.left_top() + Vec2::splat(cr),
                    1 => r.right_top() + egui::vec2(-cr, cr),
                    2 => r.right_bottom() - Vec2::splat(cr),
                    _ => r.left_bottom() + egui::vec2(cr, -cr),
                };
                let normal = egui::vec2(theta.cos(), theta.sin());
                let p = center + normal * cr;
                let refracted = p + normal * (fraction * std::f32::consts::PI).sin() * bevel * 0.8;
                let (uv, color) = if let Some((_, crop, opacity)) = scene.photo {
                    let q = (refracted - scene.screen.min) / scene.screen.size();
                    (
                        crop.min + q.clamp(Vec2::ZERO, Vec2::splat(1.0)) * crop.size(),
                        Color32::from_white_alpha((opacity.clamp(0.0, 1.0) * 255.0) as u8),
                    )
                } else {
                    (egui::epaint::WHITE_UV, atmosphere(scene, refracted))
                };
                mesh.vertices
                    .push(egui::epaint::Vertex { pos: p, uv, color });
            }
        }
        for ring in 0..5 {
            for i in 0..N {
                let a = (ring * N + i) as u32;
                let b = (ring * N + (i + 1) % N) as u32;
                mesh.add_triangle(a, b, a + N as u32);
                mesh.add_triangle(b, b + N as u32, a + N as u32);
            }
        }
        for i in 1..N - 1 {
            mesh.add_triangle((5 * N) as u32, (5 * N + i) as u32, (5 * N + i + 1) as u32);
        }
        let mut light = egui::Mesh::default();
        let pointer = ui
            .input(|i| i.pointer.hover_pos())
            .unwrap_or(rect.left_top());
        for (i, v) in mesh.vertices.iter().enumerate() {
            let fraction = rings[i / N];
            let theta = std::f32::consts::PI
                + (i % N / 12) as f32 * std::f32::consts::FRAC_PI_2
                + (i % 12) as f32 / 11.0 * std::f32::consts::FRAC_PI_2;
            let normal = egui::vec2(theta.cos(), theta.sin());
            let direction = (pointer - v.pos).normalized();
            let specular = normal.dot(direction).max(0.0).powi(8);
            let rim = (1.0 - fraction).powi(3);
            light.colored_vertex(
                v.pos,
                Color32::from_white_alpha((rim * (4.0 + 36.0 * specular)) as u8),
            );
        }
        light.indices = mesh.indices.clone();
        reflection = Some(light);
        ui.painter().add(egui::Shape::mesh(mesh));
    }
    let coverage = if reduced { 1.0 } else { fill };
    ui.painter().rect_filled(
        rect,
        radius,
        super::customize::opacity(palette.panel, coverage),
    );
    if let Some(light) = reflection {
        ui.painter().add(egui::Shape::mesh(light));
    }
    let pointer = ui.input(|i| i.pointer.hover_pos());
    let shine = if reduced {
        0.0
    } else {
        pointer.map_or(0.0, |p| {
            (1.0 - p.distance(rect.center()) / rect.size().length().max(1.0)).max(0.0)
        })
    };
    let edge = if palette.dark {
        Color32::from_white_alpha((20.0 + shine * 18.0) as u8)
    } else {
        Color32::from_white_alpha(150)
    };
    ui.painter().rect_stroke(
        rect.shrink(0.5),
        radius,
        egui::Stroke::new(1.0, edge),
        egui::StrokeKind::Inside,
    );
    ui.painter().hline(
        rect.left() + radius..=rect.right() - radius,
        rect.top() + 1.5,
        egui::Stroke::new(
            1.0,
            Color32::from_white_alpha(if palette.dark { 18 } else { 120 }),
        ),
    );
}

pub(super) fn panel(app: &App, ui: &egui::Ui, opacity: f32) {
    panel_at(app, ui, ui.max_rect().expand(6.0), opacity);
}

pub(super) fn panel_at(app: &App, ui: &egui::Ui, rect: Rect, opacity: f32) {
    let fill = if super::customize::background_visible(app) {
        opacity.clamp(0.0, 1.0)
    } else if app.palette.dark {
        0.68
    } else {
        0.84
    };
    material(ui, rect, &app.palette, 26.0, fill);
}

/// Damped spring with bounded integration steps. Only repaints while settling.
pub(crate) fn spring(ui: &egui::Ui, id: Id, target: f32) -> f32 {
    if crate::motion::reduced(ui.ctx()) {
        return target;
    }
    let dt = ui.input(|i| i.unstable_dt).clamp(0.0, 0.1);
    let (mut value, mut velocity) = ui
        .ctx()
        .data(|data| data.get_temp::<(f32, f32)>(id))
        .unwrap_or((target, 0.0));
    let steps = (dt * 240.0).ceil().max(1.0) as usize;
    let h = dt / steps as f32;
    for _ in 0..steps {
        velocity += ((target - value) * 230.0 - velocity * 24.0) * h;
        value += velocity * h;
    }
    if (target - value).abs() < 0.001 && velocity.abs() < 0.001 {
        value = target;
        velocity = 0.0;
    } else {
        ui.ctx().request_repaint();
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(id, (value, velocity)));
    value
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;
    #[test]
    fn optical_mesh_stays_finite_and_bounded_at_narrow_sizes() {
        for dark in [false, true] {
            for size in [
                egui::vec2(40.0, 40.0),
                egui::vec2(300.0, 900.0),
                egui::vec2(1400.0, 88.0),
            ] {
                let ctx = egui::Context::default();
                let output = ctx.run_ui(Default::default(), |ui| {
                    let rect = Rect::from_min_size(pos2(10.0, 10.0), size);
                    let palette = if dark {
                        Palette::dark()
                    } else {
                        Palette::light()
                    };
                    ui.ctx().data_mut(|data| {
                        data.insert_temp(
                            Id::new("glass-scene"),
                            Scene {
                                screen: Rect::from_min_size(
                                    egui::Pos2::ZERO,
                                    egui::vec2(1600.0, 1000.0),
                                ),
                                photo: None,
                                palette,
                                tint: palette.accent,
                                reduced: false,
                            },
                        )
                    });
                    surface(ui, rect, &palette, 22.0);
                });
                let primitives = ctx.tessellate(output.shapes, 1.0);
                let mut vertices = 0;
                for primitive in primitives {
                    if let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive {
                        vertices += mesh.vertices.len();
                        assert!(mesh.vertices.iter().all(|v| v.pos.x.is_finite()
                            && v.pos.y.is_finite()
                            && v.uv.x.is_finite()
                            && v.uv.y.is_finite()));
                        assert!(
                            mesh.indices
                                .iter()
                                .all(|&i| (i as usize) < mesh.vertices.len())
                        );
                    }
                }
                assert!(vertices > 0 && vertices < 3000);
            }
        }
    }
}

/// Page transitions retain live controls and allocate no page snapshots.
pub(super) fn page_transition(ui: &mut egui::Ui, page: &str) {
    if crate::motion::reduced(ui.ctx()) {
        return;
    }
    let key = Id::new("glass-page-transition");
    let now = ui.input(|i| i.time);
    let previous = ui.ctx().data(|data| data.get_temp::<(String, f64)>(key));
    let at = previous
        .filter(|(p, _)| p == page)
        .map_or(now, |(_, at)| at);
    let t = ((now - at) / 0.22).clamp(0.0, 1.0) as f32;
    ui.set_opacity(0.5 + 0.5 * t * t * (3.0 - 2.0 * t));
    if t < 1.0 {
        ui.ctx().request_repaint();
    }
    ui.ctx()
        .data_mut(|data| data.insert_temp(key, (page.to_owned(), at)));
}
