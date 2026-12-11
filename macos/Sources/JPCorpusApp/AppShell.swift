import JPCorpusModel
import JPCore
import SwiftUI

/// 导航的两种样子：左侧边栏，或者正文上方居中的一条胶囊栏
enum NavStyle: String, CaseIterable {
    case sidebar, top

    static let key = "nav.style"
    /// 没选过时用顶栏：Mac 上窗口常常不宽，顶栏把横向空间留给正文
    static let defaultStyle: NavStyle = .top
}

/// 主窗口的骨架：导航 + 正文。
///
/// 不用 NavigationSplitView：两种导航之间要能平滑地变过去。正文一直在同一个位置（只改左边距 / 上边距），
/// 页面不会因为换导航而重建；导航项在侧栏和胶囊栏里用同一个 matchedGeometryEffect 的 id，
/// 切换时每一项从竖排飞到横排，选中的高亮块也跟着滑。
@MainActor
struct AppShell<Detail: View>: View {
    @Environment(AppModel.self) private var app
    @AppStorage(NavStyle.key) private var stored: NavStyle = NavStyle.defaultStyle
    /// 真正拿来排版的样式：设置页改 AppStorage 时也要带动画，所以另存一份，在动画事务里改它
    @State private var style: NavStyle = NavStyle(rawValue: UserDefaults.standard.string(forKey: NavStyle.key) ?? "") ?? NavStyle.defaultStyle
    @State private var width: CGFloat = 1200
    @Namespace private var nav
    private let detail: Detail

    init(@ViewBuilder detail: () -> Detail) {
        self.detail = detail()
    }

    static var railWidth: CGFloat { 192 }
    static var barHeight: CGFloat { 54 }
    static var motion: Animation { .spring(response: 0.46, dampingFraction: 0.86) }

    /// 侧栏分两组，和 Windows 侧栏的顺序一致；设置单独放在最下面（顶栏里放最右边）
    struct NavGroup: Identifiable {
        let title: String
        let items: [SidebarItem]
        var id: String { title }
    }

    static var groups: [NavGroup] {
        [NavGroup(title: "媒体库", items: [.home, .search, .library, .analysis]),
         NavGroup(title: "工具", items: [.anki, .dictionaries])]
    }

    static var allItems: [SidebarItem] { groups.flatMap { $0.items } }

    var body: some View {
        detail
            .padding(.leading, style == .sidebar ? Self.railWidth : 0)
            .padding(.top, style == .top ? Self.barHeight : 0)
            // 词云页的照片底铺满整个正文区，连同顶部导航栏那一截和标题栏下面
            .background {
                if showsCloudBackdrop {
                    CloudPageBackdrop()
                        // 侧边栏样式时只铺正文那一块，侧栏的字还是按系统深浅色配的
                        .padding(.leading, style == .sidebar ? Self.railWidth : 0)
                        .ignoresSafeArea()
                }
            }
            .overlay(alignment: .topLeading) {
                Group {
                    if style == .sidebar {
                        rail
                    } else {
                        topBar
                    }
                }
                // 选中块的滑动只在导航里做
                .animation(.snappy(duration: 0.28), value: app.section)
            }
            .background {
                GeometryReader { proxy in
                    Color.clear
                        .onAppear { width = proxy.size.width }
                        .onChange(of: proxy.size.width) { _, value in width = value }
                }
            }
            .onChange(of: stored) { _, value in
                guard value != style else { return }
                withAnimation(Self.motion) { style = value }
            }
            .modifier(CloudCoverLoader())
            .toolbar {
                ToolbarItem(placement: .navigation) {
                    Button {
                        stored = style == .sidebar ? .top : .sidebar
                    } label: {
                        Label("切换导航样式", systemImage: style == .sidebar ? "rectangle.topthird.inset.filled" : "sidebar.left")
                    }
                    .help(style == .sidebar ? "改成顶部导航栏" : "改成侧边栏")
                }
            }
    }

    private var showsCloudBackdrop: Bool { CloudBackdropStore.coversPage(app) }

    private func select(_ item: SidebarItem) {
        // 不包 withAnimation：那样整页连同右边的歌词面板都在一个动画事务里重排，面板每切一次就闪一下
        app.section = item
    }

    // MARK: 侧边栏

