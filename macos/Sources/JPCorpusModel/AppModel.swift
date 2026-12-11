import Foundation
import JPCore
import Observation

public enum AppAppearance: String, CaseIterable {
    case system, light, dark
}

public enum SidebarItem: String, CaseIterable, Identifiable, Hashable {
    case home, search, library, analysis, anki, dictionaries, settings
    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .home: return "首页"
        case .search: return "检索"
        case .library: return "曲库"
        case .analysis: return "分析"
        case .anki: return "Anki"
        case .dictionaries: return "词典"
        case .settings: return "设置"
        }
    }

    public var symbol: String {
        switch self {
        case .home: return "house"
        case .search: return "text.magnifyingglass"
        case .library: return "music.note.list"
        case .analysis: return "chart.bar.xaxis"
        case .anki: return "rectangle.on.rectangle"
        case .dictionaries: return "character.book.closed"
        case .settings: return "gearshape"
        }
    }
}

/// 曲库内的三个管理工具视图（#60，和 Windows LibraryTool 一致）：来源、整理（原刮削）、添加音乐（原导入）
public enum LibraryTool: String, CaseIterable, Identifiable, Hashable {
    case sources, tidy, add
    public var id: String { rawValue }

    public var title: String {
        switch self {
        case .sources: return "来源"
        case .tidy: return "整理"
        case .add: return "添加音乐"
        }
    }

    public var symbol: String {
        switch self {
        case .sources: return "folder"
        case .tidy: return "wand.and.stars"
        case .add: return "plus"
        }
    }
}

/// 曲库页里能推进去的详情页或工具视图。首页、全库搜索、歌词面板和状态点也往这里推
public enum LibraryRoute: Hashable {
    case song(String)
    case album(Album)
    case person(Int64)
    case tool(LibraryTool)
}

/// 别处要求分析页只看一部分歌（歌手页的「分析这个人的歌」）
public struct ScopeRequest: Equatable {
    public var name: String
    public var performerIds: [Int64]
    public var nonce = UUID()

    public init(name: String, performerIds: [Int64]) {
        self.name = name
        self.performerIds = performerIds
    }
}

/// 别处要求检索页查一个词（分析页、歌词面板）。nonce 让同一个词点两次也会再查
public struct SearchRequest: Equatable {
    public var keyword: String
    public var field: MatchField
    public var scope: Subcorpus?
    public var pos: String?
    public var nonce = UUID()

    public init(keyword: String, field: MatchField, scope: Subcorpus? = nil, pos: String? = nil) {
        self.keyword = keyword
        self.field = field
        self.scope = scope; self.pos = pos
    }
}

@MainActor
@Observable
public final class AppModel {
    public private(set) var client: (any CorpusCalling)?
    public private(set) var libraryURL: URL?
    /// 库文件夹里的数据库文件名。一般是 corpus.db；直接选了别的名字的 .db（比如拷过来时改了名）就用那个
    public private(set) var databaseName = AppModel.defaultDatabaseName
    nonisolated public static let defaultDatabaseName = "corpus.db"
    public private(set) var tracks: [Track] = []
    private var tracksById: [String: Track] = [:]
    public var section: SidebarItem = .home
    /// 曲库页的导航栈
    public var libraryPath: [LibraryRoute] = []
    /// 分析页的范围（nil = 整个语料库）
    public var analysisScope: ScopeRequest?
    /// ⌘K 全库搜索
    public var showQuickSearch = false
    /// 主窗口的「打开语料库」选择器（文件菜单 ⌘O、欢迎页、导入页、侧栏库名都打开它）
    public var showLibraryPicker = false
    public var paletteCommands = false
    public let scopes: SubcorpusStore
    public let visualizations = VisualizationModel()
    public let anki = AnkiModel()
    public let updates: UpdateModel
    public var libraryMode: LibraryMode = .songs { didSet { defaults.set(libraryMode.rawValue,forKey: "libraryMode") } }
    /// 全屏歌词
    public var showStage = false
    /// 换界面语言时加一：根视图按它重建，所有文字重新过一遍 L10n
    public var languageRevision = 0
    public var stageKaraoke = false
    public var lyricsDisplay = LyricsDisplay() {
        didSet { if let data = try? JSONEncoder().encode(lyricsDisplay) { defaults.set(data, forKey: "lyrics-display") } }
    }
    /// 卡拉 OK 字幕样式（和 Windows 同一套字段，存成同样的 JSON）
    public var karaokeStyle = KaraokeStyle.macOSDefault {
        didSet { if let data = try? JSONEncoder().encode(karaokeStyle) { defaults.set(data, forKey: "karaoke-style") } }
    }
    public var importedLyricFonts: [String] = [] {
        didSet { defaults.set(importedLyricFonts, forKey: "lyrics-imported-fonts") }
    }

