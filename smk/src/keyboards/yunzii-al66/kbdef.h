#pragma once

#include "sh68f90.h"
#include "keycodes.h"
#include <stdint.h>

// Yunzii AL66 V1 (BYK916). Pins were read out of the stock firmware's scan interrupt.

#define MATRIX_ROWS 6
#define MATRIX_COLS 17

// Columns, driven low one at a time: C0-C7 P6.0-P6.7, C8-C10 P5.0-P5.2, C11 P5.7,
// C12 P4.0, C13 P4.2, C14 P4.3, C15 P4.5, C16 P4.6. The RGB LEDs share them.
#define KB_C_P4_MASK (uint8_t)(_P4_0 | _P4_2 | _P4_3 | _P4_5 | _P4_6)
#define KB_C_P5_MASK (uint8_t)(_P5_0 | _P5_1 | _P5_2 | _P5_7)
#define KB_C_P6_MASK (uint8_t)0xFF

#define KB_C_P5_FIRST 8
#define KB_C_P4_FIRST 12

// Rows, inputs with pull-ups: R0-R3 P7.0-P7.3, R4 P5.3, R5 P5.4. No key sits on R0.
#define KB_R_P7_MASK (uint8_t)(_P7_0 | _P7_1 | _P7_2 | _P7_3)
#define KB_R_P5_MASK (uint8_t)(_P5_3 | _P5_4)

// Esc, held while plugging in, goes straight to the ISP bootloader.
#define KB_RESCUE_COL 0
#define KB_RESCUE_ROW 1

// Knob quadrature, inputs with pull-ups
#define KB_ENC_A P0_4
#define KB_ENC_B P0_3

#define KB_OS_SWITCH P7_4 // 1 - Windows, 0 - Mac

// Mode switch, inputs with pull-ups: one is low, or neither for the cable
#define KB_MODE_24G P0_6
#define KB_MODE_BT  P0_7

// Charger: the stock firmware mirrors P4.4 onto P7.6, inverted
#define KB_VBUS_SENSE P4_4
#define KB_CHG_CTL    P7_6
#define KB_CHARGING   P7_7 // low while charging

// LED columns lit between two key sweeps (see tick.c)
#define LED_SUBFRAMES_PER_SCAN 4

enum custom_keycodes {
    AL_MODE = SAFE_RANGE, // next effect
    AL_COLR,              // next colour (solid effect)
    AL_TOGG,              // lights on/off
    AL_UP,
    AL_DOWN,
    AL_FAST,
    AL_SLOW,
    AL_TEST, // red, green, blue, white and off, one per key row; not saved

    AL_BT1, // tap: switch to it, hold: pair
    AL_BT2,
    AL_BT3,
    AL_24G,
    AL_MACRO, // the first of eight
    AL_MACRO_LAST = AL_MACRO + 7,
    AL_KNOB, // the knob's press when it has more than one meaning; never stored

    KB_SAFE_RANGE,
};

uint8_t kb_encoder_take(void);

#define KB_ENC_NONE 0
#define KB_ENC_UP   1
#define KB_ENC_DOWN 2
