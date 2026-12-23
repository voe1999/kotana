import KotanaObservableMacros
import SwiftSyntaxMacroExpansion
import SwiftSyntaxMacrosGenericTestSupport
import Testing

private let macros: [String: MacroSpec] = [
    "Mirrored": MacroSpec(type: MirroredMacro.self, conformances: ["Mirrored"]),
    "Nested": MacroSpec(type: NestedMacro.self),
]

// kotana-allow: swift-state-in-the-store the expected expansion holds the attribute the macro writes
private let observableAttribute = "@Observable"

private func expect(_ source: String, toExpandTo expanded: String, diagnostics: [DiagnosticSpec] = []) {
    assertMacroExpansion(
        source,
        expandedSource: expanded,
        diagnostics: diagnostics,
        macroSpecs: macros,
        failureHandler: { failure in
            Issue.record(Comment(rawValue: failure.message))
        }
    )
}

@Test
func mirroredWritesAMirrorWithOnePropertyPerField() {
    expect(
        """
        @Mirrored
        public struct Library {
            var query: String = ""
            @Nested var profile: Profile
            @Nested var selected: Note?
            var count: Int { 0 }
            static var shared: Int = 0
        }
        """,
        toExpandTo: """
            public struct Library {
                var query: String = ""
                var profile: Profile
                var selected: Note?
                var count: Int { 0 }
                static var shared: Int = 0

                @MainActor \(observableAttribute) public final class Mirror {
                    public private(set) var query: String
                    public let profile: Profile.Mirror
                    public private(set) var selected: Note.Mirror?

                    init(_ value: Library) {
                        self.query = KotanaObservable._mirroredLeaf(value.query)
                        self.profile = Profile.makeMirror(value.profile)
                        self.selected = value.selected.map {
                            Note.makeMirror($0)
                        }
                    }

                    func update(from old: Library, to new: Library) {
                        if old.query != new.query {
                            self.query = KotanaObservable._mirroredLeaf(new.query)
                        }
                        Profile.update(self.profile, from: old.profile, to: new.profile)
                        switch (old.selected, new.selected, self.selected) {
                        case (.some(let before), .some(let after), .some(let mirror)):
                            Note.update(mirror, from: before, to: after)
                        case (.none, .none, _):
                            break
                        default:
                            self.selected = new.selected.map {
                                Note.makeMirror($0)
                            }
                        }
                    }
                }

                @MainActor public static func makeMirror(_ value: Library) -> Mirror {
                    Mirror(value)
                }

                @MainActor public static func update(_ mirror: Mirror, from old: Library, to new: Library) {
                    mirror.update(from: old, to: new)
                }
            }

            extension Library: KotanaObservable.Mirrored {
            }
            """
    )
}

@Test
func mirroredNeedsAStructWithATypeOnEveryField() {
    expect(
        """
        @Mirrored
        struct Library {
            var query = ""
            var a, b: Int
        }
        """,
        toExpandTo: """
            struct Library {
                var query = ""
                var a, b: Int
            }

            extension Library: KotanaObservable.Mirrored {
            }
            """,
        diagnostics: [
            DiagnosticSpec(
                message: "write the type of `query`, such as `var query: String = \"\"`; @Mirrored declares the mirror's property with it",
                line: 3,
                column: 9
            ),
            DiagnosticSpec(
                message: "@Mirrored reads one field per declaration; declare each field on its own line",
                line: 4,
                column: 5
            ),
        ]
    )
    expect(
        "@Mirrored\nfinal class Library {}",
        toExpandTo: "final class Library {}",
        diagnostics: [DiagnosticSpec(message: "@Mirrored mirrors a struct; keep state in structs and enums", line: 1, column: 1)]
    )
}
