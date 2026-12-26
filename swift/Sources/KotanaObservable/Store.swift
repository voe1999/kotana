// kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store; .environment(store) needs the conformance
@MainActor public final class Store<State: Mirrored & Codable, Action: Sendable, Effect: Sendable>: Observable {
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
    private let resources: [ResourceKey: ResourceSlot<State, Action>]
    private let images: Images
    // kotana-allow: swift-classes-hold-no-state actions sent while reducing wait here for the current one
    private var queued: [(Action, Completion)] = []
    // kotana-allow: swift-classes-hold-no-state marks a send made from inside reduce so it queues
    private var isReducing = false
    // kotana-allow: swift-classes-hold-no-state the store owns its effects' tasks to cancel them
    private var running: [Int: Task<Void, Never>] = [:]
    // kotana-allow: swift-classes-hold-no-state which running effect holds each key
    private var keyed: [AnyHashable: (effect: Int, isStopped: Bool)] = [:]
    // kotana-allow: swift-classes-hold-no-state the sends waiting for each running effect to finish
    private var waiting: [Int: [Completion]] = [:]
    // kotana-allow: swift-classes-hold-no-state numbers effects so a finished one clears only its own key
    private var nextEffect = 0

    public convenience init(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        resources: [Resources<State, Action>] = [],
        images: ImageLimits = ImageLimits()
    ) where Effect == Never {
        self.init(state, reduce: reduce, resources: resources, images: images, plan: Self.noPlan())
    }

    public convenience init<Performer: Effects>(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        effects: Performer,
        resources: [Resources<State, Action>] = [],
        images: ImageLimits = ImageLimits()
    ) where Performer.Work == Effect, Performer.Action == Action {
        self.init(state, reduce: reduce, resources: resources, images: images) { effect in
            .run { send in await effects.perform(effect, send: send) }
        }
    }

    private static func noPlan<Nothing>() -> (Nothing) -> Plan {
        { _ in .stop(AnyHashable(0)) }
    }

    init(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        resources: [Resources<State, Action>],
        images: ImageLimits,
        plan: @escaping (Effect) -> Plan
    ) {
        self.state = State.makeMirror(state)
        current = state
        reducer = reduce
        self.plan = plan
        let listed = Dictionary(grouping: resources, by: \.key)
        self.resources = listed.compactMapValues { $0.first?.slot() }
        self.images = Images(images)
        StoreCheck.state(state)
        StoreCheck.repeated(listed.values.filter { $0.count > 1 }.compactMap(\.first?.label).sorted())
        syncResources()
    }

    isolated deinit {
        for task in running.values {
            task.cancel()
        }
        for completions in waiting.values {
            for completion in completions {
                completion.release()
            }
        }
        for slot in resources.values {
            slot.close()
        }
    }

    public var value: State { current }

    @discardableResult
    public func send(_ action: Action) -> Sending {
        StoreCheck.action(action)
        let completion = Completion()
        queued.append((action, completion))
        guard !isReducing else {
            return Sending(completion)
        }
        isReducing = true
        var effects: [(Effect, Completion)] = []
        while !queued.isEmpty {
            let (next, waiter) = queued.removeFirst()
            var changed = current
            effects += reducer(&changed, next).map { ($0, waiter) }
            let old = current
            current = changed
            State.update(state, from: old, to: changed)
        }
        isReducing = false
        syncResources()
        for (effect, waiter) in effects {
            start(effect, for: waiter)
        }
        return Sending(completion)
    }

    public func resource<Kind: MainActorResource>(_ kind: Kind.Type, _ id: Kind.ID) -> Kind.Object? {
        guard let slot = resources[ResourceKey(ObjectIdentifier(kind))] as? ResourceSlotOf<State, Action, Kind> else {
            return nil
        }
        return slot[id]
    }

    public func image(for key: some Hashable & Sendable) -> PlatformImage? {
        images[AnyHashable(key)]
    }

    func resource(slot kind: ObjectIdentifier) -> ResourceSlot<State, Action>? {
        resources[ResourceKey(kind)]
    }

    private func syncResources() {
        for slot in resources.values {
            slot.sync(current, into: self)
        }
    }

    private func start(_ effect: Effect, for completion: Completion) {
        switch plan(effect) {
        case .run(let work):
            launch(work, key: nil, after: nil, for: completion)
        case .replace(let key, let work):
            launch(work, key: key, after: stop(key), for: completion)
        case .keep(let key, let work):
            if let holder = keyed[key], !holder.isStopped {
                wait(completion, on: holder.effect)
            } else {
                launch(work, key: key, after: stop(key), for: completion)
            }
        case .stop(let key):
            stop(key)
        }
    }

    @discardableResult
    private func stop(_ key: AnyHashable) -> Task<Void, Never>? {
        guard let holder = keyed[key], let task = running[holder.effect] else {
            return nil
        }
        if !holder.isStopped {
            task.cancel()
            keyed[key] = (holder.effect, true)
        }
        return task
    }

    private func wait(_ completion: Completion, on id: Int) {
        completion.add(id)
        waiting[id, default: []].append(completion)
    }

    private func launch(_ work: @escaping Work, key: AnyHashable?, after previous: Task<Void, Never>?, for completion: Completion) {
        let id = nextEffect
        nextEffect += 1
        if let key {
            keyed[key] = (id, false)
        }
        wait(completion, on: id)
        let send = Send<Action>(
            { [weak self] action in self?.send(action) },
            resource: { [weak self] kind, id in self?.resources[ResourceKey(kind)]?.object(for: id) },
            images: images
        )
        // kotana-allow: swift-no-tasks the store runs each effect in a task it owns and cancels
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
        if let key, keyed[key]?.effect == id {
            keyed[key] = nil
        }
        for completion in waiting.removeValue(forKey: id) ?? [] {
            completion.done(id)
        }
    }
}

extension Store {
    public convenience init<Performer: Effects, Key>(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        keyed effects: Performer,
        resources: [Resources<State, Action>] = [],
        images: ImageLimits = ImageLimits()
    ) where Effect == Keyed<Performer.Work, Key>, Performer.Action == Action {
        self.init(state, reduce: reduce, resources: resources, images: images) { effect in
            switch effect {
            case .run(let work):
                .run { send in await effects.perform(work, send: send) }
            case .replace(let work, let key):
                .replace(key) { send in await effects.perform(work, send: send) }
            case .keep(let work, let key):
                .keep(key) { send in await effects.perform(work, send: send) }
            case .stop(let key):
                .stop(key)
            }
        }
    }
}
