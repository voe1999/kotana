import KotanaObservable

@MainActor public struct TestResource<ID: Hashable & Sendable, Event: Sendable, Props: Equatable & Sendable>: HandshakingResource {
    @MainActor public final class Object {
        public let id: ID
        public let applied: AsyncStream<Props>
        public let handshakes: Handshakes<TestResource>
        private let recorded: AsyncStream<Props>.Continuation
        private let stream: AsyncStream<Event>
        private let event: AsyncStream<Event>.Continuation

        init(id: ID, handshakes: Handshakes<TestResource>) {
            self.id = id
            self.handshakes = handshakes
            (applied, recorded) = AsyncStream.makeStream(of: Props.self)
            (stream, event) = AsyncStream.makeStream(of: Event.self)
        }

        public func emit(_ value: Event) {
            event.yield(value)
        }

        func record(_ props: Props) {
            recorded.yield(props)
        }

        func events() -> AsyncStream<Event> {
            stream
        }
    }

    public init() {}

    public func make(_ id: ID, handshakes: Handshakes<TestResource>) -> Object {
        Object(id: id, handshakes: handshakes)
    }

    public func events(of object: Object) -> AsyncStream<Event> {
        object.events()
    }

    public func apply(_ props: Props, to object: Object) {
        object.record(props)
    }
}
