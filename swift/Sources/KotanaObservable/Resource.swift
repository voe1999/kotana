@MainActor public protocol MainActorResource {
    associatedtype ID: Hashable & Sendable
    associatedtype Object: AnyObject
    associatedtype Event: Sendable
    associatedtype Props: Equatable = NoProps
    associatedtype Surface: AnyObject = NoSurface

    func make(_ id: ID) -> Object
    func events(of object: Object) -> AsyncStream<Event>
    func apply(_ props: Props, to object: Object)
    func surface(of object: Object) -> Surface?
}

@MainActor public protocol HandshakingResource: MainActorResource {
    associatedtype ID
    func make(_ id: ID, handshakes: Handshakes<Self>) -> Object
}

public struct NoProps: Equatable, Sendable {
    public init() {}
}

public final class NoSurface {
    private init() {}
}

extension MainActorResource where Props == NoProps {
    public func apply(_ props: NoProps, to object: Object) {}
}

extension MainActorResource where Surface == NoSurface {
    public func surface(of object: Object) -> NoSurface? { nil }
}

extension HandshakingResource {
    public func make(_ id: ID) -> Object {
        make(id, handshakes: Handshakes(nil))
    }
}

@MainActor public struct Handshakes<Kind: MainActorResource> {
    public enum Until {
        case surfaceShown
        case props((Kind.Props) -> Bool)
    }

    private let deliver: ((Kind.Event, Until, @escaping (Bool) -> Void) -> Void)?

    init(_ deliver: ((Kind.Event, Until, @escaping (Bool) -> Void) -> Void)?) {
        self.deliver = deliver
    }

    // kotana-allow: swift-async-not-callbacks Handshakes takes a framework's completion, such as AVPictureInPictureControllerDelegate's restore, and calls it exactly once
    public func hold(_ reply: @escaping (Bool) -> Void, sending event: Kind.Event, until: Until) {
        guard let deliver else {
            reply(false)
            return
        }
        deliver(event, until, reply)
    }
}

struct ResourceKey: Hashable {
    let kind: ObjectIdentifier
    let name: String

    init(_ kind: ObjectIdentifier, name: String = "") {
        self.kind = kind
        self.name = name
    }
}

public struct Resources<State, Action: Sendable> {
    let key: ResourceKey
    let label: String
    let slot: @MainActor () -> ResourceSlot<State, Action>

    init(_ key: ResourceKey, label: String, slot: @escaping @MainActor () -> ResourceSlot<State, Action>) {
        self.key = key
        self.label = label
        self.slot = slot
    }

    @MainActor public static func resource<Kind: MainActorResource>(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        events: @escaping (Kind.ID, Kind.Event) -> Action
    ) -> Resources where Kind.Props == NoProps {
        resources(resource, ids: ids, props: nil, events: events) { id, _ in resource.make(id) }
    }

    @MainActor public static func resource<Kind: MainActorResource>(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        props: @escaping (State, Kind.ID) -> Kind.Props,
        events: @escaping (Kind.ID, Kind.Event) -> Action
    ) -> Resources {
        resources(resource, ids: ids, props: props, events: events) { id, _ in resource.make(id) }
    }

    @MainActor public static func resource<Kind: HandshakingResource>(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        events: @escaping (Kind.ID, Kind.Event) -> Action
    ) -> Resources where Kind.Props == NoProps {
        resources(resource, ids: ids, props: nil, events: events) { resource.make($0, handshakes: $1) }
    }

    @MainActor public static func resource<Kind: HandshakingResource>(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        props: @escaping (State, Kind.ID) -> Kind.Props,
        events: @escaping (Kind.ID, Kind.Event) -> Action
    ) -> Resources {
        resources(resource, ids: ids, props: props, events: events) { resource.make($0, handshakes: $1) }
    }

    @MainActor private static func resources<Kind: MainActorResource>(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        props: ((State, Kind.ID) -> Kind.Props)?,
        events: @escaping (Kind.ID, Kind.Event) -> Action,
        make: @escaping (Kind.ID, Handshakes<Kind>) -> Kind.Object
    ) -> Resources {
        Resources(ResourceKey(ObjectIdentifier(Kind.self)), label: String(reflecting: Kind.self)) {
            ResourceSlotOf(resource, ids: ids, props: props, events: events, make: make)
        }
    }
}

@MainActor protocol SurfaceHost: AnyObject {
    var wantedSurface: AnyHashable? { get }
}

@MainActor class ResourceSlot<State, Action: Sendable> {
    func sync<Effect>(_ state: State, into store: Store<State, Action, Effect>) where State: Mirrored & Codable {}

    func object(for id: AnyHashable) -> AnyObject? { nil }

    func host(_ host: AnyObject, wants id: AnyHashable?) {}

    func close() {}
}

struct ResourceEntry<Kind: MainActorResource> {
    var object: Kind.Object?
    var props: Kind.Props?
    var hosts: [AnyObject] = []
    var pending: (until: Handshakes<Kind>.Until, reply: (Bool) -> Void)?
}

// kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store
@MainActor final class ResourceSlotOf<State, Action: Sendable, Kind: MainActorResource>: ResourceSlot<State, Action>, Observable {
    private let resource: Kind
    private let ids: (State) -> Set<Kind.ID>
    private let props: ((State, Kind.ID) -> Kind.Props)?
    private let events: (Kind.ID, Kind.Event) -> Action
    private let make: (Kind.ID, Handshakes<Kind>) -> Kind.Object
    // kotana-allow: swift-classes-hold-no-state for each id, its object, the props last applied, the hosts that want its surface and the handshake waiting on it
    private var entries: [Kind.ID: ResourceEntry<Kind>] = [:]
    // kotana-allow: swift-classes-hold-no-state the task relaying each object's events, cancelled when it goes
    private var relays: [Kind.ID: Task<Void, Never>] = [:]
    // kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store
    private let registrar = ObservationRegistrar()

