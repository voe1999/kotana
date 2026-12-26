import AppKit
import KotanaObservable
import KotanaObservableTesting
import Testing

@Mirrored
struct Stage: Sendable, Codable {
    var open: [Int] = []
    var expanded: Bool = false
    var shown: Int? = nil
    var log: [String] = []
}

enum StageAction: Sendable {
    case open(Int)
    case close(Int)
    case expand(Bool)
    case show(Int?)
    case screen(Int, String)
}

typealias Screens = TestResource<Int, String, Bool>

@MainActor
func stage(_ screens: Screens = Screens()) -> Store<Stage, StageAction, Never> {
    Store(
        Stage(),
        reduce: { stage, action in
            switch action {
            case .open(let id):
                stage.open.append(id)
            case .close(let id):
                stage.open.removeAll { $0 == id }
            case .expand(let expanded):
                stage.expanded = expanded
            case .show(let id):
                stage.shown = id
            case .screen(let id, let event):
                stage.log.append("\(id): \(event)")
            }
            return []
        },
        resources: [
            .resource(screens, ids: { Set($0.open) }, props: { stage, _ in stage.expanded }, events: StageAction.screen),
        ]
    )
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func propsAreAppliedWhenTheObjectIsMadeAndAgainOnlyWhenTheyChange() async {
    let store = stage()
    store.send(.open(1))
    let screen = store.resource(Screens.self, 1)
    store.send(.expand(false))
    store.send(.expand(true))
    store.send(.expand(true))
    store.send(.log("noise"))
    store.send(.expand(false))
    store.send(.close(1))
    var applied: [Bool] = []
    guard let stream = screen?.applied else {
        Issue.record("no screen")
        return
    }
    for await props in stream {
        applied.append(props)
        if applied.count == 3 {
            break
        }
    }
    #expect(applied == [false, true, false])
}

extension StageAction {
    static func log(_ text: String) -> StageAction { .screen(0, text) }
}

@MainActor
final class Replies {
    var seen: [Bool] = []

    func ask<Kind: MainActorResource>(_ context: Kind.Context?, sending event: Kind.Event, until condition: Kind.Context.Condition) async {
        guard let context else {
            return
        }
        let (started, start) = AsyncStream.makeStream(of: Void.self)
        Task {
            start.yield()
            seen.append(await context.send(event, until: condition))
        }
        for await _ in started {
            break
        }
    }

    func whenSeen(_ count: Int) async -> [Bool] {
        while seen.count < count, !Task.isCancelled {
            await Task.yield()
        }
        return seen
    }
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aSendReturnsOnceWhenStateReachesItsPropsOrFalseWhenItsObjectGoes() async {
    let store = stage()
    store.send(.open(1))
    let replies = Replies()
    let context = store.resource(Screens.self, 1)?.context
    await replies.ask(context, sending: "restore", until: .props { $0 })
    #expect(store.value.log == ["1: restore"])
    #expect(replies.seen.isEmpty)
    store.send(.expand(true))
    store.send(.expand(false))
    store.send(.expand(true))
    #expect(await replies.whenSeen(1) == [true])

    await replies.ask(context, sending: "again", until: .props { $0 })
    #expect(replies.seen == [true, true])

    await replies.ask(context, sending: "first", until: .props { !$0 })
    await replies.ask(context, sending: "second", until: .props { !$0 })
    #expect(await replies.whenSeen(3) == [true, true, false])
    store.send(.close(1))
    #expect(await replies.whenSeen(4) == [true, true, false, false])
    await replies.ask(context, sending: "late", until: .surfaceShown)
    #expect(replies.seen == [true, true, false, false, false])
    #expect(store.value.log.last == "1: second")
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aContextOutsideAStoreReturnsFalse() async {
    let replies = Replies()
    await replies.ask(Screens().make(1, context: Screens.Context()).context, sending: "restore", until: .surfaceShown)
    #expect(replies.seen == [false])
}

@MainActor
struct Panels: MainActorResource {
    @MainActor final class Object {
        let view = NSView()
        let context: Panels.Context

        init(context: Panels.Context) {
            self.context = context
        }
    }

    func make(_ id: Int, context: Context) -> Object {
        Object(context: context)
    }

    func events(of panel: Object) -> AsyncStream<String> {
        AsyncStream { $0.finish() }
    }

    func surface(of panel: Object) -> NSView? {
        panel.view
    }
}

@MainActor
func panels() -> Store<Stage, StageAction, Never> {
    Store(
        Stage(),
        reduce: { stage, action in
            switch action {
            case .open(let id):
                stage.open.append(id)
            case .close(let id):
                stage.open.removeAll { $0 == id }
            case .show(let id):
                stage.shown = id
            case .screen(let id, let event):
                stage.log.append("\(id): \(event)")
                if event == "expand" {
                    stage.shown = id
                }
            case .expand:
                break
            }
            return []
        },
        resources: [.resource(Panels(), ids: { Set($0.open) }, events: StageAction.screen)]
    )
}

@MainActor
func window() -> NSWindow {
    _ = NSApplication.shared
    let window = NSWindow(contentRect: NSRect(x: 0, y: 0, width: 200, height: 200), styleMask: [], backing: .buffered, defer: true)
    window.isReleasedWhenClosed = false
    return window
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func theNewestHostInAWindowHoldsTheSurfaceAndItGoesBackWhenThatHostLeaves() async {
    let store = panels()
    let first = window()
    let second = window()
    let full = ResourceSurfaceView(store, Panels.self) { _ in 1 }
    let mini = ResourceSurfaceView(store, Panels.self) { _ in 1 }
    first.contentView?.addSubview(full)
    #expect(store.resource(Panels.self, 1) == nil)
    store.send(.open(1))
    let surface = store.resource(Panels.self, 1)?.view
    #expect(surface?.superview === full)
    second.contentView?.addSubview(mini)
    #expect(surface?.superview === mini)
    mini.removeFromSuperview()
    #expect(surface?.superview === full)
    full.removeFromSuperview()
    #expect(surface?.superview == nil)
    let replies = Replies()
    await replies.ask(store.resource(Panels.self, 1)?.context, sending: "restore", until: .surfaceShown)
    #expect(replies.seen.isEmpty)
    second.contentView?.addSubview(mini)
    #expect(await replies.whenSeen(1) == [true])
    #expect(store.value.log == ["1: restore"])
    mini.removeFromSuperview()
    #expect(surface?.superview == nil)
    second.contentView?.addSubview(mini)
    store.send(.close(1))
    #expect(surface?.superview == nil)
    store.send(.open(1))
    #expect(store.resource(Panels.self, 1)?.view.superview === mini)
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aSendUntilTheSurfaceIsShownAsksTheHostsThatStillWantItOnceItsActionIsReduced() async {
    let store = panels()
    let stage = window()
    let mini = ResourceSurfaceView(store, Panels.self) { $0.shown == nil ? 1 : nil }
    let full = ResourceSurfaceView(store, Panels.self) { $0.shown }
    stage.contentView?.addSubview(mini)
    store.send(.open(1))
    let surface = store.resource(Panels.self, 1)?.view
    #expect(surface?.superview === mini)
    let replies = Replies()
    let context = store.resource(Panels.self, 1)?.context
    await replies.ask(context, sending: "expand", until: .surfaceShown)
    #expect(store.value.shown == 1)
    #expect(surface?.superview == nil)
    #expect(replies.seen.isEmpty)
    stage.contentView?.addSubview(full)
    #expect(surface?.superview === full)
    #expect(await replies.whenSeen(1) == [true])
    await replies.ask(context, sending: "restore", until: .surfaceShown)
    #expect(replies.seen == [true, true])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aHostFollowsTheIdItReadsFromState() async {
    let store = panels()
    let host = window()
    let view = ResourceSurfaceView(store, Panels.self) { $0.shown }
    host.contentView?.addSubview(view)
    store.send(.open(1))
    store.send(.open(2))
    store.send(.show(1))
    view.needsLayout = true
    view.layoutSubtreeIfNeeded()
    #expect(store.resource(Panels.self, 1)?.view.superview === view)
    store.send(.show(2))
    while store.resource(Panels.self, 2)?.view.superview !== view, !Task.isCancelled {
        await Task.yield()
        host.contentView?.layoutSubtreeIfNeeded()
    }
    #expect(store.resource(Panels.self, 1)?.view.superview == nil)
    #expect(store.resource(Panels.self, 2)?.view.superview === view)
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aStoreThatGoesReturnsFalseToTheSendsWaitingOnIt() async {
    let replies = Replies()
    var store: Store<Stage, StageAction, Never>? = stage()
    store?.send(.open(1))
    await replies.ask(store?.resource(Screens.self, 1)?.context, sending: "restore", until: .surfaceShown)
    #expect(replies.seen.isEmpty)
    store = nil
    #expect(await replies.whenSeen(1) == [false])
}
