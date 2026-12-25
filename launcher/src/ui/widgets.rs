//! Building blocks, all from the theme's tokens: panels ("cards") with a
//! head, inset wells, page titles with an eyebrow, pill buttons (primary,
//! secondary, ghost, danger), chips, a segmented control, switch, select,
//! slider, progress pill, badges and provenance labels, stat tiles with
//! tabular numbers, fact and list rows, plain tables, a terminal pane, the
//! rail's navigation item, keycaps and a focus ring for keyboard use.
//!
//! Everything repaints only on input or while a short animation runs.

use eframe::egui::{
    self, Align, Align2, Color32, CornerRadius, Frame, Id, Layout, Margin, Pos2, Rect, Response,
    RichText, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo,
};

use super::theme::icon as glyph;
use super::theme::{self, PILL, R_CARD, R_CHIP, R_PANEL, Tone};
use crate::config::Choice;
use crate::i18n::tr;

/// Width kept for a select on the right of a setting row.
pub const CONTROL_W: f32 = 220.0;

// ---------------------------------------------------------------- focus

/// A 2 px accent ring with a 2 px gap around a focused control, shown
/// while the keyboard drives the window.
pub fn focus_ring(ui: &Ui, response: &Response, rect: Rect, radius: u8) {
    if response.has_focus() && theme::keyboard(ui.ctx()) {
        ui.painter().rect_stroke(
            rect.expand(2.0),
            CornerRadius::same(radius.saturating_add(2)),
            Stroke::new(2.0, theme::ACCENT),
            StrokeKind::Outside,
        );
    }
}

/// 0..1 towards `on`, eased, in `time` (none with reduced motion).
pub(super) fn ease(ui: &Ui, id: Id, on: bool, time: f32) -> f32 {
    ui.ctx().animate_bool_with_time(id, on, theme::motion(time))
}

// ---------------------------------------------------------------- icons

/// Paints an icon centred on `center`.
pub fn paint_icon(ui: &Ui, center: Pos2, c: char, size: f32, color: Color32) {
    ui.painter().text(
        center,
        Align2::CENTER_CENTER,
        c,
        theme::icon_font(size),
        color,
    );
}

/// The height of one line of text at `size`.
pub fn line_height(ui: &Ui, size: f32) -> f32 {
    ui.ctx().fonts_mut(|f| f.row_height(&theme::regular(size)))
}

/// An icon in a box as wide as the icon and as tall as one line of text at
/// `text_size`: beside top-aligned text it sits on the first line's middle.
pub fn line_icon(ui: &mut Ui, c: char, size: f32, color: Color32, text_size: f32) -> Response {
    let h = line_height(ui, text_size);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(size, h), Sense::hover());
    paint_icon(ui, rect.center(), c, size, color);
    resp
}

/// The one icon-and-text line: the icon on the middle of the text's first
/// line, the text wrapping beside it. `text` carries its own font.
pub fn icon_text(ui: &mut Ui, c: char, color: Color32, text: RichText, text_size: f32) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = theme::S2;
        let size = if text_size < theme::T_BODY {
            16.0
        } else {
            theme::ICON
        };
        line_icon(ui, c, size, color, text_size);
        ui.add(egui::Label::new(text).wrap());
    });
}

/// A small note with an icon (13 px, tertiary text).
pub fn icon_note(ui: &mut Ui, c: char, text: &str) {
    icon_text(
        ui,
        c,
        theme::TEXT_3,
        RichText::new(text)
            .font(theme::regular(theme::T_SMALL))
            .color(theme::TEXT_3),
        theme::T_SMALL,
    );
}

/// An icon as a widget (a fixed square).
pub fn icon(ui: &mut Ui, c: char, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    paint_icon(ui, rect.center(), c, size, color);
    resp
}

// ---------------------------------------------------------------- surfaces

/// A panel: the main surface, radius 20, a hairline, 24 px inside. Content
/// usually is a [`head`] and a [`body`].
pub fn card<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(theme::PANEL)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(R_PANEL))
        .inner_margin(Margin::same(theme::PANEL_PAD))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = theme::S2;
            add(ui)
        })
        .inner
}

/// Sizes a two-sided row measured last frame: the left block's height and
/// the right side's width and height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct RowSizes {
    left_h: f32,
    right_w: f32,
    right_h: f32,
}

impl RowSizes {
    fn load(ui: &Ui, id: Id, guess_w: f32) -> Self {
        ui.data(|d| d.get_temp::<RowSizes>(id)).unwrap_or(RowSizes {
            left_h: 0.0,
            right_w: guess_w,
            right_h: 0.0,
        })
    }
    /// Keeps this frame's sizes; when they moved, the frame is laid out
    /// again before it shows, so nothing jumps.
    fn store(self, ui: &Ui, id: Id, old: RowSizes) {
        let moved = (self.left_h - old.left_h).abs() > 0.5
            || (self.right_w - old.right_w).abs() > 0.5
            || (self.right_h - old.right_h).abs() > 0.5;
        if moved {
            ui.data_mut(|d| d.insert_temp(id, self));
            ui.ctx().request_discard("a row's sides changed size");
        }
    }
}

/// Outlines a laid-out rect while `--layout-debug` is on.
pub fn debug_rect(ui: &Ui, rect: Rect, color: Color32) {
    if theme::layout_debug(ui.ctx()) && rect.is_positive() {
        ui.painter().rect_stroke(
            rect,
            CornerRadius::ZERO,
            Stroke::new(1.0, color),
            StrokeKind::Inside,
        );
    }
}

