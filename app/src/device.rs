//! The USB side, on its own thread: finds the keyboard, reads its settings, sends changes.
use crate::board::SIZE;
use crate::{flash, profile};
use hidapi::{HidApi, HidDevice, HidError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

const VENDOR: u16 = 0x258a;
const PRODUCT: u16 = 0x010c;
const PROTOCOL: u8 = 4;
/// Changes reach the keyboard at once; they are written to its flash after this much calm.
const SETTLE: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Light {
    pub effect: u8,
    pub brightness: u8,
    pub speed: u8,
    pub color: u8,
}

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Info {
    pub mode: u8,
    pub battery: Option<u8>,
    pub charging: bool,
    pub firmware: u8,
    pub light: Light,
}

pub enum Order {
    Write(usize, Vec<u8>),
    Light(Light),
    Defaults,
    Firmware(Target),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Target {
    Ours,
    Original,
}

/// Set while the window shows the knob: then its position is asked for at every frame.
pub static WATCH_KNOB: AtomicBool = AtomicBool::new(false);

pub enum Event {
    Knob(u8, bool), // clicks, pressed
    Connected(Info, Vec<u8>),
    Info(Info),
    Gone(Problem),
    Saved,
    NotSaved,
    /// What an update is doing, and how far it is.
    Flashing(&'static str, f32),
    Flashed(Result<Target, String>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    Missing,
    NoAccess,
    /// The maker's, or an early one of ours.
    OldFirmware,
    NewerFirmware,
    /// Waiting in its bootloader, after an update that was cut short.
    Halfway,
}

pub fn start(wake: impl Fn() + Send + 'static) -> (Sender<Order>, Receiver<Event>) {
    let (order_tx, order_rx) = channel();
    let (event_tx, event_rx) = channel();
    std::thread::spawn(move || run(order_rx, event_tx, wake));
    (order_tx, event_rx)
}

fn run(orders: Receiver<Order>, events: Sender<Event>, wake: impl Fn()) {
    let Ok(mut api) = HidApi::new() else { return };
    let mut last = None;
    loop {
        // the rest was meant for a keyboard that is gone
        let mut job = orders.try_iter().filter_map(|o| if let Order::Firmware(t) = o { Some((t, None)) } else { None }).last();
        let problem = match connect(&mut api) {
            Ok(mut link) if job.is_none() => match link.hello() {
                Ok((info, image)) => {
                    if events.send(Event::Connected(info, image.clone())).is_err() {
                        return;
                    }
                    wake();
                    match link.serve(&orders, &events, &wake, info, image) {
                        End::Closed => return,
                        End::Gone => {}
                        End::Firmware(t, settings) => job = Some((t, Some(settings))),
                    }
                    last = None;
                    Problem::Missing
                }
                Err(p) => p,
            },
            Ok(mut link) => {
                if let Some((_, settings)) = &mut job {
                    *settings = link.any_settings();
                }
                Problem::Missing
            }
            Err(p) => p,
        };
        if let Some((target, settings)) = job {
            last = None;
            let say = |what, t| {
                let _ = events.send(Event::Flashing(what, t));
                wake();
            };
            let done = update(&mut api, target, settings, &say).map(|_| target);
            if events.send(Event::Flashed(done)).is_err() {
                return;
            }
            wake();
            continue;
        }
        if last != Some(problem) {
            last = Some(problem);
            if events.send(Event::Gone(problem)).is_err() {
                return;
            }
            wake();
        }
        std::thread::sleep(Duration::from_millis(700));
    }
}

/// Swaps the firmware and puts the settings back. `settings` is known only if ours is running.
fn update(api: &mut HidApi, target: Target, settings: Option<(Light, Vec<u8>)>, say: &dyn Fn(&'static str, f32)) -> Result<(), String> {
    say("Getting ready", 0.0);
    let new = match target {
        Target::Ours => flash::ours(),
        Target::Original => flash::original().ok_or("There is no copy of the original firmware here.")?,
    };
    flash::ensure_access()?;
    // one of ours that was cut short left nothing to recognise
    let known = settings.is_some() || (flash::loader_present(api) && flash::started());
    if settings.is_some() {
        profile::set_waiting(settings.as_ref())?;
    }
    let mut port = flash::enter(api, VENDOR, PRODUCT)?;
    if !known {
        let there = flash::backup(&port, &|t| say("Looking at what is on it", t * 0.2))?;
        let fits = flash::check(&there).and_then(|_| if flash::is_original(&there) { flash::keep_original(&there) } else { Ok(()) });
        if let Err(e) = fits {
            flash::start(&port);
            return Err(e);
        }
    }

    flash::set_started(true)?;
    let mut tries = 0;
    loop {
        tries += 1;
        match flash::write(&port, &new, &|t| say("Writing", 0.2 + t * 0.6)) {
            Ok(()) => break,
            Err(e) if tries == 3 => return Err(format!("{e} It is safe to try again.")),
            Err(_) => {
                drop(port); // it can only be open once
                port = flash::enter(api, VENDOR, PRODUCT)?;
            }
        }
    }
    let _ = flash::set_started(false);
    say("Starting the keyboard", 0.85);
    flash::start(&port);
    drop(port);

    let from = Instant::now();
    let mut link = loop {
        let there = connect(api).ok().and_then(|mut l| (target == Target::Original || l.hello().is_ok()).then_some(l));
        match there {
            Some(link) => break link,
            None if from.elapsed() > Duration::from_secs(20) => {
                return Err("The new firmware is on, but the keyboard is not back yet. Unplug it and plug it in again.".into());
            }
            None => std::thread::sleep(Duration::from_millis(500)),
        }
    };
    let Some((light, old)) = settings.or_else(profile::get_waiting) else { return Ok(()) };
    if target == Target::Original {
        profile::save("Before the original firmware", light, &old)?;
        return profile::set_waiting(None);
    }
    say("Putting your settings back", 0.95);
    let back = link.restore(light, &old);
    if matches!(back, Ok(true)) {
        return profile::set_waiting(None);
    }
    profile::save("Before the update", light, &old)?;
    let _ = profile::set_waiting(None);
    Err("The new firmware is on, but your settings are not. They are under Profiles, as \"Before the update\".".into())
}

fn connect(api: &mut HidApi) -> Result<Link, Problem> {
    api.refresh_devices().map_err(|_| Problem::Missing)?;
    let ours = |d: &&hidapi::DeviceInfo| d.vendor_id() == VENDOR && d.product_id() == PRODUCT;
    let info = api
        .device_list()
        .filter(ours)
        .find(|d| d.usage_page() == 0xff66)
        .or_else(|| api.device_list().filter(ours).find(|d| d.interface_number() == 1))
        .ok_or_else(|| if flash::loader_present(api) { Problem::Halfway } else { Problem::Missing })?;
    let path = info.path().to_owned();
    api.open_path(&path).map(|dev| Link { dev, seq: 0, knob: (0, false) }).map_err(|_| Problem::NoAccess)
}

enum End {
    Closed,
    Gone,
    Firmware(Target, (Light, Vec<u8>)),
}

struct Link {
    dev: HidDevice,
    seq: u8,
    knob: (u8, bool),
}

impl Link {
    fn ask(&mut self, cmd: u8, args: &[u8]) -> Result<(u8, [u8; 28]), HidError> {
        self.seq = self.seq % 250 + 1;
        let mut out = [0u8; 8];
        out[..3].copy_from_slice(&[8, self.seq, cmd]);
        out[3..3 + args.len()].copy_from_slice(args);
        self.dev.send_feature_report(&out)?;
        // saving takes the keyboard a moment; everything else answers on the first or second try
        for _ in 0..300 {
            let mut buf = [0u8; 32];
            buf[0] = 9;
            self.dev.get_feature_report(&mut buf)?;
            if buf[1] == self.seq && buf[2] == cmd {
                return Ok((buf[3], buf[4..].try_into().unwrap()));
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        Err(HidError::HidApiError { message: "the keyboard did not answer".into() })
    }

    fn info(&mut self) -> Result<Option<Info>, HidError> {
        let (result, d) = self.ask(1, &[])?;
        self.knob = (d[15], d[16] != 0);
        Ok((result == 0 && d[0] == PROTOCOL && u16::from_le_bytes([d[13], d[14]]) as usize == SIZE).then(|| Info {
            mode: d[1],
            battery: (d[4] <= 100).then_some(d[4]),
            charging: d[17] != 0,
            firmware: d[12],
            light: Light { effect: d[8], brightness: d[9], speed: d[10], color: d[11] },
        }))
    }

    fn image(&mut self) -> Result<Vec<u8>, HidError> {
        self.first_bytes(SIZE)
    }

    fn first_bytes(&mut self, size: usize) -> Result<Vec<u8>, HidError> {
        let mut v = Vec::with_capacity(size + 24);
        while v.len() < size {
            let at = (v.len() as u16).to_le_bytes();
            v.extend_from_slice(&self.ask(2, &at)?.1[..24]);
        }
        v.truncate(size);
        Ok(v)
    }

    fn hello(&mut self) -> Result<(Info, Vec<u8>), Problem> {
        // the stock firmware and our first versions do not know the question
        let info = match self.info() {
            Ok(Some(i)) => i,
            Ok(None) if self.ask(1, &[]).is_ok_and(|(_, d)| d[0] > PROTOCOL) => return Err(Problem::NewerFirmware),
            _ => return Err(Problem::OldFirmware),
        };
        Ok((info, self.image().map_err(|_| Problem::Missing)?))
    }

    /// The settings of any version of ours that has them; every later one only added to the end.
    fn any_settings(&mut self) -> Option<(Light, Vec<u8>)> {
        let (result, d) = self.ask(1, &[]).ok()?;
        let size = match d[0] {
            2 => 1192, // did not tell
            3.. => u16::from_le_bytes([d[13], d[14]]) as usize,
            _ => return None,
        };
        if result != 0 || !(1192..=4096).contains(&size) {
            return None;
        }
        let mut image = self.first_bytes(size).ok()?;
        image.truncate(SIZE);
        Some((Light { effect: d[8], brightness: d[9], speed: d[10], color: d[11] }, image))
    }

    fn restore(&mut self, light: Light, old: &[u8]) -> Result<bool, HidError> {
        let mut wanted = self.image()?;
        wanted[..old.len()].copy_from_slice(old);
        self.obey(&Order::Light(light))?;
        self.save(&wanted)
    }

    /// Compares the keyboard's copy with ours, sends again what differs, and only then stores it.
    fn save(&mut self, wanted: &[u8]) -> Result<bool, HidError> {
        for _ in 0..3 {
            let there = self.image()?;
            if there == wanted {
                return Ok(self.ask(4, &[])?.0 == 0);
            }
            for i in (0..SIZE).filter(|&i| there[i] != wanted[i]) {
                self.obey(&Order::Write(i, vec![wanted[i]]))?;
            }
        }
        Ok(false)
    }

    fn obey(&mut self, order: &Order) -> Result<(), HidError> {
        match order {
            Order::Write(at, data) => {
                for (i, two) in data.chunks(2).enumerate() {
                    let [lo, hi] = ((*at + i * 2) as u16).to_le_bytes();
                    self.ask(3, &[lo, hi, two.len() as u8, two[0], *two.get(1).unwrap_or(&0)])?;
                }
            }
            Order::Light(l) => {
                self.ask(6, &[l.effect, l.brightness, l.speed, l.color])?;
            }
            Order::Defaults => {
                self.ask(5, &[])?;
            }
            Order::Firmware(_) => {}
        }
        Ok(())
    }

    /// Until the keyboard goes away, the window is closed or an update is asked for.
    fn serve(&mut self, orders: &Receiver<Order>, events: &Sender<Event>, wake: &impl Fn(), mut known: Info, mut image: Vec<u8>) -> End {
        let mut changed: Option<Instant> = None;
        let mut looked = Instant::now();
        let mut knob = None;
        let mut go = None;
        loop {
            let done: Result<(), HidError> = match orders.recv_timeout(Duration::from_millis(if WATCH_KNOB.load(Ordering::Relaxed) { 12 } else { 100 })) {
                Ok(Order::Firmware(t)) => {
                    if changed.is_some() {
                        let _ = self.save(&image);
                    }
                    return End::Firmware(t, (known.light, image));
                }
                Ok(first) => {
                    changed = Some(Instant::now());
                    // while a slider is dragged only its latest position matters
                    let mut batch = vec![first];
                    let mut firmware = None;
                    for next in orders.try_iter() {
                        if let Order::Firmware(t) = next {
                            firmware = Some(t);
                            break;
                        }
                        match (batch.last_mut(), next) {
                            (Some(Order::Light(a)), Order::Light(b)) => *a = b,
                            (Some(Order::Write(p, a)), Order::Write(q, b)) if *p == q && a.len() == b.len() => *a = b,
                            (_, next) => batch.push(next),
                        }
                    }
                    for o in &batch {
                        if let Order::Write(at, data) = o {
                            image[*at..*at + data.len()].copy_from_slice(data);
                        }
                    }
                    if let Some(Order::Light(l)) = batch.iter().rev().find(|o| matches!(o, Order::Light(_))) {
                        known.light = *l;
                    }
                    let reset = batch.iter().any(|o| matches!(o, Order::Defaults));
                    batch.iter().try_for_each(|o| self.obey(o)).and_then(|_| {
                        if reset {
                            image = self.image()?;
                            if let Some(i) = self.info()? {
                                known = i;
                                let _ = events.send(Event::Connected(i, image.clone()));
                                wake();
                            }
                        }
                        Ok(())
                    })
                    .and_then(|_| {
                        if let Some(t) = firmware {
                            self.save(&image)?;
                            go = Some(t);
                        }
                        Ok(())
                    })
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if changed.is_some() {
                        let _ = self.save(&image);
                    }
                    return End::Closed;
                }
                Err(RecvTimeoutError::Timeout) => {
                    if changed.is_some_and(|t| t.elapsed() > SETTLE) {
                        changed = None;
                        self.save(&image).map(|ok| {
                            let _ = events.send(if ok { Event::Saved } else { Event::NotSaved });
                            wake();
                        })
                    } else if WATCH_KNOB.load(Ordering::Relaxed) || (changed.is_none() && looked.elapsed() > Duration::from_secs(1)) {
                        looked = Instant::now();
                        self.info().map(|i| {
                            if knob != Some(self.knob) {
                                knob = Some(self.knob);
                                let _ = events.send(Event::Knob(self.knob.0, self.knob.1));
                                wake();
                            }
                            if let Some(i) = i.filter(|i| *i != known) {
                                known = i;
                                let _ = events.send(Event::Info(i));
                                wake();
                            }
                        })
                    } else {
                        Ok(())
                    }
                }
            };
            if done.is_err() {
                return End::Gone;
            }
            if let Some(t) = go {
                return End::Firmware(t, (known.light, image));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// With the keyboard plugged in: cargo test -- --ignored. Stores a macro 8, then puts it back.
    #[test]
    #[ignore = "needs the keyboard"]
    fn stores_and_restores() {
        let at = crate::board::step_at(7, 0);
        let open = || {
            let (o, e) = start(|| {});
            match e.recv_timeout(Duration::from_secs(5)) {
                Ok(Event::Connected(info, image)) => (o, e, info, image),
                Ok(Event::Gone(p)) => panic!("{p:?}"),
                _ => panic!("nothing"),
            }
        };
        let saved = |e: &Receiver<Event>| loop {
            match e.recv_timeout(Duration::from_secs(10)).expect("an answer") {
                Event::Saved => return,
                Event::NotSaved | Event::Gone(_) => panic!("not saved"),
                _ => {}
            }
        };
        let (o, e, info, before) = open();
        println!("{info:?}");
        o.send(Order::Write(at, vec![2, 11, 0, 12])).unwrap();
        saved(&e);
        drop((o, e));
        std::thread::sleep(Duration::from_millis(500));
        let (o, e, _, now) = open();
        assert_eq!(now[at..at + 4], [2, 11, 0, 12]);
        o.send(Order::Write(at, before[at..at + 4].to_vec())).unwrap();
        saved(&e);
        drop((o, e));
        std::thread::sleep(Duration::from_millis(500));
        assert!(open().3 == before);
    }
}
