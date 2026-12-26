#include "indicators.h"
#include "kbdef.h"
#include "gpio.h"
#include "pwm.h"
#include "settings.h"
#include "led_effect.h"
#include "user_led.h"
#include "user_matrix.h"
#include "tick.h"
#include "store.h"
#include "radio.h"

#include LED_GEOMETRY_HEADER
_Static_assert(LED_GEOMETRY_ROWS == MATRIX_ROWS && LED_GEOMETRY_COLS == MATRIX_COLS, "generated LED geometry size does not match the key matrix");

// PWM, period and duty offsets are the stock firmware's: a lamp is lit from count BASE to
// BASE + 4 * level, the bases staggered by one count across the 18 lines.
#define LED_PWM_PERIOD 1200
#define LED_PWM_CLOCK  1
#define LED_LEVEL_MAX  250 // the last base, 0xC5, + 4 * 250 still ends inside the period

// Each column must get the same number of whole PWM pulses (100 us each), or it blinks whenever
// an interrupt delays the tick. The tick is set to land in the middle of the third pulse, and the
// column is then held until that pulse ends, so 50 us of jitter either way changes nothing.
#define PWM_PERIOD_FLAG 0x20
#define LIT_TICK_RELOAD 0xFE0C // 250 us of Timer2 at 2 MHz

#define LED_CON_MAIN (uint8_t)(PWM_MODE_ENABLE | PWM_SS | LED_PWM_CLOCK)

#define BRIGHTNESS_STEPS   5
#define BRIGHTNESS_DEFAULT 1
#define SPEED_STEPS        4
#define SPEED_DEFAULT      1
#define COLOR_WHITE        0
#define COLOR_STEPS        9 // white, then eight stops around the wheel

static const __code uint8_t brightness_levels[BRIGHTNESS_STEPS] = {30, 70, 120, 180, LED_LEVEL_MAX};
static const __code uint8_t speed_steps[SPEED_STEPS]            = {1, 2, 4, 8};

// Lamps that sit under a key, one bit per column. Everything else is a status light on this
// board, and stays dark.
static const __code uint32_t lit_columns[MATRIX_ROWS] = {
    0x00000, // no keys
    0x03FFF, // C0-C13
    0x0BFFF, // C0-C13, C15
    0x0AFFF, // C0-C11, C13, C15
    0x0E7FF, // C0-C10, C13-C15
    0x0E327, // C0-C2, C5, C8, C9, C13-C15
};

bool indicators_finder; // set by the settings app while it looks for the side lamps

// The case has four lamps along each side, on row 0: C0-C3 left and C12-C15 right, back to front.
// Their red and green are swapped. Each does what the key next to it does.
#define SIDE_LAMPS 0x0F00Fu
#define SIDE_LEFT  0
#define SIDE_RIGHT 15

static const __code uint8_t side_rows[2][4] = {
    {1, 2, 4, 5}, // Esc, Tab, Shift, Ctrl
    {2, 3, 4, 5}, // Del, PgUp, PgDn, Right
};

static uint8_t fb[MATRIX_COLS][MATRIX_ROWS][3];

static uint8_t lit_col; // tick interrupt only
static bool    running;
static bool    lit; // a column is on, tick interrupt only
uint8_t        kb_pwm_misses; // pulses whose end was not seen, for the settings app

static uint8_t regen_col;
static uint8_t regen_row;
static uint8_t phase;
static bool    lights_off;
static bool    test_pattern;
static volatile bool idle_dark; // all lamps at once, by leaving the PWM off

void indicators_apply_defaults(void)
{
    user_settings.led_effect     = FX_SOLID;
    user_settings.led_brightness = BRIGHTNESS_DEFAULT;
    user_settings.led_speed      = SPEED_DEFAULT;
    user_settings.led_color      = COLOR_WHITE;
}

void indicators_validate_settings(void)
{
    if ((user_settings.led_effect > FX_OFF && user_settings.led_effect != FX_PER_KEY) || user_settings.led_brightness >= BRIGHTNESS_STEPS || user_settings.led_speed >= SPEED_STEPS || user_settings.led_color > COLOR_OWN) {
        indicators_apply_defaults();
    }
}

