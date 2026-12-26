# AL66 V1 custom firmware (SMK)

- `al66-smk-wired-v1.hex`: lights off. Flashed 2026-12-26; keys, knob and rescue mode confirmed on the keyboard.
- `al66-smk-wired-v2.hex`: named "Keyboard", key backlight added, status lights stay dark. Flashed 2026-12-26; colours, effects, saving and typing confirmed on the keyboard.
- `al66-smk-v3.hex`: adds the 2.4G dongle and Bluetooth; lights go out after 2 idle minutes on battery. Flashed 2026-12-26; dongle typing, knob and cable confirmed. Known: first letter lost after about a minute idle on 2.4G. Bluetooth untested then.
- `al66-smk-v4.hex`: flicker fixes, radio wake-up before the first key, releases repeated, USB settings link. Flashed 2026-12-26; wake-up fix confirmed by measurement. Radio status/battery not read yet.
- `al66-smk-v5.hex`: keys, knob, per-key colours, macros and lights editable from the app (`../app`), stored at 0xE000-0xE5FF. **Do not use**: flashed 2026-12-26, misreads about a third of USB control transfers, and the main keyboard interface may not load when plugged in. Suspect: variables at RAM 0xA00-0xA43.
- `al66-smk-v6.hex`: v5 with all variables below 0x944, and radio messages other than key acknowledgements kept for reading. Flashed 2026-12-26: misreads gone, but now and then a USB control transfer gets no answer (5 s timeout). Probably older than v5.
- `al66-smk-v7.hex`: v6 with three USB fixes that `../tools/usb_fixes.py` can switch on and off to compare, and recovery from hangs. Flashed 2026-12-26: clearing OVERIF cures the lost answers (7132 of 7132 with it and recovery on), but v7 starts with it off.
- `al66-smk-v8.hex`: v7 with those fixes on from the start. Flashed 2026-12-26; the app saved, reconnected and read back correctly.
- `al66-smk-v9.hex`: Caps Lock by default, knob double press, hold, clicks per step and fast turns, side lights (once `../tools/settings.py finder` has located them). Needed by the redesigned app. Flashing clears stored settings: `../tools/settings.py save` first, `restore` after. Flashed 2026-12-26.
- `al66-smk-v10.hex`: side lights follow the keys next to them, or have their own colour, or are off. Flashed 2026-12-26, settings restored.
- `al66-smk-v11.hex`: tells the app where the knob is, so the app's knob turns along. Flashed 2026-12-26, settings restored.
- `al66-smk-v12.hex`: battery level, and sleep on battery after 5 idle minutes (0-60 in the app); any key wakes it. Never sleeps on the cable. Flashed 2026-12-26: battery level read, slept twice on 2.4G and woke without losing the first letter; the same over Bluetooth (slot 1), where keys and knob work. Previous.
- `al66-smk-v13.hex`: Two Bluetooth names, "Keyboard 5.0" (low energy) and "Keyboard 3.0" (classic). The one inside the app (`../app/firmware/al66.hex`), put on with the app on 2026-12-26; settings came back unchanged. The names often did not reach the radio.
- `al66-smk-v14.hex`: **Current.** Says each Bluetooth name until the radio confirms it, at start-up and before pairing. Flashed 2026-12-26: the radio confirmed both, and this computer heard "Keyboard 5.0" and "Keyboard 3.0" when pairing; settings unchanged.

Run from this folder (needs sudo):

    Flash:    sudo ../firmware-backup/sinowisp write -d yunzii-al66 al66-smk-v14.hex
    Restore:  sudo ../firmware-backup/sinowisp write -d yunzii-al66 --format bin ../firmware-backup/al66-v1-restore.bin
    Rescue:   hold Esc while plugging in, then run either command.

Backlight (hold Fn): Space on/off, `\` next effect, Enter colour, Up/Down brightness,
Left/Right speed, T colour test (number row red, Q row green, A row blue, Z row white, bottom row off).

Wireless: the mode switch picks cable, 2.4G or Bluetooth. Fn+R held 3 s pairs the dongle.
Fn+Q/W/E: Bluetooth 1/2/3, held 3 s to pair. USB stays alive in every mode, so flashing always works.
