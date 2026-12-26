#include "kbdef.h"
#include "gpio.h"
#include "user_matrix.h"

static const __code uint8_t col_masks[MATRIX_COLS] = {
    _P6_0, _P6_1, _P6_2, _P6_3, _P6_4, _P6_5, _P6_6, _P6_7, // P6
    _P5_0, _P5_1, _P5_2, _P5_7,                             // P5
    _P4_0, _P4_2, _P4_3, _P4_5, _P4_6,                      // P4
};

static uint8_t          enc_history;
static bool             enc_primed;
static volatile uint8_t enc_event;
volatile uint8_t        kb_knob_position; // clicks right minus clicks left, for the settings app to draw

void user_matrix_cols_deselect_all(void)
{
    GPIO_HIGH(4, KB_C_P4_MASK);
    GPIO_HIGH(5, KB_C_P5_MASK);
    GPIO_HIGH(6, KB_C_P6_MASK);
}

void user_matrix_col_select(uint8_t col)
{
    const uint8_t mask = col_masks[col];

    if (col < KB_C_P5_FIRST) {
        GPIO_LOW(6, mask);
    } else if (col < KB_C_P4_FIRST) {
        GPIO_LOW(5, mask);
    } else {
        GPIO_LOW(4, mask);
    }
}

void user_matrix_col_deselect(uint8_t col)
{
    const uint8_t mask = col_masks[col];

    if (col < KB_C_P5_FIRST) {
        GPIO_HIGH(6, mask);
    } else if (col < KB_C_P4_FIRST) {
        GPIO_HIGH(5, mask);
    } else {
        GPIO_HIGH(4, mask);
    }
}

uint8_t user_matrix_read_rows(void)
{
    return (uint8_t)((P7 & KB_R_P7_MASK) | ((uint8_t)(P5 & KB_R_P5_MASK) << 1) | 0xC0);
}

// Runs after every sweep, in the tick interrupt. The knob rests at 00 and 11, and the stock
// firmware reports a step on the second edge into either, which also rejects contact bounce.
void user_matrix_scan_post(void)
{
    const uint8_t now = (uint8_t)((KB_ENC_A ? 1 : 0) | (KB_ENC_B ? 2 : 0));

    if (!enc_primed) {
        enc_primed  = true;
        enc_history = (uint8_t)(now | (now << 2) | (now << 4));
        return;
    }

    if (now == (enc_history & 0x03)) {
        return;
    }

    enc_history = (uint8_t)(((enc_history << 2) & 0x3C) | now);

    if (enc_history == 0x07 || enc_history == 0x38) {
        enc_event = KB_ENC_UP;
        kb_knob_position++;
    } else if (enc_history == 0x0B || enc_history == 0x34) {
        enc_event = KB_ENC_DOWN;
        kb_knob_position--;
    }
}

uint8_t kb_encoder_take(void)
{
    uint8_t event;

    __critical
    {
        event     = enc_event;
        enc_event = KB_ENC_NONE;
    }

    return event;
}