#define LED_LINE(pwm, base, value) SET_PWM_DUTY_2(pwm, (uint16_t)((base) + ((uint16_t)(value) << 2)))
#define LED_LINE_INIT(pwm, base)   SET_PWM_DUTY(pwm, (uint16_t)(base), (uint16_t)(base))

void indicators_init(void)
{
    lit           = false;
    kb_pwm_misses = 0;

    PWM0PERDH = (uint8_t)(LED_PWM_PERIOD >> 8);
    PWM0PERDL = (uint8_t)LED_PWM_PERIOD;
    PWM1PERDH = (uint8_t)(LED_PWM_PERIOD >> 8);
    PWM1PERDL = (uint8_t)LED_PWM_PERIOD;
    PWM2PERDH = (uint8_t)(LED_PWM_PERIOD >> 8);
    PWM2PERDL = (uint8_t)LED_PWM_PERIOD;

    LED_LINE_INIT(PWM20, 0xB4);
    LED_LINE_INIT(PWM21, 0xB5);
    LED_LINE_INIT(PWM22, 0xB6);
    LED_LINE_INIT(PWM23, 0xB7);
    LED_LINE_INIT(PWM24, 0xB8);
    LED_LINE_INIT(PWM25, 0xB9);
    LED_LINE_INIT(PWM10, 0xBA);
    LED_LINE_INIT(PWM11, 0xBB);
    LED_LINE_INIT(PWM12, 0xBC);
    LED_LINE_INIT(PWM13, 0xBD);
    LED_LINE_INIT(PWM14, 0xBE);
    LED_LINE_INIT(PWM15, 0xBF);
    LED_LINE_INIT(PWM03, 0xC0);
    LED_LINE_INIT(PWM04, 0xC1);
    LED_LINE_INIT(PWM05, 0xC2);
    LED_LINE_INIT(PWM00, 0xC3);
    LED_LINE_INIT(PWM01, 0xC4);
    LED_LINE_INIT(PWM02, 0xC5);
}

void indicators_set_idle(bool idle)
{
    idle_dark = idle;
}

void indicators_start(void)
{
    running = true;
}

static void finish_pulse(void);

// off unless asked for in the settings app: white on the cable, green on 2.4G, blue on Bluetooth
#define STATUS_ROW 5
#define STATUS_COL 6

static void render_status(uint8_t out[3])
{
    const uint8_t link = radio_link();

    if (!store.status_light) {
        return;
    }
    if (link == RADIO_LINK_USB) {
        out[0] = out[1] = out[2] = 30;
    } else {
        out[link == RADIO_LINK_24G ? 1 : 2] = 60;
    }
}

static void render_lamp(uint8_t row, uint8_t col, bool side, uint8_t out[3])
{
    out[0] = out[1] = out[2] = 0;

    const bool key  = (lit_columns[row] >> col) & 1;

    if (indicators_finder) {
        if (!key) {
            out[0] = store.colors[row][col][0] >> 1;
            out[1] = store.colors[row][col][1] >> 1;
            out[2] = store.colors[row][col][2] >> 1;
        }
        return;
    }

    if (!key && !side) {
        if (row == STATUS_ROW && col == STATUS_COL) {
            render_status(out);
        }
        return;
    }
    if (side && store.side_mode == SIDE_OFF) {
        return;
    }

    if (test_pattern) {
        if (row == 4) {
            out[0] = out[1] = out[2] = 70;
        } else if (row < 4) {
            out[row - 1] = 120;
        }
        return;
    }

    if (lights_off || user_settings.led_effect == FX_OFF) {
        return;
    }

    const uint8_t level = brightness_levels[user_settings.led_brightness];

    if ((side && store.side_mode == SIDE_OWN) || user_settings.led_effect == FX_PER_KEY || (user_settings.led_effect == FX_SOLID && user_settings.led_color != COLOR_WHITE)) {
        if (side && store.side_mode == SIDE_OWN) {
            out[0] = store.side_color[0];
            out[1] = store.side_color[1];
            out[2] = store.side_color[2];
        } else if (user_settings.led_effect == FX_PER_KEY) {
            out[0] = store.colors[row][col][0];
            out[1] = store.colors[row][col][1];
            out[2] = store.colors[row][col][2];
        } else if (user_settings.led_color == COLOR_OWN) {
            out[0] = store.solid[0];
            out[1] = store.solid[1];
            out[2] = store.solid[2];
        } else {
            led_color_wheel((uint8_t)((user_settings.led_color - 1) << 5), out);
        }
        for (uint8_t i = 0; i < 3; i++) {
            out[i] = (uint8_t)(((uint16_t)out[i] * level) >> 8);
        }
        return;
    }

    led_effect_rgb((led_effect_t)user_settings.led_effect, row, col, phase, level, out);
}

