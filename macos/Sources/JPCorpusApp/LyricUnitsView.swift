import AppKit
import JPCore
import JPCorpusModel
import SwiftUI

/// One native text button per actual source unit. Masking expresses progress
/// only inside that unit's own interval, never between units or by character.
@MainActor
private struct TimedLyricText: View {
    @Environment(AppModel.self) private var app
    let text: String
    let units: [LyricTimingUnit]
    let live: Bool
    let frozen: Double
    let clusters: [TimedRuby.Cluster]?
    private var position: Double { live ? app.player.position : frozen }
    var size: CGFloat = 15
    var highlight: Color = .accentColor
    let seek: (LyricTimingUnit) -> Void

    var body: some View {
        Group {
            if let clusters {
                LyricUnitLayout {
                    ForEach(clusters) { cluster in
                        HStack(alignment: .bottom, spacing: 0) {
                            ForEach(Array(cluster.pieces.enumerated()), id: \.offset) { _, piece in
                                rubyPiece(piece)
                            }
                        }
                        .fixedSize()
                    }
                }
            } else {
                LyricUnitLayout {
                    ForEach(units) { unit in
                        unitButton(unit, label: unit.text(in: text) ?? "", progress: unit.progress(at: position))
                    }
                }
            }
        }
        .font(lyricFont(app.lyricsDisplay, size: Double(size) * app.lyricsDisplay.fontSize / 15))
        .kerning(app.lyricsDisplay.letterSpacing)
        .animation(nil, value: position)
    }

    /// 上面读音（没有就留同样高的空，整行的字才对齐），下面是切到各单位的几段原文
    private func rubyPiece(_ piece: TimedRuby.Piece) -> some View {
        VStack(spacing: 0) {
            Text(piece.reading ?? " ")
                .font(lyricFont(app.lyricsDisplay, size: app.lyricsDisplay.rubySize * Double(size) / 15, weight: .medium))
                .foregroundStyle(.secondary)
                .opacity(piece.reading == nil ? 0 : 1)
                .lineLimit(1)
                .fixedSize()
                .accessibilityHidden(piece.reading == nil)
            HStack(spacing: 0) {
                ForEach(Array(piece.segments.enumerated()), id: \.offset) { _, segment in
                    let unit = units[segment.unit]
                    unitButton(unit, label: segment.text,
                               progress: segment.progress(unitProgress: unit.progress(at: position)))
                }
            }
        }
    }

    private func unitButton(_ unit: LyricTimingUnit, label: String, progress: Double) -> some View {
        Button { seek(unit) } label: {
            unitLabel(label, progress: progress)
                .fixedSize(horizontal: false, vertical: true)
        }
        .buttonStyle(.plain)
        .help("从「\(label)」的真实起点播放")
        .accessibilityLabel("从「\(label)」开始播放")
    }

    /// 没唱、唱完的单位只换颜色；正在唱的那一个才叠一层缩放矩形当遮罩。
    /// 以前每个单位都挂 GeometryReader 遮罩，播放时每个时钟周期整行重新量一遍
    @ViewBuilder private func unitLabel(_ label: String, progress: Double) -> some View {
        if progress <= 0 {
            Text(label).foregroundStyle(.secondary)
        } else if progress >= 1 {
            Text(label).foregroundStyle(highlight)
        } else {
            Text(label)
                .foregroundStyle(.secondary)
                .overlay(alignment: .leading) {
                    Text(label)
                        .foregroundStyle(highlight)
                        .mask(alignment: .leading) { Rectangle().scaleEffect(x: progress, anchor: .leading) }
                        .allowsHitTesting(false)
                        .accessibilityHidden(true)
                }
        }
    }
}

/// 一行逐字歌词。只有 `live` 的那一行读播放位置（跟着时钟重算）；其余行用定好的 `frozen`
/// （唱过的给一个很大的数 = 全亮，没唱的给 -1 = 全暗），整首歌词不会每个时钟周期都重排一遍
@MainActor
struct TimedLyricLine: View {
    let text: String
    let units: [LyricTimingUnit]
    let live: Bool
    let frozen: Double
    var size: CGFloat = 15
    var highlight: Color = .accentColor
    var rubies: [Ruby] = []
    let seek: (LyricTimingUnit) -> Void

    var body: some View {
        TimedLyricText(text: text, units: units, live: live, frozen: frozen,
                       clusters: TimedRuby.clusters(text: text, units: units, rubies: rubies),
                       size: size, highlight: highlight, seek: seek)
    }
}

