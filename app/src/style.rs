//! Colours, type and the few controls the app is made of. Everything that changes, moves there.
use eframe::egui::{self, Color32, CursorIcon, FontId, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};

#[derive(Clone, Copy)]
pub struct Palette {
    pub back: Color32,
    pub card: Color32,
    pub line: Color32,
    pub raised: Color32,
    pub hover: Color32,
    pub text: Color32,
    pub dim: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
}

const DARK: Palette = Palette {
    back: Color32::BLACK,
    card: Color32::from_gray(10),
    line: Color32::from_gray(30),
    raised: Color32::from_gray(22),
    hover: Color32::from_gray(40),
    text: Color32::from_gray(240),
    dim: Color32::from_gray(135),
    accent: Color32::WHITE,
    on_accent: Color32::BLACK,
};
const LIGHT: Palette = Palette {
    back: Color32::WHITE,
    card: Color32::from_gray(250),
    line: Color32::from_gray(228),
    raised: Color32::from_gray(238),
    hover: Color32::from_gray(222),
    text: Color32::from_gray(18),
    dim: Color32::from_gray(110),
    accent: Color32::from_gray(16),
    on_accent: Color32::WHITE,
};

pub fn palette(ui: &Ui) -> Palette {
    if ui.visuals().dark_mode { DARK } else { LIGHT }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    a.lerp_to_gamma(b, t.clamp(0.0, 1.0))
}

/// 0 to 1 and back, quickly out and gently in.
pub fn ease(ctx: &egui::Context, id: Id, on: bool, seconds: f32) -> f32 {
    ctx.animate_bool_with_time_and_easing(id, on, seconds, egui::emath::easing::cubic_out)
}

pub fn install(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert("sans".into(), egui::FontData::from_static(include_bytes!("../assets/AdwaitaSans-Regular.ttf")).into());
    fonts.families.entry(egui::FontFamily::Proportional).or_default().insert(0, "sans".into());
    ctx.set_fonts(fonts);
    ctx.set_theme(egui::ThemePreference::System);
    for (theme, p) in [(egui::Theme::Dark, DARK), (egui::Theme::Light, LIGHT)] {
        ctx.style_mut_of(theme, |s| {
            use egui::TextStyle::*;
            s.text_styles = [(Heading, 24.0), (Body, 14.0), (Button, 14.0), (Small, 12.0)].map(|(t, z)| (t, FontId::proportional(z))).into();
            s.text_styles.insert(Monospace, FontId::monospace(13.0));
            s.animation_time = 0.14;
            s.interaction.selectable_labels = false;
            s.spacing.item_spacing = vec2(10.0, 10.0);
            s.spacing.button_padding = vec2(12.0, 7.0);
            s.spacing.interact_size.y = 32.0;
            s.spacing.slider_width = 190.0;
            s.spacing.menu_margin = 8.into();
            let v = &mut s.visuals;
            v.panel_fill = p.back;
            v.window_fill = p.card;
            v.window_stroke = Stroke::new(1.0, p.line);
            v.menu_corner_radius = 12.into();
            v.extreme_bg_color = p.raised;
            v.text_edit_bg_color = Some(p.raised);
            v.weak_text_color = Some(p.dim);
            v.popup_shadow = egui::Shadow { offset: [0, 10], blur: 30, spread: 0, color: Color32::from_black_alpha(if theme == egui::Theme::Dark { 200 } else { 40 }) };
            v.selection.bg_fill = p.accent;
            v.selection.stroke = Stroke::new(1.0, p.on_accent);
            v.slider_trailing_fill = true;
            v.handle_shape = egui::style::HandleShape::Circle;
            v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, p.text);
            v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, p.line);
            for (w, fill) in [(&mut v.widgets.inactive, p.raised), (&mut v.widgets.hovered, p.hover), (&mut v.widgets.active, p.hover), (&mut v.widgets.open, p.hover)] {
                w.corner_radius = 9.into();
                w.bg_stroke = Stroke::NONE;
                w.expansion = 0.0;
                w.fg_stroke = Stroke::new(1.0, p.text);
                (w.bg_fill, w.weak_bg_fill) = (fill, fill);
            }
        });
    }
}

