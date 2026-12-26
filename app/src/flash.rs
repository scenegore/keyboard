//! Replacing the keyboard's firmware over USB, through the bootloader the maker put in the chip.
//! The protocol is the one of sinowisp (Copyright 2023 Karolis Stasaitis, MIT licence).
use crate::profile::config_folder;
use hidapi::{HidApi, HidDevice};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The firmware inside this program.
pub const VERSION: u8 = 14;
const HEX: &str = include_str!("../firmware/al66.hex");

/// Everything below the bootloader. The settings live in here too, so writing clears them.
pub const SIZE: usize = 61440;
const PAGE: usize = 2048;
const COMMAND: u8 = 5;
const TRANSFER: u8 = 6;

/// The bootloader calls itself this on every keyboard with such a chip, whoever made it.
const LOADER: (u16, [u16; 2]) = (0x0603, [0x1020, 0x1021]);

pub const LOST: &str = "The keyboard went away.";
const WRONG: &str = "This is not an AL66, so nothing was changed.";

/// One end of the line to the bootloader; in the tests, a pretend one.
pub trait Port {
    fn send(&self, data: &[u8]) -> Result<(), String>;
    fn get(&self, data: &mut [u8]) -> Result<usize, String>;
}

/// Which feature reports a device has, from its report descriptor.
fn feature_reports(d: &[u8]) -> Vec<u8> {
    let (mut found, mut id, mut i) = (Vec::new(), 0, 0);
    while i < d.len() {
        let head = d[i];
        if head == 0xfe {
            i += 3 + d.get(i + 1).copied().unwrap_or(0) as usize;
            continue;
        }
        match head & 0xfc {
            0x84 => id = d.get(i + 1).copied().unwrap_or(0),
            0xb0 if !found.contains(&id) => found.push(id),
            _ => {}
        }
        i += 1 + [0, 1, 2, 4][(head & 3) as usize];
    }
    found
}

fn open(api: &HidApi, vendor: u16, products: &[u16], interface: i32, report: u8) -> Option<HidDevice> {
    let mut paths: Vec<_> = api
        .device_list()
        .filter(|d| d.vendor_id() == vendor && products.contains(&d.product_id()) && d.interface_number() == interface)
        .map(|d| d.path().to_owned())
        .collect();
    paths.sort();
    paths.dedup();
    paths.iter().filter_map(|p| api.open_path(p).ok()).find(|d| {
        let mut buf = [0u8; hidapi::MAX_REPORT_DESCRIPTOR_SIZE];
        d.get_report_descriptor(&mut buf).is_ok_and(|n| feature_reports(&buf[..n]).contains(&report))
    })
}

/// Linux makes no hidraw device for the bootloader, because it has no input endpoint, so there this
/// talks to it over plain USB.
#[cfg(target_os = "linux")]
mod loader {
    use super::{LOADER, LOST, Port};
    use hidapi::HidApi;
    use nusb::MaybeFuture;
    use nusb::transfer::{ControlIn, ControlOut, ControlType, Recipient};
    use std::time::Duration;

    const PATIENCE: Duration = Duration::from_secs(5);
    const FEATURE: u16 = 0x300;

    pub struct Usb(nusb::Interface);

    impl Port for Usb {
        fn send(&self, data: &[u8]) -> Result<(), String> {
            let set = ControlOut { control_type: ControlType::Class, recipient: Recipient::Interface, request: 9, value: FEATURE | data[0] as u16, index: 0, data };
            self.0.control_out(set, PATIENCE).wait().map_err(|_| LOST.into())
        }

        fn get(&self, data: &mut [u8]) -> Result<usize, String> {
            let get = ControlIn { control_type: ControlType::Class, recipient: Recipient::Interface, request: 1, value: FEATURE | data[0] as u16, index: 0, length: data.len() as u16 };
            let got = self.0.control_in(get, PATIENCE).wait().map_err(|_| LOST.to_string())?;
            if got.len() != data.len() {
                return Err("The keyboard sent too little.".into());
            }
            data.copy_from_slice(&got);
            Ok(got.len())
        }
    }

