//! The USB side, on its own thread: finds the keyboard, reads its settings, sends changes.
use crate::board::SIZE;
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
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Problem {
    Missing,
    NoAccess,
    OldFirmware,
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
        while orders.try_recv().is_ok() {} // meant for a keyboard that is gone
        let problem = match connect(&mut api) {
            Ok(mut link) => match link.hello() {
                Ok((info, image)) => {
                    if events.send(Event::Connected(info, image.clone())).is_err() {
                        return;
                    }
                    wake();
                    if link.serve(&orders, &events, &wake, info, image).is_none() {
                        return;
                    }
                    last = None;
                    Problem::Missing
                }
                Err(p) => p,
            },
            Err(p) => p,
        };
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

fn connect(api: &mut HidApi) -> Result<Link, Problem> {
    api.refresh_devices().map_err(|_| Problem::Missing)?;
    let ours = |d: &&hidapi::DeviceInfo| d.vendor_id() == VENDOR && d.product_id() == PRODUCT;
    let info = api
        .device_list()
        .filter(ours)
        .find(|d| d.usage_page() == 0xff66)
        .or_else(|| api.device_list().filter(ours).find(|d| d.interface_number() == 1))
        .ok_or(Problem::Missing)?;
    let path = info.path().to_owned();
    api.open_path(&path).map(|dev| Link { dev, seq: 0, knob: (0, false) }).map_err(|_| Problem::NoAccess)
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
        let mut v = Vec::with_capacity(SIZE + 24);
        while v.len() < SIZE {
            let at = (v.len() as u16).to_le_bytes();
            v.extend_from_slice(&self.ask(2, &at)?.1[..24]);
        }
        v.truncate(SIZE);
        Ok(v)
    }

    fn hello(&mut self) -> Result<(Info, Vec<u8>), Problem> {
        // the stock firmware and our first versions do not know the question
        let info = self.info().ok().flatten().ok_or(Problem::OldFirmware)?;
        Ok((info, self.image().map_err(|_| Problem::Missing)?))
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
        }
        Ok(())
    }

    /// Until the keyboard goes away; None when the window is closed.
    fn serve(&mut self, orders: &Receiver<Order>, events: &Sender<Event>, wake: &impl Fn(), mut known: Info, mut image: Vec<u8>) -> Option<()> {
        let mut changed: Option<Instant> = None;
        let mut looked = Instant::now();
        let mut knob = None;
        loop {
            let done: Result<(), HidError> = match orders.recv_timeout(Duration::from_millis(if WATCH_KNOB.load(Ordering::Relaxed) { 12 } else { 100 })) {
                Ok(first) => {
                    changed = Some(Instant::now());
                    // while a slider is dragged only its latest position matters
                    let mut batch = vec![first];
                    for next in orders.try_iter() {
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
                }
                Err(RecvTimeoutError::Disconnected) => {
                    if changed.is_some() {
                        let _ = self.save(&image);
                    }
                    return None;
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
                return Some(());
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
