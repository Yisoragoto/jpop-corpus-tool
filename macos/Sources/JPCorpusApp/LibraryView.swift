import JPCorpusModel
import JPCore
import SwiftUI

// 自管页面栈，避免详情接管正文外的播放条与歌词检查器。
@MainActor
struct LibraryView: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        if let route = app.libraryPath.last {
            Group {
                switch route {
                case .song(let id): SongDetailView(songId: id)
                case .album(let album): AlbumDetailView(album: album)
                case .person(let id): PersonDetailView(personId: id)
                case .tool(.sources): LibrarySourcesPage()
                case .tool(.tidy): ScrapeView()
                case .tool(.add): ImportView()
                }
            }
            .id(route)
            .safeAreaInset(edge: .top, spacing: 0) {
                HStack(spacing: 12) {
                    BackBar(title: backTitle) { if !app.libraryPath.isEmpty { app.libraryPath.removeLast() } }
                    if case .tool = route {
                        Spacer(minLength: 0)
                        LibraryToolButtons()
                            .padding(.trailing, 20)
                    }
                }
            }
        } else { LibraryRoot() }
    }

    /// 返回到哪：上一层是详情就说是专辑还是音乐人，否则回曲库
    private var backTitle: String {
        let path = app.libraryPath
        guard path.count > 1 else { return "曲库" }
        switch path[path.count-2] {
        case .song: return "返回歌曲"
        case .album(let album): return album.title
        case .person: return "返回音乐人"
        case .tool(let tool): return tool.title
        }
    }
}

@MainActor
private struct LibraryRoot: View {
    @Environment(AppModel.self) private var app
    @State private var filter = ""

    var body: some View {
        Group {
            switch app.libraryMode {
            case .songs: SongTable(filter: filter).id(app.libraryGeneration)
            case .albums: AlbumGrid(filter: filter)
            case .artists: LibraryArtistBrowser(filter: filter)
            case .graph: GraphView()
            case .timeline: ReleaseTimelineView()
            case .cloud: CloudView()
            }
        }
        .safeAreaInset(edge: .top, spacing: 0) {
            VStack(spacing: 10) {
                ViewThatFits(in: .horizontal) {
                    HStack(spacing: 12) {
                        modePicker
                        Spacer(minLength: 0)
                        searchField.frame(width: 200)
                        LibraryToolButtons()
                    }
                    VStack(alignment: .leading, spacing: 8) {
                        HStack(spacing: 12) { modePicker; Spacer(minLength: 0); LibraryToolButtons() }
                        searchField
                    }
                }
            }.padding(.horizontal, 28).padding(.vertical, 10)
        }
        .navigationTitle("曲库").navigationSubtitle("\(app.tracks.count) 首")
    }

    private var modePicker: some View {
        ScrollView(.horizontal) {
            HStack(spacing: 6) {
                ForEach(LibraryMode.allCases, id: \.self) { mode in
                    LibraryChip(title: mode == .artists ? "音乐人" : mode.rawValue, selected: app.libraryMode == mode) {
                        app.libraryMode = mode
                    }
                }
            }
        }.frame(height: 30).scrollIndicators(.never).accessibilityIdentifier("library-mode")
    }

    private var searchField: some View {
        HStack(spacing: 6) {
            Image(systemName: "magnifyingglass").foregroundStyle(.secondary)
            TextField(searchPlaceholder, text: $filter)
                .textFieldStyle(.plain).accessibilityIdentifier("library-search")
            if !filter.isEmpty {
                Button { filter = "" } label: { Image(systemName: "xmark.circle.fill").foregroundStyle(.secondary) }
                    .buttonStyle(.borderless).help("清除搜索")
            }
        }.padding(8).background(.quaternary, in: RoundedRectangle(cornerRadius: 6))
    }

    private var searchPlaceholder: String {
        switch app.libraryMode {
        case .artists: return "筛选名字"
        case .albums: return "筛选专辑 / 歌手"
        default: return "筛选歌名 / 歌手"
        }
    }
}

@MainActor
private struct SongTable: View {
    @Environment(AppModel.self) private var app
    let filter: String
    @State private var sort: LibrarySongSort = .title
    @State private var descending = false
    @State private var lyricsOnly = false

    @State private var rows: [Track]?

    private struct Query: Equatable, Sendable {
        let revision: Int
        let needle: String
        let sort: LibrarySongSort
        let descending: Bool
        let lyricsOnly: Bool
    }

