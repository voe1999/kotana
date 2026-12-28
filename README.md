# kotana

kotana turns a correction into a check. When a person corrects how code is written, the correction becomes a rule file, and `kotana check` fails every time the mistake comes back. It reads Rust, Swift, TypeScript and JavaScript.

kotana covers what native linters cannot express: vague names, comments, single-owner APIs, file policy and dependency layers. Anything clippy, cargo-deny, SwiftLint or ESLint can express belongs in their config instead; `kotana rules` lists both.

## Install

Each release has prebuilt binaries for Linux (x86_64 and arm64, static) and macOS (Apple silicon):

```sh
curl -fsSL https://github.com/voe1999/kotana/releases/download/v3.1.0/kotana-aarch64-apple-darwin.tar.gz | tar -xz -C ~/.local/bin kotana
```

The archives are `kotana-<target>.tar.gz` with a `.sha256` next to each, for the targets `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-musl` and `aarch64-apple-darwin`. Anywhere else, build it:

```sh
cargo install --git https://github.com/voe1999/kotana --tag v3.1.0 --locked
```

Releases follow semantic versioning, and each one's notes are on the GitHub release. A change that can break an existing rule file or command bumps the major version, a new or stricter built-in rule bumps the minor version, and anything else bumps the patch.

## Adopt it in a repository