    /// 振假名开关和注法。存在偏好里，歌词面板和全屏歌词共用
    public var showFurigana: Bool {
        didSet { defaults.set(showFurigana, forKey: Keys.furigana) }
    }
    public var furiganaMode: FuriganaMode {
        didSet { defaults.set(furiganaMode.rawValue, forKey: Keys.furiganaMode) }
    }
    /// 当前这首每行的注音（utteranceId → 注音段）。开关关着、或者没有分词词典时是空的
    public private(set) var furigana: [Int64: [Ruby]] = [:]
    /// 振假名取不到的原因（多半是没有分词词典）
    public private(set) var furiganaError: String?
    /// 振假名取不到是因为这台电脑上没有分词词典。从别的电脑只拷了 corpus.db 时就是这样：
    /// 词典在语料库目录的 sudachi/ 里，没跟着过来。这半句话和 Rust 的 `NO_DICTIONARY` 是同一句
    public var furiganaNeedsDictionary: Bool { furiganaError?.contains("找不到 Sudachi 词典") == true }
    /// 正在从歌词页下载分词词典
    public private(set) var furiganaDictionaryDownloading = false
    /// 下载进度（0…1，不知道总量时为 nil）和阶段（downloading / extracting / tokenizing）
    public private(set) var furiganaDictionaryProgress: Double?
    public private(set) var furiganaDictionaryStage = ""
    /// 下载词典失败的原因
    public private(set) var furiganaDictionaryError: String?

    /// 词典页的「试查」预先填进去的字（冒烟截图用）
    public var lookupSeed = ""
    /// 词典库被别处改过（冒烟导入），词典页据此重读
    public var dictionaryVersion = 0
    /// 打开 ⌘K 时预先填进去的字（冒烟截图用）
    public var quickSearchSeed = ""
    /// 收藏、播放记录变了就加一，首页据此重读
    public var homeVersion = 0
    public private(set) var libraryGeneration = 0
    public private(set) var tracksRevision = 0
    public private(set) var homeSummary: HomeSummary?
    public private(set) var homeCardsToday: Int?
    public private(set) var corpusStatus: CorpusStatus?
    /// 别处要求打开设置页并定位到指定分类（例如状态点「N 首没分词」→ 语料处理）
    public var requestedSettingsCategory: String?
    public private(set) var searchSuggestions: [WordFrequency] = []
    private var suggestionsRevision: [Int]?
    public var appearance: AppAppearance {
        didSet { defaults.set(appearance.rawValue, forKey: Keys.appearance) }
    }
    public var flowingCoverBackground: Bool {
        didSet { defaults.set(flowingCoverBackground, forKey: Keys.flowingCoverBackground) }
    }
    /// 右边的歌词栏。启动时关着（还没有歌，开着只是一块空白）；第一次有歌开始放时自动打开
    public var showLyrics = false
    public var searchRequest: SearchRequest?
    public var errorMessage: String?
    public var notice: String?
    public private(set) var isDemo = false
    public var pendingCreationURL: URL?
    public let player: PlayerModel
    public var stageCoverBlur: Bool {
        didSet { defaults.set(stageCoverBlur, forKey: "player-stage-cover-blur") }
    }
    public var stageBlurRadius: Double {
        didSet { defaults.set(stageBlurRadius, forKey: "player-stage-blur-radius") }
    }
    public var autoCheckNewSongs: Bool { didSet { defaults.set(autoCheckNewSongs, forKey: "autoCheckNewSongs") } }
    public var dailyGoalMinutes: Double { didSet { defaults.set(dailyGoalMinutes, forKey: "dailyGoalMinutes") } }
    public var karaokeLyrics: Bool {
        didSet { defaults.set(karaokeLyrics, forKey: "player-karaoke-lyrics") }
    }
    /// Shared with ImportView so smoke exercises the model actually displayed in the window.
    public private(set) var importer = ImportModel()
    public private(set) var library: LibraryModel
    /// 来源文件夹（#60）
    public private(set) var sources = LibrarySourcesModel()

