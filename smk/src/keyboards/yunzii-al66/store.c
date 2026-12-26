#include "store.h"
#include "flash.h"
#include "layout.h"
#include "settings.h"
#include "watchdog.h"

// Three flash sectors well above the code; checked against the linked size by the build's own limit
// and by tests/test_al66.py. A record is the magic, the image and a checksum.
#define STORE_ADDR   0xE000u
#define SECTOR       512u
#define STORE_MAGIC0 0xA1
#define STORE_MAGIC1 0x68 // the layout's version
#define STORE_HEAD   2u

_Static_assert(sizeof(store_t) == STORE_SIZE, "the settings app relies on this layout");
_Static_assert(STORE_HEAD + STORE_SIZE + 2 <= 3 * SECTOR, "the store outgrew its sectors");

store_t store;

static uint8_t flash_at(uint16_t offset)
{
    return *(const __code uint8_t *)(STORE_ADDR + offset);
}

uint8_t store_read(uint16_t offset)
{
    return offset < STORE_SIZE ? ((__xdata uint8_t *)&store)[offset] : 0;
}

void store_write(uint16_t offset, uint8_t value)
{
    if (offset < STORE_SIZE) {
        ((__xdata uint8_t *)&store)[offset] = value;
    }
}

void store_defaults(bool keep_side)
{
    for (uint16_t i = 0; i < STORE_SIZE; i++) {
        if (!keep_side || i < STORE_SIDE || i >= STORE_SIDE + sizeof(store.side)) {
            store_write(i, 0);
        }
    }

    for (uint8_t l = 0; l < STORE_LAYERS; l++) {
        for (uint8_t r = 0; r < MATRIX_ROWS; r++) {
            for (uint8_t c = 0; c < MATRIX_COLS; c++) {
                store.keymap[l][r][c] = keymaps[l][r][c];
            }
        }
        store.knob[l][0] = KC_VOLU;
        store.knob[l][1] = KC_VOLD;
    }

    for (uint8_t r = 0; r < MATRIX_ROWS; r++) {
        for (uint8_t c = 0; c < MATRIX_COLS; c++) {
            store.colors[r][c][0] = store.colors[r][c][1] = store.colors[r][c][2] = 255;
        }
    }

    store.solid[0] = store.solid[1] = store.solid[2] = 255;
    store.dark_battery = 2;
    store.sleep_minutes = 5;

    store.knob_clicks      = 1;
    store.knob_boost       = 1;
    store.knob_double_time = 25;
    store.knob_hold_time   = 40;

    store.side_mode     = SIDE_FOLLOW;
    store.side_color[0] = store.side_color[1] = store.side_color[2] = 255;
}

static uint16_t checksum(void)
{
    uint16_t sum = 0x55AA;

    for (uint16_t i = 0; i < STORE_SIZE; i++) {
        sum = (uint16_t)((sum << 1) | (sum >> 15)) + store_read(i);
    }
    return sum;
}

void store_load(void)
{
    if (flash_at(0) == STORE_MAGIC0 && flash_at(1) == STORE_MAGIC1) {
        for (uint16_t i = 0; i < STORE_SIZE; i++) {
            store_write(i, flash_at(STORE_HEAD + i));
        }

        const uint16_t sum = checksum();
        if (flash_at(STORE_HEAD + STORE_SIZE) == (uint8_t)sum && flash_at(STORE_HEAD + STORE_SIZE + 1) == (uint8_t)(sum >> 8)) {
            return;
        }
    }

    store_defaults(false);
}

static bool unchanged(void)
{
    if (flash_at(0) != STORE_MAGIC0 || flash_at(1) != STORE_MAGIC1) {
        return false;
    }
    for (uint16_t i = 0; i < STORE_SIZE; i++) {
        if (flash_at(STORE_HEAD + i) != store_read(i)) {
            return false;
        }
    }
    return true;
}

void store_save(void)
{
    if (unchanged()) {
        return;
    }

    settings_save_pre(); // lamps off, tick paused

    for (uint8_t s = 0; s < 3; s++) {
        flash_erase(FLASH_CODE, (uint16_t)(STORE_ADDR + s * SECTOR));
        watchdog_kick();
    }
    for (uint16_t i = 0; i < STORE_SIZE; i++) {
        flash_program_byte(FLASH_CODE, (uint16_t)(STORE_ADDR + STORE_HEAD + i), store_read(i));
        if ((uint8_t)i == 0) {
            watchdog_kick();
        }
    }

    const uint16_t sum = checksum();
    flash_program_byte(FLASH_CODE, STORE_ADDR + STORE_HEAD + STORE_SIZE, (uint8_t)sum);
    flash_program_byte(FLASH_CODE, STORE_ADDR + STORE_HEAD + STORE_SIZE + 1, (uint8_t)(sum >> 8));
    // the magic goes last: a save cut short falls back to the defaults
    flash_program_byte(FLASH_CODE, STORE_ADDR, STORE_MAGIC0);
    flash_program_byte(FLASH_CODE, STORE_ADDR + 1, STORE_MAGIC1);

    settings_save_post();
}

uint16_t layout_keycode(uint8_t layer, uint8_t row, uint8_t col)
{
    if (row == KNOB_ROW && col == KNOB_COL) {
        // decided for all layers at once, so that a press and its release always agree
        for (uint8_t l = 0; l < STORE_LAYERS; l++) {
            if (store.knob_double[l] > KC_TRANSPARENT || store.knob_hold[l] > KC_TRANSPARENT) {
                return AL_KNOB;
            }
        }
    }
    return layer < STORE_LAYERS ? store.keymap[layer][row][col] : KC_NO;
}
