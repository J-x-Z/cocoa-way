/* Called after CTX_INIT, before virtual context creation or the first blob.
 * The application performs the paired CWNC handshake, not DllMain. */
   typedef HRESULT (WINAPI *cw_ready_fn)(uint32_t);
   HMODULE application = GetModuleHandleW(NULL);
   cw_ready_fn wait_ready = application
       ? (cw_ready_fn)GetProcAddress(application, "CWNeptuneContextReadyV1") : NULL;
   if (!wait_ready || !ctx_init.CtxInit.CtxId ||
       wait_ready(ctx_init.CtxInit.CtxId) != S_OK)
      goto fail;
