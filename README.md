# Keyboard

For the **Yunzii AL66 V1** only.

Custom firmware for it, and a small, fast app to set it up. The V1 has a SinoWealth 8051
chip (BYK916, an SH68F90A), which QMK can't run on, so this is a port of [SMK](https://github.com/carlossless/smk).

![Lights](docs/lights.png)

| | |
|---|---|
| ![Keys](docs/keys.png) | ![Knob](docs/knob.png) |

## What works

- Every key, Fn and the knob can be changed, with separate Windows, Mac and Fn layers
- Knob: press, double press and hold, clicks per step, faster turns
- Knob for the volume of chosen apps only, or the brightness of separate monitors (Linux with GNOME for now)
- Per-key colours, effects, and side lights that follow the keys next to them
- 8 macros, profiles, a typing test
- Cable, the 2.4G dongle and Bluetooth, battery level, and sleep on battery (any key wakes it). The status lights stay off

The app is made for Linux. It also builds for Windows, where it has only been started under Wine, and for macOS,
which nobody has tried.

## Putting it on

**Only for the AL66 V1 (USB 258a:010c). At your own risk.** Plug in the cable, start the app and press the button.
It reads what is on the keyboard first, refuses anything that is not an AL66, and keeps a copy of the maker's
firmware, which it can put back. Later versions go on from the Firmware page, and settings stay. An update that was
cut short can be finished by starting the app again.

To rescue a keyboard that no longer answers, hold Esc while plugging it in, then start the app.

Without the app: [sinowisp](https://github.com/carlossless/sinowisp) with its `yunzii-al66` profile; `firmware-new/README.md`
has the commands and what changed in each version. That way clears the settings: `tools/settings.py` saves and restores them.

## The app

    cd app
    cargo build --release
    ./target/release/keyboard

`.github/workflows/app.yml` builds it for Windows, macOS and Linux.

Downloads are under [Releases](https://github.com/scenegore/keyboard/releases). They are not signed.

- **Windows:** `Keyboard-setup.exe`; at the warning choose "More info", "Run anyway"
- **macOS:** open `Keyboard-mac.dmg` and drag the app to Applications; then "Open Anyway" under Privacy & Security in the settings
- **Debian, Ubuntu:** `sudo apt install ./Keyboard-linux.deb`
- **Fedora:** `sudo dnf install --no-gpgchecks ./Keyboard-linux.rpm`

When it starts, the app asks GitHub whether a newer version is out. It sends nothing about you or the keyboard.

On Linux, `./keyboard install` puts it in the app menu, for you only (the program goes to `~/.local/bin/al66-keyboard`).

On Linux the app asks once for permission to use the keyboard and its update mode (a udev rule).

App volume uses `pw-dump` and `wpctl` (PipeWire); monitor brightness uses `ddcutil`.

## Folders

- `app/`: the app (Rust, egui)
- `smk/`: the firmware, SMK at commit 49656b7 with the AL66 added in `smk/src/keyboards/yunzii-al66`
- `firmware-new/`: the built firmware
- `analysis/`: how the stock firmware talks to the lamps, knob and radio
- `tools/`: scripts for settings and finding lamps

## Licence

Not connected to Yunzii. GPL-2.0, like SMK. The update protocol in `app/src/flash.rs` follows sinowisp (MIT). The font in `app/assets` is under the SIL Open Font License.
