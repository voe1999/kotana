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
            // kotana-allow: swift-views-await-only-the-store the system hands the session that may download languages only to this closure
            await deliver(await LanguageDownload.failure(of: session))
        }
    }
}

enum LanguageDownload {
    static func failure(of session: TranslationSession) async -> (any Error)? {
        do {
            try await session.prepareTranslation()
            return nil
        } catch {
            return error
        }
    }
}
#endif
