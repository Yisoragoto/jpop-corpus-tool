import CJPCore
import Foundation

public enum LibraryPackage {
    public struct ExportReport: Decodable, Sendable {
        public let files: Int
        public let missingAudio: Int
        public let missingImages: Int
    }

    private struct Response<Value: Decodable>: Decodable {
        let ok: Value?
        let error: String?
    }

    public static func export(database: URL, audioRoots: [String], to package: URL) async throws -> ExportReport {
        try await Task.detached(priority: .userInitiated) {
            let access = package.startAccessingSecurityScopedResource()
            defer { if access { package.stopAccessingSecurityScopedResource() } }
            let roots = String(decoding: try JSONEncoder().encode(audioRoots), as: UTF8.self)
            return try decode(jp_export_library_package(database.path, roots, package.path), as: ExportReport.self)
        }.value
    }

    public static func restore(_ package: URL, in parent: URL) async throws -> URL {
        try await Task.detached(priority: .userInitiated) {
            let access = package.startAccessingSecurityScopedResource()
            defer { if access { package.stopAccessingSecurityScopedResource() } }
            try FileManager.default.createDirectory(at: parent, withIntermediateDirectories: true)
            let folder = try decode(jp_import_library_package(package.path, parent.path), as: String.self)
            return URL(fileURLWithPath: folder, isDirectory: true)
        }.value
    }

    private static func decode<Value: Decodable>(_ result: UnsafeMutablePointer<CChar>?, as type: Value.Type) throws -> Value {
        guard let result else { throw CoreError.call(method: "libraryPackage", message: "No library package result") }
        defer { jp_string_free(result) }
        let envelope = try JSONDecoder().decode(Response<Value>.self, from: Data(String(cString: result).utf8))
        guard let value = envelope.ok else {
            throw CoreError.call(method: "libraryPackage", message: envelope.error ?? "Invalid library package result")
        }
        return value
    }
}
