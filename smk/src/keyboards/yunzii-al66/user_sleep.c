#include "kbdef.h"
#include "user_init.h"
#include "user_sleep.h"
#include "user_matrix.h"
#include "indicators.h"
#include "power.h"
#include "extint.h"
#include "tick.h"
#include "gpio.h"
#include "radio.h"

// Every pin as the stock firmware leaves it for its sleep on battery [81AC, 9D0F], so that nothing
// draws current: lamps off at their supply, switches held low, and all key columns low, so that any
// key pulls its row down. The rows are the INT4 inputs, the only thing that ends the sleep.
// The knob's contacts are held low as well; the stock firmware leaves their pull-ups on.
static void park_pins(void)
{
    GPIO_PULLUP_WRITE(0, 0);
    GPIO_WRITE(0, _P0_2 | _P0_5);
    GPIO_DIR_WRITE(0, (uint8_t)~_P0_2);

    GPIO_WRITE(1, 0);
    GPIO_WRITE(2, 0);
    GPIO_WRITE(3, 0);
    GPIO_WRITE(4, 0);
    GPIO_WRITE(5, 0);
    GPIO_WRITE(6, 0);

    GPIO_PULLUP_WRITE(7, 0x4F);
    GPIO_WRITE(7, 0);
    GPIO_DIR_WRITE(7, _P7_4 | _P7_6 | _P7_7);
}

// Returns once a key is pressed. Only for use on battery: USB is let go of.
void kb_sleep(void)
{
    radio_sleep();

    tick_pause();
    indicators_pwm_disable();

    const uint8_t interrupts = (uint8_t)(IEN1 & ~_ES0);

    park_pins();
    extint_wake_arm();

    // a key that is already down would not make an edge any more
    if (user_matrix_read_rows() == 0xFF) {
        power_enter_powerdown(POWERDOWN_RELEASE_USB);
    }

    extint_wake_disable();
    EXF0 = 0;
    IENC = 0;
    IEN1 |= interrupts;

    user_gpio_init();
    indicators_pwm_enable();
    tick_resume();
    radio_wake();
}

#ifdef SLEEP_ENABLE

// SMK's own sleep, by USB suspend or its idle count, is not used: kb.c decides
user_sleep_mode_t user_sleep_supported(void)
{
    return USER_SLEEP_NONE;
}

void user_sleep_prepare(void) {}
void user_sleep_wake(void) {}

#endif // SLEEP_ENABLE
