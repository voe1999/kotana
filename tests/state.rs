mod fixture;

use fixture::*;

const STATE_RULES: &[&str] = &[
    "swift-views-hold-no-state",
    "swift-state-in-the-store",
    "swift-reducers-are-pure",
    "swift-layout-methods-have-no-effects",
    "swift-classes-hold-no-state",
    "swift-render-methods-have-no-effects",
    "swift-no-tasks",
    "swift-no-deferred-work",
    "swift-actors-are-effect-state",
    "swift-no-global-state",
    "swift-views-await-only-the-store",
    "swift-transient-values-are-listed",
    "ts-components-hold-no-state",
    "ts-state-lives-in-the-store",
    "ts-reducers-are-pure",
    "ts-redux-with-toolkit",
    "ts-no-effect-hooks",
    "ts-components-set-no-timers",
    "ts-store-updates-are-not-transitions",
    "ts-current-react-apis",
    "ts-react-compiler-memoizes",
    "ts-store-checks-stay-on",
    "ts-no-module-state",
    "ts-function-components",
    "ts-components-do-no-io",
    "ts-components-stay-in-react",
    "ts-selectors-return-stable-values",
    "ts-no-raw-html",
];

const PACKAGE: &str = r#"// swift-tools-version: 6.2
import PackageDescription

let package = Package(
  name: "App",
  platforms: [.iOS(.v26), .macOS(.v26)],
  dependencies: [.package(url: "https://github.com/voe1999/kotana", from: "2.0.0")],
  targets: [
    .executableTarget(
      name: "App",
      dependencies: [.product(name: "KotanaObservable", package: "kotana")],
      swiftSettings: [.treatAllWarnings(as: .error)]
    )
  ],
  swiftLanguageModes: [.v6]
)
"#;

const LOGIC: &str = r#"import KotanaObservable

@Mirrored
struct Note: Identifiable, Codable, Sendable {
  var id: Int
  var title: String
}

@Mirrored
struct AppState: Codable, Sendable {
  var query: String = ""
  @Nested var notes: Rows<Note> = Rows()
  var columns: Int = 1
}

enum Action: Sendable {
  case queryChanged(String)
  case loaded([Note])
  case resized(columns: Int)
  case refresh
}

enum Effect: Sendable, Equatable {
  case search(String)
}

typealias AppStore = Store<AppState, Action, Effect>

func reduce(_ state: inout AppState, _ action: Action) -> [Effect] {
  switch action {
  case .queryChanged(let query):
    state.query = query
    return [.search(query)]
  case .loaded(let notes):
    state.notes = Rows(notes)
    return []
  case .resized(let columns):
    state.columns = columns
    return []
  case .refresh:
    return [.search(state.query)]
  }
}

actor SearchCache: EffectState {
  var results: [String: [Note]] = [:]

  func notes(for query: String) -> [Note]? { results[query] }

  func keep(_ notes: [Note], for query: String) { results[query] = notes }
}

struct LiveEffects: Effects {
  let cache = SearchCache()

  func perform(_ effect: Effect, send: Send<Action>) async {
    switch effect {
    case .search(let query):
      let notes = await cache.notes(for: query) ?? [Note(id: 1, title: query)]
      await cache.keep(notes, for: query)
      await send(.loaded(notes))
    }
  }
}
"#;

const VIEWS: &str = r#"import KotanaObservable
import SwiftUI
import UIKit

@main struct NotesApp: App {
  let store = AppStore(AppState(), reduce: reduce, effects: LiveEffects())
  var body: some Scene { WindowGroup { Search().environment(store) } }
}

struct Search: View {
  @Environment(AppStore.self) private var store
  var body: some View {
    VStack {
      TextField("Search", text: store.binding(\.query, send: Action.queryChanged))
      List(store.state.notes.ids, id: \.self) { id in Text(store.state.notes[id: id]?.title ?? "") }
        .refreshable { await store.send(.refresh).finished }
    }
  }
}

final class SearchViewController: UIViewController {
  private let store: AppStore
  private let field = UITextField()

