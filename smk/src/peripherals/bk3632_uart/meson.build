# The same radio family as bk3632, but running Yunzii's firmware, spoken to over EUART0.
wireless_modules += {
    'bk3632_uart' : {
        'src' : files('radio.c'),
        'inc' : [include_directories('.'), inc_peripherals],
        'args' : ['-DRADIO_UART=1'],
    },
}
