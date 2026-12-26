import os

public enum StoreCheck {
    @TaskLocal public static var report: (@Sendable (String) -> Void)?

    static func state(_ value: Any) {
        #if DEBUG
        var findings: [String] = []
        walk(value, path: "state", objects: true, into: &findings, depth: 0)
        deliver(findings)
        #endif
    }

    static func action(_ value: Any) {
        #if DEBUG
        var findings: [String] = []
        walk(value, path: "action", objects: false, into: &findings, depth: 0)
        deliver(findings)
        #endif
    }

    static func repeated(_ resources: [String]) {
        #if DEBUG
        deliver(resources.map { "resources lists \($0) more than once; the store keeps the first and drops the rest" })
        #endif
    }

    private static let valueModules = ["Swift.String", "Foundation.", "CoreFoundation.", "CoreGraphics.", "SwiftUI.", "_StringProcessing."]

    private static func walk(_ value: Any, path: String, objects: Bool, into findings: inout [String], depth: Int) {
        guard depth < 64, !(value is any Error) else {
            return
        }
        let name = String(reflecting: type(of: value))
        if name.contains("->") {
            findings.append("\(path) holds a closure (\(name)); send values and let the reducer decide")
            return
        }
        if valueModules.contains(where: name.hasPrefix) {
            return
        }
        let mirror = Mirror(reflecting: value)
        if mirror.displayStyle == .class {
            if objects {
                findings.append("\(path) holds an object (\(name)); state holds values: keep its id in state and the object in a MainActorResource or with the effects that use it")
            }
            return
        }
        for (offset, child) in mirror.children.enumerated() {
            walk(child.value, path: "\(path).\(child.label ?? String(offset))", objects: objects, into: &findings, depth: depth + 1)
        }
    }

    private static func deliver(_ findings: [String]) {
        for finding in findings {
            if let report {
                report(finding)
            } else {
                Logger(subsystem: "KotanaObservable", category: "StoreCheck").fault("\(finding, privacy: .public)")
            }
        }
    }
}
