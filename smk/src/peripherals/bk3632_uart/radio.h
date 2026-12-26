#pragma once

#include "report.h"
#include <stdbool.h>
#include <stdint.h>

typedef enum {
    RADIO_LINK_24G = 0,
    RADIO_LINK_BT1 = 1,
    RADIO_LINK_BT2 = 2,
    RADIO_LINK_BT3 = 3,
    RADIO_LINK_USB = 0x0A, // radio idle, the keyboard is on the cable
} radio_link_t;

typedef enum {
    RADIO_STATE_NONE         = 0,
    RADIO_STATE_PAIRING      = 1,
    RADIO_STATE_RECONNECTING = 2,
    RADIO_STATE_CONNECTED    = 3,
} radio_state_t;

#define RADIO_BATTERY_UNKNOWN 0xFF

void radio_init(void);
void radio_task(void);

// Around the keyboard's own sleep. Needs the tick running; going to sleep takes about 100 ms.
void radio_sleep(void);
void radio_wake(void);

void radio_set_link(uint8_t link);
void radio_pair(void);

uint8_t radio_link(void);
uint8_t radio_state(void);   // radio_state_t, as last reported for the wanted link
uint8_t radio_battery(void); // percent, or RADIO_BATTERY_UNKNOWN

void radio_send_report(__xdata report_keyboard_t *report);
void radio_send_extra(__xdata report_extra_t *report);

// the radio dozes off when idle: after idle_s without a packet, the next one is announced wait_ms ahead
void radio_set_wake(uint8_t idle_s, uint8_t wait_ms);

// A log of what went over the serial line, for tuning from the computer.
typedef struct {
    uint8_t  what; // command sent, or a radio_trace_t
    uint8_t  value;
    uint16_t at; // systick
} radio_trace_entry_t;

typedef enum {
    RADIO_TRACE_STATUS = 0x80, // value: link << 4 | state, only when it changes
    RADIO_TRACE_READY  = 0x81, // value: P4.7
    RADIO_TRACE_FIRST  = 0x82, // first status after a packet was sent
} radio_trace_t;

#define RADIO_TRACE_SIZE 32

extern radio_trace_entry_t radio_trace[RADIO_TRACE_SIZE];
extern uint8_t             radio_trace_head;

#define RADIO_RAW_SIZE 23

extern uint8_t radio_raw[RADIO_RAW_SIZE];
extern uint8_t radio_raw_len;
extern uint8_t radio_raw_count;
