#include "slots.inc"
#include <shellapi.h>
#include "plan.h"

static const uint8_t map[]={
#embed <map.bin>
};
static const uint8_t palette[]={
#embed <pal.bin>
};
static const uint8_t root_blob[]={
#embed <root.bin>
};
static const uint8_t vs[]={
#embed <vs.bin>
};
static const uint8_t ps[]={
#embed <ps.bin>
};
static_assert(sizeof(map)==BSP_BYTES && sizeof(palette)==PALETTE_BYTES);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl,DrawIndexedInstanced)==13*8);
static_assert(offsetof(ID3D12GraphicsCommandListVtbl,IASetVertexBuffers)==44*8);
static_assert(offsetof(IDXGISwapChainVtbl,Present)==8*8);

enum { COLOR=DXGI_FORMAT_R8G8B8A8_UNORM, DEPTH=DXGI_FORMAT_D32_FLOAT };
struct slot {
    ID3D12CommandAllocator *allocator;
    ID3D12GraphicsCommandList *list;
    ID3D12Resource *color;
    D3D12_CPU_DESCRIPTOR_HANDLE rtv;
    UINT64 ticket;
};
static struct {
    HWND hwnd;
    bool visible,unfenced;
    unsigned sync,submitted,presented,checked,draws,binds,indices;
    UINT64 last,completed;
    ID3D12Device *device;
    ID3D12CommandQueue *queue;
    ID3D12RootSignature *root;
    ID3D12PipelineState *pso;
    ID3D12DescriptorHeap *rtvs,*dsvs,*srvs;
    ID3D12Resource *depth,*geometry,*upload,*readback,*texture[S3_TEXTURES];
    D3D12_VERTEX_BUFFER_VIEW vb;
    D3D12_INDEX_BUFFER_VIEW ib;
    D3D12_CPU_DESCRIPTOR_HANDLE dsv;
    D3D12_GPU_DESCRIPTOR_HANDLE material[S3_TEXTURES];
    D3D12_PLACED_SUBRESOURCE_FOOTPRINT fp[2];
    ID3D12Fence *fence;
    HANDLE event;
    IDXGISwapChain3 *chain;
    struct slot slot[BANKS];
    LARGE_INTEGER frequency;
} app;

static int load_scene(void) {
    begin("pinned_map");
    BCRYPT_ALG_HANDLE alg=NULL;
    UCHAR digest[32];
    NTSTATUS err=BCryptOpenAlgorithmProvider(&alg,BCRYPT_SHA256_ALGORITHM,NULL,0);
    if (err) return failure(3,err);
    bool ok=!BCryptHash(alg,NULL,0,(PUCHAR)map,sizeof(map),digest,sizeof(digest)) &&
            !memcmp(digest,map_hash,32) &&
            !BCryptHash(alg,NULL,0,(PUCHAR)palette,sizeof(palette),digest,sizeof(digest)) &&
            !memcmp(digest,palette_hash,32);
    BCryptCloseAlgorithmProvider(alg,0);
    if (!ok || !scene_open(map)) return failure(3,E_INVALIDARG);
    report("scene=lq_e0m1 viewport=%dx%d vertices=%u indices=%u textures=%u upload_bytes=%u\n",
           WIDTH,HEIGHT,world.mesh.nvert,world.mesh.nindex,world.mesh.ntex,world.size);
    return 0;
}

static int open_device(void) {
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
    CREATE(25,app.fence,"CreateFence",ID3D12Device_CreateFence(
        app.device,0,D3D12_FENCE_FLAG_NONE,&IID_ID3D12Fence,(void **)&app.fence));
    begin("CreateEvent");
    app.event=CreateEventW(NULL,FALSE,FALSE,NULL);
    return app.event?0:win_error(26);
}

static LRESULT CALLBACK proc(HWND h,UINT msg,WPARAM key,LPARAM data) {
    if (msg==WM_CLOSE || (msg==WM_KEYDOWN && key==VK_ESCAPE)) {
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h,msg,key,data);
}

