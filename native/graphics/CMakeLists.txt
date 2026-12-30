cmake_minimum_required(VERSION 3.21)
project(cocoa_way_graphics LANGUAGES C)

set(CW_AETHER_ROOT "" CACHE PATH "Pinned Aether 0.4.1 kit; default is inline C")
set(CW_AETHER_GPR_TOOL "" CACHE FILEPATH "Optional pinned Aether selector for freestanding AArch64 instead of CW_AETHER_ROOT")
option(CW_GRAPHICS_APPLE "Build the macOS 14+ Metal world and Neptune display libraries" ${APPLE})
option(CW_NEPTUNE_HOST "Build the macOS Neptune receiver against host-provided vkd3d 1.18" OFF)
option(CW_NEPTUNE_VIRGL "Build replacement objects for a private macOS virgl process server" OFF)
option(CW_NEPTUNE_WINDOW "Bind an approved virgl process worker to a native Neptune window" OFF)
option(CW_NPT_START_GATE "Wait for the paired renderer before the first GPU allocation" OFF)
if(CW_NPT_START_GATE AND NOT CW_NEPTUNE_WINDOW)
    message(FATAL_ERROR "CW_NPT_START_GATE requires CW_NEPTUNE_WINDOW")
endif()
if(CW_NEPTUNE_WINDOW AND NOT (CW_NEPTUNE_VIRGL AND CW_NEPTUNE_HOST))
    message(FATAL_ERROR "CW_NEPTUNE_WINDOW requires CW_NEPTUNE_HOST and CW_NEPTUNE_VIRGL")
endif()
option(CW_NEPTUNE_BORROW_RT "Enable scoped access to committed images (requires vkd3d-1.18-borrow.patch)" OFF)
if(CW_NEPTUNE_HOST AND NOT CW_GRAPHICS_APPLE)
    message(FATAL_ERROR "The Neptune Metal backend requires CW_GRAPHICS_APPLE")
endif()
if(CW_NEPTUNE_BORROW_RT AND NOT CW_NEPTUNE_HOST)
    message(FATAL_ERROR "Borrowed render targets require CW_NEPTUNE_HOST")
endif()

set(cw_bare OFF)
if(CW_AETHER_GPR_TOOL AND (CW_AETHER_ROOT OR NOT CMAKE_SYSTEM_NAME STREQUAL "Generic"))
    message(FATAL_ERROR "CW_AETHER_GPR_TOOL is a standalone freestanding compiler, not a native SDK override")
endif()
if(CMAKE_SYSTEM_NAME STREQUAL "Generic" AND (CW_AETHER_ROOT OR CW_AETHER_GPR_TOOL))
    if(NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(aarch64|arm64)$" OR
       NOT CMAKE_C_COMPILER_TARGET STREQUAL "aarch64-unknown-none")
        message(FATAL_ERROR "Freestanding Aether requires the aarch64-unknown-none C target")
    endif()
    set(cw_bare ON)
    # Apple's ranlib cannot index ELF. Let the selected cross-archiver do it.
    if(CMAKE_AR MATCHES "/llvm-ar(-[0-9.]+)?$" AND CMAKE_RANLIB STREQUAL "/usr/bin/ranlib")
        set(CMAKE_C_ARCHIVE_FINISH "<CMAKE_AR> s <TARGET>")
    endif()
endif()

if(CW_GRAPHICS_APPLE OR CW_NEPTUNE_VIRGL OR (NOT cw_bare AND NOT "${CW_AETHER_ROOT}" STREQUAL ""))
    if(NOT CMAKE_SYSTEM_NAME STREQUAL "Darwin")
        message(FATAL_ERROR "The selected native graphics targets require macOS")
    endif()
    if(NOT CMAKE_OSX_DEPLOYMENT_TARGET)
        set(CMAKE_OSX_DEPLOYMENT_TARGET 14.0)
    elseif(CMAKE_OSX_DEPLOYMENT_TARGET VERSION_LESS 14.0)
        message(FATAL_ERROR "The selected native graphics targets require macOS 14 or later")
    endif()
endif()

if(NOT CW_AETHER_ROOT AND NOT CW_AETHER_GPR_TOOL)
    add_library(cocoa_way_graphics_core INTERFACE)
