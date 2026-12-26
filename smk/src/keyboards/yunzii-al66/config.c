// Answers the settings app. A request is SEQ, COMMAND and five arguments; the reply repeats SEQ
// and COMMAND, then a result code and data. Reports 8 and 9 on interface 1, see usb.h.
#include "kbdef.h"
#include "radio.h"
#include "store.h"
#include "settings.h"
#include "indicators.h"
#include "report.h"
#include "usb.h"
#include <stdbool.h>
#include <stdint.h>

#define CONFIG_PROTOCOL 4
#define FIRMWARE_VERSION 13

#define CMD_INFO       0x01
#define CMD_READ       0x02 // offset low, high; 24 bytes of store_t
#define CMD_WRITE      0x03 // offset low, high, count (1 or 2), bytes
#define CMD_SAVE       0x04
#define CMD_DEFAULTS   0x05 // not saved until CMD_SAVE
#define CMD_LIGHT      0x06 // effect, brightness, speed, colour; not saved until CMD_SAVE
#define CMD_RADIO_RAW  0x73 // last message from the radio, whatever it was
#define CMD_FINDER     0x75 // 1: only the lamps without a key, in their own colours; 0: normal
#define CMD_USB        0x74 // quirks to use from now on, 0xFF leaves them; counts and state
#define CMD_TRACE      0x70 // from entry
#define CMD_RADIO_KEY  0x71 // tap F13-F24 over the radio
#define CMD_RADIO_WAKE 0x72 // idle seconds, wait in ms

#define RESULT_OK  0
#define RESULT_BAD 1

#define ARG(n) config_request[3 + (n)]
#define OUT(n) config_reply[4 + (n)]

#define TRACE_PER_REPLY 6

extern bool    indicators_finder;
extern volatile uint8_t kb_knob_position;
extern uint8_t matrix[MATRIX_COLS];
extern uint8_t kb_mode(void);
extern uint8_t kb_sleeps;
extern bool    kb_on_cable(void);
extern uint8_t kb_cable_flickers;
extern uint8_t kb_pwm_misses;

static report_keyboard_t test_report;

static uint8_t cmd_info(void)
{
    OUT(0) = CONFIG_PROTOCOL;
    OUT(1) = kb_mode();
    OUT(2) = radio_link();
    OUT(3) = radio_state();
    OUT(4) = radio_battery();
    OUT(5) = kb_on_cable();
    OUT(6) = kb_cable_flickers;
    OUT(7) = kb_pwm_misses;
    OUT(8) = user_settings.led_effect;
    OUT(9) = user_settings.led_brightness;
    OUT(10) = user_settings.led_speed;
    OUT(11) = user_settings.led_color;
    OUT(12) = FIRMWARE_VERSION;
    OUT(13) = (uint8_t)STORE_SIZE;
    OUT(14) = (uint8_t)(STORE_SIZE >> 8);
    OUT(15) = kb_knob_position;
    OUT(16) = (matrix[KNOB_COL] >> KNOB_ROW) & 1;
    OUT(17) = kb_on_cable() && !KB_CHARGING;
    OUT(18) = kb_sleeps;
    return RESULT_OK;
}

static uint16_t offset(void)
{
    return (uint16_t)((uint16_t)ARG(1) << 8 | ARG(0));
}

static uint8_t cmd_read(void)
{
    for (uint8_t i = 0; i < 24; i++) {
        OUT(i) = store_read(offset() + i);
    }
    return offset() < STORE_SIZE ? RESULT_OK : RESULT_BAD;
}

// a held key would be let go under another name, and stay down
static void release_all(void)
{
    if (keyboard_report.keys[0] || keyboard_report.mods) {
        clear_keys();
        clear_mods();
        send_keyboard_report();
    }
}