/// One row with two sides: `left` (a block whose text wraps in the room
/// the right side leaves) and `right` (right-aligned). Both are centred on
/// the row's cross axis, which is as tall as the taller side (and at least
/// `min_height`). Sizes come from the frame before; a change re-runs the
/// frame invisibly, so the first frame shown is already right.
pub fn split_row<L, R>(
    ui: &mut Ui,
    key: impl std::hash::Hash + std::fmt::Debug,
    min_height: f32,
    guess: f32,
    left: impl FnOnce(&mut Ui) -> L,
    right: impl FnOnce(&mut Ui) -> R,
) -> (L, R) {
    let id = ui.scope_id().with(("split-row", key));
    let old = RowSizes::load(ui, id, guess);
    let full = ui.available_rect_before_wrap();
    let gap = if old.right_w > 0.0 { theme::S4 } else { 0.0 };
    let left_w = (full.width() - old.right_w - gap).max(120.0);
    let row_h = min_height.max(old.left_h).max(old.right_h);

    let left_top = full.min.y + ((row_h - old.left_h) / 2.0).max(0.0);
    let left_rect = Rect::from_min_max(
        Pos2::new(full.min.x, left_top),
        Pos2::new(full.min.x + left_w, full.max.y.max(left_top)),
    );
    let mut lui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id.with("left"))
            .max_rect(left_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    lui.spacing_mut().item_spacing.x = theme::S2;
    let l = left(&mut lui);
    let left_used = lui.min_rect();

    let right_rect = Rect::from_min_max(
        Pos2::new(full.min.x + left_w + gap, full.min.y),
        Pos2::new(full.max.x, full.min.y + row_h.max(left_used.height())),
    );
    let mut rui = ui.new_child(
        egui::UiBuilder::new()
            .id_salt(id.with("right"))
            .max_rect(right_rect)
            .layout(Layout::right_to_left(Align::Center)),
    );
    rui.spacing_mut().item_spacing.x = theme::S2;
    let r = right(&mut rui);
    let used = rui.min_rect();

    let now = RowSizes {
        left_h: left_used.height(),
        right_w: if used.width() > 0.5 {
            used.width()
        } else {
            0.0
        },
        right_h: if used.width() > 0.5 {
            used.height()
        } else {
            0.0
        },
    };
    now.store(ui, id, old);
    debug_rect(ui, left_used, Color32::from_rgb(0, 200, 255));
    debug_rect(ui, used, Color32::from_rgb(255, 200, 0));
    let mut all = Rect::from_min_size(full.min, Vec2::new(full.width(), row_h));
    all = all.union(left_used);
    if used.is_positive() {
        all = all.union(used);
    }
    ui.advance_cursor_after_rect(all);
    (l, r)
}

/// A card's head: the title (and its sub-line) on the left, actions on the
/// right, both centred on each other: with a sub-line the actions sit in the
/// middle of the two lines. Every card's head follows this one rule.
pub fn head(ui: &mut Ui, title_text: &str, sub: Option<&str>, actions: impl FnOnce(&mut Ui)) {
    split_row(
        ui,
        ("head", title_text),
        0.0,
        0.0,
        |ui| {
            ui.spacing_mut().item_spacing.y = theme::S1;
            ui.add(
                egui::Label::new(RichText::new(title_text).font(theme::strong(theme::T_TITLE)))
                    .wrap(),
            );
            if let Some(s) = sub {
                ui.add(egui::Label::new(RichText::new(s).color(theme::TEXT_2)).wrap());
            }
        },
        actions,
    );
}

/// A card's content (16 px under a head, none at the top of a card).
pub fn body<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    if ui.min_rect().height() > 1.0 {
        ui.add_space(theme::S4 - ui.spacing().item_spacing.y);
    }
    ui.vertical(|ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = theme::S2;
        add(ui)
    })
    .inner
}

/// An inset well inside a panel (radius 12, concentric with the panel's
/// 20 at an 8 px gap): stat groups, code, the terminal.
pub fn well<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(theme::INSET)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = theme::S2;
            add(ui)
        })
        .inner
}

/// A page's own title: eyebrow, title, a terse sub-line.
pub fn page_title(ui: &mut Ui, eyebrow_text: &str, title_text: &str, sub: &str) {
    ui.add_space(theme::S2);
    eyebrow(ui, eyebrow_text);
    ui.add_space(-theme::S1);
    ui.label(RichText::new(title_text).font(theme::bold(theme::T_H1)));
    if !sub.is_empty() {
        ui.add(
            egui::Label::new(
                RichText::new(sub)
                    .font(theme::regular(theme::T_BODY))
                    .color(theme::TEXT_2),
            )
            .wrap(),
        );
    }
    ui.add_space(theme::S4);
}

/// A small uppercase tracked label above a section or value.
pub fn eyebrow(ui: &mut Ui, text: &str) -> Response {
    ui.label(
        RichText::new(text.to_uppercase())
            .font(theme::strong(12.0))
            .extra_letter_spacing(1.0)
            .color(theme::TEXT_3),
    )
}

pub fn title(ui: &mut Ui, text: &str) {
    ui.label(RichText::new(text).font(theme::strong(theme::T_BODY + 1.0)));
}

pub fn weak(ui: &mut Ui, text: &str) -> Response {
    ui.add(egui::Label::new(RichText::new(text).color(theme::TEXT_2)).wrap())
}

pub fn small_weak(ui: &mut Ui, text: &str) -> Response {
    ui.add(
        egui::Label::new(
            RichText::new(text)
                .font(theme::regular(theme::T_SMALL))
                .color(theme::TEXT_3),
        )
        .wrap(),
    )
}

/// A tinted block (banner, warning) with the tone's icon.
pub fn notice<R>(ui: &mut Ui, tone: Tone, add: impl FnOnce(&mut Ui) -> R) -> R {
    let edge = match tone {
        Tone::Neutral | Tone::Accent => theme::LINE_STRONG,
        t => theme::mix(t.color(), theme::BG, 0.32),
    };
    Frame::new()
        .fill(tone.wash())
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(Margin {
            left: 16,
            right: 16,
            top: 12,
            bottom: 12,
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = theme::S3;
                line_icon(ui, tone.icon(), theme::ICON, tone.color(), theme::T_BODY);
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = theme::S1;
                    add(ui)
                })
                .inner
            })
            .inner
        })
        .inner
}

/// A hairline between rows.
pub fn divider(ui: &mut Ui) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter().hline(
        rect.x_range(),
        rect.center().y,
        Stroke::new(1.0, theme::LINE),
    );
}

// ---------------------------------------------------------------- buttons

/// What a pill button is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The one thing to do on a view: filled accent.
    Primary,
    /// A raised neutral button.
    Secondary,
    /// Text only, a fill on hover.
    Ghost,
    /// Destructive: danger-tinted, always with an icon and a word.
    Danger,
}

/// In a wrapping row, starts the next row when a widget of `size` no longer
/// fits in this one. (A widget drawn in a child scope, as every enabled or
/// disabled one is, cannot wrap by itself: the scope begins at the cursor.)
fn wrap_before(ui: &mut Ui, size: Vec2) {
    let row_start = ui.cursor().left() <= ui.max_rect().left() + 0.5;
    if ui.layout().main_wrap()
        && ui.layout().is_horizontal()
        && !row_start
        && ui.available_size_before_wrap().x < size.x
    {
        ui.end_row();
    }
}

