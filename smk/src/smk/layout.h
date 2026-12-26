#pragma once

#include "kbdef.h"
#include <stdbool.h>

extern const uint16_t keymaps[][MATRIX_ROWS][MATRIX_COLS];

#ifdef CONFIG_ENABLE
// the board keeps an editable copy
uint16_t layout_keycode(uint8_t layer, uint8_t row, uint8_t col);
#else
#    define layout_keycode(layer, row, col) keymaps[layer][row][col]
#endif

void set_default_layer(uint8_t layer);