else()
    set(arch "${CMAKE_OSX_ARCHITECTURES}")
    if(NOT arch)
        set(arch "${CMAKE_SYSTEM_PROCESSOR}")
    endif()
    if(NOT CMAKE_HOST_SYSTEM_NAME STREQUAL "Darwin" OR
       NOT CMAKE_HOST_SYSTEM_PROCESSOR STREQUAL "arm64" OR
       (NOT cw_bare AND NOT arch STREQUAL "arm64"))
        message(FATAL_ERROR "The selected Aether tools require an arm64 Mac host and a single arm64 target")
    endif()

    function(cw_graphics_pin name expected)
        set(path "${CW_AETHER_ROOT}/${name}")
        if(NOT EXISTS "${path}")
            message(FATAL_ERROR "Missing ${name} in CW_AETHER_ROOT")
        endif()
        file(SHA256 "${path}" digest)
        if(NOT digest STREQUAL expected)
            message(FATAL_ERROR "Unexpected ${name}; use the pinned Aether 0.4.1 kit")
        endif()
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${path}")
    endfunction()
    if(CW_AETHER_GPR_TOOL)
        file(SHA256 "${CW_AETHER_GPR_TOOL}" selector_sha)
        if(NOT selector_sha STREQUAL "1eff5ac9e4d370b11c8e7849d2ee1d7fde208af61b31362c944af756716bc340")
            message(FATAL_ERROR "Unexpected Aether selector for the integer-only target")
        endif()
        set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${CW_AETHER_GPR_TOOL}")
        set(gpr_snapshot 160ac1dee3b76d43bb7e839c10e7951527d3df722faa6a2799c66ec21c2620ff)
    else()
        cw_graphics_pin(manifest.json 99e3a83c048915b1d0b03572503fe48b72782d82c2994f25929f5a551249b76b)
        cw_graphics_pin(aethc-core 330d55e3637e857ea9b99d80729e8b93e3e13cd3533d1f96012cad7388d5cdea)
        cw_graphics_pin(llvm/bin/opt 9eac7609677e6b527451030e744082c079d870def358f788c6703b8cb68d3572)
    endif()
    if(cw_bare AND NOT CW_AETHER_GPR_TOOL)
        # An integer-only source program can still be vectorized. Select the
        # same features for the optimizer and final instruction selection.
        cw_graphics_pin(llvm/bin/llc ab6b78f7a07bcf365e2ea489d21cc8d6d533bef85e82805dc727cd2a33be0c15)
        set(target_args --target aarch64-unknown-none)
        set(features -mattr=+strict-align,-neon,-fp-armv8)
        set(opt_args ${features} "-passes=default<O3>,verify")
        set(codegen "${CW_AETHER_ROOT}/llvm/bin/llc")
        set(codegen_args ${features} -filetype=obj -O3)
    elseif(NOT cw_bare)
        # Core emits a versionless Darwin triple; specialize before optimizing.
        cw_graphics_pin(llvm/bin/clang 873f2260e1cfab1b37658349182444b4ffe6e96801dacae7379202c087f5e5ae)
        set(target_args "")
        set(opt_args -mtriple=arm64-apple-macosx14.0.0 -passes=verify)
        set(codegen "${CW_AETHER_ROOT}/llvm/bin/clang")
        set(codegen_args --no-default-config -mmacosx-version-min=14.0
                         -Werror=override-module -O3 -x ir -c)
    endif()

    function(cw_graphics_compile src base)
        if(CW_AETHER_GPR_TOOL)
            # The compiler must prohibit FP/SIMD before optimization, not just in llc.
            add_custom_command(OUTPUT "${base}.o"
                COMMAND "${CW_AETHER_GPR_TOOL}" --use "${gpr_snapshot}" run aethc-core
                        build "${src}" --target aarch64-unknown-none --general-regs-only
                        --backend llvm -O3 --emit-obj -o "${base}.o"
                DEPENDS "${src}" "${CW_AETHER_GPR_TOOL}" VERBATIM)
            return()
        endif()
        add_custom_command(OUTPUT "${base}.o"
            BYPRODUCTS "${base}.ll" "${base}.target.ll"
            COMMAND "${CW_AETHER_ROOT}/aethc-core" ${target_args} --backend llvm --emit-llvm -O0
                    "${src}" -o "${base}.ll"
            COMMAND "${CW_AETHER_ROOT}/llvm/bin/opt" ${opt_args}
                    -S "${base}.ll" -o "${base}.target.ll"
            COMMAND "${codegen}" ${codegen_args} "${base}.target.ll" -o "${base}.o"
            DEPENDS "${src}" "${CW_AETHER_ROOT}/aethc-core"
                    "${CW_AETHER_ROOT}/llvm/bin/opt" "${codegen}"
            VERBATIM)
    endfunction()

    function(cw_graphics_kernel target path)
        get_filename_component(kernel "${path}" NAME)
        set(base "${CMAKE_CURRENT_BINARY_DIR}/${kernel}")
        cw_graphics_compile("${CMAKE_CURRENT_SOURCE_DIR}/${path}.aeth" "${base}")
        set_source_files_properties("${base}.o" PROPERTIES EXTERNAL_OBJECT TRUE)
        target_sources(${target} PRIVATE "${base}.o")
    endfunction()

    add_library(cocoa_way_graphics_core STATIC)
    set_target_properties(cocoa_way_graphics_core PROPERTIES LINKER_LANGUAGE C)
    target_compile_definitions(cocoa_way_graphics_core INTERFACE CW_WORLD_AETHER=1 CW_FRAME_AETHER=1 CW_LEASE_AETHER=1 CW_CWN_AETHER=1 CW_PCM_AETHER=1)
    foreach(kernel IN ITEMS world_plan frame_credit read_lease cwn1 pcm gamepad)
        cw_graphics_kernel(cocoa_way_graphics_core "core/${kernel}")
    endforeach()

    # Existing renderers may already link these entry points separately.
    add_library(cocoa_way_gpu_protocols STATIC EXCLUDE_FROM_ALL)
    set_target_properties(cocoa_way_gpu_protocols PROPERTIES LINKER_LANGUAGE C)
    target_include_directories(cocoa_way_gpu_protocols INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}")
    cw_graphics_kernel(cocoa_way_gpu_protocols venus/dispatch)
    cw_graphics_kernel(cocoa_way_gpu_protocols neptune11/plan)