static int swapchain(void) {
    begin("CreateWindow");
    SetProcessDPIAware();
    WNDCLASSW wc={.lpfnWndProc=proc,.hInstance=GetModuleHandleW(NULL),
        .lpszClassName=L"CWScene12",.hCursor=LoadCursorW(NULL,MAKEINTRESOURCEW(32512))};
    DWORD style=WS_CAPTION|WS_SYSMENU|WS_MINIMIZEBOX;
    RECT rect={0,0,WIDTH,HEIGHT};
    if (!RegisterClassW(&wc) || !AdjustWindowRect(&rect,style,FALSE)) return win_error(27);
    app.hwnd=CreateWindowExW(0,wc.lpszClassName,L"LibreQuake / lq_e0m1 / D3D12",style,
        CW_USEDEFAULT,CW_USEDEFAULT,rect.right-rect.left,rect.bottom-rect.top,NULL,NULL,wc.hInstance,NULL);
    if (!app.hwnd) return win_error(27);
    IDXGIFactory2 *f=NULL;
    IDXGISwapChain1 *swap=NULL;
    CREATE(28,f,"CWCreateNeptuneFactory",CWCreateNeptuneFactory(factory,app.queue,&f));
    DXGI_SWAP_CHAIN_DESC1 desc={.Width=WIDTH,.Height=HEIGHT,.Format=COLOR,.SampleDesc.Count=1,
        .BufferUsage=DXGI_USAGE_RENDER_TARGET_OUTPUT,.BufferCount=BANKS,
        .SwapEffect=DXGI_SWAP_EFFECT_FLIP_DISCARD,.AlphaMode=DXGI_ALPHA_MODE_IGNORE};
    begin("CreateSwapChainForHwnd");
    HRESULT hr=IDXGIFactory2_CreateSwapChainForHwnd(f,(IUnknown *)app.queue,app.hwnd,&desc,NULL,NULL,&swap);
    if (hr==S_OK && swap) {
        IDXGIFactory2 *parent=NULL;
        hr=IDXGISwapChain1_GetParent(swap,&IID_IDXGIFactory2,(void **)&parent);
        if (hr==S_OK && parent!=f) hr=E_UNEXPECTED;
        DROP(parent);
        if (hr!=S_OK) DROP(swap);
    }
    DROP(f);
    if (hr!=S_OK || !swap) return failure(29,hr==S_OK?E_POINTER:hr);
    begin("QuerySwapChain3");
    hr=IDXGISwapChain1_QueryInterface(swap,&IID_IDXGISwapChain3,(void **)&app.chain);
    DROP(swap);
    if (hr!=S_OK || !app.chain) return failure(30,hr==S_OK?E_POINTER:hr);
    TRY(31,"GetSwapDesc",IDXGISwapChain3_GetDesc1(app.chain,&desc));
    if (desc.Width!=WIDTH || desc.Height!=HEIGHT || desc.BufferCount!=BANKS || desc.Format!=COLOR ||
        desc.SwapEffect!=DXGI_SWAP_EFFECT_FLIP_DISCARD) return failure(31,E_UNEXPECTED);
    return 0;
}

