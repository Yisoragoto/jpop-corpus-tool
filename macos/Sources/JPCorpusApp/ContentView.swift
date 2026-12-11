import JPCorpusModel
import JPCore
import Combine
import SwiftUI
import UniformTypeIdentifiers

@MainActor
struct ContentView: View {
    @Environment(AppModel.self) private var app
    @Environment(\.openWindow) private var openWindow
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    @Binding var opening: Bool
    let restored: Bool
    private let startupSnapshot: StartupCoverCache.Snapshot?
    @State private var coverGeneration: Int?
    @State private var coverPaths: [String] = []
    @State private var preparedCovers = false
    @State private var startupCoverPaths: [String] = []
    @State private var startupDatabase: URL?

    init(opening: Binding<Bool>, restored: Bool, startupSnapshot: StartupCoverCache.Snapshot?) {
        _opening = opening
        self.restored = restored
        self.startupSnapshot = startupSnapshot
        _startupCoverPaths = State(initialValue: opening.wrappedValue ? startupSnapshot?.paths ?? [] : [])
        _startupDatabase = State(initialValue: opening.wrappedValue ? startupSnapshot?.database : nil)
    }

    private var database: URL? {
        app.libraryURL?.appendingPathComponent(app.databaseName).standardizedFileURL
    }

    private var coverDatabase: URL? {
        database ?? (opening && !restored ? startupDatabase : nil)
    }

    private var visibleCoverPaths: [String] {
        if coverGeneration == app.libraryGeneration && (preparedCovers || !coverPaths.isEmpty) {
            return coverPaths
        }
        return startupDatabase == coverDatabase ? startupCoverPaths : []
    }

    private var startupAnimation: Animation? {
        reduceMotion ? nil : .easeInOut(duration: 0.62)
    }

    private var showsCoverWall: Bool {
        app.flowingCoverBackground && !visibleCoverPaths.isEmpty && (opening || (app.section == .home && !app.showStage && !app.visualizations.cloudPresent))
    }

    private var splashCanFade: Bool {
        restored && (reduceMotion || app.client == nil || !app.flowingCoverBackground || showsCoverWall || preparedCovers)
    }
    /// 主窗口处在（或正要进入）全屏
    @State private var fullScreen = false
    @State private var splitWidth: CGFloat = 0

    private var lyricsMinimumWidth: CGFloat {
        min(420, max(280, splitWidth * 0.18))
    }

