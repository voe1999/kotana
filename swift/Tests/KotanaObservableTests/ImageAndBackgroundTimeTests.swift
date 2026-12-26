import AppKit
import KotanaObservable
import Testing

@Mirrored
struct Gallery: Sendable, Codable {
    var shown: [String] = []
    var reused: [String] = []
}

enum GalleryAction: Sendable {
    case load(String)
    case loaded(String)
    case reused(String)
}

struct Downloads: Effects {
    func perform(_ name: String, send: Send<GalleryAction>) async {
        if await send.hasImage(for: name) {
            await send(.reused(name))
            return
        }
        let image = NSImage(size: NSSize(width: 4, height: 4))
        await send.cacheImage(image, for: name, cost: 64)
        await send(.loaded(name))
    }
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func anEffectFillsTheImageCacheThatRenderReads() async {
    let store = Store(
        Gallery(),
        reduce: { gallery, action in
            switch action {
            case .load(let name):
                return [name]
            case .loaded(let name):
                gallery.shown.append(name)
            case .reused(let name):
                gallery.reused.append(name)
            }
            return []
        },
        effects: Downloads(),
        images: ImageLimits(cost: 1024)
    )
    #expect(store.image(for: "cover") == nil)
    await store.send(.load("cover")).finished
    #expect(store.value.shown == ["cover"])
    #expect(store.image(for: "cover")?.size == NSSize(width: 4, height: 4))
    #expect(store.image(for: "other") == nil)
    await store.send(.load("cover")).finished
    #expect(store.value.reused == ["cover"])
    #expect(store.value.shown == ["cover"])
}

@MainActor
@Test
func aSendOutsideAStoreHasNoImages() {
    let send = Send<GalleryAction> { _ in }
    send.cacheImage(NSImage(size: NSSize(width: 1, height: 1)), for: "cover")
    #expect(!send.hasImage(for: "cover"))
}

@Mirrored
struct Saves: Sendable, Codable {
    var pending: Int = 0
    var expiries: Int = 0
}

enum SaveAction: Sendable {
    case start
    case finish
    case backgroundTimeExpired
}

@MainActor final class Grants {
    var begun: [String] = []
    var ended: [Int] = []
    var expiries: [@MainActor @Sendable () -> Void] = []
    var next = 1
    var refuses = false

    func begin(_ name: String, _ expiry: @escaping @MainActor @Sendable () -> Void) -> Int? {
        begun.append(name)
        guard !refuses else {
            return nil
        }
        expiries.append(expiry)
        defer { next += 1 }
        return next
    }

    func end(_ task: Int) {
        ended.append(task)
    }
}

@MainActor
func saver(_ grants: Grants, names: [String] = ["save"]) -> Store<Saves, SaveAction, Never> {
    Store(
        Saves(),
        reduce: { saves, action in
            switch action {
            case .start:
                saves.pending += 1
            case .finish:
                saves.pending -= 1
            case .backgroundTimeExpired:
                saves.expiries += 1
            }
            return []
        },
        resources: names.map { name in
            .backgroundTime(
                name,
                while: { $0.pending > 0 },
                expired: .backgroundTimeExpired,
                begin: grants.begin,
                end: grants.end
            )
        }
    )
}

@MainActor
@Test
func backgroundTimeIsHeldWhileStateNeedsItAndItsExpiryIsAnAction() {
    let grants = Grants()
    let store = saver(grants)
    #expect(grants.begun.isEmpty)
    store.send(.start)
    store.send(.start)
    #expect(grants.begun == ["save"])
    store.send(.finish)
    #expect(grants.ended.isEmpty)
    store.send(.finish)
    #expect(grants.ended == [1])

    store.send(.start)
    #expect(grants.begun.count == 2)
    grants.expiries[1]()
    #expect(grants.ended == [1, 2])
    #expect(store.value.expiries == 1)
    grants.expiries[1]()
    #expect(grants.ended == [1, 2])
    store.send(.start)
    #expect(grants.begun.count == 2)
    store.send(.finish)
    store.send(.finish)
    #expect(grants.ended == [1, 2])

    grants.refuses = true
    store.send(.start)
    #expect(grants.begun.count == 3)
    #expect(store.value.expiries == 1)
    grants.refuses = false
    store.send(.start)
    #expect(grants.begun.count == 4)
    store.send(.finish)
    store.send(.finish)
    #expect(grants.ended == [1, 2, 3])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aStoreThatGoesEndsTheBackgroundTimeItHeld() async {
    let grants = Grants()
    var store: Store<Saves, SaveAction, Never>? = saver(grants)
    store?.send(.start)
    #expect(grants.ended.isEmpty)
    store = nil
    while grants.ended.isEmpty, !Task.isCancelled {
        await Task.yield()
    }
    #expect(grants.ended == [1])
}

@MainActor
@Test
func eachNamedBackgroundTimeIsHeldOnItsOwnAndARepeatedNameIsReported() async {
    let grants = Grants()
    let findings = Findings()
    StoreCheck.$report.withValue({ findings.add.yield($0) }) {
        let store = saver(grants, names: ["save", "upload", "save"])
        store.send(.start)
        #expect(grants.begun.sorted() == ["save", "upload"])
        store.send(.finish)
        #expect(grants.ended.sorted() == [1, 2])
    }
    #expect(await findings.collected() == ["resources lists background time \"save\" more than once; the store keeps the first and drops the rest"])
}
