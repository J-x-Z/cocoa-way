import Darwin
import Foundation

struct HarnessError: Error, CustomStringConvertible {
    let description: String
    init(_ message: String) { description = message }
}

typealias Channel = GuestChannel

func previewArgs(_ flags: [String: String]) -> [String] {
    if flags["CW_TERMINAL_PACED"] == "1" { return ["--paced"] }
    guard flags["CW_SURFACE_PREVIEW"] == "1" else { return [] }
    return ["--preview", flags["CW_SURFACE_PREVIEW_SLOTS"] == "2" ? "2" : "3"]
}

func launchHost(_ path: String, channels: [Channel]) throws -> pid_t {
    var arguments: [String] = []
    let flags = ProcessInfo.processInfo.environment
    if flags["CW_VIEWER_GTK"] == "1" {
        if flags["CW_VIEWER_FIREFOX"] == "1" {
            if let slots = flags["CW_FIREFOX_SLOTS"], ["2", "3"].contains(slots) {
                let cost = flags["CW_FIREFOX_COST"] == "1" ? "-cost" : ""
                arguments.append("--check-firefox-" + slots + cost)
            } else {
                arguments.append("--check-firefox")
            }
        } else if let scale = flags["CW_VIEWER_QT"], ["1", "1.5", "2"].contains(scale) {
            arguments.append("--check-qt-\(scale)")
        } else if flags["CW_VIEWER_TREE"] == "1" {
            arguments.append("--check-gtk-tree")
        } else if flags["CW_VIEWER_MENU"] == "1" {
            arguments.append("--check-gtk-menu")
        } else {
            arguments.append(flags["CW_VIEWER_PAIR"] == "1" ? "--check-gtk-windows" : "--check-gtk")
        }
        if channels.count >= 4 { arguments.append("--pointer") }
        if channels.count == 5 {
            arguments.append("--clipboard-text")
            if flags["CW_VIEWER_PNG"] == "1" { arguments.append("--clipboard-png") }
        }
        if flags["CW_VIEWER_DEMAND"] == "1" { arguments.append("--on-demand") }
    } else {
        arguments += previewArgs(flags)
        if flags["CW_TERMINAL_TYPING"] == "1" {
            arguments.append("--typing")
            if flags["CW_TERMINAL_DIFF_REPLAY"] == "1",
               flags["CW_TERMINAL_MODE"] == "rect", flags["CW_WAYPIPE_REFERENCE"] == nil {
                arguments.append("--diff-replay")
            }
        }
        if let ref = flags["CW_WAYPIPE_REFERENCE"] {
            arguments.append("--compare-waypipe")
            arguments.append(ref)
            if flags["CW_WAYPIPE_REFERENCE_FIRST"] == "1" {
                arguments.append("--first")
            }
        }
    }
    return try spawnDisplay(path, channels: channels, arguments: arguments)
}

struct Outcome {
    private var line = Data()
    private var token: String?
    private(set) var guestStatus: Int32?
    var hostStatus: Int32?
    var stopped = false
    var passed: Bool { stopped && guestStatus == 0 && hostStatus == 0 }

    // hvc0 also carries kernel and child diagnostics. Only PID 1 knows the
    // fresh token when it prints the final line; neither stream carries packets.
    mutating func receive(_ bytes: Data, ready: () throws -> Void) throws {
        for byte in bytes {
            if byte != 10 {
                if line.count < 128 { line.append(byte) }
                continue
            }
            defer { line.removeAll(keepingCapacity: true) }
            guard line.count < 128 else { continue }
            let fields = String(decoding: line, as: UTF8.self).split(whereSeparator: \.isWhitespace)
            if token == nil, fields.count == 2, fields[0] == "CW_SURFACE_READY",
               fields[1].count == 32, fields[1].allSatisfy(\.isHexDigit) {
                token = String(fields[1])
                try ready()
            } else if let token, fields.count == 3, fields[0] == "CW_SURFACE_EXIT", fields[1] == token {
                guard guestStatus == nil, let status = Int32(fields[2]) else {
                    throw HarnessError("invalid guest exit record")
                }
                guestStatus = status
            }
        }
    }
}
