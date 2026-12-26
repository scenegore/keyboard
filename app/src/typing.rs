//! A typing test. What is typed stays in this page: only the best speeds are kept.
use crate::profile::config_folder;
use crate::style::{Palette, card, mix, palette, segmented, text};
use eframe::egui::{self, Align2, Color32, Event, FontId, Id, Key, Pos2, Rect, Sense, Stroke, Ui, pos2, vec2};
use std::collections::BTreeMap;

const WORDS: &str = "the of and to in is you that it he was for on are as with his they at be this have from or one had by word but not \
what all were we when your can said there use an each which she do how their if will up other about out many then them these so some her \
would make like him into time has look two more write go see number no way could people my than first water been call who oil its now find \
long down day did get come made may part over new sound take only little work know place year live me back give most very after thing our \
just name good sentence man think say great where help through much before line right too mean old any same tell boy follow came want show \
also around form three small set put end does another well large must big even such because turn here why ask went men read need land \
different home us move try kind hand picture again change off play spell air away animal house point page letter mother answer found study \
still learn should world high every near add food between own below country plant last school father keep tree never start city earth eye \
light thought head under story saw left few while along might close something seem next hard open example begin life always those both paper \
together got group often run important until children side feet car mile night walk white sea began grow took river four carry state once \
book hear stop without second later miss idea enough eat face watch far really almost let above girl sometimes mountain cut young talk soon \
list song being leave family";

#[derive(Clone, Copy, PartialEq)]
pub enum Mode {
    Seconds(u32),
    Words(usize),
}

impl Mode {
    fn key(self) -> String {
        match self {
            Mode::Seconds(n) => format!("{n} seconds"),
            Mode::Words(n) => format!("{n} words"),
        }
    }
}

struct Random(u64);

impl Random {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 16) % n as u64) as usize
    }
}

/// One run, without anything about how it looks.
struct Run {
    mode: Mode,
    words: Vec<&'static str>,
    /// What was typed for each word so far; the last one is being typed.
    typed: Vec<String>,
    started: Option<f64>,
    ended: Option<f64>,
    hits: u32,
    slips: u32,
    /// Speed at each full second.
    speeds: Vec<f32>,
    random: Random,
}

impl Run {
    fn new(mode: Mode, seed: u64) -> Self {
        let mut run =
            Run { mode, words: Vec::new(), typed: vec![String::new()], started: None, ended: None, hits: 0, slips: 0, speeds: Vec::new(), random: Random(seed | 1) };
        run.add_words(if let Mode::Words(n) = mode { n } else { 60 });
        run
    }

    fn add_words(&mut self, n: usize) {
        let all: Vec<&'static str> = WORDS.split_whitespace().collect();
        for _ in 0..n {
            let mut w = all[self.random.below(all.len())];
            while self.words.last() == Some(&w) {
                w = all[self.random.below(all.len())];
            }
            self.words.push(w);
        }
    }

    fn at(&self) -> usize {
        self.typed.len() - 1
    }

    fn type_char(&mut self, c: char, now: f64) {
        if self.ended.is_some() || c.is_control() {
            return;
        }
        let at = self.at();
        if c == ' ' {
            if self.typed[at].is_empty() {
                return;
            }
            if self.typed[at] == self.words[at] { self.hits += 1 } else { self.slips += 1 }
            if at + 1 == self.words.len() {
                self.ended = Some(now);
            } else {
                self.typed.push(String::new());
                if matches!(self.mode, Mode::Seconds(_)) && self.words.len() - at < 50 {
                    self.add_words(30);
                }
            }
            return;
        }
        self.started.get_or_insert(now);
        let n = self.typed[at].chars().count();
        let want = self.words[at].chars().nth(n);
        if want == Some(c) { self.hits += 1 } else { self.slips += 1 }
        if n < self.words[at].len() + 8 {
            self.typed[at].push(c);
        }
        if at + 1 == self.words.len() && self.typed[at] == self.words[at] {
            self.ended = Some(now);
        }
    }

    fn backspace(&mut self, whole_word: bool) {
        if self.ended.is_some() {
            return;
        }
        let at = self.at();
        if self.typed[at].is_empty() {
            // a word that was right is done with
            if at > 0 && self.typed[at - 1] != self.words[at - 1] {
                self.typed.pop();
                if whole_word {
                    self.typed[at - 1].clear();
                }
            }
        } else if whole_word {
            self.typed[at].clear();
        } else {
            self.typed[at].pop();
        }
    }

    fn seconds(&self, now: f64) -> f64 {
        self.started.map_or(0.0, |s| self.ended.unwrap_or(now) - s)
    }