    private var query: Query {
        Query(revision: app.tracksRevision, needle: filter.trimmingCharacters(in: .whitespacesAndNewlines),
              sort: sort, descending: descending, lyricsOnly: lyricsOnly)
    }

    var body: some View {
        let songs = rows ?? []
        let query = query
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 24) {
                LibraryHero(title: "歌曲", kind: "资料库", subtitle: "\(app.tracks.count) 首",
                            imagePath: app.tracks.first(where: { !$0.coverPath.isEmpty })?.coverPath ?? "") {
                    LibraryPlayButton(disabled: songs.isEmpty) {
                        if let first = songs.first { Task { await app.play(songId: first.id, queue: songs) } }
                    }
                }
                HStack(spacing: 6) {
                    LibraryChip(title: "全部", selected: !lyricsOnly) { lyricsOnly = false }
                    LibraryChip(title: "有歌词", selected: lyricsOnly) { lyricsOnly = true }
                    Spacer()
                    Text("\(songs.count) 首").font(.app(.caption)).foregroundStyle(.secondary)
                }.padding(.horizontal, 28)
                LibrarySongSortChips(sort: $sort, descending: $descending).padding(.horizontal, 28)
                if rows == nil {
                    ProgressView().frame(maxWidth: .infinity, minHeight: 160)
                } else if songs.isEmpty {
                    if filter.isEmpty && !lyricsOnly {
                        VStack(spacing: 12) {
                            ContentUnavailableView("曲库是空的", systemImage: "music.note",
                                                   description: Text("选择音乐文件夹或把音频拖进窗口就能导入"))
                            Button { app.openLibraryTool(.add) } label: {
                                Label("添加音乐", systemImage: "plus")
                            }
                            .buttonStyle(.borderedProminent)
                        }
                        .frame(maxWidth: .infinity)
                    } else {
                        ContentUnavailableView("没有匹配的歌", systemImage: "music.note")
                    }
                } else { TrackList(tracks: songs, showArtist: true).padding(.horizontal, 28) }
            }.padding(.bottom, 28)
        }
        .clearScrollBackground()
        .task(id: query) {
            do {
                if !query.needle.isEmpty { try await Task.sleep(for: .milliseconds(100)) }
                let result = try await Self.filterTracks(app.tracks, using: query)
                try Task.checkCancellation()
                rows = result
            } catch {
                // SwiftUI cancels the previous search when the input changes.
            }
        }
    }

    private nonisolated static func filterTracks(_ tracks: [Track], using query: Query) async throws -> [Track] {
        try Task.checkCancellation()
        let filtered = tracks.filter { track in
            (!query.lyricsOnly || track.lineCount > 0) && (query.needle.isEmpty
                || track.title.localizedCaseInsensitiveContains(query.needle)
                || track.artist.localizedCaseInsensitiveContains(query.needle)
                || track.album.localizedCaseInsensitiveContains(query.needle))
        }
        try Task.checkCancellation()
        let sorted = query.sort.sorted(filtered, descending: query.descending)
        try Task.checkCancellation()
        return sorted
    }
}

@MainActor
struct FavoriteMenuItem: View {
    @Environment(AppModel.self) private var app
    let songId: String
    @State private var favorite: Bool?

    var body: some View {
        Button(favorite.map { $0 ? "取消收藏" : "收藏" } ?? "收藏 / 取消收藏") {
            Task {
                guard let client = app.core else { return }
                favorite = try? await client.toggleFavorite(song: songId)
                app.homeVersion += 1
            }
        }
        .task { favorite = try? await app.core?.isFavorite(song: songId) }
    }
}

private enum AlbumSort: String, CaseIterable {
    case newest = "最新在前", title = "专辑", artist = "歌手"
}

@MainActor
private struct AlbumGrid: View {
    @Environment(AppModel.self) private var app
    let filter: String
    @State private var albums: [Album] = []
    @State private var loading = true
    @State private var sort: AlbumSort = .newest

    private var rows: [Album] {
        let needle = filter.trimmingCharacters(in: .whitespacesAndNewlines)
        return albums.filter {
            needle.isEmpty || $0.title.localizedCaseInsensitiveContains(needle) || $0.albumArtist.localizedCaseInsensitiveContains(needle)
        }.sorted { a, b in
            if sort == .newest && a.year != b.year { return a.year > b.year }
            if sort == .artist && a.albumArtist != b.albumArtist {
                return a.albumArtist.compare(b.albumArtist, locale: Locale(identifier: "ja")) == .orderedAscending
            }
            let order = a.title.compare(b.title, locale: Locale(identifier: "ja"))
            return order == .orderedSame ? a.id < b.id : order == .orderedAscending
        }
    }

