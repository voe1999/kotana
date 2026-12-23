import SwiftCompilerPlugin
import SwiftDiagnostics
import SwiftSyntax
import SwiftSyntaxMacros

@main
struct KotanaObservablePlugin: CompilerPlugin {
    let providingMacros: [Macro.Type] = [MirroredMacro.self, NestedMacro.self]
}

public struct NestedMacro: PeerMacro {
    public static func expansion(
        of node: AttributeSyntax,
        providingPeersOf declaration: some DeclSyntaxProtocol,
        in context: some MacroExpansionContext
    ) throws -> [DeclSyntax] {
        []
    }
}

public struct MirroredMacro: MemberMacro, ExtensionMacro {
    public static func expansion(
        of node: AttributeSyntax,
        attachedTo declaration: some DeclGroupSyntax,
        providingExtensionsOf type: some TypeSyntaxProtocol,
        conformingTo protocols: [TypeSyntax],
        in context: some MacroExpansionContext
    ) throws -> [ExtensionDeclSyntax] {
        guard declaration.is(StructDeclSyntax.self), !protocols.isEmpty else {
            return []
        }
        return [try ExtensionDeclSyntax("extension \(type.trimmed): KotanaObservable.Mirrored {}")]
    }

    public static func expansion(
        of node: AttributeSyntax,
        providingMembersOf declaration: some DeclGroupSyntax,
        conformingTo protocols: [TypeSyntax],
        in context: some MacroExpansionContext
    ) throws -> [DeclSyntax] {
        guard let structure = declaration.as(StructDeclSyntax.self) else {
            context.diagnose(Diagnostic(node: node, message: MirroredMessage.notAStruct))
            return []
        }
        if let generics = structure.genericParameterClause {
            context.diagnose(Diagnostic(node: generics, message: MirroredMessage.generic))
            return []
        }
        let fields = storedFields(of: structure, in: context)
        guard let fields else {
            return []
        }
        let name = structure.name.trimmed.text
        let access = accessLevel(of: structure)
        return mirror(named: name, access: access, fields: fields)
    }

    private static func storedFields(of structure: StructDeclSyntax, in context: some MacroExpansionContext) -> [Field]? {
        var fields: [Field] = []
        var valid = true
        for member in structure.memberBlock.members {
            guard let variable = member.decl.as(VariableDeclSyntax.self) else {
                continue
            }
            let isStatic = variable.modifiers.contains { $0.name.tokenKind == .keyword(.static) || $0.name.tokenKind == .keyword(.class) }
            if isStatic {
                continue
            }
            let isNested = variable.attributes.contains { attribute in
                attribute.as(AttributeSyntax.self)?.attributeName.trimmedDescription == "Nested"
            }
            if variable.bindings.count > 1 {
                context.diagnose(Diagnostic(node: variable, message: MirroredMessage.oneFieldPerLine))
                valid = false
                continue
            }
            guard let binding = variable.bindings.first, let identifier = binding.pattern.as(IdentifierPatternSyntax.self) else {
                continue
            }
            if let accessors = binding.accessorBlock, isComputed(accessors) {
                if isNested {
                    context.diagnose(Diagnostic(node: variable, message: MirroredMessage.nestedComputed))
                    valid = false
                }
                continue
            }
            guard let annotation = binding.typeAnnotation?.type else {
                context.diagnose(Diagnostic(node: binding, message: MirroredMessage.missingType(identifier.identifier.text)))
                valid = false
                continue
            }
            fields.append(Field(name: identifier.identifier.trimmed.text, type: annotation.trimmed, isNested: isNested))
        }
        return valid ? fields : nil
    }

    private static func isComputed(_ accessors: AccessorBlockSyntax) -> Bool {
        switch accessors.accessors {
        case .getter:
            return true
        case .accessors(let list):
            return list.contains { accessor in
                switch accessor.accessorSpecifier.tokenKind {
                case .keyword(.get), .keyword(.set), .keyword(._read), .keyword(._modify):
                    return true
                default:
                    return false
                }
            }
        }
    }

    private static func accessLevel(of structure: StructDeclSyntax) -> String {
        for modifier in structure.modifiers {
            switch modifier.name.tokenKind {
            case .keyword(.public), .keyword(.open):
                return "public "
            case .keyword(.package):
                return "package "
            default:
                continue
            }
        }
        return ""
    }