    init(
        _ resource: Kind,
        ids: @escaping (State) -> Set<Kind.ID>,
        props: ((State, Kind.ID) -> Kind.Props)?,
        events: @escaping (Kind.ID, Kind.Event) -> Action,
        make: @escaping (Kind.ID, Handshakes<Kind>) -> Kind.Object
    ) {
        self.resource = resource
        self.ids = ids
        self.props = props
        self.events = events
        self.make = make
    }

    subscript(id: Kind.ID) -> Kind.Object? {
        registrar.access(self, keyPath: \.[id])
        return entries[id]?.object
    }

    override func object(for id: AnyHashable) -> AnyObject? {
        (id.base as? Kind.ID).flatMap { entries[$0]?.object }
    }

    override func sync<Effect>(_ state: State, into store: Store<State, Action, Effect>) where State: Mirrored & Codable {
        let wanted = ids(state)
        for (id, entry) in entries where entry.object != nil && !wanted.contains(id) {
            remove(id)
        }
        for id in wanted {
            if entries[id]?.object == nil {
                create(id, in: store)
            }
            if let props {
                apply(props(state, id), to: id)
            }
        }
    }

    private func create<Effect>(_ id: Kind.ID, in store: Store<State, Action, Effect>) where State: Mirrored & Codable {
        let events = events
        let handshakes = Handshakes<Kind> { [weak self, weak store] event, until, reply in
            guard let self, let store, self.entries[id]?.object != nil else {
                reply(false)
                return
            }
            let superseded = self.entries[id]?.pending
            self.entries[id]?.pending = nil
            superseded?.reply(false)
            store.send(events(id, event))
            self.hold(id, until: until, reply: reply)
        }
        let object = make(id, handshakes)
        let stream = resource.events(of: object)
        registrar.willSet(self, keyPath: \.[id])
        entries[id, default: ResourceEntry()].object = object
        registrar.didSet(self, keyPath: \.[id])
        place(id)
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

    private func remove(_ id: Kind.ID) {
        relays.removeValue(forKey: id)?.cancel()
        let object = entries[id]?.object
        let pending = entries[id]?.pending
        registrar.willSet(self, keyPath: \.[id])
        entries[id]?.object = nil
        entries[id]?.props = nil
        entries[id]?.pending = nil
        registrar.didSet(self, keyPath: \.[id])
        if entries[id]?.hosts.isEmpty == true {
            entries[id] = nil
        }
        if let object {
            detach(resource.surface(of: object))
        }
        pending?.reply(false)
    }

    private func apply(_ next: Kind.Props, to id: Kind.ID) {
        guard let object = entries[id]?.object, entries[id]?.props != next else {
            return
        }
        entries[id]?.props = next
        resource.apply(next, to: object)
        if let pending = entries[id]?.pending, case .props(let reached) = pending.until, reached(next) {
            entries[id]?.pending = nil
            pending.reply(true)
        }
    }

    // kotana-allow: swift-async-not-callbacks the slot keeps a framework's completion, such as AVPictureInPictureControllerDelegate's restore, until it calls it exactly once
    private func hold(_ id: Kind.ID, until: Handshakes<Kind>.Until, reply: @escaping (Bool) -> Void) {
        guard let object = entries[id]?.object else {
            reply(false)
            return
        }
        let superseded = entries[id]?.pending
        entries[id]?.pending = nil
        superseded?.reply(false)
        let reached: Bool
        switch until {
        case .props(let asked):
            reached = entries[id]?.props.map(asked) ?? false
        case .surfaceShown:
            askHosts(of: id)
            reached = entries[id]?.hosts.last.map { isAttached(resource.surface(of: object), to: $0) } ?? false
        }
        if reached {
            reply(true)
        } else {
            entries[id]?.pending = (until, reply)
        }
    }

    private func askHosts(of id: Kind.ID) {
        for host in entries[id]?.hosts ?? [] {
            if let asking = host as? any SurfaceHost {
                self.host(host, wants: asking.wantedSurface)
            }
        }
    }

    override func host(_ host: AnyObject, wants id: AnyHashable?) {
        let wanted = id.flatMap { $0.base as? Kind.ID }
        let current = entries.first { $0.value.hosts.contains { $0 === host } }?.key
        guard current != wanted else {
            return
        }
        if let current {
            entries[current]?.hosts.removeAll { $0 === host }
            if entries[current]?.object == nil, entries[current]?.hosts.isEmpty == true {
                entries[current] = nil
            } else {
                place(current)
            }
        }
        if let wanted {
            entries[wanted, default: ResourceEntry()].hosts.append(host)
            place(wanted)
        }
    }

    private func place(_ id: Kind.ID) {
        guard let object = entries[id]?.object else {
            return
        }
        let surface = resource.surface(of: object)
        guard let holder = entries[id]?.hosts.last else {
            detach(surface)
            return
        }
        guard attach(surface, to: holder) else {
            return
        }
        if let pending = entries[id]?.pending, case .surfaceShown = pending.until {
            entries[id]?.pending = nil
            pending.reply(true)
        }
    }

    override func close() {
        for relay in relays.values {
            relay.cancel()
        }
        let ending = entries
        entries = [:]
        for entry in ending.values {
            if let object = entry.object {
                detach(resource.surface(of: object))
            }
            entry.pending?.reply(false)
        }
    }
}