  init(store: AppStore) {
    self.store = store
    super.init(nibName: nil, bundle: nil)
  }

  @available(*, unavailable)
  required init?(coder: NSCoder) { fatalError("SearchViewController is built in code") }

  override func viewDidLoad() {
    super.viewDidLoad()
    field.addAction(UIAction { [store, field] _ in store.send(.queryChanged(field.text ?? "")) }, for: .editingChanged)
  }

  override func viewDidLayoutSubviews() {
    super.viewDidLayoutSubviews()
    store.send(.resized(columns: view.bounds.width > 600 ? 2 : 1))
  }

  override func updateProperties() {
    super.updateProperties()
    if field.text != store.state.query { field.text = store.state.query }
  }
}
"#;

const WEB_SLICE: &str = r#"import { createSlice, nanoid, type PayloadAction } from "@reduxjs/toolkit";

const notes = createSlice({
  name: "notes",
  initialState: { query: "", notes: [] as Note[] },
  reducers: {
    queryChanged(state, action: PayloadAction<string>) {
      state.query = action.payload;
    },
    added: {
      reducer(state, action: PayloadAction<Note>) {
        state.notes.push(action.payload);
      },
      prepare(title: string) {
        return { payload: { id: nanoid(), title, at: Date.now() } };
      },
    },
  },
});

export const { queryChanged, added } = notes.actions;
export const notesReducer = notes.reducer;
"#;

const WEB_VIEW: &str = r#"import { useDispatch, useSelector } from "react-redux";

export function Search() {
  const query = useSelector(selectQuery);
  const dispatch = useDispatch();
  return <input value={query} onChange={(event) => dispatch(queryChanged(event.target.value))} />;
}
"#;

const WEB_SLIDES: &str = r#"import { use, useDeferredValue, useRef, ViewTransition } from "react";
import { useDispatch, useSelector } from "react-redux";

export const store = configureStore({
  reducer: { notes: notesReducer },
  middleware: (getDefaultMiddleware) => getDefaultMiddleware().prepend(listener.middleware),
});

export function Slides() {
  const theme = use(ThemeContext);
  const slide = useDeferredValue(useSelector(selectSlide));
  const dispatch = useDispatch();
  const deck = useRef<HTMLDivElement>(null);
  return (
    <ThemeContext value={theme}>
      <title>{slide.title}</title>
      <div
        ref={(node) => {
          const observer = new ResizeObserver(() => dispatch(resized(node.clientWidth)));
          observer.observe(node);
          return () => observer.disconnect();
        }}
      >
        <ViewTransition key={slide.id} enter={slide.direction}>
          <Card slide={slide} onNext={() => dispatch(nextSlide())} />
        </ViewTransition>
      </div>
    </ThemeContext>
  );
}
"#;

const WEB_LEGACY: &str = r#"import { forwardRef, memo, startTransition, useContext, useEffect, useRef } from "react";

let lastSlide = 0;

export const store = configureStore({
  reducer: { notes: notesReducer },
  middleware: (getDefaultMiddleware) => getDefaultMiddleware({ serializableCheck: false }),
});

export const Slides = memo(forwardRef<HTMLDivElement>(function Slides(props, ref) {
  const theme = useContext(ThemeContext);
  const renders = useRef(0);
  useEffect(() => {
    document.title = theme.name;
  }, [theme]);
  return <div ref={ref} onClick={() => setTimeout(() => startTransition(() => dispatch(nextSlide())), 300)} />;
}));
"#;

const WEB_INBOX: &str = r#"import axios from "axios";

export class Inbox extends Component<Props> {
  render() {
    return null;
  }
}

export function Thread({ ref }: Props) {
  const { title, unread } = useSelector((state: RootState) => ({ title: state.thread.title, unread: state.thread.unread }));
  useImperativeHandle(ref, () => ({ focus: () => document.getElementById("reply")?.focus() }));
  return <article title={`${unread}`} dangerouslySetInnerHTML={{ __html: title }} />;
}
"#;