/// A pill button: optional leading icon, a label, at least `min` in size
/// (height at least 40). Disabled buttons do nothing and say so on hover.
pub fn button(
    ui: &mut Ui,
    kind: Kind,
    lead: Option<char>,
    text: &str,
    min: Vec2,
    enabled: bool,
) -> Response {
    let font = match kind {
        Kind::Primary | Kind::Danger => theme::strong(theme::T_BODY),
        _ => theme::medium(theme::T_BODY),
    };
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_string(), font, Color32::PLACEHOLDER);
    let h = min.y.max(theme::H_CONTROL);
    let icon_w = if lead.is_some() { theme::ICON } else { 0.0 };
    let gap = if lead.is_some() && !text.is_empty() {
        theme::S2
    } else {
        0.0
    };
    let pad = if text.is_empty() {
        (h - icon_w) / 2.0
    } else if lead.is_some() {
        16.0
    } else {
        20.0
    };
    let content = icon_w + gap + galley.size().x;
    let w = (content + pad * 2.0).max(min.x);
    wrap_before(ui, Vec2::new(w, h));
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, h), Sense::click());
        resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, enabled, text));
        if ui.is_rect_visible(rect) {
            let hover = ease(
                ui,
                resp.id.with("hover"),
                resp.hovered(),
                theme::MOTION_FAST,
            );
            let down = resp.is_pointer_button_down_on();
            let (base, over, ink, stroke) = match (kind, enabled) {
                (_, false) => (
                    theme::RAISED,
                    theme::RAISED,
                    theme::TEXT_3,
                    Color32::TRANSPARENT,
                ),
                (Kind::Primary, _) => (
                    theme::ACCENT,
                    theme::mix(theme::ACCENT, Color32::WHITE, 0.88),
                    theme::ON_ACCENT,
                    Color32::TRANSPARENT,
                ),
                (Kind::Secondary, _) => (theme::RAISED, theme::HOVER, theme::TEXT, theme::LINE),
                (Kind::Ghost, _) => (
                    Color32::TRANSPARENT,
                    theme::RAISED,
                    theme::TEXT_2,
                    Color32::TRANSPARENT,
                ),
                (Kind::Danger, _) => (
                    Tone::Bad.fill(),
                    theme::mix(theme::BAD, theme::PANEL, 0.26),
                    Tone::Bad.ink(),
                    theme::mix(theme::BAD, theme::PANEL, 0.4),
                ),
            };
            let mut fill = lerp_color(base, over, hover);
            if down {
                fill = match kind {
                    Kind::Primary => theme::mix(theme::ACCENT, theme::BG, 0.85),
                    Kind::Danger => theme::mix(theme::BAD, theme::PANEL, 0.32),
                    _ => theme::PRESSED,
                };
            }
            let ink = if kind == Kind::Ghost && enabled {
                lerp_color(ink, theme::TEXT, hover)
            } else {
                ink
            };
            let p = ui.painter();
            p.rect(
                rect,
                CornerRadius::same(PILL),
                fill,
                Stroke::new(1.0, stroke),
                StrokeKind::Inside,
            );
            let mut x = rect.center().x - content / 2.0;
            if let Some(c) = lead {
                paint_icon(
                    ui,
                    Pos2::new(x + icon_w / 2.0, rect.center().y),
                    c,
                    theme::ICON,
                    ink,
                );
                x += icon_w + gap;
            }
            ui.painter().galley(
                Pos2::new(x, rect.center().y - galley.size().y / 2.0),
                galley,
                ink,
            );
            focus_ring(ui, &resp, rect, PILL);
        }
        if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        }
    })
    .inner
}

pub(super) fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    if t <= 0.0 {
        return a;
    }
    if t >= 1.0 {
        return b;
    }
    Color32::from_rgba_premultiplied(
        egui::lerp(f32::from(a.r())..=f32::from(b.r()), t).round() as u8,
        egui::lerp(f32::from(a.g())..=f32::from(b.g()), t).round() as u8,
        egui::lerp(f32::from(a.b())..=f32::from(b.b()), t).round() as u8,
        egui::lerp(f32::from(a.a())..=f32::from(b.a()), t).round() as u8,
    )
}

/// The accent-filled main action (one per view).
pub fn primary(ui: &mut Ui, text: &str, size: Vec2, enabled: bool) -> Response {
    button(ui, Kind::Primary, None, text, size, enabled)
}

/// The main action with an icon.
pub fn primary_icon(ui: &mut Ui, c: char, text: &str, size: Vec2, enabled: bool) -> Response {
    button(ui, Kind::Primary, Some(c), text, size, enabled)
}

/// A raised neutral button.
pub fn secondary(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, Kind::Secondary, None, text, Vec2::ZERO, enabled)
}

/// A raised neutral button with an icon.
pub fn secondary_icon(ui: &mut Ui, c: char, text: &str, enabled: bool) -> Response {
    button(ui, Kind::Secondary, Some(c), text, Vec2::ZERO, enabled)
}

/// A quiet text button.
pub fn ghost(ui: &mut Ui, text: &str, enabled: bool) -> Response {
    button(ui, Kind::Ghost, None, text, Vec2::ZERO, enabled)
}

/// A quiet text button with an icon.
pub fn ghost_icon(ui: &mut Ui, c: char, text: &str, enabled: bool) -> Response {
    button(ui, Kind::Ghost, Some(c), text, Vec2::ZERO, enabled)
}

/// A destructive action: danger tint, an icon and a word.
pub fn danger(ui: &mut Ui, text: &str, size: Vec2, enabled: bool) -> Response {
    button(
        ui,
        Kind::Danger,
        Some(glyph::STOP_CIRCLE),
        text,
        size,
        enabled,
    )
}

/// A destructive action with its own icon.
pub fn danger_icon(ui: &mut Ui, c: char, text: &str, size: Vec2, enabled: bool) -> Response {
    button(ui, Kind::Danger, Some(c), text, size, enabled)
}

/// A round icon-only ghost button (close, more).
pub fn icon_button(ui: &mut Ui, c: char, label: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(32.0), Sense::click());
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), label));
    let hover = ease(
        ui,
        resp.id.with("hover"),
        resp.hovered(),
        theme::MOTION_FAST,
    );
    if hover > 0.0 {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(PILL),
            lerp_color(Color32::TRANSPARENT, theme::RAISED, hover),
        );
    }
    paint_icon(
        ui,
        rect.center(),
        c,
        theme::ICON,
        lerp_color(theme::TEXT_2, theme::TEXT, hover),
    );
    focus_ring(ui, &resp, rect, PILL);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(label)
}

/// A small close (x) button.
pub fn close_button(ui: &mut Ui) -> Response {
    icon_button(ui, glyph::CLOSE, tr("btn.close"))
}

// ---------------------------------------------------------------- choice controls

