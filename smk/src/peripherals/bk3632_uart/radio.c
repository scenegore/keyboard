// Radio module on EUART0, ~261 kbaud. Protocol read out of the Yunzii AL66 V1 stock firmware.
//
// Every packet is 01, command, payload, checksum, where the checksum is 0x55 minus the sum of
// the bytes before it. The radio answers each with 02, the command and four bytes, except that
// command 06 asks for its status: 02 06 00 LOCKS LINK STATE BATT_LO BATT_HI ? CK.
#include "radio.h"
#include "sfr.h"
#include "interrupts.h"
#include "keyboard.h"
#include "watchdog.h"
#include <stdbool.h>
#include <stdint.h>

#define RADIO_WAKE  P0_2 // driven low around a transmission
#define RADIO_READY P4_7 // high when the radio will listen

#define CMD_LINK     0x01
#define CMD_KEYBOARD 0x02
#define CMD_EXTRA    0x03
#define CMD_STATUS   0x06
#define CMD_NAME     0x09
#define CMD_LINGER   0x0B
#define CMD_TIMEOUT  0x0C
#define CMD_BATTERY  0x0D
#define CMD_USB      0x0E

#define TX_SIZE      32
#define KEYBOARD_LEN 30
#define EXTRA_LEN    13
#define NAME_LEN     32
#define SHORT_LEN    6

#define RX_SIZE       23
#define RX_STATUS     0x02
#define RX_STATUS_LEN 10

// systick interrupts: about 2.4 to the millisecond
#define TICKS_MS(ms)     (uint16_t)((ms) * 12u / 5u)
#define BOOT_TICKS       TICKS_MS(200)
#define RX_GAP_TICKS     TICKS_MS(3)
#define TX_GAP_TICKS     TICKS_MS(2)
#define LINK_RETRY_TICKS TICKS_MS(1000)
#define TX_STUCK_TICKS   TICKS_MS(20)
#define SECOND_TICKS     TICKS_MS(1000)

// a release is said again after this long, twice: a lost one would leave the key repeating
#define REPEAT_TICKS TICKS_MS(25)
#define REPEATS      2

// Asking for the status. A dozing radio misses the first time, so it is asked again; but once
// connected it is only asked while awake from typing, never woken for this.
#define ASK_SEARCHING TICKS_MS(1000)
#define ASK_CONNECTED 24000u // 10 s
#define ASK_AGAIN     TICKS_MS(100)
#define ASK_TRIES     3

// The radio drops a name while it is busy, such as with the other one or with changing links, and
// then does not answer. So each is said until it is confirmed: 02 09 00 WHICH 00 CK
#define NAME_AGAIN TICKS_MS(100)
#define NAME_TRIES 10
#define NAME_NONE  0xFF

// said by the stock firmware before it sleeps, probably seconds
#define SLEEP_TIMEOUT_HI 0x07
#define SLEEP_TIMEOUT_LO 0x08

#define ROUSE_TICKS TICKS_MS(20) // the line held low after our own sleep, as the stock firmware does

#define WAKE_IDLE_S  3
#define WAKE_WAIT_MS 40

// battery reading, as the stock firmware scales it: 0x2CB is empty, 220 steps to full
#define BATT_EMPTY 0x2CBu
#define BATT_SPAN  220u

#define TODO_NAME_0  0x01
#define TODO_NAME_1  0x02
#define TODO_LINK    0x04
#define TODO_PAIR    0x08
#define TODO_USB     0x10
#define TODO_LINGER  0x20
#define TODO_BATTERY 0x40

#define QUEUE_SIZE 16 // a power of two
#define EVENT_SIZE 7

typedef struct {
    uint8_t cmd;
    uint8_t data[EVENT_SIZE];
} radio_event_t;

extern volatile uint16_t systick_ticks;