fn state_findings(outcome: &Outcome) -> Vec<String> {
    let mut found: Vec<String> = STATE_RULES
        .iter()
        .flat_map(|rule| outcome.findings_of(rule))
        .map(|line| line.split(": ").next().unwrap_or(line).to_string() + " " + rule_of(line))
        .collect();
    found.sort();
    found
}

fn rule_of(line: &str) -> &str {
    line.split('[')
        .nth(1)
        .and_then(|rest| rest.split(']').next())
        .unwrap_or("")
}

fn app(fixture: &Fixture) -> &Fixture {
    fixture
        .write("Package.swift", PACKAGE)
        .write("Sources/App/Logic.swift", LOGIC)
        .write("Sources/App/Views.swift", VIEWS)
        .write("web/package.json", WEB_PACKAGE)
        .write("web/src/notes.ts", WEB_SLICE)
        .write("web/src/Search.tsx", WEB_VIEW)
        .write("web/src/Slides.tsx", WEB_SLIDES)
}

const WEB_PACKAGE: &str = r#"{
  "name": "web",
  "dependencies": { "@reduxjs/toolkit": "2.17.0", "react": "19.3.1", "react-redux": "9.3.3" }
}
"#;

#[test]
fn an_app_whose_state_all_goes_through_one_store_passes_the_state_rules() {
    let fixture = Fixture::new();
    app(&fixture);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(state_findings(&outcome), Vec::<String>::new(), "{}", outcome.stdout);
}

