/* Inline in the caller's startup function to keep the paired scene's exact
 * code path. Both callers own app.device and app.queue even on partial failure. */
    int rc=open_client(&app.device);
    if (rc) return rc;
    begin("GetAdapterLuid");
    LUID id=ID3D12Device_GetAdapterLuid(app.device);
    report("device_luid=%08lx%08lx source=%s\n",(unsigned long)id.HighPart,id.LowPart,
           "NPT_host");
    if (!id.LowPart && !id.HighPart)
        return failure(23,E_UNEXPECTED);
    D3D12_COMMAND_QUEUE_DESC desc={.Type=D3D12_COMMAND_LIST_TYPE_DIRECT};
    CREATE(24,app.queue,"CreateCommandQueue",ID3D12Device_CreateCommandQueue(
        app.device,&desc,&IID_ID3D12CommandQueue,(void **)&app.queue));
