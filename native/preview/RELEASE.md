Just over a year ago, [Cocoa-Way started](https://github.com/J-x-Z/cocoa-way/commit/6cacc62dbc88d69f2eba464264707bd55f1fabba) with a simple goal: put a Linux window on a Mac. With a few hours left in 2026, I want to share the first preview of what comes next. Cocoa-Way can now manage the machine behind that window, too.

**This is a Developer Preview, not the final 3.0 release.** Expect bugs and changes to setup, storage and compatibility. For everyday use, [2.1.6 remains the stable version](https://github.com/J-x-Z/cocoa-way/releases/tag/v2.1.6). Thank you to everyone who tested a build, sent a recording or tracked down a bug this year.

## Start here

Download [Cocoa-Way-3.0-Developer-Preview-arm64.zip](https://github.com/J-x-Z/cocoa-way/releases/download/v3.0.0-preview.1/Cocoa-Way-3.0-Developer-Preview-arm64.zip) on **Apple silicon with macOS 26 or later**. The automatically generated GitHub source archives are not installers.

1. Compare the ZIP's SHA-256 with `SHA256SUMS`. Extract it, open **Install Cocoa-Way** and choose a writable APFS folder under your home directory or on an external drive. This preview is ad hoc signed, not Apple-notarized. If your Mac blocks it, check the download and your local policy before proceeding.
2. Launch **Cocoa-Way** from the new folder. Look for the menu bar icon, not an empty display window. The **Developer Preview Guide** is available there and as a bilingual HTML file in the ZIP.
3. Choose **Virtual Machines → Manage Virtual Machines… → New Virtual Machine**. Try a new ARM64 UEFI Linux install first. Supply your own installation media, keep disks outside the app folder, and back up anything important before experimenting. You do not need Docker, Apple Container or Waypipe for this path.
4. After installing Linux, shut it down and choose **Start + App Windows**. Open the **COCOA_WAY** tools disc in Linux and follow the guide to run an installed Wayland program. Approve the request on the Mac. Closing its window leaves the guest running.

## What's in the download

- **A native VM manager.** Create and boot machines, pause and resume, choose networking and boot media, or adjust CPU and memory on supported stopped machines. Linux runs through Apple's Virtualization framework. A macOS guest requires a compatible restore IPSW.
- **Individual Linux windows.** The guest bridge and Mac viewer use separate graphics, input and control channels. The Mac presents frames with Metal. App Windows supports optional audio output and manual clipboard transfer. Clipboard access is off by default. Audio requires guest VirtIO sound support.
- **Recovery and diagnostics.** Reopen the panel from the menu bar, check a failed start, or select replacement installer media. The bundled CLI and MCP report machine and runtime availability. They do not authorize guest input.
- **An experimental Windows ARM64 VM profile.** This path requires a separate Homebrew QEMU installation and compatible EDK2 firmware. The included Windows ARM64 Tools disc reports adapter and graphics capabilities. It does **not** install a 3D driver. Some Windows 11 installers require TPM 2.0 or Secure Boot that this profile does not provide.

## Graphics work in 3.0

The new architecture separates machine management, guest graphics and native presentation. The [development tree](https://github.com/J-x-Z/cocoa-way/blob/v3.0.0-preview.1/ROADMAP.md) also includes a separate path for running Windows programs through FEX, Proton and Vulkan in an ARM Linux guest. It uses AetherLang for parts of command processing and draw planning. **The public ZIP does not include that runtime, any OS image, Steam or games.** Importing an EXE directly requires a [paired developer build](https://github.com/J-x-Z/cocoa-way/blob/v3.0.0-preview.1/ROADMAP.md#build-or-use-a-paired-preview), not a Windows installation disc.

Here are two short checks from that **separate build** on an M4 MacBook Air ([revision d016ee55](https://github.com/J-x-Z/cocoa-way/commit/d016ee55d339fee9769bfe1c60f4fe5afc274bb4)). These are engineering samples, not performance promises for the download.

| Workload | Timed frames / Metal submissions | P50 | P95 | P99 |
| --- | ---: | ---: | ---: | ---: |
| D3D11 scene | 225 / 231 | 35.77 ms | 42.12 ms | 43.83 ms |
| D3D12 scene | 274 / 277 | 36.56 ms | 40.38 ms | 42.56 ms |

The clock starts when the host receives a frame and stops at a valid Core Animation presentation timestamp. Untimed submissions are excluded, not counted as dropped frames. These numbers are **not FPS, input-to-photon latency or Windows VM benchmarks**. They don't establish online game compatibility.

## Before reporting an issue

- Use a fresh VM for this preview. Check guest architecture, available space, permissions and the installer path first. Shared NAT does not guarantee a route outside a VPN.
- Test one app window at a time. Popups, mixed display scaling and reconnect behavior still vary by application. The paired game build is experimental; some applications can stall during parallel resource loading.
- To roll back, shut down your guests, check where the disks are stored, and return to the stable app. Don't delete a folder containing a VM or personal data. Keep the preview app and tools disc together if you plan to use them again.
- [Report a problem](https://github.com/J-x-Z/cocoa-way/issues) with macOS version, chip, guest, failing step and a short redacted error. Do not attach private paths, credentials, game files or VM disks.

Development now continues on `main`. [Build the VM edition](https://github.com/J-x-Z/cocoa-way/blob/v3.0.0-preview.1/ROADMAP.md#build-the-public-vm-preview) or [verify the source snapshot](https://github.com/J-x-Z/cocoa-way/tree/v3.0.0-preview.1/provenance). The release key fingerprint is `99ea63efccfd0fdbd68e16ed8f03d337f15ec2e4a6a3d64e11d714ea1e542533`.
