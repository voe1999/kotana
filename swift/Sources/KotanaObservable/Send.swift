public struct Send<Action: Sendable>: Sendable {
    private let deliver: @MainActor @Sendable (Action) -> Void
    private let lookup: @MainActor @Sendable (ObjectIdentifier, AnyHashable) -> AnyObject?
    private let images: Images?

    public init(_ deliver: @escaping @MainActor @Sendable (Action) -> Void) {
        self.init(deliver, resource: { _, _ in nil }, images: nil)
    }

    init(
        _ deliver: @escaping @MainActor @Sendable (Action) -> Void,
        resource lookup: @escaping @MainActor @Sendable (ObjectIdentifier, AnyHashable) -> AnyObject?,
        images: Images?
    ) {
        self.deliver = deliver
        self.lookup = lookup
        self.images = images
    }

    @MainActor public func cacheImage(_ image: sending PlatformImage, for key: some Hashable & Sendable, cost: Int = 0) {
        images?.insert(image, for: AnyHashable(key), cost: cost)
    }

    @MainActor public func hasImage(for key: some Hashable & Sendable) -> Bool {
        images?[AnyHashable(key)] != nil
    }

    @MainActor public func callAsFunction(_ action: Action) {
        guard !Task.isCancelled else {
            return
        }
        deliver(action)
    }

    @MainActor public func withResource<Kind: MainActorResource, Result: Sendable>(
        _ kind: Kind.Type,
        _ id: Kind.ID,
        _ body: @MainActor (Kind.Object) -> Result
    ) -> Result? {
        guard let object = lookup(ObjectIdentifier(kind), AnyHashable(id)) as? Kind.Object else {
            return nil
        }
        return body(object)
    }
}

public struct Sending: Sendable {
    private let completion: Completion

    init(_ completion: Completion) {
        self.completion = completion
    }

    @MainActor public var finished: Void {
        get async { await completion.wait() }
    }
}

@MainActor final class Completion {
    // kotana-allow: swift-classes-hold-no-state the effects this send still waits for
    private var remaining: Set<Int> = []
    // kotana-allow: swift-classes-hold-no-state the tasks awaiting this send, resumed when it finishes
    private var waiters: [Int: CheckedContinuation<Void, Never>] = [:]
    // kotana-allow: swift-classes-hold-no-state numbers waiters so a cancelled one resumes only itself
    private var nextWaiter = 0

    func add(_ effect: Int) {
        remaining.insert(effect)
    }

    func done(_ effect: Int) {
        remaining.remove(effect)
        if remaining.isEmpty {
            release()
        }
    }

    func release() {
        remaining = []
        let resumed = waiters.values
        waiters = [:]
        for waiter in resumed {
            waiter.resume()
        }
    }

    func wait() async {
        guard !remaining.isEmpty else {
            return
        }
        let waiter = nextWaiter
        nextWaiter += 1
        await withTaskCancellationHandler {
            await withCheckedContinuation { continuation in
                if remaining.isEmpty || Task.isCancelled {
                    continuation.resume()
                } else {
                    waiters[waiter] = continuation
                }
            }
        } onCancel: {
            // kotana-allow: swift-no-tasks the cancellation handler is synchronous and must reach the main actor
            Task { @MainActor in self.stopWaiting(waiter) }
        }
    }

    private func stopWaiting(_ waiter: Int) {
        waiters.removeValue(forKey: waiter)?.resume()
    }
}