static void render_cell(uint8_t row, uint8_t col, uint8_t out[3])
{
    if (row != 0 || indicators_finder || !((SIDE_LAMPS >> col) & 1)) {
        render_lamp(row, col, false, out);
        return;
    }

    const uint8_t right = col >= 12;
    uint8_t       lamp[3];

    render_lamp(side_rows[right][col & 3], right ? SIDE_RIGHT : SIDE_LEFT, true, lamp);
    out[0] = lamp[1];
    out[1] = lamp[0];
    out[2] = lamp[2];
}

// a few lamps per main-loop pass, so key handling is never held up
void indicators_render(void)
{
    uint8_t rgb[3];

    render_cell(regen_row, regen_col, rgb);
    fb[regen_col][regen_row][0] = rgb[0];
    fb[regen_col][regen_row][1] = rgb[1];
    fb[regen_col][regen_row][2] = rgb[2];

    if (++regen_row >= MATRIX_ROWS) {
        regen_row = 0;
        if (++regen_col >= MATRIX_COLS) {
            regen_col = 0;
            phase     = (uint8_t)(phase + speed_steps[user_settings.led_speed]);
        }
    }
}

void indicators_pre_update(void)
{
    indicators_pwm_disable();
    user_matrix_cols_deselect_all();
}

bool indicators_update_step(keyboard_state_t *keyboard, uint8_t current_step)
{
    keyboard;
    current_step;

    __xdata uint8_t *c = &fb[lit_col][0][0];

    LED_LINE(PWM21, 0xB5, c[0]);
    LED_LINE(PWM20, 0xB4, c[1]);
    LED_LINE(PWM22, 0xB6, c[2]);
    LED_LINE(PWM24, 0xB8, c[3]);
    LED_LINE(PWM23, 0xB7, c[4]);
    LED_LINE(PWM25, 0xB9, c[5]);
    LED_LINE(PWM11, 0xBB, c[6]);
    LED_LINE(PWM10, 0xBA, c[7]);
    LED_LINE(PWM12, 0xBC, c[8]);
    LED_LINE(PWM14, 0xBE, c[9]);
    LED_LINE(PWM13, 0xBD, c[10]);
    LED_LINE(PWM15, 0xBF, c[11]);
    LED_LINE(PWM04, 0xC1, c[12]);
    LED_LINE(PWM03, 0xC0, c[13]);
    LED_LINE(PWM05, 0xC2, c[14]);
    LED_LINE(PWM01, 0xC4, c[15]);
    LED_LINE(PWM00, 0xC3, c[16]);
    LED_LINE(PWM02, 0xC5, c[17]);

    user_matrix_col_select(lit_col);

    if (++lit_col >= MATRIX_COLS) {
        lit_col = 0;
        return true;
    }
    return false;
}

void indicators_post_update(void)
{
    indicators_pwm_enable();

    if (running && !idle_dark) {
        lit    = true;
        TR2    = 0;
        RCAP2H = (uint8_t)(LIT_TICK_RELOAD >> 8);
        RCAP2L = (uint8_t)LIT_TICK_RELOAD;
        TH2    = (uint8_t)(LIT_TICK_RELOAD >> 8);
        TL2    = (uint8_t)LIT_TICK_RELOAD;
        TR2    = 1;
    }
}

