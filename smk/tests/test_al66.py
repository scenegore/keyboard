"""Yunzii AL66 V1 board tests, on the patched uCsim.

Every key is pressed in simulation and compared with the key table inside a dump of the
stock firmware, so the expectations do not come from this port's own layout.c.

The key matrix is modelled in tools/ucsim/sh68f90.cc (env AL66_BOARD).
Needs SMK_UCSIM, SMK_FIRMWARE (yunzii-al66 build) and AL66_STOCK (64 KB stock dump).
"""
import os
import re
import time
import unittest
from pathlib import Path

from devices import UcsimSession, P1, P2, P3, P5, P7
from sim import load_symbols

P0 = 0x80
SETUPIF, OEP0IF = 0x10, 0x10  # USBIF1, USBIF2
os.environ["AL66_BOARD"] = "1"
STOCK = open(os.environ["AL66_STOCK"], "rb").read()
WIN, MAC, WIN_FN = 0xbc00, 0xbe00, 0xc400
ESC, FN, KNOB = (0, 1), (9, 5), (15, 1)


def stock_code(table, col, row):
    o = table + col * 24 + row * 4
    if (table, col, row) == (WIN, 0, 3):
        return stock_code(MAC, col, row)  # the owner had End here, and wants Caps Lock back
    return STOCK[o:o + 4]


# the board's real keys: the owner's saved table only lists keys that exist
KEYS = [(c, r) for c in range(17) for r in range(6) if any(stock_code(WIN, c, r))]


class Al66(UcsimSession):
    def __init__(self):
        super().__init__()
        self.sym = load_symbols(Path(self.firmware).with_suffix(".map"))
        self.pressed = set()

    def a(self, n):
        return self.sym[n]

    def boot(self, mac=False, until="kb_update_switches"):
        self.cmd("reset")
        self.press()
        self.cmd("set mem xram 0x1f3e 0")
        self.os_switch(mac)
        self.set_pin(P5, 0xff)
        self.cmd("set mem rom 0x%x 0x22" % self.a("delay_us"))
        self.cmd("set mem rom 0x%x 0x22" % self.a("delay_ms"))
        self.brk(self.a("isp_jump"))
        self.brk(self.a(until))
        at = self.stopped_at(self.run())
        self.cmd("delete")
        if at == self.a(until):
            self.cmd("set mem xram 0x%x 0x02" % self.a("usb_device_state"))
            self.cmd("set mem xram 0x%x 0x00" % self.a("interface0_protocol"))
            self.set_sfr(P0, 0xc4)  # mode switch on the cable, radio's wake line idle
        return at

    def os_switch(self, mac):
        self.set_pin(P7, 0xef if mac else 0xff)

    def press(self):
        masks = [sum(1 << r for c, r in self.pressed if c == col) for col in range(17)]
        self.cmd("set mem xram 0x1f20 " + " ".join("0x%02x" % m for m in masks))

    def faults(self):
        return self.get_xram(0x1f3e)[0]

    def sweeps(self, n=3):
        """n whole matrix sweeps, each followed by a stretch of main loop"""
        self.press()
        self.cmd("break 0x%x %d" % (self.a("user_matrix_scan_post"), n))  # stops at the nth hit
        self.run()
        self.cmd("delete")

    def reports(self, ep):
        time.sleep(0.01)
        return [[int(x, 16) for x in m.split()] for m in
                re.findall(r"\[SIE\] EP%d IN \d+ bytes:((?: [0-9a-f]{2})*)" % ep, self.stderr_text())]


def expected(code):
    """stock 4-byte entry -> (endpoint, press report)"""
    kind, mods, _, usage = code
    if kind == 0:
        return 1, [mods, 0, usage, 0, 0, 0, 0, 0]
    return None, None


class Base(unittest.TestCase):
    mac = False

    def setUp(self):
        self.kb = Al66()
        self.addCleanup(self.kb.close)
        self.assertEqual(self.kb.boot(self.mac), self.kb.a("kb_update_switches"))
        self.kb.sweeps(1)

    def tap(self, *keys, ep=1):
        n = len(self.kb.reports(ep))
        self.kb.pressed |= set(keys)
        self.kb.sweeps()
        down = self.kb.reports(ep)[n:]
        self.kb.pressed -= set(keys)
        self.kb.sweeps()
        return down, self.kb.reports(ep)[n + len(down):]

    def ask(self, seq, cmd, *args):
        """one request and its reply, the way a computer sends them"""
        kb, body = self.kb, [8, seq, cmd, *args] + [0] * (5 - len(args))
        def ep0(data, flag, reg):
            kb.cmd("set mem xram 0x1100 " + " ".join("0x%02x" % x for x in data))
            kb.set_sfr(0x9e, len(data))
            kb.set_sfr(reg, flag)
            kb.sweeps(2)
        ep0([0x21, 9, 8, 3, 1, 0, 8, 0], SETUPIF, 0x92)
        ep0(body, OEP0IF, 0x93)
        n = len(kb.stderr_text())
        ep0([0xa1, 1, 9, 3, 1, 0, 32, 0], SETUPIF, 0x92)
        kb.sweeps(8)  # four packets
        time.sleep(0.02)
        got = [int(x, 16) for m in re.findall(r"\[SIE\] EP0 IN\[\d+\] \d+ bytes:((?: [0-9a-f]{2})*)", kb.stderr_text()[n:]) for x in m.split()]
        self.assertEqual(len(got), 32, got)
        self.assertEqual(got[:3], [9, seq, cmd])
        return got[3], got[4:]

    def check_table(self, table, keys):
        for c, r in keys:
            ep, want = expected(stock_code(table, c, r))
            if ep is None:
                continue
            with self.subTest(col=c, row=r):
                down, up = self.tap((c, r))
                self.assertEqual(down, [want])
                self.assertEqual(up, [[0] * 8])
        self.assertEqual(self.kb.faults(), 0, "more than one column was low")