    var body: some View {
        let items = rows
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 28) {
                LibraryHero(title: "专辑", kind: "资料库", subtitle: "\(albums.count) 张专辑",
                            imagePath: items.first?.artworkPath ?? "", placeholder: "square.stack") { EmptyView() }
                Group {
                    if loading { ProgressView("加载中…").frame(maxWidth: .infinity) }
                    else if items.isEmpty {
                        ContentUnavailableView(filter.isEmpty ? "还没有专辑信息" : "没有匹配的专辑", systemImage: "square.stack")
                    } else {
                        if filter.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty { newestShelf }
                        HStack(spacing: 6) {
                            ForEach(AlbumSort.allCases, id: \.self) { order in
                                LibraryChip(title: order.rawValue, selected: sort == order) { sort = order }
                            }
                            Spacer()
                            Text("\(items.count) 张").font(.app(.caption)).foregroundStyle(.secondary)
                        }
                        LazyVGrid(columns: LibraryAppearance.columns, alignment: .leading, spacing: 22) {
                            ForEach(items) { album in albumTile(album) }
                        }
                    }
                }.padding(.horizontal, 28)
            }.padding(.bottom, 28)
        }
        .clearScrollBackground()
        .task(id: "\(app.tracks.count)-\(app.library.version)") {
            loading = true
            defer { loading = false }
            do { albums = try await app.core?.albums() ?? [] }
            catch { app.errorMessage = error.localizedDescription }
        }
    }

    private var newestShelf: some View {
        VStack(alignment: .leading, spacing: 12) {
            SectionHeader(title: "专辑", detail: "最新在前")
            ScrollView(.horizontal) {
                LazyHStack(alignment: .top, spacing: 14) {
                    ForEach(Array(albums.sorted { $0.year == $1.year ? $0.id < $1.id : $0.year > $1.year }.prefix(12))) { album in
                        albumTile(album, size: 148)
                    }
                }.padding(.vertical, 6)
            }.frame(height: 200).scrollIndicators(.never)
        }
    }

    private func albumTile(_ album: Album, size: CGFloat = 140) -> some View {
        CoverTile(coverPath: album.artworkPath, title: album.title.isEmpty ? "（无题）" : album.title,
                  subtitle: [LibraryIndex.albumOwner(album.albumArtist), String(album.year.prefix(4)), "\(album.trackCount) 首"]
                    .filter { !$0.isEmpty }.joined(separator: " · "), size: size, placeholder: "square.stack") {
            app.show(.album(album))
        }
    }
}

@MainActor
struct AlbumDetailView: View {
    @Environment(AppModel.self) private var app
    let album: Album
    @State private var tracks: [Track] = []
    @State private var loading = true

    var body: some View {
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 24) {
                LibraryHero(title: album.title.isEmpty ? "（无题）" : album.title, kind: "专辑", subtitle: subtitle,
                            imagePath: album.artworkPath, placeholder: "square.stack") {
                    LibraryPlayButton(disabled: tracks.isEmpty) {
                        let queue = tracks
                        if let first = queue.first { Task { await app.play(songId: first.id, queue: queue) } }
                    }
                }
                Group {
                    if loading { ProgressView("加载中…").frame(maxWidth: .infinity) }
                    else if tracks.isEmpty { ContentUnavailableView("没有作品记录", systemImage: "music.note") }
                    else { TrackList(tracks: tracks, showArtist: true) }
                }.padding(.horizontal, 28)
            }.padding(.bottom, 28)
        }
        .clearScrollBackground().navigationTitle(album.title)
        .task(id: "\(album.id)-\(app.library.version)") {
            loading = true
            defer { loading = false }
            do { tracks = try await app.core?.albumTracks(album.id) ?? [] }
            catch { app.errorMessage = error.localizedDescription }
        }
    }

    private var subtitle: String {
        [album.albumArtist, String(album.year.prefix(4)), "\(album.trackCount) 首", formatListening(album.totalDurationSec)]
            .filter { !$0.isEmpty }.joined(separator: " · ")
    }
}
