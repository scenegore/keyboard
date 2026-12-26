#pragma once

#include "report.h"
#include "usbhw.h"
#include <stdint.h>
#include <stdbool.h>

enum {
    USB_PROTOCOL_BOOT   = 0,
    USB_PROTOCOL_REPORT = 1,
};

void usb_init(void);
void usb_deinit(void);

void usb_send_report(__xdata report_keyboard_t *report);
void usb_send_nkro(__xdata report_nkro_t *report);
void usb_send_extra(__xdata report_extra_t *report);

bool    usb_is_configured(void);
uint8_t usb_device_state_get_protocol(void);

void usb_wait_for_enumeration(void);

// runs what the USB interrupt defers to the main loop: currently the jump into the ISP bootloader.
void usb_task(void);

// the part of the USB interrupt that does not vary by part; the vector calls it inside its own banking prologue.
void usb_irq_dispatch(void);

extern __bit usb_suspended;

#ifdef CONFIG_ENABLE
// The interrupt fills config_request and raises config_pending; the main loop answers in config_reply
// and lowers it. Until then, further requests are refused.
extern uint8_t       config_request[CONFIG_REQUEST_SIZE];
extern uint8_t       config_reply[CONFIG_REPLY_SIZE];
extern volatile bool config_pending;

// ways to keep EP0 alive, switchable at run time to measure each
#define USB_QUIRK_OVER    1 // clear OVERIF before every OEP0RDY, as the AL66's stock firmware does
#define USB_QUIRK_NO_SOF  2 // no interrupt at every frame, whose flag shares a register with SETUPIF
#define USB_QUIRK_RECOVER 4 // reopen EP0 when a transfer hangs

extern uint8_t usb_quirks;
extern uint8_t usb_stuck_count;
extern uint8_t usb_stuck_state[4]; // USBIF1, USBIF2, EP0CON, stage

void usb_watch(uint16_t now, uint16_t limit);
void usb_set_quirks(uint8_t quirks);
#endif

#if DEBUG == 1
bool usb_console_ready(void);
void usb_console_send(const __xdata uint8_t *data, uint8_t len);
#endif
