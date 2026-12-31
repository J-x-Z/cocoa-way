# Only the private window profile links this executable. Never search for a
# system renderer or pull the donor's original main/worker/client back in.
function(cw_neptune_check_borrow root)
    if(NOT CW_NPT_START_GATE OR NOT CW_NEPTUNE_CW12_DIR OR NOT CW_NEPTUNE_DXMT_DIR OR
       NOT CW_AETHER_ROOT OR NOT TARGET cocoa_way_neptune_owner)
        message(FATAL_ERROR "Borrow build requires the private gated owner, CW12, DXMT and Aether")
    endif()
    get_filename_component(stock "${CW_NEPTUNE_CW12_DIR}" DIRECTORY)
    file(REAL_PATH "${root}" canonical)
    if(NOT IS_ABSOLUTE "${root}" OR NOT "${root}" STREQUAL "${canonical}" OR
       "${root}" STREQUAL "${stock}" OR NOT CW_VKD3D_LIBRARY_DIR STREQUAL "${root}/lib" OR
       NOT CW_VKD3D_INCLUDE STREQUAL "${root}/include/vkd3d" OR
       NOT CW_DXN_INCLUDE STREQUAL "${stock}/include" OR
       NOT CW_DXMT_NATIVE_INCLUDE STREQUAL "${stock}/include/native")
        message(FATAL_ERROR "Expected separate, explicit vkd3d and CW12 projections")
    endif()
    set(record "${root}/receipt.json")
    if(IS_SYMLINK "${record}" OR IS_SYMLINK "${root}/lib" OR IS_SYMLINK "${root}/include" OR
       IS_SYMLINK "${CW_VKD3D_INCLUDE}" OR NOT EXISTS "${record}")
        message(FATAL_ERROR "Missing or indirect borrow input")
    endif()
    file(SIZE "${record}" size)
    if(NOT size EQUAL 4225)
        message(FATAL_ERROR "Unexpected borrow receipt size")
    endif()
    file(READ "${record}" receipt)
    string(SHA256 digest "${receipt}")
    if(NOT digest STREQUAL "3b88d8021449e3b4f91cfb7f9fb5f24f2688fa301a27d879eb620628e100138e")
        message(FATAL_ERROR "Unrecognized vkd3d borrow receipt")
    endif()
    # Use only names below the two selected directories. Each must have a
    # digest in the authenticated receipt, including all 20 public headers.
    file(GLOB inputs CONFIGURE_DEPENDS RELATIVE "${root}" "${root}/lib/*" "${CW_VKD3D_INCLUDE}/*")
    list(LENGTH inputs count)
    if(NOT count EQUAL 23)
        message(FATAL_ERROR "Unexpected borrow header/archive set")
    endif()
    set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${record}")
    foreach(name IN LISTS inputs)
        string(JSON expected GET "${receipt}" files "${name}")
        set(files "${root}/${name}")
        if(name MATCHES "^include/")
            list(APPEND files "${stock}/${name}")
        endif()
        foreach(path IN LISTS files)
            if(IS_SYMLINK "${path}" OR IS_DIRECTORY "${path}" OR NOT EXISTS "${path}")
                message(FATAL_ERROR "Invalid paired vkd3d input: ${name}")
            endif()
            file(SHA256 "${path}" actual)
            if(NOT actual STREQUAL expected)
                message(FATAL_ERROR "Unexpected paired vkd3d input: ${name}")
            endif()
            set_property(DIRECTORY APPEND PROPERTY CMAKE_CONFIGURE_DEPENDS "${path}")
        endforeach()
    endforeach()
endfunction()

