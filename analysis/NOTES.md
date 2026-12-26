# Yunzii AL66 V1 - stock firmware analysis
Source: ../firmware-backup/al66-v1-full-1.bin (static analysis only; nothing here has been tested on hardware)
Main MCU: marked BYK916 (= SH68F90A), read off the PCB by the owner.

## Key matrix: 17 columns x 6 rows [read directly from the scan ISR at 6E01]
Columns are driven one at a time, active LOW, in this order:
C0-C7 = P6.0-P6.7, C8 = P5.0, C9 = P5.1, C10 = P5.2, C11 = P5.7, C12 = P4.0, C13 = P4.2, C14 = P4.3, C15 = P4.5, C16 = P4.6
Rows are inputs with pull-ups: R0-R3 = P7.0-P7.3, R4 = P5.3, R5 = P5.4
The ISR counter runs 20 steps; steps 17-19 select no column. Rows are read twice and must agree.

## Default keymap [0xBC00; 4 bytes/key, 6 rows/column, 0x200 bytes/table]
R1: Esc 1 2 3 4 5 6 7 8 9 0 - = Bksp (C0-C13), knob press (C15, special code 07000014)
R2: Tab Q W E R T Y U I O P [ ] \ (C0-C13), Del (C15)
R3: Caps(*) A S D F G H J K L ; ' (C0-C11), Enter (C13), PgUp (C15)
R4: LShift Z X C V B N M , . / (C0-C10), RShift (C13), Up (C14), PgDn (C15)
R5: LCtrl LGui LAlt (C0-C2), Space (C5), RAlt (C8), Fn (C9), Left (C13), Down (C14), Right (C15)
R0: no keys on this board. Total: 66 keys + knob press.
(*) Table BC00 holds End here; the other base tables (BE00, C000, C200) hold Caps Lock. Confirmed by the owner as their own remap.
Table index within a pair is chosen by RAM 0308 (Win/Mac). Fn tables start at C400.

## Knob [B208]
Quadrature inputs P0.4 (bit 0) and P0.3 (bit 1), pull-ups on.

## LEDs
18 PWM lines = 6 rows x 3 colours, period 0x04B0. Columns are shared with the key matrix.
PWM line order per LED row (channel 0,1,2):
L0 PWM21,20,22 | L1 PWM24,23,25 | L2 PWM11,10,12 | L3 PWM14,13,15 | L4 PWM04,03,05 | L5 PWM01,00,02
Inferred, not proven: channels are R,G,B; PWM0x = P3.x, PWM1x = P2.x, PWM2x = P1.x.
Frame buffer: XDATA 059C, 36 bytes/column, big-endian 16-bit duty.

## Slide switches / status pins
Mode: P0.6 low = mode 1, P0.7 low = mode 2 (uses BT slots 1-3), neither = mode 0 (USB). Mode 1 is therefore 2.4G [inferred].
P7.4 = Win/Mac switch [debounced into 0308].
Inferred: P4.4 = USB power present, P7.7 = charger status (low = charging), P7.6 = output following P4.4,
P0.5 = output raised for sleep (likely LED power).

## Wireless: separate chip on UART (not SPI like the Air60)
SCON=50, SBRT=FFFB, SFINE=0C => about 261 kbaud if Fsys is 24 MHz [calculated].
Chip read by the owner as "bk363250" (so probably a BK3632). Decoded from the stock firmware; link select, keyboard and media packets confirmed on hardware over 2.4G (2026-12-26).

Transport: TX buffer IRAM 33, RX buffer IRAM 54 (max 23 bytes), one byte per EUART interrupt [AEE3, B420].
Before a send: TX idle and P4.7 high. P0.2 is driven low, bytes go out, then P0.2 is released (input) and raised.
Every packet: 01, command, payload, checksum = 0x55 - sum(all previous bytes).

To the radio (total length in brackets):
- 01 01 PAIR SLOT 00 ck [6]: select link. SLOT 0 = 2.4G, 1-3 = Bluetooth. PAIR 1 = start pairing [EC00, 85EB, 8615]
- 01 02 MODS K1..K5 00 BITMAP[16] + 4 more bytes, ck [30]: keyboard. Bitmap bit = HID usage, LSB first [4CEE]
- 01 03 CONS_LO CONS_HI SYSTEM + 7 bytes (09A8..), ck [13]: media/system/other [4D9A]
- 01 04 N .. ck [6]: 2 = factory reset, 3 = sent on a 0x1F40-tick timer or while 2A.4 is set [B8FF]
- 01 05 / 01 06: not called / 01 06 [6] asks for the status frame (polled at 490E); the answer is 02 06 .... 01 08 + 19 bytes [23]: vendor report to the PC software
- 01 09 WHICH LEN name.. ck [32]: Bluetooth names, sent at boot. WHICH 0 = "AL66 5.0", 1 = "AL66 3.0" [A2DD]
- 01 0B N [6]: 1 or 0 before sleep, 0 when going to USB. 01 0C HI LO [6]: 0708 before sleep. 01 0D PCT [6]: battery %
- 01 0E [6]: go to USB mode (then 01 0B 00) [ED22]

