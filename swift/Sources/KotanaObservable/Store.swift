// kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store; .environment(store) needs the conformance
@MainActor public final class Store<State: Mirrored, Action: Sendable, Effect: Sendable>: Observable {
    public let state: State.Mirror

    typealias Work = @Sendable (Send<Action>) async -> Void

    enum Plan {
        case run(Work)
        case replace(AnyHashable, Work)
        case keep(AnyHashable, Work)
        case stop(AnyHashable)
    }

    // kotana-allow: swift-classes-hold-no-state the store holds the app state value
    private var current: State
    private let reducer: (inout State, Action) -> [Effect]
    private let plan: (Effect) -> Plan
    // kotana-allow: swift-classes-hold-no-state actions sent while reducing wait here for the current one
    private var queued: [Action] = []
    // kotana-allow: swift-classes-hold-no-state marks a send made from inside reduce so it queues
    private var isReducing = false
    // kotana-allow: swift-classes-hold-no-state the store owns its effects' tasks to cancel them
    private var running: [Int: Task<Void, Never>] = [:]
    // kotana-allow: swift-classes-hold-no-state which running effect holds each key
    private var keyed: [AnyHashable: Int] = [:]
    // kotana-allow: swift-classes-hold-no-state numbers effects so a finished one clears only its own key
    private var nextEffect = 0

    public convenience init(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        effects perform: @escaping @Sendable (Effect, Send<Action>) async -> Void
    ) {
        self.init(state, reduce: reduce) { effect in
            .run { send in await perform(effect, send) }
        }
    }

    public convenience init(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        run: @escaping @Sendable (Effect) async -> Action?
    ) {
        self.init(state, reduce: reduce) { effect, send in
            if let answer = await run(effect) {
                await send(answer)
            }
        }
    }

    init(_ state: State, reduce: @escaping (inout State, Action) -> [Effect], plan: @escaping (Effect) -> Plan) {
        self.state = State.makeMirror(state)
        current = state
        reducer = reduce
        self.plan = plan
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
        switch plan(effect) {
        case .run(let work):
            launch(work, key: nil, after: nil)
        case .replace(let key, let work):
            launch(work, key: key, after: stop(key))
        case .keep(let key, let work):
            if keyed[key] == nil {
                launch(work, key: key, after: nil)
            }
        case .stop(let key):
            stop(key)
        }
    }

    @discardableResult
    private func stop(_ key: AnyHashable) -> Task<Void, Never>? {
        guard let id = keyed.removeValue(forKey: key), let task = running[id] else {
            return nil
        }
        task.cancel()
        return task
    }

    private func launch(_ work: @escaping Work, key: AnyHashable?, after previous: Task<Void, Never>?) {
        let id = nextEffect
        nextEffect += 1
        if let key {
            keyed[key] = id
        }
        let send = Send<Action> { [weak self] action in
            self?.send(action)
        }
        running[id] = Task { [weak self] in
            await previous?.value
            if !Task.isCancelled {
                await work(send)
            }
            self?.finished(id, key: key)
        }
    }

    private func finished(_ id: Int, key: AnyHashable?) {
        running[id] = nil
        if let key, keyed[key] == id {
            keyed[key] = nil
        }
    }
}