function(cw_neptune_add_server)
    set(arch "${CMAKE_OSX_ARCHITECTURES}")
    if(NOT arch)
        set(arch "${CMAKE_SYSTEM_PROCESSOR}")
    endif()
    if(NOT CMAKE_HOST_SYSTEM_NAME STREQUAL "Darwin" OR
       NOT CMAKE_HOST_SYSTEM_PROCESSOR STREQUAL "arm64" OR NOT arch STREQUAL "arm64")
        message(FATAL_ERROR "The private Neptune server requires an arm64 Mac and a single arm64 target")
    endif()
    set(CW_NEPTUNE_MVK_DIR "" CACHE PATH "Local directory with the private renderer's libMoltenVK.dylib")
    set(CW_NEPTUNE_CW12_DIR "" CACHE PATH "Directory with the private CW12 adapter")
    set(CW_NEPTUNE_DXMT_DIR "" CACHE PATH "Directory with the matching DXMT backend")
    set(roots CW_VIRGL_BUILD_DIR CW_VKD3D_LIBRARY_DIR CW_NEPTUNE_MVK_DIR)
    if(CW_NEPTUNE_BORROW_RT)
        set(CW_NEPTUNE_BORROW_DIR "" CACHE PATH "Isolated, build-only vkd3d-borrow output")
        list(APPEND roots CW_NEPTUNE_BORROW_DIR CW_VKD3D_INCLUDE)
    elseif(CW_NEPTUNE_BORROW_DIR)
        message(FATAL_ERROR "A borrow input cannot be used with the stock server")
    endif()
    if(CW_NEPTUNE_CW12_DIR OR CW_NEPTUNE_DXMT_DIR)
        if(NOT CW_NPT_START_GATE OR NOT CW_NEPTUNE_CW12_DIR OR NOT CW_NEPTUNE_DXMT_DIR)
            message(FATAL_ERROR "Both adapter libraries require the private start-gated host")
        endif()
        list(APPEND roots CW_NEPTUNE_CW12_DIR CW_NEPTUNE_DXMT_DIR)
    endif()
    foreach(root IN LISTS roots)
        if(NOT IS_ABSOLUTE "${${root}}" OR NOT IS_DIRECTORY "${${root}}" OR
           "${${root}}" MATCHES "[;$\r\n]")
            message(FATAL_ERROR "${root} must name one existing local directory")
        endif()
    endforeach()
    if(CW_NEPTUNE_BORROW_RT)
        cw_neptune_check_borrow("${CW_NEPTUNE_BORROW_DIR}")
        # This object does not inherit the host library's public definitions.
        target_compile_definitions(cocoa_way_neptune_owner PRIVATE CW_NEPTUNE_BORROW_RT=1 CW_NPT_START_GATE=1)
    endif()

    set(server "${CW_VIRGL_BUILD_DIR}/server/virgl_render_server.p")
    set(objects
        "${server}/render_server.c.o"
        "${server}/render_common.c.o"
        "${server}/render_state.c.o"
        "${server}/meson-generated_.._.._src_gallium_u_format_table.c.o")
    set(virgl
        "${CW_VIRGL_BUILD_DIR}/src/libvirglrenderer.1.dylib"
        "${CW_VIRGL_BUILD_DIR}/src/libvirgl.a"
        "${CW_VIRGL_BUILD_DIR}/src/gallium/libgallium.a"
        "${CW_VIRGL_BUILD_DIR}/src/mesa/libmesa.a"
        "${CW_VIRGL_BUILD_DIR}/subprojects/directx-native/libdirectx-native.a")
    set(vkd3d
        "${CW_VKD3D_LIBRARY_DIR}/libvkd3d.a"
        "${CW_VKD3D_LIBRARY_DIR}/libvkd3d-shader.a"
        "${CW_VKD3D_LIBRARY_DIR}/libvkd3d-common.a")
    # loader.c resolves this at device creation, not at link time. Never
    # rely on the user's DYLD environment or search a Homebrew prefix.
    set(mvk "${CW_NEPTUNE_MVK_DIR}/libMoltenVK.dylib")
    foreach(input IN LISTS objects virgl vkd3d mvk)
        if(NOT EXISTS "${input}" OR IS_DIRECTORY "${input}")
            message(FATAL_ERROR "Missing private Neptune server link input: ${input}")
        endif()
    endforeach()

    set_source_files_properties(${objects} PROPERTIES EXTERNAL_OBJECT TRUE)
    # A cold-boot controller can use the same broker as the native app.
    # Do not link the renderer or its driver dependencies into the owner.
    add_library(cocoa_way_neptune_sponsor MODULE EXCLUDE_FROM_ALL "${CMAKE_CURRENT_LIST_DIR}/broker.c")
    target_compile_features(cocoa_way_neptune_sponsor PRIVATE c_std_11)
    target_compile_options(cocoa_way_neptune_sponsor PRIVATE -Wall -Wextra -Werror)
    set_target_properties(cocoa_way_neptune_sponsor PROPERTIES PREFIX "" SUFFIX ".bundle"
                          OUTPUT_NAME cocoa-way-neptune-sponsor)
    add_executable(cocoa_way_neptune_server EXCLUDE_FROM_ALL ${objects})
    set_target_properties(cocoa_way_neptune_server PROPERTIES
        OUTPUT_NAME cocoa-way-neptune-server LINKER_LANGUAGE C
        BUILD_RPATH "${CW_NEPTUNE_MVK_DIR};${CW_VIRGL_BUILD_DIR}/src"
        BUILD_WITH_INSTALL_RPATH "${CW_NPT_START_GATE}"
        INSTALL_RPATH "@executable_path/../Frameworks")
    if(CW_NPT_START_GATE)
        # Developer kit only: do not put optional guest tools into a normal install.
        set(drivers "${mvk}")
        if(CW_NEPTUNE_CW12_DIR)
            list(APPEND drivers "${CW_NEPTUNE_CW12_DIR}/libcw12.dylib"
                                "${CW_NEPTUNE_DXMT_DIR}/libdxmt-native.dylib")
            # Reject a mismatched private kit before install. The controller
            # also authenticates the installed bytes before opening a board.
            set(expected
                e21bceade8d0638bb2bc041f3166fbd54da19fa0958d8bbaff584afd7958d542
                faaded70381f093d76a2bb96b27c8bf67030779778b3fd9e1e08c4889b9aac05
                088e417ab59cfafe60b1a91f2d243fcc7f6886eef0eec462b9d07809f6ef6f84)
            foreach(driver pin IN ZIP_LISTS drivers expected)
                file(SHA256 "${driver}" actual)
                if(NOT actual STREQUAL pin)
                    message(FATAL_ERROR "Unexpected Neptune driver: ${driver}")
                endif()
            endforeach()
        endif()
        if(NOT CW_NEPTUNE_BORROW_RT)
            install(TARGETS cocoa_way_neptune_server cocoa_way_neptune_sponsor
                DESTINATION MacOS COMPONENT NeptuneWindow EXCLUDE_FROM_ALL)
            install(FILES ${drivers} DESTINATION Frameworks PERMISSIONS OWNER_READ OWNER_EXECUTE
                    COMPONENT NeptuneWindow EXCLUDE_FROM_ALL)
        endif()
    endif()
    target_link_libraries(cocoa_way_neptune_server PRIVATE
        cocoa_way_neptune_owner cocoa_way_neptune_entry
        cocoa_way_neptune_virgl cocoa_way_neptune_child
        ${virgl} m "-framework OpenGL" ${vkd3d})
    # The Venus archives contain LTO objects targeting macOS 27. Keep that
    # minimum local to this link, not the other native graphics consumers.
    if(CMAKE_OSX_DEPLOYMENT_TARGET VERSION_LESS 27.0)
        target_link_options(cocoa_way_neptune_server PRIVATE -mmacosx-version-min=27.0)
    endif()
    target_link_options(cocoa_way_neptune_server PRIVATE "LINKER:-dead_strip_dylibs")
endfunction()

cw_neptune_add_server()
