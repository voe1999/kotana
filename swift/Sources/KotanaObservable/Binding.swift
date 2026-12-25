#if canImport(SwiftUI)
import SwiftUI

extension Store {
    public func binding<Value>(
        _ field: KeyPath<State.Mirror, Value>,
        send action: @escaping (Value) -> Action
    ) -> Binding<Value> {
        Binding(
            get: { self.state[keyPath: field] },
            set: { self.send(action($0)) }
        )
    }

    @discardableResult
    public func send(_ action: Action, animation: Animation?) -> Sending {
        withAnimation(animation) { send(action) }
    }
}

extension Send {
    @MainActor public func callAsFunction(_ action: Action, animation: Animation?) {
        withAnimation(animation) { self(action) }
    }
}

public protocol TransientValue: Equatable, Sendable {
    static var initial: Self { get }
}

public struct Transient<Value: TransientValue>: Equatable, Sendable, Codable {
    public var value: Value

    public init(_ value: Value = .initial) {
        self.value = value
    }

    public init(from decoder: any Decoder) throws {
        value = .initial
    }

    public func encode(to encoder: any Encoder) throws {
        var container = encoder.singleValueContainer()
        try container.encodeNil()
    }
}

// kotana-allow: swift-transient-values-are-listed KotanaObservable declares the listed values
extension ScrollPosition: TransientValue {
    public static var initial: ScrollPosition { ScrollPosition() }
}

// kotana-allow: swift-transient-values-are-listed KotanaObservable declares the listed values
extension PresentationDetent: TransientValue {
    public static var initial: PresentationDetent { .large }
}

// kotana-allow: swift-transient-values-are-listed KotanaObservable declares the listed values
extension AttributedTextSelection: TransientValue {
    public static var initial: AttributedTextSelection { AttributedTextSelection() }
}
#endif
