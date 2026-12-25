# Swift concurrency

The judgment calls for concurrent Swift that no rule can check. The compiler, in the Swift 6 language mode with warnings as errors, checks data races; kotana's built-in `swift-*` rules ban the escape hatches, blocking calls, locks, the main queue, timers, callbacks, Combine and run-time isolation checks. Keep this file next to `taste.md`.

## Isolation

- Start single-threaded. Add concurrency where a measured need asks for it, not by default.
- Put `@MainActor` on a whole UI type, view model or controller, not member by member, and never as a blanket fix for a compiler error you have not understood.
- A library's API is nonisolated: callers decide where it runs. A package never sets a default actor isolation for its library targets.
- Conform a main-actor type to a protocol with an isolated conformance, `extension Editor: @MainActor Delegate`, rather than marking its members `nonisolated`.

## Actors

- App state lives in the one store and changes only through its reducer. Other shared mutable state, such as a connection or a cache behind an effect, lives in an actor marked `EffectState`: one actor owns one piece of state and the operations that must be atomic on it.
- An actor without state is not a background queue: to run work off the caller's actor, mark the function `@concurrent`.
- Change actor state in synchronous code. After every `await` inside an actor, other calls may have run: read the state again instead of trusting what you read before, and never force-unwrap it.

## Sendable

- Make a type `Sendable` by construction: a value type of `Sendable` parts, an actor, a `@MainActor` type, or a final class of `let` properties that are `Sendable`.
- Hand a value to another isolation domain with `sending` instead of making its type `Sendable`.
- Before reaching for `@unchecked Sendable`, hold a delegate as `weak let` (Swift 6.3), which keeps a final class `Sendable`, and mark a type that must stay in one domain `~Sendable` (Swift 6.4).
- An escape hatch (`@unchecked Sendable`, `nonisolated(unsafe)`, `@preconcurrency`) stays only when the person who owns the code approves it, with a `kotana-allow` stating the invariant that makes it safe and what would remove it.

## Tasks

- In an app on KotanaObservable, app code starts no `Task`: work is an effect the store runs in a task it owns, starts when the reducer returns the effect and cancels when the reducer stops it. View-lifetime work is a keyed effect the view's appear and disappear actions start and stop.
- Inside an effect, prefer structured concurrency: `async let` and task groups. Make a caller `async` rather than wrapping its body in a `Task`, and never start a task per element in a loop; use a task group.
- Code without a store gives a `Task` that runs for a while, such as a loop, a stream or a download, an owner: a stored handle cancelled in `deinit` or when its work is replaced.
- A throwing task handles its errors inside; with warnings as errors, the compiler rejects one whose errors nobody reads.
- Cancellation is cooperative: a long loop calls `try Task.checkCancellation()`, and `CancellationError` is not shown to the user.
- Cleanup that must run after cancellation goes in `withTaskCancellationShield` (Swift 6.4), kept short.

## Continuations and streams

- Bridge a callback API with `withCheckedContinuation` or `withCheckedThrowingContinuation`. Resume exactly once on every path: early returns, errors, and a callback that may never fire.
- The noncopyable `withContinuation(of:)` (OS 27) has the compiler reject a second resume, but it cannot be resumed from an escaping closure, so it suits only a continuation resumed in the closure's own scope.
- Never resume a continuation or cancel a task while holding a lock.
- Create a stream with `AsyncStream.makeStream(of:bufferingPolicy:)` and choose its buffer on purpose: `.bufferingNewest(1)` for state where only the latest value matters, the unbounded default only when every element must arrive and the producer is bounded. Set `onTermination` to stop the producer, and call `finish()` on every path.

## Tests

- Tests are `async` and await the work. Use `confirmation` for events and callbacks, and an injected clock for time; never sleep.
- Run the test suite under Thread Sanitizer in CI.
