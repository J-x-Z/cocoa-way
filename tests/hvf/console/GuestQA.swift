import Foundation

// Compiled only by the offline lab. These sequences enter the same ordered
// HID queue as the view; they never synthesize events in the macOS session.
enum GuestQA {
    static func fixture(_ name: String) -> [String]? {
        switch name {
        case "audit": return ["KEY ctrl+shift+f3"]
        case "run": return ["KEY win+r"]
        case "esc", "shift", "enter", "tab": return ["KEY " + name]
        case "clear": return ["KEY ctrl+a", "KEY backspace"]
        case "desktop": return ["KEY win+d"]
        case "close": return ["KEY alt+f4"]
        case "d", "e", "f": return ["KEY text:" + name + ":\\qa.cmd"]
        case "drivers": return ["KEY text:d:\\drvchk.cmd"]
        case "off": return ["KEY text:shutdown /s /t 0"]
        case "oobe": return ["KEY text:c:\\windows\\system32\\sysprep\\", "KEY text:sysprep.exe /oobe /shutdown"]
        default: return nil
        }
    }

    static func read(trial: @escaping @MainActor @Sendable (Bool) -> Void,
                     emit: @escaping @MainActor @Sendable ([String]) -> Void) {
        DispatchQueue.global(qos: .userInitiated).async {
            while let line = readLine() {
                if line == "pointer" || line == "baseline" {
                    DispatchQueue.main.async { trial(line == "pointer") }
                } else if let lines = fixture(line) {
                    DispatchQueue.main.async { emit(lines) }
                } else if line == "sweep" {
                    // Bounded move-only sequence, no click, display request on
                    // the normal path. Do not burst to catch up a stalled run.
                    let start = DispatchTime.now().uptimeNanoseconds
                    for i in 0..<360 {
                        let x = 6000 + abs(i % 120 - 60) * 340
                        DispatchQueue.main.sync { emit(["POINTER move:\(x)x13200"]) }
                        let next = start + UInt64(i + 1) * 1_000_000_000 / 60
                        let now = DispatchTime.now().uptimeNanoseconds
                        if now < next { Thread.sleep(forTimeInterval: Double(next - now) / 1e9) }
                        else if now - next > 100_000_000 { break }
                    }
                } else {
                    FileHandle.standardError.write(Data("Unknown QA fixture\n".utf8))
                }
            }
        }
    }
}