pub fn text(ui: &Ui, at: Pos2, anchor: egui::Align2, s: &str, size: f32, color: Color32) -> Rect {
    ui.painter().text(at, anchor, s, FontId::proportional(size), color)
}

fn width(ui: &Ui, s: &str, size: f32) -> f32 {
    ui.painter().layout_no_wrap(s.to_owned(), FontId::proportional(size), Color32::WHITE).size().x
}

/// A titled box. Its title sits above the content, and an optional line of help under it.
pub fn card<R>(ui: &mut Ui, title: &str, help: &str, content: impl FnOnce(&mut Ui) -> R) -> R {
    let p = palette(ui);
    egui::Frame::new()
        .fill(p.card)
        .stroke(Stroke::new(1.0, p.line))
        .corner_radius(16)
        .inner_margin(18)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !title.is_empty() {
                ui.label(egui::RichText::new(title).size(15.0));
            }
            if !help.is_empty() {
                ui.add_space(-6.0);
                ui.label(egui::RichText::new(help).size(12.5).color(p.dim));
            }
            content(ui)
        })
        .inner
}

/// Label on the left, control on the right.
pub fn row(ui: &mut Ui, name: &str, control: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.set_min_height(34.0);
        ui.label(name);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), control);
    });
}

/// One of a few choices, with a pill that slides to the chosen one.
pub fn segmented<T: PartialEq + Copy>(ui: &mut Ui, id: &str, value: &mut T, options: &[(T, &str)]) -> bool {
    let p = palette(ui);
    let id = ui.make_persistent_id(id);
    let widths: Vec<f32> = options.iter().map(|o| width(ui, o.1, 13.5) + 28.0).collect();
    let (space, _) = ui.allocate_exact_size(vec2(widths.iter().sum::<f32>() + 6.0, 34.0), Sense::hover());
    ui.painter().rect_filled(space, 11, p.raised);
    let mut x = space.left() + 3.0;
    let mut changed = false;
    let slots: Vec<Rect> = widths
        .iter()
        .map(|w| {
            let r = Rect::from_min_size(pos2(x, space.top() + 3.0), vec2(*w, 28.0));
            x += w;
            r
        })
        .collect();
    let now = options.iter().position(|o| o.0 == *value);
    if let Some(i) = now {
        let left = ui.ctx().animate_value_with_time(id.with("x"), slots[i].left() - space.left(), 0.16) + space.left();
        let w = ui.ctx().animate_value_with_time(id.with("w"), slots[i].width(), 0.16);
        ui.painter().rect_filled(Rect::from_min_size(pos2(left, slots[i].top()), vec2(w, 28.0)), 9, p.accent);
    }
    for (i, (v, name)) in options.iter().enumerate() {
        let r = ui.interact(slots[i], id.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, now == Some(i), *name));
        if r.clicked() && now != Some(i) {
            *value = *v;
            changed = true;
        }
        let on = ease(ui.ctx(), id.with((i, "on")), now == Some(i), 0.16);
        let over = ease(ui.ctx(), id.with((i, "over")), r.hovered(), 0.12);
        text(ui, slots[i].center(), egui::Align2::CENTER_CENTER, name, 13.5, mix(mix(p.dim, p.text, over), p.on_accent, on));
    }
    changed
}

pub fn switch(ui: &mut Ui, on: &mut bool, name: &str) -> bool {
    let p = palette(ui);
    let (space, r) = ui.allocate_exact_size(vec2(44.0, 26.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, name));
    if r.clicked() {
        *on = !*on;
    }
    let t = ease(ui.ctx(), r.id, *on, 0.16);
    ui.painter().rect_filled(space, 13, mix(p.hover, p.accent, t));
    let x = egui::lerp(space.left() + 13.0..=space.right() - 13.0, t);
    ui.painter().circle_filled(pos2(x, space.center().y), 9.5, mix(p.dim, p.on_accent, t));
    r.on_hover_cursor(CursorIcon::PointingHand).clicked()
}

