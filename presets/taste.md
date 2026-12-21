# Taste

These are the judgment calls no linter can make. The mechanical rules live in the files next to this one. When a call here is made the same way twice, turn it into a rule there.

## Simplicity

- Choose the simplest implementation that fully meets current requirements. No speculative abstractions, configuration or indirection.
- Add a mechanism only when a real caller needs it.
- Make architectural decisions for the long term. Reject stopgaps meant to be replaced later.
- A library with little use and few maintainers is not better than our own small code.

## Naming

- Name things for clarity at the point of use: verb, direct object, prepositional qualifier (`send_invoice_to_customer`, `retry_upload_after_delay`).
- A concrete type names its mechanism; an interface names a role.
- One word per concept, one root per family. Use the canonical domain term, and when a term is retired, ban the old word in a rule.
- If a name would fit two things in the codebase, it is the wrong name.
- Write words in full. No invented abbreviations or compound labels.

## Types

- Domain values get their own types (`CustomerId`, `Milliseconds`), not bare primitives.
- A choice gets an enum, not a Bool or several Bools. Make illegal states unrepresentable.
- A protocol or trait names a role and has at least two implementations. Do not wrap a single implementation, a value object or a facade in one.
- Give everything the smallest visibility that works.

## Architecture

- Dependencies flow downward. The core is pure: no I/O, no UI framework, no async runtime; time and the outside world come in as parameters.
- A generic layer knows nothing about any particular product or upstream library.
- Each thing has one owner. A second copy of an owned concern is a bug.
- Validate at the boundary and trust the types inside.
- Rules return the next state; the shell performs effects.
- Release builds contain no test support code.

## Errors

- Fail closed. Never skip, swallow or downgrade an error, and never turn a failure into a default value or an empty result.
- Failures the caller can recover from are part of the return type. Exceptions and panics are for bugs and broken invariants.

## Tests

- Write the test that goes red first. After the fix, revert it once to see the test fail, then restore it.
- Name a test for the behaviour it checks.
- An assertion that cannot fail ("not empty", "on the left") does not count.
- Never change an expected number to fit the result.
- Tests are offline and deterministic: injected time, seeded randomness, fixtures instead of the network.

## Comments and documents

- Comments state present facts, never history. Long background belongs in a document, with one short pointer in code.
- A spec or plan is the contract. When code and the spec disagree, stop and fix the disagreement first.
- Say each thing once. Do not keep process logs, run results or ticket numbers in the repository.

## Working

- When one place has a problem, check every place with the same kind of problem.
- Do not claim compatibility or a fix that has not been verified.
- Commit only when asked.
