//! Shared dimensions for the floating panels and their actual content bounds.
use egui::{Margin, Rect, Vec2, pos2, vec2};

pub fn player_height(separate: bool) -> f32 {
    crate::theme::PLAYER_BAR_HEIGHT + if separate { 24.0 } else { 0.0 }
}

pub fn surface_rect(content: Rect, padding: Margin) -> Rect {
    Rect::from_min_max(
        content.min - vec2(padding.left as f32, padding.top as f32),
        content.max + vec2(padding.right as f32, padding.bottom as f32),
    )
}

pub fn player_regions(content: Rect, transport_width: f32) -> (Rect, Rect) {
    let side = (content.width() * 0.3)
        .clamp(160.0, 420.0)
        .min(((content.width() - transport_width - 32.0) * 0.5).max(0.0));
    (
        Rect::from_min_max(content.min, pos2(content.left() + side, content.bottom())),
        Rect::from_min_max(
            pos2(content.left() + side, content.top()),
            pos2(content.right() - side, content.bottom()),
        ),
    )
}

pub fn player_cover(region: Rect) -> Rect {
    let side = (region.height() - 8.0).clamp(0.0, 56.0);
    Rect::from_center_size(
        pos2(region.left() + 4.0 + side * 0.5, region.center().y),
        Vec2::splat(side),
    )
}

pub fn tab_columns(width: f32) -> usize {
    if width >= 360.0 { 4 } else { 2 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn player_keeps_art_controls_and_times_inside_its_surface() {
        for separate in [false, true] {
            for width in [640.0, 760.0, 1000.0, 1440.0] {
                // egui's exact panel size includes both outer and inner margins.
                let body = player_height(separate) - if separate { 24.0 } else { 0.0 };
                let content =
                    Rect::from_min_size(pos2(16.0, 10.0), vec2(width - 32.0, body - 20.0));
                let (left, center) = player_regions(content, 198.0);
                assert!(content.contains_rect(player_cover(left)));
                assert!(player_cover(left).height() <= 56.0);
                assert!(center.width() >= 230.0);
                let cy = center.center().y - 8.0;
                assert!(center.contains_rect(Rect::from_center_size(
                    pos2(center.center().x, cy),
                    vec2(198.0, 40.0)
                )));
                assert!(center.contains_rect(Rect::from_center_size(
                    pos2(center.center().x, cy + 31.0),
                    vec2(100.0, 16.0)
                )));
            }
        }
    }
    #[test]
    fn material_matches_the_frames_asymmetric_padding() {
        let content = Rect::from_min_max(pos2(30.0, 40.0), pos2(230.0, 440.0));
        let body = surface_rect(
            content,
            Margin {
                left: 16,
                right: 12,
                top: 20,
                bottom: 8,
            },
        );
        assert_eq!(body.min, pos2(14.0, 20.0));
        assert_eq!(body.max, pos2(242.0, 448.0));
        assert_eq!(tab_columns(244.0), 2);
        assert_eq!(tab_columns(360.0), 4);
    }
}