    private static func mirror(named name: String, access: String, fields: [Field]) -> [DeclSyntax] {
        let properties = fields.map { field in
            switch field.kind {
            case .leaf:
                return "\(access)private(set) var \(field.name): \(field.type)"
            case .nested(let type):
                return "\(access)let \(field.name): \(type).Mirror"
            case .optionalNested(let type):
                return "\(access)private(set) var \(field.name): \(type).Mirror?"
            }
        }
        let starts = fields.map { field in
            switch field.kind {
            case .leaf:
                return "self.\(field.name) = KotanaObservable._mirroredLeaf(value.\(field.name))"
            case .nested(let type):
                return "self.\(field.name) = \(type).makeMirror(value.\(field.name))"
            case .optionalNested(let type):
                return "self.\(field.name) = value.\(field.name).map { \(type).makeMirror($0) }"
            }
        }
        let updates = fields.map { field in
            switch field.kind {
            case .leaf:
                return "if old.\(field.name) != new.\(field.name) { self.\(field.name) = KotanaObservable._mirroredLeaf(new.\(field.name)) }"
            case .nested(let type):
                return "\(type).update(self.\(field.name), from: old.\(field.name), to: new.\(field.name))"
            case .optionalNested(let type):
                return """
                    switch (old.\(field.name), new.\(field.name), self.\(field.name)) {
                    case (.some(let before), .some(let after), .some(let mirror)):
                        \(type).update(mirror, from: before, to: after)
                    case (.none, .none, _):
                        break
                    default:
                        self.\(field.name) = new.\(field.name).map { \(type).makeMirror($0) }
                    }
                    """
            }
        }
        // kotana-allow: swift-state-in-the-store KotanaObservable implements the observation that app code reads through the store; the mirror it writes is the one @Observable class
        let observableAttribute = "@Observable"
        let mirrorClass: DeclSyntax = """
            @MainActor \(raw: observableAttribute) \(raw: access)final class Mirror {
            \(raw: properties.joined(separator: "\n"))

            init(_ value: \(raw: name)) {
            \(raw: starts.joined(separator: "\n"))
            }

            func update(from old: \(raw: name), to new: \(raw: name)) {
            \(raw: updates.joined(separator: "\n"))
            }
            }
            """
        let make: DeclSyntax = """
            @MainActor \(raw: access)static func makeMirror(_ value: \(raw: name)) -> Mirror {
                Mirror(value)
            }
            """
        let update: DeclSyntax = """
            @MainActor \(raw: access)static func update(_ mirror: Mirror, from old: \(raw: name), to new: \(raw: name)) {
                mirror.update(from: old, to: new)
            }
            """
        return [mirrorClass, make, update]
    }
}

private struct Field {
    enum Kind {
        case leaf
        case nested(String)
        case optionalNested(String)
    }

    let name: String
    let type: TypeSyntax
    let isNested: Bool

    var kind: Kind {
        guard isNested else {
            return .leaf
        }
        if let optional = type.as(OptionalTypeSyntax.self) {
            return .optionalNested(optional.wrappedType.trimmedDescription)
        }
        if let identifier = type.as(IdentifierTypeSyntax.self), identifier.name.text == "Optional",
            let wrapped = identifier.genericArgumentClause?.arguments.first
        {
            return .optionalNested(wrapped.argument.trimmedDescription)
        }
        return .nested(type.trimmedDescription)
    }
}

enum MirroredMessage: DiagnosticMessage {
    case notAStruct
    case generic
    case oneFieldPerLine
    case nestedComputed
    case missingType(String)

    var message: String {
        switch self {
        case .notAStruct:
            return "@Mirrored mirrors a struct; keep state in structs and enums"
        case .generic:
            return "@Mirrored needs a concrete struct; give the state a concrete type for each field"
        case .oneFieldPerLine:
            return "@Mirrored reads one field per declaration; declare each field on its own line"
        case .nestedComputed:
            return "@Nested marks a stored field; a computed property is not mirrored"
        case .missingType(let name):
            return "write the type of `\(name)`, such as `var \(name): String = \"\"`; @Mirrored declares the mirror's property with it"
        }
    }

    var diagnosticID: MessageID {
        MessageID(domain: "KotanaObservable", id: "\(self)")
    }

    var severity: DiagnosticSeverity { .error }
}
