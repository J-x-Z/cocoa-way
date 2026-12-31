import Darwin
import Foundation

/// Compile with InputSocket.swift alone. Run with no arguments: the Python
/// launcher below passes only the designated endpoint to each child.
@main enum InputSocketTest {
    private enum Failure: Error { case unexpectedResult }
    private static let batch = Array(repeating: "KEY " + String(repeating: "x", count: 124), count: 16)
    private static let transitions = ["KEY down:left", "POINTER move:1x2", "KEY up:left"]

    private static func expect(_ code: POSIXErrorCode, _ body: () throws -> Void) throws {
        do {
            try body()
            throw Failure.unexpectedResult
        } catch let error as POSIXError where error.code == code {}
    }

    private static func receive(_ fd: Int32) throws {
        guard fd > STDERR_FILENO, getenv("CW_CONSOLE_FD") == nil,
              let value = getenv("CW_INPUT_FD"), String(cString: value) == String(fd)
        else { throw Failure.unexpectedResult }
        let expected = Data(((batch + transitions).joined(separator: "\n") + "\n").utf8)
        let file = FileHandle(fileDescriptor: fd, closeOnDealloc: true)
        var received = Data()
        while let part = try file.read(upToCount: 73), !part.isEmpty {
            received.append(part)
            guard received.count <= expected.count else { throw Failure.unexpectedResult }
        }
        guard received == expected else { throw Failure.unexpectedResult }
    }

    private static func writer(_ mode: String, fd: Int32) throws {
        let socket = try InputSocket(fd: fd)
        guard fcntl(fd, F_GETFD) == FD_CLOEXEC, fcntl(fd, F_GETFL) & O_NONBLOCK != 0
        else { throw Failure.unexpectedResult }
        switch mode {
        case "send":
            for invalid in [[], batch + ["KEY enter"], ["KEY enter", "RESET"], ["SAVE x"],
                            ["KEY x\nPOINTER move:1x2"], ["KEY x\r"], ["KEY \t"], ["KEY \0"],
                            ["KEY \u{7f}"], ["KEY \u{80}"], [batch[0] + "x"]] {
                try expect(.EINVAL) { try socket.send(invalid) }
            }
            try socket.send(batch)
            try socket.send(transitions)
            return
        case "closed":
            try socket.send(["KEY enter"])
            var event = pollfd(fd: fd, events: Int16(POLLIN), revents: 0)
            guard poll(&event, 1, 2000) > 0 else { throw Failure.unexpectedResult }
            try expect(.EPIPE) { try socket.send(transitions) }
        case "timeout":
            let start = DispatchTime.now().uptimeNanoseconds
            try expect(.ETIMEDOUT) { try socket.send(batch) }
            let elapsed = DispatchTime.now().uptimeNanoseconds - start
            guard (200_000_000...2_000_000_000).contains(elapsed) else { throw Failure.unexpectedResult }
        default:
            throw Failure.unexpectedResult
        }
        guard fcntl(fd, F_GETFD) < 0, errno == EBADF else { throw Failure.unexpectedResult }
        try expect(.EPIPE) { try socket.send(transitions) }
    }

    static func main() {
        do { try run() }
        catch let error as POSIXError { exit(error.code.rawValue) }
        catch { exit(1) }
    }

    private static func run() throws {
        let args = CommandLine.arguments
        if args.count == 1 {
            let parent = Process()
            parent.executableURL = URL(fileURLWithPath: "/usr/bin/python3")
            parent.arguments = ["-I", "-B", "-c", launcher, args[0]]
            try parent.run()
            parent.waitUntilExit()
            guard parent.terminationStatus == 0 else { throw Failure.unexpectedResult }
            return
        }
        guard args.count == 3, let fd = Int32(args[2]) else { throw Failure.unexpectedResult }
        switch args[1] {
        case "receive": try receive(fd)
        case "reject": try expect(.EINVAL) { _ = try InputSocket(fd: fd) }
        default: try writer(args[1], fd: fd)
        }
    }

    private static let launcher = #"""
    import os, socket, subprocess, sys

    def run(mode, fd, env=None, inherit=True, relay=False):
        key = "CW_INPUT_FD" if mode == "receive" else "CW_CONSOLE_FD"
        child = {key: str(fd)} if env is None else env.copy()
        if "TMPDIR" in os.environ:
            child["TMPDIR"] = os.environ["TMPDIR"]
        args = [sys.argv[1], mode, str(fd)]
        if relay:
            # An otherwise valid same-uid socket whose creator is the grandparent.
            script = ("import subprocess,sys; subprocess.run(sys.argv[1:], "
                      "pass_fds=(int(sys.argv[-1]),), check=True, timeout=3)")
            args = [sys.executable, "-I", "-B", "-c", script] + args
        return subprocess.Popen(args, env=child,
            pass_fds=(fd,) if inherit else (), stdin=subprocess.DEVNULL,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE)

    def check(p):
        try:
            out, err = p.communicate(timeout=4)
        except subprocess.TimeoutExpired:
            p.kill()
            p.wait()
            raise
        assert p.returncode == 0 and not out and not err, (p.args[1], p.returncode)

    def pair():
        tx, rx = socket.socketpair(socket.AF_UNIX, socket.SOCK_STREAM)
        tx.setsockopt(socket.SOL_SOCKET, socket.SO_SNDBUF, 1024)
        rx.settimeout(3)
        return tx, rx

    tx, rx = pair()
    n = tx.fileno()
    for env in [{}, {"CW_CONSOLE_FD": str(n+1)}, {"CW_CONSOLE_FD": "+"+str(n)},
                {"CW_CONSOLE_FD": str(n), "CW_INPUT_FD": str(n)},
                {"CW_CONSOLE_FD": str(n), "BRIDGEVM_INPUT_CONTROL": "unused"}]:
        check(run("reject", n, env))
    check(run("reject", 2, inherit=False))
    check(run("reject", 2147483647, inherit=False))
    check(run("reject", n, relay=True))
    with open(os.devnull, "rb") as file:
        check(run("reject", file.fileno()))
    a, b = socket.socketpair(socket.AF_UNIX, socket.SOCK_DGRAM)
    check(run("reject", a.fileno()))
    a.close()
    b.close()

    # A 2064-byte batch exceeds the sender's buffer. Read in small pieces
    # from a sibling process and check exact ordering, framing and EOF.
    rx.setblocking(True)
    reader = run("receive", rx.fileno())
    writer = run("send", n)
    tx.close()
    rx.close()
    check(writer)
    check(reader)

    tx, rx = pair()
    writer = run("closed", tx.fileno())
    tx.close()
    assert rx.recv(10, socket.MSG_WAITALL) == b"KEY enter\n"
    rx.close()
    check(writer)

    # Do not drain until the failed batch has closed the stream.
    tx, rx = pair()
    writer = run("timeout", tx.fileno())
    tx.close()
    check(writer)
    prefix = rx.recv(4096)
    assert 0 < len(prefix) < 2064 and not prefix.endswith(b"\n")
    assert ((b"KEY " + b"x"*124 + b"\n") * 16).startswith(prefix)
    assert not rx.recv(1)
    rx.close()
    """#
}
