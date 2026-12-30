import Foundation
import Virtualization
import Darwin

protocol G2HostProvider: AnyObject {
    func append(to configuration: VZVirtualMachineConfiguration)
    func stopped(_ done: @escaping () -> Void)
}

func g2emit(_ event: String, _ values: [String: Any] = [:]) {
    var values = values; values["event"] = event
    if let data = try? JSONSerialization.data(withJSONObject: values, options: [.sortedKeys]) {
        FileHandle.standardOutput.write(data + Data([10]))
    }
}
