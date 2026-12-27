# Cocoa-Way Guest Tools v1

One guest process per trusted local stdin/stdout pipe. No listener, installer,
shell, arbitrary commands, other-process inspection, clipboard or display control.
Only an explicit Windows graphics status request loads the graphics APIs.
The caller owns the pipe and process lifetime. Session IDs are not authentication.
With no flags the agent is read-only on both platforms. Modes take at most one
platform-specific flag; other options or arguments exit 2.

## Build

From this directory on the external volume, using Go 1.24+ (standard library only):

```sh
out="$(pwd)/../target/guest-win"
mkdir -p "$out/tmp" "$out/home"
export HOME="$out/home" TMPDIR="$out/tmp" GOTMPDIR="$out/tmp" GOCACHE="$out/cache"
export GOPATH="$out/gopath" GOMODCACHE="$out/mod" CGO_ENABLED=0 GOMAXPROCS=1
export GOENV=off GOWORK=off GOTOOLCHAIN=local GOPROXY=off GOSUMDB=off
go test -p 1 -buildvcs=false -trimpath .
go vet -p 1 -buildvcs=false .
GOOS=windows GOARCH=arm64 go vet -p 1 -buildvcs=false .
GOOS=linux GOARCH=arm64 go build -p 1 -buildvcs=false -trimpath -o "$out/cocoa-way-guest-linux-arm64" .
GOOS=windows GOARCH=arm64 go build -p 1 -buildvcs=false -trimpath -o "$out/cocoa-way-guest-windows-arm64.exe" .
GOOS=windows GOARCH=amd64 go build -p 1 -buildvcs=false -trimpath -o "$out/cocoa-way-guest-windows-amd64.exe" .
```

Tests use temporary catalog fixtures, an injected launch counter and simulated
graphics results. No apps start or Windows graphics APIs run in these tests.

## Run inside ARM Linux

Place the Linux binary in the guest. As a regular guest user:

```sh
chmod +x ./cocoa-way-guest-linux-arm64
./cocoa-way-guest-linux-arm64 <<'EOF'
{"v":1,"id":1,"method":"hello"}
{"v":1,"id":2,"method":"status"}
{"v":1,"id":3,"method":"apps.list"}
EOF
```

Use the same lines over redirected stdio with the matching Windows executable.
Example replies (opaque values abbreviated):

```jsonl
{"v":1,"id":1,"result":{"protocol":"cocoa-way.guest","session":"S","capabilities":["status","apps.list"]}}
{"v":1,"id":2,"result":{"os":"linux","arch":"arm64"}}
{"v":1,"id":3,"result":{"apps":[{"id":"A","name":"Calculator","launchable":false}],"truncated":false}}
```

## Wire contract

- One UTF-8 JSON object per LF (CRLF accepted), at most 65,536 bytes excluding
  the terminator, one reply in order. No banner. Use positive uint32 request IDs;
  replies echo them. Only the exact fields shown are accepted, no duplicates.
- Send `hello` first. A rejected version returns `{"v":1,"id":1,"error":"unsupported_version"}`;
  retry v1 on that pipe. Other methods before negotiation return `hello_required`.
  A second successful-session hello returns `already_negotiated`. Use only
  advertised capabilities; unavailable methods return `unsupported_method`.
- Malformed envelopes return `invalid_request` with ID 0. Oversized input is
  drained through the next LF and returns `frame_too_large` with ID 0. Continue on
  the next line. EOF ends the session; a partial last line is never executed
  (`unterminated_frame`). Reconnect by starting a new process and negotiating again.
- `apps.list` snapshots up to 64 labels (96 bytes each, 1,024 entries scanned).
  IDs remain stable only on this pipe. `truncated` indicates a scan cap or
  incomplete subtree, not the count of filtered items. An inaccessible catalog
  returns `catalog_unavailable` unless the fixed Windows action below is available.
  Treat names as untrusted display text, not commands.
- Linux: visible `Type=Application` base names from regular top-level
  `/usr/share/applications/*.desktop` files up to 64 KiB. Windows menu: machine-wide
  `C:\ProgramData\Microsoft\Windows\Start Menu\Programs` shortcut labels only
  (three subdirectory levels; no Startup, reparse points or target resolution).
  No user menus, paths, arguments, localized overrides or shortcut payloads.
  This is menu metadata, not a check that each target works.