/// A clickable pill (preset chips, filters): selected ones carry the soft
/// accent and a check.
pub fn chip(ui: &mut Ui, text: &str, selected: bool, enabled: bool) -> Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        theme::medium(theme::T_BODY),
        Color32::PLACEHOLDER,
    );
    let check = if selected { 18.0 + 6.0 } else { 0.0 };
    let size = Vec2::new(galley.size().x + check + 32.0, theme::H_CONTROL);
    wrap_before(ui, size);
    ui.add_enabled_ui(enabled, |ui| {
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        resp.widget_info(|| WidgetInfo::selected(egui::Role::RadioButton, enabled, selected, text));
        if ui.is_rect_visible(rect) {
            let hover = ease(
                ui,
                resp.id.with("hover"),
                resp.hovered(),
                theme::MOTION_FAST,
            );
            let (fill, over, ink, stroke) = match (selected, enabled) {
                (true, _) => (
                    theme::ACCENT_SOFT,
                    theme::ACCENT_SOFT_HOVER,
                    theme::ACCENT_INK,
                    theme::mix(theme::ACCENT, theme::PANEL, 0.4),
                ),
                (false, true) => (theme::RAISED, theme::HOVER, theme::TEXT, theme::LINE),
                (false, false) => (
                    Color32::TRANSPARENT,
                    Color32::TRANSPARENT,
                    theme::TEXT_3,
                    theme::LINE,
                ),
            };
            ui.painter().rect(
                rect,
                CornerRadius::same(PILL),
                lerp_color(fill, over, hover),
                Stroke::new(1.0, stroke),
                StrokeKind::Inside,
            );
            let mut x = rect.left() + 16.0;
            if selected {
                paint_icon(
                    ui,
                    Pos2::new(x + 9.0, rect.center().y),
                    glyph::CHECK,
                    18.0,
                    ink,
                );
                x += check;
            }
            ui.painter().galley(
                Pos2::new(x, rect.center().y - galley.size().y / 2.0),
                galley,
                ink,
            );
            focus_ring(ui, &resp, rect, PILL);
        }
        if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand)
        } else {
            resp
        }
    })
    .inner
}

/// Equal-width segments in a pill track; the selection slides between
/// them. `selected` may be none. Returns the clicked index.
pub fn segmented(
    ui: &mut Ui,
    labels: &[&str],
    selected: Option<usize>,
    height: f32,
) -> Option<usize> {
    let n = labels.len().max(1);
    let h = height.max(theme::H_CONTROL);
    let full = ui.available_width();
    let (track, _) = ui.allocate_exact_size(Vec2::new(full, h), Sense::hover());
    let pad = 4.0;
    let seg_w = (track.width() - pad * 2.0) / n as f32;
    let seg = |i: f32| {
        Rect::from_min_size(
            Pos2::new(track.left() + pad + seg_w * i, track.top() + pad),
            Vec2::new(seg_w, h - pad * 2.0),
        )
    };
    let enabled = ui.is_enabled();
    ui.painter().rect(
        track,
        CornerRadius::same(PILL),
        theme::INSET,
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    let id = ui.scope_id().with(("segmented", labels.first().copied()));
    if let Some(s) = selected {
        let x = ui
            .ctx()
            .animate_value_with_time(id, s as f32, theme::motion(theme::MOTION));
        ui.painter().rect(
            seg(x),
            CornerRadius::same(PILL),
            if enabled {
                theme::ACCENT_SOFT
            } else {
                theme::RAISED
            },
            Stroke::new(1.0, theme::mix(theme::ACCENT, theme::PANEL, 0.4)),
            StrokeKind::Inside,
        );
    }
    let mut clicked = None;
    for (i, label) in labels.iter().enumerate() {
        let rect = seg(i as f32);
        let resp = ui.interact(rect, id.with(i), Sense::click());
        let on = selected == Some(i);
        resp.widget_info(|| WidgetInfo::selected(egui::Role::Tab, enabled, on, *label));
        let hover = ease(
            ui,
            resp.id.with("hover"),
            resp.hovered() && !on,
            theme::MOTION_FAST,
        );
        if hover > 0.0 {
            ui.painter().rect_filled(
                rect,
                CornerRadius::same(PILL),
                lerp_color(Color32::TRANSPARENT, theme::RAISED, hover),
            );
        }
        let ink = if !enabled {
            theme::TEXT_3
        } else if on {
            theme::ACCENT_INK
        } else {
            lerp_color(theme::TEXT_2, theme::TEXT, hover)
        };
        ui.painter().text(
            rect.center(),
            Align2::CENTER_CENTER,
            *label,
            if on {
                theme::strong(theme::T_BODY)
            } else {
                theme::medium(theme::T_BODY)
            },
            ink,
        );
        focus_ring(ui, &resp, rect, PILL);
        if enabled && resp.clicked() {
            clicked = Some(i);
        }
        if enabled {
            resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        }
    }
    clicked
}

/// An on/off switch (44 x 24). Returns true when flipped.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let size = Vec2::new(44.0, 24.0);
    let (rect, mut response) = ui.allocate_exact_size(size, Sense::click());
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| WidgetInfo::selected(egui::Role::Switch, ui.is_enabled(), *on, label));
    if ui.is_rect_visible(rect) {
        let t = ease(ui, response.id, *on, theme::MOTION_FAST);
        let hover = ease(
            ui,
            response.id.with("hover"),
            response.hovered() && ui.is_enabled(),
            theme::MOTION_FAST,
        );
        let off = lerp_color(
            theme::PRESSED,
            theme::mix(theme::TEXT_3, theme::PANEL, 0.45),
            hover,
        );
        let on_c = lerp_color(
            theme::ACCENT,
            theme::mix(theme::ACCENT, Color32::WHITE, 0.88),
            hover,
        );
        let track = lerp_color(off, on_c, t);
        let painter = ui.painter();
        painter.rect_filled(rect, CornerRadius::same(PILL), track);
        let r = rect.height() / 2.0 - 3.0;
        let x = egui::lerp((rect.left() + r + 3.0)..=(rect.right() - r - 3.0), t);
        let knob = lerp_color(theme::TEXT_2, Color32::WHITE, t);
        painter.circle_filled(Pos2::new(x, rect.center().y), r, knob);
        focus_ring(ui, &response, rect, PILL);
    }
    if ui.is_enabled() {
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .changed()
    } else {
        false
    }
}

/// Styles a ComboBox like the other pills (40 high, raised, a chevron).
fn pill_combo<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    ui.scope(|ui| {
        let v = ui.visuals_mut();
        for (w, fill) in [
            (&mut v.widgets.inactive, theme::RAISED),
            (&mut v.widgets.hovered, theme::HOVER),
            (&mut v.widgets.active, theme::PRESSED),
            (&mut v.widgets.open, theme::HOVER),
        ] {
            w.corner_radius = CornerRadius::same(PILL);
            w.weak_bg_fill = fill;
            w.bg_fill = fill;
        }
        ui.spacing_mut().button_padding = Vec2::new(16.0, 10.0);
        ui.spacing_mut().interact_size.y = theme::H_CONTROL;
        add(ui)
    })
    .inner
}