static void finish_pulse(void)
{
    uint8_t tries = 255; // some 150 us

    lit      = false;
    PWM00CON = LED_CON_MAIN; // writes the flag low
    while (!(PWM00CON & PWM_PERIOD_FLAG)) {
        if (--tries == 0) {
            if (kb_pwm_misses < 255) {
                kb_pwm_misses++;
            }
            return;
        }
    }
}

void indicators_pwm_enable(void)
{
    if (!running || idle_dark) {
        return;
    }

    PWM01CON = PWM_SS;
    PWM02CON = PWM_SS;
    PWM03CON = PWM_SS;
    PWM04CON = PWM_SS;
    PWM05CON = PWM_SS;
    PWM11CON = PWM_SS;
    PWM12CON = PWM_SS;
    PWM13CON = PWM_SS;
    PWM14CON = PWM_SS;
    PWM15CON = PWM_SS;
    PWM21CON = PWM_SS;
    PWM22CON = PWM_SS;
    PWM23CON = PWM_SS;
    PWM24CON = PWM_SS;
    PWM25CON = PWM_SS;
    PWM00CON = LED_CON_MAIN;
    PWM10CON = LED_CON_MAIN;
    PWM20CON = LED_CON_MAIN;
}

// hands the pins back to the ports, whose latches are low: dark
void indicators_pwm_disable(void)
{
    if (lit) {
        finish_pulse();
    }

    PWM00CON = PWM_CON_OFF;
    PWM10CON = PWM_CON_OFF;
    PWM20CON = PWM_CON_OFF;
    PWM01CON = PWM_CON_OFF;
    PWM02CON = PWM_CON_OFF;
    PWM03CON = PWM_CON_OFF;
    PWM04CON = PWM_CON_OFF;
    PWM05CON = PWM_CON_OFF;
    PWM11CON = PWM_CON_OFF;
    PWM12CON = PWM_CON_OFF;
    PWM13CON = PWM_CON_OFF;
    PWM14CON = PWM_CON_OFF;
    PWM15CON = PWM_CON_OFF;
    PWM21CON = PWM_CON_OFF;
    PWM22CON = PWM_CON_OFF;
    PWM23CON = PWM_CON_OFF;
    PWM24CON = PWM_CON_OFF;
    PWM25CON = PWM_CON_OFF;
}

// the CPU stalls while the flash erases: do not leave one column lit for that long
void settings_save_pre(void)
{
    tick_pause();
    indicators_pwm_disable();
    user_matrix_cols_deselect_all();
}

void settings_save_post(void)
{
    tick_resume();
}

void backlight_key(uint16_t keycode)
{
    if (keycode == AL_TEST) {
        test_pattern = !test_pattern;
        return;
    }
    if (keycode == AL_TOGG) {
        lights_off = !lights_off;
        return;
    }

    lights_off   = false;
    test_pattern = false;

    switch (keycode) {
        case AL_MODE:
            if (++user_settings.led_effect >= FX_COUNT) {
                user_settings.led_effect = 0;
            }
            break;
        case AL_COLR:
            user_settings.led_effect = FX_SOLID;
            if (++user_settings.led_color >= COLOR_STEPS) {
                user_settings.led_color = COLOR_WHITE;
            }
            break;
        case AL_UP:
            if (user_settings.led_brightness < BRIGHTNESS_STEPS - 1) {
                user_settings.led_brightness++;
            }
            break;
        case AL_DOWN:
            if (user_settings.led_brightness > 0) {
                user_settings.led_brightness--;
            }
            break;
        case AL_FAST:
            if (user_settings.led_speed < SPEED_STEPS - 1) {
                user_settings.led_speed++;
            }
            break;
        case AL_SLOW:
            if (user_settings.led_speed > 0) {
                user_settings.led_speed--;
            }
            break;
    }

    settings_mark_dirty();
}
