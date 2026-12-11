import CoreImage
import CryptoKit
import SwiftUI

@MainActor
enum CoverWallArtwork {
    nonisolated static let minimumCount = 6
    nonisolated private static let thumbnailSize = 192
    private static let thumbnails: NSCache<NSString, CGImage> = {
        let cache = NSCache<NSString, CGImage>()
        cache.totalCostLimit = 24 * 1024 * 1024
        return cache
    }()
    nonisolated private static let blurContext = CIContext(options: [.cacheIntermediates: false])

    static func load(paths: [String], resolve: (String) async -> String?,
                     publish: ([String], Bool) -> Void) async {
        var seen = Set<String>()
        let candidates = paths.filter { !$0.isEmpty && seen.insert($0).inserted }
        guard candidates.count >= minimumCount else {
            publish([], true)
            return
        }

        var resolvedPaths = Set<String>()
        var fingerprints = Set<SHA256.Digest>()
        var loadedPaths: [String] = []
        var firstPaintDeadline: ContinuousClock.Instant?
        var publishedFirstPaint = false
        for candidate in candidates {
            guard !Task.isCancelled else { return }
            if !publishedFirstPaint, let deadline = firstPaintDeadline, ContinuousClock.now >= deadline {
                publish(loadedPaths, false)
                publishedFirstPaint = true
            }
            guard let path = await resolve(candidate), resolvedPaths.insert(path).inserted else { continue }
            let thumbnail = await Task.detached(priority: loadedPaths.count < minimumCount ? .userInitiated : .utility) {
                guard let image = Artwork.decodeThumbnail(atPath: path, maxPixel: thumbnailSize),
                      let pixels = image.dataProvider?.data else { return nil as (CGImage, SHA256.Digest)? }
                return (image, SHA256.hash(data: pixels as Data))
            }.value
            guard !Task.isCancelled else { return }
            guard let (image, fingerprint) = thumbnail, fingerprints.insert(fingerprint).inserted else { continue }

            store(image, at: path)
            loadedPaths.append(path)
            if loadedPaths.count == minimumCount {
                firstPaintDeadline = ContinuousClock.now + .milliseconds(180)
            }
            if (!publishedFirstPaint && loadedPaths.count == 18) || loadedPaths.count.isMultiple(of: 64) {
                publish(loadedPaths, false)
                publishedFirstPaint = true
            }
        }
        guard !Task.isCancelled else { return }
        publish(loadedPaths.count >= minimumCount ? loadedPaths : [], true)
    }

    static func thumbnail(at path: String, softened: Bool = false) async -> CGImage? {
        if softened {
            let key = "soft|\(path)"
            if let cached = thumbnails.object(forKey: key as NSString) { return cached }
            guard let original = await thumbnail(at: path), !Task.isCancelled else { return nil }
            let blurred = await Task.detached(priority: .utility) {
                let image = CIImage(cgImage: original)
                let softened = image.clampedToExtent().applyingGaussianBlur(sigma: 2.5)
                return blurContext.createCGImage(softened, from: image.extent)
            }.value
            if let blurred { store(blurred, at: key) }
            return blurred ?? original
        }
        if let cached = thumbnails.object(forKey: path as NSString) { return cached }
        let image = await Task.detached(priority: .userInitiated) {
            Artwork.decodeThumbnail(atPath: path, maxPixel: thumbnailSize)
        }.value
        if let image { store(image, at: path) }
        return image
    }

    private static func store(_ image: CGImage, at path: String) {
        thumbnails.setObject(image, forKey: path as NSString, cost: image.bytesPerRow * image.height)
    }
}

struct FlowingCoverBackground: View {
    let paths: [String]
    let active: Bool
    let softened: Bool
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Environment(\.controlActiveState) private var controlActiveState
    @Environment(\.colorScheme) private var colorScheme
    @State private var started = Date()
    @State private var pausedAt: Date?
    @State private var queue = CoverWallQueue()
    @State private var images: [String: CGImage] = [:]

    init(paths: [String], active: Bool, initialImages: [String: CGImage], softened: Bool = false) {
        self.paths = paths
        self.active = active
        self.softened = softened
        _images = State(initialValue: initialImages)
    }

    private var moving: Bool { active && !reduceMotion && controlActiveState != .inactive }

