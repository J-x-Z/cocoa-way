# No inherited desktop, launcher, prefix, credentials or server socket.
kit=$state/kit
unix=$kit/files/lib/wine/aarch64-unix
win=$kit/files/lib/wine/aarch64-windows
loader=$unix/wine
ws=$kit/files/bin-arm64/wineserver
pfx=$kit/files/share/default_pfx_arm64
driver=/usr/share/vulkan/icd.d/virtio_icd.json
overrides='mscoree,mshtml,winemenubuilder.exe,winedbg.exe,winex11.drv=;winewayland.drv=b'
overrides+=';vulkan-1,winevulkan,d3dcompiler_47=b;dxgi,d3d11=n'
runtime=(env -i PATH=/usr/bin:/bin USER=nobody LOGNAME=nobody TZ=UTC LC_ALL=C HOST_LC_ALL=C
    "HOME=$state/home" "XDG_RUNTIME_DIR=$XDG_RUNTIME_DIR" XDG_SESSION_TYPE=wayland
    "TMPDIR=$state/run" "XDG_DATA_HOME=$state/data" "XDG_CONFIG_HOME=$state/config"
    "XDG_CACHE_HOME=$state/cache" "FONTCONFIG_FILE=$state/fonts.conf"
    "FEX_APP_DATA_LOCATION=$state/data/" "FEX_APP_CACHE_LOCATION=$state/cache/"
    "FEX_APP_CONFIG_LOCATION=$state/config/" FEX_DISABLETELEMETRY=1 FEX_SILENTLOG=0
    "ALSA_CONFIG_PATH=$state/cwqa.conf" "ALSA_PLUGIN_DIR=$state/addon/usr/lib"
    "LD_LIBRARY_PATH=$unix:$state/addon/usr/lib:$kit/arm-libs:/usr/lib"
    "STEAM_COMPAT_DATA_PATH=$state/compat" "STEAM_COMPAT_CLIENT_INSTALL_PATH=$state/client"
    SteamGameId=0 SteamAppId=0 PROTON_NO_FSYNC=1 PROTON_DISABLE_NVAPI=1 PROTON_USE_ARM64=1
    "WINEPREFIX=$state/compat/pfx/" "WINESERVER=$ws" "WINELOADER=$loader"
    "WINEDLLOVERRIDES=$overrides" "XKB_CONFIG_ROOT=$state/addon/usr/share/xkeyboard-config-2"
    "VK_DRIVER_FILES=$driver" 'VK_LOADER_LAYERS_DISABLE=~implicit~' MESA_SHADER_CACHE_DISABLE=true
    DXVK_LOG_LEVEL=info DXVK_LOG_PATH=none DXVK_STATE_CACHE=0 DXVK_SHADER_CACHE=0
    WINEDEBUG=-all,err+all,warn+vulkan,trace+waylanddrv,trace+loaddll,trace+ver,+pid)
