import KotanaObservable
import Testing

public struct StoreChecks: TestTrait, SuiteTrait, TestScoping {
    public var isRecursive: Bool { true }

    public func provideScope(
        for test: Test,
        testCase: Test.Case?,
        performing function: @Sendable () async throws -> Void
    ) async throws {
        try await StoreCheck.$report.withValue({ finding in
            Issue.record(Comment(rawValue: finding))
        }) {
            try await function()
        }
    }
}

extension Trait where Self == StoreChecks {
    public static var storeChecks: StoreChecks { StoreChecks() }
}
