#ifndef CW_NPT_CLOSE_PORT_H
#define CW_NPT_CLOSE_PORT_H

#include <stdint.h>
#include <windows.h>

#ifdef __cplusplus
extern "C" {
#endif

#if defined(CW_NPT_START_GATE) && CW_NPT_START_GATE == 1
/* Pass the application's function to the renderer; do not link two copies
 * of the port state. Neither call belongs in DllMain. Call prepare after
 * CTX_INIT with one finite budget for open through READY, before any blob. */
HRESULT cwn_close_prepare(uint32_t context, DWORD timeout_ms);
/* Call on every pre-handoff exit. No effect once start owns the port. */
void cwn_close_abort(void);
#endif

#ifdef CW_NPT_CLOSE_PORT
struct cwn_close_port;

/* Once per paired process, after confirming the authorized HELLO. Success
 * starts the worker, not proof of delivery. The wait-only manual-reset
 * handle wakes on STOP or failure. Do not close it or wait across end. */
HRESULT cwn_close_start(uint64_t session, uint64_t generation,
                        struct cwn_close_port **out, HANDLE *borrowed);

/* Consumes *port. After graphics drain, pass the remaining finite budget;
 * zero cancels even a completed worker. S_OK on an active port means the
 * STOP was verified, ACK written and device closed, not a graphics fence. */
HRESULT cwn_close_end(struct cwn_close_port **port, DWORD budget_ms);
#endif

#ifdef __cplusplus
}
#endif
#endif
