import CryptoKit
import ImageIO
import UniformTypeIdentifiers

enum StartupCoverCache {
    struct Snapshot {
        let database: URL
        let paths: [String]
        let images: [String: CGImage]
    }

    private struct Source: Codable, Hashable {
        let path: String
        let modified: Date
        let size: Int64

        init?(path: String) {
            guard let attributes = try? FileManager.default.attributesOfItem(atPath: path),
                  let modified = attributes[.modificationDate] as? Date,
                  let size = attributes[.size] as? NSNumber else { return nil }
            self.path = path
            self.modified = modified
            self.size = size.int64Value
        }
    }

    private struct Entry: Codable {
        let source: Source
        let thumbnail: Data
    }

    private static let coverLimit = 18
    private static let pixelLimit = 160

    /// One bounded local read. The live refresh checks the original files after the window opens.
    static func read(for database: URL) -> Snapshot? {
        guard let file = file(for: database) else { return nil }
        var paths: [String] = []
        var images: [String: CGImage] = [:]
        for entry in entries(in: file).prefix(coverLimit) {
            guard let source = CGImageSourceCreateWithData(entry.thumbnail as CFData, nil),
                  let image = CGImageSourceCreateImageAtIndex(source, 0, [
                    kCGImageSourceShouldCacheImmediately: true
                  ] as CFDictionary), images[entry.source.path] == nil else { continue }
            paths.append(entry.source.path)
            images[entry.source.path] = image
        }
        guard paths.count >= CoverWallArtwork.minimumCount else { return nil }
        return Snapshot(database: database.standardizedFileURL, paths: paths, images: images)
    }

    static func refresh(for database: URL, using paths: [String]) async {
        guard !Task.isCancelled, let file = file(for: database) else { return }
        let existing = entries(in: file)
        let sources = paths.prefix(coverLimit).compactMap(Source.init)
        if existing.map(\.source) == sources { return }

        let saved = Dictionary(existing.map { ($0.source, $0.thumbnail) }, uniquingKeysWith: { first, _ in first })
        var next: [Entry] = []
        for source in sources {
            guard !Task.isCancelled else { return }
            if let thumbnail = saved[source] ?? makeThumbnail(at: source.path) {
                next.append(Entry(source: source, thumbnail: thumbnail))
            }
        }

        guard !Task.isCancelled else { return }
        guard next.count >= CoverWallArtwork.minimumCount else {
            try? FileManager.default.removeItem(at: file)
            return
        }
        let encoder = PropertyListEncoder()
        encoder.outputFormat = .binary
        guard let data = try? encoder.encode(next) else { return }
        do {
            try FileManager.default.createDirectory(at: file.deletingLastPathComponent(), withIntermediateDirectories: true)
            try data.write(to: file, options: .atomic)
        } catch {
            // The live cover wall also works when the cache directory is unavailable.
        }
    }

    private static func file(for database: URL) -> URL? {
        let components = FileManager.default.urls(for: .cachesDirectory, in: .userDomainMask)
        guard let cache = components.first else { return nil }
        let path = database.standardizedFileURL.path
        let key = SHA256.hash(data: Data(path.utf8)).map { String(format: "%02x", $0) }.joined()
        return cache.appendingPathComponent(Bundle.main.bundleIdentifier ?? "io.github.yisoragoto.jpcorpus")
            .appendingPathComponent("StartupCovers")
            .appendingPathComponent(key + ".plist")
    }

    private static func entries(in file: URL) -> [Entry] {
        guard let size = try? file.resourceValues(forKeys: [.fileSizeKey]).fileSize, size <= 512 * 1024,
              let data = try? Data(contentsOf: file),
              let result = try? PropertyListDecoder().decode([Entry].self, from: data) else { return [] }
        return result
    }

    private static func makeThumbnail(at path: String) -> Data? {
        guard let image = Artwork.decodeThumbnail(atPath: path, maxPixel: pixelLimit) else { return nil }
        let data = NSMutableData()
        guard let destination = CGImageDestinationCreateWithData(data, UTType.jpeg.identifier as CFString, 1, nil) else { return nil }
        CGImageDestinationAddImage(destination, image, [kCGImageDestinationLossyCompressionQuality: 0.70] as CFDictionary)
        guard CGImageDestinationFinalize(destination) else { return nil }
        return data as Data
    }
}
