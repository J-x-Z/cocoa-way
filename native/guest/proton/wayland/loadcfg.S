/* PE32+ load configuration for the two static link views. Field locations
 * checked against e60892cc include/winnt.h and tools/winebuild/spec32.c. */
.section .rdata,"dr"
.balign 8
.globl _load_config_used
_load_config_used:
.long 0x140
#ifdef __arm64ec__
.space 0x70-4
.xword __guard_check_icall_fptr
.xword __guard_dispatch_icall_fptr
.space 0x90-0x80
.long __guard_flags
.space 0xc8-0x94
.xword __chpe_metadata
.space 0x140-0xd0
#else
.space 0x140-4
#endif