    @ObservationIgnored private let defaults: UserDefaults
    @ObservationIgnored private let openClient: @Sendable (URL) async throws -> any CorpusCalling

    public var audioRoots: [String] {
        didSet {
            defaults.set(audioRoots, forKey: Keys.audioRoots)
            let roots = audioRoots
            let current = client
            Task {
                do { try await current?.setAudioRoots(roots) }
                catch { errorMessage = error.localizedDescription }
            }
        }
    }

    private enum Keys {
        static let appearance = "appearance"
        static let flowingCoverBackground = "flowingCoverBackground"
        static let library = "libraryFolder"
        static let database = "libraryDatabase"
        static let audioRoots = "audioRoots"
        static let furigana = "furigana"
        static let furiganaMode = "furiganaMode"
    }

    /// 具体的 Rust 客户端。首页、词典、刮削、分析存档这些只有真库才有的功能走它；
    /// 能替换成测试替身的那部分走 `client`（`CorpusCalling`）
    public var core: CorpusClient? { client as? CorpusClient }

    public init(
        defaults: UserDefaults = .standard,
        client: (any CorpusCalling)? = nil,
        playbackEngine: (any PlaybackEngine)? = nil,
        openClient: @escaping @Sendable (URL) async throws -> any CorpusCalling = { db in
            let core = try await Task.detached { try CorpusCore(databaseURL: db) }.value
            return CorpusClient(core: core)
        }
    ) {
        self.defaults = defaults
        updates = UpdateModel(defaults: defaults, client: client as? any UpdateCalling)
        scopes = SubcorpusStore(defaults: defaults)
        libraryMode = LibraryMode(rawValue: defaults.string(forKey: "libraryMode") ?? "") ?? .songs
        self.client = client
        library = LibraryModel(client: client as? any LibraryCalling, defaults: defaults)
        self.openClient = openClient
        player = PlayerModel(engine: playbackEngine, defaults: defaults)
        appearance = AppAppearance(rawValue: defaults.string(forKey: Keys.appearance) ?? "") ?? .system
        flowingCoverBackground = defaults.object(forKey: Keys.flowingCoverBackground) as? Bool ?? true
        stageCoverBlur = defaults.object(forKey: "player-stage-cover-blur") as? Bool ?? true
        let blur = defaults.object(forKey: "player-stage-blur-radius") as? NSNumber
        let radius = blur?.doubleValue ?? 64
        stageBlurRadius = radius.isFinite ? min(120, max(20, radius)) : 64
        autoCheckNewSongs = defaults.object(forKey: "autoCheckNewSongs") as? Bool ?? true
        let goal = defaults.object(forKey: "dailyGoalMinutes") as? Double ?? 30
        dailyGoalMinutes = goal.isFinite ? min(180, max(5, goal.rounded())) : 30
        karaokeLyrics = defaults.object(forKey: "player-karaoke-lyrics") as? Bool ?? true
        audioRoots = defaults.stringArray(forKey: Keys.audioRoots) ?? []
        showFurigana = defaults.bool(forKey: Keys.furigana)
        furiganaMode = FuriganaMode(rawValue: defaults.string(forKey: Keys.furiganaMode) ?? "") ?? .kanji
        if let data = defaults.data(forKey: "lyrics-display"), var display = try? JSONDecoder().decode(LyricsDisplay.self, from: data) {
            display.normalize(); lyricsDisplay = display
        }
        importedLyricFonts = defaults.stringArray(forKey: "lyrics-imported-fonts") ?? []
        if let data = defaults.data(forKey: "karaoke-style") {
            let saved = KaraokeStyle.decode(data)
            if !defaults.bool(forKey: "karaoke-macos-palette-migrated"), saved.matchingPreset == .plain {
                karaokeStyle = saved.applyingMacOSDefault
                if let migrated = try? JSONEncoder().encode(karaokeStyle) {
                    defaults.set(migrated, forKey: "karaoke-style")
                }
            } else {
                karaokeStyle = saved
            }
        }
        defaults.set(true, forKey: "karaoke-macos-palette-migrated")
        player.app = self
        sources = makeSources(client)
    }