/// A button for a choice among many: outlined, filled white when chosen.
pub fn chip(ui: &mut Ui, name: &str, chosen: bool) -> Response {
    let p = palette(ui);
    let w = (width(ui, name, 13.0) + 22.0).max(40.0);
    let (space, r) = ui.allocate_exact_size(vec2(w, 36.0), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, chosen, name));
    let on = ease(ui.ctx(), r.id.with("on"), chosen, 0.14);
    let over = ease(ui.ctx(), r.id.with("over"), r.hovered(), 0.12);
    let down = ease(ui.ctx(), r.id.with("down"), r.is_pointer_button_down_on(), 0.06);
    let face = space.shrink(down * 1.5);
    ui.painter().rect(face, 10, mix(mix(p.card, p.hover, over), p.accent, on), Stroke::new(1.0, mix(p.line, p.accent, on)), StrokeKind::Inside);
    text(ui, face.center(), egui::Align2::CENTER_CENTER, name, 13.0, mix(p.text, p.on_accent, on));
    r.on_hover_cursor(CursorIcon::PointingHand)
}

#[derive(Clone, Copy)]
pub enum Icon {
    Keys,
    Knob,
    Lights,
    Macros,
    Profiles,
    Typing,
    Firmware,
}

fn draw_icon(ui: &Ui, icon: Icon, c: Pos2, color: Color32) {
    let paint = ui.painter();
    let line = Stroke::new(1.5, color);
    match icon {
        Icon::Keys => {
            paint.rect_stroke(Rect::from_center_size(c, vec2(17.0, 12.0)), 3, line, StrokeKind::Middle);
            for x in [-4.0, 0.0, 4.0] {
                paint.circle_filled(c + vec2(x, -2.0), 1.0, color);
            }
            paint.line_segment([c + vec2(-3.5, 2.5), c + vec2(3.5, 2.5)], line);
        }
        Icon::Knob => {
            paint.circle_stroke(c, 7.5, line);
            paint.line_segment([c + vec2(1.5, -2.0), c + vec2(4.2, -5.2)], line);
        }
        Icon::Lights => {
            paint.circle_stroke(c, 3.5, line);
            for i in 0..8 {
                let d = Vec2::angled(i as f32 * std::f32::consts::TAU / 8.0);
                paint.line_segment([c + d * 6.0, c + d * 8.3], line);
            }
        }
        Icon::Macros => {
            paint.line(vec![c + vec2(-7.0, -5.0), c + vec2(-2.0, 0.0), c + vec2(-7.0, 5.0)], line);
            paint.line_segment([c + vec2(0.0, 5.0), c + vec2(7.0, 5.0)], line);
        }
        Icon::Firmware => {
            paint.line_segment([c + vec2(0.0, -7.0), c + vec2(0.0, 3.0)], line);
            paint.line(vec![c + vec2(-4.0, -1.0), c + vec2(0.0, 3.0), c + vec2(4.0, -1.0)], line);
            paint.line_segment([c + vec2(-6.5, 7.0), c + vec2(6.5, 7.0)], line);
        }
        Icon::Typing => {
            paint.line_segment([c + vec2(0.0, -6.0), c + vec2(0.0, 6.0)], line);
            for y in [-7.0, 7.0] {
                paint.line_segment([c + vec2(-2.5, y), c + vec2(2.5, y)], line);
            }
            paint.line_segment([c + vec2(-8.0, 0.0), c + vec2(-4.0, 0.0)], line);
            paint.line_segment([c + vec2(4.0, 0.0), c + vec2(8.0, 0.0)], line);
        }
        Icon::Profiles => {
            for (y, d) in [(-3.5, 0.0), (0.5, 0.0), (4.5, 0.0)] {
                paint.line(vec![c + vec2(-8.0, y + d), c + vec2(0.0, y + 3.5), c + vec2(8.0, y)], line);
            }
        }
    }
}