    /// Letters of right words and the spaces after them, five to a word.
    fn wpm(&self, now: f64) -> f32 {
        let at = self.at();
        let done: usize = (0..at).filter(|&i| self.typed[i] == self.words[i]).map(|i| self.words[i].len() + 1).sum();
        let part = if self.words[at].starts_with(self.typed[at].as_str()) { self.typed[at].len() } else { 0 };
        per_minute(done + part, self.seconds(now))
    }

    fn raw(&self, now: f64) -> f32 {
        per_minute(self.typed.iter().map(|t| t.chars().count() + 1).sum::<usize>() - 1, self.seconds(now))
    }

    fn accuracy(&self) -> f32 {
        100.0 * self.hits as f32 / (self.hits + self.slips).max(1) as f32
    }

    fn tick(&mut self, now: f64) {
        if self.started.is_none() || self.ended.is_some() {
            return;
        }
        if let (Mode::Seconds(n), Some(s)) = (self.mode, self.started)
            && now - s >= n as f64
        {
            self.ended = Some(s + n as f64);
        }
        if self.seconds(now) as usize > self.speeds.len() {
            self.speeds.push(self.wpm(now));
        }
    }
}

fn per_minute(letters: usize, seconds: f64) -> f32 {
    if seconds < 0.5 { 0.0 } else { (letters as f64 / 5.0 * 60.0 / seconds) as f32 }
}

pub struct Typing {
    run: Run,
    best: BTreeMap<String, f32>,
    record: bool,
    began: f64,
    caret: Option<Pos2>,
    scroll: f32,
}

fn seed() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(1, |d| d.as_nanos() as u64)
}

fn best_file() -> Option<std::path::PathBuf> {
    config_folder().map(|f| f.join("typing.json"))
}

impl Typing {
    pub fn new() -> Self {
        let best = best_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        Typing { run: Run::new(Mode::Seconds(30), seed()), best, record: false, began: 0.0, caret: None, scroll: 0.0 }
    }

    fn restart(&mut self, mode: Mode, now: f64) {
        self.run = Run::new(mode, seed());
        (self.record, self.began, self.caret, self.scroll) = (false, now, None, 0.0);
    }

    #[cfg(debug_assertions)]
    pub fn demo(&mut self, done: bool) {
        self.run = Run::new(Mode::Words(25), 77);
        let words = self.run.words.clone();
        for (i, w) in words.iter().enumerate().take(if done { 25 } else { 8 }) {
            let t = i as f64 * 0.62;
            self.run.tick(t);
            for c in w.chars() {
                self.run.type_char(if i == 3 { 'x' } else { c }, t);
            }
            if done || i < 7 {
                self.run.type_char(' ', t + 0.5);
            }
        }
        self.run.tick(5.0);
    }

    fn finish(&mut self) {
        let end = self.run.ended.unwrap_or(0.0);
        let speed = self.run.wpm(end);
        let best = self.best.entry(self.run.mode.key()).or_insert(0.0);
        if speed > *best {
            *best = speed;
            self.record = true;
            if let Some(f) = best_file().filter(|_| std::env::var_os("KEYBOARD_DEMO").is_none()) {
                let _ = f.parent().map(std::fs::create_dir_all);
                let _ = std::fs::write(f, serde_json::to_string(&self.best).unwrap_or_default());
            }
        }
    }

    pub fn show(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let p = palette(ui);

        // every key goes to the test, Tab included
        let id = Id::unique("typing");
        ui.interact(Rect::from_min_size(ui.max_rect().min, vec2(1.0, 1.0)), id, Sense::focusable_noninteractive());
        ui.memory_mut(|m| {
            m.request_focus(id);
            m.set_focus_lock_filter(id, egui::EventFilter { tab: true, horizontal_arrows: true, vertical_arrows: true, escape: true });
        });
        let was_running = self.run.ended.is_none();
        let mut again = false;
        for e in ui.input(|i| i.events.clone()) {
            match e {
                Event::Text(s) => s.chars().for_each(|c| self.run.type_char(c, now)),
                Event::Key { key: Key::Backspace, pressed: true, modifiers, .. } => self.run.backspace(modifiers.command || modifiers.alt),
                Event::Key { key: Key::Tab, pressed: true, modifiers, .. } if modifiers.is_none() => again = true,
                Event::Key { key: Key::Enter, pressed: true, .. } if self.run.ended.is_some() => again = true,
                _ => {}
            }
        }
        self.run.tick(now);
        if again {
            self.restart(self.run.mode, now);
        } else if was_running && self.run.ended.is_some() {
            self.began = now;
            self.finish();
        }
        if self.run.started.is_some() && self.run.ended.is_none() {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }

        let mut mode = self.run.mode;
        ui.horizontal(|ui| {
            let all = [Mode::Seconds(15), Mode::Seconds(30), Mode::Seconds(60), Mode::Words(10), Mode::Words(25), Mode::Words(50)];
            let names = all.map(Mode::key);
            let options: Vec<(Mode, &str)> = all.into_iter().zip(names.iter().map(String::as_str)).collect();
            if segmented(ui, "typing mode", &mut mode, &options) {
                self.restart(mode, now);
            }
        });
        ui.add_space(6.0);

        // new words and results fade in
        let t = (((now - self.began) / 0.25) as f32).clamp(0.0, 1.0);
        if t < 1.0 {
            ui.ctx().request_repaint();
        }
        ui.scope(|ui| {
            ui.multiply_opacity(t);
            if self.run.ended.is_some() { self.results(ui, p) } else { self.words(ui, p, now) }
        });
        ui.add_space(10.0);
        ui.vertical_centered(|ui| {
            if ui.button("Restart").clicked() {
                self.restart(self.run.mode, now);
            }
            ui.label(egui::RichText::new("or press Tab").size(12.5).color(p.dim));
        });
    }