fn chevron(ui: &Ui, rect: Rect, visuals: &egui::style::WidgetVisuals, open: bool) {
    let c = if open {
        theme::ACCENT_INK
    } else {
        theme::TEXT_2
    };
    let _ = visuals;
    ui.painter().text(
        rect.center() - Vec2::new(4.0, 0.0),
        Align2::CENTER_CENTER,
        glyph::EXPAND_MORE,
        theme::icon_font(theme::ICON),
        c,
    );
}

/// A drop-down of a choice's values. Returns true when changed.
pub fn choice<C: Choice>(ui: &mut Ui, id: &str, value: &mut C) -> bool {
    let mut changed = false;
    pill_combo(ui, |ui| {
        let r = egui::ComboBox::from_id_salt(id)
            .selected_text(tr(value.label_key()))
            .width(CONTROL_W - 10.0)
            .icon(chevron)
            .show_ui(ui, |ui| {
                for &c in C::ALL {
                    if ui
                        .selectable_label(*value == c, tr(c.label_key()))
                        .clicked()
                        && *value != c
                    {
                        *value = c;
                        changed = true;
                    }
                }
            });
        focus_ring(ui, &r.response, r.response.rect, PILL);
    });
    changed
}

/// A drop-down of text values. Returns the picked value when it changed.
/// A current value that is not offered is shown as itself.
pub fn select(
    ui: &mut Ui,
    id: &str,
    current: &str,
    values: &[&str],
    label: impl Fn(&str) -> String,
) -> Option<String> {
    let mut picked = None;
    pill_combo(ui, |ui| {
        let r = egui::ComboBox::from_id_salt(id)
            .selected_text(label(current))
            .width(CONTROL_W - 10.0)
            .icon(chevron)
            .show_ui(ui, |ui| {
                for &v in values {
                    if ui.selectable_label(v == current, label(v)).clicked() && v != current {
                        picked = Some(v.to_string());
                    }
                }
            });
        focus_ring(ui, &r.response, r.response.rect, PILL);
    });
    picked
}

/// A narrow drop-down of keys (the first entry is "no key", shown as
/// `none`). Returns the picked entry when it changed.
pub fn key_select(
    ui: &mut Ui,
    id: impl std::hash::Hash + std::fmt::Debug,
    current: &str,
    keys: &[String],
    none: &str,
) -> Option<String> {
    let mut picked = None;
    let shown = if current.is_empty() { none } else { current };
    pill_combo(ui, |ui| {
        let r = egui::ComboBox::from_id_salt(id)
            .selected_text(shown)
            .width(116.0)
            .height(320.0)
            .icon(chevron)
            .show_ui(ui, |ui| {
                if ui.selectable_label(current.is_empty(), none).clicked() && !current.is_empty() {
                    picked = Some(String::new());
                }
                for k in keys {
                    if ui.selectable_label(k == current, k).clicked() && k != current {
                        picked = Some(k.clone());
                    }
                }
            });
        focus_ring(ui, &r.response, r.response.rect, PILL);
    });
    picked
}

/// A pill slider: drag, click, or arrow keys when focused. Returns true
/// when the value changed.
pub fn slider(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    width: f32,
    label: &str,
) -> bool {
    let (rect, resp) =
        ui.allocate_exact_size(Vec2::new(width, theme::H_CONTROL), Sense::click_and_drag());
    let (lo, hi) = (*range.start(), *range.end());
    let old = *value;
    let knob_r = 9.0;
    let x0 = rect.left() + knob_r;
    let x1 = rect.right() - knob_r;
    if let Some(p) = resp.interact_pointer_pos()
        && (resp.dragged() || resp.clicked())
    {
        let t = ((p.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
        *value = lo + t * (hi - lo);
    }
    if resp.has_focus() {
        let (l, r) = ui.input(|i| {
            (
                i.key_pressed(egui::Key::ArrowLeft) || i.key_pressed(egui::Key::ArrowDown),
                i.key_pressed(egui::Key::ArrowRight) || i.key_pressed(egui::Key::ArrowUp),
            )
        });
        if l {
            *value -= step;
        }
        if r {
            *value += step;
        }
    }
    if step > 0.0 {
        *value = lo + ((*value - lo) / step).round() * step;
    }
    *value = value.clamp(lo, hi);
    resp.widget_info(|| WidgetInfo::slider(ui.is_enabled(), f64::from(*value), label));
    let t = if hi > lo {
        (*value - lo) / (hi - lo)
    } else {
        0.0
    };
    let cy = rect.center().y;
    let track = Rect::from_min_max(Pos2::new(x0, cy - 3.0), Pos2::new(x1, cy + 3.0));
    let p = ui.painter();
    p.rect_filled(track, CornerRadius::same(PILL), theme::PRESSED);
    let kx = egui::lerp(x0..=x1, t);
    p.rect_filled(
        Rect::from_min_max(track.min, Pos2::new(kx, track.max.y)),
        CornerRadius::same(PILL),
        theme::ACCENT,
    );
    let hover = ease(
        ui,
        resp.id.with("hover"),
        resp.hovered() || resp.dragged(),
        theme::MOTION_FAST,
    );
    p.circle_filled(Pos2::new(kx, cy), knob_r + hover * 2.0, Color32::WHITE);
    if resp.has_focus() && theme::keyboard(ui.ctx()) {
        p.circle_stroke(
            Pos2::new(kx, cy),
            knob_r + 4.0,
            Stroke::new(2.0, theme::ACCENT),
        );
    }
    (*value - old).abs() > f32::EPSILON
}

/// A text field in a pill with a leading icon. Returns its response.
pub fn search_field(ui: &mut Ui, text: &mut String, hint: &str, width: f32) -> Response {
    let mut resp = None;
    let frame = Frame::new()
        .fill(theme::INSET)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(PILL))
        .inner_margin(Margin {
            left: 12,
            right: 16,
            top: 0,
            bottom: 0,
        })
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.set_height(theme::H_CONTROL - 2.0);
                ui.spacing_mut().item_spacing.x = theme::S2;
                icon(ui, glyph::SEARCH, theme::ICON, theme::TEXT_3);
                resp = Some(
                    ui.add(
                        egui::TextEdit::singleline(text)
                            .frame(egui::Frame::NONE)
                            .hint_text(RichText::new(hint).color(theme::TEXT_3))
                            .align(Align2::LEFT_CENTER)
                            .min_size(Vec2::new(0.0, theme::H_CONTROL - 2.0))
                            .desired_width(width - 60.0),
                    ),
                );
            });
        });
    let resp = resp.unwrap_or_else(|| frame.response.clone());
    if resp.has_focus() {
        ui.painter().rect_stroke(
            frame.response.rect,
            CornerRadius::same(PILL),
            Stroke::new(
                if theme::keyboard(ui.ctx()) { 2.0 } else { 1.0 },
                theme::ACCENT,
            ),
            StrokeKind::Inside,
        );
    }
    resp
}