    fn find() -> Option<nusb::DeviceInfo> {
        nusb::list_devices().wait().ok()?.find(|d| d.vendor_id() == LOADER.0 && LOADER.1.contains(&d.product_id()))
    }

    pub fn loader_present(_: &HidApi) -> bool {
        find().is_some()
    }

    pub fn open_loader(_: &HidApi) -> Option<Usb> {
        find()?.open().wait().ok()?.claim_interface(0).wait().ok().map(Usb)
    }
}

#[cfg(not(target_os = "linux"))]
mod loader {
    use super::{COMMAND, LOADER, LOST, Port, TRANSFER, open};
    use hidapi::{HidApi, HidDevice};

    /// Windows gives each kind of report its own handle; elsewhere both are the same.
    pub struct Usb {
        command: HidDevice,
        transfer: Option<HidDevice>,
    }

    impl Usb {
        fn pick(&self, id: u8) -> &HidDevice {
            self.transfer.as_ref().filter(|_| id == TRANSFER).unwrap_or(&self.command)
        }
    }

    impl Port for Usb {
        fn send(&self, data: &[u8]) -> Result<(), String> {
            self.pick(data[0]).send_feature_report(data).map_err(|_| LOST.into())
        }

        fn get(&self, data: &mut [u8]) -> Result<usize, String> {
            self.pick(data[0]).get_feature_report(data).map_err(|_| LOST.into())
        }
    }

    pub fn loader_present(api: &HidApi) -> bool {
        api.device_list().any(|d| d.vendor_id() == LOADER.0 && LOADER.1.contains(&d.product_id()))
    }

    pub fn open_loader(api: &HidApi) -> Option<Usb> {
        let command = open(api, LOADER.0, &LOADER.1, 0, COMMAND)?;
        let transfer = if cfg!(windows) { Some(open(api, LOADER.0, &LOADER.1, 0, TRANSFER)?) } else { None };
        Some(Usb { command, transfer })
    }
}

pub use loader::{Usb, loader_present};
use loader::open_loader;

/// Asks the running firmware, ours or the maker's, to hand over to the bootloader, and opens that.
pub fn enter(api: &mut HidApi, vendor: u16, product: u16) -> Result<Usb, String> {
    let _ = api.refresh_devices();
    if !loader_present(api) {
        let d = open(api, vendor, &[product], 1, COMMAND).ok_or("The keyboard does not offer an update.")?;
        let _ = d.send_feature_report(&[COMMAND, 0x75, 0, 0, 0, 0]); // it may be gone before it answers
    }
    let from = Instant::now();
    while from.elapsed() < Duration::from_secs(12) {
        std::thread::sleep(Duration::from_millis(500));
        let _ = api.refresh_devices();
        if let Some(l) = open_loader(api) {
            return Ok(l);
        }
    }
    Err(if loader_present(api) { "No permission to update the keyboard.".into() } else { "The keyboard did not start its update mode. Plug it in again.".into() })
}

/// Linux only: whoever is logged in may use this keyboard's settings and its bootloader.
#[cfg(target_os = "linux")]
mod access {
    const FILE: &str = "/etc/udev/rules.d/70-al66-keyboard.rules";
    const SCRIPT: &str = r#"printf '%s\n' 'KERNEL=="hidraw*", ATTRS{idVendor}=="258a", ATTRS{idProduct}=="010c", TAG+="uaccess"' 'SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", ATTR{idVendor}=="0603", ATTR{idProduct}=="1020|1021", TAG+="uaccess"' > /etc/udev/rules.d/70-al66-keyboard.rules && udevadm control --reload && for d in /sys/class/hidraw/*; do if grep -qsi :0000258A:0000010C $d/device/uevent; then udevadm trigger --action=add $d; fi; done && udevadm trigger --subsystem-match=usb --attr-match=idVendor=0603 --action=add && udevadm settle"#;

