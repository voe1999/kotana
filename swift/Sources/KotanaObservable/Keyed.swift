public enum Keyed<Work: Sendable, Key: Hashable & Sendable>: Sendable {
    case run(Work)
    case replace(Work, key: Key)
    case keep(Work, key: Key)
    case stop(Key)
}

extension Store {
    public convenience init<Work, Key>(
        _ state: State,
        reduce: @escaping (inout State, Action) -> [Effect],
        keyed perform: @escaping @Sendable (Work, Send<Action>) async -> Void
    ) where Effect == Keyed<Work, Key> {
        self.init(state, reduce: reduce) { effect in
            switch effect {
            case .run(let work):
                .run { send in await perform(work, send) }
            case .replace(let work, let key):
                .replace(key) { send in await perform(work, send) }
            case .keep(let work, let key):
                .keep(key) { send in await perform(work, send) }
            case .stop(let key):
                .stop(key)
            }
        }
    }
}