// ---------------------------------------------------------------- status

/// A tinted pill badge.
pub fn badge(ui: &mut Ui, text: &str, tone: Tone) -> Response {
    badge_with(ui, None, text, tone)
}

/// A badge with a leading icon.
pub fn badge_icon(ui: &mut Ui, c: char, text: &str, tone: Tone) -> Response {
    badge_with(ui, Some(c), text, tone)
}

fn badge_with(ui: &mut Ui, lead: Option<char>, text: &str, tone: Tone) -> Response {
    let galley = ui.painter().layout_no_wrap(
        text.to_string(),
        theme::medium(theme::T_SMALL),
        Color32::PLACEHOLDER,
    );
    let icon_w = if lead.is_some() { 16.0 + 4.0 } else { 0.0 };
    let size = Vec2::new(galley.size().x + icon_w + 20.0, 24.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::hover());
    if ui.is_rect_visible(rect) {
        ui.painter()
            .rect_filled(rect, CornerRadius::same(PILL), tone.fill());
        let mut x = rect.left() + 10.0;
        if let Some(c) = lead {
            paint_icon(ui, Pos2::new(x + 8.0, rect.center().y), c, 16.0, tone.ink());
            x += icon_w;
        }
        ui.painter().galley(
            Pos2::new(x, rect.center().y - galley.size().y / 2.0),
            galley,
            tone.ink(),
        );
    }
    resp
}

/// Where a value comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Prov {
    Measured,
    /// Every frame counted by the program's own 5-second figures (no
    /// frame-time file): exact counts and times, no per-frame list.
    Counted,
    Estimated,
    /// A person's rating (no page shows one yet; kept so every value can
    /// carry the same four labels).
    #[allow(dead_code)]
    Tester,
    NotMeasured,
}

pub fn provenance(ui: &mut Ui, p: Prov) -> Response {
    let (key, tone) = match p {
        Prov::Measured => ("prov.measured", Tone::Good),
        Prov::Counted => ("prov.counted", Tone::Good),
        Prov::Estimated => ("prov.estimated", Tone::Warn),
        Prov::Tester => ("prov.tester", Tone::Accent),
        Prov::NotMeasured => ("prov.not_measured", Tone::Neutral),
    };
    badge(ui, tr(key), tone).on_hover_text(tr(&format!("{key}.tip")))
}

/// A small "?" that explains on hover.
pub fn help(ui: &mut Ui, text: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
    let c = if resp.hovered() {
        theme::TEXT_2
    } else {
        theme::TEXT_3
    };
    paint_icon(ui, rect.center(), glyph::HELP, 18.0, c);
    resp.on_hover_text(text)
}

/// A status mark: a check (`Some(true)`), a cross (`Some(false)`) or a
/// dash (`None`), in `color`.
pub fn mark(ui: &mut Ui, state: Option<bool>, color: Color32) {
    let c = match state {
        Some(true) => glyph::CHECK,
        Some(false) => glyph::CLOSE,
        None => glyph::REMOVE,
    };
    line_icon(ui, c, theme::ICON, color, theme::T_BODY);
}

/// A round status dot.
pub fn dot(ui: &mut Ui, color: Color32) {
    let rect = dot_slot(ui);
    paint_dot(ui, rect.center(), color);
}

/// The room a status dot takes in a row.
pub fn dot_slot(ui: &mut Ui) -> Rect {
    ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover()).0
}

/// A status dot painted at `center` (for a row taller than the dot's own).
pub fn paint_dot(ui: &Ui, center: Pos2, color: Color32) {
    ui.painter()
        .circle_filled(center, 6.0, theme::mix(color, theme::PANEL, 0.25));
    ui.painter().circle_filled(center, 4.0, color);
}

/// A progress pill: a track with an inset fill; `None` runs an
/// indeterminate sweep (repaints only while shown).
pub fn progress(ui: &mut Ui, fraction: Option<f32>) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(ui.available_width(), 12.0), Sense::hover());
    let p = ui.painter();
    p.rect(
        rect,
        CornerRadius::same(PILL),
        theme::INSET,
        Stroke::new(1.0, theme::LINE),
        StrokeKind::Inside,
    );
    let inner = rect.shrink(2.0);
    let fill = match fraction {
        Some(f) => {
            let f = f.clamp(0.0, 1.0);
            if f <= 0.0 {
                return;
            }
            let w = (inner.width() * f).max(inner.height());
            Rect::from_min_size(inner.min, Vec2::new(w, inner.height()))
        }
        None => {
            ui.ctx().request_repaint();
            let t = (ui.input(|i| i.time) * 0.6).fract() as f32;
            let seg = inner.width() * 0.3;
            let x = inner.left() - seg + (inner.width() + seg) * t;
            Rect::from_min_max(
                Pos2::new(x.max(inner.left()), inner.top()),
                Pos2::new((x + seg).min(inner.right()), inner.bottom()),
            )
        }
    };
    p.rect_filled(fill, CornerRadius::same(PILL), theme::ACCENT);
}

// ---------------------------------------------------------------- data

/// One stat tile's content.
pub struct Stat<'a> {
    pub label: &'a str,
    pub value: String,
    pub unit: &'a str,
    pub prov: Option<Prov>,
    /// A signed difference and whether it is better (success) or worse.
    pub delta: Option<(String, Option<bool>)>,
}

impl<'a> Stat<'a> {
    pub fn new(label: &'a str, value: impl Into<String>, unit: &'a str) -> Self {
        Self {
            label,
            value: value.into(),
            unit,
            prov: None,
            delta: None,
        }
    }
    pub fn prov(mut self, p: Prov) -> Self {
        self.prov = Some(p);
        self
    }
    #[allow(dead_code)]
    pub fn delta(mut self, text: impl Into<String>, better: Option<bool>) -> Self {
        self.delta = Some((text.into(), better));
        self
    }
}

/// Stat tiles in `cols` equal columns: label, a big tabular number with
/// its unit, then its provenance and change.
pub fn stat_tiles(ui: &mut Ui, stats: Vec<Stat<'_>>, cols: usize) {
    let cols = cols.max(1);
    let mut rows = stats.into_iter().peekable();
    while rows.peek().is_some() {
        let chunk: Vec<Stat<'_>> = rows.by_ref().take(cols).collect();
        ui.scope(|ui| {
            ui.spacing_mut().item_spacing.x = theme::S2;
            ui.columns(cols, |c| {
                for (i, s) in chunk.into_iter().enumerate() {
                    stat_tile(&mut c[i], s);
                }
            });
        });
    }
}