class TestKeysWin(Base):
    def test_there_are_66_keys_and_a_knob(self):
        self.assertEqual(len(KEYS), 67)
        self.assertIn(KNOB, KEYS)

    def quarter(self, n):
        self.check_table(WIN, KEYS[n::4])

    def test_quarter_1(self):
        self.quarter(0)

    def test_quarter_2(self):
        self.quarter(1)

    def test_quarter_3(self):
        self.quarter(2)

    def test_quarter_4(self):
        self.quarter(3)


class TestKeysMac(Base):
    mac = True

    def test_mac_table(self):
        self.check_table(MAC, [k for k in KEYS if k[0] < 3 or k == (8, 5)])


class TestFn(Base):
    def test_fn_layer(self):
        self.kb.pressed.add(FN)
        self.kb.sweeps()
        keys = [k for k in KEYS if stock_code(WIN_FN, *k)[0] == 0 and any(stock_code(WIN_FN, *k))]
        self.assertGreater(len(keys), 12)
        self.check_table(WIN_FN, keys)


class TestKnob(Base):
    def turn(self, *phases):
        for a, b in phases:
            self.kb.set_sfr(P0, 0xc4 | a << 4 | b << 3)
            self.kb.sweeps(2)

    def test_volume_and_mute(self):
        # stock: bit0 = P0.4, bit1 = P0.3; histories 07/38 are up, 0B/34 are down
        n = len(self.kb.reports(2))
        self.turn((1, 0), (1, 1))
        up = self.kb.reports(2)[n:]
        self.assertEqual(up, [[2, 0xe9, 0], [2, 0, 0]])
        n = len(self.kb.reports(2))
        self.turn((1, 0), (0, 0))
        self.assertEqual(self.kb.reports(2)[n:], [[2, 0xea, 0], [2, 0, 0]])
        n = len(self.kb.reports(2))
        self.turn((1, 0), (0, 0))   # bounce: leaves rest and falls back
        self.assertEqual(self.kb.reports(2)[n:], [])
        self.assertEqual(self.tap(KNOB, ep=2), ([[2, 0xe2, 0]], [[2, 0, 0]]))


class TestOsSwitch(Base):
    def test_switch_changes_layer_while_running(self):
        self.assertEqual(self.tap((1, 5))[0], [[0x08, 0, 0, 0, 0, 0, 0, 0]])
        self.kb.os_switch(mac=True)
        self.kb.sweeps(40)
        self.assertEqual(self.tap((1, 5))[0], [[0x04, 0, 0, 0, 0, 0, 0, 0]])


class TestSafety(unittest.TestCase):
    def setUp(self):
        self.kb = Al66()
        self.addCleanup(self.kb.close)

    def test_esc_at_power_on_reaches_the_stock_bootloader(self):
        self.kb.pressed.add(ESC)
        self.assertEqual(self.kb.boot(), self.kb.a("isp_jump"))
        self.assertEqual(self.kb.get_sfr(0xa9) & 0x80, 0, "must run before USB is up")
        self.kb.brk(0xff00)
        self.assertEqual(self.kb.stopped_at(self.kb.run()), 0xff00)
        self.assertEqual((self.kb.get_sfr(0xe0), self.kb.get_sfr(0xf0)), (0x5a, 0xa5))

    def test_other_keys_do_not(self):
        self.kb.pressed |= set(KEYS) - {ESC}
        self.assertEqual(self.kb.boot(), self.kb.a("kb_update_switches"))

    def test_usb_isp_request_reaches_the_stock_bootloader(self):
        self.assertEqual(self.kb.boot(), self.kb.a("kb_update_switches"))
        # SET_REPORT(feature 5), then its 05 75 data stage: what sinowisp sends to a running board
        for buf, flag in (([0x21, 9, 5, 3, 1, 0, 6, 0], 0x40), ([5, 0x75, 0, 0, 0, 0, 0, 0], None)):
            self.kb.cmd("set mem xram 0x1100 " + " ".join("0x%02x" % b for b in buf))
            if flag is None:
                self.kb.set_sfr(0x9e, 6)
                self.kb.set_sfr(0x93, OEP0IF)
            else:
                self.kb.set_sfr(0x92, SETUPIF)
            self.kb.brk(self.kb.a("usb_task"))
            self.kb.brk(self.kb.a("isp_jump"))
            for _ in range(3):
                at = self.kb.stopped_at(self.kb.run())
                if at == self.kb.a("isp_jump"):
                    break
            self.kb.cmd("delete")
        self.assertEqual(at, self.kb.a("isp_jump"))

    def test_leds_dark_and_pins_as_stock(self):
        self.kb.boot()
        want = {0xe1: 0x24, 0xe2: 0x3f, 0xe3: 0x3f, 0xe4: 0x3f, 0xe5: 0x6d, 0xe6: 0x87, 0xe7: 0xff, 0xd1: 0x40}
        self.assertEqual({k: self.kb.get_sfr(k) for k in want}, want)
        self.assertEqual([self.kb.get_sfr(p) for p in (P1, P2, P3)], [0, 0, 0])
        self.assertEqual(self.kb.get_sfr(P0) & 0x24, 0x04)



# the 18 PWM lines in (row, channel) order, with the offset the stock firmware adds to each duty
LINES = [("21", 0xb5), ("20", 0xb4), ("22", 0xb6), ("24", 0xb8), ("23", 0xb7), ("25", 0xb9),
         ("11", 0xbb), ("10", 0xba), ("12", 0xbc), ("14", 0xbe), ("13", 0xbd), ("15", 0xbf),
         ("04", 0xc1), ("03", 0xc0), ("05", 0xc2), ("01", 0xc4), ("00", 0xc3), ("02", 0xc5)]
COL_PINS = [(0xc0, b) for b in range(8)] + [(0x88, b) for b in (0, 1, 2, 7)] + \
           [(0xb0, b) for b in (0, 2, 3, 5, 6)]
KEY_CELLS = {k for k in KEYS if k != KNOB}
PWM_CON = [0xff80 + i for i in range(18)]
DARK = (0, 0, 0)


# four lamps along each side of the case, found by eye on the board
SIDE_CELLS = {(c, 0) for c in (0, 1, 2, 3, 12, 13, 14, 15)}


