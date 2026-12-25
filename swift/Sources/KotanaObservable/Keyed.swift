public enum Keyed<Work: Sendable, Key: Hashable & Sendable>: Sendable {
    case run(Work)
    case replace(Work, key: Key)
    case keep(Work, key: Key)
    case stop(Key)
}

public protocol Effects: Sendable {
    associatedtype Work: Sendable
    associatedtype Action: Sendable

    func perform(_ work: Work, send: Send<Action>) async
}

public protocol EffectState: Actor {}