// one name per kind of Bluetooth: 0 is low energy, 1 is classic
#define NAME_CHARS 12
static const __code uint8_t radio_names[2][NAME_CHARS] = {
    {'K', 'e', 'y', 'b', 'o', 'a', 'r', 'd', ' ', '5', '.', '0'},
    {'K', 'e', 'y', 'b', 'o', 'a', 'r', 'd', ' ', '3', '.', '0'},
};

// shared with the interrupt
static volatile uint8_t tx_buf[TX_SIZE];
static volatile uint8_t tx_len;
static volatile uint8_t tx_pos;
static volatile bool    tx_busy;
static volatile uint8_t rx_buf[RX_SIZE];
static volatile uint8_t rx_len;

static radio_event_t queue[QUEUE_SIZE];
static uint8_t       queue_head;
static uint8_t       queue_count;

static uint8_t  todo;
static uint8_t  want_link;
static uint8_t  link_state;
static uint8_t  battery;
static uint8_t  consumer_lo;
static uint8_t  consumer_hi;
static uint8_t  system_bits;
static uint8_t  rx_seen;
static bool     booted;
static uint8_t  name_waiting; // the name not confirmed yet
static uint8_t  name_tries;
static uint16_t name_at;
static uint16_t rx_at;
static uint16_t tx_at;
static uint16_t link_at;

static uint8_t  quiet_s; // seconds since the last key packet
static uint16_t quiet_at;
static uint8_t  wake_idle_s;
static uint16_t wake_wait;
static bool     waking;
static uint16_t wake_at;

static bool     rousing;
static uint16_t rouse_at;

static uint16_t ask_at;
static uint8_t  ask_tries; // left for the question that is open, or 0

static uint8_t  last_keys[EVENT_SIZE];
static uint8_t  repeats;
static uint16_t repeat_at;

static bool    trace_first;
static bool    trace_ready;
static uint8_t trace_status;

radio_trace_entry_t radio_trace[RADIO_TRACE_SIZE];
uint8_t             radio_trace_head;

uint8_t radio_raw[RADIO_RAW_SIZE];
uint8_t radio_raw_len;
uint8_t radio_raw_count;

static uint16_t now_ticks(void);

static void trace(uint8_t what, uint8_t value)
{
    __xdata radio_trace_entry_t *t = &radio_trace[radio_trace_head];

    t->what          = what;
    t->value         = value;
    t->at            = now_ticks();
    radio_trace_head = (uint8_t)((radio_trace_head + 1) & (RADIO_TRACE_SIZE - 1));
}

void radio_set_wake(uint8_t idle_s, uint8_t wait_ms)
{
    wake_idle_s = idle_s;
    wake_wait   = TICKS_MS(wait_ms);
}

static uint16_t now_ticks(void)
{
    uint16_t t;
    __critical
    {
        t = systick_ticks;
    }
    return t;
}

static void uart_start(void)
{
    IEN1 &= (uint8_t)~_ES0;

    SBRTH = 0;
    SBRTL = 0;
    SCON  = 0x50; // 8 bits, receiver on
    SBRTH = 0xFF; // enable, 24 MHz / (16 * 5 + 12)
    SBRTL = 0xFB;
    SFINE = 0x0C;
    TI    = 0;
    RI    = 0;
    PCON |= _SSTAT; // SCON's top bits become error flags

    tx_busy = false;
    rx_len  = 0;
    rx_seen = 0;

    // a byte lands every 38 us while a key sweep takes 320 us: this must interrupt the tick
    IPH1 |= _ES0;
    IEN1 |= _ES0;
}

void radio_init(void)
{
    queue_head  = 0;
    queue_count = 0;
    booted      = false;
    name_waiting = NAME_NONE;
    want_link   = RADIO_LINK_USB;
    link_state  = RADIO_STATE_NONE;
    battery     = RADIO_BATTERY_UNKNOWN;
    todo        = TODO_NAME_0 | TODO_NAME_1;
    waking      = false;
    repeats     = 0;
    quiet_s     = 0;
    quiet_at    = 0;
    trace_first = false;
    trace_ready = false;
    trace_status     = 0xFF;
    radio_trace_head = 0;
    ask_at           = 0;
    ask_tries        = 0;
    rousing          = false;
    radio_set_wake(WAKE_IDLE_S, WAKE_WAIT_MS);
    uart_start();
}

