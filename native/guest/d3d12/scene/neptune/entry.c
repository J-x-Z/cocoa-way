/* Use the MIT standalone implementation internally. Export only our
 * LUID-checked entry, never the standard system DLL entry points. */
#include "npt_com.h"
#undef NPT_API
#define NPT_API NPT_WINAPI
#include "npt_entry_d3d12.c"