    fn words(&mut self, ui: &mut Ui, p: Palette, now: f64) {
        let run = &self.run;
        let progress = match run.mode {
            Mode::Seconds(n) => format!("{}", (n as f64 - run.seconds(now)).ceil().max(0.0)),
            Mode::Words(n) => format!("{}/{n}", run.at()),
        };
        let (top, _) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
        let on = crate::style::ease(ui.ctx(), Id::unique("typing on"), run.started.is_some(), 0.2);
        let r = text(ui, top.left_center(), Align2::LEFT_CENTER, &progress, 28.0, mix(p.dim, p.text, on));
        if run.seconds(now) >= 1.0 {
            text(ui, pos2(r.right() + 24.0, top.center().y), Align2::LEFT_CENTER, &format!("{:.0} wpm", run.wpm(now)), 16.0, p.dim);
        }

        let font = FontId::monospace(25.0);
        let step = ui.painter().layout_no_wrap("0".into(), font.clone(), p.text).size().x;
        let line = 46.0;
        let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), line * 3.0), Sense::hover());
        let columns = (area.width() / step) as usize;

        // place whole words on lines
        let mut spots = Vec::with_capacity(run.words.len());
        let (mut x, mut y) = (0, 0);
        for (i, w) in run.words.iter().enumerate() {
            let n = w.len().max(run.typed.get(i).map_or(0, |t| t.chars().count()));
            if x > 0 && x + n > columns {
                (x, y) = (0, y + 1);
            }
            spots.push((x, y));
            x += n + 1;
        }
        let at = run.at();
        let first = (spots[at].1 as f32 - 1.0).max(0.0); // the current line stays in the middle
        let dt = ui.input(|i| i.stable_dt).min(0.05);
        let glide = |from: f32, to: f32, speed: f32| if (to - from).abs() < 0.01 { to } else { from + (to - from) * (1.0 - (-dt * speed).exp()) };
        self.scroll = glide(self.scroll, first, 14.0);

        let paint = ui.painter().with_clip_rect(area.expand2(vec2(3.0, 0.0)));
        let wrong = Color32::from_rgb(235, 87, 87);
        for (i, w) in run.words.iter().enumerate() {
            let (x, y) = spots[i];
            let y = area.top() + (y as f32 - self.scroll + 0.5) * line;
            if y < area.top() - line {
                continue;
            }
            if y > area.bottom() + line {
                break;
            }
            let typed: Vec<char> = run.typed.get(i).map_or(Vec::new(), |t| t.chars().collect());
            let left = area.left() + x as f32 * step;
            let letters: Vec<char> = w.chars().collect();
            for k in 0..letters.len().max(typed.len()) {
                let (c, color) = match (letters.get(k), typed.get(k)) {
                    (Some(c), None) => (*c, p.dim.gamma_multiply(0.75)),
                    (Some(c), Some(t)) if c == t => (*c, p.text),
                    (Some(c), Some(_)) => (*c, wrong),
                    (None, Some(t)) => (*t, wrong.gamma_multiply(0.6)),
                    (None, None) => continue,
                };
                paint.text(pos2(left + (k as f32 + 0.5) * step, y), Align2::CENTER_CENTER, c, font.clone(), color);
            }
            if i < at && run.typed[i] != *w {
                let n = letters.len().max(typed.len()) as f32;
                paint.line_segment([pos2(left, y + 17.0), pos2(left + n * step, y + 17.0)], Stroke::new(1.5, wrong));
            }
        }

        let (x, y) = spots[at];
        let goal = pos2((x + run.typed[at].chars().count()) as f32 * step, y as f32);
        let c = self.caret.unwrap_or(goal);
        let c = pos2(glide(c.x, goal.x, 32.0), glide(c.y, goal.y, 32.0));
        self.caret = Some(c);
        if c != goal || self.scroll != first {
            ui.ctx().request_repaint();
        }
        let c = pos2(area.left() + c.x, area.top() + (c.y - self.scroll + 0.5) * line);
        paint.rect_filled(Rect::from_center_size(c, vec2(2.5, 30.0)), 1, p.accent);
    }

    fn results(&self, ui: &mut Ui, p: Palette) {
        let run = &self.run;
        let end = run.ended.unwrap_or(0.0);
        let best = self.best.get(&run.mode.key()).copied().unwrap_or(0.0);
        card(ui, "", "", |ui| {
            let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
            text(ui, area.left_top(), Align2::LEFT_TOP, "wpm", 15.0, p.dim);
            text(ui, area.left_top() + vec2(-3.0, 14.0), Align2::LEFT_TOP, &format!("{:.0}", run.wpm(end)), 68.0, p.text);
            let below = if self.record { "New best".into() } else { format!("Best {best:.0}") };
            text(ui, area.left_top() + vec2(0.0, 92.0), Align2::LEFT_TOP, &below, 13.5, if self.record { p.text } else { p.dim });
            for (i, (name, value)) in
                [("accuracy", format!("{:.0}%", run.accuracy())), ("raw", format!("{:.0}", run.raw(end))), ("time", format!("{:.0} s", run.seconds(end)))].into_iter().enumerate()
            {
                let at = area.left_top() + vec2(i as f32 * 78.0, 142.0);
                text(ui, at, Align2::LEFT_TOP, name, 12.5, p.dim);
                text(ui, at + vec2(0.0, 18.0), Align2::LEFT_TOP, &value, 22.0, p.text);
            }

            let mut v = run.speeds.clone();
            v.push(run.wpm(end));
            let plot = Rect::from_min_max(area.min + vec2(290.0, 8.0), area.max - vec2(4.0, 22.0));
            let top = (v.iter().copied().fold(20.0, f32::max) / 20.0).ceil() * 20.0;
            for k in 0..=2 {
                let y = plot.bottom() - plot.height() * k as f32 / 2.0;
                ui.painter().hline(plot.x_range(), y, Stroke::new(1.0, p.line));
                text(ui, pos2(plot.left() - 8.0, y), Align2::RIGHT_CENTER, &format!("{:.0}", top * k as f32 / 2.0), 11.5, p.dim);
            }
            let spot = |i: usize| pos2(plot.left() + plot.width() * i as f32 / (v.len() - 1).max(1) as f32, plot.bottom() - plot.height() * v[i] / top);
            let points: Vec<Pos2> = (0..v.len()).map(spot).collect();
            ui.painter().circle_filled(points[points.len() - 1], 3.5, p.accent);
            ui.painter().line(points, Stroke::new(2.0, p.accent));
            text(ui, plot.left_bottom() + vec2(0.0, 8.0), Align2::LEFT_TOP, "start", 11.5, p.dim);
            text(ui, plot.right_bottom() + vec2(0.0, 8.0), Align2::RIGHT_TOP, &format!("{:.0} s", run.seconds(end)), 11.5, p.dim);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enter(run: &mut Run, s: &str, now: f64) {
        s.chars().for_each(|c| run.type_char(c, now));
    }

    #[test]
    fn counts_like_other_tests_do() {
        let mut run = Run::new(Mode::Words(2), 5);
        run.words = vec!["water", "long"];
        enter(&mut run, "water ", 10.0);
        enter(&mut run, "long", 22.0);
        assert_eq!(run.ended, Some(22.0));
        assert_eq!(run.wpm(99.0), 10.0); // ten letters in twelve seconds
        assert_eq!(run.accuracy(), 100.0);
    }

    #[test]
    fn wrong_words_do_not_count_and_can_be_mended() {
        let mut run = Run::new(Mode::Words(3), 5);
        run.words = vec!["day", "way", "may"];
        enter(&mut run, "dax wa", 0.0);
        assert_eq!(run.wpm(12.0), 2.0);
        run.backspace(true);
        run.backspace(false); // back into the wrong word
        assert_eq!(run.typed, ["dax"]);
        run.backspace(false);
        enter(&mut run, "y ", 1.0);
        run.backspace(false); // a right word stays
        assert_eq!(run.typed, ["day", ""]);
        assert!(run.accuracy() < 100.0);
        enter(&mut run, " ", 1.0); // a space before any letter does nothing
        assert_eq!(run.at(), 1);
    }

    #[test]
    fn time_runs_out_and_words_do_not() {
        let mut run = Run::new(Mode::Seconds(15), 9);
        for i in 0..200 {
            let w = run.words[i];
            enter(&mut run, w, 0.0);
            enter(&mut run, " ", 0.0);
        }
        run.tick(14.9);
        assert!(run.ended.is_none());
        run.tick(15.3);
        assert_eq!(run.seconds(99.0), 15.0);
        let before = run.hits;
        enter(&mut run, "a", 16.0);
        assert_eq!(run.hits, before);
    }
}