    public static var defaultLibraryFolder: URL {
        FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
            .appendingPathComponent("JPOP Corpus Tool", isDirectory: true)
    }

    public var databaseToRestore: URL? {
        let savedName = defaults.string(forKey: Keys.database) ?? Self.defaultDatabaseName
        if let saved = defaults.string(forKey: Keys.library) {
            let folder = URL(fileURLWithPath: saved, isDirectory: true)
            if Self.hasDatabase(in: folder, named: savedName) { return folder.appendingPathComponent(savedName) }
        }
        if Self.hasDatabase(in: Self.defaultLibraryFolder) {
            return Self.defaultLibraryFolder.appendingPathComponent(Self.defaultDatabaseName)
        }
        return nil
    }

    public func restore() async {
        guard let database = databaseToRestore else { return }
        await openExisting(folder: database.deletingLastPathComponent(), database: database.lastPathComponent)
    }

    public func startupCoverPaths(for database: URL) -> [String] {
        guard let saved = defaults.stringArray(forKey: "startupCoverPaths"), saved.first == database.standardizedFileURL.path else {
            return []
        }
        return Array(saved.dropFirst())
    }

    public func saveStartupCoverPaths(_ paths: [String], for database: URL) {
        defaults.set([database.standardizedFileURL.path] + paths, forKey: "startupCoverPaths")
    }

    private static func hasDatabase(in folder: URL, named name: String = "corpus.db") -> Bool {
        var isDirectory: ObjCBool = false
        return FileManager.default.fileExists(atPath: folder.appendingPathComponent(name).path, isDirectory: &isDirectory)
            && !isDirectory.boolValue
    }

    /// Selecting a non-library folder requests confirmation; only the explicit create action creates it.
    /// 选库时可以选文件夹，也可以直接选里面的 `corpus.db`（打开的仍是它所在的整个文件夹：
    /// 音频、raw/、词典都按这个目录找）
    public func selectLibrary(picked url: URL) async {
        do {
            let location = try Self.libraryLocation(forPicked: url)
            if location.database == Self.defaultDatabaseName {
                await selectLibrary(folder: location.folder)
            } else {
                // 直接选的数据库文件：它就在那儿，不用问要不要新建
                errorMessage = nil
                pendingCreationURL = nil
                await openExisting(folder: location.folder, database: location.database)
            }
        } catch { errorMessage = error.localizedDescription }
    }

    public struct LibraryPickError: LocalizedError, Equatable {
        public let errorDescription: String?
    }

    /// 选中的东西对应哪个库：选文件夹就是里面的 corpus.db；选数据库文件就用它，不管叫什么名字。
    /// 音频、raw/、词典都按数据库所在的文件夹找
    public static func libraryLocation(forPicked url: URL) throws -> (folder: URL, database: String) {
        var isDirectory: ObjCBool = false
        if FileManager.default.fileExists(atPath: url.path, isDirectory: &isDirectory), isDirectory.boolValue {
            return (url, defaultDatabaseName)
        }
        let ext = url.pathExtension.lowercased()
        if ["db", "sqlite", "sqlite3", "db3"].contains(ext) {
            // corpus.db-wal / -shm 这类附属文件不是库本身
            return (url.deletingLastPathComponent(), url.lastPathComponent)
        }
        throw LibraryPickError(errorDescription: "「\(url.lastPathComponent)」不是语料库：请选语料库文件夹，或其中的数据库文件（.db）")
    }

