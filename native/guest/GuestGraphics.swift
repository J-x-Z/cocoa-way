import Foundation

/// Guest-reported device creation, never a claim of pixel or host GPU verification.
struct GuestGraphics: Codable, Equatable, Sendable {
    static let windowsReady = Data("CW_WINDOWS_V1".utf8)
    static let request = Data((#"{"v":1,"id":4,"method":"status","diagnostics":"graphics"}"# + "\n").utf8)
    private static let windowsD3D12Ready = Data("CW_WINDOWS_D3D12_V1".utf8)
    private static let d3d12Request = Data((#"{"v":1,"id":4,"method":"status","diagnostics":"graphics_d3d12"}"# + "\n").utf8)

    enum Query: Sendable {
        case graphics, graphicsD3D12

        init(windowsMarker: Data) throws {
            switch windowsMarker {
            case GuestGraphics.windowsReady: self = .graphics
            case GuestGraphics.windowsD3D12Ready: self = .graphicsD3D12
            default: throw GuestCatalogClient.Failure.invalidReply
            }
        }

        var request: Data {
            self == .graphicsD3D12 ? GuestGraphics.d3d12Request : GuestGraphics.request
        }
    }

    enum Execution: String, Codable, Sendable { case native, emulated, unknown }
    enum Enumeration: String, Codable, Sendable {
        case unavailable, factoryFailed = "factory_failed", failed, complete, limited
    }

    struct Adapter: Codable, Equatable, Sendable {
        enum Kind: String, Codable, Sendable {
            case candidate, software, remote, basic, excluded, unknown, descriptorFailed = "descriptor_failed"
        }
        enum DeviceTest: String, Codable, Sendable {
            case notTested = "not_tested", failed, invalidResult = "invalid_result"
            case level11_0 = "11_0", level11_1 = "11_1"
        }
        enum D3D12Test: String, Codable, Sendable {
            case notTested = "not_tested", created, failed, invalidResult = "invalid_result"
        }
        let index: UInt32
        let kind: Kind
        let vendorID: UInt32
        let deviceID: UInt32
        let driverVersion: String?
        let deviceTest: DeviceTest
        let hresult: String?
        let d3d12Test: D3D12Test?
        let d3d12HResult: String?

        enum CodingKeys: String, CodingKey {
            case index, kind, hresult
            case vendorID = "vendor_id", deviceID = "device_id", driverVersion = "driver_version"
            case deviceTest = "device_test"
            case d3d12Test = "d3d12_test", d3d12HResult = "d3d12_hresult"
        }
    }

    let execution: Execution
    let dxgi: Bool
    let d3d11: Bool
    let d3d12: Bool?
    let compiler47: Bool
    let enumeration: Enumeration
    let hresult: String?
    let adapters: [Adapter]

    enum CodingKeys: String, CodingKey {
        case execution, dxgi, d3d11, d3d12, enumeration, hresult, adapters
        case compiler47 = "compiler_47"
    }

    private struct Status: Decodable {
        let os: GuestCatalogClient.Status.OS
        let arch: GuestCatalogClient.Status.Arch
        let graphics: GuestGraphics?
    }

    private static func validCode(_ text: String) -> Bool {
        text.utf8.count == 10 && text.hasPrefix("0x") && text != "0x00000000" &&
            text.utf8.dropFirst(2).allSatisfy { (48...57).contains($0) || (97...102).contains($0) }
    }

    private static func validVersion(_ text: String) -> Bool {
        guard text.utf8.count <= 23, text != "0.0.0.0" else { return false }
        let parts = text.split(separator: ".", omittingEmptySubsequences: false)
        return parts.count == 4 && parts.allSatisfy { part in
            guard let value = UInt16(part) else { return false }
            return String(value) == part
        }
    }

    /// nil is a well-formed refusal by an older or unsupported agent, not a GPU failure.
    static func decode(_ frame: Data, matching status: GuestCatalogClient.Status,
                       query: Query = .graphics) throws -> GuestGraphics? {
        typealias Client = GuestCatalogClient
        let invalid = Client.Failure.invalidReply
        let extended = query == .graphicsD3D12
        let members = try Client.memberCount(frame, graphics: true, d3d12: extended)
        guard status.os == .windows, !extended || status.arch == .arm64,
              let reply = try? JSONDecoder().decode(Client.Reply<Status>.self, from: frame),
              reply.v == 1 else { throw invalid }
        if let error = reply.error {
            guard members == 3, reply.result == nil else { throw invalid }
            if reply.id == 0 && error == "invalid_request" { return nil }
            if reply.id == 4 && ["diagnostics_unavailable", "unsupported_method"].contains(error) { return nil }
            throw invalid
        }
        guard reply.id == 4, let result = reply.result, result.os == status.os, result.arch == status.arch
        else { throw invalid }
        guard let g = result.graphics else {
            guard members == 5 else { throw invalid }
            return nil
        }
        guard (g.d3d12 != nil) == extended,
              g.adapters.count <= 8, (g.adapters.count == 8) == (g.enumeration == .limited),
              g.dxgi == (g.enumeration != .unavailable) else { throw invalid }
        if g.enumeration == .unavailable || g.enumeration == .factoryFailed {
            guard g.adapters.isEmpty else { throw invalid }
        }
        // Count every required and present optional key, including nested records.
        var expected = 3 + 3 + 6 + (extended ? 1 : 0)
        if let hr = g.hresult {
            guard g.enumeration == .factoryFailed || g.enumeration == .failed, validCode(hr) else { throw invalid }
            expected += 1
        }
        for (index, a) in g.adapters.enumerated() {
            let tested = g.execution == .native && g.d3d11 && a.kind == .candidate
            let failed = a.kind == .descriptorFailed || a.deviceTest == .failed
            guard a.index == UInt32(index), (a.deviceTest != .notTested) == tested,
                  (a.hresult != nil) == failed, (a.d3d12Test != nil) == extended,
                  (a.d3d12HResult != nil) == (a.d3d12Test == .failed) else { throw invalid }
            if let test = a.d3d12Test {
                let tested12 = g.execution == .native && g.d3d12 == true && a.kind == .candidate
                guard (test != .notTested) == tested12 else { throw invalid }
                expected += 1
            }
            if let hr = a.d3d12HResult {
                guard validCode(hr), let code = UInt32(hr.dropFirst(2), radix: 16),
                      code >= 0x8000_0000 else { throw invalid }
                expected += 1
            }
            if a.kind == .descriptorFailed {
                guard a.vendorID == 0, a.deviceID == 0, a.driverVersion == nil else { throw invalid }
            }
            expected += 5
            if let hr = a.hresult {
                guard validCode(hr) else { throw invalid }
                expected += 1
            }
            if let version = a.driverVersion {
                guard validVersion(version) else { throw invalid }
                expected += 1
            }
        }
        guard members == expected else { throw invalid }
        return g
    }
}
