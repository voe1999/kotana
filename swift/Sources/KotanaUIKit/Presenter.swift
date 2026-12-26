#if canImport(UIKit) && !os(watchOS)
import KotanaObservable
import UIKit

@MainActor public final class Presenter<ID: Hashable>: NSObject, UIAdaptivePresentationControllerDelegate {
    private let dismissed: @MainActor () -> Void
    // kotana-allow: swift-classes-hold-no-state the id of the controller on screen, to present each id once
    private var shown: ID?

    public init(dismissed: @escaping @MainActor () -> Void) {
        self.dismissed = dismissed
    }

    public func show(
        _ id: ID?,
        from host: UIViewController,
        animated: Bool = true,
        make: (ID) -> UIViewController
    ) {
        guard id != shown else {
            return
        }
        shown = id
        let next = id.map { (id: $0, controller: make($0)) }
        next?.controller.presentationController?.delegate = self
        guard host.presentedViewController != nil else {
            if let next {
                host.present(next.controller, animated: animated)
            }
            return
        }
        host.dismiss(animated: animated) {
            if let next, self.shown == next.id {
                host.present(next.controller, animated: animated)
            }
        }
    }

    public func presentationControllerDidDismiss(_ presentationController: UIPresentationController) {
        shown = nil
        dismissed()
    }
}
#endif
