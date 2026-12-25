import Foundation

public struct Rows<Element: Mirrored & Identifiable>: Equatable, RandomAccessCollection {
    public private(set) var ids: [Element.ID]
    private var elements: [Element.ID: Element]
    private var log = EditLog<Element.ID>()

    public init() {
        ids = []
        elements = [:]
    }

    public init<Source: Sequence>(_ rows: Source) where Source.Element == Element {
        self.init()
        for row in rows {
            append(row)
        }
    }

    public static func == (lhs: Rows, rhs: Rows) -> Bool {
        lhs.ids == rhs.ids && lhs.elements == rhs.elements
    }

    public var startIndex: Int { ids.startIndex }
    public var endIndex: Int { ids.endIndex }

    public subscript(position: Int) -> Element {
        guard let element = elements[ids[position]] else {
            preconditionFailure("Rows keeps an element for every id")
        }
        return element
    }

    public subscript(id id: Element.ID) -> Element? {
        get { elements[id] }
        set {
            switch (elements[id], newValue) {
            case (_, nil):
                remove(id: id)
            case (nil, .some(let row)):
                append(row)
            case (.some, .some(let row)):
                log.record(id)
                elements[id] = row
            }
        }
    }

    public mutating func append(_ row: Element) {
        insert(row, at: ids.count)
    }

    public mutating func insert(_ row: Element, at position: Int) {
        if elements[row.id] != nil {
            remove(id: row.id)
        }
        log.record(row.id)
        ids.insert(row.id, at: Swift.min(position, ids.count))
        elements[row.id] = row
    }

    public mutating func remove(id: Element.ID) {
        guard elements.removeValue(forKey: id) != nil else {
            return
        }
        log.record(id)
        ids.removeAll { $0 == id }
    }

    public mutating func move(fromOffsets source: IndexSet, toOffset destination: Int) {
        let moving = source.map { ids[$0] }
        let before = source.filter { $0 < destination }.count
        ids = ids.enumerated().filter { !source.contains($0.offset) }.map(\.element)
        ids.insert(contentsOf: moving, at: destination - before)
        for id in moving {
            log.record(id)
        }
    }

    func edited(since old: Rows) -> [Element.ID]? {
        log.edits(since: old.log)
    }
}

extension Rows: Sendable where Element: Sendable, Element.ID: Sendable {}

extension Rows: Codable where Element: Codable {
    public init(from decoder: any Decoder) throws {
        try self.init([Element](from: decoder))
    }

    public func encode(to encoder: any Encoder) throws {
        try Array(self).encode(to: encoder)
    }
}

extension Rows: CustomReflectable {
    public var customMirror: Swift.Mirror {
        Swift.Mirror(self, unlabeledChildren: Array(self), displayStyle: .collection)
    }
}

extension EditLog: Sendable where ID: Sendable {}

extension Edit: Sendable where ID: Sendable {}

private final class EditMarker: Sendable {}

private struct Edit<ID: Hashable> {
    let marker: EditMarker
    let id: ID
}

private struct EditLog<ID: Hashable> {
    private static var limit: Int { 1024 }

    private var origin = EditMarker()
    private var edits: [Edit<ID>] = []

    mutating func record(_ id: ID) {
        if edits.count >= Self.limit {
            origin = EditMarker()
            edits = []
        }
        edits.append(Edit(marker: EditMarker(), id: id))
    }

    func edits(since old: EditLog) -> [ID]? {
        guard origin === old.origin, edits.count >= old.edits.count else {
            return nil
        }
        if let last = old.edits.last, edits[old.edits.count - 1].marker !== last.marker {
            return nil
        }
        return edits[old.edits.count...].map(\.id)
    }
}

extension Rows: Mirrored {
    public typealias Mirror = RowsMirror<Element>

    @MainActor public static func makeMirror(_ value: Rows) -> RowsMirror<Element> {
        RowsMirror(value)
    }

    @MainActor public static func update(_ mirror: RowsMirror<Element>, from old: Rows, to new: Rows) {
        mirror.update(from: old, to: new)
    }
}

// kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store
@MainActor public final class RowsMirror<Element: Mirrored & Identifiable>: Observable {
    // kotana-allow: swift-classes-hold-no-state the mirror of the row order the store writes
    private var order: [Element.ID]
    // kotana-allow: swift-classes-hold-no-state one mirror per row, kept while the row lives
    private var mirrors: [Element.ID: Element.Mirror]
    // kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store
    private let registrar = ObservationRegistrar()

    init(_ rows: Rows<Element>) {
        order = rows.ids
        mirrors = Dictionary(uniqueKeysWithValues: rows.map { ($0.id, Element.makeMirror($0)) })
    }

    public var all: [Element.Mirror] {
        registrar.access(self, keyPath: \.all)
        return order.compactMap { mirrors[$0] }
    }

    public var ids: [Element.ID] {
        registrar.access(self, keyPath: \.all)
        return order
    }

    public var count: Int {
        registrar.access(self, keyPath: \.all)
        return order.count
    }

    public subscript(id id: Element.ID) -> Element.Mirror? {
        registrar.access(self, keyPath: \.[id: id])
        return mirrors[id]
    }

    func update(from old: Rows<Element>, to new: Rows<Element>) {
        let edited = new.edited(since: old)
        if edited?.isEmpty == true || (edited == nil && old == new) {
            return
        }
        if old.ids != new.ids {
            let kept = Set(new.ids)
            let had = Set(old.ids)
            let changedMembership = old.ids.filter { !kept.contains($0) } + new.ids.filter { !had.contains($0) }
            for id in changedMembership {
                registrar.willSet(self, keyPath: \.[id: id])
            }
            registrar.willSet(self, keyPath: \.all)
            for id in old.ids where !kept.contains(id) {
                mirrors[id] = nil
            }
            for row in new where !had.contains(row.id) {
                mirrors[row.id] = Element.makeMirror(row)
            }
            order = new.ids
            registrar.didSet(self, keyPath: \.all)
            for id in changedMembership {
                registrar.didSet(self, keyPath: \.[id: id])
            }
        }
        for id in edited.map({ Array(Set($0)) }) ?? new.ids {
            guard let before = old[id: id], let after = new[id: id], before != after, let mirror = mirrors[id] else {
                continue
            }
            Element.update(mirror, from: before, to: after)
        }
    }
}