void radio_uart_interrupt_handler(void) __interrupt(_INT_EUART0)
{
    if (RI) {
        RI = 0;
        if (rx_len < RX_SIZE) {
            rx_buf[rx_len] = SBUF;
            rx_len++;
        }
    }

    if (TI) {
        TI = 0;
        if (tx_pos < tx_len) {
            SBUF = tx_buf[tx_pos];
            tx_pos++;
        } else if (tx_busy) {
            tx_busy = false;
            P0CR &= (uint8_t)~_P0_2;
            RADIO_WAKE = 1;
        }
    }

    SCON &= 0x1F; // framing, overrun and collision flags
}

static bool tx_ready(void)
{
    return !tx_busy && RADIO_READY && (uint16_t)(now_ticks() - tx_at) >= TX_GAP_TICKS;
}

// tx_buf is filled from byte 1 on; adds the framing and starts it
static void tx_start(uint8_t len)
{
    uint8_t sum = 0;

    tx_buf[0] = 0x01;
    for (uint8_t i = 0; i < (uint8_t)(len - 1); i++) {
        sum += tx_buf[i];
    }
    tx_buf[len - 1] = (uint8_t)(0x55 - sum);

    RADIO_WAKE = 0;
    P0CR |= _P0_2;
    RADIO_WAKE = 0;

    trace(tx_buf[1], tx_buf[1] == CMD_KEYBOARD ? tx_buf[3] : tx_buf[2]);
    trace_first = true;

    tx_at   = now_ticks();
    tx_len  = len;
    tx_pos  = 1;
    tx_busy = true;
    rx_len  = 0; // the answer starts a new message
    rx_seen = 0;
    SBUF    = tx_buf[0];
}

static void tx_clear(void)
{
    for (uint8_t i = 0; i < TX_SIZE; i++) {
        tx_buf[i] = 0;
    }
}

static void tx_short(uint8_t cmd, uint8_t a, uint8_t b)
{
    tx_clear();
    tx_buf[1] = cmd;
    tx_buf[2] = a;
    tx_buf[3] = b;
    tx_start(SHORT_LEN);
}

static void tx_name(uint8_t which)
{
    name_waiting = which;
    name_at      = now_ticks();
    name_tries++;

    tx_clear();
    tx_buf[1] = CMD_NAME;
    tx_buf[2] = which;
    tx_buf[3] = NAME_CHARS;
    for (uint8_t i = 0; i < NAME_CHARS; i++) {
        tx_buf[4 + i] = radio_names[which][i];
    }
    tx_start(NAME_LEN);
}

// modifiers and five keys, then a bitmap that takes the sixth
static void tx_keys(void)
{
    tx_clear();
    tx_buf[1] = CMD_KEYBOARD;
    for (uint8_t i = 0; i < 6; i++) {
        tx_buf[2 + i] = last_keys[i];
    }

    const uint8_t sixth = last_keys[6];
    if (sixth != 0 && sixth < 128) {
        tx_buf[9 + (sixth >> 3)] = (uint8_t)(1 << (sixth & 7));
    }
    tx_start(KEYBOARD_LEN);
}

// "rollover error" is not a key to any host, but unlike a repeat it is news to the radio
static void tx_dummy(void)
{
    tx_clear();
    tx_buf[1] = CMD_KEYBOARD;
    tx_buf[2] = last_keys[0];
    tx_buf[3] = 0x01;
    tx_start(KEYBOARD_LEN);
}

