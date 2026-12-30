cmake_minimum_required(VERSION 3.21)
project(cwscene LANGUAGES C)

option(CW_NPT_START_GATE "Require the paired CWNC context handshake" OFF)
option(CW_NPT_CLOSE_PORT "Require the exclusive CWNC port" ON)
if(NOT CW_NPT_START_GATE OR NOT CW_NPT_CLOSE_PORT OR CW_CWN_NATIVE OR NOT CW_AETHER_ROOT)
    message(FATAL_ERROR "CWSCENE requires the paired start gate, close port and Aether SDK")
endif()
if(NOT MINGW OR NOT CMAKE_C_COMPILER_ID STREQUAL "Clang" OR
   NOT CMAKE_SYSTEM_PROCESSOR MATCHES "^(AMD64|amd64|x86_64|X86_64)$")
    message(FATAL_ERROR "CWSCENE requires x64 LLVM-MinGW with C23 #embed")
endif()
add_subdirectory(.. sdk)

# No executable or build step is imported from the asset directory.
set(CW_SCENE_INPUTS "" CACHE PATH "Validated LibreQuake fixtures and shaders")
set(CW_NPT_GATE_DLL "" CACHE FILEPATH "App-local DLL from the paired build")
file(READ "${CMAKE_CURRENT_SOURCE_DIR}/inputs.json" pins)
function(check_input path hash)
    file(SHA256 "${path}" actual)
    if(NOT actual STREQUAL hash)
        message(FATAL_ERROR "CWSCENE input changed: ${path}")
    endif()
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${path}")
endfunction()
string(JSON gate_hash GET "${pins}" reference CW12X.DLL 1)
check_input("${CW_NPT_GATE_DLL}" "${gate_hash}")
foreach(name IN ITEMS map.bin pal.bin vs.bin ps.bin root.bin checks.inc poses.inc)
    string(JSON pin GET "${pins}" assets "${name}")
    check_input("${CW_SCENE_INPUTS}/${name}" "${pin}")
    configure_file("${CW_SCENE_INPUTS}/${name}" "inputs/${name}" COPYONLY)
    check_input("${CMAKE_CURRENT_BINARY_DIR}/inputs/${name}" "${pin}")
endforeach()

add_executable(cwscene cwscene.c scene.c world.c)
set_target_properties(cwscene PROPERTIES OUTPUT_NAME CWSCENE SUFFIX ".EXE")
target_include_directories(cwscene PRIVATE "${CMAKE_CURRENT_BINARY_DIR}/inputs")
target_compile_definitions(cwscene PRIVATE _UCRT=1 __USE_MINGW_ANSI_STDIO=0)
target_compile_options(cwscene PRIVATE -std=c23 -O2 -ffp-contract=off -fno-modules
    "--embed-dir=${CMAKE_CURRENT_BINARY_DIR}/inputs"
    -ffunction-sections -fdata-sections -Wformat=2 -Wall -Wextra -Werror)
target_link_options(cwscene PRIVATE -Wl,--no-insert-timestamp,--gc-sections,--threads=1
    -Wl,--stack,8388608 -s)
target_link_libraries(cwscene PRIVATE cocoa_way_dxgi shell32)