/// The sidebar's list. The highlight glides between entries.
pub fn nav<T: PartialEq + Copy>(ui: &mut Ui, value: &mut T, entries: &[(T, Icon, &str)]) -> bool {
    const H: f32 = 40.0;
    let p = palette(ui);
    let id = ui.make_persistent_id("nav");
    let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), (H + 4.0) * entries.len() as f32), Sense::hover());
    let now = entries.iter().position(|e| e.0 == *value).unwrap_or(0);
    let y = ui.ctx().animate_value_with_time(id, now as f32 * (H + 4.0), 0.18);
    ui.painter().rect_filled(Rect::from_min_size(space.min + vec2(0.0, y), vec2(space.width(), H)), 11, p.accent);
    let mut changed = false;
    for (i, (v, icon, name)) in entries.iter().enumerate() {
        let rect = Rect::from_min_size(space.min + vec2(0.0, i as f32 * (H + 4.0)), vec2(space.width(), H));
        let r = ui.interact(rect, id.with(i), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, now == i, *name));
        let on = ease(ui.ctx(), id.with((i, "on")), now == i, 0.18);
        let over = ease(ui.ctx(), id.with((i, "over")), r.hovered() && now != i, 0.12);
        ui.painter().rect_filled(rect, 11, p.raised.gamma_multiply(over));
        let ink = mix(mix(p.dim, p.text, over), p.on_accent, on);
        draw_icon(ui, *icon, pos2(rect.left() + 22.0 + over * 2.0, rect.center().y), ink);
        text(ui, pos2(rect.left() + 42.0 + over * 2.0, rect.center().y), egui::Align2::LEFT_CENTER, name, 14.0, ink);
        if r.clicked() && now != i {
            *value = *v;
            changed = true;
        }
    }
    changed
}

/// A thin slider over whole numbers; the handle glides to its stop.
pub fn slider(ui: &mut Ui, value: &mut u8, range: std::ops::RangeInclusive<u8>, enabled: bool, name: &str) {
    let p = palette(ui);
    let (space, mut r) = ui.allocate_exact_size(vec2(150.0, 26.0), if enabled { Sense::click_and_drag() } else { Sense::hover() });
    let track = space.x_range().shrink(8.0);
    let (lo, hi) = (*range.start() as f32, *range.end() as f32);
    let before = *value;
    if let Some(q) = r.interact_pointer_pos().filter(|_| enabled && (r.dragged() || r.clicked() || r.is_pointer_button_down_on())) {
        *value = egui::remap_clamp(q.x, track, lo..=hi).round() as u8;
    }
    if r.has_focus() {
        let step = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as i32 - i.num_presses(egui::Key::ArrowLeft) as i32);
        *value = (*value as i32 + step).clamp(lo as i32, hi as i32) as u8;
    }
    if *value != before {
        r.mark_changed();
    }
    r.widget_info(|| egui::WidgetInfo::slider(enabled, *value as f64, name));
    let t = ui.ctx().animate_value_with_time(r.id, ((*value as f32 - lo) / (hi - lo)).clamp(0.0, 1.0), 0.1);
    let over = ease(ui.ctx(), r.id.with("over"), r.hovered() || r.dragged() || r.has_focus(), 0.12);
    let (y, x) = (space.center().y, egui::lerp(track.min..=track.max, t));
    let ink = if enabled { p.accent } else { p.dim };
    let bar = |a: f32, b: f32| Rect::from_min_max(pos2(a, y - 2.0), pos2(b, y + 2.0));
    ui.painter().rect_filled(bar(track.min, track.max), 2, p.hover);
    ui.painter().rect_filled(bar(track.min, x), 2, ink);
    ui.painter().circle_filled(pos2(x, y), 7.0 + 4.0 * over, ink.gamma_multiply(0.18 * over));
    ui.painter().circle_filled(pos2(x, y), 6.5 + 0.8 * over, ink);
    r.on_hover_cursor(CursorIcon::PointingHand);
}
