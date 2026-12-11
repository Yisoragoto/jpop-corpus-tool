import JPCore
import JPCorpusModel
import SwiftUI

/// 循环区间的调整栏（#64），和 Windows 的 LoopAdjustBar 一样：时间轴开始晚了、结束早了，循环时听不全，在这里挪一挪。
/// 起点、终点各有 −0.5 / −0.1 / +0.1 / +0.5 秒，改了马上生效；改起点会从新起点重放。
/// 键盘：`[` `]` 挪起点，⇧`[` `]` 挪终点，按着 Option 一下 0.5 秒（见 PlaybackKeyboard）。
/// 调过的按行记住，试听和制卡截的那一段也用调过的。
@MainActor
struct LoopAdjustBar: View {
    @Environment(AppModel.self) private var app
    @Environment(\.colorScheme) private var colorScheme
    @State private var drag: EdgeDrag?

    private struct EdgeDrag {
        let region: LoopRegion
        let start: Bool
        var seconds: Double
    }

    // Match the adjustment and minimum duration enforced by jp-corpus.
    private static let maxAdjustment = 10.0
    private static let minimumDuration = 0.3
    private static let handleWidth: CGFloat = 16

    private static let steps = [-PlayerModel.coarseLoopStepMs, -PlayerModel.fineLoopStepMs,
                                PlayerModel.fineLoopStepMs, PlayerModel.coarseLoopStepMs]

