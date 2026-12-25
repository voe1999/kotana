import KotanaObservable
import Testing

@Mirrored
struct Note: Identifiable, Codable {
    var id: Int
    var title: String
    var done: Bool = false
}

@Mirrored
struct Profile: Codable {
    var name: String
    var bio: String = ""
}

@Mirrored
struct Library: Codable {
    var query: String = ""
    @Nested var profile: Profile = Profile(name: "Ada")
    @Nested var selected: Note? = nil
    @Nested var notes: Rows<Note> = Rows([Note(id: 1, title: "one"), Note(id: 2, title: "two")])
    var count: Int { notes.count }
}

enum Action: Sendable {
    case queryChanged(String)
    case renamed(String)
    case retitled(Int, String)
    case added(Note)
    case removed(Int)
    case selected(Int?)
    case nothing
    case loadRequested
}

enum Effect: Sendable, Equatable {
    case load
}

struct Ignore<Work: Sendable, Action: Sendable>: Effects {
    func perform(_ work: Work, send: Send<Action>) async {}
}

struct Loader: Effects {
    func perform(_ work: Effect, send: Send<Action>) async {
        await send(.queryChanged("loaded"))
    }
}

func reduce(_ library: inout Library, _ action: Action) -> [Effect] {
    switch action {
    case .queryChanged(let query):
        library.query = query
    case .renamed(let name):
        library.profile.name = name
    case .retitled(let id, let title):
        library.notes[id: id]?.title = title
        if library.selected?.id == id {
            library.selected?.title = title
        }
    case .added(let note):
        library.notes.append(note)
    case .removed(let id):
        library.notes[id: id] = nil
    case .selected(let id):
        library.selected = id.flatMap { library.notes[id: $0] }
    case .nothing:
        break
    case .loadRequested:
        return [.load]
    }
    return []
}

@MainActor
final class Readers {
    private(set) var woken: [String] = []

    func watch(_ name: String, _ read: @escaping @MainActor () -> Void) {
        withObservationTracking {
            read()
        } onChange: { [weak self] in
            Task { @MainActor in
                self?.woken.append(name)
            }
        }
    }

    func settled() async -> [String] {
        for _ in 0..<5 {
            await Task.yield()
        }
        return woken.sorted()
    }

    func clear() {
        woken = []
    }
}

@MainActor
func woken(after action: Action, in store: Store<Library, Action, Effect>) async -> [String] {
    let readers = Readers()
    let state = store.state
    readers.watch("query") { _ = state.query }
    readers.watch("profile.name") { _ = state.profile.name }
    readers.watch("profile.bio") { _ = state.profile.bio }
    readers.watch("selected") { _ = state.selected }
    readers.watch("selected.title") { _ = state.selected?.title }
    readers.watch("notes.all") { _ = state.notes.all }
    readers.watch("notes[1]") { _ = state.notes[id: 1] }
    readers.watch("notes[2]") { _ = state.notes[id: 2] }
    readers.watch("notes[3]") { _ = state.notes[id: 3] }
    readers.watch("note1.title") { _ = state.notes[id: 1]?.title }
    readers.watch("note2.title") { _ = state.notes[id: 2]?.title }
    readers.watch("note2.done") { _ = state.notes[id: 2]?.done }
    store.send(action)
    return await readers.settled()
}

@MainActor
func library() -> Store<Library, Action, Effect> {
    Store(Library(), reduce: reduce, effects: Ignore())
}

@MainActor
@Test(arguments: [
    (Action.nothing, [String]()),
    (.queryChanged(""), []),
    (.queryChanged("a"), ["query"]),
    (.renamed("Ada"), []),
    (.renamed("Grace"), ["profile.name"]),
    (.retitled(2, "two"), []),
    (.retitled(2, "zwei"), ["note2.title"]),
    (.added(Note(id: 3, title: "three")), ["notes.all", "notes[3]"]),
    (.removed(1), ["note1.title", "notes.all", "notes[1]"]),
    (.selected(2), ["selected", "selected.title"]),
])
func aStoreWakesOnlyTheReadersOfFieldsThatChanged(action: Action, expected: [String]) async {
    #expect(await woken(after: action, in: library()) == expected)
}

@MainActor
@Test
func aSelectedRowUpdatesInPlaceWhenItsTitleChanges() async {
    let store = library()
    store.send(.selected(2))
    let readers = Readers()
    let state = store.state
    readers.watch("selected") { _ = state.selected }
    readers.watch("selected.title") { _ = state.selected?.title }
    readers.watch("selected.done") { _ = state.selected?.done }
    store.send(.retitled(2, "zwei"))
    #expect(await readers.settled() == ["selected.title"])
    #expect(store.state.selected?.title == "zwei")
}

@MainActor
final class Later {
    var store: Store<Library, Action, Effect>?
}

@MainActor
@Test
func anActionSentWhileReducingIsReducedAfterTheCurrentOne() {
    let later = Later()
    let store = Store(Library(), reduce: { (library: inout Library, action: Action) -> [Effect] in
        if case .queryChanged = action {
            later.store?.send(.renamed("Grace"))
        }
        return reduce(&library, action)
    }, effects: Ignore())
    later.store = store
    store.send(.queryChanged("a"))
    #expect(store.value.query == "a")
    #expect(store.value.profile.name == "Grace")
    #expect(store.state.query == "a")
    #expect(store.state.profile.name == "Grace")
}