    var body: some View {
        @Bindable var app = app
        Group {
            if app.client == nil {
                WelcomeView()
            } else {
                AppShell {
                    // A right-hand split keeps native window inspector collapse animations out of playback layout.
                    HSplitView {
                        Group {
                            switch app.section {
                            case .home: HomeView()
                            case .search: SearchView()
                            case .library: LibraryView()
                            case .analysis: AnalysisView()
                            case .anki: AnkiView()
                            case .dictionaries: DictionaryView()
                            case .settings: SettingsView(embedded: true)
                            }
                        }
                        .frame(maxWidth: .infinity, maxHeight: .infinity)
                        .safeAreaInset(edge: .top) {
                            MediaHealthBanner()
                            if let notice = app.notice {
                                HStack { Text(notice).font(.app(.callout)); Spacer(); Button { app.notice = nil } label: { Image(systemName: "xmark") }.buttonStyle(.borderless) }.padding(10).glassCard().padding(.horizontal,12)
                            }
                        }
                        // 播放条是浮在正文下方的一张玻璃卡片。只挂在正文这一栏：
                        // 挂在整个分栏视图上时，各栏不会给它让位，卡片会盖住侧栏底部和正文最后几行
                        .safeAreaInset(edge: .bottom, spacing: 0) {
                            PlayerBar()
                                .onPreferenceChange(PlayerBarHeightKey.self) { height in
                                    if SmokeRun.isEnabled { SmokeRun.playerBarHeight = height }
                                }
                                .padding(.horizontal, 12)
                                .padding(.bottom, 10)
                                .padding(.top, 4)
                        }
                        // 词云页由 AppShell 在正文后面铺照片底，这层毛玻璃在正文里面，会盖住它，所以词云页不画
                        .background {
                            if !showsCoverWall && !CloudBackdropStore.coversPage(app) {
                                GlassBackground(material: .underWindowBackground).ignoresSafeArea()
                            }
                        }
                        .toolbarBackground(.hidden, for: .windowToolbar)
                        .sheet(isPresented: $app.showQuickSearch) {
                            QuickSearchView()
                        }
                        .toolbar {
                            ToolbarItem(placement: .primaryAction) {
                                Button {
                                    app.showLyrics.toggle()
                                } label: {
                                    Label("歌词", systemImage: "quote.bubble")
                                }
                                .help("显示 / 隐藏歌词面板（⌘Y）")
                            }
                        }
                        if app.showLyrics && !app.showStage && !app.visualizations.cloudPresent {
                            LyricsPanel()
                                .frame(minWidth: lyricsMinimumWidth, idealWidth: max(340, lyricsMinimumWidth + 40),
                                       maxWidth: 520, maxHeight: .infinity)
                        }
                    }
                    .onGeometryChange(for: CGFloat.self, of: { $0.size.width }) { splitWidth = $0 }
                }
                .background {
                    if !showsCoverWall { GlassBackground(material: .sidebar).ignoresSafeArea() }
                }
                // 拖进主窗口：文件夹或音频文件直接进入「曲库 › 添加音乐」扫描（来源页挂载时留给它自己接）
                .dropDestination(for: URL.self) { urls, _ in
                    guard app.activeLibraryTool != .sources, let client = app.client else { return false }
                    let fileURLs = urls.filter(\.isFileURL)
                    guard !fileURLs.isEmpty else { return false }
                    app.openLibraryTool(.add)
                    Task { await app.importer.scan(fileURLs, client: client) }
                    return true
                }
            }
        }
        .opacity(opening ? 0 : 1)
        .offset(y: opening && !reduceMotion ? 8 : 0)
        .animation(startupAnimation, value: opening)
        .allowsHitTesting(!opening)
        .accessibilityHidden(opening)
        .background {
            ZStack {
                Color(white: 0.08).opacity(opening ? 1 : 0)
                if app.flowingCoverBackground && !visibleCoverPaths.isEmpty {
                    let seed = startupSnapshot?.database == coverDatabase ? startupSnapshot?.images : nil
                    FlowingCoverBackground(paths: visibleCoverPaths, active: showsCoverWall, initialImages: seed ?? [:])
                        .id(coverDatabase)
                }
            }
            .ignoresSafeArea()
            .allowsHitTesting(false)
            .animation(startupAnimation, value: opening)
            .animation(opening && !reduceMotion ? .easeOut(duration: 0.28) : nil, value: showsCoverWall)
        }
        .overlay {
            if opening {
                HStack(spacing: 18) {
                    Image(systemName: "music.quarternote.3")
                        .font(.appSystem(size: 42, weight: .light))
                    VStack(alignment: .leading, spacing: 6) {
                        Text("JPOP Corpus").font(.app(.largeTitle).weight(.semibold))
                        Text("正在打开语料库…").foregroundStyle(.white.opacity(0.8))
                    }
                }
                .padding(22)
                .foregroundStyle(.white)
                .background(.black.opacity(0.65), in: RoundedRectangle(cornerRadius: 16))
                .allowsHitTesting(false)
                .transition(.opacity.combined(with: .offset(y: -8)))
            }
        }
        .animation(startupAnimation, value: opening)
        .task {
            guard opening, startupCoverPaths.isEmpty, app.flowingCoverBackground, let saved = app.databaseToRestore?.standardizedFileURL else { return }
            startupDatabase = saved
            await CoverWallArtwork.load(paths: app.startupCoverPaths(for: saved), resolve: { $0 }) { paths, _ in
                guard opening, !preparedCovers, database == nil || database == saved else { return }
                startupCoverPaths = paths
            }
        }
        .task(id: [app.libraryGeneration, app.tracksRevision, app.flowingCoverBackground ? 1 : 0,
                   app.section == .home ? 1 : 0]) {
            guard app.flowingCoverBackground, app.section == .home, let client = app.client else { return }
            let generation = app.libraryGeneration
            if coverGeneration != generation {
                coverGeneration = generation
                coverPaths = []
                preparedCovers = false
            }
            guard let database else { return }
            await CoverWallArtwork.load(paths: app.tracks.map(\.coverPath),
                                        resolve: { try? await client.resolveMedia($0) }) { paths, complete in
                if complete || paths.count > visibleCoverPaths.count { coverPaths = paths }
                if complete {
                    preparedCovers = true
                    startupCoverPaths = []
                    // Keep a small runway for the next launch. The active catalog includes every valid cover.
                    app.saveStartupCoverPaths(Array(paths.prefix(24)), for: database)
                }
            }
            guard !Task.isCancelled, coverGeneration == generation, preparedCovers else { return }
            await StartupCoverCache.refresh(for: database, using: coverPaths)
        }
        .task(id: restored) {
            guard restored, opening else { return }
            try? await Task.sleep(for: .milliseconds(1800))
            guard !Task.isCancelled else { return }
            finishOpening()
        }
        .task(id: splashCanFade) {
            guard opening, splashCanFade else { return }
            if !reduceMotion { try? await Task.sleep(for: .milliseconds(showsCoverWall ? 520 : 160)) }
            guard !Task.isCancelled else { return }
            finishOpening()
        }
        .modifier(LibraryPickerHost())
        .background(GlassWindowConfigurator())
        .background(WindowReader { window in
            MainWindow.window = window
            fullScreen = window?.styleMask.contains(.fullScreen) == true
        })
        .onAppear { MainWindow.open = openWindow }
        .background(PlaybackKeyboard(app: app))
        .background(UpdatePresentation())
        // 全屏歌词和 Windows 版一样是主窗口里铺满的一层：盖住侧栏、正文和播放条；
        // 工具栏收起来，免得在歌词上面露出一条按钮
        // 全屏词云：同样是盖住整个窗口的一层，在全屏歌词下面
        .overlay {
            if app.visualizations.cloudPresent, app.client != nil {
                CloudView(presenting: true)
                    .ignoresSafeArea()
                    .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.25), value: app.visualizations.cloudPresent)
        .overlay {
            if app.showStage, app.client != nil {
                LyricsStage()
                    .ignoresSafeArea()
                    .transition(.opacity)
            }
        }
        // 窗口全屏时也收起工具栏：全屏下系统给工具栏垫一块不透明的灰底（toolbarBackground(.hidden) 管不到），
        // 顶上就多一条灰带，把词云这类铺满的底图隔断。歌词面板用 ⌘Y，其余在菜单栏里
        .toolbar(app.showStage || app.visualizations.cloudPresent || fullScreen ? .hidden : .automatic, for: .windowToolbar)
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.willEnterFullScreenNotification)) { note in
            if (note.object as? NSWindow) === MainWindow.window { fullScreen = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didEnterFullScreenNotification)) { note in
            if (note.object as? NSWindow) === MainWindow.window { fullScreen = true }
        }
        .onReceive(NotificationCenter.default.publisher(for: NSWindow.didExitFullScreenNotification)) { note in
            if (note.object as? NSWindow) === MainWindow.window { fullScreen = false }
        }
        .animation(.easeInOut(duration: 0.25), value: app.showStage)
        // 从没有歌到有歌（第一次播放、试听）时打开歌词栏。之后用户自己关了，换歌不再弹出来
        .onChange(of: app.player.track?.id) { old, new in
            if old == nil, new != nil, !app.showLyrics { app.showLyrics = true }
        }
        // 界面字体选的是自带或导入的字体：启动时先注册，名字才认得出来
        .task(id: app.core != nil) { await AppFontLoader.registerIfNeeded(app) }
        .task(id: "\(app.player.track?.id ?? "")|\(app.showFurigana)|\(app.furiganaMode.rawValue)") {
            await app.loadFurigana()
        }
        .alert("出错了", isPresented: Binding(get: { app.errorMessage != nil }, set: { if !$0 { app.errorMessage = nil } })) {
            Button("好") { app.errorMessage = nil }
        } message: {
            Text(app.errorMessage ?? "")
        }
    }
    private func finishOpening() {
        guard opening else { return }
        opening = false
    }

}

