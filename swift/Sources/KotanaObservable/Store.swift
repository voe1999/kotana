// kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store; .environment(store) needs the conformance
@MainActor public final class Store<State: Mirrored, Action: Sendable, Effect: Sendable>: Observable {
    public let state: State.Mirror

    private var current: State
    private let reducer: (inout State, Action) -> [Effect]
    private let run: @Sendable (Effect) async -> Action?
    private var queued: [Action] = []
    private var isReducing = false
    private var running: [Int: Task<Void, Never>] = [:]
    private var nextEffect = 0

    public init(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        run: @escaping @Sendable (Effect) async -> Action?
    ) {
        self.state = State.makeMirror(state)
        current = state
        reducer = reduce
        self.run = run
    }

    isolated deinit {
        for task in running.values {
            task.cancel()
        }
    }

    public var value: State { current }

    public func send(_ action: Action) {
        queued.append(action)
        guard !isReducing else {
            return
        }
        isReducing = true
        var effects: [Effect] = []
        while !queued.isEmpty {
            let next = queued.removeFirst()
            var changed = current
            effects += reducer(&changed, next)
            let old = current
            current = changed
            State.update(state, from: old, to: changed)
        }
        isReducing = false
        for effect in effects {
            start(effect)
        }
    }

    private func start(_ effect: Effect) {
        let id = nextEffect
        nextEffect += 1
        let run = self.run
        running[id] = Task { [weak self] in
            let answer = await run(effect)
            guard let self, !Task.isCancelled else {
                return
            }
            self.running[id] = nil
            if let answer {
                self.send(answer)
            }
        }
    }
}