    /// The .deb and .rpm bring the same rule along.
    const PACKAGED: &str = "/usr/lib/udev/rules.d/70-al66-keyboard.rules";

    pub fn missing() -> bool {
        ![FILE, PACKAGED].iter().any(|f| std::fs::read_to_string(f).is_ok_and(|s| s.contains(r#"SUBSYSTEM=="usb""#)))
    }

    /// Asks for the password in the desktop's own window.
    pub fn grant() -> bool {
        std::process::Command::new("pkexec").args(["sh", "-c", SCRIPT]).status().is_ok_and(|s| s.success())
    }
}

#[cfg(not(target_os = "linux"))]
mod access {
    pub fn missing() -> bool {
        false
    }
    pub fn grant() -> bool {
        true
    }
}

pub use access::grant;

pub fn ensure_access() -> Result<(), String> {
    if !access::missing() || grant() { Ok(()) } else { Err("Updating needs permission to use the keyboard's update mode.".into()) }
}

fn command(port: &impl Port, c: u8) -> Result<(), String> {
    port.send(&[COMMAND, c, 0, 0, 0, 0])
}

fn settle() {
    if !cfg!(test) {
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn read(port: &impl Port, progress: &dyn Fn(f32)) -> Result<Vec<u8>, String> {
    command(port, b'R')?;
    let mut all = Vec::with_capacity(SIZE);
    while all.len() < SIZE {
        let mut page = [0u8; PAGE + 2];
        page[0] = TRANSFER;
        port.get(&mut page)?;
        if page[1] != b'r' {
            return Err("The keyboard answered something else.".into());
        }
        all.extend_from_slice(&page[2..]);
        progress(all.len() as f32 / SIZE as f32);
    }
    Ok(all)
}

/// What is on the keyboard now, in the form `write` takes.
pub fn backup(port: &impl Port, progress: &dyn Fn(f32)) -> Result<Vec<u8>, String> {
    command(port, b'U')?; // or it would only show the start of the bootloader, again and again
    read(port, progress)
}

pub fn start(port: &impl Port) {
    let _ = command(port, b'Z'); // it leaves the bus, so an error is normal
    settle();
}

/// Erases, writes, reads back and compares. The bootloader only starts the new firmware once told
/// that it is good, so a keyboard left halfway stays in the bootloader and can be tried again.
pub fn write(port: &impl Port, firmware: &[u8], progress: &dyn Fn(f32)) -> Result<(), String> {
    if !plausible(firmware) {
        return Err("That is not a firmware for this keyboard.".into());
    }
    let mut image = firmware.to_vec();
    // the bootloader keeps the real start address at the end, and its own at 0
    image.copy_within(1..3, SIZE - 4);
    command(port, b'E')?;
    settle();
    command(port, b'W')?;
    for (i, page) in image.chunks(PAGE).enumerate() {
        let mut out = [0u8; PAGE + 2];
        (out[0], out[1]) = (TRANSFER, b'w');
        out[2..].copy_from_slice(page);
        port.send(&out)?;
        progress((i + 1) as f32 * PAGE as f32 / SIZE as f32 * 0.5);
    }
    image[SIZE - 4..SIZE - 2].fill(0);
    if read(port, &|t| progress(0.5 + t * 0.5))? != image {
        return Err("The keyboard did not take the update properly.".into());
    }
    command(port, b'U')
}

/// A whole firmware: right size, starts with a jump into itself, room left for the start address.
fn plausible(f: &[u8]) -> bool {
    f.len() == SIZE && f[0] == 2 && (u16::from_be_bytes([f[1], f[2]]) as usize) < SIZE - 5 && f[SIZE - 5..SIZE - 2] == [0, 0, 0]
}

/// The maker's firmware names itself to Bluetooth hosts; other keyboards with this chip do not say AL66.
pub fn is_original(f: &[u8]) -> bool {
    plausible(f) && f.windows(5).any(|w| w == b"AL66 ")
}

/// Ours: its USB maker string and its Bluetooth name, which every version with a radio has.
pub fn is_ours(f: &[u8]) -> bool {
    f.windows(11).any(|w| w == b"carlossless") && f.windows(8).any(|w| w == b"Keyboard")
}

pub fn check(f: &[u8]) -> Result<(), String> {
    if is_original(f) || is_ours(f) { Ok(()) } else { Err(WRONG.into()) }
}

pub fn ours() -> Vec<u8> {
    let mut image = vec![0u8; SIZE];
    for line in HEX.lines().filter_map(|l| l.trim().strip_prefix(':')) {
        let b: Vec<u8> = (0..line.len() / 2).map(|i| u8::from_str_radix(&line[i * 2..i * 2 + 2], 16).expect("hex")).collect();
        if b[3] == 0 {
            let at = u16::from_be_bytes([b[1], b[2]]) as usize;
            image[at..at + b[0] as usize].copy_from_slice(&b[4..4 + b[0] as usize]);
        }
    }
    image
}

fn original_file() -> Option<PathBuf> {
    config_folder().map(|f| f.join("original-firmware.bin"))
}

fn started_file() -> Option<PathBuf> {
    config_folder().map(|f| f.join("update-started"))
}

/// Whether a keyboard that was checked to be an AL66 is being written, or was when it all stopped.
pub fn started() -> bool {
    started_file().is_some_and(|f| f.exists())
}

pub fn set_started(on: bool) -> Result<(), String> {
    let f = started_file().ok_or("No folder to work in.")?;
    let done = if on { std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(f, "")) } else { std::fs::remove_file(f) };
    done.map_err(|e| e.to_string())
}

pub fn original() -> Option<Vec<u8>> {
    std::fs::read(original_file()?).ok().filter(|f| is_original(f))
}

/// Kept once and never replaced: it is the only way back.
pub fn keep_original(f: &[u8]) -> Result<(), String> {
    if original().is_some() {
        return Ok(());
    }
    let path = original_file().ok_or("No folder to keep the original firmware in.")?;
    let write = || {
        std::fs::create_dir_all(path.parent().unwrap())?;
        std::fs::write(&path, f)
    };
    write().map_err(|e| format!("The original firmware could not be kept: {e}"))?;
    if original().as_deref() == Some(f) { Ok(()) } else { Err("The original firmware could not be kept.".into()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    /// Behaves like the bootloader: erased flash, a kept reset vector, and pages in order.
    struct Pretend {
        flash: RefCell<Vec<u8>>,
        at: Cell<usize>,
        enabled: Cell<bool>,
        sends_left: Cell<usize>,
        flip: Cell<Option<usize>>,
    }

    impl Pretend {
        fn new(flash: Vec<u8>) -> Self {
            Pretend { flash: RefCell::new(flash), at: Cell::new(0), enabled: Cell::new(false), sends_left: Cell::new(usize::MAX), flip: Cell::new(None) }
        }
    }

    impl Port for Pretend {
        fn send(&self, d: &[u8]) -> Result<(), String> {
            self.sends_left.set(self.sends_left.get().checked_sub(1).ok_or(LOST)?);
            let mut flash = self.flash.borrow_mut();
            match (d[0], d[1]) {
                (5, b'E') => {
                    flash.fill(0);
                    self.enabled.set(false);
                }
                (5, b'W' | b'R') => self.at.set(0),
                (5, b'U') => self.enabled.set(true),
                (5, _) => {}
                (6, b'w') => {
                    let at = self.at.get();
                    flash[at..at + PAGE].copy_from_slice(&d[2..]);
                    if let Some(i) = self.flip.get().filter(|i| (at..at + PAGE).contains(i)) {
                        flash[i] ^= 1;
                    }
                    self.at.set(at + PAGE);
                }
                _ => panic!("unknown report"),
            }
            Ok(())
        }

        fn get(&self, d: &mut [u8]) -> Result<usize, String> {
            let at = self.at.get();
            let mut seen = self.flash.borrow().clone();
            let vector = [seen[SIZE - 4], seen[SIZE - 3]];
            if vector != [0, 0] {
                seen[1..3].copy_from_slice(&vector);
            }
            seen[SIZE - 5..SIZE - 2].fill(0);
            d[1] = b'r';
            d[2..].copy_from_slice(&seen[at..at + PAGE]);
            self.at.set(at + PAGE);
            Ok(d.len())
        }
    }

    #[test]
    fn our_firmware_is_whole() {
        let f = ours();
        assert!(plausible(&f));
        assert!(f[0xe000..].iter().all(|b| *b == 0), "in the way of the settings");
        assert!(!is_original(&f));
    }

    #[test]
    fn writes_and_enables() {
        let p = Pretend::new(vec![0xff; SIZE]);
        write(&p, &ours(), &|t| assert!((0.0..=1.0).contains(&t))).unwrap();
        assert!(p.enabled.get());
        assert_eq!(backup(&p, &|_| {}).unwrap(), ours());
    }

    #[test]
    fn a_bad_write_or_a_pulled_cable_never_enables() {
        let p = Pretend::new(vec![0xff; SIZE]);
        p.flip.set(Some(20000));
        assert!(write(&p, &ours(), &|_| {}).is_err());
        assert!(!p.enabled.get());
        p.flip.set(None);
        for n in 0..32 {
            p.sends_left.set(n);
            assert!(write(&p, &ours(), &|_| {}).is_err(), "{n}");
            assert!(n == 0 || !p.enabled.get(), "{n}");
        }
        p.sends_left.set(usize::MAX);
        write(&p, &ours(), &|_| {}).unwrap(); // and a second try mends it
        assert!(p.enabled.get());
    }

    #[test]
    fn refuses_what_is_no_firmware() {
        let p = Pretend::new(vec![0x55; SIZE]);
        for bad in [vec![], vec![0; SIZE], vec![0xff; SIZE], ours()[..SIZE - 1].to_vec()] {
            assert!(write(&p, &bad, &|_| {}).is_err());
        }
        assert!(p.flash.borrow().iter().all(|b| *b == 0x55), "erased before looking");
    }

    #[test]
    fn tells_the_original_apart() {
        let mut f = ours();
        assert!(is_ours(&f) && check(&f).is_ok() && !is_original(&f));
        let maker = f.windows(11).position(|w| w == b"carlossless").unwrap();
        f[maker] = b'k';
        assert!(check(&f).is_err());
        f[0xbb18..0xbb20].copy_from_slice(b"AL66 3.0");
        assert!(is_original(&f) && check(&f).is_ok());
        assert!(!is_original(&vec![0; SIZE]));
    }

    #[test]
    fn finds_feature_reports() {
        let d = [0x05, 1, 0xa1, 1, 0x85, 3, 0x81, 2, 0xc0, 0x06, 0, 0xff, 0xa1, 1, 0x85, 5, 0x26, 0xff, 0, 0xb1, 2, 0xb1, 2, 0x85, 6, 0xb1, 2, 0xc0];
        assert_eq!(feature_reports(&d), [5, 6]);
    }

    /// AL66_ORIGINAL=file cargo test -- --ignored original_file
    #[test]
    #[ignore = "needs a copy of the maker's firmware"]
    fn knows_the_original_file() {
        let f = std::fs::read(std::env::var("AL66_ORIGINAL").unwrap()).unwrap();
        assert!(is_original(&f));
    }

    /// Writes nothing. For a keyboard that is in update mode already.
    #[test]
    #[ignore = "needs a keyboard in update mode"]
    fn reads_a_real_keyboard() {
        let port = open_loader(&HidApi::new().unwrap()).expect("no way in");
        let there = backup(&port, &|_| {}).unwrap();
        eprintln!("ours {} original {}", is_ours(&there), is_original(&there));
        if let Ok(to) = std::env::var("AL66_SAVE") {
            std::fs::write(to, &there).unwrap();
        }
        check(&there).unwrap();
    }
}