    var body: some View {
        let player = app.player
        if let region = player.loopRegion {
            let timed = player.timedLineIds
            let first = timed.firstIndex(of: region.firstUtteranceId)
            let last = timed.firstIndex(of: region.lastUtteranceId)
            let count = player.loopLineCount
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 10) {
                    Label(count > 1 ? "循环 \(count) 行" : "循环这一句", systemImage: "repeat")
                        .font(.app(.callout).weight(.semibold))
                        .foregroundStyle(.tint)
                    Spacer(minLength: 4)
                    Button("取消循环") { Task { await player.toggleLoop(nil) } }
                        .buttonStyle(.link)
                        .help("⌘L")
                }
                trimRail(region: region, duration: player.duration)
                edge(start: true, region: region)
                edge(start: false, region: region)
                HStack(spacing: 12) {
                    Button("往前加一行") { Task { await player.extendLoop(before: true) } }
                        .disabled((first ?? 0) <= 0)
                    Button("往后加一行") { Task { await player.extendLoop(before: false) } }
                        .disabled(last.map { $0 >= timed.count - 1 } ?? true)
                    Button("重置") { Task { await player.resetLoopAdjust() } }
                        .disabled(!region.adjusted)
                        .help("回到按时间轴算的起止")
                }
                .buttonStyle(.link)
                .font(.app(.caption))
            }
            .padding(10)
            .background(
                colorScheme == .dark ? Color(white: 0.13) : Color(white: 0.96),
                in: RoundedRectangle(cornerRadius: 10, style: .continuous)
            )
            .onChange(of: region) { drag = nil }
            .accessibilityElement(children: .contain)
            .accessibilityLabel(Text("循环区间"))
        }
    }

    private func trimRail(region: LoopRegion, duration: Double) -> some View {
        let lower = max(0, region.baseStartSec - Self.maxAdjustment)
        let upper = min(region.baseEndSec + Self.maxAdjustment,
                        duration > 0 ? duration : .infinity)
        let span = max(Self.minimumDuration, upper - lower)
        return GeometryReader { geometry in
            let width = max(1, geometry.size.width - 2 * Self.handleWidth)
            let start = offset(for: displayTime(start: true, region: region), lower: lower, span: span, width: width)
            let end = offset(for: displayTime(start: false, region: region), lower: lower, span: span, width: width)
            ZStack(alignment: .leading) {
                Capsule().fill(.secondary.opacity(0.35)).frame(width: width, height: 4)
                    .offset(x: Self.handleWidth)
                Capsule().fill(.tint).frame(width: max(0, end - start), height: 4)
                    .offset(x: start + Self.handleWidth)
                trimHandle(start: true, region: region, offset: start, secondsPerPoint: span / width, upper: upper)
                trimHandle(start: false, region: region, offset: end + Self.handleWidth, secondsPerPoint: span / width, upper: upper)
            }
            .frame(maxHeight: .infinity)
        }
        .frame(height: 26)
    }

    private func offset(for seconds: Double, lower: Double, span: Double, width: CGFloat) -> CGFloat {
        width * min(1, max(0, (seconds - lower) / span))
    }

    private func displayTime(start: Bool, region: LoopRegion) -> Double {
        if let drag, drag.start == start, drag.region == region { return drag.seconds }
        return start ? region.startSec : region.endSec
    }

    private func trimHandle(start: Bool, region: LoopRegion, offset: CGFloat,
                            secondsPerPoint: Double, upper: Double) -> some View {
        let origin = start ? region.startSec : region.endSec
        let base = start ? region.baseStartSec : region.baseEndSec
        let lowerBound = max(base - Self.maxAdjustment, start ? 0 : region.startSec + Self.minimumDuration)
        let upperBound = min(base + Self.maxAdjustment, start ? region.endSec - Self.minimumDuration : upper)
        let label = Text(start ? "起点" : "终点")
        return Image(systemName: start ? "chevron.left" : "chevron.right")
            .font(.system(size: 8, weight: .bold))
            .foregroundStyle(.primary)
            .frame(width: Self.handleWidth, height: 24)
            .background(.background, in: RoundedRectangle(cornerRadius: 4))
            .overlay { RoundedRectangle(cornerRadius: 4).strokeBorder(Color.accentColor, lineWidth: 1) }
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 1, coordinateSpace: .global)
                .onChanged { value in
                    guard lowerBound <= upperBound else { return }
                    let seconds = origin + value.translation.width * secondsPerPoint
                    drag = EdgeDrag(region: region, start: start,
                                    seconds: min(upperBound, max(lowerBound, seconds)))
                }
                .onEnded { _ in
                    guard let drag, drag.region == region, drag.start == start else { return }
                    self.drag = nil
                    let delta = Int(((drag.seconds - base) * 1000).rounded())
                    let previous = start ? region.startDeltaMs : region.endDeltaMs
                    guard delta != previous else { return }
                    Task {
                        if start { await app.player.nudgeLoop(startMs: delta - previous, matching: region) }
                        else { await app.player.nudgeLoop(endMs: delta - previous, matching: region) }
                    }
                })
            .offset(x: offset)
            .accessibilityHidden(true)
            .help(label)
    }

    private func edge(start: Bool, region: LoopRegion) -> some View {
        let sec = displayTime(start: start, region: region)
        let delta = start ? region.startDeltaMs : region.endDeltaMs
        let keys = start ? "[ ]" : "⇧[ ]"
        return HStack(spacing: 4) {
            Text(start ? "起点" : "终点")
                .font(.app(.caption))
                .foregroundStyle(.secondary)
                .frame(minWidth: 30, alignment: .leading)
            ForEach(Self.steps.prefix(2), id: \.self) { ms in stepButton(ms, start: start, keys: keys) }
            HStack(alignment: .firstTextBaseline, spacing: 2) {
                Text(verbatim: LoopFormat.time(sec)).font(.app(.callout).monospacedDigit())
                if delta != 0 {
                    Text(verbatim: LoopFormat.delta(delta)).font(.app(.caption2).monospacedDigit()).foregroundStyle(.tint)
                }
            }
            .frame(minWidth: 74)
            ForEach(Self.steps.suffix(2), id: \.self) { ms in stepButton(ms, start: start, keys: keys) }
        }
        .accessibilityElement(children: .contain)
        .accessibilityLabel(Text(start ? "起点" : "终点"))
    }

    private func stepButton(_ ms: Int, start: Bool, keys: String) -> some View {
        let player = app.player
        let sec = String(format: "%g", Double(abs(ms)) / 1000)
        return Button {
            Task {
                if start { await player.nudgeLoop(startMs: ms) } else { await player.nudgeLoop(endMs: ms) }
            }
        } label: {
            Text(verbatim: LoopFormat.step(ms)).font(.app(.caption).monospacedDigit()).frame(minWidth: 30)
        }
        .buttonStyle(.bordered)
        .controlSize(.small)
        .help(ms < 0 ? "提前 \(sec) 秒（\(keys)）" : "推后 \(sec) 秒（\(keys)）")
    }
}