fn stat_tile(ui: &mut Ui, s: Stat<'_>) {
    Frame::new()
        .fill(theme::INSET)
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(Margin::same(16))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = theme::S1;
            eyebrow(ui, s.label);
            number_with_unit(ui, &s.value, s.unit);
            if s.prov.is_some() || s.delta.is_some() {
                ui.horizontal(|ui| {
                    if let Some((text, better)) = &s.delta {
                        let (c, tone) = match better {
                            Some(true) => (glyph::ARROW_UP, Tone::Good),
                            Some(false) => (glyph::ARROW_DOWN, Tone::Bad),
                            None => (glyph::REMOVE, Tone::Neutral),
                        };
                        badge_icon(ui, c, text, tone);
                    }
                    if let Some(p) = s.prov {
                        provenance(ui, p);
                    }
                });
            }
        });
}

/// A big tabular number and its small unit, sharing one baseline.
pub fn number_with_unit(ui: &mut Ui, value: &str, unit: &str) {
    let big = theme::bold(theme::T_H1);
    let small = theme::medium(theme::T_BODY);
    let v = ui
        .painter()
        .layout_no_wrap(value.to_string(), big.clone(), theme::TEXT);
    let u = ui
        .painter()
        .layout_no_wrap(unit.to_string(), small.clone(), theme::TEXT_2);
    let gap = if unit.is_empty() {
        0.0
    } else {
        theme::S1 + 1.0
    };
    let size = Vec2::new(v.size().x + gap + u.size().x, v.size().y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    // Inter's baseline is the same share of every size.
    let base = |s: f32| s * theme::INTER_BASELINE;
    let unit_top = rect.top() + base(theme::T_H1) - base(theme::T_BODY);
    ui.painter().galley(rect.min, v.clone(), theme::TEXT);
    if !unit.is_empty() {
        ui.painter().galley(
            Pos2::new(rect.left() + v.size().x + gap, unit_top),
            u,
            theme::TEXT_2,
        );
    }
    debug_rect(ui, rect, Color32::from_rgb(0, 200, 255));
}

/// A fact row: label on the left, value on the right; hairlines between
/// rows (none above the first, none under the last).
pub fn fact(ui: &mut Ui, label: &str, value: impl FnOnce(&mut Ui)) {
    if ui.min_rect().height() > 1.0 {
        divider(ui);
    }
    ui.horizontal(|ui| {
        ui.set_min_height(36.0);
        ui.label(RichText::new(label).color(theme::TEXT_2));
        ui.with_layout(Layout::right_to_left(Align::Center), value);
    });
}

/// A setting row: title and explanation on the left, control on the right.
pub fn row<R>(ui: &mut Ui, title_text: &str, desc: &str, control: impl FnOnce(&mut Ui) -> R) -> R {
    row_with(ui, title_text, desc, |_| {}, control)
}

/// A setting row with badges after the title. The control keeps its room;
/// the text wraps beside it.
pub fn row_with<R>(
    ui: &mut Ui,
    title_text: &str,
    desc: &str,
    badges: impl FnOnce(&mut Ui),
    control: impl FnOnce(&mut Ui) -> R,
) -> R {
    split_row(
        ui,
        ("row", title_text),
        52.0,
        CONTROL_W,
        |ui| {
            ui.add_space(theme::S1);
            ui.spacing_mut().item_spacing.y = theme::S1;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                // Rows as tall as a badge, so the title and the badges share one middle.
                ui.set_row_height(24.0);
                ui.label(RichText::new(title_text).font(theme::medium(theme::T_BODY)));
                badges(ui);
            });
            if !desc.is_empty() {
                small_weak(ui, desc);
            }
            ui.add_space(theme::S1);
        },
        control,
    )
    .1
}

/// A list row: a lead icon in a small tile, a title and meta line, and a
/// trailing value or control.
pub fn list_row<R>(
    ui: &mut Ui,
    lead: Option<(char, Color32)>,
    title_text: &str,
    meta: &str,
    trailing: impl FnOnce(&mut Ui) -> R,
) -> R {
    split_row(
        ui,
        ("list", title_text),
        52.0,
        0.0,
        |ui| {
            // No minimum height here: `split_row` gives the row its 52 px and centres this
            // block in it, so the text sits in the middle of the row, not at its top.
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = theme::S3;
                // The tile's room is taken first; it is painted after the text, centred on
                // the text block's middle (a two-line block is taller than the tile).
                let slot =
                    lead.map(|_| ui.allocate_exact_size(Vec2::splat(36.0), Sense::hover()).0);
                let text = ui
                    .vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 2.0;
                        ui.add(
                            egui::Label::new(
                                RichText::new(title_text).font(theme::medium(theme::T_BODY)),
                            )
                            .wrap(),
                        );
                        if !meta.is_empty() {
                            small_weak(ui, meta);
                        }
                    })
                    .response
                    .rect;
                if let (Some(slot), Some((c, color))) = (slot, lead) {
                    let rect = Rect::from_center_size(
                        Pos2::new(slot.center().x, text.center().y),
                        Vec2::splat(36.0),
                    );
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(R_CHIP), theme::RAISED);
                    paint_icon(ui, rect.center(), c, theme::ICON, color);
                }
            });
        },
        trailing,
    )
    .1
}

/// A line with a status mark and text (lists of facts or checks).
pub fn check_line(ui: &mut Ui, state: Option<bool>, color: Color32, text: &str) {
    let c = match state {
        Some(true) => glyph::CHECK,
        Some(false) => glyph::CLOSE,
        None => glyph::REMOVE,
    };
    icon_text(
        ui,
        c,
        color,
        RichText::new(text).color(theme::TEXT_2),
        theme::T_BODY,
    );
}

/// A cell of a [`table`].
pub struct Cell {
    pub text: String,
    pub color: Color32,
    pub num: bool,
}

impl Cell {
    pub fn text(s: impl Into<String>) -> Self {
        Self {
            text: s.into(),
            color: theme::TEXT,
            num: false,
        }
    }
    pub fn num(s: impl Into<String>) -> Self {
        Self {
            text: s.into(),
            color: theme::TEXT,
            num: true,
        }
    }
    pub fn color(mut self, c: Color32) -> Self {
        self.color = c;
        self
    }
}

