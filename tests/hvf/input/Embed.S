.text
.balign 16
.globl _cw_guest_start, _cw_guest_end
_cw_guest_start:
    .incbin "driver.bin"
_cw_guest_end:
