#if canImport(UIKit) && !os(watchOS)
import UIKit

public typealias PlatformView = UIView
#elseif os(macOS)
import AppKit

public typealias PlatformView = NSView
#endif

#if (canImport(UIKit) && !os(watchOS)) || os(macOS)
@MainActor func attach(_ surface: AnyObject?, to host: AnyObject) -> Bool {
    guard let surface = surface as? PlatformView, let host = host as? PlatformView, surface.superview !== host else {
        return false
    }
    surface.removeFromSuperview()
    surface.translatesAutoresizingMaskIntoConstraints = true
    surface.frame = host.bounds
    #if os(macOS)
    surface.autoresizingMask = [.width, .height]
    #else
    surface.autoresizingMask = [.flexibleWidth, .flexibleHeight]
    #endif
    host.addSubview(surface)
    return true
}

@MainActor func detach(_ surface: AnyObject?) {
    (surface as? PlatformView)?.removeFromSuperview()
}

@MainActor func isAttached(_ surface: AnyObject?, to host: AnyObject) -> Bool {
    guard let surface = surface as? PlatformView else {
        return false
    }
    return surface.superview === host
}

@MainActor public final class ResourceSurfaceView<State: Mirrored & Codable, Action: Sendable, Effect: Sendable, Kind: MainActorResource>: PlatformView, SurfaceHost
where Kind.Surface: PlatformView {
    private let store: Store<State, Action, Effect>
    private let id: (State.Mirror) -> Kind.ID?

    public init(_ store: Store<State, Action, Effect>, _ kind: Kind.Type, id: @escaping (State.Mirror) -> Kind.ID?) {
        self.store = store
        self.id = id
        super.init(frame: .zero)
    }

    @available(*, unavailable)
    public required init?(coder: NSCoder) {
        nil
    }

    #if os(macOS)
    override public func layout() {
        super.layout()
        report()
    }

    override public func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        report()
    }
    #else
    override public func updateProperties() {
        super.updateProperties()
        report()
    }

    override public func didMoveToWindow() {
        super.didMoveToWindow()
        report()
    }
    #endif

    var wantedSurface: AnyHashable? {
        window == nil ? nil : id(store.state).map { AnyHashable($0) }
    }

    private func report() {
        store.host(self, ObjectIdentifier(Kind.self), wants: wantedSurface)
    }
}

extension Store {
    func host(_ host: AnyObject, _ kind: ObjectIdentifier, wants id: AnyHashable?) {
        resource(slot: kind)?.host(host, wants: id)
    }
}
#else
@MainActor func attach(_ surface: AnyObject?, to host: AnyObject) -> Bool { false }

@MainActor func detach(_ surface: AnyObject?) {}

@MainActor func isAttached(_ surface: AnyObject?, to host: AnyObject) -> Bool { false }
#endif

#if canImport(SwiftUI) && ((canImport(UIKit) && !os(watchOS)) || os(macOS))
import SwiftUI

public struct ResourceSurface<State: Mirrored & Codable, Action: Sendable, Effect: Sendable, Kind: MainActorResource>
where Kind.Surface: PlatformView {
    private let store: Store<State, Action, Effect>
    private let id: (State.Mirror) -> Kind.ID?

    public init(_ store: Store<State, Action, Effect>, _ kind: Kind.Type, id: @escaping (State.Mirror) -> Kind.ID?) {
        self.store = store
        self.id = id
    }
}

#if os(macOS)
extension ResourceSurface: NSViewRepresentable {
    public func makeNSView(context: Context) -> ResourceSurfaceView<State, Action, Effect, Kind> {
        ResourceSurfaceView(store, Kind.self, id: id)
    }

    public func updateNSView(_ view: ResourceSurfaceView<State, Action, Effect, Kind>, context: Context) {}
}
#else
extension ResourceSurface: UIViewRepresentable {
    public func makeUIView(context: Context) -> ResourceSurfaceView<State, Action, Effect, Kind> {
        ResourceSurfaceView(store, Kind.self, id: id)
    }

    public func updateUIView(_ view: ResourceSurfaceView<State, Action, Effect, Kind>, context: Context) {}
}
#endif
#endif