static void tx_event(void)
{
    __xdata radio_event_t *e = &queue[queue_head];

    if (e->cmd == CMD_KEYBOARD) {
        bool released = true;

        for (uint8_t i = 0; i < EVENT_SIZE; i++) {
            last_keys[i] = e->data[i];
            if (e->data[i]) {
                released = false;
            }
        }
        repeats   = released ? REPEATS : 0;
        repeat_at = now_ticks();
        tx_keys();
    } else {
        tx_clear();
        tx_buf[1] = e->cmd;
        tx_buf[2] = e->data[0];
        tx_buf[3] = e->data[1];
        tx_buf[4] = e->data[2];
        tx_start(EXTRA_LEN);
    }

    queue_head = (uint8_t)((queue_head + 1) & (QUEUE_SIZE - 1));
    queue_count--;
}

static __xdata radio_event_t *queue_push(uint8_t cmd)
{
    if (queue_count < QUEUE_SIZE) {
        queue_count++;
    }
    // when full, the newest entry is replaced, so what goes out last is always the real state
    __xdata radio_event_t *e = &queue[(uint8_t)((queue_head + queue_count - 1) & (QUEUE_SIZE - 1))];

    e->cmd = cmd;
    return e;
}

void radio_send_report(__xdata report_keyboard_t *report)
{
    __xdata radio_event_t *e = queue_push(CMD_KEYBOARD);

    e->data[0] = report->mods;
    for (uint8_t i = 0; i < KEYBOARD_REPORT_KEYS; i++) {
        e->data[1 + i] = report->keys[i];
    }
}

void radio_send_extra(__xdata report_extra_t *report)
{
    if (report->report_id == REPORT_ID_CONSUMER) {
        consumer_lo = (uint8_t)report->usage;
        consumer_hi = (uint8_t)(report->usage >> 8);
    } else {
        system_bits = (uint8_t)report->usage;
    }

    __xdata radio_event_t *e = queue_push(CMD_EXTRA);

    e->data[0] = consumer_lo;
    e->data[1] = consumer_hi;
    e->data[2] = system_bits;
}

void radio_set_link(uint8_t link)
{
    if (link == want_link) {
        return;
    }

    want_link   = link;
    link_state  = RADIO_STATE_NONE;
    queue_count = 0; // typed for the previous host
    repeats     = 0;
    waking      = false;
    for (uint8_t i = 0; i < EVENT_SIZE; i++) {
        last_keys[i] = 0;
    }
    consumer_lo = consumer_hi = system_bits = 0;

    todo &= (uint8_t) ~(TODO_LINK | TODO_PAIR | TODO_USB | TODO_LINGER);
    todo |= (link == RADIO_LINK_USB) ? (TODO_USB | TODO_LINGER) : TODO_LINK;
}

void radio_pair(void)
{
    if (want_link != RADIO_LINK_USB) {
        todo &= (uint8_t)~TODO_LINK;
        todo |= TODO_PAIR;
        if (want_link != RADIO_LINK_24G) {
            todo |= TODO_NAME_0 | TODO_NAME_1; // new hosts are about to read them
        }
    }
}

uint8_t radio_link(void)
{
    return want_link;
}

uint8_t radio_state(void)
{
    return link_state;
}

uint8_t radio_battery(void)
{
    return battery;
}

static void battery_update(uint16_t raw)
{
    uint8_t percent = 0;

    if (raw >= BATT_EMPTY + BATT_SPAN) {
        percent = 100;
    } else if (raw > BATT_EMPTY) {
        percent = (uint8_t)((uint16_t)((raw - BATT_EMPTY) * 5u) / 11u);
    }

    // the reading wobbles; one percent of it is not news
    if (battery == RADIO_BATTERY_UNKNOWN || (uint8_t)(percent - battery + 1) > 2) {
        battery = percent;
        todo |= TODO_BATTERY;
    }
}