    private var rail: some View {
        VStack(alignment: .leading, spacing: 2) {
            ForEach(Self.groups) { group in
                Text(group.title)
                    .font(.app(.caption).weight(.semibold))
                    .foregroundStyle(.secondary)
                    .padding(.horizontal, 10)
                    .padding(.top, 14)
                    .padding(.bottom, 4)
                    .transition(.opacity)
                ForEach(group.items) { item in railItem(item) }
            }
            Spacer(minLength: 12)
            CorpusStatusButton(compact: false)
            railItem(.settings)
            Button { app.showLibraryPicker = true } label: {
                LibraryBadge()
            }
            .buttonStyle(.plain)
            .help("打开其他语料库（⌘O）")
            .transition(.opacity)
        }
        .padding(.horizontal, 10)
        .padding(.bottom, 8)
        .frame(width: Self.railWidth, alignment: .leading)
        .frame(maxHeight: .infinity, alignment: .top)
    }

    private func railItem(_ item: SidebarItem) -> some View {
        let selected = app.section == item
        return Button { select(item) } label: {
            HStack(spacing: 9) {
                Image(systemName: item.symbol)
                    .font(.appSystem(size: 14, weight: .medium))
                    .frame(width: 20)
                Text(item.title)
                    .lineLimit(1)
                Spacer(minLength: 0)
            }
            .padding(.horizontal, 10)
            .frame(height: 30)
            .foregroundStyle(selected ? Color.accentColor : Color.primary)
            .background {
                if selected {
                    RoundedRectangle(cornerRadius: 8, style: .continuous)
                        .fill(Color.accentColor.opacity(0.16))
                        .matchedGeometryEffect(id: "selection", in: nav)
                }
            }
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .matchedGeometryEffect(id: item, in: nav)
    }

    // MARK: 顶部胶囊栏

    /// 窗口窄时只留图标（悬停看名字），免得胶囊栏挤出窗口
    private var showsLabels: Bool {
        let needed = Self.allItems.reduce(CGFloat(140)) { sum, item in
            sum + 44 + CGFloat(L10n.t(item.title).count) * (L10n.isEnglish ? 7.5 : 13)
        }
        return width >= needed
    }

    private var topBar: some View {
        HStack(spacing: 10) {
            Spacer(minLength: 0)
            HStack(spacing: 2) {
                ForEach(Self.allItems) { item in barItem(item, label: showsLabels) }
            }
            .padding(4)
            .background(.regularMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(Color.primary.opacity(0.08)))
            .shadow(color: .black.opacity(0.12), radius: 8, y: 2)
            Spacer(minLength: 0)
        }
        .overlay(alignment: .trailing) {
            HStack(spacing: 4) {
                CorpusStatusButton(compact: true)
                barItem(.settings, label: false)
            }
            .padding(4)
            .background(.regularMaterial, in: Capsule())
            .overlay(Capsule().strokeBorder(Color.primary.opacity(0.08)))
            .padding(.trailing, 14)
        }
        .padding(.horizontal, 14)
        .frame(height: Self.barHeight)
        .frame(maxWidth: .infinity)
    }

    private func barItem(_ item: SidebarItem, label: Bool) -> some View {
        let selected = app.section == item
        return Button { select(item) } label: {
            HStack(spacing: 6) {
                Image(systemName: item.symbol)
                    .font(.appSystem(size: 13, weight: .medium))
                if label {
                    Text(item.title)
                        .lineLimit(1)
                        .fixedSize()
                }
            }
            .padding(.horizontal, label ? 12 : 9)
            .frame(height: 32)
            .foregroundStyle(selected ? Color.accentColor : Color.primary)
            .background {
                if selected {
                    Capsule()
                        .fill(Color.accentColor.opacity(0.18))
                        .matchedGeometryEffect(id: "selection", in: nav)
                }
            }
            .contentShape(Capsule())
        }
        .buttonStyle(.plain)
        .help(item.title)
        .matchedGeometryEffect(id: item, in: nav)
    }
}

/// 侧栏底部：当前打开的是哪个库
@MainActor
struct LibraryBadge: View {
    @Environment(AppModel.self) private var app

