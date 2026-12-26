import KotanaObservable
import Testing

@Mirrored
struct Feed: Sendable, Codable {
    var lines: [String] = []
}

enum FeedAction: Sendable {
    case follow(String)
    case subscribe(String)
    case subscribeTwice(String)
    case flicker(String)
    case unfollow(String)
    case fetch(String)
    case received(String)
}

enum FeedWork: Sendable {
    case follow(String)
    case fetch(String)
}

typealias FeedEffect = Keyed<FeedWork, String>

func reduceFeed(_ feed: inout Feed, _ action: FeedAction) -> [FeedEffect] {
    switch action {
    case .follow(let topic):
        return [.replace(.follow(topic), key: topic)]
    case .subscribe(let topic):
        return [.keep(.follow(topic), key: topic)]
    case .subscribeTwice(let topic):
        return [.keep(.follow(topic), key: topic), .keep(.follow(topic), key: topic)]
    case .flicker(let topic):
        return [.replace(.follow(topic), key: topic), .stop(topic)]
    case .unfollow(let topic):
        return [.stop(topic)]
    case .fetch(let topic):
        return [.keep(.fetch(topic), key: topic)]
    case .received(let line):
        feed.lines.append(line)
        return []
    }
}

struct Wire: Effects {
    let events: AsyncStream<String>
    let event: AsyncStream<String>.Continuation
    let releases: AsyncStream<Void>
    let release: AsyncStream<Void>.Continuation
    let lingers: Bool

    init(lingers: Bool = false) {
        (events, event) = AsyncStream.makeStream(of: String.self)
        (releases, release) = AsyncStream.makeStream(of: Void.self)
        self.lingers = lingers
    }

    func perform(_ work: FeedWork, send: Send<FeedAction>) async {
        switch work {
        case .follow(let topic):
            event.yield("started \(topic)")
            await send(.received("\(topic) 1"))
            await send(.received("\(topic) 2"))
            event.yield("following \(topic)")
            let (gate, open) = AsyncStream.makeStream(of: Void.self)
            for await _ in gate {}
            open.finish()
            if lingers {
                event.yield("stopping \(topic)")
                let releases = releases
                await Task {
                    for await _ in releases {
                        break
                    }
                }.value
            }
            await send(.received("\(topic) late"))
            event.yield("stopped \(topic)")
        case .fetch(let topic):
            await send(.received("\(topic) fetched"))
            event.yield("fetched \(topic)")
        }
    }

    func next(_ count: Int) async -> [String] {
        var seen: [String] = []
        for await event in events {
            seen.append(event)
            if seen.count == count {
                break
            }
        }
        return seen
    }
}

@MainActor
func feedStore(_ wire: Wire) -> Store<Feed, FeedAction, FeedEffect> {
    Store(Feed(), reduce: reduceFeed, keyed: wire)
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func anEffectSendsEveryActionItProducesAndNoneAfterItIsStopped() async {
    let wire = Wire()
    let store = feedStore(wire)
    store.send(.follow("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    #expect(store.value.lines == ["news 1", "news 2"])
    #expect(store.state.lines == ["news 1", "news 2"])
    store.send(.follow("sport"))
    #expect(await wire.next(2) == ["started sport", "following sport"])
    store.send(.unfollow("news"))
    #expect(await wire.next(1) == ["stopped news"])
    #expect(store.value.lines == ["news 1", "news 2", "sport 1", "sport 2"])
    store.send(.unfollow("sport"))
    #expect(await wire.next(1) == ["stopped sport"])
    #expect(store.value.lines == ["news 1", "news 2", "sport 1", "sport 2"])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aReplacingEffectStartsOnlyAfterTheOneItReplacesHasStopped() async {
    let wire = Wire(lingers: true)
    let store = feedStore(wire)
    store.send(.follow("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    store.send(.follow("news"))
    store.send(.fetch("probe"))
    let beforeRelease = await wire.next(2)
    #expect(beforeRelease.sorted() == ["fetched probe", "stopping news"])
    wire.release.yield()
    let afterRelease = await wire.next(3)
    #expect(afterRelease == ["stopped news", "started news", "following news"])
    #expect(store.value.lines == ["news 1", "news 2", "probe fetched", "news 1", "news 2"])
}

@MainActor
@Test(.timeLimit(.minutes(1)), arguments: [FeedAction.subscribe("news"), .follow("news")])
func anEffectStartsOnlyAfterAStoppedOneUnderItsKeyHasEnded(_ restart: FeedAction) async {
    let wire = Wire(lingers: true)
    let store = feedStore(wire)
    store.send(.subscribe("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    store.send(.unfollow("news"))
    store.send(restart)
    store.send(.fetch("probe"))
    let beforeRelease = await wire.next(2)
    #expect(beforeRelease.sorted() == ["fetched probe", "stopping news"])
    wire.release.yield()
    let afterRelease = await wire.next(3)
    #expect(afterRelease == ["stopped news", "started news", "following news"])
    #expect(store.value.lines == ["news 1", "news 2", "probe fetched", "news 1", "news 2"])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func anEffectStoppedInTheBatchThatStartsItNeverStarts() async {
    let wire = Wire()
    let store = feedStore(wire)
    store.send(.flicker("news"))
    store.send(.follow("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    store.send(.unfollow("news"))
    #expect(await wire.next(1) == ["stopped news"])
    store.send(.fetch("sport"))
    #expect(await wire.next(1) == ["fetched sport"])
    #expect(store.value.lines == ["news 1", "news 2", "sport fetched"])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aKeptEffectRunsOnceAtATimeAndAgainAfterItFinishes() async {
    let wire = Wire()
    let store = feedStore(wire)
    store.send(.subscribeTwice("news"))
    store.send(.subscribe("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    store.send(.unfollow("news"))
    #expect(await wire.next(1) == ["stopped news"])
    #expect(store.value.lines == ["news 1", "news 2"])
    store.send(.fetch("sport"))
    #expect(await wire.next(1) == ["fetched sport"])
    while store.value.lines.count < 4, !Task.isCancelled {
        store.send(.fetch("sport"))
        await Task.yield()
    }
    #expect(await wire.next(1) == ["fetched sport"])
    #expect(store.value.lines == ["news 1", "news 2", "sport fetched", "sport fetched"])
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func aStoreThatGoesAwayStopsItsEffects() async {
    let wire = Wire()
    var store: Store<Feed, FeedAction, FeedEffect>? = feedStore(wire)
    store?.send(.follow("news"))
    #expect(await wire.next(2) == ["started news", "following news"])
    store = nil
    #expect(await wire.next(1) == ["stopped news"])
}