    public static func libraryFolder(forPicked url: URL) throws -> URL {
        try libraryLocation(forPicked: url).folder
    }

    public func selectLibrary(folder: URL) async {
        errorMessage = nil
        if Self.hasDatabase(in: folder) {
            pendingCreationURL = nil
            await openExisting(folder: folder)
        } else {
            pendingCreationURL = folder
        }
    }

    /// The alert action passes its captured URL: dismissal may already have cleared the pending prompt.
    public func confirmCreation(in folder: URL) async {
        pendingCreationURL = nil
        await createOrOpen(folder: folder)
        if errorMessage == nil { openLibraryTool(.add) }
    }

    public func cancelCreation() { pendingCreationURL = nil }

    public func openExisting(folder: URL, database: String = "corpus.db") async {
        guard Self.hasDatabase(in: folder, named: database) else {
            errorMessage = "这个文件夹没有 \(database)：请选择已有的语料库，或确认新建一个库。"
            return
        }
        await createOrOpen(folder: folder, database: database)
    }

    /// 当前库里还在跑的长任务（导入、下载分词词典、导入词典、刮削、补歌词、曲库维护、Anki 制卡）。
    /// 这些任务绑在旧库上，换库后界面就看不到它们的进度、也停不下来，完成后的刷新还会落到新库上，
    /// 所以有任务在跑时不让换库
    public func runningJobs() async -> [String] {
        guard let client else { return [] }
        var names: [String] = []
        if importer.scanning { names.append("扫描导入文件") }
        if importer.installingDictionary { names.append("安装分词词典") }
        if sources.busy != nil { names.append("曲库维护") }
        // 不写成 `a || (try? await …)`：|| 的右边是不支持 async 的自动闭包
        let importRunning = (try? await client.importProgress())?.running == true
        if importer.importing || importRunning { names.append("导入") }
        let tokenizerRunning = (try? await client.tokenizerProgress())?.running == true
        if importer.downloading || tokenizerRunning { names.append("下载分词词典") }
        if let core {
            if (try? await core.dictImportProgress())?.running == true { names.append("导入词典") }
            if (try? await core.scrapeProgress())?.running == true { names.append("刮削") }
            if (try? await core.lyricsFillProgress())?.running == true { names.append("补逐字歌词") }
            if (try? await core.libraryProgress())?.running == true, !names.contains("曲库维护") { names.append("曲库维护") }
            if (try? await core.ankiProgress())?.running == true { names.append("Anki 制卡") }
        }
        return names
    }