static int pipeline(void) {
    CREATE(32,app.root,"CreateRootSignature",ID3D12Device_CreateRootSignature(
        app.device,0,root_blob,sizeof(root_blob),&IID_ID3D12RootSignature,(void **)&app.root));
    D3D12_INPUT_ELEMENT_DESC attrs[]={
        {"POSITION",0,DXGI_FORMAT_R32G32B32_FLOAT,0,0,D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,0},
        {"TEXCOORD",0,DXGI_FORMAT_R32G32_FLOAT,0,12,D3D12_INPUT_CLASSIFICATION_PER_VERTEX_DATA,0}
    };
    D3D12_DEPTH_STENCILOP_DESC op={D3D12_STENCIL_OP_KEEP,D3D12_STENCIL_OP_KEEP,
        D3D12_STENCIL_OP_KEEP,D3D12_COMPARISON_FUNC_ALWAYS};
    D3D12_GRAPHICS_PIPELINE_STATE_DESC state={
        .pRootSignature=app.root,.VS={vs,sizeof(vs)},.PS={ps,sizeof(ps)},.InputLayout={attrs,2},
        .SampleMask=UINT_MAX,.SampleDesc.Count=1,.NumRenderTargets=1,
        .PrimitiveTopologyType=D3D12_PRIMITIVE_TOPOLOGY_TYPE_TRIANGLE,.RTVFormats[0]=COLOR,.DSVFormat=DEPTH,
        .RasterizerState={.FillMode=D3D12_FILL_MODE_SOLID,.CullMode=D3D12_CULL_MODE_NONE,.DepthClipEnable=TRUE},
        .DepthStencilState={.DepthEnable=TRUE,.DepthWriteMask=D3D12_DEPTH_WRITE_MASK_ALL,
            .DepthFunc=D3D12_COMPARISON_FUNC_LESS,.FrontFace=op,.BackFace=op},
        .BlendState.RenderTarget[0]={.SrcBlend=D3D12_BLEND_ONE,.DestBlend=D3D12_BLEND_ZERO,
            .BlendOp=D3D12_BLEND_OP_ADD,.SrcBlendAlpha=D3D12_BLEND_ONE,.DestBlendAlpha=D3D12_BLEND_ZERO,
            .BlendOpAlpha=D3D12_BLEND_OP_ADD,.LogicOp=D3D12_LOGIC_OP_NOOP,.RenderTargetWriteMask=D3D12_COLOR_WRITE_ENABLE_ALL}
    };
    CREATE(33,app.pso,"CreateGraphicsPipelineState",ID3D12Device_CreateGraphicsPipelineState(
        app.device,&state,&IID_ID3D12PipelineState,(void **)&app.pso));
    return 0;
}

static int resource(ID3D12Resource **p,D3D12_HEAP_TYPE heap_type,UINT w,UINT h,
                    DXGI_FORMAT fmt,D3D12_RESOURCE_STATES initial,D3D12_RESOURCE_FLAGS flags,
                    const char *name) {
    D3D12_HEAP_PROPERTIES heap={.Type=heap_type,.CreationNodeMask=1,.VisibleNodeMask=1};
    D3D12_RESOURCE_DESC desc={.Width=w,.Height=h?h:1,.DepthOrArraySize=1,.MipLevels=1,
        .Format=fmt,.SampleDesc.Count=1,.Flags=flags,
        .Dimension=h?D3D12_RESOURCE_DIMENSION_TEXTURE2D:D3D12_RESOURCE_DIMENSION_BUFFER,
        .Layout=h?D3D12_TEXTURE_LAYOUT_UNKNOWN:D3D12_TEXTURE_LAYOUT_ROW_MAJOR};
    stage=name;
    HRESULT hr=ID3D12Device_CreateCommittedResource(app.device,&heap,D3D12_HEAP_FLAG_NONE,
        &desc,initial,NULL,&IID_ID3D12Resource,(void **)p);
    if (hr!=S_OK || !*p) return failure(34,hr==S_OK?E_POINTER:hr);
    if (!app.visible && flags!=D3D12_RESOURCE_FLAG_NONE) {
        unsigned k=(fmt==DEPTH);
        UINT rows=0;
        UINT64 bytes=0,total=0;
        D3D12_PLACED_SUBRESOURCE_FOOTPRINT *fp=app.fp+k;
        begin(k?"DepthFootprint":"ColorFootprint");
        ID3D12Device_GetCopyableFootprints(app.device,&desc,0,1,0,fp,&rows,&bytes,&total);
        DXGI_FORMAT copy=fp->Footprint.Format;
        report("plane=%u format=%u pitch=%u rows=%u bytes=%llu\n",k,copy,fp->Footprint.RowPitch,rows,total);
        if (fp->Offset || fp->Footprint.Width!=WIDTH || fp->Footprint.Height!=HEIGHT ||
            fp->Footprint.Depth!=1 || rows!=HEIGHT || bytes!=WIDTH*4 || fp->Footprint.RowPitch!=bytes ||
            total!=IMAGE_BYTES || (copy!=fmt && !(k && (copy==DXGI_FORMAT_R32_FLOAT ||
            copy==DXGI_FORMAT_R32_TYPELESS)))) return failure(35,E_UNEXPECTED);
        fp->Offset=k*IMAGE_BYTES;
    }
    return 0;
}

