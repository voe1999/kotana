# Swift concurrency

The judgment calls for concurrent Swift that no rule can check. The compiler, in the Swift 6 language mode, checks data races; the `swift-*` rules ban the escape hatches and the blocking calls. Keep this file next to `taste.md`.

## Isolation

- Start single-threaded. Add concurrency where a measured need asks for it, not by default.
- Put `@MainActor` on a whole UI type, view model or controller, not member by member, and never as a blanket fix for a compiler error you have not understood.
- A library's API is nonisolated: callers decide where it runs. A package never sets a default actor isolation for its library targets.
- Conform a main-actor type to a protocol with an isolated conformance, `extension Editor: @MainActor Delegate`, rather than marking its members `nonisolated`.
- Hop to the main actor by calling a `@MainActor` function with `await`, not by wrapping code in `MainActor.run`.
- `MainActor.assumeIsolated` is for a synchronous framework callback that is documented to run on the main thread but is not annotated; an `// INVARIANT:` comment names the framework that guarantees it.

## Actors

- Shared mutable state lives in an actor. One actor owns one piece of state and the operations that must be atomic on it.
- An actor without state is not a background queue: to run work off the caller's actor, mark the function `@concurrent`.
- Change actor state in synchronous code. After every `await` inside an actor, other calls may have run: read the state again instead of trusting what you read before, and never force-unwrap it.
- Use `Mutex` only where the API must stay synchronous, such as a synchronous protocol requirement or a C callback. Store it in a `let` and touch it only through `withLock`, and keep the critical section free of `await` and callbacks.

## Sendable

- Make a type `Sendable` by construction: a value type of `Sendable` parts, an actor, a `@MainActor` type, or a final class of `let` properties that are `Sendable`.
- Hand a value to another isolation domain with `sending` instead of making its type `Sendable`.
- Before reaching for `@unchecked Sendable`, hold a delegate as `weak let` (Swift 6.3), which keeps a final class `Sendable`, and mark a type that must stay in one domain `~Sendable` (Swift 6.4).
- Every escape hatch that stays (`@unchecked Sendable`, `nonisolated(unsafe)`, `@preconcurrency`) has a `kotana-allow` stating the invariant that makes it safe and what would remove it.

## Tasks

- Prefer structured concurrency: `async let`, task groups, and SwiftUI's `.task {}`, which is cancelled with its view.
- Make the caller `async` rather than wrapping its body in `Task {}`. Never start a `Task` per element in a loop; use a task group.
- An unstructured `Task` has an owner: a stored handle cancelled in `deinit`, `onDisappear` or when its work is replaced. A throwing `Task` handles its errors, which are otherwise lost.
- Leave task priority unset unless profiling shows a need.
- Cancellation is cooperative: a long loop calls `try Task.checkCancellation()`, and `CancellationError` is not shown to the user.
- Cleanup that must run after cancellation goes in `withTaskCancellationShield` (Swift 6.4), kept short.

## Continuations and streams

- Bridge a callback API with `withCheckedContinuation` or `withCheckedThrowingContinuation`. Resume exactly once on every path: early returns, errors, and a callback that may never fire.
- Never resume a continuation or cancel a task while holding a lock.
- Create a stream with `AsyncStream.makeStream(of:bufferingPolicy:)`, choose a bounded buffer, set `onTermination` to stop the producer, and call `finish()` on every path.

## Tests

- Tests are `async` and await the work. Use `confirmation` for events and callbacks, and an injected clock for time; never sleep.
- Run the test suite under Thread Sanitizer in CI.