endif()
target_include_directories(cocoa_way_graphics_core INTERFACE "${CMAKE_CURRENT_SOURCE_DIR}/core")

# Standalone draw planning; consumers need neither a renderer nor a window API.
add_library(cocoa_way_indexed_draws STATIC EXCLUDE_FROM_ALL core/mdi_plan.c)
target_include_directories(cocoa_way_indexed_draws PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}/core")
target_compile_features(cocoa_way_indexed_draws PRIVATE c_std_11)
if(CW_AETHER_ROOT OR CW_AETHER_GPR_TOOL)
    cw_graphics_kernel(cocoa_way_indexed_draws core/mdi_plan)
else()
    target_compile_definitions(cocoa_way_indexed_draws PRIVATE CW_MDI_NATIVE)
endif()
if(cw_bare)
    target_compile_options(cocoa_way_indexed_draws PRIVATE -ffreestanding)
    if(CW_AETHER_GPR_TOOL)
        target_compile_options(cocoa_way_indexed_draws PRIVATE -mgeneral-regs-only)
    endif()
endif()

if(CW_NEPTUNE_VIRGL)
    set(CW_VIRGL_SOURCE_DIR "" CACHE PATH "Pinned virglrenderer tree containing server/ and src/")
    set(CW_VIRGL_BUILD_DIR "" CACHE PATH "Existing matching virgl build containing config.h")
    if(NOT IS_DIRECTORY "${CW_VIRGL_SOURCE_DIR}/server" OR
       NOT EXISTS "${CW_VIRGL_BUILD_DIR}/config.h" OR CMAKE_CURRENT_BINARY_DIR STREQUAL CMAKE_CURRENT_SOURCE_DIR)
        message(FATAL_ERROR "Use an out-of-tree build and set CW_VIRGL_SOURCE_DIR and CW_VIRGL_BUILD_DIR")
    endif()

    set(cw_window "${CMAKE_CURRENT_SOURCE_DIR}/neptune12/window")
    set(cw_server "${CW_VIRGL_SOURCE_DIR}/server")
    set(cw_stage "${CMAKE_CURRENT_BINARY_DIR}/cwn-virgl")
    set(cw_close "${cw_window}/virgl-context-close.patch")
    set(cw_checks "")
    function(cw_virgl_pin path expected)
        file(SHA256 "${path}" actual)
        if(NOT actual STREQUAL expected)
            message(FATAL_ERROR "Unexpected virgl projection input or output: ${path}")
        endif()
        set(cw_checks "${cw_checks}${expected}  ${path}\n" PARENT_SCOPE)
    endfunction()

    cw_virgl_pin("${cw_close}" 794803d1ee877fce4944a56b0300e370872e01e5d44f95466dc995f0256a1717)
    cw_virgl_pin("${cw_window}/virgl_retire.c" 8ebdd4b13b55251e69475e6431191435e70548bdc22c5023d86856b0d77bff91)
    cw_virgl_pin("${cw_server}/render_worker.c" 630c8c2d0c0f2d701c68bd2862b7b7bcb2cf29e9eaaeb5bee216d7eca28beaa9)
    cw_virgl_pin("${cw_server}/render_worker.h" 8452d9704c83e3b760805712e719ea73c87f769c25f19fa9b055f72bced61b92)
    cw_virgl_pin("${cw_server}/render_client.c" 6519029505f9a27e554eb80100b688afab2ccb62de6bbb6d2cd8978e55b6eec8)
    cw_virgl_pin("${cw_server}/render_context.h" 89076a061009feefb872a8b6bd2c3107c73b4dfb8a7b59e6805a7c98c7bc64c1)
    if(CW_NEPTUNE_WINDOW)
        set(cw_npt "${CW_VIRGL_SOURCE_DIR}/src/neptune")
        cw_virgl_pin("${cw_npt}/npt_renderer.c" e390ddb6ae0ddd7caf2e3e85e2a5ead8815db9f366bbd3ef71d6616483edbd0a)
    endif()
    # Project only the three files named by the sealed patch, never the donor tree.
    file(READ "${cw_close}" cw_patch)
    file(MAKE_DIRECTORY "${cw_stage}")
    set(cw_files render_context.c render_socket.c render_socket.h)
    foreach(name IN LISTS cw_files)
        if(NOT cw_patch MATCHES "${name} SHA256\n  input  ([a-f0-9]+)\n  output ([a-f0-9]+)")
            message(FATAL_ERROR "Missing virgl projection hashes: ${name}")
        endif()
        set("cw_after_${name}" "${CMAKE_MATCH_2}")
        cw_virgl_pin("${cw_server}/${name}" "${CMAKE_MATCH_1}")
        file(COPY_FILE "${cw_server}/${name}" "${cw_stage}/${name}")
    endforeach()
    execute_process(COMMAND "${CMAKE_COMMAND}" -E env "TMPDIR=${cw_stage}"
                    /usr/bin/patch -s -f -F0 -p1 -i "${cw_close}"
                    WORKING_DIRECTORY "${cw_stage}" COMMAND_ERROR_IS_FATAL ANY)
    foreach(name IN LISTS cw_files)
        cw_virgl_pin("${cw_stage}/${name}" "${cw_after_${name}}")
    endforeach()
    set(cw_dispatch "${cw_server}")
    if(CW_NEPTUNE_WINDOW)
        set(cw_exit "${cw_window}/virgl-server-exit.patch")
        cw_virgl_pin("${cw_exit}" d2aa34795c1aaa299fe0f95c6ef321f67e42a53d39d0841088cc3135b61b6aab)
        foreach(name IN ITEMS render_client.c render_worker.c)
            file(COPY_FILE "${cw_server}/${name}" "${cw_stage}/${name}")
        endforeach()
        execute_process(COMMAND "${CMAKE_COMMAND}" -E env "TMPDIR=${cw_stage}"
                        /usr/bin/patch -s -f -F0 -p1 -i "${cw_exit}"
                        WORKING_DIRECTORY "${cw_stage}" COMMAND_ERROR_IS_FATAL ANY)
        cw_virgl_pin("${cw_stage}/render_client.c" f9320af49d3f2128937e8ab0dd01fdfdb7bd9fc44b8bde09ef70da2bbc196eb0)
        cw_virgl_pin("${cw_stage}/render_worker.c" f012910c5a675f9cc17813b4f7f880f98cf54e90a023356c6e46f74d7587b0b7)
        set(cw_dispatch "${cw_stage}")
    endif()
    # Fail closed on drift between configure and compile, even with stale mtimes.
    file(CONFIGURE OUTPUT "${cw_stage}/SHA256SUMS" CONTENT "${cw_checks}" @ONLY)
    add_custom_target(cocoa_way_virgl_projection
        COMMAND /usr/bin/shasum -a 256 --strict --quiet --check "${cw_stage}/SHA256SUMS" VERBATIM)

    # Replace, do not also link, render_{client,worker,context,socket}.c.o.
    # The owner supplies main and the two policy hooks in virgl_child.h.
    # Only the server links these objects; do not add them to the renderer.
    add_library(cocoa_way_neptune_virgl OBJECT
        "${cw_window}/virgl_worker.c" "${cw_window}/virgl_client.c"
        "${cw_stage}/render_context.c" "${cw_stage}/render_socket.c")
    add_library(cwn_virgl_options INTERFACE)
    target_compile_features(cwn_virgl_options INTERFACE c_std_11)
    target_compile_options(cwn_virgl_options INTERFACE
        -imacros "${CW_VIRGL_BUILD_DIR}/config.h" -fvisibility=hidden
        -fno-strict-aliasing -fstack-protector-strong)
    target_compile_definitions(cwn_virgl_options INTERFACE
        HAVE_CONFIG_H=1 NDEBUG VK_USE_PLATFORM_METAL_EXT VK_ENABLE_BETA_EXTENSIONS)
    # render_context.h includes render_common.h from the original directory;
    # ensure its quoted socket header cannot mask the projected API.
    set_source_files_properties("${cw_stage}/render_context.c" PROPERTIES
        COMPILE_OPTIONS "-include;${cw_stage}/render_socket.h")
    target_include_directories(cwn_virgl_options INTERFACE "${cw_server}")
    target_include_directories(cwn_virgl_options SYSTEM INTERFACE
        "${CW_VIRGL_BUILD_DIR}" "${CW_VIRGL_BUILD_DIR}/src" "${CW_VIRGL_SOURCE_DIR}/src"
        "${CW_VIRGL_SOURCE_DIR}/src/drm/drm-uapi" "${CW_VIRGL_SOURCE_DIR}/src/venus"
        "${CW_VIRGL_SOURCE_DIR}/src/gallium/include" "${CW_VIRGL_SOURCE_DIR}/src/gallium/auxiliary"
        "${CW_VIRGL_SOURCE_DIR}/src/mesa" "${CW_VIRGL_SOURCE_DIR}/src/mesa/compat"
        "${CW_VIRGL_SOURCE_DIR}/src/mesa/pipe" "${CW_VIRGL_SOURCE_DIR}/src/mesa/util")
    add_dependencies(cocoa_way_neptune_virgl cocoa_way_virgl_projection)
    target_link_libraries(cocoa_way_neptune_virgl PRIVATE cwn_virgl_options)
    target_include_directories(cocoa_way_neptune_virgl PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
    target_compile_definitions(cocoa_way_neptune_virgl PRIVATE
        CWN_RENDER_WORKER_SOURCE="${cw_dispatch}/render_worker.c"
        CWN_RENDER_CLIENT_SOURCE="${cw_dispatch}/render_client.c")
    if(CW_NEPTUNE_WINDOW)
        target_compile_definitions(cocoa_way_neptune_virgl PRIVATE CWN_TRACK_EXIT=1)
        set_source_files_properties("${cw_window}/virgl_client.c" PROPERTIES
            COMPILE_OPTIONS "-include;${cw_stage}/render_socket.h")
    endif()
endif()

if(NOT CW_GRAPHICS_APPLE)
    return()
endif()

enable_language(OBJC)
find_program(CW_XCRUN xcrun REQUIRED)
set(shader "${CMAKE_CURRENT_SOURCE_DIR}/metal/world.metal")
set(library "${CMAKE_CURRENT_BINARY_DIR}/world.metallib")
add_custom_command(OUTPUT "${library}"
    BYPRODUCTS world.air
    COMMAND "${CW_XCRUN}" --sdk macosx metal -target air64-apple-macos14.0 -std=metal3.1
            "-fmodules-cache-path=${CMAKE_CURRENT_BINARY_DIR}/metal-cache" -c "${shader}" -o world.air
    COMMAND "${CW_XCRUN}" --sdk macosx metallib world.air -o "${library}"
    DEPENDS "${shader}" VERBATIM)
set_source_files_properties("${library}" PROPERTIES HEADER_FILE_ONLY TRUE)
add_library(cocoa_way_metal_world STATIC metal/world.m "${library}")
# The application supplies the MTLLibrary; do not bake a build path into the pass.
set_property(TARGET cocoa_way_metal_world PROPERTY CW_WORLD_METALLIB "${library}")

add_library(cocoa_way_neptune_display STATIC
    neptune12/window/display.m neptune12/window/appkit.m)
foreach(target IN ITEMS cocoa_way_metal_world cocoa_way_neptune_display)
    target_compile_options(${target} PRIVATE -fobjc-arc -fblocks)
    target_include_directories(${target} PUBLIC "${CMAKE_CURRENT_SOURCE_DIR}")
    target_link_libraries(${target} PUBLIC cocoa_way_graphics_core
                          PRIVATE "-framework Foundation" "-framework Metal")
endforeach()
# cwn_deliver and cwsi_commit_notify belong to the embedding Neptune host.
target_link_libraries(cocoa_way_neptune_display PRIVATE
                      "-framework AppKit" "-framework QuartzCore" "-framework CoreGraphics")

if(CW_NEPTUNE_HOST)
    find_path(CW_VKD3D_INCLUDE vkd3d.h PATH_SUFFIXES vkd3d REQUIRED)
    find_path(CW_VULKAN_INCLUDE vulkan/vulkan.h REQUIRED)
    find_path(CW_DXN_INCLUDE directx-native/dxn_event.h REQUIRED)
    # The embedding renderer owns vkd3d, DXN and the generated NPT dispatch
    # table. Compile npt.c in that renderer, not against a second wire ABI.
    add_library(cocoa_way_neptune_host STATIC
        neptune12/scanout.c neptune12/window/receiver.c neptune12/window/session.c
        neptune12/loader.c neptune12/event.c neptune12/metal.m)
    target_compile_features(cocoa_way_neptune_host PRIVATE c_std_11)
    target_include_directories(cocoa_way_neptune_host SYSTEM PRIVATE
        "${CW_VKD3D_INCLUDE}" "${CW_VULKAN_INCLUDE}" "${CW_DXN_INCLUDE}")
    target_compile_options(cocoa_way_neptune_host PRIVATE
        -fstack-protector-strong -fno-strict-aliasing
        $<$<COMPILE_LANGUAGE:OBJC>:-fobjc-arc> -fblocks)
    if(CW_NEPTUNE_BORROW_RT)
        target_compile_definitions(cocoa_way_neptune_host PUBLIC CW_NEPTUNE_BORROW_RT=1)
    endif()
    target_link_libraries(cocoa_way_neptune_host PUBLIC cocoa_way_neptune_display cocoa_way_graphics_core)
    set_property(TARGET cocoa_way_neptune_host PROPERTY CW_NPT_ADAPTER
                 "${CMAKE_CURRENT_SOURCE_DIR}/neptune12/window/npt.c")
    # Link PRIVATE from the final renderer. Its generated wire tables and
    # compile definitions must also apply to this TU, not to vkd3d.
    add_library(cocoa_way_neptune_renderer INTERFACE)
    target_sources(cocoa_way_neptune_renderer INTERFACE
                   "${CMAKE_CURRENT_SOURCE_DIR}/neptune12/window/npt.c"
                   "${CMAKE_CURRENT_SOURCE_DIR}/neptune12/window/npt_session.c")
    target_link_libraries(cocoa_way_neptune_renderer INTERFACE cocoa_way_neptune_host)

    if(CW_NEPTUNE_WINDOW)
        # Link this instead of virgl's npt_renderer.c.o, with the projected
        # server objects above. The rest of virgl stays in its own build.
        add_library(cocoa_way_neptune_child OBJECT "${cw_window}/virgl_window.c"
                    "${cw_window}/close_link.c")
        add_dependencies(cocoa_way_neptune_child cocoa_way_virgl_projection)
        if(CW_NPT_START_GATE)
            target_compile_definitions(cocoa_way_neptune_child PRIVATE CW_NPT_START_GATE=1)
        endif()
        target_link_libraries(cocoa_way_neptune_child PRIVATE cwn_virgl_options cocoa_way_neptune_renderer
                              PUBLIC cocoa_way_neptune_host)
        target_include_directories(cocoa_way_neptune_child SYSTEM PRIVATE
            "${cw_npt}" "${CW_VIRGL_SOURCE_DIR}/src/drm"
            "${CW_VIRGL_SOURCE_DIR}/subprojects/directx-native/include"
            "${CW_VIRGL_BUILD_DIR}/src/mesa" "${CW_VIRGL_BUILD_DIR}/src/gallium"
            "${CW_VULKAN_INCLUDE}")
        target_compile_definitions(cocoa_way_neptune_child PRIVATE
            CWN_NPT_RENDERER_SOURCE="${cw_npt}/npt_renderer.c")

        # Optional executable entry point. The launcher must link its own
        # trusted owner hooks and the donor's remaining server objects.
        add_library(cocoa_way_neptune_entry OBJECT "${cw_window}/virgl_main.c")
        target_link_libraries(cocoa_way_neptune_entry PUBLIC cwn_virgl_options
                              cocoa_way_neptune_host)
        target_include_directories(cocoa_way_neptune_entry PUBLIC "${cw_window}")
    endif()

    set(CW_DXMT_NATIVE_INCLUDE "" CACHE PATH "Optional DXMT include/native directory")
    if(CW_DXMT_NATIVE_INCLUDE)
        add_library(cocoa_way_neptune_dxmt STATIC neptune12/window/dxmt.c)
        target_compile_definitions(cocoa_way_neptune_dxmt
            PRIVATE DXMT_NATIVE=1 _WIN32_WINNT=0xa00 NOMINMAX PUBLIC CW_NEPTUNE_DXMT=1)
        target_compile_options(cocoa_way_neptune_dxmt PRIVATE -fblocks -fno-strict-aliasing)
        target_include_directories(cocoa_way_neptune_dxmt SYSTEM PRIVATE
            "${CW_DXMT_NATIVE_INCLUDE}/windows" "${CW_DXMT_NATIVE_INCLUDE}/directx")
        target_link_libraries(cocoa_way_neptune_renderer INTERFACE cocoa_way_neptune_dxmt)
        if(CW_NEPTUNE_WINDOW)
            target_link_libraries(cocoa_way_neptune_entry PUBLIC cocoa_way_neptune_dxmt)
            # Private controller/worker adapter, never linked into a stock server.
            add_library(cocoa_way_neptune_owner OBJECT EXCLUDE_FROM_ALL
                        "${cw_window}/virgl_owner.c")
            target_link_libraries(cocoa_way_neptune_owner PRIVATE cwn_virgl_options
                                  cocoa_way_neptune_dxmt)
            target_compile_options(cocoa_way_neptune_owner PRIVATE -Wall -Wextra -Werror)
            add_library(cocoa_way_neptune_broker STATIC EXCLUDE_FROM_ALL "${cw_window}/broker.c")
            target_include_directories(cocoa_way_neptune_broker PUBLIC "${cw_window}")
            target_compile_features(cocoa_way_neptune_broker PRIVATE c_std_11)
            target_compile_options(cocoa_way_neptune_broker PRIVATE -Wall -Wextra -Werror)

            set(CW_VKD3D_LIBRARY_DIR "" CACHE PATH "Opt in to the private process server with local vkd3d static libraries")
            if(NOT "${CW_VKD3D_LIBRARY_DIR}" STREQUAL "")
                include("${cw_window}/server.cmake")
            endif()
        endif()
    endif()
endif()
