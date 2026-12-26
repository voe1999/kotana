extension Resources {
    @MainActor package static func backgroundTime(
        _ name: String,
        while needed: @escaping (State) -> Bool,
        expired: Action,
        begin: @escaping @MainActor (String, @escaping @MainActor @Sendable () -> Void) -> Int?,
        end: @escaping @MainActor (Int) -> Void
    ) -> Resources {
        let key = ResourceKey(ObjectIdentifier(BackgroundTimeSlot<State, Action>.self), name: name)
        return Resources(key, label: "background time \"\(name)\"") {
            BackgroundTimeSlot(name: name, needed: needed, expired: expired, begin: begin, end: end)
        }
    }
}

@MainActor final class BackgroundTimeSlot<State, Action: Sendable>: ResourceSlot<State, Action> {
    enum Grant {
        case none
        case held(Int)
        case spent
    }

    private let name: String
    private let needed: (State) -> Bool
    private let expired: Action
    private let begin: @MainActor (String, @escaping @MainActor @Sendable () -> Void) -> Int?
    private let end: @MainActor (Int) -> Void
    // kotana-allow: swift-classes-hold-no-state the background task the system granted, which its expiry handler must end before it returns
    private var grant = Grant.none

    init(
        name: String,
        needed: @escaping (State) -> Bool,
        expired: Action,
        begin: @escaping @MainActor (String, @escaping @MainActor @Sendable () -> Void) -> Int?,
        end: @escaping @MainActor (Int) -> Void
    ) {
        self.name = name
        self.needed = needed
        self.expired = expired
        self.begin = begin
        self.end = end
    }

    override func sync<Effect>(_ state: State, into store: Store<State, Action, Effect>) where State: Mirrored & Codable {
        switch (grant, needed(state)) {
        case (.none, true):
            let granted = begin(name) { [weak self, weak store] in
                self?.expire(store)
            }
            if let granted {
                grant = .held(granted)
            }
        case (.held(let task), false):
            end(task)
            grant = .none
        case (.spent, false):
            grant = .none
        default:
            break
        }
    }

    private func expire<Effect>(_ store: Store<State, Action, Effect>?) where State: Mirrored & Codable {
        guard case .held(let task) = grant else {
            return
        }
        end(task)
        grant = .spent
        store?.send(expired)
    }

    override func close() {
        if case .held(let task) = grant {
            end(task)
        }
        grant = .none
    }
}