static void rx_status(const uint8_t *f)
{
    uint8_t sum = 0;

    for (uint8_t i = 0; i < RX_STATUS_LEN - 1; i++) {
        sum += f[i];
    }
    if (f[1] != 0x06 || f[2] != 0x00 || (uint8_t)(0x55 - sum) != f[RX_STATUS_LEN - 1]) {
        return;
    }

    const uint8_t seen = (uint8_t)(f[4] << 4 | f[5]);
    if (trace_first) {
        trace_first = false;
        trace(RADIO_TRACE_FIRST, seen);
    }
    if (seen != trace_status) {
        trace_status = seen;
        trace(RADIO_TRACE_STATUS, seen);
    }

    ask_tries = 0;
    battery_update((uint16_t)((uint16_t)f[7] << 8 | f[6]));

    if (f[4] == want_link && (f[5] != RADIO_STATE_NONE || want_link == RADIO_LINK_USB)) {
        link_at    = now_ticks();
        link_state = f[5];
        if (want_link != RADIO_LINK_USB) {
            keyboard_set_led_state(f[3]);
        }
    } else if (!(todo & (TODO_LINK | TODO_PAIR | TODO_USB)) && (uint16_t)(now_ticks() - link_at) >= LINK_RETRY_TICKS) {
        // the radio restarted, or missed the command
        link_at    = now_ticks();
        link_state = RADIO_STATE_NONE;
        todo |= (want_link == RADIO_LINK_USB) ? TODO_USB : TODO_LINK;
    }
}

// True when it is time to ask for the status.
static bool ask_due(void)
{
    const uint16_t since = (uint16_t)(now_ticks() - ask_at);

    if (ask_tries) {
        if (since < ASK_AGAIN) {
            return false;
        }
        return --ask_tries != 0;
    }

    if (want_link != RADIO_LINK_USB && link_state != RADIO_STATE_CONNECTED) {
        if (since < ASK_SEARCHING) {
            return false;
        }
    } else if (since < ASK_CONNECTED || (want_link != RADIO_LINK_USB && quiet_s >= WAKE_IDLE_S)) {
        return false;
    }
    ask_tries = ASK_TRIES;
    return true;
}

static void pause_ms(uint8_t ms)
{
    const uint16_t from = now_ticks();

    while ((uint16_t)(now_ticks() - from) < TICKS_MS(ms)) {
        watchdog_kick();
    }
}

static void tx_settle(void)
{
    for (uint8_t i = 0; i < 10 && !tx_ready(); i++) {
        pause_ms(3);
    }
}

void radio_sleep(void)
{
    const bool connected = link_state == RADIO_STATE_CONNECTED;

    // the first one only wakes it
    tx_settle();
    tx_short(CMD_STATUS, 0, 0);
    pause_ms(WAKE_WAIT_MS);

    if (connected) {
        tx_settle();
        tx_short(CMD_TIMEOUT, SLEEP_TIMEOUT_HI, SLEEP_TIMEOUT_LO);
        pause_ms(20);
    }
    tx_settle();
    tx_short(CMD_LINGER, connected ? 0 : 1, 0);
    pause_ms(20);

    // the line's pull-up holds it at rest
    IEN1 &= (uint8_t)~_ES0;
    SCON  = 0;
    SBRTH = 0;
}

void radio_wake(void)
{
    uart_start();

    RADIO_WAKE = 0;
    P0CR |= _P0_2;
    RADIO_WAKE = 0; // until the next packet has gone out
    rousing    = true;
    rouse_at   = now_ticks();

    link_state = RADIO_STATE_NONE; // to be asked
    link_at    = now_ticks();
    ask_tries  = 0;
    ask_at     = now_ticks() - ASK_SEARCHING + 2 * ASK_AGAIN; // a key goes first
    waking     = false;
    quiet_s    = 255;
}

