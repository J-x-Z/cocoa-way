// SPDX-License-Identifier: GPL-3.0-only
// Cocoa-Way's compile.c and scene3d/dx12/shader.c, without the scene root
// signature or its entry points. Keep the original DXBC source_name.
/* CPU-only HLSL -> DXBC. No device or driver loader. */
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vkd3d_shader.h>

static void checked(int rc,char *messages) {
    if (messages) {
        fprintf(stderr,"%s\n",messages);
        vkd3d_shader_free_messages(messages);
    }
    if (rc<0) exit(10);
}
static void emit(const char *path,struct vkd3d_shader_code *blob) {
    if (blob->size<36 || blob->size>65536 || memcmp(blob->code,"DXBC",4)) exit(11);
    FILE *f=fopen(path,"wb");
    if (!f || fwrite(blob->code,1,blob->size,f)!=blob->size || fclose(f)) exit(12);
    vkd3d_shader_free_shader_code(blob);
}

static void compile(const struct vkd3d_shader_code source,const char *entry,
                    const char *profile,const char *path) {
    const struct vkd3d_shader_hlsl_source_info hlsl={
        .type=VKD3D_SHADER_STRUCTURE_TYPE_HLSL_SOURCE_INFO,.profile=profile,.entry_point=entry
    };
    struct vkd3d_shader_compile_info spec={
        .type=VKD3D_SHADER_STRUCTURE_TYPE_COMPILE_INFO,.next=&hlsl,.source=source,
        .source_type=VKD3D_SHADER_SOURCE_HLSL,.target_type=VKD3D_SHADER_TARGET_DXBC_TPF,
        .log_level=VKD3D_SHADER_LOG_WARNING,.source_name="world.hlsl"
    };
    char *msg=NULL;
    struct vkd3d_shader_code code={0},spv={0};
    int rc=vkd3d_shader_compile(&spec,&code,&msg);
    checked(rc,msg);
    spec.next=NULL;
    spec.source=code;
    spec.source_type=VKD3D_SHADER_SOURCE_DXBC_TPF;
    spec.target_type=VKD3D_SHADER_TARGET_SPIRV_BINARY;
    msg=NULL;
    rc=vkd3d_shader_compile(&spec,&spv,&msg);
    checked(rc,msg);
    if (spv.size<20 || memcmp(spv.code,"\x03\x02\x23\x07",4)) exit(14);
    printf("%s %s %zu %zu\n",entry,profile,code.size,spv.size);
    vkd3d_shader_free_shader_code(&spv);
    emit(path,&code);
}

int main(void) {
    unsigned major, minor;
    if (!vkd3d_shader_get_version(&major, &minor) || major != 1 || minor != 18) {
        fprintf(stderr, "Expected vkd3d-shader 1.18\n");
        return 1;
    }
    char s[8192];
    size_t n=fread(s,1,sizeof(s),stdin);
    if (!n || n>=sizeof(s) || ferror(stdin)) return 2;
    compile((struct vkd3d_shader_code){s,n},"VSMain","vs_5_0","shaders_VSMain.cso");
    compile((struct vkd3d_shader_code){s,n},"PSMain","ps_5_0","shaders_PSMain.cso");
    return 0;
}
