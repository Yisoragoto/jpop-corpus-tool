import AppKit
import JPCorpusModel
import SwiftUI

@MainActor
struct LyricsWaveform: View {
    @Environment(AppModel.self) private var app
    @Bindable var model: LyricsModel
    let ready: Bool
    @State private var pressed = false
    @State private var drag: (unit: Int, edge: TimingEdge, range: ClosedRange<Double>)?

    private var line: TimingDraftLine { model.timing[model.selectedLine] }
    private var range: ClosedRange<Double> {
        let previous = model.timing.prefix(model.selectedLine).compactMap { Karaoke.lineEnd($0) }.last
        let next = model.timing.dropFirst(model.selectedLine + 1).compactMap { Karaoke.lineStart($0) }.first
        let start = Karaoke.lineStart(line) ?? previous ?? 0
        // A long gap before the next line must not compress an already timed line.
        let end = max(Karaoke.lineEnd(line) ?? min(next ?? start + 4, start + 4), start + 3)
        let from = max(0, start - 1)
        let to = end + 1
        guard from.isFinite, to.isFinite, to > from else { return 0...4 }
        return from...to
    }
    var body: some View {
        GeometryReader { geo in
            let visibleRange = drag?.range ?? range
            WaveformContent(line: line, range: visibleRange, peaks: model.peaks, selectedUnit: model.selectedUnit)
                .equatable()
                .overlay {
                    if ready {
                        WaveformPlayhead(player: app.player, range: visibleRange)
                            .allowsHitTesting(false)
                            .accessibilityHidden(true)
                    }
                }
            .background(.quaternary)
            .clipped()
            .contentShape(Rectangle())
            .gesture(DragGesture(minimumDistance: 0).onChanged { value in
                if !pressed {
                    NSApp.keyWindow?.makeFirstResponder(nil)
                    pressed = true
                    let hit = hit(value.startLocation.x, width: geo.size.width)
                    if let hit {
                        model.select(line: model.selectedLine, unit: hit.unit)
                        if let edge = hit.edge {
                            drag = (hit.unit, edge, visibleRange)
                            model.beginDrag()
                        }
                    } else if ready {
                        let sec = seconds(value.startLocation.x, width: geo.size.width, in: visibleRange)
                        Task { await app.player.seek(to: max(0, sec)) }
                    }
                }
                if let drag, model.selectedUnit == drag.unit, value.translation.width != 0 {
                    let sec = seconds(value.location.x, width: geo.size.width, in: drag.range)
                    model.setEdge(drag.edge, sec: sec, record: false)
                }
            }.onEnded { _ in pressed = false; drag = nil })
            .overlay(alignment: .bottomTrailing) {
                if model.peaks == nil { Text("正在读取波形…").font(.app(.caption)).padding(6) }
            }
        }
        .frame(height: 120)
        .accessibilityLabel("这一行的波形和每个字的时间")
        .onChange(of: model.selectedLine) { _, _ in pressed = false; drag = nil }
    }
    private func seconds(_ x: CGFloat, width: CGFloat, in range: ClosedRange<Double>) -> Double {
        range.lowerBound + Double(x / max(1, width)) * (range.upperBound - range.lowerBound)
    }
    private func hit(_ px: CGFloat, width: CGFloat) -> (unit: Int, edge: TimingEdge?)? {
        let visibleRange = range
        var best: (unit: Int, edge: TimingEdge, distance: CGFloat)?
        for (ui, u) in line.units.enumerated() {
            for (edge, time) in [(TimingEdge.start, u.start), (.end, u.end)] {
                guard let time, time.isFinite else { continue }
                let x = waveformX(time, in: visibleRange, width: width)
                let distance = abs(x - px)
                if distance <= 6 && (best == nil || distance < best!.distance) { best = (ui, edge, distance) }
            }
        }
        if let best { return (best.unit, best.edge) }
        let sec = seconds(px, width: width, in: visibleRange)
        if let ui = line.units.firstIndex(where: { u in u.start.map { sec >= $0 && sec <= (u.end ?? $0) } ?? false }) { return (ui, nil) }
        return nil
    }
}

private func waveformX(_ seconds: Double, in range: ClosedRange<Double>, width: CGFloat) -> CGFloat {
    CGFloat((seconds - range.lowerBound) / (range.upperBound - range.lowerBound)) * width
}

private struct WaveformContent: View, Equatable {
    let line: TimingDraftLine
    let range: ClosedRange<Double>
    let peaks: [UInt8]?
    let selectedUnit: Int

    var body: some View {
        Canvas { context, size in
            guard size.width > 0, size.height > 0 else { return }
            if let peaks, !peaks.isEmpty {
                func peakIndex(_ x: CGFloat) -> Int {
                    let seconds = range.lowerBound + Double(x / size.width) * (range.upperBound - range.lowerBound)
                    return Int(min(Double(peaks.count), max(0, seconds * 100)))
                }

                var bars = Path()
                for x in stride(from: CGFloat(0), to: size.width, by: 2) {
                    let start = peakIndex(x)
                    let end = min(peaks.count, max(start + 1, peakIndex(x + 2)))
                    let peak = peaks[start..<end].max() ?? 0
                    let height = max(1, CGFloat(peak) / 255 * (size.height - 20))
                    bars.addRect(CGRect(x: x, y: (size.height - height) / 2, width: 1.5, height: height))
                }
                context.fill(bars, with: .color(.secondary.opacity(0.6)))
            }
            for (index, unit) in line.units.enumerated() {
                guard let start = unit.start, start.isFinite else { continue }
                let x0 = waveformX(start, in: range, width: size.width)
                let x1 = unit.end.map { waveformX($0, in: range, width: size.width) } ?? x0 + 3
                context.fill(Path(CGRect(x: x0, y: 0, width: max(2, x1 - x0), height: size.height)),
                             with: .color(.accentColor.opacity(index == selectedUnit ? 0.4 : 0.2)))
                context.fill(Path(CGRect(x: x0, y: 0, width: 1.5, height: size.height)), with: .color(.accentColor))
                if unit.end != nil {
                    context.fill(Path(CGRect(x: x1 - 1.5, y: 0, width: 1.5, height: size.height)), with: .color(.accentColor))
                }
                context.draw(Text(Karaoke.unitText(line, unit)).font(.appSystem(size: 14)),
                             at: CGPoint(x: x0 + 4, y: 4), anchor: .topLeading)
            }
        }
    }
}

@MainActor
private struct WaveformPlayhead: View {
    let player: PlayerModel
    let range: ClosedRange<Double>

    var body: some View {
        TimelineView(.animation(minimumInterval: 1.0 / 60, paused: !player.isPlaying)) { _ in
            let position = player.timingPosition
            Canvas { context, size in
                guard range.contains(position) else { return }
                let x = waveformX(position, in: range, width: size.width)
                context.fill(Path(CGRect(x: x - 1, y: 0, width: 2, height: size.height)), with: .color(.red))
            }
        }
    }
}
