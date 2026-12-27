import Foundation

@main enum InputPipeTest {
    static func compaction() throws {
        let folder = URL(fileURLWithPath: CommandLine.arguments[0]).deletingLastPathComponent()
        let file = folder.appendingPathComponent("input-test-\(UUID().uuidString)")
        precondition(FileManager.default.createFile(atPath: file.path, contents: nil,
                                                    attributes: [.posixPermissions: 0o600]))
        defer { try? FileManager.default.removeItem(at: file) }
        let channel = try BridgeCommands(path: file.path)
        let batch = Array(repeating: "POINTER move:32767x32767", count: 16)
        for _ in 0..<2622 { try channel.send(batch) }
        let reader = try FileHandle(forWritingTo: file)
        defer { try? reader.close() }
        let size = try reader.seekToEnd()
        precondition(size >= 1 << 20)
        try reader.truncate(atOffset: 0)
        try channel.send(["KEY up:enter"])
        let remaining = try Data(contentsOf: file)
        precondition(remaining == Data("KEY up:enter\n".utf8))
        try reader.truncate(atOffset: 0)
        do {
            try channel.send(["KEY up:enter"])
            preconditionFailure("unexpected truncation accepted")
        } catch let error as CocoaError { precondition(error.code == .fileWriteNoPermission) }
    }

    static func main() throws {
        try compaction()
        let entered = DispatchSemaphore(value: 0)
        let blocked = DispatchSemaphore(value: 0)
        let complete = DispatchSemaphore(value: 0)
        var received: [String] = []
        let writer = ConsoleInputPipe(write: { lines in
            if received.isEmpty {
                entered.signal()
                precondition(blocked.wait(timeout: .now() + 5) == .success)
            }
            precondition(!lines.isEmpty && lines.count <= 16)
            received.append(contentsOf: lines)
            if lines.last == "KEY up:enter" { complete.signal() }
        }, report: { _ in fatalError("unexpected write error") })
        writer.enqueue(["POINTER move:0x0"])
        precondition(entered.wait(timeout: .now() + 5) == .success)
        for n in 1...5000 { writer.enqueue(["POINTER move:\(n)x20"]) }
        writer.enqueue(["KEY down:shift", "POINTER press:5000x20"])
        for n in 5001...7000 { writer.enqueue(["POINTER move:\(n)x20"]) }
        let tail = ["POINTER release:7000x20", "KEY up:shift", "KEY down:enter", "KEY up:enter"]
        writer.enqueue(tail)
        blocked.signal()
        precondition(complete.wait(timeout: .now() + 5) == .success)
        precondition(received == ["POINTER move:0x0", "POINTER move:5000x20", "KEY down:shift",
                                  "POINTER press:5000x20", "POINTER move:7000x20"] + tail)

        let done = DispatchSemaphore(value: 0)
        var count = 0
        let steady = ConsoleInputPipe(write: { lines in
            for line in lines {
                precondition(line == (count.isMultiple(of: 2) ? "KEY down:enter" : "KEY up:enter"))
                count += 1
            }
            if count == 4096 { done.signal() }
        }, report: { _ in fatalError("failed ordered delivery") })
        for _ in 0..<2048 { steady.enqueue(["KEY down:enter", "KEY up:enter"]) }
        precondition(done.wait(timeout: .now() + 5) == .success)
        let error = DispatchSemaphore(value: 0)
        let closed = ConsoleInputPipe(write: { _ in throw CocoaError(.fileWriteOutOfSpace) },
                                      report: { _ in error.signal() })
        closed.enqueue(["KEY down:enter"])
        precondition(error.wait(timeout: .now() + 5) == .success)
        for _ in 0..<300 { closed.enqueue(["KEY up:enter"]) }
        print("Console input: blocked writer, 7,000 moves, button barriers, 4,096 transitions, I/O failure passed")
    }
}