/// A plain table: a muted header row, hairlines, numbers right-aligned in
/// tabular figures. The first column takes what the others leave.
pub fn table(ui: &mut Ui, header: &[&str], num_w: f32, rows: Vec<Vec<Cell>>) {
    let first_w =
        (ui.available_width() - num_w * (header.len().saturating_sub(1)) as f32).max(120.0);
    let line = |ui: &mut Ui, cells: Vec<(String, Color32, bool, bool)>| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let h = if cells.first().is_some_and(|c| c.3) {
                28.0
            } else {
                36.0
            };
            ui.set_min_height(h);
            for (i, (text, color, num, head)) in cells.into_iter().enumerate() {
                let w = if i == 0 { first_w } else { num_w };
                let layout = if num {
                    Layout::right_to_left(Align::Center)
                } else {
                    Layout::left_to_right(Align::Center)
                };
                ui.allocate_ui_with_layout(Vec2::new(w, h), layout, |ui| {
                    ui.set_width(w);
                    ui.add_space(if num { 12.0 } else { 0.0 });
                    let t = if head {
                        RichText::new(text.to_uppercase())
                            .font(theme::strong(12.0))
                            .extra_letter_spacing(0.8)
                            .color(theme::TEXT_3)
                    } else if num {
                        RichText::new(text)
                            .font(theme::medium(theme::T_BODY))
                            .color(color)
                    } else {
                        RichText::new(text).color(color)
                    };
                    ui.add(egui::Label::new(t).truncate());
                });
            }
        });
    };
    line(
        ui,
        header
            .iter()
            .enumerate()
            .map(|(i, h)| (h.to_string(), theme::TEXT_3, i > 0, true))
            .collect(),
    );
    for r in rows {
        divider(ui);
        line(
            ui,
            r.into_iter()
                .map(|c| (c.text, c.color, c.num, false))
                .collect(),
        );
    }
}

/// The terminal pane: an inset well in the mono face.
pub fn terminal<R>(ui: &mut Ui, add: impl FnOnce(&mut Ui) -> R) -> R {
    Frame::new()
        .fill(theme::mix(theme::INSET, theme::BG, 0.5))
        .stroke(Stroke::new(1.0, theme::LINE))
        .corner_radius(CornerRadius::same(R_CARD))
        .inner_margin(Margin {
            left: 16,
            right: 8,
            top: 12,
            bottom: 12,
        })
        .show(ui, add)
        .inner
}

/// A key as printed on a keycap.
pub fn keycap(ui: &mut Ui, text: &str) {
    Frame::new()
        .fill(theme::RAISED)
        .stroke(Stroke::new(1.0, theme::LINE_STRONG))
        .corner_radius(CornerRadius::same(R_CHIP))
        .inner_margin(Margin::symmetric(10, 4))
        .show(ui, |ui| {
            ui.set_min_size(Vec2::new(24.0, 20.0));
            ui.label(RichText::new(text).font(theme::strong(theme::T_SMALL)));
        });
}

/// A navigation item of the rail: icon and label; the open page carries a
/// raised fill and the accent (filled) icon.
pub fn nav_item(ui: &mut Ui, c: char, text: &str, active: bool, enabled: bool) -> Response {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 44.0), Sense::click());
    resp.widget_info(|| WidgetInfo::selected(egui::Role::Tab, enabled, active, text));
    let hover = ease(
        ui,
        resp.id.with("hover"),
        resp.hovered() && enabled && !active,
        theme::MOTION_FAST,
    );
    let sel = ease(ui, resp.id.with("sel"), active, theme::MOTION);
    let p = ui.painter();
    let fill = lerp_color(
        lerp_color(
            Color32::TRANSPARENT,
            theme::mix(theme::RAISED, theme::PANEL, 0.5),
            hover,
        ),
        theme::RAISED,
        sel,
    );
    if fill != Color32::TRANSPARENT {
        p.rect_filled(rect, CornerRadius::same(R_CARD), fill);
    }
    if sel > 0.0 {
        let bar = Rect::from_center_size(
            Pos2::new(rect.left() + 2.0, rect.center().y),
            Vec2::new(3.0, 18.0 * sel),
        );
        p.rect_filled(bar, CornerRadius::same(PILL), theme::ACCENT);
    }
    let (ic, tc) = if !enabled {
        (theme::DISABLED, theme::DISABLED)
    } else if active {
        (theme::ACCENT, theme::TEXT)
    } else {
        (
            lerp_color(theme::TEXT_3, theme::TEXT_2, hover),
            lerp_color(theme::TEXT_2, theme::TEXT, hover),
        )
    };
    p.text(
        Pos2::new(rect.left() + 26.0, rect.center().y),
        Align2::CENTER_CENTER,
        c,
        if active {
            theme::icon_filled(theme::ICON)
        } else {
            theme::icon_font(theme::ICON)
        },
        ic,
    );
    p.text(
        Pos2::new(rect.left() + 48.0, rect.center().y),
        Align2::LEFT_CENTER,
        text,
        if active {
            theme::strong(theme::T_BODY)
        } else {
            theme::medium(theme::T_BODY)
        },
        tc,
    );
    focus_ring(ui, &resp, rect, R_CARD);
    if enabled {
        resp.on_hover_cursor(egui::CursorIcon::PointingHand)
    } else {
        resp.on_hover_text(tr("nav.setup_first"))
    }
}

/// `1:02:03` or `12:34`.
pub fn duration(d: std::time::Duration) -> String {
    let s = d.as_secs();
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s % 3600 / 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// A number with a fixed count of decimals, or a dash.
pub fn num(v: Option<f64>, decimals: usize) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x:.decimals$}"),
        _ => "–".to_string(),
    }
}

/// A signed difference (`+1.2`, `-0.4`), or a dash.
pub fn delta(v: Option<f64>, decimals: usize) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x:+.decimals$}"),
        _ => "–".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn durations_and_numbers() {
        use std::time::Duration;
        assert_eq!(duration(Duration::from_secs(5)), "0:05");
        assert_eq!(duration(Duration::from_secs(754)), "12:34");
        assert_eq!(duration(Duration::from_secs(3723)), "1:02:03");
        assert_eq!(num(Some(41.256), 1), "41.3");
        assert_eq!(num(None, 1), "–");
        assert_eq!(num(Some(f64::NAN), 1), "–");
        assert_eq!(delta(Some(2.0), 1), "+2.0");
        assert_eq!(delta(Some(-0.25), 2), "-0.25");
    }

    #[test]
    fn colours_blend_end_to_end() {
        assert_eq!(lerp_color(theme::RAISED, theme::HOVER, 0.0), theme::RAISED);
        assert_eq!(lerp_color(theme::RAISED, theme::HOVER, 1.0), theme::HOVER);
    }
}
