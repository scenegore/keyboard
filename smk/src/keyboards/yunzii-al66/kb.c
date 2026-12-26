#include "kbdef.h"
#include "kb.h"
#include "host.h"
#include "layout.h"
#include "report.h"
#include "usb.h"
#include "radio.h"
#include "store.h"
#include "settings.h"
#include <stdint.h>
#include <stdbool.h>

extern void backlight_key(uint16_t keycode);
extern void indicators_set_idle(bool idle);
extern void config_task(void);
extern void kb_sleep(void);
extern uint8_t matrix[MATRIX_COLS];

#define LAYER_WIN 0
#define LAYER_MAC 1

// main-loop passes the Win/Mac switch must hold before it counts
#define OS_SWITCH_SETTLE 250

// the same for the mode switch
#define MODE_SWITCH_SETTLE 250

// holding a link key this long pairs it (systick interrupts, about 2.4 to the millisecond)
#define PAIR_HOLD_TICKS 7200

// on battery the lights go out after this long without a key
#define TICKS_PER_SECOND  2400

// how long a macro holds a chord, and rests after it
#define MACRO_TICKS 29 // 12 ms
#define MACRO_NONE  0xFF

#define USB_HANG_TICKS 480 // 200 ms

// the cable sense line flickers: like the stock firmware, believe five equal samples only
#define CABLE_SAMPLES 5
#define CABLE_TICKS   50

typedef enum {
    MODE_USB,
    MODE_24G,
    MODE_BT,
} kb_mode_t;

extern volatile uint16_t systick_ticks;
extern uint8_t           action_layer;

static uint8_t  mode;
static uint8_t  mode_settle;
static uint16_t held_link; // the link key that is down, or 0
static uint16_t held_since;

static uint8_t  idle_seconds;
static uint8_t  idle_minutes;
static uint8_t  awake_seconds;
uint8_t         kb_sleeps; // for the settings app

static uint8_t  macro; // playing, or MACRO_NONE
static uint8_t  macro_step;
static bool     macro_down;
static uint16_t macro_at;
static uint16_t macro_wait;

static uint8_t  knob_down;
static uint8_t  knob_count;
static uint16_t knob_at;
static uint8_t  press_state;
static uint8_t  press_layer;
static uint16_t press_at;

static void press_key(bool pressed);
static uint16_t second_at;

static bool     cable;
static uint8_t  cable_count;
static uint16_t cable_at;
uint8_t         kb_cable_flickers; // odd samples seen, for the settings app

static uint8_t os_layer;
static uint8_t os_settle;

static uint8_t os_switch_read(void)
{
    return KB_OS_SWITCH ? LAYER_WIN : LAYER_MAC;
}

static uint8_t mode_switch_read(void)
{
    if (!KB_MODE_24G) {
        return MODE_24G;
    }
    return KB_MODE_BT ? MODE_USB : MODE_BT;
}

static uint8_t bt_slot(void)
{
    const uint8_t slot = user_settings.rf_link;

    return (slot >= RADIO_LINK_BT1 && slot <= RADIO_LINK_BT3) ? slot : RADIO_LINK_BT1;
}

static void mode_apply(void)
{
    radio_set_link(mode == MODE_USB ? RADIO_LINK_USB : mode == MODE_24G ? RADIO_LINK_24G : bt_slot());
}

static uint16_t ticks(void)
{
    uint16_t t;
    __critical
    {
        t = systick_ticks;
    }
    return t;
}

static void mode_task(void)
{
    const uint8_t now = mode_switch_read();

    if (now == mode) {
        mode_settle = 0;
    } else if (++mode_settle >= MODE_SWITCH_SETTLE) {
        mode_settle = 0;

        // nothing may stay held down on the host being left
        clear_keys();
        clear_mods();
        host_consumer_send(0);
        send_keyboard_report();

        mode = now;
        mode_apply();
    }

    // with Fn let go first, the link key's release arrives as another key's
    if (action_layer == 0) {
        held_link = 0;
    }

    if (held_link && (uint16_t)(ticks() - held_since) >= PAIR_HOLD_TICKS) {
        held_link = 0;
        radio_pair();
    }
}

static void cable_task(void)
{
    if ((uint16_t)(ticks() - cable_at) < CABLE_TICKS) {
        return;
    }
    cable_at = ticks();

    if ((bool)KB_VBUS_SENSE == cable) {
        cable_count = 0;
        return;
    }
    if (kb_cable_flickers < 255) {
        kb_cable_flickers++;
    }
    if (++cable_count >= CABLE_SAMPLES) {
        cable_count = 0;
        cable       = !cable;
    }
}

