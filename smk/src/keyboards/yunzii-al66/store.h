#pragma once

#include "kbdef.h"
#include <stdbool.h>
#include <stdint.h>

#define STORE_LAYERS      3
#define STORE_MACROS      8
#define STORE_MACRO_STEPS 16

// macro steps are a chord each: modifiers and one key. Two special keys:
#define MACRO_END   0x00 // with no modifiers either
#define MACRO_PAUSE 0xFF // the modifier byte is a time, in 20 ms

typedef struct {
    uint8_t mods;
    uint8_t key;
} macro_step_t;

// The settings app reads and writes this byte by byte: offsets are part of the protocol.
typedef struct {
    uint16_t     keymap[STORE_LAYERS][MATRIX_ROWS][MATRIX_COLS]; // 0
    uint16_t     knob[STORE_LAYERS][2];                          // 612: up, down
    uint8_t      colors[MATRIX_ROWS][MATRIX_COLS][3];            // 624
    macro_step_t macros[STORE_MACROS][STORE_MACRO_STEPS];        // 930
    uint8_t      solid[3];                                       // 1186: the app's own solid colour
    uint8_t      status_light;                                   // 1189: 0 or 1
    uint8_t      dark_battery;                                   // 1190: idle minutes, 0 is never
    uint8_t      dark_cable;                                     // 1191
    uint16_t     knob_double[STORE_LAYERS];                      // 1192: 0 is none
    uint16_t     knob_hold[STORE_LAYERS];                        // 1198
    uint8_t      knob_clicks;                                    // 1204: per step, 1-8
    uint8_t      knob_boost;                                     // 1205: steps per click when turned fast, 1-5
    uint8_t      knob_double_time;                               // 1206: in 10 ms
    uint8_t      knob_hold_time;                                 // 1207: in 10 ms
    uint32_t     side[MATRIX_ROWS];                              // 1208: not used any more
    uint8_t      side_mode;                                      // 1232: SIDE_...
    uint8_t      side_color[3];                                  // 1233
    uint8_t      sleep_minutes;                                  // 1236: idle on battery, 0 is never
    uint8_t      spare;                                          // 1237
} store_t;

#define STORE_SIZE 1238
#define STORE_SIDE 1208

#define SIDE_OFF    0
#define SIDE_FOLLOW 1 // whatever the keys do
#define SIDE_OWN    2 // its own colour, at the keys' brightness

#define KNOB_ROW 1
#define KNOB_COL 15

extern store_t store;

void    store_defaults(bool keep_side); // which lamps are on the sides is a fact, not a choice
void    store_load(void);
void    store_save(void);
uint8_t store_read(uint16_t offset);
void    store_write(uint16_t offset, uint8_t value);

// one past SMK's own effects, whose last value means off
#define FX_PER_KEY  5
#define COLOR_OWN   9