/// Wrap at actual unit boundaries without inserting whitespace into Japanese.
private struct LyricUnitLayout: Layout {
    struct Arrangement {
        let width: CGFloat?
        let size: CGSize
        let frames: [CGRect]
    }

    func makeCache(subviews: Subviews) -> Arrangement? { nil }

    func updateCache(_ cache: inout Arrangement?, subviews: Subviews) { cache = nil }

    func sizeThatFits(proposal: ProposedViewSize, subviews: Subviews, cache: inout Arrangement?) -> CGSize {
        arrangement(width: proposal.width, subviews: subviews, cache: &cache).size
    }

    func placeSubviews(in bounds: CGRect, proposal: ProposedViewSize, subviews: Subviews, cache: inout Arrangement?) {
        let result = arrangement(width: bounds.width, subviews: subviews, cache: &cache)
        for (index, subview) in subviews.enumerated() {
            let frame = result.frames[index]
            subview.place(
                at: CGPoint(x: bounds.minX + frame.minX, y: bounds.minY + frame.minY),
                anchor: .topLeading,
                proposal: ProposedViewSize(width: frame.width, height: frame.height)
            )
        }
    }

    private func arrangement(width: CGFloat?, subviews: Subviews, cache: inout Arrangement?) -> Arrangement {
        if let cache, cache.width == width { return cache }
        let limit = width ?? .infinity
        var x: CGFloat = 0
        var y: CGFloat = 0
        var rowHeight: CGFloat = 0
        var usedWidth: CGFloat = 0
        var frames: [CGRect] = []
        for subview in subviews {
            let size = subview.sizeThatFits(ProposedViewSize(width: width, height: nil))
            if x > 0, x + size.width > limit {
                x = 0
                y += rowHeight + 5
                rowHeight = 0
            }
            frames.append(CGRect(origin: CGPoint(x: x, y: y), size: size))
            x += size.width
            rowHeight = max(rowHeight, size.height)
            usedWidth = max(usedWidth, x)
        }
        let result = Arrangement(width: width, size: CGSize(width: width ?? usedWidth, height: y + rowHeight), frames: frames)
        cache = result
        return result
    }
}

/// Selection remains native text selection, separate from the unit seek buttons.
/// Lookup uses exactly the selected substring, not a reconstructed token range.
@MainActor
struct LyricSelectionView: View {
    let text: String
    let lookup: (String) -> Void
    @State private var selected = ""

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("选择原文查词").font(.app(.headline))
            SelectableLyricText(text: text, selection: $selected)
                .frame(height: 110)
            HStack {
                Button("复制整行") {
                    NSPasteboard.general.clearContents()
                    NSPasteboard.general.setString(text, forType: .string)
                }
                Spacer()
                Button("查选中的文字") { lookup(selected) }
                    .disabled(selected.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
        }
        .padding(14)
        .frame(width: 360)
    }
}

private struct SelectableLyricText: NSViewRepresentable {
    let text: String
    @Binding var selection: String

    func makeCoordinator() -> Coordinator { Coordinator(selection: $selection) }

    func makeNSView(context: Context) -> NSScrollView {
        let scroll = NSScrollView()
        scroll.hasVerticalScroller = true
        scroll.drawsBackground = false
        let view = NSTextView()
        view.isEditable = false
        view.isSelectable = true
        view.drawsBackground = false
        view.font = .systemFont(ofSize: 19, weight: .bold)
        view.textColor = .labelColor
        view.textContainerInset = NSSize(width: 5, height: 5)
        view.isVerticallyResizable = true
        view.isHorizontallyResizable = false
        view.autoresizingMask = [.width]
        view.textContainer?.widthTracksTextView = true
        view.delegate = context.coordinator
        view.string = text
        scroll.documentView = view
        return scroll
    }

    func updateNSView(_ scroll: NSScrollView, context: Context) {
        context.coordinator.selection = $selection
        if let view = scroll.documentView as? NSTextView, view.string != text {
            view.string = text
        }
    }

    final class Coordinator: NSObject, NSTextViewDelegate {
        var selection: Binding<String>
        init(selection: Binding<String>) { self.selection = selection }

        func textViewDidChangeSelection(_ notification: Notification) {
            guard let view = notification.object as? NSTextView else { return }
            let range = view.selectedRange()
            let text = view.string as NSString
            guard range.location != NSNotFound, NSMaxRange(range) <= text.length else { return }
            selection.wrappedValue = text.substring(with: range)
        }
    }
}
