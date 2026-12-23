public struct Send<Action: Sendable>: Sendable {
    private let deliver: @MainActor @Sendable (Action) -> Void

    init(_ deliver: @escaping @MainActor @Sendable (Action) -> Void) {
        self.deliver = deliver
    }

    @MainActor public func callAsFunction(_ action: Action) {
        guard !Task.isCancelled else {
            return
        }
        deliver(action)
    }
}
