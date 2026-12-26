# No boot_src: this port keeps the stock ISP bootloader, so there is no full-flash image.
keyboards += {
    'yunzii-al66' : {
        'inc' : include_directories('.'),
        'platform' : 'sh68f90',
        'icp_part' : 'sh68f90a',
        'src' : files(
            'user_matrix.c',
            'user_init.c',
            'user_sleep.c',
            'kb.c',
            'config.c',
            'store.c',
        ),
        'layouts' : {
            'default' : {
                'inc' : include_directories('layouts/default'),
                'src' : files(
                    'layouts/default/indicators.c',
                    'layouts/default/layout.c',
                ),
            },
        },
        'options' : {
            # same IDs as the stock firmware, so sinowisp's yunzii-al66 profile finds either one
            'vendor_id' : '0x258a',
            'product_id' : '0x010c',
            'product' : 'Keyboard',
            'config' : 'true',
            'wireless' : 'bk3632_uart',
            'led_rows' : '6',
            'led_cols' : '17',
            'led_cx2' : '15',
            'led_cy2' : '6',
        },
    },
}
