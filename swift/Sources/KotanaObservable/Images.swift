import Foundation

#if canImport(UIKit)
import UIKit

public typealias PlatformImage = UIImage
#elseif canImport(AppKit)
import AppKit

public typealias PlatformImage = NSImage
#endif

public struct ImageLimits: Sendable {
    let cost: Int
    let count: Int

    public init(cost: Int = 0, count: Int = 0) {
        self.cost = cost
        self.count = count
    }
}

@MainActor final class Images {
    // kotana-allow: swift-no-global-state the store's one cache of decoded images, which render reads and the system empties under memory pressure
    private let cache = NSCache<ImageKey, PlatformImage>()

    init(_ limits: ImageLimits) {
        cache.totalCostLimit = limits.cost
        cache.countLimit = limits.count
    }

    subscript(key: AnyHashable) -> PlatformImage? {
        cache.object(forKey: ImageKey(key))
    }

    func insert(_ image: PlatformImage, for key: AnyHashable, cost: Int) {
        cache.setObject(image, forKey: ImageKey(key), cost: cost)
    }
}

final class ImageKey: NSObject {
    let key: AnyHashable

    init(_ key: AnyHashable) {
        self.key = key
    }

    override var hash: Int {
        key.hashValue
    }

    override func isEqual(_ object: Any?) -> Bool {
        (object as? ImageKey)?.key == key
    }
}
