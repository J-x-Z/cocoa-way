// Position-independent EL1 guest. The host sets x0 to the shared mailbox GPA.
.text
.balign 16
.globl _cw_guest_start, _cw_guest_end
_cw_guest_start:
    ldar w1, [x0]
    add  w2, w1, #1
    add  x3, x0, #4
    stlr w2, [x3]
    hvc  #0x4357
    b    _cw_guest_start
_cw_guest_end:
