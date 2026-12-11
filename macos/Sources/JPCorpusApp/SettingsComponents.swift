import AppKit
import JPCore
import SwiftUI

struct SettingRow<Control: View>: View {
    let icon: String
    let title: String
    let description: String
    let selectableDescription: Bool
    private let control: () -> Control

    init(icon: String, title: String, description: String = "", selectableDescription: Bool = false,
         @ViewBuilder control: @escaping () -> Control) {
        self.icon = icon
        self.title = title
        self.description = description
        self.selectableDescription = selectableDescription
        self.control = control
    }

    var body: some View {
        // 窄窗口把控件放到下一行，避免歌词面板挤掉设置标题。
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) {
                rowLabel
                controls
            }.frame(minWidth: 380)
            VStack(alignment: .leading, spacing: 12) {
                rowLabel
                HStack {
                    Spacer(minLength: 0)
                    controls
                }
            }
        }
        .padding(.horizontal, 16)
        .padding(.vertical, 13)
        .frame(minHeight: 64)
    }

    private var rowLabel: some View {
        HStack(spacing: 12) {
            Image(systemName: icon)
                .font(.appSystem(size: 17))
                .foregroundStyle(.secondary)
                .frame(width: 24)
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 3) {
                Text(title).font(.app(.body).weight(.medium))
                if !description.isEmpty {
                    if selectableDescription { detail.textSelection(.enabled) }
                    else { detail }
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
        }
    }

    private var controls: some View {
        HStack(spacing: 8, content: control)
            .labelsHidden()
            .fixedSize(horizontal: true, vertical: false)
    }

    private var detail: some View {
        Text(description)
            .font(.app(.caption))
            .foregroundStyle(.secondary)
            .lineLimit(1)
            .truncationMode(.middle)
            .help(description)
    }
}

struct SettingGroup<Content: View>: View {
    let title: String
    private let content: () -> Content

    init(_ title: String, @ViewBuilder content: @escaping () -> Content) {
        self.title = title
        self.content = content
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title)
                .font(.app(.subheadline).weight(.semibold))
                .foregroundStyle(.secondary)
                .padding(.leading, 16)
                .accessibilityAddTraits(.isHeader)
            VStack(spacing: 0, content: content)
                .frame(maxWidth: .infinity)
                .background(Color(nsColor: .controlBackgroundColor).opacity(0.65),
                            in: RoundedRectangle(cornerRadius: 10, style: .continuous))
        }
    }
}

struct SettingDivider: View {
    var body: some View { Divider().padding(.leading, 52) }
}

struct SettingNote: View {
    let text: String
    init(_ text: String) { self.text = text }

    var body: some View {
        Text(text)
            .font(.app(.caption))
            .foregroundStyle(.secondary)
            .textSelection(.enabled)
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding(.horizontal, 16)
    }
}

struct SettingSlider: View {
    let title: String
    @Binding var value: Double
    let range: ClosedRange<Double>
    var unit = ""
    var step = 1.0

    var body: some View {
        HStack(spacing: 10) {
            SolidThumbSlider(title: title, value: $value, range: range, step: step)
                .frame(width: 130)
            Text("\(Int(value))\(unit)")
                .font(.app(.callout))
                .foregroundStyle(.secondary)
                .monospacedDigit()
                .frame(minWidth: 45, alignment: .trailing)
        }
    }
}

/// Retains native tracking, keyboard and accessibility behavior on glass surfaces.
struct SolidThumbSlider: NSViewRepresentable {
    @Environment(\.colorScheme) private var colorScheme
    @Environment(\.isEnabled) private var isEnabled
    let title: String
    @Binding var value: Double
    let range: ClosedRange<Double>
    var step: Double? = nil
    var commitsOnRelease = false

    func makeCoordinator() -> Coordinator { Coordinator(value: $value) }

    func makeNSView(context: Context) -> NSSlider {
        let slider = NSSlider()
        slider.cell = SolidThumbCell()
        slider.target = context.coordinator
        slider.action = #selector(Coordinator.changed(_:))
        slider.isContinuous = !commitsOnRelease
        return slider
    }

    func updateNSView(_ slider: NSSlider, context: Context) {
        context.coordinator.value = $value
        if slider.minValue != range.lowerBound { slider.minValue = range.lowerBound }
        if slider.maxValue != range.upperBound { slider.maxValue = range.upperBound }
        let tickCount = step.map { Int(((range.upperBound - range.lowerBound) / $0).rounded()) + 1 } ?? 0
        if slider.numberOfTickMarks != tickCount { slider.numberOfTickMarks = tickCount }
        if slider.allowsTickMarkValuesOnly != (step != nil) { slider.allowsTickMarkValuesOnly = step != nil }
        if slider.doubleValue != value { slider.doubleValue = value }
        if slider.isEnabled != isEnabled { slider.isEnabled = isEnabled }
        let appearance: NSAppearance.Name = colorScheme == .dark ? .darkAqua : .aqua
        if slider.appearance?.name != appearance { slider.appearance = NSAppearance(named: appearance) }
        let label = L10n.t(title)
        if slider.accessibilityLabel() != label { slider.setAccessibilityLabel(label) }
    }

    @MainActor
    final class Coordinator: NSObject {
        var value: Binding<Double>
        init(value: Binding<Double>) { self.value = value }

        @objc func changed(_ sender: NSSlider) { value.wrappedValue = sender.doubleValue }
    }
}

private final class SolidThumbCell: NSSliderCell {
    override func drawTickMarks() {}

    override func drawKnob(_ knobRect: NSRect) {
        let diameter = min(15, knobRect.width, knobRect.height)
        let bounds = NSRect(x: knobRect.midX - diameter / 2, y: knobRect.midY - diameter / 2,
                            width: diameter, height: diameter)
        let knob = NSBezierPath(ovalIn: bounds)
        (isEnabled ? NSColor(white: isHighlighted ? 0.87 : 0.98, alpha: 1)
                   : NSColor(white: 0.62, alpha: 1)).setFill()
        knob.fill()
        NSColor(white: 0.26, alpha: 1).setStroke()
        knob.lineWidth = 1
        knob.stroke()
    }
}
