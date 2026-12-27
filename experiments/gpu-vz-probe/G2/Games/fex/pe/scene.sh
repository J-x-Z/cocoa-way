# Sourced only after the add-on manifest is verified, from run.sh --scene.
scene_setup() {
    local scene_id expected=e2e8099d66b07087dda30c9ac6c5652b296eea202b643576c7ee6982ea8ceb2b
    if [[ $route == solid ]]; then
        expected=aebd84accc5b4cace556c81858a8bc135cad6e2bf1274087b359c42f51f59b12
    fi
    scene_id=$(sha256sum "$scene")
    [[ $scene_id == "$expected"\ * ]] ||
        fail 'scene SHA-256 differs from the checked x86_64 build'
    icd=/usr/share/vulkan/icd.d/virtio_icd.json
    node=/dev/dri/renderD128
    [[ -r $icd && -c $node && -r $node && -w $node ]] || fail 'no guest Venus ICD/renderD128 access'
    [[ -r /usr/lib/libvulkan.so.1 && -r /usr/lib/libvulkan_virtio.so ]] || fail 'missing native Vulkan libraries'
    printf 'CW_SCENE_INPUT %s\n' "$scene_id"
    sha256sum "$icd" /usr/lib/libvulkan.so.1 /usr/lib/libvulkan_virtio.so
    # No changes to the extracted console tree, its hashes or a previous Wine prefix.
    cp -a --reflink=auto "$here/wine" "$state/wine"
    cp -a "$addon/wine/." "$state/wine/"
    wine="$state/wine"
    # Wineboot resolves newdev.dll lazily, not through the PE import directory.
    local boot="$here/../fex-pe-wineboot"
    checkdir "$boot"
    cp "$boot/wine/lib/wine/x86_64-windows/newdev.dll" "$wine/lib/wine/x86_64-windows/"
    cp "$scene" "$state/app/cw-scene.exe"
    cp "$addon/x64/"* "$xlib/"
    extra=("FEX_THUNKHOSTLIBS=$addon/host" "VK_DRIVER_FILES=$icd" 'VK_LOADER_LAYERS_DISABLE=~implicit~'
           MESA_SHADER_CACHE_DISABLE=true DXVK_LOG_LEVEL=info DXVK_LOG_PATH=none DXVK_STATE_CACHE=0)
    dll_dir="$state/app"
    if [[ $route == wine ]]; then
        local patch="$here/../fex-pe-wined3d"
        checkdir "$patch"
        dll_dir="$wine/lib/wine/x86_64-windows"
        cp "$patch/wine/lib/wine/x86_64-windows/"{d3d11,dxgi}.dll "$dll_dir/"
        overrides="$overrides;dxgi,d3d11,wined3d,d3dcompiler_47,winevulkan,vulkan-1,opengl32=b"
        extra+=(WINE_D3D_CONFIG=renderer=vulkan)
    else
        local native="$addon/dxvk"
        if [[ $route == veneer || $route == solid ]]; then
            native=/host/.build/play/veneer-dxvk-check/x64
            extra+=(DXVK_SHADER_CACHE=0 'DXVK_CONFIG=dxvk.enableAsyncPipelines = False')
            if [[ $route == solid ]]; then
                native=/host/.build/play/coast-solid-dxvk/x64
                extra+=(CW_COAST_BACKEND=kk-237 'DXVK_FILTER_DEVICE_NAME=Virtio-GPU Venus (Apple M4)')
            fi
        fi
        cp "$native/"{d3d11,dxgi}.dll "$dll_dir/"
        overrides="$overrides;dxgi,d3d11=n;vulkan-1,winevulkan,d3dcompiler_47=b"
    fi
    printf 'CW_SCENE_BACKEND %s\n' "$route"
    if [[ $route == solid ]]; then
        # Check the staged copies with the same coreutils already used for the manifests.
        (cd "$dll_dir" && { printf '%s  cw-scene.exe\n' "$expected"
                           (cd "$native" && sha256sum d3d11.dll dxgi.dll)
                         } | sha256sum -c --quiet -) || fail 'staged SOLID payload differs'
        sha256sum "$dll_dir/"{cw-scene.exe,d3d11.dll,dxgi.dll} | sed 's/^/CW_SOLID_FILE /'
        return
    fi
    sha256sum "$dll_dir/"{d3d11,dxgi}.dll
}