#define NEXT(fn) do { int err_=(fn); if (err_) return err_; } while (0)

static int make_heap(ID3D12DescriptorHeap **heap,D3D12_DESCRIPTOR_HEAP_TYPE type,UINT n,
                     D3D12_CPU_DESCRIPTOR_HANDLE *start,UINT *stride) {
    D3D12_DESCRIPTOR_HEAP_DESC desc={.Type=type,.NumDescriptors=n,
        .Flags=type==D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV?D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE:0};
    CREATE(36,*heap,"CreateDescriptorHeap",ID3D12Device_CreateDescriptorHeap(
        app.device,&desc,&IID_ID3D12DescriptorHeap,(void **)heap));
    *start=ID3D12DescriptorHeap_GetCPUDescriptorHandleForHeapStart(*heap);
    *stride=ID3D12Device_GetDescriptorHandleIncrementSize(app.device,type);
    if (!start->ptr || !*stride) return failure(37,E_UNEXPECTED);
    return 0;
}

static int targets(void) {
    UINT rs,ds,n=app.visible?BANKS:1;
    D3D12_CPU_DESCRIPTOR_HANDLE first;
    NEXT(make_heap(&app.rtvs,D3D12_DESCRIPTOR_HEAP_TYPE_RTV,n,&first,&rs));
    NEXT(make_heap(&app.dsvs,D3D12_DESCRIPTOR_HEAP_TYPE_DSV,1,&app.dsv,&ds));
    NEXT(resource(&app.depth,D3D12_HEAP_TYPE_DEFAULT,WIDTH,HEIGHT,DEPTH,
        D3D12_RESOURCE_STATE_DEPTH_WRITE,D3D12_RESOURCE_FLAG_ALLOW_DEPTH_STENCIL,"DepthTarget"));
    begin("CreateDepthStencilView");
    D3D12_DEPTH_STENCIL_VIEW_DESC dsv={.Format=DEPTH,.ViewDimension=D3D12_DSV_DIMENSION_TEXTURE2D};
    ID3D12Device_CreateDepthStencilView(app.device,app.depth,&dsv,app.dsv);
    for (unsigned i=0;i<n;i++) {
        struct slot *s=app.slot+i;
        CREATE(38,s->allocator,"CreateCommandAllocator",ID3D12Device_CreateCommandAllocator(
            app.device,D3D12_COMMAND_LIST_TYPE_DIRECT,&IID_ID3D12CommandAllocator,(void **)&s->allocator));
        CREATE(39,s->list,"CreateCommandList",ID3D12Device_CreateCommandList(
            app.device,0,D3D12_COMMAND_LIST_TYPE_DIRECT,s->allocator,NULL,
            &IID_ID3D12GraphicsCommandList,(void **)&s->list));
        if (i) { TRY(40,"CloseUnused",ID3D12GraphicsCommandList_Close(s->list)); }
        if (app.visible) {
            CREATE(41,s->color,"GetBuffer",IDXGISwapChain3_GetBuffer(
                app.chain,i,&IID_ID3D12Resource,(void **)&s->color));
        } else {
            NEXT(resource(&s->color,D3D12_HEAP_TYPE_DEFAULT,WIDTH,HEIGHT,COLOR,
                D3D12_RESOURCE_STATE_RENDER_TARGET,D3D12_RESOURCE_FLAG_ALLOW_RENDER_TARGET,"ColorTarget"));
            NEXT(resource(&app.readback,D3D12_HEAP_TYPE_READBACK,2*IMAGE_BYTES,0,DXGI_FORMAT_UNKNOWN,
                D3D12_RESOURCE_STATE_COPY_DEST,0,"Readback"));
        }
        s->rtv.ptr=first.ptr+i*rs;
        begin("CreateRenderTargetView");
        ID3D12Device_CreateRenderTargetView(app.device,s->color,NULL,s->rtv);
    }
    return 0;
}

