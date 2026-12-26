#if canImport(UIKit) && !os(watchOS)
import KotanaObservable
import UIKit

public struct ViewAnimation: Sendable {
    let duration: TimeInterval
    let delay: TimeInterval
    let bounce: CGFloat?
    let options: UIView.AnimationOptions

    public static func curve(
        duration: TimeInterval = 0.25,
        delay: TimeInterval = 0,
        options: UIView.AnimationOptions = []
    ) -> ViewAnimation {
        ViewAnimation(duration: duration, delay: delay, bounce: nil, options: options)
    }

    public static func spring(
        duration: TimeInterval = 0.5,
        bounce: CGFloat = 0,
        delay: TimeInterval = 0,
        options: UIView.AnimationOptions = []
    ) -> ViewAnimation {
        ViewAnimation(duration: duration, delay: delay, bounce: bounce, options: options)
    }
}

extension Store {
    @discardableResult
    public func send(_ action: Action, animating animation: ViewAnimation) -> Sending {
        var sending: Sending?
        let options = animation.options.union(.flushUpdates)
        if let bounce = animation.bounce {
            UIView.animate(
                springDuration: animation.duration,
                bounce: bounce,
                initialSpringVelocity: 0,
                delay: animation.delay,
                options: options
            ) {
                sending = self.send(action)
            }
        } else {
            UIView.animate(withDuration: animation.duration, delay: animation.delay, options: options) {
                sending = self.send(action)
            }
        }
        guard let sending else {
            preconditionFailure("UIView.animate runs its animations block before it returns")
        }
        return sending
    }
}
#endif
