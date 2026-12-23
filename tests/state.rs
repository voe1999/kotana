mod fixture;

use fixture::*;

const STATE_RULES: &[&str] = &[
    "swift-views-hold-no-state",
    "swift-store-exposes-state-and-send",
    "swift-store-changes-state-in-reduce",
    "swift-reducers-are-pure",
    "swift-layout-methods-have-no-effects",
    "swift-uikit-views-hold-no-state",
    "swift-render-methods-have-no-effects",
    "ts-components-hold-no-state",
    "ts-state-lives-in-the-store",
    "ts-reducers-are-pure",
    "ts-redux-with-toolkit",
];

const PACKAGE: &str = "// swift-tools-version: 6.2\nlet package = Package(name: \"App\", platforms: [.iOS(.v26), .macOS(.v26)], swiftSettings: [.treatAllWarnings(as: .error)])\n";

const LOGIC: &str = r#"struct AppState: Equatable, Sendable {
  var query = ""
  var notes: [Note] = []
  var width = 0.0
}

enum Action: Sendable {
  case queryChanged(String)
  case loaded([Note])
  case resized(Double)
}

enum Effect: Sendable, Equatable {
  case search(String)
}

func reduce(_ state: inout AppState, _ action: Action) -> [Effect] {
  switch action {
  case .queryChanged(let query):
    state.query = query
    return [.search(query)]
  case .loaded(let notes):
    state.notes = notes
    return []
  case .resized(let width):
    state.width = width
    return []
  }
}
"#;

const STORE: &str = r#"@MainActor @Observable final class Store {
  private(set) var state: AppState
  private let run: @Sendable (Effect) async -> Action?

  init(state: AppState, run: @escaping @Sendable (Effect) async -> Action?) {
    self.state = state
    self.run = run
  }

  func send(_ action: Action) {
    var next = state
    let effects = reduce(&next, action)
    state = next
    let run = self.run
    for effect in effects {
      perform(effect, with: run)
    }
  }

  private func perform(_ effect: Effect, with run: @escaping @Sendable (Effect) async -> Action?) {
    Task { if let action = await run(effect) { send(action) } }
  }
}
"#;

const VIEWS: &str = r#"@main struct NotesApp: App {
  let store = Store(state: AppState(), run: Effects.live)
  var body: some Scene { WindowGroup { Search().environment(store) } }
}

struct Search: View {
  @Environment(Store.self) private var store
  var body: some View {
    TextField("Search", text: Binding(get: { store.state.query }, set: { store.send(.queryChanged($0)) }))
  }
}

final class SearchViewController: UIViewController {
  private let store: Store
  private let field = UITextField()

  init(store: Store) {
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
    store.send(.resized(view.bounds.width))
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
        .write("Sources/App/Store.swift", STORE)
        .write("Sources/App/Views.swift", VIEWS)
        .write("web/src/notes.ts", WEB_SLICE)
        .write("web/src/Search.tsx", WEB_VIEW)
}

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
            &LOGIC.replace("state.notes = notes", "state.notes = notes\n    print(Date.now)"),
        )
        .write(
            "Sources/App/Store.swift",
            &STORE
                .replace("  private let run:", "  var isBusy = false\n  private let run:")
                .replace(
                    "    let effects = reduce(&next, action)",
                    "    state.query = \"\"\n    let effects = reduce(&next, action)",
                ),
        )
        .write(
            "Sources/App/Views.swift",
            &VIEWS
                .replace(
                    "  @Environment(Store.self) private var store\n",
                    "  @Environment(Store.self) private var store\n  @State private var isEditing = false\n",
                )
                .replace(
                    "  private let field = UITextField()\n",
                    "  private let field = UITextField()\n  private var rows: [Note] = []\n",
                )
                .replace(
                    "    super.updateProperties()\n",
                    "    super.updateProperties()\n    store.send(.queryChanged(\"\"))\n",
                )
                .replace(
                    "    store.send(.resized(view.bounds.width))\n",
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
            "Sources/App/Logic.swift:24 swift-reducers-are-pure",
            "Sources/App/Store.swift:13 swift-store-changes-state-in-reduce",
            "Sources/App/Store.swift:3 swift-store-exposes-state-and-send",
            "Sources/App/Views.swift:17 swift-uikit-views-hold-no-state",
            "Sources/App/Views.swift:34 swift-layout-methods-have-no-effects",
            "Sources/App/Views.swift:39 swift-render-methods-have-no-effects",
            "Sources/App/Views.swift:8 swift-views-hold-no-state",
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
fn the_view_state_rules_wait_for_a_deployment_target_with_observation() {
    let fixture = Fixture::new();
    app(&fixture)
        .write(
            "Package.swift",
            &PACKAGE.replace(".iOS(.v26), .macOS(.v26)", ".iOS(.v16)"),
        )
        .write(
            "Sources/App/Views.swift",
            &VIEWS
                .replace(
                    "  @Environment(Store.self) private var store\n",
                    "  @Environment(Store.self) private var store\n  @State private var isEditing = false\n",
                )
                .replace(
                    "  private let field = UITextField()\n",
                    "  private let field = UITextField()\n  private var rows: [Note] = []\n",
                ),
        );
    let outcome = fixture.kotana(&["check"]);
    assert_eq!(state_findings(&outcome), Vec::<String>::new(), "{}", outcome.stdout);
}