#[test]
fn state_kept_outside_the_store_or_changed_outside_the_reducer_is_reported() {
    let fixture = Fixture::new();
    app(&fixture)
        .write(
            "Sources/App/Logic.swift",
            &LOGIC.replace(
                "state.notes = Rows(notes)",
                "state.notes = Rows(notes)\n    print(Date.now)",
            ),
        )
        .write(
            "Sources/App/Cache.swift",
            "import Foundation\n\nactor Cache {\n  var hits = 0\n}\n\nenum Shared {\n  @MainActor static var token = \"\"\n}\n\nlet queue = DispatchQueue(label: \"cache\")\n\nfunc warm() {\n  queue.async { print(1) }\n}\n",
        )
        .write(
            "Sources/App/Session.swift",
            "import Observation\n\n@Observable final class Session {\n  var token = \"\"\n}\n",
        )
        .write(
            "Sources/App/Views.swift",
            &VIEWS
                .replace(
                    "  @Environment(AppStore.self) private var store\n",
                    "  @Environment(AppStore.self) private var store\n  @State private var isEditing = false\n",
                )
                .replace(
                    "  private let field = UITextField()\n",
                    "  private let field = UITextField()\n  private var rows: [Note] = []\n  private lazy var taps = 0\n",
                )
                .replace(
                    ".refreshable { await store.send(.refresh).finished }",
                    ".refreshable { await client.reload() }",
                )
                .replace(
                    "    super.viewDidLoad()\n",
                    "    super.viewDidLoad()\n    Task { await store.send(.refresh).finished }\n",
                )
                .replace(
                    "    super.updateProperties()\n",
                    "    super.updateProperties()\n    store.send(.queryChanged(\"\"))\n",
                )
                .replace(
                    "    store.send(.resized(columns: view.bounds.width > 600 ? 2 : 1))\n",
                    "    DispatchQueue.main.async { self.view.setNeedsLayout() }\n",
                ),
        )
        .write(
            "web/src/notes.ts",
            &WEB_SLICE.replace(
                "state.query = action.payload;",
                "state.query = action.payload.trim();\n      localStorage.setItem(\"query\", state.query);",
            ),
        )
        .write(
            "web/src/Search.tsx",
            &WEB_VIEW.replace(
                "  const dispatch = useDispatch();\n",
                "  const dispatch = useDispatch();\n  const [open, setOpen] = useState(false);\n",
            ),
        )
        .write(
            "web/src/search.ts",
            "import { useQuery } from \"@tanstack/react-query\";\n",
        )
        .write(
            "web/src/legacy.ts",
            "export function legacyReducer(state: State, action: Action): State {\n  return state;\n}\n",
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        state_findings(&outcome),
        [
            "Sources/App/Cache.swift:14 swift-no-deferred-work",
            "Sources/App/Cache.swift:3 swift-actors-are-effect-state",
            "Sources/App/Cache.swift:8 swift-no-global-state",
            "Sources/App/Logic.swift:36 swift-reducers-are-pure",
            "Sources/App/Session.swift:3 swift-state-in-the-store",
            "Sources/App/Session.swift:4 swift-classes-hold-no-state",
            "Sources/App/Views.swift:12 swift-views-hold-no-state",
            "Sources/App/Views.swift:17 swift-views-await-only-the-store",
            "Sources/App/Views.swift:25 swift-classes-hold-no-state",
            "Sources/App/Views.swift:26 swift-classes-hold-no-state",
            "Sources/App/Views.swift:38 swift-no-tasks",
            "Sources/App/Views.swift:44 swift-layout-methods-have-no-effects",
            "Sources/App/Views.swift:49 swift-render-methods-have-no-effects",
            "web/src/Search.tsx:6 ts-components-hold-no-state",
            "web/src/legacy.ts:1 ts-redux-with-toolkit",
            "web/src/notes.ts:9 ts-reducers-are-pure",
            "web/src/search.ts:1 ts-state-lives-in-the-store",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn react_escape_hatches_around_the_store_are_reported() {
    let fixture = Fixture::new();
    app(&fixture)
        .write("web/src/Slides.tsx", WEB_LEGACY)
        .write("web/src/Inbox.tsx", WEB_INBOX);
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(
        state_findings(&outcome),
        [
            "web/src/Inbox.tsx:1 ts-components-do-no-io",
            "web/src/Inbox.tsx:10 ts-selectors-return-stable-values",
            "web/src/Inbox.tsx:11 ts-components-hold-no-state",
            "web/src/Inbox.tsx:11 ts-components-stay-in-react",
            "web/src/Inbox.tsx:12 ts-no-raw-html",
            "web/src/Inbox.tsx:3 ts-function-components",
            "web/src/Slides.tsx:10 ts-current-react-apis",
            "web/src/Slides.tsx:10 ts-react-compiler-memoizes",
            "web/src/Slides.tsx:11 ts-current-react-apis",
            "web/src/Slides.tsx:12 ts-components-hold-no-state",
            "web/src/Slides.tsx:13 ts-no-effect-hooks",
            "web/src/Slides.tsx:16 ts-components-set-no-timers",
            "web/src/Slides.tsx:16 ts-store-updates-are-not-transitions",
            "web/src/Slides.tsx:3 ts-no-module-state",
            "web/src/Slides.tsx:7 ts-store-checks-stay-on",
        ],
        "{}",
        outcome.stdout
    );
}

#[test]
fn the_swift_state_rules_wait_for_os_26() {
    let fixture = Fixture::new();
    app(&fixture)
        .write(
            "Package.swift",
            &PACKAGE.replace(".iOS(.v26), .macOS(.v26)", ".iOS(.v18), .macOS(.v15)"),
        )
        .write(
            "Sources/App/Views.swift",
            &VIEWS
                .replace(
                    "  @Environment(AppStore.self) private var store\n",
                    "  @Environment(AppStore.self) private var store\n  @State private var isEditing = false\n",
                )
                .replace(
                    "  private let field = UITextField()\n",
                    "  private let field = UITextField()\n  private var rows: [Note] = []\n",
                ),
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(state_findings(&outcome), Vec::<String>::new(), "{}", outcome.stdout);
    let note = outcome
        .stderr
        .lines()
        .find(|line| line.starts_with("not applied: "))
        .unwrap_or_default();
    assert!(
        note.starts_with("not applied: `.` declares iOS 18.0, macOS 15.0, so 2 file(s) there are not checked by "),
        "{}",
        outcome.stderr
    );
    assert!(
        note.contains("swift-classes-hold-no-state") && note.contains("swift-views-hold-no-state"),
        "{note}"
    );
    let scoped = fixture.kotana(&["check", "Sources/App/Views.swift"]);
    assert!(!scoped.stderr.contains("not applied"), "{}", scoped.stderr);
}
