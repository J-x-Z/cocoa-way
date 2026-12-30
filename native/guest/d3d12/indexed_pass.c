#define WIN32_LEAN_AND_MEAN
#define INITGUID
#define COBJMACROS
#define CONST_VTABLE
#define WIDL_C_INLINE_WRAPPERS
#include "indexed_pass.h"
#include <stddef.h>
#include <stdlib.h>
#include <string.h>

_Static_assert(sizeof(struct cw_mdi_draw)==sizeof(D3D12_DRAW_INDEXED_ARGUMENTS) &&
               offsetof(struct cw_mdi_draw,base_vertex)==offsetof(D3D12_DRAW_INDEXED_ARGUMENTS,BaseVertexLocation),
               "indexed argument ABI");

struct draw_call {
    UINT material, count;
    union {
        struct cw_mdi_draw direct;
        UINT64 offset;
    } command;
};

struct cw_indexed_pass {
    ID3D12CommandSignature *signature;
    ID3D12Resource *buffer;
    UINT count, max_material;
    struct draw_call calls[];
};

void WINAPI CWReleaseIndexedPass(struct cw_indexed_pass *p)
{
    if (!p) return;
    if (p->buffer) ID3D12Resource_Release(p->buffer);
    if (p->signature) ID3D12CommandSignature_Release(p->signature);
    free(p);
}

static HRESULT upload(struct cw_indexed_pass *p, ID3D12Device *device,
                      const struct cw_mdi_draw *args, UINT draws)
{
    const D3D12_INDIRECT_ARGUMENT_DESC arg={.Type=D3D12_INDIRECT_ARGUMENT_TYPE_DRAW_INDEXED};
    const D3D12_COMMAND_SIGNATURE_DESC desc={
        .ByteStride=sizeof(*args), .NumArgumentDescs=1, .pArgumentDescs=&arg
    };
    HRESULT hr=ID3D12Device_CreateCommandSignature(device,&desc,NULL,
            &IID_ID3D12CommandSignature,(void **)&p->signature);
    if (FAILED(hr)) return hr;

    // GENERIC_READ includes INDIRECT_ARGUMENT. The buffer is never rewritten,
    // so workers and in-flight frames share it without barriers or ring copies.
    const D3D12_HEAP_PROPERTIES heap={
        .Type=D3D12_HEAP_TYPE_UPLOAD, .CreationNodeMask=1, .VisibleNodeMask=1
    };
    const D3D12_RESOURCE_DESC resource={
        .Dimension=D3D12_RESOURCE_DIMENSION_BUFFER, .Width=draws*sizeof(*args),
        .Height=1, .DepthOrArraySize=1, .MipLevels=1, .SampleDesc={1,0},
        .Layout=D3D12_TEXTURE_LAYOUT_ROW_MAJOR
    };
    hr=ID3D12Device_CreateCommittedResource(device,&heap,D3D12_HEAP_FLAG_NONE,
            &resource,D3D12_RESOURCE_STATE_GENERIC_READ,NULL,&IID_ID3D12Resource,(void **)&p->buffer);
    if (FAILED(hr)) return hr;
    D3D12_RANGE no_read={0,0}, written={0,(SIZE_T)resource.Width};
    void *dst=NULL;
    hr=ID3D12Resource_Map(p->buffer,0,&no_read,&dst);
    if (FAILED(hr)) return hr;
    memcpy(dst,args,written.End);
    ID3D12Resource_Unmap(p->buffer,0,&written);
    return S_OK;
}

HRESULT WINAPI CWCreateIndexedPass(ID3D12Device *device,
        const struct cw_mdi_draw *args, const uint32_t *materials,
        UINT draws, UINT material_count, const uint32_t *ib,
        UINT index_count, UINT vertex_count, UINT limit, struct cw_indexed_pass **out)
{
    if (!out) return E_POINTER;
    *out=NULL;
    if (!device || !draws || draws>4096) return E_INVALIDARG;
    struct cw_mdi_run *runs=malloc(draws*sizeof(*runs));
    if (!runs) return E_OUTOFMEMORY;
    UINT count=cw_mdi_plan_r32_v1(args,materials,draws,material_count,
            ib,index_count,vertex_count,limit,runs,draws);
    if (!count) {
        free(runs);
        return E_INVALIDARG;
    }
    struct cw_indexed_pass *p=calloc(1,sizeof(*p)+count*sizeof(*p->calls));
    if (!p) {
        free(runs);
        return E_OUTOFMEMORY;
    }
    p->count=count;
    for (UINT i=0;i<count;i++) {
        struct draw_call *call=&p->calls[i];
        call->material=runs[i].material;
        if (call->material>p->max_material) p->max_material=call->material;
        call->count=runs[i].count;
        if (call->count==1) call->command.direct=args[runs[i].first];
        else call->command.offset=runs[i].first*sizeof(*args);
    }
    free(runs);
    if (count<draws) {
        HRESULT hr=upload(p,device,args,draws);
        if (FAILED(hr)) {
            CWReleaseIndexedPass(p);
            return hr;
        }
    }
    *out=p;
    return S_OK;
}

UINT WINAPI CWRecordIndexedPass(const struct cw_indexed_pass *p,
        ID3D12GraphicsCommandList *list, UINT root,
        const D3D12_GPU_DESCRIPTOR_HANDLE *first, UINT stride)
{
    if (!p || !list) return 0;
    if (first) {
        if (!first->ptr || !stride || first->ptr>UINT64_MAX-(UINT64)stride*p->max_material)
            return 0;
    } else if (p->max_material) return 0;
    UINT active=UINT32_MAX;
    for (UINT i=0;i<p->count;i++) {
        const struct draw_call *call=&p->calls[i];
        if (first && active!=call->material) {
            active=call->material;
            D3D12_GPU_DESCRIPTOR_HANDLE handle={first->ptr+(UINT64)stride*active};
            ID3D12GraphicsCommandList_SetGraphicsRootDescriptorTable(list,root,handle);
        }
        if (call->count==1) {
            const struct cw_mdi_draw *d=&call->command.direct;
            ID3D12GraphicsCommandList_DrawIndexedInstanced(list,d->index_count,d->instances,
                    d->first_index,d->base_vertex,d->first_instance);
        } else {
            ID3D12GraphicsCommandList_ExecuteIndirect(list,p->signature,call->count,
                    p->buffer,call->command.offset,NULL,0);
        }
    }
    return p->count;
}
