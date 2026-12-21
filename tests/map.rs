mod fixture;

use fixture::*;

#[test]
fn map_outlines_typescript_and_effect_declarations() {
    let fixture = Fixture::new();
    fixture.write(
        "src/users.ts",
        r#"/** The account a person signs in with. */
export type Id = /** opaque */ string;
export type Account = {
  /** Stable across renames. */
  readonly id: string;
  readonly name: string;
};

export class UserNotFound extends Schema.TaggedError<UserNotFound>()("UserNotFound", {
  id: Schema.String,
}) {}

export class Users extends Context.Service<Users, {
  /** Looks one up. */
  find(id: string): Effect.Effect<Account, UserNotFound>;
}>()("app/Users") {
  static readonly layer = Layer.effect(Users, Effect.gen(function* () {
    return Users.of({ find });
  }));
}

export const find = Effect.fn("find")(function* (id: string) {
  return yield* new UserNotFound({ id });
});

export const program = Effect.gen(function* () {
  yield* find("a");
});

const LIMITS = {
  page: 50,
};
"#,
    );
    let outcome = fixture.kotana(&["map"]);
    assert_eq!(
        outcome.stdout,
        "src/users.ts  (32 lines)
  export type Id = string  :2
  export type Account  :3
    readonly id: string  :5
    readonly name: string  :6
  export class UserNotFound extends Schema.TaggedError<UserNotFound>()(\"UserNotFound\", {…})  :9
    id: Schema.String  :10
  export class Users extends Context.Service<Users, {…}>()(\"app/Users\")  :13
    find(id: string): Effect.Effect<Account, UserNotFound>  :15
    static readonly layer  :17
  export const find = Effect.fn(\"find\")(function* (id: string)  :22
  export const program = Effect.gen(function* ()  :26
  const LIMITS …  :30
",
        "{}",
        outcome.stderr
    );
}

#[test]
fn map_groups_copied_bodies_by_the_files_that_share_them() {
    let fixture = Fixture::new();
    let kit = "export const Badge = (props: Props) => {\n  const a = 1;\n  const b = 2;\n  const c = 3;\n  return a + b + c;\n};\nexport function Card(props: Props) {\n  const a = 1;\n  const b = 2;\n  const c = 3;\n  return a * b * c;\n}\nexport const program = Effect.gen(function* () {\n  const a = 1;\n  const b = 2;\n  yield* save(a, b);\n});\nexport const handlers = {\n  save: (input: Input) => {\n    const a = 1;\n    const b = 2;\n    return input;\n  },\n};\n";
    fixture.write("web/ui/kit.tsx", kit).write("app/ui/kit.tsx", kit);
    let outcome = fixture.kotana(&["map"]);
    let signals = outcome.stdout.split("\nsignals\n").nth(1).unwrap_or_default();
    assert_eq!(
        signals, "  2 same bodies in app/ui/kit.tsx, web/ui/kit.tsx: `Badge` (:1, :1), `Card` (:7, :7)\n",
        "{}",
        outcome.stdout
    );
}

#[test]
fn map_outlines_declarations_and_flags_a_contract_with_one_implementation() {
    let fixture = Fixture::new();
    fixture
        .write("src/store.ts", "export interface Repo { load(id: string): Promise<string>; }\nexport class SqlRepo implements Repo {\n  async load(id: string): Promise<string> { return id; }\n}\n")
        .write("Sources/App/Clock.swift", "protocol Clock { var now: Date { get } }\nstruct SystemClock: Clock { var now: Date { Date() } }\nstruct FixedClock: Clock { let now: Date }\n");
    let outcome = fixture.kotana(&["map"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("  export interface Repo  :1"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .contains("    async load(id: string): Promise<string>  :3"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome.stdout.contains("`Repo` has one implementation (`SqlRepo`)"),
        "{}",
        outcome.stdout
    );
    assert!(
        !outcome.stdout.contains("`Clock` has one implementation"),
        "{}",
        outcome.stdout
    );
}

#[test]
fn map_signals_copied_bodies_parameter_clumps_and_pass_throughs() {
    let fixture = Fixture::new();
    let total = "    let mut total = 0;\n    for item in items {\n        total += item;\n    }\n    total\n}\n";
    fixture
        .write("src/sum.rs", &format!("fn sum_a(items: &[u32]) -> u32 {{\n{total}fn sum_b(items: &[u32]) -> u32 {{\n{total}fn sum_short(items: &[u32]) -> u32 {{ items.iter().sum() }}\nfn sum_other(items: &[u32]) -> u32 {{ items.iter().sum() }}\n"))
        .write("src/remote.rs", "fn connect(host: &str, port: u16, user: &str) {}\nfn ping(port: u16, user: &str, host: &str, count: u32) {}\nfn copy(user: &str, host: &str, port: u16) {}\nimpl A { fn send(host: &str, port: u16, user: &str) {} }\nimpl B { fn send(host: &str, port: u16, user: &str) {} }\n")
        .write("src/draw.rs", "impl A { fn draw(a: u8, b: u8, c: u8) {} }\nimpl B { fn draw(a: u8, b: u8, c: u8) {} }\nimpl C { fn draw(a: u8, b: u8, c: u8) {} }\n")
        .write("Sources/App/Store.swift", "struct Cached {\n    func load(id: Id, in mode: Mode) async throws -> X {\n        try await store.load(id: id, in: mode)\n    }\n    func save(id: Id) throws {\n        try store.save(id: id, at: now)\n    }\n}\n")
        .write("web/store.ts", "class Cached {\n  async load(id: string): Promise<string> {\n    return this.store.load(id);\n  }\n  size(): number { return this.store.size(); }\n}\n");
    let outcome = fixture.kotana(&["map"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let signals = outcome.stdout.split("\nsignals\n").nth(1).unwrap_or_default();
    assert!(
        signals.contains("same 7-line body: `sum_a` (src/sum.rs:1), `sum_b` (src/sum.rs:8)"),
        "{signals}"
    );
    assert!(!signals.contains("`sum_short`"), "{signals}");
    assert!(
        signals.contains("`host: &str`, `port: u16`, `user: &str` travel together through 5 signatures: `connect` (src/remote.rs:1), `ping` (src/remote.rs:2), `copy` (src/remote.rs:3), `send` (src/remote.rs:4), `send` (src/remote.rs:5)"),
        "{signals}"
    );
    assert!(
        signals.contains("`load` (Sources/App/Store.swift:2): only passes its parameters on to `store.load`"),
        "{signals}"
    );
    assert!(
        signals.contains("`load` (web/store.ts:2): only passes its parameters on to `this.store.load`"),
        "{signals}"
    );
    assert!(!signals.contains("`a: u8`"), "{signals}");
    assert!(!signals.contains("`save`") && !signals.contains("`size`"), "{signals}");
}

#[test]
fn map_signals_a_string_format_spelled_out_in_three_files() {
    let fixture = Fixture::new();
    fixture
        .write("Sources/App/Link.swift", "let a = URL(string: \"notes://note/\\(id)?block=\\(block)\")\nlet plain = \"a plain label text\"\n")
        .write("web/mention.ts", "export const b = 'notes://note/' + id;\nexport const plain = 'a plain label text';\nexport const web = `https://${host}`;\n")
        .write("src/markdown.rs", "fn c(id: u32) -> String { format!(\"notes://note/{id}\") }\nconst PLAIN: &str = \"a plain label text\";\nfn w(host: &str) -> String { format!(\"https://{host}\") }\n")
        .write("web/route.ts", "export const w = `https://${other}`;\n")
        .write("Tests/AppTests/LinkTests.swift", "let d = \"notes://note/\\(id)\"\n")
        .write("src/lib.rs", "#[cfg(test)]\nmod tests {\n    const E: &str = \"notes://note/\";\n}\n");
    let outcome = fixture.kotana(&["map"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let signals = outcome.stdout.split("\nsignals\n").nth(1).unwrap_or_default();
    assert!(
        signals.contains(
            "\"notes://note/\" is spelled out in 3 files: Sources/App/Link.swift:1, src/markdown.rs:1, web/mention.ts:1"
        ),
        "{signals}"
    );
    assert!(
        !signals.contains("plain label") && !signals.contains("\"https://\""),
        "{signals}"
    );
}

#[test]
fn map_since_shows_only_added_and_removed_declarations() {
    let fixture = Fixture::new();
    fixture.write(
        "src/lib.rs",
        "pub struct Session;\nimpl Session {\n    pub fn open(&self) {}\n}\n",
    );
    fixture.git(&["init", "-q"]);
    fixture.git(&["add", "."]);
    fixture.git(&["commit", "-q", "-m", "start"]);
    fixture.write(
        "src/lib.rs",
        "pub struct Session;\nimpl Session {\n    pub fn open_in_class(&self, class: u8) {}\n}\n",
    );
    let outcome = fixture.kotana(&["map", "--since", "HEAD"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    assert!(
        outcome.stdout.contains("  - impl Session / pub fn open(&self)"),
        "{}",
        outcome.stdout
    );
    assert!(
        outcome
            .stdout
            .contains("  + impl Session / pub fn open_in_class(&self, class: u8)"),
        "{}",
        outcome.stdout
    );
    assert!(!outcome.stdout.contains("pub struct Session"), "{}", outcome.stdout);
}

#[test]
fn map_since_pairs_a_renamed_file_with_its_old_path() {
    let fixture = Fixture::new();
    fixture.write("old/lib.rs", "pub struct Gate;\npub fn run_gate() {}\n");
    fixture.git(&["init", "-q"]);
    fixture.git(&["add", "."]);
    fixture.git(&["commit", "-q", "-m", "start"]);
    fixture.git(&["mv", "old", "new"]);
    fixture.write(
        "new/lib.rs",
        "pub struct Gate;\npub fn run_gate() {}\npub fn stop_gate() {}\n",
    );
    let outcome = fixture.kotana(&["map", "--since", "HEAD"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    assert_eq!(
        outcome.stdout, "new/lib.rs (renamed from old/lib.rs)\n  + pub fn stop_gate()\n",
        "{}",
        outcome.stderr
    );
    assert!(
        outcome
            .stderr
            .contains("1 added, 0 removed across 1 file(s) since HEAD, 1 renamed"),
        "{}",
        outcome.stderr
    );
}

#[test]
fn map_signals_a_private_function_defined_again_in_another_file() {
    let fixture = Fixture::new();
    let milliseconds = "fn milliseconds(duration: Duration) -> f64 {\n    duration.as_secs_f64() * 1e3\n}\n";
    fixture
        .write(
            "gates/src/lib.rs",
            "pub(crate) fn milliseconds(duration: Duration) -> f64 {\n    duration.as_secs_f64() * 1000.0\n}\n",
        )
        .write("gates/src/report.rs", milliseconds)
        .write("gates/src/accuracy.rs", milliseconds)
        .write("gates/src/tests/timing.rs", milliseconds)
        .write("other/src/lib.rs", milliseconds)
        .write("gates/src/bin/one.rs", "fn main() {}\n")
        .write("gates/src/bin/two.rs", "fn main() {}\n")
        .write("gates/src/build.rs", "pub fn run() {}\n")
        .write(
            "gates/src/test.rs",
            "pub fn run() {}\nstruct Door;\nimpl Door {\n    fn lock(&self) {}\n}\n",
        )
        .write(
            "gates/src/gate.rs",
            "struct Gate;\nimpl Gate {\n    fn lock(&self) {}\n}\n",
        )
        .write(
            "Sources/App/A.swift",
            "private func clamp(_ value: Int) -> Int { value }\n",
        )
        .write(
            "Sources/App/B.swift",
            "func clamp(_ value: Double) -> Double { value }\n",
        )
        .write("web/a.ts", "export function GET() {}\n")
        .write("web/b.ts", "export function GET() {}\n");
    let outcome = fixture.kotana(&["map"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let signals = outcome.stdout.split("\nsignals\n").nth(1).unwrap_or_default();
    assert!(
        signals.contains(
            "`milliseconds` is defined in 3 files: gates/src/accuracy.rs:1, gates/src/lib.rs:1, gates/src/report.rs:1\n"
        ),
        "{signals}"
    );
    assert!(
        signals.contains("`clamp` is defined in 2 files: Sources/App/A.swift:1, Sources/App/B.swift:1"),
        "{signals}"
    );
    for quiet in ["`main`", "`run`", "`GET`", "`lock`", "other/src"] {
        assert!(!signals.contains(quiet), "{signals}");
    }
}

#[test]
fn map_lists_an_acknowledged_seam_apart_from_signals() {
    let fixture = Fixture::new();
    fixture.write(
        "src/lib.rs",
        "// kotana-allow: one-implementation host applications implement this seam\npub trait Tokenizer {\n    fn parse(&self);\n}\npub struct Words;\nimpl Tokenizer for Words {\n    fn parse(&self) {}\n}\n// kotana-allow: one-implementation\npub trait Clock {}\npub struct SystemClock;\nimpl Clock for SystemClock {}\n",
    );
    let outcome = fixture.kotana(&["map"]);
    assert_eq!(outcome.code, 0, "{}", outcome.stderr);
    let (signals, seams) = outcome
        .stdout
        .split_once("acknowledged seams")
        .expect("an acknowledged seams section");
    assert!(
        seams.contains(
            "src/lib.rs: `Tokenizer` has one implementation (`Words`): host applications implement this seam"
        ),
        "{}",
        outcome.stdout
    );
    assert!(!signals.contains("`Tokenizer`"), "{}", outcome.stdout);
    assert!(
        signals.contains(
            "`Clock` has one implementation (`SystemClock`); `kotana-allow: one-implementation` needs a reason"
        ),
        "{}",
        outcome.stdout
    );
}