/// 还没有库的时候
@MainActor
struct WelcomeView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        VStack(spacing: 18) {
            Image(systemName: "music.quarternote.3")
                .font(.appSystem(size: 44, weight: .light))
                .foregroundStyle(.tint)
            Text("JPOP Corpus")
                .font(.app(.largeTitle).weight(.semibold))
            Text("新建一个语料库，从音乐文件夹（音频 + 同名 .lrc）导入；\n或者打开已有的语料库（选文件夹或里面的 corpus.db），Windows 版的库目录整个拷过来就能用。")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
            HStack(spacing: 12) {
                Button("新建语料库") { Task { await app.createLibrary() } }
                    .buttonStyle(.borderedProminent)
                    .controlSize(.large)
                    .help("在默认位置建库（已经有就打开它），然后去导入页")
                Button("打开已有语料库…") { app.showLibraryPicker = true }
                    .help("选语料库文件夹，或直接选里面的 corpus.db")
                    .controlSize(.large)
                Button("先看看示例") { Task { await app.openDemo() } }
                    .controlSize(.large)
            }
            Text("默认位置：\(AppModel.defaultLibraryFolder.path)")
                .font(.app(.caption))
                .foregroundStyle(.tertiary)
                .textSelection(.enabled)
        }
        .padding(40)
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .glass(.sidebar)
    }
}
