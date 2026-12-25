@_exported import Observation

public protocol Mirrored: Equatable {
    associatedtype Mirror: AnyObject

    @MainActor static func makeMirror(_ value: Self) -> Mirror
    @MainActor static func update(_ mirror: Mirror, from old: Self, to new: Self)
}

@attached(member, names: named(Mirror), named(makeMirror), named(update))
@attached(extension, conformances: Mirrored)
public macro Mirrored() = #externalMacro(module: "KotanaObservableMacros", type: "MirroredMacro")

@attached(peer)
public macro Nested() = #externalMacro(module: "KotanaObservableMacros", type: "NestedMacro")

@inlinable public func _mirroredLeaf<Value: Equatable>(_ value: Value) -> Value { value }

@available(*, deprecated, message: "this field's type is @Mirrored; mark the field @Nested so its fields are tracked one by one")
public func _mirroredLeaf<Value: Mirrored>(_ value: Value) -> Value { value }

@available(*, deprecated, message: "this field holds a @Mirrored value; mark the field @Nested so its fields are tracked one by one")
public func _mirroredLeaf<Value: Mirrored>(_ value: Value?) -> Value? { value }

@available(*, deprecated, message: "keep @Mirrored rows in a Rows, marked @Nested, so each row is tracked on its own")
public func _mirroredLeaf<Element: Mirrored>(_ value: [Element]) -> [Element] { value }

@available(*, deprecated, message: "keep @Mirrored rows in a Rows, marked @Nested, so each row is tracked on its own")
public func _mirroredLeaf<Key: Hashable, Element: Mirrored>(_ value: [Key: Element]) -> [Key: Element] { value }

@available(*, deprecated, message: "this field holds an object, and state holds values: keep its id in state, and the object in a MainActorResource when a view shows it or inside the effect that uses it")
public func _mirroredLeaf<Value: AnyObject & Equatable>(_ value: Value) -> Value { value }

@available(*, deprecated, message: "this field holds an object, and state holds values: keep its id in state, and the object in a MainActorResource when a view shows it or inside the effect that uses it")
public func _mirroredLeaf<Value: AnyObject & Equatable>(_ value: Value?) -> Value? { value }

@available(*, deprecated, message: "this field holds an object, and state holds values: keep its id in state, and the object in a MainActorResource when a view shows it or inside the effect that uses it")
public func _mirroredLeaf<Element: AnyObject & Equatable>(_ value: [Element]) -> [Element] { value }

@available(*, deprecated, message: "this field holds an object, and state holds values: keep its id in state, and the object in a MainActorResource when a view shows it or inside the effect that uses it")
public func _mirroredLeaf<Key: Hashable, Element: AnyObject & Equatable>(_ value: [Key: Element]) -> [Key: Element] { value }

@available(*, deprecated, message: "this field holds an object, and state holds values: keep its id in state, and the object in a MainActorResource when a view shows it or inside the effect that uses it")
public func _mirroredLeaf<Element: AnyObject & Hashable>(_ value: Set<Element>) -> Set<Element> { value }
