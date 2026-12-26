# Yunzii AL66 V1: open firmware and app

Custom firmware for the **Yunzii AL66 V1**, and a small, fast app to set it up. The V1 has a SinoWealth 8051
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
- Cable and the 2.4G dongle, battery level, and sleep on battery (any key wakes it). The status lights stay off

Not done yet: Bluetooth testing, flashing from the app. The app is written to
build on Windows and macOS too, but has only been tried on Linux.

## Flashing

**Only for the AL66 V1 (USB 258a:010c). At your own risk.** Save your own firmware first: it is the only way back,
and it is not included here because it belongs to the maker. The tool is [sinowisp](https://github.com/carlossless/sinowisp)
with a `yunzii-al66` device profile; the build used here had that profile added.

`firmware-new/README.md` has the commands and what changed in each version. To rescue a keyboard that no longer
answers, hold Esc while plugging it in, then flash again.

Flashing clears the stored settings. `tools/settings.py save FILE` before and `restore FILE` after keep them.

## The app

    cd app
    cargo build --release
    ./target/release/keyboard

On Linux the app needs permission to talk to the keyboard. In `/etc/udev/rules.d/70-al66-keyboard.rules`:

    KERNEL=="hidraw*", ATTRS{idVendor}=="258a", ATTRS{idProduct}=="010c", TAG+="uaccess"

App volume uses `pw-dump` and `wpctl` (PipeWire); monitor brightness uses `ddcutil`.

## Folders

- `app/`: the app (Rust, egui)
- `smk/`: the firmware, SMK at commit 49656b7 with the AL66 added in `smk/src/keyboards/yunzii-al66`
- `firmware-new/`: the built firmware
- `analysis/`: how the stock firmware talks to the lamps, knob and radio
- `tools/`: scripts for settings and finding lamps

## Licence

GPL-2.0, like SMK. The font in `app/assets` is under the SIL Open Font License.