static int wait_ticket(UINT64 want) {
    if (!want || app.completed>=want) return 0;
    stage="GetCompletedValue";
    UINT64 done=ID3D12Fence_GetCompletedValue(app.fence);
    if (done<want) {
        stage="SetEventOnCompletion";
        HRESULT hr=ID3D12Fence_SetEventOnCompletion(app.fence,want,app.event);
        if (hr!=S_OK) return failure(42,hr);
        stage="FenceWait";
        DWORD result=wait_ui(app.event,10000);
        if (result!=WAIT_OBJECT_0) {
            report("wait=%lu ticket=%llu\n",result,want);
            return result==WAIT_FAILED?win_error(43):failure(43,HRESULT_FROM_WIN32(ERROR_TIMEOUT));
        }
        done=ID3D12Fence_GetCompletedValue(app.fence);
    }
    if (done==UINT64_MAX || done<want || done>app.last) {
        report("wanted=%llu actual=%llu last=%llu\n",want,done,app.last);
        return failure(44,done==UINT64_MAX?DXGI_ERROR_DEVICE_REMOVED:E_UNEXPECTED);
    }
    app.completed=done;
    return 0;
}

static int execute(struct slot *s) {
    stage="CommandList.Close";
    HRESULT hr=ID3D12GraphicsCommandList_Close(s->list);
    if (hr!=S_OK) return failure(45,hr);
    ID3D12CommandList *lists[]={(ID3D12CommandList *)s->list};
    stage="ExecuteCommandLists";
    app.unfenced=true;
    ID3D12CommandQueue_ExecuteCommandLists(app.queue,1,lists);
    return 0;
}

static int signal_slot(struct slot *s) {
    stage="Queue.Signal";
    HRESULT hr=ID3D12CommandQueue_Signal(app.queue,app.fence,app.last+1);
    if (hr!=S_OK) return failure(46,hr);
    s->ticket=++app.last;
    app.unfenced=false;
    return 0;
}

static void transition(ID3D12GraphicsCommandList *l,ID3D12Resource *r,
                       D3D12_RESOURCE_STATES before,D3D12_RESOURCE_STATES after) {
    D3D12_RESOURCE_BARRIER b={.Type=D3D12_RESOURCE_BARRIER_TYPE_TRANSITION,
        .Transition={r,D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES,before,after}};
    ID3D12GraphicsCommandList_ResourceBarrier(l,1,&b);
}

