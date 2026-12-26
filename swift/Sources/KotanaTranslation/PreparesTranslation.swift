#if canImport(Translation) && canImport(SwiftUI) && !os(tvOS) && !os(watchOS)
import KotanaObservable
import SwiftUI
import Translation
#if canImport(_Translation_SwiftUI)
import _Translation_SwiftUI
#endif

@available(visionOS, unavailable)
extension View {
    public func preparesTranslation<State, Action, Effect>(
        _ configuration: TranslationSession.Configuration?,
        store: Store<State, Action, Effect>,
        prepared: Action,
        failed: @escaping @MainActor (any Error) -> Action
    ) -> some View {
        let deliver: @MainActor @Sendable ((any Error)?) -> Void = { error in
            store.send(error.map(failed) ?? prepared)
        }
        return translationTask(configuration) { @concurrent session in
            do {
                try await session.prepareTranslation()
                await deliver(nil)
            } catch {
                await deliver(error)
            }
        }
    }
}
#endif
