import Foundation
import SwiftUI
import KotanaObservable
import KotanaObservableTesting
import Testing

@MainActor
@Test(.timeLimit(.minutes(1)))
func waitingForASendEndsWhenTheEffectsItStartedEnd() async {
    let wire = Wire()
    let store = feedStore(wire)
    let sending = store.send(.fetch("news"))
    await sending.finished
    #expect(store.value.lines == ["news fetched"])
    await store.send(.received("plain")).finished
    #expect(store.value.lines == ["news fetched", "plain"])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func waitingForAKeptSendWaitsForTheEffectAlreadyRunningUnderItsKey() async {
    let wire = Wire()
    let store = feedStore(wire)
    store.send(.subscribe("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    let again = store.send(.subscribe("news"))
    let (ended, end) = AsyncStream.makeStream(of: Void.self)
    let waiter = Task {
        await again.finished
        end.yield()
    }
    store.send(.unfollow("news"))
    #expect(await wire.next(1) == ["stopped news"])
    for await _ in ended {
        break
    }
    await waiter.value
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func cancellingAWaiterStopsTheWaitButNotTheEffect() async {
    let wire = Wire()
    let store = feedStore(wire)
    let sending = store.send(.follow("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    let waiter = Task { await sending.finished }
    waiter.cancel()
    await waiter.value
    store.send(.fetch("sport"))
    #expect(await wire.next(1) == ["fetched sport"])
    store.send(.unfollow("news"))
    #expect(await wire.next(1) == ["stopped news"])
}

@Mirrored
struct Desk: Codable {
    var open: [Int] = []
    var loaded: [String] = []
}

enum DeskAction: Sendable {
    case opened(Int)
    case closed(Int)
    case loaded(Int, String)
    case load(Int)
}

@MainActor
final class Page {
    let id: Int
    let (events, event) = AsyncStream.makeStream(of: String.self)

    init(id: Int) {
        self.id = id
    }
}

@MainActor
struct Pages: MainActorResource {
    let made: AsyncStream<Int>.Continuation

    func make(_ id: Int, context: Context) -> Page {
        made.yield(id)
        return Page(id: id)
    }

    func events(of page: Page) -> AsyncStream<String> {
        page.events
    }
}

struct Loads: Effects {
    func perform(_ work: Int, send: Send<DeskAction>) async {
        let title = await send.withResource(Pages.self, work) { page in "page \(page.id)" }
        await send(.loaded(work, title ?? "gone"))
    }
}

@MainActor
func desk(_ made: AsyncStream<Int>.Continuation) -> Store<Desk, DeskAction, Int> {
    Store(
        Desk(),
        reduce: { desk, action in
            switch action {
            case .opened(let id):
                desk.open.append(id)
            case .closed(let id):
                desk.open.removeAll { $0 == id }
            case .loaded(let id, let title):
                desk.loaded.append("\(id): \(title)")
            case .load(let id):
                return [id]
            }
            return []
        },
        effects: Loads(),
        resources: [.resource(Pages(made: made), ids: { Set($0.open) }, events: DeskAction.loaded)]
    )
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aResourceLivesWhileItsIdIsInStateAndOnlyItsReadersWake() async {
    let (made, make) = AsyncStream.makeStream(of: Int.self)
    var makes = made.makeAsyncIterator()
    let store = desk(make)
    #expect(store.resource(Pages.self, 1) == nil)
    let readers = Readers()
    readers.watch("page 1") { _ = store.resource(Pages.self, 1) }
    readers.watch("page 2") { _ = store.resource(Pages.self, 2) }
    store.send(.opened(1))
    #expect(await makes.next() == 1)
    #expect(await readers.settled() == ["page 1"])
    let page = store.resource(Pages.self, 1)
    #expect(page?.id == 1)
    store.send(.opened(1))
    store.send(.opened(2))
    #expect(await makes.next() == 2)
    #expect(store.resource(Pages.self, 1) === page)
    page?.event.yield("hello")
    await store.send(.load(2)).finished
    while store.value.loaded.count < 2, !Task.isCancelled {
        await Task.yield()
    }
    #expect(store.value.loaded.sorted() == ["1: hello", "2: page 2"])
    store.send(.closed(1))
    store.send(.closed(1))
    #expect(store.resource(Pages.self, 1) == nil)
    await store.send(.load(1)).finished
    #expect(store.value.loaded.last == "1: gone")
}

final class Box: Codable {
    let value: Int

    init(value: Int) {
        self.value = value
    }
}

struct Holder: Mirrored, Codable {
    var box = Box(value: 1)
    var url = URL(filePath: "/tmp")
    var notes = Rows([Note(id: 1, title: "one")])

    @MainActor static func makeMirror(_ value: Holder) -> HolderMirror { HolderMirror() }

    @MainActor static func update(_ mirror: HolderMirror, from old: Holder, to new: Holder) {}
}

final class HolderMirror {}

enum HolderAction: Sendable {
    case plain(URL)
    case callback(@Sendable () -> Void)
}

extension Box: Equatable {
    static func == (lhs: Box, rhs: Box) -> Bool { lhs.value == rhs.value }
}

final class Findings: Sendable {
    let (stream, add) = AsyncStream.makeStream(of: String.self)

    func collected() async -> [String] {
        add.finish()
        var seen: [String] = []
        for await finding in stream {
            seen.append(finding)
        }
        return seen
    }
}

@MainActor
@Test
func theStoreReportsObjectsInStateAndClosuresInActions() async {
    let findings = Findings()
    StoreCheck.$report.withValue({ findings.add.yield($0) }) {
        let store = Store(Holder(), reduce: { _, _ in [] }, effects: Ignore<Never, HolderAction>())
        store.send(.plain(URL(filePath: "/")))
        store.send(.callback({}))
    }
    let seen = await findings.collected()
    #expect(seen.count == 2)
    #expect(seen.first?.hasPrefix("state.box holds an object") == true)
    #expect(seen.last?.hasPrefix("action.callback holds a closure") == true)
}

@MainActor
@Test(.storeChecks)
func valuesPassTheStoreCheck() {
    let store = Store(Library(), reduce: reduce, effects: Ignore())
    store.send(.added(Note(id: 3, title: "three")))
    #expect(store.state.notes.ids == [1, 2, 3])
}

@Test
func rowsEncodeTheirRowsInOrderAndTransientValuesEncodeNothing() throws {
    var rows = Rows([Note(id: 1, title: "one"), Note(id: 2, title: "two")])
    rows.move(fromOffsets: [1], toOffset: 0)
    let decoded = try JSONDecoder().decode(Rows<Note>.self, from: JSONEncoder().encode(rows))
    #expect(decoded == rows)
    #expect(decoded.ids == [2, 1])
    let data = try JSONEncoder().encode([Transient(PresentationDetent.medium)])
    #expect(String(decoding: data, as: UTF8.self) == "[null]")
    #expect(try JSONDecoder().decode([Transient<PresentationDetent>].self, from: data) == [Transient()])
}