static void rx_task(void)
{
    const uint8_t len = rx_len;

    if (len != rx_seen) {
        rx_seen = len;
        rx_at   = now_ticks();
        return;
    }
    if (len == 0 || (uint16_t)(now_ticks() - rx_at) < RX_GAP_TICKS) {
        return;
    }

    // most messages only acknowledge a key: 02 02 00 00 00 51
    const bool ack = len == SHORT_LEN && rx_buf[1] == CMD_KEYBOARD;
    if (!ack) {
        for (uint8_t i = 0; i < RX_SIZE; i++) {
            radio_raw[i] = i < len ? rx_buf[i] : 0;
        }
    }

    // one more byte may have landed since: then this was no pause, and the frame is spoiled
    bool whole;
    __critical
    {
        whole  = rx_len == len;
        rx_len = 0;
    }
    rx_seen = 0;

    if (ack) {
        return;
    }
    radio_raw_len = len;
    radio_raw_count++;
    if (whole && len == SHORT_LEN && radio_raw[0] == RX_STATUS && radio_raw[1] == CMD_NAME && radio_raw[3] == name_waiting) {
        name_waiting = NAME_NONE;
    }
    if (whole && len >= RX_STATUS_LEN && radio_raw[0] == RX_STATUS) {
        rx_status(radio_raw);
    }
}

void radio_task(void)
{
    if (!booted) {
        if (now_ticks() < BOOT_TICKS) {
            return;
        }
        booted = true;
    }

    rx_task();

    // a lost TI must not end typing for good
    if (tx_busy && (uint16_t)(now_ticks() - tx_at) >= TX_STUCK_TICKS) {
        tx_busy = false;
    }

    if ((uint16_t)(now_ticks() - quiet_at) >= SECOND_TICKS) {
        quiet_at += SECOND_TICKS;
        if (quiet_s < 255) {
            quiet_s++;
        }
    }

    const bool ready = RADIO_READY;
    if (ready != trace_ready) {
        trace_ready = ready;
        trace(RADIO_TRACE_READY, ready);
    }

    if (rousing) {
        if ((uint16_t)(now_ticks() - rouse_at) < ROUSE_TICKS) {
            return;
        }
        rousing = false;
    }

    if (!tx_ready()) {
        return;
    }

    if (name_waiting != NAME_NONE) {
        if ((uint16_t)(now_ticks() - name_at) < NAME_AGAIN) {
            return;
        }
        if (name_tries < NAME_TRIES) {
            tx_name(name_waiting);
            return;
        }
        name_waiting = NAME_NONE; // typing matters more
    }

    if (todo & TODO_NAME_0) {
        todo &= (uint8_t)~TODO_NAME_0;
        name_tries = 0;
        tx_name(0);
    } else if (todo & TODO_NAME_1) {
        todo &= (uint8_t)~TODO_NAME_1;
        name_tries = 0;
        tx_name(1);
    } else if (todo & (TODO_LINK | TODO_PAIR)) {
        const uint8_t pair = (todo & TODO_PAIR) ? 1 : 0;

        todo &= (uint8_t) ~(TODO_LINK | TODO_PAIR);
        link_at = now_ticks();
        tx_short(CMD_LINK, pair, want_link);
    } else if (todo & TODO_USB) {
        todo &= (uint8_t)~TODO_USB;
        link_at = now_ticks();
        tx_short(CMD_USB, 0, 0);
    } else if (todo & TODO_LINGER) {
        todo &= (uint8_t)~TODO_LINGER;
        tx_short(CMD_LINGER, 0, 0);
    } else if (queue_count) {
        if (waking) {
            if ((uint16_t)(now_ticks() - wake_at) < wake_wait) {
                return;
            }
            waking = false;
        } else if (wake_wait != 0 && quiet_s >= wake_idle_s) {
            waking  = true;
            wake_at = now_ticks();
            quiet_s = 0;
            tx_dummy();
            return;
        }
        quiet_s = 0;
        tx_event();
    } else if (repeats && (uint16_t)(now_ticks() - repeat_at) >= REPEAT_TICKS) {
        repeat_at = now_ticks();
        repeats--;
        tx_keys();
    } else if ((todo & TODO_BATTERY) && want_link != RADIO_LINK_USB) {
        todo &= (uint8_t)~TODO_BATTERY;
        tx_short(CMD_BATTERY, battery, 0);
    } else if (ask_due()) {
        ask_at = now_ticks();
        tx_short(CMD_STATUS, 0, 0);
    }
}