    var body: some View {
        Group {
            if active {
                TimelineView(.animation(minimumInterval: 0.5, paused: !moving)) { timeline in
                    GeometryReader { proxy in
                        let elapsed = max(0, (pausedAt ?? timeline.date).timeIntervalSince(started))
                        let layout = CoverWallLayout(size: proxy.size, elapsed: elapsed)
                        let plan = firstFrameQueue(for: layout.slots)
                        CoverWallLayers(layout: layout, assignments: plan.pathsBySlot, images: images,
                                        sampledAt: timeline.date, moving: moving)
                        .task(id: layout.slots) { await fill(layout.slots, initialQueue: plan) }
                    }
                }
                .background(Color(white: colorScheme == .dark ? 0.08 : 0.96))
                .overlay {
                    if softened {
                        EllipticalGradient(colors: [.black.opacity(0.76), .black.opacity(0.46)],
                                           startRadiusFraction: 0.12, endRadiusFraction: 0.86)
                    } else {
                        Color(white: colorScheme == .dark ? 0.08 : 0.96)
                            .opacity(colorScheme == .dark ? 0.69 : 0.60)
                    }
                }
                .transition(.opacity)
            }
        }
        .onChange(of: moving, initial: true) { _, visible in
            let now = Date()
            if visible {
                if let pausedAt { started += now.timeIntervalSince(pausedAt) }
                pausedAt = nil
            } else {
                pausedAt = now
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }

    private func firstFrameQueue(for slots: [CoverWallSlot]) -> CoverWallQueue {
        guard queue.pathsBySlot.isEmpty, !images.isEmpty else { return queue }
        var first = queue
        first.fill(slots, from: paths.filter { images[$0] != nil })
        return first
    }

    private func fill(_ slots: [CoverWallSlot], initialQueue: CoverWallQueue) async {
        if queue.pathsBySlot.isEmpty { queue = initialQueue }
        queue.fill(slots, from: paths)
        let needed = Set(queue.pathsBySlot.values)
        var loaded = images.filter { needed.contains($0.key) }
        for path in needed where loaded[path] == nil {
            guard !Task.isCancelled else { return }
            loaded[path] = await CoverWallArtwork.thumbnail(at: path, softened: softened)
        }
        guard !Task.isCancelled else { return }
        images = loaded
    }

}

/// SwiftUI schedules tiles at a low rate; Core Animation moves the existing artwork smoothly
/// between updates. The prefetched tiles already have layers when they reach the viewport.
private struct CoverWallLayers: NSViewRepresentable {
    let layout: CoverWallLayout
    let assignments: [CoverWallSlot: String]
    let images: [String: CGImage]
    let sampledAt: Date
    let moving: Bool

    func makeNSView(context: Context) -> CoverWallSurface { CoverWallSurface() }

    func updateNSView(_ view: CoverWallSurface, context: Context) {
        view.display(layout: layout, assignments: assignments, images: images,
                     sampledAt: sampledAt, moving: moving)
    }
}

private final class CoverWallSurface: NSView {
    private let grid = CALayer()
    private let rows = (0..<CoverWallLayout.rowCount).map { _ in CALayer() }
    private var tiles: [CoverWallSlot: CALayer] = [:]

    override var isFlipped: Bool { true }

    init() {
        super.init(frame: .zero)
        wantsLayer = true
        layer?.masksToBounds = true
        layer?.isGeometryFlipped = true
        layer?.addSublayer(grid)
        grid.setAffineTransform(CGAffineTransform(rotationAngle: -CoverWallLayout.angle))
        for row in rows { grid.addSublayer(row) }
    }

    required init?(coder: NSCoder) { nil }

    func display(layout: CoverWallLayout, assignments: [CoverWallSlot: String], images: [String: CGImage],
                 sampledAt: Date, moving: Bool) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        defer { CATransaction.commit() }

        let center = CGPoint(x: layout.size.width / 2, y: layout.size.height / 2)
        grid.position = center
        grid.bounds = CGRect(origin: CGPoint(x: -center.x, y: -center.y), size: layout.size)

        let slots = Set(layout.slots)
        for slot in Array(tiles.keys) where !slots.contains(slot) {
            tiles.removeValue(forKey: slot)?.removeFromSuperlayer()
        }

        for slot in layout.slots {
            guard let path = assignments[slot], let image = images[path] else { continue }
            let tile = tiles[slot] ?? makeTile(for: slot)
            tile.frame = layout.rect(for: slot)
            if (tile.contents as AnyObject?) !== image { tile.contents = image }
        }

        let now = CACurrentMediaTime()
        // Backdate the transform to the same sample used for tile positions.
        let lag = max(0, Date().timeIntervalSince(sampledAt))
        let duration = lag + 2
        for (index, row) in rows.enumerated() {
            row.removeAnimation(forKey: "flow")
            guard moving else {
                row.setAffineTransform(.identity)
                continue
            }
            let distance = layout.horizontalVelocity(in: index) * duration
            let flow = CABasicAnimation(keyPath: "transform.translation.x")
            flow.fromValue = 0
            flow.toValue = distance
            flow.beginTime = row.convertTime(now - lag, from: nil)
            flow.duration = duration
            flow.timingFunction = CAMediaTimingFunction(name: .linear)
            row.setAffineTransform(CGAffineTransform(translationX: distance, y: 0))
            row.add(flow, forKey: "flow")
        }
    }

    private func makeTile(for slot: CoverWallSlot) -> CALayer {
        let tile = CALayer()
        tile.cornerRadius = 8
        tile.masksToBounds = true
        tile.contentsGravity = .resizeAspectFill
        rows[slot.row].addSublayer(tile)
        tiles[slot] = tile
        return tile
    }
}