## Optional Windows ARM64 VirtIO port

Off by default. This is a worker API, not a new production CLI or GUI switch.
Only an installed Windows ARM64 disk boot can opt in. No port is added to
installation, preparation, x64 or frozen checks.

1. Before launching the worker, create a fresh `let pair = try GuestPort.channel()`.
   Keep `pair.host` in the caller. Pass only `pair.device` to the worker as an
   inherited non-stdio FD and close the caller's copy of that end after spawn.
   In the worker construct `try QEMUGuestPort(device: inheritedHandle)` and pass
   it as `guestPort:` to `WindowsQEMU.execute` (or `QEMUSession.run`). The worker
   passes that FD once to the QEMU socket chardev and closes its copy. There
   is no listening socket. QMP stays on stdio. Never use the QMP pipe, the
   Linux publication channel, or an existing negotiated stream for this.
2. In the Windows guest, with a compatible signed ARM64 VirtIO serial driver
   already installed and access already granted to the current account, run
   `.\cocoa-way-guest-windows-arm64.exe --virtio-serial` once. The only device
   opened is `\\.\Global\org.cocoaway.guest.v1`. The agent writes
   `CW_WINDOWS_V1` followed by LF and serves the same v1 JSON frames. Only
   `status` is advertised. No app list, launch, stdio fallback or installer.
3. After starting the agent, on the caller's main actor use
   `let session = try GuestDiagnostics(windowsVirtioPort: pair.host)` and
   `let status = try await session.status()`. Only on explicit request use
   `let graphics = try await session.graphics()` on the same session. Call
   `session.stop()` and close the host handle when done. The worker's QMP
   loop is synchronous; do not run the host reader on that blocked thread.

For local diagnostics instead of a UI, pass the still-unused host socket
as an inherited FD (>=3) to `scripts/test-guest-tools.py --windows-graphics-fd N`.
The script **does not start QEMU**. The older `--graphics-fd N` expects raw
stdio v1 without the readiness marker. Both print only the validated report.

