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
}
#endif
