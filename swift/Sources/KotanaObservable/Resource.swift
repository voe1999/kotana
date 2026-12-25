@MainActor public protocol MainActorResource {
    associatedtype ID: Hashable & Sendable
    associatedtype Object: AnyObject
    associatedtype Event: Sendable

    func make(_ id: ID) -> Object
    func events(of object: Object) -> AsyncStream<Event>
}

public struct Resources<State, Action: Sendable> {
    let kind: ObjectIdentifier
    let slot: @MainActor () -> ResourceSlot<State, Action>

    @MainActor public static func resource<Kind: MainActorResource>(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        events: @escaping (Kind.ID, Kind.Event) -> Action
    ) -> Resources {
        Resources(kind: ObjectIdentifier(Kind.self)) {
            ResourceSlotOf(resource, ids: ids, events: events)
        }
    }
}

@MainActor class ResourceSlot<State, Action: Sendable> {
    func sync<Effect>(_ state: State, into store: Store<State, Action, Effect>) where State: Mirrored & Codable {}

    func object(for id: AnyHashable) -> AnyObject? { nil }

    func close() {}
}

// kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store
@MainActor final class ResourceSlotOf<State, Action: Sendable, Kind: MainActorResource>: ResourceSlot<State, Action>, Observable {
    private let resource: Kind
    private let ids: (State) -> Set<Kind.ID>
    private let events: (Kind.ID, Kind.Event) -> Action
    // kotana-allow: swift-classes-hold-no-state the objects kept for the ids the state lists
    private var objects: [Kind.ID: Kind.Object] = [:]
    // kotana-allow: swift-classes-hold-no-state the task relaying each object's events, cancelled when it goes
    private var relays: [Kind.ID: Task<Void, Never>] = [:]
    // kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store
    private let registrar = ObservationRegistrar()

    init(_ resource: Kind, ids: @escaping (State) -> Set<Kind.ID>, events: @escaping (Kind.ID, Kind.Event) -> Action) {
        self.resource = resource
        self.ids = ids
        self.events = events
    }

    subscript(id: Kind.ID) -> Kind.Object? {
        registrar.access(self, keyPath: \.[id])
        return objects[id]
    }

    override func object(for id: AnyHashable) -> AnyObject? {
        (id.base as? Kind.ID).flatMap { objects[$0] }
    }

    override func sync<Effect>(_ state: State, into store: Store<State, Action, Effect>) where State: Mirrored & Codable {
        let wanted = ids(state)
        for id in objects.keys where !wanted.contains(id) {
            registrar.willSet(self, keyPath: \.[id])
            relays.removeValue(forKey: id)?.cancel()
            objects[id] = nil
            registrar.didSet(self, keyPath: \.[id])
        }
        for id in wanted where objects[id] == nil {
            let object = resource.make(id)
            let stream = resource.events(of: object)
            let events = events
            registrar.willSet(self, keyPath: \.[id])
            objects[id] = object
            registrar.didSet(self, keyPath: \.[id])
            // kotana-allow: swift-no-tasks the store relays a resource's events for as long as its id is in state
            relays[id] = Task { [weak store] in
                for await event in stream {
                    guard !Task.isCancelled, let store else {
                        return
                    }
                    store.send(events(id, event))
                }
            }
        }
    }

    override func close() {
        for relay in relays.values {
            relay.cancel()
        }
    }
}