@MainActor
@Test
func theMirrorFollowsEveryChange() {
    let store = library()
    store.send(.added(Note(id: 3, title: "three")))
    store.send(.removed(1))
    store.send(.retitled(3, "drei"))
    store.send(.queryChanged("d"))
    #expect(store.state.notes.ids == [2, 3])
    #expect(store.state.notes.all.map(\.title) == ["two", "drei"])
    #expect(store.state.notes.count == 2)
    #expect(store.state.query == "d")
    #expect(store.value.count == 2)
}

@MainActor
@Test
func anEffectsAnswerIsSentBackToTheStore() async {
    let store = Store(Library(), reduce: reduce, effects: Loader())
    let state = store.state
    await confirmation { changed in
        await withCheckedContinuation { (finished: CheckedContinuation<Void, Never>) in
            withObservationTracking {
                _ = state.query
            } onChange: {
                changed()
                finished.resume()
            }
            store.send(.loadRequested)
        }
    }
    #expect(store.state.query == "loaded")
}

@Test
func rowsKeepOrderAndIdsThroughEveryChange() {
    var rows = Rows([Note(id: 1, title: "one"), Note(id: 2, title: "two"), Note(id: 3, title: "three")])
    rows.move(fromOffsets: [0], toOffset: 3)
    #expect(rows.ids == [2, 3, 1])
    rows.insert(Note(id: 4, title: "four"), at: 1)
    #expect(rows.ids == [2, 4, 3, 1])
    rows[id: 3] = nil
    rows[id: 5] = Note(id: 5, title: "five")
    rows.insert(Note(id: 1, title: "uno"), at: 0)
    #expect(rows.ids == [1, 2, 4, 5])
    #expect(rows.map(\.title) == ["uno", "two", "four", "five"])
}

enum History: Sendable {
    case saved
    case retitled(Int, String)
    case restored
    case restoredAndRetitled(Int, String)
    case retitledMany(Int)
}

@MainActor
final class Saved {
    var rows = Rows<Note>()
}

@MainActor
func historyStore() -> Store<Library, History, Effect> {
    let saved = Saved()
    return Store(Library(), reduce: { library, action in
        switch action {
        case .saved:
            saved.rows = library.notes
        case .retitled(let id, let title):
            library.notes[id: id]?.title = title
        case .restored:
            library.notes = saved.rows
        case .restoredAndRetitled(let id, let title):
            library.notes = saved.rows
            library.notes[id: id]?.title = title
        case .retitledMany(let count):
            for round in 0..<count {
                library.notes[id: 1]?.title = "round \(round)"
            }
        }
        return []
    }, effects: Ignore())
}

@MainActor
func titlesWoken(after action: History, in store: Store<Library, History, Effect>) async -> [String] {
    let readers = Readers()
    let notes = store.state.notes
    readers.watch("note1.title") { _ = notes[id: 1]?.title }
    readers.watch("note2.title") { _ = notes[id: 2]?.title }
    store.send(action)
    return await readers.settled()
}

@MainActor
@Test
func rowsPutBackFromAnEarlierCopyUpdateEveryRowThatDiffers() async {
    let store = historyStore()
    store.send(.saved)
    store.send(.retitled(2, "zwei"))
    #expect(await titlesWoken(after: .restoredAndRetitled(1, "uno"), in: store) == ["note1.title", "note2.title"])
    #expect(store.state.notes.all.map(\.title) == ["uno", "two"])
    store.send(.retitled(1, "eins"))
    #expect(await titlesWoken(after: .restored, in: store) == ["note1.title"])
    #expect(store.state.notes.all.map(\.title) == ["one", "two"])
}

@MainActor
@Test
func rowsEditedPastTheLogsLimitStillUpdateTheirMirror() async {
    let store = historyStore()
    #expect(await titlesWoken(after: .retitledMany(1500), in: store) == ["note1.title"])
    #expect(store.state.notes[id: 1]?.title == "round 1499")
    #expect(await titlesWoken(after: .retitled(2, "zwei"), in: store) == ["note2.title"])
}

enum Reorder: Sendable {
    case moved(from: Int, to: Int)
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aMovedRowReachesTheMirrorsOrderAndWakesOnlyItsReaders() async {
    let store = Store<Library, Reorder, Effect>(Library(), reduce: { library, action in
        if case .moved(let from, let to) = action {
            library.notes.move(fromOffsets: [from], toOffset: to)
        }
        return []
    }, effects: Ignore())
    let readers = Readers()
    let state = store.state
    readers.watch("all") { _ = state.notes.all }
    readers.watch("ids") { _ = state.notes.ids }
    readers.watch("row 1") { _ = state.notes[id: 1]?.title }
    store.send(.moved(from: 0, to: 2))
    #expect(await readers.settled() == ["all", "ids"])
    #expect(store.state.notes.ids == [2, 1])
    #expect(store.state.notes.all.map(\.title) == ["two", "one"])
}