static uint8_t cmd_write(void)
{
    const uint8_t count = ARG(2);

    if (count < 1 || count > 2 || offset() + count > STORE_SIZE) {
        return RESULT_BAD;
    }
    release_all();
    store_write(offset(), ARG(3));
    if (count == 2) {
        store_write(offset() + 1, ARG(4));
    }
    return RESULT_OK;
}

static uint8_t cmd_light(void)
{
    user_settings.led_effect     = ARG(0);
    user_settings.led_brightness = ARG(1);
    user_settings.led_speed      = ARG(2);
    user_settings.led_color      = ARG(3);
    indicators_validate_settings();
    return RESULT_OK;
}

static uint8_t cmd_radio_raw(void)
{
    OUT(0) = radio_raw_count;
    OUT(1) = radio_raw_len;
    for (uint8_t i = 0; i < RADIO_RAW_SIZE; i++) {
        OUT(2 + i) = radio_raw[i];
    }
    return RESULT_OK;
}

static uint8_t cmd_trace(void)
{
    OUT(0) = radio_trace_head;
    for (uint8_t i = 0; i < TRACE_PER_REPLY; i++) {
        __xdata radio_trace_entry_t *t = &radio_trace[(uint8_t)(ARG(0) + i) & (RADIO_TRACE_SIZE - 1)];
        const uint8_t                o = (uint8_t)(1 + i * 4);

        OUT(o)     = t->what;
        OUT(o + 1) = t->value;
        OUT(o + 2) = (uint8_t)t->at;
        OUT(o + 3) = (uint8_t)(t->at >> 8);
    }
    return RESULT_OK;
}

// only keys that do nothing by themselves
static uint8_t cmd_radio_key(void)
{
    if (ARG(0) < 0x68 || ARG(0) > 0x73) {
        return RESULT_BAD;
    }

    for (uint8_t i = 0; i < KEYBOARD_REPORT_SIZE; i++) {
        test_report.raw[i] = 0;
    }
    test_report.keys[0] = ARG(0);
    radio_send_report(&test_report);
    test_report.keys[0] = 0;
    radio_send_report(&test_report);
    return RESULT_OK;
}

void config_task(void)
{
    if (!config_pending) {
        return;
    }

    uint8_t result = RESULT_BAD;

    for (uint8_t i = 0; i < CONFIG_REPLY_SIZE; i++) {
        config_reply[i] = 0;
    }

    switch (config_request[2]) {
        case CMD_INFO:
            result = cmd_info();
            break;
        case CMD_READ:
            result = cmd_read();
            break;
        case CMD_WRITE:
            result = cmd_write();
            break;
        case CMD_SAVE:
            store_save();
            settings_mark_dirty();
            result = RESULT_OK;
            break;
        case CMD_DEFAULTS:
            release_all();
            store_defaults(true);
            result = RESULT_OK;
            break;
        case CMD_LIGHT:
            result = cmd_light();
            break;
        case CMD_RADIO_RAW:
            result = cmd_radio_raw();
            break;
        case CMD_FINDER:
            indicators_finder = ARG(0);
            result            = RESULT_OK;
            break;
        case CMD_USB:
            OUT(0) = usb_stuck_count;
            for (uint8_t i = 0; i < 4; i++) {
                OUT(1 + i) = usb_stuck_state[i];
            }
            if (ARG(0) != 0xFF) {
                usb_set_quirks(ARG(0));
                usb_stuck_count = 0;
            }
            OUT(5) = usb_quirks;
            result = RESULT_OK;
            break;
        case CMD_TRACE:
            result = cmd_trace();
            break;
        case CMD_RADIO_KEY:
            result = cmd_radio_key();
            break;
        case CMD_RADIO_WAKE:
            radio_set_wake(ARG(0), ARG(1));
            result = RESULT_OK;
            break;
    }

    config_reply[0] = REPORT_ID_REPLY;
    config_reply[2] = config_request[2];
    config_reply[3] = result;
    config_reply[1] = config_request[1]; // last: a matching SEQ says the rest is there
    config_pending  = false;
}