scene_run() {
    local timer pid ignored fd status=0 observed=0 havefd=0
    local log="$state/scene.log" maps="$state/maps"
    local debug=-all,err+all
    if [[ $route == wine ]]; then debug+=,warn+d3d,warn+dxgi; fi
    timeout -k 2 23 "${runtime[@]}" WINEDEBUG="$debug" \
        WINELOADERNOEXEC=1 "$base/bin/FEX" "$loader" "$state/app/cw-scene.exe" \
        --offscreen 1 --frames 121 --sample-every 60 --sync 0 --driver hardware \
        </dev/null >"$state/output" 2>"$log" &
    timer=$!
    # The timeout child execs FEX. Read maps from native Arch, not Wine or the x86 loader.
    local seen=0
    while kill -0 "$timer" 2>/dev/null; do
        pid=
        read -r pid ignored 2>/dev/null <"/proc/$timer/task/$timer/children" || :
        if (( ++seen == 80 || seen == 320 )) && [[ $pid =~ ^[0-9]+$ ]]; then
            printf 'CW_SCENE_INSPECT pid=%s log=%s\n' "$pid" "$(wc -c <"$log")"
            awk '/^State:|^Threads:|^VmRSS:/{print "CW_SCENE_PROCESS " $0}' "/proc/$pid/status" || :
            awk 'tolower($0) ~ /libvulkan|wine|wineserver|kernel32|d3d11|dxgi|scene.exe|ntdll|fex/ &&
                 !seen[$NF]++ {print "CW_SCENE_LOADING " $NF}' "/proc/$pid/maps" | tail -18 || :
            if [[ $route != solid ]]; then tail -4 "$log" | cut -c1-192 || :; fi
        fi
        if [[ $pid =~ ^[0-9]+$ && -r /proc/$pid/maps ]] &&
           grep -Fq 'libvulkan_virtio.so' "/proc/$pid/maps" 2>/dev/null; then
            awk 'tolower($0) ~ /libvulkan|winevulkan|wined3d.dll|vulkan-1.dll|d3d11.dll|dxgi.dll|cw-scene.exe/ &&
                 !seen[$NF]++ {print substr($0,index($0,"/"))}' "/proc/$pid/maps" >"$maps" 2>/dev/null || :
            if [[ $route == solid ]]; then
                havefd=0
                grep -Fxq "$state/app/cw-scene.exe" "$maps" || { sleep 0.05; continue; }
            fi
            for fd in /proc/"$pid"/fd/*; do
                if [[ $fd -ef $node ]]; then havefd=1; break; fi
            done
            if (( havefd )) &&
               grep -Fxq "$dll_dir/d3d11.dll" "$maps" && grep -Fxq "$dll_dir/dxgi.dll" "$maps" &&
               grep -Fq '/winevulkan.so' "$maps" && grep -Fxq "$xlib/libvulkan.so.1" "$maps" &&
               grep -Fxq "$(realpath "$addon/host/libvulkan-host.so")" "$maps" &&
               grep -Fxq "$(realpath /usr/lib/libvulkan.so.1)" "$maps" &&
               grep -Fxq "$(realpath /usr/lib/libvulkan_virtio.so)" "$maps"; then
                observed=1
                printf 'CW_SCENE_FD %s -> %s\n' "$fd" "$node"
                break
            fi
        fi
        sleep 0.05
    done
    wait "$timer" || status=$?
    if [[ -s $maps ]]; then sed -n '1,18s/^/CW_SCENE_MAP /p' "$maps"; fi
    tr -d '\r' <"$state/output" >"$state/summary"
    [[ $(wc -c <"$state/summary") -le 16384 ]] || fail 'oversized Coast receipt'
    sed 's/^/CW_CST /' "$state/summary"
    if grep -q 'DelayLoadFailureHook' "$log"; then
        grep -m 2 'DelayLoadFailureHook' "$log" >&2
        fail 'wineboot unresolved delay import'
    fi
    if [[ $route == solid ]]; then
        # Keep complete eligibility lines (longer than the normal debug excerpt).
        sed -nE 's/\r$//;s/^.*(DXVK: v|\[CW-(solid|ref)\] )/\1/p' "$log" >"$state/solid"
        [[ $(wc -c <"$state/solid") -le 8192 ]] || fail 'oversized SOLID diagnostics'
        sed 's/^/CW_SOLID_LOG /' "$state/solid"
    else
        grep -E 'DXVK: v|Virtio-GPU Venus|Driver :|Maximum supported feature level|Vulkan version|Using the Vulkan renderer' "$log" |
            head -10 | cut -c1-200 || :
    fi
    if (( status != 0 || !observed )); then
        tail -n 7 "$state/ws.log" "$state/server.log" | cut -c1-160 >&2 || :
        grep -Ei 'extension|adapter|device|renderer|feature level|\[CW-ref\]|failed|err:' "$log" |
            grep -v 'validate_state_table' | tail -n 35 | cut -c1-240 >&2 || :
        grep -v 'validate_state_table' "$log" | tail -n 10 | cut -c1-240 >&2 || :
        fail "scene status=$status live_vulkan_path=$observed renderfd=$havefd"
    fi
    if [[ $route == solid ]]; then
        solid_evidence "$state/summary" "$state/solid" || fail 'incomplete or contradictory SOLID evidence'
        printf 'CW_COAST_SOLID_OBSERVED profile=restricted feature_level=none wine=11.0 draws=121 samples=3 present=0 mode=thunk\n'
        return
    fi
    grep -Fxq 'scene=coast-v1 arch=x86_64 size=960x540 period=960 frames=121 sync=0 sample_every=60 request=hardware' "$state/summary" &&
    grep -Fxq 'target=offscreen' "$state/summary" &&
    grep -q '^driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0' "$state/summary" &&
    grep -Fxq 'reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0' "$state/summary" &&
    awk '/^pixel=(0|60|120) hash=[0-9a-fA-F]+ nonuniform=[1-9][0-9]*$/ {n++; pixels[$1]=1; hashes[$2]=1}
         END {exit !(n==3 && length(pixels)==3 && length(hashes)>=2)}' "$state/summary" ||
        fail 'scene output did not demonstrate 121 hardware draws and three varying pixel samples'
    printf 'CW_PE_SCENE_PASS backend=%s wine=11.0 draws=121 samples=3 present=0 mode=thunk\n' "$route"
}

solid_evidence() {
    # Read the diagnostic stream and PE output separately. Only the latter can
    # attest readback; recorded Vulkan commands alone are not GPU completions.
    awk '
        BEGIN {
            need["scene=coast-solid-v1 arch=x86_64 size=960x540 period=960 frames=121 sync=0 sample_every=60 request=hardware"]=1
            need["target=offscreen"]=need["create=coast-solid-v1 hr=0x00000000"]=1
            need["coast_guard=wireframe hr=0x887a0004"]=need["coast_guard=stream_output hr=0x887a0004"]=1
            need["coast_guard=so_stats hr=0x887a0004"]=need["coast_guard=vk_draw_count expected=121 hr=0x00000000"]=1
            need["reason=complete draws=121 samples=3 readback_bytes=6220800 present_calls=0"]=need["exit=0"]=1
        }
        FILENAME == ARGV[1] {
            if ($0=="DXVK: v3.1.1-veneer-3dbfdaa7-cw-coast-solid-v1") version=1
            else if ($0=="[CW-ref] async OFF") off=1
            else if ($0=="[CW-solid] research only: SOLID triangle VS/PS; feature_level=none; no stream output") private++
            else if (/^\[CW-solid\] vk_recorded=121 expected=121 fault=(0|false)$/) recorded++
            else if (/^\[CW-solid\] device=Virtio-GPU Venus \(Apple M4\) driver=venus api=[1-9][0-9]* api_ok=(1|true) graphics=(1|true) push_ok=(1|true) push_bytes=[1-9][0-9]* guest_match=(1|true) / &&
                     / missing_all=fillModeNonSolid fillModeNonSolid=0 geometryShader=1 shaderCullDistance=1 transformFeedback=0 geometryStreams=0 depthClipEnable=1 feature_level=none decision=solid-only$/) {
                if (devices++ && fingerprint!=$0) bad=1
                fingerprint=$0
            } else bad=1
            next
        }
        $0 in need {need[$0]--; next}
        /^adapter=.* feature_level=none$/ {adapter++; next}
        /^driver=hardware warp_fallback=0 dxgi_software=0 software_hint=0 software=not_reported / {driver++; next}
        /^pixel=(0|60|120) hash=[0-9a-f]+ nonuniform=[1-9][0-9]*$/ && length($2)==21 {
            split($3,a,"="); if (a[2]+0 >= 518400 || pixels[$1]++) bad=1
            hashes[$2]=1; next
        }
        /^(pixel|driver|adapter|error|scene|create|coast_guard|reason|target|exit)=/ {bad=1}
        END {
            for (s in need) if (need[s]) bad=1
            exit !(!bad && version && off && private==1 && devices>=2 && recorded==1 &&
                   adapter==1 && driver==1 && length(pixels)==3 && length(hashes)>=2)
        }' "$2" "$1"
}