An absent or old agent, missing driver, denied access or invalid handshake
means `WindowsPortError.unavailable`, not a GPU result. The host cannot
distinguish those causes from silence. Each wait is bounded to eight seconds.
If the first wait was completely silent, an explicit `status()` may try again
after the agent starts. No automatic retries or replay after partial traffic.
The [vioser driver](https://github.com/virtio-win/kvm-guest-drivers-windows/blob/master/vioserial/sys/Port.c)
can restrict access to administrators and SYSTEM. No token elevation, ACL
changes or driver installation are attempted. Local socketpair tests simulate
Windows identity and graphics; they do not establish Windows driver support.

## Optional Windows graphics status

Use the same executable with no flags and a dedicated diagnostic pipe. Send
these lines in order, reading each reply before the next request:

```jsonl
{"v":1,"id":1,"method":"hello"}
{"v":1,"id":2,"method":"status","diagnostics":"graphics"}
```

This is the only accepted diagnostic selector, only on `status`. No adapter,
path, argument or command input. The existing hello capabilities and plain
`status` replies are unchanged. Do not send this extension through the strict
catalog decoder. A pre-extension agent returns `invalid_request` (ID 0);
an unsupported platform returns `diagnostics_unavailable` with the request ID.
Treat both as unavailable, not as a negative GPU result. Plain status still
works. The first probe is cached per pipe; reconnect after a driver change.
Bound the caller's wait for driver calls and discard the pipe on timeout.

Example **synthetic** response with unavailable system exports:

```jsonl
{"v":1,"id":2,"result":{"os":"windows","arch":"arm64","graphics":{"execution":"native","dxgi":false,"d3d11":false,"compiler_47":false,"enumeration":"unavailable","adapters":[]}}}
```

- `execution` is `native`, `emulated` or `unknown` per IsWow64Process2 and the
  process architecture. `dxgi`, `d3d11`, `compiler_47` mean System32 exports
  CreateDXGIFactory1, D3D11CreateDevice and D3DCompile resolved, respectively.
  A false value need not mean a missing file. No shaders are compiled.
- `enumeration`: `unavailable` (no DXGI export), `factory_failed`, `failed`
  (partial list possible), `complete` or `limited` (8 entries, no ninth query).
  Factory or enumeration errors may include a fixed hexadecimal `hresult`.
- Each adapter has a zero-based DXGI `index`, numeric `vendor_id` and
  `device_id` (model IDs), `kind` and `device_test`. Kinds: `candidate`,
  `software`, `remote`, `basic`, `excluded` (name filter), `unknown` or
  `descriptor_failed` (ignore IDs). No names, LUIDs or paths are returned.
  Optional `driver_version` is a four-part [DXGI package version hint](https://learn.microsoft.com/en-us/windows/win32/api/dxgi/nf-dxgi-idxgiadapter-checkinterfacesupport),
  not proof of a working D3D11 driver.
- Only native candidates with the D3D11 export attempt [D3D11CreateDevice](https://learn.microsoft.com/en-us/windows/win32/api/d3d11/nf-d3d11-d3d11createdevice)
  with the explicit adapter, driver type UNKNOWN and levels 11_1 then 11_0.
  `device_test` is the negotiated `11_1` or `11_0`, `failed`, `invalid_result`
  or `not_tested`. Descriptor or creation failures include adapter `hresult`.
  No WARP fallback. The temporary device is released without drawing.
  This does not verify adapter binding, pixels, Present or host acceleration.
  For the separate offscreen check see [the probe](../experiments/windows-graphics/probe/README.md).

## Optional Linux launch

Start `./cocoa-way-guest-linux-arm64 --allow-calculator` in a non-root guest
desktop session. Only if hello advertises `apps.launch` and the current list
marks an item `launchable:true`, send its exact ID on the same pipe:

```jsonl
{"v":1,"id":4,"method":"apps.launch","app_id":"A"}
```

Only `org.gnome.Calculator.desktop` named Calculator can qualify. The agent starts
the fixed system ELF `/usr/bin/gnome-calculator` with no arguments or inherited
stdio, never the entry's Exec line. One attempt per session, including failures.
`{"v":1,"id":4,"result":{"started":true}}` means process creation, not a visible
window. Unknown, stale or spent IDs return `not_launchable`; a failed start
returns `launch_failed`.

## Optional Windows launch

Start the matching ARM64 or x64 agent with **only** `--allow-charmap` from a
regular, non-elevated interactive Windows desktop. No service or administrator
setup is needed. The only action is Windows Character Map, with no arguments.
The agent checks for a nonzero session, an unelevated process token, the current
input desktop, and a nonempty regular `C:\Windows\System32\charmap.exe` under
the OS-reported system directory. It rejects reparse points along that path.
Unsupported or unavailable at startup means the normal read-only protocol.

The launch exchange is unchanged. Example with abbreviated opaque IDs (one
request followed by its reply, with an empty but accessible Start menu):

```jsonl
{"v":1,"id":1,"method":"hello"}
{"v":1,"id":1,"result":{"protocol":"cocoa-way.guest","session":"S","capabilities":["status","apps.list","apps.launch"]}}
{"v":1,"id":2,"method":"status"}
{"v":1,"id":2,"result":{"os":"windows","arch":"arm64"}}
{"v":1,"id":3,"method":"apps.list"}
{"v":1,"id":3,"result":{"apps":[{"id":"A","name":"Character Map (Windows test)","launchable":true}],"truncated":false}}
{"v":1,"id":4,"method":"apps.launch","app_id":"A"}
{"v":1,"id":4,"result":{"started":true}}
```

The agent reserves one of 64 slots for the synthetic action. If the menu is
inaccessible or a label is displaced, `truncated` is true. Shortcut entries
are always read-only, even with an identical name. Use only the fresh
`launchable:true` entry's ID on this same pipe after an explicit request;
never select by name, position, session ID or path. No extra nonce or fields.

One attempt per pipe. The ID is consumed before rechecking support. A failed
recheck or start returns `launch_failed`; stale, unknown or spent IDs return
`not_launchable`. A repeat list shows the entry as read-only. The agent calls
`CreateProcessW` directly with the fixed executable and working directory,
normal window display and no inherited handles. It passes no files, never
controls a window or process, and closes both returned handles immediately.
`started:true` reports process creation, not successful GUI initialization.