    /// Explicit create-or-open semantics, used for the default folder and confirmed custom folders.
    public func createOrOpen(folder: URL, database: String = "corpus.db") async {
        errorMessage = nil
        if let blocked = await switchBlocked() {
            errorMessage = blocked
            return
        }
        let access = folder.startAccessingSecurityScopedResource()
        defer { if access { folder.stopAccessingSecurityScopedResource() } }
        do {
            let next = try await openClient(folder.appendingPathComponent(database))
            try await next.setAudioRoots(audioRoots)
            let fetched = try await next.tracks()
            // 打开新库要几秒：这期间开始的任务也要拦
            if let blocked = await switchBlocked() {
                errorMessage = blocked
                return
            }
            if client != nil { await detachLibrary() }
            libraryGeneration += 1
            homeSummary = nil
            homeCardsToday = nil
            corpusStatus = nil
            searchSuggestions = []
            suggestionsRevision = nil
            client = next
            updates.client = next as? any UpdateCalling
            library = LibraryModel(client: next as? any LibraryCalling, defaults: defaults)
            sources = makeSources(next)
            libraryURL = folder
            databaseName = database
            importer = ImportModel()
            updateTracks(fetched)
            isDemo = false
            defaults.set(folder.path, forKey: Keys.library)
            defaults.set(database, forKey: Keys.database)
            if autoCheckNewSongs && library.client != nil { Task { await library.checkNewAudio() } }
            Task { await refreshCorpusStatus() }
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    private func switchBlocked() async -> String? {
        let jobs = await runningJobs()
        guard !jobs.isEmpty else { return nil }
        return "「\(jobs.joined(separator: "、"))」还在进行，它属于当前这个库。等它完成或先停止，再切换语料库。"
    }

    /// 换库前把旧库留在界面上的东西清掉：播放器（历史先记回旧库）、详情页的导航栈、
    /// 检索 / 分析的请求、振假名。它们里面的歌曲 id、行 id 都是旧库的
    private func detachLibrary() async {
        await player.detachLibrary()
        showStage = false
        libraryPath = []
        analysisScope = nil
        searchRequest = nil
        furigana = [:]
        furiganaError = nil
    }

    public func openDemo() async {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent("JPCorpusDemo-\(UUID().uuidString)", isDirectory: true)
        do {
            let db = try await Task.detached { try CorpusCore.writeFixture(in: dir) }.value
            await openExisting(folder: db.deletingLastPathComponent())
            if errorMessage == nil {
                isDemo = true
                defaults.removeObject(forKey: Keys.library)
            }
        } catch { errorMessage = error.localizedDescription }
    }

    public func createLibrary() async {
        await createOrOpen(folder: Self.defaultLibraryFolder)
        if errorMessage == nil { openLibraryTool(.add) }
    }

    /// 当前曲库里打开的管理工具（来源 / 整理 / 添加音乐），未打开时为 nil
    public var activeLibraryTool: LibraryTool? {
        guard section == .library, case .tool(let tool) = libraryPath.last else { return nil }
        return tool
    }

    /// 打开曲库内的管理工具视图（来源 / 整理 / 添加音乐）
    public func openLibraryTool(_ tool: LibraryTool) {
        section = .library
        libraryPath = [.tool(tool)]
    }

    /// 跳转到设置页并定位到指定分类（如 `corpus` 语料处理）
    public func openSettings(category: String) {
        requestedSettingsCategory = category
        section = .settings
    }

    /// 刷新导航栏底部状态点计数（未分词、找不到音频）
    public func refreshCorpusStatus() async {
        guard let client else {
            corpusStatus = nil
            return
        }
        let generation = libraryGeneration
        if let status = try? await client.corpusStatus(), !Task.isCancelled, generation == libraryGeneration {
            corpusStatus = status
        }
    }

    /// 来源文件夹写过库之后：曲库、首页跟着重读
    private func makeSources(_ client: (any CorpusCalling)?) -> LibrarySourcesModel {
        let model = LibrarySourcesModel(client: client as? any LibrarySourcesCalling)
        model.onChanged = { [weak self] in
            guard let self else { return }
            library.version += 1
            await reloadTracks()
        }
        return model
    }

    public func refreshSearchSuggestions() async {
        guard let core else { return }
        let revision = [libraryGeneration, tracksRevision, library.version]
        guard suggestionsRevision != revision else { return }
        do {
            let words = try await core.wordFrequency()
            guard !Task.isCancelled, revision == [libraryGeneration, tracksRevision, library.version] else { return }
            searchSuggestions = words
            suggestionsRevision = revision
        } catch {
            guard !Task.isCancelled, libraryGeneration == revision[0] else { return }
            errorMessage = error.localizedDescription
        }
    }

    public func refreshHomeSummary() async {
        guard let core else { return }
        let generation = libraryGeneration
        do {
            let summary = try await core.homeSummary()
            guard !Task.isCancelled, generation == libraryGeneration else { return }
            homeSummary = summary
        } catch {
            guard !Task.isCancelled, generation == libraryGeneration else { return }
            errorMessage = error.localizedDescription
        }
    }

    public func refreshHomeCards() async {
        guard let core else { return }
        let generation = libraryGeneration
        let since = Int64(Calendar.current.startOfDay(for: Date()).timeIntervalSince1970 * 1000)
        let count = try? await core.ankiNotesSince(since)
        guard !Task.isCancelled, generation == libraryGeneration else { return }
        homeCardsToday = count
    }

    public func reloadTracks() async {
        guard let client else { return }
        do {
            updateTracks(try await client.tracks())
            await refreshCorpusStatus()
        } catch { errorMessage = error.localizedDescription }
    }

    private func updateTracks(_ tracks: [Track]) {
        self.tracks = tracks
        tracksRevision += 1
        tracksById = Dictionary(tracks.map { ($0.id, $0) }, uniquingKeysWith: { a, _ in a })
        player.refreshMetadata(tracks)
    }

    public func track(_ id: String) async throws -> Track? {
        if let known = tracksById[id] { return known }
        return try await client?.track(id)
    }

    /// 读当前这首的振假名。换歌、开关、换注法时调（ContentView 里按这三样做 task 的 id）
    public func loadFurigana() async {
        await loadFurigana(keepShown: false)
    }

    /// 改了读音之后重新取（#63）：旧注音先留着，新的到了再换，免得整首闪一下
    public func refreshFurigana() async {
        await loadFurigana(keepShown: true)
    }

    private func loadFurigana(keepShown: Bool) async {
        if !keepShown { furigana = [:] }
        furiganaError = nil
        guard showFurigana, let songId = player.track?.id, let core else { return }
        let mode = furiganaMode
        do {
            let lines = try await core.lyricsFurigana(songId, mode: mode)
            // 快速换歌时旧请求可能后到：别拿上一首的注音盖掉这一首的
            guard showFurigana, player.track?.id == songId, furiganaMode == mode, self.core === core else { return }
            furigana = Dictionary(lines.map { ($0.utteranceId, $0.rubies) }, uniquingKeysWith: { a, _ in a })
        } catch {
            guard player.track?.id == songId, self.core === core else { return }
            furiganaError = error.localizedDescription
        }
    }

    /// 在歌词页直接下载分词词典（43MB，解开 207MB），装好后重新取这首的注音。
    /// 以前只有导入页能下，开着振假名却看不到注音时，用户找不到原因也找不到入口
    public func downloadFuriganaDictionary() async {
        guard !furiganaDictionaryDownloading, let client else { return }
        furiganaDictionaryDownloading = true
        furiganaDictionaryError = nil
        furiganaDictionaryProgress = nil
        furiganaDictionaryStage = "downloading"
        defer {
            furiganaDictionaryDownloading = false
            furiganaDictionaryProgress = nil
        }
        do {
            try await client.tokenizerDownload()
            while true {
                let progress = try await client.tokenizerProgress()
                furiganaDictionaryProgress = progress.fraction
                if !progress.stage.isEmpty { furiganaDictionaryStage = progress.stage }
                if progress.finished {
                    if let error = progress.error {
                        furiganaDictionaryError = error
                        return
                    }
                    break
                }
                try await Task.sleep(for: .milliseconds(300))
            }
            await loadFurigana()
        } catch {
            furiganaDictionaryError = error.localizedDescription
        }
    }

    /// 去曲库页的某个详情页（从别处来时先清掉原来的栈）
    public func show(_ route: LibraryRoute) {
        if section != .library {
            libraryPath = []
            section = .library
        }
        if libraryPath.last != route { libraryPath.append(route) }
    }

    /// 按 id 放一首歌（首页、搜索结果只有 id）。
    /// `queue` 是界面上这一组歌（专辑、歌手作品、曲库列表、检索结果），放完这首按顺序接着放
    public func play(songId: String, at: Double? = nil, source: String = "library", queue: [Track]? = nil) async {
        do {
            // 不写成 `listed ?? await track(id)`：?? 的右边是不支持 async 的自动闭包
            var found = queue?.first(where: { $0.id == songId })
            if found == nil { found = try await self.track(songId) }
            guard let track = found else { return }
            showLyrics = true
            await player.open(track, at: at, autoplay: true, source: source, queue: queue)
        } catch {
            errorMessage = error.localizedDescription
        }
    }

    /// 检索结果里出现的歌，按第一次出现的顺序排成队列（曲库里找不到的跳过）
    public func queue(songIds: [String]) -> [Track] {
        var seen = Set<String>()
        return songIds.compactMap { id in seen.insert(id).inserted ? tracksById[id] : nil }
    }

    /// 跳到检索页查一个词
    public func search(_ keyword: String, field: MatchField = .lemma) {
        searchRequest = SearchRequest(keyword: keyword, field: field)
        section = .search
    }
}
