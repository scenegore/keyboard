#include "kbdef.h"
#include "user_init.h"
#include "user_matrix.h"
#include "gpio.h"
#include "delay.h"
#include "isp.h"

static void rescue_check(void)
{
    user_matrix_col_select(KB_RESCUE_COL);
    delay_us(50);
    const uint8_t first = user_matrix_read_rows();
    delay_ms(5);
    const uint8_t second = user_matrix_read_rows();
    user_matrix_col_deselect(KB_RESCUE_COL);

    if (!((first | second) & (1 << KB_RESCUE_ROW))) {
        isp_jump();
    }
}

void user_init(void)
{
    user_gpio_init();

    // before USB, the tick and the settings, so that a fault in any of them stays recoverable
    rescue_check();
}

// Same pin directions as the stock firmware. Levels go in before directions so nothing glitches.
void user_gpio_init(void)
{
    // P0.2 wakes the radio when low, P0.5 is raised by the stock firmware for sleep
    GPIO_WRITE(0, _P0_2);
    // P1-P3 source the RGB rows: low is dark
    GPIO_WRITE(1, 0);
    GPIO_WRITE(2, 0);
    GPIO_WRITE(3, 0);
    GPIO_WRITE(4, KB_C_P4_MASK);
    GPIO_WRITE(5, KB_C_P5_MASK);
    GPIO_WRITE(6, KB_C_P6_MASK);
    GPIO_WRITE(7, 0);

    GPIO_PULLUP_WRITE(0, 0xF8);
    GPIO_PULLUP_WRITE(1, 0);
    GPIO_PULLUP_WRITE(2, 0);
    GPIO_PULLUP_WRITE(3, 0);
    GPIO_PULLUP_WRITE(4, 0x6F);
    // unlike stock, P5.5 (the radio's UART TX) is pulled up: the UART is off, and the line idles high
    GPIO_PULLUP_WRITE(5, 0xBF);
    GPIO_PULLUP_WRITE(6, 0xFF);
    GPIO_PULLUP_WRITE(7, 0xDF);

    GPIO_DIR_WRITE(0, _P0_2 | _P0_5);
    GPIO_DIR_WRITE(1, 0x3F);
    GPIO_DIR_WRITE(2, 0x3F);
    GPIO_DIR_WRITE(3, 0x3F);
    GPIO_DIR_WRITE(4, KB_C_P4_MASK);
    GPIO_DIR_WRITE(5, KB_C_P5_MASK);
    GPIO_DIR_WRITE(6, KB_C_P6_MASK);
    GPIO_DIR_WRITE(7, _P7_6);
}