From the radio:
- 02 06 00 LOCKS LINK STATE BATT_LO BATT_HI ? CK: status. LOCKS: bit0 num, bit1 caps, bit2 scroll.
  LINK: 0 = 2.4G, 1-3 = BT, 0A = USB/idle. STATE: 1 pairing, 2 reconnecting, 3 connected (0 = none).
  If LINK is not the wanted one the stock firmware re-sends 01 01 00 SLOT [06EF-0754]
- 08 ..: 21-byte vendor data from the PC software, answered with F0/F1 packets [079E]. 03: also vendor [0785]
Battery %: (reading - 0x2CB) * 10 / 22, clamped 0-100 [8060].

Mode switch: 10 equal samples, then select [889A]. Pairing on 2.4G: Fn combo held -> 01 01 01 00.
Status LED column 6, row 5 [0692]; it shows link state (fast blink pairing, slow blink reconnecting).

## Measured on hardware, 2.4G, 2026-12-26 (tools/wake_test.py, wake_fine.py)
- Tap to dongle event: 5-9 ms.
- The radio sleeps somewhere between 4.6 s and 5.6 s after the last packet. The packet that wakes it is lost, and only that one.
- A dummy packet 10 ms ahead is not enough, 20 ms is (2 of 2 each); 40 and 60 ms also fine. Same after 10-60 s idle.
- The first tap after flashing/boot was lost even with the wake-up. Longer idles than 60 s not measured.
- P4.7 low means the radio is sending: stock takes the rise as the end of a message [6F90]. It answers right after most packets.
- No valid status frame decoded yet (state 0, battery unknown): needs a raw dump of what arrives. Solved for v12: the frame is the answer to 01 06, which must be asked.
- Cable sense flickers and missed LED pulses: 0 in about 8 minutes.

## USB control transfers (2026-12-26)
- v5 had variables at RAM 0xA00-0xA43 and misread about a third of control transfers. v6 (all below 0x944) misread none in over 400: keep variables below 0xA00.
- v6 still loses an answer now and then: 1 in 400 with 4 ms pauses, more without. Suspects: OVERIF not cleared before OEP0RDY (stock always does, e.g. 96FC), or flags lost to a read-modify-write of USBIF1/2.
- Solved on v7: hung with USBIF1 = OW|OVERIF, OEP0RDY 0. Clearing OVERIF before each OEP0RDY: 6045 of 6046 answered against 9 of 15 without; with recovery too, 7132 of 7132. The SOF interrupt made no difference. SMK's test_deferred_setup_is_not_discarded expects the opposite and fails on this build.
- The radio acknowledges: `02 CMD 00 00 00 CK` for link (01) and keys (02). No status (06) frame seen yet, so no battery level.

## Lamps without a key (seen on the board, 2026-12-26)
- Sides: row 0, C0-C3 left and C12-C15 right, back to front, red and green swapped.
- Status light, lower of the two between Fn and the arrows: C6 row 5. The upper one is beige whatever colour it is given: some other cell of row 5 (C3, C4, C7, C10-C12). Both stay off.

## Sleep on battery (stock 81AC, 9D0F, wake B4EB/B073; used by v12)
- To the radio first: connected 01 0C 07 08 then 01 0B 00, otherwise 01 0B 01; 20 ms apart.
- Lamps off, P0.5 high (lamp supply off), all columns low, rows with pull-ups, switches and charger pins driven low.
- INT4 on the six rows (IENC F3, EXF0 40, IEN0 bit 1) is the only wake source: any key or the knob's press, not a turn, a switch or the cable.
- USB, its regulator, PLL and oscillator off, then SUSLO 55, PCON 02. After waking P0.2 is held low for 20 ms before talking to the radio.
- Stock also forces this sleep when the battery reading stays under 0x2E1 (10%) without a cable. v12 does not.
- Confirmed on the keyboard with v12: status answers with state 3 and a battery level; slept twice, a key and first letters came through; P7.7 went low on the cable after battery use (charging).

## Bluetooth, on the keyboard with v12 (2026-12-26)
- Pairing shows a classic HID device (3554:FA08) and a low-energy one (3554:FA07, with a battery service). The low-energy address looks new each time pairing starts, so old attempts linger in the computer's list.
- Two sleeps over the classic link: the owner saw no letters lost.

## Bluetooth names (measured on the keyboard, 2026-12-26)
- Names up to 20 characters (classic) and 12 (low energy) work. The radio keeps them over a restart of the keyboard.
- It confirms a name with 02 09 00 WHICH 00 CK about 15 ms later. While busy (with the other name, or for a moment after changing links) it drops the name and says nothing. v13 sent both 4 ticks apart and did not look, so names were lost.
