#if canImport(UIKit) && !os(watchOS)
import KotanaObservable
import UIKit

extension Resources {
    @available(iOSApplicationExtension, unavailable)
    @available(tvOSApplicationExtension, unavailable)
    @available(visionOSApplicationExtension, unavailable)
    @available(macCatalystApplicationExtension, unavailable)
    @MainActor public static func backgroundTime(
        _ name: String,
        while needed: @escaping (State) -> Bool,
        expired: Action
    ) -> Resources {
        backgroundTime(
            name,
            while: needed,
            expired: expired,
            begin: { name, handler in
                // kotana-allow: swift-background-time-from-state the store's background time asks the system here
                let task = UIApplication.shared.beginBackgroundTask(withName: name, expirationHandler: handler)
                return task == .invalid ? nil : task.rawValue
            },
            end: { task in
                // kotana-allow: swift-background-time-from-state the store's background time ends here
                UIApplication.shared.endBackgroundTask(UIBackgroundTaskIdentifier(rawValue: task))
            }
        )
    }
}
#endif
