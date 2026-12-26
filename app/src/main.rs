#![cfg_attr(windows, windows_subsystem = "windows")]

mod board;
mod brightness;
mod codes;
mod desktop;
mod device;
mod flash;
mod profile;
mod release;
mod style;
mod typing;
mod volume;

use board::Slot;
use device::{Event, Info, Light, Order, Problem};
use eframe::egui::{self, Align2, Color32, CursorIcon, FontId, Id, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2};
use std::sync::mpsc::{Receiver, Sender};
use style::{Icon, card, chip, ease, mix, palette, row, segmented, switch, text};

const PER_KEY: u8 = 5;
const LIGHTS_OFF: u8 = 4;
const SOLID: u8 = 3;
const OWN_COLOR: u8 = 9;
const FN_LAYER: usize = 2;
const KNOB_CLICKS: f32 = 24.0; // in one turn

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Keys,
    Knob,
    Lights,
    Macros,
    Profiles,
    Typing,
    Firmware,
}

struct App {
    orders: Sender<Order>,
    events: Receiver<Event>,
    problem: Option<Problem>,
    info: Info,
    image: Vec<u8>,
    page: Page,
    page_since: f64,
    layer: usize,
    slot: Slot,
    group: usize,
    paint: [u8; 3],
    macro_n: usize,
    text: String,
    saving: bool,
    unsaved: bool,
    profiles: Vec<String>,
    profile_name: String,
    note: String,
    apps: Vec<String>,
    playing: Vec<String>,
    playing_rx: Option<Receiver<Vec<String>>>,
    playing_at: f64,
    volume_note: String,
    knob_angle: f32,
    knob_seen: Option<u8>,
    knob_down: bool,
    typing: typing::Typing,
    flashing: Option<(&'static str, f32)>,
    flash_note: String,
    has_original: Option<bool>,
    new_app: Option<String>,
    news: Option<Receiver<String>>,
}

fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let [cmd, what] = &args[..]
    {
        let done = match cmd.as_str() {
            "volume" => volume::act(what),
            "brightness" => brightness::act(what),
            _ => Err("volume up|down|mute, or brightness up|down".into()),
        };
        if let Err(e) = done {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return Ok(());
    }
    if args == ["install"] {
        match desktop::install() {
            Ok(done) => println!("{done}"),
            Err(e) => {
                eprintln!("{e}");
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Keyboard")
            .with_app_id("al66-keyboard")
            .with_icon(eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).expect("our own icon"))
            .with_inner_size([1120.0, 720.0])
            .with_min_inner_size([900.0, 600.0])
            .with_decorations(false)
            .with_transparent(true),
        ..Default::default()
    };
    eframe::run_native("al66-keyboard", options, Box::new(|cc| Ok(Box::new(App::new(&cc.egui_ctx)))))
}

impl App {
    fn new(ctx: &egui::Context) -> Self {
        style::install(ctx);
        let wake = ctx.clone();
        // development builds can show made-up settings, without a keyboard
        let demo = std::env::var("KEYBOARD_DEMO").ok().filter(|_| cfg!(debug_assertions));
        let (orders, events) = if demo.is_some() {
            let (o, orders) = std::sync::mpsc::channel();
            let (tx, events) = std::sync::mpsc::channel();
            std::mem::forget((orders, tx));
            (o, events)
        } else {
            device::start(move || wake.request_repaint())
        };
        let mut app = App {
            orders,
            events,
            problem: Some(Problem::Missing),
            info: Info::default(),
            image: vec![0; board::SIZE],
            page: Page::Keys,
            page_since: 0.0,
            layer: 0,
            slot: Slot::Key(0, 1),
            group: 0,
            paint: [255, 255, 255],
            macro_n: 0,
            text: String::new(),
            saving: false,
            unsaved: false,
            profiles: profile::list(),
            profile_name: String::new(),
            note: String::new(),
            apps: volume::chosen(),
            playing: Vec::new(),
            playing_rx: None,
            playing_at: -10.0,
            volume_note: String::new(),
            knob_angle: 0.0,
            knob_seen: None,
            knob_down: false,
            typing: typing::Typing::new(),
            flashing: None,
            flash_note: String::new(),
            has_original: None,
            new_app: None,
            news: demo.is_none().then(|| {
                let wake = ctx.clone();
                release::look(move || wake.request_repaint())
            }),
        };
        if let Some(page) = demo {
            app.demo(&page);
        }
        app
    }

    fn demo(&mut self, page: &str) {
        const KEYS: [&[u16]; 5] = [
            &[0x29, 30, 31, 32, 33, 34, 35, 36, 37, 38, 39, 0x2d, 0x2e, 0x2a],
            &[0x2b, 20, 26, 8, 21, 23, 28, 24, 12, 18, 19, 0x2f, 0x30, 0x31, 0x4c],
            &[0x39, 4, 22, 7, 9, 10, 11, 13, 14, 15, 0x33, 0x34, 0x28, 0x4b],
            &[0xe1, 29, 27, 6, 25, 5, 17, 16, 0x36, 0x37, 0x38, 0xe5, 0x52, 0x4e],
            &[0xe0, 0xe3, 0xe2, 0x2c, 0xe6, codes::FN, 0x50, 0x51, 0x4f],
        ];
        self.problem = None;
        let effect = if page == "lights" { PER_KEY } else { SOLID };
        self.info = Info { mode: 1, battery: Some(82), charging: true, firmware: 12, light: Light { effect, brightness: 4, speed: 1, color: 0 } };
        for (cap, code) in board::caps().iter().zip(KEYS.concat()) {
            let Slot::Key(c, r) = cap.slot else { continue };
            self.image[board::code_at(0, cap.slot)..][..2].copy_from_slice(&code.to_le_bytes());
            self.image[board::color_at(c, r)..][..3].copy_from_slice(&[(c * 15) as u8, 120, 255 - (r * 40) as u8]);
        }
        for (slot, code) in [(board::KNOB_PRESS, 0xa8u16), (Slot::KnobRight, volume::UP), (Slot::KnobLeft, volume::DOWN), (Slot::KnobDouble, 0xab)] {
            self.image[board::code_at(0, slot)..][..2].copy_from_slice(&code.to_le_bytes());
        }
        for (at, v) in [(board::KNOB_CLICKS, 1), (board::KNOB_BOOST, 2), (board::DOUBLE_TIME, 25), (board::HOLD_TIME, 40), (board::SIDE_MODE, 1), (board::SLEEP, 5), (board::SIDE + 4, 0)] {
            self.image[at] = v;
        }
        self.image[board::step_at(0, 0)..][..4].copy_from_slice(&[2, 11, 0, 12]);
        self.apps = vec!["Spotify".into()];
        self.playing = vec!["Firefox".into(), "Spotify".into()];
        self.playing_at = f64::MAX;
        self.page = match page {
            "lights" | "solid" => Page::Lights,
            "macros" => Page::Macros,
            "knob" => Page::Knob,
            "profiles" => Page::Profiles,
            "firmware" => {
                self.new_app = Some("1.1".into());
                Page::Firmware
            }
            "flashing" => {
                self.flashing = Some(("Writing", 0.45));
                Page::Firmware
            }
            "old" => {
                self.problem = Some(Problem::OldFirmware);
                Page::Keys
            }
            #[cfg(debug_assertions)]
            "typing" | "typed" => {
                self.typing.demo(page == "typed");
                Page::Typing
            }
            _ => Page::Keys,
        };
    }

    fn put(&mut self, at: usize, data: &[u8]) {
        if self.image[at..at + data.len()] != *data {
            self.image[at..at + data.len()].copy_from_slice(data);
            self.send(Order::Write(at, data.to_vec()));
        }
    }

    fn send(&mut self, order: Order) {
        self.saving = true;
        let _ = self.orders.send(order);
    }

    fn set_light(&mut self, light: Light) {
        if light != self.info.light {
            self.info.light = light;
            self.send(Order::Light(light));
        }
    }

    fn code(&self, layer: usize, slot: Slot) -> u16 {
        let at = board::code_at(layer, slot);
        u16::from_le_bytes([self.image[at], self.image[at + 1]])
    }

    fn set_code(&mut self, layer: usize, slot: Slot, code: u16) {
        self.put(board::code_at(layer, slot), &code.to_le_bytes());
    }

    fn rgb(&self, at: usize) -> [u8; 3] {
        [self.image[at], self.image[at + 1], self.image[at + 2]]
    }

    fn listen(&mut self) {
        if let Some(v) = self.news.as_ref().and_then(|n| n.try_recv().ok()) {
            self.new_app = Some(v);
        }
        while let Ok(e) = self.events.try_recv() {
            match e {
                Event::Connected(info, image) => {
                    self.info = info;
                    self.image = image;
                    self.problem = None;
                    self.saving = false;
                }
                // a change still on its way would be undone on screen for a moment
                Event::Info(info) => self.info = Info { light: if self.saving { self.info.light } else { info.light }, ..info },
                Event::Gone(p) => (self.problem, self.knob_seen, self.knob_down) = (Some(p), None, false),
                Event::Knob(at, down) => {
                    let clicks = at.wrapping_sub(self.knob_seen.unwrap_or(at)) as i8;
                    self.knob_angle += clicks as f32 * std::f32::consts::TAU / KNOB_CLICKS;
                    self.knob_seen = Some(at);
                    self.knob_down = down;
                }
                Event::Flashing(what, t) => self.flashing = Some((what, t)),
                Event::Flashed(done) => {
                    self.flashing = None;
                    self.has_original = None;
                    self.flash_note = match done {
                        Ok(device::Target::Ours) => format!("Version {} is on, and your settings are back.", flash::VERSION),
                        Ok(device::Target::Original) => "The original firmware is on.".into(),
                        Err(e) => e,
                    };
                }
                Event::Saved => (self.saving, self.unsaved) = (false, false),
                Event::NotSaved => (self.saving, self.unsaved) = (false, true),
            }
        }
    }

    // ---- frame of the window

    fn sidebar(&mut self, ui: &mut Ui) {
        let p = palette(ui);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.add_space(8.0);
            ui.label(RichText::new("Keyboard").size(19.0));
        });
        ui.add_space(14.0);
        let entries = [
            (Page::Keys, Icon::Keys, "Keys"),
            (Page::Knob, Icon::Knob, "Knob"),
            (Page::Lights, Icon::Lights, "Lights"),
            (Page::Macros, Icon::Macros, "Macros"),
            (Page::Profiles, Icon::Profiles, "Profiles"),
            (Page::Typing, Icon::Typing, "Typing test"),
            (Page::Firmware, Icon::Firmware, if self.new_app.is_some() || (self.problem.is_none() && self.info.firmware < flash::VERSION) { "Update ready" } else { "Firmware" }),
        ];
        if style::nav(ui, &mut self.page, &entries) {
            self.page_since = ui.input(|i| i.time);
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::LEFT), |ui| {
            ui.add_space(8.0);
            let connected = self.problem.is_none();
            let state = if !connected {
                "Not connected".to_owned()
            } else {
                let mode = ["Cable", "2.4G", "Bluetooth"].get(self.info.mode as usize).copied().unwrap_or("");
                self.info.battery.map_or(mode.to_owned(), |b| format!("{mode}   {b}%{}", if self.info.charging { " charging" } else { "" }))
            };
            let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), Sense::hover());
            let t = ease(ui.ctx(), Id::unique("connected"), connected, 0.3);
            ui.painter().circle_filled(pos2(space.left() + 14.0, space.center().y), 3.5, mix(p.hover, Color32::from_rgb(70, 200, 120), t));
            text(ui, pos2(space.left() + 26.0, space.center().y), Align2::LEFT_CENTER, &state, 12.5, p.dim);
            let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let busy = ease(ui.ctx(), Id::unique("saving"), connected && (self.saving || self.unsaved), 0.25);
            let words = if self.unsaved { "Couldn't save" } else { "Saving" };
            text(ui, pos2(space.left() + 26.0, space.center().y + (1.0 - busy) * 6.0), Align2::LEFT_CENTER, words, 12.5, p.dim.gamma_multiply(busy));
        });
    }

    fn title(&mut self, ui: &mut Ui, name: &str, layers: bool) {
        ui.horizontal(|ui| {
            ui.set_min_height(36.0);
            ui.heading(name);
            if layers {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    segmented(ui, "layer", &mut self.layer, &[(0, "Windows"), (1, "Mac"), (FN_LAYER, "With Fn")]);
                });
            }
        });
        ui.add_space(4.0);
    }

    // ---- the drawn keyboard

    /// The keyboard, to scale. Returns the part that was clicked or, with `lights`, swept over.
    fn board(&mut self, ui: &mut Ui, lights: bool) -> Option<Slot> {
        let p = palette(ui);
        let time = ui.input(|i| i.time) as f32;
        let unit = ((ui.available_width() - 40.0) / board::WIDTH).min(62.0);
        let size = vec2(unit * board::WIDTH, unit * board::HEIGHT);
        let (space, _) = ui.allocate_exact_size(vec2(ui.available_width(), size.y + 6.0), Sense::hover());
        let origin = pos2(space.center().x - size.x / 2.0, space.top() + 3.0);
        let paintable = lights && self.info.light.effect == PER_KEY;
        let gap = unit * 0.045;
        let mut hit = None;

        for cap in board::caps() {
            let Slot::Key(c, r) = cap.slot else { continue };
            let full = Rect::from_min_size(origin + vec2(cap.x, cap.y) * unit, vec2(cap.w, 1.0) * unit).shrink(gap);
            let id = ui.scope_id().with(("cap", c, r));
            let resp = ui.interact(full, id, if paintable { Sense::click_and_drag() } else if lights { Sense::hover() } else { Sense::click() });
            let swept = paintable && ui.input(|i| i.pointer.primary_down() && i.pointer.interact_pos().is_some_and(|q| full.contains(q)));
            if resp.clicked() || swept {
                hit = Some(cap.slot);
            }
            let over = ease(ui.ctx(), id.with("over"), resp.hovered() && (paintable || !lights), 0.12);
            let down = ease(ui.ctx(), id.with("down"), resp.is_pointer_button_down_on() || (swept && paintable), 0.07);
            let on = ease(ui.ctx(), id.with("on"), !lights && self.slot == cap.slot, 0.16);
            let rect = full.translate(vec2(0.0, -1.5 * over * (1.0 - down))).shrink(down * unit * 0.03);
            let (fill, ink, edge) = if lights {
                let f = self.lamp(ui.ctx(), id, c, r, cap.x + cap.w / 2.0, cap.y + 0.5, time, p.raised);
                let bright = f.r() as u32 * 3 + f.g() as u32 * 6 + f.b() as u32;
                (f, if bright > 1300 { Color32::BLACK } else { Color32::WHITE }, mix(f, p.accent, 0.12 + 0.5 * over))
            } else {
                (mix(mix(p.raised, p.hover, over), p.accent, on), mix(p.text, p.on_accent, on), mix(p.line, p.accent, on))
            };
            ui.painter().rect(rect, unit * 0.15, fill, Stroke::new(1.0, edge), StrokeKind::Inside);
            self.legend(ui, rect, cap.slot, ink, unit);
        }

        if lights {
            // the four lamps along each side copy the key next to them, or have a colour of their own
            let mode = self.image[board::SIDE_MODE];
            for (left, rows) in [(true, [1usize, 2, 4, 5]), (false, [2, 3, 4, 5])] {
                for (i, r) in rows.into_iter().enumerate() {
                    let (c, x) = if left { (0, 0.0) } else { (15, 16.0) };
                    let id = ui.scope_id().with(("side", left, i));
                    let level = [0.35, 0.5, 0.68, 0.84, 1.0][self.info.light.brightness.min(4) as usize];
                    let color = match mode {
                        2 if self.info.light.effect != LIGHTS_OFF => {
                            let [a, b, d] = self.rgb(board::SIDE_COLOR);
                            mix(p.raised, Color32::from_rgb(a, b, d), level)
                        }
                        1 => self.lamp(ui.ctx(), id, c, r, x, r as f32 - 0.5, time, p.raised),
                        _ => p.raised,
                    };
                    let part = |n: u8, v: u8| if self.info.light.effect < SOLID { v } else { ui.ctx().animate_value_with_time(id.with(("side", n)), v as f32, 0.18) as u8 };
                    let color = Color32::from_rgb(part(0, color.r()), part(1, color.g()), part(2, color.b()));
                    let at = if left { origin.x - 13.0 } else { origin.x + size.x + 13.0 };
                    let h = size.y / 4.0;
                    let bar = Rect::from_center_size(pos2(at, origin.y + (i as f32 + 0.5) * h), vec2(5.0, h - 5.0));
                    ui.painter().rect_filled(bar.expand(4.0), 6, color.gamma_multiply(0.16));
                    ui.painter().rect_filled(bar, 2, color);
                }
            }
        }

        let centre = origin + vec2(15.5, 0.5) * unit;
        let resp = ui.interact(Rect::from_center_size(centre, Vec2::splat(unit * 0.92)), ui.scope_id().with("knob"), Sense::click());
        let over = ease(ui.ctx(), resp.id, resp.hovered() && !lights, 0.18);
        let angle = self.live_angle(ui.ctx());
        self.draw_knob(ui, centre, unit * 0.45, angle, over);
        if !lights && resp.on_hover_cursor(CursorIcon::PointingHand).on_hover_text("Knob settings").clicked() {
            self.page = Page::Knob;
            self.page_since = ui.input(|i| i.time);
        }
        hit
    }

    fn live_angle(&self, ctx: &egui::Context) -> f32 {
        ctx.animate_value_with_time(Id::unique("knob angle"), self.knob_angle, 0.1)
    }

    fn draw_knob(&self, ui: &Ui, c: Pos2, radius: f32, angle: f32, glow: f32) {
        let p = palette(ui);
        let down = ease(ui.ctx(), Id::unique("knob down"), self.knob_down, 0.08);
        ui.painter().circle(c, radius, p.raised, Stroke::new(1.0, mix(p.line, p.dim, glow)));
        for i in 0..28 {
            let d = Vec2::angled(angle + i as f32 * std::f32::consts::TAU / 28.0);
            ui.painter().line_segment([c + d * radius * 0.86, c + d * radius * 0.95], Stroke::new(1.0, mix(p.hover, p.dim, glow)));
        }
        let cap = radius * (0.72 - 0.05 * down);
        ui.painter().circle(c, cap, mix(mix(p.card, p.hover, glow * 0.5), p.accent, down * 0.85), Stroke::new(1.0, p.line));
        let d = Vec2::angled(angle - std::f32::consts::FRAC_PI_2);
        ui.painter().line_segment([c + d * radius * 0.42, c + d * radius * 0.6], Stroke::new((radius * 0.07).max(2.0), mix(p.accent, p.on_accent, down)));
    }

    /// A lamp's colour on screen: the real one for fixed colours, an impression of the moving effects.
    #[allow(clippy::too_many_arguments)]
    fn lamp(&self, ctx: &egui::Context, id: Id, c: usize, r: usize, x: f32, y: f32, time: f32, unlit: Color32) -> Color32 {
        let l = self.info.light;
        let level = [0.35, 0.5, 0.68, 0.84, 1.0][l.brightness.min(4) as usize];
        let hue = |h: f32| egui::ecolor::Hsva::new(h.rem_euclid(1.0), 0.85, 1.0, 1.0).into();
        let run = time * [0.08, 0.16, 0.32, 0.64][l.speed.min(3) as usize];
        let color: Color32 = match l.effect {
            PER_KEY => {
                let [a, b, d] = self.rgb(board::color_at(c, r));
                Color32::from_rgb(a, b, d)
            }
            SOLID if l.color == OWN_COLOR => {
                let [a, b, d] = self.rgb(board::SOLID);
                Color32::from_rgb(a, b, d)
            }
            SOLID if l.color == 0 => Color32::WHITE,
            SOLID => hue((l.color - 1) as f32 / 8.0),
            0 => hue(((x - 8.0).powi(2) + ((y - 2.5) * 1.6).powi(2)).sqrt() / 16.0 - run),
            1 => hue(x / 16.0 - run),
            2 => hue(y / 5.0 - run),
            _ => unlit,
        };
        if l.effect == LIGHTS_OFF {
            return unlit;
        }
        let color = mix(unlit, color, level);
        if l.effect < SOLID {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
            return color;
        }
        // glide to a new fixed colour
        let part = |i: u8, v: u8| ctx.animate_value_with_time(id.with(("rgb", i)), v as f32, 0.18) as u8;
        Color32::from_rgb(part(0, color.r()), part(1, color.g()), part(2, color.b()))
    }

    fn legend(&self, ui: &Ui, rect: Rect, slot: Slot, ink: Color32, unit: f32) {
        let code = self.code(self.layer, slot);
        let (words, ink) = if code == codes::PASS { (codes::label(self.code(0, slot)), ink.gamma_multiply(0.35)) } else { (codes::label(code), ink) };
        let mut size = if words.chars().count() <= 1 { unit * 0.29 } else { unit * 0.205 };
        let mut galley = ui.painter().layout_no_wrap(words.clone(), FontId::proportional(size), ink);
        let room = rect.width() - unit * 0.16;
        if galley.size().x > room {
            size *= room / galley.size().x;
            galley = ui.painter().layout_no_wrap(words, FontId::proportional(size), ink);
        }
        ui.painter().galley(rect.center() - galley.size() / 2.0, galley, ink);
    }

    // ---- pages

    fn keys_page(&mut self, ui: &mut Ui) {
        self.title(ui, "Keys", true);
        card(ui, "", "", |ui| {
            if let Some(slot) = self.board(ui, false) {
                self.slot = slot;
            }
        });
        let current = self.code(self.layer, self.slot);
        let mut pick = None;
        card(ui, "", "", |ui| {
            let names: Vec<(usize, &str)> = codes::GROUPS.iter().enumerate().map(|(i, g)| (i, g.name)).collect();
            segmented(ui, "group", &mut self.group, &names);
            ui.add_space(2.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for &(code, name) in codes::GROUPS[self.group].keys {
                    if chip(ui, name, current == code).clicked() {
                        pick = Some(code);
                    }
                }
                if chip(ui, "Nothing", current == codes::NONE).clicked() {
                    pick = Some(codes::NONE);
                }
                if self.layer == FN_LAYER && chip(ui, "Same as without Fn", current == codes::PASS).clicked() {
                    pick = Some(codes::PASS);
                }
            });
        });
        if let Some(code) = pick {
            self.set_code(self.layer, self.slot, code);
        }
    }

    fn knob_page(&mut self, ui: &mut Ui) {
        const LIGHT_UP: u16 = codes::LIGHT_UP;
        const LIGHT_DOWN: u16 = codes::LIGHT_DOWN;
        const TURNS: [(&str, u16, u16); 6] = [
            ("Volume", 0xa9, 0xaa),
            ("App volume", volume::UP, volume::DOWN),
            ("Key lights", LIGHT_UP, LIGHT_DOWN),
            ("Screens", brightness::UP, brightness::DOWN),
            ("Tracks", 0xab, 0xac),
            ("Up and down", 0x51, 0x52),
        ];
        self.title(ui, "Knob", true);
        let layer = self.layer;
        let (right, left) = (self.code(layer, Slot::KnobRight), self.code(layer, Slot::KnobLeft));
        let preset = TURNS.iter().position(|t| (t.1, t.2) == (right, left)).unwrap_or(TURNS.len());

        ui.horizontal_top(|ui| {
            let height = 214.0;
            let p = palette(ui);
            ui.allocate_ui(vec2(230.0, height), |ui| {
                let (space, r) = ui.allocate_exact_size(vec2(230.0, height), Sense::click_and_drag());
                ui.painter().rect(space, 16, p.card, Stroke::new(1.0, p.line), StrokeKind::Inside);
                // for playing with: drag or scroll it
                let spin = r.drag_delta().x + if r.hovered() { ui.input(|i| i.smooth_scroll_delta().y) } else { 0.0 };
                self.knob_angle += spin * 0.02;
                let angle = self.live_angle(ui.ctx());
                let glow = ease(ui.ctx(), r.id.with("glow"), r.hovered(), 0.2);
                self.draw_knob(ui, space.center(), 74.0, angle, glow);
            });
            ui.vertical(|ui| {
                card(ui, "Turning", "", |ui| {
                    ui.set_min_height(height - 48.0 - ui.min_rect().height());
                    let mut choice = preset;
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for (i, t) in TURNS.iter().enumerate() {
                            if chip(ui, t.0, choice == i).clicked() {
                                choice = i;
                            }
                        }
                        if chip(ui, "Custom", choice == TURNS.len()).clicked() && choice != TURNS.len() {
                            // a pair that is no preset, ready to be changed
                            self.set_code(layer, Slot::KnobRight, 0x4f);
                            self.set_code(layer, Slot::KnobLeft, 0x50);
                        }
                    });
                    if choice != preset && choice < TURNS.len() {
                        let (mut up, mut down) = (TURNS[choice].1, TURNS[choice].2);
                        self.volume_note.clear();
                        if up == brightness::UP {
                            if desktop::supported() {
                                self.volume_note = desktop::connect(desktop::BRIGHTNESS, true).err().unwrap_or_default();
                            } else {
                                (up, down) = (0xbd, 0xbe); // the plain brightness keys
                            }
                        }
                        self.set_code(layer, Slot::KnobRight, up);
                        self.set_code(layer, Slot::KnobLeft, down);
                    }
                    if choice < TURNS.len() && TURNS[choice].1 == brightness::UP {
                        ui.weak("Changes every monitor that allows it. They take a moment to react.");
                        if !self.volume_note.is_empty() {
                            ui.weak(&self.volume_note);
                        }
                    }
                    if choice == TURNS.len() {
                        row(ui, "Turn right", |ui| self.action(ui, layer, Slot::KnobRight));
                        row(ui, "Turn left", |ui| self.action(ui, layer, Slot::KnobLeft));
                    }
                });
            });
        });

        if (0..3).any(|l| [Slot::KnobRight, Slot::KnobLeft, board::KNOB_PRESS, Slot::KnobDouble, Slot::KnobHold].iter().any(|s| (volume::UP..=volume::MUTE).contains(&self.code(l, *s)))) {
            self.app_volume(ui);
        }

        ui.columns(2, |cols| {
            card(&mut cols[0], "Pressing", "", |ui| {
                row(ui, "Press", |ui| self.action(ui, layer, board::KNOB_PRESS));
                row(ui, "Double press", |ui| self.action(ui, layer, Slot::KnobDouble));
                row(ui, "Hold", |ui| self.action(ui, layer, Slot::KnobHold));
            });
            card(&mut cols[1], "Feel", "", |ui| {
                self.number(ui, "Clicks per step", board::KNOB_CLICKS, 1..=8, |v| format!("{v}"));
                self.number(ui, "Fast turns count", board::KNOB_BOOST, 1..=5, |v| format!("{v}x"));
                self.number(ui, "Double press within", board::DOUBLE_TIME, 15..=60, |v| format!("{:.2} s", v / 100.0));
                self.number(ui, "Hold after", board::HOLD_TIME, 20..=120, |v| format!("{:.2} s", v / 100.0));
            });
        });
    }

    fn number(&mut self, ui: &mut Ui, name: &str, at: usize, range: std::ops::RangeInclusive<u8>, show: impl Fn(f64) -> String) {
        let mut v = self.image[at];
        let p = palette(ui);
        row(ui, name, |ui| {
            let (space, _) = ui.allocate_exact_size(vec2(46.0, 20.0), Sense::hover());
            text(ui, space.right_center(), Align2::RIGHT_CENTER, &show(v as f64), 13.0, p.dim);
            style::slider(ui, &mut v, range, true, name);
        });
        self.put(at, &[v]);
    }

    /// The action behind one movement of the knob, as a menu of plain choices and then every key.
    fn action(&mut self, ui: &mut Ui, layer: usize, slot: Slot) {
        const COMMON: [(u16, &str); 8] = [
            (0xa8, "Mute"), (volume::MUTE, "Mute apps"), (0xae, "Play or pause"), (0xab, "Next track"), (0xac, "Previous track"),
            (codes::LIGHTS, "Key lights on or off"), (codes::EFFECT, "Next light effect"), (codes::NONE, "Nothing"),
        ];
        let now = self.code(layer, slot);
        let name = match COMMON.iter().find(|c| c.0 == now) {
            Some(c) => c.1.to_owned(),
            None if now == codes::PASS => "Same as without Fn".into(),
            None => codes::label(now),
        };
        let mut pick = None;
        ui.menu_button(name, |ui| {
            for (code, name) in COMMON {
                if ui.selectable_label(now == code, name).clicked() {
                    pick = Some(code);
                }
            }
            if layer == FN_LAYER && slot == board::KNOB_PRESS && ui.selectable_label(now == codes::PASS, "Same as without Fn").clicked() {
                pick = Some(codes::PASS);
            }
            ui.separator();
            for g in codes::GROUPS.iter().filter(|g| g.name != "Modifiers") {
                ui.menu_button(g.name, |ui| {
                    ui.set_max_width(320.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                        for &(code, name) in g.keys {
                            if chip(ui, name, now == code).clicked() {
                                pick = Some(code);
                            }
                        }
                    });
                });
            }
            if pick.is_some() {
                ui.close();
            }
        });
        if let Some(code) = pick {
            self.set_code(layer, slot, code);
        }
    }

    fn app_volume(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        if let Some(rx) = &self.playing_rx {
            if let Ok(v) = rx.try_recv() {
                self.playing = v;
                self.playing_rx = None;
            }
        } else if now - self.playing_at > 2.0 {
            self.playing_at = now;
            let (tx, rx) = std::sync::mpsc::channel();
            self.playing_rx = Some(rx);
            std::thread::spawn(move || tx.send(volume::playing()));
        }
        if self.playing_at < now + 10.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(500));
        }
        card(ui, "App volume", "The knob changes only the apps you pick. Apps show up here while they play sound.", |ui| {
            let mut names = self.playing.clone();
            names.extend(self.apps.iter().filter(|a| !self.playing.contains(a)).cloned());
            names.sort();
            let mut toggled = None;
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for n in &names {
                    if chip(ui, n, self.apps.contains(n)).clicked() {
                        toggled = Some(n.clone());
                    }
                }
                if names.is_empty() {
                    ui.weak("Nothing is playing.");
                }
            });
            if let Some(n) = toggled {
                if self.apps.contains(&n) {
                    self.apps.retain(|a| *a != n);
                } else {
                    self.apps.push(n);
                }
                let on = !self.apps.is_empty();
                self.volume_note = if desktop::supported() {
                    volume::choose(&self.apps).and_then(|_| desktop::connect(desktop::VOLUME, on)).err().unwrap_or_default()
                } else {
                    volume::choose(&self.apps).err().unwrap_or_else(|| "This only works on GNOME so far.".into())
                };
            }
            if !self.volume_note.is_empty() {
                ui.weak(&self.volume_note);
            }
        });
    }

    fn lights_page(&mut self, ui: &mut Ui) {
        let mut l = self.info.light;
        self.title(ui, "Lights", false);
        card(ui, "", "", |ui| {
            segmented(ui, "effect", &mut l.effect, &[(LIGHTS_OFF, "Off"), (SOLID, "Solid"), (PER_KEY, "Per key"), (0, "Rings"), (1, "Wave"), (2, "Rows")]);
            ui.add_space(4.0);
            let layer = std::mem::replace(&mut self.layer, 0);
            if let Some(Slot::Key(c, r)) = self.board(ui, true) {
                let paint = self.paint;
                self.put(board::color_at(c, r), &paint);
            }
            self.layer = layer;
            if l.effect == PER_KEY {
                ui.horizontal(|ui| {
                    ui.color_edit_button_srgb(&mut self.paint);
                    ui.weak("Click or drag across the keys to paint them.");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.button("Paint all").clicked() {
                            for cap in board::caps() {
                                let Slot::Key(c, r) = cap.slot else { continue };
                                let paint = self.paint;
                                self.put(board::color_at(c, r), &paint);
                            }
                        }
                    });
                });
            }
        });
        ui.columns(2, |cols| {
            card(&mut cols[0], "Keys", "", |ui| {
                if l.effect == SOLID {
                    row(ui, "Colour", |ui| {
                        let mut c = if l.color == OWN_COLOR { self.rgb(board::SOLID) } else { [255; 3] };
                        if ui.color_edit_button_srgb(&mut c).changed() {
                            self.put(board::SOLID, &c);
                            l.color = OWN_COLOR;
                        }
                    });
                }
                row(ui, "Brightness", |ui| {
                    ui.add_space(56.0);
                    style::slider(ui, &mut l.brightness, 0..=4, l.effect != LIGHTS_OFF, "Brightness");
                });
                if l.effect < SOLID {
                    row(ui, "Speed", |ui| {
                        ui.add_space(56.0);
                        style::slider(ui, &mut l.speed, 0..=3, true, "Speed");
                    });
                }
                let minutes = |v: f64| if v == 0.0 { "never".into() } else { format!("{v} min") };
                self.number(ui, "Off when idle, battery", board::DARK_BATTERY, 0..=30, minutes);
                self.number(ui, "Off when idle, cable", board::DARK_CABLE, 0..=30, minutes);
                self.number(ui, "Sleep when idle, battery", board::SLEEP, 0..=60, minutes);
            });
            card(&mut cols[1], "Sides", "", |ui| {
                {
                    let mut mode = self.image[board::SIDE_MODE];
                    segmented(ui, "side", &mut mode, &[(1u8, "Like the keys"), (2, "Own colour"), (0, "Off")]);
                    self.put(board::SIDE_MODE, &[mode]);
                    if mode == 2 {
                        row(ui, "Colour", |ui| {
                            let mut c = self.rgb(board::SIDE_COLOR);
                            if ui.color_edit_button_srgb(&mut c).changed() {
                                self.put(board::SIDE_COLOR, &c);
                            }
                        });
                    }
                }
                row(ui, "Status light", |ui| {
                    let mut on = self.image[board::STATUS_LIGHT] != 0;
                    if switch(ui, &mut on, "Status light") {
                        self.put(board::STATUS_LIGHT, &[on as u8]);
                    }
                });
            });
        });
        self.set_light(l);
    }

    fn macros_page(&mut self, ui: &mut Ui) {
        self.title(ui, "Macros", false);
        let names: Vec<String> = (1..=board::MACROS).map(|i| i.to_string()).collect();
        let options: Vec<(usize, &str)> = names.iter().enumerate().map(|(i, n)| (i, n.as_str())).collect();
        segmented(ui, "macro", &mut self.macro_n, &options);
        let n = self.macro_n;
        let used = (0..board::STEPS).take_while(|&s| self.image[board::step_at(n, s)..][..2] != [0, 0]).count();
        let free = used < board::STEPS;
        card(ui, &format!("Macro {}", n + 1), "Click a step to remove it.", |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                if used == 0 {
                    ui.weak("Empty");
                }
                for s in 0..used {
                    let at = board::step_at(n, s);
                    if chip(ui, &codes::step_label(self.image[at], self.image[at + 1]), false).clicked() {
                        let end = board::step_at(n, board::STEPS - 1);
                        let mut rest = self.image[at + 2..end + 2].to_vec();
                        rest.extend([0, 0]);
                        self.put(at, &rest);
                    }
                }
            });
            let (bar, _) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
            let p = palette(ui);
            ui.painter().rect_filled(bar, 2, p.raised);
            let t = ui.ctx().animate_value_with_time(Id::unique("steps"), used as f32 / board::STEPS as f32, 0.2);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * t, 3.0)), 2, p.accent);
            ui.label(RichText::new(format!("{used} of {} steps", board::STEPS)).size(12.5).color(p.dim));
        });
        card(ui, "Add", "", |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.text).hint_text("Text to type").desired_width(260.0).margin(vec2(12.0, 8.0)));
                let steps: Option<Vec<u8>> = self.text.chars().map(|c| codes::chord(c).map(|(m, k)| [m, k])).collect::<Option<Vec<_>>>().map(|v| v.concat());
                let fits = steps.as_ref().is_some_and(|s| !s.is_empty() && used + s.len() / 2 <= board::STEPS);
                if ui.add_enabled(fits, egui::Button::new("Add text")).clicked() {
                    self.put(board::step_at(n, used), &steps.unwrap_or_default());
                    self.text.clear();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(6.0, 6.0);
                for (name, m, k) in [
                    ("Copy", 1u8, 6u8), ("Cut", 1, 27), ("Paste", 1, 25), ("Undo", 1, 29), ("Save", 1, 22), ("Select all", 1, 4),
                    ("Alt+Tab", 4, 0x2b), ("Lock screen", 8, 15), ("Enter", 0, 0x28), ("Tab", 0, 0x2b), ("Wait 0.5 s", 25, 0xff),
                ] {
                    if chip(ui, name, false).clicked() && free {
                        self.put(board::step_at(n, used), &[m, k]);
                    }
                }
            });
            if ui.add_enabled(used > 0, egui::Button::new("Clear macro")).clicked() {
                self.put(board::step_at(n, 0), &[0; board::STEPS * 2]);
            }
        });
        ui.weak(format!("To use it, put Macro {} on a key or on the knob.", n + 1));
    }

    fn profiles_page(&mut self, ui: &mut Ui) {
        self.title(ui, "Profiles", false);
        card(ui, "Save this setup", "Keys, knob, lights and macros together.", |ui| {
            ui.horizontal(|ui| {
                ui.add(egui::TextEdit::singleline(&mut self.profile_name).hint_text("Name").desired_width(260.0).margin(vec2(12.0, 8.0)));
                let name = profile::clean(&self.profile_name);
                let verb = if self.profiles.contains(&name) { "Replace" } else { "Save" };
                if ui.add_enabled(!name.is_empty(), egui::Button::new(verb)).clicked() {
                    self.note = profile::save(&name, self.info.light, &self.image).err().unwrap_or_default();
                    self.profiles = profile::list();
                    self.profile_name.clear();
                }
            });
            if !self.note.is_empty() {
                ui.weak(&self.note);
            }
        });
        for name in self.profiles.clone() {
            card(ui, "", "", |ui| {
                row(ui, &name, |ui| {
                    ui.menu_button("Delete", |ui| {
                        if ui.button(format!("Delete {name}")).clicked() {
                            self.note = profile::delete(&name).err().unwrap_or_default();
                            self.profiles = profile::list();
                            ui.close();
                        }
                    });
                    if ui.button("Use").clicked() {
                        match profile::load(&name) {
                            Ok((light, image)) => {
                                self.apply(light, &image);
                                self.note.clear();
                            }
                            Err(e) => self.note = e,
                        }
                    }
                });
            });
        }
        card(ui, "Start over", "Puts keys, knob, colours and macros back to the defaults.", |ui| {
            ui.menu_button("Reset keyboard", |ui| {
                if ui.button("Yes, reset it").clicked() {
                    self.send(Order::Defaults);
                    ui.close();
                }
            });
        });
    }

    fn apply(&mut self, light: Light, image: &[u8]) {
        let mut i = 0;
        while i < image.len() {
            // where the side lights are belongs to the keyboard, not to a profile
            if self.image[i] == image[i] || (board::SIDE..board::SIDE_MODE).contains(&i) {
                i += 1;
                continue;
            }
            let end = (i + 1..image.len()).find(|&j| self.image[j] == image[j] || j == board::SIDE).unwrap_or(image.len());
            self.put(i, &image[i..end]);
            i = end;
        }
        self.set_light(light);
    }

    fn flash(&mut self, target: device::Target) {
        self.flash_note.clear();
        self.flashing = Some(("Getting ready", 0.0));
        let _ = self.orders.send(Order::Firmware(target));
    }

    fn firmware_page(&mut self, ui: &mut Ui) {
        self.title(ui, "Firmware", false);
        if let Some(v) = &self.new_app {
            let help = format!("You have {}. New firmware comes with the app.", env!("CARGO_PKG_VERSION"));
            card(ui, &format!("Version {v} of this app is out"), &help, |ui| {
                if ui.button("Download").clicked() {
                    release::open_page();
                }
            });
        }
        let there = self.info.firmware;
        let help = "Keep the cable in. It takes about half a minute, and your settings stay.";
        card(ui, if there < flash::VERSION { "An update is ready" } else { "Up to date" }, help, |ui| {
            row(ui, "On the keyboard", |ui| {
                ui.weak(format!("Version {there}"));
            });
            row(ui, "In this app", |ui| {
                ui.weak(format!("Version {}", flash::VERSION));
            });
            if ui.button(if there < flash::VERSION { "Update" } else { "Install again" }).clicked() {
                self.flash(device::Target::Ours);
            }
            if !self.flash_note.is_empty() {
                ui.label(&self.flash_note);
            }
        });
        let have = self.has_original.get_or_insert_with(|| flash::original().is_some());
        if *have {
            card(ui, "Original firmware", "Puts Yunzii's own firmware back. This app can't change anything while it is on.", |ui| {
                ui.menu_button("Put it back", |ui| {
                    if ui.button("Yes, put the original back").clicked() {
                        self.flash(device::Target::Original);
                        ui.close();
                    }
                });
            });
        } else {
            card(ui, "Original firmware", "There is no copy on this computer. The app keeps one when it replaces it.", |_| {});
        }
    }

    fn flashing_page(&mut self, ui: &mut Ui, what: &str, t: f32) {
        let p = palette(ui);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.38);
            ui.label(RichText::new(what).size(20.0));
            ui.label(RichText::new("Don't unplug the keyboard.").color(p.dim));
            ui.add_space(10.0);
            let (bar, _) = ui.allocate_exact_size(vec2(320.0, 6.0), Sense::hover());
            let t = ui.ctx().animate_value_with_time(Id::unique("flashing"), t, 0.3);
            ui.painter().rect_filled(bar, 3, p.raised);
            ui.painter().rect_filled(Rect::from_min_size(bar.min, vec2(bar.width() * t.clamp(0.02, 1.0), 6.0)), 3, p.accent);
        });
    }

    fn missing(&mut self, ui: &mut Ui, problem: Problem) {
        let p = palette(ui);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.34);
            let (space, _) = ui.allocate_exact_size(vec2(90.0, 90.0), Sense::hover());
            let t = ui.input(|i| i.time) as f32;
            self.draw_knob(ui, space.center(), 36.0, t * 0.6, 0.0);
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(33));
            ui.add_space(8.0);
            let (head, line) = match problem {
                Problem::Missing => ("Plug in the keyboard", "Settings go over the USB cable."),
                Problem::OldFirmware => ("This keyboard has other firmware", "For the Yunzii AL66 V1 only. What is on it now is checked and kept first."),
                Problem::NewerFirmware => ("The keyboard is newer than this app", "Get the latest version of the app."),
                Problem::Halfway => ("An update was not finished", "The keyboard is waiting for it."),
                Problem::NoAccess => ("No permission to talk to the keyboard", ""),
            };
            ui.label(RichText::new(head).size(20.0));
            ui.label(RichText::new(line).color(p.dim));
            match problem {
                Problem::NoAccess if ui.button("Allow").clicked() => {
                    std::thread::spawn(flash::grant);
                }
                Problem::NewerFirmware if ui.button("Download").clicked() => release::open_page(),
                Problem::OldFirmware if ui.button("Install the new firmware").clicked() => self.flash(device::Target::Ours),
                Problem::Halfway if ui.button("Finish it").clicked() => self.flash(device::Target::Ours),
                _ => {}
            }
            if !self.flash_note.is_empty() {
                ui.label(&self.flash_note);
            }
        });
    }
}