bool kb_on_cable(void)
{
    return cable;
}

uint8_t kb_mode(void)
{
    return mode;
}

// On battery, and never with anything held down. Woken by something that was no key after all, it
// goes back to sleep in a moment.
static bool sleep_due(void)
{
    if (cable || KB_VBUS_SENSE || store.sleep_minutes == 0 || idle_minutes < store.sleep_minutes || awake_seconds < 2 || macro != MACRO_NONE) {
        return false;
    }
    for (uint8_t c = 0; c < MATRIX_COLS; c++) {
        if (matrix[c]) {
            return false;
        }
    }
    return true;
}

static void idle_task(void)
{
    if ((uint16_t)(ticks() - second_at) >= TICKS_PER_SECOND) {
        second_at += TICKS_PER_SECOND;
        if (awake_seconds < 255) {
            awake_seconds++;
        }
        if (++idle_seconds >= 60) {
            idle_seconds = 0;
            if (idle_minutes < 255) {
                idle_minutes++;
            }
        }
    }

    const uint8_t limit = cable ? store.dark_cable : store.dark_battery;
    indicators_set_idle(limit != 0 && idle_minutes >= limit);

    if (sleep_due()) {
        indicators_set_idle(true); // stays dark unless a key turns up
        kb_sleep();
        kb_sleeps++;
        second_at     = ticks();
        awake_seconds = 0;
    }
}

static void idle_reset(void)
{
    idle_seconds = 0;
    idle_minutes = 0;
}

static void macro_task(void)
{
    if (macro == MACRO_NONE || (uint16_t)(ticks() - macro_at) < macro_wait) {
        return;
    }

    __xdata macro_step_t *s = &store.macros[macro][macro_step];

    if (macro_down) {
        macro_down = false;
        del_key(s->key);
        del_mods(s->mods);
        send_keyboard_report();
        macro_step++;
    } else if (macro_step >= STORE_MACRO_STEPS || (s->key == MACRO_END && s->mods == 0)) {
        macro = MACRO_NONE;
        return;
    } else if (s->key == MACRO_PAUSE) {
        macro_at   = ticks();
        macro_wait = (uint16_t)s->mods * 48;
        macro_step++;
        return;
    } else {
        macro_down = true;
        add_mods(s->mods);
        if (s->key) {
            add_key(s->key);
        }
        send_keyboard_report();
    }

    macro_at   = ticks();
    macro_wait = MACRO_TICKS;
}

static void macro_start(uint8_t n)
{
    if (macro == MACRO_NONE) {
        macro      = n;
        macro_step = 0;
        macro_down = false;
        macro_at   = ticks();
        macro_wait = 0;
    }
}

static void link_key(uint16_t keycode, bool pressed)
{
    held_link = 0;

    // each key only works in its own position of the switch, as in the stock firmware
    if (!pressed || mode != (keycode == AL_24G ? MODE_24G : MODE_BT)) {
        return;
    }

    if (keycode != AL_24G) {
        user_settings.rf_link = (uint8_t)(keycode - AL_BT1 + RADIO_LINK_BT1);
        settings_mark_dirty();
        mode_apply();
    }

    held_link  = keycode;
    held_since = ticks();
}

void kb_init(void)
{
    mode        = MODE_USB;
    mode_settle = 0;
    held_link   = 0;

    store_load();
    macro        = MACRO_NONE;
    press_state  = 0;
    knob_count   = 0;
    idle_seconds = 0;
    idle_minutes = 0;
    second_at    = 0;
    awake_seconds = 0;
    kb_sleeps    = 0;

    cable             = KB_VBUS_SENSE;
    cable_count       = 0;
    cable_at          = 0;
    kb_cable_flickers = 0;
    radio_init();

    os_settle = 0;
    os_layer  = os_switch_read();
    set_default_layer(os_layer);
}

void kb_update_switches(void)
{
    cable_task();
    KB_CHG_CTL = !cable;

    if (os_switch_read() == os_layer) {
        os_settle = 0;
        return;
    }

    if (++os_settle < OS_SWITCH_SETTLE) {
        return;
    }

    os_settle = 0;
    os_layer  = os_switch_read();
    set_default_layer(os_layer);
}

