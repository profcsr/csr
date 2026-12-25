//! The small donation button under the sidebar's Play button: Tako's logo (a plain
//! "tako" badge until `assets/brand/tako.png` is added at build time) that
//! opens the project's Tako page. Donations are voluntary: no perks,
//! nothing gated, no counters, no reminders.

use eframe::egui::{
    self, Color32, CornerRadius, CursorIcon, Pos2, Rect, Sense, Stroke, StrokeKind, TextureHandle,
    Ui, Vec2, WidgetInfo,
};

use super::shell;
use super::theme;
use super::widgets;
use crate::i18n::tr;

/// The only address the link opens.
pub const URL: &str = "https://tako.id/profcsr";

/// The logo's PNG, when the file was there at build time (`build.rs`).
#[cfg(csr_tako_png)]
const LOGO: Option<&[u8]> = Some(include_bytes!("../../assets/brand/tako.png"));
#[cfg(not(csr_tako_png))]
const LOGO: Option<&[u8]> = None;

/// `url` is exactly the project's Tako page, over https.
pub fn url_ok(url: &str) -> bool {
    url == URL && url.starts_with("https://tako.id/")
}

/// The logo as a texture, decoded once (`None`: no logo or not a PNG).
fn logo(ctx: &egui::Context) -> Option<TextureHandle> {
    let png = LOGO?;
    let id = egui::Id::unique("csr.tako-logo");
    if let Some(t) = ctx.data(|d| d.get_temp::<Option<TextureHandle>>(id)) {
        return t;
    }
    let tex = eframe::icon_data::from_png_bytes(png).ok().map(|icon| {
        let image = egui::ColorImage::from_rgba_unmultiplied(
            [icon.width as usize, icon.height as usize],
            &icon.rgba,
        );
        ctx.load_texture("tako-logo", image, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|d| d.insert_temp(id, tex.clone()));
    tex
}

/// The button's height; its width is 70% of the Play button's.
const BUTTON_H: f32 = 30.0;
/// Room between the content and the rounded ends.
const PAD_X: f32 = 10.0;
const LOGO_SIZE: f32 = 16.0;

/// Tako's colours: the logo's circle, its octopus, and a lighter octopus
/// blue for the text on the dark theme.
const CIRCLE: Color32 = Color32::from_rgb(0x44, 0x50, 0xEB);
const OCTOPUS: Color32 = Color32::from_rgb(0x37, 0xA2, 0xEA);
const INK: Color32 = Color32::from_rgb(0x7C, 0xC4, 0xF5);

fn tint(c: Color32, alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(c.r(), c.g(), c.b(), (alpha * 255.0).round() as u8)
}

/// The sidebar button below Play: the logo, "RAM is expensive", and the
/// project's Tako page opened in the default browser when clicked. `width`
/// is the Play button's; this one is 70% of it, centred.
pub fn button(ui: &mut Ui, width: f32) {
    let label = tr("donate.tip");
    let galley = ui.painter().layout_no_wrap(
        label.to_string(),
        theme::medium(theme::T_SMALL),
        Color32::PLACEHOLDER,
    );
    let tex = logo(ui.ctx());
    let (icon_w, gap) = if tex.is_some() {
        (LOGO_SIZE, theme::S2)
    } else {
        (0.0, 0.0)
    };
    let content = icon_w + gap + galley.size().x;
    // 70% of Play's width, wider only when the content needs it.
    let button_w = (width * 0.7).max(content + PAD_X * 2.0).min(width);
    let (slot, slot_resp) = ui.allocate_exact_size(Vec2::new(width, BUTTON_H), Sense::hover());
    let slot_id = slot_resp.id;
    let rect = Rect::from_center_size(slot.center(), Vec2::new(button_w, BUTTON_H));
    let resp = ui
        .interact(rect, slot_id.with("tako"), Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand);
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        let hover = widgets::ease(
            ui,
            resp.id.with("hover"),
            resp.hovered(),
            theme::MOTION_FAST,
        );
        let fill = if resp.is_pointer_button_down_on() {
            tint(theme::mix(CIRCLE, Color32::BLACK, 0.8), 0.4)
        } else {
            widgets::lerp_color(tint(CIRCLE, 0.2), tint(CIRCLE, 0.32), hover)
        };
        let line = widgets::lerp_color(CIRCLE, OCTOPUS, hover);
        ui.painter().rect(
            rect,
            CornerRadius::same(theme::PILL),
            fill,
            Stroke::new(1.0, line),
            StrokeKind::Inside,
        );
        let mut x = rect.center().x - content / 2.0;
        if let Some(tex) = tex {
            let at = Rect::from_min_size(
                Pos2::new(x, rect.center().y - LOGO_SIZE / 2.0),
                Vec2::splat(LOGO_SIZE),
            );
            ui.painter().image(
                tex.id(),
                at,
                Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                Color32::WHITE,
            );
            x += icon_w + gap;
        }
        ui.painter().galley(
            Pos2::new(x, rect.center().y - galley.size().y / 2.0),
            galley,
            INK,
        );
        widgets::focus_ring(ui, &resp, rect, theme::PILL);
    }
    if resp.clicked() && url_ok(URL) {
        shell::open(URL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_the_tako_page() {
        assert!(url_ok(URL));
        assert_eq!(URL, "https://tako.id/profcsr");
        for bad in [
            "http://tako.id/profcsr",
            "https://tako.id/profcsr/",
            "https://tako.id.evil/profcsr",
            "https://tako.id/other",
            "",
        ] {
            assert!(!url_ok(bad), "{bad}");
        }
    }

    #[test]
    fn a_bundled_logo_is_a_png() {
        if let Some(png) = LOGO {
            assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"));
            let icon = eframe::icon_data::from_png_bytes(png).unwrap();
            assert!(icon.width > 0 && icon.height > 0);
        }
    }
}