/// KEYBOARD_SHOT=file.ppm: save a picture of the window and quit.
#[cfg(debug_assertions)]
fn shoot(ctx: &egui::Context) {
    let Ok(path) = std::env::var("KEYBOARD_SHOT") else { return };
    if let Ok(t) = std::env::var("KEYBOARD_THEME") {
        ctx.set_theme(if t == "dark" { egui::Theme::Dark } else { egui::Theme::Light });
    }
    if ctx.input(|i| i.time) > 1.2 && !ctx.data(|d| d.get_temp::<bool>(Id::unique("shot")).unwrap_or(false)) {
        ctx.data_mut(|d| d.insert_temp(Id::unique("shot"), true));
        let done = ctx.clone();
        ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::ScreenshotCallback::new(move |image| {
            let mut out = format!("P6 {} {} 255\n", image.resolution()[0], image.resolution()[1]).into_bytes();
            out.extend(image.pixels().iter().flat_map(|p| [p.r(), p.g(), p.b()]));
            std::fs::write(path, out).expect("the picture's folder");
            done.send_viewport_cmd(egui::ViewportCommand::Close);
        })));
    }
    ctx.request_repaint();
}

/// The window's own edge and buttons, in place of the desktop's title bar.
fn window_frame(ui: &mut Ui) {
    use egui::{ResizeDirection as D, ViewportCommand as V};
    let p = palette(ui);
    let all = ui.max_rect();
    let maximized = ui.input(|i| i.viewport().maximized.unwrap_or(false));

    let bar = Rect::from_min_size(all.min, vec2(all.width(), 38.0));
    let r = ui.interact(bar, Id::unique("bar"), Sense::click_and_drag());
    if r.double_clicked() {
        ui.ctx().send_viewport_cmd(V::Maximized(!maximized));
    } else if r.drag_started_by(egui::PointerButton::Primary) {
        ui.ctx().send_viewport_cmd(V::StartDrag);
    }
    for (i, name) in ["Close", "Maximize", "Minimize"].into_iter().enumerate() {
        let c = pos2(all.right() - 24.0 - i as f32 * 30.0, all.top() + 21.0);
        let r = ui.interact(Rect::from_center_size(c, Vec2::splat(28.0)), Id::unique(("window", i)), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
        let over = ease(ui.ctx(), r.id, r.hovered(), 0.12);
        ui.painter().circle_filled(c, 12.0, p.hover.gamma_multiply(over));
        let line = Stroke::new(1.4, mix(p.dim, p.text, over));
        match i {
            0 => {
                ui.painter().line_segment([c + vec2(-4.0, -4.0), c + vec2(4.0, 4.0)], line);
                ui.painter().line_segment([c + vec2(-4.0, 4.0), c + vec2(4.0, -4.0)], line);
            }
            1 => {
                ui.painter().rect_stroke(Rect::from_center_size(c, Vec2::splat(8.0)), 2, line, StrokeKind::Middle);
            }
            _ => {
                ui.painter().line_segment([c + vec2(-4.0, 0.0), c + vec2(4.0, 0.0)], line);
            }
        }
        if r.clicked() {
            ui.ctx().send_viewport_cmd(match i {
                0 => V::Close,
                1 => V::Maximized(!maximized),
                _ => V::Minimized(true),
            });
        }
    }

    if !maximized {
        let (e, k) = (5.0, 14.0); // edge, corner
        let (x, y) = (all.x_range(), all.y_range());
        let zone = |a: f32, b: f32, c: f32, d: f32| Rect::from_min_max(pos2(a, b), pos2(c, d));
        for (i, (rect, dir, cursor)) in [
            (zone(x.min + k, y.min, x.max - k, y.min + e), D::North, CursorIcon::ResizeNorth),
            (zone(x.min + k, y.max - e, x.max - k, y.max), D::South, CursorIcon::ResizeSouth),
            (zone(x.min, y.min + k, x.min + e, y.max - k), D::West, CursorIcon::ResizeWest),
            (zone(x.max - e, y.min + k, x.max, y.max - k), D::East, CursorIcon::ResizeEast),
            (zone(x.min, y.min, x.min + k, y.min + k), D::NorthWest, CursorIcon::ResizeNorthWest),
            (zone(x.max - k, y.min, x.max, y.min + k), D::NorthEast, CursorIcon::ResizeNorthEast),
            (zone(x.min, y.max - k, x.min + k, y.max), D::SouthWest, CursorIcon::ResizeSouthWest),
            (zone(x.max - k, y.max - k, x.max, y.max), D::SouthEast, CursorIcon::ResizeSouthEast),
        ]
        .into_iter()
        .enumerate()
        {
            let r = ui.interact(rect, Id::unique(("edge", i)), Sense::drag()).on_hover_cursor(cursor);
            if r.drag_started_by(egui::PointerButton::Primary) {
                ui.ctx().send_viewport_cmd(V::BeginResize(dir));
            }
        }
    }
}

impl eframe::App for App {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        [0.0; 4] // the rounded corners
    }

    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        self.listen();
        if self.flashing.is_some() && ui.input(|i| i.viewport().close_requested()) {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        let shown = self.page == Page::Keys || self.page == Page::Knob || self.page == Page::Lights;
        device::WATCH_KNOB.store(shown && ui.input(|i| i.viewport().focused.unwrap_or(true)), std::sync::atomic::Ordering::Relaxed);
        #[cfg(debug_assertions)]
        shoot(ui.ctx());
        let p = palette(ui);
        let round = if ui.input(|i| i.viewport().maximized.unwrap_or(false)) { 0 } else { 14 };
        ui.painter().rect(ui.max_rect(), round, p.back, Stroke::new(if round == 0 { 0.0 } else { 1.0 }, p.line), StrokeKind::Inside);
        window_frame(ui);
        egui::Panel::left("sidebar")
            .exact_size(196.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(14))
            .show(ui, |ui| self.sidebar(ui));
        egui::CentralPanel::default().frame(egui::Frame::new().inner_margin(egui::Margin { left: 0, right: 2, top: 38, bottom: 2 })).show(ui, |ui| {
            if let Some((what, t)) = self.flashing {
                return self.flashing_page(ui, what, t);
            }
            if let Some(problem) = self.problem.filter(|_| self.page != Page::Typing) {
                return self.missing(ui, problem);
            }
            // a page comes in from slightly below
            let t = (((ui.input(|i| i.time) - self.page_since) / 0.22) as f32).clamp(0.0, 1.0);
            let t = 1.0 - (1.0 - t).powi(3);
            if t < 1.0 {
                ui.ctx().request_repaint();
            }
            let page = self.page;
            egui::ScrollArea::vertical().id_salt(page as u8).auto_shrink(false).show(ui, |ui| {
                ui.set_opacity(t);
                egui::Frame::new().inner_margin(egui::Margin { left: 10, right: 22, top: 4, bottom: 18 }).show(ui, |ui| {
                    ui.add_space((1.0 - t) * 14.0);
                    match page {
                        Page::Keys => self.keys_page(ui),
                        Page::Knob => self.knob_page(ui),
                        Page::Lights => self.lights_page(ui),
                        Page::Macros => self.macros_page(ui),
                        Page::Profiles => self.profiles_page(ui),
                        Page::Firmware => self.firmware_page(ui),
                        Page::Typing => {
                            self.title(ui, "Typing test", false);
                            self.typing.show(ui);
                        }
                    }
                });
            });
        });
    }
}
