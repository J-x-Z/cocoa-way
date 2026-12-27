cmake_minimum_required(VERSION 3.20)
project(neptune_probe LANGUAGES C OBJC)

get_filename_component(lab "${CMAKE_CURRENT_SOURCE_DIR}/../../../target/neptune-lab" ABSOLUTE)
set(src "${lab}/vr/src")
set(VIRGL_MAJOR_VERSION 1)
set(VIRGL_MINOR_VERSION 3)
set(VIRGL_MICRO_VERSION 0)
configure_file("${src}/virgl-version.h.meson" virgl-version.h @ONLY)

# The pinned Neptune worker needs Mesa utilities, not the GL or VM stack.
file(GLOB neptune "${src}/neptune/npt_*.c")
list(REMOVE_ITEM neptune "${src}/neptune/npt_hostmem.c") # Linux udmabuf only
add_executable(probe probe.m ${neptune} "${src}/virgl_util.c")
foreach(util bitscan hash_table os_file os_misc ralloc u_cpu_detect u_debug u_math anon_file)
  target_sources(probe PRIVATE "${src}/mesa/util/${util}.c")
endforeach()
target_include_directories(probe PRIVATE . "${CMAKE_CURRENT_BINARY_DIR}" "${lab}/dxn/include"
  "${src}" "${src}/neptune" "${src}/drm" "${src}/mesa" "${src}/mesa/compat"
  "${src}/mesa/pipe" "${src}/mesa/util" "${src}/gallium/include"
  "${src}/gallium/auxiliary" "${src}/gallium/auxiliary/util")
target_compile_options(probe PRIVATE -std=gnu11 -fno-strict-aliasing
  -imacros "${CMAKE_CURRENT_SOURCE_DIR}/config.h" -DHAVE_CONFIG_H=1)
target_compile_definitions(probe PRIVATE LAB_PATH="${lab}")
target_link_options(probe PRIVATE -Wl,-dead_strip)
target_link_libraries(probe PRIVATE objc)