    var body: some View {
        HStack(spacing: 6) {
            VStack(alignment: .leading, spacing: 2) {
                Text(app.isDemo ? "示例语料库" : (app.libraryURL?.lastPathComponent ?? ""))
                    .font(.app(.caption).weight(.medium))
                    .lineLimit(1)
                Text("\(app.tracks.count) 首")
                    .font(.app(.caption2))
                    .foregroundStyle(.secondary)
            }
            Spacer(minLength: 0)
            Image(systemName: "arrow.left.arrow.right")
                .font(.app(.caption2))
                .foregroundStyle(.tertiary)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
        .padding(10)
        .contentShape(Rectangle())
    }
}

/// 导航栏底部 / 顶栏右侧的统一状态点（#60，和 Windows CorpusStatus 一致）：
/// 汇总新歌、找不到音频、未分词三项待处理数；全为 0 时隐藏。
@MainActor
private struct CorpusStatusButton: View {
    @Environment(AppModel.self) private var app
    let compact: Bool
    @State private var open = false

    private struct StatusEntry: Identifiable {
        let id: String
        let count: Int
        let label: String
        let action: () -> Void
    }

    private var newSongItems: [PlanItem] {
        app.library.found.map { NewSongs.newItems($0.scan) } ?? []
    }

    private var entries: [StatusEntry] {
        var list: [StatusEntry] = []
        let newCount = newSongItems.count
        if newCount > 0 {
            list.append(StatusEntry(id: "new", count: newCount, label: "\(newCount) 首新歌") {
                let urls = newSongItems.map { URL(fileURLWithPath: $0.path) }
                app.openLibraryTool(.add)
                Task {
                    if let client = app.client {
                        await app.importer.scan(urls, client: client)
                    }
                }
            })
        }
        let missing = app.corpusStatus?.missingAudio ?? 0
        if missing > 0 {
            list.append(StatusEntry(id: "audio", count: missing, label: "\(missing) 首找不到音频") {
                app.openLibraryTool(.sources)
            })
        }
        let untokenized = app.corpusStatus?.untokenized ?? 0
        if untokenized > 0 {
            list.append(StatusEntry(id: "tokens", count: untokenized, label: "\(untokenized) 首没分词") {
                app.openSettings(category: "corpus")
            })
        }
        return list
    }

    private var total: Int { entries.reduce(0) { $0 + $1.count } }

    var body: some View {
        Group {
            if !entries.isEmpty {
                Button { open.toggle() } label: {
                    if compact {
                        HStack(spacing: 4) {
                            Circle().fill(Color.orange).frame(width: 7, height: 7)
                            Text("\(total)").font(.app(.caption).monospacedDigit().weight(.medium))
                        }
                        .padding(.horizontal, 9)
                        .frame(height: 32)
                        .contentShape(Capsule())
                    } else {
                        HStack(spacing: 9) {
                            ZStack(alignment: .topTrailing) {
                                Image(systemName: "bell")
                                    .font(.appSystem(size: 14, weight: .medium))
                                    .frame(width: 20)
                                Circle().fill(Color.orange).frame(width: 6, height: 6).offset(x: 1, y: -1)
                            }
                            Text("待处理").lineLimit(1)
                            Spacer(minLength: 0)
                            Text("\(total)")
                                .font(.app(.caption).monospacedDigit())
                                .foregroundStyle(.secondary)
                        }
                        .padding(.horizontal, 10)
                        .frame(height: 30)
                        .contentShape(Rectangle())
                    }
                }
                .buttonStyle(.plain)
                .help(entries.map { L10n.t($0.label) }.joined(separator: " · "))
                .popover(isPresented: $open, arrowEdge: compact ? .bottom : .trailing) {
                    VStack(alignment: .leading, spacing: 4) {
                        ForEach(entries) { entry in
                            Button {
                                open = false
                                entry.action()
                            } label: {
                                HStack {
                                    Text(entry.label)
                                    Spacer(minLength: 16)
                                    Image(systemName: "chevron.right")
                                        .font(.app(.caption2))
                                        .foregroundStyle(.tertiary)
                                }
                                .padding(.horizontal, 10)
                                .padding(.vertical, 6)
                                .contentShape(Rectangle())
                            }
                            .buttonStyle(.plain)
                        }
                    }
                    .padding(8)
                    .frame(minWidth: 200)
                }
            }
        }
        .task(id: [app.libraryGeneration, app.tracksRevision, app.library.version]) {
            await app.refreshCorpusStatus()
        }
    }
}