bool kb_process_record(uint16_t keycode, bool key_pressed)
{
    idle_reset();

    if (keycode == AL_KNOB) {
        press_key(key_pressed);
        return false;
    }

    if (keycode >= AL_MACRO && keycode <= AL_MACRO_LAST) {
        if (key_pressed) {
            macro_start((uint8_t)(keycode - AL_MACRO));
        }
        return false;
    }

    if (keycode >= AL_BT1 && keycode <= AL_24G) {
        link_key(keycode, key_pressed);
        return false;
    }

    if (keycode < AL_MODE || keycode > AL_TEST) {
        return true;
    }

    if (key_pressed) {
        backlight_key(keycode);
    }
    return false;
}

// taps any key or shortcut for the knob
static void knob_tap(uint16_t code)
{
    if (code <= KC_TRANSPARENT || !kb_process_record(code, true)) {
        return;
    }
    if (IS_CONSUMER_KEYCODE(code)) {
        host_consumer_send(keycode_to_consumer((uint8_t)code));
        host_consumer_send(0);
    } else if (IS_BASIC_KEYCODE(code)) {
        add_key((uint8_t)code);
        send_keyboard_report();
        del_key((uint8_t)code);
        send_keyboard_report();
    }
}

static uint8_t knob_layer(void)
{
    const uint8_t layer = action_layer ? action_layer : os_layer;
    return layer < STORE_LAYERS ? layer : 0;
}

#define KNOB_FAST_TICKS 96 // 40 ms between clicks

static void knob_turn(uint8_t down)
{
    const uint16_t now  = ticks();
    const bool     fast = (uint16_t)(now - knob_at) < KNOB_FAST_TICKS && down == knob_down;

    idle_reset();
    if (down != knob_down) {
        knob_count = 0;
    }
    knob_down = down;
    knob_at   = now;

    if (++knob_count < store.knob_clicks) {
        return;
    }
    knob_count = 0;

    uint8_t steps = fast ? store.knob_boost : 1;
    if (steps < 1 || steps > 5) {
        steps = 1;
    }
    while (steps--) {
        knob_tap(store.knob[knob_layer()][down]);
    }
}

// Presses: single, double and hold. Only the ones in use cost any waiting.
#define PRESS_NONE   0
#define PRESS_DOWN   1
#define PRESS_AGAIN  2 // let go once, a second press may follow
#define PRESS_DONE   3 // acted on, waiting to be let go

static uint16_t press_code(uint8_t which)
{
    uint16_t code = store.keymap[press_layer][KNOB_ROW][KNOB_COL];

    if (which == 0) {
        return code == KC_TRANSPARENT ? store.keymap[os_layer][KNOB_ROW][KNOB_COL] : code;
    }
    return which == 1 ? store.knob_double[press_layer] : store.knob_hold[press_layer];
}

static void press_key(bool pressed)
{
    if (pressed) {
        if (press_state == PRESS_AGAIN) {
            press_state = PRESS_DONE;
            knob_tap(press_code(1));
        } else {
            press_state = PRESS_DOWN;
            press_layer = knob_layer();
            press_at    = ticks();
        }
    } else if (press_state == PRESS_DOWN) {
        if (press_code(1) > KC_TRANSPARENT) {
            press_state = PRESS_AGAIN;
            press_at    = ticks();
        } else {
            press_state = PRESS_NONE;
            knob_tap(press_code(0));
        }
    } else {
        press_state = PRESS_NONE;
    }
}

static void press_task(void)
{
    const uint16_t passed = (uint16_t)(ticks() - press_at);

    if (press_state == PRESS_DOWN && press_code(2) > KC_TRANSPARENT && passed >= (uint16_t)store.knob_hold_time * 24) {
        press_state = PRESS_DONE;
        knob_tap(press_code(2));
    } else if (press_state == PRESS_AGAIN && passed >= (uint16_t)store.knob_double_time * 24) {
        press_state = PRESS_NONE;
        knob_tap(press_code(0));
    }
}

void kb_update(void)
{
    mode_task();
    radio_task();
    idle_task();
    macro_task();
    press_task();
    config_task();
    usb_watch(ticks(), USB_HANG_TICKS);

    switch (kb_encoder_take()) {
        case KB_ENC_UP:
            knob_turn(0);
            break;
        case KB_ENC_DOWN:
            knob_turn(1);
            break;
    }
}

void kb_send_report(__xdata report_keyboard_t *report)
{
    if (mode != MODE_USB) {
        radio_send_report(report);
        return;
    }
    usb_send_report(report);
}

void kb_send_nkro(__xdata report_nkro_t *report)
{
    if (mode != MODE_USB) {
        return; // never built: NKRO is off
    }
    usb_send_nkro(report);
}

void kb_send_extra(__xdata report_extra_t *report)
{
    if (mode != MODE_USB) {
        radio_send_extra(report);
        return;
    }
    usb_send_extra(report);
}
