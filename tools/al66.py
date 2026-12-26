#!/usr/bin/env python3
"""Talk to the AL66 over its USB settings link, and time the radio (needs root).
al66.py info | trace | wake IDLE_S WAIT_MS | taps GAP_S COUNT"""
import fcntl, glob, os, select, struct, sys, time

SET = lambda n: 0xC0004806 | n << 16
GET = lambda n: 0xC0004807 | n << 16
F24_USAGE, KEY_F24 = 0x73, 194


def keyboard():
    for h in glob.glob("/sys/class/hidraw/*"):
        u = open(h + "/device/uevent").read()
        if "0000258A:0000010C" in u and "input1" in u:
            return os.open("/dev/" + os.path.basename(h), os.O_RDWR)
    sys.exit("AL66 not found")


seq = int(time.time()) & 0x7f


def ask(fd, cmd, *args):
    global seq
    seq = seq % 250 + 1
    fcntl.ioctl(fd, SET(8), bytearray([8, seq, cmd, *args] + [0] * (5 - len(args))))
    for _ in range(100):
        r = bytearray(32); r[0] = 9
        fcntl.ioctl(fd, GET(32), r)
        if r[1] == seq:
            return r[3], bytes(r[4:])
        time.sleep(0.002)
    sys.exit("no answer")


def info(fd):
    d = ask(fd, 1)[1]
    return dict(protocol=d[0], mode=["cable", "2.4G", "bluetooth"][d[1]], link=d[2], state=d[3], battery=d[4],
                cable=d[5], cable_flickers=d[6], missed_pulses=d[7])


def trace(fd):
    head, out = ask(fd, 0x70, 0)[1][0], []
    for i in range(0, 32, 6):
        d = ask(fd, 0x70, (head + i) & 31)[1]
        out += [struct.unpack_from("<BBH", d, 1 + 4 * k) for k in range(6)]
    return [e for e in out[:32] if e[0]]


def dongle():
    """the dongle's input devices; only F24 is ever looked at"""
    fds = []
    for n in glob.glob("/sys/class/input/event*"):
        if "Compx 2.4G" in open(n + "/device/name").read():
            fds.append(os.open("/dev/input/" + os.path.basename(n), os.O_RDONLY | os.O_NONBLOCK))
    return fds


def f24(fds, until):
    got = []
    while (left := until - time.time()) > 0:
        for fd in select.select(fds, [], [], left)[0]:
            b = os.read(fd, 24 * 64)
            for i in range(0, len(b), 24):
                s, us, t, code, v = struct.unpack_from("qqHHi", b, i)
                if t == 1 and code == KEY_F24 and v < 2:
                    got.append((v, s + us / 1e6))
    return got


if __name__ == "__main__":
    fd, a = keyboard(), sys.argv[1:]
    if a[0] == "info":
        print(info(fd))
    elif a[0] == "trace":
        last = None
        for w, v, t in trace(fd):
            print(f"{w:02x} {v:02x} +{((t - last) & 0xffff) if last is not None else 0}"); last = t
    elif a[0] == "wake":
        print(ask(fd, 0x72, int(a[1]), int(a[2]))[0])
    elif a[0] == "taps":
        fds = dongle()
        for _ in range(int(a[2])):
            f24(fds, time.time() + float(a[1]))
            t = time.time(); r = ask(fd, 0x71, F24_USAGE)[0]
            g = f24(fds, t + 1.5)
            print("gap", a[1], "refused" if r else " ".join(f"{'down' if v else 'up'}@{(x - t) * 1000:.0f}ms" for v, x in g) or "LOST", flush=True)
