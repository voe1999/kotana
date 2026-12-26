## Conventions: kotana

This repository's conventions are checks. kotana's built-in rules apply to every repository, `.kotana/rules/` holds one rule per correction a person has made here, and `kotana check` fails when the mistake comes back. Every finding fails; there is no baseline. The judgment calls no check can make are in `kotana preset taste.md`, and for concurrent Swift in `kotana preset swift/concurrency.md`; read them before writing code here.

### Before writing code

- Run `kotana map <directory>` on the code you are about to change. It prints every type and signature with its line, so read it to find where a thing lives and what already exists before searching or writing a helper.
- Its signals list what to fix rather than copy: oversized files and types, function bodies or helpers written twice, parameters that always travel together, and a string format spelled out in several files. Reuse the existing owner instead of adding another copy.

### Before finishing

- Run `kotana check`. Exit 0 is clean, 1 means findings, 2 means a broken rule.
- Each finding names its rule and the fix. Change the code to follow the message.
- Never add a `kotana-allow` on your own. If you think a rule is wrong for a line, ask the person; only when they say so, put `kotana-allow: <rule-id> <reason>` in a comment on that line or above it (above its attributes and doc comment is fine), with their reason. `kotana allows` lists every allow and every file left unchecked for a generated marker, and the person reviews it.
- Never narrow a rule's `include`, widen its `exclude`, loosen its pattern or delete it to silence a finding, never mark code `linguist-vendored` or `linguist-generated` in `.gitattributes` or add a generated marker unless a tool generated it. The built-in rules cannot be changed; if one is wrong in general, tell the person.
- Run the native linters too; `kotana rules` lists what they and kotana enforce.
- To review a branch, run `kotana map --since main`: it lists only the declarations added and removed.

### When a person corrects how code is written

Make the correction a check, so the next agent cannot repeat it:

1. If clippy, SwiftLint, ESLint or the Effect language service can express it, add it to their config with the fix in the message.
2. Otherwise write `.kotana/rules/<rule-id>.toml`: a `message` that says the fix, one check table (`[names]`, `[comments]`, `[docs]`, `[pattern]`, `[required]`, `[terms]`, `[exists]`, `[files]`, `[layers]`, `[forbid]`, `[unique]` or `[signals]`), and an `[[example]]` with `bad` code it must catch and `good` code it must pass. `kotana tree <file>` prints the syntax tree for writing `syntax` patterns.
3. Run `kotana check`. A rule whose examples fail is reported as broken; fix the rule, or the existing code it finds.

A correction that no snippet can show goes in `taste.md` as one line.