static int upload(void) {
    struct slot *s=app.slot;
    ID3D12GraphicsCommandList *l=s->list;
    unsigned size=world.vertex_bytes+world.index_bytes;
    NEXT(resource(&app.upload,D3D12_HEAP_TYPE_UPLOAD,world.size,0,DXGI_FORMAT_UNKNOWN,
        D3D12_RESOURCE_STATE_GENERIC_READ,0,"CreateUpload"));
    NEXT(resource(&app.geometry,D3D12_HEAP_TYPE_DEFAULT,size,0,DXGI_FORMAT_UNKNOWN,
        D3D12_RESOURCE_STATE_COPY_DEST,0,"CreateGeometry"));
    D3D12_RANGE empty={0,0},written={0,world.size};
    void *ptr=NULL;
    CREATE(47,ptr,"MapUpload",ID3D12Resource_Map(app.upload,0,&empty,&ptr));
    /* The remote client may forward the entire written range, including padding. */
    memset(ptr,0,world.size);
    bool packed=pack(ptr,world.size,palette);
    ID3D12Resource_Unmap(app.upload,0,&written);
    if (!packed) return failure(48,E_INVALIDARG);
    begin("GetGPUVirtualAddress");
    D3D12_GPU_VIRTUAL_ADDRESS va=ID3D12Resource_GetGPUVirtualAddress(app.geometry);
    if (!va || va>UINT64_MAX-size) return failure(49,E_UNEXPECTED);
    app.vb=(D3D12_VERTEX_BUFFER_VIEW){va,world.vertex_bytes,sizeof(struct s3_vertex)};
    app.ib=(D3D12_INDEX_BUFFER_VIEW){va+world.vertex_bytes,world.index_bytes,DXGI_FORMAT_R32_UINT};
    ID3D12GraphicsCommandList_CopyBufferRegion(l,app.geometry,0,app.upload,0,size);
    transition(l,app.geometry,D3D12_RESOURCE_STATE_COPY_DEST,
               D3D12_RESOURCE_STATE_VERTEX_AND_CONSTANT_BUFFER|D3D12_RESOURCE_STATE_INDEX_BUFFER);
    D3D12_CPU_DESCRIPTOR_HANDLE cpu;
    UINT stride;
    NEXT(make_heap(&app.srvs,D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV,world.mesh.ntex,&cpu,&stride));
    D3D12_GPU_DESCRIPTOR_HANDLE gpu=ID3D12DescriptorHeap_GetGPUDescriptorHandleForHeapStart(app.srvs);
    if (!gpu.ptr) return failure(61,E_UNEXPECTED);
    begin("UploadAlbedo");
    for (unsigned i=0;i<world.mesh.ntex;i++) {
        const struct s3_texture *t=world.mesh.textures+i;
        int rc=resource(app.texture+i,D3D12_HEAP_TYPE_DEFAULT,t->width,t->height,COLOR,
            D3D12_RESOURCE_STATE_COPY_DEST,0,"Albedo");
        if (rc) { report("texture=%u\n",i); return rc; }
        ID3D12Resource *tex=app.texture[i];
        D3D12_TEXTURE_COPY_LOCATION from={.pResource=app.upload,.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
            .PlacedFootprint={world.tex[i].offset,{COLOR,t->width,t->height,1,world.tex[i].pitch}}};
        D3D12_TEXTURE_COPY_LOCATION to={.pResource=tex,.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
        ID3D12GraphicsCommandList_CopyTextureRegion(l,&to,0,0,0,&from,NULL);
        transition(l,tex,D3D12_RESOURCE_STATE_COPY_DEST,D3D12_RESOURCE_STATE_PIXEL_SHADER_RESOURCE);
        D3D12_SHADER_RESOURCE_VIEW_DESC srv={.Format=COLOR,.ViewDimension=D3D12_SRV_DIMENSION_TEXTURE2D,
            .Shader4ComponentMapping=D3D12_DEFAULT_SHADER_4_COMPONENT_MAPPING,.Texture2D.MipLevels=1};
        ID3D12Device_CreateShaderResourceView(app.device,tex,&srv,cpu);
        app.material[i]=gpu;
        cpu.ptr+=stride;
        gpu.ptr+=stride;
    }
    NEXT(execute(s));
    NEXT(signal_slot(s));
    NEXT(wait_ticket(s->ticket));
    DROP(app.upload);
    report("upload=complete fence=%llu material_count=%u\n",app.completed,world.mesh.ntex);
    return 0;
}

static int record(struct slot *s,unsigned pose,unsigned step) {
    struct camera cam;
    if (!camera_at(pose,step,&cam)) return failure(62,E_INVALIDARG);
    ID3D12GraphicsCommandList *l=s->list;
    stage="CommandAllocator.Reset";
    HRESULT hr=ID3D12CommandAllocator_Reset(s->allocator);
    if (hr!=S_OK) return failure(63,hr);
    stage="CommandList.Reset";
    hr=ID3D12GraphicsCommandList_Reset(l,s->allocator,app.pso);
    if (hr!=S_OK) return failure(64,hr);
    if (app.visible)
        transition(l,s->color,D3D12_RESOURCE_STATE_PRESENT,D3D12_RESOURCE_STATE_RENDER_TARGET);
    const D3D12_VIEWPORT vp={0,0,WIDTH,HEIGHT,0,1};
    const D3D12_RECT scissor={0,0,WIDTH,HEIGHT};
    const float clear[4]={0,0,0,1};
    stage="SetTargets";
    ID3D12GraphicsCommandList_RSSetViewports(l,1,&vp);
    ID3D12GraphicsCommandList_RSSetScissorRects(l,1,&scissor);
    ID3D12GraphicsCommandList_OMSetRenderTargets(l,1,&s->rtv,FALSE,&app.dsv);
    ID3D12GraphicsCommandList_ClearRenderTargetView(l,s->rtv,clear,0,NULL);
    ID3D12GraphicsCommandList_ClearDepthStencilView(l,app.dsv,D3D12_CLEAR_FLAG_DEPTH,1,0,0,NULL);
    stage="SetGeometry";
    ID3D12GraphicsCommandList_SetGraphicsRootSignature(l,app.root);
    ID3D12GraphicsCommandList_SetDescriptorHeaps(l,1,&app.srvs);
    ID3D12GraphicsCommandList_SetGraphicsRoot32BitConstants(l,0,16,&cam,0);
    ID3D12GraphicsCommandList_IASetPrimitiveTopology(l,D3D_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
    ID3D12GraphicsCommandList_IASetVertexBuffers(l,0,1,&app.vb);
    ID3D12GraphicsCommandList_IASetIndexBuffer(l,&app.ib);
    stage="DrawIndexedInstanced";
    const struct s3_plan *p=&world.view[pose].plan;
    for (unsigned i=0;i<p->draw_count;i++) {
        const struct s3_indexed *d=p->draws+i;
        if (!i || p->material[i]!=p->material[i-1]) {
            ID3D12GraphicsCommandList_SetGraphicsRootDescriptorTable(l,1,app.material[p->material[i]]);
            app.binds++;
        }
        ID3D12GraphicsCommandList_DrawIndexedInstanced(l,d->indexCount,d->instanceCount,
            d->firstIndex,d->vertexOffset,d->firstInstance);
        app.draws++;
        app.indices+=d->indexCount;
    }
    if (app.visible) {
        transition(l,s->color,D3D12_RESOURCE_STATE_RENDER_TARGET,D3D12_RESOURCE_STATE_PRESENT);
    } else {
        stage="CopyReadback";
        for (unsigned k=0;k<2;k++) {
            ID3D12Resource *r=k?app.depth:s->color;
            D3D12_RESOURCE_STATES state=k?D3D12_RESOURCE_STATE_DEPTH_WRITE:D3D12_RESOURCE_STATE_RENDER_TARGET;
            transition(l,r,state,D3D12_RESOURCE_STATE_COPY_SOURCE);
            D3D12_TEXTURE_COPY_LOCATION src={.pResource=r,.Type=D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX};
            D3D12_TEXTURE_COPY_LOCATION dst={.pResource=app.readback,.Type=D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                .PlacedFootprint=app.fp[k]};
            ID3D12GraphicsCommandList_CopyTextureRegion(l,&dst,0,0,0,&src,NULL);
            transition(l,r,D3D12_RESOURCE_STATE_COPY_SOURCE,state);
        }
    }
    /* The caller checks for a stop again before committing this list. */
    return 0;
}

static void release_all(void) {
    for (unsigned i=0;i<BANKS;i++) {
        DROP(app.slot[i].list);
        DROP(app.slot[i].allocator);
        DROP(app.slot[i].color);
    }
    DROP(app.chain);
    if (app.hwnd) DestroyWindow(app.hwnd);
    for (unsigned i=0;i<S3_TEXTURES;i++) DROP(app.texture[i]);
    DROP(app.upload); DROP(app.geometry); DROP(app.readback); DROP(app.depth);
    DROP(app.srvs); DROP(app.rtvs); DROP(app.dsvs);
    DROP(app.pso); DROP(app.root); DROP(app.fence); DROP(app.queue); DROP(app.device);
    if (app.event) CloseHandle(app.event);
    for (unsigned i=0;i<count;i++) DROP(candidates[i].adapter);
    DROP(factory);
}