class TestLights(Base):
    def cons(self):
        return [self.kb.get_xram(a)[0] for a in PWM_CON]

    def frame(self):
        """{(col, row): (r, g, b)} as the PWM and port registers really have it"""
        kb, out = self.kb, {}
        kb.sweeps(70)  # long enough to redraw all the lamps
        kb.brk(kb.a("indicators_post_update"))
        for _ in range(17):
            kb.run()
            low = [i for i, (p, b) in enumerate(COL_PINS) if not kb.get_sfr(p) >> b & 1]
            self.assertEqual(len(low), 1, "exactly one column lit")
            los, his = kb.get_xram(0xffd0, 18), kb.get_xram(0xffe8, 18)
            level = []
            for name, base in LINES:
                i = int(name[0]) * 6 + int(name[1])
                duty = his[i] << 8 | los[i]
                self.assertTrue(base <= duty < 1200, duty)
                self.assertEqual((duty - base) % 4, 0)
                level.append((duty - base) // 4)
            for r in range(6):
                out[low[0], r] = tuple(level[r * 3:r * 3 + 3])
        kb.cmd("delete")
        self.assertEqual(len(out), 17 * 6)
        self.assertEqual({k for k, v in out.items() if v != DARK} - KEY_CELLS - SIDE_CELLS, set(), "status light lit")
        return out

    def key(self, name):
        """tap Fn + a key that must not type anything"""
        self.kb.pressed.add(FN)
        self.kb.sweeps()
        n = len(self.kb.reports(1))
        self.kb.pressed.add(name)
        self.kb.sweeps()
        self.kb.pressed.discard(name)
        self.kb.sweeps()
        self.kb.pressed.discard(FN)
        self.kb.sweeps()
        self.assertEqual([r for r in self.kb.reports(1)[n:] if any(r)], [], "a lighting key typed something")

    def test_default_is_white_under_every_key_only(self):
        f = self.frame()
        self.assertEqual({k for k, v in f.items() if v != DARK}, KEY_CELLS | SIDE_CELLS)
        self.assertEqual({f[k] for k in KEY_CELLS | SIDE_CELLS}, {(70, 70, 70)})

    def test_pwm_is_on_for_lamps_and_off_for_the_key_scan(self):
        self.kb.brk(self.kb.a("indicators_pre_update"))
        self.kb.run()
        self.assertEqual([c & 0xdf for i, c in enumerate(self.cons()) if i % 6 == 0], [0x89] * 3)
        self.assertEqual({c for i, c in enumerate(self.cons()) if i % 6}, {0x08})
        self.kb.cmd("delete")
        self.kb.brk(self.kb.a("user_matrix_scan_pre"))
        self.kb.run()
        self.assertEqual(self.cons(), [0] * 18)
        self.kb.cmd("delete")

    def test_columns_end_with_a_whole_pulse(self):
        kb = self.kb
        kb.sweeps(20)
        self.assertEqual(kb.get_xram(kb.a("kb_pwm_misses")), [0])
        kb.brk(kb.a("indicators_pre_update"))
        kb.run()
        kb.cmd("delete")
        kb.set_sfr(0xa8, 0)  # interrupts off: only the wait for the pulse can take this long
        kb.brk(kb.a("indicators_update_step"))
        kb.run()
        self.assertEqual(self.cons(), [0] * 18)

    def test_colour_test_pattern(self):
        self.key(TEST)
        f = self.frame()
        want = {1: (120, 0, 0), 2: (0, 120, 0), 3: (0, 0, 120), 4: (70, 70, 70), 5: DARK}
        self.assertEqual({k: f[k] for k in KEY_CELLS}, {k: want[k[1]] for k in KEY_CELLS})

    def test_off(self):
        self.key(SPACE)
        self.assertEqual(set(self.frame().values()), {DARK})

    def test_off_then_on(self):
        self.key(SPACE)
        self.key(SPACE)
        self.assertEqual({k for k, v in self.frame().items() if v != DARK}, KEY_CELLS | SIDE_CELLS)

    def test_colour_key_saves_only_to_the_settings_sector(self):
        kb = self.kb
        kb.pressed.add(FN)
        kb.sweeps()
        kb.brk(kb.a("flash_erase"))
        kb.pressed.add(ENTER)
        kb.press()
        self.assertEqual(kb.stopped_at(kb.run()), kb.a("flash_erase"))
        self.assertEqual(self.cons(), [0] * 18, "lamps must be off while the CPU stalls")
        self.assertEqual([kb.get_sfr(p) & m for p, m in ((0xc0, 0xff), (0x88, 0x87), (0xb0, 0x6d))], [0xff, 0x87, 0x6d])
        kb.cmd("delete")
        kb.brk(kb.a("settings_save_post"))
        kb.run()
        kb.cmd("delete")
        got = [int(x, 16) for x in re.findall(r"\b[0-9a-f]{2}\b", kb.cmd("dump rom 0xec00 0xec07").split("0x00ec00", 1)[-1])][:8]
        self.assertEqual(got[:2], [0x5a, 0xa5])
        f = self.frame()
        self.assertEqual({f[k] for k in KEY_CELLS}, {(69, 0, 0)}, "first colour: wheel stop 0 at the default level")


TEST, SPACE, ENTER = None, None, (13, 3)  # T and Space are filled in from the stock key table
for _k in KEYS:
    if tuple(stock_code(WIN, *_k)) == (0, 0, 0, 0x17):
        TEST = _k
    if tuple(stock_code(WIN, *_k)) == (0, 0, 0, 0x2c):
        SPACE = _k


def STOP_AT(kb):
    """where the firmware stops the clock: ORL PCON,#02"""
    code = open(kb.firmware).read().split()
    image = {}
    for line in code:
        b = bytes.fromhex(line[1:])
        if b[3] == 0:
            image.update({(b[1] << 8 | b[2]) + i: x for i, x in enumerate(b[4:-1])})
    at = [a for a in image if [image.get(a + i) for i in range(3)] == [0x43, 0x87, 0x02]]
    assert len(at) == 1, at
    return at[0]


def packet(*body, size):
    body = [1, *body]
    body += [0] * (size - 1 - len(body))
    return body + [(0x55 - sum(body)) & 0xff]


def status(link, state, locks=0, batt=0x2cb + 110):
    f = [2, 6, 0, locks, link, state, batt & 0xff, batt >> 8, 0]
    return f + [(0x55 - sum(f)) & 0xff]


def confirm(which):
    f = [2, 9, 0, which, 0]
    return f + [(0x55 - sum(f)) & 0xff]


NAMES = [packet(9, 0, 12, *b"Keyboard 5.0", size=32), packet(9, 1, 12, *b"Keyboard 3.0", size=32)]


class TestStore(Base):
    """the settings app's side: what it writes is what the keyboard then does, also after a power cut"""
    READ, WRITE, SAVE, DEFAULTS, LIGHT = 2, 3, 4, 5, 6

    def put(self, offset, *data):
        for i in range(0, len(data), 2):
            two = data[i:i + 2]
            self.assertEqual(self.ask(1 + i, self.WRITE, (offset + i) & 0xff, (offset + i) >> 8, len(two), *two)[0], 0)

    def get(self, offset):
        ok, data = self.ask(99, self.READ, offset & 0xff, offset >> 8)
        self.assertEqual(ok, 0)
        return data[:24]

    @staticmethod
    def key_at(layer, key):
        return (layer * 6 * 17 + key[1] * 17 + key[0]) * 2

    def test_reads_the_layout_it_types(self):
        at = self.key_at(0, (0, 2))  # Tab, Q, W ...
        row = self.get(at)
        self.assertEqual(row[::2], [stock_code(WIN, c, 2)[3] for c in range(12)])
        self.assertEqual(self.ask(1, self.READ, 1238 & 0xff, 1238 >> 8)[0], 1)
        self.assertEqual(self.ask(2, self.WRITE, 1237 & 0xff, 1237 >> 8, 2, 0, 0)[0], 1, "past the end")

    def test_a_remap_works_at_once_and_survives_a_power_cut(self):
        self.put(self.key_at(0, TEST), 0x04, 0)
        self.assertEqual(self.tap(TEST), ([[0, 0, 4, 0, 0, 0, 0, 0]], [[0] * 8]))
        kb = self.kb
        before = kb.cmd("dump rom 0x0000 0xdfff") + kb.cmd("dump rom 0xe600 0xebff") + kb.cmd("dump rom 0xee00 0xffff")
        self.assertEqual(self.ask(50, self.SAVE)[0], 0)
        after = kb.cmd("dump rom 0x0000 0xdfff") + kb.cmd("dump rom 0xe600 0xebff") + kb.cmd("dump rom 0xee00 0xffff")
        self.assertEqual(before, after, "saving touched flash outside its own sectors")
        self.assertEqual(kb.boot(), kb.a("kb_update_switches"))
        kb.sweeps(1)
        self.assertEqual(self.tap(TEST), ([[0, 0, 4, 0, 0, 0, 0, 0]], [[0] * 8]))
        self.assertEqual(self.ask(51, self.DEFAULTS)[0], 0)
        self.assertEqual(self.tap(TEST)[0], [[0, 0, 0x17, 0, 0, 0, 0, 0]])

    def test_a_damaged_record_falls_back_to_the_defaults(self):
        self.put(self.key_at(0, TEST), 0x04, 0)
        self.ask(50, self.SAVE)
        self.kb.cmd("set mem rom 0xe100 0x5a")
        self.kb.boot()
        self.kb.sweeps(1)
        self.assertEqual(self.tap(TEST)[0], [[0, 0, 0x17, 0, 0, 0, 0, 0]])

    def test_macro(self):
        self.put(930, 0x02, 0x0b, 0, 0x0c, 0, 0)  # "Hi"
        self.put(self.key_at(0, TEST), 0x4c, 0x7e)
        n = len(self.kb.reports(1))
        self.kb.pressed.add(TEST)
        self.kb.sweeps(60)
        self.kb.pressed.clear()
        self.kb.sweeps(5)
        self.assertEqual(self.kb.reports(1)[n:], [[2, 0, 0x0b, 0, 0, 0, 0, 0], [0] * 8, [0, 0, 0x0c, 0, 0, 0, 0, 0], [0] * 8])

    def test_knob_can_be_any_key(self):
        self.put(612, 0x52, 0)
        n = len(self.kb.reports(1))
        for a, b in ((1, 0), (1, 1)):
            self.kb.set_sfr(P0, 0xc4 | a << 4 | b << 3)
            self.kb.sweeps(2)
        self.assertEqual(self.kb.reports(1)[n:], [[0, 0, 0x52, 0, 0, 0, 0, 0], [0] * 8])


class TestKnobPress(Base):
    """double press, hold and turning speed"""
    PRESS = (15, 1)
    put, WRITE = TestStore.put, 3

    def later(self, ms):
        kb, t = self.kb, self.kb.a("systick_ticks")
        v = int.from_bytes(bytes(kb.get_xram(t, 2)), "little") + ms * 12 // 5 & 0xffff
        kb.cmd("set mem xram 0x%x 0x%x 0x%x" % (t, v & 255, v >> 8))
        kb.sweeps(3)

    def press(self, down):
        (self.kb.pressed.add if down else self.kb.pressed.discard)(self.PRESS)
        self.kb.sweeps(4)

    def sent(self):
        """keys that went down since the last call"""
        all_ = [r[2] for r in self.kb.reports(1) if r[2]]
        new, self.seen = all_[getattr(self, "seen", 0):], len(all_)
        return new

    def setup_knob(self):
        self.put((1 * 17 + 15) * 2, 0x04, 0)  # single: A
        self.put(1192, 0x05, 0)               # double: B
        self.put(1198, 0x06, 0)               # hold: C
        self.sent()

    def test_single_double_and_hold(self):
        self.setup_knob()
        self.press(True); self.press(False)
        self.assertEqual(self.sent(), [], "a second press may follow")
        self.later(300)
        self.assertEqual(self.sent(), [4])
        self.press(True); self.press(False); self.press(True)
        self.assertEqual(self.sent(), [5])
        self.press(False); self.later(600)
        self.assertEqual(self.sent(), [])
        self.press(True); self.later(450)
        self.assertEqual(self.sent(), [6])
        self.press(False); self.later(600)
        self.assertEqual(self.sent(), [])

    def test_clicks_per_step_and_boost(self):
        self.put(612, 0x07, 0, 0x08, 0)
        self.put(1204, 2, 1)
        self.sent()
        for i in range(4):
            self.later(100)
            self.click()
        self.assertEqual(self.sent(), [7, 7])
        self.put(1204, 1, 3)
        self.later(100)
        self.click()
        self.assertEqual(self.sent(), [7])
        self.click()
        self.assertEqual(self.sent(), [7, 7, 7])

    def test_the_app_can_follow_the_knob(self):
        look = lambda n: self.ask(n, 1)[1][15:17]
        start = look(1)[0]
        self.click(); self.click()
        self.assertEqual(look(2), [start + 2 & 255, 0])
        self.press(True)
        self.assertEqual(look(3), [start + 2 & 255, 1])
        self.press(False)
        self.assertEqual(look(4), [start + 2 & 255, 0])

    def click(self):
        self.level = not getattr(self, "level", False)
        for a, b in ((1, 0), (1, 1)) if self.level else ((0, 1), (0, 0)):
            self.kb.set_sfr(P0, 0xc4 | a << 4 | b << 3)
            self.kb.sweeps(2)


class TestUsbHang(Base):
    def hang(self, recovers):
        kb = self.kb
        kb.set_sfr(0x97, kb.get_sfr(0x97) & ~1)          # EP0 closed, its event lost
        kb.set_sfr(0x92, kb.get_sfr(0x92) | 0x60)        # and a SETUP kept back
        for _ in range(4):                               # 200 ms, without simulating each
            kb.sweeps(3)
            t = kb.a("systick_ticks")
            v = int.from_bytes(bytes(kb.get_xram(t, 2)), "little") + 200 & 0xffff
            kb.cmd("set mem xram 0x%x 0x%x 0x%x" % (t, v & 255, v >> 8))
        kb.sweeps(3)
        self.assertEqual(bool(kb.get_sfr(0x97) & 1), recovers)
        self.assertEqual(bool(kb.get_sfr(0x92) & 0x60), not recovers)

    def test_a_hung_endpoint_is_opened_again(self):
        self.ask(1, 0x74, 4)
        self.hang(True)
        ok, d = self.ask(2, 0x74, 0xff)
        self.assertEqual((ok, d[0], d[1] & 0x60, d[3] & 1, d[5]), (0, 1, 0x60, 0, 4))


class TestStoreLights(TestStore):
    test_reads_the_layout_it_types = test_a_remap_works_at_once_and_survives_a_power_cut = None
    test_a_damaged_record_falls_back_to_the_defaults = test_macro = test_knob_can_be_any_key = None
    STATUS = (6, 5)

    def cell(self, *cells):
        """the lamps' levels, read when their columns come round"""
        kb, out = self.kb, {}
        kb.sweeps(50)
        kb.brk(kb.a("indicators_post_update"))
        for _ in range(17):
            kb.run()
            for c, r in cells:
                p, b = COL_PINS[c]
                if not kb.get_sfr(p) >> b & 1:
                    los, his = kb.get_xram(0xffd0, 18), kb.get_xram(0xffe8, 18)
                    v = []
                    for name, base in LINES[r * 3:r * 3 + 3]:
                        i = int(name[0]) * 6 + int(name[1])
                        v.append(((his[i] << 8 | los[i]) - base) // 4)
                    out[c, r] = tuple(v)
        kb.cmd("delete")
        return [out[k] for k in cells]

    def test_own_colour_per_key_colour_and_status_light(self):
        self.put(1186, 255, 128, 0)
        self.assertEqual(self.ask(60, self.LIGHT, 3, 4, 1, 9)[0], 0)
        self.assertEqual(self.cell(TEST, self.STATUS), [(249, 125, 0), DARK])
        self.put(624 + (TEST[1] * 17 + TEST[0]) * 3, 0, 0, 255)
        self.put(1189, 1)
        self.ask(61, self.LIGHT, 5, 4, 1, 0)
        self.assertEqual(self.cell(TEST, ESC, self.STATUS), [(0, 0, 249), (249, 249, 249), (30, 30, 30)])


class TestSideLights(TestStoreLights):
    test_own_colour_per_key_colour_and_status_light = None
    LEFT, RIGHT, OTHER = (0, 0), (13, 0), (16, 0)  # the first is next to Esc, the second to PgUp

    def test_follow_own_and_off(self):
        """red and green are swapped in the sides' wiring"""
        self.put(1186, 255, 128, 0)
        self.ask(60, self.LIGHT, 3, 4, 1, 9)
        self.assertEqual(self.cell(TEST, self.LEFT, self.RIGHT, self.OTHER), [(249, 125, 0), (125, 249, 0), (125, 249, 0), DARK])
        self.put(1232, 2, 255, 0, 0)
        self.assertEqual(self.cell(TEST, self.LEFT), [(249, 125, 0), (0, 249, 0)])
        self.put(1232, 0)
        self.assertEqual(self.cell(TEST, self.LEFT, self.RIGHT), [(249, 125, 0), DARK, DARK])

    def test_per_key_colours_reach_the_sides_and_the_finder_is_raw(self):
        self.put(624 + (3 * 17 + 15) * 3, 255, 0, 0)  # PgUp
        self.ask(60, self.LIGHT, 5, 4, 1, 0)
        self.assertEqual(self.cell(self.LEFT, self.RIGHT), [(249, 249, 249), (0, 249, 0)])
        self.put(624 + 13 * 3, 0, 0, 255)
        self.ask(61, 0x75, 1)
        self.assertEqual(self.cell(TEST, self.RIGHT, self.OTHER), [DARK, (0, 0, 127), (127, 127, 127)])


class TestIdle(Base):
    """the lights go out on battery only, all at once, and a key brings them back"""

    def cable(self, on):
        p4 = self.kb.get_sfr(0xb0)
        self.kb.set_sfr(0xb0, p4 | 0x10 if on else p4 & 0xef)

    def wait(self):
        kb, at = self.kb, self.kb.a("systick_ticks")
        for _ in range(7):
            lo, hi = kb.get_xram(at, 2)
            t = ((hi << 8 | lo) + 20 * 2400) & 0xffff
            kb.cmd("set mem xram 0x%x 0x%02x 0x%02x" % (at, t & 0xff, t >> 8))
            kb.sweeps(30)

    def lit(self):
        self.kb.brk(self.kb.a("indicators_pre_update"))
        self.kb.run()
        self.kb.cmd("delete")
        return {self.kb.get_xram(a)[0] & 0xdf for a in (0xff80, 0xff86, 0xff8c)}

    def test_dark_on_battery_until_a_key(self):
        self.cable(False)
        self.kb.sweeps(80)
        self.assertEqual(self.lit(), {0x89})
        self.wait()
        self.assertEqual(self.lit(), {0})
        self.tap(TEST)
        self.assertEqual(self.lit(), {0x89})

    def test_stays_lit_on_the_cable_although_its_sense_line_flickers(self):
        self.cable(True)
        self.kb.sweeps(80)
        self.wait()
        self.assertEqual(self.lit(), {0x89})
        for _ in range(5):
            self.cable(False)
            self.kb.sweeps(12)  # one or two samples
            self.assertEqual(self.lit(), {0x89})
            self.assertEqual(self.kb.get_sfr(0xf8) & 0x40, 0, "charger control moved")
            self.cable(True)
            self.kb.sweeps(12)
        self.assertGreater(self.kb.get_xram(self.kb.a("kb_cable_flickers"))[0], 2)


class Radio(Base):
    """The other end of the serial line is this class: it checks what the radio would be sent, and answers."""

    USB, G24, BT = 0xc4, 0x84, 0x44
    CONFIRM = True
    CONNECTED = 3

    def line(self):
        time.sleep(0.02)
        return [int(x, 16) for x in re.findall(r"\[UART\] ([0-9a-f]{2})", self.kb.stderr_text())]

    def sent(self):
        """everything but the questions for the status, which come by the clock"""
        got = self.sent_all()
        return [p for p in got if p[1] != 6]

    def sent_all(self):
        b = self.line()
        new = [x for i, x in enumerate(b) if i >= self.mark and i not in self.ours]
        self.mark = len(b)
        sizes, out = {1: 6, 2: 30, 3: 13, 6: 6, 9: 32, 0x0b: 6, 0x0c: 6, 0x0d: 6, 0x0e: 6}, []
        while new:
            self.assertEqual(new[0], 1)
            n = sizes[new[1]]
            self.assertEqual(sum(new[:n]) & 0xff, 0x55, "checksum")
            out.append(new[:n])
            new = new[n:]
        return out

    def setUp(self):
        super().setUp()
        self.mark, self.ours = 0, set()
        self.ready(True)
        self.skip(250)  # its start-up wait
        self.kb.sweeps(4)
        if self.CONFIRM:
            self.answer(confirm(0))
            self.answer(confirm(1))

    def ready(self, on):
        p4 = self.kb.get_sfr(0xb0)  # P4.7, an input the firmware's column writes leave alone
        self.kb.set_sfr(0xb0, p4 | 0x80 if on else p4 & 0x7f)

    def skip(self, ms):
        """let that much time pass on the firmware's clock without simulating it"""
        at = self.kb.a("systick_ticks")
        lo, hi = self.kb.get_xram(at, 2)
        t = ((hi << 8 | lo) + ms * 12 // 5) & 0xffff
        self.kb.cmd("set mem xram 0x%x 0x%02x 0x%02x" % (at, t & 0xff, t >> 8))
        self.kb.sweeps(2)

    def go(self, switch):
        self.kb.set_sfr(P0, switch)
        self.kb.sweeps(60)

    def answer(self, frame):
        kb = self.kb
        at = len(self.line())
        done = kb.a("radio_task")  # the main loop is running again, so the interrupt is over
        kb.brk(done)
        for b in frame:
            kb.set_sfr(0xaa, b)
            kb.set_sfr(0xd8, kb.get_sfr(0xd8) | 1)
            self.assertEqual(kb.stopped_at(kb.run()), done)
            if kb.get_sfr(0xd8) & 1:  # stopped just ahead of the interrupt
                kb.run()
            self.assertEqual(kb.get_sfr(0xd8) & 1, 0, "byte was not taken")
        # the simulator logs a poke into SBUF as if the firmware had written it
        self.assertEqual(self.line()[at:], frame)
        self.ours |= set(range(at, at + len(frame)))
        kb.cmd("delete")
        kb.sweeps(5)

    def link(self, switch=G24, link=0):
        self.go(switch)
        self.answer(status(link, self.CONNECTED))
        self.sent()


class TestRadio(Radio):
    def test_start_up_only_names_the_radio(self):
        self.assertEqual(self.sent(), NAMES)

    def test_pairing_bluetooth_says_the_names_first(self):
        self.link(self.BT, 1)
        self.hold(Q, 3100, False)
        self.assertEqual(self.sent()[-1], NAMES[0])
        self.answer(confirm(0))
        self.assertEqual(self.sent(), [NAMES[1]])
        self.answer(confirm(1))
        self.assertEqual([p for p in self.sent() if p[1] in (1, 9)], [packet(1, 1, 1, size=6)])

    def test_dongle_mode_selects_the_link_then_types_in_order(self):
        self.sent()
        self.go(self.G24)
        self.assertEqual(self.sent(), [packet(1, 0, 0, size=6)])
        self.answer(status(0, self.CONNECTED))
        self.assertEqual(self.sent(), [packet(0x0d, 50, size=6)])
        n = len(self.kb.reports(1))
        self.tap(TEST)
        self.assertEqual(self.sent(), [packet(2, 0, 0x17, size=30), packet(2, size=30)])
        self.assertEqual(len(self.kb.reports(1)), n, "typed over USB as well")
        self.assertTrue(self.kb.get_sfr(P0) & 4, "wake line released")

    def test_six_keys_use_the_bitmap_for_the_last(self):
        self.link()
        keys = [k for k in KEYS if stock_code(WIN, *k)[:3] == bytes(3) and 4 <= stock_code(WIN, *k)[3] < 30][:6]
        for k in keys:
            self.kb.pressed.add(k)
            self.kb.sweeps()
        last = self.sent()[-1]
        got = {x for x in last[3:8]} | {i * 8 + b for i in range(16) for b in range(8) if last[9 + i] >> b & 1}
        self.assertEqual(got, {stock_code(WIN, *k)[3] for k in keys})

    def test_knob_over_the_radio(self):
        self.link()
        for a, b in ((1, 0), (1, 1)):
            self.kb.set_sfr(P0, self.G24 | a << 4 | b << 3)
            self.kb.sweeps(3)
        self.assertEqual(self.sent(), [packet(3, 0xe9, size=13), packet(3, size=13)])

    def test_busy_radio_delays_keys_without_losing_them(self):
        self.link()
        self.ready(False)
        self.tap(TEST)
        self.assertEqual(self.sent(), [])
        self.ready(True)
        self.kb.sweeps(8)
        self.assertEqual(self.sent(), [packet(2, 0, 0x17, size=30), packet(2, size=30)])

    def test_bad_checksum_is_ignored_and_a_lost_link_is_asked_for_again(self):
        self.link()
        bad = status(2, 1)
        bad[-1] ^= 1
        self.skip(1100)
        self.sent()
        self.answer(bad)
        self.assertEqual(self.sent(), [])
        self.answer(status(2, 1))
        self.assertEqual(self.sent(), [packet(1, 0, 0, size=6)])

    def test_back_to_the_cable(self):
        self.link()
        self.go(self.USB)
        got = self.sent()
        self.assertEqual(got[-2:], [packet(0x0e, size=6), packet(0x0b, size=6)])
        self.assertEqual(self.tap(TEST), ([[0, 0, 0x17, 0, 0, 0, 0, 0]], [[0] * 8]))
        self.assertEqual(self.sent(), [])

    def hold(self, key, ms, fn_first):
        self.kb.pressed.add(FN)
        self.kb.sweeps()
        self.kb.pressed.add(key)
        self.kb.sweeps()
        self.kb.pressed.discard(FN if fn_first else None)
        self.kb.sweeps()
        self.skip(ms)
        self.kb.pressed.clear()
        self.kb.sweeps()

    def test_hold_fn_r_pairs_the_dongle(self):
        self.link()
        self.hold(R, 3100, False)
        self.assertEqual([p for p in self.sent() if p[1] == 1], [packet(1, 1, 0, size=6)])

    def test_letting_go_of_fn_does_not_pair(self):
        self.link()
        self.hold(R, 3100, True)
        self.assertEqual([p for p in self.sent() if p[1] == 1], [])

    def test_a_release_is_repeated(self):
        self.link()
        self.tap(TEST)
        self.kb.sweeps(45)
        up = packet(2, size=30)
        self.assertEqual(self.sent(), [packet(2, 0, 0x17, size=30), up, up, up])

    def test_a_dummy_goes_ahead_of_the_first_key_after_a_pause(self):
        self.link()
        for _ in range(4):
            self.skip(1000)
        self.sent()
        self.tap(TEST)
        self.assertEqual(self.sent(), [packet(2, 0, 1, size=30)])
        self.kb.sweeps(40)
        self.assertEqual(self.sent()[:2], [packet(2, 0, 0x17, size=30), packet(2, size=30)])

    def test_settings_link(self):
        self.link()
        self.assertEqual(self.ask(7, 1)[1][:5], [4, 1, 0, 3, 50])
        self.sent()
        self.assertEqual(self.ask(8, 0x71, 0x04)[0], 1, "must refuse to type letters")
        self.assertEqual(self.sent(), [])
        self.assertEqual(self.ask(9, 0x71, 0x73)[0], 0)
        self.assertEqual(self.sent()[:2], [packet(2, 0, 0x73, size=30), packet(2, size=30)])
        self.assertEqual(self.ask(10, 0x99)[0], 1)

    def questions(self):
        return len([p for p in self.sent_all() if p[1] == 6])

    def test_asks_for_the_status_until_connected(self):
        self.go(self.G24)
        self.sent()
        for _ in range(2):
            self.skip(1100)
            self.kb.sweeps(4)
            self.assertGreaterEqual(self.questions(), 1)
            self.answer(status(0, 2))

    def test_once_connected_it_asks_after_typing_but_never_wakes_the_radio(self):
        self.link()
        self.skip(20000)
        self.kb.sweeps(8)
        for _ in range(4):  # one more question was due
            self.skip(110)
        self.questions()
        for _ in range(6):
            self.skip(1100)
        self.assertEqual(self.questions(), 0, "would wake a dozing radio")
        self.skip(5000)
        self.tap(TEST)
        for _ in range(6):
            self.skip(110)
        self.assertEqual(self.questions(), 3)

    def battery(self, minutes):
        self.link()
        self.assertEqual(self.ask(40, 3, 1236 & 255, 1236 >> 8, 1, minutes)[0], 0)
        self.kb.set_sfr(0xb0, self.kb.get_sfr(0xb0) & 0xef)
        self.kb.sweeps(80)
        self.sent()

    def minute(self, until):
        """a minute on the firmware's clock; true as soon as it gets to `until`"""
        kb, at = self.kb, self.kb.a("systick_ticks")
        for _ in range(6):
            lo, hi = kb.get_xram(at, 2)
            t = ((hi << 8 | lo) + 11 * 2400) & 0xffff
            kb.cmd("set mem xram 0x%x 0x%02x 0x%02x" % (at, t & 0xff, t >> 8))
            for _ in range(3):
                kb.brk(until)
                kb.cmd("break 0x%x 3" % kb.a("user_matrix_scan_post"))
                stop = kb.stopped_at(kb.run())
                kb.cmd("delete")
                if stop == until:
                    return True
        return False

    def test_sleeps_on_battery_and_a_key_wakes_it(self):
        kb = self.kb
        self.battery(1)
        self.assertTrue(self.minute(kb.a("power_enter_powerdown")) or self.minute(kb.a("power_enter_powerdown")), "never slept")
        self.assertEqual(self.sent(), [packet(0x0c, 7, 8, size=6), packet(0x0b, 0, size=6)])

        def pins(latch, direction, pull, mask=0xff):
            return [kb.get_sfr(a) & mask for a in (latch, direction, pull)]
        self.assertEqual(kb.get_sfr(0x80) & 0xe3, 0x20 | 0x04 & 0xe3, "P0: only the lamps' supply switch is up")
        self.assertEqual(kb.get_sfr(0xe1) & 0xe3, 0xe3)
        self.assertEqual(kb.get_sfr(0xe9) & 0xe3, 0)
        for latch, direction in ((0x90, 0xe2), (0x98, 0xe3), (0xa0, 0xe4)):
            self.assertEqual(pins(latch, direction, direction, 0x3f)[:2], [0, 0x3f], "lamp rows")
        self.assertEqual([kb.get_sfr(0xb0) & 0x6d, kb.get_sfr(0xe5) & 0x6d], [0, 0x6d], "columns on P4")
        # uCsim also keeps a plain 8051's TCON here, whose IE0 rises as P4.2 (its P3.2) falls
        self.assertEqual([kb.get_sfr(0x88) & 0x85, kb.get_sfr(0xe6), kb.get_sfr(0xee) & 0x18], [0, 0x87, 0x18], "columns and rows on P5")
        self.assertEqual([kb.get_sfr(0xc0), kb.get_sfr(0xe7)], [0, 0xff], "columns on P6")
        self.assertEqual([kb.get_sfr(0xd1), kb.get_sfr(0xd9)], [0xd0, 0x4f], "P7")
        self.assertEqual([kb.get_sfr(0xba), kb.get_sfr(0xb6), kb.get_sfr(0xa8) & 0x82], [0xf3, 0x40, 0x82], "INT4 armed")
        self.assertEqual({kb.get_xram(a)[0] & 0x80 for a in (0xff80, 0xff86, 0xff8c)}, {0}, "lamps off")

        # the simulator cannot be woken: leave the stop itself out and go on with a key held down
        halt = STOP_AT(kb)
        kb.cmd("set mem rom 0x%x 0 0 0" % halt)
        kb.pressed.add(TEST)
        kb.press()
        kb.brk(kb.a("radio_wake"))
        kb.run()
        kb.cmd("delete")
        # inputs share their cell with the latch here, which the pin set-up just wrote
        self.assertEqual(kb.get_sfr(0xb0) & 0x80, 0)
        self.ready(True)
        kb.sweeps(3)
        kb.pressed.clear()
        kb.sweeps(60)
        got = self.sent()
        self.assertEqual(got[:3], [packet(2, 0, 1, size=30), packet(2, 0, 0x17, size=30), packet(2, size=30)], got)
        self.assertEqual([kb.get_sfr(0xe1), kb.get_sfr(0xd1), kb.get_sfr(0xb6), kb.get_sfr(0xa8) & 2], [0x20, 0x40, 0, 0], "back to work")
        self.assertEqual(kb.get_sfr(0xa9) & 0x41, 0x41, "USB and radio listen again")

    def test_never_sleeps_with_a_key_down(self):
        self.battery(1)
        self.kb.pressed.add(TEST)
        self.kb.sweeps(3)
        self.assertFalse(self.minute(self.kb.a("kb_sleep")) or self.minute(self.kb.a("kb_sleep")))

    def test_never_sleeps_on_the_cable(self):
        self.battery(1)
        self.kb.set_sfr(0xb0, self.kb.get_sfr(0xb0) | 0x10)
        self.assertFalse(self.minute(self.kb.a("kb_sleep")) or self.minute(self.kb.a("kb_sleep")))

    def test_never_sleeps_when_told_not_to(self):
        self.battery(0)
        self.assertFalse(self.minute(self.kb.a("kb_sleep")) or self.minute(self.kb.a("kb_sleep")))

    def test_bluetooth_slots(self):
        self.sent()
        self.go(self.BT)
        self.assertEqual(self.sent(), [packet(1, 0, 1, size=6)])
        self.hold(W, 200, False)
        self.assertEqual([p for p in self.sent() if p[1] == 1], [packet(1, 0, 2, size=6)])


class TestSilentRadio(Radio):
    """a radio that is busy when the names come"""
    CONFIRM = False

    def test_a_name_is_repeated_until_it_is_confirmed(self):
        self.assertEqual(self.sent(), [NAMES[0]])
        self.answer(confirm(1))  # not the one it waits for
        self.assertEqual(self.sent(), [])
        self.skip(110)
        self.assertEqual(self.sent(), [NAMES[0]])
        self.answer(confirm(0))
        self.assertEqual(self.sent(), [NAMES[1]])
        self.answer(confirm(1))
        self.skip(110)
        self.assertEqual(self.sent(), [])

    def test_no_answer_does_not_stop_typing(self):
        for _ in range(24):
            self.skip(110)
        self.assertEqual(self.sent(), [NAMES[0]] * 10 + [NAMES[1]] * 10)
        self.link()
        self.tap(TEST)
        self.skip(50)  # quiet for so long that the radio is woken first
        self.assertIn(packet(2, 0, 0x17, size=30), self.sent())


Q = next(k for k in KEYS if stock_code(WIN, *k) == bytes([0, 0, 0, 0x14]))
R = next(k for k in KEYS if stock_code(WIN, *k) == bytes([0, 0, 0, 0x15]))
W = next(k for k in KEYS if stock_code(WIN, *k) == bytes([0, 0, 0, 0x1a]))


if __name__ == "__main__":
    unittest.main()
