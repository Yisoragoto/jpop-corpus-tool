import Foundation
import JPCore
import XCTest
@testable import JPCorpusModel

final class AppModelTests: XCTestCase {
    @MainActor
    func testAppearanceIsRestoredAndDefaultsToSystem() throws {
        let suite = "appearance-\(UUID())"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }

        let app = AppModel(defaults: defaults)
        XCTAssertEqual(app.appearance, .system)
        for appearance in [AppAppearance.dark, .light, .system] {
            app.appearance = appearance
            XCTAssertEqual(AppModel(defaults: defaults).appearance, appearance)
        }
    }

    @MainActor
    func testNavHasSevenEntriesAndLibraryToolsRouteInsideLibrary() async throws {
        XCTAssertEqual(SidebarItem.allCases, [.home, .search, .library, .analysis, .anki, .dictionaries, .settings])
        let suite = "nav-tools-\(UUID())"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let corpus = FakeCorpus()
        await corpus.setCorpusStatus(CorpusStatus(untokenized: 3, missingAudio: 2))
        let app = AppModel(defaults: defaults, client: corpus)

        XCTAssertNil(app.activeLibraryTool)
        app.openLibraryTool(.tidy)
        XCTAssertEqual(app.section, .library)
        XCTAssertEqual(app.activeLibraryTool, .tidy)
        app.openLibraryTool(.sources)
        XCTAssertEqual(app.activeLibraryTool, .sources)
        XCTAssertEqual(app.libraryPath, [.tool(.sources)])
        app.openLibraryTool(.add)
        XCTAssertEqual(app.activeLibraryTool, .add)

        app.openSettings(category: "corpus")
        XCTAssertEqual(app.section, .settings)
        XCTAssertEqual(app.requestedSettingsCategory, "corpus")

        await app.refreshCorpusStatus()
        XCTAssertEqual(app.corpusStatus, CorpusStatus(untokenized: 3, missingAudio: 2))
    }

    @MainActor
    func testOfflineDictionaryInstallBlocksSwitchAndReleasesAfterSuccessOrFailure() async throws {
        for fail in [false, true] {
            let suite = "offline-install-\(UUID())"
            let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
            defer { defaults.removePersistentDomain(forName: suite) }
            let recorder = OpenRecorder()
            let app = AppModel(defaults: defaults, openClient: { await recorder.open($0) })
            let oldFolder = FileManager.default.temporaryDirectory.appendingPathComponent("old-\(UUID())")
            await app.createOrOpen(folder: oldFolder)
            let corpus = await recorder.corpus
            let importer = app.importer
            await corpus.hold("tokenizerInstall")
            await corpus.setInstallFailure(fail)
            let install = Task { await importer.installDictionary(
                from: URL(fileURLWithPath: "/tmp/system.dic"), client: corpus) }
            for _ in 0..<100 {
                if await corpus.isParked("tokenizerInstall") { break }
                try await Task.sleep(for: .milliseconds(10))
            }
            let parked = await corpus.isParked("tokenizerInstall")
            XCTAssertTrue(parked)
            XCTAssertTrue(importer.installingDictionary)
            XCTAssertTrue(importer.dictionaryBusy)
            // Cancelling a Swift task does not stop synchronous FFI work.
            install.cancel()
            let other = FileManager.default.temporaryDirectory.appendingPathComponent("other-\(UUID())")
            await app.createOrOpen(folder: other)
            XCTAssertEqual(app.libraryURL, oldFolder)
            XCTAssertTrue(app.importer === importer)
            XCTAssertTrue(app.errorMessage?.contains("安装分词词典") == true)
            var opened = await recorder.urls
            XCTAssertEqual(opened.count, 1, "Must refuse before opening the new database")
            await importer.installDictionary(from: URL(fileURLWithPath: "/tmp/second.dic"), client: corpus)
            let calls = await corpus.calls
            XCTAssertEqual(calls.filter { $0.name == "tokenizerInstall" }.count, 1)
            await corpus.release("tokenizerInstall")
            await install.value
            XCTAssertFalse(importer.installingDictionary)
            XCTAssertFalse(importer.dictionaryBusy)
            if fail { XCTAssertNotNil(importer.errorMessage) }
            await app.createOrOpen(folder: other)
            XCTAssertEqual(app.libraryURL, other)
            XCTAssertNil(app.errorMessage)
            opened = await recorder.urls
            XCTAssertEqual(opened.count, 2)
        }
    }

    @MainActor
    func testExistingLibraryDoesNotCreateADatabaseAndSelectionRequiresConfirmation() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("model-open-\(UUID())")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let suite = "AppModelTests-\(UUID())"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let recorder = OpenRecorder()
        let model = AppModel(defaults: defaults, openClient: { await recorder.open($0) })

        await model.openExisting(folder: folder)
        XCTAssertTrue(model.errorMessage?.contains("没有 corpus.db") == true)
        var opened = await recorder.urls
        XCTAssertTrue(opened.isEmpty)
        XCTAssertFalse(FileManager.default.fileExists(atPath: folder.appendingPathComponent("corpus.db").path))

        await model.selectLibrary(folder: folder)
        XCTAssertEqual(model.pendingCreationURL, folder)
        opened = await recorder.urls
        XCTAssertTrue(opened.isEmpty)
        model.cancelCreation()
        XCTAssertNil(model.pendingCreationURL)
        await model.selectLibrary(folder: folder)
        // SwiftUI may dismiss before invoking the button action; the captured URL must survive.
        let confirmedFolder = try XCTUnwrap(model.pendingCreationURL)
        model.cancelCreation()
        await model.confirmCreation(in: confirmedFolder)
        opened = await recorder.urls
        XCTAssertEqual(opened, [folder.appendingPathComponent("corpus.db")])
        XCTAssertEqual(model.section, .library)
        XCTAssertEqual(model.activeLibraryTool, .add)
        XCTAssertEqual(defaults.string(forKey: "libraryFolder"), folder.path)
        XCTAssertNotNil(model.client)
    }

    @MainActor
    func testPickingCorpusDbOpensItsFolder() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("model-pick-db-\(UUID())")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        let db = folder.appendingPathComponent("corpus.db")
        try Data().write(to: db)
        XCTAssertEqual(try AppModel.libraryFolder(forPicked: db).standardizedFileURL, folder.standardizedFileURL)
        XCTAssertEqual(try AppModel.libraryFolder(forPicked: folder), folder)
        let other = folder.appendingPathComponent("backup.db")
        try Data().write(to: other)
        XCTAssertEqual(try AppModel.libraryLocation(forPicked: other).database, "backup.db")
        let text = folder.appendingPathComponent("notes.txt")
        try Data().write(to: text)
        XCTAssertThrowsError(try AppModel.libraryFolder(forPicked: text))

        let suite = "AppModelTests-\(UUID())"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        let recorder = OpenRecorder()
        let model = AppModel(defaults: defaults, openClient: { await recorder.open($0) })
        await model.selectLibrary(picked: text)
        XCTAssertNotNil(model.errorMessage)
        XCTAssertNil(model.client)
        await model.selectLibrary(picked: db)
        XCTAssertNil(model.pendingCreationURL)
        XCTAssertNotNil(model.client)
        // 改了名的库也能直接打开，而且下次启动还开它
        await model.selectLibrary(picked: other)
        XCTAssertNil(model.errorMessage)
        XCTAssertEqual(model.databaseName, "backup.db")
        XCTAssertEqual(defaults.string(forKey: "libraryDatabase"), "backup.db")
        let opened = await recorder.urls
        XCTAssertEqual(opened.map(\.lastPathComponent), ["corpus.db", "backup.db"])
    }

    @MainActor
    func testExistingDatabaseOpensWithoutCreationPromptAndKeepsAudioRootsKey() async throws {
        let folder = FileManager.default.temporaryDirectory.appendingPathComponent("model-existing-\(UUID())")
        try FileManager.default.createDirectory(at: folder, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: folder) }
        try Data().write(to: folder.appendingPathComponent("corpus.db"))
        let suite = "AppModelTests-\(UUID())"
        let defaults = try XCTUnwrap(UserDefaults(suiteName: suite))
        defer { defaults.removePersistentDomain(forName: suite) }
        defaults.set(["/tmp/audio"], forKey: "audioRoots")
        let recorder = OpenRecorder()
        let model = AppModel(defaults: defaults, openClient: { await recorder.open($0) })
        await model.selectLibrary(folder: folder)
        XCTAssertNil(model.pendingCreationURL)
        XCTAssertNotNil(model.client)
        let calls = await recorder.corpus.calls
        XCTAssertEqual(calls.first, .init(name: "setAudioRoots", arguments: ["/tmp/audio"]))
        XCTAssertEqual(defaults.string(forKey: "libraryFolder"), folder.path)
        XCTAssertEqual(model.audioRoots, ["/tmp/audio"])
    }
}