1. Run `kotana check`. The built-in rules apply to every repository with nothing to copy, and cannot be turned off, edited or narrowed; `kotana rules` lists them and `kotana rules <id>` prints one. A rule file in `.kotana/rules/` with a built-in rule's name is an error. They cover:
   - every language: vague names (`no-vague-names`, `no-bucket-names`), comments that narrate (`no-comments`; doc comments and `SAFETY:`, `INVARIANT:` and `WORKAROUND:` comments pass), skipped tests, swallowed errors, blanket lint suppressions, and test names that do not name the error (`tests-name-the-error`).
   - Rust: tests that assert (`rust-tests-assert`) and typed errors (`rust-typed-errors`).
   - Swift: tests that assert and never wait for a fixed time (`swift-tests-no-sleep` covers `Task.sleep`, `sleep()`, a real clock's sleep, a run loop run until a date and a wait on an expectation nothing fulfills), types named like their module, and concurrency:
     - `swift-6-language-mode` reads `project.pbxproj`, `.xcconfig`, `project.yml`, `Project.swift` and `Package.swift`, and fails any target below the Swift 6 language mode, where data races are compile errors, or with strict concurrency below complete. Xcode drops comments from `project.pbxproj`, so a target still migrating moves its `SWIFT_VERSION` into an `.xcconfig` and allows it there.
     - `swift-warnings-are-errors` requires `SWIFT_TREAT_WARNINGS_AS_ERRORS = YES` in every Xcode project, XcodeGen and Tuist manifest, and `.treatAllWarnings(as: .error)` in every `Package.swift`, so the compiler's concurrency warnings fail the build. A `Package.swift` is a manifest when it imports `PackageDescription`, and a `Project.swift` when it imports `ProjectDescription`; a source file of that name, such as one that declares a `Project` type, is source.
     - `swift-checked-concurrency` bans the escape hatches from checking: `@unchecked Sendable`, `nonisolated(unsafe)`, unsafe continuations, `Task.detached`, and `@preconcurrency` imports and conformances.
     - `swift-no-blocking-waits` bans what blocks a thread or hands work to GCD's global queues: semaphores, groups, conditions, `.sync`, `DispatchQueue.global()`, `Thread.sleep` and `usleep`.
     - `swift-actors-not-locks` puts shared state in an actor instead of a lock, a `Mutex`, an atomic or a condition. A synchronous callback a framework calls off the main actor, such as a dynamic color provider, reads only what it captured and what the framework hands it, such as a custom trait.
     - `swift-no-mainactor-run`, `swift-no-assume-isolated`, `swift-isolation-not-threads` and `swift-no-main-queue` state isolation in the types, with `@MainActor` and isolated conformances, instead of hopping or checking at run time.
     - `swift-structured-tasks` bans a `Task` in `onAppear`, a `Task` per loop pass, a `Task` in `deinit` that captures `self`, a stream continuation carried out of its closure, and task priorities.
     - `swift-async-not-callbacks`, `swift-timers-as-tasks` and `swift-no-combine` replace completion handlers, timers and `asyncAfter`, and Combine with async functions, tasks and async sequences.
     - `swift-notifications-as-sequences` reads notifications as async sequences from iOS 15 and macOS 12, and `swift-task-sleep-for` sleeps for a `Duration`.
   - Swift state, which all lives in one store (see "State"). Except for the last three, these rules apply where every platform the project declares targets OS 26 or later, as KotanaObservable requires, and to the code an app runs: a module that imports SwiftUI, UIKit, AppKit, WatchKit or KotanaObservable, and the modules it imports, so a library, command-line tool or server that no app uses keeps its own design:
     - `swift-views-hold-no-state` bans `@State`, `@Binding`, `@Bindable`, `@AppStorage`, `@SceneStorage`, `@Query` and fetch requests in SwiftUI; `@GestureState`, `@FocusState` and `@Environment` stay.
     - `swift-classes-hold-no-state` lets a class store only `let`s, `override var`s, `@IBOutlet` and `@NSManaged` properties, and the properties a framework protocol requires, declared with the type it requires (a scene delegate's `window: UIWindow?`, a content view's `configuration: UIContentConfiguration`, a text input's traits). Every other stored `var`, `lazy var` and `weak var`, and every property observer, is reported, in views, view controllers, cells and helper objects alike. SwiftData `@Model` and `NSManagedObject` classes and test code keep their vars.
     - `swift-state-in-the-store` keeps app state in KotanaObservable's `Store`: it bans `@Observable`, `ObservableObject`, `@Published`, `@StateObject`, `@ObservedObject`, `@EnvironmentObject`, `ObservationRegistrar` and hand-written `Observable` conformances. Reading a framework's observable object, such as a `WebPage`, is fine.
     - `swift-no-tasks` bans starting a `Task` in any form, and SwiftUI's `.task`: work is an effect the store runs. `swift-views-await-only-the-store` keeps the async closures of a view, a view modifier or an extension of `View`, such as `.refreshable`, to `await store.send(action).finished`.
     - `swift-no-deferred-work` bans queuing a block to run later: `async` and `sync` on a dispatch queue, global queues, `DispatchGroup`, `DispatchWorkItem`, operation queues and run-loop `perform`.
     - `swift-no-global-state` bans stored `static var`s, top-level `var`s and mutable Foundation containers kept in a global, a static or a stored property (a builder local to a function, such as an `NSMutableParagraphStyle`, stays), `swift-background-time-from-state` bans `beginBackgroundTask` and `endBackgroundTask` in favour of the store's background time, `swift-sessions-live-in-resources` keeps players, picture in picture, audio engines, capture sessions, call providers, now-playing info and remote commands, and their delegates, in a resource or an effect, `swift-actors-are-effect-state` has every actor declare `EffectState`, and `swift-transient-values-are-listed` keeps `TransientValue` to the values KotanaObservable lists.
     - `swift-equality-compares-values` bans an `==` or `hash(into:)` that compares identity (`===`, `ObjectIdentifier`), the box that would let an object pass for a value in state.
     - `swift-reducers-are-pure` keeps a `func reduce` from awaiting, starting tasks, reading the clock, making ids or random numbers, doing I/O, logging or sending.
     - `swift-render-methods-have-no-effects` keeps `updateProperties()`, `updateConfiguration(using:)`, `draw(_:)` and `updateLayer()` to setting properties, and `swift-layout-methods-have-no-effects` lets the layout methods send a quantized size but not start tasks, dispatch, schedule timers or perform selectors later.
   - TypeScript: tests that assert (`ts-tests-assert`), and with Effect, typed errors (`ts-effect-typed-errors`). State, in one Redux Toolkit store: `ts-redux-with-toolkit` bans hand-written Redux (reducer functions, `switch (action.type)`, `createStore`, `useSyncExternalStore` stores, imports from `redux`), `ts-components-hold-no-state` bans `useState`, `useReducer`, `useActionState`, `useOptimistic`, `useTransition`, `useFormStatus`, `useImperativeHandle`, refs that hold a value and class component state, `ts-selectors-return-stable-values` bans `useSelector` callbacks that build a new object or array and turning off react-redux's selector checks, `ts-state-lives-in-the-store` bans second homes for state (MobX, Valtio, Jotai, Recoil, Zustand, signals, other query caches, form libraries, state-machine actors), `ts-no-module-state` bans top-level `let` and `var` and empty top-level maps and sets, `ts-store-checks-stay-on` keeps Redux Toolkit's serializability and immutability checks on, and `ts-reducers-are-pure` keeps a slice's `reducers` and `extraReducers`, and `createReducer`, free of effects, leaving ids and times to `prepare` and fetching to `createAsyncThunk`. `ts-redux-with-toolkit`, `ts-state-lives-in-the-store`, `ts-no-module-state` and the React rules below apply to the code a React or Redux app runs: a package whose `package.json` depends on `react`, `redux`, `@reduxjs/toolkit` or `react-redux`, the packages in the project it depends on, and any file that imports one of them, so a Node script, CLI or server that no such package uses keeps its own design; `ts-no-raw-html` applies the same way to Preact, Vue, Svelte, Solid, Lit and Angular apps. React: `ts-no-effect-hooks` bans `useEffect`, `useLayoutEffect`, `useInsertionEffect`, `useEffectEvent` and the hook kits that wrap them, `ts-components-set-no-timers` bans timers in components, `ts-store-updates-are-not-transitions` bans `startTransition` and `addTransitionType`, `ts-react-compiler-memoizes` bans `useMemo`, `useCallback` and `memo`, `ts-function-components` bans class components, `ts-current-react-apis` bans `forwardRef`, `<Context.Provider>`, `useContext`, `MutableRefObject`, `Children`, `cloneElement`, `createRef`, `defaultProps`, `prop-types`, `react-helmet` and `react-test-renderer`, `ts-components-do-no-io` bans `fetch`, HTTP clients, sockets, web storage and cookies in components, `ts-components-stay-in-react` bans DOM queries, assignments to `location` and `flushSync` in components, and `ts-no-raw-html` bans `dangerouslySetInnerHTML`, `innerHTML` and `document.write` unless the HTML goes through `DOMPurify.sanitize`.

   Every finding fails; there is no baseline to record existing ones in. Fix them, or, where the person who owns the code says a line is right, allow it (see "Allowing a line"). Vendored and generated code is not checked: mark its paths `linguist-vendored` or `linguist-generated` in the root `.gitattributes`, or keep a generated marker such as `@generated` or `Code generated` in a comment in the file's first five lines.

2. Add the rules only this repository can state, from the templates `kotana preset` lists:
   - `rules/layers.toml`: the real package order, so a lower layer cannot import a higher one.
   - `rules/forbid.toml`: one rule per banned import or call.
   - `rules/markdown-files.toml`: the Markdown files the repository keeps.
   - `rules/no-hidden-inputs.toml`: keeps code from reading the clock, randomness, files, the network or the environment itself; set its `include` to the code that should take them as parameters, such as the domain.
   - `rules/no-local-paths.toml`: bans home directories in the repository. List every contributor's user name in its regex.

   ```sh
   mkdir -p .kotana/rules
   kotana preset rules/no-local-paths.toml | sed "s/your-name/$USER/g" > .kotana/rules/no-local-paths.toml
   ```

3. Copy the native linter configs for the languages the repository uses:
   - Rust: `rust/clippy.toml` and `rust/deny.toml` at the root. Merge `rust/Cargo-lints.toml` into the root `Cargo.toml`, and give every crate `[lints] workspace = true`.
   - Swift: `swift/.swiftlint.yml`.
   - TypeScript and JavaScript: `ts/eslint.config.js`. Its type-aware rules, such as `no-floating-promises`, need the `typescript-eslint` package and a `tsconfig.json`.
   - TypeScript: `ts/tsconfig.erasable.json` turns on `erasableSyntaxOnly` and `verbatimModuleSyntax`, so a file is plain JavaScript once its types are removed, as Node's type stripping and other single-file transpilers need: no `enum`, `namespace` or constructor parameter properties, and type-only imports written `import type`. Add `"./tsconfig.erasable.json"` to the root `tsconfig.json`'s `extends` list.
   - Effect: `ts/tsconfig.effect.json`, which turns on the `@effect/language-service` diagnostics for typed errors, `try`/`catch` and `Effect.run*` inside effects, and the clock, randomness, timers, `fetch`, `process.env` and `console` read inside effects. Install `@effect/language-service`, add `"./tsconfig.effect.json"` to the root `tsconfig.json`'s `extends` list, and run `effect-language-service diagnostics --project tsconfig.json` in CI, which exits 1 on errors. A tsconfig with its own `plugins` list replaces the inherited one; then copy the `diagnosticSeverity` table into its `@effect/language-service` entry.

4. Tell the repository's agents how to work with it: append the agent guide to the instructions they read. It points them at the taste file and, for Swift, `swift/concurrency.md`: the judgment calls on isolation, actors, tasks and continuations that no rule can check.

   ```sh
   kotana preset agent-guide.md >> AGENTS.md
   ```

   The guide tells an agent to read `kotana map` before writing code, to run `kotana check` before finishing, to fix every finding and allow a line only when the person says so, and to turn a person's correction into a rule. Use `CLAUDE.md` instead of `AGENTS.md` for Claude Code, and add the edit hook below so findings reach the agent as it writes.

## State

The built-in state rules hold every repository to one shape: all state, a text field's contents and whether a sheet is open included, lives in one store and changes only through a pure reducer.

On the web the store is Redux Toolkit's. In Swift it is `Store` from KotanaObservable, the Swift package in this repository, for iOS 26, macOS 26, tvOS 26, watchOS 26 and visionOS 26:

```swift
.package(url: "https://github.com/voe1999/kotana", from: "3.0.0")
// in the target: .product(name: "KotanaObservable", package: "kotana")
// for the UIKit helpers: .product(name: "KotanaUIKit", package: "kotana")
// for translation that downloads languages: .product(name: "KotanaTranslation", package: "kotana")
// in the test target: .product(name: "KotanaObservableTesting", package: "kotana")
```

The state is a `Codable` struct marked `@Mirrored`, the reducer is a plain function, and the effects are a value that conforms to `Effects`:

```swift
import KotanaObservable

@Mirrored
struct Note: Identifiable, Codable, Sendable {
  var id: Int
  var title: String
}

@Mirrored
struct AppState: Codable, Sendable {
  var query: String = ""
  @Nested var notes: Rows<Note> = Rows()
}

enum Action: Sendable { case queryChanged(String), loaded([Note]), retitled(Int, String) }
enum Effect: Sendable { case search(String) }
typealias AppStore = Store<AppState, Action, Effect>

func reduce(_ state: inout AppState, _ action: Action) -> [Effect] {
  switch action {
  case .queryChanged(let query):
    state.query = query
    return [.search(query)]
  case .loaded(let notes):
    state.notes = Rows(notes)
    return []
  case .retitled(let id, let title):
    state.notes[id: id]?.title = title
    return []
  }
}

struct LiveEffects: Effects {
  let client: NotesClient

  func perform(_ effect: Effect, send: Send<Action>) async {
    switch effect {
    case .search(let query):
      await send(.loaded(await client.search(query)))
    }
  }
}

@main struct NotesApp: App {
  let store = AppStore(AppState(), reduce: reduce, effects: LiveEffects(client: NotesClient()))
  var body: some Scene { WindowGroup { Search().environment(store) } }
}
```

- `@Mirrored` gives the struct an observable mirror, `store.state`, with one tracked, read-only property per field. `send(_:)` reduces a copy of the state, then writes into the mirror only the fields whose values changed, so a view or a UIKit method is updated only when a value it read has changed. An action that changes nothing updates nothing.
- Every field needs a written type. A field whose type is itself `@Mirrored`, or an optional of one, is marked `@Nested` and gets its own mirror, so its fields are tracked one by one. Rows of `@Mirrored` values live in a `Rows`, also marked `@Nested`: `store.state.notes.all` changes only when rows are added, removed or moved, and each row's mirror only when that row changes. Leaving out `@Nested`, or keeping such values in an array or dictionary, is a deprecation warning that names the fix, and so a build error under `swift-warnings-are-errors`. So is a field whose type is a class, or an optional, array, dictionary or set of one: state holds values.
- State is `Codable`, so it can be saved and restored, and it holds no object or closure. A value SwiftUI hands out only through a binding, a `ScrollPosition`, `PresentationDetent` or `AttributedTextSelection`, is a `Transient` field: the store keeps it while the app runs, and it encodes nothing and decodes to its initial value. In debug builds the store checks, with `Mirror`, that the state it starts with holds no object and that no action it is sent holds a closure. It logs each finding as a fault, and in a test marked `@Test(.storeChecks)`, from KotanaObservableTesting, each finding is a recorded issue.
- The time, a new id or a random value enters the reducer through an action. The effects do the I/O. Their dependencies, such as a client, are `let`s of the `Effects` value, so a test passes another one. `perform(_:send:)` gets each effect and calls `await send(action)` as often as it needs, for a streamed response, progress, a subscription or a timer:

  ```swift
  struct Answers: Effects {
      let model: Model

      func perform(_ effect: Effect, send: Send<Action>) async {
          guard case .ask(let prompt) = effect else { return }
          for await token in model.answer(prompt) {
              await send(.token(token))
          }
      }
  }
  ```

  Each effect runs in a task the store owns, and a stopped effect's later sends are dropped. With `Effect` as `Keyed<Work, Key>` and `keyed:`, the reducer says how long work lives: `.run(work)` runs alongside the rest, `.replace(work, key:)` stops the running work with that key and starts once it has finished, `.keep(work, key:)` starts only when nothing with that key runs, and `.stop(key)` stops it, so the reducer stops a download or a subscription by returning a value. Work under a key never overlaps: work started after a `.stop(key)` also waits until the stopped work has ended. The store stops its effects when it goes away. App code starts no `Task` of its own: inside an effect, `async let` and task groups run work side by side, and state an effect keeps between runs, such as a cache or a connection pool, lives in an actor marked `EffectState`.
- `send(_:)` returns once the action is reduced. `await store.send(.refresh).finished` waits until the effects that action started have ended, or, for `.keep`, the one already running under its key. It is how `.refreshable`, an App Intent's `perform()` or a background task's handler waits for its work. Cancelling the waiting task ends the wait, not the effects: only the reducer stops them, with `.stop(key)`.
- An object a view shows that has a life of its own, such as a `WebPage`, a player or a call, is a `MainActorResource`: `make(_:context:)` builds it for an id, and `events(of:)` streams what happens to it. The object is made from state, never adopted: anything it holds can be built again from state and what the app depends on, so the class that holds it is nested in the resource, as `Players.Object`. The store keeps one for each id its state lists, `resources: [.resource(Pages(), ids: { Set($0.openPages) }, events: Action.page)]`, and releases it when the id leaves the state, so opening and closing a page is a change of state. A view reads it with `store.resource(Pages.self, id)`, and is updated when that object appears or goes away; it reads the object's own observable properties, such as a page's progress, directly. An effect uses it with `await send.withResource(Pages.self, id) { page in page.load(request) }`, on the main actor, without keeping it. An object only effects use, such as a socket, stays inside a keyed effect.
- A resource has three more parts, each optional. Its `Props` are what state says it should be, `.resource(Players(), ids: { Set($0.playing.ids) }, props: { state, id in state.playing[id] }, events: Action.player)`, and the store calls `apply(_:to:)` when the object is made and again only when they change, so a player's rate, a muted flag or now-playing info follow state without an effect. Its `Surface` is the one view it shows, which a single host holds at a time: `ResourceSurface(store, Players.self) { $0.shownPlayer }` in SwiftUI, or `ResourceSurfaceView` in UIKit and AppKit, asks for the surface of the id it reads from state, the newest host in a window holds it, and when that host leaves, the one before it gets it back, so a full screen player and its mini player share one layer. A framework method that waits on the app, such as picture in picture's restore, is written in its async form and awaits the store through the context `make(_:context:)` received: `await context.send(.restoreRequested, until: .surfaceShown)` sends the action and returns true as soon as a host that still asks for the surface holds it, or the props reach what `until: .props { $0.isFullScreen }` asks for, which is at once when the action left that already so, and false when a newer such send replaces it or the object goes. A host that gives the surface up says so from state, `ResourceSurface(store, Players.self) { $0.isFullScreen ? nil : $0.shownPlayer }` for a mini player, so the call waits for the host that takes it. Tests drive a store with `TestResource` from KotanaObservableTesting, whose objects record the props applied to them, emit events and keep their context.
- A decoded image that render shows lives in the store's image cache, `Store(…, images: ImageLimits(cost: 64 << 20))`, which the system empties under memory pressure. An effect checks `await send.hasImage(for: url)`, decodes the image, stores it with `await send.cacheImage(image, for: url, cost: bytes)` and sends `.imageLoaded(url)`; render reads `store.image(for: url)` and shows a placeholder when it is missing. The cache is not observed: the load phase in state is what renders the view again, and a view that finds the image gone sends the action that loads it, whose effect finds it cached or downloads it again.
- Background time follows state: `resources: [.backgroundTime("save", while: { !$0.pendingSaves.isEmpty }, expired: .backgroundTimeExpired)]` from KotanaUIKit asks the system for time when the condition turns true, asks again at the next change if the system gave none, and ends it when the condition turns false. Each background time has its own name, and a store may list several. When the time runs out the store ends the task before the handler returns and sends the action, and the reducer stops what must stop and records what to resume. A transfer that should finish while the app is suspended uses a background `URLSession`.
- Translation is an effect: it makes its own `TranslationSession(installedSource:target:)` once `LanguageAvailability().status(from:to:)` reports `.installed`. When it reports `.supported`, the reducer puts a `TranslationSession.Configuration` in state, and a view asks the person to download the languages with KotanaTranslation's `.preparesTranslation(store.state.translationSetup, store: store, prepared: .languagesReady, failed: Action.languagesFailed)`, which sends one of the two when they are done.
- A view takes `@Environment(AppStore.self) private var store`, reads `store.state`, and passes a row's mirror, such as `RowView(note: note)`, to the view that shows it. A control's binding is `store.binding(\.query, send: Action.queryChanged)`, built in the view that shows the control, since making it reads the field. `@GestureState` and `@FocusState` stay, for what SwiftUI tracks during a gesture and for focus.
- Animation is a transition to the state an action leads to, and the store holds only the end state. `store.send(.expand, animation: .spring)` sends inside `withAnimation`, so the SwiftUI views that read what changed animate, and only they are updated; an effect calls `send(.expand, animation: .spring)`. A UIKit view animates with KotanaUIKit's `store.send(.expand, animating: .spring(duration: 0.4))`, which sends inside `UIView.animate` with `.flushUpdates`, so the `updateProperties()` that read what changed run inside the animation. Each animates only its own toolkit's views. A phase or keyframe animator takes its trigger value from the store.
- The store holds what scrolling means, not where it is: the top item's id, through `scrollPosition(id:)` bound to the store, a threshold as a `Bool` from `onScrollGeometryChange(for:)`, a target to scroll to. SwiftUI writes the top id once for each item that passes, not once per frame. Offsets, gesture translation and animation progress stay in the framework, and a slider binds to the store with a `step`.
- A UIKit view controller keeps its subviews, constraints and data source in `let`s built in `init`, sends an action from each control's handler, and sets its views from `store.state` in `updateProperties()`, where UIKit tracks what it reads and calls it again when that changes. It presents the controller for the id in state with KotanaUIKit's `Presenter`, from `updateProperties()`: `presenter.show(store.state.editing, from: self) { id in EditorViewController(store: store, id: id) }`, and a swipe down calls the closure given to `Presenter(dismissed:)`, which sends the action that clears the id. Size that only places views stays in layout. Size that changes what the screen shows is sent quantized, `store.send(.resized(columns: columns(for: view.bounds.width)))`, and an unchanged value updates nothing. A collection view layout invalidates itself on a bounds change.
- Code that is not a view reads the current value from `store.value`, or a stream of changes from `Observations { store.state.query }`. A callback a framework calls synchronously off the main actor, such as a dynamic color's provider, cannot read the store: on UIKit, a setting it depends on goes into a custom trait, `windowScene.traitOverrides[TrueBlack.self] = store.state.trueBlack` in `updateProperties()`, and the provider reads `traits[TrueBlack.self]`, so UIKit resolves the colors again when it changes; on AppKit, the view builds the color in `updateProperties()` from `store.state`, capturing the setting, so it renders again when the setting changes.
- On the web, the store is Redux Toolkit's: `createSlice` for each part of the state, `configureStore` for the one store, `prepare` callbacks for ids and times, `createAsyncThunk` or RTK Query for server data, listener middleware for reactions, and `useSelector` and `useDispatch` in components. Forms, machines and pending requests are slice state too. `await dispatch(thunk(arg)).unwrap()` waits for a thunk's result. A component reads one field per `useSelector` call, or an object or derived array built by `createSelector`, since a selector that returns a new reference renders the component again after every dispatch. The URL belongs to the router: the page and its query parameters are read with the router's hooks and changed with its `navigate` or `Link`.
- React Compiler is on (`babel-plugin-react-compiler`, or the framework's `reactCompiler` option), so components and hooks are memoized without `useMemo`, `useCallback` or `memo`, and derived store data is memoized with `createSelector`.
- A component has no effects. It derives values while rendering, handles events in event handlers, and resets a subtree with `key`. RTK Query hooks load data; listener middleware reacts to actions, debounces (`cancelActiveListeners`, `delay`) and holds sockets and browser events, and RTK Query's `pollingInterval` and `onCacheEntryAdded` poll and stream. A DOM node is wired in a ref callback that returns its cleanup, such as a `ResizeObserver` that dispatches the new size, or on a `Fragment` ref; React Compiler keeps that callback stable, so React attaches it once and cleans it up when the node goes. `<title>` and `<meta>` render where they belong.
- A dispatch is never a Transition: react-redux reads the store through `useSyncExternalStore`, so React renders it as a blocking update even inside `startTransition`, and `<ViewTransition>` does not animate it. A component that animates a change reads it with `useDeferredValue(useSelector(selectSlide))`, whose deferred render is a Transition, and picks the animation from state through `enter`, `exit` and `update`.

## Commands

| Command | What it does |
| --- | --- |
| `kotana check` | Runs the built-in rules and `.kotana/rules/*.toml`. Exit 0: clean. Exit 1: findings. Exit 2: a broken rule. Its last line counts the findings, the allowed lines and the generated files it did not check, and a `not applied:` line names the rules a project's deployment target keeps from its files. |
| `kotana check <paths>` | Reports only on these files, and on every file under these directories, for edit hooks or a gate on part of a repository. A path that does not exist or lies outside the repository is an error. |
| `kotana allows` | Lists every `kotana-allow` with its file, line and reason, every file not checked because of a generated marker, with the marker, and the `.gitattributes` patterns that are not checked. |
| `kotana rules` | Lists the built-in rules, the repository's rules and the rules in `Cargo.toml` lints, `clippy.toml`, `deny.toml`, `.swiftlint.yml`, `eslint.config.*`, `biome.json` and the `@effect/language-service` settings in `tsconfig*.json`. |
| `kotana rules <id>` | Prints one built-in or repository rule. |
| `kotana map [paths]` | Outlines types, traits, protocols, interfaces and signatures, then signals. In TypeScript, a const that holds a function with parameters, directly or passed to a call that a call returned, such as `Effect.fn("name")(function* (id) …)`, is outlined as a function (a callback passed to any other call, as in `orders.map((o) => o.id)`, leaves the const a value), and the members of an object type in a type alias or in a class's `extends` clause, such as an Effect `Context.Service` interface or `Schema.Class` fields, are listed under it. Signals: oversized files, oversized types, contracts with one implementation, function bodies copied verbatim (5 lines or more), grouped by the files that share them, three or more parameters that travel together through three or more differently named functions, methods that only pass their parameters on to a method of the same name, a top-level function defined under the same name in two or more files of one crate, Swift target or `src` package when at least one copy is private to its file (Rust without `pub`, TypeScript without `export`, Swift `private` or `fileprivate`), and a string format spelled out in three or more files outside tests: a literal of 8 characters or more that is interpolated, joined with `+`, or holds a URL, compared by its text before the first interpolation. |
| `kotana map --since <rev>` | Shows only the declarations added or removed since a git revision. A file git sees as renamed is compared with its old path. |
| `kotana preset [name]` | Lists the rule templates, the native linter configs and the agent guides, or prints one. |
| `kotana tree <file>` | Prints a file's syntax tree, for writing `syntax` patterns. |

`-C <dir>` runs in another directory. `--rules <dir>` reads the repository's rules from another directory, to try rules without writing into a repository; the built-in rules still apply.

## Turning a correction into a rule

1. Decide where the rule belongs. If a native linter can express it, put it there with the fix in its message: clippy `disallowed-methods` with a `reason`, a SwiftLint `custom_rules` entry with a `message`, an ESLint `no-restricted-syntax` selector with a `message`. Otherwise write a kotana rule.
2. Write one rule per fix. Two bans with the same fix are one rule; two fixes are two rules.
3. Write the message as the fix, not only the ban: "Time comes from the injected Clock; take it as a parameter."
4. Add a `bad` example of the mistake and a `good` example of the fix. kotana runs them before trusting the rule, and a rule whose `bad` passes or whose `good` fails is a broken rule.
5. Run `kotana check` and deal with the existing findings.

Judgment calls that have no failing snippet stay as prose in `taste.md`. When the same call is made twice, try to make it a rule.

## Rule files

One rule per file in `.kotana/rules/`. The file name is the rule id.

```toml
message = "Time comes from the injected Clock; take it as a parameter."
include = ["Packages/**/*.swift"]
exclude = ["**/SystemClock.swift"]

[pattern]
syntax = "Date.now"
lang = "swift"

[[example]]
lang = "swift"
bad = "let started = Date.now"
good = "let started = clock.now"
```

| Key | Meaning |
| --- | --- |
| `message` | Shown with every finding. Name the fix. |
| `include` | Globs of files the rule checks. Default: every Rust, Swift, TypeScript and JavaScript file. |
| `exclude` | Globs to skip. Owner files of a single-owner API go here. |
| `depends_on` | For a rule that only makes sense with certain packages, such as `["react", "redux"]`: the rule checks a file when the nearest `package.json` above it names one of these packages in `dependencies`, `devDependencies`, `peerDependencies` or `optionalDependencies`, or belongs to a package of the project that such a package depends on, directly or through other packages of the project, in `dependencies`, `peerDependencies` or `optionalDependencies`, or when the file itself imports or requires one of these packages. A `package.json` with no `name` and no dependencies, such as `{ "type": "module" }`, is passed over. For Swift the names are modules, such as `["SwiftUI", "UIKit"]`: the rule checks a file when a file of its module imports one of them, or when such a module imports its module, directly or through other modules of the project. A module is a `Sources/<Name>` or `Tests/<Name>` directory of a Swift package, and otherwise every Swift file under the nearest `Package.swift`, Xcode project, XcodeGen or Tuist manifest. Works with the checks that read each file on its own. |
| `containing` | For files a name cannot tell apart, such as a `Project.swift` that is a Tuist manifest in one directory and the file of a `Project` type in another: a table from a glob to a regex, such as `"**/Project.swift" = '(?m)^import ProjectDescription'`. A file the glob matches is checked only when its text matches the regex; the other included files are checked as before. Works with the checks that read each file on its own. |
| `deployment_target` | For a rule whose fix needs a newer OS, such as `{ iOS = "17.0", macOS = "14.0" }`: the rule checks a file only when the nearest package or project above it declares a deployment target and every platform it declares is at least this version; otherwise `kotana check` says which rules it did not apply there. Platforms are `iOS`, `macOS`, `tvOS`, `watchOS`, `visionOS` and `macCatalyst`. Read from `Package.swift` `platforms`, the `*_DEPLOYMENT_TARGET` build settings in `project.pbxproj` and `.xcconfig` files, XcodeGen's `project.yml` and Tuist's `Project.swift`, taking the lowest version each declares. A `Package.swift` or `Project.swift` that does not import `PackageDescription` or `ProjectDescription` is a source file and starts no package or project. Works with the checks that read each file on its own. |
| `[[example]]` | `lang` (`rust`, `swift`, `ts`, `tsx`, `js`), `bad` and `good`, each a string or a list. `path` checks the code as that file, for a rule that depends on where code lives or reads text such as Markdown; the default is `example.<ext>`, and with `path` no `lang` is needed. Every rule except `layers` and `forbid` needs at least one `bad`. For `files` rules the examples are paths and need no `lang`. |

kotana reads every file git does not ignore, hidden ones included, so `**/*` covers `.github/` and `.claude/`, and `include = [".npmrc"]` finds that file. It never reads `.git`, its own `.kotana` directory, whose rule files quote the mistakes they catch, or the build directories `node_modules`, `target`, `.build`, `DerivedData`, `Pods` and `dist`.

kotana skips generated files: a file whose first five lines hold a comment saying `@generated`, `Generated by`, `Code generated`, `auto-generated` or `DO NOT EDIT` is neither checked nor mapped. `kotana check` counts them and `kotana allows` lists each with its marker, so a marker on a file no tool wrote shows up for review.

In globs, `*` stays inside one directory and `**` crosses directories: `Features/*.swift` matches `Features/Feed.swift` but not `Features/Feed/Model.swift`.

Each rule has exactly one check.

### `[names]`

Bans words in declared names, or keeps them to a vocabulary. Names are split into words (`ReconnectManager` is `reconnect` + `manager`), so `deny = ["manager"]` does not match `management`.

```toml
[names]
deny = ["manager", "helper", "utils"]
allow = ["CallbackHandler"]
roles = ["type", "function", "module", "file"]
```

`roles` picks what is checked: `type`, `function`, `module`, `field`, `variable`, `parameter`, `case` (enum cases and variants), `file` (every directory and the file name in the path). Default: all. `allow` lists exact names that pass, which makes the rule file the register of its exceptions: an `allow` entry that no declaration has any more is reported, so the list only shrinks.

`module_name = "forbidden"` also reports a name equal to the name of its module, compared word by word. A Swift type named like its SwiftPM target (`Sources/<Target>/`) shadows the module, so `Hashtag.Name` stops resolving when the target `Hashtag` declares `struct Hashtag`; the built-in `swift-type-shadows-module` checks this. Only SwiftPM targets count as modules: in Rust and TypeScript, `regex::Regex` is idiomatic and harmless. With `module_name`, `deny` may be left out.

`words` is a vocabulary: every word of a checked name must be in it, compared without case, and a name with other words fails, naming them. Use it to keep the type names of a domain to the words of its glossary. With `words`, `deny` may be left out.

```toml
message = "Build type names from the glossary in docs/domain.md; a new word goes there first."
include = ["packages/domain/src/**"]

[names]
words = ["Order", "Invoice", "Line", "Customer", "Total"]
roles = ["type"]
```

A word that is a vague bucket as a type or directory but plain English in a function name (`Common/` against `infersSourceFromCommonHosts`) goes in a second rule with fewer roles, as the built-in `no-vague-names` and `no-bucket-names` do.

### `[comments]`

Every comment fails unless it matches one of the `allow` regexes. `kotana-allow:` comments always pass. Consecutive `//` lines in the same column, alone on their lines, are one comment, tested by their first line, so an allowed note can run over several lines.

```toml
[comments]
allow = ['^//\s*SAFETY:', '^//\s*swiftlint:']
```

### `[docs]`

Every declaration has a doc comment, `/** … */`, directly above it: on the line before, with no blank line or other comment between. It reads TypeScript and JavaScript; for Rust and Swift, use clippy's `missing_docs_in_private_items` and SwiftLint's `missing_docs`.

```toml
message = "A doc comment says what the name does not: the meaning, units, optionality and invariants."
include = ["packages/*/src/**"]

[docs]
roles = ["type", "function", "variable", "field"]
exempt = ["kind"]
```

| Key | Meaning |
| --- | --- |
| `roles` | What needs a doc comment. `type`, `function` and `variable` are the declarations at the top of a file, exported or not: type aliases, interfaces, classes and enums; `function`, `function*`, `async` and `declare` functions; `const`, `let` and `var`. `field` is each member of an interface or of an object type in a type alias, when it starts its own line, also inside a member's own object type. Default: all four. |
| `params` | `true` (default): a function's doc comment names each of its parameters with `@param <name>`, and names no parameter it does not take. A const that holds a function, `const f = (x) => …` or `Effect.fn("f")(function* (x) { … })`, counts as one. A const whose value is any other call is a value, even when it passes a callback: `orders.map((o) => o.id)` takes no `o`. A destructured parameter has no name; `@param props.x` documents its fields and is not compared. |
| `exempt` | Names that need no doc comment, such as `kind` when each case of a union carries its own. |

### `[pattern]`

Either an ast-grep `syntax` pattern in one language, or a `regex` over the file text.

```toml
[pattern]
syntax = "UIView.animate($$$ARGS)"
lang = "swift"
```

```toml
[pattern]
regex = '\bTask\.sleep\b'
in_comments = false
```

Patterns match syntax, not types. A name the compiler infers never appears in the text: Swift `.default()` where the type comes from context, a Rust `use` alias, a TypeScript re-export or destructured import. To ban such an API completely, wrap it in a type of your own and ban the original with a type-aware native check (clippy `disallowed-methods`, typescript-eslint), or accept that the rule covers the spelled-out form.

A node that does not parse on its own, such as a Rust match arm, is matched by writing the code around it and naming the node's kind in `selector`:

```toml
[pattern]
syntax = "match $X { Err(_) => {} }"
selector = "match_arm"
lang = "rust"
```

Rust macro arguments are parsed as call arguments when the pattern contains a macro call, so `assert_eq!($A, $A)` finds an assertion whose two sides are the same expression.

With `within`, `marker` and `outside`, a pattern applies only inside certain items, as `[required]`'s do below. `within` names one or more syntax node kinds (`kotana tree <file>` shows them) or syntax patterns in `lang`, and `marker` is a regex an item's attributes and head, everything before its body, must match. A match counts when, walking out from it, it reaches such an item before any item whose kind is listed in `outside`. So this bans `await` anywhere in a `func reduce`, closures included:

```toml
[pattern]
regex = '\bawait\b'
lang = "swift"
within = "function_declaration"
marker = '^[^{]*\bfunc\s+reduce\b'
```

and this bans a stored `var` declared in a view controller's body, but not a local `var` in one of its methods or a property of a type nested in it:

```toml
[pattern]
regex = '(?m)^[ \t]*var\b'
lang = "swift"
within = "class_declaration"
marker = '\bclass\s+\w+\s*:\s*UIViewController\b'
outside = ["function_declaration", "init_declaration", "lambda_literal", "class_declaration"]
```

A match that starts where an item starts, such as a `func` at the start of a method, is outside that item. `outside_marker` narrows `outside` to the items whose head matches it, so `outside = ["method_definition", "pair"]` with `outside_marker = '^prepare\b'` lets a Redux Toolkit `prepare` callback inside `reducers` make ids. `marker_unless` leaves out the items whose head matches it, such as `marker = '\bclass\s+\w+'` with `marker_unless = '@Model\b'`. `within` may name the file's root kind, such as `source_file`, so `outside` alone decides: `within = "source_file"` with `outside = ["function_declaration", "lambda_literal"]` matches at file and type level but not in function bodies.

`unless` states the exceptions a `regex` cannot, since it has no lookahead: a match is dropped when the lines it spans also match `unless`. With `regex = '(?m)^[ \t]*var[ \t]+\w+'`, `unless = '^[^:=]*:[ \t]*[A-Z]\w*View\??[ \t]*$'` lets `var header: HeaderView?` through and still reports `var count = 0`. `unless` reads whole lines, from the start of the line where the match starts to the end of the line where it ends; a match ending in a newline does not reach the next line. Skipped comments are blanked first, so a comment cannot carry the exception. Anchor `unless` with `^` and `$`, and spell out what must follow the exempt text, or other code on the line slips through with it. Every match on a line that matches `unless` is dropped. `unless` belongs to `[pattern]`.

A `syntax` pattern for `ts` also matches `.tsx` files. A `regex` skips matches inside comments unless `in_comments = true`, and with `include = ["**/*"]` it checks any text file, not only code. `in_comments = "only"` reads only comments in code files, and other text files such as Markdown whole, for a rule about prose: a word that belongs in an import path or a string, such as `playwright-core`, is reported only where it is written as prose.

### `[required]`

The opposite of `[pattern]`, with the same keys: every included file must match at least once, or the whole file fails. Use it for a property every file in a place must have. In code, a match that starts inside the text of a string literal does not count, so a test whose only `assert_eq!` is in a fixture string still fails; write the quotes into the regex, as in `'"use strict"'`, to require a string itself. A `[pattern]` still matches inside strings, so a ban cannot be dodged by quoting.

```toml
message = "Platform-neutral Swift belongs in Shared/, not AppMac/."
include = ["AppMac/**/*.swift"]

[required]
syntax = "import AppKit"
lang = "swift"
```

The `bad` example is code without the match; the `good` example has it. A file that is right to lack it goes in `exclude`.

With `within`, the check applies to each item instead of each file. `within` is a syntax node kind (`kotana tree <file>` shows them) or a syntax pattern, in `lang`, or a list of them. `marker` is an optional regex an item must match to be checked; it reads the item's attributes and head, everything before its body, so a function that mentions `#[test]` in its body is not a test. Each checked item without a match is a finding at the item.

```toml
message = "A test must assert."

[required]
within = "function_item"
marker = '#\[test\]'
regex = '\bassert(_eq|_ne)?!'
lang = "rust"
```

The built-in `rust-tests-assert`, `swift-tests-assert` and `ts-tests-assert` apply this shape to each language. `ts-tests-assert` reads Vitest, Jest and `@effect/vitest` tests: `it`, `test`, their `.only`, `.concurrent`, `.fails`, `.each(…)`, `.skipIf(…)` and `.runIf(…)` forms, and `it.effect`, `it.live`, `it.scoped` and `it.scopedLive`. `it.prop` and `it.effect.prop` are left out, as a property can fail by returning `false`. An Effect test that only checks that an effect fails, with `yield* Effect.flip(…)`, is flagged too: assert on the error it returns.

A test that asserts through a function of its own passes when the regex also matches that call, so name such functions for what they do, `assert_same(a, b)` rather than `same(a, b)`, and widen the regex to `'\bassert\w*!?\s*(::<[^()\n]*>)?\('`, which also accepts a generic helper called with a turbofish, such as `assert_send_sync::<T>()`. Swift's word is `expect`: `expectSame(_:_:)`, which `swift-tests-assert` accepts.

### `[terms]`

Each term of a glossary is written with its name in front, such as `OrderLine/订单行`, so a reader who knows only one language can follow the text. At any place the longest term wins, so `订单行` is not also read as `订单`.

```toml
message = "In English text, write each glossary term after its English name and a slash."
include = ["**/*.md", "**/*.ts", "**/*.tsx"]
exclude = ["docs/**"]

[terms]
forms = ["{name}/{term}", "{name}`/{term}"]
skip_code_spans = '\p{Han}'

[terms.names]
"订单行" = "OrderLine"
"订单" = "Order"
```

| Key | Meaning |
| --- | --- |
| `names` | Each term and the name written in front of it. |
| `forms` | The ways a term may be written, with `{term}` and `{name}` in them. Default: `["{name}/{term}"]`. A finding shows the first. |
| `skip_code_spans` | A regex. A code span, text between backticks, whose text matches it is not read; `'\p{Han}'` skips quoted Chinese UI text, such as `` `取消退款` ``. |
| `read` | `comments` (default) reads only the comments of Rust, Swift, TypeScript and JavaScript files, as their strings and JSX text are the program's own text; `all` reads them whole. Other files, such as Markdown, are always read whole. |

### `[exists]`

Names written in text must be files that exist. `regex` finds the places that name files, `each` takes the names out of each place, and `path` says where each name must exist. A file exists when kotana would read it: git does not ignore it.

```toml
message = "Name only files that exist; fix the name or drop it."
include = ["**/*.md", "**/*.ts"]

[exists]
regex = '`(?:legacy/[^`\n]*|([^`\n]+))`'
each = '(?:^|/)([\w.-]+\.(?:ts|tsx|md|json))(?::\d+(?:-\d+)?)?$'
path = "**/{name}"
ignore = ["bundle.js"]
```

```toml
message = "Every feature row names, in its last cell, at least one scenario that walks it."
include = ["docs/features.md"]

[exists]
regex = '(?m)^\| (?:---|Feature) .*$|^\|.* \| ([^|\n]*) \|$'
each = '`([\w-]+)`'
path = "scenarios/{name}.ts"
min = 1
```

| Key | Meaning |
| --- | --- |
| `regex` | Finds the places that name files. With a group, the place is group 1, and a match without group 1 is passed over, so an alternative without a group leaves text out: above, code spans under `legacy/`, and a table's header and separator rows. |
| `each` | A regex for the names in each place: group 1 of each match, or the whole match. Without it, the place is the name. |
| `path` | Where each name must exist, as a glob from the repository root with `{name}` in it: `**/{name}` is a file of that name anywhere, `scenarios/{name}.ts` exactly that file. |
| `ignore` | Names that pass without a file, such as the files a build writes. |
| `min` | The least number of names each place must hold. Default: 0. |
| `read` | As for `[terms]`: `comments` (default) or `all` for code files. |

An example lists the files that exist for it in `files`.

### `[files]`

Governs which files may exist. `include` is required.

```toml
include = ["**/*.md"]

[files]
allow = ["README.md", "PLAN.md"]
max_per_directory = 10
```

With `allow`, every included file not in it fails; `allow = []` bans them all. `max_per_directory` fails a directory with more included files than the limit.

### `[layers]`

Enforces the Dependency Rule: units form layers, and a unit may depend only on the layers below it. When a lower unit needs something from a higher one, the fix is to invert the dependency: the lower unit declares the interface it needs, and the higher one passes an implementation in.

kotana finds the units itself:

- Rust: workspace crates, through `cargo metadata`, including the crates of a workspace nested inside another one. Edges come from the manifests, so transitive bans see crates outside the workspace too.
- Rust modules: when `units` splits a crate by path, files in it depend on each other through module paths: `crate::`, `self::`, `super::` and child modules, in `use` lines and in code. Paths inside macro arguments are not seen.
- Swift: each `Sources/<Module>` directory. Edges come from `import` lines; test targets are not units.
- TypeScript and JavaScript: each `package.json` with a `name`. Edges come from its `dependencies` (and `devDependencies` with `dev_dependencies = "include"`), so a declared dependency counts before any file imports it, and from `import`, `export … from`, `import()` and `require()`; relative paths that reach into another unit count, and so do `compilerOptions.paths` aliases such as `@/*`, read from the nearest `tsconfig.json` and the local files it `extends`. An alias that points into `node_modules` names the package.
- `units` adds units by path, such as Xcode app targets or the layer directories of one target.
- With `type_references = "include"`, a Swift file also depends on every unit whose Swift files declare, at top level, a type it names. Directories in one Swift target never import each other, so this is how their layers are checked. A type declared in the file's own unit wins.

```toml
message = "Each package uses only the packages below it."

[layers]
order = [
  "Model",
  ["Storage", "Networking"],
  "Core",
  "App",
]
siblings = "forbidden"
unlisted = "error"
dev_dependencies = "ignore"
units = { App = "App/**" }

[layers.may_use]
"@acme/checkout" = ["@acme/cart"]
```

| Key | Meaning |
| --- | --- |
| `units` | Extra units by path glob. A glob that matches no files is reported. |
| `order` | Layers from the bottom up. A unit may depend only on units in earlier entries. A list is one layer. |
| `siblings` | `forbidden` (default) or `allowed`: whether units in the same layer may depend on each other. |
| `unlisted` | `error` (default) or `ignore`: whether a unit missing from `order` and `may_use` fails. Only a unit that depends on another unit or is used by one fails; one with no such edges, such as a crate that `units` splits completely, cannot break the order. |
| `dev_dependencies` | `ignore` (default) or `include` for Cargo dev-dependencies and `package.json` `devDependencies`. |
| `may_use` | Per unit, the only other units it may use. By default a unit may also use what those units may use; `may_use_reach = "direct"` turns that off. |
| `type_references` | `ignore` (default) or `include`: whether Swift type references count as dependencies, as above. |

A name in `order` or `may_use` that matches no unit is reported, so typos cannot hide a rule.

The rule's `include` picks the files whose dependencies are checked: source files for their imports, `Cargo.toml` and `package.json` for what they declare. Units are found everywhere but in `exclude`. So `include = ["packages/*/src/**"]` leaves out tests and manifests, and `include = ["**/package.json"]` checks only declared dependencies.

### `[forbid]`

Bans dependencies from units to any module, including libraries outside the repository. Each ban is its own rule with its own message, and finds units the same way as `[layers]`, with the same `units`, `type_references` and `dev_dependencies` keys, and the same use of `include`.

```toml
message = "The core stays free of UI frameworks; the app target owns the UI."

[forbid]
from = ["Core"]
to = ["UIKit", "AppKit"]
conditional_imports = "allowed"
```

```toml
message = "Domain code uses only zod and immutable, so it runs and is tested on plain Node."
include = ["packages/*/src/**", "packages/*/package.json"]

[forbid]
from = ["@acme/domain", "@acme/pricing"]
only = ["zod", "immutable", "@acme/*"]
```

| Key | Meaning |
| --- | --- |
| `from` | Globs of units the ban applies to. A `from` that matches no unit is reported. |
| `to` | Globs of modules they must not use, so `to = ["tokio*"]` bans a crate family. |
| `only` | Instead of `to`: globs of the only modules they may use; any other fails. A unit's own files are not modules to it, and a Node built-in is named without `node:`, so `node:fs` is `fs`. |
| `transitive` | `true` also catches indirect paths and prints the chain. Dev-dependencies, when included, are followed only from the unit itself, as Cargo builds only those. Not with `only`, as every library uses others. |
| `conditional_imports` | `forbidden` (default) or `allowed`: whether Swift imports inside an `#if` block count, for platform bridges such as `#if canImport(UIKit)`. |

### `[unique]`

An exported name is declared in one unit only. Two packages that both export `Total` or `parseOrder` make every import of it a guess, for a reader and for an agent searching by name. Units are found as for `[layers]`, with the same `units` key; exported means `export` in TypeScript and JavaScript (but not `export default`, whose importer picks the name), `pub` in Rust (but not `pub(crate)`) and `public` or `open` in Swift. Types, interfaces, protocols, traits, functions and top-level constants count. Each place the name is exported is a finding, listing the others.

```toml
message = "Give each exported name one home and import it from there."
exclude = ["**/*.test.ts", "**/tests/**"]

[unique]
allow = ["Props"]
```

| Key | Meaning |
| --- | --- |
| `allow` | Names that may be exported from several units, such as a framework's conventional `Props`. |
| `units` | Units by path, as in `[layers]`. |

### `[signals]`

Turns chosen `kotana map` signals into findings, so a file or type that grows past its limit fails `check` instead of waiting for someone to run `map`.

```toml
message = "Split the file by concern; an outline should answer where things are."
include = ["crates/**/src/**"]

[signals]
file_lines = 500
type_members = 40
```

| Key | Meaning |
| --- | --- |
| `file_lines` | Fails a source file with more lines than this. The finding is on line 1. |
| `type_members` | Fails a type with more members than this, counted across its extensions and `impl` blocks within one crate, Swift target or package. The finding is on the type's declaration. |

Set one or both. Every file and type over the limit fails, including those that were over it before the rule. `kotana-allow: <rule-id> <reason>` on line 1 exempts a file, and on or above the declaration exempts a type.

## Allowing a line

Allow a line only when the person who owns the code says the rule is wrong for it. Put a comment on the line or the line above. Above an item, it may also sit on top of the item's attributes, decorators and doc comments, as long as no blank line or other code comes between:

```rust
// kotana-allow: no-vague-names the generated bindings require this name
#[derive(Clone)]
/// Called back by the platform.
pub struct CallbackHandler;
```

A finding about a whole file, such as a file name in `[names]`, a path in `[files]`, a file that lacks a `[required]` match or one over a `[signals]` limit, is allowed by a comment on the file's line 1.

In Rust, Swift, TypeScript and JavaScript, kotana reads an allow only from a comment, never from a string. In other files, such as TOML, YAML or Markdown, it reads one from any text on the line, so write it in the file's own comment syntax.

The reason is required; an allow without one still fails. `kotana allows` lists every allow in the repository with its reason, as the record of each exception a person made, and `kotana rules` counts them for each rule. Review that list as the code changes, and delete an allow whose reason no longer holds.

`kotana map` reads one more id: `kotana-allow: one-implementation <reason>` on or above a trait, protocol or interface marks it as a deliberate seam. It is then listed under "acknowledged seams" with the reason instead of under signals.

## CI

`kotana check` needs only its binary and the repository's files, so any CI can run it: GitHub Actions on hosted or self-hosted runners, GitLab CI, Forgejo or Gitea Actions, Woodpecker, Buildkite, Jenkins, or a machine of your own. Keep the pinned version and the install in one script in the repository, such as `scripts/kotana.sh`:

```sh
#!/bin/sh
set -eu
version=v3.1.0
case "$(uname -sm)" in
    "Darwin arm64") target=aarch64-apple-darwin ;;
    "Linux x86_64") target=x86_64-unknown-linux-musl ;;
    "Linux aarch64" | "Linux arm64") target=aarch64-unknown-linux-musl ;;
    *) echo "kotana has no release build for $(uname -sm)" >&2; exit 2 ;;
esac
cache="${XDG_CACHE_HOME:-$HOME/.cache}/kotana"
binary="$cache/kotana-$version"
if [ ! -x "$binary" ]; then
    mkdir -p "$cache"
    unpacked=$(mktemp -d "$cache/unpack.XXXXXX")
    curl -fsSL "https://github.com/voe1999/kotana/releases/download/$version/kotana-$target.tar.gz" | tar -xz -C "$unpacked" kotana
    mv "$unpacked/kotana" "$binary"
    rmdir "$unpacked"
fi
exec "$binary" "$@"
```

The script passes its arguments to that version of kotana, and needs `sh`, `curl` and `tar`, no `sudo`. It downloads the binary once for each version: a hosted runner starts empty and downloads it in every job, and a self-hosted runner or your own machine keeps it. The CI job is then one command, on any system:

```sh
scripts/kotana.sh check
```

In GitHub Actions that is a `run:` step after the checkout. With `runs-on: ubuntu-latest` it uses the plan's minutes; with `runs-on: self-hosted` it runs on a machine you registered as a runner and uses none. A self-hosted runner runs whatever a workflow tells it to, so keep it to private repositories and to `push` events, away from pull requests from forks.

Call the same script from the commit hook and the agent hooks below, so one `version=` line pins what all of them enforce. A new release cannot then change the gate, and since a new version's built-in rules can find more, fix those findings in the change that raises the version. `kotana check` exits 1 on findings and 2 on a broken rule. It also fails when `.kotana/baseline.json`, from a version before 1.0, is still in the repository. `kotana map --since` needs the base revision in the clone, so check out with full history (`fetch-depth: 0` in GitHub Actions) to use it.

Make the job a required status check of the main branch, in the host's branch protection. That is the one gate nobody skips: the hooks below give the findings sooner, and each of them can be skipped.

## Hooks

Three hooks bring the findings forward, from the push to the commit, to the end of an agent's turn, to the edit itself. The first works for every agent and person; the other two are written for Claude Code, in `.claude/settings.json`:

```json
{
  "hooks": {
    "PostToolUse": [
      { "matcher": "Edit|Write", "hooks": [{ "type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/kotana-edit.sh" }] }
    ],
    "Stop": [
      { "hooks": [{ "type": "command", "command": "\"$CLAUDE_PROJECT_DIR\"/.claude/hooks/kotana-stop.sh" }] }
    ]
  }
}
```

- Before a commit, check the repository. Put the hook in a directory the repository tracks, such as `.githooks/pre-commit`, and turn it on in each clone with `git config core.hooksPath .githooks`. `git commit --no-verify` skips it.

  ```sh
  #!/bin/sh
  exec scripts/kotana.sh check
  ```

- Before an agent finishes, check the repository. In a Claude Code `Stop` hook, exit 2 keeps the agent working and hands it the findings. Claude Code ends the turn anyway after eight such refusals in a row with no tool call between them, and does not run the hook when the person interrupts.

  ```sh
  #!/bin/sh
  cd "$CLAUDE_PROJECT_DIR" && scripts/kotana.sh check 1>&2 || exit 2
  ```

- After an agent edits a file, check that file. In a Claude Code `PostToolUse` hook, exit 2 sends the findings back to the agent; the edit has already happened. The `case` line passes over files the agent writes outside the repository.

  ```sh
  #!/bin/sh
  file=$(jq -r '.tool_input.file_path // empty')
  case "$file" in "$CLAUDE_PROJECT_DIR"/*) ;; *) exit 0 ;; esac
  cd "$CLAUDE_PROJECT_DIR" && scripts/kotana.sh check "$file" 1>&2 || exit 2
  ```

Run the native linters at the same three points and in CI. Use `kotana map --since main` to review the names and signatures a change adds.
